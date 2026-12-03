//! Visual identity: Fluent-inspired dark/light palette, typography and widget
//! styling. Translucent fills let Mica / acrylic / Windhawk backdrops show through.

use crate::config::{BackdropMode, ThemeMode};
use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke, TextStyle};
use std::sync::Arc;

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub card_hover: Color32,
    pub stroke: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub teal: Color32,
    pub danger: Color32,
    pub good: Color32,
}

pub fn palette(dark: bool, translucent: bool) -> Palette {
    let alpha = |base: u8| if translucent { base } else { 255 };
    if dark {
        Palette {
            bg: Color32::from_rgba_unmultiplied(12, 14, 19, alpha(0)),
            panel: Color32::from_rgba_unmultiplied(17, 20, 27, alpha(176)),
            card: Color32::from_rgba_unmultiplied(25, 29, 38, alpha(214)),
            card_hover: Color32::from_rgba_unmultiplied(33, 38, 50, alpha(232)),
            stroke: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
            text: Color32::from_rgb(233, 237, 245),
            muted: Color32::from_rgb(146, 155, 173),
            accent: Color32::from_rgb(112, 127, 255),
            accent_soft: Color32::from_rgba_unmultiplied(112, 127, 255, 42),
            teal: Color32::from_rgb(79, 209, 197),
            danger: Color32::from_rgb(255, 107, 129),
            good: Color32::from_rgb(86, 214, 156),
        }
    } else {
        Palette {
            bg: Color32::from_rgba_unmultiplied(244, 246, 251, alpha(0)),
            panel: Color32::from_rgba_unmultiplied(255, 255, 255, alpha(190)),
            card: Color32::from_rgba_unmultiplied(255, 255, 255, alpha(228)),
            card_hover: Color32::from_rgba_unmultiplied(244, 246, 252, alpha(246)),
            stroke: Color32::from_rgba_unmultiplied(20, 26, 44, 24),
            text: Color32::from_rgb(26, 30, 40),
            muted: Color32::from_rgb(103, 111, 130),
            accent: Color32::from_rgb(84, 96, 230),
            accent_soft: Color32::from_rgba_unmultiplied(84, 96, 230, 32),
            teal: Color32::from_rgb(30, 163, 152),
            danger: Color32::from_rgb(208, 60, 88),
            good: Color32::from_rgb(24, 158, 108),
        }
    }
}

pub fn effective_dark(theme: ThemeMode) -> bool {
    match theme {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => {
            // Windows apps follow the taskbar/system theme; read the registry.
            use windows::core::w;
            use windows::Win32::System::Registry::*;
            unsafe {
                let mut key = HKEY::default();
                if RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                    None,
                    KEY_QUERY_VALUE,
                    &mut key,
                ) != windows::Win32::Foundation::ERROR_SUCCESS
                {
                    return true;
                }
                let mut value: u32 = 1;
                let mut size = std::mem::size_of::<u32>() as u32;
                let status = RegQueryValueExW(
                    key,
                    w!("AppsUseLightTheme"),
                    None,
                    None,
                    Some(&mut value as *mut u32 as *mut u8),
                    Some(&mut size),
                );
                let _ = RegCloseKey(key);
                if status == windows::Win32::Foundation::ERROR_SUCCESS {
                    value == 0
                } else {
                    true
                }
            }
        }
    }
}

pub fn translucent_for(backdrop: BackdropMode) -> bool {
    !matches!(backdrop, BackdropMode::None)
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates: [(&str, &str); 2] = [
        ("C:\\Windows\\Fonts\\segoeui.ttf", "segui"),
        ("C:\\Windows\\Fonts\\SegUIVar.ttf", "seguivar"),
    ];
    let mut loaded = None;
    for (path, key) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(key.to_owned(), Arc::new(FontData::from_owned(bytes)));
            loaded = Some(key.to_owned());
            break;
        }
    }
    if let Some(key) = loaded {
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, key.clone());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push(key);
    }
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context, dark: bool, translucent: bool) {
    let p = palette(dark, translucent);
    let theme = if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    let mut style = (*ctx.style_of(theme)).clone();

    style.text_styles = [
        (TextStyle::Heading, egui::FontId::proportional(24.0)),
        (TextStyle::Body, egui::FontId::proportional(14.0)),
        (TextStyle::Monospace, egui::FontId::monospace(13.0)),
        (TextStyle::Button, egui::FontId::proportional(14.0)),
        (TextStyle::Small, egui::FontId::proportional(11.5)),
    ]
    .into();

    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.dark_mode = dark;
    // Subpixel binning caches up to four atlas copies per glyph. The visual
    // difference is minor and disabling it keeps the font atlas considerably
    // smaller, which matters for a tray-resident background app.
    visuals.text_options.subpixel_binning = false;
    visuals.override_text_color = Some(p.text);
    visuals.panel_fill = p.panel;
    visuals.window_fill = p.card;
    visuals.extreme_bg_color = p.card_hover;
    visuals.faint_bg_color = p.card_hover;
    visuals.window_corner_radius = CornerRadius::same(16);
    visuals.menu_corner_radius = CornerRadius::same(12);
    visuals.window_stroke = Stroke::new(1.0, p.stroke);
    visuals.selection.bg_fill = p.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, p.accent);
    visuals.hyperlink_color = p.accent;

    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_fill = p.card;
    widgets.noninteractive.weak_bg_fill = p.card;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.stroke);
    widgets.noninteractive.corner_radius = CornerRadius::same(12);
    widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);

    widgets.inactive.bg_fill = p.card_hover;
    widgets.inactive.weak_bg_fill = p.card_hover;
    widgets.inactive.bg_stroke = Stroke::new(1.0, p.stroke);
    widgets.inactive.corner_radius = CornerRadius::same(10);
    widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);

    widgets.hovered.bg_fill = p.card_hover;
    widgets.hovered.weak_bg_fill = p.card_hover;
    widgets.hovered.bg_stroke = Stroke::new(1.0, p.stroke);
    widgets.hovered.corner_radius = CornerRadius::same(10);
    widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);

    widgets.active.bg_fill = p.accent_soft;
    widgets.active.weak_bg_fill = p.accent_soft;
    widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    widgets.active.corner_radius = CornerRadius::same(10);
    widgets.active.fg_stroke = Stroke::new(1.0, p.text);

    widgets.open.bg_fill = p.card_hover;
    widgets.open.weak_bg_fill = p.card_hover;
    widgets.open.bg_stroke = Stroke::new(1.0, p.stroke);
    widgets.open.corner_radius = CornerRadius::same(10);

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(10.0, 9.0);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.spacing.window_margin = egui::Margin::same(16);
    style.spacing.menu_margin = egui::Margin::same(8);
    style.spacing.indent = 18.0;
    style.spacing.scroll.bar_width = 8.0;
    ctx.set_style_of(theme, style);
    ctx.set_theme(if dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
}
