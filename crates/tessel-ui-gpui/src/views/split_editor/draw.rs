//! Cómo se ve el editor. Sin animaciones: lo que se mueve es lo que mueve el usuario.

use gpui_kit::{prelude::FluentBuilder, *};
use tessel_core::split_screen::{Axis, Border, Layout, Monitor, Side, Template, Zone};

use crate::{
    ambientes::contraste::{TEXTO, contraste},
    idioma::{Idioma, dividida as i18n, tablero},
    teso::Teso,
    views::{
        artwork::line_icon,
        color_alpha,
        modes_modal::PLAYER_COLORS,
        sections::scroll_indicator,
        session_dock::{column, control, row},
        sofa::{self, SofaTarget},
        teso::asiento,
        theme::{ThemePalette, mix, shape},
    },
};

use super::{
    BORDER, CHOICE, Choosing, Held, Mouse, PLAYER, SplitEditorView,
    board::{self, Board, Drop, HEADING, INNER_GAP, TEXT_LINE, look},
    sides,
};

/// Aire entre dos zonas vecinas, por cada lado.
const INSET: f32 = 1.5;
/// Grosor del asa de un borde y de un borde que se mueve.
const LINE: f32 = 4.;
const MOVING_LINE: f32 = 6.;
/// Lo que la guía asoma de su pantalla, sin llegar al rótulo.
const GUIDE_OUT: f32 = 3.;
/// Alto mínimo del área de dibujo; con menos sitio, el contenido se desplaza.
const MIN_BOARD: f32 = 190.;
/// Lo que ocupan los botones de la ventana, que van encima.
const WINDOW_BUTTONS: f32 = 130.;

/// Lo que hace un botón de la barra del jugador tomado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    Ask(Choosing),
    Do(Drop),
    Release,
}

/// Fondo de una zona: su color, lo más vivo que deje leer el texto.
fn zone_fill(p: &ThemePalette, player: usize) -> u32 {
    let tint = |part: f32| mix(p.surface_2, PLAYER_COLORS[player % 8], part);
    let fills = [0.34, 0.26, 0.18, 0.1].map(tint);
    fills.into_iter().find(|fill| contraste(p.ink, *fill) >= TEXTO).unwrap_or(p.surface_2)
}

fn side_name(side: Side, idioma: Idioma) -> &'static str {
    match side {
        Side::Left => i18n::LADO_IZQUIERDA.get(idioma),
        Side::Right => i18n::LADO_DERECHA.get(idioma),
        Side::Top => i18n::LADO_ARRIBA.get(idioma),
        Side::Bottom => i18n::LADO_ABAJO.get(idioma),
    }
}

fn template_look(template: Template, idioma: Idioma) -> (&'static str, &'static str) {
    match template {
        Template::Grid => (i18n::PLANTILLA_CUADRICULA.get(idioma), r#"<rect x="2" y="5" width="20" height="14" rx="2"/><path d="M12 5v14M2 12h20"/>"#),
        Template::Columns => (i18n::PLANTILLA_COLUMNAS.get(idioma), r#"<rect x="2" y="5" width="20" height="14" rx="2"/><path d="M8.7 5v14M15.3 5v14"/>"#),
        Template::Rows => (i18n::PLANTILLA_FILAS.get(idioma), r#"<rect x="2" y="5" width="20" height="14" rx="2"/><path d="M2 9.7h20M2 14.3h20"/>"#),
        Template::OneBig => (i18n::PLANTILLA_UNO_GRANDE.get(idioma), r#"<rect x="2" y="5" width="20" height="14" rx="2"/><path d="M15.3 5v14M15.3 12H22"/>"#),
        Template::PerMonitor => (i18n::PLANTILLA_UNA_POR_JUGADOR.get(idioma), r#"<rect x="1" y="6" width="10" height="9" rx="1.5"/><rect x="13" y="6" width="10" height="9" rx="1.5"/><path d="M4 19h4M16 19h4"/>"#),
    }
}

/// El número de una pantalla y si es la principal, según el ancho que haya.
fn screen_title(i: usize, monitor: &Monitor, w: f32, idioma: Idioma) -> String {
    let number = i + 1;
    if monitor.primary {
        i18n::titulo_pantalla(idioma, number, true, w >= 150.)
    } else if w >= 80. {
        i18n::titulo_pantalla(idioma, number, false, true)
    } else {
        number.to_string()
    }
}

/// Las opciones para el jugador tomado. La última siempre es soltarlo.
fn picks(
    layout: &Layout,
    player: u8,
    choosing: Choosing,
    names: &[String],
    idioma: Idioma,
) -> Vec<(String, Pick)> {
    let others: Vec<u8> = (0..layout.players()).filter(|other| *other != player).collect();
    let neighbors: Vec<u8> =
        others.iter().copied().filter(|other| !sides(layout, player, *other).is_empty()).collect();
    let own = layout.monitor_of(player);
    let screens: Vec<_> = layout.monitors().enumerate().filter(|(i, _)| Some(*i) != own).collect();
    let name = |player: u8| names[usize::from(player)].clone();
    let mut picks = match choosing {
        Choosing::Action => {
            let mut picks = Vec::new();
            // Con una sola opción no se pregunta cuál.
            match others[..] {
                [] => {}
                [only] => picks.push((
                    i18n::cambiar_con(idioma, &name(only)),
                    Pick::Do(Drop::Swap(only)),
                )),
                _ => picks.push((
                    i18n::CAMBIAR_CON_PUNTOS.get(idioma).to_owned(),
                    Pick::Ask(Choosing::Swap),
                )),
            }
            match screens[..] {
                [] => {}
                [(only, _)] => {
                    picks.push((
                        i18n::PASAR_OTRA_PANTALLA.get(idioma).to_owned(),
                        Pick::Do(Drop::Screen(only)),
                    ));
                }
                _ => picks.push((
                    i18n::PASAR_OTRA_PANTALLA_PUNTOS.get(idioma).to_owned(),
                    Pick::Ask(Choosing::Screen),
                )),
            }
            match neighbors[..] {
                [] => {}
                [only] => picks.push((
                    i18n::poner_al_lado_de(idioma, &name(only)),
                    Pick::Ask(Choosing::Side(only)),
                )),
                _ => picks.push((
                    i18n::PONER_AL_LADO_PUNTOS.get(idioma).to_owned(),
                    Pick::Ask(Choosing::Neighbor),
                )),
            }
            picks
        }
        Choosing::Swap => {
            others.iter().map(|other| (name(*other), Pick::Do(Drop::Swap(*other)))).collect()
        }
        Choosing::Screen => screens
            .iter()
            .map(|(i, monitor)| {
                let text = i18n::pantalla_con_tamano(
                    idioma,
                    i + 1,
                    monitor.w.max(0) as u32,
                    monitor.h.max(0) as u32,
                );
                (text, Pick::Do(Drop::Screen(*i)))
            })
            .collect(),
        Choosing::Neighbor => {
            neighbors.iter().map(|other| (name(*other), Pick::Ask(Choosing::Side(*other)))).collect()
        }
        Choosing::Side(neighbor) => sides(layout, player, neighbor)
            .into_iter()
            .map(|side| (side_name(side, idioma).to_owned(), Pick::Do(Drop::Beside(neighbor, side))))
            .collect(),
    };
    picks.push((i18n::SOLTAR.get(idioma).to_owned(), Pick::Release));
    picks
}

fn pick_title(player: u8, choosing: Choosing, names: &[String], idioma: Idioma) -> String {
    let own = &names[usize::from(player)];
    match choosing {
        Choosing::Action => i18n::tomaste_a(idioma, own),
        Choosing::Swap => i18n::cambiar_a_con(idioma, own),
        Choosing::Screen => i18n::pasar_a_pantalla(idioma, own),
        Choosing::Neighbor => i18n::poner_a_al_lado(idioma, own),
        Choosing::Side(neighbor) => {
            i18n::poner_a_al_lado_de(idioma, own, &names[usize::from(neighbor)])
        }
    }
}

/// Qué pasará al soltar a quien se arrastra.
fn drop_text(player: u8, drop: Option<Drop>, names: &[String], idioma: Idioma) -> String {
    let name = |player: u8| &names[usize::from(player)];
    let own = name(player);
    match drop {
        None => i18n::lleva_a_otra_zona(idioma, own),
        Some(Drop::Swap(other)) => i18n::cambia_de_sitio_con(idioma, own, name(other)),
        Some(Drop::Screen(i)) => i18n::pasa_a_la_pantalla(idioma, own, i + 1),
        Some(Drop::Beside(other, side)) => i18n::queda_al_lado_de(idioma, own, side, name(other)),
    }
}

fn message(p: ThemePalette, title: &'static str, text: &'static str) -> Div {
    column()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .text_center()
        .child(div().text_size(px(16.)).font_weight(FontWeight::BOLD).child(title))
        .child(div().max_w(px(460.)).text_color(rgb(p.ink_muted)).child(text))
}

fn banner(p: ThemePalette, text: String, color: u32) -> Div {
    div()
        .flex_shrink_0()
        .px(px(10.))
        .py(px(7.))
        .rounded(px(p.radio(8.)))
        .border_1()
        .border_color(rgb(color))
        .bg(rgb(p.surface_2))
        .text_size(px(12.5))
        .text_color(rgb(p.ink))
        .child(text)
}

fn hint_text(p: ThemePalette, text: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w(px(0.))
        .text_size(px(12.5))
        .line_height(px(17.))
        .text_color(rgb(p.ink_muted))
        .child(text.into())
}

fn at([x, y, w, h]: board::Frame) -> Div {
    div().absolute().left(px(x)).top(px(y)).w(px(w.max(0.))).h(px(h.max(0.)))
}

impl SplitEditorView {
    /// Apunta dónde queda un control, para llegar a él con las flechas y con el mando.
    fn reachable(&self, el: Stateful<Div>, id: &ElementId, cx: &App) -> Stateful<Div> {
        let focus = self.handle(id, cx);
        let places = self.places.clone();
        el.sofa_focus(&focus).child(
            canvas(
                move |bounds, _, _| places.borrow_mut().push((focus, bounds, sofa::scrolling())),
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
    }

    /// Un botón. Apagado sigue recibiendo el foco: así no se pierde al deshacer lo último.
    fn button(
        &self,
        p: ThemePalette,
        id: impl Into<ElementId>,
        text: impl Into<SharedString>,
        enabled: bool,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let id = id.into();
        let el = control(p, id.clone())
            .flex_shrink_0()
            .h(px(sofa::zona(34.)))
            .px(px(12.))
            .bg(rgb(p.surface))
            .text_size(px(12.5))
            .whitespace_nowrap()
            .role(Role::Button)
            .focus_visible(move |s| s.border_color(rgb(p.warn)))
            .child(text.into())
            .map(|el| {
                if enabled {
                    el.on_click(cx.listener(move |this, _, window, cx| act(this, window, cx)))
                } else {
                    el.opacity(0.45).cursor_not_allowed()
                }
            });
        self.reachable(el, &id, cx)
    }

    fn names(&self, cx: &App) -> Vec<String> {
        let profiles = self.stores.perfiles.read(cx);
        (0..PLAYER_COLORS.len())
            .map(|seat| match profiles.en_asiento(seat) {
                Some(profile) => format!("P{} · {}", seat + 1, profile.nickname),
                None => format!("P{}", seat + 1),
            })
            .collect()
    }

    fn header(&self, p: ThemePalette, idioma: Idioma) -> Div {
        let about = self.subject.as_ref().map(|subject| {
            let players = tablero::conteo_jugadores(idioma, subject.players);
            format!("{} · {players}", subject.title)
        });
        column()
            .flex_shrink_0()
            .gap(px(2.))
            .child(
                row()
                    .gap(px(12.))
                    .pr(px(WINDOW_BUTTONS))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(20.))
                            .font_weight(FontWeight::BOLD)
                            .child(i18n::ACOMODAR_PANTALLAS.get(idioma)),
                    )
                    .children(about.map(|about| {
                        div().min_w(px(0.)).truncate().text_color(rgb(p.ink_muted)).child(about)
                    })),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(p.ink_muted))
                    .child(i18n::NOTA_ACOMODO.get(idioma)),
            )
    }

    fn templates(&self, p: ThemePalette, layout: &Layout, cx: &mut Context<Self>) -> Div {
        let idioma = self.stores.idioma(cx);
        let current = board::current_template(layout, self.template);
        let offered: Vec<_> =
            Template::ALL.into_iter().filter(|template| layout.offers(*template)).collect();
        row().flex_shrink_0().flex_wrap().gap(px(6.)).children(offered.into_iter().map(|template| {
            let (name, drawing) = template_look(template, idioma);
            let active = current == Some(template);
            let color = if active { p.accent_text } else { p.ink };
            let id = ("split-template", template as usize);
            self.button(p, id, name, true, cx, move |this, _, cx| this.apply_template(template, cx))
                // El dibujo va antes que el nombre.
                .flex_row_reverse()
                .px(px(10.))
                .when(active, |el| {
                    el.border_color(rgb(p.accent))
                        .bg(color_alpha(p.accent, 42))
                        .text_color(rgb(p.legible(p.accent_text, mix(p.surface, p.accent, 0.17))))
                })
                .child(line_icon(drawing, color, 20))
        }))
    }

    /// El área de dibujo. Se mide sola: con otro tamaño, todo se vuelve a poner a escala.
    fn canvas_area(&self, p: ThemePalette, cx: &mut Context<Self>) -> Stateful<Div> {
        let area = self.area.clone();
        let measure = canvas(
            move |bounds, window, _| {
                let before = area.replace(Some(bounds)).map(|bounds| bounds.size);
                if before != Some(bounds.size) {
                    window.on_next_frame(|window, _| window.refresh());
                }
            },
            |_, _, _, _| {},
        );
        let el = div()
            .id("split-area")
            .relative()
            .flex_1()
            .min_h(px(MIN_BOARD))
            .w_full()
            .child(measure.absolute().inset_0());
        let idioma = self.stores.idioma(cx);
        if self.blind {
            return el.child(message(
                p,
                i18n::SIN_PANTALLAS_TITULO.get(idioma),
                i18n::SIN_PANTALLAS_DESC.get(idioma),
            ));
        }
        let (Some(layout), Some(board)) = (self.shown(), self.board()) else {
            return el;
        };
        let names = self.names(cx);
        let tesos = self.stores.tesos(cx);
        let dragging = matches!(self.mouse, Some(Mouse::Player { .. }));
        let zones: Vec<_> = layout
            .zones()
            .iter()
            .map(|zone| {
                let seat = usize::from(zone.player);
                self.zone(p, &board, zone, &names[seat], &tesos[seat], cx)
            })
            .collect();
        // Mientras se lleva a un jugador, los bordes de lo que se enseña todavía no existen.
        let borders: Vec<_> = layout
            .borders()
            .iter()
            .enumerate()
            .filter(|_| !dragging)
            .map(|(i, border)| self.border(p, &board, layout, i, border, cx))
            .collect();
        el.on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| this.mouse_down(ev, cx)),
        )
        .children(layout.monitors().enumerate().map(|(i, monitor)| {
            self.monitor(
                p,
                &board,
                i,
                monitor,
                layout.zones().iter().any(|zone| zone.monitor == i),
                idioma,
            )
        }))
        .children(zones)
        .children(borders)
        .children(self.guide(p, &board, layout, idioma))
    }

    fn monitor(
        &self,
        p: ThemePalette,
        board: &Board,
        i: usize,
        monitor: &Monitor,
        used: bool,
        idioma: Idioma,
    ) -> Div {
        let [x, y, w, h] = board.screens()[i];
        let target = matches!(&self.mouse, Some(Mouse::Player { drop: Some((Drop::Screen(to), _)), .. }) if *to == i);
        let title = screen_title(i, monitor, w, idioma);
        at([x, y - HEADING, w, h + HEADING])
            .child(
                column()
                    .h(px(HEADING - 3.))
                    .items_center()
                    .justify_end()
                    .text_size(px(11.5))
                    .line_height(px(15.))
                    .whitespace_nowrap()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .when(target, |el| el.text_color(rgb(p.accent_text)))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_color(rgb(p.ink_muted))
                            .child(format!("{} × {}", monitor.w, monitor.h)),
                    ),
            )
            .child(
                at([0., HEADING, w, h])
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(p.radio(6.)))
                    .border_2()
                    .border_color(rgb(if target { p.accent } else { p.border }))
                    .bg(rgb(p.surface_2))
                    .text_size(px(12.))
                    .text_color(rgb(p.ink_muted))
                    .when(!used, |el| el.child(i18n::LIBRE.get(idioma))),
            )
    }

    fn zone(
        &self,
        p: ThemePalette,
        board: &Board,
        zone: &Zone,
        name: &str,
        teso: &Teso,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let player = zone.player;
        let seat = usize::from(player);
        let [x, y, w, h] = board.zone(zone);
        let (w, h) = (w - 2. * INSET, h - 2. * INSET);
        let taken = matches!(self.held, Held::Player(own, _) if own == player);
        let dragged = matches!(self.mouse, Some(Mouse::Player { player: own, .. }) if own == player);
        let look = look(w - 4., h - 4., name);
        let text = if look.named { name.to_owned() } else { format!("P{}", seat + 1) };
        let id: ElementId = (PLAYER, seat).into();
        let el = at([x + INSET, y + INSET, w, h])
            .id(id.clone())
            .flex()
            .map(|el| if look.beside { el.flex_row() } else { el.flex_col() })
            .items_center()
            .justify_center()
            .gap(px(INNER_GAP))
            .overflow_hidden()
            .rounded(px(p.radio(6.)))
            .border_2()
            .border_color(rgb(PLAYER_COLORS[seat % 8]))
            .bg(rgb(zone_fill(&p, seat)))
            .text_color(rgb(p.ink))
            .text_size(px(look.text))
            .line_height(px(TEXT_LINE.min(look.text * 1.28)))
            .font_weight(FontWeight::BOLD)
            .whitespace_nowrap()
            .cursor_grab()
            .tab_index(0)
            .role(Role::Button)
            .aria_label(i18n::zona_en_pantalla_aria(
                self.stores.idioma(cx),
                name,
                zone.monitor + 1,
            ))
            .when(taken || dragged, |el| el.border_3().border_color(rgb(p.ink)))
            .when(dragged, |el| el.border_dashed())
            .focus_visible(move |s| s.border_color(rgb(p.warn)))
            .children(look.teso.map(|size| asiento(seat, size, teso, None)))
            .child(text)
            // El mouse lo atiende el área entera; aquí solo llega Enter.
            .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                if matches!(ev, ClickEvent::Keyboard(_)) {
                    this.press_player(player, cx);
                }
            }));
        self.reachable(el, &id, cx)
    }

    fn border(
        &self,
        p: ThemePalette,
        board: &Board,
        layout: &Layout,
        i: usize,
        border: &Border,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let [x, y, w, h] = board.grab(layout, border);
        let [line_x, line_y, ..] = board.line(border);
        let moving = self.moving_border() == Some(&border.id);
        let long = if border.axis == Axis::X { h } else { w };
        // En reposo, un asa corta; al moverlo, la línea entera.
        let shown = if moving { long } else { (long * 0.4).min(28.) };
        let thick = if moving { MOVING_LINE } else { LINE };
        let start = (long - shown) / 2.;
        let bar = match border.axis {
            Axis::X => [line_x - x - thick / 2., start, thick, shown],
            Axis::Y => [start, line_y - y - thick / 2., shown, thick],
        };
        let (id, border_id): (ElementId, _) = ((BORDER, i).into(), border.id.clone());
        let el = at([x, y, w, h])
            .id(id.clone())
            .rounded(px(p.radio(4.)))
            .map(|el| match border.axis {
                Axis::X => el.cursor_ew_resize(),
                Axis::Y => el.cursor_ns_resize(),
            })
            .hover(move |s| s.bg(color_alpha(p.ink, 50)))
            .tab_index(0)
            .role(Role::Button)
            .aria_label(i18n::BORDE_ENTRE_ZONAS.get(self.stores.idioma(cx)))
            .focus_visible(move |s| s.bg(color_alpha(p.warn, 170)))
            .child(at(bar).rounded(px(thick / 2.)).bg(rgb(if moving { p.accent } else { p.ink })))
            .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                if matches!(ev, ClickEvent::Keyboard(_)) {
                    this.press_border(border_id.clone());
                    cx.notify();
                }
            }));
        self.reachable(el, &id, cx)
    }

    /// La guía donde está pegado el borde que se mueve, de lado a lado de su pantalla.
    fn guide(&self, p: ThemePalette, board: &Board, layout: &Layout, idioma: Idioma) -> Option<Div> {
        let id = self.moving_border()?;
        board::guide_name(layout, id, idioma)?;
        let border = layout.border(id)?;
        let [x, y, w, h] = board.screens()[id.monitor];
        let [line_x, line_y, ..] = board.line(&border);
        let line = match border.axis {
            Axis::X => [line_x - 1., y - GUIDE_OUT, 2., h + 2. * GUIDE_OUT],
            Axis::Y => [x - GUIDE_OUT, line_y - 1., w + 2. * GUIDE_OUT, 2.],
        };
        Some(at(line).bg(rgb(p.warn)))
    }

    /// Qué se puede hacer ahora: ayuda o las opciones de lo tomado.
    fn bar(&self, p: ThemePalette, layout: &Layout, cx: &mut Context<Self>) -> Div {
        let idioma = self.stores.idioma(cx);
        let bar = row().flex_shrink_0().flex_wrap().gap(px(6.)).min_h(px(sofa::zona(34.)));
        let names = self.names(cx);
        if let Some(Mouse::Player { player, drop, .. }) = &self.mouse {
            let drop = drop.as_ref().map(|(drop, _)| *drop);
            return bar
                .child(hint_text(p, drop_text(*player, drop, &names, idioma)).text_color(rgb(p.ink)));
        }
        let sofa = self.stores.theme_atmosphere.read(cx).couch_mode;
        if let Some(id) = self.moving_border() {
            let title = i18n::borde_en_guia(idioma, board::guide_name(layout, id, idioma));
            let help = match (matches!(self.held, Held::Border(_)), sofa) {
                (false, _) => i18n::SOLTAR_DONDE_QUIERAS.get(idioma).to_owned(),
                (true, false) => i18n::AYUDA_TECLADO_BORDE.get(idioma).to_owned(),
                (true, true) => {
                    let [choose, back] = self.stores.session.read(cx).sofa_labels();
                    i18n::mover_borde_mando(idioma, choose, back)
                }
            };
            return bar
                .child(div().flex_shrink_0().font_weight(FontWeight::BOLD).child(title))
                .child(hint_text(p, help));
        }
        let Held::Player(player, choosing) = self.held else {
            let help = if sofa {
                i18n::AYUDA_MANDO_INICIAL.get(idioma)
            } else {
                i18n::AYUDA_RATON_INICIAL.get(idioma)
            };
            return bar.child(hint_text(p, help));
        };
        let title = pick_title(player, choosing, &names, idioma);
        let options = picks(layout, player, choosing, &names, idioma);
        bar.child(div().mr(px(4.)).font_weight(FontWeight::BOLD).child(title)).children(
            options.into_iter().enumerate().map(|(i, (text, pick))| {
                self.button(p, (CHOICE, i), text, true, cx, move |this, _, cx| match pick {
                    Pick::Ask(next) => this.choose(player, next, cx),
                    Pick::Do(drop) => this.apply_drop(player, drop, cx),
                    Pick::Release => {
                        this.release();
                        cx.notify();
                    }
                })
            }),
        )
    }

    fn footer(&self, p: ThemePalette, cx: &mut Context<Self>) -> Div {
        let idioma = self.stores.idioma(cx);
        let editor = self.editor.as_ref().filter(|_| !self.blind);
        let undo = editor.is_some_and(|editor| editor.can_undo() || editor.is_dragging());
        let redo = editor.is_some_and(|editor| editor.can_redo());
        let reset = editor.is_some_and(|editor| editor.clone().reset());
        let save = self.can_save();
        row()
            .flex_shrink_0()
            .flex_wrap()
            .gap(px(6.))
            .child(self.button(p, "split-undo", i18n::DESHACER.get(idioma), undo, cx, |this, _, cx| {
                this.edit(cx, |editor| editor.undo());
            }))
            .child(self.button(p, "split-redo", i18n::REHACER.get(idioma), redo, cx, |this, _, cx| {
                this.edit(cx, |editor| editor.redo());
            }))
            .child(self.button(p, "split-reset", i18n::RESTABLECER.get(idioma), reset, cx, |this, _, cx| {
                this.edit(cx, |editor| editor.reset());
            }))
            .child(div().flex_1())
            .child(self.button(p, "split-cancel", i18n::CANCELAR.get(idioma), true, cx, |this, window, cx| {
                this.close(window, cx);
            }))
            .child(
                self.button(
                    p,
                    "split-save",
                    if self.saving {
                        i18n::GUARDANDO.get(idioma)
                    } else {
                        i18n::GUARDAR.get(idioma)
                    },
                    save,
                    cx,
                    |this, window, cx| this.save(window, cx),
                )
                .px(px(20.))
                .bg(rgb(p.accent))
                .border_color(rgb(p.accent))
                .text_color(rgb(p.on_accent()))
                .hover(move |s| s.bg(rgb(p.accent_hover()))),
            )
    }

    /// Quien se arrastra, junto al puntero.
    fn chip(&self, cx: &App) -> Option<Div> {
        let Some(Mouse::Player { player, at: (x, y), .. }) = self.mouse else {
            return None;
        };
        let origin = self.area.get()?.origin;
        let seat = usize::from(player);
        let place = [f32::from(origin.x) + x + 10., f32::from(origin.y) + y + 10., 36., 36.];
        Some(at(place).child(asiento(seat, 36., &self.stores.tesos(cx)[seat], None)))
    }

    /// Pone el foco donde toca, si ya hay dónde.
    fn settle_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ready = self.editor.is_some() && !self.blind;
        if ready && self.area.get().is_none() {
            return;
        }
        if let Some(id) = self.wanted.take() {
            let focus = if ready { self.handle(&id, cx) } else { self.focus.clone() };
            focus.focus(window, cx);
        }
    }
}

impl Render for SplitEditorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div().absolute().into_any_element();
        }
        if self.activation.is_none() {
            self.activation = Some(cx.observe_window_activation(window, |this, window, cx| {
                // Sin lo guardado todavía no hay nada que ajustar.
                if this.open && window.is_window_active() && (this.editor.is_some() || this.layouts.is_some()) {
                    this.look_at_screens(cx);
                }
            }));
        }
        self.settle_focus(window, cx);
        let p = self.stores.theme_atmosphere.read(cx).palette();
        let idioma = self.stores.idioma(cx);
        let layout = self.layout().filter(|_| !self.blind).cloned();
        let warn = p.warn;
        let body = column()
            .id("split-body")
            .size_full()
            .gap(px(10.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(self.notices.iter().map(|notice| banner(p, notice.clone(), warn)))
            .children(layout.as_ref().map(|layout| self.templates(p, layout, cx)))
            .child(self.canvas_area(p, cx))
            .children(layout.as_ref().map(|layout| self.bar(p, layout, cx)));
        let radius = p.radio(shape::PANEL);
        let window_size = window.viewport_size();
        let panel = column()
            .id("split-window")
            .relative()
            .tab_group()
            .w(window_size.width - px(20.))
            .h(window_size.height - px(20.))
            .gap(px(10.))
            .p(px(16.))
            .rounded(px(radius))
            .border_1()
            .border_color(rgb(p.border))
            .bg(rgb(p.surface))
            .text_color(rgb(p.ink))
            .text_size(px(13.))
            .overflow_hidden()
            .child(super::super::ambiente::panel(p, p.surface, radius))
            .child(self.header(p, idioma))
            .child(sofa::scroll_area(Some((self.scroll.clone(), px(0.)))))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .child(body)
                    .child(scroll_indicator(&self.scroll, p.border)),
            )
            .child(sofa::scroll_area(None))
            .children(self.failure.clone().map(|failure| banner(p, failure, p.danger)))
            .child(self.footer(p, cx));
        let places = self.places.clone();
        div()
            .id("split-editor")
            .track_focus(&self.focus)
            .occlude()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(color_alpha(p.bg, 236))
            .child(sofa::only_from_here())
            .child(
                canvas(move |_, _, _| places.borrow_mut().clear(), |_, _, _, _| {})
                    .absolute()
                    .size_0(),
            )
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| this.mouse_move(ev, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| this.mouse_up(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| this.cancel_mouse(cx)))
            .child(panel)
            .children(self.chip(cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ambientes::Catalogo;

    fn layout(screens: usize, players: u8) -> Layout {
        let monitors: Vec<_> = (0..screens as i32)
            .map(|i| Monitor { id: i.to_string(), x: i * 1920, y: 0, w: 1920, h: 1080, primary: i == 0 })
            .collect();
        Layout::equal(&monitors, players).unwrap()
    }

    fn names() -> Vec<String> {
        (1..=8).map(|i| format!("P{i}")).collect()
    }

    #[::core::prelude::v1::test]
    fn every_zone_can_be_read_in_every_atmosphere() {
        for ambiente in Catalogo::de_fabrica().ambientes {
            for dark in [true, false] {
                let p = ambiente.paleta(dark);
                for player in 0..8 {
                    let seen = contraste(p.ink, zone_fill(&p, player));
                    assert!(
                        seen >= TEXTO,
                        "{} {dark} P{}: {seen}",
                        ambiente.nombre(Idioma::Es),
                        player + 1
                    );
                }
                assert!(
                    contraste(p.on_accent(), p.accent) >= TEXTO,
                    "{} {dark}",
                    ambiente.nombre(Idioma::Es)
                );
            }
        }
    }

    #[::core::prelude::v1::test]
    fn a_taken_player_is_only_offered_what_can_be_done() {
        let texts = |layout: &Layout, choosing| {
            let picks = picks(layout, 0, choosing, &names(), Idioma::Es);
            picks.into_iter().map(|(text, _)| text).collect::<Vec<_>>()
        };
        assert_eq!(texts(&layout(1, 1), Choosing::Action), ["Soltar"]);
        let two = ["Cambiar con P2", "Ponerlo al lado de P2…", "Soltar"];
        assert_eq!(texts(&layout(1, 2), Choosing::Action), two);
        let many = ["Cambiar con…", "Pasar a otra pantalla…", "Ponerlo al lado de…", "Soltar"];
        assert_eq!(texts(&layout(3, 4), Choosing::Action), many);
        assert_eq!(texts(&layout(3, 4), Choosing::Swap), ["P2", "P3", "P4", "Soltar"]);
        let screens = ["Pantalla 2 (1920 × 1080)", "Pantalla 3 (1920 × 1080)", "Soltar"];
        assert_eq!(texts(&layout(3, 4), Choosing::Screen), screens);
        let sides = ["A la derecha", "Arriba", "Abajo", "Soltar"];
        assert_eq!(texts(&layout(1, 2), Choosing::Side(1)), sides);
        // Todo lo que se ofrece cambia algo.
        let layout = layout(3, 8);
        for choosing in [Choosing::Swap, Choosing::Screen, Choosing::Side(3)] {
            for (text, pick) in picks(&layout, 0, choosing, &names(), Idioma::Es) {
                let Pick::Do(drop) = pick else { continue };
                assert!(drop.preview(&layout, 0).is_some(), "{text}");
            }
        }
    }

    #[::core::prelude::v1::test]
    fn a_screen_says_its_number_and_if_it_is_the_main_one() {
        let layout = layout(2, 2);
        let monitors: Vec<_> = layout.monitors().collect();
        assert_eq!(screen_title(0, monitors[0], 400., Idioma::Es), "Pantalla 1 · Principal");
        assert_eq!(screen_title(0, monitors[0], 100., Idioma::Es), "1 · Principal");
        assert_eq!(screen_title(1, monitors[1], 100., Idioma::Es), "Pantalla 2");
        assert_eq!(screen_title(1, monitors[1], 50., Idioma::Es), "2");
    }
}
