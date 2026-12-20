//! Presentation of the core assessment. This layer does not guess or probe compatibility.
use egui::{Label, RichText, Ui};
use tessel_core::playability::{Layout, Need, Readiness, Unknown};

#[derive(Debug)]
struct Details {
    status: &'static str,
    reason: String,
    seat: Option<usize>,
    alternative: Option<String>,
}

impl Details {
    fn from_readiness(readiness: &Readiness) -> Self {
        let mut seat = None;
        let mut alternative = None;
        let (status, reason) = match readiness {
            Readiness::Ready => ("Listo", "Combinación local verificada.".into()),
            Readiness::Unverified(unknown) => {
                let reason = match unknown {
                    Unknown::Installation => "No se ha confirmado si esta edición está instalada.",
                    Unknown::ConnectedInputs => "No se han verificado los dispositivos conectados.",
                    Unknown::Compatibility => {
                        "Falta confirmar esta combinación para el modo local."
                    }
                };
                ("Sin verificar", reason.into())
            }
            Readiness::Missing(need) => {
                let reason = match need {
                    Need::InstallEdition => "Instala esta edición.".into(),
                    Need::SelectPlayers => "Elige cuántas personas van a jugar.".into(),
                    Need::TooManyPlayers { max: 1 } => "Este modo es para una persona.".into(),
                    Need::TooManyPlayers { max } => {
                        format!("Este modo admite hasta {max} jugadores.")
                    }
                    Need::ChangeLayout {
                        alternative: layout,
                    } => {
                        alternative = layout.map(alternative_text);
                        "Esta combinación no es compatible con este modo.".into()
                    }
                    Need::SelectPlayer { seat: n } => {
                        seat_reason(&mut seat, *n, "Elige un perfil o juega como invitado.")
                    }
                    Need::SelectInput { seat: n } => {
                        seat_reason(&mut seat, *n, "Asigna un teclado o mando.")
                    }
                    Need::AssignDistinctProfile { seat: n } => {
                        seat_reason(&mut seat, *n, "Elige otro perfil o juega como invitado.")
                    }
                    Need::AssignDistinctInput { seat: n } => seat_reason(
                        &mut seat,
                        *n,
                        "Asigna un dispositivo que no tenga otro asiento.",
                    ),
                    Need::ReconnectInput { seat: n } => {
                        seat_reason(&mut seat, *n, "Vuelve a conectar el dispositivo asignado.")
                    }
                };
                ("Falta algo", reason)
            }
        };
        Self {
            status,
            reason,
            seat,
            alternative,
        }
    }
}

fn seat_reason(seat: &mut Option<usize>, n: usize, reason: &str) -> String {
    *seat = Some(n);
    format!("P{n}: {reason}")
}

fn alternative_text(layout: Layout) -> String {
    let pads = match layout.gamepads {
        0 => None,
        1 => Some("1 mando".to_owned()),
        n => Some(format!("{n} mandos")),
    };
    let keyboard = layout.keyboard_seat.map(|n| format!("teclado en P{n}"));
    let text = [keyboard, pads]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" y ");
    format!("Alternativa compatible: {text}.")
}

/// Draws informational labels only. The game remains selectable regardless of its local assessment.
pub fn draw_game_readiness(ui: &mut Ui, readiness: Option<&Readiness>) {
    let details = Details::from_readiness(
        readiness.unwrap_or(&Readiness::Unverified(Unknown::Compatibility)),
    );
    ui.strong(details.status);
    ui.add(Label::new(details.reason).wrap());
    if let Some(text) = details.alternative {
        ui.add(Label::new(text).wrap());
    }
}

/// Only annotates the seat targeted by the core. A game-level result is not a report per seat.
pub fn draw_seat_readiness(ui: &mut Ui, readiness: &Readiness) {
    let details = Details::from_readiness(readiness);
    if details.seat.is_some() {
        ui.add(Label::new(RichText::new(details.reason).strong()).wrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessel_core::playability::{EditionEvidence, Input, Player, Seat, assess};

    fn render_labels(draw: impl FnMut(&mut Ui)) -> Vec<String> {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(216.0, 400.0),
                )),
                ..Default::default()
            },
            draw,
        );
        output.textures_delta.clear(); // Headless: there is no GPU texture to update.
        assert!(!output.shapes.is_empty());
        output
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .into_iter()
            .filter_map(|(_, node)| node.value().map(str::to_owned))
            .collect()
    }

    #[test]
    fn no_observations_render_unknown_as_accessible_text() {
        let labels = render_labels(|ui| draw_game_readiness(ui, None));
        assert!(labels.iter().any(|x| x == "Sin verificar"));
        assert!(
            labels
                .iter()
                .any(|x| x.contains("combinación para el modo local"))
        );
        assert!(!labels.iter().any(|x| x == "Listo"));
    }

    #[test]
    fn core_assessment_renders_only_the_disconnected_seat_and_allows_solo() {
        let keyboard = Input::Keyboard;
        let pad = Input::Gamepad(42);
        let seats = [
            Seat {
                player: Player::Guest,
                binding: Some(keyboard),
            },
            Seat {
                player: Player::Guest,
                binding: Some(pad),
            },
        ];
        let solo = Layout {
            keyboard_seat: Some(1),
            gamepads: 0,
        };
        let edition = EditionEvidence {
            installed: Some(true),
            supported: &[solo],
            ..Default::default()
        };
        let connected = &[keyboard];
        let party = assess(&edition, &seats, Some(connected));
        let labels = render_labels(|ui| {
            draw_game_readiness(ui, Some(&party));
            draw_seat_readiness(ui, &party);
        });
        assert!(labels.iter().any(|x| x == "Falta algo"));
        assert!(
            labels
                .iter()
                .any(|x| x.starts_with("P2: Vuelve a conectar"))
        );
        assert!(!labels.iter().any(|x| x.starts_with("P1:")));
        let solo = assess(&edition, &seats[..1], Some(connected));
        let labels = render_labels(|ui| draw_game_readiness(ui, Some(&solo)));
        assert!(labels.iter().any(|x| x == "Listo"));
    }

    #[test]
    fn a_compatible_alternative_is_not_reported_as_ready() {
        let status = Readiness::Missing(Need::ChangeLayout {
            alternative: Some(Layout {
                keyboard_seat: Some(1),
                gamepads: 2,
            }),
        });
        let labels = render_labels(|ui| draw_game_readiness(ui, Some(&status)));
        assert!(
            labels
                .iter()
                .any(|x| x == "Alternativa compatible: teclado en P1 y 2 mandos.")
        );
        assert!(!labels.iter().any(|x| x == "Listo"));
    }

    #[test]
    fn unknown_card_stays_selectable_with_the_keyboard() {
        use crate::cover_cache::CoverTextureCache;
        use crate::deck_filters::DeckGameItem;
        use crate::tactile_deck::{DeckCardMotionMap, draw_tactile_deck_card};
        use crate::theme::ThemePreset;
        use egui::{Event, Key, Modifiers};
        use tessel_core::scanners::GameSource;

        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let mut cache = CoverTextureCache::new(Default::default(), 8, rt.handle(), ctx.clone());
        let mut motion = DeckCardMotionMap::default();
        let item = DeckGameItem {
            id: "synthetic-game".into(),
            title: "Juego de prueba".into(),
            subtitle: String::new(),
            source: GameSource::LocalCustom,
            exe_path: None,
            steam_app_id: None,
            cover_path: None, // No image or file I/O.
            max_players: 1,
            total_playtime_secs: 0,
        };
        let mut frame = |key: Option<Key>| {
            let input = egui::RawInput {
                events: key
                    .into_iter()
                    .map(|key| Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    })
                    .collect(),
                ..Default::default()
            };
            let mut clicked = false;
            let mut output = ctx.run_ui(input, |ui| {
                clicked |= draw_tactile_deck_card(
                    ui,
                    ThemePreset::default().palette(),
                    &item,
                    false,
                    false,
                    &mut cache,
                    &mut motion,
                );
            });
            output.textures_delta.clear();
            (clicked, output)
        };
        let (clicked, output) = frame(None::<Key>);
        assert!(!clicked);
        let nodes = output.platform_output.accesskit_update.unwrap().nodes;
        assert!(
            nodes
                .iter()
                .any(|(_, n)| n.role() == egui::Role::Button
                    && n.label() == Some(item.title.as_str()))
        );
        assert!(
            nodes
                .iter()
                .any(|(_, n)| n.value() == Some("Sin verificar"))
        );
        assert!(!frame(Some(Key::Tab)).0);
        assert!(frame(Some(Key::Enter)).0);
    }
}
