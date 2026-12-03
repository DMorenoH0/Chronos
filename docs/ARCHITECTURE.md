# Architecture

Chronos is a native Rust application built on `eframe`/`egui` and a small set of
Win32 APIs. It is split into three independent concerns:

1. **Monitoring engine** — a dedicated thread that samples the desktop, owns
   the SQLite writer connection, and never depends on the UI being visible.
2. **User interface** — an `eframe` application that reads an immutable snapshot
   and a read-only SQLite connection.
3. **Platform glue** — foreground events, session notifications, tray, icon
   extraction and window backdrops.

```
┌──────────────────────────────┐        ┌───────────────────────────┐
│  Windows events thread       │        │  UI thread (eframe/egui)  │
│  SetWinEventHook             │        │  Dashboard / Apps / ...   │
│  WTS session notifications   │        │  read-only SQLite conn    │
│  WM_POWERBROADCAST           │        │  Arc<Mutex<Snapshot>>     │
└──────────────┬───────────────┘        └─────────────▲─────────────┘
               │ system events                        │ snapshot + queries
               ▼                                      │
┌──────────────────────────────────────────────────────┴─────────────┐
│  Tracker thread                                                    │
│  1 s accounting tick · periodic window scan · 5 s batched flush     │
│  SessionTracker (foreground/background spans)                      │
│  Database writer (WAL)                                             │
└────────────────────────────────────────────────────────────────────┘
```

## Threads and data flow

| Thread | Responsibility |
| --- | --- |
| `chronos-tracker` | Samples foreground and visible windows, updates spans, writes SQLite every 5 s. |
| Native event listener | Hidden message window; receives foreground, lock/unlock and power events and forwards them to the tracker. |
| Activation listener | Named event used by a second instance to ask the primary instance to show its window. |
| UI thread | `eframe` event loop, SQLite reads, tray actions. |

The tracker publishes a `TrackerSnapshot` behind `Arc<Mutex<_>>`. The UI copies
it once per frame; the lock is never held while painting. Database writes are
batched to avoid a transaction per tick.

## Application identity

Windows exposes processes, but users think in applications. The identity
resolver (`src/windows/app_identity.rs`) applies this order:

1. **UWP / packaged apps** — read `PKEY_AppUserModel_ID` through
   `SHGetPropertyStoreForWindow`. The AppUserModelID groups every window and
   process of the package.
2. **Child/helper processes** — if the process was launched by a known
   application and `group_child_processes` is enabled, walk the parent chain
   (Toolhelp snapshot) until an owning application is found.
3. **Win32 applications** — the lower-case executable path is the identity.
   Multiple processes of the same executable therefore share one entry.

System processes, services, drivers and antivirus are filtered before they can
create a session. Exclusions are applied against the executable name and the
resolved identity.

## Session accounting

`src/core/session.rs` implements a pure, testable state machine.

- Each app has at most one live `Span` with `foreground` and `background`
  seconds.
- A tick adds foreground time to the app owning the foreground window.
- Visible apps with an existing span accrue background time; apps without a
  span do not.
- A grace period keeps minimized/tray apps open instead of creating a new span
  on every focus change.
- A tick delta is capped at 5 seconds to avoid counting time after a stall or a
  resume.
- Spans are split when the local day changes.
- Lock, suspend and explicit pause close all spans; the next tick starts fresh.

The tracker maps spans to database rows and updates them incrementally. Totals
are derived from both closed sessions and the live span, so the UI is current
without double counting.

## Database

SQLite in WAL mode. Schema v1:

```sql
apps(id, app_id UNIQUE, name, exe_path, icon_png, last_seen)
sessions(id, app_id, start_ts, end_ts, foreground_secs, background_secs, day)
hourly(day, hour, app_id, foreground_secs, background_secs,
       PRIMARY KEY(day, hour, app_id))
```

Indexes cover `sessions(day)`, `sessions(start_ts)`, `sessions(app_id,
start_ts)`, `hourly(day)` and `apps(name)`. Migrations are ordered SQL batches
tracked with `PRAGMA user_version` and applied on the writer connection at
startup.

The UI opens a separate read-only connection (WAL allows concurrent readers),
queries only the rows needed by the active section, refreshes about every five
seconds, and keeps icons in a bounded in-memory cache.

## Native events

`src/windows/events.rs` creates a hidden top-level window and:

- installs `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)`;
- registers `WTSRegisterSessionNotification` for lock/unlock;
- handles `WM_POWERBROADCAST` for suspend/resume.

The hook callback only converts the native event into a small enum and sends it
over a `crossbeam-channel`; no accounting work runs on the Windows callback
thread. If the listener cannot start, the tracker still works using its periodic
scan.

## UI

`src/ui/theme.rs` builds a Fluent-inspired palette and style rather than using
egui defaults. `src/ui/widgets.rs` contains the card, KPI, pill, toggle,
segmented control, navigation icons and icon cache used by all sections.

The main window is rendered as one root `Ui` with a left navigation panel, a
top bar and a central panel. Settings edits are applied optimistically and
saved atomically (`config.json.tmp` → rename).

When the window is hidden to the tray, eframe runs in logic-only mode: no
repaint timer is scheduled and the section data, live list and icon textures
are released. Tray interactions, second-instance activation and system events
wake the loop on demand; the tracker thread keeps running independently. See
[RECOVERY_STATUS.md](../RECOVERY_STATUS.md) for measurements.

Backdrops use `DwmSetWindowAttribute` with `DWMWA_SYSTEMBACKDROP_TYPE`:

| Setting | Value |
| --- | --- |
| `none` | opaque window |
| `mica` | Mica (2) |
| `mica_alt` | Mica Alt / tabbed (4) |
| `acrylic` | Acrylic / transient (3) |

Dark title bar, rounded corners and `DwmExtendFrameIntoClientArea` are applied
at the same time. Failures are ignored so the window still renders.

## Tray and lifecycle

`tray-icon` + `muda` provide the notification icon and menu. Tray callbacks are
queued as `TrayAction` values and processed on the UI thread. Closing the window
intercepts `ViewportCommand::Close`, hides it and keeps the tracker alive.
Choosing **Salir** sets a quitting flag and closes the viewport for real, which
drops the tracker handle and flushes pending sessions.

The single-instance guard uses a named mutex. A secondary process signals the
named activation event and exits immediately.

## Testing

Unit tests cover:

- settings sanitation and exclusions;
- migrations idempotency and database aggregation/purge/icon round-trips;
- session foreground/background separation, grace period, pause, cap, midnight
  split and background-only rules;
- live application merging and total monotonicity;
- date/format helpers;
- process filtering and icon extraction on a known Windows binary;
- window enumeration smoke test.

Run with `cargo test`.
