<div align="center">

<img src="v4/assets/time-tracker.png" width="112" alt="Time Tracker icon" />

# Time Tracker

**A private, native Windows time tracker for the apps you actually use.**<br/>
See where every minute goes, from daily overview and trends to Pomodoro focus sessions, with all data kept on your PC.

[Website](https://zjoachim.github.io/time-tracker/) | [Download latest](https://github.com/zjoachim/time-tracker/releases/latest) | [Chinese](README.md)

[![Release](https://img.shields.io/github/v/release/zjoachim/time-tracker?style=flat-square&label=release)](https://github.com/zjoachim/time-tracker/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/zjoachim/time-tracker/total?style=flat-square&label=downloads)](https://github.com/zjoachim/time-tracker/releases)
![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D4?style=flat-square&logo=windows11&logoColor=white)
[![License](https://img.shields.io/badge/license-MIT-green?style=flat-square)](LICENSE)

[![](https://img.shields.io/badge/powered_by-dsh-4D6BFE?style=flat-square&logo=deepseek&logoColor=white)](https://github.com/deepseek-ai/deepseek-harness)

<img src="v4/assets/overview.png" width="820" alt="Time Tracker v4 overview screen" />

</div>

## Why Time Tracker

- **Fast and native**: v4 is built with Rust and a custom Win32 GDI renderer. No browser engine, Python, .NET, or WebView2 in the stack. One portable executable is all you need.
- **Private by design**: no account, no cloud sync, and no telemetry. Usage history stays in a local SQLite database on your machine.
- **More than a stopwatch**: automatic tracking meets budgets, Pomodoro focus sessions, trend analysis, and exportable PDF reports, so the data is actually useful.

## Features

- **Automatic tracking**: counts foreground app usage, pauses while you are idle, keeps running during video or audio playback, and stays in the system tray when the window is closed.
- **Nine pages**: Overview, Cumulative, Charts, Hours, Trend, Categories, History, Pomodoro, and Settings.
- **Organize and reflect**: assign categories, give apps custom aliases that stay consistent in the title bar and lists, and browse daily, hourly, and per-app totals with continuous history updates.
- **Focus and goals**: daily usage budget reminders, a configurable Pomodoro timer, and separate focus and break notification toggles.
- **Native flip clock**: a full-screen split-flap clock that sizes its internal canvas and caches to a pixel budget; press Esc or the on-screen control to return.
- **Purposeful state feedback**: directional tab changes, morphing charts and history data, sliding pill indicators, rolling live digits, and animated button states.
- **Your data travels with you**: relocate the data folder from Settings, import history from older versions, or export a daily PDF report.

## Download and Run

**Windows 10 / 11 x64 | standalone portable executable | no installer**

1. Open the [latest release](https://github.com/zjoachim/time-tracker/releases/latest) and download `time-tracker.exe`.
2. Double-click it. The executable statically links the MSVC CRT, so the Visual C++ Redistributable is not required. Administrator rights are not required either.
3. A local database is created on first run. Use the tray icon later to show the main window, open Settings, or exit.

> **Note**: the executable is currently unsigned, so Windows SmartScreen may warn on first launch. Make sure the file comes from this repository's Releases and compare its SHA-256 with the value on the release page and in `time-tracker.exe.sha256`.

## Data and Privacy

| Item | Location |
| --- | --- |
| Settings | `%LOCALAPPDATA%\TimeTracker\time-tracker-settings.json` |
| Usage data | local SQLite database under `%LOCALAPPDATA%\TimeTracker` |
| Logs | local log files under `%LOCALAPPDATA%\TimeTracker` |

The app has no network features and requires no sign-in. Aggregation happens entirely on your PC; change the data folder in Settings whenever you like.

## Requirements and Notes

- Supports Windows 10 and Windows 11, x64. A standard user account is enough.
- Autostart only writes to the current user's `HKCU\...\Run` key. If security software blocks the tray or autostart, the app falls back to a self-drawn notice.
- The current UI language is Chinese. The theme follows Windows by default and offers light, dark, and custom accent options.
- The flip clock is a standalone local feature and does not affect background tracking or storage.

## Build from Source

Requires Rust (MSVC target, edition 2024) and Visual Studio Build Tools with the Windows SDK.

```powershell
cd v4
cargo test --release
cargo build --release
```

The executable is written to `v4/target/release/time-tracker.exe`. Static CRT configuration and module notes live in [v4/README.md](v4/README.md).

## License

This project is released under the [MIT License](LICENSE). You may use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the software, including for commercial purposes, provided that the copyright notice and permission notice are retained. The software is provided "as is", without warranty of any kind.
