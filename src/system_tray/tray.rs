//! Native system tray icon and context menu.

use anyhow::Result;
use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use std::sync::Arc;
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub enum TrayAction {
    Open,
    TogglePause,
    Summary,
    Quit,
}

const ID_OPEN: &str = "chronos.open";
const ID_PAUSE: &str = "chronos.pause";
const ID_SUMMARY: &str = "chronos.summary";
const ID_QUIT: &str = "chronos.quit";

pub struct Tray {
    icon: TrayIcon,
    _menu: Menu,
    pause_item: MenuItem,
    paused: bool,
    tooltip: String,
    actions: crossbeam_channel::Receiver<TrayAction>,
}

impl Tray {
    /// Must be created on the UI thread (winit pumps the Win32 message loop).
    ///
    /// Tray callbacks wake the (possibly hidden) eframe event loop directly,
    /// so Chronos does not need a polling repaint timer while it is minimized.
    pub fn create(
        tray_png: &[u8],
        paused: bool,
        tooltip: &str,
        ctx: egui::Context,
    ) -> Result<Self> {
        let image = image::load_from_memory(tray_png)?.to_rgba8();
        let (width, height) = image.dimensions();
        let icon = Icon::from_rgba(image.into_raw(), width, height)?;

        let menu = Menu::new();
        let open_item = MenuItem::with_id(ID_OPEN, "Abrir Chronos", true, None);
        let summary_item = MenuItem::with_id(ID_SUMMARY, "Resumen rápido", true, None);
        let pause_item = MenuItem::with_id(ID_PAUSE, pause_text(paused), true, None);
        let separator = PredefinedMenuItem::separator();
        let quit_item = MenuItem::with_id(ID_QUIT, "Salir de Chronos", true, None);
        menu.append_items(&[
            &open_item,
            &summary_item,
            &pause_item,
            &separator,
            &quit_item,
        ])?;

        let icon = TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip(tooltip)
            .with_menu(Box::new(menu.clone()))
            .with_menu_on_left_click(false)
            .build()?;

        // Forward native tray/menu events into a small channel and wake the UI.
        // The egui context is cheap to clone and `request_repaint` is thread-safe.
        let (action_tx, action_rx) = crossbeam_channel::unbounded();

        let tray_tx = action_tx.clone();
        let tray_ctx = ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            // Any interaction (click, hover) refreshes the tooltip and wakes
            // the hidden window; only a left click opens it.
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = tray_tx.send(TrayAction::Open);
            }
            tray_ctx.request_repaint();
        }));

        let open_id = open_item.id().clone();
        let pause_id = pause_item.id().clone();
        let summary_id = summary_item.id().clone();
        let quit_id = quit_item.id().clone();
        let menu_tx = action_tx;
        let menu_ctx = ctx;
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let action = if event.id == open_id {
                Some(TrayAction::Open)
            } else if event.id == pause_id {
                Some(TrayAction::TogglePause)
            } else if event.id == summary_id {
                Some(TrayAction::Summary)
            } else if event.id == quit_id {
                Some(TrayAction::Quit)
            } else {
                None
            };
            if let Some(action) = action {
                let _ = menu_tx.send(action);
                menu_ctx.request_repaint();
            }
        })));

        Ok(Self {
            icon,
            _menu: menu,
            pause_item,
            paused,
            tooltip: tooltip.to_owned(),
            actions: action_rx,
        })
    }

    /// Drains tray/menu events. Called once per UI frame.
    pub fn poll(&self) -> Vec<TrayAction> {
        self.actions.try_iter().collect()
    }

    pub fn set_paused(&mut self, paused: bool) {
        if self.paused == paused {
            return;
        }
        self.paused = paused;
        self.pause_item.set_text(pause_text(paused));
    }

    pub fn set_visible(&self, visible: bool) {
        let _ = self.icon.set_visible(visible);
    }

    pub fn set_tooltip(&mut self, text: &str) {
        if self.tooltip == text {
            return;
        }
        self.tooltip.clear();
        self.tooltip.push_str(text);
        let _ = self.icon.set_tooltip(Some(text));
    }
}

fn pause_text(paused: bool) -> &'static str {
    if paused {
        "Reanudar seguimiento"
    } else {
        "Pausar seguimiento"
    }
}
