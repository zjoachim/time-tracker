//! 内存打点：排查"为什么占这么多"时只信实测，不猜。

pub struct Mem {
    pub private_mb: f64,
    pub working_mb: f64,
}

pub fn sample() -> Mem {
    unsafe {
        let mut c: windows::Win32::System::ProcessStatus::PROCESS_MEMORY_COUNTERS =
            std::mem::zeroed();
        c.cb = std::mem::size_of::<windows::Win32::System::ProcessStatus::PROCESS_MEMORY_COUNTERS>()
            as u32;
        let ok = windows::Win32::System::ProcessStatus::GetProcessMemoryInfo(
            windows::Win32::System::Threading::GetCurrentProcess(),
            &mut c,
            c.cb,
        )
        .is_ok();
        if ok {
            Mem {
                private_mb: c.PagefileUsage as f64 / 1_048_576.0,
                working_mb: c.WorkingSetSize as f64 / 1_048_576.0,
            }
        } else {
            Mem { private_mb: 0.0, working_mb: 0.0 }
        }
    }
}

/// 打一行内存到日志，用固定前缀便于 grep。
pub fn log(label: &str, log_path: &std::path::Path) {
    let m = sample();
    crate::config::log(
        log_path,
        &format!("MEM[{label}] private={:.1}MB working={:.1}MB", m.private_mb, m.working_mb),
    );
}
