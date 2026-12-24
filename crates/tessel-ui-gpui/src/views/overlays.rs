#![forbid(unsafe_code)]

use std::{
    cell::Cell,
    rc::Rc,
    time::Instant,
};

use gpui_kit::{prelude::FluentBuilder, *};

use crate::ambientes::{self, Ambiente, AmbienteId, carga};
use crate::bridge::BackendCommand;
use crate::state::{AppStores, CardWidth, CollectionStyle, DockStyle, OnLaunch, RETRO_LEVELS};
use crate::views::sofa::{self, SofaTarget};
use crate::views::{
    ambiente, artwork,
    theme::{ThemePalette, shape},
};

#[derive(Clone, Copy)]
struct OverlayPalette {
    surface: u32,
    border: u32,
    text: u32,
    muted: u32,
    accent: u32,
}

fn overlay_palette(dark_mode: bool) -> OverlayPalette {
    if dark_mode {
        OverlayPalette {
            surface: 0x171A20,
            border: 0x343A46,
            text: 0xF4F6FA,
            muted: 0x9AA3B2,
            accent: 0x78A9FF,
        }
    } else {
        OverlayPalette {
            surface: 0xF7F8FA,
            border: 0xD7DCE5,
            text: 0x20242C,
            muted: 0x667085,
            accent: 0x3B68C5,
        }
    }
}

pub struct AudioPopoverView {
    pub stores: AppStores,
    pub open: bool,
    pub volume_pct: u8,
    pub selected_output: Option<String>,
    pub on_backend_command: Option<Rc<dyn Fn(BackendCommand)>>,
}

impl AudioPopoverView {
    pub fn new(stores: AppStores) -> Self {
        Self {
            stores,
            open: true,
            volume_pct: 70,
            selected_output: None,
            on_backend_command: None,
        }
    }

    pub fn with_backend_dispatcher(
        mut self,
        dispatcher: impl Fn(BackendCommand) + 'static,
    ) -> Self {
        self.on_backend_command = Some(Rc::new(dispatcher));
        self
    }

    fn segmented_option(
        &self,
        label: &'static str,
        selected: bool,
        id: &'static str,
        game_only: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let audio_privacy = self.stores.audio_privacy.clone();
        let background = if selected { 0x345B96 } else { 0x252A33 };

        div()
            .id(SharedString::from(id))
            .flex_1()
            .p_2()
            .rounded_md()
            .bg(rgb(background))
            .text_color(rgb(0xF4F6FA))
            .child(label)
            .on_click(cx.listener(move |_this, _event, _window, cx| {
                audio_privacy.update(cx, |state, _| {
                    state.game_only_no_discord_echo = game_only;
                });
                cx.notify();
            }))
    }

    fn privacy_switch(&self, enabled: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let audio_privacy = self.stores.audio_privacy.clone();

        div()
            .id("audio-privacy-curtain")
            .w(px(42.0))
            .h(px(24.0))
            .rounded_full()
            .bg(rgb(if enabled { 0x4B82D1 } else { 0x4A515D }))
            .child(
                div()
                    .w(px(18.0))
                    .h(px(18.0))
                    .m_1()
                    .rounded_full()
                    .bg(rgb(0xFFFFFF)),
            )
            .on_click(cx.listener(move |_this, _event, _window, cx| {
                audio_privacy.update(cx, |state, _| {
                    state.privacy_curtain_alt_tab = !state.privacy_curtain_alt_tab;
                });
                cx.notify();
            }))
    }

    fn volume_bar(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let volume = self.volume_pct;

        div()
            .id("audio-volume-bar")
            .w(px(190.0))
            .h(px(8.0))
            .rounded_full()
            .bg(rgb(0x343A46))
            .child(
                div()
                    .w(relative(volume as f32 / 100.0))
                    .h(px(8.0))
                    .rounded_full()
                    .bg(rgb(0x78A9FF)),
            )
            .on_click(cx.listener(|this, _event, _window, cx| {
                this.volume_pct = ((this.volume_pct / 10 + 1) % 11) * 10;
                cx.notify();
            }))
    }
}

impl Render for AudioPopoverView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div();
        }

        let (game_only, privacy_curtain, outputs) = {
            let audio = self.stores.audio_privacy.read(cx);

            (
                audio.game_only_no_discord_echo,
                audio.privacy_curtain_alt_tab,
                audio.available_outputs.clone(),
            )
        };

        let palette = overlay_palette(self.stores.theme_atmosphere.read(cx).dark_mode);
        let selected_output = self.selected_output.clone();
        let refresh_dispatcher = self.on_backend_command.clone();

        let output_rows: Vec<Stateful<Div>> = outputs
            .into_iter()
            .enumerate()
            .map(|(index, output)| {
                let is_selected = selected_output.as_deref() == Some(output.as_str());
                let output_for_click = output.clone();

                div()
                    .id(SharedString::from(format!("audio-output-{index}")))
                    .w_full()
                    .p_2()
                    .rounded_md()
                    .bg(rgb(if is_selected {
                        palette.accent
                    } else {
                        palette.surface
                    }))
                    .text_color(rgb(palette.text))
                    .child(output)
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.selected_output = Some(output_for_click.clone());
                        cx.notify();
                    }))
            })
            .collect();

        let refresh_button = div()
            .id("refresh-audio-outputs")
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(rgb(palette.border))
            .text_color(rgb(palette.text))
            .child("Refrescar salidas")
            .on_click(cx.listener(move |_this, _event, _window, cx| {
                if let Some(dispatcher) = refresh_dispatcher.as_ref() {
                    dispatcher(BackendCommand::RefreshAudioDevices);
                }
                cx.notify();
            }));

        div()
            .w(px(320.0))
            .p_4()
            .rounded_lg()
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.surface))
            .shadow_lg()
            .text_color(rgb(palette.text))
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().child("Audio y privacidad"))
                    .child(
                        div()
                            .id("close-audio-popover")
                            .p_1()
                            .text_color(rgb(palette.muted))
                            .child("×")
                            .on_click(cx.listener(|this, _event, _window, cx| {
                                this.open = false;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(self.segmented_option(
                        "Solo juego (Discord sin eco)",
                        game_only,
                        "audio-game-only",
                        true,
                        cx,
                    ))
                    .child(self.segmented_option(
                        "Toda la PC",
                        !game_only,
                        "audio-whole-pc",
                        false,
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child("Cortina de privacidad en Alt+Tab")
                            .child(
                                div().text_color(rgb(palette.muted)).child(
                                    "Oculta tu escritorio a invitados si cambias de ventana",
                                ),
                            ),
                    )
                    .child(self.privacy_switch(privacy_curtain, cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(format!("Volumen {}%", self.volume_pct))
                    .child(self.volume_bar(cx)),
            )
            .child(
                div()
                    .text_color(rgb(palette.muted))
                    .child("Salidas de audio Windows"),
            )
            .children(output_rows)
            .child(refresh_button)
    }
}

pub struct SettingsPopoverView {
    pub stores: AppStores,
    pub open: bool,
}

impl SettingsPopoverView {
    pub fn new(stores: AppStores) -> Self {
        Self { stores, open: true }
    }

    fn toggle_button(
        &self,
        label: &'static str,
        enabled: bool,
        id: &'static str,
        cx: &mut Context<Self>,
        action: impl Fn(&mut crate::state::ThemeAtmosphereStore) + 'static,
    ) -> Stateful<Div> {
        let theme_store = self.stores.theme_atmosphere.clone();

        div()
            .id(SharedString::from(id))
            .w_full()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(rgb(0x343A46))
            .bg(rgb(if enabled { 0x345B96 } else { 0x252A33 }))
            .text_color(rgb(0xF4F6FA))
            .child(label)
            .on_click(cx.listener(move |_this, _event, _window, cx| {
                theme_store.update(cx, |state, _| action(state));
                cx.notify();
            }))
    }

    fn segmented_theme_option(
        &self,
        label: &'static str,
        selected: bool,
        id: &'static str,
        action: impl Fn(&mut crate::state::ThemeAtmosphereStore) + 'static,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme_store = self.stores.theme_atmosphere.clone();

        div()
            .id(SharedString::from(id))
            .flex_1()
            .p_2()
            .rounded_md()
            .bg(rgb(if selected { 0x345B96 } else { 0x252A33 }))
            .text_color(rgb(0xF4F6FA))
            .child(label)
            .on_click(cx.listener(move |_this, _event, _window, cx| {
                theme_store.update(cx, |state, _| action(state));
                cx.notify();
            }))
    }

    fn atmosphere_tile(
        &self,
        info: &Ambiente,
        selected: bool,
        dark_mode: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme_store = self.stores.theme_atmosphere.clone();
        let id = info.id().clone();
        let colors = info.paleta(dark_mode);
        let (first, second) = (colors.accent, colors.ok);

        div()
            .id(SharedString::from(format!("atmosphere-{}", id.as_str())))
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(rgb(if selected { 0x78A9FF } else { 0x343A46 }))
            .bg(rgb(if selected { 0x252F42 } else { 0x20242C }))
            .child(
                div()
                    .flex()
                    .gap_1()
                    .child(div().w(px(18.0)).h(px(8.0)).bg(rgb(first)))
                    .child(div().w(px(18.0)).h(px(8.0)).bg(rgb(second))),
            )
            .child(info.nombre().to_owned())
            .on_click(cx.listener(move |_this, _event, _window, cx| {
                theme_store.update(cx, |state, _| {
                    state.atmosphere = id.clone();
                });
                cx.notify();
            }))
    }

    fn intensity_bar(&self, intensity: u8, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme_store = self.stores.theme_atmosphere.clone();

        div()
            .id("atmosphere-intensity")
            .w_full()
            .h(px(10.0))
            .rounded_full()
            .bg(rgb(0x343A46))
            .child(
                div()
                    .w(relative(intensity as f32 / 100.0))
                    .h(px(10.0))
                    .rounded_full()
                    .bg(rgb(0x78A9FF)),
            )
            .on_click(cx.listener(move |_this, _event, _window, cx| {
                theme_store.update(cx, |state, _| {
                    state.intensity_pct = match state.intensity_pct {
                        0 => 20,
                        20 => 40,
                        40 => 50,
                        50 => 60,
                        60 => 80,
                        80 => 100,
                        _ => 0,
                    };
                });
                cx.notify();
            }))
    }

    fn static_switch(&self, enabled: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme_store = self.stores.theme_atmosphere.clone();

        div()
            .id("static-atmosphere-mode")
            .w(px(42.0))
            .h(px(24.0))
            .rounded_full()
            .bg(rgb(if enabled { 0x4B82D1 } else { 0x4A515D }))
            .child(
                div()
                    .w(px(18.0))
                    .h(px(18.0))
                    .m_1()
                    .rounded_full()
                    .bg(rgb(0xFFFFFF)),
            )
            .on_click(cx.listener(move |_this, _event, _window, cx| {
                theme_store.update(cx, |state, _| {
                    state.reduce_motion = !state.reduce_motion;
                });
                cx.notify();
            }))
    }
}

impl Render for SettingsPopoverView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div().id("settings-popover");
        }

        let theme = self.stores.theme_atmosphere.read(cx).clone();
        let palette = overlay_palette(theme.dark_mode);
        let current_preset = theme.atmosphere.clone();
        let intensity = theme.intensity_pct;
        let static_mode = theme.reduce_motion;

        let atmosphere_tiles: Vec<Stateful<Div>> = ambientes::catalogo()
            .ambientes
            .iter()
            .map(|info| {
                let selected = *info.id() == current_preset;
                self.atmosphere_tile(info, selected, theme.dark_mode, cx)
            })
            .collect();

        div()
            .id("settings-popover")
            .w(px(320.0))
            .max_h(px(680.0))
            .p_4()
            .rounded_lg()
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.surface))
            .shadow_lg()
            .text_color(rgb(palette.text))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().child("Ajustes"))
                    .child(
                        div()
                            .id("close-settings-popover")
                            .p_1()
                            .text_color(rgb(palette.muted))
                            .child("×")
                            .on_click(cx.listener(|this, _event, _window, cx| {
                                this.open = false;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .text_color(rgb(palette.muted))
                    .child("PERSONALIZACIÓN"),
            )
            .child(
                self.toggle_button("Modo sofá", theme.couch_mode, "couch-mode", cx, |state| {
                    state.couch_mode = !state.couch_mode
                }),
            )
            .child(div().child("Tema"))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(self.segmented_theme_option(
                        "Oscuro",
                        theme.dark_mode,
                        "theme-dark",
                        |state| state.dark_mode = true,
                        cx,
                    ))
                    .child(self.segmented_theme_option(
                        "Claro",
                        !theme.dark_mode,
                        "theme-light",
                        |state| state.dark_mode = false,
                        cx,
                    )),
            )
            .child(div().child("Estilo de vista"))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(self.segmented_theme_option(
                        "Mazos",
                        theme.deck_view,
                        "view-decks",
                        |state| state.deck_view = true,
                        cx,
                    ))
                    .child(self.segmented_theme_option(
                        "Clásica",
                        !theme.deck_view,
                        "view-classic",
                        |state| state.deck_view = false,
                        cx,
                    )),
            )
            .child(div().child("Estilo de colección"))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(self.segmented_theme_option(
                        "Original",
                        theme.collection_style == CollectionStyle::Original,
                        "collection-style-original",
                        |state| state.collection_style = CollectionStyle::Original,
                        cx,
                    ))
                    .child(self.segmented_theme_option(
                        "Tarjeta",
                        theme.collection_style == CollectionStyle::Tarjeta,
                        "collection-style-tarjeta",
                        |state| state.collection_style = CollectionStyle::Tarjeta,
                        cx,
                    )),
            )
            .child(div().child("Ambiente visual"))
            .child(div().grid().grid_cols(2).gap_2().children(atmosphere_tiles))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child("Intensidad")
                    .child(format!("{intensity}%")),
            )
            .child(self.intensity_bar(intensity, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child("Reducir movimiento")
                    .child(self.static_switch(static_mode, cx)),
            )
            .child(self.toggle_button(
                "Portadas desde la tienda (internet)",
                theme.fetch_store_covers,
                "fetch-store-covers",
                cx,
                |state| state.fetch_store_covers = !state.fetch_store_covers,
            ))
    }
}

/// Popover flotante de Ajustes anclado al engranaje del NavRail (fiel al prototipo U7),
/// con selector "Estilo de colección: Original | Tarjeta" junto a Mazos / Clásica.
#[derive(Default)]
pub struct SettingsPopoverLayer {
    visible: bool,
    changed: Option<Instant>,
    advanced: Rc<Cell<bool>>,
    /// El selector de ambientes está abierto.
    atmospheres: Rc<Cell<bool>>,
    picker: super::theme::Transition,
    switches: std::collections::HashMap<&'static str, [super::theme::Transition; 2]>,
    tiles: std::collections::HashMap<AmbienteId, super::theme::Transition>,
}

impl SettingsPopoverLayer {
    fn ease_out(t: f32) -> f32 {
        super::theme::ease_out(t)
    }

    pub fn layer(
        &mut self,
        open: bool,
        stores: &AppStores,
        command_tx: &flume::Sender<BackendCommand>,
        window: &mut Window,
        cx: &mut Context<super::shell::MainWindow>,
        close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let theme = stores.theme_atmosphere.read(cx).clone();
        let p = theme.palette();
        if self.visible != open {
            self.visible = open;
            self.changed = Some(Instant::now());
        }
        let mut opacity = if open { 1.0 } else { 0.0 };
        if let Some(start) = self.changed {
            let ms = start.elapsed().as_secs_f32() * 1000.0;
            if theme.reduce_motion || cx.reduce_motion() || ms >= if open { 160.0 } else { 170.0 } {
                self.changed = None;
            } else {
                let progress = Self::ease_out(ms / 160.0);
                opacity = if open { progress } else { 1.0 - progress };
                window.request_animation_frame();
            }
        }
        if !open && self.changed.is_none() {
            self.atmospheres.set(false);
            self.picker = Default::default();
            return div().absolute().into_any_element();
        }
        let picking = self.atmospheres.get();
        let picker_in = self.picker.sample(
            picking as u8 as f32,
            160.,
            super::theme::ease_out,
            theme.reduce_motion || cx.reduce_motion(),
            window,
        );
        let scale = 0.96 + 0.04 * opacity;
        let store = stores.theme_atmosphere.clone();
        let demo = stores.catalog.read(cx).demo;

        let field = |label: &'static str| {
            div()
                .text_size(px(12.0))
                .line_height(px(17.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(p.ink_muted))
                .child(label)
        };
        let control = |id: &'static str| {
            div()
                .id(id)
                .sofa()
                .flex()
                .items_center()
                .justify_center()
                .h(px(38.0))
                .gap(px(6.0))
                .rounded(px(p.radio(shape::CONTROL)))
                .border_2()
                .border_color(rgb(p.border))
                .overflow_hidden()
                .cursor_pointer()
                .text_size(px(13.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(p.ink))
                .hover(move |s| s.border_color(rgb(p.ink_muted)))
        };
        let retro = theme.atmosphere == AmbienteId::RETRO_TV;
        let retro_name = RETRO_LEVELS
            .iter()
            .find(|(level, _)| *level == theme.retro_lines_pct)
            .map_or("", |(_, name)| *name);
        let segment = |id: SharedString, label: String, active: bool| {
            div()
                .id(id)
                .sofa()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .h(px(32.0))
                .rounded(px(p.radio(7.0)))
                .cursor_pointer()
                .text_size(px(12.5))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(if active { p.on_accent() } else { p.ink_muted }))
                .when(active, |e| e.bg(rgb(p.accent)))
                .when(!active, |e| e.hover(move |s| s.text_color(rgb(p.ink))))
                .child(label)
        };
        let option = |id: &'static str,
                      label: &'static str,
                      active: bool,
                      action: fn(&mut crate::state::ThemeAtmosphereStore)| {
            let store = store.clone();
            segment(id.into(), label.to_owned(), active).on_click(move |_, _, cx| {
                    store.update(cx, |t, cx| {
                        action(t);
                        cx.notify();
                    })
                })
        };
        let group = || {
            div()
                .flex()
                .items_center()
                .gap(px(3.0))
                .rounded(px(p.radio(shape::CONTROL)))
                .overflow_hidden()
                .p(px(3.0))
                .border_2()
                .border_color(rgb(p.border))
                .bg(rgb(p.surface))
        };
        let section = |label: &'static str| {
            div()
                .flex()
                .flex_col()
                .min_w(px(0.0))
                .gap(px(6.0))
                .child(field(label))
        };
        let instant = theme.reduce_motion || cx.reduce_motion();
        let height = (f32::from(window.viewport_size().height) - 28.0).max(1.0);
        let mut switch_pill = |id: &'static str, enabled: bool| {
            let tracks = self.switches.entry(id).or_default();
            let target = enabled as u8 as f32;
            let bg = tracks[0].sample(target, 150., super::theme::ease, instant, window);
            let knob = tracks[1].sample(target, 160., super::theme::ease_out, instant, window);
            div()
                .id(id)
                .sofa()
                .relative()
                .w(px(44.0))
                .h(px(24.0))
                .rounded_full()
                .border_1()
                .border_color(rgb(super::theme::mix(p.border, p.accent, bg)))
                .bg(rgb(super::theme::mix(p.surface_2, p.accent, bg)))
                .cursor_pointer()
                .child(
                    div()
                        .absolute()
                        .top(px(2.0))
                        .left(px(2. + 20. * knob))
                        .size(px(18.0))
                        .rounded_full()
                        .bg(rgb(super::theme::mix(p.ink_muted, 0xffffff, bg))),
                )
        };

        let intensity_ratio = theme.intensity_pct.min(100) as f32 / 100.0;
        let intensity_bounds = Rc::new(Cell::new(None::<Bounds<Pixels>>));
        let intensity_pos = intensity_bounds.clone();
        let intensity_store = store.clone();
        let apply_intensity = Rc::new(move |x: Pixels, cx: &mut App| {
            if let Some(b) = intensity_pos.get() {
                let frac =
                    (f32::from(x - b.origin.x) / f32::from(b.size.width).max(1.0)).clamp(0.0, 1.0);
                let val = (frac * 100.0).round() as u8;
                intensity_store.update(cx, |t, cx| {
                    if t.intensity_pct != val {
                        t.set_intensity(val);
                        cx.notify();
                    }
                });
            }
        });
        let press_intensity = apply_intensity.clone();
        let intensity_slider = div()
            .on_children_prepainted(move |children, _, _| {
                intensity_bounds.set(children.first().copied())
            })
            .id("atmosphere-intensity")
            .h(px(18.0))
            .w_full()
            .px(px(7.5))
            .flex()
            .items_center()
            .cursor_pointer()
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(6.0))
                    .rounded_full()
                    .bg(rgb(p.surface_2))
                    .child(
                        div()
                            .h_full()
                            .w(relative(intensity_ratio))
                            .rounded_full()
                            .bg(rgb(p.accent)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(relative(intensity_ratio))
                            .ml(px(-7.5))
                            .top(px(-4.5))
                            .size(px(15.0))
                            .rounded_full()
                            .bg(rgb(p.accent)),
                    ),
            )
            .on_mouse_down(MouseButton::Left, move |ev, _, cx| {
                press_intensity(ev.position.x, cx)
            })
            .on_mouse_move(move |ev, _, cx| {
                if ev.dragging() {
                    apply_intensity(ev.position.x, cx)
                }
            });

        let sofa = store.clone();
        let static_store = store.clone();
        let background_store = store.clone();
        let covers_store = store.clone();
        let covers_tx = command_tx.clone();
        let advanced = self.advanced.clone();

        let switch_row = |label: &'static str, note: &'static str, pill: Stateful<Div>| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(field(label).text_color(rgb(p.ink)))
                        .when(!note.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_size(px(11.5))
                                    .line_height(px(15.0))
                                    .text_color(rgb(p.ink_muted))
                                    .child(note),
                            )
                        }),
                )
                .child(pill.flex_shrink_0())
        };
        let choose = self.atmospheres.clone();
        let current = ambientes::catalogo()
            .elegir(&theme.atmosphere)
            .nombre()
            .to_owned();
        let atmosphere = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(atmosphere_thumb(p, 64.0, 42.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::BOLD)
                    .child(current),
            )
            .child(
                control("choose-atmosphere")
                    .px(px(14.0))
                    .bg(rgb(if picking { p.accent } else { p.surface }))
                    .text_color(rgb(if picking { p.on_accent() } else { p.ink }))
                    .child(if picking { "Listo" } else { "Cambiar" })
                    .on_click(cx.listener(move |_, _, _, cx| {
                        choose.set(!choose.get());
                        cx.notify();
                    })),
            );

        let mut panel = div()
            .flex()
            .flex_col()
            .min_w(px(0.0))
            .gap(px(14.0 * scale))
            .p(px(16.0 * scale))
            .text_color(rgb(p.ink))
            .text_size(px(12.5))
            .line_height(px(17.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(20.0))
                            .line_height(px(24.0))
                            .font_weight(FontWeight::BOLD)
                            .child("Ajustes"),
                    )
                    .child(
                        control("close-settings-popover")
                            .size(px(36.0))
                            .child(artwork::line_icon(
                                r#"<path d="M5 5l14 14M5 19L19 5"/>"#,
                                p.ink_muted,
                                15,
                            ))
                            .on_click(close),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(p.accent_text))
                    .child("PERSONALIZACIÓN"),
            )
            .child(
                section("Tema").child(
                    group()
                        .child(option("theme-dark", "Oscuro", theme.dark_mode, |t| {
                            t.dark_mode = true
                        }))
                        .child(option("theme-light", "Claro", !theme.dark_mode, |t| {
                            t.dark_mode = false
                        })),
                ),
            )
            .child(section("Ambiente visual").child(atmosphere))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(field(if retro { "Líneas de tele" } else { "Intensidad" }))
                            .child(if retro {
                                retro_name.to_owned()
                            } else {
                                format!("{}%", theme.intensity_pct)
                            }),
                    )
                    .child(if retro {
                        group()
                            .children(RETRO_LEVELS.map(|(level, _)| {
                                let store = store.clone();
                                let id = format!("retro-lines-{level}");
                                let active = theme.retro_lines_pct == level;
                                segment(id.into(), format!("{level}%"), active)
                                    .on_click(move |_, _, cx| {
                                        store.update(cx, |t, cx| {
                                            t.retro_lines_pct = level;
                                            cx.notify();
                                        })
                                    })
                            }))
                            .into_any_element()
                    } else {
                        intensity_slider.into_any_element()
                    }),
            )
            .child(switch_row(
                "Fondo animado",
                "Solo mueve el ambiente",
                switch_pill("animated-background", theme.animated_background).on_click(
                    move |_, _, cx| {
                        background_store.update(cx, |t, cx| {
                            t.animated_background = !t.animated_background;
                            cx.notify();
                        })
                    },
                ),
            ))
            .child(switch_row(
                "Reducir movimiento",
                "Apaga todas las animaciones",
                switch_pill("reduce-motion", theme.reduce_motion).on_click(move |_, _, cx| {
                    static_store.update(cx, |t, cx| {
                        t.reduce_motion = !t.reduce_motion;
                        cx.notify();
                    })
                }),
            ))
            .child(section("Ancho de tarjetas").child(group().children(
                CardWidth::ALL.map(|width| {
                    let store = store.clone();
                    let id = format!("card-width-{}", width.label());
                    segment(id.into(), width.label().into(), theme.card_width == width)
                        .on_click(move |_, _, cx| {
                            store.update(cx, |t, cx| {
                                t.card_width = width;
                                cx.notify();
                            })
                        })
                }),
            )))
            .child(
                section("Estilo de vista").child(
                    group()
                        .child(option("view-decks", "Mazos", theme.deck_view, |t| {
                            t.deck_view = true
                        }))
                        .child(option("view-classic", "Clásica", !theme.deck_view, |t| {
                            t.deck_view = false
                        })),
                ),
            )
            .child(
                section("Estilo de colección").child(
                    group()
                        .child(option(
                            "collection-style-original",
                            "Original",
                            theme.collection_style == CollectionStyle::Original,
                            |t| t.collection_style = CollectionStyle::Original,
                        ))
                        .child(option(
                            "collection-style-tarjeta",
                            "Tarjeta",
                            theme.collection_style == CollectionStyle::Tarjeta,
                            |t| t.collection_style = CollectionStyle::Tarjeta,
                        )),
                ),
            )
            .child(section("Estilo del tablero").child(group().children(
                DockStyle::ALL.map(|style| {
                    let store = store.clone();
                    let id = format!("dock-style-{}", style.label());
                    segment(id.into(), style.label().into(), theme.dock_style == style)
                        .on_click(move |_, _, cx| {
                            store.update(cx, |t, cx| {
                                t.dock_style = style;
                                cx.notify();
                            })
                        })
                }),
            )))
            // Los nombres son largos: uno por renglón.
            .child(section("Al abrir un juego").child(group().flex_col().children(
                OnLaunch::ALL.map(|choice| {
                    let store = store.clone();
                    let id = format!("on-launch-{}", choice.label());
                    segment(id.into(), choice.label().into(), theme.on_launch == choice)
                        .flex_none()
                        .w_full()
                        .on_click(move |_, _, cx| {
                            store.update(cx, |t, cx| {
                                t.on_launch = choice;
                                cx.notify();
                            })
                        })
                }),
            )))
            .child(switch_row(
                "Modo sofá",
                "Para jugar desde lejos con el mando",
                switch_pill("couch-mode", theme.couch_mode).on_click(move |_, _, cx| {
                    sofa.update(cx, |t, cx| {
                        t.couch_mode = !t.couch_mode;
                        cx.notify();
                    })
                }),
            ))
            .child(switch_row(
                "Portadas desde la tienda (internet)",
                "",
                switch_pill("fetch-store-covers", theme.fetch_store_covers).on_click(
                    move |_, _, cx| {
                        let mut next = true;
                        covers_store.update(cx, |t, cx| {
                            t.fetch_store_covers = !t.fetch_store_covers;
                            next = t.fetch_store_covers;
                            cx.notify();
                        });
                        let _ = covers_tx.try_send(BackendCommand::SetFetchStoreCovers(next));
                    },
                ),
            ))
            // LAN, audio y privacidad aún no actúan: solo en la demostración.
            .when(demo, |el| el.child(
                div()
                    .id("settings-advanced")
                    .sofa()
                    .border_t_1()
                    .border_color(rgb(p.border))
                    .pt(px(10.0))
                    .cursor_pointer()
                    .child(field("Ajustes avanzados"))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        advanced.set(!advanced.get());
                        cx.notify();
                    })),
            ));

        if demo && self.advanced.get() {
            let session = stores.session.clone();
            let audio = stores.audio_privacy.clone();
            let privacy = audio.read(cx).clone();
            let lan = session.read(cx).lan_enabled;
            panel = panel.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(field("Descubrimiento LAN automático"))
                    .child(switch_pill("auto-lan", lan).on_click(move |_, _, cx| {
                        session.update(cx, |s, cx| {
                            s.lan_enabled = !s.lan_enabled;
                            cx.notify();
                        })
                    })),
            );
            for (id, label, value, game_only) in [
                (
                    "adv-game-audio",
                    "Solo audio del juego",
                    privacy.game_only_no_discord_echo,
                    true,
                ),
                (
                    "adv-privacy-curtain",
                    "Privacidad al cambiar de ventana",
                    privacy.privacy_curtain_alt_tab,
                    false,
                ),
            ] {
                let audio = audio.clone();
                panel = panel.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(field(label))
                        .child(
                            switch_pill(id, value).on_click(cx.listener(move |_, _, _, cx| {
                                audio.update(cx, |s, cx| {
                                    if game_only {
                                        s.game_only_no_discord_echo = !s.game_only_no_discord_echo;
                                    } else {
                                        s.privacy_curtain_alt_tab = !s.privacy_curtain_alt_tab;
                                    }
                                    cx.notify();
                                });
                                cx.notify();
                            })),
                        ),
                );
            }
        }

        let picker = (picker_in > 0.001).then(|| {
            self.atmosphere_picker(&theme, stores, p, picker_in * opacity, instant, window, cx)
        });
        let panel = div()
            .absolute()
            .left(px(SETTINGS_LEFT))
            .bottom(px(14.0))
            .w(px(SETTINGS_WIDTH * scale))
            .max_h(px(height))
            .shadow(p.drop_shadow(shape::DROP))
            .opacity(opacity)
            .bg(rgb(p.surface))
            .rounded(px(p.radio(shape::PANEL)))
            .border_2()
            .border_color(rgb(p.border))
            .overflow_hidden()
            .occlude()
            .child(ambiente::panel(p, p.surface, p.radio(shape::PANEL)))
            .child(
                div()
                    .id("settings-popover")
                    .max_h(px((height - 4.0).max(1.0)))
                    .overflow_y_scroll()
                    .child(panel),
            );
        div()
            .absolute()
            .inset_0()
            .child(sofa::panel_start(open))
            .child(panel)
            .children(picker)
            .child(sofa::panel_end())
            .into_any_element()
    }

    /// Las miniaturas en su propio panel, al lado de Ajustes o encima si no cabe.
    #[allow(clippy::too_many_arguments)]
    fn atmosphere_picker(
        &mut self,
        theme: &crate::state::ThemeAtmosphereStore,
        stores: &AppStores,
        p: ThemePalette,
        opacity: f32,
        instant: bool,
        window: &mut Window,
        cx: &mut Context<super::shell::MainWindow>,
    ) -> Div {
        let view = window.viewport_size();
        let (left, width) = picker_place(view.width.into());
        let columns = (((width - 32.0 + 10.0) / 130.0).floor() as usize).clamp(2, 4);
        let tile_w = ((width - 36.0 - 10.0 * (columns - 1) as f32) / columns as f32).floor();
        let mut tiles = div().flex().flex_col().gap(px(10.0));
        let catalog = ambientes::catalogo();
        self.tiles.retain(|id, _| catalog.buscar(id).is_some());
        for line in catalog.ambientes.chunks(columns) {
            let mut row = div().flex().gap(px(10.0));
            for info in line {
                let selected = catalog.elegir(&theme.atmosphere).id() == info.id();
                let level = self.tiles.entry(info.id().clone()).or_default().sample(
                    selected as u8 as f32,
                    140.,
                    super::theme::ease,
                    instant,
                    window,
                );
                let id = info.id().clone();
                let name = info.nombre().to_owned();
                let (author, author_color) = if info.avisos.is_empty() {
                    (format!("de {}", info.autor()), p.ink_muted)
                } else {
                    (format!("poco contraste · de {}", info.autor()), p.warn)
                };
                let store = stores.theme_atmosphere.clone();
                row = row.child(
                    div()
                        .id(SharedString::from(format!("ambiente-{}", id.as_str())))
                        .sofa()
                        .role(Role::Button)
                        .aria_label(format!("{name}, {author}"))
                        .w(px(tile_w))
                        .p(px(5.0))
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .rounded(px(p.radio(shape::CARD)))
                        .border_2()
                        .border_color(rgb(super::theme::mix(p.border, p.accent, level)))
                        .bg(rgb(super::theme::mix(
                            p.surface,
                            p.accent,
                            0.22 * level,
                        )))
                        .cursor_pointer()
                        .when(!selected, |el| {
                            el.hover(move |s| s.border_color(rgb(p.ink_muted)))
                        })
                        .child(atmosphere_thumb(
                            info.paleta(theme.dark_mode),
                            tile_w - 14.0,
                            62.0,
                        ))
                        .child(
                            div()
                                .px(px(3.0))
                                .truncate()
                                .text_size(px(12.5))
                                .line_height(px(17.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(super::theme::mix(p.ink_muted, p.ink, level)))
                                .child(name),
                        )
                        .child(
                            div()
                                .px(px(3.0))
                                .truncate()
                                .text_size(px(11.0))
                                .line_height(px(14.0))
                                .text_color(rgb(author_color))
                                .child(author),
                        )
                        .on_click(move |_, _, cx| {
                            store.update(cx, |t, cx| {
                                t.atmosphere = id.clone();
                                cx.notify();
                            })
                        }),
                );
            }
            tiles = tiles.child(row);
        }
        let open = self.atmospheres.clone();
        let height = (f32::from(view.height) - 28.0).max(1.0);
        div()
            .absolute()
            .left(px(left - 10.0 * (1.0 - opacity)))
            .bottom(px(14.0))
            .w(px(width))
            .max_h(px(height))
            .opacity(opacity)
            .bg(rgb(p.surface))
            .rounded(px(p.radio(shape::PANEL)))
            .border_2()
            .border_color(rgb(p.border))
            .shadow(p.drop_shadow(shape::DROP))
            .overflow_hidden()
            .occlude()
            .text_color(rgb(p.ink))
            // Si se cierra Ajustes, también se va el selector.
            .child(sofa::panel_start(self.visible && self.atmospheres.get()))
            .child(ambiente::panel(p, p.surface, p.radio(shape::PANEL)))
            .child(
                div()
                    .id("atmosphere-picker")
                    .max_h(px((height - 4.0).max(1.0)))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .p(px(16.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(18.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child("Ambiente visual"),
                            )
                            .child(
                                div()
                                    .id("close-atmosphere-picker")
                                    .sofa()
                                    .role(Role::Button)
                                    .aria_label("Cerrar el selector")
                                    .size(px(36.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(p.radio(shape::CONTROL)))
                                    .border_2()
                                    .border_color(rgb(p.border))
                                    .cursor_pointer()
                                    .hover(move |s| s.border_color(rgb(p.ink_muted)))
                                    .child(artwork::line_icon(
                                        r#"<path d="M5 5l14 14M5 19L19 5"/>"#,
                                        p.ink_muted,
                                        15,
                                    ))
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        open.set(false);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(tiles)
                    .children(atmosphere_problems(&catalog, &theme.atmosphere, p))
                    .child(atmosphere_actions(stores, p)),
            )
            .child(sofa::panel_end())
    }

    /// Abre o cierra el selector de ambientes.
    pub fn show_atmospheres(&self, open: bool) {
        self.atmospheres.set(open);
    }

    /// Cierra el selector y dice si estaba abierto.
    pub fn close_atmospheres(&self) -> bool {
        self.atmospheres.replace(false)
    }
}

const SETTINGS_LEFT: f32 = 72.0;
const SETTINGS_WIDTH: f32 = 330.0;

/// Posición y ancho del selector de ambientes: junto a Ajustes o, sin sitio, encima.
fn picker_place(view_width: f32) -> (f32, f32) {
    let beside = SETTINGS_LEFT + SETTINGS_WIDTH + 18.0;
    let room = view_width - beside - 18.0;
    if room >= 310.0 {
        (beside, room.min(560.0))
    } else {
        let width = (view_width - SETTINGS_LEFT - 14.0).clamp(1.0, 420.0);
        (SETTINGS_LEFT, width)
    }
}

/// Avisos del ambiente elegido y archivos que no se pudieron usar, cada uno con su motivo.
fn atmosphere_problems(
    catalog: &ambientes::Catalogo,
    chosen: &AmbienteId,
    p: ThemePalette,
) -> Vec<Div> {
    let chosen = catalog.elegir(chosen);
    let low = (!chosen.avisos.is_empty()).then(|| {
        (
            format!("«{}» se puede usar, pero cuesta leerlo", chosen.nombre()),
            chosen.avisos.join("\n"),
            p.warn,
        )
    });
    let broken = catalog
        .danados
        .iter()
        .map(|bad| (format!("{} no se puede usar", bad.archivo), bad.error.clone(), p.danger));
    low.into_iter()
        .chain(broken)
        .map(|(title, detail, color)| {
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .p(px(10.0))
                .rounded(px(p.radio(shape::CONTROL)))
                .border_2()
                .border_color(rgb(color))
                .bg(rgb(p.surface_2))
                .text_size(px(12.0))
                .line_height(px(16.0))
                .child(div().font_weight(FontWeight::BOLD).child(title))
                .child(detail)
        })
        .collect()
}

/// Los botones para hacer y probar ambientes propios.
fn atmosphere_actions(stores: &AppStores, p: ThemePalette) -> Div {
    let button = |id: &'static str, label: &'static str| {
        div()
            .id(id)
            .sofa()
            .role(Role::Button)
            .aria_label(label)
            .flex()
            .items_center()
            .justify_center()
            .h(px(36.0))
            .px(px(12.0))
            .rounded(px(p.radio(shape::CONTROL)))
            .border_2()
            .border_color(rgb(p.border))
            .bg(rgb(p.surface))
            .cursor_pointer()
            .text_size(px(12.5))
            .font_weight(FontWeight::BOLD)
            .hover(move |s| s.border_color(rgb(p.ink_muted)))
            .child(label)
    };
    let (open, reload, duplicate) = (stores.clone(), stores.clone(), stores.clone());
    div()
        .flex()
        .flex_wrap()
        .gap(px(8.0))
        .child(button("open-atmospheres", "Abrir carpeta").on_click(move |_, _, cx| {
            let ready = atmosphere_folder().and_then(|dir| carga::preparar(dir).map(|()| dir));
            match ready {
                Ok(dir) => cx.open_with_system(dir),
                Err(error) => say(&open, error, cx),
            }
        }))
        .child(button("reload-atmospheres", "Volver a cargar").on_click(move |_, _, cx| {
            reload_atmospheres(&reload, cx);
        }))
        .child(button("duplicate-atmosphere", "Duplicar para editar").on_click(move |_, _, cx| {
            let catalog = ambientes::catalogo();
            let chosen = &duplicate.theme_atmosphere.read(cx).atmosphere;
            let source = catalog.elegir(chosen).id().clone();
            let copied = atmosphere_folder().and_then(|dir| carga::duplicar(dir, &catalog, &source));
            match copied {
                Ok(id) => {
                    let file = format!("Se creó «{}.toml» en la carpeta de ambientes.", id.as_str());
                    duplicate.theme_atmosphere.update(cx, |theme, _| theme.atmosphere = id);
                    reload_atmospheres(&duplicate, cx);
                    say(&duplicate, file, cx);
                }
                Err(error) => say(&duplicate, error, cx),
            }
        }))
}

fn atmosphere_folder() -> Result<&'static std::path::Path, String> {
    carga::mi_carpeta().ok_or_else(|| "Esta sesión no tiene carpeta de datos.".to_owned())
}

fn say(stores: &AppStores, notice: String, cx: &mut App) {
    stores.session.update(cx, |session, cx| {
        session.notice = Some(notice);
        cx.notify();
    });
}

fn reload_atmospheres(stores: &AppStores, cx: &mut App) {
    let catalog = carga::recargar();
    let missing = catalog.aviso_si_falta(&stores.theme_atmosphere.read(cx).atmosphere);
    // Aunque el ajuste sea el mismo, sus colores pueden haber cambiado.
    stores.theme_atmosphere.update(cx, |_, cx| cx.notify());
    if let Some(missing) = missing {
        say(stores, missing, cx);
    }
}

/// Miniatura de un ambiente: una ventana de juguete con sus colores sobre su escena.
fn atmosphere_thumb(p: ThemePalette, w: f32, h: f32) -> Div {
    let unit = h / 6.0;
    let card = |color: u32| {
        div()
            .flex_1()
            .h_full()
            .rounded(px(p.radio(unit * 0.5)))
            .border_1()
            .border_color(rgb(p.border))
            .bg(rgb(color))
    };
    div()
        .flex_shrink_0()
        .flex()
        .w(px(w))
        .h(px(h))
        .rounded(px(10.0))
        .overflow_hidden()
        .border_2()
        .border_color(rgb(p.border))
        .bg(rgb(p.bg))
        .child(ambiente::miniatura(p))
        .child(
            div()
                .w(px(unit * 1.5))
                .h_full()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(unit * 0.4))
                .pt(px(unit * 0.6))
                .rounded_l(px(8.0))
                .bg(rgb(p.surface))
                .child(div().size(px(unit * 0.8)).rounded(px(2.0)).bg(rgb(p.accent)))
                .child(div().size(px(unit * 0.8)).rounded(px(2.0)).bg(rgb(p.border))),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(unit * 0.6))
                .p(px(unit * 0.7))
                .child(
                    div()
                        .w(relative(0.55))
                        .h(px(unit * 0.6))
                        .rounded_full()
                        .bg(rgb(p.ink)),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .gap(px(unit * 0.5))
                        .child(card(p.accent))
                        .child(card(p.ok))
                        .child(card(p.surface_2)),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn the_atmosphere_picker_stays_inside_the_window() {
        for width in [640., 800., 1024., 1280., 1920.] {
            let (left, w) = picker_place(width);
            assert!(left >= SETTINGS_LEFT && left + w <= width, "{width}: {left} {w}");
            assert!(w >= 300., "{width}: {w}");
        }
        // Con sitio no tapa Ajustes.
        assert!(picker_place(1280.).0 > SETTINGS_LEFT + SETTINGS_WIDTH);
        let layer = SettingsPopoverLayer::default();
        assert!(!layer.close_atmospheres());
        layer.show_atmospheres(true);
        assert!(layer.close_atmospheres() && !layer.close_atmospheres());
    }
}
