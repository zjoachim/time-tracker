#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod anim;
mod audio;
mod collector;
mod iconart;
mod icons;
mod legacy;
mod mem;
mod pdf;
mod pages;
mod render;
mod startup;
mod supervisor;
mod tray;
mod config;
mod db;
mod flipclock;
mod theme;
mod ui;
mod win;

use std::sync::{mpsc, Arc, Mutex};

fn main() {
    // 无窗口渲染自检：把 9 个页签各渲一张 PNG 并统计像素
    if let Some(dir) = std::env::args().nth(2) {
        if std::env::args().nth(1).as_deref() == Some("--render-tabs") {
            render_tabs(&dir);
            return;
        }
    }

    if !win::acquire_single_instance() {
        win::focus_existing();
        return;
    }

    let mut cfg = config::Config::load();
    let _ = startup::sync();
    let paths = config::Paths::resolve(&cfg);
    let pid_path = paths.pid.clone();
    let _ = std::fs::write(&pid_path, std::process::id().to_string());
    // 诊断：数据目录到底能不能写（未签名 exe 常被安全软件拒绝写入 AppData）
    if let Some(dir) = paths.db.parent() {
        let probe = dir.join(".tt_probe");
        let ok = std::fs::write(&probe, b"x").is_ok();
        let _ = std::fs::remove_file(&probe);
        eprintln!("[tt] 数据目录={} 可写={}", dir.display(), ok);
    }
    eprintln!("[tt] 数据库={}", paths.db.display());
    config::log(&paths.log, &format!("启动 Time Tracker · 数据库={}", paths.db.display()));
    mem::log("startup", &paths.log);

    // 首次启动或旧版数据源更新时自动迁移：v3 SQLite 只合并不覆盖；v2 桌面 JSON 归档在日期不重叠时导入。
    // 任何失败只写日志，绝不阻塞 v4 启动与采集；迁移前会自动备份目标库。
    let _ = legacy::auto_import_v3(&paths.db, &mut cfg, &paths.log);
    let _ = legacy::auto_import_v2(&paths.db, &mut cfg, &paths.log);

    let log_path = paths.log.clone();
    let snap = Arc::new(Mutex::new(collector::Snapshot::default()));
    let (tx, rx) = mpsc::channel::<collector::Command>();
    let cfg = Arc::new(Mutex::new(cfg));

    {
        let snap = snap.clone();
        let cfg = cfg.clone();
        let tx2 = tx.clone();
        // 采集线程交给监督线程：异常退出后退避重启，显式 Stop 才正常结束。
        let _ = std::thread::Builder::new()
            .name("tt-supervisor".to_owned())
            .spawn(move || supervisor::run(paths, cfg, snap, rx, tx2))
            .expect("启动采集监督线程失败");
    }

    mem::log("before-ui", &log_path);
    if let Err(e) = ui::run(snap, cfg, tx.clone(), log_path.clone()) {
        config::log(&log_path, &format!("界面启动失败：{e}"));
    }
    let _ = tx.send(collector::Command::Stop);
    // 再发一次 Stop 兜底（UI 正常退出点也可能已发过；重复 Stop/重复 wait 均安全），
    // 等监督线程处理 Stop 并 join 采集线程、把最后 pending 落库后再清理 pid。
    if !supervisor::wait_stopped(std::time::Duration::from_millis(2000)) {
        config::log(&log_path, "退出等待采集线程超时（2000ms）");
    }
    let _ = std::fs::remove_file(&pid_path);

}
/// 无窗口把每个页签渲染成 PNG，并打印客观统计（非背景像素数），用于验证绘制没坏。
fn render_tabs(dir: &str) {
    use std::path::PathBuf;
    let cfg = config::Config::load();
    theme::apply(&cfg.theme, cfg.brand);
    let paths = config::Paths::resolve(&cfg);
    let snap = collector::snapshot_once(&paths);
    let a = std::env::args().nth(3).and_then(|s| s.parse::<f32>().ok()).unwrap_or(1.0);
    let tabs = ["概览", "累计", "图表", "时段", "趋势", "分类", "历史", "番茄钟", "设置"];
    let out = PathBuf::from(dir);
    let _ = std::fs::create_dir_all(&out);
    let w = (theme::W as f32 * a).round() as u32;
    let h = (theme::H as f32 * a).round() as u32;
    println!(
        "数据: 应用 {} 个 / 历史 {} 天 / 累计 {} 秒 / scale {a}",
        snap.data.cumulative.len(),
        snap.data.history.len(),
        snap.data.grand_total
    );
    let mut canvas = render::Canvas::new(w, h);
    for (i, name) in tabs.iter().enumerate() {
        let mut page_ui = pages::PageUi::default();
        ui::draw_frame(&mut canvas, &snap, &cfg, i, a, &mut page_ui);
        let buf = canvas.pixels_snapshot();
        let bg = render::pack(theme::bg());
        let non_bg = buf.iter().filter(|p| **p != bg).count();
        let mut img = image::RgbImage::new(w, h);
        for (idx, px) in buf.iter().enumerate() {
            let x = (idx as u32) % w;
            let y = (idx as u32) / w;
            img.put_pixel(
                x,
                y,
                image::Rgb([
                    ((px >> 16) & 0xFF) as u8,
                    ((px >> 8) & 0xFF) as u8,
                    (px & 0xFF) as u8,
                ]),
            );
        }
        let path = out.join(format!("{}_{}.png", i + 1, i));
        let _ = img.save(&path);
        println!("  [{i}] {name:<4} 非背景像素 {non_bg:>7}");
    }

    // 额外预览：预算已设定时的概览、设置页与数值编辑弹层（不写配置，仅供查看）
    if std::env::args().nth(4).as_deref() == Some("extra") {
        let bg = render::pack(theme::bg());
        let mut goal_cfg = cfg.clone();
        goal_cfg.daily_goal = 4 * 3600;
        goal_cfg.goal_enabled = true;
        goal_cfg.goal_remind = true;
        let save = |canvas: &mut render::Canvas, name: &str| {
            let buf = canvas.pixels_snapshot();
            let mut img = image::RgbImage::new(w, h);
            for (idx, px) in buf.iter().enumerate() {
                let x = (idx as u32) % w;
                let y = (idx as u32) / w;
                img.put_pixel(
                    x,
                    y,
                    image::Rgb([
                        ((px >> 16) & 0xFF) as u8,
                        ((px >> 8) & 0xFF) as u8,
                        (px & 0xFF) as u8,
                    ]),
                );
            }
            let path = out.join(name);
            let _ = img.save(&path);
            println!("  [extra] {} 非背景像素 {}", name, buf.iter().filter(|p| **p != bg).count());
        };

        let mut pui = pages::PageUi::default();
        ui::draw_frame(&mut canvas, &snap, &goal_cfg, 0, a, &mut pui);
        save(&mut canvas, "overview-goal.png");

        let mut pui = pages::PageUi::default();
        pui.open_editor(pages::EditorKind::Goal, &goal_cfg);
        ui::draw_frame(&mut canvas, &snap, &goal_cfg, 8, a, &mut pui);
        save(&mut canvas, "settings-editor.png");

        let mut pui = pages::PageUi::default();
        pui.set_status("今日预算已设为 4h");
        ui::draw_frame(&mut canvas, &snap, &goal_cfg, 8, a, &mut pui);
        save(&mut canvas, "settings-goal.png");

        // 预览：底部柱状图（累计）、趋势下拉、历史明细
        let mut pui = pages::PageUi::default();
        pui.chart_type = 1;
        pui.chart_scope = 1;
        ui::draw_frame(&mut canvas, &snap, &goal_cfg, 2, a, &mut pui);
        save(&mut canvas, "chart-bar.png");

        let mut pui = pages::PageUi::default();
        pui.picker_open = true;
        pui.trend_index = 1;
        ui::draw_frame(&mut canvas, &snap, &goal_cfg, 4, a, &mut pui);
        save(&mut canvas, "trend-picker.png");

        let mut pui = pages::PageUi::default();
        if let Some((d, _, _)) = snap.data.history.get(1) {
            pui.history_selected = d.clone();
        }
        ui::draw_frame(&mut canvas, &snap, &goal_cfg, 6, a, &mut pui);
        save(&mut canvas, "history-detail.png");

        // 预览：亮色主题 + 自定义蓝色主题色
        let mut light_cfg = goal_cfg.clone();
        light_cfg.theme = "light".to_owned();
        light_cfg.brand = Some([86, 140, 255]);
        theme::apply(&light_cfg.theme, light_cfg.brand);
        let mut pui = pages::PageUi::default();
        ui::draw_frame(&mut canvas, &snap, &light_cfg, 0, a, &mut pui);
        save(&mut canvas, "overview-light.png");
        let mut pui = pages::PageUi::default();
        ui::draw_frame(&mut canvas, &snap, &light_cfg, 8, a, &mut pui);
        save(&mut canvas, "settings-light.png");
        theme::apply(&goal_cfg.theme, goal_cfg.brand);
    }
}
