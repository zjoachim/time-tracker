<div align="center">

<img src="v4/assets/time-tracker.png" width="112" alt="Time Tracker 图标" />

# Time Tracker

**只属于你的 Windows 时间账本。**<br/>
自动记录每个程序的使用时间，从概览、趋势到番茄钟，所有数据只留在本机。

[官网](https://zjoachim.github.io/time-tracker/) · [下载最新版](https://github.com/zjoachim/time-tracker/releases/latest) · [English](README.en.md)

[![Release](https://img.shields.io/github/v/release/zjoachim/time-tracker?style=flat-square&label=release)](https://github.com/zjoachim/time-tracker/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/zjoachim/time-tracker/total?style=flat-square&label=downloads)](https://github.com/zjoachim/time-tracker/releases)
![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D4?style=flat-square&logo=windows11&logoColor=white)
[![License](https://img.shields.io/badge/license-MIT-green?style=flat-square)](LICENSE)

[![](https://img.shields.io/badge/powered_by-dsh-4D6BFE?style=flat-square&logo=deepseek&logoColor=white)](https://github.com/deepseek-ai/deepseek-harness)

<img src="v4/assets/overview.png" width="820" alt="Time Tracker v4 概览界面" />

</div>

## 为什么是 Time Tracker

- **轻快、纯原生**：v4 用 Rust 和自绘 Win32 GDI 构建，不依赖浏览器内核、Python、.NET 或 WebView2，单文件下载即用。
- **隐私优先**：没有账号、没有云同步、没有统计埋点；使用数据全部保存在本机 SQLite 中。
- **不只是计时器**：自动统计之外，还有预算提醒、番茄钟、趋势分析和可导出的 PDF 报告，帮你把时间数据真正用起来。

## 功能

- **自动记录**：前台程序计时、空闲停表、播放视频或音频时继续计时；后台采集看护与托盘常驻，关闭窗口也不会漏记。
- **九个页面**：概览、累计、图表、时段、趋势、分类、历史、番茄钟、设置。
- **整理与回顾**：应用分类、自定义显示别名（顶栏与排行统一使用别名）、日/时/应用统计、历史日数据接续。
- **专注与目标**：每日使用预算提醒、可自定义时长的番茄钟、专注/休息提醒开关。
- **原生翻页时钟**：全屏翻页时钟，按像素预算自动调节内部画布与缓存，Esc 或按钮即可返回。
- **流畅的状态反馈**：页签方向切换、图表与历史数据连续变形、胶囊指示滑动、实时数字滚动、按钮状态形变。
- **带得走的数据**：设置页可迁移数据目录、导入旧版历史或导出当日 PDF 报告。

## 下载与运行

**Windows 10 / 11 · x64 · 单文件绿色版 · 无需安装**

1. 打开 [最新 Release](https://github.com/zjoachim/time-tracker/releases/latest)，下载 `time-tracker.exe`。
2. 双击运行。静态链接 MSVC CRT，无需预装 Visual C++ Redistributable；也不需要管理员权限。
3. 首次运行自动创建本地数据库；之后可从托盘图标显示主窗口、打开设置或退出。

> **提示**：当前 exe 未做数字签名，首次运行 Windows SmartScreen 可能提示。请确认从本仓库 Release 下载，并核对 Release 页与 `time-tracker.exe.sha256` 中的 SHA-256。

## 数据与隐私

| 内容 | 位置 |
| --- | --- |
| 设置 | `%LOCALAPPDATA%\TimeTracker\time-tracker-settings.json` |
| 使用记录 | `%LOCALAPPDATA%\TimeTracker\程序使用记录\time-tracker.db` |
| 日志 | `%LOCALAPPDATA%\TimeTracker\程序使用记录\time-tracker.log` |

程序不联网、不需要登录。所有聚合与统计都在本机完成；可在设置页更换数据目录，数据始终由你掌控。

## 系统要求与说明

- 支持 Windows 10 / 11 x64，标准用户账户即可运行。
- 开机自启仅写入当前用户的 `HKCU\...\Run`；若安全软件拦截托盘或自启，程序会尝试退回自绘提示。
- 当前版本界面为中文，主题默认跟随系统，提供深浅色与自定义主题色。
- 翻页时钟是独立的本地功能，不影响后台采集或数据存储。

## 从源码构建

需要 Rust（MSVC target, edition 2024）以及 Visual Studio Build Tools / Windows SDK。

```powershell
cd v4
cargo test --release
cargo build --release
```

成品位于 `v4/target/release/time-tracker.exe`；静态 CRT 配置、模块说明见 [v4/README.md](v4/README.md)。

## 许可证

本项目采用 [MIT License](LICENSE) 开源。你可以自由使用、复制、修改、合并、发布、分发、再许可及销售本软件的副本，也可以将其用于个人或商业项目；唯一条件是保留版权声明与许可声明。软件按「现状」提供，不附带任何担保。
