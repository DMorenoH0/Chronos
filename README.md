# Chronos

<p align="center">
  <img src="assets/logo/chronos-logo.png" width="140" alt="Chronos logo">
</p>

<p align="center">
  <b>Lightweight Windows screen time tracker built entirely in Rust.</b><br>
  Foreground and background application time, per app, per day, with a native Windows 11 UI.
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2021-000?logo=rust">
  <img alt="Windows" src="https://img.shields.io/badge/Windows-11-0078D4?logo=windows11">
  <img alt="License" src="https://img.shields.io/badge/license-MIT-blue">
</p>

![Chronos history view](docs/screenshot.png)

---

Chronos records how long you actually use each application on Windows 11. It
distinguishes **foreground** time (the app you are using) from **background**
time (an app that is open but unfocused), groups multi-process applications
such as Chrome into a single entry, reads native Windows icons, survives
sleep/lock/restart, and stays out of the way in the system tray.

Everything — UI, monitoring engine, database layer, icon extraction and tray —
is written in Rust. No Electron, no WebView, no JavaScript, no Python runtime.

## Features

- **Real application tracking**, not raw process accounting.
  - Win32 and UWP/Store apps.
  - Chrome/Edge/Firefox and other multi-process apps are merged into one entry.
  - Helper and child processes are attributed to their owning application.
  - Windows services, drivers, system processes and antivirus are ignored.
- **Foreground vs. background** time with a configurable grace period, so
  briefly minimized windows are not split into a new session.
- **Native Windows integration**
  - `SetWinEventHook` foreground events plus a lightweight periodic scan.
  - Session lock/unlock and suspend/resume recovery.
  - Per-app icons extracted from the executable (`DrawIconEx`).
  - Single-instance mutex: opening Chronos again focuses the running window.
- **SQLite persistence**
  - WAL mode, batched writes, indexed queries.
  - Sessions are split at local midnight.
  - History survives restarts; no double counting.
- **Dashboard, Aplicaciones, Estadísticas, Historial, Configuración.**
  - Daily/weekly/monthly totals, hourly distribution, calendar history.
  - Dark Fluent-inspired UI (light and system themes included).
  - Mica, Mica Alt and Acrylic backdrops when the desktop supports them.
- **System tray**
  - Left click opens/focuses, right click menu with pause/resume, quick summary
    and quit.
  - Closing the window keeps monitoring in the background.
  - Optional tray icon and start-minimized mode.
- **Configurable**
  - Start with Windows, tracking on/off, poll frequency, idle threshold,
    exclusions, data retention, theme and backdrop.

## Memory footprint

Chronos is designed to live in the tray. While the window is hidden it runs no
repaint loop, releases its query results and icon textures, and only wakes on
tray or system events; the tracker keeps sampling in the background. The full
measurement method and before/after numbers are in
[RECOVERY_STATUS.md](RECOVERY_STATUS.md).

On the development machine (release build, Windows 11, RTX 5070), Chronos uses
about 61–62 MB of private working set with the window open and about 65 MB in
the tray, with no growth over a 10-minute hidden run; background CPU while
hidden dropped by roughly 28 %. A blank eframe window measures 43–96 MB on the
same machine, so most of the remainder is the OpenGL/egui runtime rather than
Chronos data. Full method and numbers: [RECOVERY_STATUS.md](RECOVERY_STATUS.md).

## Install

Download `Chronos_Setup.exe` from the [latest release](../../releases/latest)
and run it. The installer is built with Inno Setup, installs per-machine in
`Program Files\Chronos`, and optionally registers Chronos at sign-in.

Requirements: Windows 11 (build 22000 or newer), 64-bit. No runtime or
dependency installation is needed.

### Portable use

The release executable can also be run directly. By default data is stored in
`%APPDATA%\Chronos`. To use a portable folder, set `CHRONOS_DATA_DIR` before
launching:

```powershell
$env:CHRONOS_DATA_DIR = "D:\ChronosData"
.\Chronos.exe
```

## Data

| File | Purpose |
| --- | --- |
| `%APPDATA%\Chronos\chronos.db` | SQLite database (apps, sessions, hourly totals) |
| `%APPDATA%\Chronos\config.json` | User settings |
| `%APPDATA%\Chronos\chronos.log` | Diagnostic log |

Chronos does not send any data anywhere. Everything stays on the machine.

## Build from source

Requirements:

- Windows 11 x64
- [Rust](https://rustup.rs/) stable with the MSVC toolchain
- Visual Studio 2022 Build Tools (C++ workload)
- [Inno Setup 6](https://jrsoftware.org/isinfo.php) — only for the installer

```powershell
cargo build --release
# binary: target\release\chronos.exe

cargo test
```

Build the installer:

```powershell
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" installer\chronos.iss
# installer: installer\output\Chronos_Setup.exe
```

See [docs/BUILD.md](docs/BUILD.md) for details and
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the internal design.

## Configuration

`config.json` is created on first run. All fields are optional; missing values
fall back to defaults.

```json
{
  "theme": "dark",
  "backdrop": "mica",
  "start_with_windows": false,
  "start_minimized": false,
  "show_tray_icon": true,
  "tracking_enabled": true,
  "poll_interval_ms": 1000,
  "window_refresh_secs": 3,
  "session_grace_secs": 120,
  "idle_threshold_secs": 300,
  "data_retention_days": 0,
  "exclude_system_apps": true,
  "excluded_apps": [],
  "group_child_processes": true
}
```

- `theme`: `dark`, `light` or `system`.
- `backdrop`: `none`, `mica`, `mica_alt` or `acrylic`.
- `data_retention_days`: `0` keeps everything.
- `excluded_apps`: executable names such as `spotify.exe`, case-insensitive.

Most options can be changed from the **Configuración** section without editing
the file.

## How time is counted

Chronos samples the foreground window and the set of visible top-level windows.
A session accumulates foreground time while the app owns the foreground window,
and background time while it is open but not focused. Only applications that
already have a session can accrue background time, so launchers and short-lived
helpers do not inflate totals. Each accounting tick is capped, sessions are
split at local midnight, and lock/suspend closes open spans so time is not
double counted after a resume.

## Limitations and honest notes

- **Translucency depends on the desktop.** Mica/Acrylic are requested through
  `DwmSetWindowAttribute`. They work on Windows 11 with a supported compositor;
  they are not guaranteed under every Windhawk mod or third-party theme. The
  window remains usable when a backdrop is unavailable.
- Time is sampled, not kernel-hooked: very short foreground flashes (well under
  one poll interval) may be missed. Accuracy is prioritized over artificially
  low CPU use, but the defaults are deliberately light.
- Idle detection uses the Windows last-input timer and an inactivity threshold;
  it is not a semantic notion of "working".
- Only the interactive user session that runs Chronos is tracked. Fast User
  Switching sessions are independent.
- The UI is currently in Spanish. English localization is on the roadmap.
- Icons are captured at 48 px for storage efficiency.
- The app targets Windows 11. Windows 10 may work but is not tested.

## Project layout

```
src/
  app.rs            application state and eframe integration
  main.rs           entry point, logging, single instance, viewport
  config/           settings and paths
  core/             session accounting, statistics, tracker thread
  database/         SQLite schema, migrations, queries
  system_tray/      tray icon and menu
  ui/               theme, widgets and the five sections
  windows/          Win32/UWP identity, foreground, icons, events, backdrop
assets/             logo, application and tray icons, manifest
installer/          Inno Setup script
docs/               architecture and build documentation
```

## License

MIT — see [LICENSE](LICENSE).
