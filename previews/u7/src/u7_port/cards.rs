//! Library of the U7 desktop example. Its procedural posters are original demo art.
//! No service is queried. Licensed artwork must be supplied explicitly as decoded RGBA.
use super::model::{
    Game, State,
    catalog_bridge::{CompatReport, CompatStatus},
};
use eframe::egui::{self, Align2, Color32 as C, FontId, Id, Pos2, Rect, Sense, Stroke, Vec2};

#[path = "drag.rs"]
mod drag;
#[path = "sobres.rs"]
mod sobres;

pub(crate) fn board_game_ids(ctx: &egui::Context) -> Vec<String> { drag::board_game_ids(ctx) }
pub(crate) fn set_board_rect(ctx: &egui::Context, rect: Rect) { drag::set_board_rect(ctx, rect) }
pub(crate) fn end_drag_frame(ctx: &egui::Context) { drag::end_frame(ctx) }

const INK: C = C::from_rgb(233, 237, 242);
const MUTED: C = C::from_rgb(151, 166, 183);
const ACCENT: C = C::from_rgb(255, 124, 65);
const BG: C = C::from_rgb(23, 28, 35);
const BORDER: C = C::from_rgb(54, 65, 78);
const DECKS: [(&str, &str, [u8; 3]); 6] = [
    ("Todos", "HUB", [197, 75, 30]),
    ("Steam", "STM", [46, 114, 161]),
    ("GOG", "GOG", [39, 127, 85]),
    ("Epic", "EPC", [155, 116, 39]),
    ("Battle.net", "BNET", [38, 126, 157]),
    ("Local", "LOC", [84, 104, 125]),
];
type Rgb = [u8; 3];

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0., 1.);
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}
fn rgb(a: Rgb) -> C {
    C::from_rgb(a[0], a[1], a[2])
}
fn ridge(x: f32, frequency: f32) -> f32 {
    ((x * frequency).rem_euclid(2.) - 1.).abs()
}
fn tri(x: f32, y: f32, points: [[f32; 2]; 3]) -> bool {
    let side = |a: [f32; 2], b: [f32; 2]| (x - b[0]) * (a[1] - b[1]) - (a[0] - b[0]) * (y - b[1]);
    let a = side(points[0], points[1]);
    let b = side(points[1], points[2]);
    let c = side(points[2], points[0]);
    !(a.min(b).min(c) < 0. && a.max(b).max(c) > 0.)
}
// Original low-poly landscape studies; none are cover art supplied by a publisher.
fn pixel(style: usize, x: f32, y: f32) -> Rgb {
    let mut c = match style {
        0 | 3 => {
            let purple = style == 3;
            let sky = if purple { [43, 65, 110] } else { [27, 47, 67] };
            let mut v = mix(
                sky,
                if purple { [125, 91, 140] } else { [70, 85, 88] },
                y * 0.72,
            );
            let r = ((x - 0.62).powi(2) + ((y - 0.34) * 1.28).powi(2)).sqrt();
            for (limit, col) in [
                (0.31, [234, 90, 39]),
                (0.27, [254, 133, 56]),
                (0.22, [255, 205, 115]),
            ] {
                if r < limit {
                    v = col;
                }
            }
            if y > 0.49 - ridge(x + 0.25, 3.1) * 0.19 {
                v = if purple {
                    [106, 64, 113]
                } else {
                    [175, 68, 52]
                };
            }
            if y > 0.59 - ridge(x + 0.09, 3.4) * 0.18 {
                v = if purple { [62, 55, 100] } else { [109, 56, 65] };
            }
            if y > 0.69 - ridge(x + 0.2, 3.4) * 0.19 {
                v = if purple { [28, 36, 66] } else { [22, 40, 55] };
            }
            if !purple && y > 0.59 && y < 0.89 {
                let t = (y - 0.59) / 0.30;
                let center = 0.49 + 0.25 * (t * 9.).sin();
                if (x - center).abs() < (0.31 - 0.23 * t) {
                    v = mix([254, 106, 40], [255, 166, 83], t);
                }
            }
            if !purple && tri(x, y, [[0.25, 0.91], [0.75, 0.715], [0.53, 0.85]]) {
                v = [255, 239, 198];
            }
            if purple && y > 0.44 && y < 0.73 && (x - 0.49 - (0.73 - y) * 0.68).abs() < 0.012 {
                v = [17, 30, 45];
            }
            v
        }
        1 => {
            let mut v = mix([119, 169, 163], [218, 212, 157], y);
            let peak = 0.10 + (x - 0.57).abs() * 1.18;
            if y > peak {
                v = if y < peak + 0.09 {
                    [233, 229, 197]
                } else {
                    [54, 91, 90]
                };
            }
            if y > 0.52 - ridge(x, 6.) * 0.1 {
                v = [33, 71, 76];
            }
            let tx = (x * 11.).fract() - 0.5;
            if y > 0.48 + 0.22 * tx.abs() && y < 0.63 {
                v = [29, 62, 64];
            }
            if y > 0.63 {
                v = mix([137, 177, 157], [77, 131, 132], y);
            }
            if tri(x, y, [[0.29, 0.69], [0.73, 0.68], [0.56, 0.76]]) {
                v = [22, 47, 55];
            }
            if tri(x, y, [[0.48, 0.44], [0.62, 0.65], [0.41, 0.64]]) {
                v = [183, 81, 52];
            }
            if (x - 0.515).abs() + (y - 0.57).abs() < 0.055 {
                v = [255, 228, 179];
            }
            v
        }
        2 => {
            let mut v = mix([16, 48, 55], [14, 28, 43], y);
            let dx = x - 0.5;
            let dy = (y - 0.43) * 1.3;
            let r = dx.hypot(dy);
            let theta = dy.atan2(dx);
            if (r - 0.315).abs() < 0.008
                || (r > 0.33 && r < 0.41 && (theta * 24.).sin().abs() < 0.1)
            {
                v = [187, 145, 79];
            }
            if tri(x, y, [[0.5, 0.20], [0.17, 0.60], [0.83, 0.60]])
                && !tri(x, y, [[0.5, 0.24], [0.22, 0.575], [0.78, 0.575]])
            {
                v = [246, 211, 151];
            }
            if (dx / 0.22).powi(2) + (dy / 0.115).powi(2) < 1. {
                v = [233, 203, 146];
            }
            if r < 0.098 {
                v = [181, 74, 53];
            }
            if r < 0.043 {
                v = [27, 37, 46];
            }
            if y > 0.64 && dx.abs() < (y - 0.64) * 0.4 && (y * 65.).fract() > 0.28 {
                v = [186, 138, 70];
            }
            v
        }
        4 => {
            let mut v = mix([105, 179, 181], [181, 211, 162], y);
            if x > 0.71 && x < 0.88 && y > 0.13 && y < 0.265 {
                v = [255, 233, 180];
            }
            if y > 0.5 && y < 0.88 {
                v = [82, 131, 127];
            }
            for row in 0..3 {
                for col in 0..5 {
                    let cx = col as f32 * 0.26 + (row % 2) as f32 * 0.115 - 0.08;
                    let cy = 0.4 + row as f32 * 0.24 + ((col * 3 + row) % 4) as f32 * 0.032;
                    let dx = x - cx;
                    let dy = y - cy;
                    if dx.abs() < 0.132 && dy > dx.abs() * 0.48 && dy < 0.15 + dx.abs() * 0.48 {
                        v = if dx < 0. { [96, 91, 55] } else { [124, 98, 62] };
                    }
                    if dx.abs() / 0.133 + dy.abs() / 0.064 < 1. {
                        v = if (col + row) % 2 == 0 {
                            [153, 182, 82]
                        } else {
                            [96, 154, 98]
                        };
                    }
                }
            }
            v
        }
        _ => {
            // Generic identity when no catalogue artwork is present.
            let palette = DECKS[style % DECKS.len()].2;
            let band = ((x + y * 0.61) * 5.).fract();
            mix(
                [25, 32, 44],
                palette,
                0.2 + y * 0.22 + if band < 0.14 { 0.17 } else { 0. },
            )
        }
    };
    if (y * 76.).fract() < 0.14 {
        c = mix(c, [15, 32, 46], 0.08);
    }
    c
}
fn injected(id: &str) -> Id {
    Id::unique(("tessel_u7_authorized_cover", id))
}
/// Opt-in poster injection. Caller owns provenance and decoding. No URLs or file access.
#[allow(dead_code)]
pub fn set_authorized_cover(ctx: &egui::Context, id: &str, size: [usize; 2], rgba: &[u8]) -> bool {
    let limit = ctx.input(|i| i.max_texture_side).min(4096);
    if id.is_empty()
        || size.iter().any(|n| *n == 0 || *n > limit)
        || size[0].checked_mul(size[1]).and_then(|n| n.checked_mul(4)) != Some(rgba.len())
    {
        return false;
    }
    let texture = ctx.load_texture(
        "u7-provided-cover",
        egui::ColorImage::from_rgba_unmultiplied(size, rgba),
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp(injected(id), texture));
    true
}
fn texture(ctx: &egui::Context, game: &Game) -> egui::TextureHandle {
    if let Some(t) = ctx.data(|d| d.get_temp(injected(game.id))) {
        return t;
    }
    let key = Id::unique(("tessel_u7_study", game.cover));
    if let Some(t) = ctx.data(|d| d.get_temp(key)) {
        return t;
    }
    // Public fixture uses procedural posters only; no third-party images are bundled.
    const W: usize = 180;
    const H: usize = 225;
    let mut bytes = Vec::with_capacity(W * H * 4);
    for j in 0..H {
        for i in 0..W {
            let [r, g, b] = pixel(
                game.cover,
                (i as f32 + 0.5) / W as f32,
                (j as f32 + 0.5) / H as f32,
            );
            bytes.extend([r, g, b, 255]);
        }
    }
    let t = ctx.load_texture(
        format!("u7-study-{}", game.cover),
        egui::ColorImage::from_rgba_unmultiplied([W, H], &bytes),
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp(key, t.clone()));
    t
}
fn corners(r: Rect, radius: f32) -> [Pos2; 20] {
    let radius = radius.min(r.width().min(r.height()) * 0.5).max(0.);
    let inset = r.shrink(radius);
    let c = [
        inset.left_top(),
        inset.right_top(),
        inset.right_bottom(),
        inset.left_bottom(),
    ];
    std::array::from_fn(|i| {
        let k = i / 5;
        let a = (k as f32 + 2. + (i % 5) as f32 / 4.) * std::f32::consts::FRAC_PI_2;
        let (s, co) = a.sin_cos();
        c[k] + Vec2::new(co, s) * radius
    })
}
fn rot(p: Pos2, o: Pos2, a: f32) -> Pos2 {
    let d = p - o;
    let (s, c) = a.sin_cos();
    o + Vec2::new(d.x * c - d.y * s, d.x * s + d.y * c)
}
fn poly(p: &egui::Painter, r: Rect, o: Pos2, a: f32, color: C, s: Stroke) {
    p.add(egui::Shape::convex_polygon(
        corners(r, 8.).map(|v| rot(v, o, a)).to_vec(),
        color,
        s,
    ));
}
fn image(ui: &egui::Ui, r: Rect, game: &Game, o: Pos2, a: f32) {
    let t = texture(ui.ctx(), game);
    let mut mesh = egui::Mesh::with_texture(t.id());
    let [w, h] = t.resolution();
    // Center-crop, never stretch a portrait that arrived in a different aspect ratio.
    let q = r.aspect_ratio() / (w as f32 / h as f32);
    let u = (1. - q.min(1.)) / 2.;
    let v = (1. - (1. / q).min(1.)) / 2.;
    let points = corners(r, 6.);
    for p in points {
        let uv = Pos2::new(
            u + (1. - 2. * u) * (p.x - r.left()) / r.width(),
            v + (1. - 2. * v) * (p.y - r.top()) / r.height(),
        );
        mesh.vertices.push(egui::epaint::Vertex {
            pos: rot(p, o, a),
            uv,
            color: C::WHITE,
        });
    }
    for i in 1..points.len() as u32 - 1 {
        mesh.indices.extend([0, i, i + 1]);
    }
    ui.painter().add(mesh);
}
/// Same poster and same cache used by the shelf and by the session drawer.
pub fn cover(ui: &egui::Ui, rect: Rect, game: &Game) {
    if rect.is_positive() {
        image(ui, rect, game, rect.center(), 0.);
    }
}

fn poster_rects(width: f32, n: usize, compact: bool) -> (usize, f32, f32) {
    let max = if compact { 3 } else { 5 };
    let cols = (((width - 8.) / 85.).floor().max(1.) as usize)
        .min(max)
        .min(n.max(1));
    // Reserve a small band around the fan so the outer tilted cards are not clipped.
    let card = ((width - 14.) / cols as f32).clamp(54., 166.);
    (cols, card, (card * 1.18).clamp(70., 182.) + 49.)
}
fn text(ui: &egui::Ui, at: Pos2, s: &str, size: f32, color: C, limit: f32) {
    let font = FontId::proportional(size);
    let p = ui.painter();
    let w = |v: &str| p.layout_no_wrap(v.to_owned(), font.clone(), color).size().x;
    let mut label = s.to_string();
    if w(&label) > limit {
        while !label.is_empty() && w(&format!("{label}…")) > limit {
            label.pop();
        }
        label.push('…');
    }
    p.text(at, Align2::LEFT_TOP, label, font, color);
}
fn pick(ui: &egui::Ui, state: &mut State, i: usize) {
    state.selected = i;
    ui.ctx()
        .data_mut(|d| d.insert_temp(Id::unique("tessel_u7_session_open"), true));
}
fn compat_colors(status: CompatStatus) -> (C, C) {
    match status {
        CompatStatus::Ready => (C::from_rgb(20, 48, 35), C::from_rgb(75, 183, 121)),
        CompatStatus::Missing => (C::from_rgb(56, 26, 28), C::from_rgb(220, 91, 83)),
        CompatStatus::Unknown => (C::from_rgb(52, 40, 20), C::from_rgb(225, 171, 71)),
    }
}

fn draw_compat_glyph(painter: &egui::Painter, center: Pos2, status: CompatStatus, color: C) {
    let pen = Stroke::new(1.3, color);
    match status {
        CompatStatus::Ready => {
            painter.line_segment(
                [center + Vec2::new(-3.0, 0.2), center + Vec2::new(-0.6, 2.5)],
                pen,
            );
            painter.line_segment(
                [center + Vec2::new(-0.6, 2.5), center + Vec2::new(3.2, -2.3)],
                pen,
            );
        }
        CompatStatus::Missing => {
            painter.line_segment(
                [center + Vec2::new(0.0, -3.0), center + Vec2::new(0.0, 0.6)],
                pen,
            );
            painter.circle_filled(center + Vec2::new(0.0, 2.5), 0.95, color);
        }
        CompatStatus::Unknown => {
            painter.circle_stroke(center, 2.6, Stroke::new(1.15, color));
        }
    }
}

fn card(
    ui: &mut egui::Ui,
    r: Rect,
    game: &Game,
    collection: Option<&str>,
    compat: &CompatReport,
    seat_count: u8,
    selected: bool,
    a: f32,
    resp: &egui::Response,
) {
    let origin = r.center();
    let active = selected || resp.has_focus();
    let stroke = Stroke::new(
        if active { 2. } else { 1. },
        if active {
            ACCENT
        } else if resp.hovered() {
            MUTED
        } else {
            BORDER
        },
    );
    poly(
        ui.painter(),
        r.translate(Vec2::new(0., 3.)),
        origin,
        a,
        C::from_black_alpha(90),
        Stroke::NONE,
    );
    poly(ui.painter(), r, origin, a, BG, stroke);
    let pad = 3.;
    let top = Rect::from_min_max(
        r.min + Vec2::splat(pad),
        Pos2::new(r.right() - pad, r.bottom() - 46.),
    );
    image(ui, top, game, origin, a);
    let deck = collection
        .filter(|c| DECKS.iter().skip(1).any(|(name, ..)| name == c))
        .unwrap_or(game.deck);
    let installed = game.installed_in(collection);
    let badge = rot(top.min + Vec2::new(5., 7.), origin, a);
    let size = ui
        .painter()
        .layout_no_wrap(deck.to_owned(), FontId::proportional(10.), INK)
        .size()
        .x;
    let chip = Rect::from_min_size(badge, Vec2::new((size + 11.).min(top.width() - 8.), 16.));
    ui.painter().rect_filled(chip, 7, C::from_rgb(16, 26, 34));
    ui.painter().rect_stroke(
        chip,
        7,
        Stroke::new(1., C::from_rgb(84, 111, 127)),
        egui::StrokeKind::Inside,
    );
    text(
        ui,
        badge + Vec2::new(5., 1.),
        deck,
        10.,
        INK,
        chip.width() - 9.,
    );
    let label = rot(Pos2::new(r.left() + 6., r.bottom() - 38.), origin, a);
    text(ui, label, game.title, 11.5, INK, r.width() - 11.);
    text(
        ui,
        label + Vec2::new(0., 16.),
        &format!("{} · {} h", game.last_played, game.hours),
        10.,
        MUTED,
        r.width() - 13.,
    );
    let data = if installed {
        "Instalado"
    } else {
        "No instalado"
    };
    // Installation state must not be conveyed by color alone, even at compact sizes.
    if !installed {
        let side = rot(Pos2::new(r.right() - 8., top.bottom() - 9.), origin, a);
        ui.painter().circle_filled(side, 7., BG);
        ui.painter().line_segment(
            [side - Vec2::new(0., 3.), side + Vec2::new(0., 2.)],
            Stroke::new(1.2, INK),
        );
        ui.painter().line_segment(
            [side + Vec2::new(-2., 0.), side + Vec2::new(0., 2.)],
            Stroke::new(1.2, INK),
        );
        ui.painter().line_segment(
            [side + Vec2::new(2., 0.), side + Vec2::new(0., 2.)],
            Stroke::new(1.2, INK),
        );
    }
    let (compat_bg, compat_fg) = compat_colors(compat.status);
    let compat_label = if top.width() >= 96. {
        compat.status.short_label()
    } else {
        compat.status.compact_tag()
    };
    let compat_text_w = ui
        .painter()
        .layout_no_wrap(compat_label.to_owned(), FontId::proportional(9.5), compat_fg)
        .size()
        .x;
    let right_reserve = if !installed { 22. } else { 8. };
    let compat_w = (10. + compat_text_w + 11.).min((top.width() - right_reserve - 5.).max(26.));
    let compat_pos = rot(Pos2::new(top.left() + 5., top.bottom() - 21.), origin, a);
    let compat_rect = Rect::from_min_size(compat_pos, Vec2::new(compat_w, 16.));
    ui.painter().rect_filled(compat_rect, 6, compat_bg);
    ui.painter().rect_stroke(
        compat_rect,
        6,
        Stroke::new(1., compat_fg.gamma_multiply(0.75)),
        egui::StrokeKind::Inside,
    );
    draw_compat_glyph(
        ui.painter(),
        Pos2::new(compat_rect.left() + 7., compat_rect.center().y),
        compat.status,
        compat_fg,
    );
    text(
        ui,
        compat_pos + Vec2::new(13., 2.),
        compat_label,
        9.5,
        compat_fg,
        (compat_rect.width() - 16.).max(4.),
    );

    resp.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::Button,
            true,
            selected,
            format!(
                "{} · {} · {} · {} · {}",
                game.title, deck, data, compat.label(), game.last_played
            ),
        )
    });
    resp.clone().on_hover_text(format!(
        "{}\n{} · {}\nCompatibilidad ({}P): {} ({})\nAbrir tablero de sesión",
        game.title,
        deck,
        data,
        seat_count,
        compat.label(),
        compat.reason
    ));
}
fn shelf(ui: &mut egui::Ui, state: &mut State, ids: &[usize], full: bool) {
    let deal = collection_deal(ui, state.collection, full);

    if ids.is_empty() {
        ui.label(egui::RichText::new("No se encontraron juegos.").color(MUTED));
        return;
    }

    let width = ui.available_width();
    let visible_count = if full { ids.len() } else { ids.len().min(5) };
    let visible = &ids[..visible_count];

    if !full && width >= 700. {
        recent_fan(ui, state, visible);
        return;
    }

    let (cols, w, h) = poster_rects(width, visible.len(), width < 340.);
    let mut activate = None;
    let mut offset = 0usize;

    for group in visible.chunks(cols) {
        let (row, _) = ui.allocate_exact_size(Vec2::new(width, h + 14.), Sense::hover());
        let mut paints = Vec::new();

        for (slot, &idx) in group.iter().enumerate() {
            let base = Rect::from_min_size(
                row.min + Vec2::new(7. + slot as f32 * w, 6.),
                Vec2::new(w - 3., h),
            );
            let game = &state.games[idx];
            let id = ui.scope_id().with(("u7_game", game.id));
            let resp = ui
                .interact(base, id, Sense::click_and_drag())
                .on_hover_cursor(egui::CursorIcon::PointingHand);

            let update = drag::update(ui, &resp, game.id);
            if update.dropped {
                activate = Some(idx);
            }
            if resp.clicked() && !update.suppress_click {
                resp.request_focus();
                activate = Some(idx);
            }

            let a = if group.len() > 1 {
                (slot as f32 / (group.len() - 1) as f32 - 0.5) * 0.111
            } else {
                0.
            };

            let motion = hover_motion(ui, id, resp.hovered() || resp.has_focus());
            let progress = deal
                .map(|(elapsed, reduced)| deal_progress(elapsed, offset + slot, reduced))
                .unwrap_or(1.);
            let dragging = drag::dragging_game(ui.ctx(), game.id);
            let r = base.translate(Vec2::new(0., 20. * (1. - progress) - 8. * motion));
            let angle = a * (1. - motion);

            paints.push((idx, r, angle, resp, progress * if dragging { 0.55 } else { 1. }));
        }

        paints.sort_by_key(|(idx, _, _, resp, _)| {
            (
                (*idx == state.selected) as u8,
                (resp.hovered() || resp.has_focus()) as u8,
            )
        });

        let active_seats = state.effective_active_seats();
        for (idx, r, a, resp, progress) in paints {
            let compat = state.games[idx].compat_report(&active_seats, state.collection);
            ui.scope(|scoped| {
                scoped.set_opacity(progress);
                card(
                    scoped,
                    r,
                    &state.games[idx],
                    state.collection,
                    &compat,
                    active_seats.seat_count,
                    idx == state.selected,
                    a,
                    &resp,
                );
            });
        }

        offset += group.len();
    }

    if let Some(i) = activate {
        pick(ui, state, i);
    }
}

fn recent_fan(ui: &mut egui::Ui, state: &mut State, ids: &[usize]) {
    let width = ui.available_width();
    let card_width = 148.;
    let card_height = 222.;
    let step = 126.;
    let count = ids.len().min(5);
    let fan_width = card_width + step * count.saturating_sub(1) as f32;
    let (row, _) =
        ui.allocate_exact_size(Vec2::new(width, card_height + 28.), Sense::hover());

    let mut paints = Vec::new();

    for (slot, &idx) in ids[..count].iter().enumerate() {
        let x = row.min.x + (width - fan_width) * 0.5 + slot as f32 * step;
        let base = Rect::from_min_size(
            Pos2::new(x, row.min.y + 14.),
            Vec2::new(card_width, card_height),
        );
        let game = &state.games[idx];
        let id = ui.scope_id().with(("u7_game", game.id));
        let resp = ui
            .interact(base, id, Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::PointingHand);

        let angle = if count > 1 {
            (slot as f32 / (count - 1) as f32 - 0.5) * 0.10471976
        } else {
            0.
        };
        let motion = hover_motion(ui, id, resp.hovered() || resp.has_focus());
        let r = base.translate(Vec2::new(0., -8. * motion));

        let update = drag::update(ui, &resp, game.id);
        let dragging = drag::dragging_game(ui.ctx(), game.id);
        paints.push((
            idx,
            r,
            angle * (1. - motion),
            resp,
            update.suppress_click,
            update.dropped,
            dragging,
        ));
    }

    paints.sort_by_key(|(_, _, _, resp, _, _, _)| (resp.hovered() || resp.has_focus()) as u8);

    let mut activate = None;

    let active_seats = state.effective_active_seats();
    for (idx, r, angle, resp, suppress, dropped, dragging) in paints {
        if dropped {
            activate = Some(idx);
        }
        if resp.clicked() && !suppress {
            resp.request_focus();
            activate = Some(idx);
        }

        let compat = state.games[idx].compat_report(&active_seats, state.collection);
        if dragging {
            ui.scope(|scoped| {
                scoped.set_opacity(0.55);
                card(
                    scoped,
                    r,
                    &state.games[idx],
                    state.collection,
                    &compat,
                    active_seats.seat_count,
                    false,
                    angle,
                    &resp,
                );
            });
        } else {
            card(
                ui,
                r,
                &state.games[idx],
                state.collection,
                &compat,
                active_seats.seat_count,
                false,
                angle,
                &resp,
            );
        }
    }

    if let Some(i) = activate {
        pick(ui, state, i);
    }
}

fn hover_motion(ui: &egui::Ui, id: Id, active: bool) -> f32 {
    if crate::view::reduced_motion(ui.ctx()) {
        return 0.;
    }
    let raw = ui
        .ctx()
        .animate_bool_with_time(id.with("u7-hover"), active, 0.16);
    crate::view::ease_out(raw)
}

fn collection_deal(ui: &egui::Ui, collection: Option<&str>, full: bool) -> Option<(f32, bool)> {
    let start_id = ui.scope_id().with("u7-collection-deal-start");
    let key_id = ui.scope_id().with("u7-collection-deal-key");
    let now = ui.ctx().input(|input| input.time);
    let reduced = crate::view::reduced_motion(ui.ctx());

    if !full {
        ui.ctx().data_mut(|d| {
            d.insert_temp::<String>(key_id, String::new());
            d.insert_temp::<f64>(start_id, now);
        });
        return None;
    }

    let key = collection.unwrap_or("Todos").to_owned();
    let start = ui.ctx().data_mut(|d| {
        let previous = d.get_temp::<String>(key_id);

        if previous.as_deref() != Some(key.as_str()) {
            d.insert_temp(key_id, key);
            d.insert_temp(start_id, now);
            now
        } else {
            d.get_temp::<f64>(start_id).unwrap_or_else(|| {
                d.insert_temp(start_id, now);
                now
            })
        }
    });

    let elapsed = (now - start).max(0.) as f32;

    if !reduced && elapsed < 0.560 {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(16));
    }

    Some((elapsed, reduced))
}

fn deal_progress(elapsed: f32, index: usize, reduced: bool) -> f32 {
    if reduced || elapsed >= 0.560 {
        return 1.;
    }

    let delay = index as f32 * 0.026;
    if elapsed <= delay {
        return 0.;
    }

    let local = ((elapsed - delay) / 0.300).clamp(0., 1.);
    crate::view::ease_out(local)
}

const COLLECTION_PALETTE: [(&str, Rgb); 8] = [
    ("Naranja", [201, 71, 24]),
    ("Cobalto", [42, 110, 166]),
    ("Bosque", [38, 134, 90]),
    ("Ámbar", [158, 118, 34]),
    ("Cian", [31, 123, 163]),
    ("Violeta", [123, 75, 183]),
    ("Carmesí", [184, 50, 79]),
    ("Acero", [92, 111, 130]),
];

const COLLECTION_EMBLEMS: [(&str, &str); 6] = [
    ("custom", "Colección"),
    ("star", "Favoritos"),
    ("gamepad", "Mando"),
    ("bolt", "Rápidos"),
    ("shield", "Co-op"),
    ("layers", "Mazo"),
];

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum LibraryView {
    #[default]
    Games,
    Details,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum CollectionTab {
    #[default]
    All,
    Stores,
    Smart,
    Custom,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum SortMode {
    #[default]
    Recent,
    Hours,
    All,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum InstallFilter {
    #[default]
    Any,
    Installed,
    NotInstalled,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum CompatFilter {
    #[default]
    Any,
    Ready,
    Missing,
    Unknown,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct Filters {
    sort: SortMode,
    min_players: u8,
    install: InstallFilter,
    extra_handler: bool,
    extra_mods: bool,
    extra_offline: bool,
    compat: CompatFilter,
    open: bool,
}

impl Filters {
    fn active_count(&self) -> usize {
        usize::from(self.sort != SortMode::Recent)
            + usize::from(self.min_players > 0)
            + usize::from(self.install != InstallFilter::Any)
            + usize::from(self.extra_handler)
            + usize::from(self.extra_mods)
            + usize::from(self.extra_offline)
            + usize::from(self.compat != CompatFilter::Any)
    }

    fn clear(&mut self) {
        let open = self.open;
        *self = Self {
            open,
            ..Self::default()
        };
    }

    fn matches(
        &self,
        game: &Game,
        state: &State,
        collection: Option<&str>,
        external_installed_only: bool,
    ) -> bool {
        let install = if self.install == InstallFilter::Any && external_installed_only {
            InstallFilter::Installed
        } else {
            self.install
        };
        let installed = game.installed_in(collection);
        match install {
            InstallFilter::Any => {}
            InstallFilter::Installed => {
                if !installed {
                    return false;
                }
            }
            InstallFilter::NotInstalled => {
                if installed {
                    return false;
                }
            }
        }
        let req_players = if self.min_players == 0 {
            1
        } else {
            self.min_players
        };
        if game.max_players < req_players {
            return false;
        }
        if self.extra_handler && !game.has_handler(&state.handlers) {
            return false;
        }
        if self.extra_mods && !game.has_mods(&state.mods) {
            return false;
        }
        if self.extra_offline && !game.supports_offline() {
            return false;
        }
        if self.compat != CompatFilter::Any {
            let status = game
                .compat_report(&state.effective_active_seats(), collection)
                .status
                .filter_key();
            let expected = match self.compat {
                CompatFilter::Ready => "ready",
                CompatFilter::Missing => "missing",
                CompatFilter::Unknown => "unknown",
                CompatFilter::Any => "ready",
            };
            if status != expected {
                return false;
            }
        }
        true
    }
}

#[derive(Clone, Debug)]
struct CustomCollection {
    id: String,
    name: String,
    tag: String,
    accent: Rgb,
    emblem: &'static str,
    game_ids: Vec<&'static str>,
    smart_rule: Option<Filters>,
}

impl CustomCollection {
    fn is_smart(&self) -> bool {
        self.smart_rule.is_some()
    }

    fn matches(&self, game: &Game, state: &State) -> bool {
        if let Some(rule) = &self.smart_rule {
            rule.matches(game, state, None, false)
        } else {
            self.game_ids.contains(&game.id)
        }
    }
}

#[derive(Clone, Debug)]
struct CollectionDraft {
    editing_id: Option<String>,
    smart: bool,
    name: String,
    tag: String,
    accent: Rgb,
    emblem: &'static str,
    chosen: Vec<&'static str>,
    rule: Filters,
    confirm_delete: bool,
}

#[derive(Clone)]
struct Extras {
    collections: Vec<CustomCollection>,
    active_id: Option<String>,
    view: LibraryView,
    col_tab: CollectionTab,
    filters: Filters,
    draft: Option<CollectionDraft>,
    next_seq: usize,
}

impl Default for Extras {
    fn default() -> Self {
        Self {
            collections: default_smart_collections(),
            active_id: None,
            view: LibraryView::Games,
            col_tab: CollectionTab::All,
            filters: Filters::default(),
            draft: None,
            next_seq: 1,
        }
    }
}

fn default_smart_collections() -> Vec<CustomCollection> {
    vec![
        CustomCollection {
            id: "smart-recientes".to_owned(),
            name: "Recientes".to_owned(),
            tag: "REC".to_owned(),
            accent: [201, 71, 24],
            emblem: "bolt",
            game_ids: Vec::new(),
            smart_rule: Some(Filters {
                sort: SortMode::Recent,
                ..Filters::default()
            }),
        },
        CustomCollection {
            id: "smart-mas-horas".to_owned(),
            name: "Más horas".to_owned(),
            tag: "HOR".to_owned(),
            accent: [158, 118, 34],
            emblem: "star",
            game_ids: Vec::new(),
            smart_rule: Some(Filters {
                sort: SortMode::Hours,
                ..Filters::default()
            }),
        },
        CustomCollection {
            id: "smart-sin-instalar".to_owned(),
            name: "Sin instalar".to_owned(),
            tag: "PEND".to_owned(),
            accent: [92, 111, 130],
            emblem: "layers",
            game_ids: Vec::new(),
            smart_rule: Some(Filters {
                install: InstallFilter::NotInstalled,
                ..Filters::default()
            }),
        },
        CustomCollection {
            id: "smart-multijugador".to_owned(),
            name: "Multijugador".to_owned(),
            tag: "COOP".to_owned(),
            accent: [38, 134, 90],
            emblem: "gamepad",
            game_ids: Vec::new(),
            smart_rule: Some(Filters {
                min_players: 2,
                ..Filters::default()
            }),
        },
    ]
}

fn sanitize_tag(raw: &str, fallback_name: &str) -> String {
    let clean: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .take(5)
        .collect();
    if !clean.is_empty() {
        return clean;
    }
    let words: Vec<&str> = fallback_name.split_whitespace().collect();
    if words.len() >= 2 {
        let abbr: String = words
            .iter()
            .filter_map(|w| w.chars().find(|c| c.is_ascii_alphanumeric()))
            .map(|c| c.to_ascii_uppercase())
            .take(4)
            .collect();
        if !abbr.is_empty() {
            return abbr;
        }
    }
    let single: String = fallback_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .take(3)
        .collect();
    if single.is_empty() {
        "COL".to_owned()
    } else {
        single
    }
}

fn filter_and_sort_indices(state: &State, x: &Extras) -> Vec<usize> {
    let active_col = x
        .active_id
        .as_deref()
        .and_then(|id| x.collections.iter().find(|c| c.id == id));
    let query = state.query.trim().to_lowercase();
    let mut ids: Vec<usize> = state
        .games
        .iter()
        .enumerate()
        .filter_map(|(idx, g)| {
            let store_ok = if active_col.is_some() {
                true
            } else {
                state.collection.is_none_or(|s| g.in_collection(s))
            };
            let col_ok = active_col.is_none_or(|c| c.matches(g, state));
            let query_ok = query.is_empty()
                || [g.title, g.genre, g.deck]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&query));
            let ext_installed = active_col.is_none() && state.installed_only;
            let filters_ok = x
                .filters
                .matches(g, state, state.collection, ext_installed);
            (store_ok && col_ok && query_ok && filters_ok).then_some(idx)
        })
        .collect();

    let sort = if x.filters.sort == SortMode::Recent {
        active_col
            .and_then(|c| c.smart_rule.as_ref())
            .map(|r| r.sort)
            .unwrap_or(SortMode::Recent)
    } else {
        x.filters.sort
    };

    match sort {
        SortMode::Recent => {}
        SortMode::Hours => {
            ids.sort_by(|&a, &b| state.games[b].hours.cmp(&state.games[a].hours));
        }
        SortMode::All => {
            ids.sort_by(|&a, &b| {
                let ia = state.games[a].installed_in(state.collection);
                let ib = state.games[b].installed_in(state.collection);
                ib.cmp(&ia)
                    .then_with(|| state.games[b].hours.cmp(&state.games[a].hours))
            });
        }
    }
    ids
}
fn collection_card(
    ui: &mut egui::Ui,
    r: Rect,
    name: &str,
    abbr: &str,
    emblem: &str,
    accent: Rgb,
    count: usize,
    active: bool,
) -> bool {
    let id = ui.scope_id().with(("u7_cart", name));
    let response = ui
        .interact(r, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
    let head = 23.;
    painter.rect_filled(r, 10, rgb(mix([18, 23, 30], accent, 0.13)));
    for step in 0..((r.width() + r.height()) / 7.) as usize {
        let start = r.left() + step as f32 * 7. - r.height() * 0.35;
        let top = Pos2::new(start + r.height() * 0.35, r.top() + head);
        let end = Pos2::new(start, r.bottom() - 2.);
        let clip = Rect::from_min_max(r.min + Vec2::new(1., head), r.max - Vec2::splat(1.));
        painter
            .with_clip_rect(clip.intersect(ui.clip_rect()))
            .line_segment(
                [top, end],
                Stroke::new(0.7, rgb(mix([20, 26, 34], accent, 0.2))),
            );
    }
    let bar = Rect::from_min_max(r.min, Pos2::new(r.right(), r.top() + head));
    painter.rect_filled(
        bar,
        egui::CornerRadius {
            nw: 9,
            ne: 9,
            sw: 0,
            se: 0,
        },
        rgb(accent),
    );
    for i in 0..((r.width() - 38.).max(0.) / 9.) as usize {
        let h = Rect::from_min_size(r.min + Vec2::new(8. + 9. * i as f32, 8.), Vec2::new(4., 6.));
        painter.rect_filled(h, 0, C::from_white_alpha(132));
    }
    let latch = Rect::from_center_size(
        Pos2::new(r.center().x - 9., r.top() + 11.),
        Vec2::new(20., 13.),
    );
    painter.rect_filled(latch, 4, INK);
    painter.rect_filled(
        Rect::from_center_size(latch.center(), Vec2::splat(6.)),
        2,
        rgb(accent),
    );
    let badge = Rect::from_min_size(
        Pos2::new(r.right() - 27., r.top() + 3.),
        Vec2::new(21., 16.),
    );
    painter.rect_filled(badge, 4, C::from_black_alpha(85));
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        count.to_string(),
        FontId::proportional(10.),
        INK,
    );
    painter.text(
        Pos2::new(r.center().x, r.top() + head + 15.),
        Align2::CENTER_CENTER,
        abbr,
        FontId::proportional(10.),
        rgb(mix(accent, [238, 244, 248], 0.35)),
    );
    let icon = Pos2::new(r.center().x, r.center().y + 1.);
    let iconc = rgb(mix(accent, [230, 234, 222], 0.26));
    let pen = Stroke::new(2.5, iconc);
    match emblem {
        "HUB" => {
            for dx in [-7., 7.] {
                painter.rect_stroke(
                    Rect::from_center_size(icon + Vec2::new(dx, -3.), Vec2::new(12., 10.)),
                    3,
                    pen,
                    egui::StrokeKind::Inside,
                );
                painter.line_segment(
                    [icon + Vec2::new(dx - 5., 5.), icon + Vec2::new(dx + 5., 5.)],
                    pen,
                );
            }
        }
        "STM" => {
            painter.circle_stroke(icon + Vec2::new(-5., 4.), 6., pen);
            painter.circle_stroke(icon + Vec2::new(8., -6.), 3., pen);
            painter.line_segment([icon, icon + Vec2::new(6., -5.)], pen);
        }
        "GOG" | "EPC" => {
            painter.add(egui::Shape::line(
                vec![
                    icon + Vec2::new(-12., 9.),
                    icon + Vec2::new(-12., -3.),
                    icon + Vec2::new(0., -9.),
                    icon + Vec2::new(12., -3.),
                    icon + Vec2::new(12., 9.),
                ],
                pen,
            ));
            painter.line_segment([icon - Vec2::new(6., 0.), icon + Vec2::new(6., 0.)], pen);
        }
        "BNET" => {
            painter.circle_stroke(icon - Vec2::new(7., 0.), 6., pen);
            painter.circle_stroke(icon + Vec2::new(7., 0.), 6., pen);
        }
        "star" => {
            let pts: Vec<Pos2> = (0..10)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.;
                    let rad = if i % 2 == 0 { 12. } else { 5. };
                    icon + Vec2::new(a.cos() * rad, a.sin() * rad)
                })
                .collect();
            painter.add(egui::Shape::closed_line(pts, pen));
        }
        "gamepad" => {
            painter.rect_stroke(
                Rect::from_center_size(icon, Vec2::new(26., 13.)),
                6,
                pen,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([icon + Vec2::new(-8., 0.), icon + Vec2::new(-4., 0.)], pen);
            painter.line_segment([icon + Vec2::new(-6., -2.), icon + Vec2::new(-6., 2.)], pen);
            painter.circle_filled(icon + Vec2::new(6., -1.), 1.6, iconc);
            painter.circle_filled(icon + Vec2::new(9., 1.5), 1.6, iconc);
        }
        "bolt" => {
            painter.add(egui::Shape::closed_line(
                vec![
                    icon + Vec2::new(2., -12.),
                    icon + Vec2::new(-8., 2.),
                    icon + Vec2::new(0., 2.),
                    icon + Vec2::new(-2., 12.),
                    icon + Vec2::new(8., -2.),
                    icon + Vec2::new(0., -2.),
                ],
                pen,
            ));
        }
        "shield" => {
            painter.add(egui::Shape::closed_line(
                vec![
                    icon + Vec2::new(0., -12.),
                    icon + Vec2::new(10., -7.),
                    icon + Vec2::new(8., 5.),
                    icon + Vec2::new(0., 12.),
                    icon + Vec2::new(-8., 5.),
                    icon + Vec2::new(-10., -7.),
                ],
                pen,
            ));
        }
        "layers" => {
            for dy in [-6., 0., 6.] {
                painter.line_segment(
                    [icon + Vec2::new(-11., dy), icon + Vec2::new(0., dy - 3.)],
                    pen,
                );
                painter.line_segment(
                    [icon + Vec2::new(0., dy - 3.), icon + Vec2::new(11., dy)],
                    pen,
                );
            }
        }
        _ => {
            painter.rect_stroke(
                Rect::from_center_size(icon, Vec2::new(28., 14.)),
                2,
                pen,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([icon + Vec2::new(-9., 1.), icon + Vec2::new(9., 1.)], pen);
        }
    }
    let y = r.bottom() - 37.;
    painter.text(
        Pos2::new(r.center().x, y),
        Align2::CENTER_CENTER,
        name,
        FontId::proportional(12.5),
        INK,
    );
    painter.text(
        Pos2::new(r.center().x, r.bottom() - 15.),
        Align2::CENTER_CENTER,
        format!("{count} {}", if count == 1 { "juego" } else { "juegos" }),
        FontId::proportional(11.),
        MUTED,
    );
    painter.rect_stroke(
        r,
        10,
        Stroke::new(
            if response.has_focus() || active {
                2.
            } else {
                1.
            },
            if response.has_focus() || active {
                ACCENT
            } else if response.hovered() {
                MUTED
            } else {
                BORDER
            },
        ),
        egui::StrokeKind::Inside,
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::Button,
            true,
            active,
            format!("Colección {name}, {count} juegos"),
        )
    });
    let zip_key = ui.scope_id().with(("u7-pack-state", name));
    let mut zip = ui
        .ctx()
        .data(|d| d.get_temp::<sobres::ZipPack>(zip_key))
        .unwrap_or_default();
    let reduced = crate::view::reduced_motion(ui.ctx());
    let zip_rect = Rect::from_min_size(r.min, Vec2::new(r.width(), head));
    let outcome = zip.show(
        ui,
        name,
        r,
        zip_rect,
        sobres::ZipStyle {
            accent: rgb(accent),
            ..Default::default()
        },
        reduced,
        response.clicked(),
    );
    ui.ctx().data_mut(|d| d.insert_temp(zip_key, zip));
    outcome.opened
}

fn details_table(ui: &mut egui::Ui, state: &mut State, ids: &[usize]) {
    if ids.is_empty() {
        ui.label(
            egui::RichText::new("No hay juegos con el filtro actual.").color(MUTED),
        );
        return;
    }
    let installed = ids
        .iter()
        .filter(|&&i| state.games[i].installed_in(state.collection))
        .count();
    let total_hours: u32 = ids.iter().map(|&i| state.games[i].hours).sum();
    let max_players = ids
        .iter()
        .map(|&i| state.games[i].max_players)
        .max()
        .unwrap_or(1);
    let with_mods = ids
        .iter()
        .filter(|&&i| state.games[i].has_mods(&state.mods))
        .count();

    ui.horizontal_wrapped(|ui| {
        for (val, label) in [
            (ids.len().to_string(), "juegos"),
            (installed.to_string(), "instalados"),
            (format!("{total_hours} h"), "acumuladas"),
            (format!("{max_players}P"), "máx."),
            (with_mods.to_string(), "con mods"),
        ] {
            egui::Frame::new()
                .fill(BG)
                .stroke(Stroke::new(1., BORDER))
                .corner_radius(6)
                .inner_margin(egui::Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.;
                        ui.label(egui::RichText::new(val).strong().size(11.5).color(INK));
                        ui.label(egui::RichText::new(label).size(11.).color(MUTED));
                    });
                });
        }
    });
    ui.add_space(8.);

    let active_seats = state.effective_active_seats();
    let mut activate = None;
    egui::Frame::new()
        .fill(BG)
        .stroke(Stroke::new(1., BORDER))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("u7-details-table-scroll")
                .show(ui, |ui| {
                    egui::Grid::new("u7-details-table")
                        .num_columns(7)
                        .spacing([14., 8.])
                        .striped(true)
                        .show(ui, |ui| {
                            for h in [
                                "Juego",
                                "Tienda",
                                "Estado",
                                "Compatibilidad",
                                "Horas",
                                "Jugadores",
                                "Acción",
                            ] {
                                ui.label(egui::RichText::new(h).strong().size(11.).color(MUTED));
                            }
                            ui.end_row();
                            for &idx in ids {
                                let g = &state.games[idx];
                                let is_installed = g.installed_in(state.collection);
                                let compat = g.compat_report(&active_seats, state.collection);
                                let (_, compat_fg) = compat_colors(compat.status);
                                ui.label(egui::RichText::new(g.title).strong().size(11.5).color(INK));
                                ui.label(egui::RichText::new(g.deck).size(11.).color(MUTED));
                                ui.label(
                                    egui::RichText::new(if is_installed {
                                        "Instalado"
                                    } else {
                                        "Disponible"
                                    })
                                    .size(11.)
                                    .color(if is_installed {
                                        C::from_rgb(75, 183, 121)
                                    } else {
                                        MUTED
                                    }),
                                );
                                ui.label(
                                    egui::RichText::new(compat.label())
                                        .size(11.)
                                        .color(compat_fg),
                                )
                                .on_hover_text(&compat.reason);
                                ui.label(
                                    egui::RichText::new(format!("{} h", g.hours))
                                        .size(11.)
                                        .color(INK),
                                );
                                ui.label(
                                    egui::RichText::new(g.max_players_label())
                                        .size(11.)
                                        .color(INK),
                                );
                                if ui.small_button("Al tablero").clicked() {
                                    activate = Some(idx);
                                }
                                ui.end_row();
                            }
                        });
                });
        });

    if let Some(idx) = activate {
        pick(ui, state, idx);
    }
}

fn subtle_tab(ui: &mut egui::Ui, active: bool, label: &str) -> egui::Response {
    let text_color = if active { INK } else { MUTED };
    let fill = if active {
        C::from_rgba_unmultiplied(201, 71, 24, 34)
    } else {
        C::TRANSPARENT
    };
    let stroke = if active {
        Stroke::new(1., C::from_rgba_unmultiplied(201, 71, 24, 110))
    } else {
        Stroke::NONE
    };
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(11.).color(text_color))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(5)
            .min_size(Vec2::new(0., 21.)),
    )
}

fn filter_drawer(ui: &mut egui::Ui, state: &mut State, x: &mut Extras) {
    if !x.filters.open {
        return;
    }

    ui.add_space(6.);
    egui::Frame::new()
        .fill(BG)
        .stroke(Stroke::new(1., BORDER))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            filter_rule_controls(ui, &mut x.filters, Some(&mut state.installed_only));
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Guardar como dinámica").clicked() {
                    x.draft = Some(CollectionDraft {
                        editing_id: None,
                        smart: true,
                        name: String::new(),
                        tag: String::new(),
                        accent: COLLECTION_PALETTE[2].1,
                        emblem: "bolt",
                        chosen: Vec::new(),
                        rule: Filters {
                            open: false,
                            ..x.filters.clone()
                        },
                        confirm_delete: false,
                    });
                }
                if ui.small_button("Limpiar filtros").clicked() {
                    x.filters.clear();
                    state.installed_only = false;
                }
            });
        });
}

fn filter_rule_controls(
    ui: &mut egui::Ui,
    f: &mut Filters,
    mut external_installed_only: Option<&mut bool>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new("Orden:").size(11.).color(MUTED));
        for (mode, label) in [
            (SortMode::Recent, "Recientes"),
            (SortMode::Hours, "Más horas"),
            (SortMode::All, "Todos"),
        ] {
            if ui.selectable_label(f.sort == mode, label).clicked() {
                f.sort = mode;
            }
        }
        ui.separator();
        ui.label(egui::RichText::new("Estado:").size(11.).color(MUTED));
        let eff_install = if f.install == InstallFilter::Any
            && external_installed_only.as_deref().copied().unwrap_or(false)
        {
            InstallFilter::Installed
        } else {
            f.install
        };
        for (mode, label) in [
            (InstallFilter::Any, "Todos"),
            (InstallFilter::Installed, "Instalados"),
            (InstallFilter::NotInstalled, "Sin instalar"),
        ] {
            if ui.selectable_label(eff_install == mode, label).clicked() {
                f.install = mode;
                if let Some(ext) = external_installed_only.as_deref_mut() {
                    *ext = mode == InstallFilter::Installed;
                }
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new("Jugadores:").size(11.).color(MUTED));
        if ui
            .selectable_label(f.min_players == 0, "Cualquiera")
            .clicked()
        {
            f.min_players = 0;
        }
        for n in 1u8..=8 {
            let label = if n == 1 {
                "1P".to_owned()
            } else {
                format!("{n}P")
            };
            if ui.selectable_label(f.min_players == n, label).clicked() {
                f.min_players = n;
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new("Extras:").size(11.).color(MUTED));
        ui.toggle_value(&mut f.extra_handler, "Con handler");
        ui.toggle_value(&mut f.extra_mods, "Con mods");
        ui.toggle_value(&mut f.extra_offline, "Sin conexión");
        ui.separator();
        ui.label(
            egui::RichText::new("Compatibilidad:")
                .size(11.)
                .color(MUTED),
        );
        for (mode, label) in [
            (CompatFilter::Any, "Cualquiera"),
            (CompatFilter::Ready, "Jugable ahora"),
            (CompatFilter::Missing, "Falta algo"),
            (CompatFilter::Unknown, "Sin verificar"),
        ] {
            if ui.selectable_label(f.compat == mode, label).clicked() {
                f.compat = mode;
            }
        }
    });
}

fn open_edit_draft(col: &CustomCollection) -> CollectionDraft {
    CollectionDraft {
        editing_id: Some(col.id.clone()),
        smart: col.is_smart(),
        name: col.name.clone(),
        tag: col.tag.clone(),
        accent: col.accent,
        emblem: col.emblem,
        chosen: col.game_ids.clone(),
        rule: col.smart_rule.clone().unwrap_or_default(),
        confirm_delete: false,
    }
}

fn collections(ui: &mut egui::Ui, state: &mut State, x: &mut Extras) {
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new("Colecciones").size(13.5).color(INK).strong());
        ui.add_space(4.);
        for (tab, label) in [
            (CollectionTab::All, "Todas"),
            (CollectionTab::Stores, "Tiendas"),
            (CollectionTab::Smart, "Dinámicas"),
            (CollectionTab::Custom, "Propias"),
        ] {
            if subtle_tab(ui, x.col_tab == tab, label).clicked() {
                x.col_tab = tab;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new("+ Nueva colección")
                            .size(11.5)
                            .strong()
                            .color(INK),
                    )
                    .fill(C::from_rgb(22, 27, 34))
                    .stroke(Stroke::new(1., BORDER))
                    .corner_radius(7)
                    .min_size(Vec2::new(0., 28.)),
                )
                .clicked()
            {
                x.draft = Some(CollectionDraft {
                    editing_id: None,
                    smart: false,
                    name: String::new(),
                    tag: String::new(),
                    accent: COLLECTION_PALETTE[0].1,
                    emblem: "custom",
                    chosen: Vec::new(),
                    rule: Filters::default(),
                    confirm_delete: false,
                });
            }
            if let Some(active) = x
                .active_id
                .as_deref()
                .and_then(|id| x.collections.iter().find(|c| c.id == id))
            {
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("Editar colección")
                                .size(11.5)
                                .color(MUTED),
                        )
                        .fill(C::from_rgb(22, 27, 34))
                        .stroke(Stroke::new(1., BORDER))
                        .corner_radius(7)
                        .min_size(Vec2::new(0., 28.)),
                    )
                    .clicked()
                {
                    x.draft = Some(open_edit_draft(active));
                }
            }
        });
    });
    ui.add_space(8.);

    enum CardEntry {
        Store(&'static str, &'static str, Rgb, usize),
        Extra(usize),
    }

    let mut entries = Vec::new();
    if matches!(x.col_tab, CollectionTab::All | CollectionTab::Stores) {
        for &(name, abbr, color) in &DECKS {
            let n = state.games.iter().filter(|g| g.in_collection(name)).count();
            entries.push(CardEntry::Store(name, abbr, color, n));
        }
    }
    for (idx, col) in x.collections.iter().enumerate() {
        let include = match x.col_tab {
            CollectionTab::All => true,
            CollectionTab::Stores => false,
            CollectionTab::Smart => col.is_smart(),
            CollectionTab::Custom => !col.is_smart(),
        };
        if include {
            entries.push(CardEntry::Extra(idx));
        }
    }

    if entries.is_empty() {
        ui.label(
            egui::RichText::new("No hay colecciones en esta pestaña todavía.").color(MUTED),
        );
        return;
    }

    let width = ui.available_width();
    let cols = if width >= 960. {
        6
    } else if width >= 720. {
        4
    } else if width >= 430. {
        3
    } else if width >= 225. {
        2
    } else {
        1
    };
    let gap = if width >= 960. { 14. } else { 10. };
    let w = ((width - gap * (cols - 1) as f32) / cols as f32).max(1.);
    let total = entries.len();
    for start in (0..total).step_by(cols) {
        let h = if width >= 720. {
            (w * 1.50).clamp(205., 262.)
        } else {
            (w * 0.92).clamp(116., 150.)
        };
        let (row, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
        for idx in start..(start + cols).min(total) {
            let r = Rect::from_min_size(
                row.min + Vec2::new((idx - start) as f32 * (w + gap), 0.),
                Vec2::new(w, h),
            );
            match &entries[idx] {
                CardEntry::Store(name, abbr, color, n) => {
                    if collection_card(
                        ui,
                        r,
                        name,
                        abbr,
                        abbr,
                        *color,
                        *n,
                        x.active_id.is_none() && state.collection == Some(*name),
                    ) {
                        x.active_id = None;
                        state.collection = Some(name);
                        state.query.clear();
                    }
                }
                CardEntry::Extra(extra_idx) => {
                    let col = &x.collections[*extra_idx];
                    let count = state.games.iter().filter(|g| col.matches(g, state)).count();
                    let active = x.active_id.as_deref() == Some(col.id.as_str());
                    if collection_card(
                        ui,
                        r,
                        &col.name,
                        &col.tag,
                        col.emblem,
                        col.accent,
                        count,
                        active,
                    ) {
                        x.active_id = Some(col.id.clone());
                        state.collection = None;
                        state.query.clear();
                    }
                }
            }
        }
        ui.add_space(if width >= 720. { 18. } else { 8. });
    }
}

fn editor(ui: &egui::Ui, state: &mut State, x: &mut Extras) {
    let Some(mut draft) = x.draft.take() else {
        return;
    };
    let is_editing = draft.editing_id.is_some();
    let title = if is_editing {
        "Editar colección"
    } else {
        "Nueva colección"
    };
    let mut open = true;
    let mut saved = false;
    let mut deleted = false;

    egui::Window::new(title)
        .id(Id::unique("tessel_u7_collection_editor"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show(ui.ctx(), |ui| {
            if !is_editing {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut draft.smart, false, "Manual");
                    ui.selectable_value(&mut draft.smart, true, "Dinámica (smart-*)");
                });
                ui.add_space(4.);
            }
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label("Nombre");
                    ui.add(
                        egui::TextEdit::singleline(&mut draft.name)
                            .char_limit(48)
                            .desired_width(180.),
                    );
                });
                ui.vertical(|ui| {
                    ui.label("Tag (5)");
                    ui.add(
                        egui::TextEdit::singleline(&mut draft.tag)
                            .char_limit(5)
                            .desired_width(64.),
                    );
                });
            });
            ui.add_space(4.);
            ui.label(egui::RichText::new("Color").size(11.).color(MUTED));
            ui.horizontal_wrapped(|ui| {
                for &(label, color) in &COLLECTION_PALETTE {
                    let selected = draft.accent == color;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::splat(20.), Sense::click());
                    ui.painter().rect_filled(rect, 4, rgb(color));
                    if selected {
                        ui.painter().rect_stroke(
                            rect,
                            4,
                            Stroke::new(2., INK),
                            egui::StrokeKind::Outside,
                        );
                    }
                    if resp.on_hover_text(label).clicked() {
                        draft.accent = color;
                    }
                }
            });
            ui.add_space(4.);
            ui.label(egui::RichText::new("Emblema").size(11.).color(MUTED));
            ui.horizontal_wrapped(|ui| {
                for &(id, label) in &COLLECTION_EMBLEMS {
                    if ui.selectable_label(draft.emblem == id, label).clicked() {
                        draft.emblem = id;
                    }
                }
            });
            ui.add_space(6.);

            if draft.smart {
                ui.label(
                    egui::RichText::new("Regla dinámica (smart-*)")
                        .size(11.)
                        .color(MUTED),
                );
                filter_rule_controls(ui, &mut draft.rule, None);
            } else {
                ui.label(
                    egui::RichText::new("Juegos incluidos")
                        .size(11.)
                        .color(MUTED),
                );
                egui::ScrollArea::vertical()
                    .max_height(180.)
                    .show(ui, |ui| {
                        for game in &state.games {
                            let mut on = draft.chosen.contains(&game.id);
                            if ui.checkbox(&mut on, game.title).changed() {
                                if on {
                                    draft.chosen.push(game.id);
                                } else {
                                    draft.chosen.retain(|id| *id != game.id);
                                }
                            }
                        }
                    });
            }

            ui.label(
                egui::RichText::new("Solo se guarda durante esta vista previa.")
                    .small()
                    .color(MUTED),
            );
            ui.add_space(6.);

            let clean_name = draft.name.trim();
            let collides_store = DECKS
                .iter()
                .any(|(base, ..)| base.eq_ignore_ascii_case(clean_name));
            let collides_other = x.collections.iter().any(|c| {
                c.name.eq_ignore_ascii_case(clean_name)
                    && draft.editing_id.as_deref() != Some(c.id.as_str())
            });
            let allowed = !clean_name.is_empty() && !collides_store && !collides_other;

            ui.horizontal(|ui| {
                let save_label = if is_editing {
                    "Guardar cambios"
                } else {
                    "Crear colección"
                };
                if ui
                    .add_enabled(allowed, egui::Button::new(save_label))
                    .clicked()
                {
                    let tag = sanitize_tag(&draft.tag, clean_name);
                    if let Some(editing_id) = &draft.editing_id {
                        if let Some(existing) =
                            x.collections.iter_mut().find(|c| &c.id == editing_id)
                        {
                            existing.name = clean_name.to_owned();
                            existing.tag = tag;
                            existing.accent = draft.accent;
                            existing.emblem = draft.emblem;
                            if draft.smart {
                                existing.smart_rule = Some(Filters {
                                    open: false,
                                    ..draft.rule.clone()
                                });
                            } else {
                                existing.game_ids = draft.chosen.clone();
                            }
                        }
                    } else {
                        let prefix = if draft.smart { "smart" } else { "custom" };
                        let id = format!("{prefix}-{}", x.next_seq);
                        x.next_seq += 1;
                        x.collections.push(CustomCollection {
                            id: id.clone(),
                            name: clean_name.to_owned(),
                            tag,
                            accent: draft.accent,
                            emblem: draft.emblem,
                            game_ids: if draft.smart {
                                Vec::new()
                            } else {
                                draft.chosen.clone()
                            },
                            smart_rule: draft.smart.then(|| Filters {
                                open: false,
                                ..draft.rule.clone()
                            }),
                        });
                        x.active_id = Some(id);
                        state.collection = None;
                    }
                    saved = true;
                }

                if is_editing {
                    let del_label = if draft.confirm_delete {
                        "Confirmar borrado"
                    } else {
                        "Eliminar"
                    };
                    if ui.button(del_label).clicked() {
                        if draft.confirm_delete {
                            if let Some(editing_id) = &draft.editing_id {
                                x.collections.retain(|c| &c.id != editing_id);
                                if x.active_id.as_deref() == Some(editing_id.as_str()) {
                                    x.active_id = None;
                                }
                            }
                            deleted = true;
                        } else {
                            draft.confirm_delete = true;
                        }
                    }
                }
            });
        });

    if open && !saved && !deleted {
        x.draft = Some(draft);
    }
}

pub(crate) fn is_filters_open(ctx: &egui::Context) -> bool {
    let key = Id::unique("tessel_u7_library_extras");
    ctx.data(|d| d.get_temp::<Extras>(key))
        .is_some_and(|x| x.filters.open)
}

pub(crate) fn toggle_filters_open(ctx: &egui::Context) {
    let key = Id::unique("tessel_u7_library_extras");
    let mut x = ctx.data(|d| d.get_temp::<Extras>(key)).unwrap_or_default();
    x.filters.open = !x.filters.open;
    ctx.data_mut(|d| d.insert_temp(key, x));
}

pub(crate) fn is_details_view(ctx: &egui::Context) -> bool {
    let key = Id::unique("tessel_u7_library_extras");
    ctx.data(|d| d.get_temp::<Extras>(key))
        .is_some_and(|x| x.view == LibraryView::Details)
}

pub(crate) fn set_details_view(ctx: &egui::Context, details: bool) {
    let key = Id::unique("tessel_u7_library_extras");
    let mut x = ctx.data(|d| d.get_temp::<Extras>(key)).unwrap_or_default();
    x.view = if details {
        LibraryView::Details
    } else {
        LibraryView::Games
    };
    ctx.data_mut(|d| d.insert_temp(key, x));
}

fn update_extras(ctx: &egui::Context, change: impl FnOnce(&mut Extras)) {
    let key = Id::unique("tessel_u7_library_extras");
    let mut x = ctx.data(|d| d.get_temp::<Extras>(key)).unwrap_or_default();
    change(&mut x);
    ctx.data_mut(|d| d.insert_temp(key, x));
}

/// Traslada «Solo instalados» de la cabecera al filtro de instalación avanzado.
pub(crate) fn set_installed_filter(ctx: &egui::Context, installed_only: bool) {
    update_extras(ctx, |x| {
        x.filters.install = if installed_only {
            InstallFilter::Installed
        } else {
            InstallFilter::Any
        };
    });
}

/// Elige una tienda (o todas) y desactiva la colección propia que estuviera activa.
pub(crate) fn select_storefront(
    ctx: &egui::Context,
    state: &mut State,
    collection: Option<&'static str>,
) {
    state.collection = collection;
    update_extras(ctx, |x| x.active_id = None);
}

/// Limpia los filtros y la colección activa sin borrar las colecciones guardadas.
pub(crate) fn reset_transient_filters(ctx: &egui::Context) {
    update_extras(ctx, |x| {
        x.filters.clear();
        x.active_id = None;
    });
}

/// Body below the shell's search / modes / filters header.
pub fn library(ui: &mut egui::Ui, state: &mut State) {
    drag::begin_frame(ui.ctx());
    let key = Id::unique("tessel_u7_library_extras");
    let mut x = ui
        .ctx()
        .data(|d| d.get_temp::<Extras>(key))
        .unwrap_or_default();
    let active_name = x
        .active_id
        .as_deref()
        .and_then(|id| x.collections.iter().find(|c| c.id == id))
        .map(|c| c.name.as_str());
    let crumb = active_name.or(state.collection).unwrap_or("Todas").to_owned();
    ui.horizontal_wrapped(|ui| {
        let home = egui::RichText::new("Bibliotecas")
            .size(11.)
            .strong()
            .color(ACCENT);
        if ui.add(egui::Button::new(home).frame(false)).clicked() {
            state.collection = None;
            x.active_id = None;
            state.query.clear();
            state.installed_only = false;
            x.filters.clear();
        }
        ui.label(egui::RichText::new("/").size(11.).color(MUTED));
        ui.label(egui::RichText::new(crumb).size(11.).color(INK));
    });
    ui.label(
        egui::RichText::new("Bibliotecas")
            .size(20.)
            .strong()
            .color(INK),
    );
    ui.label(
        egui::RichText::new("Abre una colección o continúa tu última partida.")
            .size(12.)
            .color(MUTED),
    );
    let ids = filter_and_sort_indices(state, &x);
    filter_drawer(ui, state, &mut x);
    ui.add_space(16.);
    let filtered = state.collection.is_some()
        || !state.query.trim().is_empty()
        || x.active_id.is_some()
        || state.installed_only
        || x.filters.active_count() > 0;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(if filtered { "Juegos" } else { "Recientes" })
                .strong()
                .color(INK),
        );
        if !filtered && ui.available_width() > 168. {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new("Tu última sesión, a un clic")
                        .size(11.)
                        .color(MUTED),
                )
            });
        }
    });
    ui.add_space(6.);
    match x.view {
        LibraryView::Games => shelf(ui, state, &ids, filtered),
        LibraryView::Details => details_table(ui, state, &ids),
    }
    if state.catalog.synthetic_games().next().is_some() {
        let active_seats = state.effective_active_seats();
        ui.add_space(10.);
        egui::Frame::new()
            .fill(BG)
            .stroke(Stroke::new(1., BORDER))
            .corner_radius(8)
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new("Manifiestos .acf de prueba")
                        .strong()
                        .size(11.5)
                        .color(INK),
                );
                ui.add_space(4.);
                for entry in state.catalog.synthetic_games() {
                    let compat = entry.evaluate(&active_seats);
                    let (_, compat_fg) = compat_colors(compat.status);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(&entry.title).strong().size(11.5).color(INK));
                        ui.label(
                            egui::RichText::new(format!(
                                "AppID {} · {}",
                                entry.app_id.as_deref().unwrap_or("—"),
                                entry.install_state.label()
                            ))
                            .size(11.)
                            .color(MUTED),
                        );
                        ui.label(
                            egui::RichText::new(format!("{} ({})", compat.label(), compat.reason))
                                .size(11.)
                                .color(compat_fg),
                        );
                    });
                }
            });
    }
    ui.add_space(if ui.available_width() >= 960. {
        30.
    } else {
        16.
    });
    drag::paint_feedback(ui);
    collections(ui, state, &mut x);
    editor(ui, state, &mut x);
    ui.ctx().data_mut(|d| d.insert_temp(key, x));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_shows_five_and_small_view_wraps_without_forcing_a_wide_canvas() {
        let (cols, w, _) = poster_rects(518., 5, false);
        assert_eq!(cols, 5);
        assert!(w * cols as f32 + 14. <= 518.);
        let (cols, w, _) = poster_rects(307., 5, true);
        assert_eq!(cols, 3);
        assert!(w * cols as f32 + 14. <= 307.);
        assert_eq!(poster_rects(154., 5, true).0, 1);
    }
    #[test]
    fn original_posters_are_distinct_and_deterministic() {
        let sample = |i| {
            (0..12)
                .flat_map(|x| (0..12).map(move |y| (x, y)))
                .map(|(x, y)| pixel(i, (x as f32 + 0.5) / 12., (y as f32 + 0.5) / 12.))
                .collect::<Vec<_>>()
        };
        let actual: std::collections::BTreeSet<_> = (0..5).map(sample).collect();
        assert_eq!(actual.len(), 5);
        assert_eq!(sample(0), sample(0));
    }
    #[test]
    fn rgba_injection_rejects_bad_shapes_and_uses_explicit_bytes_only() {
        let ctx = egui::Context::default();
        let rgba = [32, 44, 55, 255];
        assert!(!set_authorized_cover(&ctx, "a", [0, 1], &[]));
        assert!(!set_authorized_cover(&ctx, "a", [4097, 1], &[]));
        assert!(!set_authorized_cover(&ctx, "a", [2, 2], &rgba));
        assert!(!set_authorized_cover(&ctx, "", [1, 1], &rgba));
        assert!(set_authorized_cover(&ctx, "a", [1, 1], &rgba));
        assert_eq!(
            ctx.data(|d| d
                .get_temp::<egui::TextureHandle>(injected("a"))
                .unwrap()
                .resolution()),
            [1, 1]
        );
    }
}

#[cfg(test)]
mod library_entrypoint {
    use super::*;
    fn frame(ctx: &egui::Context, s: &mut State, events: Vec<egui::Event>) -> Id {
        let mut id = Id::NULL;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(520., 800.))),
            time: Some(ctx.input(|i| i.time) + 0.5),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            id = ui.scope_id();
            library(ui, s)
        });
        out.textures_delta.clear(); // no renderer in input-only tests
        id
    }
    fn click(ctx: &egui::Context, s: &mut State, pos: Pos2) {
        for pressed in [true, false] {
            frame(
                ctx,
                s,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
    }
    #[test]
    fn tap_second_poster_opens_drawer_and_install_state_does_not_change() {
        let ctx = egui::Context::default();
        let mut s = State::default();
        let base = frame(&ctx, &mut s, vec![]);
        let flags = s.games.iter().map(|g| g.installed).collect::<Vec<_>>();
        let pos = ctx
            .read_response(base.with(("u7_game", s.games[1].id)))
            .unwrap()
            .rect
            .center();
        click(&ctx, &mut s, pos);
        assert_eq!(s.selected, 1);
        assert_eq!(
            ctx.data(|d| d.get_temp::<bool>(Id::unique("tessel_u7_session_open"))),
            Some(true)
        );
        assert_eq!(
            flags,
            s.games.iter().map(|g| g.installed).collect::<Vec<_>>()
        );
    }
    #[test]
    fn horizontal_keyboard_focus_and_enter_activate_the_next_poster() {
        let ctx = egui::Context::default();
        let mut s = State::default();
        let base = frame(&ctx, &mut s, vec![]);
        let id0 = base.with(("u7_game", s.games[0].id));
        let id1 = base.with(("u7_game", s.games[1].id));
        ctx.memory_mut(|m| m.request_focus(id0));
        let key = |k, pressed| egui::Event::Key {
            key: k,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&ctx, &mut s, vec![key(egui::Key::ArrowRight, true)]);
        frame(&ctx, &mut s, vec![key(egui::Key::ArrowRight, false)]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(id1));
        frame(&ctx, &mut s, vec![key(egui::Key::Enter, true)]);
        frame(&ctx, &mut s, vec![key(egui::Key::Enter, false)]);
        assert_eq!(s.selected, 1);
    }
    #[test]
    fn steam_cartridge_filters_by_membership_via_real_pointer_events() {
        let ctx = egui::Context::default();
        let mut s = State::default();
        let base = frame(&ctx, &mut s, vec![]);
        let pos = ctx
            .read_response(base.with(("u7_cart", "Steam")))
            .unwrap()
            .rect
            .center();
        click(&ctx, &mut s, pos);
        frame(&ctx, &mut s, vec![]); // finish the tear animation
        assert_eq!(s.collection, Some("Steam"));
        assert_eq!(s.visible_indices().len(), 7);
    }
}

#[cfg(test)]
mod motion_tests {
    use super::*;
    #[test]
    fn deal_staggers_and_stops_on_time() {
        assert_eq!(deal_progress(0.025, 1, false), 0.);
        assert!(deal_progress(0.15, 0, false) > 0.9);
        assert_eq!(deal_progress(0.3, 0, false), 1.);
        assert_eq!(deal_progress(0.56, 18, false), 1.);
        assert_eq!(deal_progress(0., 5, true), 1.);
    }

    #[test]
    fn extended_filters_and_smart_collections_work() {
        let s = State::default();
        let mut x = Extras::default();
        assert_eq!(x.collections.len(), 4);
        assert!(x.collections.iter().all(|c| c.id.starts_with("smart-")));

        x.filters.sort = SortMode::Hours;
        let by_hours = filter_and_sort_indices(&s, &x);
        assert_eq!(s.games[by_hours[0]].title, "Fortnite");

        x.filters.clear();
        x.filters.min_players = 8;
        let eight_p = filter_and_sort_indices(&s, &x);
        assert_eq!(eight_p.len(), 3);

        x.filters.clear();
        x.filters.install = InstallFilter::NotInstalled;
        assert_eq!(filter_and_sort_indices(&s, &x).len(), 2);

        x.filters.clear();
        x.filters.extra_mods = true;
        assert_eq!(filter_and_sort_indices(&s, &x).len(), 4);

        x.filters.clear();
        x.filters.extra_handler = true;
        assert!(filter_and_sort_indices(&s, &x).len() >= 8);

        x.filters.clear();
        x.filters.extra_offline = true;
        assert_eq!(filter_and_sort_indices(&s, &x).len(), 8);

        x.filters.clear();
        x.filters.compat = CompatFilter::Missing;
        // One keyboard player: starcraft-ii & witcher-3 (uninstalled) + circuit-drift
        // (requires gamepad, 0 pads)
        let mut solo = s.clone();
        solo.seats = 1;
        solo.active_seats = crate::model::catalog_bridge::ActiveSeats::new(1, 0, 1, 0, 0);
        assert_eq!(filter_and_sort_indices(&solo, &x).len(), 3);

        x.filters.clear();
        x.active_id = Some("smart-multijugador".to_owned());
        assert_eq!(filter_and_sort_indices(&s, &x).len(), 10);

        assert_eq!(sanitize_tag("", "Noche de Sofá"), "NDS");
        assert_eq!(sanitize_tag("co-op!", "x"), "COOP");
    }

    #[test]
    fn compatibility_filter_agrees_with_the_cards_for_the_active_seats() {
        let mut s = State::default();
        let mut x = Extras::default();
        x.collections.push(CustomCollection {
            id: "smart-listos".to_owned(),
            smart_rule: Some(Filters {
                compat: CompatFilter::Ready,
                ..Filters::default()
            }),
            ..x.collections[0].clone()
        });
        let ready = |s: &State| -> Vec<usize> {
            let seats = s.effective_active_seats();
            (0..s.games.len())
                .filter(|&i| s.games[i].compat_report(&seats, None).status == CompatStatus::Ready)
                .collect()
        };
        for healthy in [false, true] {
            if healthy {
                s.active_seats = crate::model::catalog_bridge::ActiveSeats::all_ready(3, true);
            }
            // P2 desconectado: Split Horizon muestra «Falta algo» y no es jugable.
            assert_eq!(ready(&s).contains(&0), healthy);
            x.active_id = None;
            x.filters.compat = CompatFilter::Ready;
            assert_eq!(filter_and_sort_indices(&s, &x), ready(&s));
            x.filters.compat = CompatFilter::Any;
            x.active_id = Some("smart-listos".to_owned());
            assert_eq!(filter_and_sort_indices(&s, &x), ready(&s));
        }
    }

    fn extras(ctx: &egui::Context) -> Extras {
        ctx.data(|d| d.get_temp(Id::unique("tessel_u7_library_extras")))
            .unwrap_or_default()
    }

    #[test]
    fn header_and_drawer_install_filters_stay_in_sync() {
        let mut d = crate::ui_driver::Driver::new(1280., 800.);
        let shown = |d: &crate::ui_driver::Driver| {
            filter_and_sort_indices(&d.state, &extras(&d.ctx)).len()
        };
        toggle_filters_open(&d.ctx);
        d.click("Instalados");
        assert_eq!((d.state.installed_only, shown(&d)), (true, 10));
        d.click("Filtros");
        d.click("Solo instalados");
        assert_eq!((d.state.installed_only, shown(&d)), (false, 12));
        d.key(egui::Key::Escape);
        d.click("Sin instalar");
        assert_eq!((d.state.installed_only, shown(&d)), (false, 2));
        d.click("Filtros");
        d.click("Solo instalados");
        assert_eq!((d.state.installed_only, shown(&d)), (true, 10));
    }

    #[test]
    fn storefront_and_custom_collection_are_mutually_exclusive() {
        let mut d = crate::ui_driver::Driver::new(1280., 1600.);
        d.state.collection = Some("Steam");
        update_extras(&d.ctx, |x| {
            x.draft = Some(CollectionDraft {
                editing_id: None,
                smart: false,
                name: "Noche".to_owned(),
                chosen: vec!["cyberpunk"],
                ..open_edit_draft(&x.collections[0])
            });
        });
        d.click("Crear colección");
        let id = extras(&d.ctx).active_id.expect("colección activa");
        assert_eq!(d.state.collection, None);
        assert!(d.state.games[6].installed_in(d.state.collection));

        d.click("Filtros");
        d.click("GOG");
        assert_eq!(d.state.collection, Some("GOG"));
        assert_eq!(extras(&d.ctx).active_id, None);

        update_extras(&d.ctx, |x| x.active_id = Some(id.clone()));
        d.click("Filtros");
        d.click("Todos los juegos");
        assert_eq!(d.state.collection, None);
        assert_eq!(extras(&d.ctx).active_id, None);

        update_extras(&d.ctx, |x| x.active_id = Some(id.clone()));
        d.state.section = crate::model::Section::Collections;
        d.click("Steam   ·   7 juegos");
        assert_eq!(d.state.collection, Some("Steam"));
        assert_eq!(extras(&d.ctx).active_id, None);
    }

    #[test]
    fn doctor_reset_clears_advanced_filters_but_keeps_collections() {
        let ctx = egui::Context::default();
        let mut s = State::default();
        update_extras(&ctx, |x| {
            x.filters.min_players = 8;
            x.active_id = Some("smart-sin-instalar".to_owned());
            x.collections.push(CustomCollection {
                id: "custom-1".to_owned(),
                ..x.collections[0].clone()
            });
        });
        crate::routes::reset_defaults(&ctx, &mut s);
        let x = extras(&ctx);
        assert_eq!(filter_and_sort_indices(&s, &x).len(), s.games.len());
        assert_eq!(x.collections.len(), 5);
    }
}
