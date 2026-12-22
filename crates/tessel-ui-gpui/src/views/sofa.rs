//! Modo sofá: qué controles puede recorrer el mando y cuál queda en cada dirección.
//!
//! Cada control se apunta con [`SofaTarget::sofa`] mientras se dibuja, así el foco sigue a lo que
//! de verdad está en pantalla. Fuera del modo sofá no se añade nada.

use std::{cell::RefCell, collections::HashMap};

use gpui_kit::*;
use tessel_input::gamepad::Direction;

/// Focos listos para los controles nuevos de cada dibujado.
const SPARE_FOCUS: usize = 512;
/// Ancho de la barra lateral. A ella se llega hacia la izquierda, no bajando ni subiendo.
const RAIL: f32 = 64.;
/// Aire que se deja al desplazar hasta un control.
const REVEAL_MARGIN: f32 = 24.;

#[derive(Clone)]
pub(super) struct Target {
    pub id: ElementId,
    focus: FocusHandle,
    bounds: Bounds<Pixels>,
    /// La parte de la ventana donde se ve.
    mask: Bounds<Pixels>,
    scroll: Option<(ScrollHandle, Pixels)>,
}

#[derive(Default)]
struct Registry {
    on: bool,
    /// Lo último que movió el foco fue un mando.
    in_use: bool,
    spare: Vec<FocusHandle>,
    focus: HashMap<ElementId, FocusHandle>,
    targets: Vec<Target>,
    scroll: Option<(ScrollHandle, Pixels)>,
    /// El foco cambió y todavía no se dibuja: aún no puede recibir teclas.
    moved: bool,
    /// Lo que se dibuja ahora ya se está yendo.
    leaving: bool,
    /// Dónde estaba el último control elegido, por si desaparece.
    last: Option<Bounds<Pixels>>,
}

thread_local! {
    static REGISTRY: RefCell<Registry> = RefCell::default();
}

fn with<R>(f: impl FnOnce(&mut Registry) -> R) -> R {
    REGISTRY.with_borrow_mut(f)
}

/// Prepara un dibujado de la ventana.
pub(super) fn begin_frame(on: bool, cx: &App) {
    with(|r| {
        r.on = on;
        r.in_use &= on;
        if on {
            while r.spare.len() < SPARE_FOCUS {
                r.spare.push(cx.focus_handle().tab_index(0).tab_stop(true));
            }
        } else {
            r.targets.clear();
        }
    });
}

/// Si el foco que se ve lo puso un mando.
pub(super) fn in_use() -> bool {
    with(|r| r.in_use)
}

/// Si hay que esperar al próximo dibujado para pulsar.
pub(super) fn just_moved() -> bool {
    with(|r| r.moved)
}

/// El usuario tomó el ratón.
pub(super) fn rest() {
    with(|r| r.in_use = false);
}

fn marker(f: impl FnOnce(&mut Registry) + 'static) -> impl IntoElement {
    canvas(move |_, _, _| with(f), |_, _, _, _| {})
        .absolute()
        .size_0()
}

/// Primer hijo de la ventana y de cada panel que tapa lo demás: olvida lo apuntado antes.
pub(super) fn only_from_here() -> impl IntoElement {
    marker(|r| {
        r.targets.clear();
        r.scroll = None;
        r.leaving = false;
        r.moved = false;
    })
}

/// Los controles que siguen se desplazan con `scroll`; `covered` es lo que tapa el tablero abajo.
pub(super) fn scroll_area(scroll: Option<(ScrollHandle, Pixels)>) -> impl IntoElement {
    marker(move |r| r.scroll = scroll)
}

/// Entre dos de estos, lo que se dibuja mientras se cierra no recibe el foco.
pub(super) fn leaving(leaving: bool) -> impl IntoElement {
    marker(move |r| r.leaving = leaving)
}

pub(super) trait SofaTarget: Sized {
    /// El mando puede llegar a este control. Va después de `.id(…)`.
    fn sofa(self) -> Self;
    /// Igual, con un foco que ya existe.
    fn sofa_focus(self, focus: &FocusHandle) -> Self;
}

impl SofaTarget for Stateful<Div> {
    fn sofa(self) -> Self {
        let Some(id) = Element::id(&self) else {
            return self;
        };
        let focus = with(|r| {
            if !r.on {
                return None;
            }
            if let Some(focus) = r.focus.get(&id) {
                return Some(focus.clone());
            }
            let focus = r.spare.pop()?;
            r.focus.insert(id.clone(), focus.clone());
            Some(focus)
        });
        match focus {
            Some(focus) => self.track_focus(&focus).child(mark(id, focus)),
            None => self,
        }
    }

    fn sofa_focus(self, focus: &FocusHandle) -> Self {
        let id = Element::id(&self);
        let el = self.track_focus(focus);
        match id {
            Some(id) if with(|r| r.on) => el.child(mark(id, focus.clone())),
            _ => el,
        }
    }
}

/// Apunta dónde quedó el control. Con el mismo identificador vale lo último.
fn mark(id: ElementId, focus: FocusHandle) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            let mask = window.content_mask().bounds;
            with(|r| {
                let scroll = r.scroll.clone();
                if r.leaving {
                    return;
                }
                r.targets.retain(|target| target.id != id);
                r.targets.push(Target {
                    id,
                    focus,
                    bounds,
                    mask,
                    scroll,
                });
            });
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

/// Borde del control elegido. Va al final de la ventana: se pinta encima de todo.
pub(super) fn ring(color: u32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            if !in_use() {
                return;
            }
            let Some(target) = focused(window) else {
                return;
            };
            let bounds = target.bounds.dilate(px(3.)).intersect(&target.mask);
            window.paint_quad(quad(
                bounds,
                px(12.),
                transparent_black(),
                px(3.),
                rgb(color),
                BorderStyle::Solid,
            ));
        },
    )
    .absolute()
    .inset_0()
}

/// El control con foco, si el mando puede llegar a él.
fn focused(window: &Window) -> Option<Target> {
    with(|r| {
        r.targets
            .iter()
            .find(|target| target.focus.is_focused(window))
            .cloned()
    })
}

type Rect = (f32, f32, f32, f32);

fn rect(b: &Bounds<Pixels>) -> Rect {
    let (x, y) = (f32::from(b.origin.x), f32::from(b.origin.y));
    (
        x,
        y,
        x + f32::from(b.size.width),
        y + f32::from(b.size.height),
    )
}

fn center(r: Rect) -> (f32, f32) {
    ((r.0 + r.2) / 2., (r.1 + r.3) / 2.)
}

fn contains(outer: Rect, inner: Rect) -> bool {
    outer != inner
        && outer.0 <= inner.0
        && outer.1 <= inner.1
        && outer.2 >= inner.2
        && outer.3 >= inner.3
}

/// El más cercano hacia un lado. Lo que está enfrente gana a lo que está en diagonal.
fn nearest_towards(from: Rect, all: &[Rect], direction: Direction) -> Option<usize> {
    use Direction::*;
    let (fx, fy) = center(from);
    let mut best: Option<(f32, usize)> = None;
    for (i, &to) in all.iter().enumerate() {
        let (tx, ty) = center(to);
        let (ahead, aside) = match direction {
            Left => (fx - tx, ty - fy),
            Right => (tx - fx, ty - fy),
            Up => (fy - ty, tx - fx),
            Down => (ty - fy, tx - fx),
        };
        // Cuánto les falta para estar uno enfrente del otro.
        let gap = match direction {
            Left | Right => (to.1 - from.3).max(from.1 - to.3),
            Up | Down => (to.0 - from.2).max(from.0 - to.2),
        }
        .max(0.);
        // Entre cartas encimadas e inclinadas, la vecina no cuenta como «abajo».
        if ahead < 2. || ahead < 0.25 * aside.abs() || gap > ahead * 2. {
            continue;
        }
        let vertical = matches!(direction, Up | Down);
        if vertical && to.2 <= RAIL && from.0 >= RAIL {
            continue;
        }
        // A los botones de una tarjeta se entra desde ella, no de paso.
        if all
            .iter()
            .any(|&card| contains(card, to) && card != from && !contains(card, from))
        {
            continue;
        }
        let score = ahead + 5. * gap + 0.25 * aside.abs();
        if best.is_none_or(|(least, _)| score < least) {
            best = Some((score, i));
        }
    }
    best.map(|(_, i)| i)
}

fn nearest(to: Rect, all: &[Rect]) -> Option<usize> {
    let (x, y) = center(to);
    let distance = |r: Rect| {
        let (a, b) = center(r);
        (a - x).hypot(b - y)
    };
    (0..all.len()).min_by(|&a, &b| distance(all[a]).total_cmp(&distance(all[b])))
}

/// Pone el foco en un control y lo trae a la vista.
fn choose(target: Target, window: &mut Window, cx: &mut App) -> ElementId {
    with(|r| {
        r.in_use = true;
        r.moved = true;
        r.last = Some(target.bounds);
    });
    target.focus.focus(window, cx);
    reveal(&target, window, cx);
    window.refresh();
    target.id
}

/// Cuánto mover el contenido para que se vea de `item.0` a `item.1`.
fn reveal_offset(item: (f32, f32), view: (f32, f32)) -> f32 {
    let (top, bottom) = (view.0 + REVEAL_MARGIN, view.1 - REVEAL_MARGIN);
    if item.0 < top || item.1 - item.0 > bottom - top {
        top - item.0
    } else if item.1 > bottom {
        bottom - item.1
    } else {
        0.
    }
}

fn reveal(target: &Target, window: &mut Window, cx: &mut App) {
    let item = rect(&target.bounds);
    if let Some((scroll, covered)) = &target.scroll {
        let view = rect(&scroll.bounds());
        let dy = reveal_offset((item.1, item.3), (view.1, view.3 - f32::from(*covered)));
        let offset = scroll.offset();
        let y = (offset.y + px(dy)).clamp(-scroll.max_offset().y, px(0.));
        scroll.set_offset(point(offset.x, y));
        return;
    }
    let view = rect(&target.mask);
    if item.1 >= view.1 && item.3 <= view.3 {
        return;
    }
    // Sin su desplazamiento a mano, se le pide como lo haría la rueda, cuando la ventana ya no
    // esté ocupada.
    let dy = reveal_offset((item.1, item.3), (view.1, view.3));
    let position = target.mask.center();
    window.defer(cx, move |window, cx| {
        window.dispatch_event(
            PlatformInput::Scroll(ScrollEvent {
                position,
                delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
                ..Default::default()
            }),
            cx,
        );
    });
}

/// Mueve el foco. `None` si no hay nada hacia ese lado.
pub(super) fn step(direction: Direction, window: &mut Window, cx: &mut App) -> Option<ElementId> {
    let Some(from) = focused(window) else {
        return ensure(window, cx);
    };
    let targets = with(|r| r.targets.clone());
    let rects: Vec<_> = targets.iter().map(|t| rect(&t.bounds)).collect();
    let next = nearest_towards(rect(&from.bounds), &rects, direction)?;
    Some(choose(targets[next].clone(), window, cx))
}

/// Si nada tiene el foco, lo pone cerca de donde estaba o en el primer control del contenido.
/// Devuelve el elegido, o `None` si no hacía falta o no hay ninguno.
pub(super) fn ensure(window: &mut Window, cx: &mut App) -> Option<ElementId> {
    if focused(window).is_some() {
        return None;
    }
    let (targets, last) = with(|r| (r.targets.clone(), r.last));
    let rects: Vec<_> = targets.iter().map(|t| rect(&t.bounds)).collect();
    let i = match last {
        Some(last) => nearest(rect(&last), &rects)?,
        None => targets
            .iter()
            .position(|t| t.scroll.is_some())
            .or_else(|| nearest((90., 90., 90., 90.), &rects))?,
    };
    Some(choose(targets[i].clone(), window, cx))
}

/// Pulsa el control elegido como lo haría Intro. Falso si no había ninguno.
pub(super) fn press(window: &mut Window, cx: &mut App) -> bool {
    let Some(target) = focused(window) else {
        return false;
    };
    with(|r| {
        r.in_use = true;
        r.last = Some(target.bounds);
    });
    let Ok(keystroke) = Keystroke::parse("enter") else {
        return false;
    };
    window.dispatch_event(
        PlatformInput::KeyDown(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        }),
        cx,
    );
    window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::*;

    /// Tres columnas y dos filas de 100 × 100 con 10 de separación.
    fn grid() -> Vec<Rect> {
        (0..6)
            .map(|i| {
                let (x, y) = ((i % 3) as f32 * 110., (i / 3) as f32 * 110.);
                (x, y, x + 100., y + 100.)
            })
            .collect()
    }

    #[::core::prelude::v1::test]
    fn the_focus_walks_a_grid_and_stops_at_the_edges() {
        let all = grid();
        let go = |i: usize, direction| nearest_towards(all[i], &all, direction);
        assert_eq!([go(0, Right), go(1, Right), go(2, Right)], [Some(1), Some(2), None]);
        assert_eq!([go(4, Left), go(3, Left)], [Some(3), None]);
        assert_eq!([go(1, Down), go(4, Down)], [Some(4), None]);
        assert_eq!([go(5, Up), go(2, Up)], [Some(2), None]);
    }

    #[::core::prelude::v1::test]
    fn what_is_in_front_wins_over_what_is_closer_diagonally() {
        let from = (0., 0., 100., 40.);
        let front = (300., 0., 400., 40.);
        let diagonal = (110., 90., 210., 130.);
        assert_eq!(nearest_towards(from, &[diagonal, front], Right), Some(1));
        // Cartas encimadas: se avanza de una en una.
        let fan: Vec<Rect> = (0..5)
            .map(|i| (i as f32 * 70., 0., i as f32 * 70. + 100., 150.))
            .collect();
        assert_eq!(nearest_towards(fan[1], &fan, Right), Some(2));
        assert_eq!(nearest_towards(fan[1], &fan, Left), Some(0));
        let tilted = [(0., 6., 100., 156.), (70., 0., 170., 150.), (0., 300., 100., 500.)];
        assert_eq!(nearest_towards(tilted[1], &tilted, Down), Some(2));
        assert_eq!(nearest_towards(from, &[], Down), None);
        assert_eq!(nearest_towards(from, &[from], Down), None);
    }

    #[::core::prelude::v1::test]
    fn the_side_bar_is_only_reached_sideways() {
        let rail = [(8., 400., 56., 448.), (8., 460., 56., 500.)];
        let card = (80., 100., 200., 300.);
        assert_eq!(nearest_towards(card, &rail, Down), None);
        assert_eq!(nearest_towards(rail[0], &rail, Down), Some(1));
        assert_eq!(nearest_towards((80., 380., 200., 460.), &rail, Left), Some(0));
    }

    #[::core::prelude::v1::test]
    fn the_buttons_of_a_card_are_reached_from_the_card() {
        let card = |x: f32| (x, 0., x + 200., 200.);
        let button = |x: f32| (x + 50., 160., x + 150., 190.);
        let all = [card(100.), button(100.), card(310.), button(310.)];
        assert_eq!(nearest_towards((0., 160., 50., 200.), &all, Right), Some(0));
        assert_eq!(nearest_towards(all[0], &all, Down), Some(1));
        assert_eq!(nearest_towards(all[1], &all, Up), Some(0));
        assert_eq!(nearest_towards(all[1], &all, Right), Some(2));
    }

    #[::core::prelude::v1::test]
    fn a_lost_focus_comes_back_nearby() {
        let all = grid();
        assert_eq!(nearest((115., 100., 205., 140.), &all), Some(4));
        assert_eq!(nearest((0., 0., 1., 1.), &[]), None);
    }

    #[::core::prelude::v1::test]
    fn revealing_only_scrolls_what_is_missing() {
        assert_eq!(reveal_offset((100., 200.), (0., 600.)), 0.);
        assert_eq!(reveal_offset((-50., 50.), (0., 600.)), 74.);
        assert_eq!(reveal_offset((550., 650.), (0., 600.)), -74.);
        // Más alto que la vista: se enseña desde arriba.
        assert_eq!(reveal_offset((100., 900.), (0., 600.)), -76.);
    }
}
