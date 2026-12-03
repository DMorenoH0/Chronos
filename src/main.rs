//! Chronos — a lightweight Windows 11 screen-time tracker written in Rust.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod core;
mod database;
mod system_tray;
mod ui;
mod windows;

use config::{data_dir, database_path, log_path, BackdropMode, Settings};
use std::io::Write;
use std::sync::{Arc, Mutex};

struct FileLogger {
    file: Mutex<Option<std::fs::File>>,
}

static LOGGER: FileLogger = FileLogger {
    file: Mutex::new(None),
};

impl log::Log for FileLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!(
            "[{}] {:<5} {}\n",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"),
            record.level(),
            record.args()
        );
        if let Ok(mut guard) = self.file.lock() {
            if let Some(file) = guard.as_mut() {
                let _ = file.write_all(line.as_bytes());
                let _ = file.flush();
            }
        }
    }

    fn flush(&self) {
        if let Ok(mut guard) = self.file.lock() {
            if let Some(file) = guard.as_mut() {
                let _ = file.flush();
            }
        }
    }
}

fn init_logging() {
    let _ = std::fs::create_dir_all(data_dir());
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path())
        .ok();
    if let Ok(mut guard) = LOGGER.file.lock() {
        *guard = file;
    }
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
}

fn window_icon() -> Option<Arc<egui::IconData>> {
    let bytes = include_bytes!("../assets/icons/chronos-256.png");
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    Some(Arc::new(egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    }))
}

fn main() -> eframe::Result {
    init_logging();
    log::info!("Chronos {} starting", env!("CARGO_PKG_VERSION"));

    let guard = match windows::single_instance::acquire() {
        windows::single_instance::InstanceStatus::Primary(guard) => guard,
        windows::single_instance::InstanceStatus::Secondary => {
            log::info!("another instance is already running; activating it");
            windows::single_instance::notify_primary();
            return Ok(());
        }
    };

    let config_file = config::config_path();
    let settings = Settings::load_or_default(&config_file);
    let start_minimized = settings.start_minimized
        || std::env::args().any(|arg| arg == "--minimized")
        || std::env::args().any(|arg| arg == "--tray");

    // Native event listener (foreground changes, session lock, suspend).
    let (system_tx, system_rx) = core::tracker::system_channel();
    if let Err(err) = windows::events::start_listener(system_tx) {
        log::warn!("native event listener unavailable: {err}");
    }

    // Monitoring engine: owns the writer connection and keeps running while the
    // window is hidden.
    let tracker = core::tracker::spawn(settings.clone(), database_path(), system_rx);

    // Second-instance activation channel.
    let (activation_tx, activation_rx) = crossbeam_channel::unbounded();
    if let Err(err) = windows::single_instance::spawn_activation_listener(move || {
        let _ = activation_tx.send(());
        app::wake_ui();
    }) {
        log::warn!("activation listener unavailable: {err}");
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Chronos")
        .with_app_id("chronos.screen-time")
        .with_inner_size([1180.0, 790.0])
        .with_min_inner_size([940.0, 620.0])
        .with_transparent(!matches!(settings.backdrop, BackdropMode::None))
        .with_decorations(true)
        .with_visible(!start_minimized || !settings.show_tray_icon);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        multisampling: 0,
        ..Default::default()
    };

    let result = eframe::run_native(
        "Chronos",
        options,
        Box::new(move |cc| {
            let app = app::ChronosApp::new(cc, settings, tracker, activation_rx, start_minimized);
            Ok(Box::new(app))
        }),
    );

    drop(guard);
    log::info!("Chronos exited");
    result
}
