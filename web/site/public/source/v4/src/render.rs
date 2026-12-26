//! 绘制层：一块 32bpp GDI DIB 作为唯一画布。
//!
//! 分工（这是和上一版最大的区别）：
//! - **文字**：交给 GDI/ClearType（SetTextColor + TA_BASELINE + TextOutW），
//!   和 v3 的 Tk 在 Windows 上是同一个渲染器，字重、字距、抗锯齿都由系统负责
//! - **形状**：自己在位图上按有符号距离场画，圆角/圆点/进度条是真抗锯齿
//!   （GDI 的 RoundRect/Ellipse 没有抗锯齿，所以不用它们）
//!
//! 内存：整块画布 900×680×4 = 2.45 MB，没有第二份副本；无 GL、无纹理、无字形缓存。

use std::collections::HashMap;

use windows::core::w;
use windows::Win32::Foundation::{HWND, COLORREF};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject,
    GetDC, GetTextExtentPoint32W, IntersectClipRect, ReleaseDC, RestoreDC, SaveDC, SelectObject,
    SetBkMode, SetStretchBltMode, SetTextAlign, SetTextColor, StretchBlt, TextOutW, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    HALFTONE,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS,
    FONT_QUALITY, HDC, HFONT, HGDIOBJ, OUT_DEFAULT_PRECIS, PROOF_QUALITY, SRCCOPY, TA_BASELINE,
    TA_LEFT, TRANSPARENT,
};
use windows::Win32::Foundation::SIZE;

use crate::anim::Ease;
use crate::theme::Rgb;

/// 画布字体族：常规雅黑 UI / Light（大号数字）/ Consolas 等宽（数字列、路径）。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Regular = 0,
    Light = 1,
    Mono = 2,
    /// 翻页时钟的大号数字（Segoe UI 中等字重，灰度抗锯齿，避免深底 ClearType 彩边）
    Flip = 3,
}

/// 数字滚轮时长：单列滚动 760ms，从右向左每列错开 60ms（最多 240ms），总时长 1000ms。
pub const COUNTER_BASE_MS: f32 = 760.0;
pub const COUNTER_STAGGER_MS: f32 = 60.0;
pub const COUNTER_MAX_DELAY_MS: f32 = 240.0;
pub const COUNTER_TOTAL_MS: f32 = COUNTER_BASE_MS + COUNTER_MAX_DELAY_MS;

pub struct Canvas {
    mem: HDC,
    dib: windows::Win32::Graphics::Gdi::HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    pub w: u32,
    pub h: u32,
    fonts: HashMap<u32, HFONT>,
    cur: Option<u32>,
}

// 画布只在一个线程里用，裸指针不跨线程
impl Canvas {
    pub fn new(w: u32, h: u32) -> Self {
        unsafe {
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            let _ = ReleaseDC(None, screen);

            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w as i32;
            bmi.bmiHeader.biHeight = -(h as i32); // 自上而下
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB.0;

            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let dib = CreateDIBSection(Some(mem), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                .expect("CreateDIBSection 失败");
            let old = SelectObject(mem, dib.into());
            let _ = SetBkMode(mem, TRANSPARENT);
            let _ = SetTextAlign(mem, TA_LEFT | TA_BASELINE);

            Self {
                mem,
                dib,
                old,
                bits: bits as *mut u8,
                w,
                h,
                fonts: HashMap::new(),
                cur: None,
            }
        }
    }

    #[inline]
    fn pixels(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits as *mut u32, (self.w * self.h) as usize) }
    }

    /// 复制一份像素（无窗口自检导出用；也用于界面切换前的旧帧快照）
    pub fn pixels_snapshot(&mut self) -> Vec<u32> {
        self.pixels().to_vec()
    }

    /// 翻页时钟离屏贴图用：直接访问本画布的 BGRA/ARGB 像素缓冲（pack 格式 r<<16|g<<8|b）。
    pub(crate) fn pixels_mut(&mut self) -> &mut [u32] {
        self.pixels()
    }

    pub(crate) fn copy_pixels_from(&mut self, src: &[u32]) {
        let buf = self.pixels();
        if src.len() == buf.len() {
            buf.copy_from_slice(src);
        }
    }

    /// 把之前捕获的整帧按 `old_weight` 与当前新帧线性交叉淡化：0=全新帧，1=完全旧帧。
    /// 只在主题/弹层/下拉/历史切换时短暂执行（≤180ms），不用于持续动画；长度不匹配直接忽略。
    pub fn blend_from_snapshot(&mut self, old: &[u32], old_weight: f32) {
        let total = (self.w * self.h) as usize;
        if old.len() != total {
            return;
        }
        let w = (old_weight.clamp(0.0, 1.0) * 256.0).round() as u32;
        if w == 0 {
            return;
        }
        let buf = self.pixels();
        if w >= 256 {
            buf.copy_from_slice(old);
            return;
        }
        let nw = 256 - w;
        for (dst, &src) in buf.iter_mut().zip(old.iter()) {
            let r = ((((src >> 16) & 0xff) * w + (((*dst >> 16) & 0xff) * nw)) >> 8) & 0xff;
            let g = ((((src >> 8) & 0xff) * w + (((*dst >> 8) & 0xff) * nw)) >> 8) & 0xff;
            let b = (((src & 0xff) * w + ((*dst & 0xff) * nw)) >> 8) & 0xff;
            *dst = (r << 16) | (g << 8) | b;
        }
    }

    /// 主题切换光幕：新帧已画好，边界从左扫到右；边界右侧仍显示旧帧（羽化过渡），
    /// 并在边界叠一条柔和的品牌色扫描光带。edge_x 为物理像素，glow_width/glow_strength 为 0 时只做硬切/羽化。
    /// 只在低频主题切换的约 420ms 内执行；旧帧长度不匹配直接忽略。
    pub fn wipe_from_snapshot(
        &mut self,
        old: &[u32],
        edge_x: f32,
        feather: f32,
        glow: Rgb,
        glow_strength: f32,
        glow_width: f32,
    ) {
        let w = self.w as usize;
        let h = self.h as usize;
        let total = w * h;
        if w == 0 || h == 0 || old.len() != total {
            return;
        }
        let feather = feather.max(0.0001);
        let glow_width = glow_width.max(0.0001);
        let (gr, gg, gb) = (glow.0 as i32, glow.1 as i32, glow.2 as i32);
        let gs = (glow_strength.clamp(0.0, 1.0) * 256.0) as i32;
        let buf = self.pixels();
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let i = row + x;
                let d = x as f32 - edge_x;
                if d >= feather {
                    buf[i] = old[i];
                } else if d > 0.0 {
                    let ow = ((d / feather) * 256.0).round() as i32;
                    let nw = 256 - ow;
                    let dst = buf[i];
                    let src = old[i];
                    let sr = ((src >> 16) & 0xff) as i32;
                    let dr = ((dst >> 16) & 0xff) as i32;
                    let sg = ((src >> 8) & 0xff) as i32;
                    let dg = ((dst >> 8) & 0xff) as i32;
                    let sb = (src & 0xff) as i32;
                    let db = (dst & 0xff) as i32;
                    let r = ((sr * ow + dr * nw) >> 8) & 0xff;
                    let g = ((sg * ow + dg * nw) >> 8) & 0xff;
                    let b = ((sb * ow + db * nw) >> 8) & 0xff;
                    buf[i] = ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
                }
                let gd = d.abs();
                if gd < glow_width && gs > 0 {
                    let g = 1.0 - gd / glow_width;
                    let a = ((g * g) * gs as f32).round() as i32;
                    if a > 1 {
                        let a = a.min(256);
                        let ia = 256 - a;
                        let p = buf[i];
                        let pr = ((p >> 16) & 0xff) as i32;
                        let pg = ((p >> 8) & 0xff) as i32;
                        let pb = (p & 0xff) as i32;
                        let r = ((pr * ia + gr * a) >> 8).clamp(0, 255) as u32;
                        let gg2 = ((pg * ia + gg * a) >> 8).clamp(0, 255) as u32;
                        let b = ((pb * ia + gb * a) >> 8).clamp(0, 255) as u32;
                        buf[i] = (r << 16) | (gg2 << 8) | b;
                    }
                }
            }
        }
    }

    pub fn clear(&mut self, color: Rgb) {
        let px = pack(color);
        self.pixels().fill(px);
    }

    #[inline]
    fn blend_at(buf: &mut [u32], w: u32, x: i32, y: i32, cov: u8, color: Rgb) {
        if cov == 0 || x < 0 || y < 0 || x >= w as i32 {
            return;
        }
        let i = y as usize * w as usize + x as usize;
        if i >= buf.len() {
            return;
        }
        let a = cov as u32;
        let ia = 255 - a;
        let dst = buf[i];
        let r = ((color.0 as u32 * a + ((dst >> 16) & 0xFF) * ia) / 255) & 0xFF;
        let g = ((color.1 as u32 * a + ((dst >> 8) & 0xFF) * ia) / 255) & 0xFF;
        let b = ((color.2 as u32 * a + (dst & 0xFF) * ia) / 255) & 0xFF;
        buf[i] = (r << 16) | (g << 8) | b;
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Rgb) {
        let px = pack(color);
        let (cw, ch) = (self.w as i32, self.h as i32);
        let buf = self.pixels();
        for row in y..(y + h) {
            if row < 0 || row >= ch {
                continue;
            }
            let from = x.max(0);
            let to = (x + w).min(cw);
            if from >= to {
                continue;
            }
            let base = row as usize * cw as usize;
            buf[base + from as usize..base + to as usize].fill(px);
        }
    }

    /// blit 32bpp BGRA icon with alpha blending (nearest neighbour scale).
    pub fn blit_bgra(&mut self, x: i32, y: i32, size: i32, src_w: u32, src: &[u8]) {
        if size <= 0 || src_w == 0 || src.len() < (src_w as usize * src_w as usize * 4) {
            return;
        }
        let (cw, ch) = (self.w as i32, self.h as i32);
        let cw8 = self.w as usize;
        let buf = self.pixels();
        let sw = src_w as i32;
        for dy in 0..size {
            let py = y + dy;
            if py < 0 || py >= ch {
                continue;
            }
            let sy = (dy as i64 * sw as i64 / size as i64) as usize;
            for dx in 0..size {
                let px = x + dx;
                if px < 0 || px >= cw {
                    continue;
                }
                let sx = (dx as i64 * sw as i64 / size as i64) as usize;
                let o = (sy * sw as usize + sx) * 4;
                let a = src[o + 3] as u32;
                if a == 0 {
                    continue;
                }
                let b = src[o] as u32;
                let g = src[o + 1] as u32;
                let r = src[o + 2] as u32;
                let i = py as usize * cw8 + px as usize;
                if a >= 255 {
                    buf[i] = (r << 16) | (g << 8) | b;
                } else {
                    let ia = 255 - a;
                    let dst = buf[i];
                    let rr = ((r * a + ((dst >> 16) & 0xFF) * ia) / 255) & 0xFF;
                    let gg = ((g * a + ((dst >> 8) & 0xFF) * ia) / 255) & 0xFF;
                    let bb = ((b * a + (dst & 0xFF) * ia) / 255) & 0xFF;
                    buf[i] = (rr << 16) | (gg << 8) | bb;
                }
            }
        }
    }

    /// 一次光栅化整张环形饼图：`sectors` 为 (起始角, 扫过角, 颜色)，角度为弧度、y 轴向下。
    ///
    /// 关键点：不能逐个扇区各自 alpha 叠画。窄到 1–3px 的小扇区在边界处会被后画的扇区
    /// 反复半透明覆盖，边缘出现锯齿/重影，内圈处更会糊成叠片。这里每个像素做 4×4 子采样，
    /// 所有扇区共享同一组样本：样本按角度归属唯一扇区，像素内多颜色取平均、再按覆盖率
    /// 与底色混合。径向/角向边界、相邻不同灰度均为解析级抗锯齿且不会互相污染。
    pub fn pie_donut(&mut self, cx: f32, cy: f32, r_in: f32, r_out: f32, sectors: &[(f32, f32, Rgb)]) {
        if sectors.is_empty() || r_out <= r_in.max(0.0) {
            return;
        }
        let x0 = ((cx - r_out - 1.0).floor() as i32).max(0);
        let x1 = ((cx + r_out + 1.0).ceil() as i32).min(self.w as i32 - 1);
        let y0 = ((cy - r_out - 1.0).floor() as i32).max(0);
        let y1 = ((cy + r_out + 1.0).ceil() as i32).min(self.h as i32 - 1);
        if x0 > x1 || y0 > y1 {
            return;
        }
        const N: usize = 4;
        const TAU: f32 = std::f32::consts::TAU;
        let r_in = r_in.max(0.0);
        let cw = self.w;
        let buf = self.pixels();
        for py in y0..=y1 {
            for px in x0..=x1 {
                let mut acc_r = 0u32;
                let mut acc_g = 0u32;
                let mut acc_b = 0u32;
                let mut covered = 0u32;
                for sy in 0..N {
                    let fy = py as f32 + (sy as f32 + 0.5) / N as f32;
                    let dy = fy - cy;
                    for sx in 0..N {
                        let fx = px as f32 + (sx as f32 + 0.5) / N as f32;
                        let dx = fx - cx;
                        let d2 = dx * dx + dy * dy;
                        if d2 < r_in * r_in || d2 > r_out * r_out {
                            continue;
                        }
                        let ang = dy.atan2(dx);
                        for &(a0, sweep, color) in sectors {
                            if sweep <= 0.0 {
                                continue;
                            }
                            let rel = (ang - a0).rem_euclid(TAU);
                            if rel < sweep || (sweep >= TAU - 0.0005) {
                                acc_r += color.0 as u32;
                                acc_g += color.1 as u32;
                                acc_b += color.2 as u32;
                                covered += 1;
                                break;
                            }
                        }
                    }
                }
                if covered == 0 {
                    continue;
                }
                let avg = (
                    (acc_r / covered) as u8,
                    (acc_g / covered) as u8,
                    (acc_b / covered) as u8,
                );
                let alpha = ((covered * 255 + (N * N / 2) as u32) / (N * N) as u32) as u8;
                Self::blend_at(buf, cw, px, py, alpha, avg);
            }
        }
    }

    pub fn hline(&mut self, x: i32, y: i32, w: i32, color: Rgb) {
        self.fill_rect(x, y, w, 1, color);
    }

    pub fn round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Rgb) {
        let r = radius.max(0.0).min(w / 2.0).min(h / 2.0);
        let cx = x + w / 2.0;
        let cy = y + h / 2.0;
        let (hx, hy) = (w / 2.0, h / 2.0);
        let (x0, y0) = (x.floor() as i32, y.floor() as i32);
        let (x1, y1) = ((x + w).ceil() as i32, (y + h).ceil() as i32);
        let cw = self.w;
        let ch = self.h as i32;
        let buf = self.pixels();
        for py in y0..y1 {
            if py < 0 || py >= ch {
                continue;
            }
            for px in x0..x1 {
                let qx = (px as f32 + 0.5 - cx).abs() - (hx - r);
                let qy = (py as f32 + 0.5 - cy).abs() - (hy - r);
                let outside = qx.max(0.0).hypot(qy.max(0.0));
                let d = outside + qx.max(qy).min(0.0) - r;
                let cov = ((0.5 - d).clamp(0.0, 1.0) * 255.0) as u8;
                Self::blend_at(buf, cw, px, py, cov, color);
            }
        }
    }


    /// 圆角矩形内描边：沿形状内缘画 `thickness` 像素的抗锯齿边线。
    /// 只混合边线覆盖的像素，不覆盖控件内部背景/悬停色。
    #[allow(clippy::too_many_arguments)]
    pub fn round_rect_stroke(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        thickness: f32,
        color: Rgb,
    ) {
        let thick = thickness.max(0.0);
        if thick <= 0.0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = radius.max(0.0).min(w / 2.0).min(h / 2.0);
        let cx = x + w / 2.0;
        let cy = y + h / 2.0;
        let (hx, hy) = (w / 2.0, h / 2.0);
        let (x0, y0) = (x.floor() as i32, y.floor() as i32);
        let (x1, y1) = ((x + w).ceil() as i32, (y + h).ceil() as i32);
        let cw = self.w;
        let ch = self.h as i32;
        let buf = self.pixels();
        for py in y0..y1 {
            if py < 0 || py >= ch {
                continue;
            }
            for px in x0..x1 {
                let qx = (px as f32 + 0.5 - cx).abs() - (hx - r);
                let qy = (py as f32 + 0.5 - cy).abs() - (hy - r);
                let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
                // 内缘带 d∈[-thick, 0]：分别算「整个形状内」与「再往里 thick 的核」覆盖差
                let inner = (0.5 - d).clamp(0.0, 1.0);
                let core = (0.5 - (d + thick)).clamp(0.0, 1.0);
                let cov = (inner - core).clamp(0.0, 1.0);
                let a = (cov * 255.0).round() as u8;
                if a > 0 {
                    Self::blend_at(buf, cw, px, py, a, color);
                }
            }
        }
    }

    /// 键盘 focus-visible 焦点环：在控件圆角矩形外侧偏移 2px 画 2px 描边，
    /// 用距离场做抗锯齿并按 alpha 与现有像素混合（不破坏控件本体的颜色）。
    pub fn focus_ring(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        color: Rgb,
        alpha: f32,
        k: f32,
    ) {
        let a = alpha.clamp(0.0, 1.0);
        if a <= 0.002 {
            return;
        }
        let r = radius.max(0.0).min(w / 2.0).min(h / 2.0);
        let cx = x + w / 2.0;
        let cy = y + h / 2.0;
        let (hx, hy) = (w / 2.0, h / 2.0);
        let off = 2.0 * k;
        let thick = 2.0 * k;
        let pad = off + thick + 1.5;
        let (x0, y0) = ((x - pad).floor() as i32, (y - pad).floor() as i32);
        let (x1, y1) = ((x + w + pad).ceil() as i32, (y + h + pad).ceil() as i32);
        let cw = self.w;
        let ch = self.h as i32;
        let buf = self.pixels();
        for py in y0..y1 {
            if py < 0 || py >= ch {
                continue;
            }
            for px in x0..x1 {
                let qx = (px as f32 + 0.5 - cx).abs() - (hx - r);
                let qy = (py as f32 + 0.5 - cy).abs() - (hy - r);
                let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
                // 只在 [off, off + thick] 的带状区域覆盖，边缘抗锯齿
                let cov = ((d - off + 0.5).clamp(0.0, 1.0))
                    * (((off + thick) - d + 0.5).clamp(0.0, 1.0));
                let cov = (cov * a * 255.0).clamp(0.0, 255.0) as u8;
                Self::blend_at(buf, cw, px, py, cov, color);
            }
        }
    }

    pub fn dot(&mut self, cx: f32, cy: f32, radius: f32, color: Rgb) {
        let (x0, y0) = ((cx - radius - 1.0).floor() as i32, (cy - radius - 1.0).floor() as i32);
        let (x1, y1) = ((cx + radius + 1.0).ceil() as i32, (cy + radius + 1.0).ceil() as i32);
        let cw = self.w;
        let ch = self.h as i32;
        let buf = self.pixels();
        for py in y0..y1 {
            if py < 0 || py >= ch {
                continue;
            }
            for px in x0..x1 {
                let d = (px as f32 + 0.5 - cx).hypot(py as f32 + 0.5 - cy) - radius;
                let cov = ((0.5 - d).clamp(0.0, 1.0) * 255.0) as u8;
                Self::blend_at(buf, cw, px, py, cov, color);
            }
        }
    }

    /// 抗锯齿直线：沿线做距离场，笔宽可以小于 1px
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Rgb) {
        let half = (width / 2.0).max(0.5);
        let pad = half + 1.0;
        let bx0 = (x0.min(x1) - pad).floor() as i32;
        let bx1 = (x0.max(x1) + pad).ceil() as i32;
        let by0 = (y0.min(y1) - pad).floor() as i32;
        let by1 = (y0.max(y1) + pad).ceil() as i32;
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len2 = (dx * dx + dy * dy).max(1e-6);
        let cw = self.w;
        let ch = self.h as i32;
        let buf = self.pixels();
        for py in by0..by1 {
            if py < 0 || py >= ch {
                continue;
            }
            for px in bx0..bx1 {
                let qx = px as f32 + 0.5 - x0;
                let qy = py as f32 + 0.5 - y0;
                let t = ((qx * dx + qy * dy) / len2).clamp(0.0, 1.0);
                let cx = qx - dx * t;
                let cy = qy - dy * t;
                let d = cx.hypot(cy) - half;
                let cov = ((0.5 - d).clamp(0.0, 1.0) * 255.0) as u8;
                Self::blend_at(buf, cw, px, py, cov, color);
            }
        }
    }

    pub fn bar(&mut self, x: f32, y: f32, w: f32, h: f32, ratio: f32, track: Rgb, fill: Rgb) {
        let r = h / 2.0;
        self.round_rect(x, y, w, h, r, track);
        let fw = (w * ratio.clamp(0.0, 1.0)).max(0.0);
        if fw > 0.5 {
            self.round_rect(x, y, fw.max(h), h, r, fill);
        }
    }

    // -------------------------------------------------------- 文字（GDI）

    fn font_key(px: f32, face: Face) -> (u32, u32) {
        let base = ((px * 4.0).round() as u32).max(4);
        (base, base * 4 + face as u32)
    }

    fn font_for(&mut self, px: f32, face: Face) -> HFONT {
        let (base, key) = Self::font_key(px, face);
        if let Some(f) = self.fonts.get(&key) {
            return *f;
        }
        let height = -((base as f32 / 4.0).round() as i32);
        let weight = match face {
            Face::Light => 300,
            Face::Flip => 500,
            _ => 400,
        };
        let font = unsafe {
            CreateFontW(
                height,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                match face {
                    Face::Flip => FONT_QUALITY(4), // ANTIALIASED_QUALITY：深底大数字无彩边
                    _ => FONT_QUALITY(5),          // CLEARTYPE_QUALITY
                },
                DEFAULT_PITCH.0 as u32,
                match face {
                    Face::Light => w!("Microsoft YaHei UI Light"),
                    Face::Mono => w!("Consolas"),
                    Face::Flip => w!("Segoe UI"),
                    Face::Regular => w!("Microsoft YaHei UI"),
                },
            )
        };
        self.fonts.insert(key, font);
        font
    }

    fn select(&mut self, px: f32, face: Face) {
        let (_, key) = Self::font_key(px, face);
        if self.cur == Some(key) {
            return;
        }
        let font = self.font_for(px, face);
        unsafe {
            SelectObject(self.mem, font.into());
        }
        self.cur = Some(key);
    }

    fn measure_face(&mut self, text: &str, px: f32, face: Face) -> f32 {
        self.select(px, face);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        unsafe {
            let _ = GetTextExtentPoint32W(self.mem, &wide, &mut size);
        }
        size.cx as f32
    }

    /// 实测文字宽度（常规雅黑 UI）。
    pub fn measure(&mut self, text: &str, px: f32) -> f32 {
        self.measure_face(text, px, Face::Regular)
    }

    /// 等宽字体（Consolas）实测宽度，用于数字列对齐。
    pub fn measure_mono(&mut self, text: &str, px: f32) -> f32 {
        self.measure_face(text, px, Face::Mono)
    }

    /// 细体（Microsoft YaHei UI Light）实测宽度，用于大号数字居中。
    pub fn measure_light(&mut self, text: &str, px: f32) -> f32 {
        self.measure_face(text, px, Face::Light)
    }

    fn text_face(&mut self, text: &str, px: f32, x: f32, baseline: f32, color: Rgb, face: Face) {
        if text.is_empty() {
            return;
        }
        self.select(px, face);
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            SetTextColor(
                self.mem,
                COLORREF((color.0 as u32) | ((color.1 as u32) << 8) | ((color.2 as u32) << 16)),
            );
            let _ = TextOutW(self.mem, x.round() as i32, baseline.round() as i32, &wide);
        }
    }

    /// 在 baseline（基线）处绘制文字（常规雅黑 UI），颜色由 SetTextColor 控制
    pub fn text(&mut self, text: &str, px: f32, x: f32, baseline: f32, color: Rgb) {
        self.text_face(text, px, x, baseline, color, Face::Regular);
    }

    /// 大号标题专用细体（Microsoft YaHei UI Light；对齐 v3 的 30px 总时长 / 番茄数字）。
    pub fn text_light(&mut self, text: &str, px: f32, x: f32, baseline: f32, color: Rgb) {
        self.text_face(text, px, x, baseline, color, Face::Light);
    }

    /// 翻页时钟大号数字（Segoe UI，灰度抗锯齿）。
    pub fn text_flip(&mut self, text: &str, px: f32, x: f32, baseline: f32, color: Rgb) {
        self.text_face(text, px, x, baseline, color, Face::Flip);
    }

    pub fn measure_flip(&mut self, text: &str, px: f32) -> f32 {
        self.measure_face(text, px, Face::Flip)
    }

    /// 数字列等宽（Consolas；对齐 v3 的时长列/序号/路径/顶栏总时长）。
    pub fn text_mono(&mut self, text: &str, px: f32, x: f32, baseline: f32, color: Rgb) {
        self.text_face(text, px, x, baseline, color, Face::Mono);
    }

    /// 数字滚轮（逐位 odometer）：最终文字里每个数字字符占用固定宽度槽位，单位/空格等非数字
    /// 字符位置固定不动；数字列从 0 向上滚到目标位，右起依次错开起步，全部固定时长内落定。
    /// 无论中间进度如何，占位总宽度恒等于最终文字布局宽度，绝不随位数/中间值缩短而抖动。
    /// 返回值是本次布局的总宽度（与 elapsed_ms 无关）。
    pub fn counter_width(&mut self, text: &str, px: f32, face: Face) -> f32 {
        let digit_w = self.measure_face("0", px, face);
        let mut total = 0.0;
        for ch in text.chars() {
            if ch.is_ascii_digit() {
                total += digit_w;
            } else {
                let s = ch.to_string();
                total += self.measure_face(&s, px, face);
            }
        }
        total
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_counter(
        &mut self,
        text: &str,
        px: f32,
        x_left: f32,
        baseline: f32,
        color: Rgb,
        face: Face,
        elapsed_ms: f32,
    ) -> f32 {
        let digit_w = self.measure_face("0", px, face);
        let digits_total = text.chars().filter(|c| c.is_ascii_digit()).count();
        let mut right_idx = digits_total;
        let mut cursor = x_left;
        for ch in text.chars() {
            if ch.is_ascii_digit() {
                right_idx -= 1;
                let d = ch.to_digit(10).unwrap_or(0) as f32;
                let delay = (right_idx as f32 * COUNTER_STAGGER_MS).min(COUNTER_MAX_DELAY_MS);
                let local = ((elapsed_ms - delay) / COUNTER_BASE_MS).clamp(0.0, 1.0);
                let pos = d * Ease::OutCubic.apply(local);
                let s = ch.to_string();
                let glyph_w = self.measure_face(&s, px, face);
                let gx = cursor + (digit_w - glyph_w) / 2.0;
                if pos <= 0.0001 {
                    // 起始帧/尚未起步的列显示 "0"，不是终值数字（d==0 时二者相同）
                    let zero = "0";
                    let zw = self.measure_face(zero, px, face);
                    self.text_face(zero, px, cursor + (digit_w - zw) / 2.0, baseline, color, face);
                } else if pos >= d - 0.0001 {
                    self.text_face(&s, px, gx, baseline, color, face);
                } else {
                    let k = pos.floor() as u32;
                    let frac = pos - k as f32;
                    // 滚轮窗口紧贴数字字身：两枚相邻数字沿竖直方向首尾相接滚动（步距≈数字字高），
                    // 旧数字向上退出、新数字从下方进入；窗口上下沿裁掉滚出窗口的部分，不压到单位或上一行。
                    let line_h = px * 0.84;
                    let clip_l = (cursor - 1.0).floor() as i32;
                    let clip_r = (cursor + digit_w + 1.0).ceil() as i32;
                    let clip_t = (baseline - px * 0.80).floor() as i32;
                    let clip_b = (baseline + px * 0.08).ceil() as i32;
                    self.select(px, face);
                    let saved = unsafe { SaveDC(self.mem) };
                    if saved != 0 {
                        unsafe {
                            let _ = IntersectClipRect(self.mem, clip_l, clip_t, clip_r, clip_b);
                        }
                        // 离场/入场数字向背景微退（25%）而不是生硬双影：类似机械轮的反光/运动柔化，
                        // 不改变布局，不依赖硬件加速或透明文字绘制。
                        let old_col = crate::theme::mix(crate::theme::bg(), color, 1.0 - 0.25 * frac);
                        let new_col = crate::theme::mix(crate::theme::bg(), color, 0.75 + 0.25 * frac);
                        if k <= 9 {
                            let ks = k.to_string();
                            let kw = self.measure_face(&ks, px, face);
                            self.text_face(&ks, px, cursor + (digit_w - kw) / 2.0, baseline - frac * line_h, old_col, face);
                        }
                        if k + 1 <= 9 {
                            let ns = (k + 1).to_string();
                            let nw = self.measure_face(&ns, px, face);
                            self.text_face(&ns, px, cursor + (digit_w - nw) / 2.0, baseline + (1.0 - frac) * line_h, new_col, face);
                        }
                        unsafe {
                            let _ = RestoreDC(self.mem, saved);
                        }
                    } else {
                        self.text_face(&s, px, gx, baseline, color, face);
                    }
                }
                cursor += digit_w;
            } else {
                let s = ch.to_string();
                self.text_face(&s, px, cursor, baseline, color, face);
                cursor += self.measure_face(&s, px, face);
            }
        }
        cursor - x_left
    }

    /// 实时数据变化：只让数值真正变化的位从旧数字向上滚到新数字（约 280ms，右起轻微错峰）；
    /// 未变化的位保持静止正文色，单位/空格/宽度都不动，不创建任何像素缓存。
    pub fn draw_counter_delta(&mut self, text: &str, prev: &str, px: f32, x_left: f32, baseline: f32, face: Face, elapsed_ms: f32) -> f32 {
        let digit_w = self.measure_face("0", px, face);
        let new_digits: Vec<u8> = text.chars().filter_map(|c| c.to_digit(10).map(|d| d as u8)).collect();
        let old_digits: Vec<u8> = prev.chars().filter_map(|c| c.to_digit(10).map(|d| d as u8)).collect();
        let normal = crate::theme::text_color();
        let brand = crate::theme::brand();
        let bg = crate::theme::bg();
        let mut cursor = x_left;
        let mut nd = 0usize;
        for ch in text.chars() {
            if ch.is_ascii_digit() {
                let d = ch.to_digit(10).unwrap_or(0) as u8;
                let right_idx = new_digits.len().saturating_sub(1 + nd);
                let old = old_digits.iter().rev().nth(right_idx).copied().unwrap_or(0);
                let delta = (d + 10 - old) % 10;
                if delta == 0 {
                    let s = ch.to_string();
                    let sw = self.measure_face(&s, px, face);
                    self.text_face(&s, px, cursor + (digit_w - sw) / 2.0, baseline, normal, face);
                } else {
                    let delay = (right_idx as f32 * crate::anim::LIVE_STAGGER_MS).min(crate::anim::LIVE_MAX_DELAY_MS);
                    let local = ((elapsed_ms - delay) / (crate::anim::LIVE_COUNTER_MS - crate::anim::LIVE_MAX_DELAY_MS).max(1.0)).clamp(0.0, 1.0);
                    if local >= 0.999 {
                        let s = ch.to_string();
                        let sw = self.measure_face(&s, px, face);
                        self.text_face(&s, px, cursor + (digit_w - sw) / 2.0, baseline, normal, face);
                    } else if local <= 0.0 {
                        let s = old.to_string();
                        let sw = self.measure_face(&s, px, face);
                        self.text_face(&s, px, cursor + (digit_w - sw) / 2.0, baseline, normal, face);
                    } else {
                        let e = Ease::OutCubic.apply(local);
                        let pos = old as f32 + delta as f32 * e;
                        let k = (pos.floor() as i32).rem_euclid(10) as u32;
                        let next = (k + 1) % 10;
                        let frac = pos - pos.floor();
                        let line_h = px * 0.84;
                        let col = crate::theme::mix(brand, normal, e);
                        let clip_l = (cursor - 1.0).floor() as i32;
                        let clip_r = (cursor + digit_w + 1.0).ceil() as i32;
                        let clip_t = (baseline - px * 0.80).floor() as i32;
                        let clip_b = (baseline + px * 0.08).ceil() as i32;
                        self.select(px, face);
                        let saved = unsafe { SaveDC(self.mem) };
                        if saved != 0 {
                            unsafe { let _ = IntersectClipRect(self.mem, clip_l, clip_t, clip_r, clip_b); }
                            let pad = "0";
                            let pw = self.measure_face(pad, px, face);
                            let ks = k.to_string();
                            let kc = crate::theme::mix(bg, col, 1.0 - 0.25 * frac);
                            self.text_face(&ks, px, cursor + (digit_w - pw) / 2.0, baseline - frac * line_h, kc, face);
                            let ns = next.to_string();
                            let nc = crate::theme::mix(bg, col, 0.75 + 0.25 * frac);
                            self.text_face(&ns, px, cursor + (digit_w - pw) / 2.0, baseline + (1.0 - frac) * line_h, nc, face);
                            unsafe { let _ = RestoreDC(self.mem, saved); }
                        } else {
                            let s = ch.to_string();
                            let sw = self.measure_face(&s, px, face);
                            self.text_face(&s, px, cursor + (digit_w - sw) / 2.0, baseline, normal, face);
                        }
                    }
                }
                cursor += digit_w;
                nd += 1;
            } else {
                let s = ch.to_string();
                self.text_face(&s, px, cursor, baseline, normal, face);
                cursor += self.measure_face(&s, px, face);
            }
        }
        cursor - x_left
    }

    /// 用 alpha 把颜色混到矩形上（页面淡入用）。
    pub fn fill_rect_alpha(&mut self, x: i32, y: i32, w: i32, h: i32, color: Rgb, alpha: f32) {
        let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        if a == 0 {
            return;
        }
        let cw = self.w;
        let ch = self.h as i32;
        let buf = self.pixels();
        for row in y..(y + h) {
            if row < 0 || row >= ch {
                continue;
            }
            let from = x.max(0);
            let to = (x + w).min(cw as i32);
            for px in from..to {
                Self::blend_at(buf, cw, px, row, a, color);
            }
        }
    }

    /// 按压波纹：圆形扩散，裁剪在圆角矩形内。
    #[allow(clippy::too_many_arguments)]
    pub fn ripple(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        color: Rgb,
        alpha: f32,
        clip_x: f32,
        clip_y: f32,
        clip_w: f32,
        clip_h: f32,
        clip_radius: f32,
    ) {
        let a = alpha.clamp(0.0, 1.0);
        if a <= 0.0 || radius <= 0.5 {
            return;
        }
        let cw = self.w;
        let ch = self.h as i32;
        let buf = self.pixels();
        let x0 = ((cx - radius).floor() as i32).max(clip_x.floor() as i32).max(0);
        let x1 = ((cx + radius).ceil() as i32)
            .min((clip_x + clip_w).ceil() as i32)
            .min(cw as i32);
        let y0 = ((cy - radius).floor() as i32).max(clip_y.floor() as i32).max(0);
        let y1 = ((cy + radius).ceil() as i32)
            .min((clip_y + clip_h).ceil() as i32)
            .min(ch);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let r = clip_radius.max(0.0).min(clip_w / 2.0).min(clip_h / 2.0);
        let qcx = clip_x + clip_w / 2.0;
        let qcy = clip_y + clip_h / 2.0;
        let hx = clip_w / 2.0 - r;
        let hy = clip_h / 2.0 - r;
        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            let qy = (fy - qcy).abs() - hy;
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let dc = (fx - cx).hypot(fy - cy) - radius;
                let cc = (0.5 - dc).clamp(0.0, 1.0);
                if cc <= 0.0 {
                    continue;
                }
                let qx = (fx - qcx).abs() - hx;
                let dk = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
                let rcov = (0.5 - dk).clamp(0.0, 1.0);
                if rcov <= 0.0 {
                    continue;
                }
                let cov = (cc * rcov * a * 255.0) as u8;
                if cov > 0 {
                    Self::blend_at(buf, cw, px, py, cov, color);
                }
            }
        }
    }

    /// 把 y0 以下内容整体下移 dy 像素（页面进入时轻微上滑），空出的顶部填 bg。
    pub fn shift_down(&mut self, y0: i32, dy: i32, bg: Rgb) {
        let h = self.h as i32;
        let dy = dy.clamp(0, h);
        if dy == 0 {
            return;
        }
        let y0 = y0.clamp(0, h);
        let w = self.w as usize;
        let buf = self.pixels();
        let count = ((h - y0 - dy).max(0) as usize) * w;
        if count > 0 {
            unsafe {
                std::ptr::copy(
                    buf.as_ptr().add(y0 as usize * w),
                    buf.as_mut_ptr().add((y0 + dy) as usize * w),
                    count,
                );
            }
        }
        self.fill_rect(0, y0, self.w as i32, dy, bg);
    }

    /// 把 y0 以下的页面内容水平平移 dx 像素（页面按页签方向进入），空出的边填 bg；整块在现有 DIB 内挪动，无新缓存。
    pub fn shift_x(&mut self, y0: i32, dx: i32, bg: Rgb) {
        let h = self.h as i32;
        let w = self.w as i32;
        let y0 = y0.clamp(0, h);
        if dx == 0 || w <= 1 {
            return;
        }
        let adx = dx.abs().min(w);
        let bg_px = pack(bg);
        let wu = self.w as usize;
        let au = adx as usize;
        let buf = self.pixels();
        for y in y0..h {
            let row = &mut buf[y as usize * wu..(y as usize + 1) * wu];
            if dx > 0 {
                row.copy_within(0..(wu - au), au);
                for p in &mut row[..au] { *p = bg_px; }
            } else {
                row.copy_within(au..wu, 0);
                for p in &mut row[(wu - au)..] { *p = bg_px; }
            }
        }
    }

    /// 列表滚动反馈：在区域 `[y, y+h)` 内把已绘制的并集行向上平移 `shift_up` 像素，
    /// 仅保留输出视口 `[y, y+view_h)`；底部退出/未被覆盖的像素以页面背景填充。
    /// 用于滚轮逐行平滑滚动：先画旧视口+新进入行的并集，再按补间位移裁切。
    pub fn scroll_region_up(&mut self, y: i32, h: i32, view_h: i32, shift_up: i32, bg: Rgb) {
        let ch = self.h as i32;
        if h <= 0 || view_h <= 0 {
            return;
        }
        let y = y.max(0);
        let h = h.min(ch - y);
        if h <= 0 {
            return;
        }
        let view_h = view_h.min(h).max(0);
        let shift = shift_up.clamp(0, h);
        let stride = self.w as usize;
        {
            let buf = self.pixels();
            let valid = h - shift;
            if valid > 0 {
                let src = y as usize * stride + shift as usize * stride;
                let dst = y as usize * stride;
                // 同一缓冲内向上移动，逐行/连续区间 copy_within 安全处理重叠
                buf.copy_within(src..src + valid as usize * stride, dst);
            }
        }
        let valid = (h - shift).min(view_h);
        let clear_from = valid.max(0);
        if clear_from < h {
            self.fill_rect(0, y + clear_from, self.w as i32, h - clear_from, bg);
        }
    }

    /// 把画布内容贴到窗口
    pub fn present(&self, hwnd: HWND) {
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::GdiFlush();
            let dc = GetDC(Some(hwnd));
            let _ = BitBlt(dc, 0, 0, self.w as i32, self.h as i32, Some(self.mem), 0, 0, SRCCOPY);
            let _ = ReleaseDC(Some(hwnd), dc);
        }
    }

    /// 把较低分辨率的画布等比放大铺满窗口（翻页时钟低内存全屏：0.75 倍内部渲染，HALFTONE 平滑放大）。
    pub fn present_scaled(&self, hwnd: HWND, dw: u32, dh: u32) {
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::GdiFlush();
            let dc = GetDC(Some(hwnd));
            let _ = SetStretchBltMode(dc, HALFTONE);
            let _ = StretchBlt(
                dc, 0, 0, dw as i32, dh as i32,
                Some(self.mem), 0, 0, self.w as i32, self.h as i32, SRCCOPY,
            );
            let _ = ReleaseDC(Some(hwnd), dc);
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            for (_, f) in self.fonts.drain() {
                let _ = DeleteObject(f.into());
            }
            SelectObject(self.mem, self.old);
            let _ = DeleteObject(self.dib.into());
            let _ = DeleteDC(self.mem);
        }
    }
}

#[inline]
pub fn pack(c: Rgb) -> u32 {
    ((c.0 as u32) << 16) | ((c.1 as u32) << 8) | c.2 as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_crossfade_blends_old_and_new_frames() {
        let mut c = Canvas::new(2, 1);
        c.clear((200, 100, 50));
        let old = c.pixels_snapshot();
        c.clear((100, 200, 150));
        // 进度过半：旧帧权重 0.5 → 两帧等权混合（取整误差为 0）。
        c.blend_from_snapshot(&old, 0.5);
        let px = c.pixels_snapshot();
        assert_eq!(px[0], pack((150, 150, 100)));
        assert_eq!(px[1], px[0], "whole frame blends uniformly");
        // 权重 0 不改新帧；权重 1 完全回到旧帧。
        c.clear((100, 200, 150));
        c.blend_from_snapshot(&old, 0.0);
        assert_eq!(c.pixels_snapshot()[0], pack((100, 200, 150)));
        c.blend_from_snapshot(&old, 1.0);
        assert_eq!(c.pixels_snapshot()[0], pack((200, 100, 50)));
        // 旧帧尺寸不匹配（窗口重建/空快照）安全忽略，不破坏当前帧。
        c.clear((10, 20, 30));
        c.blend_from_snapshot(&[], 0.5);
        assert_eq!(c.pixels_snapshot()[0], pack((10, 20, 30)));
        c.blend_from_snapshot(&[0u32; 3], 0.5);
        assert_eq!(c.pixels_snapshot()[0], pack((10, 20, 30)));
    }

    #[test]
    fn theme_wipe_reveals_new_frame_left_to_right_with_feathered_edge() {
        let old_c = (200, 100, 50);
        let new_c = (20, 40, 180);
        let mut c = Canvas::new(4, 1);
        c.clear(old_c);
        let old = c.pixels_snapshot();
        c.clear(new_c);
        // 边界 1.0、羽化 2.0、无光带：x0/x1 新帧、x3 旧帧，x2 必须处于两者之间。
        c.wipe_from_snapshot(&old, 1.0, 2.0, (255, 255, 255), 0.0, 1.0);
        let p = c.pixels_snapshot();
        assert_eq!(p[0], pack(new_c));
        assert_eq!(p[1], pack(new_c));
        assert_eq!(p[3], pack(old_c));
        assert_ne!(p[2], pack(old_c));
        assert_ne!(p[2], pack(new_c));
        // 边界扫到画布右侧之后完全是新帧；还在画布左侧时完全是旧帧。
        c.clear(new_c);
        c.wipe_from_snapshot(&old, 10.0, 2.0, (255, 255, 255), 0.0, 1.0);
        assert_eq!(c.pixels_snapshot()[3], pack(new_c));
        c.clear(new_c);
        c.wipe_from_snapshot(&old, -10.0, 2.0, (255, 255, 255), 0.0, 1.0);
        assert_eq!(c.pixels_snapshot()[0], pack(old_c));
        // 光带确实叠加高亮，且长度不匹配安全忽略。
        c.clear(new_c);
        c.wipe_from_snapshot(&old, 1.0, 2.0, (255, 255, 255), 1.0, 8.0);
        assert_ne!(c.pixels_snapshot()[0], pack(new_c));
        let before = c.pixels_snapshot();
        c.wipe_from_snapshot(&[], 1.0, 2.0, (255, 255, 255), 1.0, 8.0);
        assert_eq!(c.pixels_snapshot(), before);
    }

    #[test]
    fn counter_keeps_final_advance_and_animates_digits_within_fixed_slots() {
        let bg = (247u8, 247u8, 250u8);
        let fg = (128u8, 0u8, 255u8);
        let mut c = Canvas::new(360, 80);
        for text in ["0s", "3s", "33m 49s", "1h 14m", "27h 05m"] {
            let expected = c.counter_width(text, 30.0, Face::Light);
            assert!(expected > 0.0, "width for {text}");
            c.clear(bg);
            let w0 = c.draw_counter(text, 30.0, 10.0, 58.0, fg, Face::Light, 0.0);
            assert!((w0 - expected).abs() < 0.01, "start width changed for {text}: {w0} vs {expected}");
            c.clear(bg);
            let w1 = c.draw_counter(text, 30.0, 10.0, 58.0, fg, Face::Light, COUNTER_TOTAL_MS);
            assert!((w1 - expected).abs() < 0.01, "final width changed for {text}: {w1} vs {expected}");
        }
        // 非零数字从 0 位滚到目标位，起始帧与终帧必须不同；终帧重绘应确定一致
        c.clear(bg);
        c.draw_counter("1h 14m", 30.0, 10.0, 58.0, fg, Face::Light, 0.0);
        let start = c.pixels_snapshot();
        c.clear(bg);
        c.draw_counter("1h 14m", 30.0, 10.0, 58.0, fg, Face::Light, COUNTER_TOTAL_MS);
        let end = c.pixels_snapshot();
        assert_ne!(start, end, "odometer should roll digits, not snap to final");
        c.clear(bg);
        c.draw_counter("1h 14m", 30.0, 10.0, 58.0, fg, Face::Light, COUNTER_TOTAL_MS);
        assert_eq!(end, c.pixels_snapshot(), "final state must be deterministic");
    }

    #[test]
    #[ignore = "visual QA helper: writes target/test-tmp/counter-frame-*.png"]
    fn dump_counter_frames_for_visual_qa() {
        let bg = (247u8, 247u8, 250u8);
        let fg = (128u8, 0u8, 255u8);
        let mut c = Canvas::new(360, 80);
        for ms in [0u32, 80, 160, 240, 320, 420, 540, 660, 800, 1000] {
            c.clear(bg);
            c.draw_counter("1h 29m", 30.0, 20.0, 58.0, fg, Face::Light, ms as f32);
            let buf = c.pixels_snapshot();
            let mut img = image::RgbImage::new(c.w, c.h);
            for (i, p) in buf.iter().enumerate() {
                img.put_pixel((i as u32) % c.w, (i as u32) / c.w, image::Rgb([((p >> 16) & 255) as u8, ((p >> 8) & 255) as u8, (p & 255) as u8]));
            }
            let path = std::path::PathBuf::from(format!("target/test-tmp/counter-frame-{ms:04}.png"));
            img.save(path).unwrap();
        }
    }
}


#[cfg(test)]
mod scroll_tests {
    use super::*;

    #[test]
    fn scroll_region_shifts_up_clips_viewport_and_fills_bg() {
        let bg = (247u8, 247u8, 250u8);
        let mut c = Canvas::new(8, 8);
        c.clear(bg);
        // 每行用不同颜色标记，便于验证位移
        for row in 0..7 {
            let col = (row as u8 + 1, row as u8 + 2, row as u8 + 3);
            c.fill_rect(0, row, 8, 1, col);
        }
        // 区域 y=0,h=7，视口高5，向上平移2：输出行0..5应来自原行2..7；行5..7清背景
        c.scroll_region_up(0, 7, 5, 2, bg);
        let px = c.pixels_snapshot();
        let at = |x: usize, y: usize| px[y * 8 + x];
        assert_eq!(at(3, 0), 0x03_04_05); // 原 row2 的 (3,4,5)
        assert_eq!(at(3, 4), 0x07_08_09); // 原 row6
        assert_eq!(at(3, 5), (247 << 16) | (247 << 8) | 250); // 视口外恢复底色
        assert_eq!(at(3, 6), (247 << 16) | (247 << 8) | 250);
        // 平移超过视口高：全部恢复背景，不残留旧行
        let mut c2 = Canvas::new(8, 8);
        c2.clear((10, 20, 30));
        c2.fill_rect(0, 0, 8, 8, (1, 2, 3));
        c2.scroll_region_up(0, 8, 4, 8, (10, 20, 30));
        assert!(c2.pixels_snapshot().iter().all(|p| *p == ((10 << 16) | (20 << 8) | 30)));
    }
}
