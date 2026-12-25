//! Portada de Mandos: una tarjeta por jugador. La tarjeta abre su Controller Lab; los botones de
//! dispositivo, no.

use gpui_kit::{prelude::FluentBuilder, *};

use super::ControllerLabView;
use crate::{
    idioma::{Idioma, mandos as i18n},
    perfiles::mapeo_en_texto,
    state::{DeviceKind, SeatDevice},
    views::{
        artwork::line_icon,
        color_alpha,
        modes_modal::PLAYER_COLORS,
        session_dock::{ICON_KEYBOARD, ICON_PAD},
        sofa::{self, SofaTarget},
        teso::asiento,
        theme::{ThemePalette, shape},
    },
};

const CARD_WIDTH: f32 = 236.;

/// Texto de estado de un asiento y si necesita atención.
fn seat_status(device: Option<SeatDevice>, idioma: Idioma) -> (&'static str, bool) {
    match device {
        None => (i18n::PISTA_VINCULAR.get(idioma), false),
        Some(device) if !device.connected => (i18n::PISTA_RECONECTAR.get(idioma), true),
        Some(_) => (i18n::COVER_LISTO.get(idioma), false),
    }
}

impl ControllerLabView {
    fn small_button(id: impl Into<ElementId>, label: String, p: &ThemePalette) -> Stateful<Div> {
        let hover = p.ink_muted;
        div()
            .id(id)
            .sofa()
            .flex()
            .items_center()
            .justify_center()
            .h(px(sofa::zona(30.)))
            .px(px(10.))
            .rounded(px(p.radio(shape::CHIP)))
            .border_2()
            .border_color(rgb(p.border))
            .bg(rgb(p.surface))
            .cursor_pointer()
            .hover(move |s| s.border_color(rgb(hover)))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .child(label)
    }

    /// Igual, contando si falta confirmar que el mando es el mismo.
    pub(super) fn seat_status(&self, seat: usize, cx: &App) -> (&'static str, bool) {
        let idioma = self.stores.idioma(cx);
        let session = self.stores.session.read(cx);
        let (status, alert) = seat_status(session.device(seat), idioma);
        (if alert { session.waiting_hint(seat, idioma) } else { status }, alert)
    }

    /// Elegir o soltar el dispositivo de un asiento. Nunca abre el Controller Lab.
    pub(super) fn device_buttons(
        &self,
        seat: usize,
        p: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Div {
        let idioma = self.stores.idioma(cx);
        let session = self.stores.session.read(cx);
        let device = session.device(seat);
        let loose = session.loose_pads();
        let unsure = session.unsure_pad(seat);
        let row = div().flex().flex_wrap().justify_center().gap(px(6.));
        if device.is_some() {
            let answers = unsure.map(|pad| {
                [
                    (i18n::COVER_ES_MISMO.get(idioma), true),
                    (i18n::COVER_ES_OTRO.get(idioma), false),
                ]
                .map(|(label, same)| {
                    let id = SharedString::from(format!("seat-{seat}-same-{same}"));
                    Self::small_button(id, label.to_owned(), p).on_click(cx.listener(
                        move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.stores.settle_pad(pad, same, cx);
                        },
                    ))
                })
            });
            return row.children(answers.into_iter().flatten()).child(
                Self::small_button(
                    ("seat-unlink", seat),
                    i18n::COVER_DESVINCULAR.get(idioma).to_owned(),
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.stores.unlink_seat(seat, cx);
                })),
            );
        }
        row.child(
            Self::small_button(
                ("seat-keyboard", seat),
                i18n::COVER_USAR_TECLADO.get(idioma).to_owned(),
                p,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.stores.choose_keyboard(seat, cx);
            })),
        )
        .children(loose.into_iter().map(|pad| {
            let id = SharedString::from(format!("seat-{seat}-pad-{pad}"));
            Self::small_button(id, i18n::usar_mando_n(idioma, pad + 1), p).on_click(cx.listener(
                move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.stores.session.update(cx, |session, cx| {
                        session.link_pad_to(seat, pad);
                        cx.notify();
                    });
                },
            ))
        }))
    }

    fn seat_card(&self, seat: usize, p: &ThemePalette, cx: &mut Context<Self>) -> Stateful<Div> {
        let idioma = self.stores.idioma(cx);
        let device = self.stores.session.read(cx).device(seat);
        let mapping = match self.stores.perfiles.read(cx).en_asiento(seat) {
            Some(profile) => format!("{} · {}", profile.nickname, mapeo_en_texto(profile, idioma)),
            None => self.stores.mapeo(seat, cx).label_without_profile(idioma),
        };
        let teso = &self.stores.tesos(cx)[seat];
        let (status, alert) = self.seat_status(seat, cx);
        let free = device.is_none();
        let color = PLAYER_COLORS[seat];
        let hover = if free { p.ink_muted } else { color };
        let line = |text: String, color: u32| {
            div()
                .text_center()
                .text_size(px(12.5))
                .line_height(px(17.))
                .text_color(rgb(color))
                .child(text)
        };
        let avatar = asiento(seat, 96., teso, device.map(|d| d.kind.mando()));
        div()
            .id(("pad-card", seat))
            .sofa()
            .role(Role::Button)
            .aria_label(format!("P{}, {status}", seat + 1))
            .w(px(CARD_WIDTH))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .p(px(16.))
            .rounded(px(p.radio(shape::CARD)))
            .border_2()
            .cursor_pointer()
            .hover(move |s| s.border_color(rgb(hover)))
            .when(free, |el| {
                el.border_dashed()
                    .border_color(rgb(p.border))
                    .bg(rgb(p.surface_2))
                    .text_color(rgb(p.ink_muted))
            })
            .when(!free, |el| {
                el.border_color(color_alpha(color, 150)).bg(rgb(p.surface))
            })
            .on_click(cx.listener(move |this, _, _, cx| this.open_seat(seat, cx)))
            .child(avatar.when(free || alert, |el| el.opacity(0.45)))
            .child(
                div()
                    .text_size(px(18.))
                    .font_weight(FontWeight::BOLD)
                    .child(format!("P{}", seat + 1)),
            )
            .when_some(device, |el, device| {
                let icon = if device.kind == DeviceKind::KeyboardMouse {
                    ICON_KEYBOARD
                } else {
                    ICON_PAD
                };
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(line_icon(icon, p.ink_muted, 18))
                        .child(device.kind.label(idioma)),
                )
            })
            .child(line(
                status.to_owned(),
                if free {
                    p.ink_muted
                } else if alert {
                    p.warn
                } else {
                    p.ok
                },
            ))
            .child(line(mapping, p.ink_muted))
            .child(self.device_buttons(seat, p, cx).mt_auto().pt(px(4.)))
    }

    pub(super) fn render_cover(&self, p: &ThemePalette, cx: &mut Context<Self>) -> Stateful<Div> {
        let idioma = self.stores.idioma(cx);
        let seats = self.stores.session.read(cx).shown_seats();
        let available = !self.stores.controller.read(cx).unavailable;
        div()
            .id("controller-cover-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(px(22.))
            .child(
                div()
                    .text_size(px(24.))
                    .line_height(px(30.))
                    .font_weight(FontWeight::BOLD)
                    .child(i18n::COVER_TITULO.get(idioma)),
            )
            .child(
                div()
                    .mt(px(4.))
                    .mb(px(18.))
                    .text_color(rgb(p.ink_muted))
                    .child(if available {
                        i18n::COVER_SUBTITULO.get(idioma)
                    } else {
                        i18n::MANDOS_NO_DISPONIBLES.get(idioma)
                    })
                    .when(available, |el| {
                        el.child(div().text_size(px(12.)).child(i18n::NOTA_JUEGOS_XBOX.get(idioma)))
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_stretch()
                    .gap(px(14.))
                    .children((0..seats).map(|seat| self.seat_card(seat, p, cx))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn every_seat_says_what_it_needs() {
        let device = |connected| {
            Some(SeatDevice {
                kind: DeviceKind::Xbox,
                pad: Some(0),
                connected,
            })
        };
        assert_eq!(seat_status(None, Idioma::Es), ("Toca para vincular el dispositivo", false));
        assert_eq!(seat_status(device(false), Idioma::Es), ("Reconecta el mando", true));
        assert_eq!(seat_status(device(true), Idioma::Es), ("Listo", false));
    }
}
