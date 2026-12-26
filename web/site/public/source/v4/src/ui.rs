//! Time Tracker v4 界面：winit 窗口 + GDI DIB 直接绘制。
//!
//! 内存：一块 900×680×4 = 2.45 MB 的 DIB，无第二副本、无 GL、无纹理、无字形缓存。
//! 动效：补间全部按时间算（anim.rs），有动画时才 ~60fps 重绘，静止时回到 2Hz 轮询。

use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, HICON, ICON_BIG, ICON_SMALL, ICON_SMALL2, IDYES, MB_ICONWARNING, MB_YESNO, MessageBoxW,
    SW_SHOWNORMAL, SendMessageW, SetForegroundWindow, WM_SETICON,
};
use windows::core::PCWSTR;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize, Position, Size};
use winit::event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{CursorIcon, Icon, Window, WindowId};

/// 翻页时钟全屏内部离屏绘制比例：0.75 倍像素，输出时等比放大铺满窗口，显著降低临时 DIB/牌面内存。
const FLIP_CANVAS_SCALE: f32 = 0.75;
/// 全屏时钟离屏画布 + 牌面数值缓存的总字节预算（11MiB）；4K 及以上会自动降低内部比例，保证纯缓冲不超预算。
const FLIP_BUFFER_BUDGET_BYTES: u64 = 11 * 1024 * 1024;

use crate::anim::{self, Ease, Tween};
use crate::collector::{Command, Snapshot};
use crate::config::Config;
use crate::db;
use crate::flipclock::{FlipClock, FlipHit};
use crate::pages::{self, Action, EditorKind, FocusTarget, PageUi, Ripple};
use crate::render::Canvas;
use crate::startup;
use crate::tray::{self, TrayEvent};
use crate::theme;

const LOGICAL_W: f64 = 900.0;
const LOGICAL_H: f64 = 680.0;
const FRAME_MS: u64 = 16;
const TABS: [&str; 9] = ["概览", "累计", "图表", "时段", "趋势", "分类", "历史", "番茄钟", "设置"];

#[derive(Clone, Copy)]
struct TabHit {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    tab: usize,
}

impl TabHit {
    fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Clone, Copy)]
enum Pressed {
    Tab(usize),
    Act(Action),
}

fn hwnd_of(w: &Window) -> Option<HWND> {
    match w.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut core::ffi::c_void)),
        _ => None,
    }
}

fn ripple_radius(x: f32, y: f32, rx: f32, ry: f32, rw: f32, rh: f32) -> f32 {
    let dx = (x - rx).abs().max(((rx + rw) - x).abs());
    let dy = (y - ry).abs().max(((ry + rh) - y).abs());
    dx.hypot(dy)
}

/// 无窗口自检也走这里：把一帧完整画到 canvas（不再需要窗口/事件）。
pub fn draw_frame(c: &mut Canvas, snap: &Snapshot, cfg: &Config, tab: usize, k: f32, ui: &mut PageUi) {
    let mut tab_hits = Vec::new();
    draw_all(c, snap, cfg, tab, k, ui, &mut tab_hits);
}

/// 顶栏小按钮：透明描边胶囊（v3 风格）；悬停淡入品牌柔底 + 亮边，按压缩 5%。
#[allow(clippy::too_many_arguments)]
fn top_button(c: &mut Canvas, ui: &PageUi, idx: usize, x: f32, y: f32, w: f32, h: f32, label: &str, k: f32) {
    let now = ui.now;
    let hv = ui.top_hover[idx].value(now).clamp(0.0, 1.0);
    let pr = ui.top_press[idx].value(now).clamp(-0.08, 1.0);
    let t = (hv * 0.75 + pr.max(0.0) * 0.25).clamp(0.0, 1.0);
    let s = 1.0 - 0.05 * pr;
    let (bw, bh) = (w * s, h * s);
    let (bx, by) = (x + (w - bw) / 2.0, y + (h - bh) / 2.0);
    if t > 0.004 {
        c.round_rect(bx, by, bw, bh, 8.0 * k, theme::mix(theme::bg(), theme::state_hover_surface(), t));
    }
    c.round_rect_stroke(
        bx,
        by,
        bw,
        bh,
        8.0 * k,
        1.0 * k,
        theme::mix(theme::border(), theme::state_selected_border(), t),
    );
    let tw = c.measure(label, 13.0 * k);
    let col = theme::mix(theme::muted(), theme::text_color(), t);
    c.text(label, 13.0 * k, bx + (bw - tw) / 2.0, by + bh * 0.66, col);
}

fn draw_all(
    c: &mut Canvas,
    snap: &Snapshot,
    cfg: &Config,
    tab: usize,
    k: f32,
    ui: &mut PageUi,
    tab_hits: &mut Vec<TabHit>,
) {
    tab_hits.clear();
    let now = ui.now;
    let w = c.w as f32;
    c.clear(theme::bg());

    c.text("Time Tracker", 17.0 * k, 28.0 * k, 40.0 * k, theme::text_color());
    // 顶栏右侧按钮：退出、主题切换（亮色/深色）
    let hb_y = 16.0 * k;
    let hb_h = 24.0 * k;
    let mut hx = w - 28.0 * k;
    let quit_label = "退出";
    let qw = c.measure(quit_label, 13.0 * k) + 22.0 * k;
    hx -= qw;
    top_button(c, ui, 1, hx, hb_y, qw, hb_h, quit_label, k);
    tab_hits.push(TabHit { x: hx, y: hb_y, w: qw, h: hb_h, tab: 101 });
    hx -= 8.0 * k;
    let tlabel = if theme::dark_title() { "亮色" } else { "深色" };
    let thw = c.measure(tlabel, 13.0 * k) + 22.0 * k;
    hx -= thw;
    top_button(c, ui, 0, hx, hb_y, thw, hb_h, tlabel, k);
    tab_hits.push(TabHit { x: hx, y: hb_y, w: thw, h: hb_h, tab: 100 });
    hx -= 8.0 * k;
    let flip_label = "翻页时钟";
    let flipw = c.measure(flip_label, 13.0 * k) + 22.0 * k;
    hx -= flipw;
    top_button(c, ui, 2, hx, hb_y, flipw, hb_h, flip_label, k);
    tab_hits.push(TabHit { x: hx, y: hb_y, w: flipw, h: hb_h, tab: 102 });
    // 顶栏信息：今日合计（亮色突出）· 日期 · 当前应用（按可用宽度从右向左排版，过长才截断）
    let cur = if snap.idle { "空闲".to_owned() } else { snap.current.clone() };
    let total_txt = pages::fmt_duration(snap.today_total);
    let left_limit = 28.0 * k + c.measure("Time Tracker", 17.0 * k) + 24.0 * k;
    let mut rx = hx - 14.0 * k;
    let tw = c.measure_mono(&total_txt, 12.0 * k);
    if rx - tw >= left_limit {
        c.text_mono(&total_txt, 12.0 * k, rx - tw, 40.0 * k, theme::text_color());
        rx -= tw;
        let dot = "·";
        let dot_w = c.measure(dot, 12.0 * k);
        for (part, truncate) in [(snap.date.as_str(), false), (cur.as_str(), true)] {
            let gap = 10.0 * k;
            if rx - gap * 2.0 - dot_w < left_limit {
                break;
            }
            rx -= gap + dot_w;
            c.text(dot, 12.0 * k, rx, 40.0 * k, theme::faint());
            rx -= gap;
            let avail = rx - left_limit;
            if avail < 18.0 * k {
                break;
            }
            let shown = if truncate {
                pages::fit_right(c, part, 12.0 * k, avail)
            } else if c.measure(part, 12.0 * k) <= avail {
                part.to_owned()
            } else {
                break;
            };
            let sw = c.measure(&shown, 12.0 * k);
            c.text(&shown, 12.0 * k, rx - sw, 40.0 * k, theme::muted());
            rx -= sw;
        }
    }
    c.hline(0, (58.0 * k) as i32, c.w as i32, theme::border());

    // 页签：先量出每个的宽度和位置
    let pad = 11.0 * k;
    let by = 66.0 * k;
    let bh = 26.0 * k;
    let mut xs = [0.0f32; 9];
    let mut ws = [0.0f32; 9];
    let mut x = 28.0 * k;
    for (i, name) in TABS.iter().enumerate() {
        let bw = c.measure(name, 14.0 * k) + pad * 2.0;
        xs[i] = x;
        ws[i] = bw;
        x += bw + 4.0 * k;
    }
    // 活动下划线：首帧直接落位，之后滑到当前页签
    let ind_ms = if ui.anim_on { anim::TAB_INDICATOR_MS } else { 0.0 };
    if !ui.ind_ready {
        ui.ind_x.snap(xs[tab.min(8)] + pad);
        ui.ind_w.snap(ws[tab.min(8)] - pad * 2.0);
        ui.ind_ready = true;
    } else {
        ui.ind_x
            .set(xs[tab.min(8)] + pad, now, ind_ms, Ease::OutBackSoft);
        ui.ind_w
            .set(ws[tab.min(8)] - pad * 2.0, now, ind_ms, Ease::OutBackSoft);
    }

    for i in 0..9 {
        let bx = xs[i];
        let bw = ws[i];
        let hv = ui.tab_hover[i].value(now).clamp(0.0, 1.0);
        let pr = ui.tab_press[i].value(now);
        let active = i == tab;
        // 胶囊：悬停淡入 / 选中常亮；按下缩 5%、提亮
        let s = 1.0 - 0.05 * pr.clamp(0.0, 1.0);
        let (pw, ph) = (bw * s, bh * s);
        let (px, py) = (bx + (bw - pw) / 2.0, by + (bh - ph) / 2.0);
        // v3 风格：未悬停时无底色，仅选中文字提亮 + 下方指示线；悬停/按压才淡入柔和底
        let base = theme::mix(theme::bg(), theme::track(), hv);
        let fill = theme::mix(base, theme::track_hi(), (pr.clamp(0.0, 1.0) * 0.55).clamp(0.0, 1.0));
        if hv > 0.01 || pr > 0.01 {
            c.round_rect(px, py, pw, ph, 8.0 * k, fill);
        }
        let col = theme::mix(
            theme::muted(),
            theme::text_color(),
            if active { 1.0 } else { hv },
        );
        let tw = c.measure(TABS[i], 14.0 * k);
        c.text(
            TABS[i],
            14.0 * k,
            bx + (bw - tw) / 2.0,
            by + 18.0 * k,
            col,
        );
        tab_hits.push(TabHit { x: bx, y: by, w: bw, h: bh, tab: i });
    }
    // 活动下划线：品牌色光晕 + 加粗指示条；同一垂直中心（halo 上下各 3px 对称包住 3px 主线），
    // 水平方向主线对齐文字墨迹宽度、halo 左右各外扩 4px；切页 380ms 轻回弹滑到新页签。
    let ix = ui.ind_x.value(now);
    let iw = ui.ind_w.value(now).max(0.0);
    if iw > 1.0 {
        let halo = theme::mix(theme::bg(), theme::brand(), 0.20);
        c.round_rect(ix - 4.0 * k, by + bh + 1.0 * k, iw + 8.0 * k, 9.0 * k, 4.5 * k, halo);
        c.round_rect(ix, by + bh + 4.0 * k, iw, 3.0 * k, 1.5 * k, theme::brand());
    }

    pages::draw(tab, c, snap, cfg, ui, k);

    // 页面进入：内容从下方 16px 滑入并淡入（380ms），让切页的变化能被直接看到。
    let prog = ui.enter.value(now).clamp(0.0, 1.0);
    if prog < 0.999 {
        let top = 100.0 * k;
        if ui.enter_dir != 0.0 {
            // 页签方向性进入：切向右侧页签从右滑入，切向左侧从左滑入，与下划线横移同向。
            let dx = ((1.0 - prog) * 20.0 * k * ui.enter_dir).round() as i32;
            if dx != 0 {
                c.shift_x(top as i32, dx, theme::bg());
            }
        } else {
            let dy = (((1.0 - prog) * anim::PAGE_ENTER_SHIFT_PX * k).round() as i32).max(0);
            if dy > 0 {
                c.shift_down(top as i32, dy, theme::bg());
            }
        }
        c.fill_rect_alpha(0, top as i32, c.w as i32, c.h as i32, theme::bg(), (1.0 - prog) * 0.72);
    }

    // 按压波纹（最上层）
    ui.ripples.retain(|r| r.still(now));
    for i in 0..ui.ripples.len() {
        let r = ui.ripples[i];
        if let Some((rad, alpha)) = r.state(now) {
            c.ripple(
                r.x,
                r.y,
                rad,
                theme::brand(),
                alpha,
                r.rect.0,
                r.rect.1,
                r.rect.2,
                r.rect.3,
                r.clip_r,
            );
        }
    }

    // 点击星屑：品牌色小光点从按压处向外散开，尾部一小段拖影增强方向感。
    ui.sparks.retain(|s| s.still(now));
    for s in &ui.sparks {
        if let Some((dx, dy, rad, alpha)) = s.state(now) {
            let core = theme::mix(theme::brand(), (255, 255, 255), 0.28);
            let col = theme::mix(theme::bg(), core, alpha.clamp(0.0, 1.0));
            let tail = theme::mix(theme::bg(), theme::brand(), (alpha * 0.40).clamp(0.0, 1.0));
            c.dot(s.x + dx * 0.72, s.y + dy * 0.72, rad * 0.55, tail);
            c.dot(s.x + dx, s.y + dy, rad, col);
        }
    }

    // 键盘焦点环（focus-visible）：仅键盘导航后出现；目标已不在当前页则清除
    if ui.editor.is_none() {
        if let Some(ft) = ui.focus {
            let exists = match ft {
                FocusTarget::Tab(t) => tab_hits.iter().any(|h| h.tab == t),
                FocusTarget::Act(a, arg) => ui.hits.iter().any(|z| z.action == a && z.arg == arg),
            };
            if !exists {
                ui.focus = None;
                ui.focus_vis.snap(0.0);
            }
        }
        let fa = ui.focus_vis.value(now).clamp(0.0, 1.0);
        if fa > 0.004 {
            if let Some(ft) = ui.focus {
                let ring = match ft {
                    FocusTarget::Tab(t) => tab_hits.iter().find(|h| h.tab == t).map(|h| {
                        (h.x, h.y, h.w, h.h, if t < 9 { 3.0 * k } else { 4.0 * k })
                    }),
                    FocusTarget::Act(a, arg) => ui
                        .hits
                        .iter()
                        .find(|z| z.action == a && z.arg == arg)
                        .map(|z| (z.x, z.y, z.w, z.h, 4.0 * k)),
                };
                if let Some((rx, ry, rw, rh, rr)) = ring {
                    c.focus_ring(rx, ry, rw, rh, rr, theme::brand(), fa, k);
                }
            }
        }
    }

    // 操作反馈 toast：非设置页（或设置页的弹层期间）显示 6 秒
    ui.toast_live = tab != 8 && ui.editor.is_none() && !ui.status.is_empty();
    if ui.toast_live {
        let age = now.saturating_duration_since(ui.status_at).as_secs_f32();
        if age < 6.0 {
            // 入场 200ms 从下 12px 上滑淡入（Emphasized decelerate）；最后 150ms 加速淡出并下移 8px。
            // 关闭动效时保持完整 6 秒再消失（不提前 150ms）。
            let (in_p, out_p) = if ui.anim_on {
                (
                    Ease::Decel.apply((age / 0.2).clamp(0.0, 1.0)),
                    Ease::Accel.apply(((age - 5.85) / 0.15).clamp(0.0, 1.0)),
                )
            } else {
                (1.0, 0.0)
            };
            let a = in_p * (1.0 - out_p);
            if a > 0.002 {
                let slide = (1.0 - in_p) * 12.0 * k + out_p * 8.0 * k;
                let tw = c.measure(&ui.status, 13.0 * k);
                let bw = tw + 32.0 * k;
                let bh = 30.0 * k;
                // toast 居中：避开右下角分页提示，也不压列表最后一行（位于底部留白带）
                let bx = ((w - bw) / 2.0).clamp(12.0 * k, (w - bw - 12.0 * k).max(12.0 * k));
                let by = c.h as f32 - 44.0 * k + slide;
                c.round_rect(bx, by, bw, bh, 4.0 * k, theme::mix(theme::bg(), theme::track_hi(), a));
                c.text(&ui.status, 13.0 * k, bx + 16.0 * k, by + 20.0 * k, theme::mix(theme::bg(), theme::text_color(), a));
            }
        }
    }
}

/// 给原生 Win32 窗口装多档 HICON：标题栏小图标 16px×DPI、Alt+Tab 大图标 32px×DPI。
/// winit 的 with_window_icon 只会给一张 32px RGBA；这里直接 WM_SETICON 让系统按原生尺寸取用。
/// 返回的句柄由调用方（App::win_icons）持有到窗口销毁，重复槽 ICON_SMALL/ICON_SMALL2 共用同一个句柄。
fn install_window_icons(hwnd: HWND, scale: f64, owned: &mut Vec<HICON>) {
    let k = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let small_px = (16.0 * k).round().clamp(16.0, 96.0) as u32;
    let big_px = (32.0 * k).round().clamp(32.0, 192.0) as u32;
    unsafe {
        if let Some(small) = tray::make_icon(small_px) {
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_SMALL as usize)),
                Some(LPARAM(small.0 as isize)),
            );
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_SMALL2 as usize)),
                Some(LPARAM(small.0 as isize)),
            );
            owned.push(small);
        }
        if let Some(big) = tray::make_icon(big_px) {
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_BIG as usize)),
                Some(LPARAM(big.0 as isize)),
            );
            owned.push(big);
        }
    }
}

/// 列表滚轮每行步进后的可见行数（与 pages 的固定布局一致；窗口不可缩放 900×680 逻辑）。
const OVERVIEW_VISIBLE: usize = 8;
const CUMULATIVE_VISIBLE: usize = 8;
const CATEGORY_VISIBLE: usize = 8;
const HISTORY_VISIBLE: usize = 16;
const PICKER_VISIBLE: usize = 10;

struct App {
    window: Option<Arc<Window>>,
    /// 通过 WM_SETICON 安装的窗口 HICON（保活到窗口销毁，Drop 时释放）
    win_icons: Vec<HICON>,
    canvas: Option<Canvas>,
    hwnd: Option<HWND>,
    snap: Arc<Mutex<Snapshot>>,
    cfg: Arc<Mutex<Config>>,
    log_path: PathBuf,
    stop: Option<mpsc::Sender<Command>>,
    tab: usize,
    tab_hits: Vec<TabHit>,
    ui: PageUi,
    frames: u32,
    last_poll: Instant,
    next_frame: Instant,
    pressed: Option<Pressed>,
    hand: bool,
    tray_ok: bool,
    silent: bool,
    quit_requested: bool,
    /// 当前按下的修饰键（Shift+Tab 反向遍历焦点）
    mods: ModifiersState,
    /// 正在由键盘激活焦点（不生成指针波纹）
    kb_press: bool,
    /// IME 正在组合（Enabled/Preedit 到 Commit/Disabled 之间）：忽略普通键入，避免拼音字母漏进输入框
    ime_composing: bool,
    /// 界面切换交叉淡化：旧帧快照 + 0→1 进度（主题 / 编辑弹层 / 下拉 / 历史选择）
    frame_fade: Tween,
    old_frame: Option<Vec<u32>>,
    /// true = 主题切换用带光带的整帧扫描（新主题从左向右扫出）；false = 普通整帧交叉淡化
    frame_wipe: bool,
    /// 翻页时钟全屏态（Some = 当前只画翻页时钟，不画/不响应主界面）
    flip_clock: Option<FlipClock>,
    /// 进入翻页时钟前的窗口样式/位置，退出全屏时恢复
    flip_restore: Option<crate::win::FullscreenRestore>,
    /// 进入翻页前主界面画布尺寸（物理像素），退出时按原尺寸重建
    flip_saved_canvas: (u32, u32),
    /// 下一个整秒边界的绝对唤醒时刻（全屏时钟静止时按秒唤醒，不空转 60fps）
    flip_wake: Instant,
    /// 翻页时钟退出后：等主界面首帧真正画完再清一次工作集，把恢复页面带来的临时驻留也退掉
    pending_trim: bool,
    /// 上一轮 about_to_wait 是否在跑过渡动画：从忙转闲时清一次工作集（不打断动画，静止后回收）
    was_busy: bool,
}

impl Drop for App {
    fn drop(&mut self) {
        // 先销毁窗口，再释放仅由本 App 拥有的 HICON
        self.window = None;
        for h in self.win_icons.drain(..) {
            unsafe {
                let _ = DestroyIcon(h);
            }
        }
    }
}

impl App {
    fn scale(&self) -> f32 {
        self.window
            .as_ref()
            .map(|w| w.scale_factor() as f32)
            .unwrap_or(1.0)
    }

    fn present(&mut self) {
        let now = Instant::now();
        if self.flip_clock.is_some() {
            self.ui.now = now;
            if let Some(fc) = self.flip_clock.as_mut() {
                fc.sync_time(now);
                // 翻页时钟是功能，不属于界面动效：无论动效开关/系统减弱动效如何都照常翻页。
                if let (Some(canvas), Some(hwnd)) = (self.canvas.as_mut(), self.hwnd) {
                    fc.draw(canvas, now);
                    let (dw, dh) = crate::win::client_size(hwnd).unwrap_or((canvas.w, canvas.h));
                    if dw == canvas.w && dh == canvas.h {
                        canvas.present(hwnd);
                    } else {
                        canvas.present_scaled(hwnd, dw, dh);
                    }
                }
            }
            return;
        }
        self.check_goal_alert();
        self.tick_pomodoro();
        self.tick(now);
        self.ui.now = now;
        let snap = self.snap.lock().map(|g| g.clone()).unwrap_or_default();
        let cfg = self.cfg.lock().map(|g| g.clone()).unwrap_or_default();
        let tab = self.tab;
        let k = self.scale();
        let cum: u64 = snap.data.cumulative.iter().map(|r| r.seconds).sum();
        self.ui.note_live_counts(snap.today_total, cum, tab, now);
        let App {
            canvas,
            hwnd,
            ui,
            tab_hits,
            frame_fade,
            old_frame,
            frame_wipe,
            pending_trim,
            ..
        } = self;
        let (Some(canvas), Some(hwnd)) = (canvas.as_mut(), *hwnd) else {
            return;
        };
        draw_all(canvas, &snap, &cfg, tab, k, ui, tab_hits);
        // 界面切换：新帧已完整画好，再按进度把上一帧叠回去（旧帧权重 1→0），实现真正的整帧交叉淡化。
        // 只在有限时长内运行；结束即释放旧帧快照，不常驻额外内存。
        if frame_fade.running(now) {
            if let Some(old) = old_frame.as_deref() {
                let p = frame_fade.value(now).clamp(0.0, 1.0);
                if *frame_wipe {
                    // 主题切换：新主题从左侧展开，旧主题保留在扫描边界右侧；边界带品牌色柔光。
                    let feather = anim::THEME_WIPE_FEATHER_PX * k;
                    let glow_w = anim::THEME_WIPE_GLOW_PX * k;
                    let span = canvas.w as f32 + feather * 2.0 + glow_w;
                    let edge = -feather + p * span;
                    let env = (std::f32::consts::PI * p).sin().clamp(0.0, 1.0).sqrt();
                    let glow = theme::mix(theme::brand(), (255, 255, 255), 0.25);
                    canvas.wipe_from_snapshot(old, edge, feather, glow, 0.64 * env, glow_w);
                } else {
                    canvas.blend_from_snapshot(old, 1.0 - p);
                }
            }
        } else {
            if old_frame.is_some() {
                *old_frame = None;
                *pending_trim = true;
            }
            *frame_wipe = false;
        }
        canvas.present(hwnd);
        if *pending_trim {
            *pending_trim = false;
            crate::win::trim_working_set();
        }
    }

    /// 今日用量首次达到/超过预算时提醒一次（每天一次；预算关闭/提醒关闭/未设定则不触发）。
    fn check_goal_alert(&mut self) {
        let snap = match self.snap.lock() {
            Ok(g) => g.clone(),
            Err(_) => return,
        };
        let total = snap.today_total;
        let date = snap.date.clone();
        let mut cfg = match self.cfg.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        if !cfg.goal_remind || cfg.daily_goal == 0 || total < cfg.daily_goal {
            return;
        }
        if cfg.goal_alert_date == date {
            return;
        }
        cfg.goal_alert_date = date;
        let goal = cfg.daily_goal;
        let _ = cfg.save();
        drop(cfg);
        let msg = format!(
            "今日已使用 {}，超出预算 {}",
            pages::fmt_minutes(total),
            pages::fmt_minutes(goal)
        );
        self.ui.set_status(msg.clone());
        if !tray::notify("Time Tracker · 今日超出预算", &msg) {
            if let Some(w) = self.window.as_ref() {
                let _ = w.request_user_attention(Some(winit::window::UserAttentionType::Informational));
            }
        }
        if let Some(w) = self.window.as_ref() {
            w.request_redraw();
        }
    }

    /// 番茄钟到点：推进阶段、写状态提示，并按配置发托盘通知。
    fn tick_pomodoro(&mut self) {
        let old_arc = self.ui.pomo_progress();
        let Some((kind, hint)) = self.ui.pomo.tick() else {
            return;
        };
        let now = Instant::now();
        // 减弱动效开启、或用户不在番茄页（看不到环闪/脉冲）时不排这 400ms 隐藏帧；文字/托盘通知照常
        self.ui.pomo_flash = if self.ui.anim_on && self.tab == 7 { Some(now) } else { None };
        self.ui.pomo_arc_to(old_arc, 0.0, now);
        let notify = self
            .cfg
            .lock()
            .map(|c| {
                if kind == 0 {
                    c.pomo_notify_work
                } else {
                    c.pomo_notify_break
                }
            })
            .unwrap_or(true);
        self.ui.set_status(hint.clone());
        crate::config::log(
            &self.log_path,
            &format!("POMO done kind={} notify={} hint={}", kind, notify, hint),
        );
        if let Some(w) = self.window.as_ref() {
            w.request_redraw();
        }
        if notify {
            let title = if kind == 0 {
                "Time Tracker · 专注结束"
            } else {
                "Time Tracker · 休息结束"
            };
            let sent = tray::notify(title, &hint);
            crate::config::log(&self.log_path, &format!("POMO notify sent={}", sent));
            if !sent {
                if let Some(w) = self.window.as_ref() {
                    let _ = w.request_user_attention(Some(winit::window::UserAttentionType::Informational));
                }
            }
        }
    }

    /// 悬停目标随时间变化：驱动悬停补间与手型鼠标。
    fn tick(&mut self, now: Instant) {
        // 列表滚动弹簧先推进：每帧从当前视觉位置与速度继续追目标，轮询/掉帧都不改连续性。
        self.ui.step_scroll(now, self.ui.anim_on);
        // 滚动中 thumb 加粗强调：仅动效开启时随滚动状态平滑进入/回落；减弱动效保持静态 4px。
        let glow_target = if self.ui.anim_on && self.ui.scroll_moving() { 1.0 } else { 0.0 };
        if (self.ui.scroll_glow.target() - glow_target).abs() > 0.5 {
            let dur = if self.ui.anim_on {
                if glow_target > 0.5 { anim::SCROLL_GLOW_IN_MS } else { anim::SCROLL_GLOW_OUT_MS }
            } else {
                0.0
            };
            self.ui.scroll_glow.set(glow_target, now, dur, Ease::OutCubic);
        }
        if self.ui.editor.is_some() {
            self.cursor_hand(false);
            self.ui.focus = None;
            self.ui.focus_vis.snap(0.0);
            self.ui.reset_row_hover();
            return;
        }
        let hover = self.ui.hover;
        let hov_tab = hover.and_then(|(x, y)| {
            self.tab_hits
                .iter()
                .find(|h| h.contains(x, y))
                .map(|h| h.tab)
        });
        let hov_act = hover.and_then(|(x, y)| {
            self.ui
                .hits
                .iter()
                .find(|z| z.contains(x, y))
                .map(|z| z.action)
        });
        let hov_top = hover.and_then(|(x, y)| {
            self.tab_hits.iter().find(|h| h.contains(x, y)).and_then(|h| match h.tab {
                100 => Some(0),
                101 => Some(1),
                102 => Some(2),
                _ => None,
            })
        });
        let anim = self.ui.anim_on;
        let focus_on = if self.ui.focus.is_some() { 1.0 } else { 0.0 };
        if (self.ui.focus_vis.target() - focus_on).abs() > 0.5 {
            let dur = if anim { if focus_on > 0.5 { 100.0 } else { 80.0 } } else { 0.0 };
            let ease = if focus_on > 0.5 { Ease::StandardDecel } else { Ease::Standard };
            self.ui.focus_vis.set(focus_on, now, dur, ease);
        }
        for i in 0..3 {
            let target = if hov_top == Some(i) { 1.0 } else { 0.0 };
            if (self.ui.top_hover[i].target() - target).abs() > 0.5 {
                let enter = target > 0.5;
                let dur = if anim { if enter { 110.0 } else { 200.0 } } else { 0.0 };
                let ease = if enter { Ease::OutCubic } else { Ease::Standard };
                self.ui.top_hover[i].set(target, now, dur, ease);
            }
        }
        // 滚轮翻行动画进行中：列表在位移，暂停行悬停命中，避免高亮落在错误行
        if self.ui.scroll_moving() {
            if self.ui.row_hot.take().is_some() {
                self.ui.reset_row_hover();
            }
            self.cursor_hand(false);
            return;
        }
        // 列表行悬停：同一行淡入 120ms（M3 standard decelerate），离开淡出 160ms（M3 standard）
        let hot = hover.and_then(|(x, y)| {
            self.ui
                .hover_rows
                .iter()
                .find(|(rx, ry, rw, rh)| x >= *rx && x <= *rx + *rw && y >= *ry && y <= *ry + *rh)
                .copied()
        });
        pages::row_hover_transition(&mut self.ui, hot, now, anim);
        for i in 0..9 {
            let target = if hov_tab == Some(i) { 1.0 } else { 0.0 };
            if (self.ui.tab_hover[i].target() - target).abs() > 0.5 {
                let enter = target > 0.5;
                let dur = if anim { if enter { 110.0 } else { 200.0 } } else { 0.0 };
                let ease = if enter { Ease::OutCubic } else { Ease::Standard };
                self.ui.tab_hover[i].set(target, now, dur, ease);
            }
        }
        for a in 0..pages::N_ACTIONS {
            let target = if hov_act.map(|x| x.idx()) == Some(a) { 1.0 } else { 0.0 };
            if (self.ui.act_hover[a].target() - target).abs() > 0.5 {
                let enter = target > 0.5;
                let dur = if anim { if enter { 110.0 } else { 180.0 } } else { 0.0 };
                let ease = if enter { Ease::OutCubic } else { Ease::Standard };
                self.ui.act_hover[a].set(target, now, dur, ease);
            }
        }
        self.cursor_hand(hov_tab.is_some() || hov_act.is_some());
    }

    fn cursor_hand(&mut self, hand: bool) {
        if self.hand == hand {
            return;
        }
        self.hand = hand;
        if let Some(w) = self.window.as_ref() {
            w.set_cursor(if hand { CursorIcon::Pointer } else { CursorIcon::Default });
        }
    }

    /// 指针按压波纹：仅小面积控件（设计稿 900×680 逻辑像素面积 ≤ 10,000，DPI 无关；
    /// 例如 200×40=8,000 在 150% 缩放下仍是同一控件、仍允许）；同时最多 3 个；同一控件重按先移除旧波纹。
    fn push_ripple(&mut self, px: f32, py: f32, rect: (f32, f32, f32, f32), clip_r: f32) {
        if !self.ui.anim_on || self.kb_press {
            return;
        }
        let k = self.scale();
        if rect.2 * rect.3 > 10_000.0 * k * k {
            return;
        }
        self.ui.burst_sparks(px, py, k);
        self.ui.ripples.retain(|r| {
            (r.rect.0 - rect.0).abs() > 0.5
                || (r.rect.1 - rect.1).abs() > 0.5
                || (r.rect.2 - rect.2).abs() > 0.5
                || (r.rect.3 - rect.3).abs() > 0.5
        });
        while self.ui.ripples.len() >= 3 {
            self.ui.ripples.remove(0);
        }
        self.ui.ripples.push(Ripple {
            x: px,
            y: py,
            start: Instant::now(),
            rect,
            clip_r,
            radius: ripple_radius(px, py, rect.0, rect.1, rect.2, rect.3),
        });
    }

    fn start_press(&mut self, px: f32, py: f32) {
        let now = Instant::now();
        if !self.kb_press {
            // 鼠标介入即回到指针模态，隐藏键盘焦点环（直接定格，不为不可见的淡出排帧）
            self.ui.focus = None;
            self.ui.focus_vis.snap(0.0);
        }
        let anim = self.ui.anim_on;
        self.pressed = None;
        if self.ui.editor.is_some() {
            // 弹层打开时只响应遮罩上的两个按钮
            if let Some(z) = self
                .ui
                .hits
                .iter()
                .find(|z| z.contains(px, py) && matches!(z.action, Action::EditorOk | Action::EditorCancel))
                .copied()
            {
                self.pressed = Some(Pressed::Act(z.action));
                let idx = z.action.idx();
                self.ui.act_press[idx].set(1.0, now, if anim { 70.0 } else { 0.0 }, Ease::Standard);
                self.push_ripple(px, py, (z.x, z.y, z.w, z.h), 4.0 * self.scale());
            }
            return;
        }
        if let Some(hit) = self.tab_hits.iter().find(|h| h.contains(px, py)).copied() {
            self.pressed = Some(Pressed::Tab(hit.tab));
            if hit.tab < 9 {
                self.ui.tab_press[hit.tab].set(1.0, now, if anim { 70.0 } else { 0.0 }, Ease::Standard);
                self.push_ripple(px, py, (hit.x, hit.y, hit.w, hit.h), 3.0 * self.scale());
            } else {
                let idx = hit.tab - 100;
                self.ui.top_press[idx].set(1.0, now, if anim { 70.0 } else { 0.0 }, Ease::Standard);
                self.push_ripple(px, py, (hit.x, hit.y, hit.w, hit.h), 4.0 * self.scale());
            }
        } else if let Some(z) = self.ui.hits.iter().find(|z| z.contains(px, py)).copied() {
            let idx = z.action.idx();
            self.pressed = Some(Pressed::Act(z.action));
            self.ui.act_press[idx].set(1.0, now, if anim { 70.0 } else { 0.0 }, Ease::Standard);
            self.push_ripple(px, py, (z.x, z.y, z.w, z.h), 4.0 * self.scale());
        }
    }

    fn release(&mut self, px: f32, py: f32) {
        let now = Instant::now();
        let anim = self.ui.anim_on;
        if let Some(p) = self.pressed.take() {
            match p {
                Pressed::Tab(i) => {
                    if i < 9 {
                        self.ui.tab_press[i].set(0.0, now, if anim { 160.0 } else { 0.0 }, Ease::OutBackSoft);
                    } else {
                        let idx = i - 100;
                        self.ui.top_press[idx].set(0.0, now, if anim { 180.0 } else { 0.0 }, Ease::OutBackSoft);
                    }
                }
                Pressed::Act(a) => {
                    self.ui.act_press[a.idx()].set(0.0, now, if anim { 180.0 } else { 0.0 }, Ease::OutBackSoft)
                }
            }
        }
        self.on_click(px, py);
    }

    fn switch_tab(&mut self, new: usize) {
        if new == self.tab {
            return;
        }
        let old = self.tab;
        self.tab = new;
        let now = Instant::now();
        let anim = self.ui.anim_on;
        self.ui.enter_dir = if new > old { 1.0 } else { -1.0 };
        self.ui.enter.snap(0.0);
        self.ui.enter.set(1.0, now, if anim { anim::PAGE_ENTER_MS } else { 0.0 }, Ease::Decel);
        self.ui.count.snap(0.0);
        self.ui.count.set(1.0, now, if anim { crate::render::COUNTER_TOTAL_MS } else { 0.0 }, Ease::Linear);
        self.ui.scroll.cancel();
        self.ui.scroll_glow.snap(0.0);
        self.ui.wheel_acc = 0.0;
        self.ui.hits.clear();
        self.ui.reset_row_hover();
        self.ui.hover_rows.clear();
        self.ui.focus = None;
        self.ui.focus_vis.snap(0.0);
        self.ui.picker_open = false;
        for t in 0..9 {
            self.ui.tab_press[t].snap(0.0);
        }
    }

    fn on_click(&mut self, px: f32, py: f32) {
        if self.ui.editor.is_none() {
            if let Some(hit) = self.tab_hits.iter().find(|h| h.contains(px, py)).copied() {
                if hit.tab == 100 {
                    self.toggle_theme();
                    return;
                }
                if hit.tab == 101 {
                    self.quit_requested = true;
                    self.request_redraw();
                    return;
                }
                if hit.tab == 102 {
                    self.enter_flip_clock();
                    return;
                }
                self.switch_tab(hit.tab);
                return;
            }
        }
        let editor_open = self.ui.editor.is_some();
        let Some(zone) = self.ui.hits.iter().find(|z| z.contains(px, py) && (!editor_open || matches!(z.action, Action::EditorOk | Action::EditorCancel))).copied() else {
            if self.ui.editor.is_none() && self.ui.picker_open {
                self.ui.picker_open = false;
                self.start_frame_fade(anim::PICKER_OUT_MS, Ease::Standard);
                self.request_redraw();
            }
            return;
        };
        if self.ui.editor.is_some()
            && !matches!(zone.action, Action::EditorOk | Action::EditorCancel)
        {
            return;
        }
        match zone.action {
            Action::CycleTrend => {
                let n = self.snap.lock().map(|s| s.data.trend_choices.len()).unwrap_or(0);
                if n > 0 {
                    self.ui.trend_index = (self.ui.trend_index + 1) % n;
                }
            }
            Action::TogglePicker => {
                if self.ui.picker_open {
                    self.ui.picker_open = false;
                    self.start_frame_fade(anim::PICKER_OUT_MS, Ease::Standard);
                } else {
                    let n = self.snap.lock().map(|s| s.data.trend_choices.len()).unwrap_or(0);
                    let visible = 10usize;
                    let sel = self.ui.trend_index;
                    self.ui.picker_scroll = if n > visible && sel + 1 > visible { (sel + 1 - visible).min(n - visible) } else { 0 };
                    self.ui.picker_open = true;
                    self.start_frame_fade(anim::PICKER_IN_MS, Ease::Decel);
                }
                self.request_redraw();
            }
            Action::PickerPick => {
                let n = self.snap.lock().map(|s| s.data.trend_choices.len()).unwrap_or(0);
                let idx = zone.arg.max(0) as usize;
                if idx < n {
                    self.ui.trend_index = idx;
                }
                self.ui.picker_open = false;
                self.start_frame_fade(anim::PICKER_OUT_MS, Ease::Standard);
                self.replay_enter();
            }
            Action::TrendPrev | Action::TrendNext => {
                let n = self.snap.lock().map(|s| s.data.trend_choices.len()).unwrap_or(0);
                if n > 0 {
                    let cur = self.ui.trend_index.min(n - 1);
                    // 对齐 v3：到边界夹紧不动（按钮由绘制层置灰、不登记命中），不循环回绕
                    let nxt = if matches!(zone.action, Action::TrendPrev) {
                        cur.saturating_sub(1)
                    } else {
                        (cur + 1).min(n - 1)
                    };
                    if nxt != cur {
                        self.ui.trend_index = nxt;
                        self.ui.picker_open = false;
                        self.replay_enter();
                    }
                }
            }
            Action::ChartPie | Action::ChartBar => {
                let v = if matches!(zone.action, Action::ChartPie) { 0 } else { 1 };
                if self.ui.chart_type != v {
                    let prev = if self.ui.chart_type == 0 { Action::ChartPie } else { Action::ChartBar };
                    let from = self.ui.hits.iter().find(|h| h.action == prev && h.arg == 0).map(|h| (h.x, h.y, h.w, h.h));
                    let to = (zone.x, zone.y, zone.w, zone.h);
                    let now = Instant::now();
                    if let Some(f) = from { self.ui.start_pill_morph(f, to, now, self.ui.anim_on); }
                    self.ui.chart_type = v;
                    // 类型切换走原整页揭示，必须终止可能仍在跑的同类型 scope morph，避免跨类型套用旧数据。
                    self.ui.chart_morph.snap(1.0);
                    self.replay_enter();
                }
            }
            Action::ScopeToday | Action::ScopeCum => {
                let v = if matches!(zone.action, Action::ScopeToday) { 0 } else { 1 };
                if self.ui.chart_scope != v {
                    let prev = if self.ui.chart_scope == 0 { Action::ScopeToday } else { Action::ScopeCum };
                    let from = self.ui.hits.iter().find(|h| h.action == prev && h.arg == 0).map(|h| (h.x, h.y, h.w, h.h));
                    let to = (zone.x, zone.y, zone.w, zone.h);
                    let now = Instant::now();
                    if let Some(f) = from { self.ui.start_pill_morph(f, to, now, self.ui.anim_on); }
                    self.ui.chart_scope = v;
                    // 图表用同一张图的旧占比→新占比连续变形（pages::chart 检测 range 变化自动开始），不再整页归零重播。
                }
            }
            Action::CategoryRow => self.cycle_category(zone.arg.max(0) as usize),
            Action::HistoryDay => {
                // 560ms 接续过程中忽略新的日期点击，避免从“上一个目标”重新起跳造成闪烁。
                if self.ui.history_morph.running(Instant::now()) {
                    return;
                }
                let selected_before = self.ui.history_selected.clone();
                let info = self.snap.lock().ok().and_then(|s| {
                    let hist = &s.data.history;
                    let new_date = hist.get(zone.arg.max(0) as usize)?.0.clone();
                    // 与绘制端同一归一化：选中日失效（跨日出列表/换数据源）时回退到列表第一项。
                    let old_idx = if selected_before.is_empty() { 0 } else { hist.iter().position(|(d, _, _)| *d == selected_before).unwrap_or(0) };
                    let old = hist.get(old_idx)?;
                    let old_date = old.0.clone();
                    if old_date == new_date { return None; }
                    let old_rows = s.data.day_details.get(&old_date)
                        .map(|v| v.iter().take(8).map(|r| (r.name.clone(), r.seconds)).collect())
                        .unwrap_or_default();
                    Some((old_date.clone(), old.1, old.2, old_rows, new_date))
                });
                if let Some((old_date, old_total, old_apps, old_rows, new_date)) = info {
                    let now = Instant::now();
                    self.ui.start_history_morph(old_date, old_total, old_apps, old_rows, now, self.ui.anim_on);
                    self.ui.history_selected = new_date;
                    self.request_redraw();
                }
            }
            Action::ExportPdf => self.export_pdf(),
            Action::PomodoroToggle => self.ui.pomo.toggle(),
            Action::PomodoroReset => {
                let old = self.ui.pomo_progress();
                self.ui.pomo.reset();
                self.ui.pomo_arc_to(old, 0.0, Instant::now());
            }
            Action::PomodoroSkip => {
                let old = self.ui.pomo_progress();
                self.ui.pomo.skip();
                self.ui.pomo_arc_to(old, 0.0, Instant::now());
            }
            Action::ToggleNotifyWork => {
                match self.mutate_cfg(|c| c.pomo_notify_work = !c.pomo_notify_work) {
                    Ok(c) => self.ui.set_status(if c.pomo_notify_work {
                        "专注结束提醒已开启"
                    } else {
                        "专注结束提醒已关闭"
                    }),
                    Err(e) => self.ui.set_status(e),
                }
            }
            Action::ToggleNotifyBreak => {
                match self.mutate_cfg(|c| c.pomo_notify_break = !c.pomo_notify_break) {
                    Ok(c) => self.ui.set_status(if c.pomo_notify_break {
                        "休息结束提醒已开启"
                    } else {
                        "休息结束提醒已关闭"
                    }),
                    Err(e) => self.ui.set_status(e),
                }
            }
            Action::OpenDataDir => {
                let db_path = self.snap.lock().map(|s| s.db_path.clone()).unwrap_or_default();
                let dir = std::path::Path::new(&db_path)
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default();
                if dir.is_empty() || !open_in_explorer(&dir) {
                    self.ui.set_status("打开数据目录失败");
                } else {
                    self.ui.set_status("已打开数据目录");
                }
            }
            Action::ToggleStartup => {
                let (on, err) = startup::toggle();
                if err.is_empty() {
                    let msg = if on { "开机自启已开启" } else { "开机自启已关闭" };
                    self.ui.set_status(msg);
                    crate::config::log(&self.log_path, &format!("AUTOSTART {}", msg));
                } else {
                    self.ui.set_status(format!("开机自启失败：{err}"));
                    crate::config::log(&self.log_path, &format!("AUTOSTART fail {err}"));
                }
            }
            Action::ToggleGoal => {
                let goal = self.cfg.lock().map(|c| c.daily_goal).unwrap_or(0);
                if goal == 0 {
                    self.ui.set_status("请先设定今日预算");
                } else {
                    match self.mutate_cfg(|c| c.goal_enabled = !c.goal_enabled) {
                        Ok(c) => self.ui.set_status(if c.goal_enabled {
                            "今日预算已开启"
                        } else {
                            "今日预算已关闭"
                        }),
                        Err(e) => self.ui.set_status(e),
                    }
                }
            }
            Action::ToggleRemind => match self.mutate_cfg(|c| c.goal_remind = !c.goal_remind) {
                Ok(c) => self.ui.set_status(if c.goal_remind {
                    "预算提醒已开启"
                } else {
                    "预算提醒已关闭"
                }),
                Err(e) => self.ui.set_status(e),
            },
            Action::EditGoal => self.open_editor(EditorKind::Goal),
            Action::EditIdle => self.open_editor(EditorKind::Idle),
            Action::EditSave => self.open_editor(EditorKind::Save),
            Action::EditRetention => self.open_editor(EditorKind::Retention),
            Action::EditPomo => self.open_editor(EditorKind::Pomo),
            Action::EditorOk => self.apply_editor(),
            Action::EditorCancel => {
                self.ui.editor = None;
                self.on_editor_closed();
                self.start_frame_fade(anim::MODAL_OUT_MS, Ease::Standard);
            }
            Action::ChangeLocation => self.change_location(),
            Action::ResetLocation => self.reset_location(),
            Action::OpenPrevious => self.open_previous(),
            Action::CleanPrevious => self.clean_previous(),
            Action::SetBrand => self.set_brand(),
            Action::ResetBrand => self.reset_brand(),
        }
        self.request_redraw();
    }
    fn request_redraw(&self) {
        if let Some(w) = self.window.as_ref() {
            w.request_redraw();
        }
    }

    /// 为即将变化的界面拍下当前帧，并用 `dur_ms` 交叉淡化到新帧；关闭动效时直接切换并丢弃快照。
    fn start_frame_fade(&mut self, dur_ms: f32, ease: Ease) {
        self.frame_wipe = false;
        if !self.ui.anim_on || dur_ms <= 0.0 {
            self.old_frame = None;
            self.frame_fade.snap(1.0);
            return;
        }
        let Some(canvas) = self.canvas.as_mut() else {
            self.old_frame = None;
            self.frame_fade.snap(1.0);
            return;
        };
        let old = canvas.pixels_snapshot();
        self.old_frame = Some(old);
        let now = Instant::now();
        self.frame_fade.snap(0.0);
        self.frame_fade.set(1.0, now, dur_ms, ease);
    }

    /// 主题切换专用：先留旧主题帧，再让新主题以一道品牌色扫描光带从左向右扫出。
    fn start_theme_wipe(&mut self) {
        self.start_frame_fade(anim::THEME_FADE_MS, Ease::Standard);
        if self.old_frame.is_some() && self.frame_fade.running(Instant::now()) {
            self.frame_wipe = true;
        }
    }

    /// 进入翻页时钟：切无边框置顶全屏，保存主界面画布/外框以便随时恢复；不阻塞后台采集。
    fn enter_flip_clock(&mut self) {
        if self.flip_clock.is_some() {
            return;
        }
        let (Some(hwnd), Some(canvas)) = (self.hwnd, self.canvas.as_ref()) else {
            return;
        };
        let old_canvas = (canvas.w, canvas.h);
        let Some(restore) = crate::win::enter_flip_fullscreen(hwnd) else {
            self.ui.set_status("进入翻页时钟失败：无法切换全屏".to_owned());
            crate::config::log(&self.log_path, "翻页时钟 进入失败");
            self.request_redraw();
            return;
        };
        if let Some(w) = self.window.as_ref() {
            let _ = w.set_ime_allowed(false);
            w.focus_window();
        }
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
        let (cw, ch) = crate::win::client_size(hwnd).unwrap_or((1920, 1080));
        let (cw, ch) = (cw.max(1), ch.max(1));
        // 全屏时钟内部按 0.75 倍尺寸离屏绘制，输出时 HALFTONE 等比放大铺满屏幕：
        // 视觉布局不变，全分辨率 DIB 从 16.4MB 降到 9.2MB（2560×1600 屏幕），牌面缓存同步缩小。
        let mut scale = FLIP_CANVAS_SCALE;
        let (mut rw, mut rh) = (((cw as f32 * scale).round() as u32).max(1), ((ch as f32 * scale).round() as u32).max(1));
        loop {
            let l = crate::flipclock::layout(rw, rh);
            let bytes = rw as u64 * rh as u64 * 4 + l.cw as u64 * l.ch as u64 * 14;
            if bytes <= FLIP_BUFFER_BUDGET_BYTES || scale <= 0.25 {
                break;
            }
            scale -= 0.02;
            rw = ((cw as f32 * scale).round() as u32).max(1);
            rh = ((ch as f32 * scale).round() as u32).max(1);
        }
        // 先释放主界面 DIB，再分配全屏 DIB（退出时按 flip_saved_canvas 重建），避免瞬时双画布叠加峰值。
        self.canvas = None;
        self.canvas = Some(Canvas::new(rw, rh));
        self.flip_saved_canvas = old_canvas;
        self.flip_restore = Some(restore);
        self.flip_clock = Some(FlipClock::new(Instant::now()));
        self.flip_wake = Instant::now();
        self.ui.editor = None;
        self.ui.ime_preedit.clear();
        self.ime_composing = false;
        self.ui.focus = None;
        self.ui.hover = None;
        self.pressed = None;
        self.ui.ripples.clear();
        self.ui.sparks.clear();
        self.old_frame = None;
        self.frame_wipe = false;
        self.frame_fade.snap(1.0);
        self.cursor_hand(false);
        self.next_frame = Instant::now();
        crate::config::log(&self.log_path, &format!("翻页时钟 进入全屏 · {cw}x{ch} · 内部绘制 {rw}x{rh}"));
        self.request_redraw();
    }

    /// 退出翻页时钟：恢复原窗口样式/位置与主界面画布；可顺带跳到设置页（点齿轮）。
    fn exit_flip_clock(&mut self, go_settings: bool) {
        if self.flip_clock.is_none() {
            return;
        }
        self.flip_clock = None;
        self.flip_wake = Instant::now();
        if let (Some(hwnd), Some(restore)) = (self.hwnd, self.flip_restore.take()) {
            crate::win::leave_flip_fullscreen(hwnd, restore);
            unsafe {
                let _ = SetForegroundWindow(hwnd);
            }
        }
        let (cw, ch) = self.flip_saved_canvas;
        if cw > 0 && ch > 0 {
            self.canvas = Some(Canvas::new(cw, ch));
        }
        if let Some(w) = self.window.as_ref() {
            w.focus_window();
            w.request_redraw();
        }
        self.old_frame = None;
        self.frame_wipe = false;
        self.frame_fade.snap(1.0);
        self.ui.hover = None;
        self.ui.focus = None;
        self.ui.now = Instant::now();
        self.last_poll = Instant::now();
        self.next_frame = Instant::now();
        self.ui.enter.snap(1.0);
        self.ui.count.snap(1.0);
        self.cursor_hand(false);
        if go_settings {
            self.switch_tab(8);
        }
        self.send_refresh();
        crate::config::log(
            &self.log_path,
            if go_settings { "翻页时钟 退出全屏并打开设置" } else { "翻页时钟 退出全屏" },
        );
        self.pending_trim = true;
        crate::win::trim_working_set();
        self.request_redraw();
    }

    fn replay_enter(&mut self) {
        let now = Instant::now();
        let anim = self.ui.anim_on;
        self.ui.enter_dir = 0.0;
        let dur = if anim { anim::PAGE_ENTER_MS } else { 0.0 };
        self.ui.enter.snap(0.0);
        self.ui.enter.set(1.0, now, dur, Ease::Decel);
        self.ui.count.snap(0.0);
        self.ui.count.set(1.0, now, if anim { crate::render::COUNTER_TOTAL_MS } else { 0.0 }, Ease::Linear);
        self.ui.scroll.cancel();
        self.ui.scroll_glow.snap(0.0);
        self.ui.now = now;
        self.request_redraw();
    }

    fn send_refresh(&self) {
        if let Some(tx) = self.stop.as_ref() {
            let _ = tx.send(Command::Refresh);
        }
    }

    fn apply_dwm(&self) {
        if let Some(hwnd) = self.hwnd {
            crate::win::apply_dwm(hwnd, theme::dark_title(), theme::caption());
        }
    }

    fn toggle_theme(&mut self) {
        let cur = self.cfg.lock().map(|c| c.theme.clone()).unwrap_or_else(|_| "dark".to_owned());
        let next = if cur.eq_ignore_ascii_case("light") { "dark" } else { "light" };
        match self.mutate_cfg(|c| c.theme = next.to_owned()) {
            Ok(c) => {
                // 先把旧主题的当前帧留作交叉淡化起点，再切全局主题；下一帧画成新主题后由 present 混合。
                self.start_theme_wipe();
                theme::apply(&c.theme, c.brand);
                self.apply_dwm();
                let label = if c.theme.eq_ignore_ascii_case("light") { "亮色" } else { "深色" };
                self.ui.set_status(format!("已切换到{}主题", label));
                crate::config::log(&self.log_path, &format!("主题切换 mode={}", c.theme));
            }
            Err(e) => self.ui.set_status(e),
        }
        self.request_redraw();
    }

    fn export_pdf(&mut self) {
        let db_path = self.snap.lock().map(|s| s.db_path.clone()).unwrap_or_default();
        if db_path.is_empty() {
            self.ui.set_status("导出失败：数据库路径未知");
            return;
        }
        let db = std::path::PathBuf::from(&db_path);
        let data_root = db.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        self.ui.set_status("正在导出 PDF…");
        self.request_redraw();
        match crate::pdf::export_report(&db, &data_root) {
            Ok(path) => {
                let msg = format!("PDF 已导出：{}", path.display());
                crate::config::log(&self.log_path, &msg);
                self.ui.set_status(msg);
            }
            Err(e) => {
                let msg = format!("导出失败：{e}");
                crate::config::log(&self.log_path, &msg);
                self.ui.set_status(msg);
            }
        }
        self.request_redraw();
    }

    fn cycle_category(&mut self, idx: usize) {
        let info = self
            .snap
            .lock()
            .ok()
            .and_then(|s| {
                let row = s.data.all_apps.get(idx)?;
                Some((row.name.clone(), row.display.clone(), row.category.clone(), s.db_path.clone()))
            });
        let Some((name, display, current, db_path)) = info else { return };
        let cur = if current.trim().is_empty() { "未分类" } else { current.trim() };
        let pos = pages::CATEGORIES.iter().position(|c| *c == cur).unwrap_or(0);
        let nxt = pages::CATEGORIES[(pos + 1) % pages::CATEGORIES.len()];
        let cat = if nxt == "未分类" { "" } else { nxt };
        let res = db::open(std::path::Path::new(&db_path)).and_then(|conn| db::set_category(&conn, &name, cat));
        match res {
            Ok(_) => {
                self.ui.set_status(format!("「{}」已分类为 {}", display, nxt));
                self.send_refresh();
            }
            Err(e) => self.ui.set_status(format!("写入分类失败：{e}")),
        }
        self.request_redraw();
    }

    fn restart_collector(&mut self) {
        let cfg = self.cfg.lock().map(|c| c.clone()).unwrap_or_default();
        let paths = crate::config::Paths::resolve(&cfg);
        if let Some(tx) = self.stop.as_ref() {
            let _ = tx.send(Command::Relocate(paths));
        }
        self.ui.reset_scroll();
        self.send_refresh();
    }

    fn change_location(&mut self) {
        let cfg = self.cfg.lock().map(|c| c.clone()).unwrap_or_default();
        let db_path = self.snap.lock().map(|s| s.db_path.clone()).unwrap_or_default();
        let current_root = std::path::Path::new(&db_path).parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let current_loc = current_root.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let initial = cfg
            .location
            .clone()
            .map(|s| s.to_string())
            .unwrap_or_else(|| current_loc.to_string_lossy().to_string());
        let Some(choice) = crate::win::pick_folder("选择数据位置（数据会放在其下的 程序使用记录）", &initial) else {
            return;
        };
        let location = std::path::PathBuf::from(&choice);
        let target = location.join(crate::config::DATA_SUBDIR);
        if location == current_loc {
            self.ui.set_status("已经是当前位置");
            return;
        }
        if crate::legacy::stats(&target).0 > 0 {
            self.ui.set_status(format!("该位置下已有 {} 且有数据，请换一个位置", crate::config::DATA_SUBDIR));
            return;
        }
        let src_files = crate::legacy::stats(&current_root).0;
        let mut moved = 0usize;
        if src_files > 0 {
            self.ui.set_status("正在迁移…");
            self.request_redraw();
            let rep = crate::legacy::migrate(&current_root, &target);
            if !rep.ok {
                self.ui.set_status(format!("迁移失败：{}", rep.error));
                return;
            }
            moved = rep.files;
        }
        let old_root_s = current_root.to_string_lossy().to_string();
        let loc_s = location.to_string_lossy().to_string();
        let target_s = target.to_string_lossy().to_string();
        let had_files = src_files > 0;
        match self.mutate_cfg(|c| {
            if had_files {
                c.previous_data_dir = Some(old_root_s);
            }
            if c.previous_data_dir.as_deref() == Some(target_s.as_str()) {
                c.previous_data_dir = None;
            }
            c.location = Some(loc_s);
        }) {
            Ok(_) => {
                self.restart_collector();
                crate::config::log(&self.log_path, &format!("数据位置切换 · target={} moved={}", target.display(), moved));
                self.ui.set_status(if moved > 0 {
                    format!("已迁移 {} 个文件到 {}", moved, target.display())
                } else {
                    format!("已切换，数据目录 {}", target.display())
                });
            }
            Err(e) => self.ui.set_status(e),
        }
        self.request_redraw();
    }

    fn reset_location(&mut self) {
        let cfg = self.cfg.lock().map(|c| c.clone()).unwrap_or_default();
        if cfg.location.is_none() {
            self.ui.set_status("已经是默认位置");
            return;
        }
        let mut def_cfg = cfg.clone();
        def_cfg.location = None;
        let def_root = crate::config::Paths::resolve(&def_cfg).root;
        let def_s = def_root.to_string_lossy().to_string();
        match self.mutate_cfg(|c| {
            c.location = None;
            if c.previous_data_dir.as_deref() == Some(def_s.as_str()) {
                c.previous_data_dir = None;
            }
        }) {
            Ok(_) => {
                self.restart_collector();
                crate::config::log(&self.log_path, &format!("数据位置恢复默认 · root={}", def_root.display()));
                self.ui.set_status(format!("已恢复默认位置（数据在 {}）", def_root.display()));
            }
            Err(e) => self.ui.set_status(e),
        }
        self.request_redraw();
    }

    fn open_previous(&mut self) {
        let prev = self.cfg.lock().ok().and_then(|c| c.previous_data_dir.clone()).unwrap_or_default();
        if prev.is_empty() {
            self.ui.set_status("没有旧数据目录");
            return;
        }
        let p = std::path::Path::new(&prev);
        if !p.is_dir() {
            self.ui.set_status(format!("目录不存在：{}", prev));
            return;
        }
        if open_in_explorer(&prev) {
            self.ui.set_status("已打开旧数据目录");
        } else {
            self.ui.set_status("打开旧数据目录失败");
        }
        self.request_redraw();
    }

    fn clean_previous(&mut self) {
        let prev = self.cfg.lock().ok().and_then(|c| c.previous_data_dir.clone()).unwrap_or_default();
        if prev.is_empty() {
            return;
        }
        let (files, bytes) = crate::legacy::stats(std::path::Path::new(&prev));
        if files == 0 {
            // 只有目录确实可读且没有本程序文件才清入口；权限不足/路径变化时保留，避免误丢记录
            let readable_or_gone = match std::path::Path::new(&prev).read_dir() {
                Ok(_) => true,
                Err(e) => e.kind() == std::io::ErrorKind::NotFound,
            };
            if readable_or_gone {
                let _ = self.mutate_cfg(|c| c.previous_data_dir = None);
                self.ui.set_status("旧数据目录里没有可清理的数据");
            } else {
                self.ui.set_status("无法读取旧数据目录，入口已保留（可能权限不足）");
            }
            self.request_redraw();
            return;
        }
        let text = format!(
            "将从下面位置删除 {} 个 Time Tracker 数据文件（{:.1} MB）：\n\n{}\n\n该目录里的其它文件不会动。",
            files,
            bytes as f64 / 1024.0 / 1024.0,
            prev
        );
        if !confirm_dialog("清理旧数据", &text) {
            return;
        }
        let (removed, freed, dir_removed) = crate::legacy::purge(std::path::Path::new(&prev));
        if removed == 0 {
            // 删除失败（占用/权限）：保留 previous_data_dir，用户可稍后重试，绝不假装成功丢掉入口
            let msg = "清理旧数据失败：没有删除任何文件（可能被占用或权限不足）".to_owned();
            crate::config::log(&self.log_path, &msg);
            self.ui.set_status(msg);
            self.request_redraw();
            return;
        }
        if removed >= files || dir_removed {
            let _ = self.mutate_cfg(|c| c.previous_data_dir = None);
        }
        let tail = if dir_removed {
            "，目录已一并删除"
        } else if removed >= files {
            "（目录里还有其它文件，保留）"
        } else {
            "（部分文件未能删除，入口已保留，可稍后重试）"
        };
        let msg = format!("已清理旧数据：{} 项，释放 {:.1} MB{}", removed, freed as f64 / 1024.0 / 1024.0, tail);
        crate::config::log(&self.log_path, &msg);
        self.ui.set_status(msg);
        self.request_redraw();
    }

    fn set_brand(&mut self) {
        let Some(hwnd) = self.hwnd else { return };
        let cfg = self.cfg.lock().map(|c| c.clone()).unwrap_or_default();
        let cur = cfg.brand.unwrap_or_else(|| {
            let b = theme::brand();
            [b.0, b.1, b.2]
        });
        let Some(rgb) = crate::win::pick_color(hwnd, cur) else { return };
        match self.mutate_cfg(|c| c.brand = Some(rgb)) {
            Ok(c) => {
                theme::apply(&c.theme, c.brand);
                self.apply_dwm();
                self.ui.set_status(format!("主题色已设为 RGB({}, {}, {})", rgb[0], rgb[1], rgb[2]));
                crate::config::log(&self.log_path, &format!("主题色设为 #{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]));
            }
            Err(e) => self.ui.set_status(e),
        }
        self.request_redraw();
    }

    fn reset_brand(&mut self) {
        match self.mutate_cfg(|c| c.brand = None) {
            Ok(c) => {
                theme::apply(&c.theme, c.brand);
                self.apply_dwm();
                self.ui.set_status("主题色已恢复跟随模式");
            }
            Err(e) => self.ui.set_status(e),
        }
        self.request_redraw();
    }
    fn open_editor(&mut self, kind: EditorKind) {
        let cfg = self.cfg.lock().map(|c| c.clone()).unwrap_or_default();
        self.ui.open_editor(kind, &cfg);
        self.on_editor_opened();
    }

    /// 输入弹层打开后：清空旧预编辑状态，启用 IME 并把候选窗锚定到输入框。
    fn on_editor_opened(&mut self) {
        self.ime_composing = false;
        self.ui.ime_preedit.clear();
        self.start_frame_fade(anim::MODAL_IN_MS, Ease::Decel);
        self.sync_ime_to_editor();
        self.request_redraw();
    }

    /// 关闭输入弹层后：丢弃未提交的预编辑并关闭 IME 关联，避免导航键/快捷键再唤起输入法。
    fn on_editor_closed(&mut self) {
        self.ime_composing = false;
        self.ui.ime_preedit.clear();
        self.sync_ime_to_editor();
    }

    /// 与 pages::editor_overlay 同一套几何：输入框物理像素矩形（相对窗口客户区）。
    fn editor_input_rect(&self) -> Option<(PhysicalPosition<i32>, PhysicalSize<u32>)> {
        self.window.as_ref()?;
        self.canvas.as_ref()?;
        if self.ui.editor.is_none() {
            return None;
        }
        let k = self.scale();
        let w = self.canvas.as_ref()?.w as f32;
        let h = self.canvas.as_ref()?.h as f32;
        let (ix, iy, iw, ih) = pages::editor_input_rect(w, h, k);
        Some((
            PhysicalPosition::new(ix.round() as i32, iy.round() as i32),
            PhysicalSize::new(iw.round().max(1.0) as u32, ih.round().max(1.0) as u32),
        ))
    }

    fn sync_ime_to_editor(&self) {
        let Some(w) = self.window.as_ref() else { return };
        if let Some((pos, size)) = self.editor_input_rect() {
            w.set_ime_allowed(true);
            w.set_ime_cursor_area(Position::Physical(pos), Size::Physical(size));
            crate::config::log(
                &self.log_path,
                &format!("IME anchor pos=({}, {}) size={}x{}", pos.x, pos.y, size.width, size.height),
            );
        } else {
            w.set_ime_allowed(false);
        }
    }

    /// 修改配置并立即落盘；保存失败时回滚内存值。
    fn mutate_cfg(&mut self, f: impl FnOnce(&mut Config)) -> Result<Config, String> {
        let mut cfg = self.cfg.lock().map_err(|_| "配置被占用".to_owned())?;
        let old = cfg.clone();
        f(&mut cfg);
        if let Err(e) = cfg.save() {
            *cfg = old;
            return Err(format!("保存失败：{e}"));
        }
        Ok(cfg.clone())
    }

    fn apply_editor(&mut self) {
        let Some(ed) = self.ui.editor.take() else {
            return;
        };
        self.start_frame_fade(anim::MODAL_OUT_MS, Ease::Standard);
        self.on_editor_closed();
        crate::config::log(&self.log_path, &format!("EDITOR apply {:?} buf={:?}", ed.kind, ed.buf));
        let parsed = pages::parse_duration(&ed.buf);
        match ed.kind {
            EditorKind::Goal => {
                // 对齐 v3 set_goal：只写 daily_goal（不设上限、不强行开启预算/提醒、不改提醒日期、不重置番茄钟）
                let v = parsed;
                match self.mutate_cfg(|c| {
                    c.daily_goal = v;
                }) {
                    Ok(_) => {
                        self.ui.set_status(if v == 0 {
                            "今日预算已清除".to_owned()
                        } else {
                            format!("今日预算已设为 {}", pages::fmt_minutes(v))
                        });
                    }
                    Err(e) => self.ui.set_status(e),
                }
            }
            EditorKind::Idle => {
                let v = parsed.clamp(10, 86400) as u32;
                match self.mutate_cfg(|c| c.idle_threshold = v) {
                    Ok(_) => self.ui.set_status(format!("空闲阈值已设为 {} 秒", v)),
                    Err(e) => self.ui.set_status(e),
                }
            }
            EditorKind::Save => {
                let v = parsed.clamp(1, 3600) as u32;
                match self.mutate_cfg(|c| c.save_interval = v) {
                    Ok(_) => self.ui.set_status(format!("保存间隔已设为 {} 秒", v)),
                    Err(e) => self.ui.set_status(e),
                }
            }
            EditorKind::Retention => {
                let v = parsed.min(36500) as u32;
                match self.mutate_cfg(|c| c.retention_days = v) {
                    Ok(_) => {
                        if v > 0 {
                            let db_path = self.snap.lock().map(|s| s.db_path.clone()).unwrap_or_default();
                            match db::open(std::path::Path::new(&db_path))
                                .and_then(|conn| db::purge_older_than(&conn, v))
                            {
                                Ok(n) => self
                                    .ui
                                    .set_status(format!("数据保留已设为 {} 天（清理 {} 天旧数据）", v, n)),
                                Err(e) => self.ui.set_status(format!("清理旧数据失败：{e}")),
                            }
                        } else {
                            self.ui.set_status("数据保留已设为永久");
                        }
                    }
                    Err(e) => self.ui.set_status(e),
                }
            }
            EditorKind::Pomo => {
                let nums: Vec<u64> = ed
                    .buf
                    .split(|ch: char| !ch.is_ascii_digit())
                    .filter(|s| !s.is_empty())
                    .filter_map(|s| s.parse().ok())
                    .collect();
                if nums.len() != 3 {
                    self.ui.set_status("格式应为 专注/休息/长休，例如 25/5/15");
                    return;
                }
                let w = nums[0].clamp(1, 240) as u32;
                let b = nums[1].clamp(1, 120) as u32;
                let l = nums[2].clamp(1, 240) as u32;
                let old_arc = self.ui.pomo_progress();
                match self.mutate_cfg(|c| {
                    c.pomo_work = w;
                    c.pomo_break = b;
                    c.pomo_long = l;
                }) {
                    Ok(_) => {
                        self.ui.pomo.work = w as u64 * 60;
                        self.ui.pomo.brk = b as u64 * 60;
                        self.ui.pomo.long = l as u64 * 60;
                        self.ui.pomo.reset();
                        self.ui.pomo_arc_to(old_arc, 0.0, Instant::now());
                        self.ui.set_status(format!("番茄钟已设为 {} / {} / {} 分钟", w, b, l));
                    }
                    Err(e) => self.ui.set_status(e),
                }
            }
            EditorKind::Rename => {
                let new_name = ed.buf.trim().to_string();
                let target = self.ui.rename_target.clone();
                let db_path = self.snap.lock().map(|s| s.db_path.clone()).unwrap_or_default();
                let alias = if new_name.is_empty() || new_name == target { "" } else { new_name.as_str() };
                match db::open(std::path::Path::new(&db_path)).and_then(|conn| db::set_alias(&conn, &target, alias)) {
                    Ok(_) => {
                        self.ui.set_status(if alias.is_empty() { "已恢复原名" } else { "已更新显示名" });
                        self.send_refresh();
                    }
                    Err(e) => self.ui.set_status(format!("改名失败：{e}")),
                }
            }
        }
    }

    fn push_editor_text(&mut self, text: &str, rename: bool) {
        let Some(ed) = self.ui.editor.as_mut() else { return };
        for ch in text.chars() {
            if ch.is_control() {
                continue;
            }
            if rename {
                if ed.buf.chars().count() < 40 {
                    ed.buf.push(ch);
                }
            } else if matches!(ch, '/' | 'h' | 'm' | 's' | 'H' | 'M' | 'S') || ch.is_ascii_digit() {
                if ed.buf.len() < 20 {
                    ed.buf.push(ch);
                }
            }
        }
    }

    fn handle_editor_key(&mut self, ev: &KeyEvent) {
        if self.ui.editor.is_none() {
            return;
        }
        // 输入法组合中：Enter/Esc/字母都先交给 IME，等 Commit 再写入已提交文本
        if self.ime_composing {
            return;
        }
        // 用 Enter 打开弹层时，同一按键的自动重复不能立刻提交；Backspace/文字仍可正常重复
        if ev.repeat
            && matches!(
                &ev.logical_key,
                Key::Named(NamedKey::Enter) | Key::Named(NamedKey::Escape)
            )
        {
            return;
        }
        match &ev.logical_key {
            Key::Named(NamedKey::Escape) => {
                self.ui.editor = None;
                self.on_editor_closed();
                self.start_frame_fade(anim::MODAL_OUT_MS, Ease::Standard);
            }
            Key::Named(NamedKey::Enter) => self.apply_editor(),
            Key::Named(NamedKey::Backspace) => {
                if let Some(ed) = self.ui.editor.as_mut() {
                    ed.buf.pop();
                }
            }
            _ => {
                let rename = matches!(self.ui.editor.as_ref().map(|e| e.kind), Some(EditorKind::Rename));
                if let Some(t) = ev.text.clone() {
                    self.push_editor_text(&t, rename);
                }
            }
        }
        self.request_redraw();
    }

    /// 收集当前帧可聚焦目标：顶栏/页签 + 页内已登记的动作（含弹层按钮）。
    fn focus_candidates(&self) -> Vec<FocusTarget> {
        let tab_ids: Vec<usize> = self.tab_hits.iter().map(|h| h.tab).collect();
        pages::focus_order(&tab_ids, &self.ui.hits, self.ui.picker_open)
    }

    /// Tab / Shift+Tab 循环移动键盘焦点。
    fn cycle_focus(&mut self, back: bool) {
        let items = self.focus_candidates();
        if items.is_empty() {
            return;
        }
        let cur = self
            .ui
            .focus
            .and_then(|f| items.iter().position(|x| *x == f));
        let next = match (cur, back) {
            (Some(i), false) => (i + 1) % items.len(),
            (Some(i), true) => (i + items.len() - 1) % items.len(),
            (None, false) => 0,
            (None, true) => items.len() - 1,
        };
        self.ui.focus = Some(items[next]);
        let now = Instant::now();
        if self.ui.anim_on {
            self.ui.focus_vis.snap(0.0);
            self.ui.focus_vis.set(1.0, now, 100.0, Ease::StandardDecel);
        } else {
            self.ui.focus_vis.snap(1.0);
        }
        self.request_redraw();
    }

    /// Enter / Space 激活当前焦点：走同一套 press/release 命中路径，但不生成指针波纹。
    fn activate_focus(&mut self) {
        let Some(ft) = self.ui.focus else {
            return;
        };
        let rect = match ft {
            FocusTarget::Tab(t) => self
                .tab_hits
                .iter()
                .find(|h| h.tab == t)
                .map(|h| (h.x, h.y, h.w, h.h)),
            FocusTarget::Act(a, arg) => self
                .ui
                .hits
                .iter()
                .find(|z| z.action == a && z.arg == arg)
                .map(|z| (z.x, z.y, z.w, z.h)),
        };
        let Some((x, y, w, h)) = rect else {
            self.ui.focus = None;
            return;
        };
        let (px, py) = (x + w / 2.0 + 0.5, y + h / 2.0 + 0.5);
        self.kb_press = true;
        self.start_press(px, py);
        self.release(px, py);
        self.kb_press = false;
        self.request_redraw();
    }

    /// 无弹层时的键盘导航：Tab/Shift+Tab 移焦点，Enter/Space 激活。
    fn handle_nav_key(&mut self, ev: &KeyEvent) {
        // 按住键的自动重复不去连续激活/循环，避免误触退出或连续切换
        if ev.repeat {
            return;
        }
        match &ev.logical_key {
            Key::Named(NamedKey::Tab) => self.cycle_focus(self.mods.shift_key()),
            Key::Named(NamedKey::Enter) | Key::Named(NamedKey::Space) => self.activate_focus(),
            _ => {}
        }
    }
}

impl App {
    /// 重读系统「减弱动效」偏好；若刚被开启则把所有现存补间定格到终态并清掉波纹，
    /// 避免关闭瞬间旧动画仍按原时长再跑一段并继续排 60fps 帧。
    fn sync_anim_pref(&mut self) {
        let on = crate::win::animations_enabled();
        if on != self.ui.anim_on {
            self.ui.anim_on = on;
            if !on {
                // 正在淡出的 toast 直接到隐藏时点，避免关闭动效瞬间从半透明弹回全亮再消失
                let age = self.ui.status_at.elapsed();
                if self.ui.toast_live
                    && age >= Duration::from_millis(5850)
                    && age < Duration::from_millis(6000)
                {
                    self.ui.status_at = Instant::now() - Duration::from_secs(6);
                }
                self.ui.snap_motion();
                self.old_frame = None;
                self.frame_wipe = false;
                self.frame_fade.snap(1.0);
                self.pending_trim = true;
            }
            self.request_redraw();
        } else if !on {
            self.pending_trim = true;
            crate::win::trim_working_set();
        }
    }

    /// 点击时用真实光标位置（CursorMoved 没动就没有新事件，不能只信旧的 hover）。
    /// 返回画布像素坐标（与 CursorMoved 一致，都是物理像素；不要除 DPI 缩放）。
    fn on_right_click(&mut self, px: f32, py: f32) {
        if self.ui.editor.is_some() || self.tab != 5 {
            return;
        }
        let Some(z) = self
            .ui
            .hits
            .iter()
            .find(|z| z.contains(px, py) && matches!(z.action, Action::CategoryRow))
            .copied()
        else {
            return;
        };
        let info = self.snap.lock().ok().and_then(|s| {
            let row = s.data.all_apps.get(z.arg.max(0) as usize)?;
            Some((row.name.clone(), row.display.clone()))
        });
        if let Some((name, display)) = info {
            let buf = if display == crate::db::display_name(&name) {
                String::new()
            } else {
                display
            };
            self.ui.open_rename(name, buf);
            self.on_editor_opened();
        }
    }

    fn handle_wheel(&mut self, delta: MouseScrollDelta) {
        if self.ui.editor.is_some() {
            self.ui.wheel_acc = 0.0;
            return;
        }
        // winit 的 y>0 表示向前/向上滚；统一换算成「向下为正的行数」。
        // 高精度滚轮/触控板会上报小数格：累积到整格才翻一行，避免一格滚成多行、一划到底。
        let lines = match delta {
            MouseScrollDelta::LineDelta(_, y) => -y,
            MouseScrollDelta::PixelDelta(p) => (-p.y / (50.0 * f64::from(self.scale().max(0.5)))) as f32,
        };
        let step = crate::anim::wheel_whole_steps(&mut self.ui.wheel_acc, lines) as i32;
        if step == 0 {
            return;
        }
        self.ui.focus = None;
        self.ui.focus_vis.snap(0.0);
        // 每次滚轮只推进整数行目标；视觉位置由 ScrollSpring 从当前所在处连续追过去。
        // clamp 用「总行数 - 当前可显示行数」，到边界后不再累加目标。
        let now = Instant::now();
        let mut moved = false;
        let mut from = 0usize;
        let mut to = 0usize;
        match self.tab {
            0 => {
                let n = self.snap.lock().map(|s| s.rows.len()).unwrap_or(0);
                let max = n.saturating_sub(OVERVIEW_VISIBLE) as i32;
                let cur = (self.ui.overview_scroll as i32).clamp(0, max);
                let nxt = (cur + step).clamp(0, max) as usize;
                from = cur as usize;
                to = nxt;
                moved = nxt != from;
                self.ui.overview_scroll = nxt;
            }
            1 => {
                let n = self.snap.lock().map(|s| s.data.cumulative.len()).unwrap_or(0);
                let max = n.saturating_sub(CUMULATIVE_VISIBLE) as i32;
                let cur = (self.ui.cumulative_scroll as i32).clamp(0, max);
                let nxt = (cur + step).clamp(0, max) as usize;
                from = cur as usize;
                to = nxt;
                moved = nxt != from;
                self.ui.cumulative_scroll = nxt;
            }
            4 => {
                if self.ui.picker_open {
                    let n = self.snap.lock().map(|s| s.data.trend_choices.len()).unwrap_or(0);
                    let max = n.saturating_sub(PICKER_VISIBLE) as i32;
                    let cur = (self.ui.picker_scroll as i32).clamp(0, max);
                    let nxt = (cur + step).clamp(0, max) as usize;
                    moved = nxt != self.ui.picker_scroll;
                    self.ui.picker_scroll = nxt;
                } else {
                    return;
                }
            }
            5 => {
                let n = self.snap.lock().map(|s| s.data.all_apps.len()).unwrap_or(0);
                let max = n.saturating_sub(CATEGORY_VISIBLE) as i32;
                let cur = (self.ui.category_scroll as i32).clamp(0, max);
                let nxt = (cur + step).clamp(0, max) as usize;
                from = cur as usize;
                to = nxt;
                moved = nxt != from;
                self.ui.category_scroll = nxt;
            }
            6 => {
                let k = self.scale();
                let over_left = self.ui.hover.map(|(x, _)| x < 310.0 * k).unwrap_or(true);
                if !over_left {
                    return;
                }
                let n = self.snap.lock().map(|s| s.data.history.len()).unwrap_or(0);
                let max = n.saturating_sub(HISTORY_VISIBLE) as i32;
                let cur = (self.ui.history_scroll as i32).clamp(0, max);
                let nxt = (cur + step).clamp(0, max) as usize;
                from = cur as usize;
                to = nxt;
                moved = nxt != from;
                self.ui.history_scroll = nxt;
            }
            _ => return,
        }
        // 滚动后行位置变了：清掉悬停/淡出状态；真正换行时把新目标交给跟手弹簧（概览/累计/分类/历史）
        self.ui.reset_row_hover();
        if moved && matches!(self.tab, 0 | 1 | 5 | 6) {
            self.ui.begin_scroll_anim(from, to, now, self.ui.anim_on);
        }
        self.request_redraw();
    }
    /// 窗口客户区物理像素 → 翻页时钟内部画布像素（低内存缩放渲染时使用）。
    fn flip_canvas_pos(&self, px: f32, py: f32) -> Option<(u32, u32, f32, f32)> {
        let c = self.canvas.as_ref()?;
        let (cw, ch) = (c.w, c.h);
        let hwnd = self.hwnd?;
        let (dw, dh) = crate::win::client_size(hwnd).unwrap_or((cw, ch));
        let sx = cw as f32 / dw.max(1) as f32;
        let sy = ch as f32 / dh.max(1) as f32;
        Some((cw, ch, px * sx, py * sy))
    }

    fn cursor_pos(&self) -> Option<(f32, f32)> {
        let hwnd = self.hwnd?;
        let mut pt = windows::Win32::Foundation::POINT::default();
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt).ok()?;
            let _ = windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt);
        }
        Some((pt.x as f32, pt.y as f32))
    }
}

fn confirm_dialog(title: &str, text: &str) -> bool {
    let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let text_w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let r = unsafe {
        MessageBoxW(
            None,
            PCWSTR(text_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            MB_YESNO | MB_ICONWARNING,
        )
    };
    r.0 == IDYES.0
}
/// 用资源管理器打开目录（成功返回 true）。
fn open_in_explorer(dir: &str) -> bool {
    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let path: Vec<u16> = dir.encode_utf16().chain(std::iter::once(0)).collect();
    let r = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(op.as_ptr()),
            PCWSTR(path.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    r.0 as isize > 32
}

impl ApplicationHandler<TrayEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let hidden = self.silent && self.tray_ok;
        let mut attrs = Window::default_attributes()
            .with_title(crate::win::WINDOW_TITLE)
            .with_inner_size(LogicalSize::new(LOGICAL_W, LOGICAL_H))
            .with_visible(!hidden)
            .with_resizable(false);
        if let Ok(icon) = Icon::from_rgba(crate::iconart::icon_rgba(32), 32, 32) {
            attrs = attrs.with_window_icon(Some(icon));
        }
        let window = Arc::new(event_loop.create_window(attrs).expect("创建窗口失败"));
        let _ = window.set_ime_allowed(false);
        let size = window.inner_size();
        self.hwnd = hwnd_of(&window);
        if let Some(h) = self.hwnd {
            // 旧句柄仅可能在极端重建窗口时残留，先释放再装新图标
            for old in self.win_icons.drain(..) {
                unsafe {
                    let _ = DestroyIcon(old);
                }
            }
            install_window_icons(h, window.scale_factor(), &mut self.win_icons);
            crate::win::lock_fixed_window(h);
            crate::win::apply_dwm(h, theme::dark_title(), theme::caption());
        }
        self.canvas = Some(Canvas::new(size.width.max(1), size.height.max(1)));
        self.old_frame = None;
        self.frame_wipe = false;
        self.frame_fade.snap(1.0);
        self.ui.anim_on = crate::win::animations_enabled();
        self.ui.now = Instant::now();
        self.last_poll = Instant::now();
        self.next_frame = Instant::now();
        self.tab_hits.clear();
        window.request_redraw();
        self.window = Some(window);
        self.sync_ime_to_editor();
        crate::mem::log("window-created", &self.log_path);
        crate::config::log(
            &self.log_path,
            &format!(
                "HWND main=0x{:X} tray=0x{:X} tray_ok={} silent={} hidden={}",
                self.hwnd.map(|h| h.0 as usize).unwrap_or(0),
                tray::hwnd_raw(),
                self.tray_ok,
                self.silent,
                hidden
            ),
        );
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                if self.flip_clock.is_some() {
                    self.exit_flip_clock(false);
                    return;
                }
                if self.tray_ok {
                    // 关窗不理退出：收进托盘继续计时
                    if let Some(w) = self.window.as_ref() {
                        w.set_visible(false);
                    }
                    self.ui.hover = None;
                } else {
                    if let Some(tx) = self.stop.take() {
                        let _ = tx.send(Command::Stop);
                    }
                    // 等采集监督把工作线程的最后一拍落库并收尾后再退出进程
                    let _ = crate::supervisor::wait_stopped(Duration::from_millis(2000));
                    event_loop.exit();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.flip_clock.is_some() {
                    let (cw, ch, mx, my) = self.flip_canvas_pos(position.x as f32, position.y as f32).unwrap_or((0, 0, f32::NAN, f32::NAN));
                    let (changed, over) = {
                        let fc = self.flip_clock.as_mut().unwrap();
                        let chd = fc.hover_at(cw, ch, mx, my);
                        (chd, fc.over_control())
                    };
                    self.cursor_hand(over);
                    if changed {
                        self.request_redraw();
                    }
                    return;
                }
                if self.ui.focus.is_some() {
                    self.ui.focus = None;
                    self.ui.focus_vis.snap(0.0);
                }
                self.ui.hover = Some((position.x as f32, position.y as f32));
                if let Some(w) = self.window.as_ref() {
                    w.request_redraw();
                }
            }
            WindowEvent::CursorLeft { .. } => {
                if self.flip_clock.is_some() {
                    if let Some(fc) = self.flip_clock.as_mut() {
                        let _ = fc.hover_at(0, 0, f32::NAN, f32::NAN);
                    }
                    self.cursor_hand(false);
                    self.request_redraw();
                    return;
                }
                self.ui.hover = None;
                if let Some(w) = self.window.as_ref() {
                    w.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if self.flip_clock.is_none() {
                    self.handle_wheel(delta);
                }
            }
            WindowEvent::Ime(Ime::Enabled) => {
                if self.ui.editor.is_some() {
                    self.ime_composing = true;
                    self.ui.ime_preedit.clear();
                    self.request_redraw();
                }
            }
            WindowEvent::Ime(Ime::Preedit(text, _)) => {
                if self.ui.editor.is_some() {
                    self.ime_composing = true;
                    self.ui.ime_preedit = text;
                    self.request_redraw();
                }
            }
            WindowEvent::Ime(Ime::Commit(text)) => {
                self.ime_composing = false;
                self.ui.ime_preedit.clear();
                if self.ui.editor.is_some() {
                    let rename = matches!(self.ui.editor.as_ref().map(|e| e.kind), Some(EditorKind::Rename));
                    self.push_editor_text(&text, rename);
                }
                self.request_redraw();
            }
            WindowEvent::Ime(Ime::Disabled) => {
                self.ime_composing = false;
                self.ui.ime_preedit.clear();
                self.request_redraw();
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } => {
                if self.flip_clock.is_some() {
                    return;
                }
                let pos = self.cursor_pos().or(self.ui.hover);
                if let Some((px, py)) = pos {
                    self.ui.hover = Some((px, py));
                    self.ui.focus = None;
                    self.ui.focus_vis.snap(0.0);
                    self.on_right_click(px, py);
                    self.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                if self.flip_clock.is_some() {
                    let pos = self.cursor_pos().or(self.ui.hover);
                    if let Some((px, py)) = pos {
                        let (cw, ch, mx, my) = self.flip_canvas_pos(px, py).unwrap_or((0, 0, f32::NAN, f32::NAN));
                        let hit = self.flip_clock.as_mut().and_then(|f| f.click_at(cw, ch, mx, my));
                        match hit {
                            Some(FlipHit::Restore) => self.exit_flip_clock(false),
                            Some(FlipHit::Settings) => self.exit_flip_clock(true),
                            None => {}
                        }
                    }
                    return;
                }
                let pos = self.cursor_pos().or(self.ui.hover);
                if let Some((px, py)) = pos {
                    self.ui.hover = Some((px, py));
                    self.start_press(px, py);
                    if let Some(w) = self.window.as_ref() {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                if self.flip_clock.is_some() {
                    return;
                }
                let pos = self.cursor_pos().or(self.ui.hover);
                if let Some((px, py)) = pos {
                    self.ui.hover = Some((px, py));
                    self.release(px, py);
                    if let Some(w) = self.window.as_ref() {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.mods = modifiers.state();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if self.flip_clock.is_some() {
                    if event.state == ElementState::Pressed
                        && matches!(event.logical_key, Key::Named(NamedKey::Escape))
                    {
                        self.exit_flip_clock(false);
                    }
                    return;
                }
                if event.state == ElementState::Pressed {
                    if self.ui.editor.is_some() {
                        self.handle_editor_key(&event);
                    } else {
                        self.handle_nav_key(&event);
                    }
                }
            }
            WindowEvent::Focused(true) => {
                // 系统「减弱动效」可能在中途切换：重新获得焦点时重读一次并定格已有补间
                self.sync_anim_pref();
            }
            WindowEvent::RedrawRequested => {
                self.present();
                self.frames += 1;
                match self.frames {
                    1 => crate::mem::log("first-frame", &self.log_path),
                    30 => {
                        crate::mem::log("frame-30", &self.log_path);
                        crate::win::trim_working_set();
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.quit_requested {
            if let Some(tx) = self.stop.take() {
                let _ = tx.send(Command::Stop);
            }
            let _ = crate::supervisor::wait_stopped(Duration::from_millis(2000));
            tray::remove();
            event_loop.exit();
            return;
        }
        if self.flip_clock.is_some() {
            let now = Instant::now();
            self.ui.now = now;
            if now >= self.flip_wake {
                if let Some(fc) = self.flip_clock.as_mut() {
                    fc.sync_time(now);
                }
                self.flip_wake = self
                    .flip_clock
                    .as_ref()
                    .map(|f| f.next_tick())
                    .unwrap_or(now + Duration::from_secs(1));
                self.next_frame = now;
                if let Some(w) = self.window.as_ref() {
                    w.request_redraw();
                }
            }
            let animating = self.flip_clock.as_ref().map(|f| f.animating(now)).unwrap_or(false);
            if animating {
                if now >= self.next_frame {
                    self.next_frame = now + Duration::from_millis(FRAME_MS);
                    if let Some(w) = self.window.as_ref() {
                        w.request_redraw();
                    }
                }
                event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame.min(self.flip_wake)));
            } else {
                event_loop.set_control_flow(ControlFlow::WaitUntil(self.flip_wake));
            }
            return;
        }
        let now = Instant::now();
        self.ui.now = now;
        self.tick_pomodoro();
        let poll_ms = if self.ui.pomo.running { 250 } else { 500 };
        let poll_at = self.last_poll + Duration::from_millis(poll_ms);
        // 番茄钟运行且当前停留在番茄页：进度弧/倒计时环按 60fps 连续推进，并带 4.8s 轻柔呼吸；
        // 其他页面不空转；减弱动效关闭时退回普通轮询。
        let live_timer_motion = self.tab == 7 && self.ui.pomo.running && self.ui.anim_on;
        let frame_fade_live = self.frame_fade.running(now);
        if self.ui.animating(now) || live_timer_motion || frame_fade_live {
            self.was_busy = true;
            // 有补间在跑：按帧推进
            if now >= self.next_frame {
                self.next_frame = now + Duration::from_millis(FRAME_MS);
                if let Some(w) = self.window.as_ref() {
                    w.request_redraw();
                }
            }
            // 动画期间只按下一帧时间等待；poll_at 可能已经过去，不能拿它当 WaitUntil（否则每轮立即返回忙等）。
            event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame));
        } else {
            // 过渡动画刚结束：回收临时位图/字形工作集，之后静止轮询不再重复清。
            if self.was_busy {
                self.was_busy = false;
                crate::win::trim_working_set();
            }
            // 静止：回到低频轮询
            if now >= poll_at {
                self.last_poll = now;
                if let Some(w) = self.window.as_ref() {
                    w.request_redraw();
                }
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                self.last_poll + Duration::from_millis(poll_ms),
            ));
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: TrayEvent) {
        match event {
            TrayEvent::Show => {
                if let Some(w) = self.window.as_ref() {
                    w.set_visible(true);
                    w.set_minimized(false);
                    w.focus_window();
                }
            }
            TrayEvent::Quit => {
                if let Some(tx) = self.stop.take() {
                    let _ = tx.send(Command::Stop);
                }
                let _ = crate::supervisor::wait_stopped(Duration::from_millis(2000));
                tray::remove();
                event_loop.exit();
            }
        }
    }
}

pub fn run(
    snap: Arc<Mutex<Snapshot>>,
    cfg: Arc<Mutex<Config>>,
    stop: mpsc::Sender<Command>,
    log_path: PathBuf,
) -> Result<(), String> {
    crate::mem::log("before-ui", &log_path);
    let event_loop = EventLoop::<TrayEvent>::with_user_event()
        .build()
        .map_err(|e| format!("事件循环创建失败：{e}"))?;
    let proxy = event_loop.create_proxy();
    let tray_ok = tray::start(proxy);
    let silent = std::env::args().any(|a| a == "--silent");
    let mut ui = PageUi::default();
    if let Ok(c) = cfg.lock() {
        theme::apply(&c.theme, c.brand);
        ui.pomo.work = c.pomo_work.max(1) as u64 * 60;
        ui.pomo.brk = c.pomo_break.max(1) as u64 * 60;
        ui.pomo.long = c.pomo_long.max(1) as u64 * 60;
    }
    let mut app = App {
        window: None,
        win_icons: Vec::new(),
        canvas: None,
        hwnd: None,
        snap,
        cfg,
        log_path,
        stop: Some(stop),
        tab: 0,
        tab_hits: Vec::new(),
        ui,
        frames: 0,
        last_poll: Instant::now(),
        next_frame: Instant::now(),
        pressed: None,
        hand: false,
        tray_ok,
        silent,
        quit_requested: false,
        mods: ModifiersState::default(),
        kb_press: false,
        ime_composing: false,
        frame_fade: Tween::at(1.0),
        old_frame: None,
        frame_wipe: false,
        flip_clock: None,
        flip_restore: None,
        flip_saved_canvas: (0, 0),
        flip_wake: Instant::now(),
        pending_trim: false,
        was_busy: false,
    };
    let res = event_loop
        .run_app(&mut app)
        .map_err(|e| format!("事件循环异常：{e}"));
    tray::remove();
    res
}
