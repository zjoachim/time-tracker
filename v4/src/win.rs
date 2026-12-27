//! Win32 薄封装：前台窗口、进程名、空闲检测、单实例互斥体。
//!
//! Time Tracker v4 的所有 Win32 身份串带 TimeTracker 前缀，与 v3 不共享任何句柄或窗口类。

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, FILETIME, HANDLE, HWND, LPARAM,
};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{
    CreateMutexW, GetExitCodeProcess, GetProcessTimes, OpenProcess, QueryFullProcessImageNameW,
    TerminateProcess, WaitForSingleObject, PROCESS_ACCESS_RIGHTS, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumChildWindows, EnumWindows, FindWindowW, FlashWindowEx, GetForegroundWindow,
    GetWindow, GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    MessageBoxW, SetForegroundWindow, ShowWindow, FLASHWINFO, FLASHW_ALL, GWL_EXSTYLE, GW_OWNER,
    MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, SW_RESTORE, SW_SHOW, WS_EX_TOOLWINDOW,
};

/// 用户可见标题（与 v3 逐字相同）。
pub const TITLE: &str = "程序使用时间追踪器";
/// 真实窗口标题：尾随一个空格，肉眼不可见，但 FindWindowW 精确匹配能区分开 v3。
pub const WINDOW_TITLE: &str = "程序使用时间追踪器 ";


const INSTANCE_MUTEX: &str = r"Local\TimeTracker_SingleInstance";
const STILL_ACTIVE_CODE: u32 = 259;
/// 同 exe 无窗口进程至少存活这么久才视为僵尸，避免误杀刚启动、尚未建窗口的实例。
const ZOMBIE_MIN_AGE_MS: u64 = 2_500;
/// 连续观察到“无窗口”至少这么久才确认。
const ZOMBIE_WINDOWLESS_CONFIRM_MS: u64 = 1_000;
const ZOMBIE_POLL_MS: u64 = 60;
/// 终止僵尸后等待互斥体释放并重新拿锁的上限。
const ZOMBIE_RELEASE_WAIT_MS: u64 = 1_500;
/// pid 文件写入时间不应早于进程创建时间超过此容差；否则疑为 PID 被复用，不杀。
const PID_FILE_CLOCK_SLACK_MS: u64 = 2_500;

/// 新进程自己持有的互斥体句柄故意不关闭，活到进程结束（HANDLE 没有 Drop）。
enum LockAttempt {
    Acquired(HANDLE),
    Exists,
    Failed,
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

unsafe fn try_acquire_mutex(name: &str) -> LockAttempt {
    let name_w = wide(name);
    match unsafe { CreateMutexW(None, true, PCWSTR(name_w.as_ptr())) } {
        Ok(h) => {
            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                let _ = unsafe { CloseHandle(h) };
                LockAttempt::Exists
            } else {
                LockAttempt::Acquired(h)
            }
        }
        Err(_) => LockAttempt::Failed,
    }
}

/// v4 当前生效数据目录的 pid 文件路径（复用 config，避免在 win.rs 里复制路径规则）。
fn v4_pid_path() -> Option<PathBuf> {
    let cfg = crate::config::Config::load();
    Some(crate::config::Paths::resolve(&cfg).pid)
}

/// 拿到命名互斥体返回 true；已有实例返回 false。
///
/// 失败分支会在返回前尝试安全接管：只有当 v4 pid 文件指向的进程仍存活、完整 exe 路径与当前一致、
/// 已存活足够久、确实没有任何顶层窗口、且 pid 文件早于进程启动的可疑情况被排除时，才终止它并重新拿锁。
/// 拿不到锁又无法确认僵尸时返回 false，由 `focus_existing` 负责唤出已有窗口或弹出“已在运行”提示。
pub fn acquire_single_instance() -> bool {
    let pid_path = v4_pid_path();
    match unsafe { try_acquire_mutex(INSTANCE_MUTEX) } {
        LockAttempt::Acquired(_held) => {
            if let Some(path) = pid_path.as_deref() {
                cleanup_stale_pid_on_primary(path);
            }
            true
        }
        // 保持原有行为：互斥体创建失败（而非已存在）时不阻塞启动。
        LockAttempt::Failed => true,
        LockAttempt::Exists => {
            if find_existing_window(pid_path.as_deref()).is_some() {
                return false;
            }
            if let Some(path) = pid_path.as_deref() {
                if try_take_over_zombie(INSTANCE_MUTEX, path) {
                    return true;
                }
            }
            false
        }
    }
}

/// 已经拿到互斥体时：清掉上一次异常退出留下的 pid 文件（内容非法、PID 已退出或不是同 exe）。
fn cleanup_stale_pid_on_primary(path: &Path) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let me = std::process::id();
    let stale = match parse_pid(&text) {
        None => true,
        Some(pid) if pid == me => true,
        Some(pid) => !process_alive(pid) || !is_same_exe(pid, &current_exe()),
    };
    if stale {
        let _ = std::fs::remove_file(path);
    }
}

/// 已有实例时把它的窗口唤出来：隐藏到托盘 / 最小化的恢复显示，并尝试置前；
/// 窗口未能出现在前台时用 FlashWindowEx 闪烁提示。找不到任何窗口时弹“Time Tracker 已在运行”，不静默退出。
pub fn focus_existing() {
    let pid_path = v4_pid_path();
    let Some(hwnd) = find_existing_window(pid_path.as_deref()) else {
        show_already_running_prompt();
        return;
    };
    let _ = focus_window(hwnd);
}

fn show_already_running_prompt() {
    let text = wide("Time Tracker 已在运行。\n\n没有找到可恢复的主窗口：它可能仍在启动，或在后台运行。\n请稍等片刻后重试；如果确认没有窗口，可在任务管理器中结束残留的 time-tracker.exe 后再重新打开。");
    let caption = wide("Time Tracker");
    unsafe {
        let _ = MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(caption.as_ptr()),
            MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST,
        );
    }
}

fn flash_window(hwnd: HWND) {
    let info = FLASHWINFO {
        cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
        hwnd,
        dwFlags: FLASHW_ALL,
        uCount: 3,
        dwTimeout: 0,
    };
    unsafe {
        let _ = FlashWindowEx(&info);
    }
}

fn window_in_front(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd).as_bool() && GetForegroundWindow() == hwnd }
}

/// 恢复隐藏到托盘或最小化的窗口并尝试前置；若最终没有出现在前台，用 FlashWindowEx 闪烁提示。
/// 返回 true 表示窗口已可见且成为前台窗口。
fn focus_window(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            // 对已隐藏（收进托盘）的窗口，仅 SW_RESTORE 不保证显示，先 SW_SHOW 再恢复。
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = ShowWindow(hwnd, SW_RESTORE);
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        if window_in_front(hwnd) {
            true
        } else {
            flash_window(hwnd);
            false
        }
    }
}

/// 找已有 v4 主窗口：先 FindWindowW 精确标题；再按 pid 文件 / 同 exe 进程枚举顶层窗口（含隐藏到托盘的窗口）。
fn find_existing_window(pid_path: Option<&Path>) -> Option<HWND> {
    unsafe {
        let title_w = wide(WINDOW_TITLE);
        if let Ok(hwnd) = FindWindowW(None, PCWSTR(title_w.as_ptr())) {
            if !hwnd.is_invalid() {
                return Some(hwnd);
            }
        }
    }
    let exe = current_exe();
    if let Some(path) = pid_path {
        if let Some(pid) = read_pid_file(path) {
            if pid != std::process::id() {
                if let Some(hwnd) = find_main_like_window(Some(pid), &exe) {
                    return Some(hwnd);
                }
            }
        }
    }
    find_main_like_window(None, &exe)
}

struct MainWindowCtx {
    target_pid: Option<u32>,
    exe_path: String,
    self_pid: u32,
    expected_title: Vec<u16>,
    exact: Option<HWND>,
    fallback: Option<HWND>,
}

unsafe extern "system" fn main_window_proc(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
    let ctx = unsafe { &mut *(lparam.0 as *mut MainWindowCtx) };
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == ctx.self_pid {
            return windows::core::BOOL(1);
        }
        if let Some(target) = ctx.target_pid {
            if pid != target {
                return windows::core::BOOL(1);
            }
        }
        // 只认无 owner、非工具窗口、有标题的顶层窗口；排除 toast 等辅助窗口和对话框。
        if GetWindow(hwnd, GW_OWNER).is_ok() {
            return windows::core::BOOL(1);
        }
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW.0 != 0 {
            return windows::core::BOOL(1);
        }
        let mut buf = [0u16; 256];
        let n = GetWindowTextW(hwnd, &mut buf);
        if n <= 0 {
            return windows::core::BOOL(1);
        }
        let title = &buf[..(n as usize).min(buf.len())];
        // 无论按 pid 还是全量扫描，都必须确认 exe 全路径与当前进程一致。
        if !is_same_exe(pid, &ctx.exe_path) {
            return windows::core::BOOL(1);
        }
        if title == ctx.expected_title.as_slice() {
            ctx.exact = Some(hwnd);
            return windows::core::BOOL(0);
        }
        if ctx.fallback.is_none() {
            ctx.fallback = Some(hwnd);
        }
    }
    windows::core::BOOL(1)
}

fn find_main_like_window(target_pid: Option<u32>, exe_path: &str) -> Option<HWND> {
    let mut ctx = MainWindowCtx {
        target_pid,
        exe_path: exe_path.to_owned(),
        self_pid: std::process::id(),
        expected_title: WINDOW_TITLE.encode_utf16().collect(),
        exact: None,
        fallback: None,
    };
    unsafe {
        let _ = EnumWindows(
            Some(main_window_proc),
            LPARAM(&mut ctx as *mut MainWindowCtx as isize),
        );
    }
    ctx.exact.or(ctx.fallback)
}

struct PidWindowCtx {
    pid: u32,
    found: bool,
}

unsafe extern "system" fn pid_window_proc(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
    let ctx = unsafe { &mut *(lparam.0 as *mut PidWindowCtx) };
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid != 0 && pid == ctx.pid {
        ctx.found = true;
        return windows::core::BOOL(0);
    }
    windows::core::BOOL(1)
}

/// 该 pid 是否拥有任何顶层窗口（包括隐藏/工具窗口）；用于避免把还有窗口的同 exe 进程当僵尸杀掉。
fn has_top_level_window(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let mut ctx = PidWindowCtx { pid, found: false };
    unsafe {
        let _ = EnumWindows(
            Some(pid_window_proc),
            LPARAM(&mut ctx as *mut PidWindowCtx as isize),
        );
    }
    ctx.found
}

fn parse_pid(text: &str) -> Option<u32> {
    let t = text.trim();
    if t.is_empty() || t.len() > 10 || !t.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let pid: u32 = t.parse().ok()?;
    (pid > 4).then_some(pid)
}

fn read_pid_file(path: &Path) -> Option<u32> {
    std::fs::read_to_string(path).ok().and_then(|s| parse_pid(&s))
}

fn normalize_exe_path(path: &str) -> String {
    let mut s = path.trim().replace('/', "\\").to_lowercase();
    let bytes = s.as_bytes();
    if bytes.len() > 4
        && bytes[0] == b'\\'
        && bytes[1] == b'\\'
        && (bytes[2] == b'?' || bytes[2] == b'.')
        && bytes[3] == b'\\'
    {
        s = s[4..].to_owned();
    }
    s
}

fn same_exe_path(a: &str, b: &str) -> bool {
    let (na, nb) = (normalize_exe_path(a), normalize_exe_path(b));
    !na.is_empty() && na == nb
}

/// pid 文件应晚于或接近进程创建时间；若文件明显更老，说明该 PID 很可能被复用，不能杀。
fn pid_file_age_plausible(file_age_ms: u64, process_age_ms: u64, slack_ms: u64) -> bool {
    file_age_ms <= process_age_ms.saturating_add(slack_ms)
}

/// 必须同时满足：进程已存活足够久 + 连续无窗口观察足够久。
fn zombie_ready(process_age_ms: u64, windowless_ms: u64, min_age_ms: u64, confirm_ms: u64) -> bool {
    process_age_ms >= min_age_ms && windowless_ms >= confirm_ms
}

fn filetime_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64
}

unsafe fn query_exe_full_path(handle: HANDLE) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
            .ok()?;
    }
    if len == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

fn process_exe_full_path(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let guard = OwnedHandle(handle);
        query_exe_full_path(guard.0)
    }
}

fn is_same_exe(pid: u32, exe_path: &str) -> bool {
    process_exe_full_path(pid)
        .map(|p| same_exe_path(&p, exe_path))
        .unwrap_or(false)
}

fn exit_code_of(handle: HANDLE) -> Option<u32> {
    let mut code = 0u32;
    unsafe {
        GetExitCodeProcess(handle, &mut code).ok()?;
    }
    Some(code)
}

fn process_alive(pid: u32) -> bool {
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let guard = OwnedHandle(handle);
        exit_code_of(guard.0) == Some(STILL_ACTIVE_CODE)
    }
}

fn process_age_ms(handle: HANDLE) -> Option<u64> {
    let mut creation = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let mut exit = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let mut kernel = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let mut user = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    unsafe {
        GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user).ok()?;
    }
    let created = filetime_u64(creation);
    if created == 0 {
        return None;
    }
    let now = filetime_u64(unsafe { GetSystemTimeAsFileTime() });
    Some(now.saturating_sub(created) / 10_000)
}

fn pid_file_age_ms(path: &Path) -> Option<u64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    match std::time::SystemTime::now().duration_since(modified) {
        Ok(age) => Some(age.as_millis().min(u64::MAX as u128) as u64),
        Err(_) => Some(0), // 修改时间在未来：按刚写入处理
    }
}

/// 以查询/终止/同步权限打开候选进程，并在同一个句柄上确认存活且完整 exe 路径一致（防 PID 复用）。
fn open_zombie_candidate(pid: u32, exe_path: &str) -> Option<OwnedHandle> {
    if pid <= 4 || pid == std::process::id() {
        return None;
    }
    let rights = PROCESS_ACCESS_RIGHTS(
        PROCESS_QUERY_LIMITED_INFORMATION.0 | PROCESS_TERMINATE.0 | PROCESS_SYNCHRONIZE.0,
    );
    unsafe {
        let handle = OpenProcess(rights, false, pid).ok()?;
        let guard = OwnedHandle(handle);
        if exit_code_of(handle) != Some(STILL_ACTIVE_CODE) {
            return None;
        }
        let path = query_exe_full_path(handle)?;
        if !same_exe_path(&path, exe_path) {
            return None;
        }
        Some(guard)
    }
}

fn wait_and_acquire_mutex(name: &str, wait_ms: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(wait_ms);
    loop {
        match unsafe { try_acquire_mutex(name) } {
            LockAttempt::Acquired(_held) => return true,
            LockAttempt::Failed => return false,
            LockAttempt::Exists => {}
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

fn try_take_over_zombie(mutex_name: &str, pid_path: &Path) -> bool {
    try_take_over_zombie_with(
        mutex_name,
        pid_path,
        ZOMBIE_MIN_AGE_MS,
        ZOMBIE_WINDOWLESS_CONFIRM_MS,
        ZOMBIE_RELEASE_WAIT_MS,
    )
}

/// 在有限时间内等待已有实例窗口出现；或确认同 exe、无窗口、年满且 pid 文件可信的僵尸后终止并重拿锁。
/// 原持锁进程若自行退出，也会在轮询中重新拿锁接管。无法安全确认时返回 false（由调用方提示用户）。
fn try_take_over_zombie_with(
    mutex_name: &str,
    pid_path: &Path,
    min_age_ms: u64,
    confirm_ms: u64,
    release_wait_ms: u64,
) -> bool {
    let me = std::process::id();
    let exe = current_exe();
    let started = Instant::now();
    let max_wait = Duration::from_millis(min_age_ms.saturating_add(confirm_ms).saturating_add(250));
    let mut candidate_pid: Option<u32> = None;
    let mut windowless_since: Option<Instant> = None;

    loop {
        if find_existing_window(Some(pid_path)).is_some() {
            return false;
        }
        let parsed = read_pid_file(pid_path);

        // 候选：pid 文件指向的进程存活、完整 exe 路径与当前一致、没有任何顶层窗口、且 pid 文件不是更早的残留。
        let mut candidate: Option<(u32, OwnedHandle)> = None;
        if let Some(pid) = parsed {
            if pid != me {
                if let Some(handle) = open_zombie_candidate(pid, &exe) {
                    let file_age = pid_file_age_ms(pid_path);
                    let proc_age = process_age_ms(handle.0);
                    if !has_top_level_window(pid) {
                        if let (Some(file_age), Some(proc_age)) = (file_age, proc_age) {
                            if pid_file_age_plausible(file_age, proc_age, PID_FILE_CLOCK_SLACK_MS) {
                                candidate = Some((pid, handle));
                            }
                        }
                    }
                }
            }
        }

        if let Some((pid, handle)) = candidate {
            if candidate_pid != Some(pid) {
                candidate_pid = Some(pid);
                windowless_since = Some(Instant::now());
            }
            let windowless_ms = windowless_since
                .map(|t| t.elapsed().as_millis().min(u64::MAX as u128) as u64)
                .unwrap_or(0);
            let proc_age_ms = process_age_ms(handle.0).unwrap_or(0);
            if zombie_ready(proc_age_ms, windowless_ms, min_age_ms, confirm_ms) {
                // 终止前双检：窗口可能刚出现，或 pid 文件已被真正的存活实例覆盖 / 移除。
                if find_existing_window(Some(pid_path)).is_some()
                    || has_top_level_window(pid)
                    || read_pid_file(pid_path) != Some(pid)
                {
                    return false;
                }
                let killed = unsafe { TerminateProcess(handle.0, 1) }.is_ok();
                if killed {
                    let _ = unsafe { WaitForSingleObject(handle.0, 1000) };
                }
                drop(handle);
                if !killed {
                    return false;
                }
                return wait_and_acquire_mutex(mutex_name, release_wait_ms);
            }
        } else {
            candidate_pid = None;
            windowless_since = None;
            // 只在解析出合法 PID 且确认进程已退出时清理陈旧 pid 文件；不碰半写入/缺失的文件。
            if let Some(pid) = parsed {
                if pid != me && !process_alive(pid) {
                    let _ = std::fs::remove_file(pid_path);
                }
            }
        }

        // 原持锁进程若已自行退出，互斥体已经释放：直接重新拿锁接管，不必杀任何进程。
        match unsafe { try_acquire_mutex(mutex_name) } {
            LockAttempt::Acquired(_held) => return true,
            LockAttempt::Failed => return false,
            LockAttempt::Exists => {}
        }
        if started.elapsed() >= max_wait {
            return false;
        }
        std::thread::sleep(Duration::from_millis(ZOMBIE_POLL_MS));
    }
}

struct UwpCtx {
    frame_pid: u32,
    /// 真实子进程：(文件名, 完整 exe 路径)
    found: Option<(String, String)>,
}

unsafe extern "system" fn uwp_child_proc(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
    let ctx = &mut *(lparam.0 as *mut UwpCtx);
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != 0 && pid != ctx.frame_pid {
            if let Some(path) = process_exe_path(pid) {
                if let Some(name) = exe_file_name(&path) {
                    if !name.eq_ignore_ascii_case("ApplicationFrameHost.exe") {
                        ctx.found = Some((name, path));
                        return windows::core::BOOL(0);
                    }
                }
            }
        }
    }
    windows::core::BOOL(1)
}

unsafe fn uwp_child_info(frame: HWND, frame_pid: u32) -> Option<(String, String)> {
    let mut ctx = UwpCtx { frame_pid, found: None };
    let _ = EnumChildWindows(
        Some(frame),
        Some(uwp_child_proc),
        LPARAM(&mut ctx as *mut UwpCtx as isize),
    );
    ctx.found
}

/// 查询进程的完整可执行文件路径（图标提取与入库都用它，不能只存文件名）。
pub fn process_exe_path(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        ok.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        if path.is_empty() { None } else { Some(path) }
    }
}

/// 旧数据库可能只存了裸 exe 文件名（历史版本 collect 时没有保留完整路径）。
/// 当同名进程当前正在运行，就通过 EnumProcesses + QueryFullProcessImageNameW 取回完整路径，
/// 用于立即恢复真实图标（不依赖 Probe/系统 App Paths 注册）。
pub fn running_exe_path_by_name(exe_name: &str) -> Option<String> {
    let want = Path::new(exe_name).file_name()?.to_string_lossy().to_string();
    if want.is_empty() {
        return None;
    }
    let mut pids = vec![0u32; 4096];
    let mut needed = 0u32;
    unsafe {
        let ok = windows::Win32::System::ProcessStatus::EnumProcesses(
            pids.as_mut_ptr(),
            (pids.len() * std::mem::size_of::<u32>()) as u32,
            &mut needed,
        );
        if ok.is_err() || needed == 0 {
            return None;
        }
    }
    let count = ((needed as usize) / std::mem::size_of::<u32>()).min(pids.len());
    for &pid in &pids[..count] {
        if pid == 0 || pid == std::process::id() {
            continue;
        }
        if let Some(path) = process_exe_path(pid) {
            if exe_file_name(&path).map(|n| n.eq_ignore_ascii_case(&want)).unwrap_or(false) {
                return Some(path);
            }
        }
    }
    // 自己也需要能被查到（单测/自包含场景）
    if let Some(path) = process_exe_path(std::process::id()) {
        if exe_file_name(&path).map(|n| n.eq_ignore_ascii_case(&want)).unwrap_or(false) {
            return Some(path);
        }
    }
    None
}

fn exe_file_name(path: &str) -> Option<String> {
    Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
}

pub fn process_exe_name(pid: u32) -> Option<String> {
    let path = process_exe_path(pid)?;
    exe_file_name(&path)
}

/// 当前前台程序：(exe 文件名, 完整 exe 路径)。
/// UWP 应用经 ApplicationFrameHost 托管时会枚举子窗口解析真实进程；解析失败不计壳。
pub fn foreground_exe_info() -> Option<(String, String)> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let path = process_exe_path(pid)?;
        let name = exe_file_name(&path)?;
        if name.eq_ignore_ascii_case("ApplicationFrameHost.exe") {
            return uwp_child_info(hwnd, pid);
        }
        Some((name, path))
    }
}

/// 当前前台程序的 exe 文件名（身份匹配用）；取不到返回 None。
pub fn foreground_exe() -> Option<String> {
    foreground_exe_info().map(|(name, _)| name)
}

/// 距最后一次键鼠输入的毫秒数。
pub fn idle_millis() -> u32 {
    unsafe {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if !GetLastInputInfo(&mut info).as_bool() {
            return 0;
        }
        let now = windows::Win32::System::SystemInformation::GetTickCount();
        now.wrapping_sub(info.dwTime)
    }
}

/// v4 自己的进程可执行文件路径（用于自启动项与图标提取）。
pub fn current_exe() -> String {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// 系统是否开启窗口动画（设置 → 辅助功能 → 显示 → 在 Windows 中显示动画）。
/// 关掉时所有补间时长取 0，直接落到终态。读不到时按开启处理。
pub fn animations_enabled() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    unsafe {
        let mut on = windows::core::BOOL::from(true);
        let ok = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut on as *mut _ as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        if ok.is_ok() {
            on.as_bool()
        } else {
            true
        }
    }
}

/// 自己不该被计入使用时间。
pub fn is_self(exe_name: &str) -> bool {
    let me = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_string()))
        .unwrap_or_default();
    me.eq_ignore_ascii_case(exe_name)
        || exe_name.eq_ignore_ascii_case("apptimer.exe")
        || exe_name.eq_ignore_ascii_case("time-tracker.exe")
}

// ---------------------------------------------------------------- 原生交互辅助（DWM / 文件夹 / 取色）

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 标题栏跟随主题：深色 / 亮色 + 自定义标题栏底色（去掉 Win11 白边）。
pub fn apply_dwm(hwnd: HWND, dark: bool, caption: u32) {
    unsafe {
        let dwm = match windows::Win32::System::LibraryLoader::LoadLibraryW(windows::core::PCWSTR(
            wide("dwmapi.dll").as_ptr(),
        )) {
            Ok(h) => h,
            Err(_) => return,
        };
        let proc = windows::Win32::System::LibraryLoader::GetProcAddress(
            dwm,
            windows::core::PCSTR(b"DwmSetWindowAttribute\0".as_ptr()),
        );
        let Some(proc) = proc else { return };
        let f: unsafe extern "system" fn(HWND, u32, *const core::ffi::c_void, u32) -> i32 =
            std::mem::transmute(proc);
        let v = if dark { 1i32 } else { 0i32 };
        let p = &v as *const i32 as *const core::ffi::c_void;
        if f(hwnd, 20, p, 4) != 0 {
            let _ = f(hwnd, 19, p, 4);
        }
        let border: u32 = 0;
        let _ = f(hwnd, 34, &border as *const u32 as *const core::ffi::c_void, 4);
        let _ = f(hwnd, 35, &caption as *const u32 as *const core::ffi::c_void, 4);
    }
}

/// 选择文件夹（旧式 SHBrowseForFolderW，零额外依赖）；取消返回 None。
pub fn pick_folder(title: &str, _initial: &str) -> Option<String> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{
        SHBrowseForFolderW, SHGetPathFromIDListW, BIF_EDITBOX, BIF_NEWDIALOGSTYLE,
        BIF_RETURNONLYFSDIRS, BROWSEINFOW,
    };
    unsafe {
        let title_w = wide(title);
        let mut disp = [0u16; 260];
        let mut bi = BROWSEINFOW::default();
        bi.hwndOwner = HWND::default();
        bi.pszDisplayName = PWSTR(disp.as_mut_ptr());
        bi.lpszTitle = windows::core::PCWSTR(title_w.as_ptr());
        bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_EDITBOX;
        let pidl = SHBrowseForFolderW(&bi);
        if pidl.is_null() {
            return None;
        }
        let mut path = [0u16; 260];
        let ok = SHGetPathFromIDListW(pidl, &mut path).as_bool();
        CoTaskMemFree(Some(pidl as *const core::ffi::c_void));
        if !ok {
            return None;
        }
        let len = path.iter().position(|&c| c == 0).unwrap_or(0);
        if len == 0 {
            None
        } else {
            Some(String::from_utf16_lossy(&path[..len]))
        }
    }
}

#[repr(C)]
struct ChooseColorW {
    l_struct_size: u32,
    hwnd_owner: HWND,
    h_instance: *mut core::ffi::c_void,
    rgb_result: u32,
    lp_cust_colors: *mut u32,
    flags: u32,
    l_cust_data: isize,
    lpfn_hook: Option<unsafe extern "system" fn(HWND, u32, usize, isize) -> usize>,
    lp_template_name: *const u16,
}

/// 系统取色对话框（动态加载 comdlg32.dll 的 ChooseColorW）；取消返回 None。
pub fn pick_color(owner: HWND, initial: [u8; 3]) -> Option<[u8; 3]> {
    unsafe {
        let lib = windows::Win32::System::LibraryLoader::LoadLibraryW(windows::core::PCWSTR(
            wide("comdlg32.dll").as_ptr(),
        ))
        .ok()?;
        let proc = windows::Win32::System::LibraryLoader::GetProcAddress(
            lib,
            windows::core::PCSTR(b"ChooseColorW\0".as_ptr()),
        )?;
        let f: unsafe extern "system" fn(*mut ChooseColorW) -> i32 = std::mem::transmute(proc);
        let mut custom = [0x00FF_FFFFu32; 16];
        let mut cc = ChooseColorW {
            l_struct_size: std::mem::size_of::<ChooseColorW>() as u32,
            hwnd_owner: owner,
            h_instance: std::ptr::null_mut(),
            rgb_result: (initial[0] as u32) | ((initial[1] as u32) << 8) | ((initial[2] as u32) << 16),
            lp_cust_colors: custom.as_mut_ptr(),
            flags: 0x1 | 0x2,
            l_cust_data: 0,
            lpfn_hook: None,
            lp_template_name: std::ptr::null(),
        };
        if f(&mut cc) == 0 {
            return None;
        }
        let v = cc.rgb_result;
        Some([(v & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, ((v >> 16) & 0xFF) as u8])
    }
}

// ---------------------------------------------------------------- window size lock + fullscreen flip clock

mod raw_win {
    use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};

    const GWL_STYLE: i32 = -16;
    const GWL_EXSTYLE: i32 = -20;
    const GWLP_WNDPROC: i32 = -4;
    const WS_MAXIMIZEBOX: u32 = 0x0001_0000;
    const WS_THICKFRAME: u32 = 0x0004_0000;
    const WS_POPUP: u32 = 0x8000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    pub const WS_POPUP_BIT: u32 = WS_POPUP;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    const SWP_NOOWNERZORDER: u32 = 0x0200;
    const HWND_TOPMOST: isize = -1;
    const HWND_NOTOPMOST: isize = -2;
    const WM_GETMINMAXINFO: u32 = 0x0024;
    const WM_NCLBUTTONDBLCLK: u32 = 0x00A3;
    const WM_SYSCOMMAND: u32 = 0x0112;
    const HTCAPTION: usize = 2;
    const SC_SIZE: u32 = 0xF000;
    const SC_MAXIMIZE: u32 = 0xF030;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct RawRect {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }
    #[repr(C)]
    struct RawMonitorInfo {
        cb_size: u32,
        rc_monitor: RawRect,
        rc_work: RawRect,
        dw_flags: u32,
    }
    #[repr(C)]
    struct RawPoint {
        x: i32,
        y: i32,
    }
    #[repr(C)]
    struct RawMinMaxInfo {
        pt_reserved: RawPoint,
        pt_max_size: RawPoint,
        pt_max_position: RawPoint,
        pt_min_track_size: RawPoint,
        pt_max_track_size: RawPoint,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetProcessWorkingSetSize(process: isize, min: usize, max: usize) -> i32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
        fn CallWindowProcW(prev: isize, hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn DefWindowProcW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn GetSystemMenu(hwnd: isize, revert: i32) -> isize;
        fn DeleteMenu(menu: isize, position: u32, flags: u32) -> i32;
        fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        fn GetWindowRect(hwnd: isize, rect: *mut RawRect) -> i32;
        fn GetClientRect(hwnd: isize, rect: *mut RawRect) -> i32;
        fn MonitorFromWindow(hwnd: isize, flags: u32) -> isize;
        fn GetMonitorInfoW(monitor: isize, info: *mut RawMonitorInfo) -> i32;
    }

    static ORIG_WNDPROC: AtomicIsize = AtomicIsize::new(0);
    static FIXED_OUT_W: AtomicI32 = AtomicI32::new(0);
    static FIXED_OUT_H: AtomicI32 = AtomicI32::new(0);

    /// 拦截标题栏双击最大化、系统菜单/快捷键 SC_MAXIMIZE；普通窗口再以 WM_GETMINMAXINFO 钳住外框上限。
    unsafe extern "system" fn fixed_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let h = hwnd.0 as isize;
        if msg == WM_SYSCOMMAND {
            let cmd = (wparam.0 as u32) & 0xFFF0;
            if cmd == SC_MAXIMIZE || cmd == SC_SIZE {
                return LRESULT(0);
            }
        }
        if msg == WM_NCLBUTTONDBLCLK && wparam.0 == HTCAPTION {
            return LRESULT(0);
        }
        if msg == WM_GETMINMAXINFO && lparam.0 != 0 {
            let style = unsafe { GetWindowLongPtrW(h, GWL_STYLE) } as u32;
            let fw = FIXED_OUT_W.load(Ordering::Relaxed);
            let fh = FIXED_OUT_H.load(Ordering::Relaxed);
            if style & WS_POPUP == 0 && fw > 0 && fh > 0 {
                let mmi = unsafe { &mut *(lparam.0 as *mut RawMinMaxInfo) };
                mmi.pt_max_track_size = RawPoint { x: fw, y: fh };
                mmi.pt_max_size = RawPoint { x: fw, y: fh };
                return LRESULT(0);
            }
        }
        let orig = ORIG_WNDPROC.load(Ordering::Relaxed);
        let r = if orig == 0 {
            unsafe { DefWindowProcW(h, msg, wparam.0 as usize, lparam.0) }
        } else {
            let f: unsafe extern "system" fn(isize, u32, usize, isize) -> isize = unsafe { std::mem::transmute(orig) };
            unsafe { f(h, msg, wparam.0 as usize, lparam.0) }
        };
        LRESULT(r)
    }

    /// 固定窗口：去掉最大化/可调边框样式、移除系统菜单最大化/大小项、挂 WndProc 拦截双标题栏与系统命令。
    pub fn lock_fixed_window(hwnd: HWND) {
        let h = hwnd.0 as isize;
        unsafe {
            let mut r = RawRect::default();
            if GetWindowRect(h, &mut r) != 0 && r.right > r.left && r.bottom > r.top {
                FIXED_OUT_W.store(r.right - r.left, Ordering::Relaxed);
                FIXED_OUT_H.store(r.bottom - r.top, Ordering::Relaxed);
            }
            let style = GetWindowLongPtrW(h, GWL_STYLE);
            let new_style = (style as u32) & !(WS_MAXIMIZEBOX | WS_THICKFRAME);
            SetWindowLongPtrW(h, GWL_STYLE, new_style as i32 as isize);
            let menu = GetSystemMenu(h, 0);
            if menu != 0 {
                DeleteMenu(menu, SC_MAXIMIZE, 0);
                DeleteMenu(menu, SC_SIZE, 0);
            }
            SetWindowPos(h, 0, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            if ORIG_WNDPROC.load(Ordering::Relaxed) == 0 {
                let prev = SetWindowLongPtrW(h, GWLP_WNDPROC, fixed_wndproc as usize as isize);
                if prev != 0 {
                    ORIG_WNDPROC.store(prev, Ordering::Relaxed);
                }
            }
        }
    }

    #[derive(Clone, Copy, Debug)]
    pub struct FullscreenRestore {
        style: isize,
        ex_style: isize,
        left: i32,
        top: i32,
        width: i32,
        height: i32,
    }

    /// 翻页时钟全屏：保存外框样式/位置，切成无边框置顶 popup 覆盖当前显示器（包含任务栏区域）。
    pub fn enter_borderless_fullscreen(hwnd: HWND) -> Option<FullscreenRestore> {
        let h = hwnd.0 as isize;
        unsafe {
            let style = GetWindowLongPtrW(h, GWL_STYLE);
            let ex_style = GetWindowLongPtrW(h, GWL_EXSTYLE);
            let mut r = RawRect::default();
            if GetWindowRect(h, &mut r) == 0 {
                return None;
            }
            let mon = MonitorFromWindow(h, 2);
            if mon == 0 {
                return None;
            }
            let mut mi = RawMonitorInfo {
                cb_size: std::mem::size_of::<RawMonitorInfo>() as u32,
                rc_monitor: RawRect::default(),
                rc_work: RawRect::default(),
                dw_flags: 0,
            };
            if GetMonitorInfoW(mon, &mut mi) == 0 {
                return None;
            }
            let m = mi.rc_monitor;
            let popup = ((WS_POPUP | WS_VISIBLE) as i32) as isize;
            SetWindowLongPtrW(h, GWL_STYLE, popup);
            // 保留原扩展样式；先置顶铺满显示器再请求前台。
            let ok = SetWindowPos(
                h,
                HWND_TOPMOST,
                m.left,
                m.top,
                m.right - m.left,
                m.bottom - m.top,
                SWP_FRAMECHANGED | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            );
            if ok == 0 {
                SetWindowLongPtrW(h, GWL_STYLE, style);
                return None;
            }
            Some(FullscreenRestore {
                style,
                ex_style,
                left: r.left,
                top: r.top,
                width: r.right - r.left,
                height: r.bottom - r.top,
            })
        }
    }

    pub fn trim_working_set() {
        unsafe {
            let h = GetCurrentProcess();
            let _ = SetProcessWorkingSetSize(h, usize::MAX, usize::MAX);
        }
    }

    pub fn client_size(hwnd: HWND) -> Option<(u32, u32)> {
        let mut r = RawRect::default();
        let ok = unsafe { GetClientRect(hwnd.0 as isize, &mut r) };
        if ok != 0 && r.right > r.left && r.bottom > r.top {
            Some(((r.right - r.left) as u32, (r.bottom - r.top) as u32))
        } else {
            None
        }
    }

    pub fn leave_borderless_fullscreen(hwnd: HWND, restore: FullscreenRestore) {
        let h = hwnd.0 as isize;
        unsafe {
            SetWindowLongPtrW(h, GWL_EXSTYLE, restore.ex_style);
            SetWindowLongPtrW(h, GWL_STYLE, restore.style);
            SetWindowPos(
                h,
                HWND_NOTOPMOST,
                restore.left,
                restore.top,
                restore.width,
                restore.height,
                SWP_FRAMECHANGED | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            );
        }
    }
}

/// 正常主界面锁死为固定大小：没有最大化按钮/菜单项，系统命令与标题栏双击也被拦截。
pub fn lock_fixed_window(hwnd: HWND) {
    raw_win::lock_fixed_window(hwnd);
}
pub type FullscreenRestore = raw_win::FullscreenRestore;
pub fn enter_flip_fullscreen(hwnd: HWND) -> Option<FullscreenRestore> {
    raw_win::enter_borderless_fullscreen(hwnd)
}
pub fn leave_flip_fullscreen(hwnd: HWND, restore: FullscreenRestore) {
    raw_win::leave_borderless_fullscreen(hwnd, restore);
}
pub fn client_size(hwnd: HWND) -> Option<(u32, u32)> {
    raw_win::client_size(hwnd)
}
/// 释放/清空工作集：翻页时钟退出、帧快照用完、关闭动效后调用，让系统回收已不用的物理页。
pub fn trim_working_set() {
    raw_win::trim_working_set();
}
#[cfg(test)]
mod tests {
    #[test]
    fn running_process_lookup_resolves_own_full_path_by_file_name() {
        let pid = std::process::id();
        let name = process_exe_name(pid).expect("own name");
        let found = running_exe_path_by_name(&name.to_uppercase()).expect("snapshot should find own process");
        assert!(Path::new(&found).is_file());
        assert_eq!(exe_file_name(&found).unwrap().to_lowercase(), name.to_lowercase());
    }

    #[test]
    fn process_exe_path_returns_absolute_existing_file() {
        let pid = std::process::id();
        let path = process_exe_path(pid).expect("own process full path");
        assert!(Path::new(&path).is_absolute(), "path must be absolute: {path}");
        assert!(Path::new(&path).is_file(), "path must exist: {path}");
        let name = process_exe_name(pid).expect("own process file name");
        assert_eq!(name, exe_file_name(&path).unwrap());
        assert!(path.contains('/') || path.contains('\\'), "full path expected, got {path}");
    }

    use super::*;
    use windows::Win32::Foundation::{LRESULT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::DefWindowProcW;

    #[test]
    fn parse_pid_accepts_decimal_and_rejects_garbage_or_system_pids() {
        assert_eq!(parse_pid("12345"), Some(12345));
        assert_eq!(parse_pid(" 8888\n"), Some(8888));
        assert_eq!(parse_pid("0"), None);
        assert_eq!(parse_pid("4"), None);
        assert_eq!(parse_pid("-8"), None);
        assert_eq!(parse_pid("12 34"), None);
        assert_eq!(parse_pid("abc"), None);
        assert_eq!(parse_pid(""), None);
        assert_eq!(parse_pid("18446744073709551616"), None);
    }

    #[test]
    fn exe_path_compare_ignores_case_slashes_and_verbatim_prefix_but_not_other_dirs() {
        assert!(same_exe_path(
            r"C:\Apps\TimeTracker\time-tracker.exe",
            r"c:/apps/timetracker/TIME-TRACKER.EXE"
        ));
        assert!(same_exe_path(
            r"\\?\C:\Apps\time-tracker.exe",
            r"C:\Apps\time-tracker.exe"
        ));
        assert!(!same_exe_path(
            r"C:\Apps\A\time-tracker.exe",
            r"C:\Apps\B\time-tracker.exe"
        ));
        assert!(!same_exe_path("", ""));
    }

    #[test]
    fn pid_file_older_than_process_is_treated_as_reused_pid() {
        // 文件比进程新（刚写入）：可信。
        assert!(pid_file_age_plausible(100, 2_000, 2_500));
        assert!(pid_file_age_plausible(2_000, 2_000, 2_500));
        // 文件在容差内略早于进程创建：时钟粒度可接受。
        assert!(pid_file_age_plausible(4_000, 2_000, 2_500));
        // 文件比进程早很多：多半是旧 PID 被复用，不能杀。
        assert!(!pid_file_age_plausible(20_000, 2_000, 2_500));
    }

    #[test]
    fn zombie_requires_both_sufficient_age_and_windowless_confirmation() {
        assert!(zombie_ready(3_000, 1_200, 2_500, 1_000));
        assert!(!zombie_ready(1_000, 5_000, 2_500, 1_000));
        assert!(!zombie_ready(5_000, 300, 2_500, 1_000));
    }

    unsafe extern "system" fn smoke_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    /// 手动冒烟（需要交互式桌面）：直接用临时顶层窗口验证 focus_window 能显示隐藏窗口、恢复最小化。
    #[test]
    #[ignore = "需要交互式 Windows 桌面"]
    fn win32_focus_window_restores_hidden_and_minimized() {
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, IsIconic, RegisterClassW, SW_HIDE, SW_SHOW,
            SW_SHOWMINNOACTIVE, WINDOW_EX_STYLE, WNDCLASSW, WNDCLASS_STYLES, WS_POPUP,
        };
        unsafe {
            let hinst = GetModuleHandleW(None).expect("module handle");
            let class_w = wide("TimeTrackerV4WinFocusSmoke");
            let title_w = wide("TimeTracker focus smoke");
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.style = WNDCLASS_STYLES(0);
            wc.lpfnWndProc = Some(smoke_wnd_proc);
            wc.hInstance = windows::Win32::Foundation::HINSTANCE(hinst.0);
            wc.lpszClassName = PCWSTR(class_w.as_ptr());
            let _ = RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class_w.as_ptr()),
                PCWSTR(title_w.as_ptr()),
                WS_POPUP,
                120,
                120,
                320,
                180,
                None,
                None,
                Some(windows::Win32::Foundation::HINSTANCE(hinst.0)),
                None,
            )
            .expect("create smoke window");

            // 1) 隐藏（模拟收进托盘）→ 应显示并恢复。
            let _ = ShowWindow(hwnd, SW_HIDE);
            assert!(!IsWindowVisible(hwnd).as_bool());
            let _ = focus_window(hwnd);
            assert!(IsWindowVisible(hwnd).as_bool(), "隐藏窗口应被恢复显示");
            assert!(!IsIconic(hwnd).as_bool(), "隐藏窗口恢复后不应是最小化");

            // 2) 最小化 → 应恢复为非最小化且可见。
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
            assert!(IsIconic(hwnd).as_bool(), "测试窗口应先进入最小化");
            let _ = focus_window(hwnd);
            assert!(IsWindowVisible(hwnd).as_bool(), "最小化窗口应可见");
            assert!(!IsIconic(hwnd).as_bool(), "最小化窗口应被恢复");

            let _ = DestroyWindow(hwnd);
        }
    }

    /// 子进程辅助：持有测试专用互斥体并写出自己的 PID，保持无窗口阻塞。
    /// 只由下面 `win32_zombie_takeover_*` 测试以环境变量启动；默认忽略。
    #[test]
    #[ignore = "仅由 win32_zombie_takeover 测试作为子进程启动"]
    fn zombie_child_holder_for_test() {
        let Ok(mutex) = std::env::var("TT_TEST_ZOMBIE_MUTEX") else {
            return;
        };
        let Ok(pid_path) = std::env::var("TT_TEST_ZOMBIE_PID") else {
            return;
        };
        let held = unsafe { try_acquire_mutex(&mutex) };
        assert!(matches!(held, LockAttempt::Acquired(_)), "辅助进程应持有测试互斥体");
        std::fs::write(&pid_path, std::process::id().to_string()).expect("helper write pid");
        std::thread::sleep(Duration::from_secs(30));
    }

    /// 手动冒烟（需要交互式桌面）：用真实同 exe 子进程验证“同 exe + 无窗口 + 年满 + pid 文件自洽”才终止并接管。
    #[test]
    #[ignore = "需要交互式 Windows 桌面且会启动/终止一个测试子进程"]
    fn win32_zombie_takeover_kills_confirmed_windowless_same_exe_child() {
        // 若本机已有真实 v4 窗口在运行，跳过，绝不影响真实实例。
        if find_existing_window(None).is_some() {
            eprintln!("skip: real v4 window present");
            return;
        }
        let exe = std::env::current_exe().expect("current_exe");
        let uniq = format!(
            "{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let mutex = format!(r"Local\TimeTrackerV4TestZombie_{uniq}");
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target").join("tmp");
        std::fs::create_dir_all(&dir).expect("create test temp dir");
        let pid_path = dir.join(format!("win_zombie_{uniq}.pid"));
        let _ = std::fs::remove_file(&pid_path);

        let mut child = std::process::Command::new(&exe)
            .args(["--ignored", "--nocapture", "zombie_child_holder_for_test"])
            .env("TT_TEST_ZOMBIE_MUTEX", &mutex)
            .env("TT_TEST_ZOMBIE_PID", &pid_path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn zombie helper");

        let mut published = false;
        for _ in 0..200 {
            if read_pid_file(&pid_path) == Some(child.id()) {
                published = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if !published {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&pid_path);
            panic!("helper did not publish its pid");
        }

        // 辅助进程无窗口且与本测试 exe 相同；给极小阈值以免测试等待数秒。
        let took = try_take_over_zombie_with(&mutex, &pid_path, 0, 0, 2_000);
        if !took {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&pid_path);
            panic!("takeover should kill confirmed windowless same-exe zombie child");
        }
        let mut exited = false;
        for _ in 0..80 {
            if let Ok(Some(_)) = child.try_wait() {
                exited = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        if !exited {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = std::fs::remove_file(&pid_path);
        assert!(exited, "confirmed zombie child should have terminated");
        // 新实例（本测试进程）现在持有互斥体：再次尝试应得到 Exists。
        let again = unsafe { try_acquire_mutex(&mutex) };
        assert!(matches!(again, LockAttempt::Exists), "parent should now hold the mutex");
    }
}