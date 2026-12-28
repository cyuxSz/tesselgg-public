//! Lo que los mandos hacen en la ventana: sentarse, recorrer el modo sofá y volver.

use gpui_kit::*;
use tessel_input::gamepad::{Direction, EAST, PadEvent, PadNotice, PadReader, SOUTH};

use super::MainWindow;
use crate::{
    mandos,
    state::{ControllerStore, DockState, Link, NavSection, notice_text},
    views::{session_dock::PlaySubject, sofa::{self, Place}},
};

/// Lo que hace un botón en el modo sofá.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SofaButton {
    Choose,
    Back,
}

/// El botón de abajo elige y el de la derecha vuelve, tengan la letra que tengan. Si llegan
/// juntos gana elegir.
fn sofa_button(buttons: u16) -> Option<SofaButton> {
    if buttons & SOUTH != 0 {
        Some(SofaButton::Choose)
    } else if buttons & EAST != 0 {
        Some(SofaButton::Back)
    } else {
        None
    }
}

/// Veces que se espera a que el control confirmado pueda recibir la pulsación.
const PRESS_TRIES: u8 = 4;

/// Lo que se confirmó con el botón: solo vale para ese control, en esa pantalla, en ese turno y con
/// el mismo juego en el tablero.
#[derive(Clone)]
struct Confirmed {
    turn: Option<u64>,
    screen: Screen,
    play: Option<PlaySubject>,
    control: ElementId,
}

/// Dónde está el usuario. «Volver» siempre cambia algo de esto, salvo que no haya adónde.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Screen {
    section: NavSection,
    dock: DockState,
    teso: u8,
    split: u8,
    settings: bool,
    filters: bool,
    search: bool,
    modes: bool,
    collection: bool,
}

/// Qué hacer con una confirmación cuando le llega el momento.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Press,
    /// Falta dibujar el foco.
    Wait,
    /// Otro mando movió el foco: vuelve al control confirmado.
    Return,
    Drop,
}

/// `same`: siguen siendo el mismo turno, la misma pantalla y el mismo juego.
fn next_step(same: bool, place: Place, tries: u8) -> Step {
    match place {
        _ if !same => Step::Drop,
        Place::Gone => Step::Drop,
        Place::Ready => Step::Press,
        _ if tries == 0 => Step::Drop,
        Place::NotDrawn => Step::Wait,
        Place::Elsewhere => Step::Return,
    }
}

/// Corre cuando lo que cambió ya se dibujó: el primer aviso llega antes de dibujar y el segundo,
/// después.
pub(super) fn after_draw(
    window: &mut Window,
    cx: &mut Context<MainWindow>,
    then: impl FnOnce(&mut MainWindow, &mut Window, &mut Context<MainWindow>) + 'static,
) {
    window.refresh();
    cx.on_next_frame(window, move |_, window, cx| {
        window.refresh();
        cx.on_next_frame(window, then);
    });
}

impl MainWindow {
    /// Arranca el hilo de lectura y atiende lo que cuenta. Se llama una vez, con la ventana lista.
    pub(super) fn start_pads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.on_focus_lost(window, |this, window, cx| {
            if this.split_editor.read(cx).is_open() {
                this.split_editor.update(cx, |editor, cx| editor.regain_focus(cx));
            } else {
                this.focus_handle.focus(window, cx);
            }
            this.settle_sofa_focus(window, cx);
        })
        .detach();
        let active = window.is_window_active();
        self.controller(cx, |controller| controller.set_window_active(active));
        cx.observe_window_activation(window, |this, window, cx| {
            let active = window.is_window_active();
            this.controller(cx, |controller| controller.set_window_active(active));
        })
        .detach();

        // Las pruebas con ventana no dependen de los mandos de la PC.
        if cfg!(test) {
            self.controller(cx, ControllerStore::no_source);
            return;
        }
        let (tx, rx) = flume::unbounded();
        let reader = PadReader::start_with(mandos::source, move |turn, event| {
            let _ = tx.send((turn, event));
        });
        match reader {
            Ok(reader) => self.controller(cx, |controller| controller.attach(reader)),
            Err(error) => {
                self.controller(cx, ControllerStore::no_source);
                let idioma = self.stores.idioma(cx);
                self.notify_once(
                    crate::idioma::general::no_se_pudieron_leer_mandos(idioma, &error.to_string()),
                    cx,
                );
                return;
            }
        }
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(first) = rx.recv_async().await {
                let events: Vec<_> = std::iter::once(first).chain(rx.try_iter()).collect();
                let handled = this.update_in(cx, |this, window, cx| {
                    for (turn, event) in events {
                        this.on_pad_event(turn, event, window, cx);
                    }
                });
                if handled.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn controller(
        &self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut ControllerStore),
    ) {
        self.stores.controller.update(cx, |controller, cx| {
            change(controller);
            cx.notify();
        });
    }

    /// Un aviso que no tapa otro que siga a la vista.
    fn notify_once(&self, text: String, cx: &mut Context<Self>) {
        self.stores.session.update(cx, |session, cx| {
            session.notice.get_or_insert(text);
            cx.notify();
        });
    }

    fn on_pad_event(
        &mut self,
        turn: u64,
        event: PadEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let fresh = self.stores.controller.update(cx, |controller, cx| {
            cx.notify();
            controller.hear(turn, &event)
        });
        if !fresh {
            return;
        }
        let session = self.stores.session.clone();
        if let PadEvent::Pressed { slot, .. } | PadEvent::Moved { slot, .. } = event
            && session.read(cx).last_pad != Some(slot)
        {
            session.update(cx, |session, cx| {
                session.last_pad = Some(slot);
                cx.notify();
            });
        }
        match event {
            PadEvent::Seen { slot, model, .. } => {
                let kind = model.into();
                let known = session.read(cx).pads[slot] == Some(kind);
                if !known {
                    session.update(cx, |session, cx| {
                        session.pad_seen(slot, kind);
                        cx.notify();
                    });
                }
            }
            PadEvent::Gone { slot } => session.update(cx, |session, cx| {
                session.pad_gone(slot);
                cx.notify();
            }),
            PadEvent::Stranger { slot } => session.update(cx, |session, cx| {
                session.pad_replaced(slot);
                cx.notify();
            }),
            PadEvent::Lookalike { slot } => session.update(cx, |session, cx| {
                session.pad_lookalike(slot);
                cx.notify();
            }),
            PadEvent::Notice(notice) => {
                if notice == PadNotice::Unavailable {
                    self.controller(cx, ControllerStore::no_source);
                    session.update(cx, |_, cx| cx.notify());
                }
                let idioma = self.stores.idioma(cx);
                if let Some(text) = notice_text(notice, idioma) {
                    self.notify_once(text.to_owned(), cx);
                }
            }
            // Mientras no se confirme quién es, solo sirve para contestar.
            PadEvent::Pressed { slot, buttons } if session.read(cx).unsure[slot] => {
                let (link, question) = session.update(cx, |session, cx| {
                    cx.notify();
                    (session.unsure_pressed(slot, buttons), session.question_id)
                });
                if link.is_none() {
                    // La pregunta se dibuja en el próximo cuadro; antes nadie puede contestarla.
                    cx.on_next_frame(window, move |_, window, cx| {
                        cx.on_next_frame(window, move |this, _, cx| {
                            this.stores
                                .session
                                .update(cx, |session, _| session.question_shown(question));
                        });
                        window.refresh();
                    });
                }
                if link == Some(Link::Full) {
                    let idioma = self.stores.idioma(cx);
                    self.notify_once(
                        crate::idioma::mandos::ASIENTOS_LLENOS.get(idioma).to_owned(),
                        cx,
                    );
                }
            }
            PadEvent::Moved { slot, .. } if session.read(cx).unsure[slot] => {}
            PadEvent::Pressed { slot, buttons } => {
                if session.read(cx).seat_of_pad(slot).is_some() {
                    self.sofa_press(buttons, window, cx);
                    return;
                }
                // La pulsación que vincula no hace nada más.
                let link = session.update(cx, |session, cx| {
                    let link = session.link_pad(slot);
                    if matches!(link, Link::New(_)) {
                        cx.notify();
                    }
                    link
                });
                if link == Link::Full {
                    let idioma = self.stores.idioma(cx);
                    self.notify_once(
                        crate::idioma::mandos::ASIENTOS_LLENOS.get(idioma).to_owned(),
                        cx,
                    );
                }
            }
            PadEvent::Moved { slot, direction } => {
                if session.read(cx).seat_of_pad(slot).is_some() {
                    self.sofa_step(direction, window, cx);
                }
            }
            PadEvent::State { .. } | PadEvent::Rumble { .. } => {}
        }
    }

    fn sofa_on(&self, window: &Window, cx: &App) -> bool {
        self.stores.theme_atmosphere.read(cx).couch_mode
            && window.is_window_active()
            && self.stores.controller.read(cx).reading()
    }

    fn sofa_step(&mut self, direction: Direction, window: &mut Window, cx: &mut Context<Self>) {
        if !self.sofa_on(window, cx) {
            return;
        }
        // Con un borde tomado, el mando lo mueve a él y no al foco.
        if self.split_editor.update(cx, |editor, cx| editor.pad_step(direction, cx)) {
            return;
        }
        self.walk(direction, window, cx);
    }

    /// Una flecha del teclado. En un campo de texto, o en lo que no se recorre así, no mueve nada.
    pub(super) fn arrow(&mut self, direction: Direction, window: &mut Window, cx: &mut Context<Self>) {
        // Sin nada elegido, abajo sigue saliendo del abanico.
        if !sofa::in_use() && direction == Direction::Down && self.fan_to_all(cx) {
            return;
        }
        let walk = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            if sofa::can_walk(&this.focus_handle, window, cx) {
                this.walk(direction, window, cx);
            }
        };
        if sofa::start_tabbing() {
            walk(self, window, cx);
        } else {
            // Todavía no se apuntó qué hay en pantalla.
            after_draw(window, cx, walk);
        }
    }

    /// Tras soltar Intro o Espacio en una carta, lo siguiente es jugar.
    pub(super) fn after_choosing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.library_view.update(cx, |view, _| std::mem::take(&mut view.chosen_by_key)) {
            self.session_dock.update(cx, |dock, cx| dock.focus_play(window, cx));
        }
    }

    fn walk(&mut self, direction: Direction, window: &mut Window, cx: &mut Context<Self>) {
        match sofa::step(direction, window, cx) {
            Some(id) => self.library_view.update(cx, |view, cx| view.sofa_focus(&id, cx)),
            // Debajo del abanico está «Todos», igual que con la flecha abajo.
            None if direction == Direction::Down && self.fan_to_all(cx) => {
                self.settle_sofa_focus(window, cx);
            }
            None => {}
        }
    }

    fn sofa_press(&mut self, buttons: u16, window: &mut Window, cx: &mut Context<Self>) {
        if !self.sofa_on(window, cx) {
            return;
        }
        match sofa_button(buttons) {
            Some(SofaButton::Choose) => {
                // Se decide aquí: lo que otro mando mueva después no cambia qué se pulsa.
                let Some(control) = sofa::chosen(window) else {
                    after_draw(window, cx, |_, window, cx| {
                        sofa::ensure(window, cx);
                    });
                    return;
                };
                let confirmed = Confirmed {
                    turn: self.stores.controller.read(cx).turn(),
                    screen: self.screen(cx),
                    play: self.session_dock.read(cx).play_subject(cx),
                    control,
                };
                self.press_confirmed(confirmed, PRESS_TRIES, window, cx);
            }
            Some(SofaButton::Back) => {
                self.go_back(window, cx);
                self.settle_sofa_focus(window, cx);
            }
            None => {}
        }
    }

    fn screen(&self, cx: &App) -> Screen {
        Screen {
            section: self.section,
            dock: self.stores.session.read(cx).dock,
            teso: self.teso.read(cx).pantalla(),
            split: self.split_editor.read(cx).screen(),
            settings: self.settings_open,
            filters: self.filters_open,
            search: self.search_motion.expanded,
            modes: self.modes_modal.read(cx).open,
            collection: self.library_view.read(cx).collection_open(),
        }
    }

    /// Pulsa el control confirmado si, llegado el momento, los mandos siguen siendo de esta ventana
    /// y la pantalla es la misma. Los controles escuchan a esta misma vista: se pulsan cuando ya no
    /// está ocupada.
    fn press_confirmed(
        &self,
        confirmed: Confirmed,
        tries: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = cx.entity();
        window.defer(cx, move |window, cx| {
            let this = view.read(cx);
            let same = this.sofa_on(window, cx)
                && this.stores.controller.read(cx).turn() == confirmed.turn
                && this.screen(cx) == confirmed.screen
                && this.session_dock.read(cx).play_subject(cx) == confirmed.play;
            let step = next_step(same, sofa::place(&confirmed.control, window), tries);
            match step {
                Step::Drop => {
                    if same {
                        view.update(cx, |this, cx| this.settle_sofa_focus(window, cx));
                    }
                }
                Step::Wait | Step::Return => {
                    if step == Step::Return {
                        sofa::return_to(&confirmed.control, window, cx);
                    }
                    view.update(cx, |_, cx| {
                        after_draw(window, cx, move |this, window, cx| {
                            this.press_confirmed(confirmed, tries - 1, window, cx);
                        });
                    });
                }
                Step::Press => {
                    if !sofa::press(window, cx) {
                        return;
                    }
                    view.update(cx, |this, cx| {
                        this.after_choosing(window, cx);
                        this.settle_sofa_focus(window, cx);
                    });
                }
            }
        });
    }

    /// Cuando lo que cambió ya se dibujó, deja el foco en algo que esté a la vista.
    fn settle_sofa_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.stores.theme_atmosphere.read(cx).couch_mode {
            return;
        }
        sofa::changed();
        after_draw(window, cx, |this, window, cx| {
            if sofa::in_use()
                && let Some(id) = sofa::ensure(window, cx)
            {
                this.library_view.update(cx, |view, cx| view.sofa_focus(&id, cx));
            }
        });
    }

    /// Si «Volver» haría algo ahora mismo.
    pub(super) fn can_go_back(&self, cx: &App) -> bool {
        self.settings_open
            || self.filters_open
            || self.search_motion.expanded
            || self.section != NavSection::Bibliotecas
            || self.teso.read(cx).abierto()
            || self.split_editor.read(cx).is_open()
            || self.modes_modal.read(cx).open
            || self.stores.session.read(cx).dock.is_open()
            || self.library_view.read(cx).collection_open()
    }

    /// Botón derecho del mando: cierra lo de encima y, sin nada encima, vuelve a la pantalla anterior.
    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.teso.update(cx, |teso, cx| teso.volver(window, cx))
            || self.split_editor.update(cx, |editor, cx| editor.back(window, cx))
        {
            return;
        }
        if self.modes_modal.read(cx).open {
            self.modes_modal.update(cx, |modal, cx| modal.close(cx));
        } else if self.settings_open || self.filters_open {
            self.step_back(window, cx);
        } else if self.search_motion.expanded {
            self.leave_search(cx);
        } else if self.step_back(window, cx) {
            // Cerró el menú del tablero o lo bajó.
        } else if self.section == NavSection::Mandos
            && self.controller_lab.update(cx, |lab, cx| lab.close_seat(cx))
        {
            cx.notify();
        } else if self.section != NavSection::Bibliotecas {
            self.section = NavSection::Bibliotecas;
            cx.notify();
        } else {
            self.library_view.update(cx, |view, cx| view.close_collection(cx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn a_confirmation_only_presses_the_control_it_was_for() {
        assert_eq!(next_step(true, Place::Ready, PRESS_TRIES), Step::Press);
        assert_eq!(next_step(true, Place::NotDrawn, PRESS_TRIES), Step::Wait);
        // Otro mando movió el foco: no se pulsa el otro control.
        assert_eq!(next_step(true, Place::Elsewhere, PRESS_TRIES), Step::Return);
        // Desapareció, o B cerró Teso en medio: aunque algo tenga el foco, no se pulsa.
        assert_eq!(next_step(true, Place::Gone, PRESS_TRIES), Step::Drop);
        for place in [Place::Ready, Place::NotDrawn, Place::Elsewhere, Place::Gone] {
            assert_eq!(next_step(false, place, PRESS_TRIES), Step::Drop);
        }
        // Dos mandos peleando por el foco no lo intentan para siempre.
        assert_eq!(next_step(true, Place::Elsewhere, 0), Step::Drop);
        assert_eq!(next_step(true, Place::NotDrawn, 0), Step::Drop);
        assert_eq!(next_step(true, Place::Ready, 0), Step::Press);
    }

    #[::core::prelude::v1::test]
    fn the_buttons_do_what_the_hints_say() {
        assert_eq!(sofa_button(SOUTH), Some(SofaButton::Choose));
        assert_eq!(sofa_button(EAST), Some(SofaButton::Back));
        assert_eq!(sofa_button(SOUTH | EAST), Some(SofaButton::Choose));
        // X, Y, Start y la cruceta no eligen nada.
        for other in [0x4000, 0x8000, 0x0010, 0x0001, 0] {
            assert_eq!(sofa_button(other), None);
        }
    }
}
