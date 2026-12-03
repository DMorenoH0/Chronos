# Chronos recovery and memory status

This document records how Chronos 1.1.0 reduced its memory footprint in the
tray/minimized state without changing tracking accuracy or the visible UI.

## Why this was looked at

Chronos is meant to stay open all day in the system tray. A background utility
should release the resources it only needs while its window is on screen. The
original 1.0.0 build kept the UI caches, icon textures, live application list
and the repaint loop alive while the window was hidden, and it re-queried every
section of the application on each refresh.

## What was measured

Two metrics are reported because Windows treats them differently:

- **Working set** — resident pages (what Task Manager calls "Memory").
- **Private bytes** — committed private virtual memory. It includes pages that
  Windows has paged out, so it stays higher than the working set.

Both were sampled every 15 s with `scripts/measure-memory.ps1` on a release
build. The window was left open for 5 minutes, then closed to the tray
(`Visible(false)`, tracking continues) for 10 minutes. The database was an
isolated `CHRONOS_DATA_DIR`, so the numbers do not depend on the user's history
size. No `EmptyWorkingSet` or other artificial trimming was used.

Baseline (Chronos 1.0.0, release):

| Phase | Working set | Private bytes | Notes |
| --- | --- | --- | --- |
| 5 min open | 112.3 – 117.8 MB | 136.4 – 146.1 MB | idle, window visible |
| 10 min minimized | 120.9 – 122.0 MB | 145.5 – 145.7 MB | flat, no growth |

Private working set (the metric closest to the 62.7 MB figure quoted for the
first build) was **66.1 MB** after the window had been hidden for a while.

CPU was about 3.4 s over roughly 7 minutes of wall time (~0.8 % of one core),
including the tracker's 1 s accounting tick.

## What changed

### Hidden window

- eframe is allowed to run in logic-only mode when the window is hidden.
  No repaint timer is scheduled while minimized; tray clicks, the tray menu, a
  second instance and system events wake the loop on demand.
- The first hidden pass drops the per-section query results, the icon texture
  cache and the UI's copy of the live application list.
- The tracker keeps running on its own thread with the same 1 s accounting
  tick, window scan and batched SQLite writes. Accuracy is unchanged.

### Queries and caches

- Each section only queries the data it renders (dashboard, applications,
  statistics, history or settings) instead of loading all of them every 2 s.
- Refreshes are throttled to 5 s, and the settings list no longer loads icon
  BLOBs for 200 applications (only names and paths, capped at 120 rows).
- The icon cache is a bounded LRU (96 textures) instead of growing forever.
- SQLite page cache was reduced from 4 MB to 2 MB per connection.

### Rendering and allocation

- Sub-pixel glyph binning is disabled. It kept up to four atlas copies of every
  glyph; the visual difference is negligible and the font atlas is smaller.
- The tray tooltip is only updated when its text changes, and hovering the tray
  icon refreshes it without leaving a periodic timer running.
- The tracker updates the shared snapshot in place instead of rebuilding and
  reallocating it every second.
- The process map, executable-path map and live GUI list are reused or trimmed
  instead of being reallocated/kept forever.
- eframe's X11/Wayland features were removed (irrelevant on Windows), which also
  removes unused code from the executable.

An alternative allocator (mimalloc) was evaluated but not adopted: the measured
working set is dominated by the GPU driver, shared DLLs and egui's font/UI
buffers, not by allocator fragmentation. Adding a second allocator would not
change the numbers that matter and would increase the binary.

## Optimized build

The optimized 1.1.0 build was measured with exactly the same script and data
directory:

| Phase | Private working set | Working set | Private bytes |
| --- | --- | --- | --- |
| 5 min open | 61.3 – 62.1 MB | 115.7 – 116.7 MB | ~141.9 MB |
| 10 min minimized | 65.4 – 65.9 MB | 120.5 – 120.9 MB | ~145.2 MB |

Comparison with 1.0.0:

| Metric | 1.0.0 | 1.1.0 | Change |
| --- | --- | --- | --- |
| Hidden private working set | 66.1 MB | 65.4 MB | −0.7 MB |
| Hidden private bytes | 145.7 MB | 145.2 MB | −0.5 MB |
| Hidden CPU over 585 s | 4.19 s | 3.03 s | −28 % |
| Growth over 10 min hidden | none | none | — |

The resident-memory change is small on purpose: after the caches are released,
what remains is not Chronos data. A `VirtualQueryEx` walk of the process shows
its largest private regions are three GPU/driver allocations (31 MB, 30 MB and
14 MB, the last one a write-combined WGL buffer), not the application's lists.
As a control, a blank eframe 0.37 window compiled with the same release profile
measured 43–96 MB of private working set on this machine depending on which GPU
the driver selected. Chronos therefore sits close to the runtime floor; the
remaining RAM is the OpenGL/egui runtime, which cannot be released without
destroying and recreating the window and GL context (a rewrite the project
deliberately avoids).

What did improve measurably is idle behaviour: no repaint timer while hidden,
bounded caches, tab-scoped queries and about 28 % less background CPU, with the
same tracking output.

## Verification

- `cargo fmt`, `cargo check`, `cargo test` (27 tests) and a release build pass.
- Tracking was verified with the isolated data directory: sessions continue to
  be written while the window is hidden, and foreground/background time is
  still attributed.
- Single-instance activation and the tray menu still work.
- No continuous growth was observed in either phase.
