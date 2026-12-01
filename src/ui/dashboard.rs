//! Dashboard: today at a glance.

use crate::app::ChronosApp;
use crate::core::application::merge_live;
use crate::core::statistics::{format_duration, format_short, percent};
use crate::ui::widgets::{app_icon, card, kpi_card, muted, progress_bar, section_title, NavIcon};
use chrono::Datelike;
use egui::{vec2, Align, Layout, RichText};
use egui_plot::{Bar, BarChart, Legend, Plot};

pub fn show(ui: &mut egui::Ui, app: &mut ChronosApp) {
    let p = app.pal;
    let snapshot = app.snapshot.clone();
    let now = chrono::Local::now();
    let date_label = format!(
        "{} {} de {}",
        crate::core::statistics::weekday_label(now.date_naive()),
        now.day(),
        crate::core::statistics::month_name(now.month())
    );

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Resumen de hoy").size(26.0).strong());
            ui.label(RichText::new(date_label).size(13.0).color(p.muted));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(name) = &snapshot.foreground_name {
                if snapshot.tracking && !snapshot.paused && !snapshot.idle && !snapshot.locked {
                    ui.label(
                        RichText::new(format!("En primer plano: {name}"))
                            .size(12.0)
                            .color(p.muted),
                    );
                }
            }
        });
    });

    ui.add_space(16.0);

    let total = snapshot.today_foreground + snapshot.today_background;
    let foreground_share = percent(snapshot.today_foreground, total);

    ui.columns(3, |cols| {
        kpi_card(
            &mut cols[0],
            p,
            "Tiempo total",
            &format_duration(total),
            "Uso registrado hoy",
            p.accent,
            NavIcon::Clock,
        );
        kpi_card(
            &mut cols[1],
            p,
            "Primer plano",
            &format_duration(snapshot.today_foreground),
            &format!("{:.0}% del tiempo total", foreground_share),
            p.teal,
            NavIcon::Dashboard,
        );
        kpi_card(
            &mut cols[2],
            p,
            "Segundo plano",
            &format_duration(snapshot.today_background),
            &format!("{} aplicaciones abiertas", snapshot.apps_open),
            p.accent,
            NavIcon::Apps,
        );
    });

    ui.add_space(14.0);

    let mut apps = app.data.today_apps.clone();
    merge_live(&mut apps, &snapshot.live);
    let top_total = apps
        .iter()
        .map(|a| a.total_secs() as f64)
        .fold(0.0, f64::max)
        .max(1.0);

    let available = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            vec2(available * 0.43 - 8.0, 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                card(ui, p, |ui| {
                    ui.set_width(ui.available_width());
                    section_title(ui, "Aplicaciones más usadas", Some("Hoy"));
                    ui.add_space(6.0);
                    if apps.is_empty() {
                        empty_state(ui, p, "Todavía no hay actividad registrada hoy.");
                    } else {
                        for usage in apps.iter().take(7) {
                            ui.horizontal(|ui| {
                                app_icon(
                                    ui,
                                    &mut app.icons,
                                    p,
                                    &usage.app_id,
                                    &usage.name,
                                    usage.icon_png.as_deref(),
                                    30.0,
                                );
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.label(RichText::new(&usage.name).size(13.0).strong());
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {} sesiones",
                                            format_duration(usage.foreground_secs as f64),
                                            usage.sessions
                                        ))
                                        .size(11.0)
                                        .color(p.muted),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let time = format_duration(usage.total_secs() as f64);
                                    ui.label(RichText::new(time).size(13.0).strong());
                                });
                            });
                            let ratio = usage.total_secs() as f32 / top_total as f32;
                            progress_bar(ui, ratio, p.accent, 5.0);
                            ui.add_space(3.0);
                        }
                    }
                });
                ui.add_space(10.0);
                card(ui, p, |ui| {
                    ui.set_width(ui.available_width());
                    section_title(ui, "Insight", Some("Equilibrio de uso"));
                    ui.add_space(6.0);
                    if total < 60.0 {
                        muted(
                            ui,
                            "Sigue usando tu equipo: Chronos necesita unos minutos para generar estadísticas significativas.",
                            12.0,
                        );
                    } else {
                        let most_used = apps.first();
                        if let Some(top) = most_used {
                            muted(
                                ui,
                                &format!(
                                    "{} concentra el {:.0}% del tiempo total de hoy ({}) y estuvo {} en primer plano.",
                                    top.name,
                                    percent(top.total_secs() as f64, total),
                                    format_duration(top.total_secs() as f64),
                                    format_duration(top.foreground_secs as f64)
                                ),
                                12.0,
                            );
                        }
                        ui.add_space(6.0);
                        muted(
                            ui,
                            &format!(
                                "Tiempo de primer plano: {}. Tiempo en segundo plano: {}.",
                                format_duration(snapshot.today_foreground),
                                format_duration(snapshot.today_background)
                            ),
                            12.0,
                        );
                    }
                });
            },
        );

        ui.allocate_ui_with_layout(
            vec2(available * 0.57 - 12.0, 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                card(ui, p, |ui| {
                    ui.set_width(ui.available_width());
                    section_title(ui, "Actividad por hora", Some("Primer y segundo plano"));
                    ui.add_space(4.0);
                    hourly_plot(ui, app);
                });
                ui.add_space(10.0);
                card(ui, p, |ui| {
                    ui.set_width(ui.available_width());
                    section_title(ui, "Últimos 7 días", Some("Tiempo total por día"));
                    ui.add_space(4.0);
                    week_plot(ui, app);
                });
            },
        );
    });
}

fn empty_state(ui: &mut egui::Ui, p: crate::ui::theme::Palette, text: &str) {
    ui.add_space(18.0);
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(44.0, 44.0), egui::Sense::hover());
        ui.painter().circle_stroke(
            rect.center(),
            18.0,
            egui::Stroke::new(1.5, p.muted.gamma_multiply(0.6)),
        );
        ui.painter().line_segment(
            [rect.center(), rect.center() + vec2(0.0, -9.0)],
            egui::Stroke::new(1.5, p.muted),
        );
        ui.painter().line_segment(
            [rect.center(), rect.center() + vec2(6.0, 4.0)],
            egui::Stroke::new(1.5, p.muted),
        );
        ui.add_space(4.0);
        ui.label(RichText::new(text).size(12.0).color(p.muted));
    });
    ui.add_space(18.0);
}

pub fn hourly_plot(ui: &mut egui::Ui, app: &ChronosApp) {
    let p = app.pal;
    let hourly = app.data.hourly;
    let mut fg_bars = Vec::with_capacity(24);
    let mut bg_bars = Vec::with_capacity(24);
    for (hour, (fg, bg)) in hourly.iter().enumerate() {
        let h = hour as f64;
        fg_bars.push(Bar::new(h - 0.19, fg / 60.0).width(0.36));
        bg_bars.push(Bar::new(h + 0.19, bg / 60.0).width(0.36));
    }
    let max = hourly
        .iter()
        .map(|(fg, bg)| (fg + bg) / 60.0)
        .fold(0.0, f64::max)
        .max(5.0);
    let plot = Plot::new("chronos-hourly")
        .height(196.0)
        .allow_drag(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .show_background(false)
        .show_grid([false, true])
        .include_y(0.0)
        .include_y(max * 1.15)
        .x_axis_formatter(|mark, _| {
            let hour = mark.value.round();
            if (0.0..=23.0).contains(&hour) && mark.value.fract().abs() < 0.01 {
                format!("{:02}h", hour as i32)
            } else {
                String::new()
            }
        })
        .y_axis_formatter(|mark, _| format_short(mark.value * 60.0))
        .legend(Legend::default());
    plot.show(ui, |plot_ui| {
        plot_ui.bar_chart(
            BarChart::new("Primer plano", fg_bars)
                .color(p.teal)
                .width(0.36),
        );
        plot_ui.bar_chart(
            BarChart::new("Segundo plano", bg_bars)
                .color(p.accent.gamma_multiply(0.75))
                .width(0.36),
        );
    });
}

pub fn week_plot(ui: &mut egui::Ui, app: &ChronosApp) {
    let p = app.pal;
    let days = &app.data.week;
    let mut fg = Vec::with_capacity(days.len());
    let mut bg = Vec::with_capacity(days.len());
    for (index, day) in days.iter().enumerate() {
        let x = index as f64;
        fg.push(Bar::new(x - 0.18, day.foreground_secs as f64 / 3600.0).width(0.34));
        bg.push(Bar::new(x + 0.18, day.background_secs as f64 / 3600.0).width(0.34));
    }
    let labels: Vec<String> = days
        .iter()
        .filter_map(|d| crate::core::statistics::parse_day(&d.day))
        .map(|date| crate::core::statistics::weekday_label(date).to_string())
        .collect();
    let max = days
        .iter()
        .map(|d| d.total_secs() as f64 / 3600.0)
        .fold(0.0, f64::max)
        .max(0.25);
    let labels_clone = labels.clone();
    Plot::new("chronos-week")
        .height(150.0)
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
        .y_axis_formatter(|mark, _| format!("{:.0}h", mark.value))
        .show(ui, |plot_ui| {
            plot_ui.bar_chart(BarChart::new("Primer plano", fg).color(p.teal).width(0.34));
            plot_ui.bar_chart(
                BarChart::new("Segundo plano", bg)
                    .color(p.accent.gamma_multiply(0.75))
                    .width(0.34),
            );
        });
}
