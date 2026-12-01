//! Settings: tracking, appearance, startup, exclusions and data management.

use crate::app::ChronosApp;
use crate::config::{BackdropMode, ThemeMode};
use crate::core::statistics::format_duration;
use crate::ui::widgets::{card, divider, muted, section_title, segmented, toggle};
use egui::{Align, Layout, RichText, Ui};

pub fn show(ui: &mut Ui, app: &mut ChronosApp) {
    let p = app.pal;
    ui.label(RichText::new("Configuración").size(26.0).strong());
    ui.label(
        RichText::new("Controla cómo Chronos monitoriza, se muestra y almacena tus datos")
            .size(13.0)
            .color(p.muted),
    );
    ui.add_space(14.0);

    let mut changed = false;
    let snapshot = app.snapshot.clone();

    card(ui, p, |ui| {
        ui.set_width(ui.available_width());
        section_title(ui, "Seguimiento", Some("Motor de monitorización"));
        ui.add_space(6.0);

        changed |= row(
            ui,
            p,
            "Activar seguimiento",
            "Registrar el tiempo de uso de las aplicaciones.",
            |ui| toggle(ui, &mut app.settings.tracking_enabled, p.accent).changed(),
        );
        let _ = row(
            ui,
            p,
            "Estado actual",
            "Pausa temporal sin detener el motor.",
            |ui| {
                if snapshot.paused {
                    if ui.button("Reanudar").clicked() {
                        app.pause_tracking(false);
                    }
                } else if ui.button("Pausar").clicked() {
                    app.pause_tracking(true);
                }
                false
            },
        );
        changed |= row(
            ui,
            p,
            "Agrupar procesos auxiliares",
            "Chrome, WebView2 y hosts similares se contabilizan como una sola aplicación.",
            |ui| toggle(ui, &mut app.settings.group_child_processes, p.accent).changed(),
        );
        changed |= row(
            ui,
            p,
            "Excluir procesos del sistema",
            "Servicios, shell, antivirus y hosts UWP internos nunca se registran.",
            |ui| toggle(ui, &mut app.settings.exclude_system_apps, p.accent).changed(),
        );

        divider(ui, p);
        ui.add_space(4.0);
        changed |= slider_row(
            ui,
            p,
            "Intervalo de muestreo",
            "Comprobación ligera de la ventana activa.",
            &mut app.settings.poll_interval_ms,
            250..=5000,
            50,
            |v| format!("{:.2} s", v as f64 / 1000.0),
        );
        let mut window_refresh = app.settings.window_refresh_secs as u64;
        if slider_row(
            ui,
            p,
            "Escaneo de ventanas",
            "Detección de aplicaciones abiertas en segundo plano.",
            &mut window_refresh,
            1..=15,
            1,
            |v| format!("{v} s"),
        ) {
            app.settings.window_refresh_secs = window_refresh;
            changed = true;
        }
        let mut grace = app.settings.session_grace_secs as u64;
        if slider_row(
            ui,
            p,
            "Margen de sesión",
            "Tiempo que una app minimizada conserva su sesión abierta.",
            &mut grace,
            30..=600,
            10,
            |v| format!("{v} s"),
        ) {
            app.settings.session_grace_secs = grace;
            changed = true;
        }
        let mut idle = app.settings.idle_threshold_secs as u64;
        if slider_row(
            ui,
            p,
            "Umbral de inactividad",
            "Sin teclado ni ratón durante este tiempo no se contabiliza uso.",
            &mut idle,
            60..=1800,
            30,
            |v| format!("{:.0} min", v as f64 / 60.0),
        ) {
            app.settings.idle_threshold_secs = idle;
            changed = true;
        }
    });

    ui.add_space(12.0);

    card(ui, p, |ui| {
        ui.set_width(ui.available_width());
        section_title(
            ui,
            "Apariencia",
            Some("Tema y composición nativa de Windows 11"),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Tema").size(13.0).strong());
                muted(ui, "Oscuro, claro o el que use Windows.", 11.0);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut index = match app.settings.theme {
                    ThemeMode::Dark => 0,
                    ThemeMode::Light => 1,
                    ThemeMode::System => 2,
                };
                if segmented(ui, p, &["Oscuro", "Claro", "Sistema"], &mut index) {
                    app.settings.theme = match index {
                        0 => ThemeMode::Dark,
                        1 => ThemeMode::Light,
                        _ => ThemeMode::System,
                    };
                    changed = true;
                }
            });
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Fondo de ventana").size(13.0).strong());
                muted(ui, "Mica, Mica Alt o acrílico nativo.", 11.0);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = match app.settings.backdrop {
                    BackdropMode::None => "Opaco",
                    BackdropMode::Mica => "Mica",
                    BackdropMode::MicaAlt => "Mica Alt",
                    BackdropMode::Acrylic => "Acrílico",
                };
                egui::ComboBox::from_id_salt("chronos-backdrop")
                    .selected_text(label)
                    .width(120.0)
                    .show_ui(ui, |ui| {
                        for (mode, text) in [
                            (BackdropMode::None, "Opaco"),
                            (BackdropMode::Mica, "Mica"),
                            (BackdropMode::MicaAlt, "Mica Alt"),
                            (BackdropMode::Acrylic, "Acrílico"),
                        ] {
                            if ui
                                .selectable_label(app.settings.backdrop == mode, text)
                                .clicked()
                            {
                                app.settings.backdrop = mode;
                                changed = true;
                            }
                        }
                    });
            });
        });
        ui.add_space(8.0);
        changed |= row(
            ui,
            p,
            "Icono en la bandeja",
            "Mantener Chronos accesible junto al reloj.",
            |ui| toggle(ui, &mut app.settings.show_tray_icon, p.accent).changed(),
        );
    });

    ui.add_space(12.0);

    card(ui, p, |ui| {
        ui.set_width(ui.available_width());
        section_title(ui, "Inicio", Some("Arranque automático con Windows"));
        ui.add_space(6.0);
        changed |= row(
            ui,
            p,
            "Iniciar con Windows",
            "Registra Chronos en el arranque del usuario actual.",
            |ui| toggle(ui, &mut app.settings.start_with_windows, p.accent).changed(),
        );
        changed |= row(
            ui,
            p,
            "Iniciar minimizado",
            "Abre directamente en la bandeja del sistema.",
            |ui| toggle(ui, &mut app.settings.start_minimized, p.accent).changed(),
        );
    });

    ui.add_space(12.0);

    card(ui, p, |ui| {
        ui.set_width(ui.available_width());
        section_title(
            ui,
            "Exclusiones",
            Some("Aplicaciones que nunca se contabilizan"),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let response = ui.add(
                egui::TextEdit::singleline(&mut app.new_exclusion)
                    .hint_text("p. ej. spotify.exe")
                    .desired_width(220.0),
            );
            let submit = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.button("Añadir exclusión").clicked() || submit)
                && !app.new_exclusion.trim().is_empty()
            {
                app.add_exclusion(&app.new_exclusion.clone());
            }
        });
        if !app.settings.excluded_apps.is_empty() {
            ui.add_space(6.0);
            let mut remove: Option<String> = None;
            for entry in app.settings.excluded_apps.clone() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("×").size(14.0).color(p.danger));
                    ui.label(RichText::new(&entry).size(12.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Quitar").clicked() {
                            remove = Some(entry.clone());
                        }
                    });
                });
            }
            if let Some(entry) = remove {
                app.remove_exclusion(&entry);
            }
        }
        ui.add_space(8.0);
        muted(ui, "Aplicaciones detectadas recientemente:", 11.0);
        let known = app.data.known_apps.clone();
        egui::ScrollArea::vertical()
            .max_height(180.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for usage in known.iter().take(60) {
                    let excluded = app.is_excluded(&usage.app_id, usage.exe_path.as_deref());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&usage.name).size(12.0));
                        ui.label(
                            RichText::new(
                                usage
                                    .exe_path
                                    .as_deref()
                                    .and_then(|p| p.rsplit('\\').next())
                                    .unwrap_or(""),
                            )
                            .size(10.0)
                            .color(p.muted),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let label = if excluded { "Incluir" } else { "Excluir" };
                            if ui.small_button(label).clicked() {
                                app.toggle_exclusion(&usage.app_id, usage.exe_path.as_deref());
                            }
                        });
                    });
                }
            });
    });

    ui.add_space(12.0);

    card(ui, p, |ui| {
        ui.set_width(ui.available_width());
        section_title(ui, "Datos", Some("Todo se guarda localmente en SQLite"));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Tamaño de la base de datos").size(12.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} · {} sesiones guardadas",
                        human_bytes(app.data.db_bytes),
                        app.data.session_count
                    ))
                    .size(11.5)
                    .color(p.muted),
                );
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Conservar historial").size(12.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Aplicar retención").clicked() {
                    app.purge_older_than(app.purge_days);
                }
                ui.add(
                    egui::DragValue::new(&mut app.purge_days)
                        .range(7..=3650)
                        .suffix(" días"),
                );
            });
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Abrir carpeta de datos").clicked() {
                app.open_data_folder();
            }
            if ui.button("Compactar base de datos").clicked() {
                app.vacuum_database();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if app.confirm_delete {
                    if ui
                        .button(RichText::new("Confirmar borrado definitivo").color(p.danger))
                        .clicked()
                    {
                        app.delete_all_data();
                    }
                    if ui.button("Cancelar").clicked() {
                        app.confirm_delete = false;
                    }
                } else if ui.button("Borrar todo el historial").clicked() {
                    app.confirm_delete = true;
                }
            });
        });
    });

    ui.add_space(12.0);

    card(ui, p, |ui| {
        ui.set_width(ui.available_width());
        section_title(ui, "Acerca de Chronos", None);
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!(
                "Chronos {} · motor nativo Win32/UWP en Rust · SQLite local",
                env!("CARGO_PKG_VERSION")
            ))
            .size(12.0),
        );
        muted(
            ui,
            "Sin telemetría, sin nube y sin servicios externos. La ventana usa Mica/Mica Alt nativos de Windows 11; los mods de transparencia de Windhawk se componen con el backdrop del sistema (compatibilidad visual, no garantizada con todos los mods).",
            11.0,
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!(
                "Seguimiento activo: {} · Total hoy: {}",
                if snapshot.tracking { "sí" } else { "no" },
                format_duration(snapshot.today_foreground + snapshot.today_background)
            ))
            .size(11.0)
            .color(p.muted),
        );
    });

    if changed {
        app.save_settings();
        app.apply_settings();
    }
}

fn row(
    ui: &mut Ui,
    _p: crate::ui::theme::Palette,
    title: &str,
    description: &str,
    control: impl FnOnce(&mut Ui) -> bool,
) -> bool {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(title).size(13.0).strong());
            muted(ui, description, 11.0);
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| control(ui))
            .inner
    })
    .inner
}

fn slider_row(
    ui: &mut Ui,
    _p: crate::ui::theme::Palette,
    title: &str,
    description: &str,
    value: &mut u64,
    range: std::ops::RangeInclusive<u64>,
    step: u64,
    format: impl Fn(u64) -> String,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(title).size(13.0).strong());
            muted(ui, description, 11.0);
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut v = *value as f64;
            let response = ui.add(
                egui::Slider::new(&mut v, (*range.start() as f64)..=(*range.end() as f64))
                    .step_by(step as f64)
                    .show_value(false)
                    .custom_formatter(|x, _| format(x as u64)),
            );
            if response.changed() {
                *value = v as u64;
                changed = true;
            }
            ui.label(
                RichText::new(format(*value))
                    .size(11.5)
                    .color(ui.visuals().weak_text_color()),
            );
        });
    });
    changed
}

fn human_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}
