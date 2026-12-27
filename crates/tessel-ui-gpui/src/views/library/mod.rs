mod cards;
pub(super) use cards::LongList;
#[cfg(test)]
pub(super) use cards::visible_rows;
use super::sofa::{self, SofaTarget};
use super::theme::{ease, ease_out, mix};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use std::time::Instant;

use gpui_kit::{prelude::FluentBuilder, *};
use serde::{Deserialize, Serialize};

use crate::{
    bridge::{self, BackendCommand},
    idioma::{Idioma, Par, biblioteca as i18n, general},
    state::{AppStores, CardWidth, CollectionStyle, DockState, DockStyle, GameCardModel, GameSource},
    views::{
        color_alpha, optica,
        session_dock::{DockSpace, dock_space},
        theme::{ThemePalette, shape},
    },
};

#[derive(Clone, Debug)]
pub struct DraggedGame {
    /// ID corto usado por las vistas U7 y por el drop del tablero.
    pub id: String,
    pub canonical_id: String,
    pub title: String,
    pub source: GameSource,
    pub source_label: String,
    pub cover_path: Option<PathBuf>,
    /// Juego de muestra: su dibujo no lleva título.
    pub sample: bool,
}

pub struct DraggedCardPreview {
    dragged: DraggedGame,
    offset: Point<Pixels>,
    static_mode: bool,
}

impl DraggedCardPreview {
    pub fn new(dragged: DraggedGame) -> Self {
        Self {
            dragged,
            offset: Point::default(),
            static_mode: false,
        }
    }
}

impl Render for DraggedCardPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let reference = crate::views::u7_data::art_for(&self.dragged.canonical_id);
        let art = crate::views::artwork::cover_for_spec(
            crate::views::artwork::CoverSpec {
                game_id: &self.dragged.canonical_id,
                reference,
                title: (!self.dragged.sample).then_some(&self.dragged.title),
                thumbnail_path: self.dragged.cover_path.as_deref(),
                installed: true,
                radius: 0.0,
                static_mode: true,
                show_cloud_chip: false,
                hover_group: None,
            },
            150.0,
            210.0,
        );

        let preview = div()
            .relative()
            .left(self.offset.x)
            .top(self.offset.y - px(10.))
            .shadow(vec![BoxShadow::new(px(9.), px(12.), rgba(0x0a07165e).into())])
            .w(px(150.0))
            .h(px(210.0))
            .rounded(px(shape::CARD))
            .overflow_hidden()
            .border_3()
            .border_color(rgb(0xF2B632))
            .child(art)
            .child(
                div()
                    .absolute()
                    .top(px(6.0))
                    .left(px(6.0))
                    .child(crate::views::store_logo::store_badge(&self.dragged.source_label)),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(0.0))
                    .left(px(0.0))
                    .right(px(0.0))
                    .px(px(9.0))
                    .py(px(8.0))
                    .bg(rgb(0x211C38))
                    .text_color(rgb(0xFFFFFF))
                    .text_size(px(13.0))
                    .font_weight(FontWeight::BOLD)
                    .truncate()
                    .child(self.dragged.title.clone()),
            );
        let y = self.offset.y;
        if self.static_mode {
            preview.into_any_element()
        } else {
            preview
                .with_animation(
                    "drag-lift",
                    Animation::new(Duration::from_millis(120)).with_easing(ease_out),
                    move |el, t| el.top(y - px(10. * t)).opacity(0.8 + 0.2 * t),
                )
                .into_any_element()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum CollectionKind {
    All,
    Steam,
    Gog,
    Epic,
    BattleNet,
    Local,
}

impl CollectionKind {
    fn all() -> [Self; 6] {
        [
            Self::All,
            Self::Steam,
            Self::Gog,
            Self::Epic,
            Self::BattleNet,
            Self::Local,
        ]
    }

    fn code(self) -> &'static str {
        match self {
            Self::All => "HUB",
            Self::Steam => "STM",
            Self::Gog => "GOG",
            Self::Epic => "EPC",
            Self::BattleNet => "BNET",
            Self::Local => "LOC",
        }
    }

    fn name(self, idioma: Idioma) -> &'static str {
        match self {
            Self::All => i18n::TODOS.get(idioma),
            Self::Steam => "Steam",
            Self::Gog => "GOG",
            Self::Epic => "Epic",
            Self::BattleNet => "Battle.net",
            Self::Local => "Local",
        }
    }

    fn accent(self) -> u32 {
        match self {
            Self::All => 0xD92C54,
            Self::Steam => 0x3E78C9,
            Self::Gog => 0x3AA88A,
            Self::Epic => 0xF2B632,
            Self::BattleNet => 0x6B4FA3,
            Self::Local => 0x7A72A3,
        }
    }

    fn matches(self, game: &GameCardModel) -> bool {
        match self {
            Self::All => true,
            Self::Steam => source_label(&game.source) == "Steam",
            Self::Gog => source_label(&game.source) == "GOG",
            Self::Epic => source_label(&game.source) == "Epic",
            Self::BattleNet => source_label(&game.source) == "Battle.net",
            Self::Local => source_label(&game.source) == "Local",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum LibraryViewMode {
    Fan,
    All,
}

#[derive(Clone)]
struct CollectionEntry {
    id: String,
    title: String,
    store_label: &'static str,
    installed: bool,
    reference: &'static super::u7_data::Game,
    game: Rc<GameCardModel>,
}

impl CollectionEntry {
    fn new(game: &Rc<GameCardModel>) -> Self {
        Self {
            id: game.canonical_id.clone(),
            title: game.title.clone(),
            store_label: source_label(&game.source),
            installed: game.installed,
            reference: super::u7_data::art_for(&game.canonical_id),
            game: Rc::clone(game),
        }
    }

    fn cover_path(&self) -> Option<&Path> {
        let game = &self.game;
        game.thumbnail_path
            .as_deref()
            .or(game.preferred_cover.as_deref())
    }
}

fn collection_entries(
    games: &[Rc<GameCardModel>],
    collection: CollectionKind,
) -> Vec<CollectionEntry> {
    games
        .iter()
        .filter(|game| collection.matches(game))
        .map(CollectionEntry::new)
        .collect()
}

/// Qué enseña la portada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HomeState {
    Decks,
    Results,
    NoResults,
    Filtered,
    Scanning,
    Empty,
}

fn home_state(total: usize, visible: usize, searching: bool, scanning: bool) -> HomeState {
    match (total, visible) {
        (0, _) if scanning => HomeState::Scanning,
        (0, _) => HomeState::Empty,
        (_, 0) if searching => HomeState::NoResults,
        (_, 0) => HomeState::Filtered,
        _ if searching => HomeState::Results,
        _ => HomeState::Decks,
    }
}

fn games_label(count: usize, idioma: Idioma) -> String {
    i18n::conteo_juegos(idioma, count)
}

/// Anchos de los sobres de una fila, en píxeles enteros. Lo que sobra se reparte de a uno: el
/// último termina donde termina el contenido.
fn envelope_widths(available: f32, columns: usize) -> impl Iterator<Item = f32> {
    let total = (available - 12. * (columns - 1) as f32).floor().max(0.) as usize;
    (0..columns).map(move |i| (total / columns + usize::from(i < total % columns)) as f32)
}

/// Suma de horas conocidas, o «Sin registro» si no se conoce ninguna.
fn total_hours_label(entries: &[CollectionEntry], idioma: Idioma) -> String {
    let hours: Vec<f32> = entries.iter().filter_map(|e| e.game.hours_played).collect();
    if hours.is_empty() {
        general::SIN_REGISTRO.get(idioma).to_owned()
    } else {
        format!("{:.0} h", hours.iter().sum::<f32>())
    }
}

#[derive(Clone, Copy)]
struct Zip {
    collection: CollectionKind,
    width: f32,
    x: f32,
    start: Instant,
    progress: f32,
    release: Option<Instant>,
}

/// Una carta elegida con un clic: desde dónde vuela al tablero.
#[derive(Clone)]
pub struct CardChosen {
    pub from: Point<Pixels>,
    pub game: DraggedGame,
}

impl EventEmitter<CardChosen> for LibraryView {}

/// Lo que hay que recordar de la biblioteca para volver a ella.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct LugarBiblioteca {
    coleccion: Option<CollectionKind>,
    todos: bool,
    detalles: bool,
    carta: usize,
    /// La página, el abanico y la tabla.
    desplazados: [(f32, f32); 3],
}

pub struct LibraryView {
    scroll: ScrollHandle,
    /// Dónde empieza la lista larga a la vista, sin contar el desplazamiento.
    list_top: std::rc::Rc<std::cell::Cell<f32>>,
    tear: Option<(CollectionKind, Instant, f32)>,
    zip: Option<Zip>,
    stores: AppStores,
    command_tx: flume::Sender<BackendCommand>,
    open_collection: Option<CollectionKind>,
    view_mode: LibraryViewMode,
    details_mode: bool,
    focused_index: usize,
    /// Arrastre del fondo del abanico: dónde empezó y el desplazamiento que había.
    fan_drag: Option<(Point<Pixels>, Pixels)>,
    pull: f32,
    hovered: Option<String>,
    pressed: Option<String>,
    /// Cartas del abanico, de izquierda a derecha.
    fan_ids: RefCell<Vec<String>>,
    /// La última carta se eligió con teclas o mando.
    pub(super) chosen_by_key: bool,
    motions: std::collections::HashMap<String, cards::Motion>,
    dealing: bool,
    deal_start: Option<Instant>,
    compact: bool,
    narrow: bool,
    fan_scroll: ScrollHandle,
    /// La tabla de una colección, hacia los lados.
    details_scroll: ScrollHandle,
    fan_center: std::cell::Cell<Option<(usize, i32)>>,
    /// Se acaba de volver al sitio de antes: el próximo dibujado no centra la carta.
    fan_restored: std::cell::Cell<bool>,
    tarjeta_action_note: Option<Par>,
}

impl LibraryView {
    pub(super) fn to_top(&self) {
        self.scroll.set_offset(Point::default());
    }

    pub(super) fn lugar(&self) -> LugarBiblioteca {
        LugarBiblioteca {
            coleccion: self.open_collection,
            todos: self.view_mode == LibraryViewMode::All,
            detalles: self.details_mode,
            carta: self.focused_index,
            desplazados: [&self.scroll, &self.fan_scroll, &self.details_scroll].map(|handle| {
                let offset = handle.offset();
                (offset.x.into(), offset.y.into())
            }),
        }
    }

    pub(super) fn volver_a(&mut self, lugar: LugarBiblioteca) {
        self.open_collection = lugar.coleccion;
        self.view_mode = if lugar.todos { LibraryViewMode::All } else { LibraryViewMode::Fan };
        self.details_mode = lugar.detalles;
        self.focused_index = lugar.carta;
        let handles = [&self.scroll, &self.fan_scroll, &self.details_scroll];
        for (handle, (x, y)) in handles.into_iter().zip(lugar.desplazados) {
            handle.set_offset(point(px(x), px(y)));
        }
        self.fan_restored.set(!lugar.todos && !lugar.detalles);
    }

    pub fn new(stores: AppStores, command_tx: flume::Sender<BackendCommand>) -> Self {
        Self {
            stores,
            command_tx,
            open_collection: None,
            scroll: ScrollHandle::new(),
            list_top: Default::default(),
            tear: None,
            zip: None,
            view_mode: LibraryViewMode::Fan,
            details_mode: false,
            focused_index: 0,
            fan_drag: None,
            pull: 0.,
            hovered: None,
            pressed: None,
            fan_ids: RefCell::default(),
            chosen_by_key: false,
            motions: Default::default(),
            dealing: false,
            deal_start: None,
            compact: false,
            narrow: false,
            fan_scroll: ScrollHandle::new(),
            details_scroll: ScrollHandle::new(),
            fan_center: Default::default(),
            fan_restored: Default::default(),
            tarjeta_action_note: None,
        }
    }

    pub fn with_open_collection(mut self, collection_code: &str) -> Self {
        self.dealing = true;
        self.open_collection = match collection_code {
            "all" => Some(CollectionKind::All),
            "steam" => Some(CollectionKind::Steam),
            "gog" => Some(CollectionKind::Gog),
            "epic" => Some(CollectionKind::Epic),
            "battlenet" => Some(CollectionKind::BattleNet),
            "local" => Some(CollectionKind::Local),
            _ => None,
        };
        self
    }

    pub fn with_view_all(mut self, show_all: bool) -> Self {
        self.view_mode = if show_all {
            LibraryViewMode::All
        } else {
            LibraryViewMode::Fan
        };
        self
    }

    pub fn with_details_mode(mut self, details: bool) -> Self {
        self.details_mode = details;
        if details {
            self.view_mode = LibraryViewMode::All;
        }
        self
    }

    fn select_game(&mut self, canonical_id: String, cx: &mut Context<Self>) {
        self.stores.choose_game(canonical_id, cx);
        cx.notify();
    }

    /// Elige una carta y avisa desde dónde vuela, si no estaba ya en el tablero.
    fn choose_card(&mut self, game: &DraggedGame, from: Point<Pixels>, cx: &mut Context<Self>) {
        let on_board = self.stores.session.read(cx).dock.is_open()
            && self.stores.catalog.read(cx).selected_game_id.as_ref() == Some(&game.canonical_id);
        if !on_board {
            cx.emit(CardChosen { from, game: game.clone() });
        }
        self.select_game(game.canonical_id.clone(), cx);
    }

    /// El mando llegó a un control: si es una carta, se levanta como con el ratón encima.
    pub(super) fn sofa_focus(&mut self, id: &ElementId, cx: &mut Context<Self>) {
        let key = id.to_string();
        if let Some(i) = self.fan_ids.borrow().iter().position(|fan| *fan == key) {
            self.focused_index = i;
        }
        let card = ["recent-", "fan-", "grid-", "pack-"]
            .iter()
            .any(|mode| key.starts_with(mode));
        self.hovered = card.then_some(key);
        cx.notify();
    }

    pub(super) fn collection_open(&self) -> bool {
        self.open_collection.is_some()
    }

    /// De una colección a la portada. Falso si ya estaba en ella.
    pub(super) fn close_collection(&mut self, cx: &mut Context<Self>) -> bool {
        if self.open_collection.take().is_none() {
            return false;
        }
        self.scroll.set_offset(Point::default());
        self.dealing = false;
        self.fan_center.set(None);
        self.focused_index = 0;
        self.hovered = None;
        cx.notify();
        true
    }

    fn in_fan(&self, cx: &App) -> bool {
        let style = self.stores.theme_atmosphere.read(cx).dock_style;
        let full = self.stores.session.read(cx).dock == DockState::Completo;
        self.open_collection.is_some()
            && self.view_mode == LibraryViewMode::Fan
            && !(full && style == DockStyle::Lateral)
    }

    /// Del abanico a «Todos». Devuelve si había un abanico a la vista.
    pub(super) fn show_all(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.in_fan(cx) {
            return false;
        }
        self.view_mode = LibraryViewMode::All;
        self.fan_drag = None;
        self.pull = 0.;
        self.scroll.set_offset(Point::default());
        cx.notify();
        true
    }

    /// Mueve el abanico mientras se arrastra su fondo.
    fn drag_fan(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some((origin, scroll)) = self.fan_drag else {
            return;
        };
        let d = at - origin;
        let (x, y) = (f32::from(d.x), f32::from(d.y));
        self.pull = if y > x.abs() { y.clamp(0., 60.) } else { 0. };
        if x.abs() > y.abs() {
            let max = self.fan_scroll.max_offset().x;
            self.fan_scroll
                .set_offset(point((scroll + d.x).clamp(-max, px(0.)), px(0.)));
        }
        cx.notify();
    }

    fn release_fan(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some((origin, _)) = self.fan_drag.take() else {
            return;
        };
        self.pull = 0.;
        let d = at - origin;
        if cards::drag_opens_all(false, d.x.into(), d.y.into()) {
            self.show_all(cx);
        }
        cx.notify();
    }

    fn begin_open(
        &mut self,
        collection: CollectionKind,
        dir: f32,
        cx: &mut Context<Self>,
    ) {
        if self.tear.is_some() {
            return;
        }
        self.pressed = None;
        self.zip = None;
        if self.stores.theme_atmosphere.read(cx).reduce_motion || cx.reduce_motion() {
            self.finish_open(collection, false);
        } else {
            self.tear = Some((collection, Instant::now(), dir));
        }
        cx.notify();
    }

    fn finish_open(&mut self, collection: CollectionKind, deal: bool) {
        self.tear = None;
        self.hovered = None;
        self.open_collection = Some(collection);
        self.focused_index = 0;
        self.fan_center.set(None);
        self.details_mode = false;
        self.view_mode = LibraryViewMode::Fan;
        self.dealing = deal;
        self.deal_start = None;
        self.scroll.set_offset(Point::default());
    }

    fn collection_envelope(
        &self,
        collection: CollectionKind,
        games: &[&GameCardModel],
        width: f32,
        height: f32,
        p: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let idioma = self.stores.idioma(cx);
        let count = games.len();
        let (code, name, accent) = (collection.code(), collection.name(idioma), collection.accent());
        let key = format!("pack-{code}");
        let [_, edge, shade, _, press] = self.motion_for(&key);
        let paper = mix(p.surface, accent, 0.13);
        let tint = p.legible(mix(accent, p.ink, 0.42), paper);
        let tear = self.tear.filter(|(c, _, _)| *c == collection);
        let ms = tear.map_or(0., |(_, start, _)| start.elapsed().as_secs_f32() * 1000.);
        let zip = self.zip.filter(|z| z.collection == collection);
        let pull = if let Some((_, _, dir)) = tear {
            dir * ease_out(ms / 210.)
        } else if let Some(z) = zip {
            z.progress
                * z.release.map_or(1., |start| {
                    1. - ease_out(start.elapsed().as_secs_f32() * 1000. / 220.)
                })
        } else {
            0.
        };
        // Curva interior del sobre: la exterior menos el borde.
        let corner = optica::radio_interior(p.radio(shape::CARD), shape::LINE);
        let handle = div()
            .absolute()
            .top(px(4.))
            .left(px(width / 2. - 26. + (width / 2. - 42.) * pull))
            .w(px(22.))
            .h(px(16.))
            .rounded(px(5.))
            .bg(rgb(0xffffff))
            .border_1()
            .border_color(rgba(0x17132a66))
            .flex()
            .items_center()
            .justify_center()
            .child(div().size(px(8.)).rounded(px(2.)).bg(rgb(accent)));
        let band = div()
            .id(SharedString::from(format!("zip-{code}")))
            .absolute()
            .top_0()
            .w_full()
            .h(px(24.))
            .rounded_t(px(corner))
            .bg(rgb(accent))
            .opacity(1. - ease((ms - 140.) / 100.))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    this.zip = Some(Zip {
                        collection,
                        width,
                        x: ev.position.x.into(),
                        start: Instant::now(),
                        progress: 0.,
                        release: None,
                    });
                    cx.notify();
                }),
            )
            .child(
                div()
                    .absolute()
                    .top(px(9.))
                    .left(px(7.))
                    .right(px(34.))
                    .flex()
                    .justify_between()
                    .children(
                        (0..((width - 41.) / 9.) as usize)
                            .map(|_| div().w(px(4.)).h(px(6.)).bg(rgba(0xffffff99))),
                    ),
            )
            .child(handle)
            .child(
                div()
                    .absolute()
                    .right(px(5.))
                    .top(px(3.))
                    .rounded(px(3.))
                    .px(px(6.))
                    .bg(rgba(0x17132acc))
                    .text_color(rgb(0xffffff))
                    .text_size(px(11.5))
                    .font_weight(FontWeight::BOLD)
                    .child(count.to_string()),
            );
        // Con el logo real, el sobre no repite la sigla ni el nombre de la tienda.
        let logo_only = super::store_logo::has_logo(code);
        let body = div()
            .absolute()
            .inset(px(press * width * 0.015))
            .rounded(px(p.radio(shape::CARD)))
            .overflow_hidden()
            .when(tear.is_none(), |el| el.bg(rgb(paper)))
            .border_2()
            .border_color(rgb(if tear.is_some() || zip.is_some() {
                accent
            } else {
                mix(p.border, accent, edge)
            }))
            .shadow(cards::shadow(shade, p))
            .child(
                div()
                    .absolute()
                    .top(px(22.))
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .rounded_b(px(corner))
                    .bg(rgb(paper))
                    .child(super::artwork::foil(accent, width - 4., height - 26., corner)),
            )
            .child(band)
            .when(tear.is_some(), |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(20.))
                        .h(px(4.))
                        .w_full()
                        .bg(rgb(accent))
                        .flex()
                        .justify_between()
                        .children(
                            (0..(width / 8.) as usize)
                                .map(|_| div().w(px(4.)).h(px(1.)).bg(rgba(0xffffffbf))),
                        ),
                )
            })
            .child(
                div()
                    .absolute()
                    .top(px(34.))
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .when(logo_only, |el| el.child(div().h(px(height * 0.5 - 64.))))
                    .when(!logo_only, |el| {
                        el.child(
                            div()
                                .border_2()
                                .rounded(px(5.))
                                .border_color(color_alpha(accent, 150))
                                .px(px(6.))
                                .text_size(px(11.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(tint))
                                .child(code),
                        )
                        .child(
                            div()
                                .w(px(2.))
                                .h(px(height * 0.5 - 86.))
                                .bg(color_alpha(accent, 68)),
                        )
                    })
                    .child(super::store_logo::store_logo(code, name, tint, 66)),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(13.))
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(3.))
                    .when(!logo_only, |el| {
                        el.child(
                            div()
                                .text_color(rgb(p.ink))
                                .text_size(px(15.))
                                .font_weight(FontWeight::BOLD)
                                .child(name),
                        )
                    })
                    .child(
                        div()
                            .text_color(rgb(p.ink_muted))
                            .text_size(px(12.))
                            .child(games_label(count, idioma)),
                    ),
            );
        let mut wrap = div()
            .id(SharedString::from(key.clone()))
            .sofa()
            .relative()
            .flex_shrink_0()
            .w(px(width))
            .h(px(height))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.zip.is_none() && this.open_collection.is_none() {
                    this.begin_open(collection, 1., cx);
                }
            }));
        if tear.is_some() {
            let mut peek = div()
                .absolute()
                .w_full()
                .top(px(22. - 34. * ease_out((ms - 100.) / 210.)))
                .opacity(ease((ms - 100.) / 65.));
            let w = (width * 0.54).min(height * 0.72);
            let games = &games[..count.min(3)];
            for i in [1, 2, 0] {
                if let Some(game) = games.get(i) {
                    let left = match i {
                        1 => width * 0.03,
                        2 => width * 0.97 - w,
                        _ if games.len() == 2 => width * 0.97 - w,
                        _ => (width - w) * 0.5,
                    };
                    peek = peek.child(
                        div()
                            .absolute()
                            .left(px(left))
                            .top(px(if i == 0 { 0. } else { 14. }))
                            .rounded(px(8.))
                            .overflow_hidden()
                            .border_2()
                            .border_color(rgb(mix(p.surface, p.ink, 0.26)))
                            .child(super::artwork::cover_for_model(
                                game,
                                super::u7_data::art_for(&game.canonical_id),
                                w,
                                w * 1.25,
                                8.,
                                false,
                                !game.installed,
                                None,
                            )),
                    );
                }
            }
            wrap = wrap.child(peek);
        }
        self.interaction(key, wrap.child(body), cx)
    }

    fn render_home(
        &mut self,
        games: &[Rc<GameCardModel>],
        demo: bool,
        viewport: Size<Pixels>,
        dock: DockSpace,
        pack_height: f32,
        palette: &ThemePalette,
        couch_mode: bool,
        static_mode: bool,
        scanning: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let recent: Vec<_> = games.iter().take(5).map(CollectionEntry::new).collect();
        let n = recent.len();
        let vw = f32::from(viewport.width);
        let avail = cards::available(vw, dock.side);
        let recents = cards::recent_row(vw, viewport.height.into(), dock, n);
        let cards::RecentRow { width, step, bare } = recents;
        let total = width + step * (n - 1) as f32;
        let selected = self.stores.catalog.read(cx).selected_game_id.clone();
        let mut row = div()
            .tab_group()
            .relative()
            .w_full()
            .h(px(cards::recent_row_height(width)))
            .mt(px(if bare { 4. } else { 10. }));
        let mut order: Vec<_> = recent
            .into_iter()
            .enumerate()
            .map(|(i, entry)| {
                let active = selected.as_deref() == Some(entry.id.as_str()) && dock.open;
                let hover = self.hovered.as_deref() == Some(&format!("recent-{}", entry.id));
                (i, entry, active, hover)
            })
            .collect();
        order.sort_by_key(|(_, _, active, hover)| (*hover, *active));
        let mut shift = vec![0.; n];
        for (i, e, _, _) in &order {
            let lift = self.motion_for(&format!("recent-{}", e.id))[0];
            if *i > 0 {
                shift[i - 1] -= 4. * lift;
            }
            if i + 1 < n {
                shift[i + 1] += 4. * lift;
            }
        }
        for (i, e, active, _) in order {
            let (tilt, dip, _) = cards::pose(i, n, None);
            // Mientras el mando mueve el foco, el borde ya dice dónde está.
            let focus = couch_mode
                && !sofa::in_use()
                && i == 0
                && (!dock.open || selected.is_none());
            let card = self.card(
                &e,
                "recent",
                i,
                width,
                if focus { 0. } else { tilt },
                active || focus,
                static_mode,
                palette,
                cx,
            );
            row = row.child(
                sofa::in_order(card, i)
                    .absolute()
                    .left(px((avail - total) * 0.5 + i as f32 * step + shift[i]))
                    .top(px(if focus { 0. } else { dip })),
            );
        }
        let cols = (((avail + 12.) / 164.).floor() as usize).clamp(1, 6);
        let mut envelopes = div().w_full().flex().flex_col().gap(px(12.)).mt(px(12.));
        for line in CollectionKind::all().chunks(cols) {
            let mut row = div().w_full().flex().gap(px(12.));
            for (&collection, width) in line.iter().zip(envelope_widths(avail, cols)) {
                let in_pack: Vec<_> = games.iter().map(Rc::as_ref).filter(|g| collection.matches(g)).collect();
                row = row.child(self.collection_envelope(
                    collection,
                    &in_pack,
                    width,
                    pack_height,
                    palette,
                    cx,
                ));
            }
            envelopes = envelopes.child(row);
        }
        let idioma = self.stores.idioma(cx);
        let heading = |s: &'static str| {
            div()
                .text_size(px(17.))
                .line_height(px(20.))
                .font_weight(FontWeight::BOLD)
                .child(s)
        };
        let note = |s: &'static str| {
            div()
                .text_size(px(12.))
                .line_height(px(17.))
                .text_color(rgb(palette.ink_muted))
                .child(s)
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .text_color(rgb(palette.ink))
            .when(!bare, |el| {
                el.child(
                    div()
                        .flex()
                        .gap(px(9.))
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(
                            div()
                                .text_color(rgb(palette.accent_text))
                                .child(i18n::BIBLIOTECAS.get(idioma)),
                        )
                        .child(note("/"))
                        .child(i18n::TODAS.get(idioma)),
                )
                .child(
                    div()
                        .mt(px(7.))
                        .text_size(px(26.))
                        .line_height(px(29.))
                        .font_weight(FontWeight::BOLD)
                        .child(i18n::BIBLIOTECAS.get(idioma)),
                )
                .child(
                    div()
                        .mt(px(3.))
                        .mb(px(18.))
                        .text_size(px(13.))
                        .line_height(px(18.))
                        .child(if scanning {
                            i18n::ESCANEANDO_BIBLIOTECAS.get(idioma)
                        } else if demo {
                            i18n::SUBTITULO_DEMO.get(idioma)
                        } else {
                            i18n::SUBTITULO_REAL.get(idioma)
                        }),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(heading(if demo {
                        i18n::RECIENTES.get(idioma)
                    } else {
                        i18n::TUS_JUEGOS.get(idioma)
                    }))
                    .child(note(if demo {
                        i18n::ULTIMA_SESION_UN_CLIC.get(idioma)
                    } else {
                        i18n::SIN_REGISTRO_RECIENTES.get(idioma)
                    })),
            )
            .child(row)
            .child(
                div()
                    .mt(px(cards::collections_gap(recents, dock.room)))
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(heading(i18n::COLECCIONES.get(idioma)))
                    .when(demo, |el| el.child(
                        div()
                            .border_2()
                            .border_color(rgb(palette.border))
                            .rounded(px(palette.radio(shape::CONTROL)))
                            .bg(rgb(palette.surface))
                            .px(px(14.))
                            .py(px(8.))
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(i18n::NUEVA_COLECCION.get(idioma)),
                    )),
            )
            .child(envelopes)
    }

    /// Aviso centrado para la portada cuando no hay cartas que enseñar.
    fn home_message(
        &self,
        title: &'static str,
        detail: &'static str,
        scan: bool,
        p: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Div {
        let idioma = self.stores.idioma(cx);
        div()
            .w_full()
            .py(px(96.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(p.ink))
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(rgb(p.ink_muted))
                    .child(detail),
            )
            .when(scan, |el| {
                el.child(
                    div()
                        .id("home-scan")
                        .sofa()
                        .role(Role::Button)
                        .aria_label(i18n::ESCANEAR.get(idioma))
                        .mt(px(8.))
                        .px(px(20.))
                        .py(px(10.))
                        .rounded(px(p.radio(shape::CONTROL)))
                        .bg(rgb(p.accent))
                        .text_color(rgb(p.on_accent()))
                        .text_size(px(14.))
                        .font_weight(FontWeight::BOLD)
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.92))
                        .on_click(cx.listener(|this, _, _, cx| {
                            bridge::request_scan(&this.stores.catalog, &this.command_tx, cx);
                        }))
                        .child(i18n::ESCANEAR.get(idioma)),
                )
            })
    }

    fn render_results(
        &self,
        games: &[Rc<GameCardModel>],
        viewport: Size<Pixels>,
        dock: DockSpace,
        static_mode: bool,
        selected_id: Option<&str>,
        p: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Div {
        let idioma = self.stores.idioma(cx);
        let entries = collection_entries(games, CollectionKind::All);
        let count = entries.len();
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .text_size(px(23.))
                    .line_height(px(29.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(p.ink))
                    .child(i18n::conteo_resultados(idioma, count)),
            )
            .child(self.render_games_grid(
                &entries,
                selected_id,
                viewport,
                dock,
                static_mode,
                p,
                cx,
            ))
    }

    fn render_store_tabs(
        &self,
        active_collection: CollectionKind,
        palette: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Div {
        let idioma = self.stores.idioma(cx);
        let mut tabs = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(8.))
            .flex_wrap();

        for tab in CollectionKind::all() {
            let active = tab == active_collection;
            let accent = tab.accent();
            let muted = palette.ink_muted;
            let tab_name = tab.name(idioma);
            tabs = tabs.child(
                div()
                    .id(SharedString::from(format!("collection-tab-{}", tab.code())))
                    .sofa()
                    .h(px(sofa::zona(36.0)))
                    .px(px(if self.compact { 10.0 } else { 14.0 }))
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .rounded(px(palette.radio(shape::CONTROL)))
                    .border_2()
                    .border_color(rgb(if active { accent } else { palette.border }))
                    .bg(rgb(if active {
                        mix(palette.surface, accent, 0.26)
                    } else {
                        palette.surface
                    }))
                    .cursor_pointer()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if active { palette.ink } else { muted }))
                    .when(!active, |el| el.hover(move |s| s.border_color(rgb(muted))))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.open_collection = Some(tab);
                        this.fan_center.set(None);
                        this.dealing = false;
                        this.focused_index = 0;
                        cx.notify();
                    }))
                    .tooltip(move |_, cx| super::theme::hint(tab_name, cx))
                    .child(div().size(px(9.0)).rounded(px(3.0)).bg(rgb(accent)))
                    .child(if self.narrow { tab.code() } else { tab_name }),
            );
        }
        tabs
    }

    fn tabs(
        &self,
        options: [(&'static str, &'static str); 2],
        second: bool,
        mode: bool,
        to_all: bool,
        p: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Div {
        let instant = self.stores.theme_atmosphere.read(cx).reduce_motion || cx.reduce_motion();
        let height = 32.;
        let mut group = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .p(px(3.))
            .gap(px(4.))
            .rounded(px(p.radio(shape::CONTROL)))
            .bg(rgb(p.surface))
            .border_2()
            .border_color(rgb(p.border));
        for (i, (id, label)) in options.into_iter().enumerate() {
            let active = (i == 1) == second;
            let element = div()
                .id(id)
                .sofa()
                .flex_shrink_0()
                .whitespace_nowrap()
                .px(px(if self.narrow {
                    7.
                } else if mode {
                    12.
                } else {
                    16.
                }))
                .rounded(px(optica::radio_interior(p.radio(shape::CONTROL), 3. + shape::LINE)))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(px(if mode { 12. } else { 13. }))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(if active { p.on_accent() } else { p.ink_muted }))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if mode {
                        this.view_mode = if i == 0 {
                            LibraryViewMode::Fan
                        } else {
                            LibraryViewMode::All
                        };
                        if i == 0 {
                            this.details_mode = false;
                            this.fan_center.set(None);
                        }
                    } else {
                        this.details_mode = i == 1;
                        if to_all {
                            this.view_mode = LibraryViewMode::All;
                        }
                    }
                    cx.notify();
                }));
            group = group.child(super::theme::buttons::Button {
                element,
                id,
                selected: active,
                instant,
                height,
                colors: (p.surface, p.surface_2, p.accent),
                border: false,
            });
        }
        group
    }

    fn render_view_segmented(
        &self,
        palette: &ThemePalette,
        switch_to_all_on_click: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let idioma = self.stores.idioma(cx);
        self.tabs(
            [
                ("collection-view-games", i18n::JUEGOS.get(idioma)),
                ("collection-view-details", i18n::DETALLES.get(idioma)),
            ],
            self.details_mode,
            false,
            switch_to_all_on_click,
            palette,
            cx,
        )
    }

    fn render_fan_stage(
        &self,
        entries: &[CollectionEntry],
        selected_id: Option<&str>,
        viewport: Size<Pixels>,
        dock: DockSpace,
        static_mode: bool,
        original_layout: bool,
        palette: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let visible: Vec<&CollectionEntry> = entries.iter().take(7).collect();
        let n = visible.len();
        self.fan_ids
            .replace(visible.iter().map(|entry| format!("fan-{}", entry.id)).collect());
        if n == 0 {
            let idioma = self.stores.idioma(cx);
            return div()
                .id("fan-stage-empty")
                .w_full()
                .py(px(48.0))
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(palette.ink_muted))
                .child(i18n::SIN_JUEGOS_COLECCION.get(idioma));
        }

        let focused = self.focused_index.min(n - 1);
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let available = (cards::available(vw, dock.side) - 36.).max(100.);
        let decks = self.stores.theme_atmosphere.read(cx).deck_view;
        let width = if dock.squeezes() {
            (vw * 0.14).min(vh * 0.27).clamp(164., 254.)
        } else {
            (vw * 0.16).min(vh * 0.29).clamp(172., 282.)
        };
        // Con el tablero abajo, el abanico se achica para seguir a la vista.
        let width = if dock.bottom > 0. {
            width.min(((vh - dock.bottom - 317.) / 1.25 + 14.).max(120.))
        } else {
            width
        };
        let step = cards::fan_step(width, available, n, decks);
        let total = width + step * (n - 1) as f32;
        let h = ((width - 14.) * 1.25).round() + 61.;
        let mut canvas = div()
            .tab_group()
            .relative()
            .flex_shrink_0()
            .w(px(total + 36.))
            .h(px(h + 72.));
        let mut order: Vec<_> = (0..n).collect();
        order.sort_by_key(|&i| {
            let hover = self.hovered.as_deref() == Some(&format!("fan-{}", visible[i].id));
            (
                hover,
                selected_id == Some(visible[i].id.as_str()),
                cards::pose(i, n, Some(focused)).2,
            )
        });
        let lift = |i: usize| self.motion_for(&format!("fan-{}", visible[i].id))[0];
        for i in order {
            let entry = visible[i];
            let (angle, y, _) = if decks {
                cards::pose(i, n, Some(focused))
            } else {
                (0., 0., 0)
            };
            let left = if i > 0 { lift(i - 1) } else { 0. };
            let right = if i + 1 < n { lift(i + 1) } else { 0. };
            let x = 18. + i as f32 * step + if decks { 6. * (left - right) } else { 0. };
            let selected = selected_id == Some(entry.id.as_str())
                || (selected_id.is_none() && decks && i == focused && entry.installed);
            let target = 32. + y;
            let card = self
                .card(
                    entry,
                    "fan",
                    i,
                    width,
                    angle,
                    selected,
                    static_mode,
                    palette,
                    cx,
                );
            let card = sofa::in_order(card, i).absolute().left(px(x)).top(px(target));
            if static_mode || !self.dealing {
                canvas = canvas.child(card);
            } else {
                canvas = canvas.child(
                    card.with_animation(
                        SharedString::from(format!("deal-{}", entry.id)),
                        Animation::new(Duration::from_millis(300 + 26 * i as u64))
                            .with_easing(move |t| cards::deal_progress(i, t)),
                        move |el, t| el.opacity(t).top(px(target + 20. * (1. - t))),
                    ),
                );
            }
        }

        let center = (focused, available.round() as i32);
        let restored = self.fan_restored.take();
        if self.fan_center.replace(Some(center)) != Some(center) && !restored {
            let scroll = self.fan_scroll.clone();
            let offset = (step * focused as f32 + width / 2. - available / 2.)
                .clamp(0., (total - available).max(0.));
            cx.defer(move |_| scroll.set_offset(point(px(-offset), px(0.))));
        }
        div()
            .id("fan-stage")
            .relative()
            .top(px(self.pull))
            .overflow_x_scroll()
            .track_scroll(&self.fan_scroll)
            .w_full()
            .when(dock.bottom <= 0., |el| {
                el.min_h(px(
                    (vh * if original_layout { 0.48 } else { 0.36 }).clamp(290.0, 480.0)
                ))
            })
            .flex()
            .items_center()
            .when(total <= available + 0.01, |el| el.justify_center())
            .pt(px(if original_layout { 20.0 } else { 8.0 }))
            .pb(px(if original_layout { 14.0 } else { 6.0 }))
            .child(canvas)
    }

    fn render_games_grid(
        &self,
        entries: &[CollectionEntry],
        selected_id: Option<&str>,
        viewport: Size<Pixels>,
        dock: DockSpace,
        static_mode: bool,
        palette: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Div {
        let vw = f32::from(viewport.width);
        let avail_w = cards::available(vw, dock.side);
        let gap = cards::GRID_GAP;
        let (cols, width) =
            cards::grid_columns(avail_w, self.stores.theme_atmosphere.read(cx).card_width);
        let step = cards::grid_card_height(width) + gap;
        let view = f32::from(viewport.height);
        let rows = entries.len().div_ceil(cols);
        let list = self.long_list(rows, step, view);
        let drawn = list.rows_to_draw(cols);
        // Las filas que no se dibujan dejan su hueco: la lista mide y se desplaza igual.
        let mut grid = div()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(gap))
            .pt(px(drawn.start as f32 * step))
            .pb(px((rows - drawn.end) as f32 * step))
            .child(list.watch(drawn.clone()));
        if entries.is_empty() {
            let idioma = self.stores.idioma(cx);
            grid = grid.child(
                div()
                    .py(px(48.))
                    .text_center()
                    .text_color(rgb(palette.ink_muted))
                    .child(i18n::SIN_JUEGOS_COLECCION.get(idioma)),
            );
        }
        for chunk in entries.chunks(cols).skip(drawn.start).take(drawn.len()) {
            let mut row = div().w_full().flex().gap(px(gap));
            for entry in chunk {
                let selected = selected_id == Some(entry.id.as_str());
                row = row.child(self.card(
                    entry,
                    "grid",
                    0,
                    width,
                    0.,
                    selected,
                    static_mode,
                    palette,
                    cx,
                ));
            }
            grid = grid.child(row);
        }
        grid
    }

    fn render_details_table(
        &self,
        entries: &[CollectionEntry],
        viewport: Size<Pixels>,
        is_loading_list: bool,
        static_mode: bool,
        palette: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Div {
        let idioma = self.stores.idioma(cx);
        let skel_color = super::artwork::skeleton_color_for_palette(palette);
        let total = entries.len();
        let installed = entries.iter().filter(|e| e.installed).count();
        let total_hours = total_hours_label(entries, idioma);
        let max_players = entries
            .iter()
            .filter_map(|e| e.game.max_players())
            .max()
            .map_or_else(|| general::SIN_VERIFICAR.get(idioma).to_owned(), |max| max.to_string());

        let stat_chip = |value: String, label: &'static str| {
            div()
                .flex()
                .items_baseline()
                .gap(px(6.0))
                .px(px(12.0))
                .py(px(7.0))
                .rounded(px(palette.radio(shape::CONTROL)))
                .bg(rgb(palette.surface))
                .border_2()
                .border_color(rgb(palette.border))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(palette.ink))
                        .child(value),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(rgb(palette.ink_muted))
                        .child(label),
                )
        };

        let stats = if is_loading_list {
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap(px(8.0))
                .children((0..4usize).map(|idx| {
                    div()
                        .px(px(12.0))
                        .py(px(9.0))
                        .rounded(px(palette.radio(shape::CONTROL)))
                        .bg(rgb(palette.surface))
                        .border_2()
                        .border_color(rgb(palette.border))
                        .child(super::artwork::skeleton_block(
                            format!("details-stat-skel-{idx}"),
                            78.0 + (idx as f32 * 10.0),
                            12.0,
                            6.0,
                            skel_color,
                            static_mode,
                        ))
                }))
        } else {
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap(px(8.0))
                .child(stat_chip(total.to_string(), i18n::STAT_JUEGOS.get(idioma)))
                .child(stat_chip(installed.to_string(), i18n::STAT_INSTALADOS.get(idioma)))
                .child(stat_chip(total_hours, i18n::HORAS_ACUMULADAS.get(idioma)))
                .child(stat_chip(max_players, i18n::JUGADORES_MAX.get(idioma)))
        };

        let mut table = div()
            .w_full()
            .flex()
            .flex_col()
            .rounded(px(palette.radio(shape::CARD)))
            .overflow_hidden()
            .border_2()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.surface))
            .child(super::ambiente::panel(*palette, palette.surface, palette.radio(shape::CARD)));

        table = table.child(
            div()
                .w_full()
                .px(px(14.0))
                .py(px(10.0))
                .flex()
                .items_center()
                .gap(px(10.0))
                .bg(rgb(palette.surface_2))
                .border_b_1()
                .border_color(rgb(palette.border))
                .text_color(rgb(palette.ink_muted))
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(div().flex_1().min_w(px(180.0)).child(i18n::COL_JUEGO.get(idioma)))
                .child(div().w(px(110.0)).child(i18n::COL_TIENDA.get(idioma)))
                .child(div().w(px(110.0)).child(i18n::COL_ESTADO.get(idioma)))
                .child(div().w(px(80.0)).child(i18n::COL_HORAS.get(idioma)))
                .child(div().w(px(90.0)).child(i18n::COL_JUGADORES.get(idioma)))
                .child(div().w(px(106.0)).child(i18n::COL_ACCION.get(idioma))),
        );

        if is_loading_list {
            let skeleton_rows = 5usize;
            for idx in 0..skeleton_rows {
                let title_frac = match idx % 3 {
                    0 => 0.62,
                    1 => 0.48,
                    _ => 0.74,
                };
                let mut row = div()
                    .w_full()
                    .px(px(14.0))
                    .py(px(9.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .bg(rgb(palette.surface))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(180.0))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(super::artwork::skeleton_block(
                                format!("details-thumb-skel-{idx}"),
                                28.0,
                                35.0,
                                5.0,
                                skel_color,
                                static_mode,
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap(px(5.0))
                                    .child(super::artwork::skeleton_bar_rel(
                                        format!("details-title-skel-{idx}"),
                                        title_frac,
                                        11.0,
                                        skel_color,
                                        static_mode,
                                    ))
                                    .child(super::artwork::skeleton_bar_rel(
                                        format!("details-sub-skel-{idx}"),
                                        (title_frac - 0.18).max(0.28),
                                        8.0,
                                        skel_color,
                                        static_mode,
                                    )),
                            ),
                    )
                    .child(div().w(px(110.0)).child(super::artwork::skeleton_block(
                        format!("details-store-skel-{idx}"),
                        62.0,
                        10.0,
                        5.0,
                        skel_color,
                        static_mode,
                    )))
                    .child(div().w(px(110.0)).child(super::artwork::skeleton_block(
                        format!("details-status-skel-{idx}"),
                        72.0,
                        20.0,
                        10.0,
                        skel_color,
                        static_mode,
                    )))
                    .child(div().w(px(80.0)).child(super::artwork::skeleton_block(
                        format!("details-hours-skel-{idx}"),
                        40.0,
                        10.0,
                        5.0,
                        skel_color,
                        static_mode,
                    )))
                    .child(div().w(px(90.0)).child(super::artwork::skeleton_block(
                        format!("details-players-skel-{idx}"),
                        46.0,
                        10.0,
                        5.0,
                        skel_color,
                        static_mode,
                    )))
                    .child(super::artwork::skeleton_block(
                        format!("details-act-skel-{idx}"),
                        106.0,
                        30.0,
                        6.0,
                        skel_color,
                        static_mode,
                    ));

                if idx + 1 < skeleton_rows {
                    row = row.border_b_1().border_color(rgb(palette.border));
                }
                table = table.child(row);
            }

            return div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(stats)
                .child(
                    div()
                        .id("loading-details")
                        .overflow_x_scroll()
                        .w_full()
                        .child(table.min_w(px(760.))),
                );
        }

        // La miniatura de 35, el aire de arriba y abajo y la línea que separa las filas.
        const ROW: f32 = 35. + 2. * 8. + 1.;
        let last_idx = entries.len().saturating_sub(1);
        let view = f32::from(viewport.height);
        let long = self.long_list(entries.len(), ROW, view);
        let drawn = long.rows_to_draw(1);
        let mut list = div()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .pt(px(drawn.start as f32 * ROW))
            .pb(px((entries.len() - drawn.end) as f32 * ROW))
            .child(long.watch(drawn.clone()));
        for (idx, entry) in entries.iter().enumerate().skip(drawn.start).take(drawn.len()) {
            let id = entry.id.clone();
            let id_btn = entry.id.clone();
            let title = entry.title.clone();
            let store = entry.store_label;
            let hours = entry.game.hours_label(idioma);
            let players = entry.game.players_label(idioma);
            let status_badge: Div = if entry.installed {
                div()
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded_full()
                    .bg(color_alpha(palette.ok, 30))
                    .border_1()
                    .border_color(color_alpha(palette.ok, 95))
                    .text_color(rgb(palette.ok))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(i18n::INSTALADO.get(idioma))
            } else {
                super::artwork::cloud_chip(idioma)
            };
            let cover_path = entry.cover_path();
            let row_group = SharedString::from(format!("details-row-hover-{id}"));
            let thumb = super::artwork::cover_for_spec(
                super::artwork::CoverSpec {
                    game_id: &entry.id,
                    reference: entry.reference,
                    title: None,
                    thumbnail_path: cover_path,
                    installed: entry.installed,
                    radius: 5.0,
                    static_mode,
                    show_cloud_chip: false,
                    hover_group: Some(row_group.clone()),
                },
                28.0,
                35.0,
            );
            let hover_bg = palette.surface_2;
            let mut row = div()
                .id(SharedString::from(format!("collection-game-row-{id}")))
                .group(row_group)
                .w_full()
                .flex_shrink_0()
                .h(px(if idx < last_idx { ROW } else { ROW - 1. }))
                .px(px(14.0))
                .py(px(8.0))
                .flex()
                .items_center()
                .gap(px(10.0))
                .bg(rgb(palette.surface))
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(hover_bg)))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.select_game(id.clone(), cx);
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(180.0))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(thumb)
                        .child(
                            div()
                                .flex_1()
                                .truncate()
                                .text_color(rgb(palette.ink))
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(title),
                        ),
                )
                .child(
                    div()
                        .w(px(110.0))
                        .text_color(rgb(palette.ink_muted))
                        .text_size(px(12.0))
                        .child(store),
                )
                .child(div().w(px(110.0)).flex().items_center().child(status_badge))
                .child(
                    div()
                        .w(px(80.0))
                        .text_color(rgb(palette.ink_muted))
                        .text_size(px(12.0))
                        .child(hours),
                )
                .child(
                    div()
                        .w(px(90.0))
                        .text_color(rgb(palette.ink_muted))
                        .text_size(px(12.0))
                        .child(players),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("collection-row-pick-{id_btn}")))
                        .sofa()
                        .w(px(106.0))
                        .h(px(sofa::zona(32.0)))
                        .px(px(10.0))
                        .rounded(px(palette.radio(shape::CHIP)))
                        .bg(rgb(palette.surface_2))
                        .border_2()
                        .border_color(rgb(palette.border))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(rgb(palette.ink))
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .hover({
                            let border = palette.ink_muted;
                            move |s| s.border_color(rgb(border))
                        })
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            this.select_game(id_btn.clone(), cx);
                        }))
                        .child(i18n::AL_TABLERO.get(idioma)),
                );

            if idx < last_idx {
                row = row.border_b_1().border_color(rgb(palette.border));
            }
            list = list.child(row);
        }
        table = table.child(list);

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(stats)
            .child(
                div()
                    .id("scroll-details")
                    .overflow_x_scroll()
                    .track_scroll(&self.details_scroll)
                    .w_full()
                    .child(sofa::side_area(Some(self.details_scroll.clone())))
                    .child(table.min_w(px(760.)))
                    .child(sofa::side_area(None)),
            )
    }

    fn render_breadcrumb(
        &self,
        collection: CollectionKind,
        palette: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Div {
        let idioma = self.stores.idioma(cx);
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_size(px(12.0))
            .line_height(px(16.0))
            .font_weight(FontWeight::SEMIBOLD)
            .child(
                div()
                    .id("collection-crumb-home")
                    .sofa()
                    .py(px(sofa::margen(16.)))
                    .my(px(-sofa::margen(16.)))
                    .cursor_pointer()
                    .text_color(rgb(palette.accent_text))
                    .on_click(cx.listener(|this, _event, _window, cx| {
                        this.close_collection(cx);
                    }))
                    .child(i18n::BIBLIOTECAS.get(idioma)),
            )
            .child(div().text_color(rgb(palette.ink_muted)).child("/"))
            .child(div().text_color(rgb(palette.ink)).child(collection.name(idioma)))
    }

    fn render_back_button(&self, palette: &ThemePalette, cx: &mut Context<Self>) -> Stateful<Div> {
        let idioma = self.stores.idioma(cx);
        let back_label = i18n::VER_BIBLIOTECAS.get(idioma);
        let hover_border = palette.ink_muted;
        let hover_ink = palette.ink;
        div()
            .id("collection-back")
            .sofa()
            .h(px(sofa::zona(38.0)))
            .px(px(12.0))
            .rounded(px(palette.radio(shape::CONTROL)))
            .bg(rgb(palette.surface))
            .border_2()
            .border_color(rgb(palette.border))
            .flex()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .text_color(rgb(palette.ink_muted))
            .text_size(px(13.0))
            .font_weight(FontWeight::SEMIBOLD)
            .hover(move |s| s.border_color(rgb(hover_border)).text_color(rgb(hover_ink)))
            .on_click(cx.listener(|this, _event, _window, cx| {
                this.close_collection(cx);
            }))
            .child(super::artwork::line_icon(
                r#"<path d="M15 18l-6-6 6-6"/>"#,
                palette.ink_muted,
                14,
            ))
            .justify_center()
            .flex_shrink_0()
            .tooltip(move |_, cx| super::theme::hint(back_label, cx))
            .when(!self.narrow, |el| el.child(back_label))
    }

    fn render_fan_controls(
        &self,
        total: usize,
        palette: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Div {
        let idioma = self.stores.idioma(cx);
        let ver_todos = i18n::VER_TODOS.get(idioma);
        let instant = self.stores.theme_atmosphere.read(cx).reduce_motion || cx.reduce_motion();
        let arrow_btn = |id: &'static str, path: &'static str| {
            div()
                .id(id)
                .sofa()
                .size(px(sofa::zona(36.0)))
                .rounded(px(palette.radio(shape::CONTROL)))
                .bg(rgb(palette.surface))
                .border_2()
                .border_color(rgb(palette.border))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(super::artwork::line_icon(path, palette.ink_muted, 16))
        };

        let fan_count = total.clamp(1, 7);
        let button = |id, element| super::theme::buttons::Button {
            id,
            element,
            selected: false,
            instant,
            height: 36.,
            colors: (palette.border, palette.ink_muted, palette.accent),
            border: true,
        };
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .id("fan-pull-hint")
                    .py(px(sofa::margen(20.)))
                    .my(px(-sofa::margen(20.)))
                    .cursor_pointer()
                    .text_size(px(12.0))
                    .text_color(rgb(palette.ink_muted))
                    .mr(px(4.0))
                    .on_click(cx.listener(|this, _event, _window, cx| {
                        this.show_all(cx);
                    }))
                    .when(!self.narrow, |el| {
                        el.child(i18n::ARRASTRA_PARA_VER_TODOS.get(idioma))
                    }),
            )
            .child(button(
                "fan-down-btn",
                arrow_btn("fan-down-btn", r#"<path d="M6 7l6 6 6-6M6 13l6 6 6-6"/>"#)
                    .tooltip(move |_, cx| super::theme::hint(ver_todos, cx))
                    .on_click(cx.listener(|this, _event, _window, cx| {
                        this.show_all(cx);
                    })),
            ))
            .child(button(
                "fan-prev-btn",
                arrow_btn("fan-prev-btn", r#"<path d="M15 18l-6-6 6-6"/>"#).on_click(cx.listener(
                    move |this, _event, _window, cx| {
                        this.focused_index = (this.focused_index + fan_count - 1) % fan_count;
                        cx.notify();
                    },
                )),
            ))
            .child(button(
                "fan-next-btn",
                arrow_btn("fan-next-btn", r#"<path d="M9 18l6-6-6-6"/>"#).on_click(cx.listener(
                    move |this, _event, _window, cx| {
                        this.focused_index = (this.focused_index + 1) % fan_count;
                        cx.notify();
                    },
                )),
            ))
    }

    fn render_collection(
        &mut self,
        games: &[Rc<GameCardModel>],
        collection: CollectionKind,
        style: CollectionStyle,
        viewport: Size<Pixels>,
        dock: DockSpace,
        is_loading_list: bool,
        static_mode: bool,
        selected_id: Option<&str>,
        palette: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Div {
        let entries = collection_entries(games, collection);
        match style {
            CollectionStyle::Original => self.render_collection_original(
                &entries,
                collection,
                viewport,
                dock,
                is_loading_list,
                static_mode,
                selected_id,
                palette,
                cx,
            ),
            CollectionStyle::Tarjeta => self.render_collection_tarjeta(
                &entries,
                collection,
                viewport,
                dock,
                is_loading_list,
                static_mode,
                selected_id,
                palette,
                cx,
            ),
        }
    }

    /// Estilo A — ORIGINAL: fiel 1:1 al prototipo U7 (abanico + Ver todos con pestañas de tienda y Juegos/Detalles).
    fn render_collection_original(
        &mut self,
        entries: &[CollectionEntry],
        collection: CollectionKind,
        viewport: Size<Pixels>,
        dock: DockSpace,
        is_loading_list: bool,
        static_mode: bool,
        selected_id: Option<&str>,
        palette: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Div {
        let idioma = self.stores.idioma(cx);
        let is_fan = self.view_mode == LibraryViewMode::Fan && !dock.grid_only;
        let hover_border = palette.ink_muted;

        let mut header_row = div()
            .w_full()
            .mt(px(8.0))
            .flex()
            .items_start()
            .justify_between()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .child(self.render_back_button(palette, cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(26.0))
                                    .line_height(px(28.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(palette.ink))
                                    .child(collection.name(idioma)),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .line_height(px(18.0))
                                    .text_color(rgb(palette.ink_muted))
                                    .child(i18n::ELIGE_O_ARRASTRA_AL_TABLERO.get(idioma)),
                            ),
                    ),
            );

        if is_fan {
            header_row = header_row.child(
                div()
                    .id("collection-toggle-all")
                    .sofa()
                    .h(px(sofa::zona(38.0)))
                    .px(px(16.0))
                    .rounded(px(palette.radio(shape::CONTROL)))
                    .bg(rgb(palette.surface))
                    .border_2()
                    .border_color(rgb(palette.border))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(palette.ink))
                    .hover(move |s| s.border_color(rgb(hover_border)))
                    .on_click(cx.listener(|this, _event, _window, cx| {
                        this.show_all(cx);
                    }))
                    .child(i18n::VER_TODOS.get(idioma)),
            );
        }

        let mut root = div()
            .w_full()
            .flex()
            .flex_col()
            .child(self.render_breadcrumb(collection, palette, cx))
            .child(header_row);

        if is_fan {
            root = root
                .child(
                    div()
                        .w_full()
                        .mt(px(14.0))
                        .flex()
                        .items_center()
                        .justify_end()
                        .child(self.render_fan_controls(entries.len(), palette, cx)),
                )
                .child(self.render_fan_stage(
                    entries,
                    selected_id,
                    viewport,
                    dock,
                    static_mode,
                    true,
                    palette,
                    cx,
                ));
        } else {
            let body = if self.details_mode {
                self.render_details_table(
                    entries,
                    viewport,
                    is_loading_list,
                    static_mode,
                    palette,
                    cx,
                )
            } else {
                self.render_games_grid(
                    entries,
                    selected_id,
                    viewport,
                    dock,
                    static_mode,
                    palette,
                    cx,
                )
            };
            root = root
                .child(
                    div()
                        .mt(px(12.0))
                        .child(self.render_store_tabs(collection, palette, cx)),
                )
                .child(
                    div()
                        .mt(px(14.0))
                        .mb(px(16.0))
                        .flex()
                        .items_center()
                        .child(self.render_view_segmented(palette, false, cx)),
                )
                .child(body);
        }

        root
    }

    /// Estilo B — TARJETA: variante "sobre rasgado" con cabecera de paquete abierto,
    /// abanico, Juegos/Detalles con tabla completa, estado "Falta algo" y acciones rápidas.
    fn render_collection_tarjeta(
        &mut self,
        entries: &[CollectionEntry],
        collection: CollectionKind,
        viewport: Size<Pixels>,
        dock: DockSpace,
        is_loading_list: bool,
        static_mode: bool,
        selected_id: Option<&str>,
        palette: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Div {
        let idioma = self.stores.idioma(cx);
        let game_count = entries.len();
        let accent = collection.accent();
        let is_fan = self.view_mode == LibraryViewMode::Fan && !dock.grid_only;

        let mode_toggle = self.tabs(
            [
                ("collection-mode-fan", i18n::ABANICO.get(idioma)),
                ("collection-mode-all", i18n::VER_TODOS.get(idioma)),
            ],
            !is_fan,
            true,
            false,
            palette,
            cx,
        );
        let torn_header_inner = div()
            .relative()
            .w_full()
            .h(px(84.0))
            .rounded_t(px(palette.radio(shape::CARD)))
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(super::artwork::torn_pack_header_art(
                        accent,
                        palette.surface,
                        palette.bg,
                    )),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .pb(px(18.0))
                    .px(px(if self.narrow { 8. } else { 18. }))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .flex_1()
                            .min_w(px(0.))
                            .child(self.render_back_button(palette, cx))
                            .child(
                                div()
                                    .when(self.narrow, |el| el.hidden())
                                    .px(px(7.0))
                                    .py(px(3.0))
                                    .rounded(px(5.0))
                                    .bg(color_alpha(accent, 52))
                                    .border_2()
                                    .border_color(color_alpha(accent, 140))
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(palette.ink))
                                    .child(collection.code()),
                            )
                            .child(
                                div()
                                    .min_w(px(0.))
                                    .truncate()
                                    .text_size(px(if self.narrow { 15. } else { 20. }))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(palette.ink))
                                    .child(collection.name(idioma)),
                            )
                            .child(
                                div()
                                    .when(self.compact, |el| el.hidden())
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded_full()
                                    .bg(rgba(0x0E111699))
                                    .border_1()
                                    .border_color(rgba(0xFFFFFF24))
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0xE2E8F0))
                                    .child(i18n::SOBRE_RASGADO.get(idioma)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .when(self.narrow, |el| el.hidden())
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(palette.ink_muted))
                                    .child(games_label(game_count, idioma)),
                            )
                            .child(mode_toggle),
                    ),
            );

        let pack_header = torn_header_inner;
        let sub_bar = div()
            .when(self.narrow, |el| el.flex_col())
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .child(
                div()
                    .when(!self.narrow, |e| e.flex_1())
                    .when(self.narrow, |e| e.w_full())
                    .child(self.render_store_tabs(collection, palette, cx)),
            )
            .child(self.render_view_segmented(palette, true, cx));

        let body = if is_fan {
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(rgb(palette.ink_muted))
                                .child(i18n::ELIGE_O_ARRASTRA_AL_TABLERO.get(idioma)),
                        )
                        .child(self.render_fan_controls(game_count, palette, cx)),
                )
                .child(self.render_fan_stage(
                    entries,
                    selected_id,
                    viewport,
                    dock,
                    static_mode,
                    false,
                    palette,
                    cx,
                ))
                .child(
                    div().w_full().flex().justify_center().child(
                        div()
                            .id("collection-fan-view-all")
                            .sofa()
                            .px(px(20.0))
                            .py(px(10.0))
                            .rounded(px(palette.radio(shape::CONTROL)))
                            .bg(rgb(palette.accent))
                            .text_color(rgb(palette.on_accent()))
                            .text_size(px(13.0))
                            .font_weight(FontWeight::BOLD)
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.92))
                            .on_click(cx.listener(|this, _event, _window, cx| {
                                this.show_all(cx);
                            }))
                            .child(i18n::ver_todos_con_conteo(idioma, game_count)),
                    ),
                )
                .children(self.missing_actions(palette, cx))
        } else if self.details_mode {
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(self.render_details_table(
                    entries,
                    viewport,
                    is_loading_list,
                    static_mode,
                    palette,
                    cx,
                ))
                .children(self.missing_actions(palette, cx))
        } else {
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(self.render_games_grid(
                    entries,
                    selected_id,
                    viewport,
                    dock,
                    static_mode,
                    palette,
                    cx,
                ))
                .children(self.missing_actions(palette, cx))
        };

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(self.render_breadcrumb(collection, palette, cx))
            .child(pack_header)
            .child(sub_bar)
            .child(body)
    }

    /// Acciones de muestra: todavía no hacen nada real.
    fn missing_actions(&self, palette: &ThemePalette, cx: &mut Context<Self>) -> Option<Div> {
        if !self.stores.catalog.read(cx).demo {
            return None;
        }
        let idioma = self.stores.idioma(cx);
        let note = self
            .tarjeta_action_note
            .unwrap_or(i18n::REVISA_ANTES_DE_JUGAR)
            .get(idioma);
        let hover_ink = palette.ink;

        let actions = [
            (
                "tarjeta-act-split",
                i18n::VISTA_DIVIDIDA.get(idioma),
                i18n::VISTA_DIVIDIDA_DESC,
            ),
            (
                "tarjeta-act-profiles",
                i18n::PERFILES.get(idioma),
                i18n::PERFIL_ACTIVO_PREDETERMINADO,
            ),
            (
                "tarjeta-act-repeat",
                i18n::REPETIR_ULTIMA.get(idioma),
                i18n::REPETIR_ULTIMA_DESC,
            ),
            (
                "tarjeta-act-changes",
                i18n::QUE_CAMBIO.get(idioma),
                i18n::SIN_CAMBIOS_COLECCION,
            ),
        ];

        Some(div()
            .w_full()
            .px(px(16.0))
            .py(px(13.0))
            .rounded(px(palette.radio(shape::CARD)))
            .bg(rgb(palette.surface))
            .border_2()
            .border_color(rgb(palette.border))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .flex_col().min_w(px(0.)).flex_1()
                    .gap(px(3.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .child(div().size(px(8.0)).rounded_full().bg(rgb(palette.danger)))
                            .child(
                                div()
                                    .text_color(rgb(palette.ink))
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(i18n::FALTA_ALGO.get(idioma)),
                            ),
                    )
                    .child(
                        div()
                            .text_color(rgb(palette.ink_muted))
                            .text_size(px(12.0))
                            .truncate().child(note),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .flex_shrink_0()
                    .children(actions.into_iter().map(|(id, label, feedback)| {
                        let mark=match id{
                            "tarjeta-act-split"=>r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M12 4v16"/>"#,
                            "tarjeta-act-profiles"=>r#"<circle cx="12" cy="8" r="4"/><path d="M4 21a8 7 0 0 1 16 0"/>"#,
                            "tarjeta-act-repeat"=>r#"<path d="M4 11a8 8 0 1 1 2 7M4 5v6h6"/>"#,
                            _=>r#"<circle cx="12" cy="12" r="9"/><path d="M9 9a3 3 0 1 1 4 3l-1 2M12 17v.2"/>"#
                        };
                        let element=div()
                            .id(id)
                            .sofa()
                            .h(px(sofa::zona(32.0)))
                            .px(px(11.0))
                            .rounded(px(palette.radio(shape::CHIP)))
                            .bg(rgb(palette.surface_2))
                            .border_2()
                            .border_color(rgb(palette.border))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(rgb(palette.ink_muted))
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .hover(move |s| s.text_color(rgb(hover_ink)))
                            .on_click(cx.listener(move |this, _event, _window, cx| {
                                this.tarjeta_action_note = Some(feedback);
                                cx.notify();
                            }))
                            .tooltip(move|_,cx|super::theme::hint(label,cx))
                            .when(!self.compact,|el|el.child(label))
                            .when(self.compact,|el|{
                                el.size(px(32.)).p_0().child(super::artwork::line_icon(mark,palette.ink_muted,18))
                            });
                        super::theme::buttons::Button {
                            id,element,instant:self.stores.theme_atmosphere.read(cx).reduce_motion||cx.reduce_motion(),
                            selected:false,height:32.,colors:(palette.border,palette.ink_muted,palette.accent),border:true,
                        }
                    })),
            ))
    }
}

impl Render for LibraryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (palette, idioma, couch_mode, collection_style, static_mode) = {
            let theme = self.stores.theme_atmosphere.read(cx);
            (
                theme.palette(),
                theme.idioma,
                theme.couch_mode,
                theme.collection_style,
                theme.reduce_motion || cx.reduce_motion(),
            )
        };

        if let Some((collection, start, _)) = self.tear {
            if static_mode || start.elapsed() >= Duration::from_millis(440) {
                self.finish_open(collection, !static_mode);
            } else {
                window.request_animation_frame();
            }
        }
        if let Some(release) = self.zip.and_then(|z| z.release) {
            if static_mode || release.elapsed() >= Duration::from_millis(220) {
                self.zip = None;
            } else {
                window.request_animation_frame();
            }
        }
        let pads = self.stores.session.read(cx).connected_pads();
        let (games, total, searching, demo, selected_id, is_scanning) = {
            let catalog = self.stores.catalog.read(cx);
            let games: Vec<Rc<GameCardModel>> =
                catalog.visible_games(pads).into_iter().cloned().map(Rc::new).collect();
            (
                games,
                catalog.games.len(),
                !catalog.search_query.trim().is_empty(),
                catalog.demo,
                catalog.selected_game_id.clone(),
                catalog.is_scanning,
            )
        };

        let viewport = window.viewport_size();
        let dock = dock_space(&self.stores, viewport, cx);
        let available = cards::available(viewport.width.into(), dock.side);
        self.compact = available < 940.;
        self.narrow = available < 680.;
        if self.dealing
            && (static_mode
                || self.deal_start.get_or_insert_with(Instant::now).elapsed()
                    >= Duration::from_millis(560))
        {
            self.dealing = false;
        }
        for key in self.hovered.iter().chain(self.pressed.iter()) {
            self.motions.entry(key.clone()).or_insert_with(|| {
                let mut m = cards::Motion::default();
                m.tick(false, false, false, true, window);
                m
            });
        }
        self.motions.retain(|key, m| {
            let hover = self.hovered.as_ref() == Some(key)
                && self.fan_drag.is_none()
                && !cx.has_active_drag();
            let press = self.pressed.as_ref() == Some(key);
            m.tick(
                hover,
                press,
                key.starts_with("recent-"),
                static_mode,
                window,
            );
            hover || press || m.values.iter().any(|v| *v > 0.)
        });
        let content: Div = match self.open_collection {
            Some(collection) => self.render_collection(
                &games,
                collection,
                collection_style,
                viewport,
                dock,
                is_scanning,
                static_mode,
                selected_id.as_deref().filter(|_| dock.open),
                &palette,
                cx,
            ),
            None => match home_state(total, games.len(), searching, is_scanning) {
                HomeState::Decks => self.render_home(
                    &games,
                    demo,
                    viewport,
                    dock,
                    (f32::from(viewport.height) * 0.33).clamp(250., 330.),
                    &palette,
                    couch_mode,
                    static_mode,
                    is_scanning,
                    cx,
                ),
                HomeState::Results => self.render_results(
                    &games,
                    viewport,
                    dock,
                    static_mode,
                    selected_id.as_deref().filter(|_| dock.open),
                    &palette,
                    cx,
                ),
                HomeState::NoResults => self.home_message(
                    i18n::SIN_RESULTADOS_TITULO.get(idioma),
                    i18n::SIN_RESULTADOS_DESC.get(idioma),
                    false,
                    &palette,
                    cx,
                ),
                HomeState::Filtered => self.home_message(
                    i18n::SIN_JUEGOS_FILTROS_TITULO.get(idioma),
                    i18n::SIN_JUEGOS_FILTROS_DESC.get(idioma),
                    false,
                    &palette,
                    cx,
                ),
                HomeState::Scanning => self.home_message(
                    i18n::ESCANEANDO_BIBLIOTECAS.get(idioma),
                    i18n::ESCANEANDO_DESC.get(idioma),
                    false,
                    &palette,
                    cx,
                ),
                HomeState::Empty => self.home_message(
                    i18n::AUN_NO_HAY_JUEGOS_TITULO.get(idioma),
                    i18n::AUN_NO_HAY_JUEGOS_DESC.get(idioma),
                    true,
                    &palette,
                    cx,
                ),
            },
        };

        // Sin fondo sólido opaco para dejar pasar el ambiente visual de `overlays::render_atmosphere_backdrop`.
        div()
            .id("library-view")
            .track_scroll(&self.scroll)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _window, cx| {
                    // Una carta pulsada se arrastra al tablero: aquí solo cuenta el fondo.
                    if this.pressed.is_none() && this.in_fan(cx) {
                        this.fan_drag = Some((ev.position, this.fan_scroll.offset().x));
                        cx.notify();
                    }
                }),
            )
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, cx| {
                let d = ev.delta.pixel_delta(px(20.));
                if cards::wheel_opens_all(d.x.into(), d.y.into()) && this.show_all(cx) {
                    cx.stop_propagation();
                }
            }))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if this.fan_drag.is_some() {
                    if ev.dragging() {
                        this.drag_fan(ev.position, cx);
                    } else {
                        // Se soltó fuera de la ventana.
                        this.fan_drag = None;
                        this.pull = 0.;
                        cx.notify();
                    }
                }
                if let Some(z) = this.zip.as_mut().filter(|z| z.release.is_none()) {
                    let dx = (f32::from(ev.position.x) - z.x).clamp(-150., 150.);
                    z.progress = (dx / (z.width * 0.5 - 50.).max(36.)).clamp(-1., 1.);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseUpEvent, _, cx| {
                    if let Some(z) = this.zip.as_mut().filter(|z| z.release.is_none()) {
                        let dx = (f32::from(ev.position.x) - z.x).clamp(-150., 150.);
                        if dx.abs() < 4.
                            || z.progress.abs() > 0.55
                            || dx.abs() / ((z.start.elapsed().as_secs_f32() * 1000.).max(1.)) > 0.45
                        {
                            let c = z.collection;
                            this.begin_open(c, if dx < 0. { -1. } else { 1. }, cx);
                        } else {
                            z.release = Some(Instant::now());
                            cx.notify();
                        }
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseUpEvent, _, cx| {
                    this.release_fan(ev.position, cx);
                    // La carta apretada pudo quedar fuera de las filas dibujadas y no enterarse.
                    if this.pressed.take().is_some() {
                        cx.notify();
                    }
                    if let Some(z) = &mut this.zip {
                        z.release = Some(Instant::now());
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseUpEvent, _, cx| {
                    this.release_fan(ev.position, cx);
                    if this.pressed.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .w_full()
            .h_full()
            .overflow_y_scroll()
            .px(px(24.0))
            .pt(px(18.0))
            .pb(px(18.0 + dock.bottom - dock.clip))
            .child(sofa::scroll_area(Some((self.scroll.clone(), px(dock.bottom - dock.clip)))))
            .child(content)
            .child(sofa::scroll_area(None))
    }
}

fn source_label(source: &GameSource) -> &'static str {
    let value = format!("{source:?}").to_ascii_lowercase();

    if value.contains("steam") {
        "Steam"
    } else if value.contains("epic") {
        "Epic"
    } else if value.contains("gog") {
        "GOG"
    } else if value.contains("battle") || value.contains("net") {
        "Battle.net"
    } else {
        "Local"
    }
}

#[cfg(test)]
fn rows_for_games(game_count: usize) -> usize {
    game_count.div_ceil(5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn home_follows_the_library_the_search_and_the_scan() {
        for (total, visible, searching, scanning, expected) in [
            (0, 0, false, true, HomeState::Scanning),
            (0, 0, true, false, HomeState::Empty),
            (3, 0, true, false, HomeState::NoResults),
            (3, 0, false, false, HomeState::Filtered),
            (3, 2, true, true, HomeState::Results),
            (3, 3, false, false, HomeState::Decks),
        ] {
            assert_eq!(home_state(total, visible, searching, scanning), expected);
        }
    }

    #[::core::prelude::v1::test]
    fn collection_set_has_exactly_six_envelopes() {
        let collections = CollectionKind::all();
        let codes: Vec<&str> = collections
            .iter()
            .map(|collection| collection.code())
            .collect();

        assert_eq!(collections.len(), 6);
        // Cada sobre es una colección distinta: ninguna sale dos veces.
        for (i, collection) in collections.iter().enumerate() {
            assert!(!collections[..i].contains(collection));
        }
        assert_eq!(codes, vec!["HUB", "STM", "GOG", "EPC", "BNET", "LOC"]);
    }

    #[::core::prelude::v1::test]
    fn the_envelopes_end_where_the_content_ends() {
        for (available, columns) in [(1168., 6), (1168.5, 6), (728., 4), (500., 3), (152., 1), (1808., 6)] {
            let widths: Vec<_> = envelope_widths(available, columns).collect();
            assert_eq!(widths.len(), columns);
            let end = widths.iter().sum::<f32>() + 12. * (columns - 1) as f32;
            assert_eq!(end, f32::floor(available), "{available}");
            assert!(widths.iter().all(|w| w.fract() == 0. && widths[0] - w <= 1.));
        }
        // Con todas en una fila no queda ninguna columna vacía.
        assert_eq!(envelope_widths(1168., 6).count(), CollectionKind::all().len());
        assert_eq!(
            [
                games_label(0, Idioma::Es),
                games_label(1, Idioma::Es),
                games_label(9999, Idioma::Es)
            ],
            ["0 juegos", "1 juego", "9999 juegos"]
        );
    }

    #[::core::prelude::v1::test]
    fn the_code_of_every_envelope_can_be_read_in_every_atmosphere() {
        use crate::ambientes::{Catalogo, contraste::{TEXTO, contraste}};
        for atmosphere in Catalogo::de_fabrica().ambientes {
            for dark in atmosphere.variantes() {
                let p = atmosphere.paleta(dark);
                for collection in CollectionKind::all() {
                    let paper = mix(p.surface, collection.accent(), 0.13);
                    let tint = p.legible(mix(collection.accent(), p.ink, 0.42), paper);
                    let found = contraste(tint, paper);
                    assert!(
                        found >= TEXTO,
                        "{} {dark} {collection:?}: {found}",
                        atmosphere.nombre(Idioma::Es)
                    );
                }
            }
        }
    }

    #[::core::prelude::v1::test]
    fn row_chunking_handles_empty_and_partial_rows() {
        assert_eq!(rows_for_games(0), 0);
        assert_eq!(rows_for_games(1), 1);
        assert_eq!(rows_for_games(7), 2);
        assert_eq!(rows_for_games(1000), 200);
    }

    #[::core::prelude::v1::test]
    fn collections_only_contain_catalog_games() {
        assert!(collection_entries(&[], CollectionKind::All).is_empty());

        let games = crate::state::CatalogStore::with_samples(Idioma::Es).games;
        let mut games: Vec<_> = games.into_iter().map(Rc::new).collect();
        let titles: Vec<_> = collection_entries(&games, CollectionKind::Gog)
            .into_iter()
            .map(|entry| entry.title)
            .collect();
        assert_eq!(titles, ["Cyberpunk 2077", "The Witcher 3"]);

        let entries = collection_entries(&games, CollectionKind::Gog);
        assert_eq!(total_hours_label(&entries, Idioma::Es), "220 h");
        games.iter_mut().for_each(|game| Rc::make_mut(game).hours_played = None);
        let entries = collection_entries(&games, CollectionKind::Gog);
        assert_eq!(total_hours_label(&entries, Idioma::Es), "Sin registro");
    }
}
