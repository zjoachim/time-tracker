//! 采集线程：每秒采样前台程序，累计时长，按间隔落库。
//!
//! 与 v3 的差异：v4 先用轮询实现（1s 精度），后续再换 SetWinEventHook 做即时切换。

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::config::{Config, Paths, log};
use crate::db;
use crate::win;

/// 持续有声挂机封顶：连续有声达到 2 小时视为挂机（对齐 v3 的 AUDIO_IDLE_CAP）。
pub const AUDIO_IDLE_CAP_SECS: u64 = 2 * 60 * 60;
pub const AUDIO_IDLE_CAP: Duration = Duration::from_secs(AUDIO_IDLE_CAP_SECS);

/// 空闲有声挂机的纯状态机（只依赖传入时间，便于单测）。
///
/// 只有系统空闲且后台有声（raw_idle && playing）且不是休眠跳段（gap）时才累计；
/// 连续满 2 小时后这一拍返回 resting=true 并清空起点，下一拍若仍空闲有声则重新从 0 计。
#[derive(Debug, Clone, Default)]
pub struct AudioIdleTracker {
    /// 连续有声空闲开始的时刻；任何打断都会清空。
    audio_since: Option<Instant>,
}

impl AudioIdleTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn audio_since(&self) -> Option<Instant> {
        self.audio_since
    }

    /// 驱动一拍。playing 由调用方传入 raw_idle && audio::is_audio_playing()。
    /// 返回本拍是否应按挂机处理（resting）：
    /// - 非空闲、未播放或 gap：清空计时；仅 raw_idle && !playing 为普通空闲；
    /// - 空闲且播放：首次记录起点；距起点达到 AUDIO_IDLE_CAP 的当拍返回 true 并清空。
    pub fn tick(&mut self, now: Instant, raw_idle: bool, playing: bool, gap: bool) -> bool {
        if gap || !raw_idle || !playing {
            self.audio_since = None;
            return raw_idle && !playing;
        }
        let since = *self.audio_since.get_or_insert(now);
        if now.saturating_duration_since(since) >= AUDIO_IDLE_CAP {
            self.audio_since = None;
            true
        } else {
            false
        }
    }
}

/// Stop 前最后一段的可补记上限：上一拍到 Stop 超过 5 秒视为休眠/卡顿，不补记。
const STOP_TAIL_MAX: Duration = Duration::from_secs(5);

/// Stop 前最后一段的补记秒数：仅 0 < elapsed <= 5s 才补。
/// 1 秒采样节拍下，四舍五入后钳制在 1 秒：不足半秒的尾巴保底记 1 秒（尽量不丢），
/// Stop 延迟到 1~5 秒也最多记 1 秒（不额外多记）。
pub fn final_tail_seconds(elapsed: Duration) -> u64 {
    if elapsed.is_zero() || elapsed > STOP_TAIL_MAX {
        return 0;
    }
    elapsed.as_secs_f64().round().clamp(1.0, 1.0) as u64
}

/// 收到 Stop 时补记上一拍以来最后不足一拍的时长。
/// 仅当上一拍处于计时状态（非 gap、非 resting 且 last_active 为 Some）且
/// 0 < now - last <= 5s 时，给 last_active 对应应用（小写键）补记 1 秒；
/// 返回实际补记的秒数（0 表示未补记）。
pub fn settle_stop_pending(
    now: Instant,
    last: Instant,
    last_gap: bool,
    last_resting: bool,
    last_active: Option<&str>,
    pending: &mut BTreeMap<String, (String, u64)>,
) -> u64 {
    if last_gap || last_resting {
        return 0;
    }
    let Some(exe) = last_active else {
        return 0;
    };
    let elapsed = now.saturating_duration_since(last);
    let secs = final_tail_seconds(elapsed);
    if secs == 0 {
        return 0;
    }
    let entry = pending
        .entry(exe.to_lowercase())
        .or_insert_with(|| (exe.to_owned(), 0));
    entry.1 = entry.1.saturating_add(secs);
    secs
}

#[derive(Debug, Clone, Default)]
pub struct Data {
    /// 今日各应用（按今日时长降序）
    pub today: Vec<db::Row>,
    pub today_map: BTreeMap<String, u64>,
    /// 今日每小时
    pub hourly: [u64; 24],
    /// 全部累计 top N（按累计降序）
    pub cumulative: Vec<db::Row>,
    pub cumulative_map: BTreeMap<String, u64>,
    pub grand_total: u64,
    /// 最近 7 天：日期 + 24 小时 + 当天合计（新→旧）
    pub heat: Vec<(String, [u64; 24], u64)>,
    /// 分类合计（累计口径）
    pub categories: Vec<(String, u64)>,
    /// 历史：日期 + 当天合计 + 应用数（新→旧，最近 30 天）
    pub history: Vec<(String, u64, u32)>,
    /// 历史每天的明细（date -> 当天各应用）
    pub day_details: BTreeMap<String, Vec<db::Row>>,
    /// 全部分类管理用应用列表
    pub all_apps: Vec<db::Row>,
    /// app.name -> 显示名
    pub labels: BTreeMap<String, String>,
    /// app.name -> exe 路径
    pub exes: BTreeMap<String, String>,
    /// 趋势下拉候选（按累计时长降序）
    pub trend_choices: Vec<String>,
    /// 趋势：应用 -> 最近 14 天连续序列（旧→新，缺日补 0）
    pub trend_series: BTreeMap<String, Vec<(String, u64)>>,
    /// 兼容旧字段
    pub trend_app: String,
    pub trend: Vec<(String, u64)>,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub date: String,
    pub current: String,
    pub today_total: u64,
    pub rows: Vec<db::Row>,
    pub idle: bool,
    pub db_path: String,
    pub data: Data,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            date: chrono::Local::now().format("%Y-%m-%d").to_string(),
            current: "等待数据…".to_owned(),
            today_total: 0,
            rows: Vec::new(),
            idle: false,
            db_path: String::new(),
            data: Data::default(),
        }
    }
}

/// 一次性从数据库取出完整快照（不启动采集线程，供自检/导出用）。
pub fn snapshot_once(paths: &Paths) -> Snapshot {
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let mut snap = Snapshot::default();
    snap.date = today.clone();
    if let Ok(conn) = db::open(&paths.db) {
        let data = build_data(&conn, &today);
        snap.today_total = data.today.iter().map(|r| r.seconds).sum::<u64>();
        snap.rows = data.today.clone();
        snap.current = "自检".to_owned();
        snap.db_path = paths.db.display().to_string();
        snap.data = data;
    }
    snap
}

/// 把所有页面要的数据一次算出来（每 2 秒一次，库很小，索引齐全）。
pub fn build_data(conn: &rusqlite::Connection, today: &str) -> Data {
    let today_rows = db::today(conn, today).unwrap_or_default();
    let today_map: BTreeMap<String, u64> =
        today_rows.iter().map(|r| (r.name.clone(), r.seconds)).collect();
    let cumulative = db::all_apps(conn);
    let cumulative_map: BTreeMap<String, u64> =
        cumulative.iter().map(|r| (r.name.clone(), r.seconds)).collect();

    // 最近 7 天（含今天，旧→新）
    let mut dates = Vec::with_capacity(7);
    for i in (0..7).rev() {
        let d = chrono::Local::now() - chrono::Duration::days(i);
        dates.push(d.format("%Y-%m-%d").to_string());
    }
    let heat_raw = db::heat(conn, &dates);
    let heat: Vec<(String, [u64; 24], u64)> = dates
        .iter()
        .cloned()
        .zip(heat_raw.into_iter().map(|(slots, total)| (slots, total)))
        .map(|(d, (s, t))| (d, s, t))
        .collect();

    let history = db::history(conn, 30);
    let mut day_details = BTreeMap::new();
    let mut labels: BTreeMap<String, String> = BTreeMap::new();
    for r in &today_rows {
        labels.insert(r.name.clone(), r.display.clone());
    }
    for r in &cumulative {
        labels.insert(r.name.clone(), r.display.clone());
    }
    for (date, _, _) in &history {
        let rows = db::day_apps(conn, date);
        for r in &rows {
            labels.entry(r.name.clone()).or_insert_with(|| r.display.clone());
        }
        day_details.insert(date.clone(), rows);
    }
    let exes = db::exes(conn);

    // 趋势候选覆盖全部累计应用（不再截断前 40）；一次 GROUP BY 批量取 14 天序列，缺日/缺应用补 0。
    let trend_choices: Vec<String> = cumulative.iter().map(|r| r.name.clone()).collect();
    let trend_series = db::app_daily_all(conn, &trend_choices, 14, today);
    let first = trend_choices.first().cloned().unwrap_or_default();
    let trend = trend_series.get(&first).cloned().unwrap_or_default();

    Data {
        today: today_rows,
        today_map,
        hourly: db::hourly_today(conn, today),
        cumulative,
        cumulative_map,
        grand_total: db::grand_total(conn),
        heat,
        categories: db::categories(conn),
        history,
        day_details,
        all_apps: db::all_apps(conn),
        labels,
        exes,
        trend_choices,
        trend_series,
        trend_app: first,
        trend,
    }
}

pub enum Command {
    Stop,
    /// 界面改了库（分类/别名等）：下一拍立刻重建快照。
    Refresh,
    /// 前台切换事件唤醒（SetWinEventHook 回调发出）。
    Nudge,
    /// 数据目录切换：先把旧缓冲落库，再打开新库。
    Relocate(Paths),
}

/// 当前采集线程的命令发送端。采集线程重启后由新的 run 重新绑定，
/// WinEvent 监听线程只启动一次，避免每次重启泄漏一个钩子线程。
static WATCH_TX: OnceLock<Mutex<Option<mpsc::Sender<Command>>>> = OnceLock::new();
static WATCH_HOOK_STARTED: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn fg_event(
    _hook: windows::Win32::UI::Accessibility::HWINEVENTHOOK,
    event: u32,
    _hwnd: windows::Win32::Foundation::HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == windows::Win32::UI::WindowsAndMessaging::EVENT_SYSTEM_FOREGROUND {
        if let Some(slot) = WATCH_TX.get() {
            if let Ok(guard) = slot.lock() {
                if let Some(tx) = guard.as_ref() {
                    let _ = tx.send(Command::Nudge);
                }
            }
        }
    }
}

/// 事件驱动：前台窗口一变就唤醒采集线程（1 秒 recv_timeout 仍作兜底）。
///
/// 采集线程异常退出后会被监督线程重建；每次调用只把发送端重绑到最新线程，
/// 钩子消息循环线程仅启动一次，重启不会累积监听线程。
fn spawn_foreground_watcher(tx: mpsc::Sender<Command>) {
    let slot = WATCH_TX.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = slot.lock() {
        *guard = Some(tx);
    }
    if WATCH_HOOK_STARTED
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("tt-winevent".to_owned())
        .spawn(|| unsafe {
            use windows::Win32::UI::Accessibility::SetWinEventHook;
            use windows::Win32::UI::WindowsAndMessaging::{
                DispatchMessageW, GetMessageW, TranslateMessage, EVENT_SYSTEM_FOREGROUND,
                MSG, WINEVENT_OUTOFCONTEXT,
            };
            let hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(fg_event),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            if hook.0.is_null() {
                return;
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = windows::Win32::UI::Accessibility::UnhookWinEvent(hook);
        });
    if spawned.is_err() {
        // 启动失败：允许下一次采集线程启动时再试；1 秒轮询兜底仍然有效。
        WATCH_HOOK_STARTED.store(false, Ordering::SeqCst);
    }
}

pub fn run(
    mut paths: Paths,
    cfg: Arc<Mutex<Config>>,
    snap: Arc<Mutex<Snapshot>>,
    rx: mpsc::Receiver<Command>,
    tx: mpsc::Sender<Command>,
) {
    let mut conn = match db::open(&paths.db) {
        Ok(c) => c,
        Err(e) => {
            log(&paths.log, &format!("打开数据库失败：{e}"));
            return;
        }
    };
    let keep = cfg.lock().map(|c| c.retention_days).unwrap_or(0);
    if keep > 0 {
        let _ = db::purge_older_than(&conn, keep);
    }
    spawn_foreground_watcher(tx);
    eprintln!("[tt] 采集线程就绪 · db={}", paths.db.display());
    log(&paths.log, &format!("采集启动 · 数据库={}", paths.db.display()));

    let mut pending: BTreeMap<String, (String, u64)> = BTreeMap::new();
    let mut last = Instant::now();
    let mut last_flush = Instant::now();
    let mut current = "空闲".to_owned();
    let mut last_active: Option<String> = None;
    let mut data = Data::default();
    let mut heavy_tick = Instant::now();
    let mut audio_idle = AudioIdleTracker::new();
    // 上一拍的状态：Stop 到来时据此判断能否补记最后一段（初始尚未采样 -> 不可补记）。
    let mut last_gap = true;
    let mut last_resting = false;

    loop {
        match rx.recv_timeout(Duration::from_millis(1000)) {
            Ok(Command::Stop) => {
                let now = Instant::now();
                // Stop 可能落在两拍之间：先结算上一拍以来最后不足一拍的计时，再统一落库。
                settle_stop_pending(
                    now,
                    last,
                    last_gap,
                    last_resting,
                    last_active.as_deref(),
                    &mut pending,
                );
                match db::add_batch(&mut conn, &pending, chrono::Local::now()) {
                    Ok(_) => {
                        pending.clear();
                        log(&paths.log, "采集停止");
                    }
                    Err(e) => {
                        // 落库失败时不清空 pending；随后返回，避免带着未落库数据继续空转。
                        log(&paths.log, &format!("采集停止前落库失败：{e}"));
                    }
                }
                return;
            }
            Ok(Command::Refresh) => {
                heavy_tick = Instant::now() - Duration::from_secs(5);
            }
            Ok(Command::Nudge) => {}
            Ok(Command::Relocate(new_paths)) => {
                let _ = db::add_batch(&mut conn, &pending, chrono::Local::now());
                pending.clear();
                last_active = None;
                last_gap = true;
                last_resting = false;
                match db::open(&new_paths.db) {
                    Ok(c) => {
                        conn = c;
                        paths = new_paths;
                        data = Data::default();
                        current = "空闲".to_owned();
                        last = Instant::now();
                        last_flush = Instant::now();
                        heavy_tick = Instant::now() - Duration::from_secs(5);
                        log(&paths.log, &format!("数据目录已切换 · 数据库={}", paths.db.display()));
                    }
                    Err(e) => {
                        log(&paths.log, &format!("切换数据目录失败：{e}"));
                    }
                }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }

        let now = Instant::now();
        let elapsed = now.duration_since(last).as_secs_f64();
        let gap = elapsed > 5.0; // 休眠/待机跳段
        let count = if gap { 0.0 } else { elapsed.min(2.0) };
        last = now;

        // 设置页改完立即生效：每拍读一次当前配置（锁内只拷贝两个整数）
        let (idle_secs, save_secs) = cfg
            .lock()
            .map(|c| (c.idle_threshold, c.save_interval))
            .unwrap_or((120, 5));
        let raw_idle = win::idle_millis() / 1000 >= idle_secs;
        // 系统空闲但后台有声（看视频/听歌）：仍算当前前台应用在看；
        // 连续有声满 2 小时则这一拍按挂机处理，若仍有声下一拍重新起算。
        let playing = raw_idle && crate::audio::is_audio_playing();
        let resting = audio_idle.tick(now, raw_idle, playing, gap);
        last_gap = gap;
        last_resting = resting;

        if !gap {
            let active = if resting {
                None
            } else {
                win::foreground_exe_info().filter(|(name, _)| !win::is_self(name))
            };
            let active_name = active.as_ref().map(|(name, _)| name.clone());
            if active_name != last_active {
                // 切应用立即把上一段的累计落库，避免崩溃/睡眠丢分钟
                if !pending.is_empty() {
                    if let Err(e) = db::add_batch(&mut conn, &pending, chrono::Local::now()) {
                        log(&paths.log, &format!("切换落库失败：{e}"));
                    } else {
                        pending.clear();
                    }
                }
                last_flush = Instant::now();
                last_active = active_name;
            }
            match active {
                Some((name, path)) => {
                    // 顶栏当前应用与列表/统计共用别名优先规则；改名后下一拍（约 1s）同步，不再显示原始 exe 默认名。
                    current = db::display_with_alias(&conn, &name);
                    // 键是归一化文件名（app.name）；值里保存完整 exe 路径供 Shell 提取真实图标。
                    let entry = pending.entry(name.to_lowercase()).or_insert((path.clone(), 0));
                    if !path.is_empty() {
                        entry.0 = path;
                    }
                    entry.1 += count.round() as u64;
                    if count > 0.0 && entry.1 == 0 {
                        entry.1 = 1;
                    }
                }
                None => {
                    if resting {
                        current = "空闲".to_owned();
                    }
                }
            }
        }

        if last_flush.elapsed() >= Duration::from_secs(save_secs as u64) {
            last_flush = Instant::now();
            if let Err(e) = db::add_batch(&mut conn, &pending, chrono::Local::now()) {
                log(&paths.log, &format!("落库失败：{e}"));
            } else {
                pending.clear();
            }
        }

        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        // 聚合查询每 2 秒算一次（库小、索引全，但没必要每秒全量重算）
        if heavy_tick.elapsed() >= Duration::from_secs(2) {
            heavy_tick = Instant::now();
            data = build_data(&conn, &today);
        }
        let total: u64 = data.today.iter().map(|r| r.seconds).sum();
        if let Ok(mut guard) = snap.lock() {
            *guard = Snapshot {
                date: today,
                current: current.clone(),
                today_total: total,
                rows: data.today.clone(),
                idle: resting,
                db_path: paths.db.display().to_string(),
                data: data.clone(),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_idle_cap_keeps_counting_until_two_hours_then_restarts_window() {
        assert_eq!(AUDIO_IDLE_CAP_SECS, 7200);
        assert_eq!(AUDIO_IDLE_CAP, Duration::from_secs(2 * 3600));
        let t0 = Instant::now();
        let mut tracker = AudioIdleTracker::new();
        assert!(!tracker.tick(t0, true, true, false));
        assert_eq!(tracker.audio_since(), Some(t0));
        assert!(!tracker.tick(t0 + Duration::from_secs(3600), true, true, false));
        assert!(!tracker.tick(
            t0 + Duration::from_secs(3600 + 59 * 60),
            true,
            true,
            false
        ));
        assert!(!tracker.tick(
            t0 + AUDIO_IDLE_CAP - Duration::from_millis(1),
            true,
            true,
            false
        ));
        assert_eq!(tracker.audio_since(), Some(t0));
        // 满 2h：本拍切挂机并清空起点
        assert!(tracker.tick(t0 + AUDIO_IDLE_CAP, true, true, false));
        assert_eq!(tracker.audio_since(), None);
        // 下一拍若仍空闲有声：重新从 0 计，而不是立刻又挂机
        let next = t0 + AUDIO_IDLE_CAP + Duration::from_secs(1);
        assert!(!tracker.tick(next, true, true, false));
        assert_eq!(tracker.audio_since(), Some(next));
        assert!(!tracker.tick(
            next + AUDIO_IDLE_CAP - Duration::from_millis(1),
            true,
            true,
            false
        ));
        assert!(tracker.tick(next + AUDIO_IDLE_CAP, true, true, false));
        assert_eq!(tracker.audio_since(), None);
    }

    #[test]
    fn audio_idle_activity_interrupts_and_resets_timer() {
        let t0 = Instant::now();
        let mut tracker = AudioIdleTracker::new();
        assert!(!tracker.tick(t0, true, true, false));
        // 用户回来活动：raw_idle=false，立即清空连续计时
        assert!(!tracker.tick(t0 + Duration::from_secs(3600), false, false, false));
        assert_eq!(tracker.audio_since(), None);
        // 再次空闲有声：从恢复时刻重新起算
        let resume = t0 + Duration::from_secs(3600 + 1);
        assert!(!tracker.tick(resume, true, true, false));
        assert_eq!(tracker.audio_since(), Some(resume));
        // 距最初 t0 已 2h，但距 resume 仅 3599s：仍在计时，不误切挂机
        assert!(!tracker.tick(t0 + AUDIO_IDLE_CAP, true, true, false));
        assert_eq!(tracker.audio_since(), Some(resume));
        assert!(!tracker.tick(
            resume + AUDIO_IDLE_CAP - Duration::from_millis(1),
            true,
            true,
            false
        ));
        assert!(tracker.tick(resume + AUDIO_IDLE_CAP, true, true, false));
        assert_eq!(tracker.audio_since(), None);
    }

    #[test]
    fn audio_idle_pause_and_gap_reset_timer() {
        let t0 = Instant::now();
        let mut tracker = AudioIdleTracker::new();
        assert!(!tracker.tick(t0, true, true, false));
        // 空闲但暂停播放：本拍算普通空闲（resting=true）并清空计时
        assert!(tracker.tick(
            t0 + Duration::from_secs(3600),
            true,
            false,
            false
        ));
        assert_eq!(tracker.audio_since(), None);
        // 恢复播放：重新起算，不被暂停前的 1h 提前触发
        let resume = t0 + Duration::from_secs(3600 + 10);
        assert!(!tracker.tick(resume, true, true, false));
        assert_eq!(tracker.audio_since(), Some(resume));
        assert!(!tracker.tick(t0 + AUDIO_IDLE_CAP, true, true, false));
        assert_eq!(tracker.audio_since(), Some(resume));
        // 暂停后一直未播放：保持 resting=true 且无计时
        assert!(tracker.tick(resume + Duration::from_secs(1), true, false, false));
        assert_eq!(tracker.audio_since(), None);

        // gap（休眠/待机回来）即使已超过 2h 也先清空计时，不把 gap 当挂机封顶拍
        let mut gap_tracker = AudioIdleTracker::new();
        assert!(!gap_tracker.tick(t0, true, true, false));
        let after_wake = t0 + AUDIO_IDLE_CAP + Duration::from_secs(10);
        assert!(!gap_tracker.tick(after_wake, true, true, true));
        assert_eq!(gap_tracker.audio_since(), None);
        // 醒后下一拍正常开始新窗口
        let fresh = after_wake + Duration::from_secs(1);
        assert!(!gap_tracker.tick(fresh, true, true, false));
        assert_eq!(gap_tracker.audio_since(), Some(fresh));
        assert!(!gap_tracker.tick(
            fresh + AUDIO_IDLE_CAP - Duration::from_millis(1),
            true,
            true,
            false
        ));
        assert!(gap_tracker.tick(fresh + AUDIO_IDLE_CAP, true, true, false));
    }

    struct TempDb {
        dir: std::path::PathBuf,
    }
    impl Drop for TempDb {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
    fn temp_db(tag: &str) -> (TempDb, rusqlite::Connection) {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "tt-collector-{}-{}-{}",
            tag,
            std::process::id(),
            n
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let conn = db::open(&dir.join("time-tracker.db")).expect("open temp db");
        (TempDb { dir }, conn)
    }

    const TREND_TODAY: &str = "2026-12-26";

    /// 45 个累计应用（超过原 40 上限），并构造窗口内/窗口外/无记录/仅第 45 名等日记录。
    fn seed_trend_db(conn: &rusqlite::Connection) -> Vec<String> {
        let names: Vec<String> = (0..45).map(|i| format!("App{i:02}.exe")).collect();
        for (i, name) in names.iter().enumerate() {
            conn.execute(
                "INSERT INTO app(name, total_seconds) VALUES(?1, ?2)",
                rusqlite::params![name, (1000 - i as i64) * 10],
            )
            .unwrap();
        }
        let id_of = |name: &str| -> i64 {
            conn.query_row(
                "SELECT id FROM app WHERE name = ?1",
                rusqlite::params![name],
                |r| r.get(0),
            )
            .unwrap()
        };
        // App00: 记录在 14 天窗口之外（12-12 是窗口首日 12-13 的前一天）
        // App01: 窗口内完全没有 day 记录（仅靠 total_seconds 进入累计榜）
        // App02: 窗口内首日、中间、今天各有记录
        // App44: 累计榜第 45 名（原 take(40) 会丢掉），窗口内 12-25 有记录
        let rows = [
            ("App00.exe", "2026-12-12", 50i64),
            ("App02.exe", "2026-12-13", 5),
            ("App02.exe", "2026-12-20", 33),
            ("App02.exe", "2026-12-26", 77),
            ("App44.exe", "2026-12-25", 12),
        ];
        for (name, date, secs) in rows {
            conn.execute(
                "INSERT INTO day(app_id, date, seconds) VALUES(?1, ?2, ?3)",
                rusqlite::params![id_of(name), date, secs],
            )
            .unwrap();
        }
        names
    }

    #[test]
    fn app_daily_all_matches_per_app_queries_for_45_apps() {
        let (_tmp, conn) = temp_db("f02-bulk");
        let names = seed_trend_db(&conn);
        let bulk = db::app_daily_all(&conn, &names, 14, TREND_TODAY);
        assert_eq!(bulk.len(), names.len());
        for name in &names {
            let one = db::app_daily(&conn, name, 14, TREND_TODAY);
            assert_eq!(one.len(), 14, "应覆盖 14 天: {name}");
            assert_eq!(bulk.get(name), Some(&one), "批量与逐个查询不一致: {name}");
        }
        // 窗口首尾日期正确，缺失日期补 0
        let app02 = &bulk["App02.exe"];
        assert_eq!(app02.first(), Some(&("2026-12-13".to_owned(), 5)));
        assert_eq!(app02.last(), Some(&("2026-12-26".to_owned(), 77)));
        assert_eq!(app02.iter().map(|(_, s)| *s).sum::<u64>(), 5 + 33 + 77);
        // 14 天中 3 天有记录，其余 11 天补 0
        assert_eq!(app02.iter().filter(|(_, s)| *s == 0).count(), 11);
        // 窗口外记录不计；窗口内无记录的应用全 0 补齐
        assert_eq!(bulk["App00.exe"].iter().map(|(_, s)| *s).sum::<u64>(), 0);
        assert!(bulk["App01.exe"].iter().all(|(_, s)| *s == 0));
        assert_eq!(bulk["App44.exe"].iter().map(|(_, s)| *s).sum::<u64>(), 12);
        // 与原 app_daily 的 COLLATE NOCASE 一致：小写名也能拿到同名应用序列
        let lower = db::app_daily_all(&conn, &["app02.exe".to_owned()], 14, TREND_TODAY);
        assert_eq!(
            lower["app02.exe"],
            db::app_daily(&conn, "app02.exe", 14, TREND_TODAY)
        );
        assert_eq!(lower["app02.exe"].iter().map(|(_, s)| *s).sum::<u64>(), 115);
    }

    #[test]
    fn build_data_trend_candidates_cover_all_apps_and_zero_fill() {
        let (_tmp, conn) = temp_db("f02-build");
        let names = seed_trend_db(&conn);
        let data = build_data(&conn, TREND_TODAY);
        // 候选不再截断为 40：45 个累计应用全部保留，顺序仍按累计时长降序
        assert_eq!(data.trend_choices.len(), 45);
        assert_eq!(data.trend_choices, names);
        assert!(data.trend_choices.contains(&"App44.exe".to_owned()));
        // 每个候选都有一份 14 天序列，且与原逐个查询一致
        assert_eq!(data.trend_series.len(), 45);
        for name in &data.trend_choices {
            let expected = db::app_daily(&conn, name, 14, TREND_TODAY);
            assert_eq!(
                data.trend_series.get(name),
                Some(&expected),
                "趋势序列不一致: {name}"
            );
        }
        // 兼容字段 trend_app / trend 指向累计第一，且窗口内无记录时全 0
        assert_eq!(data.trend_app, "App00.exe");
        assert_eq!(data.trend, data.trend_series["App00.exe"]);
        assert_eq!(data.trend.len(), 14);
        assert!(data.trend.iter().all(|(_, s)| *s == 0));
        // 超过原第 40 个的应用也能取到真实序列
        let app44 = &data.trend_series["App44.exe"];
        assert_eq!(
            app44.iter().find(|(d, _)| d == "2026-12-25").cloned(),
            Some(("2026-12-25".to_owned(), 12))
        );
        assert_eq!(data.trend_series["App01.exe"].len(), 14);
        assert!(data
            .trend_series["App01.exe"]
            .iter()
            .all(|(_, s)| *s == 0));
    }

    #[test]
    fn final_tail_seconds_rounds_and_caps_at_one_second() {
        assert_eq!(final_tail_seconds(Duration::ZERO), 0);
        // 不足半秒的尾巴四舍五入会变 0，保底记 1 秒尽量不丢
        assert_eq!(final_tail_seconds(Duration::from_millis(1)), 1);
        assert_eq!(final_tail_seconds(Duration::from_millis(400)), 1);
        assert_eq!(final_tail_seconds(Duration::from_millis(500)), 1);
        // 1~5 秒内最多也只记 1 秒
        assert_eq!(final_tail_seconds(Duration::from_millis(1200)), 1);
        assert_eq!(final_tail_seconds(Duration::from_millis(3400)), 1);
        assert_eq!(final_tail_seconds(Duration::from_secs(5)), 1);
        // 超过 5 秒不补记
        assert_eq!(final_tail_seconds(Duration::from_millis(5001)), 0);
        assert_eq!(final_tail_seconds(Duration::from_secs(30)), 0);
    }

    #[test]
    fn settle_stop_pending_credits_only_last_counting_tick() {
        let last = Instant::now();
        let now = last + Duration::from_millis(400);
        let mut pending: BTreeMap<String, (String, u64)> = BTreeMap::new();

        // 上拍在计时：补记到 last_active 对应应用（小写键、保留原 exe 名）
        assert_eq!(
            settle_stop_pending(now, last, false, false, Some("Chrome.EXE"), &mut pending),
            1
        );
        assert_eq!(
            pending.get("chrome.exe"),
            Some(&("Chrome.EXE".to_owned(), 1))
        );

        // pending 已有该应用时累加，不覆盖
        pending.get_mut("chrome.exe").unwrap().1 = 10;
        assert_eq!(
            settle_stop_pending(
                last + Duration::from_millis(1500),
                last,
                false,
                false,
                Some("Chrome.EXE"),
                &mut pending
            ),
            1
        );
        assert_eq!(
            pending.get("chrome.exe"),
            Some(&("Chrome.EXE".to_owned(), 11))
        );

        // 上一拍是 gap / resting、没有 last_active、elapsed=0 或 >5s：都不补记
        let before = pending.clone();
        assert_eq!(
            settle_stop_pending(now, last, true, false, Some("Code.exe"), &mut pending),
            0
        );
        assert_eq!(
            settle_stop_pending(now, last, false, true, Some("Code.exe"), &mut pending),
            0
        );
        assert_eq!(
            settle_stop_pending(now, last, false, false, None, &mut pending),
            0
        );
        assert_eq!(
            settle_stop_pending(last, last, false, false, Some("Code.exe"), &mut pending),
            0
        );
        assert_eq!(
            settle_stop_pending(
                last + Duration::from_millis(5001),
                last,
                false,
                false,
                Some("Code.exe"),
                &mut pending
            ),
            0
        );
        assert_eq!(pending, before);

        // 5s 边界内：即便 elapsed 已 5s，也只补 1 秒
        assert_eq!(
            settle_stop_pending(
                last + Duration::from_secs(5),
                last,
                false,
                false,
                Some("Code.exe"),
                &mut pending
            ),
            1
        );
        assert_eq!(
            pending.get("code.exe"),
            Some(&("Code.exe".to_owned(), 1))
        );
    }
}