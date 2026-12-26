use super::{
    atmosphere::{self, Ambient, Palette, Theme},
    icons,
    model::{DoctorSeverity, FriendStatus, Handler, Section, State},
};
use eframe::egui::{self, Button, Color32, Frame, RichText, Sense, Stroke, Ui, Vec2};

pub fn show(ui: &mut Ui, s: &mut State) {
    let pal = atmosphere::current_palette(ui.ctx());
    match s.section {
        Section::Handlers => handlers(ui, s, &pal),
        Section::Mods => mods(ui, s, &pal),
        Section::Friends => friends(ui, s, &pal),
        Section::Doctor => doctor(ui, s, &pal),
        _ => {
            ui.label(
                RichText::new("Selecciona una vista desde la navegación.")
                    .color(pal.ink_muted)
                    .size(14.0),
            );
        }
    }
    if !s.notice.is_empty() {
        ui.add_space(6.0);
        notice_bar(ui, &s.notice, &pal);
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8,
    )
}

fn panel(ui: &mut Ui, pal: &Palette, add: impl FnOnce(&mut Ui)) {
    panel_bordered(ui, pal, pal.border, add);
}

fn panel_bordered(ui: &mut Ui, pal: &Palette, border: Color32, add: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(8)
        .inner_margin(12.0)
        .show(ui, add);
}

fn header(ui: &mut Ui, key: &str, title: &str, subtitle: &str, pal: &Palette) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
        icons::paint(ui, key, rect, pal.accent_text);

        ui.vertical(|ui| {
            ui.label(RichText::new(title).size(24.0).strong().color(pal.ink));
            ui.label(RichText::new(subtitle).size(13.0).color(pal.ink_muted));
        });
    });
    ui.add_space(14.0);
}

fn badge(ui: &mut Ui, text: &str, color: Color32) {
    Frame::new()
        .fill(color.gamma_multiply(0.16))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.65)))
        .corner_radius(6)
        .inner_margin([7_i8, 3_i8])
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).strong().color(color));
        });
}

fn tag_pill(ui: &mut Ui, text: &str, pal: &Palette) {
    Frame::new()
        .fill(pal.surface_2)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(6)
        .inner_margin([8_i8, 3_i8])
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).color(pal.accent_text));
        });
}

fn stat(ui: &mut Ui, value: impl Into<String>, label: &str, pal: &Palette) {
    Frame::new()
        .fill(pal.surface_2)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(6)
        .inner_margin([8_i8, 3_i8])
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new(value).size(12.0).strong().color(pal.ink));
                ui.label(RichText::new(label).color(pal.ink_muted).size(12.0));
            });
        });
}

fn notice_bar(ui: &mut Ui, text: &str, pal: &Palette) {
    Frame::new()
        .fill(pal.accent_soft)
        .stroke(Stroke::new(1.0, pal.accent.gamma_multiply(0.55)))
        .corner_radius(8)
        .inner_margin([10_i8, 6_i8])
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.0).color(pal.accent_text));
        });
}

fn secondary_button(text: &str, pal: &Palette) -> Button<'static> {
    Button::new(RichText::new(text.to_owned()).color(pal.ink))
        .fill(pal.surface_2)
        .stroke(Stroke::new(1.0, pal.border))
}

fn primary_button(text: &str, pal: &Palette) -> Button<'static> {
    Button::new(RichText::new(text.to_owned()).strong().color(pal.accent_ink)).fill(pal.accent)
}

fn friend_status_color(status: FriendStatus, pal: &Palette) -> Color32 {
    match status {
        FriendStatus::Playing => pal.ok,
        FriendStatus::Online => pal.accent_2,
        FriendStatus::Offline => pal.ink_muted,
    }
}

fn doctor_severity_color(severity: DoctorSeverity, pal: &Palette) -> Color32 {
    match severity {
        DoctorSeverity::Error => pal.danger,
        DoctorSeverity::Warn => pal.warn,
        DoctorSeverity::Ok => pal.ok,
    }
}

fn handlers(ui: &mut Ui, s: &State, pal: &Palette) {
    header(
        ui,
        "handlers",
        "Handlers",
        "Motores que convierten un juego local en multijugador por asientos.",
        pal,
    );

    let ready = s
        .handlers
        .iter()
        .filter(|handler| handler.status == HandlerStatus::Ready)
        .count();
    let warn = s
        .handlers
        .iter()
        .filter(|handler| handler.status == HandlerStatus::Warn)
        .count();
    let summary = if warn > 0 {
        format!(
            "{} handlers · {} listos · {} por revisar",
            s.handlers.len(),
            ready,
            warn
        )
    } else {
        format!("{} handlers · {} listos", s.handlers.len(), ready)
    };

    ui.label(RichText::new(summary).size(12.0).color(pal.ink_muted));
    ui.add_space(8.0);

    for handler in &s.handlers {
        handler_card(ui, s, handler, pal);
        ui.add_space(8.0);
    }
}

fn handler_card(ui: &mut Ui, s: &State, handler: &Handler, pal: &Palette) {
    let border = match handler.status {
        HandlerStatus::Warn => mix(pal.border, pal.warn, 0.45),
        _ => pal.border,
    };
    panel_bordered(ui, pal, border, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(handler.name)
                        .size(17.0)
                        .strong()
                        .color(pal.ink),
                );
                ui.label(
                    RichText::new(format!("{} · v{}", handler.kind, handler.version))
                        .size(12.0)
                        .color(pal.ink_muted),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                badge(ui, handler.status.label(), handler.status.color(pal));
            });
        });

        ui.add_space(8.0);
        ui.label(RichText::new(handler.description).color(pal.ink).size(13.0));

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            stat(ui, handler.players.to_string(), "asientos", pal);
            ui.add_space(6.0);
            stat(ui, handler.games.len().to_string(), "juegos", pal);
        });

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            for game_id in handler.games {
                if let Some(game) = s.games.iter().find(|game| game.id == *game_id) {
                    tag_pill(ui, game.title, pal);
                }
            }
        });
    });
}

fn mods(ui: &mut Ui, s: &mut State, pal: &Palette) {
    header(
        ui,
        "mods",
        "Mods",
        "Mods detectados por juego. Puedes activarlos sin reinstalarlos.",
        pal,
    );

    let enabled = s.mods.iter().filter(|entry| entry.enabled).count();

    ui.label(
        RichText::new(format!("{} mods · {} activos", s.mods.len(), enabled))
            .size(12.0)
            .color(pal.ink_muted),
    );
    ui.add_space(8.0);

    for index in 0..s.mods.len() {
        let entry = &s.mods[index];
        let game_title = s
            .games
            .iter()
            .find(|game| game.id == entry.game_id)
            .map(|game| game.title)
            .unwrap_or("Sin juego");

        let name = entry.name;
        let version = entry.version;
        let author = entry.author;
        let size_mb = entry.size_mb;
        let description = entry.description;
        let initially_enabled = entry.enabled;
        let border = if initially_enabled {
            mix(pal.border, pal.accent, 0.45)
        } else {
            pal.border
        };

        panel_bordered(ui, pal, border, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(name).strong().color(pal.ink));
                        ui.label(
                            RichText::new(format!("v{version}"))
                                .size(11.0)
                                .color(pal.ink_muted),
                        );
                    });

                    ui.label(
                        RichText::new(format!("{game_title} · {author} · {size_mb} MB"))
                            .size(12.0)
                            .color(pal.ink_muted),
                    );
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut enabled = initially_enabled;
                    let response = ui
                        .add(egui::Checkbox::new(
                            &mut enabled,
                            RichText::new(if initially_enabled {
                                "Activo"
                            } else {
                                "Inactivo"
                            })
                            .color(if initially_enabled {
                                pal.ok
                            } else {
                                pal.ink_muted
                            }),
                        ))
                        .accessible_name(format!("Activar {name}"));
                    if response.changed() {
                        toggle_mod(s, index);
                    }
                });
            });

            ui.add_space(6.0);
            ui.label(RichText::new(description).size(13.0).color(pal.ink));
        });

        ui.add_space(8.0);
    }
}

fn friends(ui: &mut Ui, s: &mut State, pal: &Palette) {
    header(
        ui,
        "friends",
        "Amigos",
        "Conexión directa sin cuentas externas. Invita a tu sesión con un clic.",
        pal,
    );

    panel(ui, pal, |ui| {
        ui.horizontal(|ui| {
            avatar(ui, "IV", pal.accent, pal.accent_ink, pal.accent);

            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Ivan").strong().color(pal.ink));
                    badge(ui, "En línea", pal.ok);
                });

                ui.label(
                    RichText::new("Nodo P2P: tsg-7f9a-41c2")
                        .size(12.0)
                        .color(pal.ink_muted),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(secondary_button("Copiar código", pal)).clicked() {
                    ui.ctx().copy_text("tsg-7f9a-41c2".to_owned());
                    s.notice = "Código tsg-7f9a-41c2 copiado".into();
                }
            });
        });
    });

    ui.add_space(10.0);

    for index in 0..s.friends.len() {
        friend_row(ui, s, index, pal);
        ui.add_space(8.0);
    }
}

fn avatar(ui: &mut Ui, initials: &str, fill: Color32, ink: Color32, stroke: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 19.0, fill);
    ui.painter()
        .circle_stroke(rect.center(), 19.0, Stroke::new(1.0, stroke));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initials,
        egui::FontId::proportional(13.0),
        ink,
    );
}

fn friend_row(ui: &mut Ui, s: &mut State, index: usize, pal: &Palette) {
    let friend = &s.friends[index];
    let initials = friend.initials;
    let name = friend.name;
    let activity = friend.activity;
    let status = friend.status;
    let status_label = friend.status.label();
    let invited = friend.invited;
    let status_color = friend_status_color(status, pal);

    panel(ui, pal, |ui| {
        ui.horizontal(|ui| {
            let ring = if status == FriendStatus::Offline {
                pal.border
            } else {
                status_color.gamma_multiply(0.65)
            };
            avatar(ui, initials, pal.surface_2, pal.ink, ring);

            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(name).strong().color(pal.ink));
                    badge(ui, status_label, status_color);
                });

                ui.label(RichText::new(activity).size(12.0).color(pal.ink_muted));
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let disabled = status == FriendStatus::Offline || invited;
                let btn = if invited {
                    secondary_button("Invitación enviada", pal)
                } else if disabled {
                    Button::new(RichText::new("Desconectada").color(pal.ink_muted))
                        .fill(pal.surface_2)
                        .stroke(Stroke::new(1.0, pal.border))
                } else {
                    primary_button("Invitar a partida", pal)
                };

                if ui.add_enabled(!disabled, btn).clicked() {
                    invite_friend(s, index);
                }
            });
        });
    });
}

fn doctor(ui: &mut Ui, s: &mut State, pal: &Palette) {
    header(
        ui,
        "doctor",
        "Tessel Doctor",
        "Revisa permisos, mandos virtuales y archivos antes de lanzar una partida.",
        pal,
    );

    let pending = s
        .doctor_findings
        .iter()
        .filter(|finding| !finding.resolved)
        .count();
    let critical = s
        .doctor_findings
        .iter()
        .filter(|finding| !finding.resolved && finding.severity == DoctorSeverity::Error)
        .count();

    let (summary_color, summary_label, summary_title) = if pending == 0 {
        (pal.ok, "Salud óptima", "Todo listo para jugar".to_owned())
    } else if critical > 0 {
        (
            pal.danger,
            "Crítico",
            format!("{pending} hallazgos pendientes ({critical} crítico)"),
        )
    } else {
        (
            pal.warn,
            "Requiere atención",
            format!("{pending} hallazgos pendientes"),
        )
    };

    panel_bordered(ui, pal, mix(pal.border, summary_color, 0.5), |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(summary_title)
                        .size(17.0)
                        .strong()
                        .color(pal.ink),
                );

                ui.label(
                    RichText::new(if pending == 0 {
                        "No se detectaron bloqueos en red, mandos ni archivos."
                    } else {
                        "Resuelve cada punto para evitar cortes en multijugador local."
                    })
                    .size(12.0)
                    .color(pal.ink_muted),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                badge(ui, summary_label, summary_color);
            });
        });
    });

    ui.add_space(8.0);

    if ui
        .add(secondary_button("Restablecer ajustes predeterminados", pal))
        .clicked()
    {
        reset_defaults(ui.ctx(), s);
    }

    ui.add_space(8.0);

    for index in 0..s.doctor_findings.len() {
        finding_row(ui, s, index, pal);
        ui.add_space(8.0);
    }
}

fn finding_row(ui: &mut Ui, s: &mut State, index: usize, pal: &Palette) {
    let finding = &s.doctor_findings[index];
    let title = finding.title;
    let description = finding.description;
    let resolved = finding.resolved;
    let severity = finding.severity;
    let color = if resolved {
        pal.ok
    } else {
        doctor_severity_color(severity, pal)
    };
    let border = if !resolved && severity == DoctorSeverity::Error {
        mix(pal.border, pal.danger, 0.55)
    } else {
        pal.border
    };

    panel_bordered(ui, pal, border, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).strong().color(pal.ink));
                    badge(
                        ui,
                        if resolved {
                            "Resuelto"
                        } else {
                            severity.label()
                        },
                        color,
                    );
                });

                ui.label(RichText::new(description).size(13.0).color(pal.ink));
            });

            if !resolved {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(primary_button("Resolver", pal)).clicked() {
                        resolve_finding(s, index);
                    }
                });
            }
        });
    });
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HandlerStatus {
    Ready,
    Warn,
    Idle,
}

impl HandlerStatus {
    fn label(self) -> &'static str {
        match self {
            Self::Ready => "Listo",
            Self::Warn => "Revisar",
            Self::Idle => "Inactivo",
        }
    }

    fn color(self, pal: &Palette) -> Color32 {
        match self {
            Self::Ready => pal.ok,
            Self::Warn => pal.warn,
            Self::Idle => pal.ink_muted,
        }
    }
}

pub(crate) fn toggle_mod(s: &mut State, index: usize) -> bool {
    let Some(entry) = s.mods.get_mut(index) else {
        return false;
    };
    entry.enabled = !entry.enabled;
    s.notice = format!(
        "{} {}",
        entry.name,
        if entry.enabled {
            "activado"
        } else {
            "desactivado"
        }
    );
    true
}

pub(crate) fn invite_friend(s: &mut State, index: usize) -> bool {
    let Some(friend) = s.friends.get_mut(index) else {
        return false;
    };
    if friend.status == FriendStatus::Offline || friend.invited {
        return false;
    }
    friend.invited = true;
    s.notice = format!("Invitación enviada a {}", friend.name);
    true
}

pub(crate) fn resolve_finding(s: &mut State, index: usize) -> bool {
    let Some(finding) = s.doctor_findings.get_mut(index) else {
        return false;
    };
    if finding.resolved {
        return false;
    }
    finding.resolved = true;
    s.notice = format!("Resuelto: {}", finding.title);
    true
}

/// Restores default theme/atmosphere preferences, clears transient filters/session
/// flags, resolves Doctor findings, and sets clear user feedback matching `ui-proto/`.
pub(crate) fn reset_defaults(ctx: &egui::Context, s: &mut State) {
    for finding in &mut s.doctor_findings {
        finding.resolved = true;
    }
    atmosphere::set_theme(ctx, Theme::Dark);
    atmosphere::set_ambient(ctx, Ambient::Standard);
    s.collection = None;
    s.query.clear();
    s.installed_only = false;
    super::cards::reset_transient_filters(ctx);
    s.connected = false;
    s.device_linked = false;
    s.seats = 3;
    s.selected = 0;
    s.active_seats = super::model::catalog_bridge::ActiveSeats::default_for_count(s.seats);
    s.notice = "Ajustes predeterminados restablecidos · Tema Oscuro y atmósfera Estándar".into();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_update_local_state() {
        let mut s = State::default();
        let initial = s.mods[0].enabled;
        assert!(toggle_mod(&mut s, 0));
        assert_ne!(s.mods[0].enabled, initial);
        assert!(!s.notice.is_empty());
        assert!(invite_friend(&mut s, 0));
        assert!(!invite_friend(&mut s, 0));
        let offline = s
            .friends
            .iter()
            .position(|f| f.status == FriendStatus::Offline)
            .unwrap();
        assert!(!invite_friend(&mut s, offline));
        let pending = s.doctor_findings.iter().position(|f| !f.resolved).unwrap();
        assert!(resolve_finding(&mut s, pending));
        assert!(!resolve_finding(&mut s, pending));
    }

    #[test]
    fn doctor_reset_restores_theme_ambient_filters_and_findings() {
        let ctx = egui::Context::default();
        atmosphere::set_theme(&ctx, Theme::Light);
        atmosphere::set_ambient(&ctx, Ambient::Cyberpunk);

        let mut s = State::default();
        s.section = Section::Doctor;
        s.collection = Some("Steam");
        s.query = "valheim".into();
        s.installed_only = true;
        s.connected = true;
        s.device_linked = true;
        s.seats = 6;
        s.selected = 2;

        reset_defaults(&ctx, &mut s);

        assert_eq!(atmosphere::current_theme(&ctx), Theme::Dark);
        assert_eq!(atmosphere::current_ambient(&ctx), Ambient::Standard);
        assert_eq!(s.section, Section::Doctor);
        assert_eq!(s.collection, None);
        assert!(s.query.is_empty());
        assert!(!s.installed_only);
        assert!(!s.connected);
        assert!(!s.device_linked);
        assert_eq!(s.seats, 3);
        assert_eq!(s.selected, 0);
        assert!(s.doctor_findings.iter().all(|f| f.resolved));
        assert!(s.notice.contains("Ajustes predeterminados restablecidos"));
    }

    #[test]
    fn all_route_views_render_in_dark_and_light_themes() {
        for theme in Theme::ALL {
            for section in [
                Section::Handlers,
                Section::Mods,
                Section::Friends,
                Section::Doctor,
            ] {
                let ctx = egui::Context::default();
                atmosphere::set_theme(&ctx, theme);
                let mut s = State::default();
                s.section = section;
                s.notice = "Vista verificada".into();
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(920.0, 720.0),
                    )),
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| show(ui, &mut s));
                assert!(!out.shapes.is_empty(), "{theme:?} {section:?}");
                out.textures_delta.clear();
            }
        }
    }
}
