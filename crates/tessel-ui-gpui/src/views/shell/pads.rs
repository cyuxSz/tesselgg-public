//! Lo que los mandos hacen en la ventana: sentarse, recorrer el modo sofá y volver.

use gpui_kit::*;
use tessel_input::gamepad::{Direction, EAST, PadEvent, PadNotice, PadReader, SOUTH};

use super::MainWindow;
use crate::{
    mandos,
    state::{ControllerStore, Link, NavSection, SEATS_FULL, notice_text},
    views::sofa,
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

impl MainWindow {
    /// Arranca el hilo de lectura y atiende lo que cuenta. Se llama una vez, con la ventana lista.
    pub(super) fn start_pads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.on_focus_lost(window, |this, window, cx| {
            this.focus_handle.focus(window, cx);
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

        let (tx, rx) = flume::unbounded();
        let reader = PadReader::start_with(mandos::source, move |event| {
            let _ = tx.send(event);
        });
        match reader {
            Ok(reader) => self.controller(cx, |controller| controller.attach(reader)),
            Err(error) => {
                self.controller(cx, ControllerStore::no_source);
                self.notify_once(format!("No se pudieron leer los mandos: {error}"), cx);
                return;
            }
        }
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(first) = rx.recv_async().await {
                let events: Vec<_> = std::iter::once(first).chain(rx.try_iter()).collect();
                let handled = this.update_in(cx, |this, window, cx| {
                    for event in events {
                        this.on_pad_event(event, window, cx);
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

    fn on_pad_event(&mut self, event: PadEvent, window: &mut Window, cx: &mut Context<Self>) {
        let fresh = self.stores.controller.update(cx, |controller, cx| {
            cx.notify();
            controller.apply(&event)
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
                if let Some(text) = notice_text(notice) {
                    self.notify_once(text.to_owned(), cx);
                }
            }
            // Mientras no se confirme quién es, solo sirve para contestar.
            PadEvent::Pressed { slot, buttons } if session.read(cx).unsure[slot] => {
                let link = session.update(cx, |session, cx| {
                    cx.notify();
                    session.unsure_pressed(slot, buttons)
                });
                if link.is_none() {
                    // La pregunta se dibuja en el próximo cuadro; antes nadie puede contestarla.
                    cx.on_next_frame(window, move |_, window, cx| {
                        cx.on_next_frame(window, move |this, _, cx| {
                            this.stores.session.update(cx, |session, _| session.question_shown(slot));
                        });
                        window.refresh();
                    });
                }
                if link == Some(Link::Full) {
                    self.notify_once(SEATS_FULL.to_owned(), cx);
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
                    self.notify_once(SEATS_FULL.to_owned(), cx);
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
        let turn = self.stores.controller.read(cx).turn();
        match sofa_button(buttons) {
            // Los controles escuchan a esta misma vista: se pulsan cuando ya no está ocupada.
            // Se movió y se pulsó casi a la vez: primero se dibuja el foco nuevo.
            Some(SofaButton::Choose) if sofa::just_moved() => {
                cx.on_next_frame(window, move |_, window, cx| {
                    cx.on_next_frame(window, move |this, window, cx| {
                        this.press_focused(turn, window, cx);
                    });
                    window.refresh();
                });
            }
            Some(SofaButton::Choose) => self.press_focused(turn, window, cx),
            Some(SofaButton::Back) => {
                self.go_back(window, cx);
                self.settle_sofa_focus(window, cx);
            }
            None => {}
        }
    }

    /// Pulsa lo elegido si, llegado el momento, los mandos siguen siendo de esta ventana desde que
    /// se pulsó el botón.
    fn press_focused(&self, turn: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        window.defer(cx, move |window, cx| {
            let this = view.read(cx);
            if !this.sofa_on(window, cx) || this.stores.controller.read(cx).turn() != turn {
                return;
            }
            if !sofa::press(window, cx) {
                sofa::ensure(window, cx);
                return;
            }
            view.update(cx, |this, cx| {
                let chosen = this
                    .library_view
                    .update(cx, |view, _| std::mem::take(&mut view.chosen_by_key));
                if chosen {
                    this.session_dock
                        .update(cx, |dock, cx| dock.focus_play(window, cx));
                }
                this.settle_sofa_focus(window, cx);
            });
        });
    }

    /// Cuando lo que cambió ya se dibujó, deja el foco en algo que esté a la vista.
    fn settle_sofa_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.stores.theme_atmosphere.read(cx).couch_mode {
            return;
        }
        window.refresh();
        // El primer aviso llega antes de dibujar el cambio; el segundo, después.
        cx.on_next_frame(window, |_, window, cx| {
            window.refresh();
            cx.on_next_frame(window, |this, window, cx| {
                if sofa::in_use()
                    && let Some(id) = sofa::ensure(window, cx)
                {
                    this.library_view.update(cx, |view, cx| view.sofa_focus(&id, cx));
                }
            });
        });
    }

    /// Si «Volver» haría algo ahora mismo.
    pub(super) fn can_go_back(&self, cx: &App) -> bool {
        self.settings_open
            || self.filters_open
            || self.search_motion.expanded
            || self.section != NavSection::Bibliotecas
            || self.teso.read(cx).abierto()
            || self.modes_modal.read(cx).open
            || self.stores.session.read(cx).dock.is_open()
            || self.library_view.read(cx).collection_open()
    }

    /// Botón derecho del mando: cierra lo de encima y, sin nada encima, vuelve a la pantalla anterior.
    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.teso.update(cx, |teso, cx| teso.volver(window, cx)) {
            return;
        }
        if self.modes_modal.read(cx).open {
            self.modes_modal.update(cx, |modal, cx| modal.close(cx));
        } else if self.settings_open || self.filters_open {
            self.step_back(cx);
        } else if self.search_motion.expanded {
            self.leave_search(cx);
        } else if self.step_back(cx) {
            // Bajó el tablero.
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
