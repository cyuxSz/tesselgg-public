//! Qué controles pueden recorrer el mando en el modo sofá, o Tab y las flechas en cualquiera, y cuál queda en cada
//! dirección.
//!
//! Cada control se apunta con [`SofaTarget::sofa`] mientras se dibuja, así el foco sigue a lo que
//! de verdad está en pantalla. Fuera del modo sofá no se añade nada hasta que alguien usa Tab.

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
    /// Lo que lo desplaza hacia los lados.
    side: Option<ScrollHandle>,
}

#[derive(Default)]
struct Registry {
    /// Se apunta lo que se dibuja: en el modo sofá o mientras se recorre con Tab.
    on: bool,
    couch: bool,
    /// Alguien recorre los controles con Tab. Dura hasta que se usa el ratón.
    tabbing: bool,
    /// Lo último que movió el foco fue un mando o Tab.
    in_use: bool,
    spare: Vec<FocusHandle>,
    focus: HashMap<ElementId, FocusHandle>,
    /// Los focos que ya existían. Aparte: si se guardaran como propios de un control, al pasar el foco a
    /// otro los dos se quedarían con el mismo.
    given: HashMap<ElementId, FocusHandle>,
    /// Los controles a los que solo se llega con Tab, y cuáles se ven.
    tab_only: HashMap<ElementId, FocusHandle>,
    tab_seen: Vec<ElementId>,
    targets: Vec<Target>,
    scroll: Option<(ScrollHandle, Pixels)>,
    side: Option<ScrollHandle>,
    /// El foco o la pantalla cambió y todavía no se dibuja: aún no puede recibir teclas.
    moved: bool,
    /// Lo que se dibuja ahora ya se está yendo.
    leaving: bool,
    /// Dónde estaba el último control elegido, por si desaparece.
    last: Option<Bounds<Pixels>>,
    /// Cuántas capas hay, una encima de otra, contando la ventana.
    layers: usize,
    /// En qué capa se eligió lo último.
    last_layer: usize,
    /// Lo último que se pulsó en cada capa: de ahí salió el panel que tenga encima.
    pressed: Vec<(usize, ElementId)>,
}

impl Registry {
    /// Desde aquí se dibuja otra capa: lo de abajo no recibe el foco.
    fn layer(&mut self) {
        self.targets.clear();
        self.tab_seen.clear();
        self.scroll = None;
        self.side = None;
        self.leaving = false;
        self.moved = false;
        self.layers += 1;
    }

    /// Un panel que se cierra ya no es una capa, aunque se siga dibujando.
    fn panel(&mut self, open: bool) {
        if open {
            self.layer();
        } else {
            self.leaving = true;
        }
    }

    fn press(&mut self, id: ElementId) {
        self.last_layer = self.layers;
        self.pressed.retain(|(layer, _)| *layer < self.layers);
        self.pressed.push((self.layers, id));
    }

    /// Si se cerró la capa donde estaba el foco, el control desde el que se abrió.
    fn way_back(&self) -> Option<&ElementId> {
        let (_, id) = self.pressed.iter().find(|(layer, _)| *layer == self.layers)?;
        (self.last_layer > self.layers).then_some(id)
    }
}

thread_local! {
    static REGISTRY: RefCell<Registry> = RefCell::default();
}

fn with<R>(f: impl FnOnce(&mut Registry) -> R) -> R {
    REGISTRY.with_borrow_mut(f)
}

/// Prepara un dibujado de la ventana.
pub(super) fn begin_frame(couch: bool, cx: &App) {
    with(|r| {
        let on = couch || r.tabbing;
        r.on = on;
        r.couch = couch;
        r.in_use &= on;
        r.layers = 0;
        if on {
            while r.spare.len() < SPARE_FOCUS {
                r.spare.push(cx.focus_handle().tab_index(0).tab_stop(true));
            }
        } else {
            r.targets.clear();
        }
    });
}

/// Si el foco que se ve lo puso un mando o Tab.
pub(super) fn in_use() -> bool {
    with(|r| r.in_use)
}

/// Lado mínimo de lo que se pulsa: con el ratón y, desde lejos, en el modo sofá.
const ZONA: f32 = 32.;
const ZONA_SOFA: f32 = 44.;

/// El alto (o ancho) de un control que en el dibujo mide `lado`.
pub(super) fn zona(lado: f32) -> f32 {
    lado.max(if with(|r| r.couch) { ZONA_SOFA } else { ZONA })
}

/// Lo que hay que agrandar por cada lado la zona de algo que mide `lado`, sin mover lo demás: se
/// pone de relleno y se quita de margen.
pub(super) fn margen(lado: f32) -> f32 {
    (zona(lado) - lado) / 2.
}

/// La pantalla cambió: lo apuntado no vale hasta que se dibuje.
pub(super) fn changed() {
    with(|r| r.moved = true);
}

/// El usuario tomó el ratón. Cierto si hay que volver a dibujar sin lo de Tab.
pub(super) fn rest() -> bool {
    with(|r| {
        r.in_use = false;
        r.pressed.clear();
        if !r.couch {
            r.last = None;
        }
        std::mem::take(&mut r.tabbing)
    })
}

/// Empieza a recorrer con Tab. Cierto si ya está apuntado lo que se ve; si no, falta un dibujado.
pub(super) fn start_tabbing() -> bool {
    with(|r| {
        r.tabbing = true;
        r.on
    })
}

/// Pasa al control siguiente o al anterior, en el orden en que se ven. Lo que está debajo de un
/// panel se salta. `home` es el foco de la ventana, el que queda cuando desaparece el control elegido:
/// desde ahí se sigue cerca de donde estaba. Devuelve el elegido, si el mando también llega a él.
pub(super) fn tab(
    back: bool,
    home: &FocusHandle,
    window: &mut Window,
    cx: &mut App,
) -> Option<ElementId> {
    if home.is_focused(window) && with(|r| r.last.is_some()) {
        return ensure(window, cx);
    }
    let before = window.focused(cx);
    let covered: Vec<FocusHandle> = with(|r| {
        let seen = |(id, focus): &(&ElementId, &FocusHandle)| {
            r.targets.iter().any(|target| target.id == **id || target.focus == **focus)
        };
        let own = r.focus.iter().chain(&r.given).filter(|control| !seen(control));
        let only = r.tab_only.iter().filter(|(id, _)| !r.tab_seen.contains(id));
        own.chain(only).map(|(_, focus)| focus.clone()).collect()
    });
    // Como mucho una vuelta entera: lo tapado y lo que se ve.
    let mut tries = covered.len() + with(|r| r.targets.len() + r.tab_seen.len()) + 1;
    loop {
        if back {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
        let now = window.focused(cx);
        if !now.as_ref().is_some_and(|focus| covered.contains(focus)) {
            break;
        }
        tries -= 1;
        if tries == 0 {
            if let Some(before) = before {
                before.focus(window, cx);
            }
            return None;
        }
    }
    window.refresh();
    let target = focused(window)?;
    Some(choose(target, window, cx))
}

fn marker(f: impl FnOnce(&mut Registry) + 'static) -> impl IntoElement {
    canvas(move |_, _, _| with(f), |_, _, _, _| {})
        .absolute()
        .size_0()
}

/// Primer hijo de la ventana y de cada panel que tapa lo demás: olvida lo apuntado antes.
pub(super) fn only_from_here() -> impl IntoElement {
    marker(Registry::layer)
}

/// Lo mismo, al principio de un panel que se cierra con una animación: mientras se va, lo suyo no
/// recibe el foco. Va siempre con [`panel_end`].
pub(super) fn panel_start(open: bool) -> impl IntoElement {
    marker(move |r| r.panel(open))
}

pub(super) fn panel_end() -> impl IntoElement {
    leaving(false)
}

/// Los controles que siguen se desplazan con `scroll`; `covered` es lo que tapa el tablero abajo.
pub(super) fn scroll_area(scroll: Option<(ScrollHandle, Pixels)>) -> impl IntoElement {
    marker(move |r| r.scroll = scroll)
}

/// Entre dos de estos, los controles también se desplazan hacia los lados.
pub(super) fn side_area(side: Option<ScrollHandle>) -> impl IntoElement {
    marker(move |r| r.side = side)
}

/// Entre dos de estos, lo que se dibuja mientras se cierra no recibe el foco.
pub(super) fn leaving(leaving: bool) -> impl IntoElement {
    marker(move |r| r.leaving = leaving)
}

/// El lugar de un control entre sus vecinos, cuando el elegido se dibuja al final para quedar encima. Va
/// dentro de un `tab_group` y después de `.sofa()`.
pub(super) fn in_order(el: Stateful<Div>, index: usize) -> Stateful<Div> {
    if with(|r| r.on) { el.tab_index(index as isize).tab_group() } else { el }
}

pub(super) trait SofaTarget: Sized {
    /// El mando y Tab pueden llegar a este control. Va después de `.id(…)`.
    fn sofa(self) -> Self;
    /// Igual, con un foco que ya existe.
    fn sofa_focus(self, focus: &FocusHandle) -> Self;
    /// Solo se llega con Tab, y no mientras lo tape un panel.
    fn sofa_tab(self) -> Self;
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
            Some(id) if with(|r| r.on) => {
                with(|r| r.given.insert(id.clone(), focus.clone()));
                el.child(mark(id, focus.clone()))
            }
            _ => el,
        }
    }

    fn sofa_tab(self) -> Self {
        let el = self.tab_index(0);
        let Some(id) = Element::id(&el) else {
            return el;
        };
        let focus = with(|r| {
            if !r.on {
                return None;
            }
            if let Some(focus) = r.tab_only.get(&id) {
                return Some(focus.clone());
            }
            let focus = r.spare.pop()?;
            r.tab_only.insert(id.clone(), focus.clone());
            Some(focus)
        });
        match focus {
            Some(focus) => el.track_focus(&focus).child(marker(move |r| r.tab_seen.push(id))),
            None => el,
        }
    }
}

/// Apunta dónde quedó el control. Con el mismo identificador vale lo último.
fn mark(id: ElementId, focus: FocusHandle) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            let mask = window.content_mask().bounds;
            with(|r| {
                let (scroll, side) = (r.scroll.clone(), r.side.clone());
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
                    side,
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

/// Lo mismo para las flechas del editor de pantallas, dentro de una capa, donde no hay barra lateral.
pub(super) fn towards(
    from: &Bounds<Pixels>,
    all: &[Bounds<Pixels>],
    direction: Direction,
) -> Option<usize> {
    let inside = |bounds: &Bounds<Pixels>| {
        let r = rect(bounds);
        (r.0 + RAIL, r.1, r.2 + RAIL, r.3)
    };
    let all: Vec<_> = all.iter().map(inside).collect();
    nearest_towards(inside(from), &all, direction)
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
        r.last_layer = r.layers;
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

/// Dónde queda un desplazamiento, sin pasarse de su contenido.
fn scrolled(offset: Pixels, max: Pixels, item: (f32, f32), view: (f32, f32)) -> Pixels {
    (offset + px(reveal_offset(item, view))).clamp(-max, px(0.))
}

/// Si lo que se dibuja ahora se desplaza con su lista.
pub(super) fn scrolling() -> bool {
    with(|r| r.scroll.is_some())
}

/// Desplaza una lista lo justo para que se vea algo suyo. `covered` es lo que se tapa abajo.
pub(super) fn bring(scroll: &ScrollHandle, covered: Pixels, bounds: &Bounds<Pixels>) {
    let (item, view) = (rect(bounds), rect(&scroll.bounds()));
    let offset = scroll.offset();
    let view = (view.1, view.3 - f32::from(covered));
    let y = scrolled(offset.y, scroll.max_offset().y, (item.1, item.3), view);
    scroll.set_offset(point(offset.x, y));
}

fn reveal(target: &Target, window: &mut Window, cx: &mut App) {
    let item = rect(&target.bounds);
    if let Some(side) = &target.side {
        let view = rect(&side.bounds());
        let offset = side.offset();
        let x = scrolled(offset.x, side.max_offset().x, (item.0, item.2), (view.0, view.2));
        side.set_offset(point(x, offset.y));
    }
    if let Some((scroll, covered)) = &target.scroll {
        bring(scroll, *covered, &target.bounds);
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

/// Si las flechas pueden mover el foco: está en un control que se recorre, en la ventana o en ninguno.
pub(super) fn can_walk(home: &FocusHandle, window: &Window, cx: &App) -> bool {
    focused(window).is_some() || home.is_focused(window) || window.focused(cx).is_none()
}

/// Si nada tiene el foco, lo devuelve al control que abrió el panel recién cerrado, lo pone cerca de
/// donde estaba o en el primer control del contenido.
/// Devuelve el elegido, o `None` si no hacía falta o no hay ninguno.
pub(super) fn ensure(window: &mut Window, cx: &mut App) -> Option<ElementId> {
    if focused(window).is_some() {
        return None;
    }
    let (targets, last, back) = with(|r| (r.targets.clone(), r.last, r.way_back().cloned()));
    if let Some(target) = back.and_then(|id| targets.iter().find(|t| t.id == id)) {
        return Some(choose(target.clone(), window, cx));
    }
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

/// El control elegido ahora mismo.
pub(super) fn chosen(window: &Window) -> Option<ElementId> {
    focused(window).map(|target| target.id)
}

/// Cómo está el control que alguien confirmó.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    Ready,
    /// Es el elegido, pero falta dibujar lo último que cambió.
    NotDrawn,
    /// Sigue ahí, pero el foco pasó a otro.
    Elsewhere,
    Gone,
}

pub(super) fn place(id: &ElementId, window: &Window) -> Place {
    with(|r| match r.targets.iter().find(|target| target.id == *id) {
        None => Place::Gone,
        Some(target) if !target.focus.is_focused(window) => Place::Elsewhere,
        Some(_) if r.moved => Place::NotDrawn,
        Some(_) => Place::Ready,
    })
}

/// Devuelve el foco a un control que sigue a la vista.
pub(super) fn return_to(id: &ElementId, window: &mut Window, cx: &mut App) {
    if let Some(target) = with(|r| r.targets.iter().find(|target| target.id == *id).cloned()) {
        choose(target, window, cx);
    }
}

/// Pulsa el control elegido como lo haría Intro. Falso si no había ninguno.
pub(super) fn press(window: &mut Window, cx: &mut App) -> bool {
    let Some(target) = focused(window) else {
        return false;
    };
    with(|r| {
        r.in_use = true;
        r.last = Some(target.bounds);
        r.press(target.id);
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
    fn everything_that_is_pressed_has_enough_room() {
        for (on, least) in [(false, 32.), (true, 44.), (false, 32.)] {
            with(|r| r.couch = on);
            for side in [0., 16., 24., 30., 32., 40., 44., 48.] {
                assert_eq!(zona(side), f32::max(side, least));
                assert_eq!(side + 2. * margen(side), zona(side));
            }
        }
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

    #[::core::prelude::v1::test]
    fn a_control_hidden_to_the_side_is_brought_into_view() {
        // La tabla mide 760 y se ven 500: «Al tablero» queda fuera por la derecha.
        let (view, max) = ((100., 600.), px(260.));
        assert_eq!(scrolled(px(0.), max, (740., 846.), view), px(-260.));
        // De vuelta a la izquierda, sin pasarse.
        assert_eq!(scrolled(px(-260.), max, (-160., 40.), view), px(0.));
        // Lo que ya se ve no se mueve.
        assert_eq!(scrolled(px(-50.), max, (200., 300.), view), px(-50.));
        assert_eq!(scrolled(px(0.), px(0.), (200., 300.), view), px(0.));
    }

    #[::core::prelude::v1::test]
    fn a_closing_panel_takes_no_focus_and_gives_it_back_to_its_button() {
        let mut r = Registry::default();
        let id = |name: &'static str| ElementId::from(name);
        let draw = |r: &mut Registry, panels: &[bool]| {
            r.layers = 0;
            r.layer();
            for &open in panels {
                r.panel(open);
                assert_eq!(r.leaving, !open);
                r.leaving = false;
            }
        };
        draw(&mut r, &[]);
        r.press(id("ajustes"));
        assert_eq!(r.way_back(), None);
        // Un panel abierto desde otro panel.
        draw(&mut r, &[true]);
        r.press(id("ambientes"));
        draw(&mut r, &[true, true]);
        r.press(id("retro"));
        assert_eq!(r.way_back(), None);
        draw(&mut r, &[true, false]);
        assert_eq!(r.way_back(), Some(&id("ambientes")));
        r.last_layer = r.layers;
        draw(&mut r, &[false]);
        assert_eq!(r.way_back(), Some(&id("ajustes")));
        r.last_layer = r.layers;
        assert_eq!(r.way_back(), None);
    }
}
