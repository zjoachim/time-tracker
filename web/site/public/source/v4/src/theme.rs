//! 主题：深色 / 亮色两套色板 + 主题色（brand），对齐 v3 的 dark/light token。
//! 页面通过 `theme::bg()` 等函数取当前生效值；`apply` 在启动与切换主题时调用。

use std::sync::{OnceLock, RwLock};

pub type Rgb = (u8, u8, u8);

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Rgb,
    pub panel: Rgb,
    pub track: Rgb,
    pub track_hi: Rgb,
    pub track_soft: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub faint: Rgb,
    pub border: Rgb,
    pub brand: Rgb,
    pub brand_soft: Rgb,
    pub brand_edge: Rgb,
    pub on_brand: Rgb,
    pub good: Rgb,
    pub over: Rgb,
    pub heat_lo: Rgb,
    pub heat_hi: Rgb,
    pub grid: Rgb,
    pub line: Rgb,
    pub palette: [Rgb; 10],
    pub caption: u32,
    pub dark_title: bool,
}

/// 中性交互表面：遵循 calm surface hierarchy，状态层用中性明度变化而不是给整块控件铺淡主题色。
/// hover 为底色向 track 少量抬升；selected 为比背景更实的界面表面；pressed 再深一档。
pub fn state_hover_surface() -> Rgb {
    mix(bg(), track(), 0.55)
}

pub fn state_selected_surface() -> Rgb {
    mix(track_soft(), track_hi(), 0.50)
}

pub fn state_press_surface() -> Rgb {
    mix(bg(), track_hi(), 0.55)
}

pub fn state_selected_border() -> Rgb {
    mix(border(), text_color(), 0.22)
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    (
        (a.0 as f32 + (b.0 as f32 - a.0 as f32) * t).round() as u8,
        (a.1 as f32 + (b.1 as f32 - a.1 as f32) * t).round() as u8,
        (a.2 as f32 + (b.2 as f32 - a.2 as f32) * t).round() as u8,
    )
}

fn colorref(c: Rgb) -> u32 {
    (c.0 as u32) | ((c.1 as u32) << 8) | ((c.2 as u32) << 16)
}

fn build(light: bool, brand_opt: Option<[u8; 3]>) -> Palette {
    let (bg, panel, track, track_soft, text, muted, border, good, over, heat_lo, heat_hi, grid, line, palette) =
        if light {
            (
                (247, 247, 250),
                (255, 255, 255),
                (214, 214, 223),
                (222, 222, 231),
                (28, 28, 34),
                (104, 104, 116),
                (223, 223, 232),
                (28, 150, 84),
                (214, 0, 0),
                (235, 235, 242),
                (52, 52, 66),
                (214, 214, 223),
                (58, 58, 74),
                [(24, 24, 30), (52, 52, 60), (84, 84, 94), (112, 112, 122), (132, 132, 142),
                 (150, 150, 160), (168, 168, 178), (186, 186, 195), (204, 204, 212), (222, 222, 230)],
            )
        } else {
            (
                (8, 8, 13),
                (16, 16, 22),
                (32, 32, 41),
                (34, 34, 42),
                (217, 217, 222),
                (138, 138, 146),
                (42, 42, 52),
                (86, 200, 124),
                (255, 0, 0),
                (26, 26, 33),
                (232, 232, 238),
                (32, 32, 40),
                (200, 200, 206),
                [(255, 255, 255), (221, 221, 221), (187, 187, 187), (153, 153, 153), (136, 136, 136),
                 (119, 119, 119), (102, 102, 102), (85, 85, 85), (68, 68, 68), (51, 51, 51)],
            )
        };
    let brand = brand_opt.map(|c| (c[0], c[1], c[2])).unwrap_or(if light { (24, 24, 30) } else { (244, 244, 248) });
    let brand_soft = mix(bg, brand, 0.16);
    let brand_edge = mix(bg, brand, 0.42);
    let lum = 0.299 * brand.0 as f32 + 0.587 * brand.1 as f32 + 0.114 * brand.2 as f32;
    let on_brand = if lum > 150.0 { (18, 18, 22) } else { (250, 250, 252) };
    let track_hi = mix(track, text, if light { 0.15 } else { 0.12 });
    let faint = mix(bg, muted, 0.62);
    Palette {
        bg, panel, track, track_hi, track_soft, text, muted, faint, border,
        brand, brand_soft, brand_edge, on_brand, good, over, heat_lo, heat_hi, grid, line,
        palette, caption: colorref(bg), dark_title: !light,
    }
}

fn store() -> &'static RwLock<Palette> {
    static PAL: OnceLock<RwLock<Palette>> = OnceLock::new();
    PAL.get_or_init(|| RwLock::new(build(false, None)))
}

/// 切换深色/亮色与主题色（None = 跟随模式：深色白 / 亮色黑）。
pub fn apply(mode: &str, brand: Option<[u8; 3]>) {
    let p = build(mode.eq_ignore_ascii_case("light"), brand);
    match store().write() {
        Ok(mut g) => *g = p,
        Err(e) => *e.into_inner() = p,
    }
}

pub fn palette() -> Palette {
    match store().read() {
        Ok(g) => *g,
        Err(e) => *e.into_inner(),
    }
}

macro_rules! token_fn {
    ($fname:ident, $field:ident, $ty:ty) => {
        pub fn $fname() -> $ty { palette().$field }
    };
}
token_fn!(bg, bg, Rgb);
token_fn!(panel, panel, Rgb);
token_fn!(track, track, Rgb);
token_fn!(track_hi, track_hi, Rgb);
token_fn!(track_soft, track_soft, Rgb);
token_fn!(text_color, text, Rgb);
token_fn!(muted, muted, Rgb);
token_fn!(faint, faint, Rgb);
token_fn!(border, border, Rgb);
token_fn!(brand, brand, Rgb);
token_fn!(brand_soft, brand_soft, Rgb);
token_fn!(brand_edge, brand_edge, Rgb);
token_fn!(on_brand, on_brand, Rgb);
token_fn!(good, good, Rgb);
token_fn!(over, over, Rgb);
token_fn!(heat_lo, heat_lo, Rgb);
token_fn!(heat_hi, heat_hi, Rgb);
token_fn!(grid, grid, Rgb);
token_fn!(line, line, Rgb);
token_fn!(palette_colors, palette, [Rgb; 10]);
token_fn!(caption, caption, u32);
token_fn!(dark_title, dark_title, bool);

/// 分类色：仅用于分类胶囊上的小圆点。
pub fn category_color(name: &str) -> Rgb {
    match name {
        "工作" => (86, 140, 255),
        "学习" => (80, 190, 150),
        "娱乐" => (235, 140, 90),
        "社交" => (200, 120, 220),
        "其他" => (150, 150, 162),
        _ => (92, 92, 102),
    }
}

pub const W: u32 = 900;
pub const H: u32 = 680;