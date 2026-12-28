//! «Acomodar pantallas»: qué parte de cada pantalla usa cada jugador en Vista dividida.
//!
//! Aquí está lo que pasa al tocar algo; [`board`] hace las cuentas, [`screens`] trae las pantallas y
//! [`draw`] lo pinta. Solo prepara y guarda el acomodo: las ventanas las mueve
//! `segundo_plano::acomodo` al jugar.

mod board;
mod draw;
mod screens;

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

use gpui_kit::*;
use tessel_core::split_screen::{
    Axis, BorderId, Fitted, Layout, LayoutEditor, Monitor, MonitorSource, Origin, Side,
    SplitLayouts, Template,
};
use tessel_input::gamepad::Direction;

use crate::{
    StartupView,
    idioma::{dividida as i18n, errores},
    state::AppStores,
};
pub(super) use board::arrow;
use board::{Board, Command, Drop};
use screens::Screens;

pub(crate) use screens::{SAMPLES, connected_screens};

use super::sofa;

pub(super) const ICON: &str =
    r#"<rect x="2" y="4" width="20" height="13" rx="2"/><path d="M12 4v13M12 10.5h10M8 21h8"/>"#;

/// Cuánto hay que mover el mouse para que sea un arrastre y no un clic.
const DRAG_START: f32 = 4.;

/// Los identificadores de lo que recibe el foco por su número.
const PLAYER: &str = "split-player";
const BORDER: &str = "split-border";
const CHOICE: &str = "split-choice";

/// De qué partida es el acomodo: así se guarda.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Subject {
    /// `canonical_id` del juego.
    game: String,
    title: String,
    players: u8,
}

impl Subject {
    fn new(stores: &AppStores, cx: &App) -> Option<Self> {
        let game = stores.selected_game(cx)?;
        Some(Self {
            game: game.canonical_id.clone(),
            title: game.title.clone(),
            players: stores.players(cx),
        })
    }

    fn layout(&self, layouts: &SplitLayouts, monitors: &[Monitor]) -> Option<Fitted> {
        layouts.layout_for(&self.game, self.players, monitors)
    }
}

/// Lo que se está eligiendo para el jugador tomado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choosing {
    Action,
    Swap,
    Screen,
    Neighbor,
    Side(u8),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Held {
    Nothing,
    Player(u8, Choosing),
    Border(BorderId),
}

/// Lo que hace el mouse desde que se pulsa hasta que se suelta. Los puntos son del área de dibujo.
enum Mouse {
    Pressed { spot: Spot, at: (f32, f32) },
    Player { player: u8, at: (f32, f32), drop: Option<(Drop, Layout)> },
    /// `grip`: a qué distancia de la línea se agarró.
    Border { id: BorderId, axis: Axis, grip: i32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Spot {
    Player(u8),
    Border(BorderId),
}

pub struct SplitEditorView {
    stores: AppStores,
    screens: Screens,
    open: bool,
    /// Distinto cada vez que se abre o se cierra: lo que llegue tarde del disco no se mezcla.
    turn: u64,
    subject: Option<Subject>,
    /// Lo guardado. `None` mientras se lee o se escribe en otro hilo.
    layouts: Option<SplitLayouts>,
    /// `None` hasta que se lee lo guardado y se conocen las pantallas.
    editor: Option<LayoutEditor>,
    /// No se pueden ver las pantallas. Lo que se estaba editando se conserva por si vuelven.
    blind: bool,
    /// El acomodo del que se partió está guardado tal cual.
    stored: bool,
    saving: bool,
    /// Se cierra cuando termina de escribirse lo último que se guardó, aunque el editor ya se cerrara.
    writing: Option<flume::Receiver<()>>,
    /// Avisos y por qué no se guardó.
    notices: Vec<String>,
    failure: Option<String>,
    /// La última plantilla elegida: con pocos jugadores varias dan lo mismo.
    template: Option<Template>,
    held: Held,
    mouse: Option<Mouse>,
    focus: FocusHandle,
    /// Lo que debe recibir el foco cuando se dibuje.
    wanted: Option<ElementId>,
    /// Adonde vuelve el foco al cerrar.
    back_to: Option<FocusHandle>,
    handles: RefCell<HashMap<ElementId, FocusHandle>>,
    /// Lo que recibe el foco en este dibujado y dónde está, para las flechas.
    /// Cierto si el control se desplaza con el contenido.
    places: Rc<RefCell<Vec<(FocusHandle, Bounds<Pixels>, bool)>>>,
    /// El área de dibujo del último dibujado.
    area: Rc<Cell<Option<Bounds<Pixels>>>>,
    scroll: ScrollHandle,
    /// Avisa cuando la ventana vuelve a estar delante.
    activation: Option<Subscription>,
}

impl SplitEditorView {
    pub fn new(stores: AppStores, startup: StartupView, cx: &mut Context<Self>) -> Self {
        cx.observe(&stores.theme_atmosphere, |_, _, cx| cx.notify()).detach();
        cx.observe(&stores.perfiles, |_, _, cx| cx.notify()).detach();
        let mut view = Self {
            stores,
            screens: Screens::System,
            open: false,
            turn: 0,
            subject: None,
            layouts: None,
            editor: None,
            blind: false,
            stored: false,
            saving: false,
            writing: None,
            notices: Vec::new(),
            failure: None,
            template: None,
            held: Held::Nothing,
            mouse: None,
            focus: cx.focus_handle(),
            wanted: None,
            back_to: None,
            handles: RefCell::default(),
            places: Rc::default(),
            area: Rc::default(),
            scroll: ScrollHandle::new(),
            activation: None,
        };
        if let StartupView::Dividida(i) = startup {
            view.show_sample(SAMPLES[usize::from(i)], cx);
        }
        view
    }

    /// Abre una vista de captura, ya con lo suyo tomado.
    fn show_sample(&mut self, (name, players): (&str, u8), cx: &App) {
        let (screens, layout) = screens::sample(name, players);
        self.screens = screens;
        self.open = true;
        self.subject = Subject::new(&self.stores, cx);
        self.layouts = Some(SplitLayouts::open(None).0);
        self.blind = layout.is_none();
        self.editor = layout.map(LayoutEditor::new);
        self.wanted = Some((PLAYER, 0usize).into());
        match name {
            "tomado" => self.take_player(0),
            "borde" => {
                if let Some(border) = self.layout().and_then(|layout| layout.borders().into_iter().next()) {
                    self.take_border(border.id);
                }
            }
            "adaptada" => {
                let idioma = self.stores.idioma(cx);
                self.notices
                    .push(i18n::AVISO_ADAPTADO_GUARDADO.get(idioma).to_owned());
            }
            _ => {}
        }
    }

    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    /// Distinto en cada estado al que se puede volver.
    pub(super) fn screen(&self) -> u8 {
        if !self.open {
            return 0;
        }
        match self.held {
            Held::Nothing => 1,
            Held::Border(_) => 2,
            Held::Player(_, Choosing::Action) => 3,
            Held::Player(_, Choosing::Swap) => 4,
            Held::Player(_, Choosing::Screen) => 5,
            Held::Player(_, Choosing::Neighbor) => 6,
            Held::Player(_, Choosing::Side(_)) => 7,
        }
    }

    // ---- Abrir, cerrar y guardar ----

    pub(super) fn open(&mut self, back_to: FocusHandle, window: &mut Window, cx: &mut Context<Self>) {
        let Some(subject) = Subject::new(&self.stores, cx) else {
            return;
        };
        self.forget();
        self.open = true;
        self.subject = Some(subject);
        self.back_to = Some(back_to);
        self.focus.focus(window, cx);
        cx.notify();
        let (turn, dir, idioma) = (self.turn, self.stores.split_dir.clone(), self.stores.idioma(cx));
        let writing = self.writing.clone();
        cx.spawn_in(window, async move |this, cx| {
            let read = cx.background_executor().spawn(async move {
                // Sin esto se leería lo de antes, y lo que se guarde ahora se podría perder.
                if let Some(writing) = writing {
                    let _ = writing.recv_async().await;
                }
                SplitLayouts::open_typed(dir.as_deref())
            });
            let (layouts, warning) = read.await;
            let warning = warning.map(|notice| errores::aviso_apertura_dividida(idioma, &notice));
            let _ = this.update(cx, |this, cx| this.loaded(turn, layouts, warning, cx));
        })
        .detach();
    }

    /// Olvida la edición anterior.
    fn forget(&mut self) {
        self.turn += 1;
        self.open = false;
        self.subject = None;
        self.layouts = None;
        self.editor = None;
        self.blind = false;
        self.stored = false;
        self.saving = false;
        self.notices.clear();
        self.failure = None;
        self.template = None;
        self.held = Held::Nothing;
        self.mouse = None;
        self.wanted = None;
        self.activation = None;
        self.scroll.set_offset(Default::default());
    }

    fn loaded(
        &mut self,
        turn: u64,
        layouts: SplitLayouts,
        warning: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if turn != self.turn {
            // Ya se cerró: el aviso de un archivo apartado no se vuelve a dar, así que no se pierde.
            if let Some(warning) = warning {
                self.tell(&warning, cx);
            }
            return;
        }
        self.notices.extend(warning);
        self.layouts = Some(layouts);
        self.look_at_screens(cx);
    }

    /// Un aviso en la ventana, para cuando el editor ya no está.
    fn tell(&self, text: &str, cx: &mut Context<Self>) {
        self.stores.session.update(cx, |session, cx| {
            session.add_notice(text);
            cx.notify();
        });
    }

    /// Lee las pantallas de ahora. Con el editor vacío empieza la edición; si no, la ajusta.
    fn look_at_screens(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let Some(monitors) = self.screens.monitors() else {
            self.let_go();
            self.blind = true;
            return;
        };
        self.blind = false;
        if let Some(editor) = &self.editor {
            if screens::unchanged(editor.layout(), &monitors) {
                return;
            }
            self.let_go();
            let Some(editor) = &self.editor else { return };
            if let Some((editor, stored)) = screens::refit(editor, self.stored, &monitors) {
                let idioma = self.stores.idioma(cx);
                let msg = i18n::AVISO_PANTALLAS_CAMBIARON.get(idioma);
                self.editor = Some(editor);
                self.stored = stored;
                self.notices.retain(|notice| notice != msg);
                self.notices.push(msg.to_owned());
                self.regain_focus(cx);
            }
            return;
        }
        let (Some(subject), Some(layouts)) = (&self.subject, &self.layouts) else {
            return;
        };
        match subject.layout(layouts, &monitors) {
            Some(Fitted { layout, origin }) => {
                self.editor = Some(LayoutEditor::new(layout));
                self.stored = origin == Origin::Saved;
                if origin == Origin::Adapted {
                    let idioma = self.stores.idioma(cx);
                    self.notices
                        .push(i18n::AVISO_ADAPTADO_GUARDADO.get(idioma).to_owned());
                }
                self.regain_focus(cx);
            }
            None => self.blind = true,
        }
    }

    fn can_save(&self) -> bool {
        let pending = self.editor.as_ref().is_some_and(|editor| editor.changed() || !self.stored);
        pending && !self.blind && !self.saving
    }

    /// Guarda en otro hilo y cierra cuando ya está en disco. Si falla, el editor sigue como estaba.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.release();
        if !self.can_save() {
            return;
        }
        let Some(layout) = self.layout().cloned() else { return };
        let Some(subject) = self.subject.clone() else { return };
        let Some(mut layouts) = self.layouts.take() else { return };
        self.saving = true;
        let (written, writing) = flume::bounded::<()>(1);
        self.writing = Some(writing);
        self.failure = None;
        cx.notify();
        let turn = self.turn;
        let idioma = self.stores.idioma(cx);
        cx.spawn_in(window, async move |this, cx| {
            let title = subject.title.clone();
            let write = cx.background_executor().spawn(async move {
                let _written = written;
                let result = layouts
                    .save_typed(&subject.game, &layout)
                    .map(|notice| notice.map(|n| errores::aviso_apertura_dividida(idioma, &n)))
                    .map_err(|error| errores::formatear_anyhow(idioma, &error));
                (layouts, layout, result)
            });
            let (layouts, layout, result) = write.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let idioma = this.stores.idioma(cx);
                if let Ok(Some(warning)) = &result {
                    this.tell(warning, cx);
                }
                if turn != this.turn {
                    if let Err(error) = result {
                        this.tell(&i18n::no_se_guardo_juego(idioma, &title, &error), cx);
                    }
                    return;
                }
                this.saved(layouts, layout, result.map(|_| ()), window, cx);
            });
        })
        .detach();
    }

    fn saved(
        &mut self,
        layouts: SplitLayouts,
        layout: Layout,
        result: Result<(), String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.layouts = Some(layouts);
        self.saving = false;
        cx.notify();
        if let Err(error) = result {
            let idioma = self.stores.idioma(cx);
            self.failure = Some(i18n::no_se_guardo_sigue_aqui(idioma, &error));
            return;
        }
        self.stored = true;
        let Some(editor) = &mut self.editor else { return };
        editor.mark_saved(layout);
        // Lo que se cambió mientras se guardaba todavía no está guardado.
        if !editor.changed() && !editor.is_dragging() {
            self.close(window, cx);
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.forget();
        if let Some(focus) = self.back_to.take() {
            focus.focus(window, cx);
        }
        cx.notify();
    }

    /// Escape y «Volver»: cancela el arrastre, suelta lo tomado o, sin nada, cierra sin guardar. Falso
    /// si no estaba abierto.
    pub(super) fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.open {
            return false;
        }
        if self.mouse.is_some() || self.held != Held::Nothing {
            self.let_go();
            cx.notify();
        } else {
            self.close(window, cx);
        }
        true
    }

    // ---- Tomar y soltar ----

    fn layout(&self) -> Option<&Layout> {
        self.editor.as_ref().map(LayoutEditor::layout)
    }

    fn take_player(&mut self, player: u8) {
        self.release();
        self.held = Held::Player(player, Choosing::Action);
        self.wanted = Some((CHOICE, 0usize).into());
    }

    fn take_border(&mut self, id: BorderId) {
        self.release();
        self.wanted = self.border_element(&id);
        self.held = Held::Border(id);
    }

    fn choose(&mut self, player: u8, choosing: Choosing, cx: &mut Context<Self>) {
        self.held = Held::Player(player, choosing);
        self.wanted = Some((CHOICE, 0usize).into());
        cx.notify();
    }

    /// Suelta lo tomado donde está y devuelve el foco a ello.
    fn release(&mut self) {
        self.mouse = None;
        if let Some(editor) = &mut self.editor {
            editor.end_drag();
        }
        match std::mem::replace(&mut self.held, Held::Nothing) {
            Held::Nothing => {}
            Held::Player(player, _) => self.wanted = Some((PLAYER, usize::from(player)).into()),
            Held::Border(id) => self.wanted = self.border_element(&id),
        }
    }

    /// Lo suelta sin dejar rastro: un borde vuelve a donde estaba.
    fn let_go(&mut self) {
        if let Some(editor) = &mut self.editor {
            editor.cancel_drag();
        }
        self.release();
    }

    /// Los bordes no tienen nombre propio: se conocen por su número en este acomodo.
    fn border_element(&self, id: &BorderId) -> Option<ElementId> {
        let i = self.layout()?.borders().iter().position(|border| border.id == *id)?;
        Some((BORDER, i).into())
    }

    /// Cambia el acomodo. Lo tomado se suelta: puede que ya no exista.
    fn edit(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut LayoutEditor) -> bool) -> bool {
        self.release();
        cx.notify();
        self.editor.as_mut().is_some_and(change)
    }

    fn apply_drop(&mut self, player: u8, drop: Drop, cx: &mut Context<Self>) {
        self.edit(cx, |editor| match drop {
            Drop::Swap(other) => editor.swap(player, other),
            Drop::Screen(monitor) => editor.move_to_monitor(player, monitor),
            Drop::Beside(neighbor, side) => editor.place_beside(player, neighbor, side),
        });
        self.wanted = Some((PLAYER, usize::from(player)).into());
    }

    fn apply_template(&mut self, template: Template, cx: &mut Context<Self>) {
        self.edit(cx, |editor| {
            let screen = board::template_screen(editor.layout());
            editor.apply(template, screen)
        });
        self.template = Some(template);
    }

    /// Mueve el borde tomado. Todo lo que se mueva hasta soltarlo se deshace de una vez.
    fn push_border(&mut self, forward: bool, guide: bool, cx: &mut Context<Self>) {
        if let (Held::Border(id), Some(editor)) = (&self.held, &mut self.editor)
            && let Some(place) = board::pushed(editor.layout(), id, forward, guide)
        {
            editor.drag_border(id, place, false);
            cx.notify();
        }
    }

    fn held_axis(&self) -> Option<Axis> {
        let Held::Border(id) = &self.held else { return None };
        Some(self.layout()?.border(id)?.axis)
    }

    /// Lo que el mando hace al moverse. Falso si no hay un borde tomado: entonces mueve el foco.
    pub(super) fn pad_step(&mut self, direction: Direction, cx: &mut Context<Self>) -> bool {
        let Some(axis) = self.held_axis().filter(|_| self.open) else {
            return false;
        };
        if let Some(Command::Push { forward, guide }) = board::push(direction, axis, false) {
            self.push_border(forward, guide, cx);
        }
        true
    }

    // ---- Teclado ----

    fn key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Con esto abierto, nada llega a la búsqueda ni al tablero.
        cx.stop_propagation();
        let Some(command) = board::command(&ev.keystroke, self.held_axis()) else {
            return;
        };
        match command {
            Command::Undo => {
                self.edit(cx, LayoutEditor::undo);
            }
            Command::Redo => {
                self.edit(cx, LayoutEditor::redo);
            }
            Command::Save => self.save(window, cx),
            Command::Back => {
                self.back(window, cx);
            }
            Command::Walk(direction) => self.walk(direction, window, cx),
            Command::Push { forward, guide } => self.push_border(forward, guide, cx),
        }
    }

    fn walk(&mut self, direction: Direction, window: &mut Window, cx: &mut Context<Self>) {
        let places = self.places.borrow().clone();
        let Some((_, from, _)) = places.iter().find(|(focus, ..)| focus.is_focused(window)) else {
            // Sin pantallas a la vista no hay jugadores: queda «Cancelar».
            match places.first().filter(|_| self.blind) {
                Some((focus, ..)) => focus.focus(window, cx),
                None => self.regain_focus(cx),
            }
            return;
        };
        let all: Vec<_> = places.iter().map(|(_, bounds, _)| *bounds).collect();
        if let Some(next) = sofa::towards(from, &all, direction) {
            let (focus, bounds, scrolls) = &places[next];
            focus.focus(window, cx);
            if *scrolls {
                sofa::bring(&self.scroll, px(0.), bounds);
            }
            cx.notify();
        }
    }

    /// Lo que tenía el foco ya no está: pasa al primer jugador.
    pub(super) fn regain_focus(&mut self, cx: &mut Context<Self>) {
        self.wanted = Some((PLAYER, 0usize).into());
        cx.notify();
    }

    fn handle(&self, id: &ElementId, cx: &App) -> FocusHandle {
        let mut handles = self.handles.borrow_mut();
        let new = || cx.focus_handle().tab_index(0).tab_stop(true);
        handles.entry(id.clone()).or_insert_with(new).clone()
    }

    // ---- Mouse ----

    /// Las pantallas a escala, como se dibujan.
    fn board(&self) -> Option<Board> {
        let (layout, area) = (self.layout()?, self.area.get()?);
        Some(Board::new(layout.monitors(), area.size.width.into(), area.size.height.into()))
    }

    fn in_area(&self, position: Point<Pixels>) -> Option<(f32, f32)> {
        let at = position - self.area.get()?.origin;
        Some((at.x.into(), at.y.into()))
    }

    fn mouse_down(&mut self, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        let (Some(at), Some(board), Some(layout)) =
            (self.in_area(ev.position), self.board(), self.layout())
        else {
            return;
        };
        let spot = match board.border_at(layout, at) {
            Some(border) => Spot::Border(border.id),
            None => match board.zone_at(layout, at) {
                Some(zone) => Spot::Player(zone.player),
                None => return,
            },
        };
        self.mouse = Some(Mouse::Pressed { spot, at });
        cx.notify();
    }

    fn mouse_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        if self.mouse.is_none() {
            return;
        }
        if !ev.dragging() {
            // Se soltó fuera de la ventana.
            self.cancel_mouse(cx);
            return;
        }
        let (Some(at), Some(board)) = (self.in_area(ev.position), self.board()) else {
            return;
        };
        if let Some(Mouse::Pressed { spot, at: from }) = &self.mouse {
            if (at.0 - from.0).hypot(at.1 - from.1) < DRAG_START {
                return;
            }
            let (spot, from) = (spot.clone(), *from);
            // Lo que estuviera tomado se queda donde está: este es otro cambio.
            self.release();
            self.wanted = None;
            self.mouse = self.start_drag(spot, from, &board);
        }
        let (Some(mouse), Some(editor)) = (&mut self.mouse, &mut self.editor) else {
            return;
        };
        match mouse {
            Mouse::Pressed { .. } => {}
            Mouse::Player { player, at: chip, drop } => {
                *chip = at;
                let found = board.drop_at(editor.layout(), *player, at);
                *drop = found.and_then(|drop| Some((drop, drop.preview(editor.layout(), *player)?)));
            }
            Mouse::Border { id, axis, grip } => {
                let place = board.place(id.monitor, *axis, at) - *grip;
                editor.drag_border(id, place, true);
            }
        }
        cx.notify();
    }

    fn start_drag(&self, spot: Spot, from: (f32, f32), board: &Board) -> Option<Mouse> {
        Some(match spot {
            Spot::Player(player) => Mouse::Player { player, at: from, drop: None },
            Spot::Border(id) => {
                let border = self.layout()?.border(&id)?;
                let grip = board.place(id.monitor, border.axis, from) - border.place();
                Mouse::Border { id, axis: border.axis, grip }
            }
        })
    }

    fn mouse_up(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        match self.mouse.take() {
            None => {}
            Some(Mouse::Pressed { spot: Spot::Player(player), .. }) => self.press_player(player, cx),
            Some(Mouse::Pressed { spot: Spot::Border(id), .. }) => self.press_border(id),
            Some(Mouse::Player { player, drop, .. }) => {
                if let Some((drop, _)) = drop {
                    self.apply_drop(player, drop, cx);
                }
            }
            Some(Mouse::Border { .. }) => self.release(),
        }
    }

    /// Soltar fuera no cambia nada.
    fn cancel_mouse(&mut self, cx: &mut Context<Self>) {
        match self.mouse.take() {
            Some(Mouse::Border { .. }) => self.let_go(),
            Some(_) => {}
            None => return,
        }
        cx.notify();
    }

    /// Clic o Enter en un jugador: lo toma o, si se buscaba con quién cambiar a otro, lo elige.
    fn press_player(&mut self, player: u8, cx: &mut Context<Self>) {
        cx.notify();
        match self.held {
            Held::Player(own, _) if own == player => self.release(),
            Held::Player(own, Choosing::Swap) => self.apply_drop(own, Drop::Swap(player), cx),
            Held::Player(own, Choosing::Neighbor)
                if self.layout().is_some_and(|layout| !sides(layout, own, player).is_empty()) =>
            {
                self.choose(own, Choosing::Side(player), cx);
            }
            _ => self.take_player(player),
        }
    }

    fn press_border(&mut self, id: BorderId) {
        if self.held == Held::Border(id.clone()) {
            self.release();
        } else {
            self.take_border(id);
        }
    }

    /// Lo que se dibuja: mientras se arrastra a un jugador, cómo quedaría al soltarlo.
    fn shown(&self) -> Option<&Layout> {
        match &self.mouse {
            Some(Mouse::Player { drop: Some((_, layout)), .. }) => Some(layout),
            _ => self.layout(),
        }
    }

    /// El borde que se mueve ahora, con el mouse o tomado.
    fn moving_border(&self) -> Option<&BorderId> {
        match (&self.mouse, &self.held) {
            (Some(Mouse::Border { id, .. }), _) | (_, Held::Border(id)) => Some(id),
            _ => None,
        }
    }
}

/// A qué lados de `neighbor` se puede poner a `player` cambiando algo.
fn sides(layout: &Layout, player: u8, neighbor: u8) -> Vec<Side> {
    let all = [Side::Left, Side::Right, Side::Top, Side::Bottom];
    let works = |side: &Side| Drop::Beside(neighbor, *side).preview(layout, player).is_some();
    all.into_iter().filter(works).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(id: &str, x: i32, w: i32, h: i32) -> Monitor {
        Monitor { id: id.to_owned(), x, y: 0, w, h, primary: x == 0 }
    }

    fn subject(game: &str, players: u8) -> Subject {
        Subject { game: game.to_owned(), title: "Juego".to_owned(), players }
    }

    #[::core::prelude::v1::test]
    fn each_game_and_number_of_players_keeps_its_own_layout() {
        let dir = tempfile::tempdir().unwrap();
        let screens = [monitor("a", 0, 1920, 1080), monitor("b", -1080, 1080, 1920)];
        let mine = subject("steam:1 «Ñandú»", 3);
        let mut layout = Layout::equal(&screens, 3).unwrap();
        assert!(layout.move_to_monitor(2, 1));
        let (mut layouts, warning) = SplitLayouts::open(Some(dir.path()));
        assert_eq!(warning, None);
        assert_eq!(mine.layout(&layouts, &screens).unwrap().origin, Origin::Default);
        layouts.save(&mine.game, &layout).unwrap();

        // Otra sesión lo encuentra; con otros jugadores u otro juego, no.
        let (layouts, _) = SplitLayouts::open(Some(dir.path()));
        let found = mine.layout(&layouts, &screens).unwrap();
        assert_eq!((found.origin, found.layout.zones()), (Origin::Saved, layout.zones()));
        for other in [subject(&mine.game, 2), subject("steam:1", 3)] {
            assert_eq!(other.layout(&layouts, &screens).unwrap().origin, Origin::Default);
        }
        // Sin la segunda pantalla se ajusta; sin ninguna, o con demasiados jugadores, no hay acomodo.
        assert_eq!(mine.layout(&layouts, &screens[..1]).unwrap().origin, Origin::Adapted);
        assert_eq!(mine.layout(&layouts, &[]), None);
        assert_eq!(mine.layout(&layouts, &[monitor("a", 0, 0, 1080)]), None);
        for players in [0, 9] {
            assert_eq!(subject(&mine.game, players).layout(&layouts, &screens), None);
        }
    }

    #[::core::prelude::v1::test]
    fn a_damaged_file_is_kept_and_a_temporary_session_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let screens = [monitor("a", 0, 1920, 1080)];
        let layout = Layout::equal(&screens, 2).unwrap();
        std::fs::write(dir.path().join("split_layouts.toml"), "esto no = [ es un acomodo").unwrap();
        let (mut layouts, warning) = SplitLayouts::open(Some(dir.path()));
        assert!(warning.is_some());
        layouts.save("juego", &layout).unwrap();
        let kept = std::fs::read_dir(dir.path()).unwrap().flatten();
        let kept = kept.filter(|entry| {
            std::fs::read_to_string(entry.path()).is_ok_and(|text| text.starts_with("esto no"))
        });
        assert_eq!(kept.count(), 1);
        // Sin carpeta no se confirma un guardado que se perdería.
        let (mut temporary, warning) = SplitLayouts::open(None);
        assert_eq!(warning, None);
        assert!(temporary.save("juego", &layout).is_err());
    }

    #[::core::prelude::v1::test]
    fn only_the_sides_that_change_something_are_offered() {
        let layout = Layout::equal(&[monitor("a", 0, 1920, 1080)], 2).unwrap();
        assert_eq!(sides(&layout, 0, 1), [Side::Right, Side::Top, Side::Bottom]);
        assert_eq!(sides(&layout, 1, 0), [Side::Left, Side::Top, Side::Bottom]);
        assert!(sides(&layout, 0, 0).is_empty());
    }
}
