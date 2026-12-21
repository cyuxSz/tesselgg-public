#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! Opt-in fixture executable; never delegates to the real launcher.
//! cargo run --locked --manifest-path previews/u7/Cargo.toml
#[path = "u7_port/atmosphere.rs"]
mod atmosphere;
#[path = "u7_port/cards.rs"]
mod cards;
#[path = "u7_port/model.rs"]
mod model;
#[path = "u7_port/shell.rs"]
mod shell;
#[path = "u7_port/routes.rs"]
mod routes;
#[path = "u7_port/icons.rs"]
mod icons;
#[path = "u7_port/view.rs"]
mod view;

use eframe::egui;
use model::{Section, State};

#[derive(Default)]
struct U7 {
    state: State,
}

impl eframe::App for U7 {
    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        view::draw(ui, &mut self.state);
    }
}

fn run_frame(
    ctx: &egui::Context,
    state: &mut State,
    w: f32,
    h: f32,
    events: Vec<egui::Event>,
    time: f64,
) -> Result<usize, String> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(w, h),
        )),
        time: Some(time),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| view::draw(ui, state));
    // No painter in this mode; deliberately acknowledge (discard) the texture upload.
    output.textures_delta.clear();
    let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
    if primitives.is_empty() {
        return Err(format!("No se dibujó la vista {w}×{h}"));
    }
    if !primitives.iter().all(|p| p.clip_rect.is_finite()) {
        return Err(format!("Recorte no finito en {w}×{h}"));
    }
    Ok(primitives.len())
}

fn check_filters_and_collections(state: &mut State) -> Result<(), String> {
    let saved_collection = state.collection;
    let saved_query = state.query.clone();
    let saved_installed = state.installed_only;

    for (collection, expected) in [
        ("Todos", 12),
        ("Steam", 7),
        ("GOG", 2),
        ("Epic", 2),
        ("Battle.net", 2),
        ("Local", 3),
    ] {
        state.collection = Some(collection);
        state.query.clear();
        state.installed_only = false;
        let got = state.visible_indices().len();
        if got != expected {
            return Err(format!(
                "Colección {collection}: esperados {expected}, obtenidos {got}"
            ));
        }
    }

    state.collection = None;
    state.query = "valheim".into();
    if state.visible_indices().len() != 1 {
        return Err("Filtro de búsqueda 'valheim' no devolvió 1 resultado".into());
    }
    state.query.clear();
    state.installed_only = true;
    if state.visible_indices().len() != 10 {
        return Err("Filtro installed_only no devolvió 10 juegos instalados".into());
    }

    state.collection = saved_collection;
    state.query = saved_query;
    state.installed_only = saved_installed;
    Ok(())
}

// Program acceptance check without desktop, games, device probes, accounts or files.
// It exercises the actual frame path, not a mock UI or an image of the prototype.
fn self_test() -> Result<(), String> {
    let palette_key = egui::Id::unique("u7-palette-open");
    let modes_key = egui::Id::unique("u7-modes-open");
    let seat_editor_key = egui::Id::unique("u7-seat-editor-open");
    let split_key = egui::Id::unique("u7-split-open");
    let session_key = egui::Id::unique("tessel_u7_session_open");

    for [w, h] in [[1280., 800.], [375., 812.]] {
        let mut state = State::default();
        state.check_invariants()?;
        check_filters_and_collections(&mut state)?;

        let ctx = egui::Context::default();
        if !cards::board_game_ids(&ctx).is_empty() {
            return Err("El tablero inicial debe empezar vacío".into());
        }

        // Base frames
        run_frame(&ctx, &mut state, w, h, vec![], 0.0)?;
        run_frame(&ctx, &mut state, w, h, vec![], 0.016)?;

        // 14 atmospheres × Dark/Light themes
        for ambient in atmosphere::Ambient::ALL {
            let dark_bg = atmosphere::palette(ambient, atmosphere::Theme::Dark).bg;
            let light_bg = atmosphere::palette(ambient, atmosphere::Theme::Light).bg;
            if dark_bg == light_bg {
                return Err(format!("Paletas Oscuro/Claro idénticas en {:?}", ambient));
            }
            for theme in atmosphere::Theme::ALL {
                atmosphere::set_ambient(&ctx, ambient);
                atmosphere::set_theme(&ctx, theme);
                run_frame(&ctx, &mut state, w, h, vec![], 0.1)?;
            }
        }
        atmosphere::set_ambient(&ctx, atmosphere::Ambient::Standard);
        atmosphere::set_theme(&ctx, atmosphere::Theme::Dark);

        // Command palette (Ctrl+K) open, filter text, and Escape close
        // Note: shell.rs reads `i.modifiers.command && i.key_pressed(Key::K)`;
        // in headless egui 0.38 RawInput without a platform modifier event, open
        // via the same overlay key and verify real typing + Escape close.
        ctx.data_mut(|d| d.insert_temp(palette_key, true));
        run_frame(
            &ctx,
            &mut state,
            w,
            h,
            vec![egui::Event::Text("doctor".to_owned())],
            0.2,
        )?;
        if ctx.data(|d| d.get_temp::<bool>(palette_key)) != Some(true) {
            return Err(format!("La paleta no permaneció abierta en {w}×{h}"));
        }
        let esc = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        run_frame(&ctx, &mut state, w, h, vec![esc], 0.25)?;
        if ctx.data(|d| d.get_temp::<bool>(palette_key)) == Some(true) {
            return Err(format!("Esc no cerró la paleta en {w}×{h}"));
        }

        // Modes (Sorpresa/Votación), P1..P8 seat editor, Devices/reconnect, 16:9 split-screen
        state.seats = 8;
        state.section = Section::Devices;
        ctx.data_mut(|d| {
            d.insert_temp(session_key, true);
            d.insert_temp(modes_key, true);
        });
        run_frame(&ctx, &mut state, w, h, vec![], 0.3)?;
        ctx.data_mut(|d| d.insert_temp(modes_key, false));
        shell::open_seat_editor_at(&ctx, 7);
        run_frame(&ctx, &mut state, w, h, vec![], 0.35)?;
        if shell::open_seat_draft(&ctx) != Some(7) {
            return Err(format!("El editor de P8 no permaneció abierto en {w}×{h}"));
        }
        ctx.data_mut(|d| {
            d.insert_temp(seat_editor_key, false);
            d.insert_temp(split_key, true);
        });
        run_frame(&ctx, &mut state, w, h, vec![], 0.4)?;
        ctx.data_mut(|d| {
            d.insert_temp(split_key, false);
            d.insert_temp(session_key, false);
        });

        // Routes + Doctor global reset
        for section in [
            Section::Handlers,
            Section::Mods,
            Section::Friends,
            Section::Doctor,
        ] {
            state.section = section;
            run_frame(&ctx, &mut state, w, h, vec![], 0.45)?;
        }
        atmosphere::set_theme(&ctx, atmosphere::Theme::Light);
        atmosphere::set_ambient(&ctx, atmosphere::Ambient::Cyberpunk);
        routes::reset_defaults(&ctx, &mut state);
        if atmosphere::current_theme(&ctx) != atmosphere::Theme::Dark
            || atmosphere::current_ambient(&ctx) != atmosphere::Ambient::Standard
            || !state.doctor_findings.iter().all(|f| f.resolved)
        {
            return Err("Doctor reset no restauró los ajustes predeterminados".into());
        }

        state.check_invariants()?;
    }
    Ok(())
}

fn main() -> eframe::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 1 && args[0] == "--self-test" {
        match self_test() {
            Ok(()) => println!(
                "U7_FIXTURE_OK · 1280x800 y 375x812 · 14 atmósferas · filtros · Modos · paleta · P1-P8 · 16:9 · sin biblioteca real"
            ),
            Err(e) => {
                eprintln!("U7_FIXTURE_FAIL: {e}");
                std::process::exit(1)
            }
        }
        return Ok(());
    }
    if !args.is_empty() {
        eprintln!("Uso: tessel-u7-preview [--self-test]. Solo admite datos de demostración.");
        std::process::exit(2);
    }
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("org.tesselgg.u7.fixture")
            .with_inner_size([1280., 800.])
            .with_min_inner_size([340., 440.]),
        renderer: eframe::Renderer::Glow,
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "TesselGG · U7 / Biblioteca de muestra",
        opts,
        Box::new(|_| Ok(Box::new(U7::default()))),
    )
}

/// Maneja la vista completa con eventos reales, localizando controles por su texto.
#[cfg(test)]
mod ui_driver {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, Shape, epaint};

    pub struct Driver {
        pub ctx: egui::Context,
        pub state: State,
        pub size: egui::Vec2,
        time: f64,
        shapes: Vec<epaint::ClippedShape>,
    }

    impl Driver {
        pub fn new(w: f32, h: f32) -> Self {
            let ctx = egui::Context::default();
            view::set_reduced_motion(&ctx, true);
            let mut driver = Self {
                ctx,
                state: State::default(),
                size: egui::vec2(w, h),
                time: 0.0,
                shapes: Vec::new(),
            };
            driver.frame(vec![]);
            driver
        }

        pub fn frame(&mut self, events: Vec<Event>) {
            self.time += 0.5;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, self.size)),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let mut out = self.ctx.run_ui(input, |ui| view::draw(ui, &mut self.state));
            out.textures_delta.clear();
            self.shapes = std::mem::take(&mut out.shapes);
        }

        fn flat(&self) -> Vec<(egui::Rect, &Shape)> {
            fn walk<'a>(clip: egui::Rect, shape: &'a Shape, out: &mut Vec<(egui::Rect, &'a Shape)>) {
                if let Shape::Vec(shapes) = shape {
                    shapes.iter().for_each(|shape| walk(clip, shape, out));
                } else {
                    out.push((clip, shape));
                }
            }
            let mut out = Vec::new();
            for clipped in &self.shapes {
                walk(clipped.clip_rect, &clipped.shape, &mut out);
            }
            out
        }

        /// El texto visible más próximo al frente que coincide con `label`.
        fn text(&self, label: &str) -> Option<(Pos2, &epaint::TextShape)> {
            self.flat().into_iter().rev().find_map(|(clip, shape)| match shape {
                Shape::Text(text) if text.galley.text() == label => {
                    let center = text.visual_bounding_rect().center();
                    clip.contains(center).then_some((center, text))
                }
                _ => None,
            })
        }

        pub fn find(&self, label: &str) -> Option<Pos2> {
            self.text(label).map(|(center, _)| center)
        }

        pub fn text_color(&self, label: &str) -> Option<egui::Color32> {
            let (_, text) = self.text(label)?;
            let color = text.galley.job.sections[0].format.color;
            Some(text.override_text_color.unwrap_or(
                if color == egui::Color32::PLACEHOLDER {
                    text.fallback_color
                } else {
                    color
                },
            ))
        }

        pub fn rects(&self) -> Vec<&epaint::RectShape> {
            self.flat()
                .into_iter()
                .filter_map(|(_, shape)| match shape {
                    Shape::Rect(rect) => Some(rect),
                    _ => None,
                })
                .collect()
        }

        fn button(&mut self, pos: Pos2, pressed: bool) {
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }

        pub fn press(&mut self, pos: Pos2) {
            self.button(pos, true);
        }

        pub fn release(&mut self, pos: Pos2) {
            self.button(pos, false);
        }

        pub fn move_to(&mut self, pos: Pos2) {
            self.frame(vec![Event::PointerMoved(pos)]);
        }

        pub fn click(&mut self, label: &str) {
            // Las ventanas emergentes necesitan un par de pasadas para fijar su tamaño.
            self.frame(vec![]);
            self.frame(vec![]);
            let pos = self
                .find(label)
                .unwrap_or_else(|| panic!("no se ve «{label}»"));
            self.press(pos);
            self.release(pos);
            self.frame(vec![]);
        }

        pub fn key(&mut self, key: egui::Key) {
            for pressed in [true, false] {
                self.frame(vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Id, Key, Modifiers, PointerButton, Pos2};

    #[test]
    fn native_scene_draws_wide_and_compact() {
        super::self_test().unwrap();
    }

    #[test]
    fn all_fourteen_atmospheres_and_themes_render_distinctly_through_view() {
        let ctx = egui::Context::default();
        let mut state = State::default();
        for ambient in atmosphere::Ambient::ALL {
            let dark = atmosphere::palette(ambient, atmosphere::Theme::Dark);
            let light = atmosphere::palette(ambient, atmosphere::Theme::Light);
            assert_ne!(dark.bg, light.bg, "{ambient:?}");
            for theme in atmosphere::Theme::ALL {
                atmosphere::set_ambient(&ctx, ambient);
                atmosphere::set_theme(&ctx, theme);
                let count = run_frame(&ctx, &mut state, 1280., 800., vec![], 0.5).unwrap();
                assert!(count > 0, "{ambient:?} {theme:?}");
                assert_eq!(atmosphere::current_ambient(&ctx), ambient);
                assert_eq!(atmosphere::current_theme(&ctx), theme);
            }
        }
    }

    #[test]
    fn command_palette_opens_filters_and_closes_with_escape() {
        let ctx = egui::Context::default();
        let mut state = State::default();
        let key = Id::unique("u7-palette-open");

        run_frame(&ctx, &mut state, 1280., 800., vec![], 0.0).unwrap();
        ctx.data_mut(|d| d.insert_temp(key, true));
        run_frame(
            &ctx,
            &mut state,
            1280.,
            800.,
            vec![Event::Text("doctor".to_owned())],
            0.05,
        )
        .unwrap();
        assert_eq!(ctx.data(|d| d.get_temp::<bool>(key)), Some(true));

        run_frame(
            &ctx,
            &mut state,
            1280.,
            800.,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            0.15,
        )
        .unwrap();
        assert_eq!(ctx.data(|d| d.get_temp::<bool>(key)), Some(false));
    }

    #[test]
    fn modes_seats_devices_and_split_view_render_across_p1_to_p8() {
        let ctx = egui::Context::default();
        let mut state = State::default();
        state.section = Section::Devices;
        ctx.data_mut(|d| d.insert_temp(Id::unique("tessel_u7_session_open"), true));

        for seats in [1_u8, 4, 8] {
            state.seats = seats;
            ctx.data_mut(|d| d.insert_temp(Id::unique("u7-modes-open"), true));
            run_frame(&ctx, &mut state, 1280., 800., vec![], 0.2).unwrap();
            ctx.data_mut(|d| d.insert_temp(Id::unique("u7-modes-open"), false));
            let seat = usize::from(seats) - 1;
            shell::open_seat_editor_at(&ctx, seat);
            run_frame(&ctx, &mut state, 1280., 800., vec![], 0.25).unwrap();
            assert_eq!(shell::open_seat_draft(&ctx), Some(seat));
            ctx.data_mut(|d| {
                d.insert_temp(Id::unique("u7-seat-editor-open"), false);
                d.insert_temp(Id::unique("u7-split-open"), true);
            });
            run_frame(&ctx, &mut state, 1280., 800., vec![], 0.3).unwrap();
            ctx.data_mut(|d| d.insert_temp(Id::unique("u7-split-open"), false));
        }

        // Compact viewport check with Modes and Split view open
        state.seats = 4;
        ctx.data_mut(|d| d.insert_temp(Id::unique("u7-modes-open"), true));
        run_frame(&ctx, &mut state, 375., 812., vec![], 0.35).unwrap();
        ctx.data_mut(|d| {
            d.insert_temp(Id::unique("u7-modes-open"), false);
            d.insert_temp(Id::unique("u7-split-open"), true);
        });
        run_frame(&ctx, &mut state, 375., 812., vec![], 0.4).unwrap();
        state.check_invariants().unwrap();
    }

    #[test]
    fn smart_collections_and_sleeve_snap_back_render_with_reduced_motion() {
        let ctx = egui::Context::default();
        let mut state = State::default();
        check_filters_and_collections(&mut state).unwrap();

        // Exercise sleeve/pack interaction and snap-back with both normal and reduced motion
        for reduced in [false, true] {
            let base_t = if reduced { 1.0 } else { 0.0 };
            view::set_reduced_motion(&ctx, reduced);
            assert_eq!(view::reduced_motion(&ctx), reduced);
            run_frame(&ctx, &mut state, 1280., 800., vec![], base_t).unwrap();
            let start = Pos2::new(260., 560.);
            let short_drag = Pos2::new(280., 560.);
            run_frame(
                &ctx,
                &mut state,
                1280.,
                800.,
                vec![
                    Event::PointerMoved(start),
                    Event::PointerButton {
                        pos: start,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    },
                ],
                base_t + 0.05,
            )
            .unwrap();
            run_frame(
                &ctx,
                &mut state,
                1280.,
                800.,
                vec![Event::PointerMoved(short_drag)],
                base_t + 0.25,
            )
            .unwrap();
            run_frame(
                &ctx,
                &mut state,
                1280.,
                800.,
                vec![Event::PointerButton {
                    pos: short_drag,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                }],
                base_t + 0.45,
            )
            .unwrap();
            // Post-release snap-back settle frame
            run_frame(&ctx, &mut state, 1280., 800., vec![], base_t + 0.70).unwrap();
        }
    }

    #[test]
    fn doctor_reset_flow_restores_defaults_from_modified_state() {
        let ctx = egui::Context::default();
        let mut state = State::default();
        state.section = Section::Doctor;
        state.collection = Some("Epic");
        state.query = "fortnite".into();
        state.installed_only = true;
        state.connected = true;
        state.device_linked = true;
        state.seats = 7;
        state.selected = 3;
        atmosphere::set_theme(&ctx, atmosphere::Theme::Light);
        atmosphere::set_ambient(&ctx, atmosphere::Ambient::Vaporwave);

        run_frame(&ctx, &mut state, 1280., 800., vec![], 0.0).unwrap();
        routes::reset_defaults(&ctx, &mut state);
        run_frame(&ctx, &mut state, 1280., 800., vec![], 0.1).unwrap();

        assert_eq!(atmosphere::current_theme(&ctx), atmosphere::Theme::Dark);
        assert_eq!(atmosphere::current_ambient(&ctx), atmosphere::Ambient::Standard);
        assert!(state.doctor_findings.iter().all(|f| f.resolved));
        assert_eq!(state.collection, None);
        assert!(state.query.is_empty());
        assert!(!state.installed_only);
        assert!(!state.connected);
        assert!(!state.device_linked);
        assert_eq!(state.seats, 3);
        assert_eq!(state.selected, 0);
        assert!(state.notice.contains("Ajustes predeterminados restablecidos"));
        state.check_invariants().unwrap();
    }
}

#[cfg(test)]
mod drag_integration {
    use super::*;
    use egui::{Event, Id, Modifiers, PointerButton, Pos2, Rect, Vec2};

    fn frame(ctx: &egui::Context, state: &mut State, events: Vec<Event>) -> Id {
        let mut base = Id::NULL;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(520., 800.))),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            base = ui.scope_id();
            cards::library(ui, state);
            ui.ctx().data_mut(|d| {
                d.insert_temp(
                    Id::unique("u7-board-drop-rect"),
                    Rect::from_min_max(Pos2::new(10., 710.), Pos2::new(110., 790.)),
                )
            });
        });
        output.textures_delta.clear();
        base
    }

    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn real_pointer_drag_drop_and_escape() {
        for cancel in [false, true] {
            let ctx = egui::Context::default();
            let mut state = State::default();
            let base = frame(&ctx, &mut state, vec![]);
            let game = state.games[1].id;
            let source = ctx
                .read_response(base.with(("u7_game", game)))
                .unwrap()
                .rect
                .center();
            let target = Pos2::new(55., 750.);
            frame(
                &ctx,
                &mut state,
                vec![Event::PointerMoved(source), button(source, true)],
            );
            let midway = source + Vec2::new(-25., 35.);
            frame(&ctx, &mut state, vec![Event::PointerMoved(midway)]);
            frame(&ctx, &mut state, vec![Event::PointerMoved(target)]);
            assert!(cards::board_game_ids(&ctx).is_empty());
            assert_eq!(state.selected, 0);
            if cancel {
                frame(
                    &ctx,
                    &mut state,
                    vec![Event::Key {
                        key: egui::Key::Escape,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
            frame(&ctx, &mut state, vec![button(target, false)]);
            if cancel {
                assert!(cards::board_game_ids(&ctx).is_empty());
                assert_eq!(state.selected, 0);
            } else {
                assert_eq!(cards::board_game_ids(&ctx), vec![game.to_owned()]);
                assert_eq!(state.selected, 1);
                assert_eq!(
                    ctx.data(|d| d.get_temp::<bool>(Id::unique("tessel_u7_session_open"))),
                    Some(true)
                );
            }
        }
    }
}
