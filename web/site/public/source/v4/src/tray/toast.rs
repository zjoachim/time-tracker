//! 托盘降级提示：独立线程上的无边框 GDI 自绘小窗。
//!
//! 仅在 `Shell_NotifyIconW` 不可用（`NIM_ADD` 失败导致 `tray_ok=false`，或
//! `notify` 的 `NIM_MODIFY` 失败）时由 `tray::notify` 调用：右下角、置顶、
//! 不抢焦点，约 3 秒自动关闭，点击可关。线程在首次需要时才创建。

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex, MutexGuard};
use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect, GetDC,
    GetDeviceCaps, GetStockObject, InvalidateRect, ReleaseDC, SelectObject, SetBkMode, SetTextColor,
    UpdateWindow, ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_GUI_FONT,
    DRAW_TEXT_FORMAT, DT_CALCRECT, DT_EDITCONTROL, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX,
    DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, FF_DONTCARE, FW_SEMIBOLD, HDC, HFONT, HGDIOBJ,
    LOGPIXELSY, OUT_DEFAULT_PRECIS, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, GetSystemMetrics,
    KillTimer, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW, SetTimer, SetWindowPos,
    ShowWindow, SystemParametersInfoW, TranslateMessage, HWND_TOPMOST, IDC_ARROW, MA_NOACTIVATE,
    SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_APP, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN,
    WM_MOUSEACTIVATE, WM_PAINT, WM_RBUTTONDOWN, WM_TIMER, WNDCLASSW, WNDCLASS_STYLES,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::wide;

const CLASS_NAME: &str = "TimeTrackerV4ToastWindow";
const WM_TOAST_SHOW: u32 = WM_APP + 41;
const WM_TOAST_HIDE: u32 = WM_APP + 42;
const TIMER_ID: usize = 1;
/// 自动关闭时间（毫秒）。
const TOAST_DURATION_MS: u32 = 3000;
const BODY_WEIGHT: u32 = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RectI {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

/// 以 96 DPI 为基准的尺寸，按当前 DPI 缩放。
#[derive(Clone, Copy, Debug)]
struct Metrics {
    scale: f32,
    width: i32,
    margin: i32,
    pad_x: i32,
    pad_top: i32,
    pad_bottom: i32,
    gap: i32,
    accent: i32,
    border: i32,
    title_px: i32,
    body_px: i32,
    min_h: i32,
    max_h: i32,
}

impl Metrics {
    fn new(scale: f32) -> Self {
        let s = if scale.is_finite() && scale > 0.0 { scale.clamp(0.5, 4.0) } else { 1.0 };
        let px = |v: f32| -> i32 { (v * s).round() as i32 };
        Self {
            scale: s,
            width: px(360.0),
            margin: px(24.0),
            pad_x: px(18.0),
            pad_top: px(14.0),
            pad_bottom: px(14.0),
            gap: px(6.0),
            accent: px(3.0).max(1),
            border: px(1.0).max(1),
            title_px: px(15.0).max(10),
            body_px: px(14.0).max(10),
            min_h: px(76.0).max(24),
            max_h: px(240.0).max(48),
        }
    }
}

/// 小窗宽度：目标宽度，但不超出工作区（左右各留 margin）。
fn toast_width(work_w: i32, desired_w: i32, margin: i32) -> i32 {
    if work_w <= 0 || desired_w <= 0 {
        return 0;
    }
    desired_w.min((work_w - 2 * margin.max(0)).max(1)).max(1)
}

/// 由测量出的标题/正文高度计算小窗总高；标题与正文都为空时不计间距。
fn content_height(pad_top: i32, title_h: i32, gap: i32, body_h: i32, pad_bottom: i32, min_h: i32, max_h: i32) -> i32 {
    let title_h = title_h.max(0);
    let body_h = body_h.max(0);
    let gap = if title_h > 0 && body_h > 0 { gap.max(0) } else { 0 };
    let raw = pad_top.max(0) + title_h + gap + body_h + pad_bottom.max(0);
    raw.clamp(min_h, max_h.max(min_h))
}

/// 放到工作区右下角（距右/下边缘 margin）；工作区过小时贴住左上并收窄，不越界。
fn place_toast(work: RectI, width: i32, height: i32, margin: i32) -> Option<RectI> {
    if work.w <= 0 || work.h <= 0 || width <= 0 || height <= 0 {
        return None;
    }
    let w = width.min(work.w);
    let h = height.min(work.h);
    let m = margin.max(0);
    let x = work.x + (work.w - w - m).max(0);
    let y = work.y + (work.h - h - m).max(0);
    Some(RectI { x, y, w, h })
}

/// 去掉内嵌 NUL，避免 GDI 文本函数提前截断或异常。
fn clean(text: &str) -> String {
    text.chars().map(|c| if c == '\0' { ' ' } else { c }).collect()
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn colorref(rgb: (u8, u8, u8)) -> COLORREF {
    COLORREF(rgb.0 as u32 | ((rgb.1 as u32) << 8) | ((rgb.2 as u32) << 16))
}

/// 调用方（`tray::notify`）的请求；在互斥锁下排队，窗口线程处理后回传是否已显示。
struct Pending {
    id: u64,
    title: String,
    body: String,
    reply: mpsc::SyncSender<bool>,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static PENDING: Mutex<VecDeque<Pending>> = Mutex::new(VecDeque::new());
static TOAST_CTL: Mutex<Option<ToastCtl>> = Mutex::new(None);

#[derive(Clone, Copy)]
struct ToastCtl {
    raw: isize,
}

#[derive(Clone)]
struct ToastView {
    title: String,
    body: String,
    visible: bool,
    metrics: Metrics,
    width: i32,
    height: i32,
    title_h: i32,
    body_h: i32,
    gap: i32,
}

impl ToastView {
    fn new(scale: f32) -> Self {
        Self {
            title: String::new(),
            body: String::new(),
            visible: false,
            metrics: Metrics::new(scale),
            width: 0,
            height: 0,
            title_h: 0,
            body_h: 0,
            gap: 0,
        }
    }
}

thread_local! {
    static VIEW: RefCell<Option<ToastView>> = const { RefCell::new(None) };
}

/// 供 `tray::notify` 调用：让降级 toast 显示 title/body。成功送到窗口并完成显示返回 true。
pub fn show(title: &str, body: &str) -> bool {
    let mut guard = lock(&TOAST_CTL);
    let raw = match guard.as_ref() {
        Some(ctl) if ctl.raw != 0 => ctl.raw,
        _ => {
            let (ready_tx, ready_rx) = mpsc::sync_channel::<isize>(1);
            let spawned = std::thread::Builder::new()
                .name("time-tracker-toast".into())
                .spawn(move || toast_thread(ready_tx));
            if spawned.is_err() {
                return false;
            }
            match ready_rx.recv_timeout(Duration::from_millis(3000)) {
                Ok(raw) if raw != 0 => {
                    *guard = Some(ToastCtl { raw });
                    raw
                }
                _ => return false,
            }
        }
    };
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (reply_tx, reply_rx) = mpsc::sync_channel::<bool>(1);
    lock(&PENDING).push_back(Pending {
        id,
        title: title.to_owned(),
        body: body.to_owned(),
        reply: reply_tx,
    });
    let hwnd = HWND(raw as *mut c_void);
    if unsafe { PostMessageW(Some(hwnd), WM_TOAST_SHOW, WPARAM(0), LPARAM(0)) }.is_err() {
        let mut q = lock(&PENDING);
        if q.back().map(|p| p.id == id).unwrap_or(false) {
            q.pop_back();
        }
        drop(q);
        if guard.as_ref().map(|c| c.raw == raw).unwrap_or(false) {
            *guard = None;
        }
        return false;
    }
    match reply_rx.recv_timeout(Duration::from_millis(1500)) {
        Ok(ok) => ok,
        Err(_) => false,
    }
}

/// 立即收起当前 toast（若线程尚未创建则什么也不做）。
pub fn dismiss() {
    let guard = lock(&TOAST_CTL);
    if let Some(ctl) = guard.as_ref() {
        if ctl.raw != 0 {
            let hwnd = HWND(ctl.raw as *mut c_void);
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_TOAST_HIDE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

/// 独立消息线程：创建隐藏的 owner 窗口并泵送消息，所有窗口操作只在该线程。
fn toast_thread(ready: mpsc::SyncSender<isize>) {
    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else {
            let _ = ready.send(0);
            return;
        };
        let class_w = wide(CLASS_NAME);
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.style = WNDCLASS_STYLES(0);
        wc.lpfnWndProc = Some(toast_wnd_proc);
        wc.hInstance = HINSTANCE(hinst.0);
        wc.hCursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        wc.lpszClassName = PCWSTR(class_w.as_ptr());
        let _ = RegisterClassW(&wc);
        let title_w = wide("Time Tracker");
        let window = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            PCWSTR(class_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            WS_POPUP,
            0,
            0,
            320,
            80,
            None,
            None,
            Some(HINSTANCE(hinst.0)),
            None,
        );
        let hwnd = match window {
            Ok(h) => h,
            Err(_) => {
                let _ = ready.send(0);
                return;
            }
        };
        let scale = detect_scale();
        VIEW.with(|v| {
            *v.borrow_mut() = Some(ToastView::new(scale));
        });
        if ready.send(hwnd.0 as isize).is_err() {
            let _ = DestroyWindow(hwnd);
            return;
        }
        let mut msg: windows::Win32::UI::WindowsAndMessaging::MSG = std::mem::zeroed();
        loop {
            let r = GetMessageW(&mut msg, None, 0, 0);
            if r.0 <= 0 {
                break;
            }
            let _ = TranslateMessage(&msg);
            let _ = DispatchMessageW(&msg);
        }
    }
}

unsafe fn detect_scale() -> f32 {
    unsafe {
        let hdc = GetDC(None);
        if hdc.0.is_null() {
            return 1.0;
        }
        let dpi = GetDeviceCaps(Some(hdc), LOGPIXELSY);
        let _ = ReleaseDC(None, hdc);
        if dpi >= 96 { (dpi as f32 / 96.0).clamp(1.0, 3.0) } else { 1.0 }
    }
}

/// 当前显示器工作区（避开任务栏）；失败时退回主屏整屏矩形。
unsafe fn work_area() -> RectI {
    unsafe {
        let mut rc = RECT::default();
        let spi = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut rc as *mut RECT as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        if spi.is_ok() && rc.right > rc.left && rc.bottom > rc.top {
            return RectI { x: rc.left, y: rc.top, w: rc.right - rc.left, h: rc.bottom - rc.top };
        }
        RectI { x: 0, y: 0, w: GetSystemMetrics(SM_CXSCREEN), h: GetSystemMetrics(SM_CYSCREEN) }
    }
}

unsafe fn make_font(px: i32, weight: u32) -> HFONT {
    unsafe {
        let face = wide("Microsoft YaHei UI");
        CreateFontW(
            -px.max(1),
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            FF_DONTCARE.0 as u32,
            PCWSTR(face.as_ptr()),
        )
    }
}

/// 用给定字号测量文本高度并释放临时字体。
unsafe fn measure_text(hdc: HDC, text: &str, width: i32, font: HFONT, flags: DRAW_TEXT_FORMAT) -> i32 {
    unsafe {
        let obj = if font.0.is_null() { GetStockObject(DEFAULT_GUI_FONT) } else { HGDIOBJ(font.0) };
        let old = SelectObject(hdc, obj);
        let mut buf: Vec<u16> = text.encode_utf16().collect();
        let mut rc = RECT { left: 0, top: 0, right: width, bottom: 0 };
        if !text.is_empty() && width > 0 {
            let _ = DrawTextW(hdc, &mut buf, &mut rc, flags | DT_CALCRECT | DT_NOPREFIX);
        }
        let _ = SelectObject(hdc, old);
        if !font.0.is_null() {
            let _ = DeleteObject(HGDIOBJ(font.0));
        }
        (rc.bottom - rc.top).max(0)
    }
}

/// 只允许在 toast 线程调用：测量、定位、重置计时器并显示（不激活）。
unsafe fn show_now(hwnd: HWND, title: &str, body: &str) -> bool {
    unsafe {
        let title = clean(title);
        let body = clean(body);
        let scale = VIEW.with(|v| v.borrow().as_ref().map(|s| s.metrics.scale).unwrap_or(1.0));
        let m = Metrics::new(scale);
        let work = work_area();
        let width = toast_width(work.w, m.width, m.margin);
        if width <= 0 {
            return false;
        }
        let inner = width - m.border * 2 - m.accent - m.pad_x * 2;
        if inner <= 0 {
            return false;
        }
        let hdc = GetDC(None);
        if hdc.0.is_null() {
            return false;
        }
        let title_font = make_font(m.title_px, FW_SEMIBOLD.0);
        let body_font = make_font(m.body_px, BODY_WEIGHT);
        let title_h = measure_text(hdc, &title, inner, title_font, DT_SINGLELINE);
        let body_h = measure_text(hdc, &body, inner, body_font, DT_WORDBREAK | DT_EDITCONTROL);
        let _ = ReleaseDC(None, hdc);
        let height = content_height(m.pad_top, title_h, m.gap, body_h, m.pad_bottom, m.min_h, m.max_h);
        let Some(rect) = place_toast(work, width, height, m.margin) else {
            return false;
        };
        let gap = if title_h > 0 && body_h > 0 { m.gap } else { 0 };
        VIEW.with(|v| {
            if let Some(st) = v.borrow_mut().as_mut() {
                st.title = title;
                st.body = body;
                st.metrics = m;
                st.width = rect.w;
                st.height = rect.h;
                st.title_h = title_h;
                st.body_h = body_h;
                st.gap = gap;
            }
        });
        let _ = KillTimer(Some(hwnd), TIMER_ID);
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        if SetWindowPos(hwnd, Some(HWND_TOPMOST), rect.x, rect.y, rect.w, rect.h, flags).is_err() {
            let _ = ShowWindow(hwnd, SW_HIDE);
            VIEW.with(|v| {
                if let Some(st) = v.borrow_mut().as_mut() {
                    st.visible = false;
                }
            });
            return false;
        }
        if SetTimer(Some(hwnd), TIMER_ID, TOAST_DURATION_MS, None) == 0 {
            let _ = ShowWindow(hwnd, SW_HIDE);
            VIEW.with(|v| {
                if let Some(st) = v.borrow_mut().as_mut() {
                    st.visible = false;
                }
            });
            return false;
        }
        VIEW.with(|v| {
            if let Some(st) = v.borrow_mut().as_mut() {
                st.visible = true;
            }
        });
        let _ = InvalidateRect(Some(hwnd), None, false);
        let _ = UpdateWindow(hwnd);
        true
    }
}

unsafe fn hide_now(hwnd: HWND) {
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER_ID);
        let _ = ShowWindow(hwnd, SW_HIDE);
        VIEW.with(|v| {
            if let Some(st) = v.borrow_mut().as_mut() {
                st.visible = false;
            }
        });
    }
}

unsafe fn handle_show(hwnd: HWND) {
    let req = lock(&PENDING).pop_front();
    let Some(req) = req else { return };
    let ok = unsafe { show_now(hwnd, &req.title, &req.body) };
    let _ = req.reply.send(ok);
}

/// 填充背景、边框、左侧主题色条与标题/正文（标题粗体，正文弱化色，自动换行）。
unsafe fn paint_client(hdc: HDC, st: &ToastView) {
    unsafe {
        let w = st.width;
        let h = st.height;
        if w <= 0 || h <= 0 {
            return;
        }
        let pal = crate::theme::palette();
        let m = st.metrics;
        let bg = CreateSolidBrush(colorref(pal.panel));
        let edge = CreateSolidBrush(colorref(pal.brand_edge));
        let accent = CreateSolidBrush(colorref(pal.brand));
        let full = RECT { left: 0, top: 0, right: w, bottom: h };
        let _ = FillRect(hdc, &full, bg);
        let b = m.border.min(w).min(h);
        if b > 0 {
            let strips = [
                RECT { left: 0, top: 0, right: w, bottom: b },
                RECT { left: 0, top: h - b, right: w, bottom: h },
                RECT { left: 0, top: 0, right: b, bottom: h },
                RECT { left: w - b, top: 0, right: w, bottom: h },
            ];
            for strip in &strips {
                let _ = FillRect(hdc, strip, edge);
            }
        }
        let ax = b;
        let accent_w = m.accent.min((w - b * 2).max(0));
        if accent_w > 0 && h > b * 2 {
            let strip = RECT { left: ax, top: b, right: ax + accent_w, bottom: h - b };
            let _ = FillRect(hdc, &strip, accent);
        }
        let _ = DeleteObject(HGDIOBJ(bg.0));
        let _ = DeleteObject(HGDIOBJ(edge.0));
        let _ = DeleteObject(HGDIOBJ(accent.0));
        let text_left = b + accent_w + m.pad_x;
        let text_right = w - m.pad_x;
        if text_right <= text_left {
            return;
        }
        let _ = SetBkMode(hdc, TRANSPARENT);
        let mut top = m.pad_top;
        if !st.title.is_empty() && st.title_h > 0 {
            let font = make_font(m.title_px, FW_SEMIBOLD.0);
            let obj = if font.0.is_null() { GetStockObject(DEFAULT_GUI_FONT) } else { HGDIOBJ(font.0) };
            let old_font = SelectObject(hdc, obj);
            let old_color = SetTextColor(hdc, colorref(pal.text));
            let mut buf: Vec<u16> = st.title.encode_utf16().collect();
            let mut rc = RECT { left: text_left, top, right: text_right, bottom: top + st.title_h };
            let flags = DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX;
            let _ = DrawTextW(hdc, &mut buf, &mut rc, flags);
            let _ = SetTextColor(hdc, old_color);
            let _ = SelectObject(hdc, old_font);
            if !font.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(font.0));
            }
            top += st.title_h + st.gap;
        }
        let bottom = (h - m.pad_bottom).max(top);
        if !st.body.is_empty() && st.body_h > 0 && bottom > top {
            let font = make_font(m.body_px, BODY_WEIGHT);
            let obj = if font.0.is_null() { GetStockObject(DEFAULT_GUI_FONT) } else { HGDIOBJ(font.0) };
            let old_font = SelectObject(hdc, obj);
            let old_color = SetTextColor(hdc, colorref(pal.muted));
            let mut buf: Vec<u16> = st.body.encode_utf16().collect();
            let mut rc = RECT { left: text_left, top, right: text_right, bottom };
            let flags = DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS | DT_NOPREFIX;
            let _ = DrawTextW(hdc, &mut buf, &mut rc, flags);
            let _ = SetTextColor(hdc, old_color);
            let _ = SelectObject(hdc, old_font);
            if !font.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(font.0));
            }
        }
    }
}

unsafe fn paint(hwnd: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        if !hdc.0.is_null() {
            let st = VIEW.with(|v| v.borrow().clone());
            if let Some(st) = st {
                if st.visible {
                    paint_client(hdc, &st);
                }
            }
            let _ = EndPaint(hwnd, &ps);
        }
    }
}

unsafe extern "system" fn toast_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                paint(hwnd);
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                hide_now(hwnd);
                return LRESULT(0);
            }
            WM_TIMER if wparam.0 == TIMER_ID => {
                hide_now(hwnd);
                return LRESULT(0);
            }
            WM_TOAST_SHOW => {
                handle_show(hwnd);
                return LRESULT(0);
            }
            WM_TOAST_HIDE => {
                hide_now(hwnd);
                return LRESULT(0);
            }
            WM_DESTROY => {
                hide_now(hwnd);
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_at_bottom_right_with_margin() {
        let work = RectI { x: 0, y: 0, w: 1920, h: 1040 };
        assert_eq!(place_toast(work, 360, 96, 24), Some(RectI { x: 1536, y: 920, w: 360, h: 96 }));
    }

    #[test]
    fn keeps_work_area_origin_on_secondary_monitor() {
        let work = RectI { x: 1920, y: -100, w: 1280, h: 960 };
        assert_eq!(place_toast(work, 360, 96, 24), Some(RectI { x: 2816, y: 740, w: 360, h: 96 }));
    }

    #[test]
    fn clamps_to_small_or_offset_work_area() {
        let work = RectI { x: 10, y: 20, w: 200, h: 60 };
        assert_eq!(place_toast(work, 360, 96, 24), Some(RectI { x: 10, y: 20, w: 200, h: 60 }));
        let narrow = RectI { x: 0, y: 0, w: 300, h: 200 };
        assert_eq!(place_toast(narrow, 360, 96, 24), Some(RectI { x: 0, y: 80, w: 300, h: 96 }));
    }

    #[test]
    fn rejects_degenerate_layout() {
        let work = RectI { x: 0, y: 0, w: 1920, h: 1040 };
        assert_eq!(place_toast(RectI { w: 0, h: 0, ..work }, 360, 96, 24), None);
        assert_eq!(place_toast(work, 0, 96, 24), None);
        assert_eq!(place_toast(work, 360, -1, 24), None);
        assert_eq!(toast_width(0, 360, 24), 0);
        assert_eq!(toast_width(1920, 0, 24), 0);
    }

    #[test]
    fn width_fits_work_area() {
        assert_eq!(toast_width(1920, 360, 24), 360);
        assert_eq!(toast_width(300, 360, 24), 252);
        assert_eq!(toast_width(40, 360, 24), 1);
    }

    #[test]
    fn height_adds_padding_and_gap_only_when_both_lines_exist() {
        assert_eq!(content_height(14, 20, 6, 34, 14, 76, 240), 88);
        assert_eq!(content_height(14, 0, 6, 34, 14, 76, 240), 76);
        assert_eq!(content_height(14, 20, 6, 0, 14, 76, 240), 76);
        assert_eq!(content_height(14, 20, 6, 500, 14, 76, 240), 240);
    }

    #[test]
    fn metrics_scale_with_dpi_and_sanitize_input() {
        let normal = Metrics::new(1.0);
        assert_eq!((normal.width, normal.margin, normal.pad_x, normal.title_px, normal.body_px), (360, 24, 18, 15, 14));
        let large = Metrics::new(1.5);
        assert_eq!((large.width, large.margin, large.pad_x, large.title_px, large.body_px), (540, 36, 27, 23, 21));
        let fallback = Metrics::new(f32::NAN);
        assert_eq!((fallback.width, fallback.pad_x), (360, 18));
        assert_eq!(clean("a\0b"), "a b");
    }

    /// 手动冒烟（需要交互式桌面）：真实显示、样式、右下角定位、3 秒自动关闭、点击/dismiss 关闭。
    /// 运行：cargo test tray::toast::tests::win32_toast_smoke -- --ignored --nocapture
    #[test]
    #[ignore = "需要交互式 Windows 桌面"]
    fn win32_toast_smoke() {
        use windows::Win32::UI::WindowsAndMessaging::{
            FindWindowW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, IsWindowVisible,
            GWL_EXSTYLE, GWL_STYLE, WS_VISIBLE,
        };
        let before_fg = unsafe { GetForegroundWindow() };
        // 集成路径：托盘未启动 / NIM_ADD 失败（TRAY_HWND 为空）时，从后台线程 notify 应降级并返回 true。
        let notified = std::thread::spawn(|| {
            crate::tray::notify("Time Tracker · 托盘降级", "从后台线程调用 notify，应走自绘 toast")
        })
        .join()
        .expect("notify 线程不应 panic");
        assert!(notified, "托盘不可用时 notify 应降级显示 toast 并返回 true");
        let class_w0 = wide(CLASS_NAME);
        let hwnd0 = unsafe { FindWindowW(PCWSTR(class_w0.as_ptr()), PCWSTR::null()) }.expect("找不到 toast 窗口");
        let visible0 = || unsafe { IsWindowVisible(hwnd0).as_bool() };
        assert!(visible0(), "notify 降级后窗口应可见");
        let mut seen0 = false;
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if visible0() {
                seen0 = true;
                break;
            }
        }
        assert!(seen0, "notify 降级后应弹出窗口");
        crate::tray::remove();
        let mut hidden0 = false;
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if !visible0() {
                hidden0 = true;
                break;
            }
        }
        assert!(hidden0, "tray::remove 应收起 toast");
        assert!(show("Time Tracker · 冒烟测试", "正文第一行\n正文第二行，检查换行与右下角定位。"), "toast::show 返回 false");
        let class_w = wide(CLASS_NAME);
        let hwnd = unsafe { FindWindowW(PCWSTR(class_w.as_ptr()), PCWSTR::null()) }.expect("找不到 toast 窗口");
        let visible = || unsafe { IsWindowVisible(hwnd).as_bool() };
        let style = || unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 };
        let ex = || unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 };
        assert!(visible(), "显示后窗口应可见");
        assert_ne!(style() & WS_VISIBLE.0, 0, "应带 WS_VISIBLE");
        let want_ex = (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST).0;
        assert_eq!(ex() & want_ex, want_ex, "exstyle={:#x}", ex());
        assert_ne!(style() & WS_POPUP.0, 0, "应带 WS_POPUP");
        let after_fg = unsafe { GetForegroundWindow() };
        assert_ne!(after_fg, hwnd, "toast 不应成为前台窗口");
        let m = Metrics::new(unsafe { detect_scale() });
        let work = unsafe { work_area() };
        let mut rc = RECT::default();
        unsafe { GetWindowRect(hwnd, &mut rc) }.expect("GetWindowRect");
        assert_eq!(rc.right - rc.left, m.width, "宽度应按 DPI 缩放");
        assert_eq!(work.x + work.w - rc.right, m.margin, "应贴工作区右边距");
        assert_eq!(work.y + work.h - rc.bottom, m.margin, "应贴工作区下边距");
        let h = rc.bottom - rc.top;
        assert!(h >= m.min_h && h <= m.max_h, "高度 {} 应在 [{}, {}]", h, m.min_h, m.max_h);
        std::thread::sleep(std::time::Duration::from_millis(2200));
        assert!(visible(), "2.2 秒时不应提前关闭");
        std::thread::sleep(std::time::Duration::from_millis(1400));
        assert!(!visible(), "3 秒计时器后应自动隐藏");
        assert!(show("第二次", "点击应立即关闭"), "第二次 show 失败");
        assert!(visible(), "第二次显示后应可见");
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_LBUTTONDOWN, WPARAM(1), LPARAM(0));
        }
        let mut hidden = false;
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if !visible() {
                hidden = true;
                break;
            }
        }
        assert!(hidden, "左键点击后应关闭");
        assert!(show("第三次", "dismiss 收起"), "第三次 show 失败");
        assert!(visible(), "第三次显示后应可见");
        dismiss();
        let mut hidden = false;
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if !visible() {
                hidden = true;
                break;
            }
        }
        assert!(hidden, "dismiss 后应收起");
        let final_fg = unsafe { GetForegroundWindow() };
        if before_fg == after_fg {
            assert_eq!(final_fg, before_fg, "toast 不应改变前台窗口");
        } else {
            assert_ne!(final_fg, hwnd, "toast 不应成为前台窗口");
        }
    }
}
