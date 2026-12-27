#![forbid(unsafe_code)]

use gpui_kit::{prelude::FluentBuilder, *};
use std::time::Instant;

use crate::idioma::{Idioma, secciones as i18n};
use crate::teso::Teso;

mod doctor;
pub(super) mod handlers;
pub(super) mod mods;
pub(super) mod sala;

use super::sofa::{self, SofaTarget};
use super::u7_data::{Examples, FRIENDS, examples, game_by_id};
use super::{
    color_alpha,
    teso::con_marco,
    theme::{ThemePalette as Palette, shape},
};

const NODE_CODE: &str = "tsg-7f9a-41c2";
const SAMPLE_CODE: &str = "tsg-2b6d-90ae";
const CODE_LIMIT: usize = 24;

/// Qué pasa con el código escrito en «Agregar amigo».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AddFriend {
    /// Fuera de la demostración no hay conexión real, así que no se ofrece ni se finge.
    Unavailable,
    Empty,
    Invalid,
    Own,
    Ready,
}

impl AddFriend {
    fn check(demo: bool, code: &str) -> Self {
        let code = code.trim().to_ascii_lowercase();
        let group = |part: Option<&str>| {
            part.is_some_and(|p| p.len() == 4 && p.bytes().all(|b| b.is_ascii_hexdigit()))
        };
        let mut parts = code.split('-');
        let valid = parts.next() == Some("tsg")
            && group(parts.next())
            && group(parts.next())
            && parts.next().is_none();
        match () {
            _ if !demo => Self::Unavailable,
            _ if code.is_empty() => Self::Empty,
            _ if !valid => Self::Invalid,
            _ if code == NODE_CODE => Self::Own,
            _ => Self::Ready,
        }
    }

    fn message(self, idioma: Idioma) -> &'static str {
        match self {
            Self::Unavailable => i18n::AMIGOS_NO_LISTO.get(idioma),
            Self::Empty => i18n::AMIGO_CODIGO_AYUDA.get(idioma),
            Self::Invalid => i18n::AMIGO_CODIGO_INVALIDO.get(idioma),
            Self::Own => i18n::AMIGO_CODIGO_PROPIO.get(idioma),
            Self::Ready => i18n::AMIGO_CODIGO_LISTO.get(idioma),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Handlers,
    Mods,
    Friends,
    Doctor,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SectionEvent {
    ModChanged { id: &'static str, enabled: bool },
    Invite { friend_id: &'static str },
    FindingResolved { id: &'static str },
    RestoreDefaults,
}

pub struct SectionsView {
    pub section: Section,
    pub palette: Palette,
    pub idioma: Idioma,
    /// El Teso guardado del usuario.
    pub(super) teso: Teso,
    enabled: Vec<bool>,
    resolved: Vec<bool>,
    invited: Vec<bool>,
    copied: bool,
    pub friends_loading: bool,
    demo: bool,
    examples: Examples,
    doctor: doctor::Doctor,
    /// Código que se está escribiendo en «Agregar amigo».
    code: String,
    code_focus: Option<FocusHandle>,
    grab_code_focus: bool,
    /// Último código enviado en la demostración.
    added: Option<String>,
    pub(super) static_mode: bool,
    pub(super) handlers: handlers::Handlers,
    pub(super) mods: mods::Mods,
    pub(super) sala: sala::Sala,
    switches: Vec<Option<Instant>>,
}

impl EventEmitter<SectionEvent> for SectionsView {}

impl Default for SectionsView {
    fn default() -> Self {
        Self::new(
            Section::Handlers,
            Palette::for_preset(&Default::default(), true),
        )
    }
}

impl SectionsView {
    pub fn new(section: Section, palette: Palette) -> Self {
        Self {
            section,
            palette,
            idioma: Idioma::En,
            teso: Teso::default(),
            enabled: Vec::new(),
            resolved: Vec::new(),
            invited: vec![false; FRIENDS.len()],
            copied: false,
            friends_loading: false,
            demo: false,
            code: String::new(),
            code_focus: None,
            grab_code_focus: false,
            added: None,
            static_mode: false,
            handlers: handlers::Handlers::default(),
            mods: mods::Mods::default(),
            sala: sala::Sala::default(),
            switches: Vec::new(),
            examples: Examples::default(),
            doctor: doctor::Doctor::default(),
        }
    }

    pub(super) fn enable_demo(&mut self) {
        self.demo = true;
        self.examples = examples(true);
        self.enabled = self.examples.mods.iter().map(|entry| entry.enabled).collect();
        self.resolved = self.examples.findings.iter().map(|entry| entry.resolved).collect();
        self.switches = vec![None; self.enabled.len()];
    }

    pub fn set_friends_loading(&mut self, loading: bool, cx: &mut Context<Self>) {
        if self.friends_loading != loading {
            self.friends_loading = loading;
            cx.notify();
        }
    }

    /// Prepara el campo del código. `open` lo enseña ya con un código de muestra.
    pub(super) fn track_code_field(&mut self, open: bool, cx: &mut Context<Self>) {
        self.code_focus = Some(cx.focus_handle().tab_index(0).tab_stop(true));
        self.grab_code_focus = open;
        if open {
            self.code = SAMPLE_CODE.to_owned();
        }
    }

    fn type_code(&mut self, text: &str, cx: &mut Context<Self>) {
        self.added = None;
        let free = CODE_LIMIT.saturating_sub(self.code.chars().count());
        let clean = text.chars().filter(|c| !c.is_whitespace() && !c.is_control());
        self.code.extend(clean.take(free));
        cx.notify();
    }

    fn paste_code(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.code.clear();
            self.type_code(&text, cx);
        }
    }

    fn add_friend(&mut self, cx: &mut Context<Self>) {
        if AddFriend::check(self.demo, &self.code) == AddFriend::Ready {
            self.added = Some(std::mem::take(&mut self.code));
            cx.notify();
        }
    }

    fn code_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let ks = &ev.keystroke;
        if ks.modifiers.secondary(cx) && ks.key.eq_ignore_ascii_case("v") {
            self.paste_code(cx);
        } else if ks.modifiers.secondary(cx) || ks.modifiers.alt {
            return false;
        } else if ks.key == "backspace" {
            self.code.pop();
            self.added = None;
            cx.notify();
        } else if ks.key == "enter" {
            self.add_friend(cx);
        } else if let Some(text) = ks
            .key_char
            .as_deref()
            .filter(|text| ks.key != "tab" && !text.chars().any(char::is_control))
        {
            self.type_code(text, cx);
        } else {
            return false;
        }
        true
    }

    fn render_add_friend(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let idioma = self.idioma;
        let state = AddFriend::check(self.demo, &self.code);
        let state_msg = state.message(idioma);
        let focused = self
            .code_focus
            .as_ref()
            .is_some_and(|f| f.is_focused(window));
        let (note, color) = match &self.added {
            Some(code) => (i18n::solicitud_muestra_enviada(idioma, code), p.ok),
            None => (
                state_msg.to_owned(),
                match state {
                    AddFriend::Invalid | AddFriend::Own => p.danger,
                    AddFriend::Unavailable => p.warn,
                    AddFriend::Ready => p.ok,
                    AddFriend::Empty => p.ink_muted,
                },
            ),
        };
        let ready = state == AddFriend::Ready;
        let field = div()
            .id("u7-friend-code")
            .role(Role::TextInput)
            .aria_label(i18n::AMIGO_CODIGO_PLACEHOLDER.get(idioma))
            .when_some(self.code_focus.clone(), |el, focus| el.track_focus(&focus))
            .flex()
            .flex_1()
            .min_w(px(180.0))
            .items_center()
            .h(px(42.0))
            .px(px(13.0))
            .rounded(px(p.radio(shape::CONTROL)))
            .border_2()
            .border_color(rgb(if focused { p.accent } else { p.border }))
            .bg(rgb(p.surface_2))
            .cursor_text()
            .text_size(px(15.0))
            .text_color(rgb(if self.code.is_empty() {
                p.ink_muted
            } else {
                p.ink
            }))
            .child(if self.code.is_empty() && !focused {
                "tsg-0000-0000".to_owned()
            } else {
                self.code.clone()
            })
            .when(focused, |el| {
                el.child(
                    div()
                        .ml(px(1.0))
                        .w(px(2.0))
                        .h(px(18.0))
                        .bg(rgb(p.accent_text)),
                )
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if let Some(focus) = &this.code_focus {
                        focus.focus(window, cx);
                    }
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if this.code_key(ev, cx) {
                    cx.stop_propagation();
                }
            }));
        self.panel()
            .flex()
            .flex_col()
            .w_full()
            .p(px(18.0))
            .gap(px(11.0))
            .child(
                div()
                    .text_size(px(17.0))
                    .line_height(px(21.0))
                    .font_weight(FontWeight::BOLD)
                    .child(i18n::AGREGAR_AMIGO.get(idioma)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(9.0))
                    .child(field)
                    .child(
                        self.action("u7-paste-code", i18n::PEGAR.get(idioma), false)
                            .on_click(cx.listener(|this, _, _, cx| this.paste_code(cx))),
                    )
                    .child(
                        self.action("u7-add-friend", i18n::AGREGAR.get(idioma), true)
                            .when(!ready, |el| {
                                el.opacity(0.45)
                                    .cursor_not_allowed()
                                    .tooltip(move |_, cx| super::theme::hint(state_msg, cx))
                            })
                            .when(ready, |el| {
                                el.on_click(cx.listener(|this, _, _, cx| this.add_friend(cx)))
                            }),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .line_height(px(17.0))
                    .text_color(rgb(color))
                    .child(note),
            )
    }

    pub fn set_section(&mut self, section: Section, cx: &mut Context<Self>) {
        if self.section != section {
            self.section = section;
            self.copied = false;
            self.handlers.stale();
            self.mods.stale();
            cx.notify();
        }
    }

    pub fn set_palette(&mut self, palette: Palette, cx: &mut Context<Self>) {
        self.palette = palette;
        cx.notify();
    }

    pub fn active_mods(&self) -> usize {
        self.enabled.iter().filter(|&&value| value).count()
    }

    pub fn pending_findings(&self) -> usize {
        self.resolved.iter().filter(|&&value| !value).count()
    }

    pub fn mod_enabled(&self, id: &str) -> Option<bool> {
        self.examples.mods.iter()
            .position(|entry| entry.id == id)
            .and_then(|index| self.enabled.get(index).copied())
    }

    pub fn finding_resolved(&self, id: &str) -> Option<bool> {
        self.examples.findings
            .iter()
            .position(|entry| entry.id == id)
            .and_then(|index| self.resolved.get(index).copied())
    }

    fn toggle_mod(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.examples.mods.get(index) else {
            return;
        };

        let Some(enabled) = self.enabled.get_mut(index) else {
            return;
        };

        *enabled = !*enabled;
        let value = *enabled;
        self.switches[index] = Some(Instant::now());

        cx.emit(SectionEvent::ModChanged {
            id: entry.id,
            enabled: value,
        });
        cx.notify();
    }

    fn resolve_finding(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.examples.findings.get(index) else {
            return;
        };

        let Some(resolved) = self.resolved.get_mut(index) else {
            return;
        };

        if *resolved {
            return;
        }

        *resolved = true;

        cx.emit(SectionEvent::FindingResolved { id: entry.id });
        cx.notify();
    }

    fn restore_defaults(&mut self, cx: &mut Context<Self>) {
        self.resolved = self.examples.findings.iter().map(|entry| entry.resolved).collect();

        cx.emit(SectionEvent::RestoreDefaults);
        cx.notify();
    }

    fn invite(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(friend) = FRIENDS.get(index) else {
            return;
        };

        let Some(invited) = self.invited.get_mut(index) else {
            return;
        };

        if *invited {
            return;
        }

        *invited = true;

        cx.emit(SectionEvent::Invite {
            friend_id: friend.id,
        });
        cx.notify();
    }

    pub fn clear_invitation(&mut self, friend_id: &str, cx: &mut Context<Self>) {
        if let Some(index) = FRIENDS.iter().position(|friend| friend.id == friend_id) {
            self.invited[index] = false;
            cx.notify();
        }
    }

    fn page(&self, id: &'static str) -> Stateful<Div> {
        div()
            .id(id)
            .size_full()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .overflow_y_scroll()
            .line_height(px(17.5))
            .px(px(24.0))
            .pt(px(20.0))
            .pb(px(28.0))
            .text_color(rgb(self.palette.ink))
            .text_size(px(14.0))
    }

    fn heading(&self, title: &'static str, subtitle: &'static str) -> Div {
        let p = self.palette;

        div()
            .flex()
            .flex_col()
            .min_w(px(0.0))
            .gap(px(5.0))
            .child(
                div()
                    .text_size(px(26.0))
                    .line_height(px(29.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(p.ink))
                    .child(title),
            )
            .child(
                div()
                    .max_w(px(510.0))
                    .text_size(px(13.5))
                    .line_height(px(19.0))
                    .text_color(rgb(p.ink_muted))
                    .child(subtitle),
            )
    }

    fn counter(&self, text: String) -> Div {
        div()
            .flex_shrink_0()
            .text_size(px(12.0))
            .line_height(px(20.0))
            .text_color(rgb(self.palette.ink_muted))
            .child(text)
    }

    fn panel(&self) -> Div {
        let p = self.palette;

        div()
            .bg(rgb(p.surface))
            .border_2()
            .border_color(rgb(p.border))
            .rounded(px(p.radio(shape::CARD)))
            .overflow_hidden()
            .child(super::ambiente::panel(p, p.surface, p.radio(shape::CARD)))
    }

    fn pill(&self, label: &'static str, color: u32) -> Div {
        let p = self.palette;
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .px(px(8.0))
            .py(px(3.0))
            .rounded(px(p.radio(7.0)))
            .bg(if color == self.palette.ink_muted {
                rgb(self.palette.surface_2)
            } else {
                color_alpha(color, 36)
            })
            .text_color(rgb(color))
            .text_size(px(11.0))
            .line_height(px(16.0))
            .font_weight(FontWeight::SEMIBOLD)
            .child(label)
    }

    fn metric(&self, value: usize, label: &'static str) -> Div {
        let p = self.palette;

        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(12.0))
            .h(px(40.0))
            .rounded(px(p.radio(shape::CONTROL)))
            .border_2()
            .border_color(rgb(p.border))
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(p.ink))
                    .child(value.to_string()),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(p.ink_muted))
                    .child(label),
            )
    }

    fn action(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        primary: bool,
    ) -> Stateful<Div> {
        let p = self.palette;

        div()
            .id(id)
            .sofa()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .h(px(40.0))
            .px(px(14.0))
            .rounded(px(p.radio(shape::CONTROL)))
            .overflow_hidden()
            .border_2()
            .border_color(rgb(if primary { p.accent } else { p.border }))
            .bg(rgb(if primary { p.accent } else { p.surface }))
            .text_color(rgb(if primary { p.on_accent() } else { p.ink }))
            .text_size(px(13.))
            .font_weight(FontWeight::BOLD)
            .cursor_pointer()
            .hover(move |style| {
                if primary {
                    style.bg(rgb(p.accent_hover()))
                } else {
                    style.border_color(rgb(p.ink_muted))
                }
            })
            .child(label.into())
    }

    fn avatar(&self, teso: &Teso, own: bool) -> Div {
        let p = self.palette;
        con_marco(teso, 50., 2., rgb(if own { p.accent } else { p.border }))
    }

    pub fn render_handlers(&self, _cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let idioma = self.idioma;
        let ready = self.examples.handlers
            .iter()
            .filter(|handler| handler.status == "ready")
            .count();

        let cards = self.examples.handlers.iter().map(|handler| {
            let status_color = match handler.status {
                "ready" => p.ok,
                "warn" => p.warn,
                _ => p.ink_muted,
            };

            let games = handler.games.iter().map(|&id| {
                let title = game_by_id(id).map(|game| game.title).unwrap_or(id);

                div()
                    .flex()
                    .items_center()
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(p.radio(7.0)))
                    .bg(rgb(p.surface_2))
                    .border_1()
                    .border_color(color_alpha(p.border, 180))
                    .text_size(px(11.0))
                    .line_height(px(15.95))
                    .text_color(rgb(p.ink_muted))
                    .child(title)
            });

            self.panel()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(266.0))
                .p(px(16.0))
                .gap(px(9.0))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(18.0))
                                        .line_height(px(22.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(p.ink))
                                        .child(handler.name),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .line_height(px(16.0))
                                        .text_color(rgb(p.ink_muted))
                                        .child(format!(
                                            "{} · v{}",
                                            handler.kind.get(idioma),
                                            handler.version
                                        )),
                                ),
                        )
                        .child(self.pill(handler.status_label.get(idioma), status_color)),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .line_height(px(18.75))
                        .text_color(rgb(p.ink))
                        .child(handler.description.get(idioma)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(self.metric(handler.players as usize, i18n::METRICA_ASIENTOS.get(idioma)))
                        .child(self.metric(handler.games.len(), i18n::METRICA_JUEGOS.get(idioma))),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(5.0))
                        .mt_auto()
                        .pt(px(9.0))
                        .border_t_1()
                        .border_color(rgb(p.border))
                        .children(games),
                )
        });

        self.page("u7-handlers-page").child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .gap(px(18.0))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap(px(20.0))
                        .child(self.heading(
                            i18n::HANDLERS_TITULO.get(idioma),
                            i18n::HANDLERS_SUBTITULO.get(idioma),
                        ))
                        .child(self.counter(i18n::handlers_resumen(idioma, self.examples.handlers.len(), ready))),
                )
                .child(
                    div()
                        .id("u7-handler-grid")
                        .w_full()
                        .flex().flex_wrap().items_stretch().gap(px(14.0)).children(cards),
                ),
        )
    }

    pub fn render_mods(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let idioma = self.idioma;

        let rows = self.examples.mods.iter().enumerate().map(|(index, entry)| {
            let enabled = self.enabled[index];
            let game = game_by_id(entry.game_id)
                .map(|game| game.title)
                .unwrap_or(entry.game_id);

            let switch = div()
                .id(("u7-mod-switch", index))
                .sofa()
                .flex_shrink_0()
                .py(px(sofa::margen(24.)))
                .cursor_pointer()
                .child(toggle(p, enabled, self.switches[index]))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_mod(index, cx)));

            // Two rounded surfaces keep the accent within the curved left edge.
            div()
                .rounded(px(p.radio(shape::CARD)))
                .overflow_hidden()
                .when(enabled, |row| row.bg(rgb(p.accent)).pl(px(FRANJA)))
                .child(
                    self.panel()
                        .flex()
                        .items_center()
                        .justify_between()
                        .w_full()
                        // La franja no empuja el texto: al activar un mod no se mueve nada.
                        .pl(px(if enabled { 16. - FRANJA } else { 16. }))
                        .pr(px(16.))
                        .py(px(12.))
                        .gap(px(16.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap(px(3.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .flex_wrap()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .text_size(px(16.0))
                                                .line_height(px(20.0))
                                                .font_weight(FontWeight::BOLD)
                                                .child(entry.name),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(rgb(p.ink_muted))
                                                .child(format!("v{}", entry.version)),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .line_height(px(17.0))
                                        .text_color(rgb(p.ink_muted))
                                        .child(format!(
                                            "{} · {} · {} MB",
                                            game, entry.author, entry.size_mb
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .line_height(px(17.4))
                                        .text_color(rgb(p.ink))
                                        .child(entry.description.get(idioma)),
                                ),
                        )
                        .child(switch),
                )
        });

        self.page("u7-mods-page").child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .gap(px(18.0))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap(px(20.0))
                        .child(self.heading(
                            i18n::MODS_TITULO.get(idioma),
                            i18n::MODS_SUBTITULO.get(idioma),
                        ))
                        .child(self.counter(i18n::mods_resumen(
                            idioma,
                            self.examples.mods.len(),
                            self.active_mods(),
                        ))),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .w_full()
                        .gap(px(8.0))
                        .children(rows),
                ),
        )
    }

    pub fn render_friends(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let idioma = self.idioma;
        let effective_static = self.static_mode || cx.reduce_motion();
        let skel_color = super::artwork::skeleton_color_for_palette(&p);

        let profile = self
            .panel()
            .flex()
            .items_center()
            .w_full()
            .min_h(px(76.0))
            .px(px(18.0))
            .py(px(16.0))
            .gap(px(14.0))
            .child(self.avatar(&self.teso, true))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(18.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(i18n::TU.get(idioma)),
                            )
                            .child(self.pill(i18n::EN_LINEA.get(idioma), p.ok)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .text_size(px(12.0))
                            .text_color(rgb(p.ink_muted))
                            .child(i18n::TU_CODIGO_INVITAR.get(idioma))
                            .child(
                                div()
                                    .px(px(5.0))
                                    .py(px(1.0))
                                    .rounded(px(4.0))
                                    .bg(rgb(p.surface_2))
                                    .text_color(rgb(p.ink))
                                    .child(NODE_CODE),
                            ),
                    ),
            )
            .child(
                self.action(
                    "u7-copy-node",
                    if self.copied {
                        i18n::COPIADO.get(idioma)
                    } else {
                        i18n::COPIAR_CODIGO.get(idioma)
                    },
                    false,
                )
                .when(self.copied, |element| {
                    element
                        .text_color(rgb(p.ok))
                        .border_color(color_alpha(p.ok, 150))
                })
                .on_click(cx.listener(|this, _ev, _w, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(NODE_CODE.to_owned()));
                    this.copied = true;
                    cx.notify();
                })),
            );

        let friends = FRIENDS.iter().enumerate().map(|(index, friend)| {
            let color = match friend.status {
                "playing" => p.accent_text,
                "online" => p.ok,
                _ => p.ink_muted,
            };

            let invited = self.invited[index];

            self.panel()
                .flex()
                .items_center()
                // Dos por fila como mucho; una si no caben.
                .flex_grow(1.)
                .flex_basis(relative(0.42))
                .min_w(px(380.0).min(px(f32::from(window.viewport_size().width) - 124.)))
                .min_h(px(82.0))
                .p(px(14.0))
                .gap(px(14.0))
                .child(self.avatar(&friend.teso, false))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .flex_wrap()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(17.0))
                                        .font_weight(FontWeight::BOLD)
                                        .child(friend.name),
                                )
                                .child(self.pill(friend.status_label.get(idioma), color)),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(17.0))
                                .truncate()
                                .text_color(rgb(p.ink_muted))
                                .child(if friend.status == "playing" {
                                    i18n::juega_actividad(idioma, friend.activity.get(idioma))
                                } else {
                                    friend.activity.get(idioma).to_owned()
                                }),
                        ),
                )
                .child(
                    self.action(
                        ("u7-invite-friend", index),
                        if invited {
                            i18n::ENVIADA.get(idioma)
                        } else {
                            i18n::INVITAR.get(idioma)
                        },
                        !invited,
                    )
                    .when(invited, |element| {
                        element
                            .bg(color_alpha(p.ok, 24))
                            .border_color(color_alpha(p.ok, 110))
                            .text_color(rgb(p.ok))
                    })
                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                        this.invite(index, cx);
                    })),
                )
        });

        let grid = || div().flex().flex_wrap().w_full().gap(px(14.0));
        let list_panel = if self.friends_loading {
            let skeleton_rows = (0..4usize).map(|index| {
                let primary_w = match index % 3 {
                    0 => 0.56,
                    1 => 0.44,
                    _ => 0.64,
                };
                self.panel()
                    .flex()
                    .items_center()
                    .flex_grow(1.)
                    .flex_basis(relative(0.42))
                    .min_w(px(380.0))
                    .min_h(px(82.0))
                    .p(px(14.0))
                    .gap(px(14.0))
                    .child(super::artwork::skeleton_block(
                        format!("friend-avatar-skel-{index}"),
                        50.0,
                        50.0,
                        14.0,
                        skel_color,
                        effective_static,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.0))
                            .gap(px(8.0))
                            .child(super::artwork::skeleton_bar_rel(
                                format!("friend-name-skel-{index}"),
                                primary_w,
                                12.0,
                                skel_color,
                                effective_static,
                            ))
                            .child(super::artwork::skeleton_bar_rel(
                                format!("friend-meta-skel-{index}"),
                                (primary_w - 0.16).max(0.28),
                                10.0,
                                skel_color,
                                effective_static,
                            )),
                    )
                    .child(super::artwork::skeleton_block(
                        format!("friend-btn-skel-{index}"),
                        84.0,
                        40.0,
                        shape::CONTROL,
                        skel_color,
                        effective_static,
                    ))
            });
            grid().children(skeleton_rows)
        } else {
            grid().children(friends)
        };

        self.page("u7-friends-page").child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .gap(px(18.0))
                .child(self.heading(
                    i18n::AMIGOS_TITULO.get(idioma),
                    i18n::AMIGOS_SUBTITULO.get(idioma),
                ))
                .child(profile)
                .child(list_panel)
                .child(self.render_add_friend(window, cx)),
        )
    }

    pub fn render_doctor(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let idioma = self.idioma;
        let pending = self.pending_findings();

        let summary = self
            .panel()
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .min_h(px(68.0))
            .px(px(18.0))
            .py(px(13.0))
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::BOLD)
                            .child(i18n::doctor_hallazgos_pendientes(idioma, pending)),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(p.ink_muted))
                            .child(if pending == 0 {
                                i18n::DOCTOR_TODO_RESUELTO.get(idioma)
                            } else {
                                i18n::DOCTOR_RESUELVE_CADA_PUNTO.get(idioma)
                            }),
                    ),
            )
            .child(if pending == 0 {
                self.pill(i18n::DOCTOR_TODO_LISTO.get(idioma), p.ok)
            } else {
                self.pill(i18n::DOCTOR_REQUIERE_ATENCION.get(idioma), p.warn)
            });

        let findings = self.examples.findings.iter().enumerate().map(|(index, finding)| {
            let resolved = self.resolved[index];

            let (label, color) = if resolved {
                (i18n::DOCTOR_RESUELTO.get(idioma), p.ok)
            } else {
                (
                    finding.severity_label.get(idioma),
                    match finding.severity {
                        "error" => p.danger,
                        "warn" => p.warn,
                        _ => p.ink_muted,
                    },
                )
            };

            self.panel()
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .min_h(px(72.0))
                .px(px(18.0))
                .py(px(14.0))
                .gap(px(18.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .flex_wrap()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .line_height(px(20.0))
                                        .font_weight(FontWeight::BOLD)
                                        .child(finding.title.get(idioma)),
                                )
                                .child(self.pill(label, color)),
                        )
                        .child(
                            div()
                                .text_size(px(13.0))
                                .line_height(px(19.0))
                                .text_color(rgb(p.ink))
                                .child(finding.description.get(idioma)),
                        ),
                )
                .when(!resolved, |element| {
                    element.child(
                        self.action(("u7-resolve-finding", index), i18n::DOCTOR_RESOLVER.get(idioma), true)
                            .on_click(cx.listener(move |this, _ev, _w, cx| {
                                this.resolve_finding(index, cx);
                            })),
                    )
                })
        });

        self.page("u7-doctor-page").child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap(px(18.0))
                        .child(self.heading(
                            i18n::DOCTOR_TITULO.get(idioma),
                            i18n::DOCTOR_SUBTITULO.get(idioma),
                        ))
                        .child(
                            self.action(
                                "u7-doctor-restore",
                                i18n::DOCTOR_RESTABLECER.get(idioma),
                                false,
                            )
                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                this.restore_defaults(cx);
                            })),
                        ),
                )
                .child(summary)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .w_full()
                        .gap(px(10.0))
                        .children(findings),
                ),
        )
    }
}

// Read the final scroll geometry at paint time, without polling the window.
pub(super) fn scroll_indicator(scroll: &ScrollHandle, color: u32) -> impl IntoElement + use<> {
    let scroll = scroll.clone();
    canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            let bounds = scroll.bounds();
            let range = f32::from(scroll.max_offset().y);
            let height = f32::from(bounds.size.height);
            if range <= 0. || height <= 0. {
                return;
            }
            // Keep the thumb clear of the rounded bottom edge even at full scroll.
            let inset = 7_f32.min(height * 0.25);
            let track = height - inset * 2.;
            let thumb = (track * height / (height + range)).max(24.).min(track);
            let progress = (-f32::from(scroll.offset().y) / range).clamp(0., 1.);
            let y = inset + progress * (track - thumb);
            let rect = Bounds::new(
                point(bounds.right() - px(9.), bounds.top() + px(y)),
                size(px(6.), px(thumb)),
            );
            window.paint_quad(fill(rect, rgb(color)).corner_radii(px(4.)));
        },
    )
    .absolute()
    .inset_0()
}

// CSS timing functions map elapsed time (x) to progress (y).
pub(super) fn bezier(t: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    if t <= 0. || t >= 1. {
        return t.clamp(0., 1.);
    }
    let curve = |u: f32, a: f32, b: f32| {
        3. * (1. - u) * (1. - u) * u * a + 3. * (1. - u) * u * u * b + u * u * u
    };
    let (mut low, mut high) = (0., 1.);
    for _ in 0..16 {
        let mid = (low + high) * 0.5;
        if curve(mid, x1, x2) < t {
            low = mid;
        } else {
            high = mid;
        }
    }
    curve((low + high) * 0.5, y1, y2)
}

/// Ancho de la franja de un mod activo.
const FRANJA: f32 = 5.;

pub(super) fn toggle(p: Palette, on: bool, start: Option<Instant>) -> Div {
    let ms = start.map_or(160., |t| t.elapsed().as_secs_f32() * 1000.);
    let progress = |v: f32| if on { v } else { 1. - v };
    let x = progress(bezier(ms / 160., 0.23, 1., 0.32, 1.));
    let alpha = (progress(bezier(ms / 150., 0.25, 0.1, 0.25, 1.)) * 255.) as u8;
    let mix = |a, b| rgb(a).blend(color_alpha(b, alpha));
    div()
        .relative()
        .flex_shrink_0()
        .w(px(44.))
        .h(px(24.))
        .rounded_full()
        .overflow_hidden()
        .border_1()
        .border_color(mix(p.border, p.accent))
        .bg(mix(p.surface_2, p.accent))
        .cursor_pointer()
        .hover(move |s| s.border_color(rgb(p.ink_muted)))
        .child(
            div()
                .absolute()
                .left(px(2. + 20. * x))
                .top(px(2.))
                .size(px(18.))
                .rounded_full()
                .bg(mix(p.ink_muted, 0xffffff)),
        )
}

impl Render for SectionsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.grab_code_focus)
            && let Some(focus) = &self.code_focus
        {
            focus.focus(window, cx);
        }
        for start in &mut self.switches {
            if self.static_mode
                || cx.reduce_motion()
                || start.is_some_and(|t| t.elapsed().as_millis() >= 160)
            {
                *start = None;
            } else if start.is_some() && self.section == Section::Mods {
                window.request_animation_frame();
            }
        }
        let page = match self.section {
            Section::Handlers if self.demo => self.render_handlers(cx).into_any_element(),
            Section::Handlers => self.render_own_handlers(cx).into_any_element(),
            Section::Mods if self.demo => self.render_mods(cx).into_any_element(),
            Section::Mods => self.render_own_mods(cx).into_any_element(),
            Section::Friends if self.demo => self.render_friends(window, cx).into_any_element(),
            Section::Friends => self.render_sala(window, cx).into_any_element(),
            Section::Doctor if self.demo => self.render_doctor(cx).into_any_element(),
            Section::Doctor => self.render_local_doctor(cx).into_any_element(),
        };
        let p = self.palette;
        div().relative().size_full().overflow_hidden().bg(rgb(p.bg)).font_family(crate::fonts::family())
            .child(super::ambiente::textura(p, p.bg))
            .when(p.bg==0x141315,|e|e.child(super::artwork::vector(640,360,r##"
                <defs>
                  <radialGradient id="red"><stop stop-color="#b83528" stop-opacity=".09"/><stop offset="1" stop-color="#b83528" stop-opacity="0"/></radialGradient>
                  <radialGradient id="paper"><stop stop-color="#c8b99b" stop-opacity=".07"/><stop offset="1" stop-color="#c8b99b" stop-opacity="0"/></radialGradient>
                  <filter id="grain"><feTurbulence type="fractalNoise" baseFrequency=".04 .45" numOctaves="2" stitchTiles="stitch"/></filter>
                </defs>
                <ellipse cx="538" cy="43" rx="238" ry="106" fill="url(#red)"/>
                <ellipse cx="90" cy="317" rx="226" ry="108" fill="url(#paper)"/>
                <rect width="640" height="360" filter="url(#grain)" opacity=".055"/>"##.into())
                .absolute().inset_0().size_full()))
            .child(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    use crate::views::u7_data::{DOCTOR_FINDINGS, HANDLERS, MODS};

    #[gpui_kit::test]
    fn examples_require_demo(cx: &mut TestAppContext) {
        let view = cx.new(|_| SectionsView::default());
        view.update(cx, |view, _| {
            assert!(view.examples.handlers.is_empty());
            assert_eq!(view.mod_enabled("valheim-plus"), None);
            assert_eq!(view.finding_resolved("doc-firewall"), None);
            assert_eq!((view.active_mods(), view.pending_findings()), (0, 0));
            view.enable_demo();
            assert_eq!(view.examples.handlers.len(), 5);
            assert_eq!(view.mod_enabled("valheim-plus"), Some(true));
            assert_eq!(view.finding_resolved("doc-firewall"), Some(false));
        });
    }

    #[test]
    fn adding_a_friend_never_pretends_without_a_connection() {
        for code in ["", SAMPLE_CODE, "cualquiera"] {
            assert_eq!(AddFriend::check(false, code), AddFriend::Unavailable, "{code}");
        }
        assert!(AddFriend::Unavailable.message(crate::idioma::Idioma::Es).contains("todavía no"));
        for (code, expected) in [
            ("  ", AddFriend::Empty),
            ("hola", AddFriend::Invalid),
            ("tsg-12-3456", AddFriend::Invalid),
            ("tsg-1234-5678-9", AddFriend::Invalid),
            (NODE_CODE, AddFriend::Own),
            (SAMPLE_CODE, AddFriend::Ready),
            (" TSG-2B6D-90AE ", AddFriend::Ready),
        ] {
            assert_eq!(AddFriend::check(true, code), expected, "{code}");
        }
    }

    #[test]
    fn initial_counts_match_reference() {
        let mut view = SectionsView::default();
        view.enable_demo();

        assert_eq!(HANDLERS.len(), 5);
        assert_eq!(
            HANDLERS
                .iter()
                .filter(|entry| entry.status == "ready")
                .count(),
            3
        );
        assert_eq!(MODS.len(), 6);
        assert_eq!(view.active_mods(), 4);
        assert_eq!(FRIENDS.len(), 4);
        assert_eq!(DOCTOR_FINDINGS.len(), 4);
        assert_eq!(view.pending_findings(), 3);
    }

    #[test]
    fn handler_and_mod_game_references_exist() {
        for handler in HANDLERS {
            for id in handler.games {
                assert!(game_by_id(id).is_some(), "Juego desconocido: {id}");
            }
        }

        for entry in MODS {
            assert!(game_by_id(entry.game_id).is_some());
        }
    }

    #[test]
    fn mutable_state_is_independent_from_reference_data() {
        let mut view = SectionsView::default();
        view.enable_demo();

        view.enabled[0] = false;
        view.resolved[0] = true;

        assert_eq!(view.active_mods(), 3);
        assert_eq!(view.pending_findings(), 2);
        assert_eq!(view.mod_enabled("valheim-plus"), Some(false));
        assert_eq!(view.finding_resolved("doc-firewall"), Some(true));
        assert!(MODS[0].enabled);
        assert!(!DOCTOR_FINDINGS[0].resolved);
    }
}
