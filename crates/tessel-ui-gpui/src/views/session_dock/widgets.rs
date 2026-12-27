//! Piezas pequeñas que comparten todos los estilos del tablero.

use std::{cell::Cell, rc::Rc};

use gpui_kit::{prelude::FluentBuilder, *};

use super::super::{
    ambiente::pintar_textura, color_alpha, optica::radio_interior, sofa::{self, SofaTarget}, theme::{ThemePalette, shape},
};

struct DockTooltip {
    text: SharedString,
    palette: ThemePalette,
}

impl Render for DockTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(self.palette.radio(6.0)))
            .bg(rgb(self.palette.surface_2))
            .border_1()
            .border_color(rgb(self.palette.border))
            .text_size(px(11.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(self.palette.ink))
            .max_w(px(320.))
            .shadow(vec![
                BoxShadow::new(px(0.), px(4.), rgba(0x00000055).into()).blur_radius(px(12.)),
            ])
            .child(self.text.clone())
    }
}

pub(super) fn dock_tooltip(
    label: impl Into<SharedString>,
    palette: ThemePalette,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = label.into();
    move |_window, cx| {
        let text = text.clone();
        cx.new(|_| DockTooltip { text, palette })
        .into()
    }
}

pub(super) const PEOPLE: &str = r#"<circle cx="9" cy="8" r="3.3"/><path d="M2 20v-1a7 6 0 0 1 14 0v1M16 5a3.2 3.2 0 0 1 0 6m2 3q4 1 4 6"/>"#;
pub(super) const UP: &str = r#"<path d="M5 15l7-7 7 7"/>"#;
pub(super) const DOWN: &str = r#"<path d="M5 9l7 7 7-7"/>"#;
pub(super) const LEFT: &str = r#"<path d="M15 5l-7 7 7 7"/>"#;
pub(super) const RIGHT: &str = r#"<path d="M9 5l7 7-7 7"/>"#;
pub(in crate::views) const PLAY: &str = r#"<path d="M7 5l12 7-12 7Z"/>"#;
pub(super) const INSTALL: &str = r#"<path d="M12 3v12M6 10l6 6 6-6M4 21h16"/>"#;
pub(super) const CLOSE: &str = r#"<path d="M5 5l14 14M5 19L19 5"/>"#;
pub(in crate::views) const KB: &str = r#"<rect x="1" y="7" width="14" height="10" rx="1"/><path d="M4 10h.1M7 10h.1M10 10h.1M13 10h.1M5 14h6M18 10a2.5 2.5 0 1 1 5 0v5a2.5 2.5 0 0 1-5 0z"/>"#;
pub(in crate::views) const PAD: &str = r#"<rect x="3" y="8" width="18" height="9" rx="4.5"/><path d="M7 12.5h3M8.5 11v3M15 12h.1M17 14h.1"/>"#;

pub(in crate::views) fn row() -> Div {
    div().flex().items_center()
}
pub(in crate::views) fn column() -> Div {
    div().flex().flex_col().min_w(px(0.))
}
pub(super) fn field(p: ThemePalette, label: &'static str) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(17.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(p.ink_muted))
        .child(label)
}
/// Un botón. `label` es lo que lee un lector de pantalla: el texto que se dibuja dentro no le llega.
pub(in crate::views) fn control(
    p: ThemePalette,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    base_control(p, id, label).hover(move |s| s.border_color(rgb(p.ink_muted)))
}
pub(super) fn base_control(
    p: ThemePalette,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    row()
        .id(id)
        .role(accesskit::Role::Button)
        .aria_label(label)
        .sofa()
        .justify_center()
        .h(px(sofa::zona(34.)))
        .gap(px(6.))
        .rounded(px(p.radio(shape::CHIP)))
        .border_1()
        .border_color(rgb(p.border))
        .overflow_hidden()
        .cursor_pointer()
        .text_size(px(12.))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(p.ink))
        .tab_index(0)
        .focus_visible(move |s| s.border_color(rgb(p.accent)))
}
pub(super) fn segment(
    p: ThemePalette,
    id: &'static str,
    label: &'static str,
    selected: bool,
) -> Stateful<Div> {
    control(p, id, label)
        .aria_toggled(selected.into())
        .flex_1()
        .h(px(sofa::zona(30.)))
        // Dentro de un grupo con 3 de relleno y 1 de borde.
        .rounded(px(radio_interior(p.radio(shape::CHIP), 4.)))
        .border_color(rgba(0))
        .text_color(rgb(if selected { p.on_accent() } else { p.ink_muted }))
        .when(selected, |e| e.bg(rgb(p.accent)))
        .child(label)
}
pub(super) fn track(
    p: ThemePalette,
    id: &'static str,
    label: &'static str,
    value: u8,
    min: u8,
    max: u8,
    step: u8,
    update: impl Fn(u8, &mut App) + 'static,
) -> Stateful<Div> {
    let value = value.clamp(min, max);
    let ratio = (value - min) as f32 / (max - min) as f32;
    let bounds = Rc::new(Cell::new(None::<Bounds<Pixels>>));
    let position = bounds.clone();
    let update = Rc::new(update);
    let (nudge, more, less) = (update.clone(), update.clone(), update.clone());
    let apply = Rc::new(move |x: Pixels, cx: &mut App| {
        if let Some(b) = position.get() {
            let fraction =
                (f32::from(x - b.origin.x) / f32::from(b.size.width).max(1.)).clamp(0., 1.);
            let v = min + step * (fraction * ((max - min) / step) as f32).round() as u8;
            if v != value {
                update(v, cx);
            }
        }
    });
    let press = apply.clone();
    div()
        .on_children_prepainted(move |children, _, _| bounds.set(children.first().copied()))
        .id(id)
        .role(accesskit::Role::Slider)
        .aria_label(label)
        .aria_numeric_value(value.into())
        .aria_min_numeric_value(min.into())
        .aria_max_numeric_value(max.into())
        .on_a11y_action(accesskit::Action::Increment, move |_, _, cx| more(value.saturating_add(step).min(max), cx))
        .on_a11y_action(accesskit::Action::Decrement, move |_, _, cx| less(value.saturating_sub(step).max(min), cx))
        // La barra mide 18; lo demás es sitio para atinarle, sin mover lo que tiene al lado.
        .h(px(sofa::zona(18.)))
        .my(px(-sofa::margen(18.)))
        .w_full()
        .px(px(7.5))
        .flex()
        .items_center()
        .cursor_pointer()
        .rounded_full()
        .tab_index(0)
        .focus_visible(move |s| s.bg(color_alpha(p.accent, 90)))
        .on_key_down(move |ev, _, cx| {
            let next = match ev.keystroke.key.as_str() {
                "left" | "down" => value.saturating_sub(step).max(min),
                "right" | "up" => value.saturating_add(step).min(max),
                _ => return,
            };
            nudge(next, cx);
            cx.stop_propagation();
        })
        .child(
            div()
                .relative()
                .w_full()
                .h(px(8.))
                .rounded_full()
                .bg(rgb(p.border))
                .child(
                    div()
                        .absolute()
                        .left(px(-7.))
                        .w(px(15.))
                        .h_full()
                        .rounded_full()
                        .bg(rgb(p.accent)),
                )
                .child(
                    div()
                        .absolute()
                        .right(px(-7.))
                        .w(px(15.))
                        .h_full()
                        .rounded_full()
                        .bg(rgb(p.border)),
                )
                .child(div().h_full().w(relative(ratio)).bg(rgb(p.accent)))
                .child(
                    div()
                        .absolute()
                        .left(relative(ratio))
                        .ml(px(-7.5))
                        .top(px(-3.5))
                        .size(px(15.))
                        .rounded_full()
                        .bg(rgb(p.accent)),
                ),
        )
        .on_mouse_down(MouseButton::Left, move |ev, _, cx| press(ev.position.x, cx))
        .on_mouse_move(move |ev, _, cx| {
            if ev.dragging() {
                apply(ev.position.x, cx)
            }
        })
}

/// Fondo de la mesa: recta abajo y con el borde superior curvo.
pub(super) fn table_shape(rx: f32, ry: f32, p: ThemePalette) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let rx = px(rx).min(bounds.size.width / 2.);
            let ry = px(ry).min(bounds.size.height);
            // Aproximación de un cuarto de elipse con una curva cúbica.
            let k = 0.448;
            let (left, right) = (bounds.left() + px(1.), bounds.right() - px(1.));
            let (top, bottom) = (bounds.top() + px(1.), bounds.bottom());
            let outline = |mut path: PathBuilder| {
                path.move_to(point(left, bottom));
                path.line_to(point(left, top + ry));
                path.cubic_bezier_to(
                    point(left + rx, top),
                    point(left, top + ry * k),
                    point(left + rx * k, top),
                );
                path.line_to(point(right - rx, top));
                path.cubic_bezier_to(
                    point(right, top + ry),
                    point(right - rx * k, top),
                    point(right, top + ry * k),
                );
                path.line_to(point(right, bottom));
                path
            };
            let mut body = outline(PathBuilder::fill());
            body.close();
            if let Ok(path) = body.build() {
                window.paint_path(path, rgb(p.surface));
            }
            // Por debajo de la curva la mesa ya es recta.
            let recta = Bounds::from_corners(point(left, top + ry), point(right, bottom));
            pintar_textura(p, p.surface, recta, window);
            if let Ok(path) = outline(PathBuilder::stroke(px(2.))).build() {
                window.paint_path(path, rgb(p.border));
            }
        },
    )
    .absolute()
    .inset_0()
}
