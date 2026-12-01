//! Native system tray icon and context menu.

use anyhow::Result;
use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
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
    open_item: MenuItem,
    pause_item: MenuItem,
    summary_item: MenuItem,
    _separator: PredefinedMenuItem,
    quit_item: MenuItem,
    paused: bool,
}

impl Tray {
    /// Must be created on the UI thread (winit pumps the Win32 message loop).
    pub fn create(tray_png: &[u8], paused: bool, tooltip: &str) -> Result<Self> {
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

        Ok(Self {
            icon,
            _menu: menu,
            open_item,
            pause_item,
            summary_item,
            _separator: separator,
            quit_item,
            paused,
        })
    }

    /// Drains tray/menu events. Called once per UI frame.
    pub fn poll(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                actions.push(TrayAction::Open);
            }
        }
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.open_item.id() {
                actions.push(TrayAction::Open);
            } else if event.id == self.pause_item.id() {
                actions.push(TrayAction::TogglePause);
            } else if event.id == self.summary_item.id() {
                actions.push(TrayAction::Summary);
            } else if event.id == self.quit_item.id() {
                actions.push(TrayAction::Quit);
            }
        }
        actions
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

    pub fn set_tooltip(&self, text: &str) {
        let _ = self.icon.set_tooltip(Some(text));
    }

    pub fn set_summary_hint(&self, text: &str) {
        self.summary_item.set_text(text);
    }
}

fn pause_text(paused: bool) -> &'static str {
    if paused {
        "Reanudar seguimiento"
    } else {
        "Pausar seguimiento"
    }
}
