# Time Tracker (TT)

English | [Chinese](README.md)

Time Tracker is a local-only Windows app usage tracker. The current mainline is **v4**, written in Rust with a custom Win32 GDI interface. All data stays in a local SQLite database: no network connection, no account, and no uploaded usage history.

**Website:** https://zjoachim.github.io/time-tracker/  
**Download:** [GitHub Releases](https://github.com/zjoachim/time-tracker/releases/latest) · Windows 10/11 x64 | standalone portable executable

## v4 Features

- **Automatic tracking**: records foreground app usage, pauses after a configurable period of user inactivity, and keeps counting while video or audio is playing.
- **Nine pages**: Overview, Cumulative, Charts, Hours, Trend, Categories, History, Pomodoro, and Settings.
- **Statistics and organization**: daily, hourly, and per-app totals; categories; custom app display aliases used consistently in the top bar and app lists; continuous daily history updates; PDF report export.
- **Budgets and Pomodoro**: daily usage budget reminders, configurable Pomodoro timer, and separate focus/break notification toggles.
- **Native flip clock**: full-screen split-flap clock that scales its internal render resolution to a pixel budget, with Esc or an on-screen exit control to return.
- **Purposeful motion**: directional tab transitions, morphing charts and history data, sliding pill indicators, rolling live digits, and state feedback on switches and buttons; respects the system reduced-motion setting.
- **Everyday use**: system tray residency, closing the window keeps tracking, per-user autostart without elevation, relocatable data directory, and import of older history.

## Download and Run

1. Open the [latest release](https://github.com/zjoachim/time-tracker/releases/latest) and download `time-tracker.exe`; compare its SHA-256 with the value listed on the release page.
2. Double-click to run. No installer or administrator privileges are required.
3. A local database is created on first launch. Use the tray icon or the Settings page to show the window, adjust options, or exit.

- The executable statically links the MSVC CRT and does not require the Microsoft Visual C++ Redistributable to be installed.
- Release binaries are currently **unsigned**, so Windows SmartScreen may show a warning on first launch. Verify the download source and SHA-256.
- Autostart only writes to the current user's `HKCU\...\Run` key. If security software blocks tray registration or autostart, the app falls back to a self-drawn notice or can be retried later.

## Data and Privacy

- Settings: `%LOCALAPPDATA%\TimeTracker\time-tracker-settings.json`
- Usage data: a SQLite database under `%LOCALAPPDATA%\TimeTracker`
- Logs: a local log file under `%LOCALAPPDATA%\TimeTracker`
- All statistics are computed locally. The data directory can be relocated from Settings, and older history can be imported.

## Requirements

- Windows 10 or Windows 11, x64
- A standard user account is sufficient. No internet connection, Node.js, Python, .NET, or WebView2 is required.

## Build from Source

Building requires the Rust toolchain (MSVC target) and Visual Studio Build Tools with the Windows SDK. Static CRT linking is configured in `v4/.cargo/config.toml`:

```powershell
cd v4
cargo test --release
cargo build --release
```

The executable is written to `v4/target/release/time-tracker.exe`. See [v4/README.md](v4/README.md) for architecture and module notes.

## License

This project is **source-available** under a custom license, not an OSI-approved open-source license. You may download, install, and use it for personal, non-commercial purposes and share unmodified official packages or links with the license and copyright notice kept. Commercial use, modification, decompilation, and redistribution of source or derivative versions are restricted as set out in [LICENSE](LICENSE).

---

[![](https://img.shields.io/badge/powered_by-dsh-4D6BFE?style=flat-square&logo=deepseek&logoColor=white)](https://github.com/deepseek-ai/deepseek-harness)
