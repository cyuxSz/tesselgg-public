//! Library of the U7 desktop example. Its procedural posters are original demo art.
//! No service is queried. Licensed artwork must be supplied explicitly as decoded RGBA.
use super::model::{Game, State};
use eframe::egui::{self, Align2, Color32 as C, FontId, Id, Pos2, Rect, Sense, Stroke, Vec2};
use std::collections::BTreeMap;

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
fn card(
    ui: &mut egui::Ui,
    r: Rect,
    game: &Game,
    collection: Option<&str>,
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
        game.last_played,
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
    resp.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::Button,
            true,
            selected,
            format!(
                "{} · {} · {} · {}",
                game.title, deck, data, game.last_played
            ),
        )
    });
    resp.clone().on_hover_text(format!(
        "{}\n{} · {}\nAbrir tablero de sesión",
        game.title, deck, data
    ));
}
fn shelf(ui: &mut egui::Ui, state: &mut State, ids: &[usize], full: bool) {
    if ids.is_empty() {
        ui.label(egui::RichText::new("No se encontraron juegos.").color(MUTED));
        return;
    }
    let width = ui.available_width();
    let (cols, w, h) = poster_rects(width, ids.len(), width < 340.);
    let recent = if full { ids.len() } else { ids.len().min(5) };
    let visible = &ids[..recent];
    let mut activate = None;
    // egui owns directional and Tab focus. Moving it again here skips a card.
    for group in visible.chunks(cols) {
        let (row, _) = ui.allocate_exact_size(Vec2::new(width, h + 14.), Sense::hover());
        let mut paints = Vec::new();
        for (slot, &idx) in group.iter().enumerate() {
            let r = Rect::from_min_size(
                row.min + Vec2::new(7. + slot as f32 * w, 6.),
                Vec2::new(w - 3., h),
            );
            let game = &state.games[idx];
            let id = ui.scope_id().with(("u7_game", game.id));
            let resp = ui
                .interact(r, id, Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                resp.request_focus();
                activate = Some(idx);
            }
            let a = if group.len() > 1 {
                (slot as f32 / (group.len() - 1) as f32 - 0.5) * 0.111
            } else {
                0.
            };
            paints.push((idx, r, a, resp));
        }
        paints.sort_by_key(|(idx, _, _, _)| *idx == state.selected);
        for (idx, r, a, resp) in paints {
            card(
                ui,
                r,
                &state.games[idx],
                state.collection,
                idx == state.selected,
                a,
                &resp,
            );
        }
    }
    if let Some(i) = activate {
        pick(ui, state, i);
    }
}
#[derive(Default, Clone)]
struct Extras {
    names: BTreeMap<String, Vec<&'static str>>,
    active: Option<String>,
    draft: Option<String>,
    chosen: Vec<&'static str>,
}
fn collection_card(
    ui: &mut egui::Ui,
    r: Rect,
    name: &str,
    abbr: &str,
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
    match abbr {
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
    response.clicked()
}
fn collections(ui: &mut egui::Ui, state: &mut State, x: &mut Extras) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Colecciones").color(INK).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("+ Nueva colección").clicked() {
                x.draft = Some(String::new());
                x.chosen.clear();
            }
        });
    });
    ui.add_space(8.);
    let width = ui.available_width();
    let cols = if width >= 430. {
        3
    } else if width >= 225. {
        2
    } else {
        1
    };
    let gap = 10.;
    let w = ((width - gap * (cols - 1) as f32) / cols as f32).max(1.);
    let names = x.names.keys().cloned().collect::<Vec<_>>();
    let total = DECKS.len() + names.len();
    for start in (0..total).step_by(cols) {
        let h = (w * 0.92).clamp(116., 150.);
        let (row, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
        for idx in start..(start + cols).min(total) {
            let r = Rect::from_min_size(
                row.min + Vec2::new((idx - start) as f32 * (w + gap), 0.),
                Vec2::new(w, h),
            );
            if let Some((name, abbr, color)) = DECKS.get(idx) {
                let n = state.games.iter().filter(|g| g.in_collection(name)).count();
                if collection_card(
                    ui,
                    r,
                    name,
                    abbr,
                    *color,
                    n,
                    x.active.is_none() && state.collection == Some(*name),
                ) {
                    x.active = None;
                    state.collection = Some(name);
                    state.query.clear();
                }
            } else {
                let name = &names[idx - DECKS.len()];
                if collection_card(
                    ui,
                    r,
                    name,
                    "USR",
                    [108, 91, 145],
                    x.names[name].len(),
                    x.active.as_deref() == Some(name),
                ) {
                    x.active = Some(name.clone());
                    state.collection = None;
                    state.query.clear();
                }
            }
        }
        ui.add_space(5.);
    }
}
fn editor(ui: &egui::Ui, state: &State, x: &mut Extras) {
    if x.draft.is_none() {
        return;
    }
    let mut open = true;
    let mut saved = false;
    egui::Window::new("Nueva colección")
        .id(Id::unique("tessel_u7_collection_editor"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show(ui.ctx(), |ui| {
            let draft = x.draft.as_mut().unwrap();
            ui.label("Nombre de la colección");
            ui.add(
                egui::TextEdit::singleline(draft)
                    .char_limit(36)
                    .desired_width(215.),
            );
            ui.label(
                egui::RichText::new("Solo se guarda durante esta vista previa.")
                    .small()
                    .color(MUTED),
            );
            egui::ScrollArea::vertical()
                .max_height(195.)
                .show(ui, |ui| {
                    for game in &state.games {
                        let mut on = x.chosen.contains(&game.id);
                        if ui.checkbox(&mut on, game.title).changed() {
                            if on {
                                x.chosen.push(game.id);
                            } else {
                                x.chosen.retain(|id| *id != game.id);
                            }
                        }
                    }
                });
            let name = draft.trim();
            let allowed = !name.is_empty()
                && !DECKS
                    .iter()
                    .any(|(base, ..)| base.eq_ignore_ascii_case(name))
                && !x.names.keys().any(|key| key.eq_ignore_ascii_case(name));
            if ui
                .add_enabled(allowed, egui::Button::new("Crear colección"))
                .clicked()
            {
                x.names.insert(name.to_owned(), x.chosen.clone());
                saved = true;
            }
        });
    if !open || saved {
        x.draft = None;
        x.chosen.clear();
    }
}
/// Body below the shell's search / modes / filters header.
pub fn library(ui: &mut egui::Ui, state: &mut State) {
    let key = Id::unique("tessel_u7_library_extras");
    let mut x = ui
        .ctx()
        .data(|d| d.get_temp::<Extras>(key))
        .unwrap_or_default();
    let collection = x.active.as_deref().or(state.collection);
    let crumb = collection.unwrap_or("Todas").to_owned();
    ui.horizontal(|ui| {
        let home = egui::RichText::new("Bibliotecas")
            .size(11.)
            .strong()
            .color(ACCENT);
        if ui.add(egui::Button::new(home).frame(false)).clicked() {
            state.collection = None;
            x.active = None;
            state.query.clear();
            state.installed_only = false;
        }
        ui.label(egui::RichText::new("/").color(MUTED));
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
    ui.add_space(10.);
    let filtered = state.collection.is_some()
        || !state.query.trim().is_empty()
        || x.active.is_some()
        || state.installed_only;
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
    ui.add_space(8.);
    let ids = state
        .visible_indices()
        .into_iter()
        .filter(|&i| {
            x.active.as_ref().is_none_or(|name| {
                x.names
                    .get(name)
                    .is_some_and(|ids| ids.contains(&state.games[i].id))
            })
        })
        .collect::<Vec<_>>();
    shelf(ui, state, &ids, filtered);
    ui.add_space(18.);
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
        assert_eq!(s.collection, Some("Steam"));
        assert_eq!(s.visible_indices().len(), 7);
    }
}
