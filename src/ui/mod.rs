//! Window chrome: custom sidebar, top bar and content router.

pub mod applications;
pub mod dashboard;
pub mod history;
pub mod settings;
pub mod statistics;
pub mod theme;
pub mod widgets;

use crate::app::{ChronosApp, Tab};
use crate::core::statistics::format_duration;
use crate::ui::theme::Palette;
use crate::ui::widgets::{paint_nav_icon, pill, NavIcon};
use egui::{Align, Color32, CornerRadius, FontId, Layout, RichText, Sense, Stroke, Vec2};

fn nav_icon(tab: Tab) -> NavIcon {
    match tab {
        Tab::Dashboard => NavIcon::Dashboard,
        Tab::Applications => NavIcon::Apps,
        Tab::Statistics => NavIcon::Stats,
        Tab::History => NavIcon::History,
        Tab::Settings => NavIcon::Settings,
    }
}

pub fn sidebar(ui: &mut egui::Ui, app: &mut ChronosApp) {
    let p = app.pal;
    egui::Panel::left("chronos-sidebar")
        .exact_size(204.0)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(p.panel)
                .inner_margin(egui::Margin::symmetric(14, 18)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(logo) = &app.logo {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                    ui.painter().image(
                        logo.id(),
                        rect,
                        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(9), p.accent);
                }
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(
                        RichText::new("CHRONOS")
                            .size(15.0)
                            .strong()
                            .extra_letter_spacing(1.6),
                    );
                    ui.label(
                        RichText::new("SCREEN TIME")
                            .size(8.5)
                            .color(p.muted)
                            .extra_letter_spacing(1.8),
                    );
                });
            });

            ui.add_space(22.0);
            ui.label(
                RichText::new("PRINCIPAL")
                    .size(9.0)
                    .color(p.muted.gamma_multiply(0.85))
                    .extra_letter_spacing(1.4),
            );
            ui.add_space(4.0);

            for tab in [
                Tab::Dashboard,
                Tab::Applications,
                Tab::Statistics,
                Tab::History,
                Tab::Settings,
            ] {
                if nav_item(ui, p, tab, app.tab == tab) {
                    app.tab = tab;
                }
            }

            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                ui.add_space(2.0);
                let snapshot = app.snapshot.clone();
                let status = if snapshot.paused {
                    ("En pausa", p.muted)
                } else if snapshot.locked {
                    ("Bloqueado", p.muted)
                } else if !snapshot.tracking {
                    ("Desactivado", p.danger)
                } else if snapshot.idle {
                    ("Inactivo", p.teal)
                } else {
                    ("Monitorizando", p.good)
                };

                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 8))
                    .stroke(Stroke::new(1.0, p.stroke))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let (dot, _) =
                                ui.allocate_exact_size(Vec2::new(8.0, 8.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 3.5, status.1);
                            ui.label(RichText::new(status.0).size(11.0).color(status.1));
                        });
                        ui.add_space(3.0);
                        ui.label(
                            RichText::new(format!(
                                "Hoy · {}",
                                format_duration(
                                    snapshot.today_foreground + snapshot.today_background
                                )
                            ))
                            .size(14.0)
                            .strong(),
                        );
                        ui.add_space(6.0);
                        let label = if snapshot.paused {
                            "Reanudar"
                        } else {
                            "Pausar"
                        };
                        if ui
                            .add(
                                egui::Button::new(RichText::new(label).size(11.5))
                                    .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 12))
                                    .min_size(Vec2::new(ui.available_width(), 24.0)),
                            )
                            .clicked()
                        {
                            let paused = snapshot.paused;
                            app.pause_tracking(!paused);
                        }
                    });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!("v{} · datos locales", env!("CARGO_PKG_VERSION")))
                        .size(9.5)
                        .color(p.muted.gamma_multiply(0.8)),
                );
            });
        });
}

fn nav_item(ui: &mut egui::Ui, p: Palette, tab: Tab, selected: bool) -> bool {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 38.0), Sense::click());
    let hovered = response.hovered();
    if selected {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(10), p.accent_soft);
        ui.painter().rect_filled(
            egui::Rect::from_min_size(rect.left_top() + Vec2::new(0.0, 10.0), Vec2::new(3.0, 18.0)),
            CornerRadius::same(2),
            p.accent,
        );
    } else if hovered {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(10),
            Color32::from_rgba_unmultiplied(255, 255, 255, 10),
        );
    }
    let icon_rect =
        egui::Rect::from_center_size(rect.left_center() + Vec2::new(22.0, 0.0), Vec2::splat(17.0));
    let color = if selected {
        p.accent
    } else if hovered {
        p.text
    } else {
        p.muted
    };
    paint_nav_icon(ui.painter(), icon_rect, nav_icon(tab), color, 1.5);
    ui.painter().text(
        rect.left_center() + Vec2::new(42.0, 0.0),
        egui::Align2::LEFT_CENTER,
        tab.title(),
        FontId::proportional(13.0),
        color,
    );
    if selected {
        ui.painter()
            .circle_filled(rect.right_center() - Vec2::new(14.0, 0.0), 2.2, p.accent);
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

pub fn topbar(ui: &mut egui::Ui, app: &mut ChronosApp) {
    let p = app.pal;
    egui::Panel::top("chronos-topbar")
        .exact_size(54.0)
        .frame(
            egui::Frame::new()
                .fill(Color32::TRANSPARENT)
                .inner_margin(egui::Margin::symmetric(18, 12)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(app.tab.title()).size(12.5).color(p.muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let snapshot = app.snapshot.clone();
                    let (label, color) = if snapshot.paused {
                        ("Pausado", p.muted)
                    } else if snapshot.locked {
                        ("Sesión bloqueada", p.muted)
                    } else if !snapshot.tracking {
                        ("Seguimiento desactivado", p.danger)
                    } else if snapshot.idle {
                        ("Inactivo", p.teal)
                    } else {
                        ("Seguimiento activo", p.good)
                    };
                    pill(ui, label, color, true);

                    if let Some(name) = snapshot.foreground_name.as_deref() {
                        if snapshot.tracking && !snapshot.paused && !snapshot.idle {
                            ui.label(
                                RichText::new(format!("En uso: {name}"))
                                    .size(11.5)
                                    .color(p.muted),
                            );
                            ui.add_space(4.0);
                        }
                    }

                    let pause_label = if snapshot.paused {
                        "Reanudar"
                    } else {
                        "Pausar"
                    };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(pause_label).size(11.5))
                                .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 10))
                                .stroke(Stroke::new(1.0, p.stroke))
                                .corner_radius(CornerRadius::same(9)),
                        )
                        .clicked()
                    {
                        let paused = snapshot.paused;
                        app.pause_tracking(!paused);
                    }
                });
            });
        });
}

pub fn central(ui: &mut egui::Ui, app: &mut ChronosApp) {
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(Color32::TRANSPARENT)
                .inner_margin(egui::Margin::symmetric(18, 4)),
        )
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    match app.tab {
                        Tab::Dashboard => dashboard::show(ui, app),
                        Tab::Applications => applications::show(ui, app),
                        Tab::Statistics => statistics::show(ui, app),
                        Tab::History => history::show(ui, app),
                        Tab::Settings => settings::show(ui, app),
                    }
                    ui.add_space(18.0);
                });
        });
}
