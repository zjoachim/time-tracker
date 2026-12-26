//! PDF 日报导出：与 v3 的 export.py 等价（纯 Rust，无新依赖）。
//!
//! 做法：用与界面同一套 GDI 画布（crate::render::Canvas，中文由 Microsoft YaHei UI 渲染）
//! 把每页 A4（150 DPI：1240×1754）排成位图，再在内存里编码 JPEG，
//! 最后手写一个最小 PDF：每页是一张铺满整页的 /DCTDecode 图像 XObject。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::db;
use crate::render::Canvas;
use crate::theme::Rgb;

const PAGE_W: u32 = 1240;
const PAGE_H: u32 = 1754;

/// A4 在 PDF 里的点尺寸（1240/150*72 = 595.2，1754/150*72 = 841.92）。
const PAGE_W_PT: f32 = 595.2;
const PAGE_H_PT: f32 = 841.92;

const MARGIN: f32 = 80.0;
const CONTENT_W: f32 = 1080.0;
/// 内容区底部上限（基线）：再往下就要换页。
const BOTTOM_LIMIT: f32 = 1676.0;
const FOOTER_BASELINE: f32 = 1712.0;

const TEXT: Rgb = (30, 30, 35);
const MUTED: Rgb = (110, 110, 120);
const SEP: Rgb = (220, 220, 226);
const WHITE: Rgb = (255, 255, 255);

const TITLE_PX: f32 = 34.0;
const SUMMARY_PX: f32 = 21.0;
const SECTION_PX: f32 = 23.0;
const BODY_PX: f32 = 19.0;
const META_PX: f32 = 19.0;
const HEADER_PX: f32 = 17.0;
const FOOTER_PX: f32 = 16.0;
const ROW_H: f32 = 34.0;
const JPEG_QUALITY: u8 = 90;

#[derive(Clone, Copy)]
struct Col {
    title: &'static str,
    x: f32,
    w: f32,
    right: bool,
}

const DETAIL_COLS: [Col; 4] = [
    Col { title: "应用", x: MARGIN, w: 470.0, right: false },
    Col { title: "今日", x: 550.0, w: 220.0, right: true },
    Col { title: "累计", x: 770.0, w: 220.0, right: true },
    Col { title: "占比", x: 990.0, w: 170.0, right: true },
];

const CATEGORY_COLS: [Col; 3] = [
    Col { title: "分类", x: MARGIN, w: 470.0, right: false },
    Col { title: "时长", x: 770.0, w: 220.0, right: true },
    Col { title: "占比", x: 990.0, w: 170.0, right: true },
];

/// 与 v3 的 _fmt 完全一致：h>0 => "H 小时 M 分"；m>0 => "M 分 S 秒"；否则 "S 秒"。
pub fn fmt_seconds(sec: u64) -> String {
    let h = sec / 3600;
    let m = (sec % 3600) / 60;
    let s = sec % 60;
    if h > 0 {
        format!("{h} 小时 {m} 分")
    } else if m > 0 {
        format!("{m} 分 {s} 秒")
    } else {
        format!("{s} 秒")
    }
}

/// 按列宽裁剪左侧文字（先按 v3 的 44 字截断，再按像素宽度加省略号）。
fn fit_text(canvas: &mut Canvas, text: &str, px: f32, max_w: f32, max_chars: usize) -> String {
    let mut chars: Vec<char> = text.chars().take(max_chars).collect();
    let mut s: String = chars.iter().collect();
    if canvas.measure(&s, px) <= max_w {
        return s;
    }
    while chars.len() > 1 {
        chars.pop();
        s = chars.iter().collect();
        s.push('…');
        if canvas.measure(&s, px) <= max_w {
            return s;
        }
    }
    s
}

struct Layout {
    pages: Vec<Canvas>,
    /// 下一行可用的基线 y。
    next: f32,
    date: String,
}

impl Layout {
    fn new(date: &str, meta: &str, summary: &str) -> Self {
        let mut c = Canvas::new(PAGE_W, PAGE_H);
        c.clear(WHITE);
        c.text("程序使用报告", TITLE_PX, MARGIN, 114.0, TEXT);
        c.hline(MARGIN as i32, 134, CONTENT_W as i32, SEP);
        c.text(meta, META_PX, MARGIN, 170.0, MUTED);
        c.text(summary, SUMMARY_PX, MARGIN, 214.0, TEXT);
        c.hline(MARGIN as i32, 234, CONTENT_W as i32, SEP);
        Self { pages: vec![c], next: 266.0, date: date.to_owned() }
    }

    fn new_page(&mut self) {
        let mut c = Canvas::new(PAGE_W, PAGE_H);
        c.clear(WHITE);
        // 续页的页眉：左标题、右日期
        c.text("程序使用报告", HEADER_PX, MARGIN, 96.0, MUTED);
        let w = c.measure(&self.date, HEADER_PX);
        let x = MARGIN + CONTENT_W - w;
        c.text(&self.date, HEADER_PX, x, 96.0, MUTED);
        c.hline(MARGIN as i32, 114, CONTENT_W as i32, SEP);
        self.pages.push(c);
        self.next = 170.0;
    }

    /// 保证从 next 起至少还有 needed 像素的纵向空间，否则换页。
    fn ensure_space(&mut self, needed: f32) {
        if self.next + needed > BOTTOM_LIMIT {
            self.new_page();
        }
    }

    fn draw_table_header(&mut self, cols: &[Col], baseline: f32) {
        let canvas = self.pages.last_mut().expect("至少一页");
        for col in cols {
            let w = canvas.measure(col.title, HEADER_PX);
            let x = if col.right { col.x + col.w - w } else { col.x };
            canvas.text(col.title, HEADER_PX, x, baseline, MUTED);
        }
        canvas.hline(MARGIN as i32, (baseline + 10.0).round() as i32, CONTENT_W as i32, SEP);
    }

    fn draw_row(&mut self, cols: &[Col], cells: &[String], baseline: f32) {
        let canvas = self.pages.last_mut().expect("至少一页");
        for (col, cell) in cols.iter().zip(cells.iter()) {
            let text = if col.right {
                cell.clone()
            } else {
                fit_text(canvas, cell, BODY_PX, col.w - 16.0, 44)
            };
            let w = canvas.measure(&text, BODY_PX);
            let x = if col.right { col.x + col.w - w } else { col.x };
            canvas.text(&text, BODY_PX, x, baseline, TEXT);
        }
        canvas.hline(MARGIN as i32, (baseline + 8.0).round() as i32, CONTENT_W as i32, SEP);
    }

    /// 画一节：小节标题 + 表头 + 若干行；跨页时自动换页并重画表头。
    fn draw_section(&mut self, title: &str, cols: &[Col], rows: &[Vec<String>], empty_msg: &str) {
        // 至少容纳：小节标题(36+10) + 表头 + 首行(38+ROW_H)
        self.ensure_space(46.0 + 38.0 + ROW_H);
        let title_y = self.next;
        let canvas = self.pages.last_mut().expect("至少一页");
        canvas.text(title, SECTION_PX, MARGIN, title_y, TEXT);

        let header_base = title_y + 36.0;
        self.draw_table_header(cols, header_base);
        let mut baseline = header_base + 38.0;
        if rows.is_empty() {
            let canvas = self.pages.last_mut().expect("至少一页");
            canvas.text(empty_msg, BODY_PX, MARGIN, baseline, MUTED);
            self.next = baseline + 48.0;
            return;
        }
        for row in rows {
            if baseline + 10.0 > BOTTOM_LIMIT {
                self.new_page();
                let header_base = self.next;
                self.draw_table_header(cols, header_base);
                baseline = header_base + 38.0;
            }
            self.draw_row(cols, row, baseline);
            baseline += ROW_H;
        }
        // baseline 已指向最后一行之后的下一行基线
        self.next = (baseline - ROW_H) + 8.0 + 40.0;
    }

    fn draw_footers(&mut self) {
        let total = self.pages.len();
        for (i, c) in self.pages.iter_mut().enumerate() {
            let label = format!("第 {} / {} 页", i + 1, total);
            let w = c.measure(&label, FOOTER_PX);
            c.text(&label, FOOTER_PX, (PAGE_W as f32 - w) / 2.0, FOOTER_BASELINE, MUTED);
        }
    }
}

fn detail_rows(
    usage: &[db::Row],
    cumulative: &BTreeMap<String, u64>,
    total: f64,
) -> Vec<Vec<String>> {
    usage
        .iter()
        .take(40)
        .map(|row| {
            let sec = row.seconds;
            let cum = cumulative.get(&row.name).copied().unwrap_or(0);
            let pct = if total > 0.0 { sec as f64 / total * 100.0 } else { 0.0 };
            vec![
                row.name.clone(),
                fmt_seconds(sec),
                fmt_seconds(cum),
                format!("{pct:.1}%"),
            ]
        })
        .collect()
}

fn category_rows(usage: &[db::Row], total: f64) -> Vec<Vec<String>> {
    let mut sums: BTreeMap<String, u64> = BTreeMap::new();
    for row in usage {
        let cat = if row.category.is_empty() {
            "未分类".to_string()
        } else {
            row.category.clone()
        };
        *sums.entry(cat).or_insert(0) += row.seconds;
    }
    let mut items: Vec<(String, u64)> = sums.into_iter().collect();
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    items
        .into_iter()
        .map(|(cat, sec)| {
            let pct = if total > 0.0 { sec as f64 / total * 100.0 } else { 0.0 };
            vec![cat, fmt_seconds(sec), format!("{pct:.1}%")]
        })
        .collect()
}

fn encode_jpeg(canvas: &mut Canvas) -> Result<Vec<u8>, String> {
    let pixels = canvas.pixels_snapshot();
    let (w, h) = (canvas.w, canvas.h);
    let mut rgb = Vec::with_capacity(pixels.len() * 3);
    for px in pixels {
        rgb.push(((px >> 16) & 0xff) as u8);
        rgb.push(((px >> 8) & 0xff) as u8);
        rgb.push((px & 0xff) as u8);
    }
    let mut out = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY);
    encoder
        .encode(&rgb, w, h, image::ExtendedColorType::Rgb8)
        .map_err(|e| format!("JPEG 编码失败：{e}"))?;
    Ok(out)
}

fn push_obj(out: &mut Vec<u8>, offsets: &mut [usize], id: usize, parts: &[&[u8]]) {
    offsets[id] = out.len();
    out.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
    for part in parts {
        out.extend_from_slice(part);
    }
    out.extend_from_slice(b"\nendobj\n");
}

/// 组装最小 PDF：每页含 Page / Image XObject(/DCTDecode) / Contents 三个对象。
fn build_pdf(pages: &[(u32, u32, Vec<u8>)]) -> Result<Vec<u8>, String> {
    if pages.is_empty() {
        return Err("报告没有可导出的页面".into());
    }
    let n = pages.len();
    let obj_count = 2 + n * 3;
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets = vec![0usize; obj_count + 1];

    // 1: Catalog
    push_obj(
        &mut out,
        &mut offsets,
        1,
        &[b"<< /Type /Catalog /Pages 2 0 R >>"],
    );
    // 2: Pages
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 3 + i * 3)).collect();
    let pages_dict = format!("<< /Type /Pages /Count {n} /Kids [{}] >>", kids.join(" "));
    push_obj(&mut out, &mut offsets, 2, &[pages_dict.as_bytes()]);

    // 每页三个对象
    for (i, (w, h, jpeg)) in pages.iter().enumerate() {
        let page_id = 3 + i * 3;
        let img_id = page_id + 1;
        let content_id = page_id + 2;

        let page_dict = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_W_PT} {PAGE_H_PT}] \
             /Resources << /ProcSet [/PDF /ImageC] /XObject << /Im0 {img_id} 0 R >> >> \
             /Contents {content_id} 0 R >>"
        );
        push_obj(&mut out, &mut offsets, page_id, &[page_dict.as_bytes()]);

        let img_dict = format!(
            "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} \
             /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            jpeg.len()
        );
        push_obj(
            &mut out,
            &mut offsets,
            img_id,
            &[img_dict.as_bytes(), jpeg.as_slice(), b"\nendstream"],
        );

        let content = format!("q {PAGE_W_PT} 0 0 {PAGE_H_PT} 0 0 cm /Im0 Do Q\n");
        let content_obj = format!("<< /Length {} >>\nstream\n{}endstream", content.len(), content);
        push_obj(&mut out, &mut offsets, content_id, &[content_obj.as_bytes()]);
    }

    // 交叉引用表 + trailer + startxref + %%EOF
    let xref_pos = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", obj_count + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for id in 1..=obj_count {
        out.extend_from_slice(format!("{:010} 00000 n \n", offsets[id]).as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF",
            obj_count + 1
        )
        .as_bytes(),
    );
    Ok(out)
}

/// 导出当日使用报告到 data_root/报告_<YYYY-MM-DD>.pdf，返回生成的路径。
pub fn export_report(db_path: &Path, data_root: &Path) -> Result<PathBuf, String> {
    let conn = db::open(db_path).map_err(|e| format!("打开数据库失败：{e}"))?;
    let now = chrono::Local::now();
    let date = now.format("%Y-%m-%d").to_string();
    let stamp = now.format("%Y-%m-%d %H:%M").to_string();

    let usage = db::today(&conn, &date).map_err(|e| format!("查询今日记录失败：{e}"))?;
    let today_total: u64 = usage.iter().map(|r| r.seconds).sum();
    let total = if today_total == 0 { 1.0 } else { today_total as f64 };

    let mut cumulative: BTreeMap<String, u64> = BTreeMap::new();
    for row in db::all_apps(&conn) {
        cumulative.insert(row.name, row.seconds);
    }
    let categorized = db::categorized_count(&conn);

    let meta = format!("{date} · 由 Time Tracker 生成于 {stamp}");
    let summary = format!(
        "今日合计：{} · 应用 {} 个 · 已分类 {} 个",
        fmt_seconds(today_total),
        usage.len(),
        categorized
    );

    let mut layout = Layout::new(&date, &meta, &summary);
    let details = detail_rows(&usage, &cumulative, total);
    layout.draw_section("今日明细", &DETAIL_COLS, &details, "今日暂无记录");
    let cats = category_rows(&usage, total);
    layout.draw_section("分类汇总", &CATEGORY_COLS, &cats, "暂无分类数据");
    layout.draw_footers();

    let mut page_jpegs: Vec<(u32, u32, Vec<u8>)> = Vec::with_capacity(layout.pages.len());
    for canvas in layout.pages.iter_mut() {
        let jpeg = encode_jpeg(canvas)?;
        page_jpegs.push((canvas.w, canvas.h, jpeg));
    }
    let pdf = build_pdf(&page_jpegs)?;

    std::fs::create_dir_all(data_root).map_err(|e| format!("创建输出目录失败：{e}"))?;
    let out = data_root.join(format!("报告_{date}.pdf"));
    std::fs::write(&out, &pdf).map_err(|e| format!("写入 PDF 失败（{}）：{e}", out.display()))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let dir = std::env::temp_dir()
                .join(format!("time-tracker-pdf-{tag}-{}-{nanos}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("创建临时目录");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn seed_app(
        conn: &rusqlite::Connection,
        name: &str,
        today_secs: i64,
        total_secs: i64,
        category: &str,
    ) -> i64 {
        let id = crate::db::app_id(conn, name, "").expect("app_id");
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        conn.execute(
            "INSERT INTO day(app_id, date, seconds) VALUES(?1, ?2, ?3)
             ON CONFLICT(app_id, date) DO UPDATE SET seconds = excluded.seconds",
            rusqlite::params![id, today, today_secs],
        )
        .expect("insert day");
        conn.execute(
            "UPDATE app SET total_seconds = ?1, category = ?2 WHERE id = ?3",
            rusqlite::params![total_secs, category, id],
        )
        .expect("update app");
        id
    }

    fn contains(hay: &[u8], needle: &[u8]) -> bool {
        hay.windows(needle.len()).any(|w| w == needle)
    }

    /// 从手写 PDF 里取出第一张 /DCTDecode 图像流。
    fn first_jpeg(pdf: &[u8]) -> Vec<u8> {
        let pos = pdf
            .windows(b"/DCTDecode".len())
            .position(|w| w == b"/DCTDecode")
            .expect("缺少 /DCTDecode");
        let after = &pdf[pos..];
        let s = after
            .windows(b"stream\n".len())
            .position(|w| w == b"stream\n")
            .expect("缺少 stream")
            + b"stream\n".len();
        let rest = &after[s..];
        let e = rest
            .windows(b"\nendstream".len())
            .position(|w| w == b"\nendstream")
            .expect("缺少 endstream");
        rest[..e].to_vec()
    }

    #[test]
    fn formats_durations_like_v3() {
        assert_eq!(fmt_seconds(0), "0 秒");
        assert_eq!(fmt_seconds(59), "59 秒");
        assert_eq!(fmt_seconds(60), "1 分 0 秒");
        assert_eq!(fmt_seconds(125), "2 分 5 秒");
        assert_eq!(fmt_seconds(3600), "1 小时 0 分");
        assert_eq!(fmt_seconds(7325), "2 小时 2 分");
        assert_eq!(fmt_seconds(86_399), "23 小时 59 分");
    }

    #[test]
    fn export_report_sample_data_is_valid_pdf() {
        let tmp = TempDir::new("sample");
        let db_path = tmp.path().join("time-tracker.db");
        let data_root = tmp.path().join("data-root");
        let conn = crate::db::open(&db_path).expect("打开数据库");

        seed_app(&conn, "chrome.exe", 5400, 72_000, "浏览器");
        seed_app(&conn, "Code.exe", 7320, 40_000, "开发");
        seed_app(&conn, "微信.exe", 125, 3_100, "");
        seed_app(&conn, "Microsoft Word.exe", 3600, 20_000, "办公");
        seed_app(&conn, "一个特别特别长的应用程序名字用来验证按列宽截断不会压到右边的列.exe", 42, 42, "开发");
        drop(conn);

        let date = chrono::Local::now().format("%Y-%m-%d").to_string();
        let out = export_report(&db_path, &data_root).expect("导出应成功");
        assert_eq!(out, data_root.join(format!("报告_{date}.pdf")));
        assert!(out.exists(), "PDF 文件不存在：{}", out.display());

        let bytes = std::fs::read(&out).expect("读取 PDF");
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.ends_with(b"%%EOF"));
        assert!(contains(&bytes, b"/DCTDecode"));
        assert!(contains(&bytes, b"/Type /Page"));
        assert!(
            bytes.len() > 20_000,
            "PDF 太小（{} 字节），JPEG 页面可能没有内容",
            bytes.len()
        );

        // 解码页面 JPEG，确认不是空白页（中文文字已由 GDI 画到画布上）
        let jpeg = first_jpeg(&bytes);
        let img = image::load_from_memory(&jpeg).expect("JPEG 可解码").to_rgb8();
        assert_eq!(img.dimensions(), (PAGE_W, PAGE_H));
        let dark = img
            .pixels()
            .filter(|p| p.0.iter().all(|&c| c < 200))
            .count();
        assert!(dark > 3_000, "页面深色像素过少，文字可能没画出来：{dark}");

        // 调试时可把第一页存成 PNG 人工查看（平时不落盘）
        if let Ok(dump) = std::env::var("TT_PDF_TEST_DUMP") {
            let _ = img.save(dump);
        }
    }

    #[test]
    fn export_report_empty_db_is_valid_pdf() {
        let tmp = TempDir::new("empty");
        let db_path = tmp.path().join("time-tracker.db");
        let data_root = tmp.path().join("data-root");
        let _conn = crate::db::open(&db_path).expect("打开数据库");

        let date = chrono::Local::now().format("%Y-%m-%d").to_string();
        let out = export_report(&db_path, &data_root).expect("空库导出应成功");
        assert_eq!(out, data_root.join(format!("报告_{date}.pdf")));
        assert!(out.exists());

        let bytes = std::fs::read(&out).expect("读取 PDF");
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.ends_with(b"%%EOF"));
        assert!(contains(&bytes, b"/DCTDecode"));
        assert!(contains(&bytes, b"/Type /Page"));
        assert!(
            bytes.len() > 5_000,
            "空库 PDF 太小（{} 字节）",
            bytes.len()
        );

        let jpeg = first_jpeg(&bytes);
        let img = image::load_from_memory(&jpeg).expect("JPEG 可解码").to_rgb8();
        assert_eq!(img.dimensions(), (PAGE_W, PAGE_H));
        let dark = img
            .pixels()
            .filter(|p| p.0.iter().all(|&c| c < 200))
            .count();
        assert!(dark > 1_000, "空报告页面没有可见文字：{dark}");
    }

    #[test]
    fn many_apps_paginate_and_cap_rows() {
        let tmp = TempDir::new("many");
        let db_path = tmp.path().join("time-tracker.db");
        let data_root = tmp.path().join("data-root");
        let conn = crate::db::open(&db_path).expect("打开数据库");
        let cats = ["开发", "浏览器", "办公", "娱乐", ""];
        for i in 0..55 {
            let name = format!("app{i:02}.exe");
            seed_app(
                &conn,
                &name,
                600 - i as i64,
                10_000 - i as i64,
                cats[i % cats.len()],
            );
        }
        drop(conn);

        let out = export_report(&db_path, &data_root).expect("多应用导出应成功");
        let bytes = std::fs::read(&out).expect("读取 PDF");
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.ends_with(b"%%EOF"));
        let page_objs = bytes
            .windows(b"/Type /Page ".len())
            .filter(|w| *w == b"/Type /Page ")
            .count();
        assert!(page_objs >= 2, "55 个应用应分页，实际 {page_objs} 页");
        let count = format!("/Count {page_objs} ").into_bytes();
        assert!(contains(&bytes, &count), "页树 Count 与页数不一致");
        assert!(bytes.len() > 20_000);
    }
}
