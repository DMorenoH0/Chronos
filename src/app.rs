//! Main application state and eframe integration.

use crate::config::{config_path, data_dir, database_path, BackdropMode, Settings};
use crate::core::statistics::{date_range, day_string, fill_days, today};
use crate::core::tracker::{TrackerCommand, TrackerHandle, TrackerSnapshot};
use crate::database::models::{AppUsage, DayTotal, SessionRow};
use crate::database::Database;
use crate::system_tray::{Tray, TrayAction};
use crate::ui::theme;
use crate::ui::widgets::IconCache;
use chrono::{Datelike, NaiveDate};
use crossbeam_channel::Receiver as CrossbeamReceiver;
use egui::{Context, RichText};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Set once at startup so background threads (tray, second-instance
/// activation) can wake the event loop without polling.
static WAKE_CONTEXT: OnceLock<Context> = OnceLock::new();

pub fn wake_ui() {
    if let Some(ctx) = WAKE_CONTEXT.get() {
        ctx.request_repaint();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Dashboard,
    Applications,
    Statistics,
    History,
    Settings,
}

impl Tab {
    pub fn title(self) -> &'static str {
        match self {
            Tab::Dashboard => "Dashboard",
            Tab::Applications => "Aplicaciones",
            Tab::Statistics => "Estadísticas",
            Tab::History => "Historial",
            Tab::Settings => "Configuración",
        }
    }
}

#[derive(Default)]
pub struct UiData {
    pub today_apps: Vec<AppUsage>,
    pub week: Vec<DayTotal>,
    pub hourly: [(f64, f64); 24],
    pub range_apps: Vec<AppUsage>,
    pub range_days: Vec<DayTotal>,
    pub history_sessions: Vec<SessionRow>,
    pub history_totals: Option<DayTotal>,
    pub month_totals: Vec<DayTotal>,
    pub known_apps: Vec<AppUsage>,
    pub app_detail: Vec<DayTotal>,
    pub session_count: i64,
    pub db_bytes: u64,
    pub refreshed: Option<Instant>,
    pub key: String,
    /// Section whose data is currently resident. Other sections are dropped so
    /// Chronos never keeps the whole history and all icons in memory at once.
    pub tab: Option<Tab>,
}

impl UiData {
    #[allow(clippy::too_many_arguments)]
    fn refresh(
        &mut self,
        db: &Database,
        today: NaiveDate,
        stats_days: i64,
        history_day: NaiveDate,
        history_month: (i32, u32),
        selected_app: Option<&str>,
        tab: Tab,
    ) {
        let key = format!(
            "{tab:?}|{today}|{stats_days}|{history_day}|{}-{}|{selected_app:?}",
            history_month.0, history_month.1
        );
        let today_str = day_string(today);

        // Drop the previous section's rows when switching tabs. Queries below
        // only populate what the active section actually renders.
        if self.tab != Some(tab) {
            *self = UiData::default();
            self.tab = Some(tab);
        }

        match tab {
            Tab::Dashboard => {
                self.today_apps = db
                    .apps_between(&today_str, &today_str)
                    .unwrap_or_else(|err| {
                        log::warn!("query today apps: {err}");
                        Vec::new()
                    });

                let week_days = date_range(today, 7);
                let week_totals = db
                    .day_totals(&day_string(week_days[0]), &day_string(today))
                    .unwrap_or_default();
                self.week = fill_days(&week_days, &week_totals);

                self.hourly = db
                    .hourly_for_day(&today_str)
                    .map(|rows| {
                        let mut out = [(0.0, 0.0); 24];
                        for (index, (fg, bg)) in rows.iter().enumerate() {
                            out[index] = (*fg as f64, *bg as f64);
                        }
                        out
                    })
                    .unwrap_or([(0.0, 0.0); 24]);
            }
            Tab::Applications => {
                self.today_apps = db
                    .apps_between(&today_str, &today_str)
                    .unwrap_or_else(|err| {
                        log::warn!("query today apps: {err}");
                        Vec::new()
                    });

                if let Some(app_id) = selected_app {
                    let detail_days = date_range(today, 7);
                    let totals = db
                        .app_daily(app_id, &day_string(detail_days[0]), &day_string(today))
                        .unwrap_or_default();
                    self.app_detail = fill_days(&detail_days, &totals);
                } else {
                    self.app_detail.clear();
                }
            }
            Tab::Statistics => {
                let range = date_range(today, stats_days);
                let range_totals = db
                    .day_totals(&day_string(range[0]), &day_string(today))
                    .unwrap_or_default();
                self.range_days = fill_days(&range, &range_totals);
                self.range_apps = db
                    .apps_between(&day_string(range[0]), &day_string(today))
                    .unwrap_or_default();
            }
            Tab::History => {
                let history_str = day_string(history_day);
                self.history_sessions = db.sessions_for_day(&history_str).unwrap_or_default();
                let fg: i64 = self
                    .history_sessions
                    .iter()
                    .map(|s| s.foreground_secs)
                    .sum();
                let bg: i64 = self
                    .history_sessions
                    .iter()
                    .map(|s| s.background_secs)
                    .sum();
                self.history_totals = Some(DayTotal {
                    day: history_str,
                    foreground_secs: fg,
                    background_secs: bg,
                });

                let (year, month) = history_month;
                if let Some(first) = NaiveDate::from_ymd_opt(year, month, 1) {
                    let last = if month == 12 {
                        NaiveDate::from_ymd_opt(year + 1, 1, 1)
                    } else {
                        NaiveDate::from_ymd_opt(year, month + 1, 1)
                    }
                    .and_then(|date| date.pred_opt())
                    .unwrap_or(first);
                    self.month_totals = db
                        .day_totals(&day_string(first), &day_string(last))
                        .unwrap_or_default();
                }
            }
            Tab::Settings => {
                self.known_apps = db.known_apps(120).unwrap_or_default();
                self.session_count = db.session_count().unwrap_or(0);
                self.db_bytes = db.size_bytes();
            }
        }

        self.key = key;
        self.refreshed = Some(Instant::now());
    }
}

pub struct ChronosApp {
    pub settings: Settings,
    config_path: PathBuf,
    pub db: Option<Database>,
    pub snapshot_shared: Arc<Mutex<TrackerSnapshot>>,
    pub snapshot: TrackerSnapshot,
    tracker: TrackerHandle,
    pub icons: IconCache,
    pub pal: theme::Palette,
    pub tab: Tab,
    pub data: UiData,

    pub app_search: String,
    pub app_sort: usize,
    pub selected_app: Option<String>,
    pub stats_period: usize,
    pub history_day: NaiveDate,
    pub history_month: (i32, u32),
    pub purge_days: u32,
    pub new_exclusion: String,
    pub confirm_delete: bool,
    pub quick_summary: bool,
    pub toast: Option<(String, Instant)>,
    tray: Option<Tray>,
    activation_rx: CrossbeamReceiver<()>,
    pub logo: Option<egui::TextureHandle>,
    installed_autostart: bool,
    last_theme: Option<(bool, BackdropMode)>,
    window_handle: Option<isize>,
    hidden: bool,
    quitting: bool,
    ui_released: bool,
    frames: u64,
    start_hidden: bool,
    startup_failed: Option<String>,
}

impl ChronosApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        settings: Settings,
        tracker: TrackerHandle,
        activation_rx: CrossbeamReceiver<()>,
        start_hidden: bool,
    ) -> Self {
        let _ = WAKE_CONTEXT.get_or_init(|| cc.egui_ctx.clone());
        theme::install_fonts(&cc.egui_ctx);
        let dark = theme::effective_dark(settings.theme);
        theme::apply(
            &cc.egui_ctx,
            dark,
            theme::translucent_for(settings.backdrop),
        );

        let logo_bytes = include_bytes!("../assets/icons/chronos-64.png");
        let logo = image::load_from_memory(logo_bytes)
            .ok()
            .map(|image| image.to_rgba8())
            .map(|image| {
                let size = [image.width() as usize, image.height() as usize];
                let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
                cc.egui_ctx
                    .load_texture("chronos-logo", color, egui::TextureOptions::LINEAR)
            });

        let db = match Database::open(&database_path()) {
            Ok(db) => Some(db),
            Err(err) => {
                log::error!("UI database connection failed: {err}");
                None
            }
        };

        let tray_png: &[u8] = include_bytes!("../assets/icons/tray.png");
        let tray = match Tray::create(
            tray_png,
            settings.tracking_enabled,
            "Chronos",
            cc.egui_ctx.clone(),
        ) {
            Ok(tray) => {
                let _ = tray.set_visible(settings.show_tray_icon);
                Some(tray)
            }
            Err(err) => {
                log::error!("tray creation failed: {err}");
                None
            }
        };

        let installed_autostart = crate::windows::autostart::is_enabled();
        let today = today();
        let mut app = Self {
            settings,
            config_path: config_path(),
            db,
            snapshot_shared: Arc::clone(&tracker.snapshot),
            snapshot: TrackerSnapshot::default(),
            tracker,
            icons: IconCache::default(),
            pal: theme::palette(dark, false),
            tab: Tab::Dashboard,
            data: UiData::default(),

            app_search: String::new(),
            app_sort: 0,
            selected_app: None,
            stats_period: 0,
            history_day: today,
            history_month: (today.year(), today.month()),
            purge_days: 90,
            new_exclusion: String::new(),
            confirm_delete: false,
            quick_summary: false,
            toast: None,
            tray,
            activation_rx,
            logo,
            installed_autostart,
            last_theme: None,
            window_handle: None,
            hidden: false,
            quitting: false,
            ui_released: false,
            frames: 0,
            start_hidden,
            startup_failed: None,
        };
        app.refresh_data(true);
        app
    }

    pub fn refresh_data(&mut self, force: bool) {
        let Some(db) = &self.db else {
            return;
        };
        let stats_days = if self.stats_period == 0 { 7 } else { 30 };
        let probe = format!(
            "{:?}|{}|{}|{}|{}-{}|{:?}",
            self.tab,
            today(),
            stats_days,
            self.history_day,
            self.history_month.0,
            self.history_month.1,
            self.selected_app
        );
        if force
            || self.data.key != probe
            || self
                .data
                .refreshed
                .map(|instant| instant.elapsed() > Duration::from_secs(5))
                .unwrap_or(true)
        {
            self.data.refresh(
                db,
                today(),
                stats_days,
                self.history_day,
                self.history_month,
                self.selected_app.as_deref(),
                self.tab,
            );
        }
    }

    pub fn pause_tracking(&mut self, paused: bool) {
        self.tracker.send(TrackerCommand::Pause(paused));
        if let Some(tray) = &mut self.tray {
            tray.set_paused(paused);
        }
        self.toast(if paused {
            "Seguimiento pausado"
        } else {
            "Seguimiento reanudado"
        });
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    pub fn save_settings(&mut self) {
        if let Err(err) = self.settings.save(&self.config_path) {
            log::error!("saving settings: {err}");
            self.toast(format!("No se pudo guardar la configuración: {err}"));
        }
    }

    pub fn apply_settings(&mut self) {
        self.tracker
            .send(TrackerCommand::Reload(self.settings.clone()));
        if self.installed_autostart != self.settings.start_with_windows {
            match crate::windows::autostart::set_enabled(self.settings.start_with_windows) {
                Ok(()) => self.installed_autostart = self.settings.start_with_windows,
                Err(err) => {
                    log::error!("autostart update failed: {err}");
                    self.toast(format!("No se pudo actualizar el inicio automático: {err}"));
                }
            }
        }
        if let Some(tray) = &mut self.tray {
            tray.set_visible(self.settings.show_tray_icon);
        }
        self.last_theme = None;
    }

    pub fn is_excluded(&self, app_id: &str, exe_path: Option<&str>) -> bool {
        if self.settings.is_excluded(app_id, None) {
            return true;
        }
        if let Some(path) = exe_path {
            let lower = path.to_lowercase();
            if self.settings.excluded_apps.iter().any(|entry| {
                entry == &lower
                    || lower.ends_with(&format!("\\{entry}"))
                    || lower.ends_with(&format!("/{entry}"))
            }) {
                return true;
            }
        }
        false
    }

    pub fn toggle_exclusion(&mut self, app_id: &str, exe_path: Option<&str>) {
        let target = exe_path
            .and_then(|path| path.rsplit(['\\', '/']).next())
            .map(|name| name.to_lowercase())
            .unwrap_or_else(|| app_id.to_lowercase());
        if let Some(index) = self
            .settings
            .excluded_apps
            .iter()
            .position(|entry| entry == &target)
        {
            self.settings.excluded_apps.remove(index);
            self.toast("Aplicación incluida de nuevo");
        } else {
            self.settings.excluded_apps.push(target);
            self.toast("Aplicación excluida del seguimiento");
        }
        self.save_settings();
        self.apply_settings();
        self.refresh_data(true);
    }

    pub fn add_exclusion(&mut self, value: &str) {
        let entry = value.trim().to_lowercase();
        if entry.is_empty() {
            return;
        }
        if !self.settings.excluded_apps.contains(&entry) {
            self.settings.excluded_apps.push(entry);
            self.new_exclusion.clear();
            self.save_settings();
            self.apply_settings();
            self.refresh_data(true);
            self.toast("Exclusión añadida");
        }
    }

    pub fn remove_exclusion(&mut self, entry: &str) {
        self.settings.excluded_apps.retain(|value| value != entry);
        self.save_settings();
        self.apply_settings();
        self.refresh_data(true);
    }

    pub fn purge_older_than(&mut self, days: u32) {
        let cutoff = today() - chrono::Duration::days(days.max(1) as i64);
        self.tracker
            .send(TrackerCommand::PurgeBefore(day_string(cutoff)));
        self.toast(format!(
            "Eliminando datos anteriores al {}",
            cutoff.format("%d/%m/%Y")
        ));
        self.refresh_data(true);
    }

    pub fn delete_all_data(&mut self) {
        self.tracker.send(TrackerCommand::DeleteAll);
        self.confirm_delete = false;
        self.icons.clear();
        self.selected_app = None;
        self.data = UiData::default();
        self.toast("Historial eliminado");
        self.refresh_data(true);
    }

    pub fn vacuum_database(&mut self) {
        if let Some(db) = &self.db {
            if let Err(err) = db.vacuum() {
                self.toast(format!("No se pudo compactar: {err}"));
            } else {
                self.toast("Base de datos compactada");
            }
        }
    }

    pub fn open_data_folder(&mut self) {
        let dir = data_dir();
        let _ = std::fs::create_dir_all(&dir);
        if let Err(err) = std::process::Command::new("explorer").arg(&dir).spawn() {
            self.toast(format!("No se pudo abrir la carpeta: {err}"));
        }
    }

    fn handle_close(&mut self, ctx: &Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.hidden = true;
            // Run one more (logic-only) pass so caches are released even if
            // no other event arrives while Chronos sits in the tray.
            ctx.request_repaint();
            log::info!("window hidden; tracking continues in background");
        }
    }

    fn show_window(&mut self, ctx: &Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.hidden = false;
        // eframe uses a logic-only pass while hidden; request a real UI pass.
        ctx.request_repaint();
    }

    /// Releases the per-section query results, icon textures and live list
    /// while Chronos lives only in the tray. Tracking keeps running.
    fn release_ui_memory(&mut self) {
        self.icons.clear();
        self.data = UiData::default();
        // Drop the UI's copy of the live list; the tracker keeps its own.
        self.snapshot.live.clear();
        self.snapshot.live.shrink_to_fit();
        log::info!("UI caches released while minimized");
    }

    fn handle_tray(&mut self, ctx: &Context) {
        let actions = self
            .tray
            .as_ref()
            .map(|tray| tray.poll())
            .unwrap_or_default();
        for action in actions {
            match action {
                TrayAction::Open => {
                    self.show_window(ctx);
                }
                TrayAction::TogglePause => {
                    let paused = self.snapshot.paused;
                    self.pause_tracking(!paused);
                }
                TrayAction::Summary => {
                    self.quick_summary = true;
                    self.show_window(ctx);
                }
                TrayAction::Quit => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if let Some(tray) = &mut self.tray {
            tray.set_paused(self.snapshot.paused || !self.snapshot.tracking);
            let total = self.snapshot.today_foreground + self.snapshot.today_background;
            tray.set_tooltip(&format!(
                "Chronos — hoy {}",
                crate::core::statistics::format_duration(total)
            ));
        }
    }

    fn setup_window_effects(&mut self) {
        if self.window_handle.is_some() {
            return;
        }
        use windows::core::w;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
        unsafe {
            if let Ok(hwnd) = FindWindowW(None, w!("Chronos")) {
                self.window_handle = Some(hwnd.0 as isize);
                let dark = theme::effective_dark(self.settings.theme);
                crate::windows::backdrop::apply(HWND(hwnd.0), self.settings.backdrop, dark);
                log::info!(
                    "native window effects applied (backdrop {:?})",
                    self.settings.backdrop
                );
            }
        }
    }

    fn reapply_theme_if_needed(&mut self, ctx: &Context) {
        let dark = theme::effective_dark(self.settings.theme);
        if self.last_theme != Some((dark, self.settings.backdrop)) {
            let translucent = theme::translucent_for(self.settings.backdrop);
            theme::apply(ctx, dark, translucent);
            self.pal = theme::palette(dark, translucent);
            self.last_theme = Some((dark, self.settings.backdrop));
            if let Some(raw) = self.window_handle {
                use windows::Win32::Foundation::HWND;
                crate::windows::backdrop::apply(
                    HWND(raw as *mut std::ffi::c_void),
                    self.settings.backdrop,
                    dark,
                );
            }
        }
    }

    fn render_toast(&mut self, ctx: &Context) {
        let Some((text, at)) = self.toast.clone() else {
            return;
        };
        let age = at.elapsed();
        if age > Duration::from_secs(4) {
            self.toast = None;
            return;
        }
        let alpha = ((4.0 - age.as_secs_f32()).min(1.0) * 255.0) as u8;
        egui::Area::new(egui::Id::unique("chronos-toast"))
            .anchor(egui::Align2::RIGHT_BOTTOM, [-22.0, -22.0])
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgba_unmultiplied(
                        self.pal.card.r(),
                        self.pal.card.g(),
                        self.pal.card.b(),
                        alpha,
                    ))
                    .stroke(egui::Stroke::new(
                        1.0,
                        egui::Color32::from_rgba_unmultiplied(
                            self.pal.accent.r(),
                            self.pal.accent.g(),
                            self.pal.accent.b(),
                            alpha / 2,
                        ),
                    ))
                    .corner_radius(egui::CornerRadius::same(12))
                    .inner_margin(egui::Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.label(RichText::new(text).size(12.5).color(
                            egui::Color32::from_rgba_unmultiplied(
                                self.pal.text.r(),
                                self.pal.text.g(),
                                self.pal.text.b(),
                                alpha,
                            ),
                        ));
                    });
            });
    }

    fn render_quick_summary(&mut self, ctx: &Context) {
        if !self.quick_summary {
            return;
        }
        let p = self.pal;
        let snapshot = self.snapshot.clone();
        let mut open = true;
        egui::Window::new("Resumen rápido")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::RIGHT_TOP, [-24.0, 24.0])
            .frame(
                egui::Frame::new()
                    .fill(p.card)
                    .stroke(egui::Stroke::new(1.0, p.stroke))
                    .corner_radius(egui::CornerRadius::same(16))
                    .inner_margin(egui::Margin::same(18)),
            )
            .show(ctx, |ui| {
                ui.set_width(280.0);
                ui.label(RichText::new("Hoy en Chronos").size(17.0).strong());
                ui.add_space(4.0);
                let total = snapshot.today_foreground + snapshot.today_background;
                ui.label(
                    RichText::new(crate::core::statistics::format_duration(total))
                        .size(30.0)
                        .strong(),
                );
                ui.label(
                    RichText::new(format!(
                        "Primer plano {} · Segundo plano {}",
                        crate::core::statistics::format_duration(snapshot.today_foreground),
                        crate::core::statistics::format_duration(snapshot.today_background)
                    ))
                    .size(11.0)
                    .color(p.muted),
                );
                ui.add_space(8.0);
                for app in snapshot.live.iter().take(5) {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&app.name).size(12.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(crate::core::statistics::format_duration(
                                    app.total_secs(),
                                ))
                                .size(11.5)
                                .color(p.muted),
                            );
                        });
                    });
                }
                ui.add_space(6.0);
                if ui.button("Ver dashboard").clicked() {
                    self.tab = Tab::Dashboard;
                    self.quick_summary = false;
                }
            });
        if !open {
            self.quick_summary = false;
        }
    }

    fn handle_activation(&mut self, ctx: &Context) {
        while self.activation_rx.try_recv().is_ok() {
            self.show_window(ctx);
            log::info!("activation requested by a second instance");
        }
    }
}

impl eframe::App for ChronosApp {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.handle_activation(ctx);
        if let Ok(snapshot) = self.snapshot_shared.lock() {
            if self.hidden {
                // Only the tray tooltip/pause state matters while hidden; do
                // not clone the live application list that is about to be
                // released anyway.
                self.snapshot.tracking = snapshot.tracking;
                self.snapshot.paused = snapshot.paused;
                self.snapshot.locked = snapshot.locked;
                self.snapshot.idle = snapshot.idle;
                self.snapshot.today_foreground = snapshot.today_foreground;
                self.snapshot.today_background = snapshot.today_background;
                self.snapshot.apps_open = snapshot.apps_open;
                self.snapshot.error = snapshot.error.clone();
                self.snapshot.live.clear();
            } else {
                self.snapshot = snapshot.clone();
            }
        }
        self.handle_tray(ctx);
        if self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        if self.hidden {
            if !self.ui_released {
                self.release_ui_memory();
                self.ui_released = true;
            }
            // Nothing is visible. Do not schedule repaints: tray callbacks,
            // a second instance or a power event wake us on demand.
        } else {
            if self.ui_released {
                self.ui_released = false;
                self.refresh_data(true);
            }
            // One low-frequency tick keeps live durations current. While
            // hidden there is no timer at all.
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        self.frames = self.frames.wrapping_add(1);

        if self.frames == 1 && self.start_hidden {
            if self.tray.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                self.hidden = true;
                ctx.request_repaint();
                log::info!("started minimized to the system tray");
            }
        }

        self.handle_close(&ctx);
        self.reapply_theme_if_needed(&ctx);
        if self.frames % 30 == 0 || self.window_handle.is_none() {
            self.setup_window_effects();
        }
        self.refresh_data(false);

        if let Some(error) = self
            .snapshot
            .error
            .clone()
            .or_else(|| self.startup_failed.clone())
        {
            let danger = self.pal.danger;
            egui::Panel::top("chronos-error")
                .frame(egui::Frame::new().fill(danger.gamma_multiply(0.25)))
                .show(root, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("⚠").color(danger));
                        ui.label(RichText::new(error).size(12.0));
                    });
                });
        }

        crate::ui::sidebar(root, self);
        crate::ui::topbar(root, self);
        crate::ui::central(root, self);
        self.render_quick_summary(&ctx);
        self.render_toast(&ctx);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if theme::translucent_for(self.settings.backdrop) {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            let bg = self.pal.bg;
            [
                bg.r() as f32 / 255.0,
                bg.g() as f32 / 255.0,
                bg.b() as f32 / 255.0,
                1.0,
            ]
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        log::info!("exiting Chronos");
        self.save_settings();
        self.tracker.shutdown();
    }
}
