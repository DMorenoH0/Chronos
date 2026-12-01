//! History: calendar, day selection and individual sessions.

use crate::app::ChronosApp;
use crate::core::statistics::{
    day_string, format_clock, format_duration, month_grid, month_name, weekday_label,
};
use crate::ui::widgets::{card, muted, section_title};
use chrono::Datelike;
use egui::{Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, Ui, Vec2};

pub fn show(ui: &mut egui::Ui, app: &mut ChronosApp) {
    let p = app.pal;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Historial").size(26.0).strong());
            ui.label(
                RichText::new("Sesiones individuales y horarios de uso")
                    .size(13.0)
                    .color(p.muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let selected = app.history_day;
            crate::ui::widgets::pill(
                ui,
                &format!(
                    "{} {}",
                    crate::core::statistics::weekday_label(selected),
                    selected.format("%d/%m/%Y")
                ),
                p.accent,
                true,
            );
        });
    });
    ui.add_space(14.0);

    let available = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(available * 0.4 - 8.0, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| calendar(ui, app),
        );
        ui.allocate_ui_with_layout(
            Vec2::new(available * 0.6 - 12.0, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| day_detail(ui, app),
        );
    });
}

fn calendar(ui: &mut Ui, app: &mut ChronosApp) {
    let p = app.pal;
    card(ui, p, |ui| {
        ui.set_width(ui.available_width());
        let (year, month) = app.history_month;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{} {}", month_name(month), year))
                    .size(16.0)
                    .strong(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("›").clicked() {
                    let (y, m) = if month == 12 {
                        (year + 1, 1)
                    } else {
                        (year, month + 1)
                    };
                    app.history_month = (y, m);
                    app.refresh_data(true);
                }
                if ui.small_button("‹").clicked() {
                    let (y, m) = if month == 1 {
                        (year - 1, 12)
                    } else {
                        (year, month - 1)
                    };
                    app.history_month = (y, m);
                    app.refresh_data(true);
                }
            });
        });
        ui.add_space(6.0);

        let cells = month_grid(year, month);
        let totals = app.data.month_totals.clone();
        let max = totals
            .iter()
            .map(|d| d.total_secs() as f32)
            .fold(1.0, f32::max);
        let grid_width = ui.available_width();
        let cell_w = grid_width / 7.0;
        let cell_h = 36.0;

        // Weekday header.
        let (header_rect, _) = ui.allocate_exact_size(Vec2::new(grid_width, 20.0), Sense::hover());
        for (index, label) in ["Lun", "Mar", "Mié", "Jue", "Vie", "Sáb", "Dom"]
            .iter()
            .enumerate()
        {
            ui.painter().text(
                header_rect.left_top() + Vec2::new(cell_w * (index as f32 + 0.5), 10.0),
                Align2::CENTER_CENTER,
                *label,
                FontId::proportional(10.5),
                p.muted,
            );
        }

        let today = chrono::Local::now().date_naive();
        for row in cells.chunks(7) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for cell in row {
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(cell_w, cell_h), Sense::click());
                    let Some(date) = cell else {
                        continue;
                    };
                    let selected = *date == app.history_day;
                    let is_today = *date == today;
                    let key = day_string(*date);
                    let total = totals
                        .iter()
                        .find(|d| d.day == key)
                        .map(|d| d.total_secs() as f32)
                        .unwrap_or(0.0);
                    let intensity = (total / max).clamp(0.0, 1.0);
                    let inner = rect.shrink(2.5);
                    if selected {
                        ui.painter()
                            .rect_filled(inner, CornerRadius::same(8), p.accent);
                    } else if response.hovered() {
                        ui.painter()
                            .rect_filled(inner, CornerRadius::same(8), p.card_hover);
                    } else if intensity > 0.0 {
                        ui.painter().rect_filled(
                            inner,
                            CornerRadius::same(8),
                            Color32::from_rgba_unmultiplied(
                                p.accent.r(),
                                p.accent.g(),
                                p.accent.b(),
                                (18.0 + 46.0 * intensity) as u8,
                            ),
                        );
                    }
                    ui.painter().text(
                        inner.center() - Vec2::new(0.0, 3.0),
                        Align2::CENTER_CENTER,
                        date.day().to_string(),
                        FontId::proportional(12.0),
                        if selected { Color32::WHITE } else { p.text },
                    );
                    if is_today && !selected {
                        ui.painter().circle_stroke(
                            inner.center() - Vec2::new(0.0, 3.0),
                            10.5,
                            Stroke::new(1.0, p.accent),
                        );
                    }
                    if total > 0.0 {
                        let dot_y = inner.bottom() - 6.0;
                        ui.painter().circle_filled(
                            egui::Pos2::new(inner.center().x, dot_y),
                            1.6,
                            if selected { Color32::WHITE } else { p.teal },
                        );
                    }
                    if response.clicked() {
                        app.history_day = *date;
                        app.history_month = (date.year(), date.month());
                        app.refresh_data(true);
                    }
                }
            });
        }
        ui.add_space(6.0);
        muted(
            ui,
            "La intensidad del color indica el tiempo registrado cada día.",
            10.5,
        );
    });
}

fn day_detail(ui: &mut Ui, app: &mut ChronosApp) {
    let p = app.pal;
    let day = app.history_day;
    let sessions = app.data.history_sessions.clone();
    let (fg, bg) = app
        .data
        .history_totals
        .as_ref()
        .map(|d| (d.foreground_secs, d.background_secs))
        .unwrap_or((0, 0));
    let total = fg + bg;

    card(ui, p, |ui| {
        ui.set_width(ui.available_width());
        section_title(
            ui,
            &format!(
                "{} {} de {}",
                weekday_label(day),
                day.day(),
                month_name(day.month())
            ),
            Some("Detalle de actividad del día seleccionado"),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            metric(ui, p, "TOTAL", &format_duration(total as f64), p.text);
            metric(ui, p, "1ER PLANO", &format_duration(fg as f64), p.teal);
            metric(ui, p, "2º PLANO", &format_duration(bg as f64), p.muted);
            metric(ui, p, "SESIONES", &sessions.len().to_string(), p.text);
        });
        ui.add_space(10.0);

        if sessions.is_empty() {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                muted(ui, "No se registraron sesiones este día.", 12.0);
            });
            ui.add_space(24.0);
        } else {
            egui::ScrollArea::vertical()
                .max_height(430.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let mut last_hour: Option<i64> = None;
                    for session in &sessions {
                        let hour = session.start_ts / 3600;
                        if last_hour != Some(hour) {
                            last_hour = Some(hour);
                            ui.add_space(4.0);
                        }
                        let (rect, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 44.0),
                            Sense::hover(),
                        );
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(10),
                            Color32::from_rgba_unmultiplied(255, 255, 255, 8),
                        );
                        let icon_rect = Rect::from_center_size(
                            rect.left_center() + Vec2::new(24.0, 0.0),
                            Vec2::splat(26.0),
                        );
                        crate::ui::widgets::draw_icon(
                            ui.painter(),
                            &mut app.icons,
                            p,
                            &session.app_id,
                            &session.name,
                            session.icon_png.as_deref(),
                            icon_rect,
                        );
                        ui.painter().text(
                            rect.left_center() + Vec2::new(46.0, -7.0),
                            Align2::LEFT_CENTER,
                            &session.name,
                            FontId::proportional(12.5),
                            p.text,
                        );
                        ui.painter().text(
                            rect.left_center() + Vec2::new(46.0, 9.0),
                            Align2::LEFT_CENTER,
                            format!(
                                "{} – {} · {}",
                                format_clock(session.start_ts),
                                format_clock(session.end_ts),
                                format_duration(session.total_secs() as f64)
                            ),
                            FontId::proportional(10.5),
                            p.muted,
                        );
                        ui.painter().text(
                            rect.right_center() - Vec2::new(10.0, 8.0),
                            Align2::RIGHT_CENTER,
                            format!(
                                "{} + {}",
                                format_duration(session.foreground_secs as f64),
                                format_duration(session.background_secs as f64)
                            ),
                            FontId::proportional(10.5),
                            p.teal,
                        );
                        ui.add_space(3.0);
                    }
                });
        }
    });
}

fn metric(ui: &mut Ui, p: crate::ui::theme::Palette, label: &str, value: &str, color: Color32) {
    ui.vertical(|ui| {
        ui.label(RichText::new(label).size(9.5).color(p.muted).strong());
        ui.label(RichText::new(value).size(15.0).color(color).strong());
    });
    ui.add_space(8.0);
}
