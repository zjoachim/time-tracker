//! 采集线程监督：异常退出后按退避策略自动重启，并用托盘气泡提示用户。
//!
//! 正常停止只认显式 `Command::Stop`（Quit / 窗口退出 / main 收尾都会发）。
//! 工作线程 panic、未收到 Stop 就返回（如打开数据库失败）、命令通道断开都算异常：
//! 指数退避后重启，连续异常次数超过上限则停止自动重启并提示。

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::collector::{self, Command, Snapshot};
use crate::config::{log, Config, Paths};
use crate::tray;

/// 监督线程检查工作线程退出与外部命令的轮询间隔。
const POLL_INTERVAL: Duration = Duration::from_millis(20);

/// 连续异常退出的处理策略（纯数据，便于单测）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestartPolicy {
    /// 连续第 1 次异常后的退避时长；之后每次翻倍。
    pub base_delay: Duration,
    /// 单次退避上限。
    pub max_delay: Duration,
    /// 一次连续异常风暴内允许的自动重启次数（不含首次启动）。
    pub max_restarts: u32,
    /// 工作线程连续存活达到该时长，视为已稳定：清零连续异常计数。
    pub healthy_after: Duration,
}

impl Default for RestartPolicy {
    fn default() -> Self {
        Self {
            base_delay: Duration::from_secs(1),
            max_delay: Duration::from_secs(60),
            max_restarts: 5,
            healthy_after: Duration::from_secs(60),
        }
    }
}

impl RestartPolicy {
    /// 第 `attempt` 次（从 1 开始）重启前的退避：base * 2^(attempt-1)，封顶 max_delay。
    pub fn delay_for(&self, attempt: u32) -> Duration {
        let exponent = attempt.saturating_sub(1).min(31);
        let factor = 1u32 << exponent;
        self.base_delay
            .saturating_mul(factor)
            .min(self.max_delay)
    }
}

/// 工作线程退出的分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitKind {
    /// 显式收到 `Command::Stop`：正常停止，不重启。
    Stopped,
    /// 工作线程 panic（unwind 构建下由 join 捕获）。
    Panicked,
    /// `collector::run` 未收到 Stop 就返回（例如打开数据库失败）。
    Returned,
    /// 外部命令通道断开（所有发送端消失且未发 Stop）。
    Disconnected,
    /// 监督线程无法创建新的工作线程。
    SpawnFailed,
}

impl ExitKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stopped => "正常停止",
            Self::Panicked => "线程 panic",
            Self::Returned => "采集循环提前返回",
            Self::Disconnected => "命令通道断开",
            Self::SpawnFailed => "工作线程启动失败",
        }
    }

    pub fn is_normal(self) -> bool {
        matches!(self, Self::Stopped)
    }
}

/// 一次退出判定后的动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartDecision {
    /// 正常停止，不重启。
    Stop,
    /// 退避 `delay` 后启动第 `attempt` 次自动重启（`attempt` 从 1 开始）。
    Restart { attempt: u32, delay: Duration },
    /// 连续异常次数超过上限，放弃自动重启。
    GiveUp { failures: u32 },
}

/// 策略状态的只读快照，便于日志与单测断言。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolicySnapshot {
    /// 当前连续异常退出次数（正常停止或稳定存活后清零）。
    pub consecutive_failures: u32,
    /// 仍允许的自动重启次数。
    pub remaining_restarts: u32,
    /// 若紧接着再发生一次瞬时异常，将使用的退避时长；预算已耗尽时为 None。
    pub next_delay: Option<Duration>,
    /// 重启预算是否已耗尽（再失败一次就会 GiveUp）。
    pub exhausted: bool,
}

/// 连续异常退避状态机（不碰线程/IO/时间，单测可直接驱动）。
#[derive(Debug, Clone)]
pub struct RestartState {
    policy: RestartPolicy,
    consecutive_failures: u32,
}

impl RestartState {
    pub fn new(policy: RestartPolicy) -> Self {
        Self {
            policy,
            consecutive_failures: 0,
        }
    }

    pub fn policy(&self) -> RestartPolicy {
        self.policy
    }

    pub fn consecutive_failures(&self) -> u32 {
        self.consecutive_failures
    }

    pub fn snapshot(&self) -> PolicySnapshot {
        let remaining = self
            .policy
            .max_restarts
            .saturating_sub(self.consecutive_failures);
        let exhausted = self.consecutive_failures >= self.policy.max_restarts;
        let next_delay = if self.consecutive_failures < self.policy.max_restarts {
            Some(self.policy.delay_for(self.consecutive_failures + 1))
        } else {
            None
        };
        PolicySnapshot {
            consecutive_failures: self.consecutive_failures,
            remaining_restarts: remaining,
            next_delay,
            exhausted,
        }
    }

    /// 判定一次退出并推进状态。`uptime` 是刚退出的工作线程本次存活时长。
    pub fn on_exit(&mut self, kind: ExitKind, uptime: Duration) -> RestartDecision {
        if kind.is_normal() {
            self.consecutive_failures = 0;
            return RestartDecision::Stop;
        }
        if uptime >= self.policy.healthy_after {
            // 已稳定运行足够久，不属于快速崩溃风暴，重新给满重启预算。
            self.consecutive_failures = 0;
        }
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        if self.consecutive_failures > self.policy.max_restarts {
            RestartDecision::GiveUp {
                failures: self.consecutive_failures,
            }
        } else {
            let attempt = self.consecutive_failures;
            RestartDecision::Restart {
                attempt,
                delay: self.policy.delay_for(attempt),
            }
        }
    }
}

fn fmt_wait(delay: Duration) -> String {
    let ms = delay.as_millis();
    if ms >= 1000 {
        if ms % 1000 == 0 {
            format!("{} 秒", ms / 1000)
        } else {
            format!("{:.1} 秒", ms as f64 / 1000.0)
        }
    } else {
        format!("{ms} 毫秒")
    }
}

fn restart_notice(
    attempt: u32,
    max_restarts: u32,
    delay: Duration,
    kind: ExitKind,
) -> (String, String) {
    (
        "Time Tracker · 采集已重启".to_owned(),
        format!(
            "采集线程异常退出（{}），已自动重启（第 {attempt}/{max_restarts} 次，退避 {}）。",
            kind.label(),
            fmt_wait(delay)
        ),
    )
}

fn give_up_notice(failures: u32, max_restarts: u32, kind: ExitKind) -> (String, String) {
    (
        "Time Tracker · 采集线程已停止".to_owned(),
        format!(
            "采集线程连续异常退出 {failures} 次（最近：{}），已达自动重启上限（{max_restarts} 次），已停止自动重启。请重启应用；详情见日志。",
            kind.label()
        ),
    )
}

fn spawn_failed_notice(
    attempt: u32,
    max_restarts: u32,
    delay: Duration,
    err: &std::io::Error,
) -> (String, String) {
    (
        "Time Tracker · 采集重启失败".to_owned(),
        format!(
            "采集线程启动失败（{err}），{} 后重试（第 {attempt}/{max_restarts} 次）。",
            fmt_wait(delay)
        ),
    )
}

struct PlannedRestart {
    attempt: u32,
    delay: Duration,
    kind: ExitKind,
}

struct Worker {
    tx: Sender<Command>,
    handle: JoinHandle<()>,
    started_at: Instant,
    /// 已向工作线程发送过 Stop（正常停止或通道断开后的强制收尾）。
    stop_sent: bool,
    /// 因外部通道断开而强制工作线程退出时，退出原因记为 Disconnected。
    forced_kind: Option<ExitKind>,
}

/// 监督线程停止信号：run 结束（Stop 已处理并 join 工作线程，或因耗尽/提前返回结束）时置位并唤醒所有等待者。
struct StopLatch {
    stopped: Mutex<bool>,
    cv: Condvar,
}

impl StopLatch {
    fn new() -> Self {
        Self {
            stopped: Mutex::new(false),
            cv: Condvar::new(),
        }
    }

    /// 新一轮监督开始：清除上一轮的停止标记。
    fn begin(&self) {
        let mut stopped = self.stopped.lock().unwrap_or_else(|e| e.into_inner());
        *stopped = false;
        self.cv.notify_all();
    }

    /// 监督线程结束：置位并唤醒全部等待者（重复调用安全）。
    fn finish(&self) {
        let mut stopped = self.stopped.lock().unwrap_or_else(|e| e.into_inner());
        *stopped = true;
        self.cv.notify_all();
    }

    /// 等待停止标记：已停止立即返回 true，超时返回 false。可重复调用（sticky）。
    fn wait(&self, timeout: Duration) -> bool {
        let start = Instant::now();
        let mut stopped = self.stopped.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if *stopped {
                return true;
            }
            let elapsed = start.elapsed();
            if elapsed >= timeout {
                return false;
            }
            let remaining = timeout - elapsed;
            let (guard, _) = self
                .cv
                .wait_timeout(stopped, remaining)
                .unwrap_or_else(|e| e.into_inner());
            stopped = guard;
        }
    }
}

static STOP_LATCH: OnceLock<StopLatch> = OnceLock::new();

fn stop_latch() -> &'static StopLatch {
    STOP_LATCH.get_or_init(StopLatch::new)
}

/// 每一轮 supervisor::run 的 RAII 标记：构造时清 stopped，任意返回路径 Drop 时置 stopped。
struct RunGuard;

impl RunGuard {
    fn begin() -> Self {
        stop_latch().begin();
        Self
    }
}

impl Drop for RunGuard {
    fn drop(&mut self) {
        // supervise 在正常 Stop 时已 join 工作线程；异常耗尽/提前返回也会走到这里，等待方不会卡死。
        stop_latch().finish();
    }
}

/// 等待采集监督线程结束（Stop 已处理并 join 工作线程，或因重启耗尽停止）。
///
/// - 已停止立即返回 true；超过 timeout 返回 false；
/// - 可重复调用（sticky）：停止后再调立即返回 true，重复发送 Stop 也不会卡死；
/// - 新一轮 run 启动时会清除上一轮标记，避免测试间相互污染。
pub fn wait_stopped(timeout: Duration) -> bool {
    stop_latch().wait(timeout)
}

/// 监督线程入口：参数与 `collector::run` 对齐，由 main 在新线程中调用。
pub fn run(
    paths: Paths,
    cfg: Arc<Mutex<Config>>,
    snap: Arc<Mutex<Snapshot>>,
    rx: Receiver<Command>,
    tx: Sender<Command>,
) {
    // 本轮启动清 stopped；无论正常 Stop（已 join 工作线程）还是耗尽/提前返回，guard Drop 时都置 stopped。
    let _run_guard = RunGuard::begin();
    // 监督者不持有外部命令通道的发送端，否则外部 UI 丢光发送端（通道断开）将永远观测不到。
    drop(tx);
    let log_path = paths.log.clone();
    let cfg_for_logs = cfg.clone();
    let policy = RestartPolicy::default();
    log(
        &log_path,
        &format!(
            "采集监督启动 · 退避={}..{} 最多重启={} 稳定阈值={}",
            fmt_wait(policy.base_delay),
            fmt_wait(policy.max_delay),
            policy.max_restarts,
            fmt_wait(policy.healthy_after)
        ),
    );
    let spawn_worker = move |worker_tx: Sender<Command>, worker_rx: Receiver<Command>| {
        // 数据位置可能在运行中由 UI 修改并发送 Relocate；每次启动/重启都按当前配置重新解析，
        // 避免异常重启后退回进程启动时的旧数据库路径。配置锁异常时退回初始路径。
        let worker_paths = match cfg.lock() {
            Ok(c) => Paths::resolve(&c),
            Err(_) => paths.clone(),
        };
        let cfg = cfg.clone();
        let snap = snap.clone();
        std::thread::Builder::new()
            .name("tt-collector".to_owned())
            .spawn(move || collector::run(worker_paths, cfg, snap, worker_rx, worker_tx))
    };
    let notify = |title: &str, body: &str| {
        // 通知日志跟随当前配置的数据目录；锁异常/解析不到时退回启动时的日志路径。
        let notify_log = cfg_for_logs
            .lock()
            .ok()
            .map(|c| Paths::resolve(&c).log)
            .unwrap_or_else(|| log_path.clone());
        let tray_ok = tray::notify(title, body);
        log(&notify_log, &format!("{title} · {body} tray_notify={tray_ok}"));
    };
    supervise(policy, rx, spawn_worker, notify);
}

/// 监督主循环。`spawn` 负责为一个干净的内部通道启动工作线程（生产环境即 `collector::run`，单测用脚本化线程）。
fn supervise<F, N>(policy: RestartPolicy, rx: Receiver<Command>, mut spawn: F, mut notify: N)
where
    F: FnMut(Sender<Command>, Receiver<Command>) -> std::io::Result<JoinHandle<()>>,
    N: FnMut(&str, &str),
{
    let mut state = RestartState::new(policy);
    let mut worker: Option<Worker> = None;
    let mut restart_at: Option<Instant> = None;
    let mut planned: Option<PlannedRestart> = None;
    let mut pending_relocate: Option<Paths> = None;
    let mut stopping = false;
    // 一旦外部通道观测到断开就记住；之后改为定时检查，避免对已断开通道反复 recv 空转。
    let mut rx_closed = false;

    loop {
        // 1) 显式 Stop：若工作线程还活着，等它处理完 Stop、把 pending 落库后再退出监督。
        if stopping {
            if let Some(mut w) = worker.take() {
                if !w.stop_sent {
                    let _ = w.tx.send(Command::Stop);
                    w.stop_sent = true;
                }
                let _ = w.handle.join();
            }
            return;
        }

        // 2) 没有工作线程且退避已到期：启动（或重启）工作线程。
        if worker.is_none() {
            let ready = restart_at.map_or(true, |at| Instant::now() >= at);
            if ready {
                restart_at = None;
                let planned_now = planned.take();
                let (worker_tx, worker_rx) = mpsc::channel::<Command>();
                match spawn(worker_tx.clone(), worker_rx) {
                    Ok(handle) => {
                        let w = Worker {
                            tx: worker_tx,
                            handle,
                            started_at: Instant::now(),
                            stop_sent: false,
                            forced_kind: None,
                        };
                        if let Some(p) = pending_relocate.take() {
                            if let Err(mpsc::SendError(cmd)) = w.tx.send(Command::Relocate(p)) {
                                if let Command::Relocate(p) = cmd {
                                    pending_relocate = Some(p);
                                }
                            }
                        }
                        worker = Some(w);
                        if let Some(p) = planned_now {
                            let (title, body) =
                                restart_notice(p.attempt, policy.max_restarts, p.delay, p.kind);
                            notify(&title, &body);
                            eprintln!("[tt] {title} · {body}");
                        }
                    }
                    Err(e) => {
                        let kind = ExitKind::SpawnFailed;
                        match state.on_exit(kind, Duration::ZERO) {
                            RestartDecision::Stop => return,
                            RestartDecision::Restart { attempt, delay } => {
                                let (title, body) =
                                    spawn_failed_notice(attempt, policy.max_restarts, delay, &e);
                                notify(&title, &body);
                                eprintln!("[tt] {title} · {body}");
                                restart_at = Some(Instant::now() + delay);
                                planned = Some(PlannedRestart {
                                    attempt,
                                    delay,
                                    kind,
                                });
                            }
                            RestartDecision::GiveUp { failures } => {
                                let (title, body) =
                                    give_up_notice(failures, policy.max_restarts, kind);
                                notify(&title, &body);
                                eprintln!("[tt] {title} · {body}");
                                return;
                            }
                        }
                    }
                }
                continue;
            }
        }

        // 3) 工作线程已结束：join 取回 panic / 提前返回，再交给策略。
        if let Some(w) = worker.as_ref() {
            if w.handle.is_finished() {
                let w = worker.take().expect("worker exists");
                let uptime = w.started_at.elapsed();
                let join_result = w.handle.join();
                let kind = w.forced_kind.unwrap_or_else(|| {
                    if join_result.is_err() {
                        ExitKind::Panicked
                    } else {
                        ExitKind::Returned
                    }
                });
                match state.on_exit(kind, uptime) {
                    RestartDecision::Stop => return,
                    RestartDecision::Restart { attempt, delay } => {
                        eprintln!(
                            "[tt] 采集线程异常退出（{}，存活 {} ms），{} 后尝试第 {attempt}/{} 次自动重启",
                            kind.label(),
                            uptime.as_millis(),
                            fmt_wait(delay),
                            policy.max_restarts
                        );
                        restart_at = Some(Instant::now() + delay);
                        planned = Some(PlannedRestart {
                            attempt,
                            delay,
                            kind,
                        });
                    }
                    RestartDecision::GiveUp { failures } => {
                        let (title, body) =
                            give_up_notice(failures, policy.max_restarts, kind);
                        notify(&title, &body);
                        eprintln!("[tt] {title} · {body}");
                        return;
                    }
                }
                continue;
            }
        }

        // 4) 等待外部命令或下一拍检查。
        let timeout = if let Some(w) = worker.as_ref() {
            if w.stop_sent {
                // 已要求工作线程退出（通道断开的强制收尾），等它结束即可。
                std::thread::sleep(POLL_INTERVAL);
                continue;
            }
            POLL_INTERVAL
        } else if let Some(at) = restart_at {
            let remain = at.saturating_duration_since(Instant::now());
            if remain.is_zero() {
                continue;
            }
            remain.min(POLL_INTERVAL)
        } else {
            // 没有工作线程也没有待执行的退避：回到顶部重新启动。
            continue;
        };

        if rx_closed {
            if let Some(w) = worker.as_mut() {
                if !w.stop_sent {
                    // 上一次外部通道断开已经触发了重启；新工作线程仍面对断开的外部通道，
                    // 记作一次新的通道断开异常，继续按退避/上限计数。
                    w.forced_kind = Some(ExitKind::Disconnected);
                    w.stop_sent = true;
                    let _ = w.tx.send(Command::Stop);
                }
                continue;
            }
            std::thread::sleep(timeout);
            continue;
        }

        match rx.recv_timeout(timeout) {
            Ok(Command::Stop) => {
                stopping = true;
                if let Some(w) = worker.as_mut() {
                    if !w.stop_sent {
                        let _ = w.tx.send(Command::Stop);
                        w.stop_sent = true;
                    }
                }
            }
            Ok(Command::Relocate(p)) => match worker.as_ref() {
                Some(w) if !w.stop_sent => {
                    if let Err(mpsc::SendError(cmd)) = w.tx.send(Command::Relocate(p)) {
                        if let Command::Relocate(p) = cmd {
                            pending_relocate = Some(p);
                        }
                    }
                }
                _ => pending_relocate = Some(p),
            },
            Ok(cmd @ (Command::Refresh | Command::Nudge)) => {
                if let Some(w) = worker.as_ref() {
                    if !w.stop_sent {
                        let _ = w.tx.send(cmd);
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                rx_closed = true;
                if let Some(w) = worker.as_mut() {
                    if !w.stop_sent {
                        // 外部命令通道断了但工作线程没收到 Stop：记为异常，让它收尾后按策略重启。
                        w.forced_kind = Some(ExitKind::Disconnected);
                        w.stop_sent = true;
                        let _ = w.tx.send(Command::Stop);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    fn wait_notice(
        notices: &Arc<Mutex<Vec<(String, String)>>>,
        needle: &str,
        timeout: Duration,
    ) -> (String, String) {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(hit) = notices
                .lock()
                .unwrap()
                .iter()
                .find(|(title, body)| title.contains(needle) || body.contains(needle))
                .cloned()
            {
                return hit;
            }
            assert!(
                Instant::now() < deadline,
                "等待通知“{needle}”超时；已收到 {:?}",
                *notices.lock().unwrap()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn waiting_worker(
        worker_tx: Sender<Command>,
        worker_rx: Receiver<Command>,
        started: mpsc::Sender<usize>,
        n: usize,
    ) -> std::io::Result<JoinHandle<()>> {
        std::thread::Builder::new()
            .name(format!("tt-test-worker-{n}"))
            .spawn(move || {
                let _keep_tx = worker_tx;
                let _ = started.send(n);
                loop {
                    match worker_rx.recv() {
                        Ok(Command::Stop) => return,
                        Ok(_) => continue,
                        Err(_) => return,
                    }
                }
            })
    }

    // ---------- 纯策略：快照 / 退避判定 ----------

    #[test]
    fn policy_backoff_doubles_and_caps() {
        let policy = RestartPolicy {
            base_delay: Duration::from_millis(100),
            max_delay: Duration::from_millis(1000),
            max_restarts: 8,
            healthy_after: Duration::from_secs(60),
        };
        let expected_ms = [100u64, 200, 400, 800, 1000, 1000, 1000, 1000];
        let mut state = RestartState::new(policy);
        assert_eq!(state.policy(), policy);
        for (i, ms) in expected_ms.iter().enumerate() {
            let attempt = i as u32 + 1;
            assert_eq!(
                state.on_exit(ExitKind::Panicked, Duration::ZERO),
                RestartDecision::Restart {
                    attempt,
                    delay: Duration::from_millis(*ms),
                }
            );
            assert_eq!(state.consecutive_failures(), attempt);
        }
        assert_eq!(
            state.snapshot(),
            PolicySnapshot {
                consecutive_failures: 8,
                remaining_restarts: 0,
                next_delay: None,
                exhausted: true,
            }
        );
        assert_eq!(
            state.on_exit(ExitKind::Panicked, Duration::ZERO),
            RestartDecision::GiveUp { failures: 9 }
        );
    }

    #[test]
    fn default_policy_gives_up_after_five_restarts() {
        let policy = RestartPolicy::default();
        assert_eq!(policy.base_delay, Duration::from_secs(1));
        assert_eq!(policy.max_delay, Duration::from_secs(60));
        assert_eq!(policy.max_restarts, 5);
        assert_eq!(policy.healthy_after, Duration::from_secs(60));
        let mut state = RestartState::new(policy);
        let expected_secs = [1u64, 2, 4, 8, 16];
        for (i, secs) in expected_secs.iter().enumerate() {
            let attempt = i as u32 + 1;
            assert_eq!(
                state.on_exit(ExitKind::Returned, Duration::from_millis(10)),
                RestartDecision::Restart {
                    attempt,
                    delay: Duration::from_secs(*secs),
                }
            );
            let snap = state.snapshot();
            assert_eq!(snap.consecutive_failures, attempt);
            assert_eq!(snap.remaining_restarts, 5 - attempt);
            assert_eq!(snap.exhausted, attempt == 5);
        }
        assert_eq!(
            state.snapshot(),
            PolicySnapshot {
                consecutive_failures: 5,
                remaining_restarts: 0,
                next_delay: None,
                exhausted: true,
            }
        );
        assert_eq!(
            state.on_exit(ExitKind::Panicked, Duration::ZERO),
            RestartDecision::GiveUp { failures: 6 }
        );
        assert_eq!(
            state.snapshot(),
            PolicySnapshot {
                consecutive_failures: 6,
                remaining_restarts: 0,
                next_delay: None,
                exhausted: true,
            }
        );
    }

    #[test]
    fn snapshot_reports_remaining_budget_and_next_delay() {
        let mut state = RestartState::new(RestartPolicy::default());
        assert_eq!(
            state.snapshot(),
            PolicySnapshot {
                consecutive_failures: 0,
                remaining_restarts: 5,
                next_delay: Some(Duration::from_secs(1)),
                exhausted: false,
            }
        );
        assert_eq!(
            state.on_exit(ExitKind::Panicked, Duration::ZERO),
            RestartDecision::Restart {
                attempt: 1,
                delay: Duration::from_secs(1),
            }
        );
        assert_eq!(
            state.on_exit(ExitKind::Disconnected, Duration::ZERO),
            RestartDecision::Restart {
                attempt: 2,
                delay: Duration::from_secs(2),
            }
        );
        assert_eq!(
            state.snapshot(),
            PolicySnapshot {
                consecutive_failures: 2,
                remaining_restarts: 3,
                next_delay: Some(Duration::from_secs(4)),
                exhausted: false,
            }
        );
    }

    #[test]
    fn healthy_uptime_resets_streak_but_short_uptime_does_not() {
        let policy = RestartPolicy::default();
        let mut state = RestartState::new(policy);
        for _ in 0..3 {
            assert!(matches!(
                state.on_exit(ExitKind::Panicked, Duration::ZERO),
                RestartDecision::Restart { .. }
            ));
        }
        assert_eq!(state.consecutive_failures(), 3);
        // 差 1ms 未达稳定阈值：仍属同一轮崩溃风暴，第 4 次重启退避 8s。
        assert_eq!(
            state.on_exit(ExitKind::Returned, Duration::from_millis(59_999)),
            RestartDecision::Restart {
                attempt: 4,
                delay: Duration::from_secs(8),
            }
        );
        // 恰好存活 60s：清零后本次异常算新一轮的第 1 次，重新从 1s 退避。
        assert_eq!(
            state.on_exit(ExitKind::Disconnected, Duration::from_secs(60)),
            RestartDecision::Restart {
                attempt: 1,
                delay: Duration::from_secs(1),
            }
        );
        assert_eq!(state.consecutive_failures(), 1);
        // 每次都稳定存活满阈值时永远不会耗尽重启预算。
        let mut state = RestartState::new(policy);
        for _ in 0..20 {
            assert_eq!(
                state.on_exit(ExitKind::Panicked, Duration::from_secs(60)),
                RestartDecision::Restart {
                    attempt: 1,
                    delay: Duration::from_secs(1),
                }
            );
        }
    }

    #[test]
    fn normal_stop_is_distinct_from_all_abnormal_exits() {
        let policy = RestartPolicy::default();
        let mut state = RestartState::new(policy);
        assert_eq!(
            state.on_exit(ExitKind::Panicked, Duration::ZERO),
            RestartDecision::Restart {
                attempt: 1,
                delay: Duration::from_secs(1),
            }
        );
        assert_eq!(
            state.on_exit(ExitKind::Stopped, Duration::ZERO),
            RestartDecision::Stop
        );
        assert_eq!(state.consecutive_failures(), 0);
        assert_eq!(
            state.snapshot(),
            PolicySnapshot {
                consecutive_failures: 0,
                remaining_restarts: 5,
                next_delay: Some(Duration::from_secs(1)),
                exhausted: false,
            }
        );
        assert!(ExitKind::Stopped.is_normal());
        for kind in [
            ExitKind::Panicked,
            ExitKind::Returned,
            ExitKind::Disconnected,
            ExitKind::SpawnFailed,
        ] {
            assert!(!kind.is_normal());
            let mut state = RestartState::new(policy);
            assert_eq!(
                state.on_exit(kind, Duration::ZERO),
                RestartDecision::Restart {
                    attempt: 1,
                    delay: Duration::from_secs(1),
                }
            );
            let (title, body) = restart_notice(1, policy.max_restarts, Duration::from_secs(1), kind);
            assert!(title.contains("采集已重启"));
            assert!(body.contains(kind.label()), "body={body}");
        }
    }

    #[test]
    fn zero_restart_budget_gives_up_on_first_failure() {
        let policy = RestartPolicy {
            max_restarts: 0,
            ..RestartPolicy::default()
        };
        let mut state = RestartState::new(policy);
        assert_eq!(
            state.snapshot(),
            PolicySnapshot {
                consecutive_failures: 0,
                remaining_restarts: 0,
                next_delay: None,
                exhausted: true,
            }
        );
        assert_eq!(
            state.on_exit(ExitKind::Panicked, Duration::ZERO),
            RestartDecision::GiveUp { failures: 1 }
        );
        assert_eq!(
            state.on_exit(ExitKind::Stopped, Duration::ZERO),
            RestartDecision::Stop
        );
        assert_eq!(state.consecutive_failures(), 0);
    }

    #[test]
    fn notices_mention_restart_limit_and_reason() {
        let (title, body) = give_up_notice(6, 5, ExitKind::Panicked);
        assert!(title.contains("已停止"));
        assert!(body.contains("6 次") && body.contains("5 次") && body.contains("线程 panic"));
        assert_eq!(fmt_wait(Duration::from_millis(500)), "500 毫秒");
        assert_eq!(fmt_wait(Duration::from_secs(2)), "2 秒");
        assert_eq!(fmt_wait(Duration::from_millis(1500)), "1.5 秒");
        let io_err = std::io::Error::other("no threads");
        let (_, body) = spawn_failed_notice(3, 5, Duration::from_secs(4), &io_err);
        assert!(body.contains("no threads") && body.contains("第 3/5 次"));
    }

    // ---------- 监督循环：注入脚本化工作线程 ----------

    #[test]
    fn supervise_restarts_panicking_worker_and_stops_normally() {
        let policy = RestartPolicy {
            base_delay: Duration::from_millis(20),
            max_delay: Duration::from_millis(40),
            max_restarts: 3,
            healthy_after: Duration::from_millis(500),
        };
        let (tx, rx) = mpsc::channel::<Command>();
        let spawn_count = Arc::new(AtomicUsize::new(0));
        let sc = spawn_count.clone();
        let notices = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let nlog = notices.clone();
        let (started_tx, started_rx) = mpsc::channel::<usize>();
        let spawn = move |worker_tx: Sender<Command>, worker_rx: Receiver<Command>| {
            let n = sc.fetch_add(1, Ordering::SeqCst) + 1;
            let started = started_tx.clone();
            std::thread::Builder::new()
                .name(format!("tt-test-worker-{n}"))
                .spawn(move || {
                    let _keep_tx = worker_tx;
                    let _ = started.send(n);
                    if n == 1 {
                        panic!("模拟采集线程崩溃");
                    }
                    loop {
                        match worker_rx.recv() {
                            Ok(Command::Stop) => return,
                            Ok(_) => continue,
                            Err(_) => return,
                        }
                    }
                })
        };
        let notify = move |title: &str, body: &str| {
            nlog.lock()
                .unwrap()
                .push((title.to_owned(), body.to_owned()));
        };
        let (done_tx, done_rx) = mpsc::channel::<()>();
        let sup = std::thread::spawn(move || {
            supervise(policy, rx, spawn, notify);
            let _ = done_tx.send(());
        });

        let mut started = Vec::new();
        while !started.contains(&2) {
            started.push(
                started_rx
                    .recv_timeout(Duration::from_secs(3))
                    .expect("等待工作线程自动重启超时"),
            );
        }
        let (title, body) = wait_notice(&notices, "采集已重启", Duration::from_secs(3));
        assert!(title.contains("采集已重启"));
        assert!(body.contains("第 1/3 次"), "body={body}");
        assert!(body.contains("线程 panic"), "body={body}");
        assert_eq!(spawn_count.load(Ordering::SeqCst), 2);

        // 正常 Stop：不重启、不再发异常通知，监督线程随工作线程收尾后退出。
        tx.send(Command::Stop).unwrap();
        done_rx
            .recv_timeout(Duration::from_secs(3))
            .expect("supervisor 未在 Stop 后退出");
        sup.join().unwrap();
        assert_eq!(spawn_count.load(Ordering::SeqCst), 2);
        assert_eq!(notices.lock().unwrap().len(), 1);
        assert_eq!(started_rx.try_recv().ok(), None);
    }

    #[test]
    fn supervise_restarts_when_worker_returns_early() {
        let policy = RestartPolicy {
            base_delay: Duration::from_millis(20),
            max_delay: Duration::from_millis(40),
            max_restarts: 3,
            healthy_after: Duration::from_millis(500),
        };
        let (tx, rx) = mpsc::channel::<Command>();
        let spawn_count = Arc::new(AtomicUsize::new(0));
        let sc = spawn_count.clone();
        let notices = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let nlog = notices.clone();
        let (started_tx, started_rx) = mpsc::channel::<usize>();
        let spawn = move |worker_tx: Sender<Command>, worker_rx: Receiver<Command>| {
            let n = sc.fetch_add(1, Ordering::SeqCst) + 1;
            if n == 1 {
                let started = started_tx.clone();
                std::thread::Builder::new()
                    .name("tt-test-early-return".to_owned())
                    .spawn(move || {
                        let _keep_tx = worker_tx;
                        let _ = started.send(n);
                        // 模拟 db::open 失败等 run 提前返回。
                    })
            } else {
                waiting_worker(worker_tx, worker_rx, started_tx.clone(), n)
            }
        };
        let notify = move |title: &str, body: &str| {
            nlog.lock()
                .unwrap()
                .push((title.to_owned(), body.to_owned()));
        };
        let (done_tx, done_rx) = mpsc::channel::<()>();
        let sup = std::thread::spawn(move || {
            supervise(policy, rx, spawn, notify);
            let _ = done_tx.send(());
        });
        assert_eq!(
            started_rx.recv_timeout(Duration::from_secs(3)).unwrap(),
            1
        );
        assert_eq!(
            started_rx.recv_timeout(Duration::from_secs(3)).unwrap(),
            2
        );
        let (_, body) = wait_notice(&notices, "采集已重启", Duration::from_secs(3));
        assert!(body.contains("采集循环提前返回"), "body={body}");
        assert!(body.contains("第 1/3 次"), "body={body}");
        assert_eq!(spawn_count.load(Ordering::SeqCst), 2);
        tx.send(Command::Stop).unwrap();
        done_rx
            .recv_timeout(Duration::from_secs(3))
            .expect("supervisor 未在 Stop 后退出");
        sup.join().unwrap();
        assert_eq!(notices.lock().unwrap().len(), 1);
    }

    #[test]
    fn supervise_restarts_on_external_disconnect_until_budget_exhausted() {
        let policy = RestartPolicy {
            base_delay: Duration::from_millis(20),
            max_delay: Duration::from_millis(40),
            max_restarts: 2,
            healthy_after: Duration::from_millis(500),
        };
        let (tx, rx) = mpsc::channel::<Command>();
        let spawn_count = Arc::new(AtomicUsize::new(0));
        let sc = spawn_count.clone();
        let notices = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let nlog = notices.clone();
        let (started_tx, started_rx) = mpsc::channel::<usize>();
        let spawn = move |worker_tx: Sender<Command>, worker_rx: Receiver<Command>| {
            let n = sc.fetch_add(1, Ordering::SeqCst) + 1;
            waiting_worker(worker_tx, worker_rx, started_tx.clone(), n)
        };
        let notify = move |title: &str, body: &str| {
            nlog.lock()
                .unwrap()
                .push((title.to_owned(), body.to_owned()));
        };
        let (done_tx, done_rx) = mpsc::channel::<()>();
        let sup = std::thread::spawn(move || {
            supervise(policy, rx, spawn, notify);
            let _ = done_tx.send(());
        });
        // 等首次工作线程启动后，丢掉全部外部发送端且不发 Stop：模拟通道断开。
        assert_eq!(
            started_rx.recv_timeout(Duration::from_secs(3)).unwrap(),
            1
        );
        drop(tx);
        done_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("连续通道断开应在重启预算耗尽后停止监督");
        sup.join().unwrap();
        assert_eq!(spawn_count.load(Ordering::SeqCst), 3, "首次 + 2 次自动重启");
        let ns = notices.lock().unwrap().clone();
        let restarts: Vec<_> = ns
            .iter()
            .filter(|(title, _)| title.contains("采集已重启"))
            .collect();
        assert_eq!(restarts.len(), 2, "通知={ns:?}");
        assert!(restarts[0].1.contains("第 1/2 次"), "{:?}", restarts[0]);
        assert!(restarts[1].1.contains("第 2/2 次"), "{:?}", restarts[1]);
        assert!(restarts.iter().all(|(_, body)| body.contains("命令通道断开")));
        let (last_title, last_body) = ns.last().expect("应有放弃重启通知");
        assert!(last_title.contains("已停止"), "{last_title}");
        assert!(
            last_body.contains("3 次")
                && last_body.contains("上限（2 次）")
                && last_body.contains("命令通道断开"),
            "{last_body}"
        );
    }

    #[test]
    fn supervise_stop_during_backoff_exits_without_restarting() {
        let policy = RestartPolicy {
            base_delay: Duration::from_millis(800),
            max_delay: Duration::from_millis(800),
            max_restarts: 3,
            healthy_after: Duration::from_millis(500),
        };
        let (tx, rx) = mpsc::channel::<Command>();
        let spawn_count = Arc::new(AtomicUsize::new(0));
        let sc = spawn_count.clone();
        let notices = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let nlog = notices.clone();
        let (started_tx, started_rx) = mpsc::channel::<usize>();
        let spawn = move |worker_tx: Sender<Command>, _worker_rx: Receiver<Command>| {
            let n = sc.fetch_add(1, Ordering::SeqCst) + 1;
            let started = started_tx.clone();
            std::thread::Builder::new()
                .name(format!("tt-test-crash-{n}"))
                .spawn(move || {
                    let _keep_tx = worker_tx;
                    let _ = started.send(n);
                    // 每次启动瞬间返回，模拟持续快速崩溃。
                })
        };
        let notify = move |title: &str, body: &str| {
            nlog.lock()
                .unwrap()
                .push((title.to_owned(), body.to_owned()));
        };
        let (done_tx, done_rx) = mpsc::channel::<()>();
        let sup = std::thread::spawn(move || {
            supervise(policy, rx, spawn, notify);
            let _ = done_tx.send(());
        });
        assert_eq!(
            started_rx.recv_timeout(Duration::from_secs(3)).unwrap(),
            1
        );
        // 留够时间让监督者发现首次退出并进入 800ms 退避。
        std::thread::sleep(Duration::from_millis(120));
        assert_eq!(spawn_count.load(Ordering::SeqCst), 1);
        let t0 = Instant::now();
        tx.send(Command::Stop).unwrap();
        done_rx
            .recv_timeout(Duration::from_millis(500))
            .expect("退避期间 Stop 应立即结束监督，而不是等满退避");
        sup.join().unwrap();
        assert!(t0.elapsed() < Duration::from_millis(500));
        assert_eq!(spawn_count.load(Ordering::SeqCst), 1, "退避期间不应发生重启");
        assert!(
            notices.lock().unwrap().is_empty(),
            "尚未真正重启前不应提示已重启：{:?}",
            *notices.lock().unwrap()
        );
    }

    // ---------- K04：退出等待接口 ----------

    static GLOBAL_STOP_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn stop_latch_wakes_all_waiters_and_is_sticky() {
        let latch = Arc::new(StopLatch::new());
        assert!(!latch.wait(Duration::ZERO));
        assert!(!latch.wait(Duration::from_millis(15)));
        let waiters: Vec<_> = (0..2)
            .map(|_| {
                let l = latch.clone();
                std::thread::spawn(move || l.wait(Duration::from_secs(2)))
            })
            .collect();
        std::thread::sleep(Duration::from_millis(15));
        latch.finish();
        for w in waiters {
            assert!(w.join().unwrap(), "finish 应唤醒全部等待者");
        }
        // sticky：已停止后重复调用立即返回 true
        let t0 = Instant::now();
        assert!(latch.wait(Duration::from_secs(2)));
        assert!(latch.wait(Duration::ZERO));
        assert!(t0.elapsed() < Duration::from_millis(100));
        // finish 幂等
        latch.finish();
        assert!(latch.wait(Duration::ZERO));
        // begin 为下一轮清零
        latch.begin();
        assert!(!latch.wait(Duration::from_millis(10)));
        latch.finish();
        assert!(latch.wait(Duration::ZERO));
    }

    #[test]
    fn wait_stopped_global_tracks_run_guard_and_is_repeatable() {
        let _serial = GLOBAL_STOP_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        {
            let _guard = RunGuard::begin();
            assert!(!wait_stopped(Duration::from_millis(15)));
        }
        assert!(wait_stopped(Duration::ZERO));
        assert!(wait_stopped(Duration::from_secs(1)));
        // 新一轮：先 begin 清掉上一轮 stopped，再让后台线程等待；Drop 后立即唤醒
        let guard = RunGuard::begin();
        let joiner = std::thread::spawn(|| wait_stopped(Duration::from_secs(2)));
        std::thread::sleep(Duration::from_millis(20));
        assert!(!joiner.is_finished(), "RunGuard 持有期间等待者不应返回");
        drop(guard);
        assert!(joiner.join().unwrap(), "RunGuard Drop 应唤醒等待者");
        // 恢复初始未启动/未停止状态，避免影响其它测试
        stop_latch().begin();
        assert!(!wait_stopped(Duration::ZERO));
    }

    #[test]
    fn run_marks_stopped_after_stop_and_join() {
        let _serial = GLOBAL_STOP_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        static RUN_N: AtomicUsize = AtomicUsize::new(0);
        let n = RUN_N.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "tt-supervisor-run-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut config = Config::default();
        config.location = Some(dir.to_string_lossy().to_string());
        let paths = Paths::resolve(&config);
        let log_path = paths.log.clone();
        let cfg = Arc::new(Mutex::new(config));
        let snap = Arc::new(Mutex::new(Snapshot::default()));
        let (tx, rx) = mpsc::channel::<Command>();
        let (done_tx, done_rx) = mpsc::channel::<()>();
        let worker_tx = tx.clone();
        let handle = std::thread::Builder::new()
            .name("tt-test-supervisor-run".to_owned())
            .spawn(move || {
                run(paths, cfg, snap, rx, worker_tx);
                let _ = done_tx.send(());
            })
            .unwrap();
        // 等真实采集线程启动（日志写入“采集启动”）后再确认监督者仍在运行
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            let started = std::fs::read_to_string(&log_path)
                .map(|s| s.contains("采集启动"))
                .unwrap_or(false);
            if started {
                break;
            }
            assert!(Instant::now() < deadline, "真实采集线程未在限时内启动");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            !wait_stopped(Duration::from_millis(20)),
            "采集运行中 wait_stopped 应超时返回 false"
        );
        // 发 Stop：supervisor 处理 Stop 并 join 采集线程后才应置 stopped
        tx.send(Command::Stop).unwrap();
        assert!(
            wait_stopped(Duration::from_secs(4)),
            "Stop 后 wait_stopped 应在限时内返回 true"
        );
        done_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("Stop 后监督线程应退出");
        handle.join().unwrap();
        // 可重复等待：已停止后立即返回 true
        let t0 = Instant::now();
        assert!(wait_stopped(Duration::ZERO));
        assert!(wait_stopped(Duration::from_secs(1)));
        assert!(t0.elapsed() < Duration::from_millis(100));
        // 第二次 Stop（外部接收端随监督线程结束已关闭）不会卡死/阻塞
        assert!(tx.send(Command::Stop).is_err());
        // 采集线程 Stop 分支落库成功后写入“采集停止”
        let log_text = std::fs::read_to_string(&log_path).unwrap_or_default();
        assert!(log_text.contains("采集停止"), "log={log_text}");
        // 恢复全局初始未停止状态并清理临时数据
        stop_latch().begin();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
