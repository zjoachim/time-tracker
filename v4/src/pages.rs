//! 8 个页面的绘制。全部纯 CPU，只依赖 render 的画布/字形表和数据快照。
//!
//! 约定：页面函数拿到只读的 Snapshot + 可变的 PageUi（滚动位置、选择的应用、番茄钟状态、
//! 动效状态），不碰数据库、不碰文件，渲染期间没有副作用。

use std::time::Instant;

use crate::anim::{self, Ease, ScrollSpring, Tween};
use crate::collector::Snapshot;
use crate::config::Config;
use crate::render::Canvas;
use crate::startup;
use crate::theme::{self, Rgb};

mod dirstats;

pub const N_ACTIONS: usize = 34;

pub struct PageUi {
    pub history_scroll: usize,
    pub trend_index: usize,
    pub picker_open: bool,
    pub picker_scroll: usize,
    pub overview_scroll: usize,
    pub cumulative_scroll: usize,
    pub category_scroll: usize,
    /// 鍘嗗彶椤靛綋鍓嶉€変腑鐨勬棩鏈燂紙绌?= 榛樿鏈€杩戜竴澶╋級
    pub history_selected: String,
    /// 图表页：0=饼图 1=柱状图；0=今日 1=累计
    pub chart_type: u8,
    pub chart_scope: u8,
    /// 分类页右键改名目标（app.name）
    pub rename_target: String,
    pub pomo: Pomo,
    pub hits: Vec<Zone>,
    pub hover: Option<(f32, f32)>,
    // ---- 动效状态（App 每帧推进，渲染只读） ----
    pub now: Instant,
    pub anim_on: bool,
    /// 页面进入进度 0→1（380ms：布局淡入、条形/折线揭示）
    pub enter: Tween,
    /// 页签方向：+1 从右侧进入（切向右边页签），-1 从左侧，0 用原有的自下而上（页内重播）
    pub enter_dir: f32,
    /// 列表内胶囊选中下划线的滑动（饼图/柱状图、今日/累计）
    pub pill_morph: Tween,
    pub pill_from: (f32, f32, f32, f32),
    pub pill_to: (f32, f32, f32, f32),
    /// 状态按钮（已开启/已关闭）的 180ms 填充形变；seen 检测 active 翻转
    pub active_morph: [Tween; N_ACTIONS],
    pub active_seen: [bool; N_ACTIONS],
    /// 分布图表同类型数据切换：旧占比 → 新占比的 480ms 连续变形（只保存几十字节数值，不存位图）
    pub chart_morph: Tween,
    pub chart_old_rows: Vec<(String, u64)>,
    pub chart_old_total: u64,
    pub chart_last_rows: Vec<(String, u64)>,
    pub chart_last_total: u64,
    pub chart_last_key: (u8, u8),
    pub chart_seen: bool,
    /// 实时数值更新：仅变更位在 280ms 内从旧数字滚到新数字（存两个旧 u64，无位图）
    pub live_count: Tween,
    pub live_seen: bool,
    pub live_last_today: u64,
    pub live_last_cum: u64,
    pub live_from_today: u64,
    pub live_from_cum: u64,
    /// 历史日切换的数据接续：旧日期/合计/应用数的极少量数值与前 8 行片段
    pub history_morph: Tween,
    pub history_from_date: String,
    pub history_from_total: u64,
    pub history_from_apps: u32,
    pub history_from_rows: Vec<(String, u64)>,
    /// 今日总时长刚跨过整分钟时，在数字右侧浮出一次 +Nm（600ms，无布局改动）
    pub minute_plus_at: Option<Instant>,
    pub minute_plus_delta: u64,
    /// 数字滚轮专用进度（1000ms 原始时间轴，供逐位 stagger 的 odometer 使用；稳态终值=1）
    pub count: Tween,
    /// 列表滚轮跟手弹簧：视觉行位置、速度与目标（单位=行，含小数）；只追目标，不重置视觉位置
    pub scroll: ScrollSpring,
    /// 高精度滚轮/触控板尚未凑满一整行的余量（行，向下为正）
    pub wheel_acc: f32,
    /// 滚动中 thumb 加粗强调 0→1（进入 90ms / 回落 220ms OutCubic；减弱动效时保持 0）
    pub scroll_glow: Tween,
    /// 9 个页签的悬停淡入淡出
    pub tab_hover: [Tween; 9],
    /// 9 个页签的按压缩放
    pub tab_press: [Tween; 9],
    /// 4 个页面内控件的悬停 / 按压
    pub act_hover: [Tween; N_ACTIONS],
    pub act_press: [Tween; N_ACTIONS],
    /// 活动页签下划线的滑动位置
    pub ind_x: Tween,
    pub ind_w: Tween,
    pub ind_ready: bool,
    pub ripples: Vec<Ripple>,
    /// 指针按下时的星屑迸发（品牌色小光点，向外散开并淡出）
    pub sparks: Vec<Spark>,
    /// 正在编辑的数值（内嵌弹层，None = 没开）
    pub editor: Option<Editor>,
    /// IME 正在组合、尚未提交的预编辑文本（拼音/候选字，内联画在输入框光标处）
    pub ime_preedit: String,
    /// 最近一次操作的反馈（设置页底部常驻，其它页以 toast 显示 6 秒）
    pub status: String,
    pub status_at: Instant,
    /// 顶栏按钮（0=主题切换，1=退出，2=翻页时钟）的悬停/按压
    pub top_hover: [Tween; 3],
    pub top_press: [Tween; 3],
    /// 当前帧可悬停的列表行矩形（绘制时登记，App::tick 读取并驱动 row_hover）
    pub hover_rows: Vec<(f32, f32, f32, f32)>,
    /// 当前真正被悬停的行矩形（用于行间移动时重新淡入）
    pub row_hot: Option<(f32, f32, f32, f32)>,
    /// 列表行悬停背景统一淡入淡出 0→1
    pub row_hover: Tween,
    /// 刚离开的旧行矩形：保留 160ms 淡出（不与新行淡入抢同一 Tween）
    pub row_cold: Option<(f32, f32, f32, f32)>,
    pub row_out: Tween,
    /// 当前帧 toast 是否真的可见（门控帧调度，避免隐藏时白排 60fps）
    pub toast_live: bool,
    /// 番茄钟完成反馈的起始时刻（环闪 400ms + 数字脉冲 240ms）
    pub pomo_flash: Option<Instant>,
    /// 进度弧重置/跳过/完成时的 200ms 回落过渡（稳态仍直接按实时进度绘制）
    pub pomo_arc: Tween,
    /// 键盘焦点环（仅键盘导航时出现，鼠标操作即清除）
    pub focus: Option<FocusTarget>,
    /// 焦点环 0→1 淡入（100ms）
    pub focus_vis: Tween,
}

#[derive(Clone, Copy)]
pub struct Zone {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: Action,
    /// 动态行的下标（分类行/历史日/趋势选项等），无参数为 0
    pub arg: i32,
}

/// 键盘焦点目标：页签/顶栏按钮（按 tab 编号）或页内动作（按动作+参数定位，避免布局变化后指错）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FocusTarget {
    Tab(usize),
    Act(Action, i32),
}

/// 键盘 Tab 遍历顺序（纯函数，便于单测）：
/// - 下拉面板打开：只在下拉行与触发按钮之间循环，不穿到底层被盖住的控件；
/// - 平时：9 个页面页签 → 页内动作 → 主题切换(100) → 退出(101) 永远最后，
///   不依赖绘制层 push tab_hits 的先后。
pub fn focus_order(tab_ids: &[usize], hits: &[Zone], picker_open: bool) -> Vec<FocusTarget> {
    let mut items = Vec::new();
    if picker_open {
        items.extend(
            hits.iter()
                .filter(|z| matches!(z.action, Action::TogglePicker | Action::PickerPick))
                .map(|z| FocusTarget::Act(z.action, z.arg)),
        );
        return items;
    }
    for t in 0..9 {
        if tab_ids.contains(&t) {
            items.push(FocusTarget::Tab(t));
        }
    }
    items.extend(hits.iter().map(|z| FocusTarget::Act(z.action, z.arg)));
    for t in [100usize, 101] {
        if tab_ids.contains(&t) {
            items.push(FocusTarget::Tab(t));
        }
    }
    items
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    CycleTrend,
    TogglePicker,
    PomodoroToggle,
    PomodoroReset,
    PomodoroSkip,
    OpenDataDir,
    ToggleStartup,
    ToggleGoal,
    ToggleRemind,
    EditGoal,
    EditIdle,
    EditSave,
    EditRetention,
    EditPomo,
    EditorOk,
    EditorCancel,
    ToggleNotifyWork,
    ToggleNotifyBreak,
    ExportPdf,
    ChartPie,
    ChartBar,
    ScopeToday,
    ScopeCum,
    TrendPrev,
    TrendNext,
    PickerPick,
    CategoryRow,
    HistoryDay,
    ChangeLocation,
    ResetLocation,
    OpenPrevious,
    CleanPrevious,
    SetBrand,
    ResetBrand,
}

impl Action {
    pub fn idx(self) -> usize {
        match self {
            Action::CycleTrend => 0,
            Action::TogglePicker => 1,
            Action::PomodoroToggle => 2,
            Action::PomodoroReset => 3,
            Action::OpenDataDir => 4,
            Action::ToggleStartup => 5,
            Action::ToggleGoal => 6,
            Action::ToggleRemind => 7,
            Action::EditGoal => 8,
            Action::EditIdle => 9,
            Action::EditSave => 10,
            Action::EditRetention => 11,
            Action::EditPomo => 12,
            Action::EditorOk => 13,
            Action::EditorCancel => 14,
            Action::PomodoroSkip => 15,
            Action::ToggleNotifyWork => 16,
            Action::ToggleNotifyBreak => 17,
            Action::ExportPdf => 18,
            Action::ChartPie => 19,
            Action::ChartBar => 20,
            Action::ScopeToday => 21,
            Action::ScopeCum => 22,
            Action::TrendPrev => 23,
            Action::TrendNext => 24,
            Action::PickerPick => 25,
            Action::CategoryRow => 26,
            Action::HistoryDay => 27,
            Action::ChangeLocation => 28,
            Action::ResetLocation => 29,
            Action::OpenPrevious => 30,
            Action::CleanPrevious => 31,
            Action::SetBrand => 32,
            Action::ResetBrand => 33,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EditorKind {
    Goal,
    Idle,
    Save,
    Retention,
    Pomo,
    Rename,
}

#[derive(Clone)]
pub struct Editor {
    pub kind: EditorKind,
    pub buf: String,
}

impl Zone {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

/// 按压波纹：点下立即出现，340ms 扩散并淡出，裁剪在控件圆角矩形内。
#[derive(Clone, Copy)]
pub struct Ripple {
    pub x: f32,
    pub y: f32,
    pub start: Instant,
    pub rect: (f32, f32, f32, f32),
    pub clip_r: f32,
    pub radius: f32,
}

impl Ripple {
    pub const DUR_MS: f32 = 440.0;

    pub fn still(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start).as_secs_f32() * 1000.0 < Self::DUR_MS
    }

    /// (半径, 透明度)：外扩 + 渐隐
    pub fn state(&self, now: Instant) -> Option<(f32, f32)> {
        let t = (now.saturating_duration_since(self.start).as_secs_f32() * 1000.0 / Self::DUR_MS)
            .clamp(0.0, 1.0);
        if t >= 1.0 {
            return None;
        }
        Some((self.radius * Ease::OutCubic.apply(t), 0.30 * (1.0 - t)))
    }
}

/// 点击星屑：从按下的点向外散开的 9 颗品牌色光点，380ms 内减速、缩小、淡出。
#[derive(Clone, Copy)]
pub struct Spark {
    pub x: f32,
    pub y: f32,
    pub start: Instant,
    pub dir_x: f32,
    pub dir_y: f32,
    pub dist: f32,
    pub size: f32,
}

impl Spark {
    pub const DUR_MS: f32 = anim::SPARK_MS;

    pub fn still(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start).as_secs_f32() * 1000.0 < Self::DUR_MS
    }

    /// (dx, dy, 半径, 透明度)。距离用 OutCubic 减速滑出，越往外越小越淡。
    pub fn state(&self, now: Instant) -> Option<(f32, f32, f32, f32)> {
        let t = (now.saturating_duration_since(self.start).as_secs_f32() * 1000.0 / Self::DUR_MS).clamp(0.0, 1.0);
        if t >= 1.0 {
            return None;
        }
        let travel = self.dist * Ease::OutCubic.apply(t);
        let alpha = (1.0 - t) * (1.0 - 0.35 * t);
        let radius = self.size * (1.0 - 0.55 * t);
        Some((self.dir_x * travel, self.dir_y * travel, radius, alpha))
    }
}

pub struct Pomo {
    pub running: bool,
    pub started: Option<Instant>,
    pub accumulated: u64,
    pub work: u64,
    pub brk: u64,
    pub long: u64,
    /// 0 = 专注，1 = 休息，2 = 长休息
    pub phase: u8,
    /// 今日完成的番茄数（每 4 个一次长休息）
    pub done: u32,
}

impl Default for Pomo {
    fn default() -> Self {
        Self {
            running: false,
            started: None,
            accumulated: 0,
            work: 25 * 60,
            brk: 5 * 60,
            long: 15 * 60,
            phase: 0,
            done: 0,
        }
    }
}

impl Pomo {
    pub fn elapsed(&self) -> u64 {
        self.accumulated
            + self
                .started
                .map(|t| t.elapsed().as_secs())
                .unwrap_or(0)
    }
    /// 亚秒精度已用秒数：用于 60fps 平滑进度弧与呼吸相位（不改动整数秒/到点逻辑）。
    pub fn elapsed_f32(&self, now: Instant) -> f32 {
        self.accumulated as f32
            + self
                .started
                .map(|t| now.saturating_duration_since(t).as_secs_f32())
                .unwrap_or(0.0)
    }
    pub fn total(&self) -> u64 {
        match self.phase {
            1 => self.brk,
            2 => self.long,
            _ => self.work,
        }
    }
    pub fn phase_name(&self) -> &'static str {
        match self.phase {
            1 => "休息",
            2 => "长休息",
            _ => "专注",
        }
    }
    pub fn remaining(&self) -> u64 {
        self.total().saturating_sub(self.elapsed())
    }
    pub fn toggle(&mut self) {
        if self.running {
            self.accumulated = self.elapsed();
            self.started = None;
            self.running = false;
        } else {
            self.started = Some(Instant::now());
            self.running = true;
        }
    }
    pub fn reset(&mut self) {
        self.running = false;
        self.started = None;
        self.accumulated = 0;
    }
    /// 跳过当前阶段（不计完成数）：专注→休息，其它→专注。
    pub fn skip(&mut self) {
        self.phase = if self.phase == 0 { 1 } else { 0 };
        self.reset();
    }
    /// 到点推进阶段。返回 (0 = 专注结束, 1 = 休息结束, 提示语)。
    pub fn tick(&mut self) -> Option<(u8, String)> {
        if !self.running || self.elapsed() < self.total() {
            return None;
        }
        let out = if self.phase == 0 {
            self.done += 1;
            self.phase = if self.done % 4 == 0 { 2 } else { 1 };
            (
                0u8,
                format!("完成第 {} 个番茄，去休息一下", self.done),
            )
        } else {
            self.phase = 0;
            (1u8, "休息结束，开始下一个番茄".to_owned())
        };
        self.running = false;
        self.started = None;
        self.accumulated = 0;
        Some(out)
    }
}

impl Default for PageUi {
    fn default() -> Self {
        Self {
            history_scroll: 0,
            trend_index: 0,
            picker_open: false,
            picker_scroll: 0,
            overview_scroll: 0,
            cumulative_scroll: 0,
            category_scroll: 0,
            history_selected: String::new(),
            chart_type: 0,
            chart_scope: 0,
            rename_target: String::new(),
            pomo: Pomo::default(),
            hits: Vec::new(),
            hover: None,
            now: Instant::now(),
            anim_on: true,
            enter: Tween::at(1.0),
            count: Tween::at(1.0),
            scroll: ScrollSpring::at(0.0),
            wheel_acc: 0.0,
            scroll_glow: Tween::at(0.0),
            tab_hover: std::array::from_fn(|_| Tween::default()),
            tab_press: std::array::from_fn(|_| Tween::default()),
            act_hover: std::array::from_fn(|_| Tween::default()),
            act_press: std::array::from_fn(|_| Tween::default()),
            ind_x: Tween::default(),
            ind_w: Tween::default(),
            ind_ready: false,
            enter_dir: 0.0,
            pill_morph: Tween::default(),
            pill_from: (0.0, 0.0, 0.0, 0.0),
            pill_to: (0.0, 0.0, 0.0, 0.0),
            active_morph: std::array::from_fn(|_| Tween::at(1.0)),
            active_seen: [false; N_ACTIONS],
            chart_morph: Tween::default(),
            chart_old_rows: Vec::new(),
            chart_old_total: 0,
            chart_last_rows: Vec::new(),
            chart_last_total: 0,
            chart_last_key: (0, 0),
            chart_seen: false,
            live_count: Tween::at(1.0),
            live_seen: false,
            live_last_today: 0,
            live_last_cum: 0,
            live_from_today: 0,
            live_from_cum: 0,
            history_morph: Tween::default(),
            history_from_date: String::new(),
            history_from_total: 0,
            history_from_apps: 0,
            history_from_rows: Vec::new(),
            minute_plus_at: None,
            minute_plus_delta: 0,
            ripples: Vec::new(),
            sparks: Vec::new(),
            editor: None,
            ime_preedit: String::new(),
            status: String::new(),
            status_at: Instant::now(),
            top_hover: std::array::from_fn(|_| Tween::default()),
            top_press: std::array::from_fn(|_| Tween::default()),
            hover_rows: Vec::new(),
            row_hot: None,
            row_hover: Tween::default(),
            row_cold: None,
            row_out: Tween::default(),
            toast_live: false,
            pomo_flash: None,
            pomo_arc: Tween::at(0.0),
            focus: None,
            focus_vis: Tween::default(),
        }
    }
}

impl PageUi {
    /// 指针按下时在 (px, py) 迸发一圈星屑；最多同时保留 27 颗（3 次点击），旧的一次性效果先移除。
    pub fn burst_sparks(&mut self, px: f32, py: f32, k: f32) {
        if !self.anim_on {
            return;
        }
        if self.sparks.len() >= 27 {
            let drop_n = self.sparks.len() - 18;
            self.sparks.drain(0..drop_n);
        }
        let now = Instant::now();
        let base = (px * 0.071 + py * 0.113) % std::f32::consts::TAU;
        for i in 0..9 {
            let a = base
                + i as f32 * (std::f32::consts::TAU / 9.0)
                + if i % 2 == 0 { 0.0 } else { 0.14 };
            let dist = match i % 3 {
                0 => 22.0,
                1 => 17.0,
                _ => 13.0,
            } * k;
            self.sparks.push(Spark {
                x: px,
                y: py,
                start: now,
                dir_x: a.cos(),
                dir_y: a.sin() - 0.10,
                dist,
                size: (if i % 2 == 0 { 2.2 } else { 1.7 }) * k,
            });
        }
    }

    /// 打开数值编辑弹层，预填当前值。
    pub fn open_editor(&mut self, kind: EditorKind, cfg: &Config) {
        let buf = match kind {
            EditorKind::Goal => fmt_input_secs(cfg.daily_goal),
            EditorKind::Idle => cfg.idle_threshold.to_string(),
            EditorKind::Save => cfg.save_interval.to_string(),
            EditorKind::Retention => cfg.retention_days.to_string(),
            EditorKind::Pomo => format!("{}/{}/{}", cfg.pomo_work, cfg.pomo_break, cfg.pomo_long),
            EditorKind::Rename => String::new(),
        };
        self.editor = Some(Editor { kind, buf });
    }

    pub fn open_rename(&mut self, target: String, current: String) {
        self.rename_target = target;
        self.editor = Some(Editor { kind: EditorKind::Rename, buf: current });
    }
    /// 重置页面内的滚动位置（切换数据源时用）
    pub fn reset_scroll(&mut self) {
        self.overview_scroll = 0;
        self.cumulative_scroll = 0;
        self.category_scroll = 0;
        self.history_scroll = 0;
        self.history_selected.clear();
        self.history_morph.snap(1.0);
        self.picker_scroll = 0;
        self.wheel_acc = 0.0;
        self.scroll.cancel();
        self.scroll_glow.snap(0.0);
        self.reset_row_hover();
        self.hover_rows.clear();
    }

    /// 滚轮把目标翻到 `to` 行时调用：视觉位置从当前所在处（静止时=旧目标 `from`）连续追过去，
    /// 绝不重置到旧目标再起跑；关闭动效时立即落终态。
    pub fn begin_scroll_anim(&mut self, from: usize, to: usize, now: Instant, anim_on: bool) {
        self.scroll.retarget(from as f32, to as f32, now, anim_on);
    }

    /// 每帧绘制前把滚动弹簧推进到 `now`（解析解，掉帧不会积累误差或改变轨迹）。
    pub fn step_scroll(&mut self, now: Instant, anim_on: bool) {
        self.scroll.step(now, anim_on);
    }

    pub fn scroll_moving(&self) -> bool {
        self.scroll.is_active()
    }

    /// 当前滚动帧状态：(是否在动, 起始行, 绘制行数, 上移比例 q∈[0,1), 浮点视觉位置)。
    /// 上下滚统一公式：绘制 `lower` 起可见+1 行并按 q 行整体上移；到达整数行时视觉连续。
    pub fn scroll_frame(&self, _now: Instant, scroll: usize, visible: usize, max_scroll: usize) -> (bool, usize, usize, f32, f32) {
        if !self.scroll.is_active() {
            return (false, scroll, visible, 0.0, scroll as f32);
        }
        let pos = self.scroll.pos().clamp(0.0, max_scroll as f32);
        let base = (pos.floor() as usize).min(max_scroll);
        let frac = (pos - base as f32).clamp(0.0, 1.0);
        let draw_n = visible + usize::from(base < max_scroll);
        (true, base, draw_n, frac, pos)
    }
    pub fn set_status(&mut self, text: impl Into<String>) {
        self.status = text.into();
        self.status_at = Instant::now();
    }

    /// 番茄钟当前实时进度 0..1（稳态直接由此计算，不常驻补间）。
    pub fn pomo_progress(&self) -> f32 {
        (self.pomo.elapsed() as f32 / self.pomo.total().max(1) as f32).clamp(0.0, 1.0)
    }

    /// 重置/跳过/完成使进度比跳变时，从旧视觉进度平滑回落到 `to`（200ms OutCubic）。
    pub fn pomo_arc_to(&mut self, from: f32, to: f32, now: Instant) {
        let dur = if self.anim_on { 200.0 } else { 0.0 };
        self.pomo_arc.snap(from);
        self.pomo_arc.set(to, now, dur, Ease::OutCubic);
    }

    /// 是否还有正在跑的补间 / 波纹（决定要不要 60fps 重绘）。
    pub fn animating(&self, now: Instant) -> bool {
        self.enter.running(now)
            || self.pill_morph.running(now)
            || self.active_morph.iter().any(|t| t.running(now))
            || self.chart_morph.running(now)
            || self.live_count.running(now)
            || self.history_morph.running(now)
            || (self.anim_on
                && self
                    .minute_plus_at
                    .map(|t| now.saturating_duration_since(t).as_secs_f32() * 1000.0 < crate::anim::MINUTE_PLUS_MS)
                    .unwrap_or(false))
            || self.count.running(now)
            || self.scroll.is_active()
            || self.scroll_glow.running(now)
            || self.ind_x.running(now)
            || self.ind_w.running(now)
            || self.tab_hover.iter().any(|t| t.running(now))
            || self.tab_press.iter().any(|t| t.running(now))
            || self.act_hover.iter().any(|t| t.running(now))
            || self.act_press.iter().any(|t| t.running(now))
            || self.top_hover.iter().any(|t| t.running(now))
            || self.top_press.iter().any(|t| t.running(now))
            || self.row_hover.running(now)
            || self.row_out.running(now)
            || self.focus_vis.running(now)
            || self.pomo_arc.running(now)
            || self.ripples.iter().any(|r| r.still(now))
            || self.sparks.iter().any(|s| s.still(now))
            || (self.anim_on
                && self
                    .pomo_flash
                    .map(|t| now.saturating_duration_since(t).as_secs_f32() < 0.4)
                    .unwrap_or(false))
            || (self.anim_on && self.toast_live && !self.status.is_empty() && {
                let age = now.saturating_duration_since(self.status_at).as_secs_f32();
                age < 0.2 || (age >= 5.85 && age < 6.0)
            })
    }

    /// 系统“减弱动效”在运行期被打开时：把所有补间定格到终态，清掉波纹与一次性完成反馈，
    /// 下一次轮询直接以无动画终态重绘，不再排 60fps 帧。
    pub fn snap_motion(&mut self) {
        self.enter.snap(self.enter.target());
        self.pill_morph.snap(self.pill_morph.target());
        for t in &mut self.active_morph { let v = t.target(); t.snap(v); }
        let cm = self.chart_morph.target();
        self.chart_morph.snap(cm);
        let lv = self.live_count.target();
        self.live_count.snap(lv);
        let hm = self.history_morph.target();
        self.history_morph.snap(hm);
        self.minute_plus_at = None;
        self.count.snap(self.count.target());
        self.scroll.cancel();
        self.scroll_glow.snap(0.0);
        self.ind_x.snap(self.ind_x.target());
        self.ind_w.snap(self.ind_w.target());
        for t in &mut self.tab_hover {
            let v = t.target();
            t.snap(v);
        }
        for t in &mut self.tab_press {
            let v = t.target();
            t.snap(v);
        }
        for t in &mut self.act_hover {
            let v = t.target();
            t.snap(v);
        }
        for t in &mut self.act_press {
            let v = t.target();
            t.snap(v);
        }
        for t in &mut self.top_hover {
            let v = t.target();
            t.snap(v);
        }
        for t in &mut self.top_press {
            let v = t.target();
            t.snap(v);
        }
        let rv = self.row_hover.target();
        self.row_hover.snap(rv);
        let ov = self.row_out.target();
        self.row_out.snap(ov);
        self.row_cold = None;
        let fv = self.focus_vis.target();
        self.focus_vis.snap(fv);
        let pv = self.pomo_arc.target();
        self.pomo_arc.snap(pv);
        self.pomo_flash = None;
        self.ripples.clear();
        self.sparks.clear();
    }

    /// 清掉列表行悬停状态（切页 / 滚动 / 打开弹层时调用），避免旧行残留或新行直接继承满值。
    /// 点击饼图/柱状图或今日/累计时，记下旧胶囊和新胶囊的矩形用于下划线滑动（220ms）。
    pub fn start_pill_morph(&mut self, from: (f32, f32, f32, f32), to: (f32, f32, f32, f32), now: Instant, anim_on: bool) {
        self.pill_from = from;
        self.pill_to = to;
        self.pill_morph.snap(0.0);
        if anim_on {
            self.pill_morph.set(1.0, now, 320.0, Ease::OutCubic);
        } else {
            self.pill_morph.snap(1.0);
        }
    }

    /// 点击历史日期：保留旧日数字/排行前8条作为起点，在 560ms 内把右侧日期、合计与排行条接到新日数据。
    pub fn start_history_morph(&mut self, from_date: String, from_total: u64, from_apps: u32, from_rows: Vec<(String, u64)>, now: Instant, anim_on: bool) {
        self.history_from_date = from_date;
        self.history_from_total = from_total;
        self.history_from_apps = from_apps;
        self.history_from_rows = from_rows;
        self.history_morph.snap(0.0);
        if anim_on {
            self.history_morph.set(1.0, now, crate::anim::HISTORY_MORPH_MS, Ease::OutCubic);
        } else {
            self.history_morph.snap(1.0);
        }
    }

    /// 每次呈现前比较总时长/累计合计：仅当当前页的数字确实变了，才启动变化位滚动（首次快照与切页入场不触发）。
    pub fn note_live_counts(&mut self, today: u64, cum: u64, tab: usize, now: Instant) {
        if !self.live_seen {
            self.live_seen = true;
            self.live_last_today = today;
            self.live_last_cum = cum;
            return;
        }
        let changed = (tab == 0 && today != self.live_last_today) || (tab == 1 && cum != self.live_last_cum);
        if changed && self.anim_on && !self.enter.running(now) && !self.count.running(now) {
            if tab == 0 && today > self.live_last_today {
                let old_m = self.live_last_today / 60;
                let new_m = today / 60;
                if new_m > old_m {
                    self.minute_plus_at = Some(now);
                    self.minute_plus_delta = (new_m - old_m).min(99);
                }
            }
            if tab == 0 {
                self.live_from_today = self.live_last_today;
                self.live_from_cum = cum;
            } else {
                self.live_from_today = today;
                self.live_from_cum = self.live_last_cum;
            }
            self.live_count.snap(0.0);
            self.live_count.set(1.0, now, crate::anim::LIVE_COUNTER_MS, Ease::Linear);
        }
        self.live_last_today = today;
        self.live_last_cum = cum;
    }

    /// 记录当前图表数据；同类型（饼/柱）下范围切换或实时数值变化时，从上一帧数值变形到新值。
    pub fn chart_note(&mut self, key: (u8, u8), raw: Vec<(String, u64)>, now: Instant, can_morph: bool) {
        let total: u64 = raw.iter().map(|r| r.1).sum();
        if self.chart_seen && raw != self.chart_last_rows {
            let same_type = self.chart_last_key.0 == key.0;
            let same_key = self.chart_last_key == key;
            let can_start = can_morph && same_type && (same_key || self.chart_last_key.1 != key.1);
            if can_start {
                self.chart_old_rows = self.chart_last_rows.clone();
                self.chart_old_total = self.chart_last_total.max(1);
                self.chart_morph.snap(0.0);
                if self.anim_on {
                    self.chart_morph.set(1.0, now, crate::anim::CHART_MORPH_MS, Ease::OutCubic);
                } else {
                    self.chart_morph.snap(1.0);
                }
            } else if !can_start && self.chart_morph.running(now) {
                // 类型切换/入场重播/减弱动效期间不能沿用旧 morph 的旧数据，立即定格并取消。
                self.chart_morph.snap(1.0);
            }
        }
        self.chart_last_rows = raw;
        self.chart_last_total = total;
        self.chart_last_key = key;
        self.chart_seen = true;
    }

    pub fn reset_row_hover(&mut self) {
        self.row_hot = None;
        self.row_cold = None;
        self.row_hover.snap(0.0);
        self.row_out.snap(0.0);
        // 注意：不清 hover_rows。滚轮/数据刷新后下一帧 tick 还要用上一帧的几何重建悬停，
        // 随后 draw_all 开头会先 clear 再按新布局重新登记；只有切页方显式清空。
    }
}

// ------------------------------------------------------------ 小工具

/// 列表用紧凑时长（对齐 v3 fmt_hm）："2h 59m" / "39m" / "<1m" / "0m"，列宽整齐。
pub fn fmt_hm(secs: u64) -> String {
    let minutes = secs / 60;
    let (h, m) = (minutes / 60, minutes % 60);
    if h > 0 {
        format!("{h}h {m:02}m")
    } else if minutes > 0 {
        format!("{m}m")
    } else if secs > 0 {
        "<1m".to_owned()
    } else {
        "0m".to_owned()
    }
}

/// 预算/提醒用分钟时长（对齐 v3 fmt_minutes）："4h" / "3h 18m" / "18m" / "不到 1 分钟"。
pub fn fmt_minutes(secs: u64) -> String {
    let minutes = secs / 60;
    if minutes == 0 {
        return if secs > 0 { "不到 1 分钟".to_owned() } else { "0 分钟".to_owned() };
    }
    let (h, m) = (minutes / 60, minutes % 60);
    if h > 0 {
        if m > 0 { format!("{h}h {m}m") } else { format!("{h}h") }
    } else {
        format!("{m}m")
    }
}

/// 精确时长（对齐 v3 fmt_duration）：小时段 "2h 59m"；不足一小时 "39m 15s" / "3s"。
pub fn fmt_duration(secs: u64) -> String {
    let (h, rem) = (secs / 3600, secs % 3600);
    let (m, s) = (rem / 60, rem % 60);
    if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m {s}s")
    } else {
        format!("{s}s")
    }
}

/// 预算编辑框的预填值：4h / 30m / 90s；未设定为空。
fn fmt_input_secs(secs: u64) -> String {
    if secs == 0 {
        String::new()
    } else if secs % 3600 == 0 {
        format!("{}h", secs / 3600)
    } else if secs % 60 == 0 {
        format!("{}m", secs / 60)
    } else {
        format!("{secs}s")
    }
}

/// 把 "4h" / "3h30m" / "240"（纯数字按分钟）/ "14400s" 解析成秒；不合法返回 0。
pub fn parse_duration(text: &str) -> u64 {
    let raw = text.trim().to_ascii_lowercase();
    if raw.is_empty() {
        return 0;
    }
    if raw.chars().all(|c| c.is_ascii_digit()) {
        return raw.parse::<u64>().unwrap_or(0).saturating_mul(60);
    }
    let (mut h, mut m, mut s) = (0u64, 0u64, 0u64);
    let mut num = String::new();
    let mut any = false;
    for ch in raw.chars() {
        if ch.is_ascii_digit() {
            num.push(ch);
            continue;
        }
        if num.is_empty() {
            if ch == ' ' {
                continue;
            }
            return 0;
        }
        let n = num.parse::<u64>().unwrap_or(0);
        match ch {
            'h' => h = n,
            'm' => m = n,
            's' => s = n,
            _ => return 0,
        }
        any = true;
        num.clear();
    }
    if !num.is_empty() || !any {
        return 0;
    }
    h.saturating_mul(3600)
        .saturating_add(m.saturating_mul(60))
        .saturating_add(s)
}

fn editor_texts(kind: EditorKind) -> (&'static str, &'static str) {
    match kind {
        EditorKind::Goal => ("今日预算", "支持 4h、3h30m、240（分钟）、14400s；填 0 取消预算"),
        EditorKind::Idle => ("空闲阈值", "无输入多少秒后停止计时（至少 10 秒）"),
        EditorKind::Save => ("保存间隔", "采集器多少秒落一次库（至少 1 秒）"),
        EditorKind::Retention => ("数据保留", "保留多少天（0 = 永久）"),
        EditorKind::Pomo => ("番茄钟时长", "按「专注/休息/长休息」填分钟，例如 25/5/15"),
        EditorKind::Rename => ("应用改名", "输入新的显示名，留空恢复原名 · Enter 保存 · Esc 取消"),
    }
}

fn right(c: &mut Canvas, text: &str, px: f32, right_x: f32, baseline: f32, color: Rgb) {
    let w = c.measure(text, px);
    c.text(text, px, right_x - w, baseline, color);
}

/// 数字列右对齐（Consolas 等宽，对齐 v3）。
fn right_mono(c: &mut Canvas, text: &str, px: f32, right_x: f32, baseline: f32, color: Rgb) {
    let w = c.measure_mono(text, px);
    c.text_mono(text, px, right_x - w, baseline, color);
}

/// 路径太长时从左侧截断（保留尾部目录名）。
fn fit_left(c: &mut Canvas, text: &str, px: f32, max_w: f32) -> String {
    if c.measure(text, px) <= max_w {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    for start in 1..chars.len() {
        let s: String = format!("…{}", chars[start..].iter().collect::<String>());
        if c.measure(&s, px) <= max_w {
            return s;
        }
    }
    "…".to_owned()
}

/// 普通文本太长时从右侧截断。
pub(crate) fn fit_right(c: &mut Canvas, text: &str, px: f32, max_w: f32) -> String {
    if c.measure(text, px) <= max_w {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    for end in (1..chars.len()).rev() {
        let s: String = format!("{}…", chars[..end].iter().collect::<String>());
        if c.measure(&s, px) <= max_w {
            return s;
        }
    }
    "…".to_owned()
}

fn section(c: &mut Canvas, text: &str, x: f32, y: f32, k: f32) {
    c.text(text, 14.0 * k, x, y, theme::text_color());
}

fn empty_hint(c: &mut Canvas, text: &str, k: f32) {
    let w = c.measure(text, 14.0 * k);
    let cx = (c.w as f32 - w) / 2.0;
    c.text(text, 14.0 * k, cx, c.h as f32 / 2.0, theme::faint());
}

/// 行错位进场：prog 1 时所有行都长满，0 时都从 0 开始。
/// 今日↔累计柱高变形：旧高按旧轴、新高按新轴各自归一成 [0,1] 像素占比再插值，
/// 任意新旧量级（例如累计 50h → 今日 7h）都只会落在绘图区内，不会顶出顶栏。
/// 两次总时长文本的“数字槽+单位/分隔符模板”是否一致；一致才可用只滚变化位的增量动画。
fn same_counter_template(new_txt: &str, old_txt: &str) -> bool {
    let mut a = new_txt.chars();
    let mut b = old_txt.chars();
    loop {
        match (a.next(), b.next()) {
            (Some(x), Some(y)) => {
                let dx = x.is_ascii_digit();
                let dy = y.is_ascii_digit();
                if dx != dy || (!dx && x != y) {
                    return false;
                }
            }
            (None, None) => return true,
            _ => return false,
        }
    }
}

fn morph_bar_fraction(old_secs: f32, new_secs: f32, old_gmax: f32, new_gmax: f32, q: f32) -> f32 {
    let old_h = (old_secs / old_gmax.max(1.0)).clamp(0.0, 1.0);
    let new_h = (new_secs / new_gmax.max(1.0)).clamp(0.0, 1.0);
    (old_h + (new_h - old_h) * q.clamp(0.0, 1.0)).clamp(0.0, 1.0)
}

fn stagger(prog: f32, i: usize, step: f32) -> f32 {
    let s = (i as f32 * step).min(0.7);
    ((prog - s) / (1.0 - s)).clamp(0.0, 1.0)
}

/// 横向进度条行：名字 | 条 | 数值
fn bar_row(
    c: &mut Canvas,
    k: f32,
    y: f32,
    name: &str,
    ratio: f32,
    value: &str,
    grow: f32,
) {
    let w = c.w as f32;
    c.text(name, 14.0 * k, 28.0 * k, y + 6.0 * k, theme::text_color());
    // 右侧数值列固定留宽（最长的「53 小时 30 分 · 59%」也放得下），条只画在它左边，避免压字
    let right_x = w - 28.0 * k;
    let val_w = 156.0 * k;
    let bx = 240.0 * k;
    let bw = (right_x - val_w - 10.0 * k - bx).max(1.0);
    c.bar(
        bx,
        y - 6.0 * k,
        bw,
        8.0 * k,
        ratio * grow,
        theme::track(),
        theme::brand(),
    );
    right(c, value, 13.0 * k, right_x, y + 6.0 * k, theme::muted());
}

fn heat_color(ratio: f32) -> Rgb {
    // 0 -> TRACK，1 -> BRAND
    let r = 30.0 + (244.0 - 30.0) * ratio;
    let g = 30.0 + (244.0 - 30.0) * ratio;
    let b = 40.0 + (248.0 - 40.0) * ratio;
    (r as u8, g as u8, b as u8)
}

/// 页面内统一风格的按钮：透明描边按钮（对齐 v3）；悬停淡入品牌柔底/亮边，
/// 按下缩小 5%、松手轻回弹。`active` 用于设置页的「已开启」等状态按钮。
#[allow(clippy::too_many_arguments)]
fn action_button_impl(
    c: &mut Canvas,
    ui: &mut PageUi,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &str,
    action: Action,
    k: f32,
    active: bool,
) {
    let idx = action.idx();
    let hv = ui.act_hover[idx].value(ui.now).clamp(0.0, 1.0);
    let pr = ui.act_press[idx].value(ui.now).clamp(-0.08, 1.0);
    let t = (hv * 0.75 + pr.max(0.0) * 0.25).clamp(0.0, 1.0);
    let s = 1.0 - 0.05 * pr.clamp(-0.08, 1.0);
    let cx = x + w / 2.0;
    let cy = y + h / 2.0;
    let (bw, bh) = (w * s, h * s);
    let (bx, by) = (cx - bw / 2.0, cy - bh / 2.0);
    if ui.active_seen[idx] != active {
        ui.active_seen[idx] = active;
        ui.active_morph[idx].snap(0.0);
        if ui.anim_on {
            ui.active_morph[idx].set(1.0, ui.now, 280.0, Ease::OutCubic);
        } else {
            ui.active_morph[idx].snap(1.0);
        }
    }
    let morph = ui.active_morph[idx].value(ui.now).clamp(0.0, 1.0);
    let active_fill = if active { morph } else { (1.0 - morph).clamp(0.0, 1.0) };
    if t > 0.004 && (!active || active_fill < 0.999) {
        let fill = theme::mix(theme::bg(), theme::state_hover_surface(), t);
        c.round_rect(bx, by, bw, bh, 5.0 * k, fill);
    }
    if active_fill > 0.004 {
        // 状态变化：选中面从左侧铺到右侧（关掉时收回），280ms；只用中性选中面，品牌色留给描边与指示线，
        // 不给“已开启”等按钮铺淡主题色（与顶部/分页/胶囊选中态同一套 calm surface 规则）。
        let base = theme::state_selected_surface();
        let fill = theme::mix(base, theme::state_press_surface(), 0.30 * t);
        c.round_rect(bx, by, bw * active_fill, bh, 5.0 * k, fill);
    }
    let border = if active {
        theme::mix(theme::border(), theme::state_selected_border(), morph)
    } else {
        theme::mix(theme::border(), theme::state_selected_border(), t.max(active_fill))
    };
    c.round_rect_stroke(bx, by, bw, bh, 5.0 * k, 1.0 * k, border);
    let tw = c.measure(label, 15.0 * k);
    let col = theme::mix(theme::muted(), theme::text_color(), t.max(active_fill));
    c.text(label, 15.0 * k, cx - tw / 2.0, by + bh * 0.66, col);
    ui.hits.push(Zone { x, y, w, h, action, arg: 0 });
}

#[allow(clippy::too_many_arguments)]
fn action_button(
    c: &mut Canvas,
    ui: &mut PageUi,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &str,
    action: Action,
    k: f32,
) {
    action_button_impl(c, ui, x, y, w, h, label, action, k, false);
}

/// 边界导航按钮：到头时置灰且不登记命中（对齐 v3：首项点‹不动、末项点›不动，不循环）。
#[allow(clippy::too_many_arguments)]
fn nav_button(
    c: &mut Canvas,
    ui: &mut PageUi,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &str,
    action: Action,
    enabled: bool,
    k: f32,
) {
    if enabled {
        action_button(c, ui, x, y, w, h, label, action, k);
        return;
    }
    c.round_rect_stroke(x, y, w, h, 4.0 * k, 1.0 * k, theme::border());
    let tw = c.measure(label, 14.0 * k);
    c.text(label, 14.0 * k, x + (w - tw) / 2.0, y + h * 0.66, theme::faint());
}

// ------------------------------------------------------------ 各页面

pub fn draw(tab: usize, c: &mut Canvas, snap: &Snapshot, cfg: &Config, ui: &mut PageUi, k: f32) {
    ui.hits.clear();
    ui.hover_rows.clear();
    let d = &snap.data;
    match tab {
        1 => cumulative(c, d, ui, k),
        2 => chart(c, snap, d, ui, k),
        3 => hours(c, d, ui, k),
        4 => trend(c, d, ui, k),
        5 => category(c, d, ui, k),
        6 => history(c, d, ui, k),
        7 => pomodoro(c, ui, cfg, k),
        8 => settings(c, snap, cfg, ui, k),
        _ => overview(c, snap, cfg, ui, k),
    }
    // 数值编辑弹层盖在最上面（自己登记按钮命中区）
    if let Some(ed) = ui.editor.clone() {
        editor_overlay(c, ui, &ed, k);
    }
}

// ------------------------------------------------------------ 应用图标 / 列表辅助

fn app_icon(
    c: &mut Canvas,
    d: &crate::collector::Data,
    name: &str,
    display: &str,
    x: f32,
    y: f32,
    px: i32,
) {
    let exe = d.exes.get(name).map(String::as_str).unwrap_or("");
    if let Some(ic) = crate::icons::get(name, exe, px.max(1) as u32) {
        c.blit_bgra(x.round() as i32, y.round() as i32, px, ic.size, &ic.bgra);
    } else {
        let s = px as f32;
        c.round_rect(x, y, s, s, (s * 0.18).max(2.0), theme::track());
        if let Some(ch) = display.chars().next() {
            let t = ch.to_uppercase().to_string();
            let fs = (s * 0.62).max(8.0);
            let tw = c.measure(&t, fs);
            c.text(&t, fs, x + (s - tw) / 2.0, y + s * 0.72, theme::muted());
        }
    }
}

fn cat_of(s: &str) -> &str {
    if s.trim().is_empty() { "未分类" } else { s }
}

/// 悬停行转移（纯状态转移，App::tick 每帧调用）：
/// - 进入新行：从 0（或若正指回正在淡出的 cold 行，从它当前 alpha 接续）淡入 120ms；
/// - 离开旧行：把它记为 cold，用独立的 row_out 160ms 淡出；
/// - 关闭动效：全部直接落到终态，不排额外帧。
/// 单冷槽限制：160ms 内连续划过第三行时更早的冷行让位，回指路径已正确接续。
pub(crate) fn row_hover_transition(
    ui: &mut PageUi,
    hot: Option<(f32, f32, f32, f32)>,
    now: Instant,
    anim: bool,
) {
    if hot == ui.row_hot {
        return;
    }
    let prev = ui.row_hot;
    // 必须在 prev 改写 row_cold/row_out 之前判断是否指回旧的冷行
    let reenter = hot.is_some() && ui.row_cold == hot;
    let start = if reenter {
        // 若 prev 是 B、cold 是 A 且现在回 A（A→B→A），优先保留 A 当前淡出中的 alpha；
        // 单冷槽下 B 不再淡出是已知取舍。
        ui.row_cold = None;
        let a = ui.row_out.value(now).clamp(0.0, 1.0);
        ui.row_out.snap(0.0);
        a
    } else {
        0.0
    };
    if let Some(p) = prev {
        if anim && !reenter {
            let cur = ui.row_hover.value(now).clamp(0.0, 1.0);
            ui.row_out.snap(cur);
            ui.row_out.set(0.0, now, 160.0, Ease::Standard);
            ui.row_cold = Some(p);
        } else if !anim {
            ui.row_cold = None;
            ui.row_out.snap(0.0);
        }
    }
    ui.row_hot = hot;
    if hot.is_some() {
        ui.row_hover.snap(start);
        let dur = if anim { 120.0 } else { 0.0 };
        ui.row_hover.set(1.0, now, dur, Ease::StandardDecel);
    }
}

/// 只有当前真正被悬停的那一行参与淡入淡出（共享一个 Tween）。
fn row_hover_alpha(ui: &PageUi, rect: (f32, f32, f32, f32)) -> f32 {
    if ui.row_hot == Some(rect) {
        ui.row_hover.value(ui.now)
    } else if ui.row_cold == Some(rect) {
        // 旧行在 160ms 内淡出；新行同时从 0 淡入，互不抢占同一个 Tween
        ui.row_out.value(ui.now)
    } else {
        0.0
    }
}

fn row_hover_bg(c: &mut Canvas, k: f32, x: f32, y: f32, w: f32, h: f32, alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.004 {
        return;
    }
    // 满值约为 bg 上 ~0.07 的白色覆盖（M3 hover 状态层范围），随补间淡入淡出
    c.round_rect(x, y, w, h, 3.0 * k, theme::mix(theme::bg(), theme::track(), 0.78 * a));
}

/// 列表行外框 + 悬停底：常态 1px 细描边圆角卡片（对齐 v3），悬停底/描边随补间淡入。
fn list_row_frame(c: &mut Canvas, ui: &PageUi, k: f32, rect: (f32, f32, f32, f32), radius: f32) {
    let a = row_hover_alpha(ui, rect);
    row_hover_bg(c, k, rect.0, rect.1, rect.2, rect.3, a);
    c.round_rect_stroke(
        rect.0,
        rect.1,
        rect.2,
        rect.3,
        radius * k,
        1.0 * k,
        theme::mix(theme::border(), theme::state_selected_border(), a.clamp(0.0, 1.0)),
    );
}

/// 胶囊切换按钮：选中用品牌色柔底 + 品牌描边（v3 风格，不再用刺眼的整块实心白/黑），
/// 未选中透明描边；两者均有悬停提亮与按压缩放。返回占用宽度。
fn toggle_pill(
    c: &mut Canvas,
    ui: &mut PageUi,
    x: f32,
    y: f32,
    label: &str,
    action: Action,
    selected: bool,
    k: f32,
) -> f32 {
    let bw = c.measure(label, 13.0 * k) + 22.0 * k;
    let bh = 28.0 * k;
    let idx = action.idx();
    let hv = ui.act_hover[idx].value(ui.now).clamp(0.0, 1.0);
    let pr = ui.act_press[idx].value(ui.now).clamp(-0.08, 1.0);
    let t = (hv * 0.75 + pr.max(0.0) * 0.25).clamp(0.0, 1.0);
    let s = 1.0 - 0.05 * pr;
    let cx = x + bw / 2.0;
    let cy = y + bh / 2.0;
    let (w2, h2) = (bw * s, bh * s);
    if selected || t > 0.004 {
        // 选中：中性实面（不再铺淡紫/淡蓝），品牌色只留给下方短指示线；
        // 悬停：底色向中性 track 抬升；按压：再实一档。控件宽度/字号完全不变。
        let fill = if selected {
            theme::mix(theme::state_selected_surface(), theme::state_press_surface(), 0.30 * t)
        } else {
            theme::mix(theme::bg(), theme::state_hover_surface(), t)
        };
        c.round_rect(cx - w2 / 2.0, cy - h2 / 2.0, w2, h2, 8.0 * k, fill);
    }
    let border = if selected {
        theme::state_selected_border()
    } else {
        theme::mix(theme::border(), theme::state_selected_border(), t)
    };
    c.round_rect_stroke(cx - w2 / 2.0, cy - h2 / 2.0, w2, h2, 8.0 * k, 1.0 * k, border);
    let col = if selected {
        theme::text_color()
    } else {
        theme::mix(theme::muted(), theme::text_color(), t)
    };
    let tw = c.measure(label, 13.0 * k);
    c.text(label, 13.0 * k, cx - tw / 2.0, cy + 4.5 * k, col);
    if selected && !ui.pill_morph.running(ui.now) {
        // 品牌色的一小段下划线，与顶栏活动页签语汇一致；面积远小于整块填色
        c.round_rect(cx - tw / 2.0, cy + h2 / 2.0 - 3.6 * k, tw, 2.0 * k, 1.0 * k, theme::brand());
    }
    ui.hits.push(Zone { x, y, w: bw, h: bh, action, arg: 0 });
    bw
}

/// 数据范围切换时，选中胶囊下划线从旧胶囊中心滑到新胶囊中心的品牌色指示条（无额外缓存）。
fn pill_morph_overlay(c: &mut Canvas, ui: &PageUi, k: f32) {
    if !ui.pill_morph.running(ui.now) {
        return;
    }
    let p = crate::anim::Ease::OutCubic.apply(ui.pill_morph.raw_progress(ui.now));
    let (fx, fy, fw, fh) = ui.pill_from;
    let (tx, ty, tw, th) = ui.pill_to;
    let wf = (fw - 22.0 * k).max(4.0);
    let wt = (tw - 22.0 * k).max(4.0);
    let cx = fx + fw * 0.5 + (tx + tw * 0.5 - fx - fw * 0.5) * p;
    let y = fy + fh - 3.6 * k + (ty + th - fy - fh) * p;
    let w = wf + (wt - wf) * p;
    c.round_rect(cx - w / 2.0, y, w, 2.0 * k, 1.0 * k, theme::brand());
}

fn pager_hint(c: &mut Canvas, text: &str, k: f32) {
    let tw = c.measure(text, 12.0 * k);
    // 右下分页提示保留在页面底边留白带（最后一行卡片底边以下）；操作 toast 改居中显示，互不遮挡
    c.text(text, 12.0 * k, c.w as f32 - 28.0 * k - tw, c.h as f32 - 14.0 * k, theme::faint());
}

/// 右侧细滚动条：强调色 thumb 按当前（含过渡中的浮点）位置滑动，给出列表还能滚、滚到哪的持续反馈。
fn scroll_indicator(
    c: &mut Canvas,
    x: f32,
    top: f32,
    track_h: f32,
    visible: usize,
    total: usize,
    pos: f32,
    glow: f32,
    k: f32,
    accent: Rgb,
) {
    if total <= visible || track_h <= 1.0 {
        return;
    }
    let base_w = 4.0 * k;
    c.round_rect(x, top, base_w, track_h, base_w * 0.5, theme::mix(theme::bg(), theme::track(), 0.70));
    let max_scroll = total.saturating_sub(visible) as f32;
    let thumb_h = (track_h * visible as f32 / total as f32).max(26.0 * k).min(track_h);
    let frac = if max_scroll > 0.0 { (pos / max_scroll).clamp(0.0, 1.0) } else { 0.0 };
    let y = top + (track_h - thumb_h) * frac;
    // 滚动中 thumb 以轨道中心为轴平滑加粗 4→6px（进入 90ms / 回落 220ms，OutCubic），
    // 状态反馈只做形变不改轨道位置，不遮列表正文；减弱动效时 glow 恒 0。
    let g = glow.clamp(0.0, 1.0);
    let w = base_w + 2.0 * k * g;
    let tx = x - (w - base_w) * 0.5;
    c.round_rect(tx, y, w, thumb_h, w * 0.5, accent);
}

fn short_app(name: &str) -> String {
    name.strip_suffix(".exe").or_else(|| name.strip_suffix(".EXE")).unwrap_or(name).to_owned()
}

/// 数字滚动期间从品牌色逐渐回到正文色：起跳时整组数字带明显的品牌染色，落定后与常规界面一致。
fn counter_motion_color(elapsed_ms: f32) -> Rgb {
    let t = (elapsed_ms / crate::render::COUNTER_TOTAL_MS).clamp(0.0, 1.0);
    theme::mix(theme::brand(), theme::text_color(), Ease::OutCubic.apply(t))
}

// ------------------------------------------------------------ 概览

fn overview(c: &mut Canvas, snap: &Snapshot, cfg: &Config, ui: &mut PageUi, k: f32) {
    let w = c.w as f32;
    let prog = ui.enter.value(ui.now).clamp(0.0, 1.0);
    let d = &snap.data;

    // 大号今日总时长：固定槽位逐位滚动的数字轮，单位/间距位置不动、整体宽度恒等于终值宽度。
    // 1000ms：单列760ms OutCubic，右起错峰60ms（最多240ms），不再因跳到个位数而缩短或晃动。
    let total_txt = fmt_duration(snap.today_total);
    let face = crate::render::Face::Light;
    let tw = c.counter_width(&total_txt, 30.0 * k, face);
    if ui.live_count.running(ui.now) {
        let elapsed = crate::anim::LIVE_COUNTER_MS * ui.live_count.raw_progress(ui.now);
        let prev = fmt_duration(ui.live_from_today);
        if same_counter_template(&total_txt, &prev) {
            c.draw_counter_delta(&total_txt, &prev, 30.0 * k, (w - tw) / 2.0, 150.0 * k, face, elapsed);
        } else {
            // 跨模板（如 59m59s→1h0m / 9h59m→10h0m）会换单位与槽宽，直接显示终值避免错位混排。
            c.draw_counter(&total_txt, 30.0 * k, (w - tw) / 2.0, 150.0 * k, theme::text_color(), face, crate::render::COUNTER_TOTAL_MS);
        }
    } else {
        let elapsed = crate::render::COUNTER_TOTAL_MS * ui.count.raw_progress(ui.now);
        c.draw_counter(
            &total_txt,
            30.0 * k,
            (w - tw) / 2.0,
            150.0 * k,
            counter_motion_color(elapsed),
            face,
            elapsed,
        );
    }
    // 整分钟轻提示：仅真实跨过整分钟时在总时长右上浮出一次 +Nm（600ms，上浮 8px 后淡出，不占布局）。
    if let Some(t0) = ui.minute_plus_at {
        let age = ui.now.saturating_duration_since(t0).as_secs_f32() * 1000.0;
        let dur = crate::anim::MINUTE_PLUS_MS;
        if age < dur {
            let p = (age / dur).clamp(0.0, 1.0);
            let e = Ease::OutCubic.apply(p);
            let alpha = if p < 0.55 { 1.0 } else { (1.0 - (p - 0.55) / 0.45).clamp(0.0, 1.0) };
            let col = theme::mix(theme::bg(), theme::brand(), alpha);
            let hint = format!("+{}m", ui.minute_plus_delta);
            c.text(&hint, 13.0 * k, (w + tw) / 2.0 + 10.0 * k, 134.0 * k - 8.0 * k * e, col);
        }
    }
    let cap = "今日总使用时间";
    let cw = c.measure(cap, 12.0 * k);
    c.text(cap, 12.0 * k, (w - cw) / 2.0, 168.0 * k, theme::muted());

    // 今日预算：文字 + 细进度条（超出变红）
    let goal_on = cfg.goal_enabled && cfg.daily_goal > 0;
    if goal_on {
        let used = snap.today_total;
        let goal = cfg.daily_goal.max(1);
        let over = used >= goal;
        let col = if over { theme::over() } else { theme::good() };
        let tail = if over {
            format!("已超出 {}", fmt_minutes(used - goal))
        } else {
            format!("还剩 {}", fmt_minutes(goal - used))
        };
        let line = format!("今日预算 {} · {}", fmt_minutes(goal), tail);
        let lw = c.measure(&line, 12.0 * k);
        c.text(&line, 12.0 * k, (w - lw) / 2.0, 190.0 * k, col);
        let bx = 28.0 * k;
        let bw = w - 56.0 * k;
        c.round_rect(bx, 198.0 * k, bw, 4.0 * k, 2.0 * k, theme::track());
        let ratio = (used as f32 / goal as f32).clamp(0.0, 1.0) * prog;
        if ratio > 0.0 {
            c.round_rect(bx, 198.0 * k, (bw * ratio).max(2.0 * k), 4.0 * k, 2.0 * k, col);
        }
    }

    let row_y = if goal_on { 210.0 * k } else { 184.0 * k };
    let hline_y = row_y + 28.0 * k;

    // 导出 PDF 按钮（右侧）
    let ebw = c.measure("导出 PDF", 13.0 * k) + 24.0 * k;
    let ex = w - 28.0 * k - ebw;
    action_button(c, ui, ex, row_y, ebw, 24.0 * k, "导出 PDF", Action::ExportPdf, k);

    // 分类胶囊（今日）
    let mut sums: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
    for r in &snap.rows {
        *sums.entry(cat_of(&r.category).to_owned()).or_insert(0) += r.seconds;
    }
    let mut cats: Vec<(String, u64)> = sums.into_iter().filter(|(_, v)| *v > 0).collect();
    cats.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let total = snap.today_total.max(1) as f32;
    let limit = ex - 8.0 * k;
    let mut px = 28.0 * k;
    let mut shown_n = 0usize;
    for (name, secs) in &cats {
        let pct = *secs as f32 * 100.0 / total;
        let label = format!("{} {:.0}%", name, pct);
        let pw = c.measure(&label, 12.0 * k) + 26.0 * k;
        if px + pw > limit || shown_n >= 6 {
            break;
        }
        c.round_rect(px, row_y + 1.0 * k, pw, 22.0 * k, 11.0 * k, theme::track());
        c.dot(px + 11.0 * k, row_y + 12.0 * k, 3.0 * k, theme::category_color(name));
        c.text(&label, 12.0 * k, px + 18.0 * k, row_y + 16.0 * k, theme::text_color());
        px += pw + 6.0 * k;
        shown_n += 1;
    }
    if cats.len() > shown_n && px + 30.0 * k <= limit {
        c.text(&format!("+{}", cats.len() - shown_n), 12.0 * k, px + 4.0 * k, row_y + 16.0 * k, theme::muted());
    }

    c.hline((28.0 * k) as i32, hline_y as i32, (w - 56.0 * k) as i32, theme::border());

    if snap.rows.is_empty() {
        let msg = "今日暂无记录 · 有动静就会开始计时";
        let mw = c.measure(msg, 14.0 * k);
        c.text(msg, 14.0 * k, (w - mw) / 2.0, (c.h as f32) / 2.0, theme::faint());
        let note = format!("空闲超过 {} 秒会暂停计时；看视频有声则继续", cfg.idle_threshold);
        let nw = c.measure(&note, 12.0 * k);
        c.text(&note, 12.0 * k, (w - nw) / 2.0, (c.h as f32) / 2.0 + 22.0 * k, theme::faint());
        return;
    }

    let top = hline_y + 10.0 * k;
    // 对齐 v3：行高 34 + 16 间距，一屏 8 行；圆角描边卡片 + 悬停柔和底色
    let row_h = 34.0 * k;
    let row_step = 50.0 * k;
    let visible = (((c.h as f32 - top - 22.0 * k) / row_step).floor() as usize).max(1);
    let max_scroll = snap.rows.len().saturating_sub(visible);
    let scroll = ui.overview_scroll.min(max_scroll);
    ui.overview_scroll = scroll;
    let (rolling, lower, draw_n, roll_q, roll_pos) = ui.scroll_frame(ui.now, scroll, visible, max_scroll);

    let right_x = w - 28.0 * k;
    let bar_x2 = right_x - 8.0 * k;
    let bar_x1 = bar_x2 - 56.0 * k;
    let pct_x2 = bar_x1 - 12.0 * k;
    let cum_x2 = pct_x2 - 76.0 * k;
    let today_x2 = cum_x2 - 92.0 * k;
    let cat_x2 = today_x2 - 84.0 * k;
    let name_x = 56.0 * k;

    // 滚动过渡：绘制 [旧/新视口 + 新进入的一行] 的并集；随后整体位移裁切到视口，呈现逐行平滑滚动
    for (i, row) in snap.rows.iter().skip(lower).take(draw_n).enumerate() {
        let y = top + i as f32 * row_step;
        let rect = (22.0 * k, y, w - 44.0 * k, row_h);
        if i < visible {
            ui.hover_rows.push(rect);
        }
        list_row_frame(c, ui, k, rect, 6.0);
        app_icon(c, d, &row.name, &row.display, 32.0 * k, y + 7.0 * k, (16.0 * k).round() as i32);
        let name = fit_right(c, &row.display, 14.0 * k, (cat_x2 - name_x - 10.0 * k).max(40.0 * k));
        c.text(&name, 14.0 * k, name_x, y + 22.0 * k, theme::text_color());
        right(c, cat_of(&row.category), 12.0 * k, cat_x2, y + 22.0 * k, theme::muted());
        right_mono(c, &fmt_hm(row.seconds), 12.0 * k, today_x2, y + 22.0 * k, theme::text_color());
        let cum = d.cumulative_map.get(&row.name).copied().unwrap_or(row.seconds);
        right_mono(c, &fmt_hm(cum), 12.0 * k, cum_x2, y + 22.0 * k, theme::muted());
        let pct = if snap.today_total > 0 { row.seconds as f32 * 100.0 / snap.today_total as f32 } else { 0.0 };
        right_mono(c, &format!("{pct:.1}%"), 12.0 * k, pct_x2, y + 22.0 * k, theme::muted());
        let grow = stagger(prog, i, 0.03);
        // 条比例与占比列同口径：占今日总时长的比例（不是相对榜首）
        let ratio = if snap.today_total > 0 { row.seconds as f32 / snap.today_total as f32 } else { 0.0 };
        c.bar(bar_x1, y + 14.0 * k, 56.0 * k, 5.0 * k, ratio * grow, theme::track(), theme::brand());
    }
    if rolling {
        let region_h = (visible as f32 * row_step + row_h + 2.0 * k).ceil() as i32;
        let view_h = (visible as f32 * row_step).round() as i32;
        let shift = (roll_q * row_step).round() as i32;
        c.scroll_region_up(top.round() as i32, region_h, view_h, shift, theme::bg());
    }

    // 记录较少时，在下面补三张摘要卡（用得最多 / 峰值时段 / 今日预算）
    let used_rows = snap.rows.len().min(visible);
    let sy = top + used_rows as f32 * row_step + 14.0 * k;
    if snap.rows.len() < visible && sy + 64.0 * k < c.h as f32 {
        c.hline((28.0 * k) as i32, sy as i32, (w - 56.0 * k) as i32, theme::border());
        let col_w = (w - 56.0 * k) / 3.0;
        let peak_info = d
            .hourly
            .iter()
            .enumerate()
            .max_by_key(|(_, v)| **v)
            .filter(|(_, v)| **v > 0)
            .map(|(h, v)| format!("{:02}:00 · {}", h, fmt_hm(*v)))
            .unwrap_or_else(|| "—".to_owned());
        let budget_txt = if goal_on {
            let goal = cfg.daily_goal.max(1);
            if snap.today_total >= goal {
                format!("已超出 {}", fmt_minutes(snap.today_total - goal))
            } else {
                format!("还剩 {}", fmt_minutes(goal - snap.today_total))
            }
        } else {
            "未设预算".to_owned()
        };
        let budget_col = if !goal_on {
            theme::faint()
        } else if snap.today_total >= cfg.daily_goal {
            theme::over()
        } else {
            theme::good()
        };
        let cards: [(&str, String, Rgb); 3] = [
            ("用得最多", format!("{} · {}", snap.rows[0].display, fmt_hm(snap.rows[0].seconds)), theme::text_color()),
            ("峰值时段", peak_info, theme::text_color()),
            ("今日预算", budget_txt, budget_col),
        ];
        for (i, (label, value, col)) in cards.iter().enumerate() {
            let x = 28.0 * k + i as f32 * col_w;
            c.text(label, 12.0 * k, x + 8.0 * k, sy + 24.0 * k, theme::muted());
            let v = fit_right(c, value, 14.0 * k, col_w - 20.0 * k);
            c.text(&v, 14.0 * k, x + 8.0 * k, sy + 48.0 * k, *col);
        }
    }

    if snap.rows.len() > visible {
        scroll_indicator(c, w - 14.0 * k, top, visible as f32 * row_step, visible, snap.rows.len(), roll_pos, ui.scroll_glow.value(ui.now), k, theme::brand());
        pager_hint(c, &format!("第 {}-{} 项 / 共 {} 项 · 滚轮翻页", scroll + 1, scroll + visible, snap.rows.len()), k);
    }
}
// ------------------------------------------------------------ 累计

fn cumulative(c: &mut Canvas, d: &crate::collector::Data, ui: &mut PageUi, k: f32) {
    let w = c.w as f32;
    let prog = ui.enter.value(ui.now).clamp(0.0, 1.0);
    section(c, "累计应用", 28.0 * k, 124.0 * k, k);
    let total_n = d.cumulative.len();
    let hn = format!("{} 个", total_n);
    let hx = 28.0 * k + c.measure("累计应用", 14.0 * k) + 8.0 * k;
    c.text(&hn, 12.0 * k, hx, 124.0 * k, theme::muted());
    let sum: u64 = d.cumulative.iter().map(|r| r.seconds).sum();
    // 合计：与概览同一套固定槽逐位滚轮（Consolas 等宽），标签位置以最终数字宽度算好，不会移动
    let total_txt = fmt_duration(sum);
    let face = crate::render::Face::Mono;
    let tw = c.counter_width(&total_txt, 13.0 * k, face);
    let value_x = w - 28.0 * k - tw;
    if ui.live_count.running(ui.now) {
        let elapsed = crate::anim::LIVE_COUNTER_MS * ui.live_count.raw_progress(ui.now);
        let prev = fmt_duration(ui.live_from_cum);
        if same_counter_template(&total_txt, &prev) {
            c.draw_counter_delta(&total_txt, &prev, 13.0 * k, value_x, 124.0 * k, face, elapsed);
        } else {
            c.draw_counter(&total_txt, 13.0 * k, value_x, 124.0 * k, theme::text_color(), face, crate::render::COUNTER_TOTAL_MS);
        }
    } else {
        let elapsed = crate::render::COUNTER_TOTAL_MS * ui.count.raw_progress(ui.now);
        c.draw_counter(
            &total_txt,
            13.0 * k,
            value_x,
            124.0 * k,
            counter_motion_color(elapsed),
            face,
            elapsed,
        );
    }
    let cap = "合计";
    let cw = c.measure(cap, 12.0 * k);
    c.text(cap, 12.0 * k, value_x - 8.0 * k - cw, 124.0 * k, theme::muted());
    c.hline((28.0 * k) as i32, (150.0 * k) as i32, (w - 56.0 * k) as i32, theme::border());
    if d.cumulative.is_empty() {
        empty_hint(c, "暂无累计数据", k);
        return;
    }
    let visible = 8usize.min((((c.h as f32 - 166.0 * k - 44.0 * k) / (50.0 * k)).floor() as usize).max(1));
    let max_scroll = total_n.saturating_sub(visible);
    let scroll = ui.cumulative_scroll.min(max_scroll);
    ui.cumulative_scroll = scroll;
    let (rolling, lower, draw_n, roll_q, roll_pos) = ui.scroll_frame(ui.now, scroll, visible, max_scroll);
    let right_x = w - 28.0 * k;
    let bar_x2 = right_x - 8.0 * k;
    let bar_x1 = bar_x2 - 56.0 * k;
    let pct_x2 = bar_x1 - 12.0 * k;
    let today_x2 = pct_x2 - 68.0 * k;
    let cum_x2 = today_x2 - 94.0 * k;
    let name_x = 84.0 * k;
    let max_secs = d.cumulative.iter().map(|r| r.seconds).max().unwrap_or(1).max(1) as f32;

    for (i, row) in d.cumulative.iter().skip(lower).take(draw_n).enumerate() {
        let y = 166.0 * k + i as f32 * 50.0 * k;
        let rect = (22.0 * k, y, w - 44.0 * k, 34.0 * k);
        if i < visible {
            ui.hover_rows.push(rect);
        }
        list_row_frame(c, ui, k, rect, 6.0);
        right_mono(c, &format!("{:02}", lower + i + 1), 12.0 * k, 46.0 * k, y + 22.0 * k, theme::faint());
        app_icon(c, d, &row.name, &row.display, 56.0 * k, y + 8.0 * k, (16.0 * k).round() as i32);
        let name = fit_right(c, &row.display, 14.0 * k, (cum_x2 - name_x - 10.0 * k).max(40.0 * k));
        c.text(&name, 14.0 * k, name_x, y + 22.0 * k, theme::text_color());
        right_mono(c, &fmt_duration(row.seconds), 13.0 * k, cum_x2, y + 22.0 * k, theme::text_color());
        let today = d.today_map.get(&row.name).copied().unwrap_or(0);
        if today > 0 {
            right_mono(c, &fmt_duration(today), 12.0 * k, today_x2, y + 22.0 * k, theme::muted());
        } else {
            right(c, "—", 12.0 * k, today_x2, y + 22.0 * k, theme::faint());
        }
        let pct = if sum > 0 { row.seconds as f32 * 100.0 / sum as f32 } else { 0.0 };
        right(c, &format!("{pct:.1}%"), 12.0 * k, pct_x2, y + 22.0 * k, theme::muted());
        let grow = stagger(prog, i, 0.035);
        c.bar(bar_x1, y + 15.0 * k, 56.0 * k, 5.0 * k, (row.seconds as f32 / max_secs) * grow, theme::track(), theme::brand());
    }
    if rolling {
        let top = 166.0 * k;
        let row_h = 34.0 * k;
        let row_step = 50.0 * k;
        let region_h = (visible as f32 * row_step + row_h + 2.0 * k).ceil() as i32;
        let view_h = (visible as f32 * row_step).round() as i32;
        let shift = (roll_q * row_step).round() as i32;
        c.scroll_region_up(top.round() as i32, region_h, view_h, shift, theme::bg());
    }
    if total_n > visible {
        scroll_indicator(c, w - 14.0 * k, 166.0 * k, visible as f32 * 50.0 * k, visible, total_n, roll_pos, ui.scroll_glow.value(ui.now), k, theme::brand());
        pager_hint(c, &format!("第 {}-{} 项 / 共 {} 项 · 滚轮翻页", scroll + 1, scroll + visible, total_n), k);
    }
}

// ------------------------------------------------------------ 图表（饼图/柱状图 × 今日/累计）

fn nice_step(peak: f32) -> f32 {
    // 分钟档从 1m 起逐分钟加密，避免 8 分钟峰值直接跳到 20m 顶导致大半张图空着；
    // 30m 后按常用整刻度过档。所有档位都能被 axis_label 格式化为整分/整时。
    const LADDER: [f32; 28] = [
        1.0, 2.0, 5.0, 10.0, 15.0, 30.0,
        60.0, 120.0, 180.0, 240.0, 300.0, 360.0, 420.0, 480.0, 540.0, 600.0,
        720.0, 900.0, 1200.0, 1500.0, 1800.0, 2700.0, 3600.0,
        5400.0, 7200.0, 10800.0, 14400.0, 21600.0,
    ];
    for s in LADDER {
        if s * 4.0 >= peak {
            return s;
        }
    }
    ((peak / 4.0) / 3600.0).ceil().max(1.0) * 3600.0
}

fn axis_label(secs: u64) -> String {
    if secs == 0 {
        "0".to_owned()
    } else if secs >= 3600 {
        let h = secs / 3600;
        if secs % 3600 == 0 { format!("{}h", h) } else { format!("{}h{}m", h, (secs % 3600) / 60) }
    } else if secs % 60 == 0 {
        format!("{}m", secs / 60)
    } else {
        format!("{}s", secs)
    }
}

/// 饼图引线标签用整百分比，但极小的非零项不能显示成 0%（显示 <1%）。
fn pct_short(secs: u64, total: u64) -> String {
    if secs == 0 || total == 0 {
        return "0%".to_owned();
    }
    let pct = secs as f32 * 100.0 / total as f32;
    if pct < 1.0 {
        "<1%".to_owned()
    } else {
        format!("{pct:.0}%")
    }
}

/// 饼图小于该占比的多个极小应用合并为一个「其他 N 项」扇区：避免几片 1–3px 宽的
/// 窄扇区挤在同一角度带里看起来像叠片；数据/其他页面不受影响。
const PIE_GROUP_SHARE: f32 = 0.02;

fn chart(c: &mut Canvas, snap: &Snapshot, d: &crate::collector::Data, ui: &mut PageUi, k: f32) {
    let w = c.w as f32;
    let prog = ui.enter.value(ui.now).clamp(0.0, 1.0);
    section(c, "分布图表", 28.0 * k, 124.0 * k, k);
    // 切换胶囊：饼图 / 柱状图，今日 / 累计
    let mut bx = 142.0 * k;
    let by = 104.0 * k;
    bx += toggle_pill(c, ui, bx, by, "饼图", Action::ChartPie, ui.chart_type == 0, k) + 6.0 * k;
    bx += toggle_pill(c, ui, bx, by, "柱状图", Action::ChartBar, ui.chart_type == 1, k) + 12.0 * k;
    bx += toggle_pill(c, ui, bx, by, "今日", Action::ScopeToday, ui.chart_scope == 0, k) + 6.0 * k;
    let _ = toggle_pill(c, ui, bx, by, "累计", Action::ScopeCum, ui.chart_scope == 1, k);
    pill_morph_overlay(c, ui, k);
    c.hline((28.0 * k) as i32, (150.0 * k) as i32, (w - 56.0 * k) as i32, theme::border());

    let today_scope = ui.chart_scope == 0;
    let rows: Vec<(String, String, u64)> = if today_scope {
        snap.rows
            .iter()
            .filter(|r| r.seconds > 0)
            .take(10)
            .map(|r| (r.name.clone(), r.display.clone(), r.seconds))
            .collect()
    } else {
        d.cumulative
            .iter()
            .filter(|r| r.seconds > 0)
            .take(10)
            .map(|r| (r.name.clone(), r.display.clone(), r.seconds))
            .collect()
    };
    let raw_note: Vec<(String, u64)> = rows.iter().map(|r| (r.0.clone(), r.2)).collect();
    ui.chart_note((ui.chart_type as u8, ui.chart_scope as u8), raw_note, ui.now, ui.anim_on && !ui.enter.running(ui.now));
    if rows.is_empty() {
        empty_hint(c, if today_scope { "今日暂无记录" } else { "暂无累计数据" }, k);
        return;
    }
    let total: u64 = rows.iter().map(|r| r.2).sum::<u64>().max(1);
    let palette = theme::palette_colors();
    let morph_q: Option<f32> = if ui.chart_morph.running(ui.now) {
        Some(crate::anim::Ease::OutCubic.apply(ui.chart_morph.raw_progress(ui.now)).clamp(0.0, 1.0))
    } else {
        None
    };
    let old_total = ui.chart_old_total.max(1) as f32;
    let old_secs = |name: &str| -> f32 {
        ui.chart_old_rows.iter().find(|r| r.0 == name).map(|r| r.1 as f32).unwrap_or(0.0)
    };

    if ui.chart_type == 0 {
        // 聚合极小项：按原始秒数排序（与图例标签顺序一致）
        let mut viz: Vec<(String, String, u64)> = Vec::new();
        let mut tiny: Vec<(String, String, u64)> = Vec::new();
        for (n, disp, secs) in rows.iter().cloned() {
            if (secs as f32 / total as f32) < PIE_GROUP_SHARE {
                tiny.push((n, disp, secs));
            } else {
                viz.push((n, disp, secs));
            }
        }
        if tiny.len() >= 2 {
            let cnt = tiny.len();
            let sum: u64 = tiny.iter().map(|t| t.2).sum();
            viz.push(("__other__".to_owned(), format!("其他 {} 项", cnt), sum));
        } else {
            viz.extend(tiny);
        }
        viz.sort_by(|a, b| b.2.cmp(&a.2));

        let top = 176.0 * k;
        let bottom = c.h as f32 - 26.0 * k;
        let cx = w / 2.0;
        let cy = top + (bottom - top) * 0.50;
        let r = (((w - 300.0 * k) * 0.5).min((bottom - top) * 0.5 - 36.0 * k)).max(60.0 * k);
        let r_in = r * 0.56;
        let start0 = -std::f32::consts::FRAC_PI_2;
        let mut angles: Vec<(f32, f32)> = Vec::new();
        let mut acc = 0.0f32;
        // (名称, 起始占比, 占比, 颜色)：新图最终排序与位置，用于标签/终态与 morph 目标。
        let mut new_info: Vec<(String, f32, f32, Rgb)> = Vec::new();
        for (i, (name, _disp, secs)) in viz.iter().enumerate() {
            let final_frac = *secs as f32 / total as f32;
            let sweep = final_frac * std::f32::consts::TAU;
            angles.push((start0 + acc + sweep / 2.0, sweep));
            new_info.push((name.clone(), acc / std::f32::consts::TAU, final_frac, palette[i % palette.len()]));
            acc += sweep;
        }
        let sectors: Vec<(f32, f32, Rgb)> = if let Some(q) = morph_q {
            // 旧图按名称重建同样的 <2% 合并规则、旧排序、旧起始角与旧颜色；再与同名的新闻扇区插值
            // 起始占比+扫角+颜色，旧独有扇区收缩、新独有扇区原地长出；__other__ 也按名称匹配，不再从 0 硬起。
            let old_sum: f32 = ui.chart_old_rows.iter().map(|r| r.1 as f32).sum::<f32>().max(1.0);
            let mut old_big: Vec<(String, f32)> = Vec::new();
            let mut old_tiny: Vec<(String, f32)> = Vec::new();
            for (name, secs) in &ui.chart_old_rows {
                let frac = *secs as f32 / old_sum;
                if frac < PIE_GROUP_SHARE { old_tiny.push((name.clone(), frac)); } else { old_big.push((name.clone(), frac)); }
            }
            if old_tiny.len() >= 2 {
                let sum: f32 = old_tiny.iter().map(|t| t.1).sum();
                old_big.push(("__other__".to_owned(), sum));
            } else {
                old_big.extend(old_tiny);
            }
            old_big.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            let mut old_info: Vec<(String, f32, f32, Rgb)> = Vec::new();
            let mut oacc = 0.0f32;
            for (i, (name, frac)) in old_big.iter().enumerate() {
                old_info.push((name.clone(), oacc, *frac, palette[i % palette.len()]));
                oacc += *frac;
            }
            let mut out: Vec<(f32, f32, Rgb)> = Vec::new();
            for ni in &new_info {
                let old = old_info.iter().find(|o| o.0 == ni.0);
                let (start_f, frac, col) = if let Some(o) = old {
                    (o.1 + (ni.1 - o.1) * q, o.2 + (ni.2 - o.2) * q, theme::mix(o.3, ni.3, q))
                } else {
                    (ni.1, ni.2 * q, ni.3)
                };
                if frac > 0.00001 {
                    out.push((start0 + start_f.max(0.0) * std::f32::consts::TAU, frac.max(0.0) * std::f32::consts::TAU, col));
                }
            }
            for oi in &old_info {
                if !new_info.iter().any(|n| n.0 == oi.0) {
                    let frac = oi.2 * (1.0 - q);
                    if frac > 0.00001 {
                        out.push((start0 + oi.1.max(0.0) * std::f32::consts::TAU, frac * std::f32::consts::TAU, oi.3));
                    }
                }
            }
            out
        } else {
            let mut out: Vec<(f32, f32, Rgb)> = Vec::new();
            let mut a2 = 0.0f32;
            for (i, (_n, _disp, secs)) in viz.iter().enumerate() {
                let final_frac = *secs as f32 / total as f32;
                let sweep = final_frac * std::f32::consts::TAU;
                let shown_frac = ((prog - a2 / std::f32::consts::TAU) / final_frac).clamp(0.0, 1.0);
                if shown_frac > 0.0 && sweep * shown_frac > 0.0001 {
                    out.push((start0 + a2, sweep * shown_frac, palette[i % palette.len()]));
                }
                a2 += sweep;
            }
            out
        };
        c.pie_donut(cx, cy, r_in, r, &sectors);
        // 中心合计：范围切换时随占比从旧合计平滑过渡到新合计。
        let shown_total = if let Some(q) = morph_q {
            (old_total + (total as f32 - old_total) * q).round().max(0.0) as u64
        } else {
            total
        };
        let center_txt = fmt_duration(shown_total);
        let ctw = c.measure(&center_txt, 16.0 * k);
        c.text(&center_txt, 16.0 * k, cx - ctw / 2.0, cy + 4.0 * k, theme::text_color());
        let cap = if today_scope { "今日" } else { "累计" };
        let capw = c.measure(cap, 11.0 * k);
        c.text(cap, 11.0 * k, cx - capw / 2.0, cy + 20.0 * k, theme::muted());

        // 外圈引线标签：左右两侧各自防重叠（旧→新变形时标签等几何落定后再淡入）
        let alpha = if let Some(q) = morph_q { ((q - 0.58) / 0.32).clamp(0.0, 1.0) } else { ((prog - 0.55) / 0.35).clamp(0.0, 1.0) };
        if alpha > 0.0 {
            let mut left: Vec<(f32, String, usize)> = Vec::new();
            let mut rightv: Vec<(f32, String, usize)> = Vec::new();
            for (i, (_n, disp, secs)) in viz.iter().enumerate() {
                let mid = angles[i].0;
                let text = format!("{} {}", short_app(disp), pct_short(*secs, total));
                let text = fit_right(c, &text, 11.0 * k, 150.0 * k);
                let ay = cy + mid.sin() * (r + 26.0 * k);
                if mid.cos() >= 0.0 {
                    rightv.push((ay, text, i));
                } else {
                    left.push((ay, text, i));
                }
            }
            let gap = 18.0 * k;
            let ymin = cy - r - 40.0 * k;
            let ymax = cy + r + 40.0 * k;
            let spread = |mut v: Vec<(f32, String, usize)>| -> Vec<(f32, String, usize)> {
                v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                for i in 1..v.len() {
                    if v[i].0 < v[i - 1].0 + gap {
                        v[i].0 = v[i - 1].0 + gap;
                    }
                }
                if let Some(last) = v.last() {
                    let over = last.0 - ymax;
                    if over > 0.0 {
                        for item in v.iter_mut() {
                            item.0 -= over;
                        }
                    }
                }
                for i in (0..v.len().saturating_sub(1)).rev() {
                    if v[i].0 > v[i + 1].0 - gap {
                        v[i].0 = v[i + 1].0 - gap;
                    }
                }
                if let Some(first) = v.first() {
                    let under = ymin - first.0;
                    if under > 0.0 {
                        for item in v.iter_mut() {
                            item.0 += under;
                        }
                    }
                }
                v
            };
            let left = spread(left);
            let rightv = spread(rightv);
            let line_col = theme::mix(theme::bg(), theme::muted(), alpha);
            let text_col = theme::mix(theme::bg(), theme::text_color(), alpha);
            for (side, items) in [(-1.0f32, left), (1.0f32, rightv)] {
                for (ly, text, slice_i) in items {
                    let mid = angles[slice_i].0;
                    let ax = cx + mid.cos() * (r + 4.0 * k);
                    let ay = cy + mid.sin() * (r + 4.0 * k);
                    let elbow_x = cx + side * (r + 18.0 * k);
                    let end_x = cx + side * (r + 24.0 * k);
                    c.line(ax, ay, elbow_x, ly, 1.2 * k, line_col);
                    c.line(elbow_x, ly, end_x, ly, 1.2 * k, line_col);
                    let tw = c.measure(&text, 11.0 * k);
                    let tx = if side > 0.0 { end_x + 4.0 * k } else { end_x - 4.0 * k - tw };
                    c.text(&text, 11.0 * k, tx, ly + 4.0 * k, text_col);
                }
            }
        }
    } else {
        // 柱状图
        let left = 70.0 * k;
        let right_x = w - 28.0 * k;
        let top = 190.0 * k;
        let bottom = c.h as f32 - 58.0 * k;
        let peak = rows.iter().map(|r| r.2).max().unwrap_or(1) as f32;
        let step = nice_step(peak);
        let gmax = step * 4.0;
        // 变形基准：旧值按旧数据自己的轴换算成像素占比，再与新占比插值；
        // 绝不把旧累计秒数直接除到今日轴 gmax 上，避免柱高超出绘图区盖住顶栏（本次截图 bug）。
        let old_peak = ui.chart_old_rows.iter().map(|r| r.1).max().unwrap_or(0) as f32;
        let old_gmax = nice_step(old_peak.max(1.0)) * 4.0;
        for i in 0..=4 {
            let gy = bottom - (bottom - top) * (i as f32 / 4.0);
            c.hline(left as i32, gy as i32, (right_x - left) as i32, theme::grid());
            let lab = axis_label((step * i as f32).round() as u64);
            let tw = c.measure(&lab, 11.0 * k);
            c.text(&lab, 11.0 * k, left - 8.0 * k - tw, gy + 4.0 * k, theme::muted());
        }
        let n = rows.len().max(1);
        let slot = (right_x - left) / n as f32;
        let bw = (slot * 0.52).min(64.0 * k).max(10.0 * k);
        for (i, (name, disp, secs)) in rows.iter().enumerate() {
            let cx = left + slot * (i as f32 + 0.5);
            let grow = stagger(prog, i, 0.04);
            let frac = if let Some(q) = morph_q {
                morph_bar_fraction(old_secs(name), *secs as f32, old_gmax, gmax, q)
            } else {
                (*secs as f32 / gmax) * grow
            };
            let hfrac = frac.clamp(0.0, 1.0);
            let hgt = ((bottom - top) * hfrac).max(0.5);
            let col = palette[i % palette.len()];
            c.round_rect(cx - bw / 2.0, bottom - hgt, bw, hgt, 2.0 * k, col);
            if morph_q.is_some() || prog > 0.85 {
                let a = if let Some(q) = morph_q {
                    ((q - 0.78) / 0.22).clamp(0.0, 1.0)
                } else {
                    ((prog - 0.85) / 0.15).clamp(0.0, 1.0)
                };
                let val = fmt_duration(*secs);
                let val = fit_right(c, &val, 10.0 * k, slot - 4.0 * k);
                let vw = c.measure(&val, 10.0 * k);
                c.text(&val, 10.0 * k, cx - vw / 2.0, bottom - hgt - 6.0 * k, theme::mix(theme::bg(), theme::text_color(), a));
            }
            let short = short_app(disp);
            let short = fit_right(c, &short, 10.0 * k, slot - 4.0 * k);
            let sw = c.measure(&short, 10.0 * k);
            c.text(&short, 10.0 * k, cx - sw / 2.0, bottom + 18.0 * k, theme::muted());
        }
        c.hline(left as i32, bottom as i32, (right_x - left) as i32, theme::border());
        right(c, &format!("峰值 {}", fmt_duration(peak as u64)), 12.0 * k, right_x, top - 10.0 * k, theme::muted());
    }
}
// ------------------------------------------------------------ 时段（今日 24h + 最近 7 天热力）

fn hours(c: &mut Canvas, d: &crate::collector::Data, ui: &mut PageUi, k: f32) {
    let w = c.w as f32;
    let prog = ui.enter.value(ui.now).clamp(0.0, 1.0);
    let total: u64 = d.hourly.iter().sum();
    section(c, "今日时段分布", 28.0 * k, 124.0 * k, k);
    right(c, &format!("合计 {}", fmt_duration(total)), 12.0 * k, w - 28.0 * k, 124.0 * k, theme::muted());
    let peak = d.hourly.iter().copied().max().unwrap_or(0);
    let peak_h = d.hourly.iter().enumerate().max_by_key(|(_, v)| **v).map(|(h, _)| h).unwrap_or(0);
    if peak > 0 {
        c.text(&format!("高峰 {:02}:00–{:02}:00 · {}", peak_h, peak_h + 1, fmt_duration(peak)), 12.0 * k, 28.0 * k, 144.0 * k, theme::muted());
    }
    let _ = ui;
    // 对齐 v3：左侧留纵轴标尺列（0 / 1h），24 根柱从标尺右侧开始
    let left = 28.0 * k + 36.0 * k;
    let right_x = w - 28.0 * k;
    let bottom = 310.0 * k;
    let top = 166.0 * k;
    let cw = (right_x - left) / 24.0;
    let max_bar_h = bottom - top;
    for h in 0..24 {
        let sec = d.hourly[h] as f32;
        let ratio = (sec / 3600.0).min(1.0);
        let hgt = max_bar_h * ratio * prog;
        let x = left + h as f32 * cw + 1.0 * k;
        if hgt >= 1.0 {
            c.round_rect(x, bottom - hgt, (cw - 3.0 * k).max(1.0), hgt, 2.0 * k, theme::mix(theme::track_soft(), theme::heat_hi(), ratio));
        } else {
            c.round_rect(x, bottom - 1.0 * k, (cw - 3.0 * k).max(1.0), 1.0 * k, 1.0 * k, theme::track());
        }
        if h % 3 == 0 {
            let lab = format!("{h:02}");
            let lw = c.measure(&lab, 11.0 * k);
            c.text(&lab, 11.0 * k, left + h as f32 * cw + (cw - lw) / 2.0, bottom + 18.0 * k, theme::faint());
        }
    }
    c.hline(left as i32, bottom as i32, (right_x - left) as i32, theme::border());
    // 1h / 0 标尺（每小时最多计 1 小时）
    c.text("1h", 10.0 * k, 28.0 * k, top + 4.0 * k, theme::muted());
    c.text("0", 10.0 * k, 30.0 * k, bottom - 2.0 * k, theme::muted());
    if total == 0 {
        let msg = "今天还没有记录";
        let mw = c.measure(msg, 13.0 * k);
        c.text(msg, 13.0 * k, left + (right_x - left - mw) / 2.0, (top + bottom) / 2.0, theme::faint());
    }

    // 最近 7 天时段热力：标题独立一行，下面留出刻度行，避免与左侧标题挤在一起
    c.text("最近 7 天时段热力", 14.0 * k, 28.0 * k, 360.0 * k, theme::text_color());
    let hleft = 88.0 * k;
    let hright = w - 28.0 * k;
    let cell_w = (hright - hleft) / 24.0;
    let htop = 392.0 * k;
    let row_h = 26.0 * k;
    for h in (0..24).step_by(3) {
        let lab = format!("{h:02}");
        let lw = c.measure(&lab, 11.0 * k);
        let lx = hleft + h as f32 * cell_w + (cell_w - lw) / 2.0;
        c.text(&lab, 11.0 * k, lx, htop - 10.0 * k, theme::faint());
    }
    // 颜色语义对齐 v3：每格按该小时秒数 / 3600 封顶 1，而不是按全周峰值归一
    for (row, (date, slots, _)) in d.heat.iter().enumerate() {
        // 逐日期行显影：按页进入进度错开 30ms 从背景淡入到热力色，完后静止；无新增缓存。
        let row_g = stagger(prog, row, 0.05).clamp(0.0, 1.0);
        let y = htop + row as f32 * row_h;
        let label = date.get(5..).unwrap_or(date);
        c.text(label, 11.0 * k, 28.0 * k, y + 16.0 * k, theme::mix(theme::bg(), theme::muted(), row_g));
        for h in 0..24 {
            let v = slots[h];
            let ratio = (v as f32 / 3600.0).min(1.0);
            let x = hleft + h as f32 * cell_w;
            let col = if v == 0 {
                theme::mix(theme::bg(), theme::track_soft(), 0.55)
            } else {
                theme::mix(theme::heat_lo(), theme::heat_hi(), ratio)
            };
            c.round_rect(x + 1.0, y, cell_w - 2.0, 20.0 * k, 2.0 * k, theme::mix(theme::bg(), col, row_g));
        }
    }
    // 图例
    let ly = htop + 7.0 * row_h + 12.0 * k;
    let lx = w - 28.0 * k - 116.0 * k;
    c.text("少", 11.0 * k, lx - 14.0 * k, ly + 10.0 * k, theme::faint());
    for i in 0..5 {
        let t = i as f32 / 4.0;
        let col = theme::mix(theme::heat_lo(), theme::heat_hi(), t);
        c.round_rect(lx + i as f32 * 16.0 * k, ly, 14.0 * k, 8.0 * k, 2.0 * k, col);
    }
    c.text("多", 11.0 * k, lx + 84.0 * k, ly + 10.0 * k, theme::faint());
    c.text(
        "颜色越亮 = 该小时使用越久（上限按 1 小时算）",
        10.0 * k,
        28.0 * k,
        ly + 9.0 * k,
        theme::faint(),
    );
}

// ------------------------------------------------------------ 趋势（14 天 + 下拉选择）

fn catmull(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), t: f32) -> (f32, f32) {
    let t2 = t * t;
    let t3 = t2 * t;
    let x = 0.5 * ((2.0 * p1.0) + (-p0.0 + p2.0) * t + (2.0 * p0.0 - 5.0 * p1.0 + 4.0 * p2.0 - p3.0) * t2 + (-p0.0 + 3.0 * p1.0 - 3.0 * p2.0 + p3.0) * t3);
    let y = 0.5 * ((2.0 * p1.1) + (-p0.1 + p2.1) * t + (2.0 * p0.1 - 5.0 * p1.1 + 4.0 * p2.1 - p3.1) * t2 + (-p0.1 + 3.0 * p1.1 - 3.0 * p2.1 + p3.1) * t3);
    (x, y)
}

/// 趋势折线第 `s` 个子采样点（共 (n-1)*sub+1 个，含真实终点）。
///
/// 之前终点用 `seg=min(s/sub,n-2)` 且 `t=s%sub/sub`：s==total 时变成 seg=n-2,t=0，
/// 回到最后一段的起点，画出一条从终点折返的平行重影（陡升时最明显）。
/// 这里在 s==total 明确取最后一段 t=1，曲线严格向右推进、不折返。
fn trend_curve_sample(
    pts: &[(f32, f32)],
    sub: usize,
    s: usize,
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
) -> (f32, f32) {
    let n = pts.len();
    if n == 1 {
        return pts[0];
    }
    let sub = sub.max(1);
    let total = (n - 1) * sub;
    let s = s.min(total);
    let (seg, t) = if s == total {
        (n - 2, 1.0)
    } else {
        ((s / sub).min(n - 2), (s % sub) as f32 / sub as f32)
    };
    let p0 = pts[seg.saturating_sub(1)];
    let p1 = pts[seg];
    let p2 = pts[seg + 1];
    let p3 = pts[(seg + 2).min(n - 1)];
    let (x, y) = catmull(p0, p1, p2, p3, t);
    // Catmull-Rom 在陡升前会下冲：夹到绘图区，绝不穿过 0 基线或上界
    (x.clamp(left, right), y.clamp(top, bottom))
}

fn trend(c: &mut Canvas, d: &crate::collector::Data, ui: &mut PageUi, k: f32) {
    let w = c.w as f32;
    let prog = ui.enter.value(ui.now).clamp(0.0, 1.0);
    right(c, "最近 14 天", 12.0 * k, w - 28.0 * k, 132.0 * k, theme::muted());

    let n_choices = d.trend_choices.len();
    if n_choices == 0 {
        c.hline((28.0 * k) as i32, (150.0 * k) as i32, (w - 56.0 * k) as i32, theme::border());
        empty_hint(c, "暂无趋势数据", k);
        return;
    }
    let sel = ui.trend_index.min(n_choices - 1);
    ui.trend_index = sel;
    let name = &d.trend_choices[sel];
    let display = d
        .labels
        .get(name)
        .cloned()
        .unwrap_or_else(|| crate::db::display_name(name));

    // 切换按钮 ‹ › 与下拉名
    let btn_y = 112.0 * k;
    let mut bx = 28.0 * k;
    let pw = 26.0 * k;
    nav_button(c, ui, bx, btn_y, pw, 26.0 * k, "‹", Action::TrendPrev, sel > 0, k);
    bx += pw + 4.0 * k;
    nav_button(c, ui, bx, btn_y, pw, 26.0 * k, "›", Action::TrendNext, sel + 1 < n_choices, k);
    bx += pw + 10.0 * k;
    let dw = (300.0 * k).min(w - 28.0 * k - bx);
    let hit_w = dw.min(260.0 * k);
    let idx = Action::TogglePicker.idx();
    let hv = ui.act_hover[idx].value(ui.now).clamp(0.0, 1.0);
    // 名称 + 手绘下拉三角（v3 风格；不用 ▾ 字符，雅黑 UI 无此字形会显示方框）
    let shown = fit_right(c, &display, 14.0 * k, hit_w - 28.0 * k);
    let label_col = theme::mix(theme::muted(), theme::text_color(), hv);
    c.text(&shown, 14.0 * k, bx + 2.0 * k, btn_y + 18.0 * k, label_col);
    let tw = c.measure(&shown, 14.0 * k);
    let tx = bx + 2.0 * k + tw + 9.0 * k;
    let ty = btn_y + 9.0 * k;
    let tri_col = theme::mix(theme::faint(), theme::text_color(), hv);
    let stroke = 1.4 * k;
    c.line(tx, ty, tx + 9.0 * k, ty, stroke, tri_col);
    c.line(tx, ty, tx + 4.5 * k, ty + 5.0 * k, stroke, tri_col);
    c.line(tx + 9.0 * k, ty, tx + 4.5 * k, ty + 5.0 * k, stroke, tri_col);
    ui.hits.push(Zone { x: bx, y: btn_y, w: hit_w, h: 26.0 * k, action: Action::TogglePicker, arg: 0 });

    c.hline((28.0 * k) as i32, (150.0 * k) as i32, (w - 56.0 * k) as i32, theme::border());

    let series: &[(String, u64)] = d.trend_series.get(name).map(|v| v.as_slice()).unwrap_or(&[]);
    let empty_series = series.is_empty();
    let peak = series.iter().map(|(_, s)| *s).max().unwrap_or(0);
    let peak_txt = format!("峰值 {}", fmt_duration(peak));
    right(c, &peak_txt, 12.0 * k, w - 28.0 * k, 172.0 * k, theme::muted());

    if empty_series {
        empty_hint(c, "该应用暂无趋势数据", k);
    } else {
        let left = 68.0 * k;
        let right_x = w - 28.0 * k;
        let top = 190.0 * k;
        let bottom = c.h as f32 - 64.0 * k;
        if peak == 0 {
            let msg = "最近 14 天暂无记录";
            let mw = c.measure(msg, 14.0 * k);
            c.text(msg, 14.0 * k, left + (right_x - left - mw) / 2.0, (top + bottom) / 2.0, theme::faint());
        } else {
            let step = nice_step(peak as f32);
            let gmax = step * 4.0;
            for i in 0..=4 {
                let gy = bottom - (bottom - top) * (i as f32 / 4.0);
                c.hline(left as i32, gy as i32, (right_x - left) as i32, theme::grid());
                let lab = axis_label((step * i as f32).round() as u64);
                let tw = c.measure(&lab, 11.0 * k);
                c.text(&lab, 11.0 * k, left - 8.0 * k - tw, gy + 4.0 * k, theme::muted());
            }
            let n = series.len();
            let dx = if n > 1 { (right_x - left) / (n as f32 - 1.0) } else { 0.0 };
            let pts: Vec<(f32, f32)> = series
                .iter()
                .enumerate()
                .map(|(i, (_, secs))| {
                    let x = left + dx * i as f32;
                    let y = bottom - (bottom - top) * (*secs as f32 / gmax);
                    (x, y)
                })
                .collect();
            // Catmull-Rom 采样，按进度从左到右揭示
            let sub = 12usize;
            let total_samples = (n.saturating_sub(1)).max(1) * sub;
            let mut prev: Option<(f32, f32)> = None;
            for s in 0..=total_samples {
                let frac = s as f32 / total_samples as f32;
                if frac > prog + 0.0001 {
                    break;
                }
                let (qx, qy) = trend_curve_sample(&pts, sub, s, left, right_x, top, bottom);
                let pt = (qx, qy);
                if let Some(pp) = prev {
                    c.line(pp.0, pp.1, pt.0, pt.1, 2.2 * k, theme::brand());
                }
                prev = Some(pt);
            }
            // 数据点与 X 轴日期：最多 7 个均匀标签，且首尾日期都显示（不会漏掉今天）
            let label_n = n.min(7);
            let label_at = |k: usize| -> usize {
                if label_n <= 1 { 0 } else { ((k as f32 * (n - 1) as f32 / (label_n - 1) as f32).round() as usize).min(n - 1) }
            };
            for (i, (date, _)) in series.iter().enumerate() {
                let frac = if n > 1 { i as f32 / (n as f32 - 1.0) } else { 1.0 };
                if prog >= frac - 0.0001 {
                    c.dot(pts[i].0, pts[i].1, 2.8 * k, theme::brand());
                }
                if (0..label_n).any(|j| label_at(j) == i) {
                    let lab = date.get(5..).unwrap_or(date);
                    let lw = c.measure(lab, 10.0 * k);
                    let lx = (pts[i].0 - lw / 2.0).clamp(4.0 * k, w - 4.0 * k - lw);
                    c.text(lab, 10.0 * k, lx, bottom + 18.0 * k, theme::faint());
                }
            }
        }
        c.hline(left as i32, bottom as i32, (right_x - left) as i32, theme::border());
    }

    // 下拉选择面板（覆盖在图表上）
    if ui.picker_open {
        let visible = 10usize.min(n_choices);
        let row_h = 26.0 * k;
        let max_scroll = n_choices.saturating_sub(visible);
        let scroll = ui.picker_scroll.min(max_scroll);
        ui.picker_scroll = scroll;
        let px = bx;
        let py = btn_y + 32.0 * k;
        let pw = dw.max(220.0 * k);
        let list_h = visible as f32 * row_h;
        let foot_h = 24.0 * k;
        c.round_rect(px - 1.0 * k, py - 1.0 * k, pw + 2.0 * k, list_h + foot_h + 2.0 * k, 5.0 * k, theme::border());
        c.round_rect(px, py, pw, list_h + foot_h, 4.0 * k, theme::panel());
        for r in 0..visible {
            let idxv = scroll + r;
            if idxv >= n_choices {
                break;
            }
            let ry = py + r as f32 * row_h;
            let chosen = idxv == sel;
            let rect = (px, ry, pw, row_h);
            ui.hover_rows.push(rect);
            let hov_a = row_hover_alpha(ui, rect);
            if chosen || hov_a > 0.004 {
                let col = if chosen {
                    theme::state_selected_surface()
                } else {
                    theme::mix(theme::bg(), theme::state_hover_surface(), hov_a)
                };
                c.round_rect(px + 2.0 * k, ry + 1.0 * k, pw - 4.0 * k, row_h - 2.0 * k, 3.0 * k, col);
            }
            let nm = &d.trend_choices[idxv];
            let disp = d.labels.get(nm).cloned().unwrap_or_else(|| crate::db::display_name(nm));
            let t = fit_right(c, &disp, 13.0 * k, pw - 20.0 * k);
            c.text(&t, 13.0 * k, px + 10.0 * k, ry + 18.0 * k, if chosen { theme::text_color() } else { theme::muted() });
            ui.hits.push(Zone { x: px, y: ry, w: pw, h: row_h, action: Action::PickerPick, arg: idxv as i32 });
        }
        let foot = if n_choices > visible {
            format!("第 {}-{} 项 / 共 {} 项 · 滚轮翻页", scroll + 1, scroll + visible, n_choices)
        } else {
            format!("共 {} 个应用", n_choices)
        };
        let fw = c.measure(&foot, 11.0 * k);
        c.text(&foot, 11.0 * k, px + (pw - fw) / 2.0, py + list_h + 16.0 * k, theme::faint());
    }
}
// ------------------------------------------------------------ 分类（点击循环 + 右键改名）

pub const CATEGORIES: [&str; 6] = ["未分类", "工作", "学习", "娱乐", "社交", "其他"];

fn category(c: &mut Canvas, d: &crate::collector::Data, ui: &mut PageUi, k: f32) {
    let w = c.w as f32;
    let prog = ui.enter.value(ui.now).clamp(0.0, 1.0);
    section(c, "分类设置", 28.0 * k, 124.0 * k, k);
    let total = d.all_apps.len();
    let done = d.all_apps.iter().filter(|r| !r.category.trim().is_empty()).count();
    right(c, &format!("{} 个应用 · 已分类 {} 个", total, done), 12.0 * k, w - 28.0 * k, 124.0 * k, theme::muted());
    c.text("点击一行循环切换：未分类 → 工作 → 学习 → 娱乐 → 社交 → 其他 · 右键改名", 12.0 * k, 28.0 * k, 146.0 * k, theme::faint());
    c.hline((28.0 * k) as i32, (160.0 * k) as i32, (w - 56.0 * k) as i32, theme::border());
    if d.all_apps.is_empty() {
        empty_hint(c, "暂无应用数据", k);
        return;
    }
    let top = 172.0 * k;
    let step = 50.0 * k;
    let row_h = 34.0 * k;
    let visible = 8usize.min((((c.h as f32 - top - 26.0 * k) / step).floor() as usize).max(1));
    let max_scroll = total.saturating_sub(visible);
    let scroll = ui.category_scroll.min(max_scroll);
    ui.category_scroll = scroll;
    let (rolling, lower, draw_n, roll_q, roll_pos) = ui.scroll_frame(ui.now, scroll, visible, max_scroll);
    let right_x = w - 28.0 * k;
    let pill_w = 82.0 * k;
    let pill_x = right_x - pill_w - 6.0 * k;
    let cum_x2 = pill_x - 14.0 * k;
    let today_x2 = cum_x2 - 92.0 * k;
    let name_x = 60.0 * k;
    let max_name = (today_x2 - name_x - 12.0 * k).max(40.0 * k);

    for (i, row) in d.all_apps.iter().skip(lower).take(draw_n).enumerate() {
        let y = top + i as f32 * step;
        let rect = (22.0 * k, y, w - 44.0 * k, row_h);
        if i < visible {
            ui.hover_rows.push(rect);
        }
        list_row_frame(c, ui, k, rect, 6.0);
        let _ = (prog, i);
        app_icon(c, d, &row.name, &row.display, 30.0 * k, y + 8.0 * k, (18.0 * k).round() as i32);
        let name = fit_right(c, &row.display, 14.0 * k, max_name);
        c.text(&name, 14.0 * k, name_x, y + 22.0 * k, theme::text_color());
        right_mono(c, &fmt_duration(row.seconds), 12.0 * k, cum_x2, y + 22.0 * k, theme::text_color());
        let today = d.today_map.get(&row.name).copied().unwrap_or(0);
        if today > 0 {
            right_mono(c, &fmt_duration(today), 12.0 * k, today_x2, y + 22.0 * k, theme::muted());
        } else {
            right(c, "—", 12.0 * k, today_x2, y + 22.0 * k, theme::faint());
        }
        let cur = cat_of(&row.category);
        let dot_col = theme::category_color(cur);
        // 对齐 v3：未分类为透明描边胶囊，已分类用品牌柔底 + 品牌描边
        let (px0, py0, ph) = (pill_x, y + 5.0 * k, 24.0 * k);
        if row.category.trim().is_empty() {
            c.round_rect_stroke(px0, py0, pill_w, ph, 12.0 * k, 1.0 * k, theme::border());
        } else {
            c.round_rect(px0, py0, pill_w, ph, 12.0 * k, theme::state_selected_surface());
            c.round_rect_stroke(px0, py0, pill_w, ph, 12.0 * k, 1.0 * k, theme::state_selected_border());
        }
        c.dot(px0 + 12.0 * k, y + 17.0 * k, 3.0 * k, dot_col);
        c.text(cur, 12.0 * k, px0 + 20.0 * k, y + 22.0 * k, if row.category.trim().is_empty() { theme::muted() } else { theme::text_color() });
        if !rolling && i < visible {
            ui.hits.push(Zone {
                x: 22.0 * k,
                y,
                w: w - 44.0 * k,
                h: row_h,
                action: Action::CategoryRow,
                arg: (scroll + i) as i32,
            });
        }
    }
    if rolling {
        let region_h = (visible as f32 * step + row_h + 2.0 * k).ceil() as i32;
        let view_h = (visible as f32 * step).round() as i32;
        let shift = (roll_q * step).round() as i32;
        c.scroll_region_up(top.round() as i32, region_h, view_h, shift, theme::bg());
    }
    if total > visible {
        scroll_indicator(c, w - 14.0 * k, top, visible as f32 * step, visible, total, roll_pos, ui.scroll_glow.value(ui.now), k, theme::brand());
        pager_hint(c, &format!("第 {}-{} 项 / 共 {} 项 · 滚轮翻页", scroll + 1, scroll + visible, total), k);
    }
}

// ------------------------------------------------------------ 历史（30 天列表 + 选中日明细）

fn history(c: &mut Canvas, d: &crate::collector::Data, ui: &mut PageUi, k: f32) {
    let w = c.w as f32;
    if d.history.is_empty() {
        section(c, "历史", 28.0 * k, 124.0 * k, k);
        c.hline((28.0 * k) as i32, (150.0 * k) as i32, (w - 56.0 * k) as i32, theme::border());
        empty_hint(c, "暂无历史数据", k);
        return;
    }
    let right_x = w - 28.0 * k;
    let split = 310.0 * k;
    // 左侧列表
    c.text("最近 30 天", 14.0 * k, 28.0 * k, 124.0 * k, theme::text_color());
    let cnt = format!("共 {} 天", d.history.len());
    right(c, &cnt, 12.0 * k, split - 12.0 * k, 124.0 * k, theme::muted());
    c.hline((28.0 * k) as i32, (150.0 * k) as i32, (split - 28.0 * k) as i32, theme::border());

    let list_top = 160.0 * k;
    let row_h = 30.0 * k;
    let visible = (((c.h as f32 - list_top - 28.0 * k) / row_h).floor() as usize).max(1);
    let max_scroll = d.history.len().saturating_sub(visible);
    let scroll = ui.history_scroll.min(max_scroll);
    ui.history_scroll = scroll;
    let (rolling, lower, draw_n, roll_q, roll_pos) = ui.scroll_frame(ui.now, scroll, visible, max_scroll);
    let sel_idx = d
        .history
        .iter()
        .position(|(date, _, _)| *date == ui.history_selected)
        .unwrap_or(0);
    let sel_date = d.history[sel_idx].0.clone();
    let hist_q: Option<f32> = if ui.history_morph.running(ui.now) {
        Some(Ease::OutCubic.apply(ui.history_morph.raw_progress(ui.now)).clamp(0.0, 1.0))
    } else {
        None
    };

    for (i, (date, secs, _apps)) in d.history.iter().skip(lower).take(draw_n).enumerate() {
        let idx = lower + i;
        let y = list_top + i as f32 * row_h;
        let is_sel = idx == sel_idx;
        let rect = (24.0 * k, y, split - 28.0 * k, row_h - 2.0 * k);
        if i < visible {
            ui.hover_rows.push(rect);
        }
        let hov_a = row_hover_alpha(ui, rect);
        if is_sel || hov_a > 0.004 {
            let col = if is_sel {
                theme::state_selected_surface()
            } else {
                theme::mix(theme::bg(), theme::state_hover_surface(), 0.8 * hov_a)
            };
            c.round_rect(rect.0, rect.1, rect.2, rect.3, 4.0 * k, col);
        }
        if is_sel {
            c.round_rect_stroke(rect.0, rect.1, rect.2, rect.3, 4.0 * k, 2.0 * k, theme::brand());
        }
        c.text(date, 13.0 * k, 34.0 * k, y + 20.0 * k, if is_sel { theme::text_color() } else { theme::muted() });
        let val = fmt_hm(*secs);
        let vw = c.measure_mono(&val, 12.0 * k);
        c.text_mono(&val, 12.0 * k, split - 38.0 * k - vw, y + 20.0 * k, theme::muted());
        if !rolling && i < visible {
            ui.hits.push(Zone {
                x: 24.0 * k,
                y,
                w: split - 28.0 * k,
                h: row_h - 2.0 * k,
                action: Action::HistoryDay,
                arg: idx as i32,
            });
        }
    }
    if rolling {
        let region_h = (visible as f32 * row_h + (row_h - 2.0 * k) + 2.0 * k).ceil() as i32;
        let view_h = (visible as f32 * row_h).round() as i32;
        let shift = (roll_q * row_h).round() as i32;
        c.scroll_region_up(list_top.round() as i32, region_h, view_h, shift, theme::bg());
    }
    if d.history.len() > visible {
        scroll_indicator(c, split - 3.0 * k, list_top, visible as f32 * row_h, visible, d.history.len(), roll_pos, ui.scroll_glow.value(ui.now), k, theme::brand());
        let hint = format!("第 {}-{} 天 / 共 {} 天 · 滚轮翻页", scroll + 1, scroll + visible, d.history.len());
        c.text(&hint, 11.0 * k, 28.0 * k, c.h as f32 - 12.0 * k, theme::faint());
    }

    // 右侧选中日明细
    let detail = &d.history[sel_idx];
    let (_, day_total, day_apps_n) = detail;
    if hist_q.is_some() && !ui.history_from_date.is_empty() {
        // 日期数字逐位从旧日滚到新日（只动变化位），与右侧数据同一条 560ms 时间线。
        // draw_counter_delta 的完整时长是 LIVE_COUNTER_MS(420ms)，按 raw 传入保证延迟位恰在 560ms 落定。
        let elapsed = crate::anim::LIVE_COUNTER_MS * ui.history_morph.raw_progress(ui.now);
        c.draw_counter_delta(&sel_date, &ui.history_from_date, 14.0 * k, split + 14.0 * k, 124.0 * k, crate::render::Face::Regular, elapsed);
    } else {
        c.text(&sel_date, 14.0 * k, split + 14.0 * k, 124.0 * k, theme::text_color());
    }
    let shown_total = if let Some(q) = hist_q {
        (ui.history_from_total as f32 + (*day_total as f32 - ui.history_from_total as f32) * q).round().max(0.0) as u64
    } else {
        *day_total
    };
    let shown_apps = if let Some(q) = hist_q {
        (ui.history_from_apps as f32 + (*day_apps_n as f32 - ui.history_from_apps as f32) * q).round().max(0.0) as u32
    } else {
        *day_apps_n
    };
    let meta = format!("合计 {} · {} 个应用", fmt_duration(shown_total), shown_apps);
    right(c, &meta, 12.0 * k, right_x, 124.0 * k, theme::muted());
    c.hline((split + 14.0 * k) as i32, (150.0 * k) as i32, (right_x - split - 14.0 * k) as i32, theme::border());

    let rows = d.day_details.get(&sel_date).cloned().unwrap_or_default();
    if rows.is_empty() {
        let msg = "这一天没有记录";
        let mw = c.measure(msg, 14.0 * k);
        c.text(msg, 14.0 * k, split + 14.0 * k + (right_x - split - 14.0 * k - mw) / 2.0, 320.0 * k, theme::faint());
        return;
    }
    let day_den = (*day_total).max(1) as f32;
    let dtop = 162.0 * k;
    let dstep = 40.0 * k;
    let max_rows = 8usize.min((((c.h as f32 - dtop - 44.0 * k) / dstep).floor() as usize).max(1));
    let old_den = ui.history_from_total.max(1) as f32;
    for (i, row) in rows.iter().take(max_rows).enumerate() {
        let y = dtop + i as f32 * dstep;
        let (shown_secs, frac, alpha) = if let Some(q) = hist_q {
            let old = ui.history_from_rows.iter().find(|r| r.0 == row.name).map(|r| r.1);
            let old_s = old.unwrap_or(0);
            let existed = old.is_some();
            let old_frac = old_s as f32 / old_den;
            let new_frac = row.seconds as f32 / day_den;
            let s = old_s as f32 + (row.seconds as f32 - old_s as f32) * q;
            (s.round().max(0.0) as u64, (old_frac + (new_frac - old_frac) * q).clamp(0.0, 1.0), if existed { 1.0 } else { q })
        } else {
            (row.seconds, (row.seconds as f32 / day_den).clamp(0.0, 1.0), 1.0)
        };
        if alpha > 0.04 {
            app_icon(c, d, &row.name, &row.display, split + 14.0 * k, y + 4.0 * k, (16.0 * k).round() as i32);
        }
        let dur = fmt_hm(shown_secs);
        let dw = c.measure_mono(&dur, 12.0 * k);
        let name_max = (right_x - split - 14.0 * k - 22.0 * k - 16.0 * k - dw).max(50.0 * k);
        let nm = fit_right(c, &row.display, 13.0 * k, name_max);
        c.text(&nm, 13.0 * k, split + 38.0 * k, y + 17.0 * k, theme::mix(theme::bg(), theme::text_color(), alpha));
        c.text_mono(&dur, 12.0 * k, right_x - dw, y + 17.0 * k, theme::mix(theme::bg(), theme::muted(), alpha));
        c.bar(split + 38.0 * k, y + 25.0 * k, (name_max + dw + 4.0 * k).min(240.0 * k), 4.0 * k, frac, theme::track(), theme::mix(theme::bg(), theme::brand(), alpha));
    }
    if rows.len() > max_rows {
        c.text(&format!("另有 {} 个应用未显示", rows.len() - max_rows), 12.0 * k, split + 14.0 * k, dtop + max_rows as f32 * dstep + 8.0 * k, theme::faint());
    }
}
fn pomodoro(c: &mut Canvas, ui: &mut PageUi, cfg: &Config, k: f32) {
    let w = c.w as f32;
    let cx = w / 2.0;
    let cy = 296.0 * k;
    let r = 104.0 * k;
    let phase = ui.pomo.phase_name();
    section(c, &format!("番茄钟 · {phase}"), 28.0 * k, 124.0 * k, k);
    c.hline((28.0 * k) as i32, (150.0 * k) as i32, (w - 56.0 * k) as i32, theme::border());

    // 完成反馈（≤400ms）：外圈由 BRAND 高光淡回 TRACK + 中央数字 5% 脉冲一次
    let flash = if ui.anim_on {
        ui.pomo_flash
            .map(|t| ui.now.saturating_duration_since(t).as_secs_f32())
    } else {
        None
    };
    let glow = flash
        .map(|dt| if dt < 0.4 { 1.0 - Ease::OutCubic.apply(dt / 0.4) } else { 0.0 })
        .unwrap_or(0.0);
    // 运行中：4.8s 周期的轻柔呼吸（环的亮度/厚度 + “进行中”标签着色），仅在番茄页且允许动效时生效。
    let elapsed_f = ui.pomo.elapsed_f32(ui.now);
    let breath = if ui.anim_on && ui.pomo.running {
        0.5 + 0.5 * (elapsed_f * std::f32::consts::TAU / 4.8).sin()
    } else {
        0.0
    };
    let pulse = flash
        .map(|dt| {
            if dt < 0.24 {
                (std::f32::consts::PI * dt / 0.24).sin()
            } else {
                0.0
            }
        })
        .unwrap_or(0.0);

    // 外圈 + 进度弧：呼吸时轨道向品牌色轻微提亮、环厚 2.2→2.8px；完成闪亮(400ms)优先。
    let ring_mix = (glow * 0.85).max((1.0 - glow) * breath * 0.22);
    c.dot(cx, cy, r + 0.35 * k * breath * (1.0 - glow), theme::mix(theme::track(), theme::brand(), ring_mix));
    c.dot(cx, cy, r - (2.2 + 0.55 * breath * (1.0 - glow)) * k, theme::bg());
    let total = ui.pomo.total().max(1) as f32;
    let live = (elapsed_f / total).clamp(0.0, 1.0);
    let done = if ui.pomo_arc.running(ui.now) {
        ui.pomo_arc.value(ui.now).clamp(0.0, 1.0)
    } else {
        live
    };
    let seg = 240usize;
    let amp = r - 1.5 * k;
    let mut prev_pt: Option<(f32, f32)> = None;
    for i in 0..=seg {
        let t = i as f32 / seg as f32;
        if t > done {
            break;
        }
        let ang = -std::f32::consts::FRAC_PI_2 + t * std::f32::consts::TAU;
        let pt = (cx + ang.cos() * amp, cy + ang.sin() * amp);
        if let Some(pp) = prev_pt {
            c.line(pp.0, pp.1, pt.0, pt.1, 3.0 * k, theme::brand());
        }
        prev_pt = Some(pt);
    }

    let rem = ui.pomo.remaining();
    let text = format!("{:02}:{:02}", rem / 60, rem % 60);
    let fs = 34.0 * k * (1.0 + 0.05 * pulse);
    let tw = c.measure_light(&text, fs);
    c.text_light(&text, fs, cx - tw / 2.0, cy + 12.0 * k * (1.0 + 0.05 * pulse), theme::brand());
    let sub = if ui.pomo.running { "进行中" } else { "已暂停" };
    let sw = c.measure(sub, 13.0 * k);
    let sub_col = if ui.pomo.running && ui.anim_on {
        theme::mix(theme::faint(), theme::brand(), 0.15 + 0.35 * breath)
    } else {
        theme::faint()
    };
    c.text(sub, 13.0 * k, cx - sw / 2.0, cy + 40.0 * k, sub_col);

    let done_text = format!("今日完成 {} 个番茄", ui.pomo.done);
    let dw = c.measure(&done_text, 14.0 * k);
    c.text(&done_text, 14.0 * k, cx - dw / 2.0, cy + r + 28.0 * k, theme::muted());

    // 按钮
    let labels = [
        (if ui.pomo.running { "暂停" } else { "开始" }, Action::PomodoroToggle),
        ("重置", Action::PomodoroReset),
        ("跳过", Action::PomodoroSkip),
    ];
    let gap = 14.0 * k;
    let total_w: f32 = labels
        .iter()
        .map(|(l, _)| c.measure(l, 14.0 * k) + 32.0 * k)
        .sum::<f32>()
        + gap * (labels.len() as f32 - 1.0);
    let mut bx = cx - total_w / 2.0;
    let by = cy + r + 44.0 * k;
    for (label, action) in labels {
        let bw = c.measure(label, 14.0 * k) + 32.0 * k;
        action_button(c, ui, bx, by, bw, 30.0 * k, label, action, k);
        bx += bw + gap;
    }

    // 时长参数 + 设定
    let right_x = w - 28.0 * k;
    let info = format!(
        "专注 {} 分钟 · 休息 {} 分钟 · 长休息 {} 分钟（每 4 个）",
        ui.pomo.work / 60,
        ui.pomo.brk / 60,
        ui.pomo.long / 60
    );
    let iy = 520.0 * k;
    let sx = button_at(c, ui, right_x, iy, "设定…", Action::EditPomo, k);
    let shown = fit_left(c, &info, 13.0 * k, (sx - 12.0 * k - 28.0 * k).max(60.0));
    c.text(&shown, 13.0 * k, 28.0 * k, iy + 5.0 * k, theme::muted());

    // 到点提醒开关
    let pill = |on: bool| if on { "已开启" } else { "已关闭" };
    let mut px = 28.0 * k;
    let py = 566.0 * k;
    let w_label = format!("专注结束提醒 · {}", pill(cfg.pomo_notify_work));
    let bw = c.measure(&w_label, 14.0 * k) + 32.0 * k;
    action_button_impl(c, ui, px, py, bw, 30.0 * k, &w_label, Action::ToggleNotifyWork, k, cfg.pomo_notify_work);
    px += bw + 14.0 * k;
    let b_label = format!("休息结束提醒 · {}", pill(cfg.pomo_notify_break));
    let bw = c.measure(&b_label, 14.0 * k) + 32.0 * k;
    action_button_impl(c, ui, px, py, bw, 30.0 * k, &b_label, Action::ToggleNotifyBreak, k, cfg.pomo_notify_break);
}

/// 右侧对齐的小按钮（高 26），返回它的左边界 x。
fn button_at_state(
    c: &mut Canvas,
    ui: &mut PageUi,
    right_x: f32,
    cy: f32,
    label: &str,
    action: Action,
    k: f32,
    active: bool,
) -> f32 {
    let bw = c.measure(label, 14.0 * k) + 24.0 * k;
    let bh = 26.0 * k;
    let x = right_x - bw;
    action_button_impl(c, ui, x, cy - bh / 2.0, bw, bh, label, action, k, active);
    x
}

fn button_at(
    c: &mut Canvas,
    ui: &mut PageUi,
    right_x: f32,
    cy: f32,
    label: &str,
    action: Action,
    k: f32,
) -> f32 {
    button_at_state(c, ui, right_x, cy, label, action, k, false)
}

/// 设置页一行：左侧标签 + 中间只读值 + 右侧按钮组（buttons 第一个在最右）。
#[allow(clippy::too_many_arguments)]
fn setting_row(
    c: &mut Canvas,
    ui: &mut PageUi,
    y: f32,
    label: &str,
    value: &str,
    value_col: Rgb,
    buttons: &[(&str, Action)],
    k: f32,
) {
    let mut limit = c.w as f32 - 28.0 * k;
    for (text, act) in buttons {
        // 状态按钮「已开启」用品牌柔底 + 品牌描边，其余为普通描边按钮
        let active = *text == "已开启";
        limit = button_at_state(c, ui, limit, y, text, *act, k, active) - 8.0 * k;
    }
    c.text(label, 14.0 * k, 28.0 * k, y + 5.0 * k, theme::muted());
    let vx = 164.0 * k;
    let avail = (limit - vx).max(30.0);
    let shown = fit_right(c, value, 13.0 * k, avail);
    c.text(&shown, 13.0 * k, vx, y + 5.0 * k, value_col);
}

fn settings(c: &mut Canvas, snap: &Snapshot, cfg: &Config, ui: &mut PageUi, k: f32) {
    let w = c.w as f32;
    let right_x = w - 28.0 * k;
    section(c, "设置", 28.0 * k, 124.0 * k, k);
    c.hline((28.0 * k) as i32, (150.0 * k) as i32, (w - 56.0 * k) as i32, theme::border());
    let mut y = 172.0 * k;
    let step = 36.0 * k;

    // 数据位置（路径过长时保留尾部）
    let mut limit = right_x;
    let bx = button_at(c, ui, limit, y, "打开目录", Action::OpenDataDir, k);
    limit = bx - 8.0 * k;
    let bx2 = button_at(c, ui, limit, y, "更改…", Action::ChangeLocation, k);
    limit = bx2 - 8.0 * k;
    if cfg.location.is_some() {
        limit = button_at(c, ui, limit, y, "恢复默认", Action::ResetLocation, k);
    }
    c.text("数据位置", 14.0 * k, 28.0 * k, y + 5.0 * k, theme::muted());
    let dir = std::path::Path::new(&snap.db_path)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| snap.db_path.clone());
    let avail = (limit - 12.0 * k - 164.0 * k).max(40.0);
    let shown = fit_left(c, &dir, 13.0 * k, avail);
    c.text(&shown, 13.0 * k, 164.0 * k, y + 5.0 * k, theme::text_color());
    // 当前数据目录内容统计（对齐 v3「Time Tracker 数据 N 个文件 · 合计 X MB」；3 秒缓存，避免每帧 IO）
    let st = dirstats::cached(std::path::Path::new(&dir), std::time::Duration::from_secs(3));
    let st_txt = if st.ok {
        format!("Time Tracker 数据 {} 个文件 · 合计 {}", st.files, dirstats::format_bytes(st.bytes))
    } else {
        "目录不存在或不可读".to_owned()
    };
    let st_shown = fit_right(c, &st_txt, 12.0 * k, avail);
    c.text(&st_shown, 12.0 * k, 164.0 * k, y + 23.0 * k, theme::muted());
    // 数据行带副信息，多留 12px 呼吸空间；其余设置行维持 36px 节奏
    y += step + 12.0 * k;

    // 今日预算：与 v3 同样把「有预算且开启」视为生效；未设预算时不能显示成已开启
    let goal_on = cfg.daily_goal > 0 && cfg.goal_enabled;
    let goal_value = if cfg.daily_goal == 0 {
        "未设定".to_owned()
    } else {
        fmt_minutes(cfg.daily_goal)
    };
    let goal_col = if cfg.daily_goal == 0 {
        theme::faint()
    } else if goal_on {
        theme::text_color()
    } else {
        theme::muted()
    };
    setting_row(
        c,
        ui,
        y,
        "今日预算",
        &goal_value,
        goal_col,
        &[
            (
                if goal_on { "已开启" } else { "已关闭" },
                Action::ToggleGoal,
            ),
            ("设定…", Action::EditGoal),
        ],
        k,
    );
    y += step;

    setting_row(
        c,
        ui,
        y,
        "预算提醒",
        "超出今日预算时提醒一次",
        theme::muted(),
        &[(
            if cfg.goal_remind { "已开启" } else { "已关闭" },
            Action::ToggleRemind,
        )],
        k,
    );
    y += step;

    let auto = startup::is_enabled();
    setting_row(
        c,
        ui,
        y,
        "开机自启",
        if auto {
            "登录 Windows 后自动启动"
        } else {
            "未开启"
        },
        if auto { theme::text_color() } else { theme::faint() },
        &[(
            if auto { "已开启" } else { "已关闭" },
            Action::ToggleStartup,
        )],
        k,
    );
    y += step;

    let brand_val = if let Some([r, g, b]) = cfg.brand {
        format!("自定义 #{:02X}{:02X}{:02X}", r, g, b)
    } else if cfg.theme.eq_ignore_ascii_case("light") {
        "跟随模式（亮色黑）".to_owned()
    } else {
        "跟随模式（深色白）".to_owned()
    };
    if cfg.brand.is_some() {
        setting_row(
            c, ui, y, "主题色", &brand_val, theme::text_color(),
            &[("更改…", Action::SetBrand), ("恢复默认", Action::ResetBrand)], k,
        );
    } else {
        setting_row(
            c, ui, y, "主题色", &brand_val, theme::text_color(),
            &[("更改…", Action::SetBrand)], k,
        );
    }
    y += step;

    setting_row(
        c,
        ui,
        y,
        "空闲阈值",
        &format!("{} 秒", cfg.idle_threshold),
        theme::text_color(),
        &[("设定…", Action::EditIdle)],
        k,
    );
    y += step;

    setting_row(
        c,
        ui,
        y,
        "保存间隔",
        &format!("{} 秒", cfg.save_interval),
        theme::text_color(),
        &[("设定…", Action::EditSave)],
        k,
    );
    y += step;

    let ret = if cfg.retention_days == 0 {
        "永久保留".to_owned()
    } else {
        format!("保留最近 {} 天", cfg.retention_days)
    };
    setting_row(
        c,
        ui,
        y,
        "数据保留",
        &ret,
        theme::text_color(),
        &[("设定…", Action::EditRetention)],
        k,
    );
    y += step;

    let pomo = format!(
        "专注 {} 分 · 休息 {} 分 · 长休 {} 分",
        cfg.pomo_work, cfg.pomo_break, cfg.pomo_long
    );
    setting_row(
        c,
        ui,
        y,
        "番茄钟时长",
        &pomo,
        theme::text_color(),
        &[("设定…", Action::EditPomo)],
        k,
    );

    y += step + 4.0 * k;

    if let Some(prev) = cfg.previous_data_dir.as_ref() {
        let (files, bytes) = crate::legacy::stats(std::path::Path::new(prev));
        c.text("旧数据（已停用，不再读取）", 14.0 * k, 28.0 * k, y + 14.0 * k, theme::muted());
        let shown = fit_left(c, prev, 12.0 * k, w - 300.0 * k);
        c.text(&shown, 12.0 * k, 28.0 * k, y + 32.0 * k, theme::faint());
        c.text(&format!("{} 个文件 · 合计 {:.1} MB", files, bytes as f64 / 1024.0 / 1024.0), 12.0 * k, 28.0 * k, y + 48.0 * k, theme::faint());
        let clean_x = button_at(c, ui, right_x, y + 26.0 * k, "清理旧数据", Action::CleanPrevious, k);
        button_at(c, ui, clean_x - 8.0 * k, y + 26.0 * k, "打开旧目录", Action::OpenPrevious, k);
    }

    // 底部：最近一次操作的结果（常驻）或提示
    let bottom = c.h as f32 - 22.0 * k;
    if ui.status.is_empty() {
        c.text(
            "改动立即生效并保存到 time-tracker-settings.json",
            12.0 * k,
            28.0 * k,
            bottom,
            theme::faint(),
        );
    } else {
        let shown = fit_right(c, &ui.status, 13.0 * k, w - 56.0 * k);
        c.text(&shown, 13.0 * k, 28.0 * k, bottom, theme::muted());
    }
}

/// 数值编辑弹层：暗化背景 + 居中面板 + 输入框 + 确定/取消。
fn editor_overlay(c: &mut Canvas, ui: &mut PageUi, ed: &Editor, k: f32) {
    let w = c.w as f32;
    let h = c.h as f32;
    c.fill_rect_alpha(0, 0, w as i32, h as i32, (0, 0, 0), 0.55);
    let pw = 480.0 * k;
    let ph = 176.0 * k;
    let px = ((w - pw) / 2.0).round();
    let py = ((h - ph) / 2.0 - 30.0 * k).round();
    // 1px 边框 + 面板底色
    c.round_rect(px, py, pw, ph, 8.0 * k, theme::track_hi());
    c.round_rect(
        px + 1.0 * k,
        py + 1.0 * k,
        pw - 2.0 * k,
        ph - 2.0 * k,
        7.0 * k,
        theme::panel(),
    );
    let (title, hint) = editor_texts(ed.kind);
    c.text(title, 16.0 * k, px + 22.0 * k, py + 34.0 * k, theme::text_color());
    c.text(hint, 12.0 * k, px + 22.0 * k, py + 58.0 * k, theme::muted());
    let (ix, iy, iw, ih) = editor_input_rect(c.w as f32, c.h as f32, k);
    // 输入框：亮边（聚焦）+ 深底
    c.round_rect(ix, iy, iw, ih, 4.0 * k, theme::brand());
    c.round_rect(
        ix + 1.0 * k,
        iy + 1.0 * k,
        iw - 2.0 * k,
        ih - 2.0 * k,
        3.0 * k,
        theme::bg(),
    );
    // 已提交文本 + IME 预编辑（拼音/暂定字）都画在输入框内、光标紧跟其后；
    // 之前只渲染 ed.buf，系统候选窗又没定位到输入框，导致输入法看起来在屏幕右下角。
    let raw = format!("{}{}_", ed.buf, ui.ime_preedit);
    let shown = if c.measure(&raw, 15.0 * k) <= iw - 20.0 * k {
        raw
    } else {
        let chars: Vec<char> = ed.buf.chars().chain(ui.ime_preedit.chars()).collect();
        let mut start = chars.len().saturating_sub(1);
        loop {
            let cand = format!("…{}_", &chars[start..].iter().collect::<String>());
            if c.measure(&cand, 15.0 * k) <= iw - 20.0 * k || start == 0 {
                break cand;
            }
            start -= 1;
        }
    };
    let tx = ix + 10.0 * k;
    let ty = iy + 22.0 * k;
    c.text(&shown, 15.0 * k, tx, ty, theme::text_color());
    if !ui.ime_preedit.is_empty() {
        let full_w = c.measure(&shown, 15.0 * k);
        let under_w = c.measure("_", 15.0 * k);
        let pre_w = c.measure(&ui.ime_preedit, 15.0 * k);
        let end = (tx + full_w - under_w).min(ix + iw - 10.0 * k);
        let start = (end - pre_w).max(ix + 10.0 * k);
        if end > start {
            c.hline(start.round() as i32, (ty + 3.0 * k).round() as i32, (end - start).round() as i32, theme::brand());
        }
    }
    // 输入框是弹层打开时的键盘焦点：2px 品牌色描边 + 2px 外距（focus-visible）
    c.focus_ring(ix, iy, iw, ih, 4.0 * k, theme::brand(), 1.0, k);
    let bw = 72.0 * k;
    let bh = 28.0 * k;
    let by = py + ph - 14.0 * k - bh;
    let cancel_x = px + pw - 22.0 * k - bw;
    let ok_x = cancel_x - 10.0 * k - bw;
    action_button(c, ui, cancel_x, by, bw, bh, "取消", Action::EditorCancel, k);
    action_button(c, ui, ok_x, by, bw, bh, "确定", Action::EditorOk, k);
}

/// 编辑弹层输入框的几何（与 editor_overlay 共用）：左上角与本 App 的 IME 光标矩形同源，
/// 避免候选窗位置与可见输入框各算一套而漂移。返回物理像素坐标/尺寸。
pub(crate) fn editor_input_rect(w: f32, h: f32, k: f32) -> (f32, f32, f32, f32) {
    let pw = 480.0 * k;
    let ph = 176.0 * k;
    let px = ((w - pw) / 2.0).round();
    let py = ((h - ph) / 2.0 - 30.0 * k).round();
    (px + 22.0 * k, py + 74.0 * k, pw - 44.0 * k, 34.0 * k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn editor_input_rect_matches_ime_anchor_at_100_and_150_percent() {
        for (w, h, k) in [(900.0f32, 680.0f32, 1.0f32), (1350.0, 1020.0, 1.5)] {
            let (x, y, iw, ih) = editor_input_rect(w, h, k);
            let pw = 480.0 * k;
            let ph = 176.0 * k;
            let px = ((w - pw) / 2.0).round();
            let py = ((h - ph) / 2.0 - 30.0 * k).round();
            assert_eq!((x, y, iw, ih), (px + 22.0 * k, py + 74.0 * k, pw - 44.0 * k, 34.0 * k));
            // 输入框必须位于弹层面板内部，IME 候选窗锚点才落在可见输入处
            assert!(x >= px && y >= py && x + iw <= px + pw && y + ih <= py + ph);
        }
        assert_eq!(editor_input_rect(900.0, 680.0, 1.0), (232.0, 296.0, 436.0, 34.0));
    }

    #[test]
    fn parse_duration_variants() {
        assert_eq!(parse_duration("4h"), 4 * 3600);
        assert_eq!(parse_duration("3h30m"), 3 * 3600 + 30 * 60);
        assert_eq!(parse_duration("240"), 240 * 60);
        assert_eq!(parse_duration("14400s"), 14400);
        assert_eq!(parse_duration("1H2M3S"), 3723);
        assert_eq!(parse_duration(""), 0);
        assert_eq!(parse_duration("abc"), 0);
        assert_eq!(parse_duration("4x"), 0);
    }

    #[test]
    fn fmt_hm_formats() {
        // 列表紧凑格式（v3 fmt_hm）
        assert_eq!(fmt_hm(0), "0m");
        assert_eq!(fmt_hm(59), "<1m");
        assert_eq!(fmt_hm(60), "1m");
        assert_eq!(fmt_hm(3600), "1h 00m");
        assert_eq!(fmt_hm(10740), "2h 59m");
        assert_eq!(fmt_hm(14400), "4h 00m");
        // 预算分钟格式（v3 fmt_minutes）
        assert_eq!(fmt_minutes(0), "0 分钟");
        assert_eq!(fmt_minutes(30), "不到 1 分钟");
        assert_eq!(fmt_minutes(60), "1m");
        assert_eq!(fmt_minutes(3600), "1h");
        assert_eq!(fmt_minutes(3 * 3600 + 18 * 60), "3h 18m");
        // 精确格式（v3 fmt_duration）
        assert_eq!(fmt_duration(0), "0s");
        assert_eq!(fmt_duration(3), "3s");
        assert_eq!(fmt_duration(39 * 60 + 15), "39m 15s");
        assert_eq!(fmt_duration(2 * 3600 + 59 * 60 + 59), "2h 59m");
    }

    #[test]
    fn pie_percent_never_misreports_nonzero_as_zero() {
        assert_eq!(pct_short(0, 630), "0%");
        assert_eq!(pct_short(3, 630), "<1%");
        assert_eq!(pct_short(489, 630), "78%");
        assert_eq!(pct_short(1, 0), "0%");
    }

    #[test]
    fn chart_axis_steps_stay_minute_aligned_without_huge_headroom() {
        // 8m28s 的峰值 → 步长 3m、顶刻度 12m，不再跳到 20m 让曲线挤在下半张图
        assert_eq!(nice_step(508.0), 180.0);
        assert_eq!(axis_label(180), "3m");
        assert_eq!(nice_step(240.0), 60.0);
        assert_eq!(axis_label(240), "4m");
        assert_eq!(nice_step(1.0), 1.0);
        assert_eq!(axis_label(3600), "1h");
        // 所有整分钟档位都必须显示成整分，不落到 “NNNs” 兜底
        for s in [60.0, 120.0, 180.0, 240.0, 300.0, 360.0, 420.0, 480.0, 540.0, 600.0, 720.0, 900.0, 1200.0, 1500.0, 1800.0, 2700.0, 3600.0] {
            let lab = axis_label((s * 4.0) as u64);
            assert!(lab.ends_with('m') || lab.ends_with('h'), "step {s} produced {lab}");
        }
    }

    #[test]
    fn trend_curve_never_backtracks_at_final_sample() {
        // 前三天为0、最后一天陡升：最后一段必须从起点连续到终点，不能再出现“终点→段首”的平行回折线
        let pts = [(68.0f32, 600.0f32), (130.0, 600.0), (192.0, 600.0), (254.0, 150.0)];
        let sub = 12usize;
        let total = (pts.len() - 1) * sub;
        let mut xs = Vec::new();
        for s in 0..=total {
            let p = trend_curve_sample(&pts, sub, s, 68.0, 856.0, 150.0, 600.0);
            if let Some(prev) = xs.last() {
                assert!(p.0 + 1e-4 >= *prev, "curve backtracked at sample {s}: {:?} -> {:?}", xs.last(), p);
            }
            xs.push(p.0);
        }
        let end = trend_curve_sample(&pts, sub, total, 68.0, 856.0, 150.0, 600.0);
        assert!((end.0 - 254.0).abs() < 0.01 && (end.1 - 150.0).abs() < 0.5, "end {end:?}");
        let prev = trend_curve_sample(&pts, sub, total - 1, 68.0, 856.0, 150.0, 600.0);
        assert!(end.0 > prev.0 && end.1 <= prev.1, "final step should continue forward/up: {prev:?} -> {end:?}");
        // 单点序列也只返回该点
        assert_eq!(trend_curve_sample(&[(100.0, 200.0)], sub, 0, 0.0, 900.0, 0.0, 680.0), (100.0, 200.0));
    }

    #[test]
    fn curve_samples_are_clamped_inside_plot() {
        // 全 0 之后陡升时，Catmull-Rom 的中间采样会下冲到基线以下/上界以上；绘制时应夹紧
        let pts = [(68.0f32, 600.0f32), (130.0, 600.0), (192.0, 600.0), (254.0, 150.0)];
        for seg in 0..pts.len() - 1 {
            let (p0, p1, p2, p3) = (
                pts[seg.saturating_sub(1)],
                pts[seg],
                pts[seg + 1],
                pts[(seg + 2).min(pts.len() - 1)],
            );
            for j in 0..=12 {
                let (x, y) = catmull(p0, p1, p2, p3, j as f32 / 12.0);
                let (cx, cy) = (x.clamp(68.0, 856.0), y.clamp(150.0, 600.0));
                assert!((68.0..=856.0).contains(&cx));
                assert!((150.0..=600.0).contains(&cy));
            }
        }
    }

    #[test]
    fn pomodoro_cycle_and_long_break() {
        let mut p = Pomo::default();
        assert_eq!(p.phase, 0);
        p.running = true;
        p.started = Some(Instant::now() - Duration::from_secs(p.work + 1));
        let (kind, hint) = p.tick().expect("work completes");
        assert_eq!(kind, 0);
        assert!(hint.contains("第 1 个"));
        assert_eq!(p.done, 1);
        assert_eq!(p.phase, 1);
        assert!(!p.running);
        // 休息完成回到专注
        p.running = true;
        p.started = Some(Instant::now() - Duration::from_secs(p.brk + 1));
        let (kind, _) = p.tick().expect("break completes");
        assert_eq!(kind, 1);
        assert_eq!(p.phase, 0);
        // 第 4 个番茄后进入长休息
        p.done = 3;
        p.running = true;
        p.started = Some(Instant::now() - Duration::from_secs(p.work + 1));
        let _ = p.tick().expect("4th work completes");
        assert_eq!(p.done, 4);
        assert_eq!(p.phase, 2);
        assert_eq!(p.total(), p.long);
        p.skip();
        assert_eq!(p.phase, 0);
        p.reset();
        assert_eq!(p.phase, 0);
        assert!(!p.running);
    }

    #[test]
    fn pomodoro_smooth_elapsed_preserves_fraction_for_live_breathing() {
        let t = Instant::now();
        let mut p = Pomo::default();
        p.running = true;
        p.started = Some(t);
        let e = p.elapsed_f32(t + Duration::from_millis(1500));
        assert!((e - 1.5).abs() < 0.01, "elapsed_f32 {e}");
        p.accumulated = 3;
        let e2 = p.elapsed_f32(t + Duration::from_millis(1750));
        assert!((e2 - 4.75).abs() < 0.01, "elapsed_f32 paused accumulation {e2}");
        // 整数秒/remaining 口径保持原样
        assert_eq!(p.elapsed(), 3);
        p.running = false;
        p.started = None;
        assert!((p.elapsed_f32(t) - 3.0).abs() < 1e-4);
    }

    #[test]
    fn pomodoro_arc_falls_back_with_tween_and_drives_frames() {
        let mut ui = PageUi::default();
        let t = Instant::now();
        ui.now = t;
        ui.anim_on = true;
        ui.pomo.accumulated = ui.pomo.work / 2;
        let old = ui.pomo_progress();
        assert!((old - 0.5).abs() < 0.02, "old {old}");
        ui.pomo.reset();
        ui.pomo_arc_to(old, 0.0, t);
        assert!(ui.animating(t + Duration::from_millis(80)), "arc fallback should drive frames");
        let mid = ui.pomo_arc.value(t + Duration::from_millis(80));
        assert!(mid > 0.0 && mid < old, "mid {mid}");
        assert!(ui.pomo_arc.value(t + Duration::from_millis(201)) < 0.001);
        assert!(!ui.animating(t + Duration::from_millis(230)));
        // 关闭动效时直接落到终值，不排额外帧
        ui.anim_on = false;
        ui.pomo_arc_to(old, 0.0, t);
        assert_eq!(ui.pomo_arc.value(t), 0.0);
        assert!(!ui.pomo_arc.running(t));
    }

    #[test]
    fn ripple_lifetime_and_alpha() {
        let now = Instant::now();
        let r = Ripple {
            x: 10.0,
            y: 10.0,
            start: now,
            rect: (0.0, 0.0, 100.0, 32.0),
            clip_r: 4.0,
            radius: 60.0,
        };
        assert!(r.still(now + Duration::from_millis(439)));
        assert!(!r.still(now + Duration::from_millis(440)));
        let (rad0, a0) = r.state(now).unwrap();
        assert_eq!(rad0, 0.0);
        assert!((a0 - 0.30).abs() < 1e-4);
        let (rad1, a1) = r.state(now + Duration::from_millis(200)).unwrap();
        assert!(rad1 > 0.0 && a1 < a0 && a1 > 0.0);
        assert!(r.state(now + Duration::from_millis(440)).is_none());
    }

    #[test]
    fn click_sparks_burst_outward_and_expire() {
        let mut ui = PageUi::default();
        let now = Instant::now();
        ui.anim_on = true;
        ui.burst_sparks(450.0, 300.0, 1.0);
        assert_eq!(ui.sparks.len(), 9);
        assert!(ui.animating(now + Duration::from_millis(10)));
        for s in &ui.sparks {
            let (_, _, r0, a0) = s.state(now).unwrap();
            assert!(r0 > 1.0 && a0 > 0.95);
            let (dx, dy, r1, a1) = s.state(now + Duration::from_millis(200)).unwrap();
            assert!(dx.hypot(dy) > s.dist * 0.6, "spark should travel outward");
            assert!(r1 < r0 && a1 < a0);
            assert!(s.state(now + Duration::from_millis(381)).is_none());
        }
        assert!(!ui.animating(now + Duration::from_millis(381)));
        // 连续快速点击上限 27 颗；减弱动效/关闭时不再生成，snap 会清空。
        for _ in 0..5 {
            ui.burst_sparks(100.0, 100.0, 1.0);
        }
        assert!(ui.sparks.len() <= 27);
        ui.snap_motion();
        assert!(ui.sparks.is_empty());
        ui.anim_on = false;
        ui.burst_sparks(10.0, 10.0, 1.0);
        assert!(ui.sparks.is_empty());
    }

    #[test]
    fn row_hover_alpha_only_for_hot_row_and_drives_frames() {
        let mut ui = PageUi::default();
        let rect = (22.0, 100.0, 400.0, 32.0);
        ui.now = Instant::now();
        ui.row_hot = Some(rect);
        let t = ui.now;
        ui.row_hover.set(1.0, t, 120.0, Ease::StandardDecel);
        assert_eq!(row_hover_alpha(&ui, (0.0, 0.0, 1.0, 1.0)), 0.0);
        ui.now = t + Duration::from_millis(60);
        let a = row_hover_alpha(&ui, rect);
        assert!(a > 0.2 && a < 1.0, "mid alpha {a}");
        assert!(ui.animating(ui.now), "row hover tween should drive frames");
        ui.now = t + Duration::from_millis(121);
        assert!((row_hover_alpha(&ui, rect) - 1.0).abs() < 1e-3);
        assert!(!ui.row_hover.running(ui.now));
        ui.row_hot = None;
        assert_eq!(row_hover_alpha(&ui, rect), 0.0);
    }

    #[test]
    fn row_cold_fades_out_while_new_hot_row_fades_in() {
        let mut ui = PageUi::default();
        let t = Instant::now();
        ui.now = t;
        ui.anim_on = true;
        let a = (0.0, 0.0, 400.0, 32.0);
        let b = (0.0, 40.0, 400.0, 32.0);
        ui.row_hot = Some(b);
        ui.row_cold = Some(a);
        ui.row_hover.set(1.0, t, 120.0, Ease::StandardDecel);
        ui.row_out.snap(1.0);
        ui.row_out.set(0.0, t, 160.0, Ease::Standard);
        ui.now = t + Duration::from_millis(80);
        let aa = row_hover_alpha(&ui, a);
        let ba = row_hover_alpha(&ui, b);
        assert!(aa > 0.0 && aa < 1.0, "old row should still be fading, got {aa}");
        assert!(ba > 0.2 && ba < 1.0, "new row should be fading in, got {ba}");
        assert!(ui.animating(ui.now), "both cross-fades should drive frames");
        ui.now = t + Duration::from_millis(161);
        assert_eq!(row_hover_alpha(&ui, a), 0.0);
        assert!((row_hover_alpha(&ui, b) - 1.0).abs() < 1e-3);
        assert!(!ui.animating(ui.now));
    }

    #[test]
    fn row_hover_reenter_continues_from_fading_alpha() {
        let mut ui = PageUi::default();
        let t = Instant::now();
        ui.now = t;
        ui.anim_on = true;
        let a = (0.0, 0.0, 400.0, 32.0);
        let b = (0.0, 40.0, 400.0, 32.0);
        ui.row_hot = Some(a);
        ui.row_hover.snap(1.0);
        // A → B：A 进 cold 淡出，B 从 0 淡入
        row_hover_transition(&mut ui, Some(b), t, true);
        assert_eq!(ui.row_cold, Some(a));
        assert_eq!(ui.row_hot, Some(b));
        ui.now = t + Duration::from_millis(80);
        let a_mid = row_hover_alpha(&ui, a);
        assert!(a_mid > 0.05 && a_mid < 0.7, "a_mid {a_mid}");
        let b_before = row_hover_alpha(&ui, b);
        assert!(b_before > 0.2 && b_before < 1.0, "b_before {b_before}");
        // 160ms 内回指 A（A→B→A）：必须从 A 当前的淡出 alpha 接续，而不是从 0 重闪
        let now = ui.now;
        row_hover_transition(&mut ui, Some(a), now, true);
        assert_eq!(ui.row_hot, Some(a));
        assert_eq!(ui.row_cold, None);
        assert!(!ui.row_out.running(ui.now), "consumed cold fade should not keep scheduling frames");
        let a_after = row_hover_alpha(&ui, a);
        assert!((a_after - a_mid).abs() < 0.05, "A should continue from {a_mid}, got {a_after}");
        assert_eq!(row_hover_alpha(&ui, b), 0.0, "B stops drawing immediately (single cold slot)");
        assert!(a_after > 0.05, "reenter must not reset to zero");
        assert!(ui.animating(ui.now));
        ui.now = t + Duration::from_millis(202);
        assert!((row_hover_alpha(&ui, a) - 1.0).abs() < 1e-3);
        assert!(!ui.animating(ui.now));
    }

    #[test]
    fn row_reset_keeps_layout_but_switch_clears_it() {
        let mut ui = PageUi::default();
        ui.hover_rows.push((1.0, 2.0, 3.0, 4.0));
        ui.row_hot = Some((1.0, 2.0, 3.0, 4.0));
        ui.reset_row_hover();
        assert!(ui.row_hot.is_none());
        // 滚轮后下一帧 tick 仍需用上一帧几何重建悬停，不能把 hover_rows 清空
        assert_eq!(ui.hover_rows.len(), 1);
        ui.hover_rows.clear();
        assert!(ui.hover_rows.is_empty());
    }

    #[test]
    fn toast_fadeout_and_pomodoro_flash_drive_frames() {
        let mut ui = PageUi::default();
        let t = Instant::now();
        ui.now = t;
        ui.anim_on = true;
        ui.set_status("已保存");
        assert!(!ui.animating(ui.status_at + Duration::from_millis(5900)), "hidden toast must not drive frames");
        ui.toast_live = true;
        let exit_window = ui.status_at + Duration::from_millis(5900);
        assert!(ui.animating(exit_window), "toast exit window must schedule frames");
        let steady = ui.status_at + Duration::from_millis(3000);
        assert!(!ui.animating(steady), "steady toast should not run 60fps");
        assert!(!ui.animating(ui.status_at + Duration::from_millis(6001)));
        ui.pomo_flash = Some(t);
        assert!(ui.animating(t + Duration::from_millis(250)));
        assert!(!ui.animating(t + Duration::from_millis(401)));
        // 关闭动效：完成反馈不应再驱动 60fps 帧
        ui.anim_on = false;
        ui.pomo_flash = Some(t);
        assert!(!ui.animating(t + Duration::from_millis(250)));
    }

    #[test]
    fn focus_order_keeps_exit_last_and_restricts_open_picker() {
        // 绘制层 push 顺序是 退出(101)、主题(100)、页签 0..8；遍历必须仍从页签 0 开始、退出最后
        let ids = [101usize, 100, 0, 1, 2, 3, 4, 5, 6, 7, 8];
        let hits = [
            Zone { x: 0.0, y: 0.0, w: 10.0, h: 10.0, action: Action::ChartBar, arg: 0 },
            Zone { x: 0.0, y: 0.0, w: 10.0, h: 10.0, action: Action::TogglePicker, arg: 0 },
            Zone { x: 0.0, y: 0.0, w: 10.0, h: 10.0, action: Action::PickerPick, arg: 2 },
        ];
        let order = focus_order(&ids, &hits, false);
        assert_eq!(order.first(), Some(&FocusTarget::Tab(0)));
        assert_eq!(order[8], FocusTarget::Tab(8));
        assert_eq!(order[9], FocusTarget::Act(Action::ChartBar, 0));
        assert_eq!(order[order.len() - 2], FocusTarget::Tab(100));
        assert_eq!(order.last(), Some(&FocusTarget::Tab(101)));
        // 下拉打开：只剩面板行和触发按钮，底层 ChartBar 不可达
        let pick = focus_order(&ids, &hits, true);
        assert_eq!(pick, vec![FocusTarget::Act(Action::TogglePicker, 0), FocusTarget::Act(Action::PickerPick, 2)]);
    }

    #[test]
    fn scroll_follows_continuous_target_and_lands_on_new_viewport() {
        let t = Instant::now();
        let mut ui = PageUi::default();
        ui.now = t;
        let max = 14usize;
        let frame = Duration::from_millis(16);
        // 第一格：目标 0→1。起始帧必须仍是旧视口（lower=0，未上移）。
        ui.overview_scroll = 1;
        ui.begin_scroll_anim(0, 1, t, true);
        let (anim, lower, n, q, pos) = ui.scroll_frame(t, 1, 8, max);
        assert!(anim);
        assert_eq!((lower, n), (0, 9));
        assert!(q.abs() < 1e-4 && pos.abs() < 1e-4, "starts at old viewport: q {q} pos {pos}");
        assert!(ui.animating(t + Duration::from_millis(30)), "spring should keep frames scheduled");
        // 按帧推进 80ms（5 帧），第一格仍在途中。
        let mut now = t;
        for _ in 0..5 {
            now += frame;
            ui.step_scroll(now, true);
        }
        let (_, _, _, _, before) = ui.scroll_frame(now, 1, 8, max);
        assert!(before > 0.15 && before < 0.95, "first notch in flight at 80ms: {before}");
        // 第二格紧接在 80ms 到来：目标 1→2，视觉位置必须原样衔接、不许跳到旧目标 1.0。
        ui.overview_scroll = 2;
        ui.begin_scroll_anim(1, 2, now, true);
        let (_, _, n_retarget, _, after) = ui.scroll_frame(now, 2, 8, max);
        assert!((after - before).abs() < 1e-4, "retarget must not jump: {before} -> {after}");
        assert_eq!(n_retarget, 9, "mid-row draws one extra row for the moving seam");
        // 之后逐帧推进：位移单调、单帧不超过 0.4 行（旧实现每格会瞬跳约 0.6 行），最终落定在 2.0。
        let mut prev = after;
        let mut max_step = 0.0f32;
        let mut moved_frames = 0usize;
        for _ in 0..70 {
            now += frame;
            ui.step_scroll(now, true);
            let (_, l, n, q, p) = ui.scroll_frame(now, 2, 8, max);
            let d = p - prev;
            assert!(d >= -1e-5, "must keep moving toward target: {prev} -> {p}");
            max_step = max_step.max(d);
            if d > 1e-4 {
                moved_frames += 1;
            }
            assert!((p - (l as f32 + q)).abs() < 1e-4, "thumb uses float position {p} vs {l}+{q}");
            assert!(l + n <= 2 + 8 + (max - 2) + 1, "never draws beyond available rows");
            prev = p;
        }
        assert!(moved_frames >= 10, "motion is spread over multiple frames: {moved_frames}");
        assert!(max_step < 0.4, "no per-frame teleport, max {max_step} rows");
        assert!(!ui.scroll.is_active(), "spring settles");
        let (a, l, n, q, p) = ui.scroll_frame(now, 2, 8, max);
        assert!(!a && l == 2 && n == 8 && q == 0.0, "lands on new viewport");
        assert!((p - 2.0).abs() < 1e-4);
        assert!(!ui.animating(now));
        // 向上滚一格：1? 当前目标 2→1。起步显示旧视口（起点 2、q=0），随后浮点位置下降、q∈(0,1)。
        ui.overview_scroll = 1;
        ui.begin_scroll_anim(2, 1, now, true);
        let (up0, lower0, n0, q0, pos0) = ui.scroll_frame(now, 1, 8, max);
        assert!(up0);
        assert_eq!((lower0, n0), (2, 9));
        assert!(q0.abs() < 1e-4 && (pos0 - 2.0).abs() < 1e-4);
        let up_mid = now + Duration::from_millis(150);
        ui.step_scroll(up_mid, true);
        let (_, lower_m, _, q_m, pos_m) = ui.scroll_frame(up_mid, 1, 8, max);
        assert!(pos_m < 2.0 && pos_m > 1.0 && q_m > 0.0 && q_m < 1.0, "up pos {pos_m} q {q_m}");
        assert_eq!(lower_m, 1);
        // 关闭动效：立即落终态且不再排帧。
        let mut off = PageUi::default();
        off.begin_scroll_anim(0, 1, t, false);
        let (a, l, n, q, p) = off.scroll_frame(t, 1, 8, max);
        assert!(!a && l == 1 && n == 8 && q == 0.0 && (p - 1.0).abs() < 1e-4);
        assert!(!off.animating(t + Duration::from_millis(20)));
    }

    #[test]
    fn scroll_thumb_glow_drives_frames_and_snaps_with_reduced_motion() {
        let t = Instant::now();
        let mut ui = PageUi::default();
        ui.anim_on = true;
        ui.scroll_glow.snap(0.0);
        ui.scroll_glow.set(1.0, t, anim::SCROLL_GLOW_IN_MS, Ease::OutCubic);
        assert!(ui.animating(t + Duration::from_millis(40)), "thumb thickening schedules frames");
        let g = ui.scroll_glow.value(t + Duration::from_millis(45));
        assert!(g > 0.3 && g < 1.0, "glow in flight {g}");
        ui.scroll_glow.set(0.0, t + Duration::from_millis(90), anim::SCROLL_GLOW_OUT_MS, Ease::OutCubic);
        assert!(ui.animating(t + Duration::from_millis(150)), "thumb settling back still schedules frames");
        ui.anim_on = false;
        ui.snap_motion();
        assert!(!ui.animating(t + Duration::from_millis(150)));
        assert_eq!(ui.scroll_glow.value(t + Duration::from_millis(150)), 0.0);
    }

    #[test]
    fn motion_tokens_follow_research_grid() {
        assert_eq!(anim::PAGE_ENTER_MS, 420.0);
        assert_eq!(anim::PAGE_ENTER_SHIFT_PX, 16.0);
        assert_eq!(anim::TAB_INDICATOR_MS, 380.0);
        assert_eq!(anim::SCROLL_GLOW_IN_MS, 90.0);
        assert_eq!(anim::SCROLL_GLOW_OUT_MS, 220.0);
        // 界面切换光幕/过渡：更明显但仍然克制的低频切换时长（ms）
        assert_eq!(anim::THEME_FADE_MS, 420.0);
        assert_eq!(anim::SPARK_MS, 380.0);
        assert_eq!((anim::MODAL_IN_MS, anim::MODAL_OUT_MS), (220.0, 160.0));
        assert_eq!((anim::PICKER_IN_MS, anim::PICKER_OUT_MS), (180.0, 120.0));
        assert_eq!(anim::HISTORY_SWAP_MS, 200.0);
        // 数字轮染色：起跳为品牌色，落定回正文色。
        assert_eq!(counter_motion_color(0.0), theme::brand());
        assert_eq!(counter_motion_color(crate::render::COUNTER_TOTAL_MS), theme::text_color());
    }

    #[test]
    fn odometer_runs_one_second_after_page_layout_finishes() {
        let mut ui = PageUi::default();
        let t = Instant::now();
        ui.now = t;
        ui.anim_on = true;
        ui.enter.snap(0.0);
        ui.enter.set(1.0, t, 420.0, Ease::Decel);
        ui.count.snap(0.0);
        ui.count.set(1.0, t, crate::render::COUNTER_TOTAL_MS, Ease::Linear);
        let mid = t + Duration::from_millis(430);
        assert!((ui.enter.value(mid) - 1.0).abs() < 0.001);
        let raw = ui.count.raw_progress(mid);
        assert!((raw - 0.43).abs() < 0.03, "raw {raw}");
        assert!(ui.animating(mid), "odometer must keep frames scheduled after layout entry ends");
        let end = t + Duration::from_millis((crate::render::COUNTER_TOTAL_MS as u64) + 1);
        assert!((ui.count.raw_progress(end) - 1.0).abs() < 0.001);
        assert!(!ui.animating(end));
    }

    #[test]
    fn snap_motion_freezes_tweens_and_clears_ripples_and_flash() {
        let mut ui = PageUi::default();
        let t = Instant::now();
        ui.now = t;
        ui.anim_on = true;
        ui.enter.snap(0.0);
        ui.enter.set(1.0, t, 420.0, Ease::Decel);
        ui.count.snap(0.0);
        ui.count.set(1.0, t, crate::render::COUNTER_TOTAL_MS, Ease::Linear);
        ui.scroll.retarget(0.0, 1.0, t, true);
        ui.scroll_glow.snap(0.0);
        ui.scroll_glow.set(1.0, t, anim::SCROLL_GLOW_IN_MS, Ease::OutCubic);
        ui.tab_hover[0].snap(0.0);
        ui.tab_hover[0].set(1.0, t, 110.0, Ease::OutCubic);
        ui.pomo_arc.snap(0.5);
        ui.pomo_arc.set(0.0, t, 200.0, Ease::OutCubic);
        ui.pomo_flash = Some(t);
        ui.ripples.push(Ripple {
            x: 1.0,
            y: 1.0,
            start: t,
            rect: (0.0, 0.0, 80.0, 30.0),
            clip_r: 4.0,
            radius: 20.0,
        });
        assert!(ui.animating(t + Duration::from_millis(50)));
        ui.anim_on = false;
        ui.snap_motion();
        assert!((ui.enter.value(t + Duration::from_millis(50)) - 1.0).abs() < 1e-4);
        assert!((ui.count.raw_progress(t + Duration::from_millis(50)) - 1.0).abs() < 1e-4);
        assert!(!ui.scroll.is_active());
        assert!((ui.scroll.pos() - 1.0).abs() < 1e-4);
        assert!(!ui.scroll_glow.running(t + Duration::from_millis(50)));
        assert_eq!(ui.scroll_glow.value(t + Duration::from_millis(50)), 0.0);
        assert!((ui.tab_hover[0].value(t + Duration::from_millis(50)) - 1.0).abs() < 1e-4);
        assert!(ui.pomo_arc.value(t + Duration::from_millis(50)).abs() < 1e-4);
        assert!(ui.ripples.is_empty());
        assert!(ui.pomo_flash.is_none());
        assert!(!ui.animating(t + Duration::from_millis(50)));
    }

    #[test]
    fn live_value_tick_only_starts_for_changed_visible_total() {
        let mut ui = PageUi::default();
        let t = Instant::now();
        ui.anim_on = true;
        ui.enter.snap(1.0);
        ui.count.snap(1.0);
        ui.note_live_counts(100, 500, 0, t);
        assert!(!ui.live_count.running(t));
        ui.note_live_counts(100, 500, 0, t + Duration::from_millis(10));
        assert!(!ui.live_count.running(t + Duration::from_millis(10)));
        ui.note_live_counts(101, 500, 0, t + Duration::from_millis(20));
        assert!(ui.live_count.running(t + Duration::from_millis(30)));
        assert_eq!(ui.live_from_today, 100);
        let done = t + Duration::from_millis(450);
        assert!(!ui.live_count.running(done));
        ui.note_live_counts(205, 505, 1, done);
        assert!(ui.live_count.running(done + Duration::from_millis(10)));
        assert_eq!(ui.live_from_cum, 500);
    }

    #[test]
    fn bar_morph_fraction_never_exceeds_plot_area_when_scale_changes() {
        // 累计 100h 切回今日 1h：旧值远大于新轴，各阶段都必须被钳在 [0,1]，不允许出现越界柱。
        let old_g = 100_000.0;
        let new_g = 2_000.0;
        for q in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let h = morph_bar_fraction(80_000.0, 500.0, old_g, new_g, q);
            assert!((0.0..=1.0).contains(&h), "q={q} h={h}");
        }
        assert!((morph_bar_fraction(80_000.0, 500.0, old_g, new_g, 0.0) - 0.8).abs() < 1e-4);
        assert!((morph_bar_fraction(80_000.0, 500.0, old_g, new_g, 1.0) - 0.25).abs() < 1e-4);
    }

    #[test]
    fn chart_morph_runs_on_data_or_scope_change_not_type_switch() {
        let mut ui = PageUi::default();
        let t = Instant::now();
        ui.anim_on = true;
        ui.enter.snap(1.0);
        let a = vec![("A".to_owned(), 60u64), ("B".to_owned(), 40)];
        let b = vec![("A".to_owned(), 50u64), ("B".to_owned(), 50)];
        ui.chart_note((0, 0), a.clone(), t, true);
        assert!(!ui.chart_morph.running(t));
        ui.chart_note((0, 1), b.clone(), t + Duration::from_millis(10), true);
        assert!(ui.chart_morph.running(t + Duration::from_millis(20)));
        let end = t + Duration::from_millis(700);
        assert!(!ui.chart_morph.running(end));
        ui.chart_note((1, 1), b, end, true);
        assert!(!ui.chart_morph.running(end + Duration::from_millis(20)));
    }

    #[test]
    fn minute_plus_hint_fires_once_when_crossing_a_whole_minute() {
        let mut ui = PageUi::default();
        let t = Instant::now();
        ui.anim_on = true;
        ui.enter.snap(1.0);
        ui.count.snap(1.0);
        ui.note_live_counts(119, 0, 0, t);
        ui.note_live_counts(119, 0, 0, t + Duration::from_millis(10));
        assert!(ui.minute_plus_at.is_none());
        ui.note_live_counts(120, 0, 0, t + Duration::from_millis(20));
        assert!(ui.minute_plus_at.is_some());
        assert_eq!(ui.minute_plus_delta, 1);
        assert!(ui.animating(t + Duration::from_millis(100)));
        assert!(!ui.animating(t + Duration::from_millis(700)));
        ui.note_live_counts(121, 0, 0, t + Duration::from_millis(710));
        let at = ui.minute_plus_at.unwrap();
        ui.snap_motion();
        assert!(ui.minute_plus_at.is_none());
        let _ = at;
    }

    #[test]
    fn history_morph_runs_then_snaps_under_reduced_motion() {
        let mut ui = PageUi::default();
        let t = Instant::now();
        ui.anim_on = true;
        ui.start_history_morph("2026-12-24".to_owned(), 1200, 3, vec![("a".to_owned(), 1200)], t, true);
        assert!(ui.history_morph.running(t + Duration::from_millis(30)));
        assert!(ui.animating(t + Duration::from_millis(30)));
        assert!(!ui.history_morph.running(t + Duration::from_millis(600)));
        ui.start_history_morph("2026-12-23".to_owned(), 900, 2, vec![], t, true);
        ui.snap_motion();
        assert!(!ui.history_morph.running(t + Duration::from_millis(50)));
        assert!((ui.history_morph.value(t + Duration::from_millis(50)) - 1.0).abs() < 1e-4);
    }

}