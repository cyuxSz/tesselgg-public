use std::{cell::Cell, ops::Range, rc::Rc};

use super::*;
use crate::views::{
    artwork, store_logo,
    theme::{ease, ease_out, mix, Transition},
};

#[derive(Default)]
pub(super) struct Motion {
    lift: Transition,
    edge: Transition,
    shadow: Transition,
    color: Transition,
    press: Transition,
    pub(super) values: [f32; 5],
}
impl Motion {
    pub(super) fn tick(
        &mut self,
        hover: bool,
        press: bool,
        recent: bool,
        instant: bool,
        window: &mut Window,
    ) {
        let h = hover as u8 as f32;
        self.values = [
            self.lift.sample(h, 200., ease_out, instant, window),
            self.edge.sample(h, 140., ease, instant, window),
            self.shadow.sample(
                h,
                if recent { 180. } else { 160. },
                ease_out,
                instant,
                window,
            ),
            self.color.sample(h, 160., ease, instant, window),
            self.press
                .sample(press as u8 as f32, 120., ease_out, instant, window),
        ];
    }
}

/// Desplazamiento de la sombra plana; crece al levantar la carta.
fn drop_offset(active: f32) -> (f32, f32) {
    (4. + 2. * active, 5. + 4. * active)
}

pub(super) fn shadow(active: f32, p: &ThemePalette) -> Vec<BoxShadow> {
    p.drop_shadow(drop_offset(active))
}

pub(super) fn pose(i: usize, n: usize, focus: Option<usize>) -> (f32, f32, i32) {
    if let Some(focus) = focus {
        let c = (i as i32 - focus as i32).clamp(-3, 3);
        (
            c as f32 * 1.4,
            if c == 0 { -12. } else { c.abs() as f32 * 6. },
            10 - c.abs(),
        )
    } else {
        // Los recientes: el del centro va más alto y los demás se abren hacia los lados.
        let c = i as f32 - (n - 1) as f32 / 2.;
        (c * 2., c * c * 2., 0)
    }
}

/// Ancho útil del contenido; `side` es lo que ocupa el tablero lateral.
pub(super) fn available(vw: f32, side: f32) -> f32 {
    (vw - 64. - 48. - side).max(1.)
}

/// Anchos de las columnas de «Detalles»; el del juego es el mínimo, se queda con lo que sobre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TableColumns {
    pub game: f32,
    pub store: f32,
    pub status: f32,
    pub hours: f32,
    pub players: f32,
    pub action: f32,
    pub gap: f32,
}

impl TableColumns {
    /// Con menos ancho hay que desplazar la tabla de lado. Cuenta el relleno y el borde.
    pub fn least(self) -> f32 {
        self.game + self.store + self.status + self.hours + self.players + self.action + 5. * self.gap + 2. * 16.
    }
}

/// En una ventana chica se juntan, para que «Al tablero» no quede fuera.
pub(super) fn table_columns(room: f32) -> TableColumns {
    let wide = TableColumns { game: 180., store: 110., status: 110., hours: 80., players: 90., action: 106., gap: 10. };
    if room >= wide.least() {
        return wide;
    }
    TableColumns { game: 112., store: 60., status: 70., hours: 68., players: 72., action: 86., gap: 4. }
}

/// Alto de una carta de «Todos».
pub(super) fn grid_card_height(width: f32) -> f32 {
    card_height(width, GRID_PAD)
}

/// Alto de una carta: la carátula, el título y los datos.
fn card_height(width: f32, pad: f32) -> f32 {
    ((width - 2. * pad) * 1.25).round() + pad + 54.
}

/// Espacio entre las tarjetas de «Todos».
pub(super) const GRID_GAP: f32 = 14.;

const RECENT_PAD: f32 = 6.;
const GRID_PAD: f32 = 7.;
/// Cuánto baja, como mucho, la carta de un extremo respecto a la del centro.
pub(super) const RECENT_DIP: f32 = 8.;
/// Desde arriba hasta las cartas recientes, con el encabezado de la página y sin él.
const RECENT_TOP: f32 = 147.;
const RECENT_TOP_BARE: f32 = 50.;

/// Medidas de la fila de recientes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct RecentRow {
    pub(super) width: f32,
    pub(super) step: f32,
    /// Falta alto: se quita el encabezado de la página.
    pub(super) bare: bool,
}

/// Con un tablero ancho abajo, las cartas se achican para verse enteras sobre él.
pub(super) fn recent_row(vw: f32, vh: f32, dock: DockSpace, n: usize) -> RecentRow {
    let gaps = n.saturating_sub(1) as f32;
    let avail = available(vw, dock.side);
    let tight = dock.squeezes();
    let overlap = if tight { avail * 0.02 } else { 24. };
    let width = if tight {
        (avail * 0.21).min(vh * 0.23)
    } else {
        (vw * 0.115).clamp(124., 152.)
    };
    let width = width
        .min((avail - 20. + overlap * gaps) / n as f32)
        .max(92.);
    let (width, bare) = dock.room.map_or((width, false), |room| {
        let fit = |top: f32| (room - top - RECENT_PAD - 54.) / 1.25 + 2. * RECENT_PAD;
        if fit(RECENT_TOP) < width.min(110.) {
            (width.min(fit(RECENT_TOP_BARE)).max(92.), true)
        } else {
            (width.min(fit(RECENT_TOP)), false)
        }
    });
    RecentRow {
        width,
        step: (width - overlap).min((avail - width - 16.) / gaps.max(1.)),
        bare,
    }
}

/// Alto de la fila de recientes, con sitio para la inclinación y la sombra.
pub(super) fn recent_row_height(width: f32) -> f32 {
    (width - 2. * RECENT_PAD) * 1.25 + 78.
}

/// Espacio entre los recientes y «Colecciones». Sobre un tablero que ocupa todo el ancho, el
/// título baja hasta quedar detrás de él en vez de asomar cortado por la curva.
pub(super) fn collections_gap(row: RecentRow, room: Option<f32>) -> f32 {
    let top = if row.bare { RECENT_TOP_BARE } else { RECENT_TOP };
    let row_end = top - RECENT_DIP + recent_row_height(row.width);
    // `room` termina 12 px antes del tablero.
    room.map_or(22., |room| (room + 12. - row_end).max(22.))
}

/// Columnas y ancho de carta que llenan la fila sin pasar del ancho elegido.
pub(super) fn grid_columns(available: f32, width: CardWidth) -> (usize, f32) {
    let max = match width {
        CardWidth::Delgado => 140.,
        CardWidth::Normal => 178.,
        CardWidth::Ancho => 214.,
    };
    let columns = ((available + GRID_GAP) / (max + GRID_GAP)).ceil().max(1.);
    let card = (available - GRID_GAP * (columns - 1.)) / columns;
    (columns as usize, card.min(max).floor().max(1.))
}

/// Filas de más a cada lado de las visibles: al mando le hacen falta para seguir bajando.
const ROW_MARGIN: usize = 2;

/// Qué filas de `step` de alto se ven si la primera empieza en `top` y la ventana mide `view`.
/// Nunca queda vacío mientras haya filas.
pub(in crate::views) fn visible_rows(rows: usize, step: f32, top: f32, view: f32, margin: usize) -> Range<usize> {
    if rows == 0 {
        return 0..0;
    }
    let first = (-top / step).floor().max(0.) as usize;
    let last = ((view - top) / step).ceil().max(0.) as usize;
    let first = first.min(rows - 1).saturating_sub(margin);
    first..last.saturating_add(margin).clamp(first + 1, rows)
}

/// Recorrido hacia abajo que abre «Todos» al soltar.
const PULL_TO_ALL: f32 = 48.;

/// Si al soltar se pasa del abanico a «Todos». Solo cuenta lo que empezó en el fondo: una carta
/// arrastrada siempre va al tablero, aunque esté abajo.
pub(super) fn drag_opens_all(from_card: bool, dx: f32, dy: f32) -> bool {
    !from_card && dy > PULL_TO_ALL && dy > dx.abs()
}

/// Si la rueda (positiva hacia arriba) pasa del abanico a «Todos».
pub(super) fn wheel_opens_all(dx: f32, dy: f32) -> bool {
    dy < -1. && dy.abs() > dx.abs()
}

/// Una lista larga que solo dibuja lo que se ve.
#[derive(Clone)]
pub(in crate::views) struct LongList {
    pub list: artwork::CoverList,
    /// Dónde empieza, sin contar el desplazamiento.
    pub top: Rc<Cell<f32>>,
    pub scroll: ScrollHandle,
    pub rows: usize,
    /// Alto de una fila con su separación.
    pub step: f32,
    /// Alto de la ventana.
    pub view: f32,
}

impl LongList {
    /// Las filas que hay que dibujar. `per_row` es cuántas portadas lleva cada una: en memoria
    /// tienen que caber todas, o se decodificarían sin parar.
    pub(in crate::views) fn rows_to_draw(&self, per_row: usize) -> Range<usize> {
        let top = self.top.get() + f32::from(self.scroll.offset().y);
        let range = visible_rows(self.rows, self.step, top, self.view, ROW_MARGIN);
        artwork::reserve_covers(self.list, range.len() * per_row);
        range
    }

    /// Mide dónde quedó la lista. Si con eso falta alguna fila visible, pide otro dibujado.
    pub(in crate::views) fn watch(&self, drawn: Range<usize>) -> impl IntoElement + use<> {
        let list = self.clone();
        canvas(
            move |bounds, window, _| {
                let top = f32::from(bounds.origin.y);
                list.top.set(top - f32::from(list.scroll.offset().y));
                let seen = visible_rows(list.rows, list.step, top, list.view, 0);
                if seen.start < drawn.start || seen.end > drawn.end {
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }
}

impl LibraryView {
    pub(super) fn long_list(&self, rows: usize, step: f32, view: f32) -> LongList {
        LongList {
            list: artwork::CoverList::Library,
            top: self.list_top.clone(),
            scroll: self.scroll.clone(),
            rows,
            step,
            view,
        }
    }

    pub(super) fn interaction(
        &self,
        key: String,
        el: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let over = key.clone();
        let down = key.clone();
        let up = key.clone();
        el.on_hover(cx.listener(move |this, inside: &bool, _, cx| {
            if *inside {
                this.hovered = Some(over.clone());
            } else if this.hovered.as_ref() == Some(&over) {
                this.hovered = None;
            }
            cx.notify();
        }))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                this.pressed = Some(down.clone());
                cx.notify();
            }),
        )
        // La carta tapa a la biblioteca: si se suelta encima, solo ella se entera.
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| this.release_card(&up, cx)),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| this.release_card(&key, cx)),
        )
    }

    fn release_card(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.pressed.take_if(|pressed| *pressed == *key).is_some() {
            cx.notify();
        }
    }

    pub(super) fn card(
        &self,
        entry: &GameCardModel,
        mode: &'static str,
        index: usize,
        width: f32,
        angle: f32,
        selected: bool,
        static_mode: bool,
        p: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let key = format!("{mode}-{}", entry.canonical_id);
        let [lift, edge, shade, color, press] = self.motion_for(&key);
        let recent = mode == "recent";
        let scale = (1. + 0.02 * lift) * (1. - 0.03 * press);
        let pad = if recent { RECENT_PAD } else { GRID_PAD };
        let height = card_height(width, pad);
        let (w, h) = (width * scale, height * scale);
        let pad = pad * scale;
        let aw = w - 2. * pad;
        let ah = aw * 1.25;
        let angle = (angle * (1. - lift) * 10.).round() / 10.;
        let (sin, cos) = angle.to_radians().sin_cos();
        let id = entry.canonical_id.clone();
        let cover_path = cover_path(entry).map(Path::to_path_buf);
        let dragged = DraggedGame {
            id: id.clone(),
            canonical_id: id.clone(),
            title: entry.title.clone(),
            source: entry.source,
            source_label: entry.source.label().to_owned(),
            cover_path: cover_path.clone(),
            sample: entry.sample().is_some(),
        };
        let chosen = dragged.clone();
        let idioma = self.stores.idioma(cx);
        let label = crate::idioma::biblioteca::tarjeta_aria(
            idioma,
            &entry.title,
            entry.source.label(),
            !entry.installed,
        );
        let muted = if entry.installed || selected {
            0.
        } else {
            1. - color
        };
        let border = if selected {
            p.accent
        } else {
            mix(mix(p.border, p.surface, muted * 0.45), p.accent, edge)
        };
        let radius = p.radio(if recent { 14. } else { 16. });
        let media = artwork::card_media(
            artwork::CoverSpec {
                game_id: &id,
                reference: crate::views::u7_data::art_for(&entry.canonical_id),
                title: entry.sample().is_none().then_some(&entry.title),
                thumbnail_path: cover_path.as_deref(),
                installed: entry.installed,
                radius: optica::radio_interior(radius, pad),
                static_mode,
                show_cloud_chip: false,
                hover_group: None,
            },
            aw,
            ah,
            angle,
            muted,
            cx,
        );
        let dy = pad + ah / 2. - h / 2.;
        let origin = if recent { h / 2. } else { 0. };
        let last_played = entry.last_played_label(idioma);
        let meta = if !recent {
            format!("{} · {last_played}", entry.players_label(idioma))
        } else if entry.hours_played.is_none() {
            last_played.to_owned()
        } else {
            format!("{last_played} · {}", entry.hours_label(idioma))
        };
        let (drop_x, drop_y) = drop_offset(shade);
        let (drop_color, drop_alpha) = p.drop_shade();
        let mut visual = div()
            .absolute()
            .left(px((width - w) / 2. + origin * sin))
            .top(px((height - h) / 2. - 4. * lift + origin * (1. - cos)))
            .w(px(w))
            .h(px(h))
            .child(artwork::card_frame(
                w,
                h,
                angle,
                radius,
                p.surface,
                border,
                p.estilo,
                selected,
                (point(px(drop_x), px(drop_y)), color_alpha(drop_color, drop_alpha)),
            ))
            .child(
                div()
                    .absolute()
                    .left(px(pad - dy * sin))
                    .top(px(pad + dy * (cos - 1.)))
                    .w(px(aw))
                    .h(px(ah))
                    .child(media),
            )
            .child(
                div()
                    .absolute()
                    .left(px(pad + 6. + (h / 2. - 20.) * sin))
                    .top(px(pad + 6. - aw * 0.4 * sin))
                    .child(store_logo::store_badge(entry.source.label())),
            )
            .child(
                div()
                    .absolute()
                    .left(px(pad + 4. - (h / 2. - 26.) * sin))
                    .top(px(pad + ah + 6.))
                    .w(px(aw - 8.))
                    .child(
                        div()
                            .truncate()
                            .text_color(rgb(p.ink))
                            .text_size(px(if recent { 13. } else { 14. }))
                            .line_height(px(19.))
                            .font_weight(FontWeight::BOLD)
                            .child(entry.title.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_color(rgb(p.ink_muted))
                            .text_size(px(11.5))
                            .line_height(px(17.))
                            .child(meta),
                    ),
            );
        if !entry.installed {
            visual = visual.child(
                div()
                    .absolute()
                    .right(px(pad + 6. - (h / 2. - 20.) * sin))
                    .top(px(pad + 6. + aw * 0.4 * sin))
                    .child(artwork::cloud_badge(idioma)),
            );
        }
        let hit = div()
            .id(SharedString::from(key.clone()))
            .sofa()
            .relative()
            .flex_shrink_0()
            .w(px(width))
            .h(px(height))
            .role(Role::Button)
            .aria_label(label)
            // Mientras se arrastra el fondo, las cartas dejan pasar el puntero.
            .when(self.fan_drag.is_none(), |el| el.block_mouse_except_scroll())
            .cursor_pointer()
            .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                if mode == "fan" {
                    this.focused_index = index;
                }
                this.chosen_by_key = matches!(ev, ClickEvent::Keyboard(_));
                this.choose_card(&chosen, ev.position(), cx);
            }))
            .on_drag(dragged, move |dragged, offset, _, cx| {
                cx.new(|_| DraggedCardPreview {
                    dragged: dragged.clone(),
                    offset: point(
                        offset.x * (1. - 150. / width),
                        offset.y * (1. - 210. / height),
                    ),
                    static_mode,
                })
            })
            .child(visual);
        self.interaction(key, hit, cx)
    }

    pub(super) fn motion_for(&self, key: &str) -> [f32; 5] {
        self.motions.get(key).map(|m| m.values).unwrap_or_default()
    }
}

pub(super) fn fan_step(width: f32, available: f32, n: usize, decks: bool) -> f32 {
    if !decks {
        return width + 10.;
    }
    let margin = (available - n as f32 * width) / n.saturating_sub(1).max(1) as f32;
    width + margin.clamp(-0.32 * width, -12.)
}

pub(super) fn deal_progress(index: usize, normalized: f32) -> f32 {
    let delay = index as f32 * 26.;
    ease_out((normalized * (300. + delay) - delay) / 300.)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn fan_uses_the_clamped_u7_angles_heights_and_paint_order() {
        assert_eq!(pose(0, 5, None), (-4., RECENT_DIP, 0));
        assert_eq!(pose(2, 5, None), (0., 0., 0));
        assert_eq!(pose(4, 5, None), (4., RECENT_DIP, 0));
        assert_eq!(pose(3, 7, Some(3)), (0., -12., 10));
        assert_eq!(pose(2, 7, Some(3)), (-1.4, 6., 9));
        assert_eq!(pose(5, 7, Some(3)), (2.8, 12., 8));
        assert_eq!(pose(6, 7, Some(0)), (4.2, 18., 7));
    }
    #[::core::prelude::v1::test]
    fn the_details_table_fits_in_a_small_window() {
        for width in [640., 800., 1024., 1280.] {
            let room = available(width, 0.);
            assert!(table_columns(room).least() <= room, "{width}");
        }
        assert_eq!(table_columns(available(1280., 0.)).store, 110.);
    }
    #[::core::prelude::v1::test]
    fn overlap_respects_css_limits_and_overlay_dock() {
        assert!((fan_step(200., 500., 7, true) - 136.).abs() < 0.01);
        assert_eq!(fan_step(200., 1220., 7, true), 170.);
        assert_eq!(fan_step(200., 1600., 7, true), 188.);
        assert_eq!(fan_step(200., 500., 7, false), 210.);
        assert_eq!(available(1440., 0.), 1328.);
        assert_eq!(available(1440., 600.), 728.);
    }
    #[::core::prelude::v1::test]
    fn recent_cards_stay_whole_above_a_wide_board() {
        use crate::state::{DockState, DockStyle};
        for (vw, vh) in [
            (640., 480.),
            (800., 600.),
            (1024., 768.),
            (1204., 700.),
            (1280., 720.),
            (1280., 800.),
            (1920., 1080.),
        ] {
            for style in [DockStyle::Mesa, DockStyle::Bandeja] {
                let area = (vw - 64., vh - 56.);
                let dock = DockSpace::new(style, DockState::Completo, area, 4);
                let room = dock.room.unwrap();
                for n in 1..=5 {
                    let row = recent_row(vw, vh, dock, n);
                    let top = if row.bare { RECENT_TOP_BARE } else { RECENT_TOP };
                    let end = top + card_height(row.width, RECENT_PAD);
                    assert!(end <= room + 1., "{style:?} {vw}x{vh}: {end} > {room}");
                    assert!(row.width >= 92.);
                    assert_eq!(row.bare, vh < 700., "{vw}x{vh}");
                    // «Colecciones» empieza donde empieza el tablero, no antes.
                    let heading = top - RECENT_DIP
                        + recent_row_height(row.width)
                        + collections_gap(row, dock.room);
                    assert!(heading >= room + 12. - 0.01, "{style:?} {vw}x{vh}: {heading}");
                }
                // Con el tablero pequeño la portada queda igual que sin él.
                let small = DockSpace::new(style, DockState::Pequeno, area, 4);
                let closed = DockSpace::new(style, DockState::Cerrado, area, 4);
                assert_eq!(recent_row(vw, vh, small, 5), recent_row(vw, vh, closed, 5));
            }
        }
    }
    #[::core::prelude::v1::test]
    fn dragging_a_card_never_opens_all_but_the_background_does() {
        assert!(drag_opens_all(false, 10., 60.));
        assert!(!drag_opens_all(true, 10., 60.));
        assert!(!drag_opens_all(true, 0., 900.));
        // Poco recorrido, hacia un lado o hacia arriba: sigue el abanico.
        for (dx, dy) in [(0., 48.), (80., 60.), (0., -200.)] {
            assert!(!drag_opens_all(false, dx, dy), "{dx} {dy}");
        }
        assert!(wheel_opens_all(0., -20.));
        assert!(!wheel_opens_all(0., 20.) && !wheel_opens_all(-30., -20.));
    }
    #[::core::prelude::v1::test]
    fn only_the_rows_in_view_are_drawn() {
        let rows = |top, margin| visible_rows(100, 50., top, 400., margin);
        assert_eq!(rows(0., 0), 0..8);
        assert_eq!(rows(0., 2), 0..10);
        // La lista empieza más abajo, o ya se desplazó.
        assert_eq!(rows(120., 0), 0..6);
        assert_eq!(rows(-1010., 0), 20..29);
        assert_eq!(rows(-1010., 2), 18..31);
        // Al final, y también si el desplazamiento se pasó del final o la lista queda debajo.
        assert_eq!(rows(-4600., 2), 90..100);
        assert_eq!(rows(-90_000., 0), 99..100);
        assert_eq!(rows(900., 0), 0..1);
        assert_eq!(visible_rows(0, 50., 0., 400., 2), 0..0);
        assert_eq!(visible_rows(1, 50., -10., 400., 2), 0..1);
        for top in 0..5000 {
            let range = rows(-(top as f32), 0);
            assert!(range.start as f32 * 50. <= top as f32);
            let end = (range.end as f32 * 50.).min(5000.);
            assert!(end >= (top as f32 + 400.).min(5000.), "{top} {range:?}");
        }
    }
    #[::core::prelude::v1::test]
    fn each_card_width_fills_the_row() {
        for available in [230., 500., 728., 1168., 1328., 1808.] {
            let mut previous = usize::MAX;
            for width in CardWidth::ALL {
                let (columns, card) = grid_columns(available, width);
                let used = columns as f32 * card + (columns - 1) as f32 * GRID_GAP;
                assert!(used <= available + 0.01, "{width:?} {available}: {used}");
                assert!(card >= 92. && columns <= previous, "{width:?} {available}: {card}");
                previous = columns;
            }
        }
        // «Ancho» conserva las tarjetas que ya había.
        assert_eq!(grid_columns(1168., CardWidth::Ancho), (6, 183.));
        assert_eq!(grid_columns(728., CardWidth::Ancho), (4, 171.));
        assert!(grid_columns(1168., CardWidth::Delgado).0 > 6);
    }
    #[::core::prelude::v1::test]
    fn deal_is_delayed_without_stretching_the_easing_curve() {
        assert!(deal_progress(6, 155. / 456.) < 0.001);
        assert!((deal_progress(6, 306. / 456.) - deal_progress(0, 0.5)).abs() < 0.001);
        assert!(deal_progress(6, 1.) > 0.999);
    }
}
