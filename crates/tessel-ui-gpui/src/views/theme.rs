use gpui_kit::{rgb, Rgba};

use crate::ambientes::{self, AmbienteId, Esquinas, Estilo, Sombra, contraste::{TEXTO, contraste}};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    /// Trazo, esquinas, sombra, textura y remates del ambiente.
    pub estilo: Estilo,
}

impl ThemePalette {
    /// La del ambiente pedido o, si ya no está, la de Estándar.
    pub fn for_preset(id: &AmbienteId, dark_mode: bool) -> Self {
        ambientes::catalogo().elegir(id).paleta(dark_mode)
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

/// Formas comunes. Las esquinas pasan por `ThemePalette::radio`.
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
    /// Redondeo de una esquina según el estilo; `base` es el del ambiente Estándar.
    pub(super) fn radio(&self, base: f32) -> f32 {
        match self.estilo.esquinas {
            Esquinas::Redondas => base,
            Esquinas::Suaves => (base * 0.5).round(),
            Esquinas::Cortadas => base.min(2.),
            Esquinas::Rectas => 0.,
        }
    }

    /// Color y opacidad (0–255) de las sombras.
    pub(super) fn drop_shade(&self) -> (u32, u8) {
        let plena = if self.is_dark() { 92 } else { 44 };
        let alpha = match self.estilo.sombra {
            Sombra::Ninguna => 0,
            Sombra::Dura => plena,
            Sombra::Suave => plena + 20,
        };
        (0x0A0716, alpha)
    }

    pub(super) fn drop_shadow(&self, (x, y): (f32, f32)) -> Vec<gpui_kit::BoxShadow> {
        use gpui_kit::px;
        let (color, alpha) = self.drop_shade();
        let sombra = |x: f32, y: f32| {
            gpui_kit::BoxShadow::new(px(x), px(y), super::color_alpha(color, alpha).into())
        };
        match self.estilo.sombra {
            Sombra::Ninguna => Vec::new(),
            Sombra::Dura => vec![sombra(x, y)],
            Sombra::Suave => vec![sombra(x * 1.2, y * 1.8).blur_radius(px(y * 2.6))],
        }
    }

    /// El acento bajo el puntero, para los botones llenos. Se aleja de su texto, que se lee igual.
    pub(super) fn accent_hover(&self) -> u32 {
        let lejos = if self.on_accent() == 0xFFFFFF { 0x000000 } else { 0xFFFFFF };
        mix(self.accent, lejos, 0.16)
    }

    /// `color` acercado a la tinta lo justo para que se lea sobre `fondo`.
    pub(super) fn legible(&self, color: u32, fondo: u32) -> u32 {
        (0..=10)
            .map(|paso| mix(color, self.ink, paso as f32 / 10.))
            .find(|tinta| contraste(*tinta, fondo) >= TEXTO)
            .unwrap_or(self.ink)
    }

    /// La tinta que mejor se lee sobre un botón lleno del acento.
    pub(crate) fn on_accent(&self) -> u32 {
        [0x17132A, 0xFFFFFF]
            .into_iter()
            .max_by(|a, b| contraste(*a, self.accent).total_cmp(&contraste(*b, self.accent)))
            .unwrap_or(0xFFFFFF)
    }
}

pub(super) fn ease_out(t: f32) -> f32 {
    super::sections::bezier(t.clamp(0., 1.), 0.23, 1., 0.32, 1.)
}

pub(super) fn ease(t: f32) -> f32 {
    super::sections::bezier(t.clamp(0., 1.), 0.25, 0.1, 0.25, 1.)
}

pub(crate) fn mix(a: u32, b: u32, t: f32) -> u32 {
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
                // En reposo no lleva fondo: se ve la textura de la barra.
                self.element.bg(Rgba { a: hover.max(selection), ..color })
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
            let height = crate::views::sofa::zona(self.height);
            let inset = height * 0.015 * press;
            button
                .h(px(height - 2. * inset))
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
