# Time Tracker（TT）· 程序使用时间追踪器

[English](README.en.md) | 简体中文

Time Tracker 是一个只在本机运行的 Windows 程序使用时间追踪器，当前主线为 **v4**：Rust 编写、自绘 Win32 GDI 界面，数据只保存在本地 SQLite 数据库中。不联网、不需要账号、不上传使用记录。

**官网：** https://zjoachim.github.io/time-tracker/  
**下载：** [GitHub Releases](https://github.com/zjoachim/time-tracker/releases/latest) · Windows 10/11 x64 · 单文件绿色版

## v4 功能

- **自动计时**：记录前台程序使用时长，支持无输入空闲停表、播放视频/音频时继续计时。
- **九个页面**：概览、累计、图表、时段、趋势、分类、历史、番茄钟、设置。
- **统计与整理**：日/时/应用多维统计、应用分类与自定义显示别名（顶栏与排行统一使用别名）、历史日数据接续、PDF 报告导出。
- **预算与番茄钟**：每日使用预算提醒、可自定时的番茄钟、专注/休息结束通知开关。
- **原生翻页时钟**：全屏翻页时钟，进入时按像素预算自动调节内部渲染比例，Esc 或退出按钮返回主界面。
- **细腻但克制的动效**：页签方向性切换、图表与历史数据连续变形、胶囊指示滑动、实时数字位滚动、开关与按钮状态反馈；支持系统“减弱动效”。
- **日常使用**：托盘常驻、关闭窗口继续计时、标准用户权限的开机自启、数据目录迁移、旧版历史导入。

## 下载与运行

1. 打开 [最新 Release](https://github.com/zjoachim/time-tracker/releases/latest)，下载 `time-tracker.exe`（可同时核对页面提供的 SHA-256）。
2. 双击运行即可，无需安装，也无需管理员权限。
3. 首次运行自动创建本地数据库；之后可在托盘图标或设置页中显示窗口、切换设置或退出。

- 二进制使用**静态链接 MSVC CRT**，不依赖系统预装 Microsoft Visual C++ Redistributable。
- 当前发布版**未做数字签名**，首次运行可能出现 Windows SmartScreen 提示；请核对下载来源与 SHA-256。
- 开机自启只写入当前用户的 `HKCU\...\Run`；若安全软件拦截托盘/自启，程序会尽量退回自绘提示或可稍后重试。

## 数据与隐私

- 配置：`%LOCALAPPDATA%\TimeTracker\time-tracker-settings.json`
- 使用记录：`%LOCALAPPDATA%\TimeTracker\程序使用记录\time-tracker.db`
- 日志：`%LOCALAPPDATA%\TimeTracker\程序使用记录\time-tracker.log`
- 所有统计均在本地完成；可在设置页迁移数据目录或导入旧版记录。

## 系统要求

- Windows 10 / 11 x64
- 标准用户账户即可；不需要联网、Node.js、Python、.NET 或 WebView2。

## 从源码构建

构建需要 Rust 工具链（MSVC target）与 Visual Studio Build Tools / Windows SDK。静态 CRT 已通过 `v4/.cargo/config.toml` 配置：

```powershell
cd v4
cargo test --release
cargo build --release
```

产物位于 `v4/target/release/time-tracker.exe`。架构与模块说明见 [v4/README.md](v4/README.md)。

## 许可证

本项目为**源码可见（source-available）**，采用自定义许可，并非 OSI 认可的开源协议。允许免费下载、安装、自用及原样分享官方包或官方下载链接（保留本许可与版权声明）；商业使用、修改/反编译、再发布源码或衍生版本等限制以 [LICENSE](LICENSE) 为准。

---

[![](https://img.shields.io/badge/powered_by-dsh-4D6BFE?style=flat-square&logo=deepseek&logoColor=white)](https://github.com/deepseek-ai/deepseek-harness)
