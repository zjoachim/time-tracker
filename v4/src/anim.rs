//! 动效基础：缓动曲线 + 时间驱动的数值补间。
//!
//! 曲线与时长参考 Material 3 / Fluent 2 公开的 motion token：
//! 交互反馈 70–200ms，页面进入 280ms。全部按时间计算，不按帧数，掉帧不拖长动画。

use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ease {
    Linear,
    /// cubic-bezier(0.2, 0, 0, 1)  M3 standard
    Standard,
    /// cubic-bezier(0.05, 0.7, 0.1, 1)  M3 emphasized decelerate（进入）
    Decel,
    /// cubic-bezier(0.3, 0, 0.8, 0.15)  M3 emphasized accelerate（退出）
    Accel,
    /// cubic-bezier(0.33, 1, 0.68, 1)  ease-out cubic
    OutCubic,
    /// cubic-bezier(0.34, 1.56, 0.64, 1) 轻回弹（按压释放）
    OutBack,
    /// cubic-bezier(0, 0, 0, 1)  M3 standard decelerate（悬停进入等小控件淡入）
    StandardDecel,
    /// cubic-bezier(0.30, 1.25, 0.55, 1)  克制的松手回弹（约 +1–2% 过冲）
    OutBackSoft,
}

impl Ease {
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Ease::Linear => t,
            Ease::Standard => bezier(0.2, 0.0, 0.0, 1.0, t),
            Ease::Decel => bezier(0.05, 0.7, 0.1, 1.0, t),
            Ease::Accel => bezier(0.3, 0.0, 0.8, 0.15, t),
            Ease::OutCubic => bezier(0.33, 1.0, 0.68, 1.0, t),
            Ease::OutBack => bezier(0.34, 1.56, 0.64, 1.0, t),
            Ease::StandardDecel => bezier(0.0, 0.0, 0.0, 1.0, t),
            Ease::OutBackSoft => bezier(0.30, 1.25, 0.55, 1.0, t),
        }
    }
}

/// CSS 同款 cubic-bezier：先由 x 解出参数 t，再取 y。
fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let cx = 3.0 * x1;
    let bx = 3.0 * (x2 - x1) - cx;
    let ax = 1.0 - cx - bx;
    let cy = 3.0 * y1;
    let by = 3.0 * (y2 - y1) - cy;
    let ay = 1.0 - cy - by;
    let sx = |t: f32| ((ax * t + bx) * t + cx) * t;
    let dx = |t: f32| (3.0 * ax * t + 2.0 * bx) * t + cx;
    let sy = |t: f32| ((ay * t + by) * t + cy) * t;
    let mut t = x;
    for _ in 0..8 {
        let e = sx(t) - x;
        if e.abs() < 1e-5 {
            break;
        }
        let d = dx(t);
        if d.abs() < 1e-6 {
            break;
        }
        t = (t - e / d).clamp(0.0, 1.0);
    }
    if (sx(t) - x).abs() > 1e-4 {
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        t = x;
        for _ in 0..24 {
            t = (lo + hi) * 0.5;
            if sx(t) < x {
                lo = t;
            } else {
                hi = t;
            }
        }
    }
    sy(t)
}

/// 列表滚动跟手弹簧：临界阻尼（无过冲）地追随整数行目标。
///
/// 滚轮只改 `target`，视觉位置 `pos` 与速度 `vel` 不重置；每帧按解析解推进，掉帧不改变轨迹形状。
/// ω=18 rad/s：单行约 300ms 走完 95%，约 430ms 落定；连滚时速度连续，不再逐格瞬跳。
pub struct ScrollSpring {
    pos: f32,
    vel: f32,
    target: f32,
    last: Instant,
    active: bool,
}

pub const SCROLL_SPRING_OMEGA: f32 = 18.0;
const SCROLL_SETTLE_ROWS: f32 = 0.004;
const SCROLL_SETTLE_VEL: f32 = 0.1;

/// 滚动条 thumb 的「滚动中」强调：加粗 4→6px（逻辑像素）与回落；减弱动效时保持静态 4px。
pub const SCROLL_GLOW_IN_MS: f32 = 90.0;
pub const SCROLL_GLOW_OUT_MS: f32 = 220.0;
/// 页面进入（切页重播）：M3 medium2 / Fluent Forward-In 300ms；减弱动效时传 0。
pub const PAGE_ENTER_MS: f32 = 420.0;
pub const PAGE_ENTER_SHIFT_PX: f32 = 16.0;
/// 活动页签下划线的滑动：M3 medium1 250ms。
pub const TAB_INDICATOR_MS: f32 = 380.0;

/// 界面切换的整帧交叉淡化（旧帧 → 新帧）：都属低频切换，取 Fluent/M3 Effects 档的克制时长。
pub const THEME_FADE_MS: f32 = 420.0;
pub const MODAL_IN_MS: f32 = 220.0;
pub const MODAL_OUT_MS: f32 = 160.0;
pub const PICKER_IN_MS: f32 = 180.0;
pub const PICKER_OUT_MS: f32 = 120.0;
pub const HISTORY_SWAP_MS: f32 = 200.0;
/// 分布图表同类型数据变形（旧占比→新占比）；实时数字变化位滚动 280ms。
pub const CHART_MORPH_MS: f32 = 620.0;
pub const LIVE_COUNTER_MS: f32 = 420.0;
pub const LIVE_STAGGER_MS: f32 = 35.0;
pub const LIVE_MAX_DELAY_MS: f32 = 105.0;
/// 历史日期切换：日期数字滚动/合计与排行条从旧日到新日的连续变形；整分钟 +1m 浮字。
pub const HISTORY_MORPH_MS: f32 = 560.0;
pub const MINUTE_PLUS_MS: f32 = 600.0;
pub const SPARK_MS: f32 = 380.0;
pub const THEME_WIPE_FEATHER_PX: f32 = 70.0;
pub const THEME_WIPE_GLOW_PX: f32 = 86.0;

impl Default for ScrollSpring {
    fn default() -> Self {
        Self::at(0.0)
    }
}

impl ScrollSpring {
    pub fn at(v: f32) -> Self {
        Self { pos: v, vel: 0.0, target: v, last: Instant::now(), active: false }
    }

    pub fn pos(&self) -> f32 {
        self.pos
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// 改目标：运动中以当前视觉位置与速度为起点继续追；静止时从 `from` 起追。
    pub fn retarget(&mut self, from: f32, target: f32, now: Instant, anim_on: bool) {
        if self.active {
            self.advance(now);
        } else {
            self.pos = from;
            self.vel = 0.0;
            self.last = now;
        }
        self.target = target;
        if !anim_on {
            self.jump_to(target, now);
            return;
        }
        if (self.pos - target).abs() < SCROLL_SETTLE_ROWS && self.vel.abs() < SCROLL_SETTLE_VEL {
            self.pos = target;
            self.vel = 0.0;
            self.active = false;
        } else {
            self.active = true;
        }
    }

    /// 每帧推进；关闭动效时直接定格到目标。
    pub fn step(&mut self, now: Instant, anim_on: bool) {
        if !self.active {
            self.last = now;
            return;
        }
        if !anim_on {
            self.jump_to(self.target, now);
            return;
        }
        self.advance(now);
    }

    pub fn jump_to(&mut self, target: f32, now: Instant) {
        self.pos = target;
        self.vel = 0.0;
        self.target = target;
        self.last = now;
        self.active = false;
    }

    /// 停止追随（切页签/减弱动效/重建页面）：位置与速度定格到当前目标。
    pub fn cancel(&mut self) {
        self.pos = self.target;
        self.vel = 0.0;
        self.active = false;
    }

    fn advance(&mut self, now: Instant) {
        let dt = now.saturating_duration_since(self.last).as_secs_f32();
        if dt <= 0.0 {
            return;
        }
        // 临界阻尼弹簧解析解 x(t) = (x0 + (v0 + ω·x0)·t)·e^(−ω·t)，任意 dt 精确且不会从静止过冲。
        let w = SCROLL_SPRING_OMEGA;
        let x = self.pos - self.target;
        let e = (-w * dt).exp();
        let tmp = (self.vel + w * x) * dt;
        let nx = (x + tmp) * e;
        let nv = (self.vel - w * tmp) * e;
        self.pos = self.target + nx;
        self.vel = nv;
        self.last = now;
        if nx.abs() < SCROLL_SETTLE_ROWS && nv.abs() < SCROLL_SETTLE_VEL {
            self.pos = self.target;
            self.vel = 0.0;
            self.active = false;
        }
    }
}

/// 把一次滚轮输入换算为「整行步数」。高精度滚轮/触控板会上报小数格：累积到整格才输出一步，
/// 余量留在 `acc`；方向翻转时先抵消余量，避免一格拉成多行或一划到底。
pub fn wheel_whole_steps(acc: &mut f32, delta: f32) -> f32 {
    if !delta.is_finite() || delta == 0.0 {
        return 0.0;
    }
    *acc += delta;
    let bias = if *acc >= 0.0 { 1e-4 } else { -1e-4 };
    let whole = (*acc + bias).trunc();
    if whole == 0.0 {
        return 0.0;
    }
    *acc -= whole;
    if acc.abs() < 1e-3 {
        *acc = 0.0;
    }
    whole
}

/// 一个标量补间：从当前值缓到目标值。
#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    start: Instant,
    dur_ms: f32,
    ease: Ease,
}

impl Default for Tween {
    fn default() -> Self {
        Self::at(0.0)
    }
}

impl Tween {
    pub fn at(v: f32) -> Self {
        Self {
            from: v,
            to: v,
            start: Instant::now(),
            dur_ms: 0.0,
            ease: Ease::Linear,
        }
    }

    pub fn value(&self, now: Instant) -> f32 {
        if self.dur_ms <= 0.0 {
            return self.to;
        }
        self.from + (self.to - self.from) * self.ease.apply(self.raw_progress(now))
    }

    /// 线性时间进度 0..1（不套缓动）；用于逐位错落的数字滚轮，各列需要自己算 stagger 后的局部进度。
    pub fn raw_progress(&self, now: Instant) -> f32 {
        if self.dur_ms <= 0.0 {
            return 1.0;
        }
        (now.saturating_duration_since(self.start).as_secs_f32() * 1000.0 / self.dur_ms).clamp(0.0, 1.0)
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    /// 转向新目标；目标不变时不动（避免每帧重置起点）。
    pub fn set(&mut self, to: f32, now: Instant, dur_ms: f32, ease: Ease) {
        if (self.to - to).abs() < 1e-5 {
            return;
        }
        self.from = self.value(now);
        self.to = to;
        self.start = now;
        self.dur_ms = dur_ms.max(0.0);
        self.ease = ease;
    }

    /// 立刻跳到某值（首帧初始化 / 关闭动效）。
    pub fn snap(&mut self, v: f32) {
        self.from = v;
        self.to = v;
        self.dur_ms = 0.0;
        self.ease = Ease::Linear;
        self.start = Instant::now();
    }

    pub fn running(&self, now: Instant) -> bool {
        self.dur_ms > 0.0
            && (self.to - self.from).abs() > 1e-5
            && now.saturating_duration_since(self.start).as_secs_f32() * 1000.0 < self.dur_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn easing_curves_endpoints_and_soft_overshoot() {
        for e in [
            Ease::Linear,
            Ease::Standard,
            Ease::Decel,
            Ease::Accel,
            Ease::OutCubic,
            Ease::OutBack,
            Ease::StandardDecel,
            Ease::OutBackSoft,
        ] {
            assert!(e.apply(0.0).abs() < 1e-3, "{e:?} start");
            assert!((e.apply(1.0) - 1.0).abs() < 1e-3, "{e:?} end");
        }
        let mut hi = 0f32;
        for i in 0..=200 {
            hi = hi.max(Ease::OutBackSoft.apply(i as f32 / 200.0));
        }
        assert!(hi > 1.005 && hi < 1.03, "OutBackSoft overshoot {hi}");
        // 悬停淡入用的 StandardDecel 必须单调不降，不能出现回弹闪烁
        let mut prev = 0.0;
        for i in 0..=100 {
            let v = Ease::StandardDecel.apply(i as f32 / 100.0);
            assert!(v + 1e-4 >= prev);
            prev = v;
        }
    }

    #[test]
    fn tween_reverses_from_current_value() {
        let t0 = Instant::now();
        let mut tw = Tween::at(0.0);
        tw.set(1.0, t0, 100.0, Ease::Linear);
        let mid = tw.value(t0 + Duration::from_millis(50));
        assert!((mid - 0.5).abs() < 0.02, "mid {mid}");
        tw.set(0.0, t0 + Duration::from_millis(50), 100.0, Ease::Linear);
        // 反向从当前值 0.5 出发、用新的 100ms 时长：25ms 后应到 0.375（而不是从 1 重新开始或跳到 0）
        let q = tw.value(t0 + Duration::from_millis(75));
        assert!((q - 0.375).abs() < 0.02, "quarter {q}");
        assert!(tw.target() == 0.0);
        assert!(!tw.running(t0 + Duration::from_millis(151)));
    }

    #[test]
    fn scroll_spring_single_notch_is_monotonic_and_settles() {
        let t0 = Instant::now();
        let mut s = ScrollSpring::at(0.0);
        s.retarget(0.0, 1.0, t0, true);
        assert!(s.is_active());
        let mut prev = 0.0f32;
        let mut now = t0;
        let mut first = true;
        for _ in 0..80 {
            now += Duration::from_micros(16_667);
            s.step(now, true);
            assert!(s.pos() + 1e-5 >= prev, "monotonic: {} -> {}", prev, s.pos());
            if first {
                assert!(s.pos() > 0.0 && s.pos() < 0.2, "first frame {}", s.pos());
                first = false;
            }
            prev = s.pos();
        }
        assert!(!s.is_active(), "settles within 1.3s");
        assert!((s.pos() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn scroll_spring_retarget_is_continuous_and_never_jumps() {
        let t0 = Instant::now();
        let mut s = ScrollSpring::at(0.0);
        s.retarget(0.0, 1.0, t0, true);
        let t1 = t0 + Duration::from_millis(80);
        s.step(t1, true);
        let before = s.pos();
        assert!(before > 0.15 && before < 0.95, "in flight at 80ms: {before}");
        // 第二格紧接在 80ms 到来：目标变 2，但视觉位置不能瞬跳，速度沿用。
        s.retarget(1.0, 2.0, t1, true);
        assert!((s.pos() - before).abs() < 1e-6, "retarget jumped {} -> {}", before, s.pos());
        let mut prev = s.pos();
        let mut now = t1;
        let mut max_step = 0.0f32;
        for _ in 0..90 {
            now += Duration::from_micros(16_667);
            s.step(now, true);
            let d = s.pos() - prev;
            assert!(d >= -1e-5, "must keep moving toward target: {prev} -> {}", s.pos());
            max_step = max_step.max(d);
            prev = s.pos();
        }
        assert!(max_step < 0.4, "no per-frame teleport, max {max_step} rows");
        assert!(!s.is_active());
        assert!((s.pos() - 2.0).abs() < 1e-5);
    }

    #[test]
    fn scroll_spring_reduced_motion_snaps_immediately() {
        let t0 = Instant::now();
        let mut s = ScrollSpring::at(0.0);
        s.retarget(0.0, 3.0, t0, false);
        assert!(!s.is_active());
        assert_eq!(s.pos(), 3.0);
        let mut s = ScrollSpring::at(0.0);
        s.retarget(0.0, 2.0, t0, true);
        s.step(t0 + Duration::from_millis(16), true);
        assert!(s.is_active());
        s.step(t0 + Duration::from_millis(32), false);
        assert!(!s.is_active());
        assert_eq!(s.pos(), 2.0);
    }

    #[test]
    fn wheel_fractional_lines_accumulate_to_whole_rows() {
        let mut acc = 0.0f32;
        assert_eq!(wheel_whole_steps(&mut acc, 0.25), 0.0);
        assert_eq!(wheel_whole_steps(&mut acc, 0.25), 0.0);
        assert_eq!(wheel_whole_steps(&mut acc, 0.25), 0.0);
        assert_eq!(wheel_whole_steps(&mut acc, 0.25), 1.0, "4 x 0.25 line = one row");
        assert!(acc.abs() < 1e-6);
        assert_eq!(wheel_whole_steps(&mut acc, 1.0), 1.0, "classic one-notch wheel");
        assert_eq!(wheel_whole_steps(&mut acc, -1.0), -1.0);
        assert_eq!(wheel_whole_steps(&mut acc, -0.4), 0.0);
        assert_eq!(wheel_whole_steps(&mut acc, 0.4), 0.0, "reversal cancels remainder");
        assert_eq!(wheel_whole_steps(&mut acc, 2.5), 2.0);
        assert_eq!(wheel_whole_steps(&mut acc, 0.5), 1.0, "carry keeps the half line");
        assert_eq!(wheel_whole_steps(&mut acc, f32::NAN), 0.0);
        assert_eq!(wheel_whole_steps(&mut acc, f32::INFINITY), 0.0);
    }
}
