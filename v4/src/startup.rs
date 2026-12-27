//! 开机自启：HKCU\Software\Microsoft\Windows\CurrentVersion\Run，值名 TimeTrackerV4。
//!
//! 与 v3 的 AppTimerV3 分开；只申请 KEY_SET_VALUE（CreateKey/KEY_ALL_ACCESS 在部分机器被拒）。

use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, REG_VALUE_TYPE, RegCloseKey,
    RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::core::PCWSTR;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const VALUE_NAME: &str = "TimeTrackerV4";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 注册表里应该写的那条命令：带 --silent 开机静默进托盘（托盘尚未实现前仍正常起窗）。
pub fn command() -> String {
    format!("\"{}\" --silent", crate::win::current_exe())
}

fn is_ok(err: WIN32_ERROR) -> bool {
    err == ERROR_SUCCESS
}

/// 打开 HKCU\...\Run 失败的可读说明：错误 5 通常是进程运行在低完整性/受限令牌下，
/// 系统拒绝写当前用户的 Run 键（正常中完整性启动不需要管理员权限）。
fn open_err_text(err: WIN32_ERROR) -> String {
    if err == ERROR_ACCESS_DENIED {
        format!("打开注册表失败（{}：拒绝访问，当前进程权限不足）", err.0)
    } else {
        format!("打开注册表失败（{}）", err.0)
    }
}

fn write_err_text(err: WIN32_ERROR) -> String {
    if err == ERROR_ACCESS_DENIED {
        format!("写入注册表失败（{}：拒绝访问，当前进程权限不足）", err.0)
    } else {
        format!("写入注册表失败（{}）", err.0)
    }
}

pub fn is_enabled() -> bool {
    unsafe {
        let sub = wide(RUN_KEY);
        let mut key = HKEY::default();
        let err = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            Some(0),
            KEY_QUERY_VALUE,
            &mut key,
        );
        if !is_ok(err) {
            return false;
        }
        let name = wide(VALUE_NAME);
        let mut ty = REG_VALUE_TYPE::default();
        let mut buf = [0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        let q = RegQueryValueExW(
            key,
            PCWSTR(name.as_ptr()),
            None,
            Some(&mut ty),
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut len),
        );
        let _ = RegCloseKey(key);
        is_ok(q) && len > 2
    }
}

pub fn set_enabled(on: bool) -> Result<(), String> {
    unsafe {
        let sub = wide(RUN_KEY);
        let mut key = HKEY::default();
        let err = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            Some(0),
            KEY_SET_VALUE,
            &mut key,
        );
        if !is_ok(err) {
            return Err(open_err_text(err));
        }
        let name = wide(VALUE_NAME);
        let res = if on {
            let cmd = wide(&command());
            let bytes = std::slice::from_raw_parts(cmd.as_ptr() as *const u8, cmd.len() * 2);
            RegSetValueExW(key, PCWSTR(name.as_ptr()), Some(0), REG_SZ, Some(bytes))
        } else {
            let r = RegDeleteValueW(key, PCWSTR(name.as_ptr()));
            if r == ERROR_FILE_NOT_FOUND {
                ERROR_SUCCESS
            } else {
                r
            }
        };
        let _ = RegCloseKey(key);
        if is_ok(res) {
            Ok(())
        } else {
            Err(write_err_text(res))
        }
    }
}

/// 切换并返回 (当前是否开启, 错误信息)。
pub fn toggle() -> (bool, String) {
    let want = !is_enabled();
    match set_enabled(want) {
        Ok(()) => (is_enabled(), String::new()),
        Err(e) => (is_enabled(), e),
    }
}

/// 自愈：已开启但注册表里记的路径不是当前 exe（换过位置或版本）时改写。
pub fn sync() {
    if !is_enabled() {
        return;
    }
    let _ = set_enabled(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn access_denied_message_mentions_low_privilege_context() {
        let open = open_err_text(ERROR_ACCESS_DENIED);
        assert!(open.contains("打开注册表失败（5"), "{open}");
        assert!(open.contains("权限不足"), "hint should explain limited token: {open}");
        let write = write_err_text(ERROR_ACCESS_DENIED);
        assert!(write.contains("写入注册表失败（5"), "{write}");
        assert!(open_err_text(ERROR_FILE_NOT_FOUND).contains("打开注册表失败（2）"));
        assert_eq!(write_err_text(ERROR_FILE_NOT_FOUND), "写入注册表失败（2）");
    }
}
