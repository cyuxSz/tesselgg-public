//! Las cuentas del editor, sin dibujar nada: dónde va cada pantalla, qué hay bajo el puntero, dónde
//! quedaría lo que se suelta, qué cabe en cada zona y qué hace cada tecla.

use gpui_kit::Keystroke;
use tessel_core::split_screen::{Axis, Border, BorderId, FULL, Layout, Monitor, Side, Template, Zone};
use tessel_input::gamepad::Direction;

/// `[x, y, ancho, alto]` dentro del área de dibujo.
pub(super) type Frame = [f32; 4];

/// Alto del rótulo que cada pantalla lleva encima.
pub(super) const HEADING: f32 = 34.;
/// Aire entre dos pantallas vecinas.
const GAP: f32 = 10.;
/// Grosor de la zona donde se agarra un borde.
const GRAB: f32 = 14.;
/// Franja de una zona donde soltar pone a un lado: una parte de su tamaño, sin pasar de un tope.
const BAND: f32 = 0.25;
const MAX_BAND: f32 = 48.;
/// Un paso de un borde con el teclado o el mando.
const STEP: i32 = FULL / 100;
/// Lo que mide de ancho una letra seminegrita, en partes de su tamaño y con holgura.
const LETTER: f32 = 0.68;

pub(super) fn contains([x, y, w, h]: Frame, (px, py): (f32, f32)) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}

/// Cuántas pantallas hay como mucho antes de cada una en una dirección. Cada tramo es donde empieza y
/// donde termina.
fn ranks(spans: &[(i64, i64)]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by_key(|&i| spans[i].0);
    let mut ranks = vec![0; spans.len()];
    for &i in &order {
        let before = order.iter().filter(|&&j| spans[j].1 <= spans[i].0);
        ranks[i] = before.map(|&j| ranks[j] + 1).max().unwrap_or(0);
    }
    ranks
}

/// Las pantallas a escala en el área de dibujo. Todas llevan la misma escala y conservan su forma y su
/// sitio; solo se separan un poco para que quepa el rótulo de cada una.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Board {
    screens: Vec<Frame>,
}

impl Board {
    pub fn new<'a>(monitors: impl IntoIterator<Item = &'a Monitor>, w: f32, h: f32) -> Self {
        let span = |start: i32, len: i32| (i64::from(start), i64::from(start) + i64::from(len));
        let (across, down): (Vec<_>, Vec<_>) =
            monitors.into_iter().map(|m| (span(m.x, m.w), span(m.y, m.h))).unzip();
        let (cols, rows) = (ranks(&across), ranks(&down));
        let ends = |spans: &[(i64, i64)]| {
            let low = spans.iter().map(|span| span.0).min().unwrap_or(0);
            let high = spans.iter().map(|span| span.1).max().unwrap_or(0);
            (low, (high - low).max(1) as f32)
        };
        let ((left, wide), (top, tall)) = (ends(&across), ends(&down));
        let gaps = GAP * cols.iter().max().copied().unwrap_or(0) as f32;
        let headings = HEADING * (rows.iter().max().copied().unwrap_or(0) + 1) as f32;
        let scale = ((w - gaps) / wide).min((h - headings) / tall).max(0.);
        let x0 = ((w - gaps - wide * scale) / 2.).max(0.);
        let y0 = ((h - headings - tall * scale) / 2.).max(0.);
        let screens = (0..across.len())
            .map(|i| {
                let (from_x, to_x) = across[i];
                let (from_y, to_y) = down[i];
                [
                    x0 + (from_x - left) as f32 * scale + GAP * cols[i] as f32,
                    y0 + (from_y - top) as f32 * scale + HEADING * (rows[i] + 1) as f32,
                    (to_x - from_x) as f32 * scale,
                    (to_y - from_y) as f32 * scale,
                ]
            })
            .collect();
        Self { screens }
    }

    pub fn screens(&self) -> &[Frame] {
        &self.screens
    }

    /// El rótulo de una pantalla. Soltar ahí también pasa al jugador a ella.
    pub fn heading(&self, monitor: usize) -> Frame {
        let [x, y, w, _] = self.screens[monitor];
        [x, y - HEADING, w, HEADING]
    }

    pub fn zone(&self, zone: &Zone) -> Frame {
        let [_, _, w, h] = self.screens[zone.monitor];
        self.inside(zone.monitor, zone.rect.scaled(w, h))
    }

    /// La línea de un borde, sin grosor.
    pub fn line(&self, border: &Border) -> Frame {
        let [_, _, w, h] = self.screens[border.id.monitor];
        self.inside(border.id.monitor, border.line.scaled(w, h))
    }

    fn inside(&self, monitor: usize, [x, y, w, h]: Frame) -> Frame {
        let [left, top, ..] = self.screens[monitor];
        [left + x, top + y, w, h]
    }

    /// Dónde se agarra un borde. Junto a una zona estrecha se corre hacia el otro lado: nunca llega a su
    /// centro.
    pub fn grab(&self, layout: &Layout, border: &Border) -> Frame {
        // El eje en que se mueve, primero.
        let turn = |[x, y, w, h]: Frame| match border.axis {
            Axis::X => [x, y, w, h],
            Axis::Y => [y, x, h, w],
        };
        let [at, from, _, long] = turn(self.line(border));
        let (mut before, mut after) = (f32::MAX, f32::MAX);
        for zone in layout.zones().iter().filter(|zone| zone.monitor == border.id.monitor) {
            let [start, cross, len, cross_len] = turn(self.zone(zone));
            if cross + cross_len <= from + 0.5 || cross >= from + long - 0.5 {
                continue;
            }
            if (start + len - at).abs() < 0.5 {
                before = before.min(len);
            } else if (start - at).abs() < 0.5 {
                after = after.min(len);
            }
        }
        let (before, after) = (before * 0.4, after * 0.4);
        let low = (GRAB / 2.).max(GRAB - after).min(before);
        let high = (GRAB - low).min(after);
        turn([at - low, from, low + high, long])
    }

    pub fn border_at(&self, layout: &Layout, at: (f32, f32)) -> Option<Border> {
        let distance = |border: &Border| {
            let [x, y, ..] = self.line(border);
            match border.axis {
                Axis::X => (at.0 - x).abs(),
                Axis::Y => (at.1 - y).abs(),
            }
        };
        let under = layout.borders().into_iter().filter(|border| contains(self.grab(layout, border), at));
        under.min_by(|a, b| distance(a).total_cmp(&distance(b)))
    }

    pub fn zone_at(&self, layout: &Layout, at: (f32, f32)) -> Option<Zone> {
        layout.zones().into_iter().find(|zone| contains(self.zone(zone), at))
    }

    /// En qué pantalla está un punto, contando su rótulo.
    fn screen_at(&self, at: (f32, f32)) -> Option<usize> {
        (0..self.screens.len())
            .find(|&i| contains(self.screens[i], at) || contains(self.heading(i), at))
    }

    /// Dónde está un punto dentro de una pantalla, en partes de [`FULL`] y sin salirse.
    pub fn place(&self, monitor: usize, axis: Axis, (x, y): (f32, f32)) -> i32 {
        let [left, top, w, h] = self.screens[monitor];
        let part = match axis {
            Axis::X => (x - left) / w.max(1.),
            Axis::Y => (y - top) / h.max(1.),
        };
        (part.clamp(0., 1.) * FULL as f32).round() as i32
    }

    /// Qué haría soltar ahí a un jugador. Sobre su propia zona, o fuera, nada.
    pub fn drop_at(&self, layout: &Layout, player: u8, at: (f32, f32)) -> Option<Drop> {
        if let Some(zone) = self.zone_at(layout, at) {
            return (zone.player != player).then(|| match side_at(self.zone(&zone), at) {
                Some(side) => Drop::Beside(zone.player, side),
                None => Drop::Swap(zone.player),
            });
        }
        let monitor = self.screen_at(at)?;
        (layout.monitor_of(player) != Some(monitor)).then_some(Drop::Screen(monitor))
    }
}

/// Junto a qué lado de una zona está un punto. En el centro, ninguno.
fn side_at([x, y, w, h]: Frame, (px, py): (f32, f32)) -> Option<Side> {
    let band = |len: f32| (len * BAND).clamp(0.001, MAX_BAND);
    let sides = [
        (Side::Left, (px - x) / band(w)),
        (Side::Right, (x + w - px) / band(w)),
        (Side::Top, (py - y) / band(h)),
        (Side::Bottom, (y + h - py) / band(h)),
    ];
    let near = sides.into_iter().filter(|(_, away)| *away < 1.);
    near.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(side, _)| side)
}

/// Lo que hace soltar a un jugador, o elegirlo con el teclado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Drop {
    Swap(u8),
    Screen(usize),
    Beside(u8, Side),
}

impl Drop {
    /// Cómo quedaría. `None` si no se puede o si todo seguiría igual.
    pub fn preview(self, layout: &Layout, player: u8) -> Option<Layout> {
        let mut next = layout.clone();
        let done = match self {
            Self::Swap(other) => next.swap(player, other),
            Self::Screen(monitor) => next.move_to_monitor(player, monitor),
            Self::Beside(neighbor, side) => next.place_beside(player, neighbor, side),
        };
        (done && next != *layout).then_some(next)
    }
}

/// Qué se enseña en una zona.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Look {
    /// Lado del Teso. `None` si no cabe.
    pub teso: Option<f32>,
    /// Con el nombre, además de «P1».
    pub named: bool,
    /// El Teso va al lado del texto y no encima.
    pub beside: bool,
    pub text: f32,
}

/// Aire entre el borde de una zona y lo que lleva dentro.
const PADDING: f32 = 6.;
/// Aire entre el Teso y el texto.
pub(super) const INNER_GAP: f32 = 4.;
const TEXT: f32 = 12.5;
pub(super) const TEXT_LINE: f32 = 16.;
/// Pocos tamaños: al mover un borde no se vuelve a dibujar cada Teso a cada píxel.
const TESOS: [f32; 7] = [80., 64., 52., 44., 36., 28., 22.];

/// Lo más completo que cabe entero: Teso y nombre, Teso y «P1» o solo «P1».
pub(super) fn look(w: f32, h: f32, label: &str) -> Look {
    let (w, h) = (w - 2. * PADDING, h - 2. * PADDING);
    let fitting = |room: f32| TESOS.into_iter().find(|teso| *teso <= room);
    for (named, letters) in [(true, label.chars().count()), (false, 2)] {
        // Sin perfil no hay más nombre que «P1».
        if named && letters <= 2 {
            continue;
        }
        let wide = letters as f32 * TEXT * LETTER;
        let above = if wide <= w { fitting(w.min(h - TEXT_LINE - INNER_GAP)) } else { None };
        let aside = if h >= TEXT_LINE { fitting(h.min(w - wide - INNER_GAP)) } else { None };
        if above.is_some() || aside.is_some() {
            let beside = aside > above;
            return Look { teso: if beside { aside } else { above }, named, beside, text: TEXT };
        }
    }
    // Lo que se le quita de aire a una zona mínima se lo queda el texto.
    let text = ((w + PADDING) / (2. * LETTER)).min((h + PADDING) / 1.2).clamp(7., TEXT);
    Look { teso: None, named: false, beside: false, text }
}

/// Lo que piden las teclas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    Undo,
    Redo,
    Save,
    /// Suelta lo tomado o, sin nada, cierra.
    Back,
    /// Lleva el foco hacia un lado.
    Walk(Direction),
    /// Mueve el borde tomado: un paso o, con `guide`, hasta la guía siguiente.
    Push { forward: bool, guide: bool },
}

pub(in crate::views) fn arrow(key: &str) -> Option<Direction> {
    match key {
        "left" => Some(Direction::Left),
        "right" => Some(Direction::Right),
        "up" => Some(Direction::Up),
        "down" => Some(Direction::Down),
        _ => None,
    }
}

/// `held` es en qué dirección se mueve el borde tomado, si hay uno.
pub(super) fn command(key: &Keystroke, held: Option<Axis>) -> Option<Command> {
    let keys = &key.modifiers;
    if keys.alt {
        return None;
    }
    if keys.control || keys.platform {
        return match key.key.as_str() {
            "z" if keys.shift => Some(Command::Redo),
            "z" => Some(Command::Undo),
            "y" => Some(Command::Redo),
            "s" => Some(Command::Save),
            _ => None,
        };
    }
    if key.key == "escape" {
        return Some(Command::Back);
    }
    let direction = arrow(&key.key)?;
    match held {
        None => Some(Command::Walk(direction)),
        Some(axis) => push(direction, axis, keys.shift),
    }
}

/// Lo que una dirección le hace a un borde que se mueve en `axis`. Atravesada, nada.
pub(super) fn push(direction: Direction, axis: Axis, guide: bool) -> Option<Command> {
    let forward = match (axis, direction) {
        (Axis::X, Direction::Right) | (Axis::Y, Direction::Down) => true,
        (Axis::X, Direction::Left) | (Axis::Y, Direction::Up) => false,
        _ => return None,
    };
    Some(Command::Push { forward, guide })
}

/// A dónde va un borde con un paso o con un salto de guía. `None` si ya no hay más.
pub(super) fn pushed(layout: &Layout, id: &BorderId, forward: bool, guide: bool) -> Option<i32> {
    let place = layout.border(id)?.place();
    let (low, high) = layout.border_limits(id)?;
    let next = match (guide, forward) {
        (false, true) => (place + STEP).min(high),
        (false, false) => (place - STEP).max(low),
        (true, true) => layout.guides(id).into_iter().find(|guide| *guide > place)?,
        (true, false) => layout.guides(id).into_iter().rfind(|guide| *guide < place)?,
    };
    (next != place).then_some(next)
}

/// Si el borde está justo en una guía, cómo se dice.
pub(super) fn guide_name(
    layout: &Layout,
    id: &BorderId,
    idioma: crate::idioma::Idioma,
) -> Option<&'static str> {
    use crate::idioma::dividida as i18n;
    const NAMES: [(i32, crate::idioma::Par); 5] = [
        (FULL / 2, i18n::GUIA_MITAD),
        (FULL / 3, i18n::GUIA_UN_TERCIO),
        (FULL / 3 * 2, i18n::GUIA_DOS_TERCIOS),
        (FULL / 4, i18n::GUIA_UN_CUARTO),
        (FULL / 4 * 3, i18n::GUIA_TRES_CUARTOS),
    ];
    let place = layout.border(id)?.place();
    layout.guides(id).contains(&place).then(|| {
        let name = NAMES.into_iter().find(|(guide, _)| *guide == place);
        name.map_or(i18n::GUIA_ALINEADO.get(idioma), |(_, par)| par.get(idioma))
    })
}

/// En qué pantalla se aplica una plantilla: donde hay más jugadores o, si empatan, la principal.
pub(super) fn template_screen(layout: &Layout) -> usize {
    let zones = layout.zones();
    let count = |i: usize| zones.iter().filter(|zone| zone.monitor == i).count();
    let screens = layout.monitors().enumerate();
    screens.max_by_key(|(i, monitor)| (count(*i), monitor.primary)).map_or(0, |(i, _)| i)
}

/// La plantilla que da justo este acomodo. Si sirven varias, gana la última que se eligió.
pub(super) fn current_template(layout: &Layout, chosen: Option<Template>) -> Option<Template> {
    let gives_this = |template: &Template| {
        let mut next = layout.clone();
        next.apply(*template, template_screen(layout)) && next.zones() == layout.zones()
    };
    chosen.into_iter().chain(Template::ALL).find(gives_this)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(id: &str, x: i32, y: i32, w: i32, h: i32) -> Monitor {
        Monitor { id: id.to_owned(), x, y, w, h, primary: (x, y) == (0, 0) }
    }

    fn setups() -> Vec<Vec<Monitor>> {
        let main = || monitor("a", 0, 0, 2560, 1440);
        vec![
            vec![main()],
            vec![monitor("a", 0, 0, 1080, 1920)],
            // Vertical a la izquierda, en negativo.
            vec![main(), monitor("b", -1080, -240, 1080, 1920)],
            // Uno encima de otro.
            vec![main(), monitor("b", 320, -1080, 1920, 1080)],
            vec![main(), monitor("b", 2560, 300, 1920, 1080), monitor("c", -1080, 0, 1080, 1920)],
            // Escalonadas y con un hueco entre ellas.
            vec![main(), monitor("b", 4000, 1440, 800, 600), monitor("c", -5120, -1440, 5120, 1440)],
        ]
    }

    fn overlap(a: Frame, b: Frame) -> bool {
        a[0] + a[2] > b[0] + 0.01
            && b[0] + b[2] > a[0] + 0.01
            && a[1] + a[3] > b[1] + 0.01
            && b[1] + b[3] > a[1] + 0.01
    }

    fn center([x, y, w, h]: Frame) -> (f32, f32) {
        (x + w / 2., y + h / 2.)
    }

    #[::core::prelude::v1::test]
    fn screens_keep_their_shape_and_place_without_touching_or_leaving() {
        for (w, h) in [(740., 280.), (1200., 520.), (300., 700.)] {
            for monitors in setups() {
                let board = Board::new(&monitors, w, h);
                let scale = board.screens[0][2] / monitors[0].w as f32;
                assert!(scale > 0.);
                // Cada pantalla con su rótulo.
                let blocks: Vec<Frame> = board
                    .screens
                    .iter()
                    .map(|[x, y, w, h]| [*x, y - HEADING, *w, h + HEADING])
                    .collect();
                for (i, (own, real)) in blocks.iter().zip(&monitors).enumerate() {
                    let [_, _, sw, sh] = board.screens[i];
                    assert!((sw - real.w as f32 * scale).abs() < 0.1);
                    assert!((sh - real.h as f32 * scale).abs() < 0.1);
                    assert!(own[0] >= -0.01 && own[1] >= -0.01, "{own:?}");
                    assert!(own[0] + own[2] <= w + 0.1 && own[1] + own[3] <= h + 0.1, "{own:?}");
                    for (j, other) in blocks.iter().enumerate().filter(|(j, _)| *j != i) {
                        assert!(!overlap(*own, *other), "{own:?} {other:?}");
                        // Quien está a la izquierda o arriba, lo sigue estando.
                        if real.x + real.w <= monitors[j].x {
                            assert!(own[0] < other[0]);
                        }
                        if real.y + real.h <= monitors[j].y {
                            assert!(own[1] < other[1]);
                        }
                    }
                }
            }
        }
        assert!(Board::new(&[], 100., 100.).screens.is_empty());
        // Sin sitio no revienta ni sale nada negativo.
        let tiny = Board::new(&setups()[2], 5., 5.);
        assert!(tiny.screens.iter().all(|frame| frame[2] >= 0. && frame[3] >= 0.));
    }

    #[::core::prelude::v1::test]
    fn a_point_says_where_a_player_would_land() {
        let monitors = &setups()[2];
        let layout = Layout::equal(monitors, 2).unwrap();
        let board = Board::new(monitors, 900., 500.);
        let zone = |player: usize| board.zone(&layout.zones()[player]);
        let [x, y, w, h] = zone(1);
        let drop = |at| board.drop_at(&layout, 0, at);
        assert_eq!(drop(center(zone(1))), Some(Drop::Swap(1)));
        for (at, side) in [
            ((x + 2., y + h / 2.), Side::Left),
            ((x + w - 2., y + h / 2.), Side::Right),
            ((x + w / 2., y + 2.), Side::Top),
            ((x + w / 2., y + h - 2.), Side::Bottom),
        ] {
            assert_eq!(drop(at), Some(Drop::Beside(1, side)));
        }
        // La otra pantalla está vacía: vale toda ella y también su rótulo.
        assert_eq!(drop(center(board.screens[1])), Some(Drop::Screen(1)));
        assert_eq!(drop(center(board.heading(1))), Some(Drop::Screen(1)));
        // Su propia zona, su propia pantalla y fuera de todo no hacen nada.
        assert_eq!(drop(center(zone(0))), None);
        assert_eq!(drop(center(board.heading(0))), None);
        assert_eq!(drop((-20., -20.)), None);
        assert_eq!(drop((899., 499.)), None);
    }

    #[::core::prelude::v1::test]
    fn the_preview_is_what_dropping_does() {
        let monitors = &setups()[2];
        let layout = Layout::equal(monitors, 2).unwrap();
        let swapped = Drop::Swap(1).preview(&layout, 0).unwrap();
        assert_eq!(swapped.zones()[0].player, 1);
        let moved = Drop::Screen(1).preview(&layout, 0).unwrap();
        assert_eq!((moved.monitor_of(0), moved.monitor_of(1)), (Some(1), Some(0)));
        // Ya está a la izquierda del otro: no hay nada que hacer.
        assert_eq!(Drop::Beside(1, Side::Left).preview(&layout, 0), None);
        assert!(Drop::Beside(1, Side::Top).preview(&layout, 0).is_some());
        for nothing in [Drop::Swap(0), Drop::Swap(9), Drop::Screen(0), Drop::Screen(7)] {
            assert_eq!(nothing.preview(&layout, 0), None);
        }
    }

    #[::core::prelude::v1::test]
    fn borders_are_easy_to_grab_and_never_cover_a_zone() {
        for monitors in setups() {
            for players in 2..=8 {
                let equal = Layout::equal(&monitors, players).unwrap();
                for template in Template::ALL {
                    let mut layout = equal.clone();
                    layout.apply(template, 0);
                    let board = Board::new(&monitors, 740., 300.);
                    for border in layout.borders() {
                        let along = |frame: Frame| if border.axis == Axis::X { frame[2] } else { frame[3] };
                        let grab = board.grab(&layout, &border);
                        let zones: Vec<Frame> = layout.zones().iter().map(|zone| board.zone(zone)).collect();
                        let narrowest = zones.iter().map(|zone| along(*zone)).fold(f32::MAX, f32::min);
                        assert!(along(grab) >= 12. || narrowest < 18., "{grab:?} {narrowest}");
                        assert!(zones.iter().all(|zone| !contains(grab, center(*zone))));
                        // Donde se cruza con otro vale cualquiera de los dos; en lo demás, este.
                        let [x, y, w, h] = board.line(&border);
                        let own = (1..20)
                            .map(|i| i as f32 / 20.)
                            .filter_map(|part| board.border_at(&layout, (x + w * part, y + h * part)))
                            .filter(|found| found.id == border.id);
                        assert!(own.count() >= 12, "{border:?}");
                    }
                }
            }
        }
    }

    #[::core::prelude::v1::test]
    fn a_narrow_neighbor_pushes_the_grab_to_the_other_side() {
        let monitors = [monitor("a", 0, 0, 1920, 1080)];
        let mut layout = Layout::equal(&monitors, 2).unwrap();
        let id = layout.borders()[0].id.clone();
        layout.move_border(&id, 0);
        let board = Board::new(&monitors, 160., 200.);
        let border = &layout.borders()[0];
        let grab = board.grab(&layout, border);
        let [x, ..] = board.line(border);
        assert!((grab[2] - GRAB).abs() < 0.01 && x - grab[0] < grab[0] + grab[2] - x);
        assert!(!contains(grab, center(board.zone(&layout.zones()[0]))));
    }

    #[::core::prelude::v1::test]
    fn a_point_becomes_a_place_of_its_screen() {
        let monitors = &setups()[2];
        let board = Board::new(monitors, 900., 500.);
        let [x, y, w, h] = board.screens[1];
        assert_eq!(board.place(1, Axis::X, (x, y)), 0);
        assert!((board.place(1, Axis::X, (x + w / 2., y)) - FULL / 2).abs() <= 1);
        assert!((board.place(1, Axis::Y, (x, y + h / 4.)) - FULL / 4).abs() <= 1);
        assert_eq!(board.place(1, Axis::Y, (x, y + h * 3.)), FULL);
        assert_eq!(board.place(1, Axis::X, (-999., 0.)), 0);
    }

    #[::core::prelude::v1::test]
    fn a_zone_shows_the_most_that_fits_whole() {
        let steps = |w, h| {
            let look = look(w, h, "P1 · Ana");
            (look.teso.is_some(), look.named)
        };
        assert_eq!(steps(300., 200.), (true, true));
        assert_eq!(steps(60., 90.), (true, false));
        assert_eq!(steps(24., 30.), (false, false));
        // Ancha y baja: el Teso va al lado.
        assert!(look(400., 36., "P1 · Ana").beside);
        assert!(!look(300., 200., "P1").named);
        let long = "P1 · Un nombre larguísimo de verdad";
        assert!(!look(140., 120., long).named);
        for w in (10..400).step_by(3) {
            for h in 10..200 {
                let (w, h) = (w as f32, h as f32);
                for label in ["P1", "P8 · Ana", long] {
                    let Look { teso, named, beside, text } = look(w, h, label);
                    let letters = if named { label.chars().count() } else { 2 };
                    let wide = letters as f32 * text * LETTER;
                    let Some(teso) = teso else { continue };
                    let (need_w, need_h) = if beside {
                        (teso + INNER_GAP + wide, teso.max(TEXT_LINE))
                    } else {
                        (teso.max(wide), teso + INNER_GAP + TEXT_LINE)
                    };
                    assert!(need_w <= w && need_h <= h, "{w} × {h} {label}");
                }
            }
        }
    }

    #[::core::prelude::v1::test]
    fn keys_do_what_the_help_says() {
        let read = |keys: &'static str, held| command(&Keystroke::parse(keys).unwrap(), held);
        let push = |forward, guide| Some(Command::Push { forward, guide });
        for held in [None, Some(Axis::X)] {
            assert_eq!(read("ctrl-z", held), Some(Command::Undo));
            assert_eq!(read("ctrl-y", held), Some(Command::Redo));
            assert_eq!(read("ctrl-shift-z", held), Some(Command::Redo));
            assert_eq!(read("ctrl-s", held), Some(Command::Save));
            assert_eq!(read("escape", held), Some(Command::Back));
            for nothing in ["a", "z", "ctrl-k", "ctrl-left", "alt-left", "ctrl-alt-z"] {
                assert_eq!(read(nothing, held), None, "{nothing}");
            }
        }
        assert_eq!(read("left", None), Some(Command::Walk(Direction::Left)));
        assert_eq!(read("shift-down", None), Some(Command::Walk(Direction::Down)));
        assert_eq!(read("right", Some(Axis::X)), push(true, false));
        assert_eq!(read("shift-left", Some(Axis::X)), push(false, true));
        assert_eq!(read("up", Some(Axis::Y)), push(false, false));
        // Atravesada no lo mueve ni se lleva el foco.
        assert_eq!(read("up", Some(Axis::X)), None);
        assert_eq!(read("right", Some(Axis::Y)), None);
    }

    #[::core::prelude::v1::test]
    fn a_held_border_moves_by_steps_and_by_guides_until_its_limit() {
        let mut layout = Layout::equal(&setups()[0], 2).unwrap();
        let id = layout.borders()[0].id.clone();
        assert_eq!(guide_name(&layout, &id, crate::idioma::Idioma::Es), Some("a la mitad"));
        assert_eq!(pushed(&layout, &id, true, false), Some(FULL / 2 + STEP));
        assert_eq!(pushed(&layout, &id, true, true), Some(FULL / 3 * 2));
        layout.move_border(&id, FULL / 2 + STEP);
        assert_eq!(guide_name(&layout, &id, crate::idioma::Idioma::Es), None);
        assert_eq!(pushed(&layout, &id, false, true), Some(FULL / 2));
        layout.move_border(&id, FULL);
        assert_eq!(pushed(&layout, &id, true, false), None);
        assert_eq!(pushed(&layout, &id, true, true), None);
    }

    #[::core::prelude::v1::test]
    fn the_marked_template_is_the_one_in_use() {
        let monitors = &setups()[2];
        let mut layout = Layout::equal(monitors, 4).unwrap();
        assert_eq!(current_template(&layout, None), Some(Template::Grid));
        for template in Template::ALL {
            layout.apply(template, template_screen(&layout));
            assert_eq!(current_template(&layout, Some(template)), Some(template));
        }
        // Repartidos por igual, manda la principal; con mayoría en otra, esa.
        assert_eq!(template_screen(&layout), 0);
        layout.move_to_monitor(0, 1);
        assert_eq!(template_screen(&layout), 1);
        let id = layout.borders()[0].id.clone();
        layout.move_border(&id, 0);
        assert_eq!(current_template(&layout, Some(Template::Rows)), None);
        // Solo, ninguna sirve.
        assert_eq!(current_template(&Layout::equal(monitors, 1).unwrap(), None), None);
    }
}
