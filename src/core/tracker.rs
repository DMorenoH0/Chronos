//! The monitoring engine.
//!
//! A single dedicated thread owns the SQLite writer connection and combines:
//! * instant WinEvent-based foreground notifications,
//! * a light periodic window scan (default: 3 s) to discover open apps,
//! * a 1 s accounting tick that never adds more than a few seconds per step,
//! * batched SQLite writes (default: every 5 s).
//!
//! The UI reads a shared snapshot and its own read-only SQLite connection, so
//! monitoring keeps working while the window is hidden.

use crate::config::Settings;
use crate::core::application::LiveApp;
use crate::core::session::{day_string, SessionTracker, SpanEvent};
use crate::database::Database;
use crate::windows::app_identity::{IdentityResolver, ResolvedApp};
use crate::windows::events::SystemEvent;
use crate::windows::process_info::ProcEntry;
use crate::windows::{foreground, icon, process_info, windows_enum};
use chrono::Local;
use crossbeam_channel::{Receiver, Sender};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const FLUSH_INTERVAL: Duration = Duration::from_secs(5);
const ICON_RETRY: Duration = Duration::from_secs(600);
const ICON_SIZE: u32 = 48;

#[derive(Debug, Clone, Default)]
pub struct TrackerSnapshot {
    pub tracking: bool,
    pub paused: bool,
    pub locked: bool,
    pub idle: bool,
    pub foreground_name: Option<String>,
    pub live: Vec<LiveApp>,
    pub today_foreground: f64,
    pub today_background: f64,
    pub apps_open: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum TrackerCommand {
    Pause(bool),
    Reload(Settings),
    PurgeBefore(String),
    DeleteAll,
    Shutdown,
}

pub struct TrackerHandle {
    pub commands: Sender<TrackerCommand>,
    pub snapshot: Arc<Mutex<TrackerSnapshot>>,
    join: Option<JoinHandle<()>>,
}

impl TrackerHandle {
    pub fn send(&self, command: TrackerCommand) {
        let _ = self.commands.send(command);
    }

    pub fn shutdown(&mut self) {
        let _ = self.commands.send(TrackerCommand::Shutdown);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for TrackerHandle {
    fn drop(&mut self) {
        let _ = self.commands.send(TrackerCommand::Shutdown);
    }
}

pub fn spawn(
    settings: Settings,
    db_path: PathBuf,
    system_rx: Receiver<SystemEvent>,
) -> TrackerHandle {
    let (command_tx, command_rx) = crossbeam_channel::unbounded();
    let snapshot = Arc::new(Mutex::new(TrackerSnapshot {
        tracking: settings.tracking_enabled,
        ..Default::default()
    }));
    let snapshot_handle = Arc::clone(&snapshot);

    let join = std::thread::Builder::new()
        .name("chronos-tracker".into())
        .spawn(move || {
            // COM is needed for SHGetPropertyStoreForWindow (UWP AppUserModelID).
            let com = ComGuard::new();
            match Database::open(&db_path) {
                Ok(db) => {
                    log::info!("tracker started (database {})", db_path.display());
                    let mut tracker =
                        Tracker::new(settings, db, snapshot_handle, command_rx, system_rx);
                    tracker.run();
                }
                Err(err) => {
                    log::error!("cannot open database: {err}");
                    if let Ok(mut snapshot) = snapshot_handle.lock() {
                        snapshot.error = Some(format!("No se pudo abrir la base de datos: {err}"));
                    }
                }
            }
            drop(com);
        })
        .expect("spawning tracker thread");

    TrackerHandle {
        commands: command_tx,
        snapshot,
        join: Some(join),
    }
}

struct ComGuard {
    initialized: bool,
}

impl ComGuard {
    fn new() -> Self {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
        let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
        Self { initialized }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.initialized {
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        }
    }
}

struct Tracker {
    settings: Settings,
    db: Database,
    resolver: IdentityResolver,
    sessions: SessionTracker,
    snapshot: Arc<Mutex<TrackerSnapshot>>,
    command_rx: Receiver<TrackerCommand>,
    system_rx: Receiver<SystemEvent>,

    procs: HashMap<u32, ProcEntry>,
    windows: Vec<windows_enum::WindowInfo>,
    app_windows: HashMap<String, isize>,
    app_exe_paths: HashMap<String, Option<String>>,
    open_apps: HashSet<String>,
    foreground: Option<ResolvedApp>,

    span_rows: HashMap<String, i64>,
    pending_hourly: HashMap<(String, u32, String), (f64, f64)>,
    icon_attempts: HashMap<String, Instant>,
    icon_ok: HashSet<String>,

    paused: bool,
    locked: bool,
    suspended: bool,
    idle: bool,
    needs_scan: bool,
    last_scan: Instant,
    last_flush: Instant,
    last_state_change: Instant,
    last_error: Option<String>,
    started_at: i64,
}

impl Tracker {
    fn new(
        settings: Settings,
        db: Database,
        snapshot: Arc<Mutex<TrackerSnapshot>>,
        command_rx: Receiver<TrackerCommand>,
        system_rx: Receiver<SystemEvent>,
    ) -> Self {
        let now = Local::now().timestamp();
        let mut sessions = SessionTracker::new(now);
        let today = day_string(now);
        match db.totals_between(&today, &today) {
            Ok((fg, bg)) => sessions.set_closed_totals(fg as f64, bg as f64),
            Err(err) => log::warn!("cannot load today's totals: {err}"),
        }
        let resolver = IdentityResolver::new(settings.clone());
        Self {
            settings,
            db,
            resolver,
            sessions,
            snapshot,
            command_rx,
            system_rx,
            procs: HashMap::new(),
            windows: Vec::new(),
            app_windows: HashMap::new(),
            app_exe_paths: HashMap::new(),
            open_apps: HashSet::new(),
            foreground: None,
            span_rows: HashMap::new(),
            pending_hourly: HashMap::new(),
            icon_attempts: HashMap::new(),
            icon_ok: HashSet::new(),
            paused: false,
            locked: false,
            suspended: false,
            idle: false,
            needs_scan: true,
            last_scan: Instant::now() - Duration::from_secs(3600),
            last_flush: Instant::now(),
            last_state_change: Instant::now(),
            last_error: None,
            started_at: now,
        }
    }

    fn run(&mut self) {
        loop {
            let poll = self.settings.poll_interval();
            crossbeam_channel::select! {
                recv(self.command_rx) -> message => {
                    match message {
                        Ok(command) => {
                            if !self.handle_command(command) {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                recv(self.system_rx) -> message => {
                    if let Ok(event) = message {
                        self.handle_system_event(event);
                    }
                }
                default(poll) => {}
            }
            self.tick();
        }
        self.shutdown_flush();
        log::info!("tracker stopped");
    }

    fn handle_command(&mut self, command: TrackerCommand) -> bool {
        let now = Local::now().timestamp();
        match command {
            TrackerCommand::Pause(paused) => {
                if paused != self.paused {
                    self.paused = paused;
                    self.last_state_change = Instant::now();
                    if paused {
                        let events = self.sessions.close_all(now);
                        self.apply_events(events, now);
                        self.flush(now);
                    } else {
                        self.sessions.skip_time(now);
                        self.needs_scan = true;
                    }
                }
            }
            TrackerCommand::Reload(settings) => {
                let was_paused = self.paused;
                self.settings = settings.clone();
                self.resolver.set_settings(settings);
                self.needs_scan = true;
                if self.paused != was_paused {
                    self.paused = was_paused;
                }
                if !self.settings.tracking_enabled {
                    let events = self.sessions.close_all(now);
                    self.apply_events(events, now);
                    self.flush(now);
                }
            }
            TrackerCommand::PurgeBefore(day) => match self.db.purge_before(&day) {
                Ok(removed) => {
                    log::info!("purged {removed} sessions before {day}");
                    self.reload_closed_totals();
                }
                Err(err) => self.last_error = Some(format!("Error al purgar datos: {err}")),
            },
            TrackerCommand::DeleteAll => {
                let events = self.sessions.close_all(now);
                self.apply_events(events, now);
                self.span_rows.clear();
                self.pending_hourly.clear();
                self.icon_ok.clear();
                self.icon_attempts.clear();
                match self.db.delete_all() {
                    Ok(()) => {
                        self.sessions = SessionTracker::new(now);
                        log::info!("all tracking data deleted");
                    }
                    Err(err) => self.last_error = Some(format!("Error al borrar datos: {err}")),
                }
            }
            TrackerCommand::Shutdown => {
                self.flush(now);
                return false;
            }
        }
        true
    }

    fn handle_system_event(&mut self, event: SystemEvent) {
        let now = Local::now().timestamp();
        match event {
            SystemEvent::ForegroundChanged => {
                self.needs_scan = true;
            }
            SystemEvent::SessionLocked | SystemEvent::Suspended => {
                let already = self.locked || self.suspended;
                self.locked |= matches!(event, SystemEvent::SessionLocked);
                self.suspended |= matches!(event, SystemEvent::Suspended);
                self.last_state_change = Instant::now();
                if !already {
                    let events = self.sessions.close_all(now);
                    self.apply_events(events, now);
                    self.flush(now);
                }
            }
            SystemEvent::SessionUnlocked => {
                self.locked = false;
                self.sessions.skip_time(now);
                self.needs_scan = true;
                self.last_state_change = Instant::now();
            }
            SystemEvent::Resumed => {
                self.suspended = false;
                self.sessions.skip_time(now);
                self.needs_scan = true;
                self.last_state_change = Instant::now();
            }
        }
    }

    fn tracking_active(&self) -> bool {
        self.settings.tracking_enabled && !self.paused && !self.locked && !self.suspended
    }

    fn tick(&mut self) {
        let now = Local::now().timestamp();

        if !self.tracking_active() {
            self.idle = false;
            if self.sessions.spans().next().is_some() {
                // Sessions should already be closed on pause/lock; this is a
                // safety net for settings toggled mid-flight.
                let events = self.sessions.close_all(now);
                self.apply_events(events, now);
            }
            self.publish(now);
            return;
        }

        if self.needs_scan || self.last_scan.elapsed() >= self.settings.window_refresh() {
            self.scan_windows();
            self.needs_scan = false;
        }

        let foreground_app = foreground::foreground_window()
            .and_then(|window| self.resolver.resolve_window(&window, &self.procs));
        self.foreground = foreground_app;

        let idle_threshold = self.settings.idle_threshold_secs.saturating_mul(1000) as u32;
        self.idle = idle_threshold > 0 && foreground::idle_millis() >= idle_threshold;

        let foreground_ref = if self.idle {
            None
        } else {
            self.foreground
                .as_ref()
                .map(|app| (app.app_id.as_str(), app.name.as_str()))
        };

        let outcome = self.sessions.update(
            now,
            foreground_ref,
            &self.open_apps,
            self.settings.session_grace_secs as i64,
            !self.idle,
        );
        for delta in outcome.deltas {
            let entry = self
                .pending_hourly
                .entry((delta.day, delta.hour, delta.app_id))
                .or_insert((0.0, 0.0));
            entry.0 += delta.foreground;
            entry.1 += delta.background;
        }
        self.apply_events(outcome.events, now);

        if self.last_flush.elapsed() >= FLUSH_INTERVAL {
            self.flush(now);
        }
        self.publish(now);
    }

    fn scan_windows(&mut self) {
        self.last_scan = Instant::now();
        process_info::process_map_into(&mut self.procs);
        self.windows = windows_enum::open_windows();
        let mut open_apps = HashSet::with_capacity(self.windows.len());
        self.app_windows.clear();

        for window in &self.windows {
            let Some(app) = self.resolver.resolve_window(window, &self.procs) else {
                continue;
            };
            if open_apps.insert(app.app_id.clone()) {
                self.app_windows.insert(app.app_id.clone(), window.hwnd);
                self.app_exe_paths
                    .insert(app.app_id.clone(), app.exe_path.clone());
            }
        }
        // Do not keep executable metadata for applications that are no longer
        // open; the set is repopulated by the next scan.
        self.app_exe_paths
            .retain(|app_id, _| open_apps.contains(app_id));
        self.open_apps = open_apps;
    }

    fn apply_events(&mut self, events: Vec<SpanEvent>, now: i64) {
        for event in events {
            match event {
                SpanEvent::Started(span) => {
                    let exe_path = self.app_exe_paths.get(&span.app_id).cloned().flatten();
                    let app_id = span.app_id.clone();
                    if let Err(err) =
                        self.db
                            .upsert_app(&app_id, &span.name, exe_path.as_deref(), None, now)
                    {
                        log::warn!("upsert app failed: {err}");
                        continue;
                    }
                    match self.db.insert_span(&app_id, span.start_ts, &span.day) {
                        Ok(row) => {
                            self.span_rows.insert(app_id.clone(), row);
                            self.capture_icon(&app_id);
                        }
                        Err(err) => log::warn!("insert session failed: {err}"),
                    }
                    self.last_flush = Instant::now();
                }
                SpanEvent::Closed(span) => {
                    if let Some(row) = self.span_rows.remove(&span.app_id) {
                        if let Err(err) =
                            self.db
                                .update_span(row, span.end_ts, span.foreground, span.background)
                        {
                            log::warn!("closing session failed: {err}");
                        }
                    }
                    self.last_flush = Instant::now() - FLUSH_INTERVAL;
                }
            }
        }
    }

    /// Extracts and persists the real icon of an app (once, retried on failure).
    fn capture_icon(&mut self, app_id: &str) {
        if self.icon_ok.contains(app_id) {
            return;
        }
        if let Some(attempt) = self.icon_attempts.get(app_id) {
            if attempt.elapsed() < ICON_RETRY {
                return;
            }
        }
        self.icon_attempts
            .insert(app_id.to_string(), Instant::now());

        match self.db.icon_for(app_id) {
            Ok(Some(_)) => {
                self.icon_ok.insert(app_id.to_string());
                return;
            }
            Ok(None) => {}
            Err(err) => log::warn!("reading icon failed: {err}"),
        }

        let hwnd = self
            .app_windows
            .get(app_id)
            .copied()
            .map(|raw| windows::Win32::Foundation::HWND(raw as *mut std::ffi::c_void));
        let exe_path = self
            .app_exe_paths
            .get(app_id)
            .and_then(|path| path.as_ref())
            .map(PathBuf::from);

        let Some(image) = hwnd
            .and_then(|hwnd| icon::icon_for_window(hwnd, exe_path.as_deref(), ICON_SIZE))
            .or_else(|| {
                exe_path
                    .as_deref()
                    .and_then(|path| icon::icon_for_path(path, ICON_SIZE))
            })
        else {
            return;
        };

        if let Some(png) = image.to_png() {
            if let Err(err) = self.db.store_icon(app_id, &png) {
                log::warn!("storing icon failed: {err}");
            } else {
                self.icon_ok.insert(app_id.to_string());
            }
        }
    }

    fn flush(&mut self, now: i64) {
        for span in self.sessions.spans() {
            if let Some(row) = self.span_rows.get(&span.app_id) {
                let end = span.end_ts.max(now);
                if let Err(err) = self
                    .db
                    .update_span(*row, end, span.foreground, span.background)
                {
                    log::warn!("session flush failed: {err}");
                }
            }
        }
        let pending = std::mem::take(&mut self.pending_hourly);
        for ((day, hour, app_id), (foreground, background)) in pending {
            if let Err(err) = self
                .db
                .add_hourly(&day, hour, &app_id, foreground, background)
            {
                log::warn!("hourly flush failed: {err}");
            }
        }
        self.last_flush = Instant::now();
    }

    fn reload_closed_totals(&mut self) {
        let today = day_string(Local::now().timestamp());
        match self.db.totals_between(&today, &today) {
            Ok((fg, bg)) => self.sessions.set_closed_totals(fg as f64, bg as f64),
            Err(err) => log::warn!("reloading totals failed: {err}"),
        }
    }

    fn publish(&mut self, _now: i64) {
        let (today_foreground, today_background) = self.sessions.today_totals();
        // Update the shared snapshot in place. This reuses the live-vector
        // capacity and the existing strings instead of rebuilding and
        // reallocating the whole snapshot on every one-second tick.
        if let Ok(mut shared) = self.snapshot.lock() {
            shared.tracking = self.settings.tracking_enabled;
            shared.paused = self.paused;
            shared.locked = self.locked;
            shared.idle = self.idle;
            shared.today_foreground = today_foreground;
            shared.today_background = today_background;
            shared.apps_open = self.open_apps.len();
            match self.foreground.as_ref().map(|app| app.name.as_str()) {
                Some(name) => match &mut shared.foreground_name {
                    Some(existing) if existing == name => {}
                    slot => *slot = Some(name.to_owned()),
                },
                None => shared.foreground_name = None,
            }
            match &self.last_error {
                Some(err) => {
                    if shared.error.as_deref() != Some(err.as_str()) {
                        shared.error = Some(err.clone());
                    }
                }
                None => shared.error = None,
            }

            shared.live.clear();
            shared
                .live
                .extend(self.sessions.spans().map(|span| LiveApp {
                    app_id: span.app_id.clone(),
                    name: span.name.clone(),
                    foreground_secs: span.foreground,
                    background_secs: span.background,
                }));
            shared.live.sort_by(|a, b| {
                b.total_secs()
                    .total_cmp(&a.total_secs())
                    .then_with(|| a.name.cmp(&b.name))
            });
        }
        let _ = self.started_at;
    }

    fn shutdown_flush(&mut self) {
        let now = Local::now().timestamp();
        let events = self.sessions.close_all(now);
        self.apply_events(events, now);
        self.flush(now);
        self.db.checkpoint();
        self.publish(now);
    }
}

/// The event channel is intentionally disconnected from the tracker handle: the
/// native listener owns the sender for the whole process lifetime.
pub fn system_channel() -> (Sender<SystemEvent>, Receiver<SystemEvent>) {
    crossbeam_channel::unbounded()
}
