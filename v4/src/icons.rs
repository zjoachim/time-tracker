//! 从 exe 提取图标并全局缓存为 32bpp BGRA 像素（Win32 Shell → ExtractIconEx → GDI DIB）。
//!
//! 对应 v3 的 icons.py：
//! 1. 先用 Shell 的 SHGetFileInfoW 取大图标；
//! 2. 失败再用 ExtractIconExW 兜底；
//! 3. DrawIconEx 画进自上而下（biHeight 为负）的 32bpp DIB，读回像素；
//! 4. 老式图标若 alpha 全 0，则按 RGB 是否为黑色补出 0/255 的 alpha。
//!
//! 结果（含失败 None）按 (app_name.to_lowercase(), size) 缓存在全局
//! Mutex<HashMap<..>> 中，命中时返回同一个 Arc。

use std::collections::HashMap;
use std::path::Path;
use std::ptr;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use windows::core::PCWSTR;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{
    ExtractIconExW, SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, DrawIconEx, HICON, DI_NORMAL};

/// 提取出的图标像素：自上而下 32bpp BGRA（直通 alpha）。
#[derive(Clone)]
pub struct IconBuf {
    pub size: u32,
    pub bgra: Vec<u8>,
}

/// 缓存键含来源路径：同一应用先从裸文件名解析失败后，后续拿到完整 exe 路径可重新提取，
/// 不会把失败结果永久钉在应用名上；同一路径重复查询（包括失败）仍复用缓存。
type CacheKey = (String, String, u32);
type Cache = HashMap<CacheKey, Option<Arc<IconBuf>>>;

static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();

fn cache() -> &'static Mutex<Cache> {
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 锁中毒时继续使用内部数据，避免图标查询把整个 UI 线程带崩。
fn cache_guard() -> MutexGuard<'static, Cache> {
    match cache().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// 取 (app_name, size) 的图标；结果（包括失败）全局缓存，命中返回同一个 Arc。
///
/// 路径选择：exe_path 是已存在的文件则用 exe_path；否则把 app_name
/// 交给 Shell/ExtractIconEx（它们能解析系统路径，解析不到则返回 None）。
pub fn get(app_name: &str, exe_path: &str, size: u32) -> Option<Arc<IconBuf>> {
    let key = (app_name.to_lowercase(), exe_path.to_lowercase(), size);
    let cached = cache_guard().get(&key).cloned();
    if let Some(found) = cached {
        return found;
    }

    let icon = source(app_name, exe_path).and_then(|path| extract(&path, size));
    let arc = icon.map(Arc::new);
    cache_guard().insert(key, arc.clone());
    arc
}

/// 选出实际传给 Shell/ExtractIconEx 的路径/名称。
fn source(app_name: &str, exe_path: &str) -> Option<String> {
    if !exe_path.is_empty() && Path::new(exe_path).is_file() {
        return Some(exe_path.to_string());
    }
    // 旧库只存了裸文件名（如 msedge.exe）：先向同名运行进程要完整路径，再交给 Shell 提取。
    let candidate = if !exe_path.is_empty() { exe_path } else { app_name };
    if let Some(file_name) = Path::new(candidate).file_name().and_then(|s| s.to_str()) {
        if let Some(full) = crate::win::running_exe_path_by_name(file_name) {
            return Some(full);
        }
    }
    if app_name.is_empty() {
        return None;
    }
    // app_name 可能本身是路径，也可能只是 exe 名；都原样交给系统解析。
    Some(app_name.to_string())
}

fn wide(s: &str) -> Option<Vec<u16>> {
    let mut out: Vec<u16> = s.encode_utf16().collect();
    out.push(0);
    Some(out)
}

/// 在单个线程上成对初始化/反初始化 COM（STA）；线程已以其他套间初始化时不复位。
struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn acquire() -> Self {
        // SAFETY: pvReserved 传空指针；返回值只看是否为成功 HRESULT。
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self {
            should_uninit: hr.is_ok(),
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

/// 先 Shell，再 ExtractIconEx；均失败返回 None。
fn extract(path: &str, size: u32) -> Option<IconBuf> {
    let path_w = wide(path)?;
    let _com = ComGuard::acquire();
    via_shell(&path_w, size).or_else(|| via_extract(&path_w, size))
}

/// SHGetFileInfoW 取大图标（要求 COM 已初始化）。
fn via_shell(path_w: &[u16], size: u32) -> Option<IconBuf> {
    unsafe {
        let mut info = SHFILEINFOW::default();
        let got = SHGetFileInfoW(
            PCWSTR(path_w.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut info as *mut SHFILEINFOW),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if got == 0 || info.hIcon.0.is_null() {
            return None;
        }
        let result = hicon_to_buf(info.hIcon, size);
        let _ = DestroyIcon(info.hIcon);
        result
    }
}

/// ExtractIconExW 兜底提取首图标。
fn via_extract(path_w: &[u16], size: u32) -> Option<IconBuf> {
    unsafe {
        let mut large = HICON::default();
        let mut small = HICON::default();
        let count = ExtractIconExW(
            PCWSTR(path_w.as_ptr()),
            0,
            Some(&mut large as *mut HICON),
            Some(&mut small as *mut HICON),
            1,
        );
        let handle = if !large.0.is_null() { large } else { small };
        let result = if count == 0 || handle.0.is_null() {
            None
        } else {
            hicon_to_buf(handle, size)
        };
        // 无论转换成功与否都释放系统分配的图标句柄。
        if !large.0.is_null() {
            let _ = DestroyIcon(large);
        }
        if !small.0.is_null() && small.0 != large.0 {
            let _ = DestroyIcon(small);
        }
        result
    }
}

/// 把 HICON 画进 size×size 的 32bpp 自上而下 DIB 并读出 BGRA。
fn hicon_to_buf(hicon: HICON, size: u32) -> Option<IconBuf> {
    if hicon.0.is_null() || size == 0 || size > i32::MAX as u32 {
        return None;
    }
    let px = size as usize;
    let len = px.checked_mul(px)?.checked_mul(4)?;

    unsafe {
        let screen = GetDC(None);
        if screen.0.is_null() {
            return None;
        }
        let mem = CreateCompatibleDC(Some(screen));
        if mem.0.is_null() {
            let _ = ReleaseDC(None, screen);
            return None;
        }

        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = size as i32;
        bmi.bmiHeader.biHeight = -(size as i32); // 负高度 = 自上而下，与 UI 像素顺序一致
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB.0;

        let mut bits: *mut core::ffi::c_void = ptr::null_mut();
        let dib = match CreateDIBSection(Some(mem), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(bitmap) if !bitmap.0.is_null() && !bits.is_null() => bitmap,
            Ok(bitmap) => {
                if !bitmap.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(bitmap.0));
                }
                let _ = DeleteDC(mem);
                let _ = ReleaseDC(None, screen);
                return None;
            }
            Err(_) => {
                let _ = DeleteDC(mem);
                let _ = ReleaseDC(None, screen);
                return None;
            }
        };

        let old = SelectObject(mem, HGDIOBJ(dib.0));
        let select_failed = old.0.is_null() || old.0 as isize == -1;
        if select_failed {
            let _ = DeleteObject(HGDIOBJ(dib.0));
            let _ = DeleteDC(mem);
            let _ = ReleaseDC(None, screen);
            return None;
        }

        let drawn = DrawIconEx(
            mem,
            0,
            0,
            hicon,
            size as i32,
            size as i32,
            0,
            None,
            DI_NORMAL,
        );

        let mut bgra = vec![0u8; len];
        let ok = drawn.is_ok();
        if ok {
            ptr::copy_nonoverlapping(bits as *const u8, bgra.as_mut_ptr(), len);
        }

        // 先把旧 GDI 对象选回，再删 DIB；最后释放 DC。
        let _ = SelectObject(mem, old);
        let _ = DeleteObject(HGDIOBJ(dib.0));
        let _ = DeleteDC(mem);
        let _ = ReleaseDC(None, screen);

        if !ok {
            return None;
        }

        // 老式图标没有 alpha 通道：全 0 alpha 时按黑色抠图补 alpha。
        if bgra.chunks_exact(4).all(|p| p[3] == 0) {
            for p in bgra.chunks_exact_mut(4) {
                p[3] = if p[0] == 0 && p[1] == 0 && p[2] == 0 {
                    0
                } else {
                    255
                };
            }
        }
        Some(IconBuf { size, bgra })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL_EXE: &str = "C:/Windows/explorer.exe";

    #[test]
    fn extracts_real_system_exe_icon() {
        let icon = get("__tt_test_real_exe__", REAL_EXE, 16).expect("extract 16px icon");
        assert_eq!(icon.size, 16);
        assert_eq!(icon.bgra.len(), 16 * 16 * 4);
        assert!(icon.bgra.chunks_exact(4).any(|p| p[3] != 0), "expected nonzero alpha");
        assert!(icon.bgra.iter().any(|&v| v != 0), "expected nonzero pixel");
    }

    #[test]
    fn caches_same_arc_and_lowercases_key() {
        let a = get("__tt_test_cache__", REAL_EXE, 16).expect("first extract");
        let b = get("__TT_TEST_CACHE__", REAL_EXE, 16).expect("cached extract");
        assert!(Arc::ptr_eq(&a, &b), "same Arc expected for lowercased key");
    }

    #[test]
    fn failure_for_bare_name_does_not_poison_later_full_path() {
        let name = "__tt_test_recover_icon__";
        // 先以系统解析不到的裸名查询：允许返回 None，但失败只缓存在该来源键下
        let _ = get(name, "__tt_missing_bare_name__.exe", 16);
        let full = get(name, REAL_EXE, 16).expect("full exe path must extract even after bare-name miss");
        let again = get(name, REAL_EXE, 16).expect("cached full path");
        assert!(Arc::ptr_eq(&full, &again));
        assert_eq!(full.size, 16);
    }

    #[test]
    fn missing_exe_returns_none_without_panic() {
        let missing = "C:/__tt_definitely_missing__/no_such_app_12345.exe";
        assert!(get("no_such_tt_app_987654321.exe", missing, 16).is_none());
        assert!(get("no_such_tt_app_987654321.exe", missing, 16).is_none());
    }
}
