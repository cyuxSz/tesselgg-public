//! Medidas y reparto del tablero. Todo es cálculo puro: aquí no se dibuja nada.

use crate::state::{DockState, DockStyle};

use super::motion::{DOCK_RAIL_WIDTH, DOCK_WIDTH};

const NAV_WIDTH: f32 = 64.0;
const TOPBAR_HEIGHT: f32 = 56.0;
/// Separación de la bandeja y del libro con el borde de la ventana.
const MARGIN: f32 = 14.0;
/// Alto que necesitan los recientes para verse enteros sobre el tablero.
const RECENTS_HEIGHT: f32 = 224.0;
/// Asa, título, botones y espacios del libro pequeño.
const BOOK_CONTROLS: f32 = 140.0;
/// Más allá de este recorrido, arrastrar el asa cambia de nivel.
const GRIP_THRESHOLD: f32 = 24.0;
/// Espacio entre las secciones del tablero completo.
pub const GAP: f32 = 20.0;
/// Ancho de cada columna de opciones cuando todo cabe en una fila.
pub const OPTIONS_WIDTH: f32 = 214.0;
/// Con menos ancho, el juego o dos asientos grandes a la par saldrían cortados.
const SECTION_MIN: f32 = 300.0;
const GAME_WIDTH: f32 = 326.0;
/// Espacio entre asientos.
pub const SEAT_GAP: f32 = 8.0;

/// Posición dentro de la zona de contenido, sin el riel ni la barra superior.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Panel {
    pub fn lerp(self, to: Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self {
            x: mix(self.x, to.x),
            y: mix(self.y, to.y),
            w: mix(self.w, to.w),
            h: mix(self.h, to.h),
        }
    }
}

/// Lo que el tablero le quita a la biblioteca.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DockSpace {
    pub open: bool,
    /// Ancho ocupado a la derecha.
    pub side: f32,
    /// Alto tapado abajo: el contenido deja ese hueco al final.
    pub bottom: f32,
    /// Parte de `bottom` donde la biblioteca termina en seco: tras la curva de la mesa completa
    /// no debe asomar nada cortado.
    pub clip: f32,
    /// Alto libre sobre un tablero que ocupa abajo todo el ancho: ahí caben los recientes.
    pub room: Option<f32>,
    /// Sin ancho para el abanico: se muestra «Ver todos».
    pub grid_only: bool,
}

impl DockSpace {
    pub fn new(style: DockStyle, state: DockState, area: (f32, f32), players: usize) -> Self {
        let mut space = Self {
            open: state.is_open(),
            side: 0.0,
            bottom: 0.0,
            clip: 0.0,
            room: None,
            grid_only: false,
        };
        if !state.is_open() {
            return space;
        }
        let full = state == DockState::Completo;
        if style == DockStyle::Lateral {
            space.side = panel(style, full, area, players).w;
            space.grid_only = full;
        } else {
            // El libro completo tapa todo a propósito; debajo queda como en pequeño.
            let full = full && style != DockStyle::Libro;
            let top = panel(style, full, area, players).y - 12.0;
            space.bottom = area.1 - top;
            space.room = full.then_some(top);
            if full && style == DockStyle::Mesa {
                space.clip = space.bottom - 12.0;
            }
        }
        space
    }

    pub fn squeezes(self) -> bool {
        self.side > 300.0
    }
}

pub fn content_area(viewport_width: f32, viewport_height: f32) -> (f32, f32) {
    (
        (viewport_width - NAV_WIDTH).max(1.0),
        (viewport_height - TOPBAR_HEIGHT).max(1.0),
    )
}

pub fn panel(style: DockStyle, full: bool, (aw, ah): (f32, f32), players: usize) -> Panel {
    // Deja a la vista la fila de recientes; en ventanas bajas cede alto y se desplaza por dentro.
    let full_height = (ah * 0.46)
        .clamp(300.0, 410.0)
        .min((ah - RECENTS_HEIGHT).max(180.0))
        .min((ah - 48.0).max(1.0));
    let (w, h, margin) = match (style, full) {
        (DockStyle::Mesa, false) => (344.0, 246.0, 0.0),
        (DockStyle::Mesa, true) => (aw, full_height, 0.0),
        (DockStyle::Bandeja, false) => ((aw - 32.0).min(880.0), 98.0, MARGIN),
        (DockStyle::Bandeja, true) => (aw - 32.0, full_height - MARGIN, MARGIN),
        (DockStyle::Lateral, false) => (DOCK_RAIL_WIDTH, ah, 0.0),
        (DockStyle::Lateral, true) => (side_width(aw), ah, 0.0),
        (DockStyle::Libro, false) => {
            let around = BOOK_CONTROLS + book_seats_height(players);
            let cover = (ah - 2.0 * MARGIN - around).clamp(60.0, 180.0);
            (236.0, cover + around, MARGIN)
        }
        (DockStyle::Libro, true) => {
            let w = (aw - 48.0).min(1040.0);
            let wanted = if players == 1 { solo_book_height(w) } else { 660.0 };
            let h = (ah - 32.0).min(wanted);
            return Panel {
                x: (aw - w) / 2.0,
                y: (ah - h) / 2.0,
                w,
                h,
            };
        }
    };
    let (w, h) = (w.clamp(1.0, aw), h.clamp(1.0, ah));
    let x = match (style, full) {
        (DockStyle::Lateral, _) => aw - w,
        (DockStyle::Libro, _) => (aw - w - MARGIN).max(0.0),
        _ => (aw - w) / 2.0,
    };
    Panel {
        x,
        y: (ah - h - margin).max(0.0),
        w,
        h,
    }
}

/// Lateral completo: 600 px si caben 540 de biblioteca; si no, se reparte el ancho.
fn side_width(area_width: f32) -> f32 {
    let wanted = if area_width >= 1000.0 {
        (area_width - 540.0).clamp(460.0, DOCK_WIDTH)
    } else {
        (area_width - 300.0).clamp(300.0, 460.0)
    };
    wanted.min(area_width * 0.6)
}

/// Centro y ancho de la carátula en un tablero: ahí termina el vuelo de una carta elegida.
/// En coordenadas de la zona de contenido.
pub fn cover_spot(style: DockStyle, full: bool, panel: Panel, players: usize) -> (f32, f32, f32) {
    let (x, y, w) = if full {
        let s = sections(style, panel.w);
        let left = (panel.w - s.inner) / 2.0;
        let page = style == DockStyle::Libro && s.arrangement == Arrangement::Pages;
        let w = match style {
            DockStyle::Mesa | DockStyle::Bandeja => 124.0,
            DockStyle::Libro if page => book_page_cover(s.game),
            _ => (s.game * 0.34).clamp(96.0, 176.0),
        };
        let x = left + if page { s.game / 2.0 } else { w / 2.0 };
        (x, 28.0 + w * 0.625, w)
    } else {
        match style {
            DockStyle::Mesa => (panel.w / 2.0, 81.0, 94.0),
            DockStyle::Bandeja => (40.0, 52.0, 52.0),
            DockStyle::Lateral => (54.0, 74.0, 84.0),
            DockStyle::Libro => {
                let h = book_cover_from(panel, players);
                (panel.w / 2.0, 22.0 + h / 2.0, h / 1.25)
            }
        }
    };
    (panel.x + x, panel.y + y, w)
}

/// Ancho de la carátula en la página del juego del libro completo.
pub fn book_page_cover(game_width: f32) -> f32 {
    (game_width * 0.6).clamp(120.0, 210.0)
}

/// Alto del libro completo con un solo jugador: la carátula, los datos y los botones, sin aire de más.
fn solo_book_height(panel_width: f32) -> f32 {
    let s = sections(DockStyle::Libro, panel_width);
    if s.arrangement != Arrangement::Pages {
        return 640.0;
    }
    // En páginas angostas el título y los datos ocupan más líneas.
    let wraps = if s.game < 300.0 { 60.0 } else { 0.0 };
    book_page_cover(s.game) * 1.25 + 292.0 + wraps
}

/// Alto de los avatares del libro pequeño: una fila hasta 4 y dos de 5 a 8.
fn book_seats_height(players: usize) -> f32 {
    if players > 4 { 60.0 } else { 36.0 }
}

/// Alto de la carátula del libro pequeño, según el panel que ya se calculó.
pub fn book_cover_from(panel: Panel, players: usize) -> f32 {
    panel.h - BOOK_CONTROLS - book_seats_height(players)
}

/// Los dos grupos de avatares del tablero pequeño, a cada lado de la carátula.
pub fn seat_groups(players: usize) -> [Vec<usize>; 2] {
    let players = players.clamp(1, 8);
    let half = if players > 4 { players.div_ceil(2) } else { 2 }.min(players);
    [(0..half).collect(), (half..players).collect()]
}

/// Columnas de asientos del tablero completo: grandes hasta 4, compactos de 5 a 8.
pub fn seat_columns(players: usize) -> usize {
    match players {
        0 | 1 => 1,
        2..=4 => 2,
        _ => 4,
    }
}

/// Columnas según el ancho: los asientos grandes van uno por fila si dos saldrían cortados.
pub fn seat_columns_in(width: f32, players: usize) -> usize {
    if players <= 4 && width < SECTION_MIN {
        1
    } else {
        seat_columns(players)
    }
}

/// Medidas de un asiento del tablero completo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeatLook {
    pub avatar: f32,
    /// Relleno a los lados.
    pub pad: f32,
    pub gap: f32,
}

pub fn seat_look(players: usize) -> SeatLook {
    let (avatar, pad, gap) = match players {
        0 | 1 => (72.0, 16.0, 16.0),
        2..=4 => (46.0, 8.0, 8.0),
        _ => (32.0, 4.0, 3.0),
    };
    SeatLook { avatar, pad, gap }
}

/// Avatares de la barra superior y cuántos más hay.
pub fn topbar_seats(players: usize) -> (usize, usize) {
    if players > 5 {
        (4, players - 4)
    } else {
        (players, 0)
    }
}

pub fn split_grid_for_players(player_count: usize) -> (usize, usize) {
    match player_count.clamp(1, 8) {
        1 => (1, 1),
        2 => (2, 1),
        3 | 4 => (2, 2),
        5 | 6 => (3, 2),
        _ => (4, 2),
    }
}

/// Columnas que ocupa cada pantalla; la última llena el hueco que sobre.
pub fn split_spans(player_count: usize) -> Vec<usize> {
    let players = player_count.clamp(1, 8);
    let (cols, rows) = split_grid_for_players(players);
    let mut spans = vec![1; players];
    spans[players - 1] += cols * rows - players;
    spans
}

/// Cómo se reparten las secciones del tablero completo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrangement {
    /// Todo en una fila.
    Row,
    /// Dos columnas.
    Pair,
    /// Una debajo de otra, con las opciones a la par si caben.
    Stack,
    /// Dos páginas.
    Pages,
}

pub fn arrangement(style: DockStyle, inner_width: f32) -> Arrangement {
    let row = 2.0 * SECTION_MIN + 2.0 * OPTIONS_WIDTH + 3.0 * GAP;
    let pair = 2.0 * SECTION_MIN + GAP;
    match style {
        DockStyle::Libro if inner_width >= 560.0 => Arrangement::Pages,
        DockStyle::Mesa | DockStyle::Bandeja if inner_width >= row => Arrangement::Row,
        DockStyle::Mesa | DockStyle::Bandeja if inner_width >= pair => Arrangement::Pair,
        _ => Arrangement::Stack,
    }
}

/// Margen a los lados del tablero completo. La curva de la mesa se come las esquinas.
pub fn side_padding(style: DockStyle) -> f32 {
    match style {
        DockStyle::Mesa => 60.0,
        DockStyle::Lateral => 16.0,
        DockStyle::Bandeja | DockStyle::Libro => 24.0,
    }
}

/// Alto de la curva de la mesa completa.
pub const TABLE_CURVE: f32 = 44.0;
/// Alto del asa, por encima del contenido.
pub const GRIP_HEIGHT: f32 = 22.0;
/// Aire entre la curva y las esquinas del contenido.
const CURVE_GAP: f32 = 16.0;

/// Espacio sobre el contenido del tablero completo. En la mesa, el borde es media elipse que baja
/// hacia los lados: las esquinas quedan separadas de ella.
pub fn top_padding(style: DockStyle, panel_width: f32, inner: f32) -> f32 {
    const LEAST: f32 = 6.0;
    if style != DockStyle::Mesa || panel_width <= 0.0 {
        return LEAST;
    }
    let corner = (inner / panel_width).clamp(0.0, 1.0);
    let edge = TABLE_CURVE * (1.0 - (1.0 - corner * corner).sqrt());
    (edge + CURVE_GAP - GRIP_HEIGHT).max(LEAST)
}

/// Reparto y anchos del tablero completo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sections {
    pub arrangement: Arrangement,
    /// Ancho del contenido, sin los márgenes.
    pub inner: f32,
    pub game: f32,
    pub seats: f32,
}

pub fn sections(style: DockStyle, panel_width: f32) -> Sections {
    let inner = (panel_width - 2.0 * side_padding(style) - 4.0).min(1500.0);
    let arrangement = arrangement(style, inner);
    let (game, seats) = match arrangement {
        Arrangement::Row => {
            let both = inner - 2.0 * OPTIONS_WIDTH - 3.0 * GAP;
            let game = (both - SECTION_MIN).min(GAME_WIDTH);
            (game, both - game)
        }
        Arrangement::Pair => ((inner - GAP) / 2.0, (inner - GAP) / 2.0),
        Arrangement::Stack => (inner, inner),
        Arrangement::Pages => {
            // 41 px son del lomo.
            let game = ((inner - 41.0) * 0.4).floor();
            (game, inner - 41.0 - game)
        }
    };
    Sections {
        arrangement,
        inner,
        game,
        seats,
    }
}

/// Estado al soltar el asa. Un toque sin recorrido alterna entre pequeño y completo.
pub fn grip_target(state: DockState, style: DockStyle, dx: f32, dy: f32) -> DockState {
    // El lateral crece hacia la izquierda; los demás, hacia arriba.
    let travel = if style == DockStyle::Lateral { dx } else { dy };
    if travel < -GRIP_THRESHOLD {
        state.raise()
    } else if travel > GRIP_THRESHOLD {
        state.lower()
    } else if state == DockState::Completo {
        DockState::Pequeno
    } else {
        DockState::Completo
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREAS: [(f32, f32); 5] = [
        (576.0, 424.0),
        (736.0, 544.0),
        (960.0, 712.0),
        (1216.0, 744.0),
        (1856.0, 1024.0),
    ];

    #[test]
    fn every_style_and_size_fits_the_window() {
        for area in AREAS {
            for style in DockStyle::ALL {
                for full in [false, true] {
                    for players in 1..=8 {
                        let p = panel(style, full, area, players);
                        let what = format!("{style:?} {full} {area:?} {players}: {p:?}");
                        assert!(p.x >= 0.0 && p.y >= 0.0, "{what}");
                        assert!(p.x + p.w <= area.0 + 0.01 && p.y + p.h <= area.1 + 0.01, "{what}");
                        assert!(p.w >= DOCK_RAIL_WIDTH && p.h >= 98.0, "{what}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_corners_of_the_content_stay_away_from_the_curve() {
        for (width, _) in AREAS {
            let inner = sections(DockStyle::Mesa, width).inner;
            let top = GRIP_HEIGHT + top_padding(DockStyle::Mesa, width, inner);
            // Altura de la elipse sobre la esquina del contenido.
            let from_center = inner / 2.0 / (width / 2.0);
            let edge = TABLE_CURVE - TABLE_CURVE * (1.0 - from_center * from_center).sqrt();
            assert!(top - edge >= 15.9, "{width}: {top} {edge}");
            assert!(top < 50.0, "{width}: {top}");
        }
        assert_eq!(top_padding(DockStyle::Bandeja, 900.0, 850.0), 6.0);
        // Una ventana de 1280 conserva todo en una fila.
        assert_eq!(sections(DockStyle::Mesa, 1216.0).arrangement, Arrangement::Row);
    }

    #[test]
    fn the_library_keeps_room_in_every_style() {
        for area in AREAS {
            for state in [DockState::Pequeno, DockState::Completo] {
                for style in DockStyle::ALL {
                    let space = DockSpace::new(style, state, area, 8);
                    let p = panel(style, state == DockState::Completo, area, 8);
                    assert!(space.open);
                    if style == DockStyle::Lateral {
                        assert_eq!((space.side, space.bottom), (p.w, 0.0));
                        assert!(area.0 - space.side >= 230.0, "{area:?}");
                    } else {
                        assert_eq!(space.side, 0.0);
                        if style != DockStyle::Libro {
                            assert!(space.bottom >= area.1 - p.y && p.y >= 48.0, "{area:?}");
                        }
                    }
                }
            }
        }
        for style in DockStyle::ALL {
            let closed = DockSpace::new(style, DockState::Cerrado, AREAS[3], 8);
            assert_eq!((closed.open, closed.side, closed.bottom), (false, 0.0, 0.0));
        }
    }

    #[test]
    fn nothing_peeks_behind_the_curve_of_the_full_table() {
        for area in AREAS {
            let mesa = DockSpace::new(DockStyle::Mesa, DockState::Completo, area, 4);
            let top = panel(DockStyle::Mesa, true, area, 4).y;
            assert!((area.1 - mesa.clip - top).abs() < 0.01, "{area:?}");
            for (style, state) in [
                (DockStyle::Mesa, DockState::Pequeno),
                (DockStyle::Bandeja, DockState::Completo),
                (DockStyle::Libro, DockState::Completo),
            ] {
                assert_eq!(DockSpace::new(style, state, area, 4).clip, 0.0);
            }
        }
    }

    #[test]
    fn a_chosen_card_lands_inside_the_board() {
        for area in AREAS {
            for style in DockStyle::ALL {
                for full in [false, true] {
                    let p = panel(style, full, area, 1);
                    let (x, y, w) = cover_spot(style, full, p, 1);
                    let what = format!("{style:?} {full} {area:?}: {x} {y} {w}");
                    assert!(x - w / 2.0 >= p.x && x + w / 2.0 <= p.x + p.w, "{what}");
                    assert!(y >= p.y && y <= p.y + p.h && w > 0.0, "{what}");
                }
            }
        }
    }

    #[test]
    fn the_book_fits_its_content_with_one_player() {
        let area = AREAS[4];
        let solo = panel(DockStyle::Libro, true, area, 1);
        let group = panel(DockStyle::Libro, true, area, 4);
        assert!(solo.h < group.h && solo.h > 480.0, "{solo:?}");
        assert_eq!((solo.w, group.h), (group.w, 660.0));
        // Sigue centrado.
        assert!((solo.y * 2.0 + solo.h - area.1).abs() < 0.01);
    }

    #[test]
    fn only_the_full_side_board_replaces_the_fan() {
        for style in DockStyle::ALL {
            for state in [DockState::Cerrado, DockState::Pequeno, DockState::Completo] {
                let expected = style == DockStyle::Lateral && state == DockState::Completo;
                assert_eq!(DockSpace::new(style, state, AREAS[3], 1).grid_only, expected);
            }
        }
    }

    #[test]
    fn the_table_leaves_the_recent_games_in_sight() {
        let p = panel(DockStyle::Mesa, true, content_area(1280.0, 800.0), 8);
        assert!(p.y >= 380.0, "{p:?}");
        let p = panel(DockStyle::Mesa, true, content_area(640.0, 480.0), 8);
        assert!(p.y >= RECENTS_HEIGHT && p.h >= 180.0, "{p:?}");
    }

    #[test]
    fn the_device_of_every_seat_fits_at_any_width() {
        // «Teclado», el icono, el relleno y el borde, medidos con la fuente de la app.
        let device = |players: usize| if players > 4 { 50.0 } else { 74.0 };
        for viewport_width in (640..=1920).step_by(4) {
            let area = content_area(viewport_width as f32, 800.0);
            for style in DockStyle::ALL {
                for players in 1..=8 {
                    let s = sections(style, panel(style, true, area, players).w);
                    let columns = seat_columns_in(s.seats, players) as f32;
                    let seat = (s.seats - (columns - 1.0) * SEAT_GAP) / columns;
                    let look = seat_look(players);
                    // De 5 a 8 el avatar va encima; hasta 4, al lado.
                    let beside = if players > 4 { 0.0 } else { look.avatar + look.gap };
                    let free = seat - 2.0 - 2.0 * look.pad - beside;
                    assert!(
                        free >= device(players),
                        "{style:?} {viewport_width} {players}: {free} {s:?}"
                    );
                }
            }
        }
        let at_1204 = panel(DockStyle::Mesa, true, content_area(1204.0, 800.0), 4);
        assert!(sections(DockStyle::Mesa, at_1204.w).seats >= SECTION_MIN);
    }

    #[test]
    fn small_boards_seat_everyone_once() {
        for players in 1..=8 {
            let [left, right] = seat_groups(players);
            assert!(left.len() <= 4 && right.len() <= 4);
            let all: Vec<_> = left.into_iter().chain(right).collect();
            assert_eq!(all, (0..players).collect::<Vec<_>>());
        }
    }

    #[test]
    fn full_boards_use_big_seats_up_to_four_and_a_grid_after() {
        assert_eq!((1..=8).map(seat_columns).collect::<Vec<_>>(), [1, 2, 2, 2, 4, 4, 4, 4]);
        for players in 1..=8_usize {
            assert!(players.div_ceil(seat_columns(players)) <= 2);
        }
    }

    #[test]
    fn the_topbar_shows_four_and_the_rest_as_a_number() {
        assert_eq!(topbar_seats(1), (1, 0));
        assert_eq!(topbar_seats(5), (5, 0));
        assert_eq!(topbar_seats(6), (4, 2));
        assert_eq!(topbar_seats(8), (4, 4));
    }

    #[test]
    fn split_view_fills_the_screen_from_one_to_eight() {
        for players in 1..=8 {
            let (cols, rows) = split_grid_for_players(players);
            let spans = split_spans(players);
            assert_eq!(spans.len(), players);
            assert_eq!(spans.iter().sum::<usize>(), cols * rows);
            assert!(spans.iter().all(|span| *span <= cols));
        }
    }

    #[test]
    fn dragging_the_grip_moves_one_level_and_a_tap_toggles() {
        use DockState::*;
        for style in [DockStyle::Mesa, DockStyle::Bandeja, DockStyle::Libro] {
            assert_eq!(grip_target(Pequeno, style, 0.0, -60.0), Completo);
            assert_eq!(grip_target(Pequeno, style, 0.0, 60.0), Cerrado);
            assert_eq!(grip_target(Completo, style, 90.0, 60.0), Pequeno);
            assert_eq!(grip_target(Completo, style, 90.0, 0.0), Pequeno);
            assert_eq!(grip_target(Pequeno, style, 0.0, 3.0), Completo);
        }
        assert_eq!(grip_target(Pequeno, DockStyle::Lateral, -60.0, 0.0), Completo);
        assert_eq!(grip_target(Completo, DockStyle::Lateral, 60.0, 0.0), Pequeno);
    }
}
