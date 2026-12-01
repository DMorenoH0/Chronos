//! Small reusable UI building blocks (cards, KPI tiles, icons, toggles).

use super::theme::Palette;
use egui::{
    Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, RichText, Sense, Stroke,
    TextStyle, Ui, Vec2,
};
use std::collections::HashMap;

pub fn card(ui: &mut Ui, p: Palette, add: impl FnOnce(&mut Ui)) -> egui::InnerResponse<()> {
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.stroke))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(egui::Margin::symmetric(18, 16))
        .show(ui, add)
}

pub fn section_title(ui: &mut Ui, title: &str, subtitle: Option<&str>) {
    ui.label(RichText::new(title).size(17.0).strong());
    if let Some(subtitle) = subtitle {
        ui.label(
            RichText::new(subtitle)
                .size(12.0)
                .color(ui.visuals().weak_text_color()),
        );
    }
}

pub fn muted(ui: &mut Ui, text: &str, size: f32) {
    ui.label(
        RichText::new(text)
            .size(size)
            .color(ui.visuals().weak_text_color()),
    );
}

pub fn pill(ui: &mut Ui, text: &str, color: Color32, filled: bool) {
    let font = FontId::proportional(11.5);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let padding = Vec2::new(9.0, 4.0);
    let size = galley.size() + padding * 2.0;
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let bg = if filled {
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 34)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(9), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 90),
        ),
        egui::StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.min + padding, galley, Color32::WHITE);
}

pub fn progress_bar(ui: &mut Ui, fraction: f32, color: Color32, height: f32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let radius = CornerRadius::same((height / 2.0) as u8);
    ui.painter().rect_filled(
        rect,
        radius,
        Color32::from_rgba_unmultiplied(255, 255, 255, 18),
    );
    let filled = Rect::from_min_size(
        rect.min,
        Vec2::new(
            (rect.width() * fraction.clamp(0.0, 1.0)).max(height),
            height,
        ),
    );
    ui.painter().rect_filled(filled, radius, color);
}

pub fn kpi_card(
    ui: &mut Ui,
    p: Palette,
    label: &str,
    value: &str,
    hint: &str,
    accent: Color32,
    icon: NavIcon,
) {
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.stroke))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(egui::Margin::symmetric(18, 16))
        .show(ui, |ui| {
            ui.set_min_height(104.0);
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(11),
                    Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 34),
                );
                let icon_rect = rect.shrink(9.0);
                paint_nav_icon(ui.painter(), icon_rect, icon, accent, 1.5);
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(label).size(12.0).color(p.muted).strong());
                    ui.label(RichText::new(value).size(25.0).strong().color(p.text));
                });
            });
            ui.add_space(6.0);
            ui.label(RichText::new(hint).size(11.5).color(p.muted));
        });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavIcon {
    Dashboard,
    Apps,
    Stats,
    History,
    Settings,
    Clock,
    Play,
    Pause,
    Search,
    Trash,
    Folder,
    Check,
    Close,
}

pub fn paint_nav_icon(
    painter: &egui::Painter,
    rect: Rect,
    icon: NavIcon,
    color: Color32,
    width: f32,
) {
    let stroke = Stroke::new(width, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.5;
    match icon {
        NavIcon::Dashboard => {
            let gap = r * 0.22;
            let tile = r - gap * 0.5;
            for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let center =
                    c + Vec2::new(dx * (tile * 0.5 + gap * 0.5), dy * (tile * 0.5 + gap * 0.5));
                let cell = Rect::from_center_size(center, Vec2::splat(tile));
                painter.rect_filled(cell, CornerRadius::same((r * 0.18) as u8), color);
            }
        }
        NavIcon::Apps => {
            for offset in [0.0, r * 0.55] {
                let cell = Rect::from_min_size(
                    Pos2::new(rect.left(), rect.top() + offset),
                    Vec2::new(rect.width(), rect.height() * 0.4),
                );
                painter.rect_stroke(
                    cell,
                    CornerRadius::same(3),
                    stroke,
                    egui::StrokeKind::Inside,
                );
            }
        }
        NavIcon::Stats => {
            let bars = [0.45f32, 0.95, 0.7];
            let bar_w = rect.width() / 5.0;
            for (i, h) in bars.iter().enumerate() {
                let x = rect.left() + i as f32 * bar_w * 1.5 + bar_w * 0.2;
                let bar = Rect::from_min_max(
                    Pos2::new(x, rect.bottom() - rect.height() * h),
                    Pos2::new(x + bar_w, rect.bottom()),
                );
                painter.rect_filled(bar, CornerRadius::same(2), color);
            }
        }
        NavIcon::History => {
            let cal = Rect::from_min_max(Pos2::new(rect.left(), rect.top() + r * 0.25), rect.max);
            painter.rect_stroke(cal, CornerRadius::same(3), stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    Pos2::new(cal.left(), cal.top() + r * 0.35),
                    Pos2::new(cal.right(), cal.top() + r * 0.35),
                ],
                stroke,
            );
            for i in 0..2 {
                let x = cal.left() + cal.width() * (0.3 + 0.4 * i as f32);
                painter.line_segment(
                    [Pos2::new(x, cal.top()), Pos2::new(x, cal.top() - r * 0.12)],
                    stroke,
                );
            }
        }
        NavIcon::Settings => {
            painter.circle_stroke(c, r * 0.42, stroke);
            for i in 0..8 {
                let angle = i as f32 * std::f32::consts::TAU / 8.0;
                let dir = Vec2::new(angle.cos(), angle.sin());
                painter.line_segment([c + dir * r * 0.62, c + dir * r * 0.92], stroke);
            }
        }
        NavIcon::Clock => {
            painter.circle_stroke(c, r * 0.9, stroke);
            painter.line_segment([c, c + Vec2::new(0.0, -r * 0.55)], stroke);
            painter.line_segment([c, c + Vec2::new(r * 0.42, r * 0.3)], stroke);
        }
        NavIcon::Play => {
            painter.add(egui::Shape::convex_polygon(
                vec![
                    c + Vec2::new(-r * 0.5, -r * 0.7),
                    c + Vec2::new(r * 0.75, 0.0),
                    c + Vec2::new(-r * 0.5, r * 0.7),
                ],
                color,
                Stroke::NONE,
            ));
        }
        NavIcon::Pause => {
            for dx in [-0.35f32, 0.35] {
                let bar = Rect::from_center_size(
                    c + Vec2::new(dx * r, 0.0),
                    Vec2::new(r * 0.34, r * 1.4),
                );
                painter.rect_filled(bar, CornerRadius::same(1), color);
            }
        }
        NavIcon::Search => {
            painter.circle_stroke(c + Vec2::new(-r * 0.15, -r * 0.15), r * 0.55, stroke);
            painter.line_segment(
                [
                    c + Vec2::new(r * 0.25, r * 0.25),
                    c + Vec2::new(r * 0.75, r * 0.75),
                ],
                stroke,
            );
        }
        NavIcon::Trash => {
            let body = Rect::from_min_max(
                Pos2::new(rect.left() + r * 0.3, rect.top() + r * 0.45),
                Pos2::new(rect.right() - r * 0.3, rect.bottom()),
            );
            painter.rect_stroke(
                body,
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    Pos2::new(rect.left() + r * 0.15, rect.top() + r * 0.35),
                    Pos2::new(rect.right() - r * 0.15, rect.top() + r * 0.35),
                ],
                stroke,
            );
        }
        NavIcon::Folder => {
            let body = Rect::from_min_max(Pos2::new(rect.left(), rect.top() + r * 0.3), rect.max);
            painter.rect_stroke(
                body,
                CornerRadius::same(3),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    Pos2::new(body.left(), body.top()),
                    Pos2::new(body.left() + r * 0.5, body.top()),
                ],
                stroke,
            );
        }
        NavIcon::Check => {
            painter.line_segment(
                [
                    c + Vec2::new(-r * 0.6, 0.0),
                    c + Vec2::new(-r * 0.1, r * 0.5),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    c + Vec2::new(-r * 0.1, r * 0.5),
                    c + Vec2::new(r * 0.65, -r * 0.5),
                ],
                stroke,
            );
        }
        NavIcon::Close => {
            painter.line_segment(
                [
                    c + Vec2::new(-r * 0.55, -r * 0.55),
                    c + Vec2::new(r * 0.55, r * 0.55),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    c + Vec2::new(r * 0.55, -r * 0.55),
                    c + Vec2::new(-r * 0.55, r * 0.55),
                ],
                stroke,
            );
        }
    }
}

/// Custom animated toggle switch.
pub fn toggle(ui: &mut Ui, value: &mut bool, accent: Color32) -> Response {
    let size = Vec2::new(42.0, 23.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(response.id, *value, 0.12);
    let bg = lerp_color(Color32::from_rgb(90, 96, 110), accent, t);
    let radius = CornerRadius::same((size.y / 2.0) as u8);
    ui.painter().rect_filled(rect, radius, bg);
    let knob_x = egui::lerp(
        (rect.left() + size.y / 2.0)..=(rect.right() - size.y / 2.0),
        t,
    );
    ui.painter().circle_filled(
        Pos2::new(knob_x, rect.center().y),
        size.y / 2.0 - 3.0,
        Color32::WHITE,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)) as u8;
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

pub fn divider(ui: &mut Ui, p: Palette) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, p.stroke);
}

/// Rounded pill selector: returns true when the selection changed.
pub fn segmented(ui: &mut Ui, p: Palette, options: &[&str], selected: &mut usize) -> bool {
    let mut changed = false;
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 10))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(3))
        .show(ui, |ui| {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (index, label) in options.iter().enumerate() {
                    let active = *selected == index;
                    let text = RichText::new(*label).size(12.0).color(if active {
                        p.text
                    } else {
                        p.muted
                    });
                    let button = egui::Button::new(text)
                        .fill(if active { p.card } else { Color32::TRANSPARENT })
                        .corner_radius(CornerRadius::same(8))
                        .min_size(Vec2::new(58.0, 26.0));
                    if ui.add(button).clicked() && !active {
                        *selected = index;
                        changed = true;
                    }
                }
            });
        });
    changed
}

pub struct IconCache {
    textures: HashMap<String, Option<egui::TextureHandle>>,
}

impl Default for IconCache {
    fn default() -> Self {
        Self {
            textures: HashMap::new(),
        }
    }
}

impl IconCache {
    pub fn texture(
        &mut self,
        ctx: &egui::Context,
        app_id: &str,
        png: Option<&[u8]>,
    ) -> Option<egui::TextureHandle> {
        if let Some(entry) = self.textures.get(app_id) {
            if entry.is_some() {
                return entry.clone();
            }
            if png.is_none() {
                return None;
            }
        }
        let png = png?;
        let Ok(image) = image::load_from_memory(png) else {
            self.textures.insert(app_id.to_string(), None);
            return None;
        };
        let image = image.to_rgba8();
        let size = [image.width() as usize, image.height() as usize];
        let color_image = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
        let texture = ctx.load_texture(
            format!("app-icon:{app_id}"),
            color_image,
            egui::TextureOptions::LINEAR,
        );
        self.textures
            .insert(app_id.to_string(), Some(texture.clone()));
        Some(texture)
    }

    pub fn clear(&mut self) {
        self.textures.clear();
    }
}

pub fn app_icon(
    ui: &mut Ui,
    icons: &mut IconCache,
    p: Palette,
    app_id: &str,
    name: &str,
    png: Option<&[u8]>,
    size: f32,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    draw_icon(ui.painter(), icons, p, app_id, name, png, rect);
}

pub fn draw_icon(
    painter: &egui::Painter,
    icons: &mut IconCache,
    p: Palette,
    app_id: &str,
    name: &str,
    png: Option<&[u8]>,
    rect: Rect,
) {
    if let Some(texture) = icons.texture(painter.ctx(), app_id, png) {
        painter.image(
            texture.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        let color = fallback_color(app_id, p);
        painter.rect_filled(rect, CornerRadius::same((rect.width() * 0.26) as u8), color);
        let initial = name
            .chars()
            .find(|c| c.is_alphanumeric())
            .unwrap_or('?')
            .to_uppercase()
            .to_string();
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            initial,
            FontId::proportional(rect.width() * 0.42),
            Color32::WHITE,
        );
    }
}

fn fallback_color(app_id: &str, p: Palette) -> Color32 {
    let hash = app_id.bytes().fold(2166136261u32, |acc, byte| {
        (acc ^ byte as u32).wrapping_mul(16777619)
    });
    let palette = [
        p.accent,
        p.teal,
        Color32::from_rgb(242, 153, 74),
        Color32::from_rgb(190, 120, 255),
        Color32::from_rgb(255, 130, 160),
        Color32::from_rgb(110, 190, 255),
    ];
    let base = palette[(hash as usize) % palette.len()];
    Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 235)
}

pub fn text_style(ui: &Ui, style: TextStyle) -> FontId {
    ui.style()
        .text_styles
        .get(&style)
        .cloned()
        .unwrap_or_default()
}
