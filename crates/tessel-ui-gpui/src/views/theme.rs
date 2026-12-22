use gpui_kit::{rgb, Rgba};

use crate::state::AtmospherePreset;

#[derive(Clone, Copy, Debug)]
pub struct ThemePalette {
    pub bg: u32,
    pub surface: u32,
    pub surface_2: u32,
    pub mat_bg: u32,
    pub border: u32,
    pub ink: u32,
    pub ink_muted: u32,
    pub accent: u32,
    pub accent_text: u32,
    pub ok: u32,
    pub warn: u32,
    pub danger: u32,
}

impl ThemePalette {
    // Marca TesselGG (Retro): rojo D92C54, azul 3E78C9, verde 3AA88A, amarillo F2B632, tinta 211C38.
    pub fn for_preset(preset: AtmospherePreset, dark_mode: bool) -> Self {
        let base_dark = Self {
            bg: 0x120F1E,
            surface: 0x1B172D,
            surface_2: 0x282241,
            mat_bg: 0x17132A,
            border: 0x3A3358,
            ink: 0xF5F3FB,
            ink_muted: 0xA9A2C4,
            accent: 0xD92C54,
            accent_text: 0xFF8FA6,
            ok: 0x3AA88A,
            warn: 0xF2B632,
            danger: 0xE04F5F,
        };
        let base_light = Self {
            bg: 0xF5F3FA,
            surface: 0xFFFFFF,
            surface_2: 0xEAE6F3,
            mat_bg: 0xEFECF6,
            border: 0xD6D0E4,
            ink: 0x211C38,
            ink_muted: 0x5A5374,
            accent: 0xD92C54,
            accent_text: 0xB01E42,
            ok: 0x1F7A62,
            warn: 0x8F6400,
            danger: 0xB82E3E,
        };

        match (preset, dark_mode) {
            (AtmospherePreset::Estandar, true) => base_dark,
            (AtmospherePreset::Estandar, false) => base_light,
            (AtmospherePreset::RetroTv, true) => Self {
                bg: 0x17132A,
                surface: 0x211C38,
                surface_2: 0x2D2650,
                mat_bg: 0x1B172D,
                border: 0x483D78,
                ..base_dark
            },
            (AtmospherePreset::RetroTv, false) => base_light,
            (AtmospherePreset::Solarpunk, _) => Self {
                bg: 0xEEECDD,
                surface: 0xFBF9EF,
                surface_2: 0xE4E9D5,
                mat_bg: 0xDEE6D0,
                border: 0xBAC7A8,
                ink: 0x1A2A1E,
                ink_muted: 0x4A5D4C,
                accent: 0xB4551B,
                accent_text: 0x8E3F10,
                ok: 0x1E7E4A,
                warn: 0x8A6200,
                danger: 0xA83232,
            },
            (AtmospherePreset::Cyberpunk, _) => Self {
                bg: 0x06060E,
                surface: 0x0D0D1A,
                surface_2: 0x15152A,
                mat_bg: 0x0A0A16,
                border: 0x2B2B4D,
                ink: 0xF4F2FF,
                ink_muted: 0xA6A3CC,
                accent: 0xFF2E88,
                accent_text: 0xFF7AB4,
                ok: 0x2CE8A6,
                ..base_dark
            },
            (AtmospherePreset::Anime, _) => Self {
                bg: 0xFFF6F1,
                surface: 0xFFFFFF,
                surface_2: 0xFFE9F1,
                mat_bg: 0xFFF1F6,
                border: 0x14151C,
                ink: 0x14151C,
                ink_muted: 0x5A5C6E,
                accent: 0xFF4F87,
                accent_text: 0xC31F55,
                ok: 0x14804A,
                warn: 0xA86200,
                danger: 0xC02335,
            },
            (AtmospherePreset::Vaporwave, _) => Self {
                bg: 0x150726,
                surface: 0x21103A,
                surface_2: 0x2E1750,
                mat_bg: 0x1A0C30,
                border: 0x4A2A72,
                ink: 0xFFF0FF,
                ink_muted: 0xC6A9E0,
                accent: 0xFF71CE,
                accent_text: 0xFF9EDD,
                ok: 0x6FF7C8,
                ..base_dark
            },
            (AtmospherePreset::FosforoVerde, _) => Self {
                bg: 0x04100A,
                surface: 0x081A10,
                surface_2: 0x0D2718,
                mat_bg: 0x071710,
                border: 0x1E5232,
                ink: 0xC8FFD8,
                ink_muted: 0x7FBF95,
                accent: 0x46F08A,
                accent_text: 0x7CFFAB,
                ok: 0x46F08A,
                ..base_dark
            },
            (AtmospherePreset::HoraDorada, _) => Self {
                bg: 0x17120E,
                surface: 0x211A13,
                surface_2: 0x30261A,
                mat_bg: 0x1C1711,
                border: 0x4A3B29,
                ink: 0xFFF7E8,
                ink_muted: 0xC6B79E,
                accent: 0xD6A84B,
                accent_text: 0xF1C76F,
                ok: 0x77C98B,
                ..base_dark
            },
            (AtmospherePreset::PlanoTecnico, _) => Self {
                bg: 0x092247,
                surface: 0x102E58,
                surface_2: 0x183D68,
                mat_bg: 0x0C2547,
                border: 0x517DA1,
                ink: 0xF4FCFF,
                ink_muted: 0xB0D3EE,
                accent: 0x15618D,
                accent_text: 0x83EBFF,
                ..base_dark
            },
            (AtmospherePreset::Serigrafia, _) => Self {
                bg: 0xEFE5D2,
                surface: 0xFFF9EA,
                surface_2: 0xE9DBC2,
                mat_bg: 0xF6ECD6,
                border: 0xA5927C,
                ink: 0x27201F,
                ink_muted: 0x655343,
                accent: 0xA33020,
                accent_text: 0x942816,
                ..base_light
            },
            (AtmospherePreset::AuroraBoreal, true) => Self {
                bg: 0x071018,
                surface: 0x0E1A24,
                surface_2: 0x162735,
                mat_bg: 0x0B1620,
                border: 0x223C4D,
                ink: 0xEEF6F8,
                ink_muted: 0x96B4C2,
                accent: 0x127860,
                accent_text: 0x5CE0BA,
                ..base_dark
            },
            (AtmospherePreset::AuroraBoreal, false) => Self {
                bg: 0xEAF3F5,
                surface: 0xFAFDFE,
                surface_2: 0xDCEBF0,
                mat_bg: 0xE3EFF3,
                border: 0xB5CED8,
                ink: 0x102029,
                ink_muted: 0x445F6C,
                accent: 0x106E58,
                accent_text: 0x0C5746,
                ..base_light
            },
            (AtmospherePreset::Celuloide, true) => Self {
                bg: 0x110F0E,
                surface: 0x1A1715,
                surface_2: 0x25201D,
                mat_bg: 0x161311,
                border: 0x3B342E,
                ink: 0xF5F0E8,
                ink_muted: 0xB2A79B,
                accent: 0xB54322,
                accent_text: 0xF2A06B,
                ..base_dark
            },
            (AtmospherePreset::Celuloide, false) => Self {
                bg: 0xF2EDE3,
                surface: 0xFCF9F2,
                surface_2: 0xE5DDD0,
                mat_bg: 0xEBE4D7,
                border: 0xC7BCAE,
                ink: 0x1C1815,
                ink_muted: 0x5B5248,
                accent: 0xA1381A,
                accent_text: 0x8C2D12,
                ..base_light
            },
            (AtmospherePreset::ConsolaPortatil, true) => Self {
                bg: 0x12141B,
                surface: 0x1B1E28,
                surface_2: 0x262A38,
                mat_bg: 0x161922,
                border: 0x383E52,
                ink: 0xF2F4F8,
                ink_muted: 0x9FA8BC,
                accent: 0x544CC4,
                accent_text: 0xA5A1FF,
                ..base_dark
            },
            (AtmospherePreset::ConsolaPortatil, false) => Self {
                bg: 0xE8E5DC,
                surface: 0xF7F5EF,
                surface_2: 0xDAD6CB,
                mat_bg: 0xE1DDD2,
                border: 0xB3AEA1,
                ink: 0x181A22,
                ink_muted: 0x515562,
                accent: 0x4840B0,
                accent_text: 0x3B3499,
                ..base_light
            },
            (AtmospherePreset::TintaJaponesa, true) => Self {
                bg: 0x0F0F10,
                surface: 0x181716,
                surface_2: 0x232120,
                mat_bg: 0x141312,
                border: 0x363330,
                ink: 0xF2EDE4,
                ink_muted: 0xA8A095,
                accent: 0xB83528,
                accent_text: 0xF08E80,
                ..base_dark
            },
            (AtmospherePreset::TintaJaponesa, false) => Self {
                bg: 0xF4EFE6,
                surface: 0xFAF7F0,
                surface_2: 0xEAE3D5,
                mat_bg: 0xEFE8DA,
                border: 0xC9C0B0,
                ink: 0x1A1816,
                ink_muted: 0x5C554C,
                accent: 0xAF2E22,
                accent_text: 0x98251A,
                ..base_light
            },
        }
    }

    pub fn is_dark(self) -> bool {
        let r = (self.bg >> 16) & 0xFF;
        let g = (self.bg >> 8) & 0xFF;
        let b = self.bg & 0xFF;
        (r * 3 + g * 6 + b) <= 1280
    }

    pub fn bg_color(self) -> Rgba {
        rgb(self.bg)
    }

    pub fn surface_color(self) -> Rgba {
        rgb(self.surface)
    }

    pub fn surface_2_color(self) -> Rgba {
        rgb(self.surface_2)
    }

    pub fn mat_bg_color(self) -> Rgba {
        rgb(self.mat_bg)
    }

    pub fn border_color(self) -> Rgba {
        rgb(self.border)
    }

    pub fn ink_color(self) -> Rgba {
        rgb(self.ink)
    }

    pub fn muted_color(self) -> Rgba {
        rgb(self.ink_muted)
    }

    pub fn accent_color(self) -> Rgba {
        rgb(self.accent)
    }

    pub fn accent_text_color(self) -> Rgba {
        rgb(self.accent_text)
    }

    pub fn ok_color(self) -> Rgba {
        rgb(self.ok)
    }

    pub fn warn_color(self) -> Rgba {
        rgb(self.warn)
    }

    pub fn danger_color(self) -> Rgba {
        rgb(self.danger)
    }
}

/// Formas comunes: bordes marcados, esquinas amplias y colores planos.
pub(super) mod shape {
    pub(crate) const LINE: f32 = 2.;
    pub(crate) const CHIP: f32 = 9.;
    pub(crate) const CONTROL: f32 = 11.;
    pub(crate) const CARD: f32 = 16.;
    pub(crate) const PANEL: f32 = 18.;
    /// Desplazamiento de la sombra plana de un panel flotante.
    pub(crate) const DROP: (f32, f32) = (8., 10.);
}

impl ThemePalette {
    /// Color y opacidad (0–255) de las sombras planas, sin difuminar.
    pub(super) fn drop_shade(&self) -> (u32, u8) {
        (0x0A0716, if self.is_dark() { 92 } else { 44 })
    }

    pub(super) fn drop_shadow(&self, (x, y): (f32, f32)) -> Vec<gpui_kit::BoxShadow> {
        let (color, alpha) = self.drop_shade();
        vec![gpui_kit::BoxShadow::new(
            gpui_kit::px(x),
            gpui_kit::px(y),
            super::color_alpha(color, alpha).into(),
        )]
    }

    /// El acento un poco más oscuro, para los botones llenos bajo el puntero.
    pub(super) fn accent_hover(&self) -> u32 {
        mix(self.accent, 0x000000, 0.16)
    }

    /// Tinta legible sobre un botón lleno del acento.
    pub(super) fn on_accent(&self) -> u32 {
        let channel = |shift: u32| ((self.accent >> shift) & 255) as f32;
        let light = channel(16) * 0.299 + channel(8) * 0.587 + channel(0) * 0.114;
        if light > 150. { 0x17132A } else { 0xFFFFFF }
    }
}

pub(super) fn ease_out(t: f32) -> f32 {
    super::sections::bezier(t.clamp(0., 1.), 0.23, 1., 0.32, 1.)
}

pub(super) fn ease(t: f32) -> f32 {
    super::sections::bezier(t.clamp(0., 1.), 0.25, 0.1, 0.25, 1.)
}

pub(super) fn mix(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let x = ((a >> shift) & 255) as f32;
        let y = ((b >> shift) & 255) as f32;
        ((x + (y - x) * t).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

/// A reversible CSS transition. Initial mount and reduced motion snap to the target.
#[derive(Default, Clone, Copy)]
pub(super) struct Transition {
    start: Option<std::time::Instant>,
    from: f32,
    target: f32,
    current: f32,
}
impl Transition {
    pub(super) fn sample(
        &mut self,
        target: f32,
        ms: f32,
        curve: fn(f32) -> f32,
        instant: bool,
        window: &gpui_kit::Window,
    ) -> f32 {
        let now = std::time::Instant::now();
        if self.start.is_none() || instant {
            self.from = target;
            self.target = target;
            self.current = target;
            self.start = Some(now);
        } else if self.target != target {
            self.from = self.current;
            self.target = target;
            self.start = Some(now);
        }
        if self.current != target {
            let t = now.duration_since(self.start.unwrap()).as_secs_f32() * 1000. / ms;
            if t >= 1. {
                self.current = target;
            } else {
                self.current = self.from + (target - self.from) * curve(t);
                window.request_animation_frame();
            }
        }
        self.current
    }
}

struct Hint(&'static str);
impl gpui_kit::Render for Hint {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        use gpui_kit::*;
        div()
            .font_family(crate::fonts::family())
            .rounded(px(shape::CHIP))
            .px(px(10.))
            .py(px(5.))
            .border_2()
            .border_color(rgb(0x483d78))
            .bg(rgb(0x211c38))
            .text_color(rgb(0xf5f3fb))
            .text_size(px(12.5))
            .child(self.0)
    }
}
pub(super) fn hint(label: &'static str, cx: &mut gpui_kit::App) -> gpui_kit::AnyView {
    use gpui_kit::AppContext;
    cx.new(|_| Hint(label)).into()
}

/// Local GPUI state for button feedback, independent of the selected page.
pub(super) mod buttons {
    use super::{ease, ease_out, Transition};
    use gpui_kit::*;

    #[derive(Default)]
    struct State {
        over: bool,
        down: bool,
        hover: Transition,
        press: Transition,
        selection: Transition,
    }

    pub(crate) struct Button {
        pub id: &'static str,
        pub element: Stateful<Div>,
        pub selected: bool,
        pub instant: bool,
        pub height: f32,
        pub colors: (u32, u32, u32),
        pub border: bool,
    }
    impl IntoElement for Button {
        type Element = ViewElement<Self>;
        fn into_element(self) -> Self::Element {
            ViewElement::new(self)
        }
    }
    impl RenderOnce for Button {
        fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
            let state = window.use_keyed_state(
                SharedString::from(format!("feedback-{}", self.id)),
                cx,
                |_, _| State::default(),
            );
            let (hover, press, selection) = state.update(cx, |s, _| {
                (
                    s.hover
                        .sample(s.over as u8 as f32, 140., ease, self.instant, window),
                    s.press
                        .sample(s.down as u8 as f32, 120., ease_out, self.instant, window),
                    s.selection.sample(
                        self.selected as u8 as f32,
                        140.,
                        ease,
                        self.instant,
                        window,
                    ),
                )
            });
            let (idle, over, on) = self.colors;
            let color = rgb(super::mix(super::mix(idle, over, hover), on, selection));
            let button = if self.border {
                self.element.border_color(color)
            } else {
                self.element.bg(color)
            };
            let set_pressed = |value: bool| {
                let state = state.clone();
                move |cx: &mut App| {
                    state.update(cx, |s, cx| {
                        if s.down != value {
                            s.down = value;
                            cx.notify();
                        }
                    })
                }
            };
            let down = set_pressed(true);
            let up = set_pressed(false);
            let cancel = set_pressed(false);
            let inset = self.height * 0.015 * press;
            button
                .h(px(self.height - 2. * inset))
                .my(px(inset))
                .on_mouse_down(MouseButton::Left, move |_, _, cx| down(cx))
                .on_mouse_up(MouseButton::Left, move |_, _, cx| up(cx))
                .on_mouse_up_out(MouseButton::Left, move |_, _, cx| cancel(cx))
                .on_hover(move |value, _, cx| {
                    state.update(cx, |s, cx| {
                        s.over = *value;
                        cx.notify();
                    })
                })
        }
    }
}
