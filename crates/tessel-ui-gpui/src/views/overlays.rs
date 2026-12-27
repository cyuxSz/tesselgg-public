#![forbid(unsafe_code)]

use std::{
    cell::Cell,
    rc::Rc,
    time::Instant,
};

use gpui_kit::{prelude::FluentBuilder, *};

use crate::ambientes::{self, AmbienteId, carga};
use crate::bridge::BackendCommand;
use crate::idioma::{self, Idioma};
use crate::state::{
    AppStores, CardWidth, CollectionStyle, DockStyle, OnLaunch, RETRO_LEVELS, retro_level_label,
};
use crate::views::sofa::{self, SofaTarget};
use crate::views::{
    ambiente, artwork, locales, optica,
    theme::{ThemePalette, shape},
};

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
    /// El aviso de los juegos locales.
    pub(super) aviso_local: locales::Aviso,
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
        let idioma = theme.idioma;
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
            self.aviso_local.cerrar();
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
                .h(px(sofa::zona(38.0)))
                .gap(px(6.0))
                .rounded(px(p.radio(shape::CONTROL)))
                .border_2()
                .border_color(rgb(p.border))
                .overflow_hidden()
                .cursor_pointer()
                .text_size(px(13.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(p.ink))
                .tab_index(0)
                .focus_visible(move |s| s.border_color(rgb(p.warn)))
                .hover(move |s| s.border_color(rgb(p.ink_muted)))
        };
        let retro = theme.atmosphere == AmbienteId::RETRO_TV;
        let retro_name = retro_level_label(theme.retro_lines_pct, idioma);
        let segment = |id: SharedString, label: String, active: bool| {
            div()
                .id(id)
                .sofa()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .h(px(sofa::zona(32.0)))
                .rounded(px(optica::radio_interior(p.radio(shape::CONTROL), 3. + shape::LINE)))
                .border_2()
                .border_color(rgba(0))
                .tab_index(0)
                .focus_visible(move |s| s.border_color(rgb(p.warn)))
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
            let pill = div()
                .relative()
                .w(px(44.0))
                .h(px(24.0))
                .rounded_full()
                .border_1()
                .border_color(rgb(super::theme::mix(p.border, p.accent, bg)))
                .bg(rgb(super::theme::mix(p.surface_2, p.accent, bg)))
                .child(
                    div()
                        .absolute()
                        .top(px(2.0))
                        .left(px(2. + 20. * knob))
                        .size(px(18.0))
                        .rounded_full()
                        .bg(rgb(super::theme::mix(p.ink_muted, 0xffffff, bg))),
                );
            let extra = sofa::margen(24.0);
            div()
                .id(id)
                .sofa()
                .py(px(extra - 2.0))
                .px(px(2.0))
                .my(px(-extra))
                .mx(px(-4.0))
                .rounded(px(p.radio(shape::CONTROL)))
                .border_2()
                .border_color(rgba(0))
                .tab_index(0)
                .focus_visible(move |s| s.border_color(rgb(p.warn)))
                .cursor_pointer()
                .child(pill)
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
        let key_store = store.clone();
        let intensity_slider = div()
            .on_children_prepainted(move |children, _, _| {
                intensity_bounds.set(children.first().copied())
            })
            .id("atmosphere-intensity")
            .h(px(sofa::zona(18.0)))
            .my(px(-sofa::margen(18.0)))
            .w_full()
            .px(px(7.5))
            .flex()
            .items_center()
            .cursor_pointer()
            .rounded_full()
            .tab_index(0)
            .focus_visible(move |s| s.bg(super::color_alpha(p.accent, 90)))
            .on_key_down(move |ev, _, cx| {
                let step = match ev.keystroke.key.as_str() {
                    "left" | "down" => -5,
                    "right" | "up" => 5,
                    _ => return,
                };
                key_store.update(cx, |t, cx| {
                    t.set_intensity(t.intensity_pct.saturating_add_signed(step));
                    cx.notify();
                });
                cx.stop_propagation();
            })
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(6.0))
                    .rounded_full()
                    .bg(rgb(p.border))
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
            .nombre(idioma)
            .to_owned();
        let atmosphere = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(atmosphere_thumb(p, 64.0, 42.0, p.radio(10.0)))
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
                    .child(if picking {
                        idioma::ajustes::LISTO.get(idioma)
                    } else {
                        idioma::ajustes::CAMBIAR.get(idioma)
                    })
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
                            .child(idioma::ajustes::AJUSTES.get(idioma)),
                    )
                    .child(
                        control("close-settings-popover")
                            .size(px(sofa::zona(36.0)))
                            .child(artwork::line_icon(
                                r#"<path d="M5 5l14 14M5 19L19 5"/>"#,
                                p.ink_muted,
                                16,
                            ))
                            .on_click(close),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(p.accent_text))
                    .child(idioma::ajustes::PERSONALIZACION.get(idioma)),
            )
            .child(
                section(idioma::ajustes::IDIOMA_TITULO.get(idioma)).child(group().children(
                    Idioma::ALL.map(|choice| {
                        let store = store.clone();
                        let id = format!("language-{}", choice.codigo());
                        segment(id.into(), choice.nombre().to_owned(), theme.idioma == choice)
                            .on_click(move |_, _, cx| {
                                store.update(cx, |t, cx| {
                                    t.idioma = choice;
                                    cx.notify();
                                })
                            })
                    }),
                )),
            )
            .child(
                section(idioma::ajustes::TEMA.get(idioma)).child(
                    group()
                        .child(option(
                            "theme-dark",
                            idioma::ajustes::OSCURO.get(idioma),
                            theme.dark_mode,
                            |t| t.dark_mode = true,
                        ))
                        .child(option(
                            "theme-light",
                            idioma::ajustes::CLARO.get(idioma),
                            !theme.dark_mode,
                            |t| t.dark_mode = false,
                        )),
                ),
            )
            .child(section(idioma::ajustes::AMBIENTE_VISUAL.get(idioma)).child(atmosphere))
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
                            .child(field(if retro {
                                idioma::ajustes::LINEAS_DE_TELE.get(idioma)
                            } else {
                                idioma::ajustes::INTENSIDAD.get(idioma)
                            }))
                            .child(if retro {
                                retro_name.to_owned()
                            } else {
                                String::new()
                            })
                            .when(!retro, |el| {
                                el.child(optica::cifras(&format!("{}%", theme.intensity_pct), 12.5))
                            }),
                    )
                    .child(if retro {
                        group()
                            .children(RETRO_LEVELS.map(|level| {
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
                idioma::ajustes::FONDO_ANIMADO.get(idioma),
                idioma::ajustes::FONDO_ANIMADO_NOTA.get(idioma),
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
                idioma::ajustes::REDUCIR_MOVIMIENTO.get(idioma),
                idioma::ajustes::REDUCIR_MOVIMIENTO_NOTA.get(idioma),
                switch_pill("reduce-motion", theme.reduce_motion).on_click(move |_, _, cx| {
                    static_store.update(cx, |t, cx| {
                        t.reduce_motion = !t.reduce_motion;
                        cx.notify();
                    })
                }),
            ))
            .child(section(idioma::ajustes::ANCHO_TARJETAS.get(idioma)).child(group().children(
                CardWidth::ALL.map(|width| {
                    let store = store.clone();
                    let id = format!("card-width-{}", width.id());
                    segment(id.into(), width.label(idioma).into(), theme.card_width == width)
                        .on_click(move |_, _, cx| {
                            store.update(cx, |t, cx| {
                                t.card_width = width;
                                cx.notify();
                            })
                        })
                }),
            )))
            .child(
                section(idioma::ajustes::ESTILO_VISTA.get(idioma)).child(
                    group()
                        .child(option(
                            "view-decks",
                            idioma::ajustes::MAZOS.get(idioma),
                            theme.deck_view,
                            |t| t.deck_view = true,
                        ))
                        .child(option(
                            "view-classic",
                            idioma::ajustes::CLASICA.get(idioma),
                            !theme.deck_view,
                            |t| t.deck_view = false,
                        )),
                ),
            )
            .child(
                section(idioma::ajustes::ESTILO_COLECCION.get(idioma)).child(
                    group()
                        .child(option(
                            "collection-style-original",
                            idioma::ajustes::ORIGINAL.get(idioma),
                            theme.collection_style == CollectionStyle::Original,
                            |t| t.collection_style = CollectionStyle::Original,
                        ))
                        .child(option(
                            "collection-style-tarjeta",
                            idioma::ajustes::TARJETA.get(idioma),
                            theme.collection_style == CollectionStyle::Tarjeta,
                            |t| t.collection_style = CollectionStyle::Tarjeta,
                        )),
                ),
            )
            .child(section(idioma::ajustes::ESTILO_TABLERO.get(idioma)).child(group().children(
                DockStyle::ALL.map(|style| {
                    let store = store.clone();
                    let id = format!("dock-style-{}", style.id());
                    segment(id.into(), style.label(idioma).into(), theme.dock_style == style)
                        .on_click(move |_, _, cx| {
                            store.update(cx, |t, cx| {
                                t.dock_style = style;
                                cx.notify();
                            })
                        })
                }),
            )))
            // Los nombres son largos: uno por renglón.
            .child(section(idioma::ajustes::AL_ABRIR_JUEGO.get(idioma)).child(group().flex_col().children(
                OnLaunch::ALL.map(|choice| {
                    let store = store.clone();
                    let id = format!("on-launch-{}", choice.id());
                    segment(id.into(), choice.label(idioma).into(), theme.on_launch == choice)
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
                idioma::ajustes::MODO_SOFA.get(idioma),
                idioma::ajustes::MODO_SOFA_NOTA.get(idioma),
                switch_pill("couch-mode", theme.couch_mode).on_click(move |_, _, cx| {
                    sofa.update(cx, |t, cx| {
                        t.couch_mode = !t.couch_mode;
                        cx.notify();
                    })
                }),
            ))
            .child(switch_row(
                idioma::ajustes::PORTADAS_TIENDA.get(idioma),
                idioma::ajustes::PORTADAS_TIENDA_NOTA.get(idioma),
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
            .child(section(idioma::ajustes::JUEGOS_LOCALES.get(idioma)).child(
                self.aviso_local.seccion(p, stores, command_tx, cx),
            ))
            .child(
                section(idioma::ajustes::ACERCA_DE.get(idioma))
                    .child(locales::version(p, idioma))
                    .child(locales::acerca_de(p, idioma)),
            )
            // LAN, audio y privacidad aún no actúan: solo en la demostración.
            .when(demo, |el| el.child(
                div()
                    .id("settings-advanced")
                    .sofa()
                    .border_t_1()
                    .border_color(rgb(p.border))
                    .pt(px(10.0))
                    .pb(px(6.0))
                    .cursor_pointer()
                    .child(field(idioma::ajustes::AJUSTES_AVANZADOS.get(idioma)))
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
                    .child(field(idioma::ajustes::LAN_AUTOMATICO.get(idioma)))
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
                    idioma::ajustes::SOLO_AUDIO_JUEGO.get(idioma),
                    privacy.game_only_no_discord_echo,
                    true,
                ),
                (
                    "adv-privacy-curtain",
                    idioma::ajustes::PRIVACIDAD_ALT_TAB.get(idioma),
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
        let local_notice = self.aviso_local.dibujar(p, stores, command_tx, window, cx);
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
            .children(local_notice)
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
        let idioma = theme.idioma;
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
                let name = info.nombre(idioma).to_owned();
                let low_contrast = !info.avisos.is_empty();
                let (author, author_color) = (
                    idioma::ajustes::ambiente_autor(idioma, info.autor(), low_contrast),
                    if low_contrast { p.warn } else { p.ink_muted },
                );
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
                        .tab_index(0)
                        .focus_visible(move |s| s.border_color(rgb(p.warn)))
                        .when(!selected, |el| {
                            el.hover(move |s| s.border_color(rgb(p.ink_muted)))
                        })
                        .child(atmosphere_thumb(
                            info.paleta(theme.dark_mode),
                            tile_w - 14.0,
                            62.0,
                            optica::radio_interior(p.radio(shape::CARD), 5.0 + shape::LINE),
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
                                    .child(idioma::ajustes::AMBIENTE_VISUAL.get(idioma)),
                            )
                            .child(
                                div()
                                    .id("close-atmosphere-picker")
                                    .sofa()
                                    .role(Role::Button)
                                    .aria_label(idioma::ajustes::CERRAR_SELECTOR.get(idioma))
                                    .size(px(sofa::zona(36.0)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(p.radio(shape::CONTROL)))
                                    .border_2()
                                    .border_color(rgb(p.border))
                                    .cursor_pointer()
                                    .tab_index(0)
                                    .focus_visible(move |s| s.border_color(rgb(p.warn)))
                                    .hover(move |s| s.border_color(rgb(p.ink_muted)))
                                    .child(artwork::line_icon(
                                        r#"<path d="M5 5l14 14M5 19L19 5"/>"#,
                                        p.ink_muted,
                                        16,
                                    ))
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        open.set(false);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(tiles)
                    .children(atmosphere_problems(&catalog, &theme.atmosphere, p, idioma))
                    .child(atmosphere_actions(stores, p, idioma)),
            )
            .child(sofa::panel_end())
    }

    /// Abre o cierra el selector de ambientes.
    pub fn show_atmospheres(&self, open: bool) {
        self.atmospheres.set(open);
    }

    pub fn picking(&self) -> bool {
        self.atmospheres.get()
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

const NOTICE_WIDTH: f32 = 460.0;
/// Con menos ancho que este, un aviso no se lee bien al lado de los paneles.
const NOTICE_MIN: f32 = 240.0;

/// Dónde se lee un aviso con Ajustes abierto: su izquierda, su ancho máximo y si va arriba. Al lado
/// de los paneles si cabe; si no, encima de su título, para no tapar los botones que se usan.
pub(super) fn notice_place(view_width: f32, picking: bool) -> (f32, f32, bool) {
    let panels = if picking {
        let (left, width) = picker_place(view_width);
        (left + width).max(SETTINGS_LEFT + SETTINGS_WIDTH)
    } else {
        SETTINGS_LEFT + SETTINGS_WIDTH
    };
    let left = panels + 14.0;
    let room = view_width - left - 14.0;
    if room >= NOTICE_MIN {
        (left, room.min(NOTICE_WIDTH), false)
    } else {
        let width = (view_width - SETTINGS_LEFT - 28.0).clamp(1.0, NOTICE_WIDTH);
        (view_width - width - 14.0, width, true)
    }
}

/// Avisos del ambiente elegido y archivos que no se pudieron usar, cada uno con su motivo.
fn atmosphere_problems(
    catalog: &ambientes::Catalogo,
    chosen: &AmbienteId,
    p: ThemePalette,
    idioma: Idioma,
) -> Vec<Div> {
    let chosen = catalog.elegir(chosen);
    let low = (!chosen.avisos.is_empty()).then(|| {
        (
            idioma::ajustes::ambiente_cuesta_leerlo(idioma, chosen.nombre(idioma)),
            chosen.avisos.join("\n"),
            p.warn,
        )
    });
    let broken = catalog.danados.iter().map(|bad| {
        (
            idioma::ajustes::ambiente_no_se_puede_usar(idioma, &bad.archivo),
            bad.error.clone(),
            p.danger,
        )
    });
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
fn atmosphere_actions(stores: &AppStores, p: ThemePalette, idioma: Idioma) -> Div {
    let button = |id: &'static str, label: &'static str| {
        div()
            .id(id)
            .sofa()
            .role(Role::Button)
            .aria_label(label)
            .flex()
            .items_center()
            .justify_center()
            .h(px(sofa::zona(36.0)))
            .px(px(12.0))
            .rounded(px(p.radio(shape::CONTROL)))
            .border_2()
            .border_color(rgb(p.border))
            .bg(rgb(p.surface))
            .cursor_pointer()
            .tab_index(0)
            .focus_visible(move |s| s.border_color(rgb(p.warn)))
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
        .child(
            button("open-atmospheres", idioma::ajustes::ABRIR_CARPETA.get(idioma)).on_click(
                move |_, _, cx| {
                    let idioma = open.idioma(cx);
                    let ready = atmosphere_folder(idioma)
                        .and_then(|dir| carga::preparar(dir, idioma).map(|()| dir));
                    match ready {
                        Ok(dir) => cx.open_with_system(dir),
                        Err(error) => say(&open, error, cx),
                    }
                },
            ),
        )
        .child(
            button("reload-atmospheres", idioma::ajustes::VOLVER_A_CARGAR.get(idioma)).on_click(
                move |_, _, cx| {
                    reload_atmospheres(&reload, cx);
                },
            ),
        )
        .child(
            button("duplicate-atmosphere", idioma::ajustes::DUPLICAR_PARA_EDITAR.get(idioma))
                .on_click(move |_, _, cx| {
                    let idioma = duplicate.idioma(cx);
                    let catalog = ambientes::catalogo();
                    let chosen = &duplicate.theme_atmosphere.read(cx).atmosphere;
                    let source = catalog.elegir(chosen).id().clone();
                    let copied = atmosphere_folder(idioma)
                        .and_then(|dir| carga::duplicar(dir, &catalog, &source, idioma));
                    match copied {
                        Ok(id) => {
                            reload_atmospheres(&duplicate, cx);
                            let usable = carga::copia_lista(&ambientes::catalogo(), &id);
                            let notice =
                                idioma::ajustes::ambiente_copia_creada(idioma, id.as_str(), usable);
                            if usable {
                                duplicate.theme_atmosphere.update(cx, |theme, cx| {
                                    theme.atmosphere = id;
                                    cx.notify();
                                });
                            }
                            say(&duplicate, notice, cx);
                        }
                        Err(error) => say(&duplicate, error, cx),
                    }
                }),
        )
}

fn atmosphere_folder(idioma: Idioma) -> Result<&'static std::path::Path, String> {
    carga::mi_carpeta()
        .ok_or_else(|| idioma::ajustes::SESION_SIN_CARPETA_DATOS.get(idioma).to_owned())
}

pub(super) fn say(stores: &AppStores, notice: String, cx: &mut App) {
    stores.session.update(cx, |session, cx| {
        session.notice = Some(notice);
        cx.notify();
    });
}

fn reload_atmospheres(stores: &AppStores, cx: &mut App) {
    let idioma = stores.idioma(cx);
    let catalog = carga::recargar(idioma);
    let missing = catalog.aviso_si_falta(&stores.theme_atmosphere.read(cx).atmosphere, idioma);
    // Aunque el ajuste sea el mismo, sus colores pueden haber cambiado.
    stores.theme_atmosphere.update(cx, |_, cx| cx.notify());
    if let Some(missing) = missing {
        say(stores, missing, cx);
    }
}

/// Miniatura de un ambiente: una ventana de juguete con sus colores sobre su escena.
/// `radius` es el de su sitio, no el del ambiente que enseña.
fn atmosphere_thumb(p: ThemePalette, w: f32, h: f32, radius: f32) -> Div {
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
        .rounded(px(radius))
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
                .rounded_l(px(optica::radio_interior(radius, shape::LINE)))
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
        // El aviso cabe entero a cualquier ancho, y al lado de los paneles si hay sitio.
        for width in (640..=2560).step_by(20).map(|width| width as f32) {
            for picking in [false, true] {
                let (left, w, on_top) = notice_place(width, picking);
                assert!(left >= SETTINGS_LEFT && left + w <= width, "{width} {picking}: {left} {w}");
                assert!(w >= NOTICE_MIN, "{width} {picking}: {w}");
                let settings_end = SETTINGS_LEFT + SETTINGS_WIDTH;
                assert!(on_top || left > settings_end, "{width} {picking}");
                if picking && !on_top {
                    let (picker, picker_w) = picker_place(width);
                    assert!(left > picker + picker_w, "{width}");
                }
            }
        }
        assert!(notice_place(640., true).2 && !notice_place(1280., true).2);
        // Con sitio no tapa Ajustes.
        assert!(picker_place(1280.).0 > SETTINGS_LEFT + SETTINGS_WIDTH);
        let layer = SettingsPopoverLayer::default();
        assert!(!layer.close_atmospheres());
        layer.show_atmospheres(true);
        assert!(layer.close_atmospheres() && !layer.close_atmospheres());
    }
}
