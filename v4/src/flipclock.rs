//! 翻页时钟：全屏黑底 + 六张圆角数字牌 + 真实上下半页翻转动画。
//!
//! 只在用户主动进入后运行；每秒只为发生变化的位翻页，翻页约 520ms 内按 ~60fps 重绘，
//! 其余时间按下一个整秒边界唤醒，不常驻空转。进入全屏/恢复主窗口由 win.rs 负责。

use std::time::{Duration, Instant};

use crate::anim::Ease;
use crate::render::{pack, Canvas};
use crate::theme::{self, Rgb};

pub const FLIP_MS: f32 = 520.0;
const BG: Rgb = (3, 3, 4);
const DIGIT: Rgb = (226, 228, 233);
const COLON: Rgb = (210, 213, 220);
const ICON: Rgb = (122, 126, 136);
const ICON_HOT: Rgb = (232, 234, 240);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FlipHit {
    Restore,
    Settings,
}

#[derive(Clone, Copy)]
struct FlipState {
    from: u8,
    to: u8,
    start: Instant,
}

/// 低内存牌面缓存：只存 1 份圆角渐变底板（RGBA）+ 10 个数字的 8-bit 灰度字形遮罩，
/// 不再为每个数字各存整张 4 字节像素牌（原 ~6MB → ~2.1MB）。
struct CardTextures {
    w: usize,
    h: usize,
    bg: Vec<u32>,
    alpha: Vec<Vec<u8>>,
}

#[inline]
fn tex_pixel(meta: &CardTextures, digit: u8, idx: usize) -> u32 {
    let a = meta.alpha[digit as usize][idx] as u32;
    let base = meta.bg[idx];
    if a == 0 {
        return base;
    }
    if a >= 255 {
        return pack(DIGIT);
    }
    let inv = 255 - a;
    let br = (base >> 16) & 0xff;
    let bgc = (base >> 8) & 0xff;
    let bb = base & 0xff;
    let r = (br * inv + DIGIT.0 as u32 * a + 127) / 255;
    let g = (bgc * inv + DIGIT.1 as u32 * a + 127) / 255;
    let b = (bb * inv + DIGIT.2 as u32 * a + 127) / 255;
    (r << 16) | (g << 8) | b
}

#[derive(Clone, Copy, Debug)]
pub struct FlipLayout {
    pub s: f32,
    pub cw: i32,
    pub ch: i32,
    pub mid: i32,
    pub top: i32,
    pub xs: [i32; 6],
    pub colons: [(f32, f32); 2],
}

/// 1920×1080 基准等比适配任意显示器：整组六张牌宽 80%，垂直中心约在画面 45% 处（对齐参考图）。
pub fn layout(w: u32, h: u32) -> FlipLayout {
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let s = (wf / 1920.0).min(hf / 1080.0).max(0.04);
    let cw = ((236.0 * s).round() as i32).max(12);
    let ch = ((356.0 * s).round() as i32).max(18);
    let pair_gap = (10.0 * s).round().max(1.0) as i32;
    let colon_gap = (44.0 * s).round().max(2.0) as i32;
    let total = 6.0 * cw as f32 + 3.0 * pair_gap as f32 + 2.0 * colon_gap as f32;
    let start = ((wf - total) / 2.0).round().max(0.0) as i32;
    let top = ((hf * 0.452) - ch as f32 / 2.0).round() as i32;
    let mut xs = [0i32; 6];
    xs[0] = start;
    xs[1] = xs[0] + cw + pair_gap;
    xs[2] = xs[1] + cw + colon_gap;
    xs[3] = xs[2] + cw + pair_gap;
    xs[4] = xs[3] + cw + colon_gap;
    xs[5] = xs[4] + cw + pair_gap;
    let cy = top as f32 + ch as f32 / 2.0;
    let c0 = xs[1] as f32 + cw as f32 + colon_gap as f32 / 2.0;
    let c1 = xs[3] as f32 + cw as f32 + colon_gap as f32 / 2.0;
    FlipLayout { s, cw, ch, mid: ch / 2, top, xs, colons: [(c0, cy), (c1, cy)] }
}

#[derive(Clone)]
struct FlipMetrics {
    w: u32,
    h: u32,
    font_px: f32,
    baseline: f32,
    x_offsets: [f32; 10],
}

pub struct FlipClock {
    digits: [u8; 6],
    flips: [Option<FlipState>; 6],
    hover: Option<FlipHit>,
    textures: Option<CardTextures>,
}

impl FlipClock {
    pub fn new(_now: Instant) -> Self {
        let d = current_digits();
        Self { digits: d, flips: [None; 6], hover: None, textures: None }
    }

    pub fn digits(&self) -> [u8; 6] {
        self.digits
    }

    /// 把当前本地时间同步为目标数字；只为改变的位启动一次翻页（旧→新）。
    pub fn sync_time(&mut self, now: Instant) {
        let d = current_digits();
        self.set_digits(d, now);
    }

    pub fn set_digits(&mut self, d: [u8; 6], now: Instant) {
        for i in 0..6 {
            if d[i] != self.digits[i] {
                self.flips[i] = Some(FlipState { from: self.digits[i], to: d[i], start: now });
                self.digits[i] = d[i];
            }
        }
    }

    /// 还有翻页在进行时返回 true（驱动约 60fps 帧）。
    pub fn animating(&self, now: Instant) -> bool {
        self.flips.iter().any(|f| {
            f.map(|s| now.saturating_duration_since(s.start).as_secs_f32() * 1000.0 < FLIP_MS)
                .unwrap_or(false)
        })
    }

    /// 静止时下一次需要重绘的时刻 = 本地时间下一个整秒 + 3ms（给系统时钟取整留余量）。
    pub fn next_tick(&self) -> Instant {
        let ns = chrono::Local::now().timestamp_subsec_nanos();
        let remain = 1_000_000_000u32.saturating_sub(ns).saturating_add(3_000_000);
        Instant::now() + Duration::from_nanos(remain as u64)
    }

    fn icon_rects(w: u32, h: u32) -> ((f32, f32, f32, f32), (f32, f32, f32, f32)) {
        let s = (w as f32 / 1920.0).min(h as f32 / 1080.0).max(0.04);
        let half = 22.0 * s;
        let cy = h as f32 - 32.0 * s;
        let restore = (w as f32 - 76.0 * s - half, cy - half, half * 2.0, half * 2.0);
        let gear = (w as f32 - 32.0 * s - half, cy - half, half * 2.0, half * 2.0);
        (restore, gear)
    }

    /// 更新悬停态；返回悬停是否改变。
    pub fn hover_at(&mut self, w: u32, h: u32, px: f32, py: f32) -> bool {
        let (r1, r2) = Self::icon_rects(w, h);
        let hit = |r: (f32, f32, f32, f32)| px >= r.0 && px <= r.0 + r.2 && py >= r.1 && py <= r.1 + r.3;
        let next = if hit(r1) { Some(FlipHit::Restore) } else if hit(r2) { Some(FlipHit::Settings) } else { None };
        let changed = next != self.hover;
        self.hover = next;
        changed
    }

    pub fn over_control(&self) -> bool {
        self.hover.is_some()
    }

    pub fn click_at(&mut self, w: u32, h: u32, px: f32, py: f32) -> Option<FlipHit> {
        let (r1, r2) = Self::icon_rects(w, h);
        let hit = |r: (f32, f32, f32, f32)| px >= r.0 && px <= r.0 + r.2 && py >= r.1 && py <= r.1 + r.3;
        if hit(r1) { Some(FlipHit::Restore) } else if hit(r2) { Some(FlipHit::Settings) } else { None }
    }

    fn ensure_textures(&mut self, cw: usize, ch: usize) {
        if self.textures.as_ref().map(|t| t.w == cw && t.h == ch).unwrap_or(false) {
            return;
        }
        self.textures = Some(build_textures(cw as u32, ch as u32));
    }

    /// 翻页时钟是功能：任何界面动效偏好下都完整绘制/播放翻页。
    pub fn draw(&mut self, canvas: &mut Canvas, now: Instant) {
        let w = canvas.w;
        let h = canvas.h;
        let l = layout(w, h);
        canvas.clear(BG);
        let (cw, ch, mid) = (l.cw, l.ch, l.mid);
        let seam = (3.0 * l.s).round().max(1.0) as i32;
        self.ensure_textures(l.cw as usize, l.ch as usize);
        for i in 0..6 {
            let x = l.xs[i];
            let y = l.top;
            let mut flipping = false;
            if let Some(fs) = self.flips[i] {
                let p = (now.saturating_duration_since(fs.start).as_secs_f32() * 1000.0 / FLIP_MS).clamp(0.0, 1.0);
                if p < 1.0 {
                    flipping = true;
                    let tex = self.textures.as_ref().unwrap();
                    draw_flip_card(canvas, tex, x, y, ch, mid, fs.from, fs.to, p);
                } else {
                    self.flips[i] = None;
                }
            }
            if !flipping {
                let tex = self.textures.as_ref().unwrap();
                blit_rows(canvas, self.digits[i], tex, x, y, 0, ch as usize, 1.0);
            }
            canvas.fill_rect(x, y + mid - seam / 2, cw, seam, (4, 4, 5));
        }
        let dr = (5.4 * l.s).max(1.6);
        let off = (17.0 * l.s).max(4.0);
        for (cx, cy) in l.colons {
            canvas.dot(cx, cy - off, dr, COLON);
            canvas.dot(cx, cy + off, dr, COLON);
        }
        let (r1, r2) = Self::icon_rects(w, h);
        let s = l.s;
        for (hit, rect) in [(FlipHit::Restore, r1), (FlipHit::Settings, r2)] {
            let hot = self.hover == Some(hit);
            let cx = rect.0 + rect.2 / 2.0;
            let cy = rect.1 + rect.3 / 2.0;
            if hot {
                canvas.dot(cx, cy, 18.0 * s, (26, 27, 32));
            }
            let col = if hot { ICON_HOT } else { ICON };
            match hit {
                FlipHit::Restore => draw_restore_icon(canvas, cx, cy, 11.5 * s, 2.4 * s, col),
                FlipHit::Settings => draw_gear_icon(canvas, cx, cy, 10.5 * s, col, BG),
            }
        }
    }
}

fn current_digits() -> [u8; 6] {
    use chrono::Timelike;
    let now = chrono::Local::now();
    [
        (now.hour() / 10) as u8,
        (now.hour() % 10) as u8,
        (now.minute() / 10) as u8,
        (now.minute() % 10) as u8,
        (now.second() / 10) as u8,
        (now.second() % 10) as u8,
    ]
}

/// 计算直绘模式所需度量：字号/基线 + 每个数字按真实墨迹包围盒求出的水平偏移。
fn build_metrics(cw: u32, ch: u32) -> FlipMetrics {
    let w = cw as usize;
    let h = ch as usize;
    let target_h = ch as f32 * 0.66;
    let probe_px = ch as f32 * 0.95;
    let probe_base = ch as f32 * 0.82;
    let mut probe = Canvas::new(cw, ch);
    probe.clear((0, 0, 0));
    probe.text_flip("0", probe_px, 0.0, probe_base, (255, 255, 255));
    let ps = probe.pixels_snapshot();
    let mut miny = h;
    let mut maxy = 0usize;
    for y in 0..h {
        for x in 0..w {
            if ((ps[y * w + x] >> 16) & 0xff) > 32 {
                if y < miny { miny = y; }
                if y > maxy { maxy = y; }
            }
            let _ = x;
        }
    }
    let glyph_h = (maxy.saturating_sub(miny) + 1).max(1) as f32;
    let scale = target_h / glyph_h;
    let font_px = (probe_px * scale).max(8.0);
    let mid_probe = (miny + maxy) as f32 * 0.5;
    let desired_center = ch as f32 * 0.475;
    let baseline = desired_center - (mid_probe - probe_base) * scale;
    let mut x_offsets = [0.0f32; 10];
    for d in 0..10u8 {
        let text = d.to_string();
        probe.clear((0, 0, 0));
        probe.text_flip(&text, font_px, 0.0, baseline, (255, 255, 255));
        let scan = probe.pixels_snapshot();
        let mut minx = w;
        let mut maxx = 0usize;
        for y in 0..h {
            for x in 0..w {
                if ((scan[y * w + x] >> 16) & 0xff) > 32 {
                    if x < minx { minx = x; }
                    if x > maxx { maxx = x; }
                }
            }
        }
        let (gx0, gx1) = if minx <= maxx { (minx, maxx) } else { (0, w.saturating_sub(1)) };
        let ink_w = (gx1 - gx0 + 1) as f32;
        x_offsets[d as usize] = ((w as f32 - ink_w) * 0.5 - gx0 as f32).round();
    }
    FlipMetrics { w: cw, h: ch, font_px, baseline, x_offsets }
}

fn build_textures(cw: u32, ch: u32) -> CardTextures {
    let w = cw as usize;
    let h = ch as usize;
    let n = w * h;
    let radius = (24.0 * w as f32 / 236.0).clamp(3.0, (h as f32 * 0.5).min(40.0));
    let mut mask_canvas = Canvas::new(cw, ch);
    mask_canvas.clear((0, 0, 0));
    mask_canvas.round_rect(0.0, 0.0, w as f32, h as f32, radius, (255, 255, 255));
    let mask = mask_canvas.pixels_snapshot();
    let top_c = (33u8, 33u8, 37u8);
    let bot_c = (22u8, 22u8, 25u8);
    let mut bg = vec![0u32; n];
    for y in 0..h {
        let t = y as f32 / h.saturating_sub(1).max(1) as f32;
        let base = theme::mix(top_c, bot_c, t);
        for x in 0..w {
            let i = y * w + x;
            let cov = ((mask[i] >> 16) & 0xff) as f32 / 255.0;
            bg[i] = pack(theme::mix((0, 0, 0), base, cov));
        }
    }
    let target_h = ch as f32 * 0.66;
    let probe_px = ch as f32 * 0.95;
    let probe_base = ch as f32 * 0.82;
    let mut probe = Canvas::new(cw, ch);
    probe.clear((0, 0, 0));
    probe.text_flip("0", probe_px, 0.0, probe_base, (255, 255, 255));
    let ps = probe.pixels_snapshot();
    let mut miny = h;
    let mut maxy = 0usize;
    for y in 0..h {
        for x in 0..w {
            if ((ps[y * w + x] >> 16) & 0xff) > 32 {
                if y < miny { miny = y; }
                if y > maxy { maxy = y; }
            }
            let _ = x;
        }
    }
    let glyph_h = (maxy.saturating_sub(miny) + 1).max(1) as f32;
    let scale = target_h / glyph_h;
    let font_px = (probe_px * scale).max(8.0);
    let mid_probe = (miny + maxy) as f32 * 0.5;
    let desired_center = ch as f32 * 0.475;
    let baseline = desired_center - (mid_probe - probe_base) * scale;
    let mut alpha: Vec<Vec<u8>> = Vec::with_capacity(10);
    for d in 0..10u8 {
        let text = d.to_string();
        // 按每个数字真实墨迹包围盒居中，而不是按含左右留白的字宽：像 "1" 这种窄字不会偏左。
        probe.clear((0, 0, 0));
        probe.text_flip(&text, font_px, 0.0, baseline, (255, 255, 255));
        let scan = probe.pixels_snapshot();
        let mut minx = w;
        let mut maxx = 0usize;
        for y in 0..h {
            for x in 0..w {
                if ((scan[y * w + x] >> 16) & 0xff) > 32 {
                    if x < minx { minx = x; }
                    if x > maxx { maxx = x; }
                }
            }
        }
        let (gx0, gx1) = if minx <= maxx { (minx, maxx) } else { (0, w.saturating_sub(1)) };
        let ink_w = (gx1 - gx0 + 1) as f32;
        let x = ((w as f32 - ink_w) * 0.5 - gx0 as f32).round();
        probe.clear((0, 0, 0));
        probe.text_flip(&text, font_px, x, baseline, (255, 255, 255));
        let scan = probe.pixels_snapshot();
        let mut mask = vec![0u8; n];
        for i in 0..n {
            mask[i] = ((scan[i] >> 16) & 0xff) as u8;
        }
        alpha.push(mask);
    }
    CardTextures { w, h, bg, alpha }
}

#[inline]
fn shade_px(p: u32, shade: f32) -> u32 {
    if (shade - 1.0).abs() < 0.002 {
        return p;
    }
    let k = shade.clamp(0.0, 1.0);
    let r = (((p >> 16) & 0xff) as f32 * k).round().clamp(0.0, 255.0) as u32;
    let g = (((p >> 8) & 0xff) as f32 * k).round().clamp(0.0, 255.0) as u32;
    let b = ((p & 0xff) as f32 * k).round().clamp(0.0, 255.0) as u32;
    (r << 16) | (g << 8) | b
}

#[allow(clippy::too_many_arguments)]
fn blit_rows(canvas: &mut Canvas, digit: u8, meta: &CardTextures, dx: i32, dy: i32, src_y0: usize, src_y1: usize, shade: f32) {
    let tw = meta.w;
    let th = meta.h;
    let dw = canvas.w as i32;
    let dh = canvas.h as i32;
    if tw == 0 || th == 0 || src_y1 <= src_y0 || dx >= dw || dy >= dh || dx + tw as i32 <= 0 || dy + (src_y1 - src_y0) as i32 <= 0 {
        return;
    }
    let x0 = (-dx).max(0) as usize;
    let x1 = (tw as i32).min(dw - dx).max(0) as usize;
    if x0 >= x1 {
        return;
    }
    let dst_w = dw as usize;
    let buf = canvas.pixels_mut();
    for r in 0..(src_y1 - src_y0) {
        let y = dy + r as i32;
        if y < 0 || y >= dh {
            continue;
        }
        let sy = src_y0 + r;
        if sy >= th {
            break;
        }
        let dst_row = y as usize * dst_w + x0 + dx.max(0) as usize;
        let src_row = sy * tw + x0;
        for c in 0..(x1 - x0) {
            buf[dst_row + c] = shade_px(tex_pixel(meta, digit, src_row + c), shade);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn blit_rows_vscaled(canvas: &mut Canvas, digit: u8, meta: &CardTextures, dx: i32, dest_y_start: f32, dest_h: f32, src_y0: f32, src_y1: f32, shade: f32) {
    if dest_h <= 0.05 {
        return;
    }
    let tw = meta.w;
    let th = meta.h;
    let dw = canvas.w as i32;
    let dh = canvas.h as i32;
    if tw == 0 || th == 0 || dx >= dw || dx + tw as i32 <= 0 {
        return;
    }
    let x0 = (-dx).max(0) as usize;
    let x1 = (tw as i32).min(dw - dx).max(0) as usize;
    if x0 >= x1 {
        return;
    }
    let y_start = (dest_y_start.floor() as i32).max(0);
    let y_end = ((dest_y_start + dest_h).ceil() as i32).min(dh - 1);
    let dst_w = dw as usize;
    let buf = canvas.pixels_mut();
    for y in y_start..=y_end {
        let v = (y as f32 + 0.5 - dest_y_start) / dest_h;
        if !(0.0..1.0).contains(&v) {
            continue;
        }
        let sy = (src_y0 + v * (src_y1 - src_y0)).floor().clamp(0.0, (th - 1) as f32) as usize;
        let dst_row = y as usize * dst_w + x0 + dx.max(0) as usize;
        let src_row = sy * tw + x0;
        for c in 0..(x1 - x0) {
            buf[dst_row + c] = shade_px(tex_pixel(meta, digit, src_row + c), shade);
        }
    }
}

/// 单张牌的一次翻页：静止层=新数字上半 + 旧数字下半；旧上半向下折（0~45%），新下半随后落下展开（45%~100%）。
#[allow(clippy::too_many_arguments)]
fn draw_flip_card(canvas: &mut Canvas, tex: &CardTextures, x: i32, y: i32, ch: i32, mid: i32, from: u8, to: u8, p: f32) {
    let top_h = mid as f32;
    let bottom_h = (ch - mid) as f32;
    blit_rows(canvas, to, tex, x, y, 0, mid as usize, 1.0);
    blit_rows(canvas, from, tex, x, y + mid, mid as usize, ch as usize, 1.0);
    let split = 0.45;
    if p < split {
        let q = (p / split).clamp(0.0, 1.0);
        let ang = q * std::f32::consts::FRAC_PI_2;
        let cur_h = top_h * ang.cos();
        let shade = 1.0 - 0.46 * q;
        let dest_top = y as f32 + mid as f32 - cur_h;
        blit_rows_vscaled(canvas, from, tex, x, dest_top, cur_h, 0.0, mid as f32, shade);
    } else {
        let q = ((p - split) / (1.0 - split)).clamp(0.0, 1.0);
        let k = Ease::OutCubic.apply(q);
        let ang = (1.0 - k) * std::f32::consts::FRAC_PI_2;
        let cur_h = bottom_h * ang.cos();
        let shade = 0.58 + 0.42 * q;
        let dest_top = y as f32 + mid as f32;
        blit_rows_vscaled(canvas, to, tex, x, dest_top, cur_h, mid as f32, ch as f32, shade);
    }
}

fn draw_restore_icon(c: &mut Canvas, cx: f32, cy: f32, r: f32, w: f32, col: Rgb) {
    let l = r * 0.62;
    let (x0, x1, y0, y1) = (cx - r, cx + r, cy - r, cy + r);
    c.line(x0, y0, x0 + l, y0, w, col);
    c.line(x0, y0, x0, y0 + l, w, col);
    c.line(x1, y0, x1 - l, y0, w, col);
    c.line(x1, y0, x1, y0 + l, w, col);
    c.line(x0, y1, x0 + l, y1, w, col);
    c.line(x0, y1, x0, y1 - l, w, col);
    c.line(x1, y1, x1 - l, y1, w, col);
    c.line(x1, y1, x1, y1 - l, w, col);
}

fn draw_gear_icon(c: &mut Canvas, cx: f32, cy: f32, r: f32, col: Rgb, bg: Rgb) {
    let teeth = 8;
    for i in 0..teeth {
        let a = i as f32 / teeth as f32 * std::f32::consts::TAU;
        let (sa, ca) = a.sin_cos();
        c.line(cx + sa * r * 0.72, cy - ca * r * 0.72, cx + sa * r * 1.15, cy - ca * r * 1.15, r * 0.34, col);
    }
    c.dot(cx, cy, r * 0.82, col);
    c.dot(cx, cy, r * 0.44, bg);
    c.dot(cx, cy, r * 0.17, col);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_matches_reference_1920_proportions_and_scales_down() {
        let l = layout(1920, 1080);
        assert_eq!((l.cw, l.ch), (236, 356));
        assert_eq!(l.mid, 178);
        assert_eq!(l.top, 310);
        assert_eq!(l.xs, [193, 439, 719, 965, 1245, 1491]);
        assert!((l.colons[0].0 - 697.0).abs() < 0.01);
        let small = layout(960, 540);
        assert_eq!((small.cw, small.ch), (118, 178));
        assert!(small.xs[0] >= 0 && small.xs[5] + small.cw <= 960);
    }

    #[test]
    fn only_changed_digits_flip_and_animation_expires() {
        let t = Instant::now();
        let mut fc = FlipClock {
            digits: [0, 9, 5, 9, 5, 9],
            flips: [None; 6],
            hover: None,
            textures: None,
        };
        fc.set_digits([0, 9, 5, 9, 5, 9], t + Duration::from_millis(10));
        assert!(!fc.animating(t + Duration::from_millis(20)));
        fc.set_digits([1, 0, 0, 0, 0, 0], t + Duration::from_millis(20));
        for i in 0..6 {
            let f = fc.flips[i].expect("digit should flip");
            assert_eq!(f.from, [0, 9, 5, 9, 5, 9][i]);
            assert_eq!(f.to, [1, 0, 0, 0, 0, 0][i]);
        }
        assert!(fc.animating(t + Duration::from_millis(30)));
        assert!(fc.animating(t + Duration::from_millis(539)));
        assert!(!fc.animating(t + Duration::from_millis(541)));
        let t2 = t + Duration::from_secs(2);
        fc.flips = [None; 6];
        fc.set_digits([1, 0, 0, 0, 0, 1], t2);
        assert!(fc.flips[5].is_some());
        assert!((0..5).all(|i| fc.flips[i].is_none()));
    }

    #[test]
    fn hit_test_finds_bottom_right_icons_at_any_scale() {
        let mut fc = FlipClock::new(Instant::now());
        for (w, h) in [(1920u32, 1080u32), (1366, 768)] {
            let (r1, r2) = FlipClock::icon_rects(w, h);
            assert_eq!(fc.click_at(w, h, r1.0 + r1.2 / 2.0, r1.1 + r1.3 / 2.0), Some(FlipHit::Restore));
            assert_eq!(fc.click_at(w, h, r2.0 + r2.2 / 2.0, r2.1 + r2.3 / 2.0), Some(FlipHit::Settings));
            assert_eq!(fc.click_at(w, h, 10.0, 10.0), None);
        }
        let _ = fc.hover_at(1920, 1080, 100.0, 100.0);
    }

    #[test]
    fn renders_dark_canvas_with_lit_digits_and_no_panic_mid_flip() {
        let t = Instant::now();
        let mut fc = FlipClock {
            digits: [2, 0, 3, 4, 0, 5],
            flips: [None; 6],
            hover: None,
            textures: None,
        };
        let mut canvas = Canvas::new(960, 540);
        fc.draw(&mut canvas, t);
        let px = canvas.pixels_snapshot();
        let bright = px.iter().filter(|p| (((**p >> 16) & 0xff) as u32) > 150).count();
        assert!(bright > 1000, "digits should draw bright pixels, got {bright}");
        assert_eq!(px[0], pack(BG), "background pixel stays black");
        fc.set_digits([2, 0, 3, 4, 0, 6], t);
        fc.draw(&mut canvas, t + Duration::from_millis(40));
        let mid = canvas.pixels_snapshot();
        fc.draw(&mut canvas, t + Duration::from_millis(280));
        let late = canvas.pixels_snapshot();
        assert_ne!(mid, late);
        fc.draw(&mut canvas, t + Duration::from_millis(FLIP_MS as u64 + 1));
        assert!(!fc.animating(t + Duration::from_millis(FLIP_MS as u64 + 1)));
        let _ = fc.digits();
    }

    #[test]
    fn digit_textures_center_real_ink_even_for_narrow_one() {
        let t = build_textures(118, 178);
        assert_eq!(t.alpha.len(), 10);
        assert_eq!(t.bg.len(), t.w * t.h);
        for d in [0usize, 1, 4, 7, 8] {
            let mut minx = t.w;
            let mut maxx = 0usize;
            for y in 0..t.h {
                for x in 0..t.w {
                    let px = tex_pixel(&t, d as u8, y * t.w + x);
                    if ((px >> 16) & 0xff) > 120 {
                        minx = minx.min(x);
                        maxx = maxx.max(x);
                    }
                }
            }
            assert!(minx <= maxx, "digit {d} rendered no ink");
            let center = (minx + maxx) as f32 * 0.5;
            let card_center = (t.w as f32 - 1.0) * 0.5;
            assert!((center - card_center).abs() <= 2.0, "digit {d} ink center {center} vs card {card_center}");
        }
    }
}
