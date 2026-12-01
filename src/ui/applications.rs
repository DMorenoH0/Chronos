//! Applications list with real icons and per-app detail.

use crate::app::ChronosApp;
use crate::core::application::merge_live;
use crate::core::statistics::{format_duration, format_short, percent};
use crate::database::models::AppUsage;
use crate::ui::theme::Palette;
use crate::ui::widgets::{card, draw_icon, muted, progress_bar, section_title, segmented};
use egui::{Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, Ui, Vec2};
use egui_plot::{Bar, BarChart, Plot};

const SORTS: &[&str] = &["Tiempo", "Nombre", "Primer plano"];

pub fn show(ui: &mut egui::Ui, app: &mut ChronosApp) {
    let p = app.pal;
    let snapshot = app.snapshot.clone();
    let mut apps = app.data.today_apps.clone();
    merge_live(&mut apps, &snapshot.live);

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Aplicaciones").size(26.0).strong());
            ui.label(
                RichText::new(format!(
                    "{} aplicaciones con actividad hoy · {} abiertas ahora",
                    apps.len(),
                    snapshot.apps_open
                ))
                .size(13.0)
                .color(p.muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            segmented(ui, p, SORTS, &mut app.app_sort);
            ui.add_space(8.0);
            search_box(ui, app, p);
        });
    });

    ui.add_space(14.0);

    if let Some(selected) = app.selected_app.clone() {
        if let Some(usage) = apps.iter().find(|a| a.app_id == selected).cloned() {
            detail(ui, app, &usage);
            ui.add_space(12.0);
        }
    }

    let had_apps = !apps.is_empty();
    let query = app.app_search.to_lowercase();
    let mut filtered: Vec<AppUsage> = apps
        .into_iter()
        .filter(|usage| {
            query.is_empty()
                || usage.name.to_lowercase().contains(&query)
                || usage
                    .exe_path
                    .as_deref()
                    .map(|path| path.to_lowercase().contains(&query))
                    .unwrap_or(false)
        })
        .collect();
    match app.app_sort {
        1 => filtered.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
        2 => filtered.sort_by_key(|row| std::cmp::Reverse(row.foreground_secs)),
        _ => filtered.sort_by_key(|row| std::cmp::Reverse(row.total_secs())),
    }

    let max_total = filtered
        .iter()
        .map(|a| a.total_secs() as f32)
        .fold(1.0, f32::max);

    card(ui, p, |ui| {
        ui.set_width(ui.available_width());
        header_row(ui, p, ui.available_width());
        ui.add_space(4.0);
        if filtered.is_empty() {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                muted(
                    ui,
                    if !had_apps {
                        "Chronos aún no ha detectado aplicaciones en uso hoy."
                    } else {
                        "Ninguna aplicación coincide con la búsqueda."
                    },
                    12.5,
                );
            });
            ui.add_space(24.0);
        } else {
            egui::ScrollArea::vertical()
                .max_height(ui.available_height().max(240.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for usage in &filtered {
                        let selected = app.selected_app.as_deref() == Some(usage.app_id.as_str());
                        if app_row(ui, app, usage, selected, max_total) {
                            app.selected_app = if selected {
                                None
                            } else {
                                Some(usage.app_id.clone())
                            };
                            app.refresh_data(true);
                        }
                        ui.add_space(2.0);
                    }
                });
        }
    });
}

fn search_box(ui: &mut Ui, app: &mut ChronosApp, p: Palette) {
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 12))
        .stroke(Stroke::new(1.0, p.stroke))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                crate::ui::widgets::paint_nav_icon(
                    ui.painter(),
                    rect,
                    crate::ui::widgets::NavIcon::Search,
                    p.muted,
                    1.4,
                );
                ui.add(
                    egui::TextEdit::singleline(&mut app.app_search)
                        .hint_text("Buscar aplicación")
                        .desired_width(150.0)
                        .frame(egui::Frame::NONE),
                );
            });
        });
}

fn header_row(ui: &mut Ui, p: Palette, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::hover());
    let painter = ui.painter();
    let font = FontId::proportional(11.0);
    painter.text(
        rect.left_top() + Vec2::new(46.0, 11.0),
        Align2::LEFT_CENTER,
        "APLICACIÓN",
        font.clone(),
        p.muted,
    );
    for (offset, label) in [(270.0, "TOTAL"), (180.0, "1ER PLANO"), (80.0, "2º PLANO")] {
        painter.text(
            rect.right_top() + Vec2::new(-offset, 11.0),
            Align2::RIGHT_CENTER,
            label,
            font.clone(),
            p.muted,
        );
    }
}

fn app_row(
    ui: &mut Ui,
    app: &mut ChronosApp,
    usage: &AppUsage,
    selected: bool,
    max_total: f32,
) -> bool {
    let p = app.pal;
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 54.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = response.hovered();
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, CornerRadius::same(10), p.accent_soft);
    } else if hovered {
        painter.rect_filled(rect, CornerRadius::same(10), p.card_hover);
    }

    let icon_rect =
        Rect::from_center_size(rect.left_center() + Vec2::new(28.0, 0.0), Vec2::splat(32.0));
    draw_icon(
        painter,
        &mut app.icons,
        p,
        &usage.app_id,
        &usage.name,
        usage.icon_png.as_deref(),
        icon_rect,
    );

    let name_pos = rect.left_center() + Vec2::new(52.0, -10.0);
    painter.text(
        name_pos,
        Align2::LEFT_CENTER,
        &usage.name,
        FontId::proportional(13.5),
        p.text,
    );
    let subtitle = usage
        .exe_path
        .as_deref()
        .and_then(|path| path.rsplit('\\').next())
        .map(|name| name.to_string())
        .unwrap_or_else(|| {
            if usage.app_id.starts_with("uwp:") {
                "Aplicación de Microsoft Store".to_string()
            } else {
                String::new()
            }
        });
    if !subtitle.is_empty() {
        painter.text(
            rect.left_center() + Vec2::new(52.0, 8.0),
            Align2::LEFT_CENTER,
            subtitle,
            FontId::proportional(10.5),
            p.muted,
        );
    }

    let total = usage.total_secs() as f64;
    let share = percent(total, max_total as f64);
    let bar_rect = Rect::from_min_size(
        rect.left_bottom() + Vec2::new(52.0, -5.0),
        Vec2::new((rect.width() * 0.35).max(70.0), 3.0),
    );
    painter.rect_filled(
        bar_rect,
        CornerRadius::same(2),
        Color32::from_rgba_unmultiplied(255, 255, 255, 16),
    );
    let mut filled = bar_rect;
    filled.set_width(bar_rect.width() * (share / 100.0));
    painter.rect_filled(filled, CornerRadius::same(2), p.accent.gamma_multiply(0.85));

    for (offset, value, color) in [
        (270.0, format_duration(total), p.text),
        (180.0, format_duration(usage.foreground_secs as f64), p.teal),
        (80.0, format_duration(usage.background_secs as f64), p.muted),
    ] {
        painter.text(
            rect.right_center() + Vec2::new(-offset, 0.0),
            Align2::RIGHT_CENTER,
            value,
            FontId::proportional(13.0),
            color,
        );
    }

    if app.settings.excluded_apps.iter().any(|e| {
        e == &usage.app_id.to_lowercase()
            || usage
                .exe_path
                .as_deref()
                .map(|path| e == &path.to_lowercase())
                .unwrap_or(false)
    }) {
        painter.text(
            name_pos
                + Vec2::new(
                    painter
                        .layout_no_wrap(usage.name.clone(), FontId::proportional(13.5), p.text)
                        .size()
                        .x
                        + 10.0,
                    0.0,
                ),
            Align2::LEFT_CENTER,
            "EXCLUIDA",
            FontId::proportional(9.0),
            p.danger,
        );
    }

    response.clicked()
}

fn detail(ui: &mut Ui, app: &mut ChronosApp, usage: &AppUsage) {
    let p = app.pal;
    card(ui, p, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
            draw_icon(
                ui.painter(),
                &mut app.icons,
                p,
                &usage.app_id,
                &usage.name,
                usage.icon_png.as_deref(),
                icon_rect,
            );
            ui.vertical(|ui| {
                ui.label(RichText::new(&usage.name).size(19.0).strong());
                ui.label(
                    RichText::new(
                        usage
                            .exe_path
                            .clone()
                            .unwrap_or_else(|| usage.app_id.clone()),
                    )
                    .size(11.0)
                    .color(p.muted),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Cerrar detalle").clicked() {
                    app.selected_app = None;
                }
                let excluded = app.is_excluded(&usage.app_id, usage.exe_path.as_deref());
                let label = if excluded {
                    "Incluir de nuevo"
                } else {
                    "Excluir del seguimiento"
                };
                if ui.button(label).clicked() {
                    app.toggle_exclusion(&usage.app_id, usage.exe_path.as_deref());
                }
            });
        });
        ui.add_space(8.0);
        ui.columns(3, |cols| {
            kpi(
                &mut cols[0],
                p,
                "TOTAL HOY",
                &format_duration(usage.total_secs() as f64),
            );
            kpi(
                &mut cols[1],
                p,
                "PRIMER PLANO",
                &format_duration(usage.foreground_secs as f64),
            );
            kpi(
                &mut cols[2],
                p,
                "SEGUNDO PLANO",
                &format_duration(usage.background_secs as f64),
            );
        });
        ui.add_space(8.0);
        section_title(
            ui,
            "Últimos 7 días",
            Some("Tiempo total por día para esta aplicación"),
        );
        let days = app.data.app_detail.clone();
        if days.is_empty() {
            muted(ui, "Sin histórico para esta aplicación.", 12.0);
        } else {
            let labels: Vec<String> = days
                .iter()
                .filter_map(|d| crate::core::statistics::parse_day(&d.day))
                .map(|date| crate::core::statistics::weekday_label(date).to_string())
                .collect();
            let labels_clone = labels.clone();
            let bars: Vec<Bar> = days
                .iter()
                .enumerate()
                .map(|(index, day)| {
                    Bar::new(index as f64, day.total_secs() as f64 / 60.0).width(0.55)
                })
                .collect();
            let max = days
                .iter()
                .map(|d| d.total_secs() as f64 / 60.0)
                .fold(0.0, f64::max)
                .max(5.0);
            Plot::new("chronos-app-detail")
                .height(130.0)
                .allow_drag(false)
                .allow_zoom(false)
                .allow_scroll(false)
                .show_background(false)
                .show_grid([false, true])
                .include_y(0.0)
                .include_y(max * 1.2)
                .x_axis_formatter(move |mark, _| {
                    let index = mark.value.round() as i64;
                    if index >= 0
                        && (index as usize) < labels_clone.len()
                        && (mark.value - index as f64).abs() < 0.01
                    {
                        labels_clone[index as usize].clone()
                    } else {
                        String::new()
                    }
                })
                .y_axis_formatter(|mark, _| format_short(mark.value * 60.0))
                .show(ui, |plot_ui| {
                    plot_ui.bar_chart(BarChart::new("Minutos", bars).color(p.accent));
                });
        }
        ui.add_space(6.0);
        let fg_share = percent(usage.foreground_secs as f64, usage.total_secs() as f64);
        ui.label(
            RichText::new(format!(
                "{:.0}% del tiempo de esta aplicación fue en primer plano · {} sesiones registradas",
                fg_share, usage.sessions
            ))
            .size(11.5)
            .color(p.muted),
        );
        progress_bar(ui, fg_share / 100.0, p.teal, 4.0);
    });
}

fn kpi(ui: &mut Ui, p: Palette, label: &str, value: &str) {
    ui.vertical(|ui| {
        ui.label(RichText::new(label).size(10.5).color(p.muted).strong());
        ui.label(RichText::new(value).size(20.0).strong());
    });
}
