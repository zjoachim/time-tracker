//! 原生 Win32 托盘图标：隐藏消息窗口 + Shell_NotifyIconW（无第三方库）。
//!
//! 图标在内存里画成 32×32 位图后转 HICON；气泡通知用 NIM_MODIFY/NIF_INFO。
//! 左键单击 → TrayEvent::Show；右键菜单 → 显示窗口 / 退出。
//! 托盘不可用或气泡失败时，notify 自动降级到 toast 子模块的自绘小窗。

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{mpsc, OnceLock};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, GetDC, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER,
    DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyMenu, DispatchMessageW, GetCursorPos, GetMessageW, PostMessageW, PostQuitMessage,
    RegisterClassW, SetForegroundWindow, TrackPopupMenu, TranslateMessage, ICONINFO, MF_STRING,
    MSG, TPM_RETURNCMD, TPM_RIGHTBUTTON, WINDOW_EX_STYLE, WINDOW_STYLE, WNDCLASSW, WNDCLASS_STYLES,
};
use winit::event_loop::EventLoopProxy;

mod toast;

pub const TITLE: &str = "程序使用时间追踪器";
const WM_TRAY: u32 = 0x8000 + 1;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONUP: u32 = 0x0205;
const ID_SHOW: u32 = 1001;
const ID_QUIT: u32 = 1002;

/// 托盘图标发回 UI 线程的事件。
#[derive(Clone, Copy, Debug)]
pub enum TrayEvent {
    Show,
    Quit,
}

static PROXY: OnceLock<EventLoopProxy<TrayEvent>> = OnceLock::new();
static TRAY_HWND: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
thread_local! {
    static HOST: RefCell<Option<HWND>> = const { RefCell::new(None) };
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn copy_w(dst: &mut [u16], s: &str) {
    for v in dst.iter_mut() {
        *v = 0;
    }
    for (i, u) in s.encode_utf16().take(dst.len().saturating_sub(1)).enumerate() {
        dst[i] = u;
    }
}

/// 点 (x,y) 到线段 (0,0)-(ax,ay) 的距离。
fn seg_dist(x: f32, y: f32, ax: f32, ay: f32) -> f32 {
    let len2 = ax * ax + ay * ay;
    let t = if len2 > 0.0 { ((x * ax + y * ay) / len2).clamp(0.0, 1.0) } else { 0.0 };
    let dx = x - ax * t;
    let dy = y - ay * t;
    (dx * dx + dy * dy).sqrt()
}

/// 32×32 托盘图标（BGRA）：近白圆盘 + 深色时针分针。
fn icon_bgra(size: u32) -> Vec<u8> { crate::iconart::icon_bgra(size) }

pub(crate) unsafe fn make_icon(size: u32) -> Option<windows::Win32::UI::WindowsAndMessaging::HICON> {
    unsafe {
        let pixels = icon_bgra(size);
        let hdc = GetDC(None);
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = size as i32;
        bmi.bmiHeader.biHeight = -(size as i32);
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = 0;
        let mut bits: *mut c_void = std::ptr::null_mut();
        let color = match CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(b) if !bits.is_null() => b,
            _ => {
                ReleaseDC(None, hdc);
                return None;
            }
        };
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());
        let mask_bytes = vec![0u8; (((size + 31) / 32) * 4 * size) as usize];
        let mask = CreateBitmap(
            size as i32,
            size as i32,
            1,
            1,
            Some(mask_bytes.as_ptr() as *const c_void),
        );
        let info = ICONINFO {
            fIcon: windows::core::BOOL::from(true),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info).ok();
        let _ = DeleteObject(HGDIOBJ(color.0));
        let _ = DeleteObject(HGDIOBJ(mask.0));
        ReleaseDC(None, hdc);
        icon
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_TRAY {
            let ev = (lparam.0 as u32) & 0xFFFF;
            if ev == WM_LBUTTONUP {
                if let Some(p) = PROXY.get() {
                    let _ = p.send_event(TrayEvent::Show);
                }
            } else if ev == WM_RBUTTONUP {
                popup(hwnd);
            }
            return LRESULT(0);
        }
        if msg == 0x0002 {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

unsafe fn popup(hwnd: HWND) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let a = wide("显示窗口");
        let b = wide("退出");
        let _ = AppendMenuW(menu, MF_STRING, ID_SHOW as usize, PCWSTR(a.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, ID_QUIT as usize, PCWSTR(b.as_ptr()));
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let flags = windows::Win32::UI::WindowsAndMessaging::TRACK_POPUP_MENU_FLAGS(
            TPM_RETURNCMD.0 | TPM_RIGHTBUTTON.0,
        );
        let cmd = TrackPopupMenu(menu, flags, pt.x, pt.y, None, hwnd, None).0 as u32;
        let _ = DestroyMenu(menu);
        let _ = PostMessageW(None, 0, WPARAM(0), LPARAM(0));
        if let Some(p) = PROXY.get() {
            if cmd == ID_SHOW {
                let _ = p.send_event(TrayEvent::Show);
            } else if cmd == ID_QUIT {
                let _ = p.send_event(TrayEvent::Quit);
            }
        }
    }
}

/// 启动托盘线程；3 秒内注册成功返回 true。
pub fn start(proxy: EventLoopProxy<TrayEvent>) -> bool {
    let _ = PROXY.set(proxy);
    let (tx, rx) = mpsc::channel::<bool>();
    std::thread::Builder::new()
        .name("time-tracker-tray".into())
        .spawn(move || tray_thread(tx))
        .is_ok()
        && rx.recv_timeout(std::time::Duration::from_millis(3000)).unwrap_or(false)
}


fn tray_thread(tx: mpsc::Sender<bool>) {
    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else {
            let _ = tx.send(false);
            return;
        };
        let class_w = wide("TimeTrackerV4TrayWindow");
        let title_w = wide(TITLE);
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.style = WNDCLASS_STYLES(0);
        wc.lpfnWndProc = Some(wnd_proc);
        wc.hInstance = windows::Win32::Foundation::HINSTANCE(hinst.0);
        wc.lpszClassName = PCWSTR(class_w.as_ptr());
        let _ = RegisterClassW(&wc);
        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(windows::Win32::UI::WindowsAndMessaging::HWND_MESSAGE),
            None,
            Some(windows::Win32::Foundation::HINSTANCE(hinst.0)),
            None,
        ) {
            Ok(h) => h,
            Err(_) => {
                let _ = tx.send(false);
                return;
            }
        };
        HOST.with(|h| *h.borrow_mut() = Some(hwnd));
        let icon = make_icon(32);
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = icon.unwrap_or_default();
        copy_w(&mut nid.szTip, TITLE);
        let ok = Shell_NotifyIconW(NIM_ADD, &nid).as_bool();
        if !ok {
            let _ = tx.send(false);
            return;
        }
        TRAY_HWND.store(hwnd.0, Ordering::SeqCst);
        let _ = tx.send(true);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        TRAY_HWND.store(std::ptr::null_mut(), Ordering::SeqCst);
    }
}

/// 托盘消息窗口句柄（诊断日志用；未启动时为 0）。
pub fn hwnd_raw() -> usize {
    TRAY_HWND.load(Ordering::SeqCst) as usize
}

/// 弹托盘气泡通知；托盘不可用（NIM_ADD 失败 / 未启动）或 NIM_MODIFY 失败时，
/// 自动降级为右下角自绘 toast 小窗。任一通道显示成功返回 true，两者都不可用返回 false。
/// 可从任意线程调用。
pub fn notify(title: &str, body: &str) -> bool {
    let raw = TRAY_HWND.load(Ordering::SeqCst);
    if !raw.is_null() {
        let sent = unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = HWND(raw);
            nid.uID = 1;
            nid.uFlags = NIF_INFO;
            copy_w(&mut nid.szInfoTitle, title);
            copy_w(&mut nid.szInfo, body);
            nid.dwInfoFlags = NIIF_INFO;
            Shell_NotifyIconW(NIM_MODIFY, &nid).as_bool()
        };
        if sent {
            return true;
        }
    }
    toast::show(title, body)
}

/// 移除托盘图标（退出前调用）。
pub fn remove() {
    let raw = TRAY_HWND.swap(std::ptr::null_mut(), Ordering::SeqCst);
    toast::dismiss();
    if raw.is_null() {
        return;
    }
    unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = HWND(raw);
        nid.uID = 1;
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        let _ = PostMessageW(Some(HWND(raw)), 0x0012, WPARAM(0), LPARAM(0));
    }
}
