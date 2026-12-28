//! Contenido del tablero. Las piezas son las mismas en los cuatro estilos; aquí solo se acomodan.

use gpui_kit::{prelude::FluentBuilder, *};

use crate::{
    idioma::{Idioma, dividida, general, mandos, tablero as i18n},
    state::{
        DeviceKind, DockState, DockStyle, GameCardModel, LaunchState, LaunchStatus, SessionStore,
    },
    perfiles::{ASIENTOS, Carga},
    teso::Teso,
    views::{
        artwork::{cover_for_model, line_icon},
        color_alpha, optica::{self, cifras},
        modes_modal::PLAYER_COLORS,
        sofa::{self, SofaTarget},
        split_editor,
        teso::asiento,
        theme::{ThemePalette, shape},
        u7_data::art_for,
    },
};

use super::{
    LaunchMode, PlayAction, SessionDockView, dock_actions_need_compact,
    layout::{self, Arrangement, GAP, OPTIONS_WIDTH, Panel, SEAT_GAP},
    play_action,
    widgets::*,
};

/// Datos que comparten todas las piezas durante un dibujado.
struct Scene {
    idioma: Idioma,
    game: Option<GameCardModel>,
    session: SessionStore,
    multi: bool,
    players: usize,
    /// Se abre una copia por jugador.
    split: bool,
    /// Los asientos sin mando de los que ya se avisó.
    warned: Vec<usize>,
    memory_warning: Option<String>,
    demo: bool,
    static_mode: bool,
    tesos: [Teso; ASIENTOS],
    /// Nombre del perfil de cada asiento.
    nombres: [Option<String>; ASIENTOS],
    p: ThemePalette,
}

impl Scene {
    fn max_players(&self) -> Option<u8> {
        self.game.as_ref().and_then(GameCardModel::max_players)
    }

    /// «P1», o «P1 · Ana» con un perfil.
    fn seat_name(&self, seat: usize) -> String {
        match &self.nombres[seat] {
            Some(nombre) => format!("P{} · {nombre}", seat + 1),
            None => format!("P{}", seat + 1),
        }
    }

    fn solo_only(&self) -> bool {
        self.max_players() == Some(1)
    }

    fn players_label(&self) -> String {
        if self.players == 1 {
            i18n::SOLO_TU.get(self.idioma).to_owned()
        } else {
            i18n::conteo_jugadores(self.idioma, self.players as u8)
        }
    }

    /// Último lanzamiento de este juego y si falló.
    fn launch(&self) -> Option<(&LaunchStatus, bool)> {
        let game = self.game.as_ref()?;
        let status = self.session.last_launch.as_ref()?;
        // Ya se conectó lo que faltaba, faltan otros o se abriría una sola copia.
        if status.state == LaunchState::Warned
            && !(self.split
                && self.players > 1
                && self.session.seats_without_device(self.players as u8) == self.warned)
        {
            return None;
        }
        (status.game_id == game.canonical_id)
            .then_some((status, status.state == LaunchState::Failed))
    }

    /// Por qué no se pudo cambiar la carátula de este juego.
    fn cover_error(&self) -> Option<&str> {
        let (failed, error) = self.session.cover_error.as_ref()?;
        (*failed == self.game.as_ref()?.canonical_id).then_some(error.as_str())
    }
}

fn launch_text(idioma: Idioma, message: &str, failed: bool) -> String {
    if failed {
        i18n::error_con_mensaje(idioma, message)
    } else {
        message.to_owned()
    }
}

/// Los datos se separan entre uno y otro, no dentro: «hace 2 / sem.» deja una palabra sola.
fn sin_viudas(datos: &str) -> String {
    datos.replace(' ', "\u{a0}").replace("\u{a0}·\u{a0}", "\u{a0}· ")
}

fn cover_status(scene: &Scene) -> Option<Div> {
    let error = scene.cover_error()?;
    Some(status_row(scene.p, true).child(launch_text(scene.idioma, error, true)))
}

/// Resultado de una acción; si falló, dentro de un recuadro de error.
fn status_row(p: ThemePalette, failed: bool) -> Div {
    row()
        .gap(px(10.))
        .text_size(px(12.))
        .text_color(rgb(if failed { p.danger } else { p.ink_muted }))
        .when(failed, |el| {
            el.px(px(10.))
                .py(px(8.))
                .rounded(px(p.radio(6.)))
                .border_1()
                .border_color(color_alpha(p.danger, 118))
                .bg(color_alpha(p.danger, 32))
        })
}

fn device_icon(kind: DeviceKind) -> &'static str {
    if kind == DeviceKind::KeyboardMouse { KB } else { PAD }
}

/// Vista dividida y utilidades: solo en grupo o en la muestra.
fn shows_extras(scene: &Scene) -> bool {
    scene.multi || scene.demo
}

fn action(
    p: ThemePalette,
    id: &'static str,
    icon: &'static str,
    label: &'static str,
    active: bool,
) -> Stateful<Div> {
    control(p, id, label)
        .px(px(8.))
        .bg(rgb(p.surface))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .when(active, |e| {
            e.border_color(rgb(p.accent))
                .bg(color_alpha(p.accent, 42))
                .text_color(rgb(p.accent_text))
        })
        .child(line_icon(icon, if active { p.accent_text } else { p.ink }, 14))
        .child(label)
}

fn note(p: ThemePalette, text: String) -> Div {
    div()
        .px(px(10.))
        .py(px(7.))
        .rounded(px(p.radio(6.)))
        .bg(rgb(p.surface_2))
        .border_1()
        .border_color(rgb(p.border))
        .text_size(px(12.))
        .text_color(rgb(p.ink_muted))
        .child(text)
}

impl SessionDockView {
    fn scene(&self, multi: bool, p: ThemePalette, cx: &mut Context<Self>) -> Scene {
        let perfiles = self.stores.perfiles.read(cx);
        let nombres = std::array::from_fn(|i| perfiles.en_asiento(i).map(|p| p.nickname.clone()));
        let idioma = self.stores.idioma(cx);
        Scene {
            idioma,
            game: self.stores.selected_game(cx).cloned(),
            session: self.stores.session.read(cx).clone(),
            multi,
            players: self.stores.players(cx).into(),
            split: multi && self.is_split(),
            warned: self.warned.clone(),
            memory_warning: self.shown_memory(cx),
            demo: self.stores.catalog.read(cx).show_examples(),
            static_mode: self.stores.theme_atmosphere.read(cx).reduce_motion || cx.reduce_motion(),
            tesos: self.stores.tesos(cx),
            nombres,
            p,
        }
    }

    pub(super) fn shown_memory(&self, cx: &App) -> Option<String> {
        super::memory_warning(self.memory, self.copies_to_open(cx)?, self.stores.idioma(cx))
    }

    /// Lo que se dice del último lanzamiento del juego elegido.
    #[cfg(test)]
    pub(super) fn shown_launch(&self, cx: &mut Context<Self>) -> Option<LaunchState> {
        let p = ThemePalette::for_preset(&Default::default(), true);
        self.scene(true, p, cx).launch().map(|(status, _)| status.state)
    }

    // ---- Piezas comunes ----

    /// Asa: se arrastra para cambiar de tamaño, y con clic o Intro alterna.
    fn grip(
        &self,
        style: DockStyle,
        full: bool,
        p: ThemePalette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let idioma = self.stores.idioma(cx);
        row()
            .id("dock-grip")
            .track_focus(&self.grip_focus)
            .justify_center()
            .flex_shrink_0()
            .w_full()
            .h(px(layout::GRIP_HEIGHT))
            .map(|el| {
                if style == DockStyle::Lateral {
                    el.cursor_ew_resize()
                } else {
                    el.cursor_ns_resize()
                }
            })
            .group("dock-grip")
            .tooltip(dock_tooltip(
                if full {
                    i18n::ARRASTRA_REDUCIR.get(idioma)
                } else {
                    i18n::ARRASTRA_EXPANDIR.get(idioma)
                },
                p,
            ))
            .child(
                row()
                    .id("dock-grip-bar")
                    .justify_center()
                    .w(px(64.))
                    .h(px(13.))
                    .rounded_full()
                    .when(self.grip_shows_focus, |el| {
                        el.border_2().border_color(rgb(p.warn))
                    })
                    .child(
                        div()
                            .w(px(48.))
                            .h(px(5.))
                            .rounded_full()
                            .bg(color_alpha(p.ink_muted, 150))
                            .group_hover("dock-grip", move |s| s.bg(rgb(p.ink))),
                    ),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, _| this.grip_from = Some(ev.position)),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseUpEvent, _, cx| this.release_grip(ev.position, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseUpEvent, _, cx| this.release_grip(ev.position, cx)),
            )
            .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                if matches!(ev, ClickEvent::Keyboard(_)) {
                    this.set_state(layout::grip_target(this.last_view.0, style, 0., 0.), cx);
                }
            }))
    }

    fn cover(&self, scene: &Scene, w: f32) -> Div {
        let h = (w * 1.25).round();
        let p = scene.p;
        let Some(game) = &scene.game else {
            return column()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .w(px(w))
                .h(px(h))
                .p(px(4.))
                .rounded(px(p.radio(10.)))
                .border_2()
                .border_dashed()
                .border_color(rgb(p.warn))
                .bg(color_alpha(p.warn, 24))
                .text_center()
                .text_size(px(11.5))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(p.warn))
                .when(w >= 70., |el| el.child(i18n::ELIGE_UN_JUEGO.get(scene.idioma)));
        };
        let hover_group = SharedString::from(format!("dock-cover-hover-{}", game.canonical_id));
        div()
            .group(hover_group.clone())
            .flex_shrink_0()
            .w(px(w))
            .h(px(h))
            .rounded(px(p.radio(10.)))
            .overflow_hidden()
            .shadow_md()
            .child(cover_for_model(
                game,
                art_for(&game.canonical_id),
                w,
                h,
                p.radio(10.),
                scene.static_mode,
                !game.installed && w >= 110.,
                Some(hover_group),
            ))
    }

    fn play_button(
        &self,
        scene: &Scene,
        icon_only: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = scene.p;
        let idioma = scene.idioma;
        let action = scene
            .game
            .as_ref()
            .map(|game| self.action_for(game, scene.multi, scene.session.is_host));
        let install = action == Some(PlayAction::Install);
        let label = if install {
            i18n::INSTALAR.get(idioma)
        } else {
            i18n::JUGAR.get(idioma)
        };
        let blocked = match action {
            None => Some(i18n::ELIGE_JUEGO_PRIMERO.get(idioma)),
            Some(PlayAction::Unavailable) => Some(self.why_not(scene.session.is_host, idioma)),
            Some(_) => None,
        };
        let game = scene.game.clone();
        base_control(p, "dock-play", label)
            .sofa_focus(&self.play_focus)
            .flex_shrink_0()
            .h(px(sofa::zona(40.)))
            .px(px(12.))
            .bg(rgb(0xd92c54))
            .border_2()
            .border_color(color_alpha(0xffffff, 215))
            .text_color(rgb(0xffffff))
            .text_size(px(15.))
            .whitespace_nowrap()
            .focus_visible(move |s| s.border_color(rgb(p.warn)))
            .child(line_icon(if install { INSTALL } else { PLAY }, 0xffffff, 16))
            .when(!icon_only, |el| el.child(label))
            .when_some(blocked, |el, why| {
                el.opacity(0.45)
                    .cursor_not_allowed()
                    .aria_description(why)
                    .tooltip(dock_tooltip(why, p))
            })
            .when(blocked.is_none(), |el| {
                el.hover(|s| s.bg(rgb(0xc2244a)).border_color(rgb(0xffffff)))
                    .when(icon_only, |el| el.tooltip(dock_tooltip(label, p)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(game) = &game {
                            this.run_play_action(game, cx);
                        }
                    }))
            })
    }

    fn friends_button(
        &self,
        scene: &Scene,
        icon_only: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = scene.p;
        let idioma = scene.idioma;
        let (solo_only, multi) = (scene.solo_only(), scene.multi);
        let unverified = scene
            .game
            .as_ref()
            .is_some_and(|game| game.multiplayer.is_none());
        let tip = if solo_only {
            i18n::SOLO_UN_JUGADOR.get(idioma)
        } else if multi {
            i18n::VOLVER_A_JUGAR_SOLO.get(idioma)
        } else if unverified {
            i18n::JUGAR_CON_AMIGOS_SIN_VERIFICAR.get(idioma)
        } else {
            i18n::JUGAR_CON_AMIGOS.get(idioma)
        };
        control(p, "dock-multi", tip)
            .aria_toggled(multi.into())
            .flex_shrink_0()
            .h(px(sofa::zona(40.)))
            .bg(rgb(p.surface))
            .tooltip(dock_tooltip(tip, p))
            .when(multi, |e| {
                e.border_color(rgb(p.accent)).bg(color_alpha(p.accent, 46))
            })
            .child(line_icon(
                PEOPLE,
                if multi { p.accent_text } else { p.ink },
                22,
            ))
            .when(!icon_only, |el| {
                el.child(if multi {
                    i18n::CON_AMIGOS.get(idioma)
                } else {
                    i18n::SUMAR_AMIGOS.get(idioma)
                })
            })
            .when(solo_only, |e| e.opacity(0.38).cursor_not_allowed())
            .when(!solo_only, |e| {
                e.on_click(cx.listener(|this, _, _, cx| this.toggle_multi(cx)))
            })
    }

    // ---- Tablero pequeño ----

    pub(super) fn render_small(
        &self,
        style: DockStyle,
        panel: Panel,
        multi: bool,
        p: ThemePalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scene = self.scene(multi, p, cx);
        let idioma = scene.idioma;
        let many = scene.players > 4;
        let title: SharedString = scene
            .game
            .as_ref()
            .map_or(general::SIN_JUEGO.get(idioma).into(), |game| {
                game.title.clone().into()
            });
        // Bajo el título van los jugadores o el resultado del lanzamiento.
        let (note, note_color) = match (scene.launch(), scene.cover_error(), &scene.memory_warning) {
            // Un lanzamiento que falló importa más; si no, se enseña el error de la carátula.
            (None | Some((_, false)), Some(error), _) => (launch_text(idioma, error, true), p.danger),
            (None | Some((LaunchStatus { state: LaunchState::Done, .. }, _)), None, Some(warning)) => {
                (warning.clone(), p.warn)
            }
            (Some((status, failed)), _, _) => (
                launch_text(idioma, &status.message, failed),
                match status.state {
                    _ if failed => p.danger,
                    LaunchState::Warned => p.warn,
                    _ => p.ink_muted,
                },
            ),
            (None, None, None) => (scene.players_label(), p.ink_muted),
        };
        let heading = |lines: usize| {
            column()
                .id("dock-small-title")
                .tooltip(dock_tooltip(format!("{title} · {note}"), p))
                .child(
                    div()
                        .w_full()
                        .text_size(px(14.))
                        .line_height(px(17.))
                        .font_weight(FontWeight::BOLD)
                        .when(lines == 1, |el| el.truncate())
                        .when(lines > 1, |el| el.overflow_hidden().line_clamp(lines))
                        .child(title.clone()),
                )
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .text_size(px(11.5))
                        .line_height(px(15.))
                        .text_color(rgb(note_color))
                        .child(note.clone()),
                )
        };
        let raise = control(p, "dock-raise", i18n::TODAS_LAS_OPCIONES.get(idioma))
            .flex_shrink_0()
            .size(px(sofa::zona(40.)))
            .bg(rgb(p.surface))
            .tooltip(dock_tooltip(i18n::TODAS_LAS_OPCIONES.get(idioma), p))
            .child(line_icon(
                if style == DockStyle::Lateral { LEFT } else { UP },
                p.ink,
                18,
            ))
            .on_click(cx.listener(|this, _, _, cx| this.set_state(DockState::Completo, cx)));
        // La barra superior ya no muestra la partida con el tablero abierto: se cierra desde aquí.
        let close = |size: f32, cx: &mut Context<Self>| {
            control(p, "dock-small-close", i18n::CERRAR_TABLERO.get(idioma))
                .flex_shrink_0()
                .size(px(sofa::zona(size)))
                .bg(rgb(p.surface))
                .tooltip(dock_tooltip(i18n::CERRAR_TABLERO.get(idioma), p))
                .child(line_icon(CLOSE, p.ink_muted, (size * 0.42) as u32))
                .on_click(cx.listener(|this, _, _, cx| this.set_state(DockState::Cerrado, cx)))
        };
        let group = |seats: &[usize], size: f32, across: f32| {
            row()
                .flex_wrap()
                .justify_center()
                .flex_shrink_0()
                .gap(px(6.))
                .w(px(across * size + (across - 1.) * 6.))
                .children(seats.iter().map(|&seat| asiento(seat, size, &scene.tesos[seat], None)))
        };
        let everyone: Vec<usize> = (0..scene.players).collect();
        let grip = self.grip(style, false, p, cx);

        match style {
            DockStyle::Mesa => {
                let [left, right] = layout::seat_groups(scene.players);
                let (size, across) = if many { (32., 2.) } else { (46., 1.) };
                let side = || row().justify_center().w(px(74.));
                column()
                    .size_full()
                    .items_center()
                    .child(grip)
                    .child(
                        row()
                            .gap(px(12.))
                            .child(side().child(group(&left, size, across)))
                            .child(self.cover(&scene, 94.))
                            .child(if right.is_empty() {
                                side().child(self.solo_device(&scene, cx))
                            } else {
                                side().child(group(&right, size, across))
                            }),
                    )
                    .child(
                        heading(1)
                            .mt(px(7.))
                            .w(px(290.))
                            .text_center(),
                    )
                    .child(
                        row()
                            .mt(px(9.))
                            .gap(px(8.))
                            .child(self.friends_button(&scene, true, cx).w(px(44.)))
                            .child(self.play_button(&scene, false, cx).w(px(128.)))
                            .child(raise)
                            .child(close(40., cx)),
                    )
                    .into_any_element()
            }
            DockStyle::Bandeja => {
                let narrow = panel.w < 760.;
                let size = if many && narrow { 22. } else { 32. };
                // En el modo sofá los botones son más altos: en la esquina se encimaría con el de al lado.
                let in_corner = sofa::zona(0.) <= 32.;
                column()
                    .size_full()
                    .child(grip.h(px(16.)))
                    .when(in_corner, |el| {
                        el.child(close(24., cx).absolute().top_0().right(px(14.)))
                    })
                    .child(
                        row()
                            .flex_1()
                            .min_h(px(0.))
                            .px(px(14.))
                            .pb(px(8.))
                            .gap(px(if narrow { 8. } else { 12. }))
                            .child(self.cover(&scene, 52.))
                            .child(heading(1).flex_1())
                            .child(group(&everyone, size, everyone.len() as f32))
                            .child(self.friends_button(&scene, true, cx).w(px(44.)))
                            .child(
                                self.play_button(&scene, narrow, cx)
                                    .w(px(if narrow { 44. } else { 130. })),
                            )
                            .child(raise)
                            .when(!in_corner, |el| el.child(close(24., cx))),
                    )
                    .into_any_element()
            }
            DockStyle::Lateral => {
                let across = if everyone.len() == 1 { 1. } else { 2. };
                column()
                    .size_full()
                    .child(grip)
                    .child(
                        column()
                            .id("dock-small-body")
                            .flex_1()
                            .min_h(px(0.))
                            .overflow_y_scroll()
                            .items_center()
                            .px(px(8.))
                            .pb(px(12.))
                            .gap(px(10.))
                            .child(self.cover(&scene, 84.))
                            .child(
                                heading(2)
                                    .flex_shrink_0()
                                    .w_full()
                                    .text_center(),
                            )
                            .child(group(&everyone, if many { 32. } else { 38. }, across))
                            .child(self.friends_button(&scene, true, cx).w(px(84.)))
                            .child(
                                self.play_button(&scene, false, cx)
                                    .w(px(84.))
                                    .px(px(2.))
                                    .text_size(px(13.)),
                            )
                            .child(raise.w(px(84.)))
                            .child(close(34., cx).w(px(84.))),
                    )
                    .into_any_element()
            }
            DockStyle::Libro => {
                let (size, across) = if many {
                    (27., 4.)
                } else {
                    (36., scene.players as f32)
                };
                let cover_h = layout::book_cover_from(panel, scene.players);
                column()
                    .size_full()
                    .items_center()
                    .child(grip)
                    .child(
                        // A 4 del filo del panel, contando el borde: con su misma curva por dentro.
                        close(26., cx)
                            .absolute()
                            .top(px(2.))
                            .right(px(2.))
                            .rounded(px(optica::radio_interior(p.radio(shape::PANEL), 4.))),
                    )
                    .child(self.cover(&scene, (cover_h / 1.25).floor()))
                    .child(
                        heading(1)
                            .mt(px(8.))
                            .w(px(204.))
                            .text_center(),
                    )
                    .child(group(&everyone, size, across).mt(px(8.)))
                    .child(
                        row()
                            .mt(px(10.))
                            .gap(px(8.))
                            .child(self.friends_button(&scene, true, cx).w(px(44.)))
                            .child(self.play_button(&scene, false, cx).w(px(112.)))
                            .child(raise),
                    )
                    .into_any_element()
            }
        }
    }

    // ---- Tablero completo ----

    pub(super) fn render_full(
        &self,
        style: DockStyle,
        panel: Panel,
        multi: bool,
        multi_p: f32,
        p: ThemePalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scene = self.scene(multi, p, cx);
        if scene.game.is_none() && !multi {
            return self.render_empty(style, panel.h, &scene, cx);
        }
        let pad = layout::side_padding(style);
        let layout::Sections {
            arrangement,
            inner,
            game,
            seats,
        } = layout::sections(style, panel.w);
        // Las opciones de grupo aparecen con un fundido corto.
        let session =
            self.session_section(&scene, cx)
                .opacity(if multi { multi_p.max(0.05) } else { 1. });
        let body = match arrangement {
            Arrangement::Row => row()
                .items_start()
                .gap(px(GAP))
                .child(
                    self.game_section(&scene, style, game, cx)
                        .w(px(game))
                        .flex_shrink_0(),
                )
                .child(self.seats_section(&scene, seats, cx).flex_1())
                .child(session.w(px(OPTIONS_WIDTH)).flex_shrink_0())
                .children(
                    self.extras_section(&scene, OPTIONS_WIDTH, cx)
                        .map(|extras| extras.w(px(OPTIONS_WIDTH)).flex_shrink_0()),
                ),
            Arrangement::Pair => row()
                .items_start()
                .gap(px(GAP))
                .child(
                    column()
                        .w(px(game))
                        .gap(px(14.))
                        .child(self.game_section(&scene, style, game, cx))
                        .child(session),
                )
                .child(
                    column()
                        .w(px(seats))
                        .gap(px(14.))
                        .child(self.seats_section(&scene, seats, cx))
                        .children(self.extras_section(&scene, seats, cx)),
                ),
            Arrangement::Stack => column()
                .gap(px(16.))
                .child(self.game_section(&scene, style, inner, cx))
                .child(self.seats_section(&scene, seats, cx))
                .child(self.options_row(session, &scene, inner, cx)),
            Arrangement::Pages => row()
                .items_start()
                .child(
                    self.game_section(&scene, style, game, cx)
                        .w(px(game))
                        .flex_shrink_0(),
                )
                .child(
                    // El lomo entre las dos páginas.
                    div()
                        .self_stretch()
                        .mx(px(20.))
                        .w(px(1.))
                        .flex_shrink_0()
                        .bg(rgb(p.border)),
                )
                .child(
                    column()
                        .w(px(seats))
                        .gap(px(18.))
                        .child(self.seats_section(&scene, seats, cx))
                        .child(self.options_row(session, &scene, seats, cx)),
                ),
        };
        column()
            .size_full()
            .child(self.grip(style, true, p, cx))
            .when(self.audio_expanded, |e| e.child(self.audio_row(p, pad, cx)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .child(
                        column()
                            .id("dock-body")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .items_center()
                            .px(px(pad))
                            .pt(px(layout::top_padding(style, panel.w, inner)))
                            .pb(px(16.))
                            .child(div().w(px(inner)).flex_shrink_0().child(body)),
                    )
                    .child(crate::views::sections::scroll_indicator(
                        &self.scroll,
                        p.border,
                    )),
            )
            .into_any_element()
    }

    /// Tablero completo sin juego y con una sola persona: solo invita a elegir una carta.
    fn render_empty(
        &self,
        style: DockStyle,
        height: f32,
        scene: &Scene,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = scene.p;
        let pad = layout::side_padding(style);
        let tall = matches!(style, DockStyle::Lateral | DockStyle::Libro);
        let zone = column()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .w(px(if tall { 200. } else { 144. }))
            .h(px(if tall { (height - 260.).min(250.) } else { (height - 60.).min(180.) }.max(90.)))
            .p(px(10.))
            .rounded(px(p.radio(shape::CARD)))
            .border_3()
            .border_dashed()
            .border_color(rgb(p.warn))
            .bg(color_alpha(p.warn, 30))
            .text_center()
            .text_size(px(14.))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(p.warn))
            .child(line_icon(INSTALL, p.warn, 30))
            .child(i18n::SUELTA_UNA_CARTA.get(scene.idioma));
        let words = column()
            .gap(px(10.))
            .max_w(px(360.))
            .when(tall, |el| el.items_center().text_center())
            .child(
                div()
                    .text_size(px(24.))
                    .line_height(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .child(i18n::ELIGE_UN_JUEGO.get(scene.idioma)),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .text_color(rgb(p.ink_muted))
                    .child(i18n::ARRASTRA_O_CLIC_CARTA.get(scene.idioma)),
            )
            .child(
                row()
                    .flex_wrap()
                    .gap(px(8.))
                    .when(tall, |el| el.justify_center())
                    .child(self.friends_button(scene, false, cx).px(px(14.)))
                    .child(
                        control(p, "dock-lower", i18n::REDUCIR.get(scene.idioma))
                            .h(px(sofa::zona(40.)))
                            .px(px(14.))
                            .bg(rgb(p.surface))
                            .child(line_icon(
                                if style == DockStyle::Lateral { RIGHT } else { DOWN },
                                p.ink_muted,
                                14,
                            ))
                            .child(i18n::REDUCIR.get(scene.idioma))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.set_state(DockState::Pequeno, cx)
                            })),
                    )
                    .child(
                        control(p, "dock-close", i18n::CERRAR.get(scene.idioma))
                            .h(px(sofa::zona(40.)))
                            .px(px(14.))
                            .bg(rgb(p.surface))
                            .child(line_icon(CLOSE, p.ink_muted, 14))
                            .child(i18n::CERRAR.get(scene.idioma))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.set_state(DockState::Cerrado, cx)
                            })),
                    ),
            );
        column()
            .size_full()
            .child(self.grip(style, true, p, cx))
            .when(self.audio_expanded, |e| e.child(self.audio_row(p, pad, cx)))
            .child(
                div()
                    .id("dock-empty")
                    .flex()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .items_center()
                    .justify_center()
                    .gap(px(28.))
                    .px(px(pad))
                    .pb(px(16.))
                    .when(tall, |el| el.flex_col())
                    .child(zone)
                    .child(words.flex_shrink_0()),
            )
            .into_any_element()
    }

    /// Opciones de sesión y extras: a la par si caben, si no una debajo de otra.
    fn options_row(&self, session: Div, scene: &Scene, width: f32, cx: &mut Context<Self>) -> Div {
        if width < 440. {
            return column()
                .gap(px(14.))
                .child(session)
                .children(self.extras_section(scene, width, cx));
        }
        let half = (width - GAP) / 2.;
        row()
            .items_start()
            .gap(px(GAP))
            .child(session.flex_1())
            .children(
                self.extras_section(scene, half, cx)
                    .map(|extras| extras.w(px(half))),
            )
    }

    fn game_section(
        &self,
        scene: &Scene,
        style: DockStyle,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = scene.p;
        let idioma = scene.idioma;
        // En el libro angosto no hay páginas: carátula y datos van a la par.
        let page = style == DockStyle::Libro && width < 400.;
        let cover_w = match style {
            DockStyle::Libro if page => layout::book_page_cover(width),
            DockStyle::Lateral | DockStyle::Libro => (width * 0.34).clamp(96., 176.),
            DockStyle::Mesa | DockStyle::Bandeja => 124.,
        };
        let title: SharedString = scene
            .game
            .as_ref()
            .map_or(i18n::ELIGE_UN_JUEGO.get(idioma).into(), |game| {
                game.title.clone().into()
            });
        let details = scene.game.as_ref().map_or_else(
            || i18n::ARRASTRA_O_CLIC_CORTO.get(idioma).to_owned(),
            |game| {
                let status = if game.installed {
                    i18n::INSTALADO.get(idioma)
                } else {
                    i18n::SIN_INSTALAR.get(idioma)
                };
                let mut text = format!(
                    "{} · {status} · {}",
                    game.source.label(),
                    game.hours_label(idioma)
                );
                if game.sample().is_some() {
                    text.push_str(&format!(" · {}", game.last_played_label(idioma)));
                }
                if game.multiplayer.is_none() {
                    text.push_str(&format!(" · {}", i18n::MULTIJUGADOR_SIN_VERIFICAR.get(idioma)));
                }
                sin_viudas(&text)
            },
        );
        let real_game = scene
            .game
            .as_ref()
            .filter(|game| game.sample().is_none())
            .map(|game| game.canonical_id.clone());
        let edit_cover = control(p, "dock-edit-art", i18n::CAMBIAR_CARATULA.get(idioma))
            .flex_shrink_0()
            .size(px(sofa::zona(30.)))
            .bg(rgb(p.surface_2))
            .tooltip(dock_tooltip(i18n::CAMBIAR_CARATULA.get(idioma), p))
            .child(line_icon(
                r#"<rect x="3" y="3" width="18" height="18" rx="3"/><circle cx="9" cy="9" r="2"/><path d="m3 18 5-5 3 3 5-6 5 6"/>"#,
                p.ink,
                18,
            ))
            .when_some(real_game, |el, id| {
                el.on_click(cx.listener(move |this, _, _, cx| this.pick_cover(id.clone(), cx)))
            });
        let info = column()
            .flex_1()
            .gap(px(7.))
            .child(
                row()
                    .items_start()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(px(19.))
                            .line_height(px(23.))
                            .font_weight(FontWeight::BOLD)
                            .child(title),
                    )
                    .when(scene.game.is_some(), |el| el.child(edit_cover)),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(p.ink_muted))
                    .child(details),
            )
            .child(self.play_button(scene, false, cx))
            .child(self.friends_button(scene, false, cx).h(px(sofa::zona(34.))));
        let top = if page {
            column()
                .items_center()
                .gap(px(14.))
                .child(self.cover(scene, cover_w))
                .child(info.flex_none().w_full())
        } else {
            row()
                .items_start()
                .gap(px(14.))
                .child(self.cover(scene, cover_w))
                .child(info)
        };
        let step = |id: &'static str, icon: &'static str, label: &'static str, to: DockState| {
            control(p, id, label)
                .flex_1()
                .h(px(sofa::zona(32.)))
                .bg(rgb(p.surface))
                .child(line_icon(icon, p.ink_muted, 14))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| this.set_state(to, cx)))
        };
        let down = if style == DockStyle::Lateral {
            RIGHT
        } else {
            DOWN
        };
        let steps = row()
            .gap(px(8.))
            .child(step(
                "dock-lower",
                down,
                i18n::REDUCIR.get(idioma),
                DockState::Pequeno,
            ))
            .child(step(
                "dock-close",
                CLOSE,
                i18n::CERRAR.get(idioma),
                DockState::Cerrado,
            ));
        column()
            .gap(px(9.))
            .child(top)
            .children(self.readiness(scene))
            .children(scene.memory_warning.as_ref().map(|warning| {
                status_row(p, false).text_color(rgb(p.warn)).child(warning.clone())
            }))
            .children(self.launch_status(scene, cx))
            .children(self.open_copies(scene, cx))
            .children(cover_status(scene))
            .child(steps)
    }

    fn readiness(&self, scene: &Scene) -> Option<Div> {
        let p = scene.p;
        let idioma = scene.idioma;
        let game = scene.game.as_ref()?;
        let is_host = scene.session.is_host;
        let (color, title, message) = match self.action_for(game, scene.multi, is_host) {
            PlayAction::Install => (
                p.danger,
                i18n::FALTA_ALGO.get(idioma),
                i18n::no_instalado_en(idioma, game.source.label()),
            ),
            PlayAction::Unavailable => (
                p.warn,
                i18n::NO_DISPONIBLE.get(idioma),
                self.why_not(is_host, idioma).to_owned(),
            ),
            PlayAction::Play => (
                p.ok,
                i18n::LISTO.get(idioma),
                i18n::LISTO_PARA_JUGAR.get(idioma).to_owned(),
            ),
        };
        Some(
            row()
                .px(px(10.))
                .py(px(5.))
                .gap(px(6.))
                .rounded(px(p.radio(6.)))
                .overflow_hidden()
                .border_1()
                .border_color(color_alpha(color, 118))
                .bg(color_alpha(color, 32))
                .text_size(px(12.))
                .line_height(px(16.))
                .child(
                    div()
                        .size(px(7.))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(rgb(color)),
                )
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .flex_shrink_0()
                        .child(title),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .text_color(rgb(p.ink_muted))
                        .child(message),
                ),
        )
    }

    /// Cierra de una vez las copias abiertas.
    fn open_copies(&self, scene: &Scene, cx: &mut Context<Self>) -> Option<Div> {
        let (p, idioma) = (scene.p, scene.idioma);
        crate::segundo_plano::hay_copias(cx).then(|| {
            status_row(p, false)
                .child(div().flex_1().min_w(px(0.)).child(dividida::COPIAS_ABIERTAS.get(idioma)))
                .child(
                    control(p, "close-copies", dividida::CERRAR_COPIAS.get(idioma))
                        .flex_shrink_0()
                        .px(px(12.))
                        .bg(rgb(p.surface))
                        .tooltip(dock_tooltip(tessel_win32_ffi::hotkeys::CLOSE_COPIES, p))
                        .child(dividida::CERRAR_COPIAS.get(idioma))
                        .on_click(cx.listener(|this, _, window, cx| {
                            // Este botón desaparece al cerrarse.
                            this.play_focus.focus(window, cx);
                            crate::segundo_plano::cerrar_copias(cx);
                        })),
                )
        })
    }

    fn launch_status(&self, scene: &Scene, cx: &mut Context<Self>) -> Option<Div> {
        let p = scene.p;
        let idioma = scene.idioma;
        let game = scene.game.clone()?;
        let (status, failed) = scene.launch()?;
        let warned = status.state == LaunchState::Warned;
        let again = if warned { i18n::ABRIR_IGUAL } else { i18n::REINTENTAR };
        Some(
            status_row(p, failed)
                .when(warned, |el| el.text_color(rgb(p.warn)))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(launch_text(idioma, &status.message, failed)),
                )
                .when(status.retry || warned, |el| {
                    el.child(
                        control(p, "launch-retry", again.get(idioma))
                            .flex_shrink_0()
                            .px(px(12.))
                            .bg(rgb(p.surface))
                            .child(again.get(idioma))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                // Este botón desaparece al reintentar.
                                this.play_focus.focus(window, cx);
                                this.confirm_play(&game, cx)
                            })),
                    )
                }),
        )
    }

    fn seats_section(&self, scene: &Scene, width: f32, cx: &mut Context<Self>) -> Div {
        let p = scene.p;
        let idioma = scene.idioma;
        let max = usize::from(scene.max_players().unwrap_or(8));
        let count_button =
            |id: &'static str, label: &'static str, name: &'static str, delta: i8, enabled: bool| {
                control(p, id, name)
                    .size(px(sofa::zona(28.)))
                    .bg(rgb(p.surface))
                    .child(label)
                    .when(!enabled, |el| el.opacity(0.4).cursor_not_allowed())
                    .when(enabled, |el| {
                        el.on_click(cx.listener(move |this, _, _, cx| {
                            this.change_player_count(delta, cx)
                        }))
                    })
            };
        let fewer = count_button("players-dec", "−", i18n::UN_JUGADOR_MENOS.get(idioma), -1, scene.players > 1);
        let more = count_button("players-inc", "+", i18n::UN_JUGADOR_MAS.get(idioma), 1, scene.players < max);
        let pads = scene.session.connected_pads();
        let header = row()
            .justify_between()
            .gap(px(8.))
            .min_h(px(30.))
            .child(
                column()
                    .child(
                        div()
                            .text_size(px(14.))
                            .line_height(px(17.))
                            .font_weight(FontWeight::BOLD)
                            .child(if scene.multi {
                                i18n::JUGADORES.get(idioma)
                            } else {
                                i18n::SOLO_TU.get(idioma)
                            }),
                    )
                    .when(scene.multi, |el| {
                        el.child(
                            div()
                                .text_size(px(11.))
                                .line_height(px(14.))
                                .text_color(rgb(p.ink_muted))
                                .child(i18n::mandos_conectados(idioma, pads)),
                        )
                    }),
            )
            .when(scene.multi, |el| {
                el.child(
                    row()
                        .gap(px(10.))
                        .child(fewer)
                        .child(cifras(&scene.players.to_string(), 14.).font_weight(FontWeight::BOLD))
                        .child(more),
                )
            });
        let columns = layout::seat_columns_in(width, scene.players);
        let mut seats = column().gap(px(SEAT_GAP));
        for start in (0..scene.players).step_by(columns) {
            let mut line = row().items_stretch().gap(px(SEAT_GAP));
            for seat in start..start + columns {
                line = line.child(if seat < scene.players {
                    let arrived = self.seats_in[seat];
                    self.seat_card(scene, seat, cx)
                        .flex_1()
                        .relative()
                        .top(px(12. * (1. - arrived)))
                        .opacity(arrived)
                } else {
                    // Hueco para que la última fila conserve el ancho.
                    div().flex_1()
                });
            }
            seats = seats.child(line);
        }
        column()
            .gap(px(8.))
            .child(header)
            .child(seats)
            // Donde hay extras, los perfiles van con ellos.
            .when(!shows_extras(scene), |el| {
                el.child(self.profiles_button(p, cx)).children(self.profiles_panel(scene, cx))
            })
    }

    fn profiles_button(&self, p: ThemePalette, cx: &mut Context<Self>) -> Stateful<Div> {
        let idioma = self.stores.idioma(cx);
        action(
            p,
            "show-profiles",
            r#"<path d="M3 3h13l5 5v13H3zM7 3v6h9V3M7 21v-8h10v8"/>"#,
            i18n::PERFILES.get(idioma),
            self.show_profiles,
        )
        .aria_expanded(self.show_profiles)
        .on_click(cx.listener(|this, _, _, cx| {
            this.show_profiles = !this.show_profiles;
            this.choosing_seat = None;
            cx.notify();
        }))
    }

    /// El perfil activo y el de cada asiento. Dice lo que TesselGG todavía no hace con ellos.
    fn profiles_panel(&self, scene: &Scene, cx: &mut Context<Self>) -> Option<Div> {
        if !self.show_profiles {
            return None;
        }
        let p = scene.p;
        let idioma = scene.idioma;
        let store = self.stores.perfiles.read(cx);
        let Some(active) = store.activo() else {
            return Some(note(
                p,
                match &store.carga {
                    Carga::SinCarpeta => i18n::SESION_SIN_PERFILES.get(idioma).to_owned(),
                    Carga::Cargando => i18n::ABRIENDO_PERFILES.get(idioma).to_owned(),
                    _ => i18n::PERFILES_NO_ABRIERON.get(idioma).to_owned(),
                },
            ));
        };
        let active = i18n::perfil_activo(idioma, &active.nickname);
        let options: Vec<_> = store
            .perfiles()
            .iter()
            .map(|perfil| (perfil.id.clone(), perfil.nickname.clone(), store.asiento_de(&perfil.id)))
            .collect();
        let mut panel = column().gap(px(6.)).child(note(p, active));
        for seat in 0..scene.players {
            let open = self.choosing_seat == Some(seat);
            let name = scene.nombres[seat]
                .clone()
                .unwrap_or_else(|| i18n::SIN_PERFIL.get(idioma).to_owned());
            panel = panel.child(
                control(p, ("seat-profile", seat), i18n::perfil_de_asiento(idioma, seat + 1, &name))
                    .aria_expanded(open)
                    .px(px(8.))
                    .justify_between()
                    .bg(rgb(p.surface))
                    .when(open, |el| el.border_color(rgb(p.accent)))
                    .child(div().min_w(px(0.)).truncate().child(format!("P{} · {name}", seat + 1)))
                    .child(line_icon(if open { UP } else { DOWN }, p.ink_muted, 12))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.choosing_seat = (!open).then_some(seat);
                        cx.notify();
                    })),
            );
            if !open {
                continue;
            }
            let none = std::iter::once((None, i18n::SIN_PERFIL.get(idioma).to_owned(), None));
            let some = options.iter().map(|(id, name, at)| (Some(id.clone()), name.clone(), *at));
            let choices = none.chain(some).enumerate().map(|(i, (id, name, at))| {
                let chosen = match &id {
                    Some(_) => at == Some(seat),
                    None => scene.nombres[seat].is_none(),
                };
                let taken = at.filter(|&at| at != seat);
                let label = match taken {
                    Some(at) => i18n::perfil_en_asiento(idioma, &name, at + 1),
                    None => name,
                };
                control(p, SharedString::from(format!("seat-{seat}-profile-{i}")), label.clone())
                    .aria_toggled(chosen.into())
                    .h(px(sofa::zona(28.)))
                    .max_w_full()
                    .px(px(8.))
                    .bg(rgb(p.surface))
                    .when(chosen, |el| {
                        el.border_color(rgb(p.accent))
                            .bg(color_alpha(p.accent, 42))
                            .text_color(rgb(p.accent_text))
                    })
                    .child(div().min_w(px(0.)).truncate().child(label))
                    .when(taken.is_some(), |el| el.opacity(0.45).cursor_not_allowed())
                    .when(taken.is_none(), |el| {
                        el.on_click(cx.listener(move |this, _, _, cx| {
                            this.stores.perfiles.update(cx, |perfiles, cx| {
                                perfiles.sentar(seat, id.as_deref());
                                cx.notify();
                            });
                            this.choosing_seat = None;
                            cx.notify();
                        }))
                    })
            });
            panel = panel.child(row().flex_wrap().gap(px(5.)).children(choices));
        }
        Some(panel.child(note(p, i18n::NOTA_PERFILES.get(idioma).to_owned())))
    }

    fn seat_card(&self, scene: &Scene, seat: usize, cx: &mut Context<Self>) -> Div {
        let p = scene.p;
        let idioma = scene.idioma;
        let compact = scene.players > 4;
        let alone = scene.players == 1;
        let look = layout::seat_look(scene.players);
        let Some(device) = scene.session.device(seat) else {
            return self.free_seat(scene, seat, cx);
        };
        let waiting = !device.connected;
        let teso = asiento(seat, look.avatar, &scene.tesos[seat], Some(device.kind.mando()));
        let color = PLAYER_COLORS[seat];
        let device_label = device.kind.label(idioma);
        let unlink = control(p, ("seat-device", seat), i18n::desvincular_dispositivo(idioma, device_label))
            .w_full()
            .min_w(px(0.))
            .h(px(sofa::zona(28.)))
            .px(px(3.))
            .gap(px(4.))
            .bg(rgb(p.surface))
            .text_size(px(if compact { 11. } else { 12. }))
            .tooltip(dock_tooltip(
                i18n::clic_para_desvincular(idioma, device_label),
                p,
            ))
            .when(!compact, |el| {
                el.child(line_icon(device_icon(device.kind), p.ink_muted, 16))
            })
            .child(i18n::QUITAR.get(idioma))
            .on_click(cx.listener(move |this, _, _, cx| this.stores.unlink_seat(seat, cx)));
        let state = div()
            .text_size(px(if compact { 10. } else { 11. }))
            .line_height(px(if compact { 12. } else { 14. }))
            .text_color(rgb(if waiting { p.warn } else { p.ok }))
            .child(if waiting {
                scene.session.waiting_hint(seat, idioma)
            } else {
                i18n::LISTO.get(idioma)
            });
        let name = div()
            .text_size(px(if compact { 12. } else { 13. }))
            .line_height(px(16.))
            .font_weight(FontWeight::BOLD)
            .max_w_full()
            .truncate()
            .child(scene.seat_name(seat));
        let card = div()
            .flex()
            .min_w(px(0.))
            .items_center()
            .rounded(px(p.radio(10.)))
            .border_1()
            .border_color(color_alpha(color, 150))
            .when(waiting, |el| el.border_dashed())
            .bg(rgb(p.surface_2))
            .gap(px(look.gap))
            .px(px(look.pad))
            .py(px(if compact { 6. } else { 8. }));
        if compact {
            card.flex_col()
                .child(teso)
                .child(name)
                .when(waiting, |el| el.child(state.text_center()))
                .child(unlink)
        } else {
            card.when(alone, |el| el.py(px(18.)))
                .child(teso)
                .child(
                    column()
                        .flex_1()
                        .gap(px(3.))
                        .child(name)
                        .child(state)
                        .child(unlink),
                )
        }
    }

    /// Tarjeta gris de un asiento libre. Pulsar un botón del mando lo toma; un clic sienta al
    /// teclado y ratón, que es con lo que se hizo.
    fn free_seat(&self, scene: &Scene, seat: usize, cx: &mut Context<Self>) -> Div {
        let p = scene.p;
        let idioma = scene.idioma;
        let compact = scene.players > 4;
        div().flex().min_w(px(0.)).child(
            control(p, ("seat-free", seat), i18n::asiento_pista_vincular(idioma, seat + 1))
                .size_full()
                .min_h(px(if compact { 92. } else { 78. }))
                .flex_col()
                .gap(px(3.))
                .px(px(if compact { 3. } else { 8. }))
                .py(px(6.))
                .rounded(px(p.radio(10.)))
                .border_dashed()
                .bg(rgb(p.surface_2))
                .text_color(rgb(p.ink_muted))
                .text_center()
                .tooltip(dock_tooltip(i18n::PISTA_VINCULAR.get(idioma), p))
                .child(
                    div()
                        .text_size(px(if compact { 12. } else { 13. }))
                        .line_height(px(16.))
                        .max_w_full()
                        .truncate()
                        .child(scene.seat_name(seat)),
                )
                .child(
                    div()
                        .w_full()
                        .text_size(px(if compact { 9.5 } else { 12. }))
                        .line_height(px(if compact { 12. } else { 15. }))
                        .child(mandos::PISTA_VINCULAR.get(idioma)),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.stores.choose_keyboard(seat, cx))),
        )
    }

    /// Dispositivo de quien juega solo, en el tablero pequeño.
    fn solo_device(&self, scene: &Scene, cx: &mut Context<Self>) -> AnyElement {
        let p = scene.p;
        let idioma = scene.idioma;
        let Some(device) = scene.session.device(0) else {
            return control(p, "dock-link", i18n::PISTA_VINCULAR.get(idioma))
                .w_full()
                .h(px(74.))
                .px(px(4.))
                .border_dashed()
                .bg(rgb(p.surface_2))
                .text_center()
                .text_size(px(10.5))
                .line_height(px(13.))
                .text_color(rgb(p.ink_muted))
                .tooltip(dock_tooltip(i18n::PISTA_VINCULAR.get(idioma), p))
                .child(div().w_full().child(mandos::PISTA_VINCULAR.get(idioma)))
                .on_click(cx.listener(|this, _, _, cx| this.stores.choose_keyboard(0, cx)))
                .into_any_element();
        };
        let color = if device.connected { p.ink_muted } else { p.warn };
        column()
            .items_center()
            .child(line_icon(device_icon(device.kind), color, 34))
            .when(!device.connected, |el| {
                el.text_center()
                    .text_size(px(10.5))
                    .line_height(px(13.))
                    .text_color(rgb(p.warn))
                    .child(scene.session.waiting_hint(0, idioma))
            })
            .into_any_element()
    }

    fn session_section(&self, scene: &Scene, cx: &mut Context<Self>) -> Div {
        let p = scene.p;
        let idioma = scene.idioma;
        if !scene.multi {
            let (title, text) = if scene.solo_only() {
                (
                    i18n::SOLO_UN_JUGADOR.get(idioma),
                    i18n::ELIGE_OTRA_CARTA.get(idioma),
                )
            } else {
                (
                    i18n::JUEGAS_CON_AMIGOS.get(idioma),
                    i18n::JUEGAS_CON_AMIGOS_DESC.get(idioma),
                )
            };
            return column()
                .gap(px(6.))
                .p(px(14.))
                .rounded(px(p.radio(10.)))
                .border_1()
                .border_dashed()
                .border_color(rgb(p.border))
                .child(div().font_weight(FontWeight::BOLD).child(title))
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(rgb(p.ink_muted))
                        .child(text),
                );
        }
        let is_host = scene.session.is_host;
        let role = row()
            .rounded(px(p.radio(6.)))
            .overflow_hidden()
            .border_1()
            .border_color(rgb(p.border))
            .bg(rgb(p.surface_2))
            .p(px(3.))
            .child(
                segment(p, "role-host", i18n::ANFITRION.get(idioma), is_host)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_host(true, cx))),
            )
            .child(
                segment(p, "role-guest", i18n::INVITADO.get(idioma), !is_host)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_host(false, cx))),
            );
        let mut launch_type = column()
            .gap(px(5.))
            .child(field(p, i18n::TIPO_LANZAMIENTO.get(idioma)))
            .child(
                control(
                    p,
                    "launch-mode",
                    format!("{}: {}", i18n::TIPO_LANZAMIENTO.get(idioma), self.launch_mode.label(idioma)),
                )
                    .aria_expanded(self.menu)
                    .sofa_focus(&self.menu_focus)
                    .justify_between()
                    .px(px(10.))
                    .h(px(sofa::zona(36.)))
                    .bg(rgb(p.surface_2))
                    .child(
                        div()
                            .min_w(px(0.))
                            .truncate()
                            .child(self.launch_mode.label(idioma)),
                    )
                    .child(line_icon(if self.menu { UP } else { DOWN }, p.ink, 14))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.menu = !this.menu;
                        cx.notify();
                    })),
            );
        if self.menu {
            for (i, mode) in [
                LaunchMode::SplitScreen,
                LaunchMode::CoopStream,
            ]
            .into_iter()
            .enumerate()
            {
                launch_type = launch_type.child(
                    control(p, ("launch-option", i), mode.label(idioma))
                        .bg(rgb(p.surface))
                        .child(mode.label(idioma))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.launch_mode = mode;
                            this.menu = false;
                            // La opción elegida desaparece con el menú.
                            this.menu_focus.focus(window, cx);
                            cx.notify();
                        })),
                );
            }
        }
        let split = self.is_split();
        if split {
            let ready = scene.game.is_some();
            launch_type = launch_type.child(
                action(
                    p,
                    "arrange-screens",
                    split_editor::ICON,
                    dividida::ACOMODAR_PANTALLAS.get(idioma),
                    false,
                )
                    .sofa_focus(&self.split_focus)
                    .h(px(sofa::zona(36.)))
                    .when(!ready, |el| {
                        el.opacity(0.45)
                            .cursor_not_allowed()
                            .aria_description(i18n::ELIGE_JUEGO_PRIMERO.get(idioma))
                            .tooltip(dock_tooltip(i18n::ELIGE_JUEGO_PRIMERO.get(idioma), p))
                    })
                    .when(ready, |el| {
                        el.on_click(cx.listener(|this, _, window, cx| this.arrange_screens(window, cx)))
                    }),
            );
        }
        if split || self.menu {
            launch_type = launch_type.child(note(p, dividida::NOTA_ACOMODO.get(idioma).to_owned()));
        }
        if self.launch_mode == LaunchMode::CoopStream && !self.menu {
            let text = if is_host { i18n::NOTA_STREAMING } else { i18n::NOTA_INVITADO };
            let friends = action(p, "go-to-friends", PEOPLE, i18n::IR_A_AMIGOS.get(idioma), false)
                .h(px(sofa::zona(36.)))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(super::GoToFriends)));
            launch_type = launch_type.child(note(p, text.get(idioma).to_owned())).child(friends);
        }
        column()
            .gap(px(11.))
            .child(launch_type)
            // En la misma PC todos juegan aquí: el papel solo cambia algo al jugar por streaming.
            .when(self.launch_mode == LaunchMode::CoopStream, |el| {
                el.child(
                    column()
                        .gap(px(5.))
                        .child(field(p, i18n::ROL_SESION.get(idioma)))
                        .child(role),
                )
            })
            .when(scene.demo, |el| {
                el.child(self.resource_slider(p, true, cx))
                    .child(self.resource_slider(p, false, cx))
            })
    }

    fn resource_slider(&self, p: ThemePalette, ram: bool, cx: &mut Context<Self>) -> Div {
        let idioma = self.stores.idioma(cx);
        let (id, label, value, min, max, unit) = if ram {
            ("ram-range", i18n::LIMITE_RAM.get(idioma), self.ram_gb, 4, 32, "GB")
        } else {
            (
                "cpu-range",
                i18n::HILOS_CPU.get(idioma),
                self.cpu_threads,
                2,
                16,
                i18n::HILOS.get(idioma),
            )
        };
        let entity = cx.entity();
        column()
            // La zona de la barra es más alta que ella: aquí no debe tapar su nombre.
            .gap(px(sofa::margen(18.).max(4.)))
            .child(
                row()
                    .justify_between()
                    .child(field(p, label))
                    .child(cifras(&format!("{value} {unit}"), 12.).text_size(px(12.))),
            )
            .child(track(p, id, label, value, min, max, 2, move |v, cx| {
                entity.update(cx, |this, cx| {
                    if ram {
                        this.ram_gb = v;
                    } else {
                        this.cpu_threads = v;
                    }
                    cx.notify();
                })
            }))
    }

    /// Vista dividida y utilidades. Vacío si no hay nada que enseñar.
    fn extras_section(&self, scene: &Scene, width: f32, cx: &mut Context<Self>) -> Option<Div> {
        let p = scene.p;
        let idioma = scene.idioma;
        if !shows_extras(scene) {
            return None;
        }
        let mut extras = column().gap(px(8.));
        if scene.split
            && let Some((_, Some(preview))) = &self.preview
        {
            const HEIGHT: f32 = 92.;
            let screens = preview.zones.iter().map(|&(player, [x, y, w, h])| {
                let seat = usize::from(player);
                div().absolute().left(relative(x)).top(relative(y)).w(relative(w)).h(relative(h)).p(px(1.5)).child(
                    row()
                        .size_full()
                        .justify_center()
                        .rounded(px(optica::radio_interior(p.radio(8.), 5.)))
                        .bg(color_alpha(PLAYER_COLORS[seat % PLAYER_COLORS.len()], 90))
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(12.))
                        .text_color(rgb(0xffffff))
                        .child(format!("P{}", seat + 1)),
                )
            });
            extras = extras.child(
                column()
                    .gap(px(5.))
                    .child(field(p, i18n::VISTA_DIVIDIDA.get(idioma)))
                    .child(
                        div()
                            .h(px(HEIGHT))
                            .w(px((HEIGHT * preview.shape).min(width)))
                            .p(px(4.))
                            .rounded(px(p.radio(8.)))
                            .bg(rgb(0x0d0a1a))
                            .child(div().relative().size_full().children(screens)),
                    ),
            );
        }
        let profiles = self.profiles_button(p, cx);
        let can_repeat = self.previous.is_some();
        let repeat = action(
            p,
            "repeat-last",
            r#"<path d="M3 3v6h6M3 9a9 9 0 1 1 0 6"/>"#,
            i18n::REPETIR_ULTIMA.get(idioma),
            false,
        )
        .when(!can_repeat, |el| {
            el.opacity(0.45)
                .cursor_not_allowed()
                .aria_description(i18n::SIN_SESION_QUE_REPETIR.get(idioma))
                .tooltip(dock_tooltip(i18n::SIN_SESION_QUE_REPETIR.get(idioma), p))
        })
        .when(can_repeat, |el| {
            el.on_click(cx.listener(|this, _, _, cx| this.repeat_last(cx)))
        });
        extras = if dock_actions_need_compact(width, false) {
            extras.child(profiles).child(repeat)
        } else {
            extras.child(
                row()
                    .gap(px(6.))
                    .child(profiles.flex_1())
                    .child(repeat.flex_1()),
            )
        };
        if !scene.demo {
            return Some(extras.children(self.profiles_panel(scene, cx)));
        }
        let changes = action(
            p,
            "show-changes",
            r#"<path d="M3 3l18 18M3 21l18-18M15 3h6v6M15 21h6v-6"/>"#,
            i18n::QUE_CAMBIO.get(idioma),
            self.show_changes,
        )
        .aria_expanded(self.show_changes)
        .on_click(cx.listener(|this, _, _, cx| {
            this.show_changes = !this.show_changes;
            cx.notify();
        }));
        Some(
            extras
                .child(changes)
                .children(self.profiles_panel(scene, cx))
                .when(self.show_changes, |el| {
                    el.child(note(
                        p,
                        i18n::resumen_recursos(
                            idioma,
                            u16::from(self.ram_gb),
                            self.cpu_threads,
                            self.launch_mode.label(idioma),
                        ),
                    ))
                }),
        )
    }

    /// Dispositivo de salida y volumen.
    fn audio_row(&self, p: ThemePalette, pad: f32, cx: &mut Context<Self>) -> Div {
        let idioma = self.stores.idioma(cx);
        let audio = self.stores.audio_privacy.read(cx).clone();
        let store = self.stores.audio_privacy.clone();
        let devices = audio.available_outputs;
        let selected = audio
            .selected_output_device
            .unwrap_or_else(|| i18n::SALIDA_PREDETERMINADA.get(idioma).to_owned());
        row()
            .flex_shrink_0()
            .gap(px(12.))
            .px(px(pad))
            .py(px(6.))
            .child(
                control(p, "dock-output", format!("{}: {selected}", i18n::SALIDA_AUDIO.get(idioma)))
                    .flex_1()
                    .min_w(px(0.))
                    .child(div().truncate().child(selected))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.stores.audio_privacy.update(cx, |state, cx| {
                            let idx = devices
                                .iter()
                                .position(|d| Some(d) == state.selected_output_device.as_ref())
                                .map_or(0, |i| i + 1);
                            state.selected_output_device = devices.get(idx).cloned();
                            cx.notify();
                        })
                    })),
            )
            .child(div().w(px(160.)).child(track(
                p,
                "audio-level",
                i18n::VOLUMEN.get(idioma),
                audio.volume_pct,
                0,
                100,
                1,
                move |v, cx| {
                    store.update(cx, |a, cx| {
                        a.volume_pct = v;
                        cx.notify();
                    })
                },
            )))
            // Con sitio para «100%», para que la barra no cambie de largo.
            .child(row().w(px(44.)).justify_end().child(cifras(&format!("{}%", audio.volume_pct), 14.)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn a_line_only_breaks_between_two_facts() {
        let text = sin_viudas("Local · Sin instalar · 175 h · hace 2 sem.");
        let parts: Vec<_> = text.split(' ').collect();
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[3], "hace\u{a0}2\u{a0}sem.");
        assert_eq!(text.replace('\u{a0}', " "), "Local · Sin instalar · 175 h · hace 2 sem.");
        assert_eq!(sin_viudas(""), "");
    }
}
