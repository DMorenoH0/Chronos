//! Statistics: hourly distribution, daily comparison, weekly/monthly views.

use crate::app::ChronosApp;
use crate::core::statistics::{format_duration, format_short, parse_day, percent};
use crate::ui::widgets::{
    app_icon, card, kpi_card, muted, progress_bar, section_title, segmented, NavIcon,
};
use egui::{Align, Layout, RichText};
use egui_plot::{Bar, BarChart, Legend, Plot};

const PERIODS: &[&str] = &["7 días", "30 días"];

pub fn show(ui: &mut egui::Ui, app: &mut ChronosApp) {
    let p = app.pal;
    let days = app.data.range_days.clone();
    let apps = app.data.range_apps.clone();
    let total_fg: i64 = days.iter().map(|d| d.foreground_secs).sum();
    let total_bg: i64 = days.iter().map(|d| d.background_secs).sum();
    let total = total_fg + total_bg;
    let day_count = days.len().max(1) as f64;
    let average = total as f64 / day_count;

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Estadísticas").size(26.0).strong());
            ui.label(
                RichText::new(format!(
                    "Comparativa de los últimos {} días",
                    days.len().max(1)
                ))
                .size(13.0)
                .color(p.muted),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if segmented(ui, p, PERIODS, &mut app.stats_period) {
                app.refresh_data(true);
            }
        });
    });
    ui.add_space(14.0);

    ui.columns(3, |cols| {
        kpi_card(
            &mut cols[0],
            p,
            "Tiempo registrado",
            &format_duration(total as f64),
            "Primer y segundo plano",
            p.accent,
            NavIcon::Stats,
        );
        kpi_card(
            &mut cols[1],
            p,
            "Media diaria",
            &format_duration(average),
            "Por día con datos",
            p.teal,
            NavIcon::Clock,
        );
        kpi_card(
            &mut cols[2],
            p,
            "Aplicación principal",
            apps.first().map(|a| a.name.as_str()).unwrap_or("—"),
            &apps
                .first()
                .map(|a| format_duration(a.total_secs() as f64))
                .unwrap_or_else(|| "Sin datos".into()),
            p.accent,
            NavIcon::Apps,
        );
    });
    ui.add_space(14.0);

    card(ui, p, |ui| {
        ui.set_width(ui.available_width());
        section_title(
            ui,
            "Uso diario",
            Some("Comparación entre días: primer y segundo plano"),
        );
        ui.add_space(4.0);
        daily_plot(ui, app, &days);
    });
    ui.add_space(12.0);

    let available = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(available * 0.46 - 8.0, 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                card(ui, p, |ui| {
                    ui.set_width(ui.available_width());
                    section_title(ui, "Distribución por horas", Some("Hoy"));
                    ui.add_space(4.0);
                    crate::ui::dashboard::hourly_plot(ui, app);
                });
            },
        );
        ui.allocate_ui_with_layout(
            egui::vec2(available * 0.54 - 12.0, 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                card(ui, p, |ui| {
                    ui.set_width(ui.available_width());
                    section_title(
                        ui,
                        "Aplicaciones más utilizadas",
                        Some("Periodo seleccionado"),
                    );
                    ui.add_space(8.0);
                    if apps.is_empty() {
                        muted(ui, "Sin datos en este periodo.", 12.0);
                    } else {
                        let max = apps
                            .iter()
                            .map(|a| a.total_secs() as f32)
                            .fold(1.0, f32::max);
                        for usage in apps.iter().take(8) {
                            ui.horizontal(|ui| {
                                app_icon(
                                    ui,
                                    &mut app.icons,
                                    p,
                                    &usage.app_id,
                                    &usage.name,
                                    usage.icon_png.as_deref(),
                                    26.0,
                                );
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.label(RichText::new(&usage.name).size(12.5).strong());
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {:.0}% del total",
                                            format_duration(usage.total_secs() as f64),
                                            percent(usage.total_secs() as f64, total as f64)
                                        ))
                                        .size(10.5)
                                        .color(p.muted),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "+{}",
                                            format_short(usage.foreground_secs as f64)
                                        ))
                                        .size(11.0)
                                        .color(p.teal),
                                    );
                                });
                            });
                            progress_bar(ui, usage.total_secs() as f32 / max, p.accent, 4.0);
                            ui.add_space(5.0);
                        }
                    }
                });
            },
        );
    });
}

fn daily_plot(ui: &mut egui::Ui, app: &ChronosApp, days: &[crate::database::models::DayTotal]) {
    let p = app.pal;
    let mut fg = Vec::with_capacity(days.len());
    let mut bg = Vec::with_capacity(days.len());
    for (index, day) in days.iter().enumerate() {
        let x = index as f64;
        fg.push(Bar::new(x - 0.19, day.foreground_secs as f64 / 3600.0).width(0.36));
        bg.push(Bar::new(x + 0.19, day.background_secs as f64 / 3600.0).width(0.36));
    }
    let labels: Vec<String> = days
        .iter()
        .filter_map(|d| parse_day(&d.day))
        .map(|date| {
            if days.len() > 10 {
                date.format("%d/%m").to_string()
            } else {
                crate::core::statistics::weekday_label(date).to_string()
            }
        })
        .collect();
    let label_step = if labels.len() > 12 { 3 } else { 1 };
    let labels_clone = labels.clone();
    let max = days
        .iter()
        .map(|d| d.total_secs() as f64 / 3600.0)
        .fold(0.0, f64::max)
        .max(0.25);
    Plot::new("chronos-daily")
        .height(220.0)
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
                if index as usize % label_step == 0 {
                    return labels_clone[index as usize].clone();
                }
            }
            String::new()
        })
        .y_axis_formatter(|mark, _| format!("{:.0}h", mark.value))
        .legend(Legend::default())
        .show(ui, |plot_ui| {
            plot_ui.bar_chart(BarChart::new("Primer plano", fg).color(p.teal).width(0.36));
            plot_ui.bar_chart(
                BarChart::new("Segundo plano", bg)
                    .color(p.accent.gamma_multiply(0.75))
                    .width(0.36),
            );
        });
}
