# Time Tracker v4

Windows 10/11 x64 原生程序使用时间追踪器：Rust + 自绘 Win32 GDI + 本地 SQLite。

## 特性

- 纯本地：不联网、不需要账号；自动记录前台应用使用时长，支持空闲检测与有声播放例外。
- 页面：概览、累计、图表、时段、趋势、分类、历史、番茄钟、设置。
- 统计：今日预算、分类、应用显示别名（顶栏与统计统一）、历史日数据、PDF 导出。
- 原生翻页时钟：全屏翻牌时钟，内部画布按分辨率与缓存预算自动调节；Esc 或退出图标返回。
- 状态驱动界面：方向切页、图表/柱图数值变形、胶囊下划线、按钮状态形变、实时数字位滚动、历史接续等，支持系统“减弱动效”。
- 托盘常驻与开机自启（HKCU，标准用户权限），后台采集看护与异常重启。
- 单文件发布：`Cargo.toml` 的 release 配置（LTO、`opt-level="s"`、strip）；`.cargo/config.toml` 启用 `+crt-static`，不依赖用户预装 VC++ Redistributable。

## 构建

环境：Windows 10/11 x64；Rust 工具链（edition 2024，MSVC target）与 Visual Studio Build Tools / Windows SDK（`rc.exe` 用于嵌入图标资源，`cl.exe` 用于 bundled SQLite）。

```powershell
cd v4
cargo test --release
cargo build --release
```

产物位于 `target/release/time-tracker.exe`。本仓库不提交 `target/` 与临时测试数据。
运行测试时可把 `TEMP`/`TMP` 指向 `target/test-tmp`，避免写入系统临时目录。

## 运行与数据

- 配置文件：`%LOCALAPPDATA%\TimeTracker\time-tracker-settings.json`
- 使用记录：`%LOCALAPPDATA%\TimeTracker\程序使用记录\time-tracker.db`（SQLite WAL）
- 日志：`%LOCALAPPDATA%\TimeTracker\程序使用记录\time-tracker.log`
- 首次启动自动建库；界面内可切换数据目录；支持从旧版数据位置迁移/导入。
- 建议把 exe 放在当前用户可写的 `%LOCALAPPDATA%\Programs\...` 等目录运行；托盘、自启仅需要当前用户权限。

## 源码结构

| 路径 | 职责 |
|---|---|
| `src/main.rs` | 入口、单实例、日志与命令分发 |
| `src/collector.rs` | 前台采集、空闲/音频检测、看护重启、快照聚合 |
| `src/db.rs` | SQLite schema、日/时/应用统计、别名与分类 |
| `src/win.rs` | Win32 窗口、注册表自启、托盘、全屏与内存回收 |
| `src/render.rs` / `src/theme.rs` | GDI 画布、字体/字形缓存、亮暗主题与中性选中面 |
| `src/ui.rs` | 事件循环、页签、模态编辑、快捷键、帧调度与系统减弱动效 |
| `src/pages.rs` | 各页面绘制与状态动画；`pages/dirstats.rs` 数据目录统计 |
| `src/anim.rs` / `src/flipclock.rs` | 缓动与时间线、全屏翻页时钟 |
| `src/audio.rs` / `src/tray.rs` / `src/supervisor.rs` | 音频活动、托盘/通知、采集看护 |
| `src/pdf.rs` / `src/legacy.rs` / `src/config.rs` | PDF 报告、旧版数据导入、设置存储 |
| `src/iconart.rs` / `build.rs` / `assets/` / `tools/` | 程序化图标、Win32 资源嵌入与图标生成脚本 |

## 设计约束

- 不常驻整帧位图缓存；动效参数用数值 tween 驱动，结束后可回收工作集。
- 选中/开启态只使用中性表面，品牌色用于下划线、描边、进度、图形强调等指示元素。
- 系统开启“减弱动效”时取消界面过渡，状态与翻页时钟功能仍完整保留。
- 详细迭代记录与验收数据保留在项目本地文档中，不随源码仓库发布。

## 许可证

与仓库根目录 [LICENSE](../LICENSE) 相同：采用 **MIT License** 开源，允许使用、修改、分发、再许可及商业使用，需保留版权声明与许可声明；软件按「现状」提供，不附带担保。第三方依赖（Rust crates、SQLite 等）仍遵循各自许可。
