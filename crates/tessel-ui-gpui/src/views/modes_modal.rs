#![forbid(unsafe_code)]

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::time::{SystemTime, UNIX_EPOCH};

use gpui_kit::{prelude::FluentBuilder, *};

use super::artwork::{CoverList, line_icon, reserve_covers, vector};
use super::library::LongList;
use super::sections::bezier;
use super::sofa::{self, SofaTarget};
use super::u7_data::{self, GAMES, Game};
use crate::idioma::{Idioma, general, tablero as i18n};
use crate::state::GameCardModel;
use super::{
    color_alpha,
    theme::{ThemePalette as Palette, shape},
};
use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Instant;

// GPUI has no per-element backdrop filter. One translucent grain texture
// breaks up high-contrast edges without reading back the window every frame.
fn scrim_texture() -> Arc<RenderImage> {
    thread_local! {
        static GRAIN: Arc<RenderImage> = {
            let mut seed = 0x61c88647u32;
            let noise = image::RgbaImage::from_fn(1024, 576, |_, _| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let value = (seed >> 27) as u8;
                image::Rgba([value, value, value, 36])
            });
            Arc::new(RenderImage::new([image::Frame::new(noise)]))
        };
    }
    GRAIN.with(Arc::clone)
}

pub(super) const PLAYER_COLORS: [u32; 8] = [
    0xEA754F, 0x6EABED, 0x4CC9A4, 0xD6A654, 0xB097E3, 0xE489A7, 0x81B861, 0x73C9D6,
];
const DICE: &str = r#"<rect x="3" y="3" width="18" height="18" rx="4"/><path d="M8 8h.2M16 8h.2M12 12h.2M8 16h.2M16 16h.2" stroke-width="3"/>"#;
const VOTE: &str = r#"<rect x="3" y="3" width="12" height="16" rx="2"/><path d="M15 7h4q2 0 2 2v10q0 2-2 2h-9M6 11l2 2 4-4"/>"#;
const AGAIN: &str = r#"<path d="M3 3v6h6M3 9a9 9 0 1 1 0 6"/>"#;
const PLAY: &str = r#"<path d="M7 5l12 7-12 7Z"/>"#;
const ROLL_MS: f32 = 940.;
const ANGLES: [(f32, f32); 6] = [
    (0., 0.),
    (90., 0.),
    (0., -90.),
    (0., 90.),
    (-90., 0.),
    (0., 180.),
];

#[derive(Clone, Copy)]
struct Roll {
    start: Instant,
    from: (f32, f32),
    to: (f32, f32),
}

fn sample<const N: usize>(t: f32, keys: &[(f32, [f32; N])]) -> [f32; N] {
    for pair in keys.windows(2) {
        let [(a, x), (b, y)] = [pair[0], pair[1]];
        if t <= b {
            return std::array::from_fn(|i| x[i] + (y[i] - x[i]) * ((t - a) / (b - a)));
        }
    }
    keys[keys.len() - 1].1
}

#[derive(Clone, Copy, Debug)]
struct Pose {
    drop: [f32; 3],
    cube: [f32; 3],
    shadow: [f32; 2],
}
impl Roll {
    fn pose(self, t: f32) -> Pose {
        let (a, b) = self.from;
        let (x, y) = self.to;
        Pose {
            drop: sample(
                bezier(t, 0.22, 0.75, 0.28, 1.),
                &[
                    (0., [-112., 1.15, 1.15]),
                    (0.42, [4., 1.03, 0.96]),
                    (0.58, [-24., 1.03, 1.03]),
                    (0.76, [2., 1.01, 0.98]),
                    (0.89, [-5., 1., 1.]),
                    (1., [0., 1., 1.]),
                ],
            ),
            cube: sample(
                bezier(t, 0.18, 0.82, 0.26, 1.),
                &[
                    (0., [a, b, 0.]),
                    (0.42, [a + (x - a) * 0.52, b + (y - b) * 0.52, -14.]),
                    (0.76, [x + 8., y - 7., 4.]),
                    (0.89, [x - 3., y + 2., -1.5]),
                    (1., [x, y, 0.]),
                ],
            ),
            shadow: sample(
                t,
                &[
                    (0., [0.45, 0.16]),
                    (0.42, [1.12, 0.58]),
                    (0.58, [0.72, 0.28]),
                    (0.76, [1.05, 0.52]),
                    (0.89, [0.95, 0.42]),
                    (1., [1., 0.48]),
                ],
            ),
        }
    }
}

fn rotate([x, y, z]: [f32; 3], [rx, ry, rz]: [f32; 3]) -> [f32; 3] {
    let (s, c) = rz.to_radians().sin_cos();
    let (x, y) = (x * c - y * s, x * s + y * c);
    let (s, c) = ry.to_radians().sin_cos();
    let (x, z) = (x * c + z * s, z * c - x * s);
    let (s, c) = rx.to_radians().sin_cos();
    [x, y * c - z * s, y * s + z * c]
}

// Join the visible rounded faces with their convex outline. This fills
// both the central junction and the small notches on the outer edges.
fn die_bevel_points(mut points: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    points.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut hull = Vec::with_capacity(points.len());
    let mut chain: Vec<(f32, f32)> = Vec::new();
    for _ in 0..2 {
        chain.clear();
        for &(x, y) in &points {
            while chain.len() >= 2 {
                let (ax, ay) = chain[chain.len() - 2];
                let (bx, by) = chain[chain.len() - 1];
                if (bx - ax) * (y - ay) > (by - ay) * (x - ax) {
                    break;
                }
                chain.pop();
            }
            chain.push((x, y));
        }
        hull.extend_from_slice(&chain);
        points.reverse();
    }
    hull
}

#[cfg(test)]
fn die_bevel(points: Vec<(f32, f32)>) -> String {
    let mut path = String::from("M");
    for (x, y) in die_bevel_points(points) {
        let _ = write!(path, "{x:.2} {y:.2} ");
    }
    path.push('Z');
    path
}

fn lerp_rgb(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |shift: u32| -> u32 {
        let ca = ((a >> shift) & 0xff) as f32;
        let cb = ((b >> shift) & 0xff) as f32;
        (ca + (cb - ca) * t).round().clamp(0.0, 255.0) as u32
    };
    (mix(16) << 16) | (mix(8) << 8) | mix(0)
}

struct ProjectedFace {
    face_index: usize,
    normal: [f32; 3],
    outline: Vec<(f32, f32)>,
    highlight: Vec<(f32, f32)>,
    pips: Vec<(Vec<(f32, f32)>, Vec<(f32, f32)>)>,
}

struct DieGeometry {
    bevel: Vec<(f32, f32)>,
    faces: Vec<ProjectedFace>,
}

fn build_die_geometry(pose: Pose) -> DieGeometry {
    let [dy, sx, sy] = pose.drop;
    let mut rim = Vec::with_capacity(96);
    let mut faces = Vec::with_capacity(3);
    let project_point = |[x, y, z]: [f32; 3]| {
        let k = 760. / (760. - z);
        (96. + k * sx * x, 192. + k * (sy * y + dy))
    };
    let orient = |point| rotate(rotate(point, pose.cube), [-16., 18., 0.]);
    for (i, &(rx, ry)) in ANGLES.iter().enumerate() {
        let rotate_face = |u, v| orient(rotate([u, v, 44.], [-rx, -ry, 0.]));
        let normal = rotate_face(0., 0.);
        if normal[2] <= 44. * 44. / 760. {
            continue;
        }
        let project = |x, y| project_point(rotate_face(x, y));
        let mut rounded_rect = |cx: f32, cy: f32, r: f32, d: f32, steps: usize, collect_rim: bool| {
            let mut pts = Vec::with_capacity(4 * (steps + 1));
            for j in 0..4 {
                let (a, b) = [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)][j];
                for k in 0..=steps {
                    let (s, c) = ((j as f32 + k as f32 / steps as f32)
                        * std::f32::consts::FRAC_PI_2)
                        .sin_cos();
                    let pt = project(cx + a * d + c * r, cy + b * d + s * r);
                    if collect_rim {
                        rim.push(pt);
                    }
                    pts.push(pt);
                }
            }
            pts
        };
        let outline = rounded_rect(0., 0., 14., 30., 6, true);
        let highlight = rounded_rect(-6., -7., 10., 18., 4, false);
        let spots: &[usize] = match i {
            0 => &[4],
            1 => &[0, 8],
            2 => &[0, 4, 8],
            3 => &[0, 2, 6, 8],
            4 => &[0, 2, 4, 6, 8],
            _ => &[0, 2, 3, 5, 6, 8],
        };
        let mut pips = Vec::with_capacity(spots.len());
        let pip_r = if i == 0 { 9.5 } else { 6.5 };
        for &spot in spots {
            let px_c = (spot % 3) as f32 * 20. - 20.;
            let py_c = (spot / 3) as f32 * 20. - 20.;
            let body = rounded_rect(px_c, py_c, pip_r, 0., 4, false);
            let spec = rounded_rect(
                px_c - pip_r * 0.22,
                py_c - pip_r * 0.22,
                pip_r * 0.34,
                0.,
                3,
                false,
            );
            pips.push((body, spec));
        }
        faces.push(ProjectedFace {
            face_index: i,
            normal,
            outline,
            highlight,
            pips,
        });
    }
    faces.sort_by(|a, b| a.normal[2].total_cmp(&b.normal[2]));
    DieGeometry {
        bevel: die_bevel_points(rim),
        faces,
    }
}

fn paint_polygon(
    window: &mut Window,
    origin: Point<Pixels>,
    pts: &[(f32, f32)],
    color: Rgba,
) {
    if pts.len() < 3 {
        return;
    }
    let ox = f32::from(origin.x);
    let oy = f32::from(origin.y);
    let mut pb = PathBuilder::fill();
    pb.move_to(point(px(ox + pts[0].0), px(oy + pts[0].1)));
    for &(x, y) in &pts[1..] {
        pb.line_to(point(px(ox + x), px(oy + y)));
    }
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

fn stroke_polygon(
    window: &mut Window,
    origin: Point<Pixels>,
    pts: &[(f32, f32)],
    width: f32,
    color: Rgba,
) {
    if pts.len() < 3 {
        return;
    }
    let ox = f32::from(origin.x);
    let oy = f32::from(origin.y);
    let mut pb = PathBuilder::stroke(px(width));
    pb.move_to(point(px(ox + pts[0].0), px(oy + pts[0].1)));
    for &(x, y) in &pts[1..] {
        pb.line_to(point(px(ox + x), px(oy + y)));
    }
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

fn ellipse_points(cx: f32, cy: f32, rx: f32, ry: f32, segments: usize) -> Vec<(f32, f32)> {
    (0..segments)
        .map(|i| {
            let a = (i as f32 / segments as f32) * std::f32::consts::TAU;
            (cx + a.cos() * rx, cy + a.sin() * ry)
        })
        .collect()
}

fn paint_die_canvas(pose: Pose, bounds: Bounds<Pixels>, window: &mut Window) {
    let origin = bounds.origin;
    let [scale, alpha] = pose.shadow;
    let base_rx = 58.0 * scale;
    let base_ry = 13.0 * scale;
    for (ring_scale, ring_weight) in [(1.0_f32, 0.22_f32), (0.72, 0.34), (0.44, 0.42)] {
        let a = (alpha * ring_weight * 255.0).round().clamp(0.0, 255.0) as u8;
        if a > 0 {
            let pts = ellipse_points(96.0, 246.0, base_rx * ring_scale, base_ry * ring_scale, 28);
            paint_polygon(window, origin, &pts, color_alpha(0x000000, a));
        }
    }

    let geom = build_die_geometry(pose);
    paint_polygon(window, origin, &geom.bevel, rgb(0xe0d0b2));

    for face in &geom.faces {
        let shade = (0.14 * (1. - face.normal[2] / 44.) + face.normal[1] * 0.0025).clamp(0., 0.35);
        let ivory = lerp_rgb(0xf4ebd7, 0xd4c19e, shade * 2.5);
        paint_polygon(window, origin, &face.outline, rgb(ivory));
        let spec_alpha = ((0.38 - shade * 1.1).clamp(0.0, 0.38) * 255.0).round() as u8;
        if spec_alpha > 4 {
            paint_polygon(window, origin, &face.highlight, color_alpha(0xfffdf7, spec_alpha));
        }
        stroke_polygon(window, origin, &face.outline, 1.0, rgb(0xc9b99b));

        let (pip_color, spec_color) = if face.face_index == 0 {
            (rgb(0xc33b19), color_alpha(0xffa485, 130))
        } else {
            (rgb(0x231e1a), color_alpha(0x635951, 110))
        };
        for (pip_body, pip_spec) in &face.pips {
            paint_polygon(window, origin, pip_body, pip_color);
            paint_polygon(window, origin, pip_spec, spec_color);
        }
    }
}

// Pintado directo en GPU por frame (sin rasterización SVG asíncrona): garantiza 60+ FPS reales
// durante la tirada de 940 ms con rotación 3D proyectada, caras cambiando, rebote y sombra.
fn projected_die(pose: Pose) -> Div {
    div()
        .w(px(192.))
        .h(px(282.))
        .flex_shrink_0()
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| paint_die_canvas(pose, bounds, window),
            )
            .size_full(),
        )
}

#[cfg(test)]
fn die_svg(pose: Pose) -> String {
    let [dy, sx, sy] = pose.drop;
    let [scale, alpha] = pose.shadow;
    let mut svg = format!(
        r##"<defs>
    <radialGradient id="ivory" cx="28%" cy="24%" r="105%"><stop stop-color="#fffdf7"/><stop offset=".54" stop-color="#f4ebd7"/><stop offset="1" stop-color="#dfd1b4"/></radialGradient>
    <radialGradient id="pip" cx="36%" cy="34%"><stop stop-color="#3b352f"/><stop offset=".78" stop-color="#1b1714"/></radialGradient>
    <radialGradient id="ace" cx="35%" cy="32%"><stop stop-color="#d85832"/><stop offset=".82" stop-color="#9e2912"/></radialGradient>
    <radialGradient id="shade"><stop stop-opacity=".94"/><stop offset=".56" stop-opacity=".38"/><stop offset="1" stop-opacity="0"/></radialGradient>
    </defs><ellipse cx="96" cy="246" rx="{}" ry="{}" opacity="{alpha}" fill="url(#shade)"/>"##,
        58. * scale,
        13. * scale
    );
    let mut rim = Vec::with_capacity(96);
    let mut faces = String::new();
    let project_point = |[x, y, z]: [f32; 3]| {
        let k = 760. / (760. - z);
        (96. + k * sx * x, 192. + k * (sy * y + dy))
    };
    let orient = |point| rotate(rotate(point, pose.cube), [-16., 18., 0.]);
    for (i, &(rx, ry)) in ANGLES.iter().enumerate() {
        let rotate_face = |u, v| orient(rotate([u, v, 44.], [-rx, -ry, 0.]));
        let normal = rotate_face(0., 0.);
        if normal[2] <= 44. * 44. / 760. {
            continue;
        }
        let project = |x, y| project_point(rotate_face(x, y));
        let mut outline = |cx: f32, cy: f32, r: f32, d: f32| {
            let mut path = String::new();
            for j in 0..4 {
                let (a, b) = [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)][j];
                for k in 0..=7 {
                    let (s, c) =
                        ((j as f32 + k as f32 / 7.) * std::f32::consts::FRAC_PI_2).sin_cos();
                    let (x, y) = project(cx + a * d + c * r, cy + b * d + s * r);
                    if d > 0. {
                        rim.push((x, y));
                    }
                    let op = if j == 0 && k == 0 { 'M' } else { 'L' };
                    let _ = write!(path, "{op}{x:.2} {y:.2}");
                }
            }
            path.push('Z');
            path
        };
        let face = outline(0., 0., 14., 30.);
        let _ = write!(
            faces,
            r##"<path d="{}" stroke="#c9b99b" stroke-width=".7" fill="url(#ivory)"/>"##,
            face
        );
        let shade = (0.11 * (1. - normal[2] / 44.) + normal[1] * 0.002).max(0.);
        let _ = write!(
            faces,
            r##"<path d="{}" fill="#704a2b" opacity="{shade:.3}"/>"##,
            face
        );
        let spots: &[usize] = match i {
            0 => &[4],
            1 => &[0, 8],
            2 => &[0, 4, 8],
            3 => &[0, 2, 6, 8],
            4 => &[0, 2, 4, 6, 8],
            _ => &[0, 2, 3, 5, 6, 8],
        };
        for &spot in spots {
            let path = outline(
                (spot % 3) as f32 * 20. - 20.,
                (spot / 3) as f32 * 20. - 20.,
                if i == 0 { 9.5 } else { 6.5 },
                0.,
            );
            let fill = if i == 0 { "ace" } else { "pip" };
            let _ = write!(faces, r#"<path d="{path}" fill="url(#{fill})"/>"#);
        }
    }
    let _ = write!(
        svg,
        r##"<path d="{}" fill="#e0d0b2"/>{faces}"##,
        die_bevel(rim)
    );
    svg
}

// Same 240 × 300 prints as catalog.js. The clip is in the SVG itself because
// GPUI's rectangular content mask alone does not round bitmap corners.
fn print_body(game: &Game) -> String {
    let source = match game.id {
        "split-fiction" => include_str!("prints/horizon.svg"),
        "valheim" => include_str!("prints/peaks.svg"),
        "deadlock" => include_str!("prints/sigil.svg"),
        "fortnite" => include_str!("prints/arena.svg"),
        "minecraft-local" => include_str!("prints/blocks.svg"),
        _ => "",
    };
    if let Some((_, art)) = source.split_once('>') {
        return art.trim_end().trim_end_matches("</svg>").to_owned();
    }
    let mut svg = String::new();
    let ridge = |base: f32, color: &str| {
        let mut path = format!(r#"<path fill="{color}" d="M0 300"#);
        for i in 0..18 {
            let f = i as f32;
            let y = base - (25. * (f * 0.58).sin() + 19. * (f * 1.37 + base).sin()).round();
            let _ = write!(path, "L{} {y}", i * 15);
        }
        path.push_str("V300Z\"/>");
        path
    };
    match game.id {
        "street-racer"=>{
            svg.push_str(r##"<path fill="#dc6331" d="M0 0H240V300H0Z"/><circle fill="#ffda89" cx="72" cy="84" r="55"/>"##);
            svg+=&ridge(151.,"#763640");
            svg.push_str(r##"<path fill="#111e2b" d="M0 165H240V300H0Z"/><path fill="#ffebc5" d="M100 165L0 224V240ZM130 165L240 231V250ZM114 174L94 260H111Z"/>
            <path fill="#35aaad" d="M49 226L86 213L110 188H175L190 209L213 224V248H48Z"/>
            <g fill="#111e2b"><path d="M103 211L116 193H165L179 211ZM44 234H221V243H44Z"/><circle cx="78" cy="246" r="16"/><circle cx="187" cy="246" r="16"/></g>
            <path fill="#ffebc5" d="M55 222H90V229H55ZM170 222H204V229H170Z"/>"##);
        }
        "deep-rock"=>{
            svg.push_str(r##"<path fill="#d46530" d="M0 0H240V300H0Z"/>"##);
            for i in 0..44 {
                let r=if i%7==0 {1.2} else {0.55};
                let _=write!(svg,r##"<circle cx="{}" cy="{}" r="{r}" fill="#ffebc5"/>"##,i*89%239,i*53%170);
            }
            svg.push_str(r##"<circle fill="#ffac3d" cx="120" cy="146" r="95"/>"##);
            for i in 0..13 {let _=write!(svg,r##"<path fill="#111e2b" d="M{} 0v{}l15 23 9 -90V0Z"/>"##,i*20,38+i*47%82);}
            svg+=&ridge(220.,"#883630");
            for i in 0..6 {
                let x=23+i*37;let y=122+i*47%64;
                let _=write!(svg,r##"<path fill="#157c77" d="M{x} {y}l16 21 -5 102 -29 -8 4 -91Z"/><path fill="#97ebc7" d="M{x} {y}l16 21 -14 55 -3 -45 -13 -7Z"/>"##);
            }
            svg+=&ridge(270.,"#111e2b");
        }
        "overcooked-2"=>{
            svg.push_str(r##"<path fill="#27736e" d="M0 0H240V300H0Z"/>"##);
            for i in 0..10 {let _=write!(svg,r##"<path fill="#33817e" d="M{} 0l-175 300h16L{} 0Z"/>"##,i*40,i*40+16);}
            for (r,c) in [(98,"ffebc5"),(87,"b9b296"),(80,"f5dcb1"),(69,"db6e28"),(60,"ffba50")] {
                let _=write!(svg,r##"<circle fill="#{c}" cx="120" cy="161" r="{r}"/>"##);
            }
            for i in 0..8 {let (y,x)=(i as f32*0.785).sin_cos();let _=write!(svg,r##"<circle fill="#b7462b" cx="{}" cy="{}" r="12"/>"##,120.+42.*x,161.+42.*y);}
            svg.push_str(r##"<path fill="#277354" d="M80 162Q129 125 119 163Q139 112 158 145L122 170L145 195Q92 194 119 170Z"/>"##);
        }
        "cyberpunk-2077"=>{
            svg.push_str(r##"<path fill="#512855" d="M0 0H240V300H0Z"/><circle fill="#fb745a" cx="160" cy="105" r="66"/>"##);
            for i in 0..13 {let _=write!(svg,r##"<path fill="#512855" d="M60 {}h170v3H60Z"/>"##,100+i*6);}
            for i in 0..12 {
                let y=125+(53.*(i as f32*0.83).sin()).round() as i32;
                let _=write!(svg,r##"<path fill="#111e2b" d="M{} 250V{y}h7v-19h3v19h13V250Z"/>"##,i*21);
                for j in 0..6 {let _=write!(svg,r##"<path fill="#{}" d="M{} {}h11v2h-11Z"/>"##,if i%2==1 {"f7806b"} else {"38aebe"},i*21+4,y+j*8+5);}
            }
            svg.push_str(r##"<path fill="#111e2b" d="M0 200H240V300H0Z"/>"##);
            for i in 0..10 {let _=write!(svg,r##"<path fill="#388397" d="M120 200L{} 300h4Z"/>"##,i*54-115);}
            for i in 0..7 {let _=write!(svg,r##"<path fill="#388397" d="M0 {}h240v1H0Z"/>"##,204+i*i*2);}
        }
        _=>svg.push_str(r##"<path fill="#461d2c" d="M0 0H240V300H0Z"/><circle fill="#a02c22" cx="120" cy="140" r="95"/>
            <path fill="#111e2b" d="M0 56L87 117L120 55L153 117L240 56L172 192L120 246L68 192Z"/>
            <path fill="#e06434" d="M25 70L92 129L120 82L147 129L215 70L165 151L120 113L75 151Z"/>
            <path fill="#ffebc5" d="M67 147L110 162L89 168ZM173 147L130 162L151 168ZM120 144L137 196L120 231L103 196Z"/>"##)
    }
    for i in 0..48 {
        let _ = write!(
            svg,
            r##"<path opacity=".12" fill="#111e2b" d="M0 {}h240v1H0Z"/>"##,
            i * 6
        );
    }
    svg
}

const MODAL_WIDTH: f32 = 820.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DecisionMode {
    #[default]
    Surprise,
    Vote,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VotePhase {
    Voting,
    Tie,
    Winner,
    TieBreakerWinner,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameSelection {
    pub game_id: String,
    pub players: u8,
}

/// Juego que puede salir en el dado o la votación.
#[derive(Clone, Debug, PartialEq)]
pub struct ModeGame {
    pub id: String,
    pub title: String,
    pub store_label: &'static str,
    pub store_color: u32,
    pub installed: bool,
    /// `None` si no está verificado.
    pub max_players: Option<u8>,
    pub players_label: &'static str,
    pub hours: String,
    multiplayer: Option<bool>,
    hours_played: Option<f32>,
    sample_players_label: Option<&'static str>,
    sample: bool,
}

impl ModeGame {
    fn display_players_label(&self, idioma: Idioma) -> &'static str {
        if let Some(label) = self.sample_players_label {
            label
        } else {
            match self.multiplayer {
                Some(true) => general::MULTIJUGADOR.get(idioma),
                Some(false) => "1P",
                None => general::SIN_VERIFICAR.get(idioma),
            }
        }
    }

    fn display_hours(&self, idioma: Idioma) -> String {
        match self.hours_played {
            Some(hours) => crate::state::tiempo_jugado(hours),
            None => general::SIN_REGISTRO.get(idioma).to_owned(),
        }
    }
}

impl From<&GameCardModel> for ModeGame {
    fn from(game: &GameCardModel) -> Self {
        let idioma = crate::idioma::actual();
        Self {
            id: game.canonical_id.clone(),
            title: game.title.clone(),
            store_label: game.source.label(),
            store_color: GAMES
                .iter()
                .find(|sample| u7_data::game_source_for_store(sample.store) == game.source)
                .map_or(0x5C6F82, |sample| sample.store_color),
            installed: game.installed,
            max_players: game.max_players(),
            players_label: game.players_label(idioma),
            hours: game.hours_label(idioma),
            multiplayer: game.multiplayer,
            hours_played: game.hours_played,
            sample_players_label: game.sample().map(|sample| sample.max_players_label),
            sample: game.sample().is_some(),
        }
    }
}

impl From<&Game> for ModeGame {
    fn from(game: &Game) -> Self {
        Self {
            id: game.id.to_owned(),
            title: game.title.to_owned(),
            store_label: game.store_label,
            store_color: game.store_color,
            installed: game.installed,
            max_players: Some(game.max_players),
            players_label: game.max_players_label,
            hours: format!("{} h", game.hours),
            multiplayer: Some(game.max_players > 1),
            hours_played: Some(game.hours as f32),
            sample_players_label: Some(game.max_players_label),
            sample: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModesModalEvent {
    Closed,
    Selected(GameSelection),
}

type SelectionHandler = Box<dyn Fn(GameSelection, &mut App) + 'static>;

pub struct ModesModalView {
    pub palette: Palette,
    pub idioma: Idioma,
    pub open: bool,
    pub players: u8,
    pub mode: DecisionMode,
    pub phase: VotePhase,
    pub(super) static_mode: bool,
    verified_only: bool,
    roll_motion: Option<Roll>,
    fade_start: Option<Instant>,
    reveal_opacity: f32,
    vote_width: f32,
    vote_columns: usize,
    dialog_width: f32,
    player_focus: Option<FocusHandle>,
    choose_focus: Option<FocusHandle>,
    scroll: ScrollHandle,
    /// Dónde empiezan las cartas de la votación, sin contar el desplazamiento.
    votes_top: std::rc::Rc<std::cell::Cell<f32>>,
    games: Vec<ModeGame>,
    catalog: Vec<usize>,
    compatible: Vec<usize>,
    candidates: Vec<usize>,
    votes: Vec<usize>,
    winner: Option<usize>,
    revealed: Option<usize>,
    face: u8,
    round: usize,
    random_state: u64,
    on_select: Option<SelectionHandler>,
}

impl EventEmitter<ModesModalEvent> for ModesModalView {}

impl Default for ModesModalView {
    fn default() -> Self {
        Self::new(Palette::for_preset(&Default::default(), true))
    }
}

/// Separación entre las cartas de la votación.
const VOTE_GAP: f32 = 12.;

impl ModesModalView {
    pub fn new(palette: Palette) -> Self {
        let mut hasher = RandomState::new().build_hasher();

        hasher.write_u128(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos(),
        );

        let mut view = Self {
            palette,
            idioma: Idioma::En,
            open: true,
            players: 2,
            mode: DecisionMode::Surprise,
            phase: VotePhase::Voting,
            static_mode: false,
            verified_only: false,
            roll_motion: None,
            fade_start: None,
            reveal_opacity: 1.,
            vote_width: 229.,
            vote_columns: 3,
            dialog_width: MODAL_WIDTH,
            player_focus: None,
            choose_focus: None,
            scroll: ScrollHandle::new(),
            votes_top: Default::default(),
            games: GAMES.iter().map(ModeGame::from).collect(),
            catalog: (0..GAMES.len()).collect(),
            compatible: Vec::new(),
            candidates: Vec::new(),
            votes: Vec::new(),
            winner: None,
            revealed: None,
            face: 2,
            round: 1,
            random_state: hasher.finish().max(1),
            on_select: None,
        };

        view.refresh_compatible();
        view.revealed = view
            .compatible
            .iter()
            .copied()
            .find(|&index| view.games[index].id == "street-racer")
            .or_else(|| view.compatible.first().copied());

        view
    }

    /// Permite conectar los almacenes reales sin asumir sus campos internos.
    ///
    /// El primer adaptador selecciona el juego en CatalogStore.
    /// El segundo configura los jugadores y abre el tablero.
    pub fn with_stores<C, S>(
        mut self,
        catalog: Entity<C>,
        session: Entity<S>,
        select_game: impl Fn(&mut C, &str) + 'static,
        open_session: impl Fn(&mut S, u8) + 'static,
    ) -> Self
    where
        C: 'static,
        S: 'static,
    {
        self.on_select = Some(Box::new(move |selection, cx| {
            catalog.update(cx, |store, cx| {
                select_game(store, &selection.game_id);
                cx.notify();
            });

            session.update(cx, |store, cx| {
                open_session(store, selection.players);
                cx.notify();
            });
        }));

        self
    }

    pub fn with_selection_handler(
        mut self,
        handler: impl Fn(GameSelection, &mut App) + 'static,
    ) -> Self {
        self.on_select = Some(Box::new(handler));
        self
    }

    /// Restringe los candidatos a los juegos de la colección activa.
    pub fn with_game_ids<'a>(mut self, ids: impl IntoIterator<Item = &'a str>) -> Self {
        self.replace_catalog(ids);
        self
    }

    pub fn set_game_ids<'a>(
        &mut self,
        ids: impl IntoIterator<Item = &'a str>,
        cx: &mut Context<Self>,
    ) {
        self.replace_catalog(ids);
        cx.notify();
    }

    fn replace_catalog<'a>(&mut self, ids: impl IntoIterator<Item = &'a str>) {
        let mut catalog = Vec::new();

        for id in ids {
            if let Some(index) = self.games.iter().position(|game| game.id == id) {
                if !catalog.contains(&index) {
                    catalog.push(index);
                }
            }
        }

        self.catalog = catalog;
        self.refresh_compatible();
        self.roll();
    }

    /// Usa la biblioteca del usuario. No toca la votación en curso si nada cambió.
    pub fn set_games(&mut self, games: Vec<ModeGame>) {
        if self.games == games {
            return;
        }
        self.catalog = (0..games.len()).collect();
        self.games = games;
        self.refresh_compatible();
        self.revealed = self.compatible.first().copied();
    }

    pub fn set_palette(&mut self, palette: Palette, cx: &mut Context<Self>) {
        self.palette = palette;
        cx.notify();
    }

    pub(super) fn use_verified_games(&mut self) {
        self.verified_only = true;
        let initial = self.revealed;
        self.refresh_compatible();
        self.revealed = initial.filter(|i| self.compatible.contains(i));
    }

    pub fn show(&mut self, cx: &mut Context<Self>) {
        self.open = true;
        self.player_focus = None;
        self.reset_vote();
        if self.mode == DecisionMode::Surprise {
            self.roll();
        }
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            self.roll_motion = None;
            self.fade_start = None;
            cx.emit(ModesModalEvent::Closed);
            cx.notify();
        }
    }

    pub fn compatible_count(&self) -> usize {
        self.compatible.len()
    }

    pub fn current_player(&self) -> Option<u8> {
        if self.mode == DecisionMode::Vote
            && self.phase == VotePhase::Voting
            && self.votes.len() < self.players as usize
        {
            Some(self.votes.len() as u8 + 1)
        } else {
            None
        }
    }

    pub fn revealed_game(&self) -> Option<&ModeGame> {
        self.revealed.and_then(|index| self.games.get(index))
    }

    pub fn winning_game(&self) -> Option<&ModeGame> {
        self.winner.and_then(|index| self.games.get(index))
    }

    pub fn die_face(&self) -> u8 {
        self.face
    }

    pub fn votes_for(&self, game_id: &str) -> usize {
        self.votes
            .iter()
            .filter(|&&index| self.games[index].id == game_id)
            .count()
    }

    fn next_random(&mut self) -> u64 {
        let mut state = self.random_state;
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        self.random_state = state;
        state
    }

    fn random_index(&mut self, length: usize) -> usize {
        if length <= 1 {
            return 0;
        }

        let bound = length as u64;
        let limit = u64::MAX - u64::MAX % bound;

        loop {
            let value = self.next_random();

            if value < limit {
                return (value % bound) as usize;
            }
        }
    }

    fn refresh_compatible(&mut self) {
        self.compatible = self
            .catalog
            .iter()
            .copied()
            .filter(|&index| {
                let game = &self.games[index];
                // Sin dato verificado el juego entra, con su aviso en la ficha.
                game.installed
                    && game.max_players.is_none_or(|max| max >= self.players)
                    && (!self.verified_only
                        || self.players == 1
                        || !game.sample
                        || !matches!(
                            game.id.as_str(),
                            "deadlock" | "fortnite" | "diablo-4" | "minecraft-local"
                        ))
            })
            .collect();

        self.reset_vote();
        self.revealed = None;
    }

    fn reset_vote(&mut self) {
        self.scroll.set_offset(Default::default());
        self.roll_motion = None;
        self.fade_start = None;
        self.candidates = self.compatible.clone();
        self.votes.clear();
        self.winner = None;
        self.phase = VotePhase::Voting;
        self.round = 1;
    }

    fn change_players(&mut self, players: u8) {
        let players = players.clamp(1, 8);

        if players == self.players {
            return;
        }

        self.players = players;

        if players == 1 {
            self.mode = DecisionMode::Surprise;
        }

        self.refresh_compatible();
        self.roll();
    }

    fn change_mode(&mut self, mode: DecisionMode) {
        if self.mode == mode {
            return;
        }

        if mode == DecisionMode::Vote && self.players < 2 {
            self.change_players(2);
        }

        self.mode = mode;
        self.reset_vote();

        if mode == DecisionMode::Surprise && self.revealed.is_none() {
            self.roll();
        }
    }

    fn roll(&mut self) {
        if self.compatible.is_empty() {
            self.revealed = None;
            self.face = 1;
            return;
        }

        let previous = self.revealed;
        let count = self.compatible.len();

        let position = if count > 1 {
            if let Some(old_position) = self
                .compatible
                .iter()
                .position(|&index| Some(index) == previous)
            {
                let offset = self.random_index(count - 1);
                if offset >= old_position {
                    offset + 1
                } else {
                    offset
                }
            } else {
                self.random_index(count)
            }
        } else {
            0
        };

        self.revealed = Some(self.compatible[position]);
        let from = self.roll_motion.map_or(ANGLES[self.face as usize - 1], |r| {
            let t = (r.start.elapsed().as_secs_f32() * 1000. / ROLL_MS).clamp(0., 1.);
            let c = r.pose(t).cube;
            (c[0].rem_euclid(360.), c[1].rem_euclid(360.))
        });
        self.face = (self.face + self.random_index(5) as u8) % 6 + 1;
        if self.mode == DecisionMode::Surprise && !self.static_mode {
            let (x, y) = ANGLES[self.face as usize - 1];
            let to = (
                x + 360. * (2. + self.random_index(2) as f32),
                y + 360. * (2. + self.random_index(2) as f32),
            );
            self.roll_motion = Some(Roll {
                start: Instant::now(),
                from,
                to,
            });
            self.fade_start = None;
        }
    }

    fn vote(&mut self, index: usize) {
        if self.mode != DecisionMode::Vote
            || self.phase != VotePhase::Voting
            || self.votes.len() >= self.players as usize
            || !self.candidates.contains(&index)
        {
            return;
        }

        self.votes.push(index);
        self.scroll.set_offset(Default::default());

        if self.votes.len() == self.players as usize {
            self.finish_vote();
        }
    }

    fn vote_count(&self, index: usize) -> usize {
        self.votes.iter().filter(|&&vote| vote == index).count()
    }

    fn ranking(&self) -> Vec<usize> {
        let mut results: Vec<_> = self
            .candidates
            .iter()
            .copied()
            .filter(|&index| self.vote_count(index) > 0)
            .collect();

        results.sort_by_key(|&index| std::cmp::Reverse(self.vote_count(index)));

        if let Some(winner) = self.winner {
            if let Some(position) = results.iter().position(|&index| index == winner) {
                results.swap(0, position);
            }
        }

        results
    }

    fn leaders(&self) -> Vec<usize> {
        let maximum = self
            .candidates
            .iter()
            .map(|&index| self.vote_count(index))
            .max()
            .unwrap_or(0);

        if maximum == 0 {
            return Vec::new();
        }

        self.candidates
            .iter()
            .copied()
            .filter(|&index| self.vote_count(index) == maximum)
            .collect()
    }

    fn finish_vote(&mut self) {
        let leaders = self.leaders();

        match leaders.as_slice() {
            [] => {
                self.phase = VotePhase::Voting;
                self.winner = None;
            }
            [winner] => {
                self.winner = Some(*winner);
                self.phase = VotePhase::Winner;
            }
            _ => {
                self.winner = None;
                self.phase = VotePhase::Tie;
            }
        }
    }

    fn break_tie(&mut self) {
        if self.phase != VotePhase::Tie {
            return;
        }

        let leaders = self.leaders();

        if leaders.is_empty() {
            return;
        }

        let position = self.random_index(leaders.len());

        self.winner = Some(leaders[position]);
        self.phase = VotePhase::TieBreakerWinner;
    }

    fn runoff(&mut self) {
        if self.phase != VotePhase::Tie {
            return;
        }

        let leaders = self.leaders();

        if leaders.len() < 2 {
            return;
        }

        self.scroll.set_offset(Default::default());
        self.candidates = leaders;
        self.votes.clear();
        self.winner = None;
        self.round += 1;
        self.phase = VotePhase::Voting;
    }

    fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        if !self.open || !self.compatible.contains(&index) {
            return;
        }

        let selection = GameSelection {
            game_id: self.games[index].id.clone(),
            players: self.players,
        };

        if let Some(handler) = &self.on_select {
            handler(selection.clone(), cx);
        }

        self.open = false;
        self.roll_motion = None;
        self.fade_start = None;
        cx.emit(ModesModalEvent::Selected(selection));
        cx.emit(ModesModalEvent::Closed);
        cx.notify();
    }

    fn button(
        &self,
        id: impl Into<ElementId>,
        label: &'static str,
        icon: &'static str,
        primary: bool,
    ) -> Stateful<Div> {
        let p = self.palette;
        let color = if primary { p.on_accent() } else { p.ink };
        div()
            .id(id)
            .sofa()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .h(px(42.))
            .px(px(15.))
            .rounded(px(p.radio(shape::CONTROL)))
            .overflow_hidden()
            .border_2()
            .border_color(rgb(if primary { p.accent } else { p.border }))
            .bg(rgb(if primary { p.accent } else { p.surface_2 }))
            .text_color(rgb(color))
            .text_size(px(14.))
            .font_weight(FontWeight::BOLD)
            .whitespace_nowrap()
            .cursor_pointer()
            .focusable()
            .focus_visible(move |s| s.border_2().border_color(rgb(p.ink)))
            .hover(move |s| {
                if primary {
                    s.bg(rgb(p.accent_hover()))
                } else {
                    s.border_color(rgb(p.ink_muted))
                }
            })
            .when(!icon.is_empty(), |e| e.child(line_icon(icon, color, 16)))
            .child(label)
    }

    fn panel(&self, background: u32) -> Div {
        div()
            .rounded(px(self.palette.radio(shape::CONTROL)))
            .overflow_hidden()
            .border_2()
            .border_color(rgb(self.palette.border))
            .bg(rgb(background))
    }

    fn badge(&self, label: String, color: u32) -> Div {
        div()
            .flex()
            .items_center()
            .h(px(22.))
            .px(px(8.))
            .rounded_full()
            .overflow_hidden()
            .border_1()
            .border_color(color_alpha(color, 130))
            .bg(color_alpha(color, 36))
            .text_color(rgb(color))
            .font_weight(FontWeight::BOLD)
            .text_size(px(11.))
            .child(label)
    }

    fn player_badge(&self, player: usize, active: bool) -> Div {
        let p = self.palette;
        let c = PLAYER_COLORS[player % 8];
        div()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .overflow_hidden()
            .h(px(18.))
            .px(px(6.))
            .font_weight(FontWeight::BOLD)
            .text_size(px(11.))
            .bg(rgb(if active { c } else { p.surface }))
            .text_color(rgb(if active { 0x111419 } else { p.ink_muted }))
            .child(format!("P{}", player + 1))
    }

    fn store_badge(&self, game: &ModeGame) -> Div {
        self.panel(self.palette.surface)
            .rounded_full()
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(9.))
            .h(px(25.))
            .text_size(px(11.))
            .font_weight(FontWeight::BOLD)
            .child(div().size(px(7.)).rounded_full().bg(rgb(game.store_color)))
            .child(game.store_label)
    }

    fn cover(&self, game: &ModeGame, width: f32, height: f32) -> Div {
        // One clip for the bitmap and a matching inset stroke. A rectangular
        // GPUI mask at a fractional pixel boundary can shave off the last row.
        let r = if width == 52. { 6 } else { 10 };
        let spec = super::artwork::CoverSpec {
            game_id: &game.id,
            reference: u7_data::art_for(&game.id),
            title: (!game.sample).then_some(&game.title),
            thumbnail_path: None,
            installed: game.installed,
            radius: r as f32,
            static_mode: self.static_mode,
            show_cloud_chip: false,
            hover_group: None,
        };
        super::artwork::cover_for_spec(spec, width.floor(), height.floor())
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(r as f32))
                    .border_1()
                    .border_color(color_alpha(self.palette.border, 180)),
            )
    }

    fn header(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let idioma = self.idioma;
        div().flex().flex_shrink_0().items_center().gap(px(12.)).h(px(74.)).px(px(20.)).border_b_2().border_color(rgb(p.border))
            .child(div().flex().items_center().justify_center().size(px(44.)).rounded(px(p.radio(shape::CONTROL))).overflow_hidden()
                .bg(rgb(p.accent))
                .child(line_icon(r#"<rect x="3" y="3" width="11" height="11" rx="2"/><circle cx="8.5" cy="8.5" r="1.5"/><path d="M14 8h5q2 0 2 2v9q0 2-2 2h-9q-2 0-2-2v-5"/>"#,p.on_accent(),24)))
            .child(div().flex_1().flex().flex_col().gap(px(3.)).child(div().text_size(px(22.)).line_height(px(25.)).font_weight(FontWeight::BOLD).child(i18n::QUE_JUGAMOS.get(idioma)))
                .child(div().text_size(px(12.5)).line_height(px(17.)).text_color(rgb(p.ink_muted)).child(i18n::ELIGE_CUANTOS.get(idioma))))
            .child(self.panel(p.surface_2).id("u7-modes-close").sofa().size(px(38.)).flex().items_center().justify_center().cursor_pointer()
                .focusable().focus_visible(move |s|s.border_2().border_color(rgb(p.accent)))
                .hover(move |s|s.border_color(rgb(p.accent))).child(line_icon(r#"<path d="M5 5l14 14M5 19L19 5"/>"#,p.ink_muted,16))
                .on_click(cx.listener(|this,_,_,cx|this.close(cx))))
    }

    fn mode_card(&self, mode: DecisionMode, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let idioma = self.idioma;
        let active = self.mode == mode;
        let (id, title, desc, icon) = match mode {
            DecisionMode::Surprise => (
                "u7-mode-surprise",
                i18n::SORPRESA.get(idioma),
                i18n::LANZAR_DADO.get(idioma),
                DICE,
            ),
            DecisionMode::Vote => (
                "u7-mode-vote",
                i18n::MODO_VOTACION.get(idioma),
                i18n::POR_TURNOS.get(idioma),
                VOTE,
            ),
        };
        let color = if active { p.ink } else { p.ink_muted };
        self.panel(p.surface)
            .id(id)
            .sofa()
            .flex()
            .items_center()
            .gap(px(10.))
            .flex_1()
            .min_w(px(0.))
            .h(px(50.))
            .px(px(10.))
            .when(mode == DecisionMode::Vote, |e| e.flex_grow(1.1))
            .when(active, |e| {
                e.border_color(rgb(p.accent)).bg(color_alpha(p.accent, 46))
            })
            .cursor_pointer()
            .focusable()
            .focus_visible(move |s| s.border_2().border_color(rgb(p.accent)))
            .hover(move |s| s.border_color(rgb(p.ink_muted)))
            .child(
                div()
                    .size(px(30.))
                    .flex_shrink_0()
                    .rounded(px(7.))
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(rgb(if active { p.accent } else { p.surface_2 }))
                    .child(line_icon(icon, if active { p.on_accent() } else { color }, 18)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(rgb(color))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_color(rgb(p.ink_muted))
                            .text_size(px(11.))
                            .line_height(px(14.))
                            .truncate()
                            .child(desc),
                    ),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.change_mode(mode);
                cx.notify();
            }))
    }

    fn controls(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let pills = (1..=8u8).map(|n| {
            let seat = PLAYER_COLORS[n as usize - 1];
            let selected = n == self.players;
            let party = n < self.players;
            let mut pill = self
                .panel(p.surface)
                .id(("u7-player-count", n as usize))
                .sofa()
                .focusable()
                .flex_1()
                .h(px(46.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(3.))
                .border_color(if selected {
                    rgb(p.accent)
                } else if party {
                    rgb(p.border).blend(color_alpha(seat, 115))
                } else {
                    rgb(p.border)
                })
                .when(selected, |e| e.bg(rgb(p.accent)))
                .text_color(rgb(if selected {
                    p.on_accent()
                } else if party {
                    p.ink
                } else {
                    p.ink_muted
                }))
                .cursor_pointer()
                .hover(move |s| s.border_color(rgb(p.ink_muted)))
                .focus_visible(move |s| s.border_2().border_color(rgb(p.ink)))
                .child(
                    div()
                        .text_size(px(16.))
                        .line_height(px(19.))
                        .font_weight(FontWeight::BOLD)
                        .child(n.to_string()),
                )
                .child(div().size(px(7.)).rounded(px(2.)).bg(if selected {
                    rgb(p.on_accent())
                } else {
                    color_alpha(seat, if party { 242 } else { 90 })
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change_players(n);
                    cx.notify();
                }));
            if selected {
                if let Some(f) = &self.player_focus {
                    pill = pill.sofa_focus(f);
                }
            }
            pill
        });
        let label = |text: &'static str| {
            div()
                .text_size(px(12.5))
                .line_height(px(17.))
                .font_weight(FontWeight::BOLD)
                .child(text)
        };
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .px(px(20.))
            .gap(px(18.))
            .h(px(108.))
            .when(self.dialog_width < 730., |e| {
                e.flex_col()
                    .items_stretch()
                    .h(px(196.))
                    .py(px(10.))
                    .gap(px(10.))
            })
            .bg(rgb(p.surface).blend(color_alpha(p.surface_2, 110)))
            .border_b_2()
            .border_color(rgb(p.border))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(label(i18n::JUGADORES.get(self.idioma)))
                            .child(
                                self.panel(p.surface)
                                    .rounded_full()
                                    .h(px(22.))
                                    .flex()
                                    .items_center()
                                    .px(px(8.))
                                    .text_size(px(11.))
                                    .text_color(rgb(p.ink_muted))
                                    .child(i18n::compatibles_conteo(self.idioma, self.compatible.len())),
                            ),
                    )
                    .child(div().flex().gap(px(6.)).children(pills)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(label(i18n::MODO_DECISION.get(self.idioma)))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(self.mode_card(DecisionMode::Surprise, cx))
                            .child(self.mode_card(DecisionMode::Vote, cx)),
                    ),
            )
    }

    fn corner(&self, left: bool, top: bool) -> Div {
        let color = color_alpha(self.palette.ink_muted, 115);

        div()
            .absolute()
            .w(px(8.0))
            .h(px(8.0))
            .border_color(color)
            .when(left, |element| element.left(px(11.0)).border_l_1())
            .when(!left, |element| element.right(px(11.0)).border_r_1())
            .when(top, |element| element.top(px(11.0)).border_t_1())
            .when(!top, |element| element.bottom(px(11.0)).border_b_1())
    }

    fn die(&self) -> Div {
        let (rx, ry) = ANGLES[self.face as usize - 1];
        let pose = self.roll_motion.map_or(
            Pose {
                drop: [0., 1., 1.],
                cube: [rx, ry, 0.],
                shadow: [1., 0.48],
            },
            |r| r.pose((r.start.elapsed().as_secs_f32() * 1000. / ROLL_MS).min(1.)),
        );
        div()
            .relative()
            .w(px(168.))
            .h(px(152.))
            .flex_shrink_0()
            .child(
                div()
                    .absolute()
                    .top(px(-116.))
                    .left(px(-12.))
                    .child(projected_die(pose)),
            )
    }

    fn dice_table(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        // Rayos y anillos planos detrás del dado, con los colores de la marca.
        let rays = (0..12)
            .map(|i| {
                let edge = |turn: f32| {
                    let (sin, cos) = (turn * std::f32::consts::TAU / 24.).sin_cos();
                    format!("L{:.1} {:.1}", 260. + 420. * cos, 260. + 420. * sin)
                };
                let turn = i as f32 * 2.;
                format!("M260 260{}{}Z", edge(turn), edge(turn + 1.))
            })
            .collect::<String>();
        let scene = format!(
            r##"<path d="{rays}" fill="#{:06x}" opacity=".13"/><circle cx="260" cy="260" r="104" fill="#3e78c9" opacity=".34"/><circle cx="260" cy="260" r="90" fill="#f2b632" opacity=".5"/><circle cx="260" cy="260" r="74" fill="#{:06x}"/>"##,
            p.accent, p.mat_bg
        );
        div()
            .rounded(px(p.radio(shape::CARD)))
            .border_2()
            .border_color(rgb(p.border))
            .bg(rgb(p.mat_bg))
            .relative()
            .w(px(((self.dialog_width - 60.) * 0.46).round()))
            .when(self.dialog_width < 730., |e|e.w_full().h(px(272.)))
            .flex_shrink_0()
            .min_w(px(220.))
            .flex()
            .flex_col()
            .items_center()
            .justify_between()
            .py(px(20.))
            .child(div().absolute().inset_0().rounded(px(14.)).overflow_hidden().flex().items_center().justify_center()
                .child(vector(520,520,scene)))
            .child(self.corner(true, true))
            .child(self.corner(false, true))
            .child(self.corner(true, false))
            .child(self.corner(false, false))
            .text_color(rgb(p.ink_muted))
            .text_size(px(12.))
            .child(div().relative().font_weight(FontWeight::BOLD).text_size(px(14.)).text_color(rgb(p.ink)).child(i18n::MESA_SORTEO.get(self.idioma)))
            .child(
                self.die()
                    .id("u7-die")
                    .sofa()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.roll();
                        cx.notify();
                    })),
            )
            .child(div().relative().h(px(18.)).child(if self.roll_motion.is_some() {
                String::new()
            } else {
                i18n::cara_y_opciones(self.idioma, self.face, self.compatible.len())
            }))
    }

    fn empty_state(&self) -> Div {
        let p = self.palette;
        let idioma = self.idioma;

        self.panel(p.mat_bg)
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .min_h(px(190.0))
            .p(px(24.0))
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(p.ink))
                    .child(i18n::SIN_JUEGOS_COMPATIBLES.get(idioma)),
            )
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(rgb(p.ink_muted))
                    .child(i18n::PRUEBA_MENOS_JUGADORES.get(idioma)),
            )
    }

    fn render_surprise(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let idioma = self.idioma;
        let Some(index) = self.revealed else {
            return self.empty_state();
        };
        let game = &self.games[index];
        let rolling = self.roll_motion.is_some();
        let mut buttons = div()
            .flex()
            .when(self.dialog_width < 415., |e| e.flex_col())
            .gap(px(10.))
            .pt(px(12.))
            .border_t_2()
            .border_color(rgb(p.border));
        let mut choose = self
            .button("u7-choose-game", i18n::ELEGIR_JUEGO.get(idioma), PLAY, true)
            .flex_1()
            .flex_grow(1.25)
            .when(self.dialog_width < 415., |e| e.flex_none());
        if let Some(f) = &self.choose_focus {
            choose = choose.sofa_focus(f);
        }
        buttons = buttons
            .child(
                self.button("u7-roll-again", i18n::VOLVER_A_LANZAR.get(idioma), AGAIN, false)
                    .flex_1()
                    .when(self.dialog_width < 415., |e| e.flex_none())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.roll();
                        cx.notify();
                    })),
            )
            .child(choose.on_click(cx.listener(move |this, _, _, cx| {
                if this.roll_motion.is_none() {
                    this.choose(index, cx);
                }
            })));
        let info = div()
            .flex()
            .items_center()
            .gap(px(16.))
            .when(self.dialog_width < 415., |e| e.flex_col());
        let info = if rolling {
            info.child(
                self.panel(p.mat_bg)
                    .w(px(128.))
                    .h(px(160.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(line_icon(DICE, p.accent_text, 38)),
            )
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(17.))
                    .child(i18n::LANZANDO_DADO.get(idioma)),
            )
        } else {
            info.child(self.cover(game, 128., 160.)).child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(8.))
                    .child(self.store_badge(game))
                    .child(
                        div()
                            .text_color(rgb(p.ink))
                            .text_size(px(22.))
                            .line_height(px(26.))
                            .font_weight(FontWeight::BOLD)
                            .child(game.title.clone()),
                    )
                    .child(i18n::detalle_juego_instalado(
                        idioma,
                        game.display_players_label(idioma),
                        &game.display_hours(idioma),
                    ))
                    .child(
                        div()
                            .line_height(px(17.5))
                            .child(i18n::para_jugadores_revisa(idioma, self.players)),
                    ),
            )
        };
        div()
            .flex()
            .gap(px(18.))
            .min_h(px(290.))
            .when(self.dialog_width < 730., |e| e.flex_col())
            .flex_shrink_0()
            .child(self.dice_table(cx))
            .child(
                self.panel(p.surface_2)
                    .flex_1()
                    .rounded(px(p.radio(shape::CARD)))
                    .when(self.dialog_width < 730., |e| e.flex_none().gap(px(16.)))
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .justify_between()
                    .p(px(16.))
                    .text_color(rgb(p.ink_muted))
                    .text_size(px(12.5))
                    .opacity(self.reveal_opacity)
                    .child(info)
                    .child(buttons),
            )
    }

    /// Alto de una carta de la votación.
    fn vote_height(&self) -> f32 {
        (self.vote_width * 1.25).round() + 68.
    }

    /// Las filas de cartas. Con una biblioteca grande solo se dibujan las que se ven.
    fn vote_rows(&self, view: f32) -> LongList {
        LongList {
            list: CoverList::Vote,
            top: self.votes_top.clone(),
            scroll: self.scroll.clone(),
            rows: self.candidates.len().div_ceil(self.vote_columns),
            step: self.vote_height() + VOTE_GAP,
            view,
        }
    }

    fn vote_card(&self, index: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let game = &self.games[index];
        let p = self.palette;
        let w = self.vote_width;
        self.panel(p.surface_2)
            .id(("u7-vote-game", index))
            .sofa()
            .w(px(w + 20.))
            .h(px(self.vote_height()))
            .rounded(px(p.radio(shape::CARD)))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .p(px(8.))
            .cursor_pointer()
            .hover(move |s| s.border_color(rgb(p.accent)))
            .focusable()
            .focus_visible(move |s| s.border_color(rgb(p.accent)))
            .child(self.cover(game, w, (w * 1.25).round()))
            .child(
                div()
                    .mt(px(9.))
                    .text_size(px(15.))
                    .line_height(px(17.))
                    .font_weight(FontWeight::BOLD)
                    .truncate()
                    .child(game.title.clone()),
            )
            .child(
                div()
                    .mt(px(3.))
                    .line_height(px(15.))
                    .text_size(px(11.5))
                    .text_color(rgb(p.ink_muted))
                    .child(format!(
                        "{} · {}",
                        game.store_label,
                        game.display_players_label(self.idioma)
                    )),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.vote(index);
                if this.phase == VotePhase::Winner {
                    if let Some(f) = &this.choose_focus {
                        f.focus(window, cx);
                    }
                }
                cx.notify();
            }))
    }

    fn render_voting(&self, view: f32, cx: &mut Context<Self>) -> Div {
        if self.candidates.is_empty() {
            return self.empty_state();
        }
        let p = self.palette;
        let turn = self.votes.len();
        let seats = (0..self.players as usize).map(|i| {
            let c = PLAYER_COLORS[i];
            self.player_badge(i, i == turn)
                .h(px(26.))
                .min_w(px(28.))
                .border_2()
                .border_color(rgb(if i == turn { c } else { p.border }))
                .when(i < turn, |e| {
                    e.bg(color_alpha(c, 46))
                        .border_color(color_alpha(c, 140))
                        .text_color(rgb(c))
                })
        });
        let head = self
            .panel(p.mat_bg)
            .flex()
            .items_center()
            .min_h(px(62.))
            .px(px(14.))
            .py(px(12.))
            .gap(px(10.))
            .child(
                self.player_badge(turn, true)
                    .h(px(32.))
                    .px(px(10.))
                    .text_size(px(13.)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(16.))
                            .line_height(px(20.))
                            .child(i18n::turno_de(self.idioma, (turn + 1) as u8)),
                    )
                    .child(
                        div()
                            .text_color(rgb(p.ink_muted))
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .child(i18n::paso_votacion(self.idioma, (turn + 1) as u8, self.players)),
                    ),
            )
            .when(self.dialog_width < 590., |e| e.flex_wrap())
            .child(div().flex().flex_wrap().gap(px(5.)).children(seats));
        let mut body = div().flex().flex_col().gap(px(14.)).child(head);
        let rows = self.vote_rows(view);
        let drawn = rows.rows_to_draw(self.vote_columns);
        // Las filas que no se dibujan dejan su hueco: la lista mide y se desplaza igual.
        let mut grid = div()
            .relative()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(VOTE_GAP))
            .pt(px(drawn.start as f32 * rows.step))
            .pb(px((rows.rows - drawn.end) as f32 * rows.step))
            .child(rows.watch(drawn.clone()));
        for games in self.candidates.chunks(self.vote_columns).skip(drawn.start).take(drawn.len()) {
            let mut row = div().flex().gap(px(VOTE_GAP)).flex_shrink_0();
            for &index in games {
                row = row.child(self.vote_card(index, cx));
            }
            grid = grid.child(row);
        }
        body = body.child(grid);
        if turn > 0 || self.round > 1 {
            body = body.child(
                div().flex().justify_end().child(
                    self.button(
                        "u7-restart-voting",
                        i18n::NUEVA_VOTACION.get(self.idioma),
                        AGAIN,
                        false,
                    )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.reset_vote();
                            cx.notify();
                        })),
                ),
            );
        }
        body
    }
    fn result_banner(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let idioma = self.idioma;
        let tie = self.phase == VotePhase::Tie;
        let color = if tie { p.warn } else { p.ok };
        let leaders = self.leaders();

        let (badge, title, description) = if tie {
            let count = leaders
                .first()
                .map(|&index| self.vote_count(index))
                .unwrap_or(0);

            (
                i18n::EMPATE_RECUENTO.get(idioma),
                i18n::empate_entre_juegos(idioma, leaders.len()),
                i18n::empate_votos_cada_uno(idioma, count),
            )
        } else {
            let label = if self.phase == VotePhase::TieBreakerWinner {
                i18n::GANADOR_DESEMPATE.get(idioma)
            } else {
                i18n::GANADOR.get(idioma)
            };

            let title = self
                .winning_game()
                .map(|game| game.title.as_str())
                .unwrap_or(i18n::VOTACION_FINALIZADA.get(idioma));

            let count = self.winner.map(|index| self.vote_count(index)).unwrap_or(0);

            (
                label,
                title.to_owned(),
                i18n::votos_de_total(idioma, count, usize::from(self.players)),
            )
        };

        let description = if self.phase == VotePhase::TieBreakerWinner {
            let n = self.winner.map_or(0, |i| self.vote_count(i));
            i18n::resuelto_por_dado(idioma, leaders.len(), n)
        } else {
            description
        };
        let icon = if tie {
            r#"<path d="M12 3v18M6 21h12M3 7h18M4 7l-2 6h5L4 7M20 7l-3 6h5L20 7"/>"#
        } else {
            r#"<path d="M7 3h10v6a5 5 0 0 1-10 0zM7 5H3v3q0 4 6 4M17 5h4v3q0 4-6 4M12 14v5M7 22h10"/>"#
        };
        self.panel(p.surface)
            .flex()
            .items_center()
            .gap(px(12.))
            .min_h(px(98.))
            .px(px(16.))
            .py(px(14.))
            .border_color(color_alpha(color, 140))
            .bg(rgb(p.mat_bg).blend(color_alpha(color, 26)))
            .child(
                self.panel(p.mat_bg)
                    .size(px(40.))
                    .border_color(color_alpha(color, 140))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(line_icon(icon, color, 18)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(5.))
                    .child(self.badge(badge.to_owned(), color))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::BOLD)
                            .line_height(px(18.))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .text_color(rgb(p.ink_muted))
                            .child(description),
                    ),
            )
            .when(tie, |e| {
                e.child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(
                            self.button("u7-break-tie", i18n::DESEMPATE.get(idioma), DICE, true)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.break_tie();
                                    if let Some(f) = &this.choose_focus {
                                        f.focus(window, cx);
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            self.button(
                                "u7-runoff",
                                i18n::SEGUNDA_VUELTA.get(idioma),
                                VOTE,
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.runoff();
                                cx.notify();
                            })),
                        ),
                )
            })
    }

    fn result_row(&self, index: usize, cx: &mut Context<Self>) -> Div {
        let game = &self.games[index];
        let p = self.palette;
        let count = self.vote_count(index);
        let tied = self.phase == VotePhase::Tie && self.leaders().contains(&index);
        let winner = self.winner == Some(index);
        let color = if winner {
            p.ok
        } else if tied {
            p.warn
        } else {
            p.accent
        };
        let ratio = (100. * count as f32 / self.players.max(1) as f32)
            .round()
            .max(8.)
            / 100.;
        self.panel(p.surface_2)
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(12.))
            .py(px(10.))
            .min_h(px(87.))
            .when(winner || tied, |e| e.border_color(color_alpha(color, 140)))
            .child(self.cover(game, 52., 65.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .font_weight(FontWeight::BOLD)
                            .child(div().text_size(px(13.5)).child(game.title.clone()))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .child(i18n::conteo_votos(self.idioma, count)),
                            ),
                    )
                    .child(
                        div()
                            .h(px(6.))
                            .rounded_full()
                            .overflow_hidden()
                            .bg(rgb(p.surface))
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(ratio))
                                    .rounded_full()
                                    .bg(rgb(color)),
                            ),
                    )
                    .child(
                        div().flex().gap(px(4.)).children(
                            self.votes
                                .iter()
                                .enumerate()
                                .filter(|(_, i)| **i == index)
                                .map(|(i, _)| self.player_badge(i, true)),
                        ),
                    ),
            )
            .when(tied, |e| {
                e.child(
                    self.button(
                        ("u7-pick-result", index),
                        i18n::ELEGIR_ESTE.get(self.idioma),
                        "",
                        false,
                    )
                        .text_size(px(12.))
                        .h(px(34.))
                        .px(px(11.))
                        .on_click(cx.listener(move |this, _, _, cx| this.choose(index, cx))),
                )
            })
    }

    fn render_results(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let idioma = self.idioma;
        let mut ranking = self.ranking();
        if self.phase == VotePhase::TieBreakerWinner {
            ranking.sort_by_key(|i| {
                (
                    std::cmp::Reverse(self.vote_count(*i)),
                    self.candidates.iter().position(|v| v == i),
                )
            });
        }

        let results = ranking
            .into_iter()
            .map(|index| self.result_row(index, cx))
            .collect::<Vec<_>>();

        let mut footer = div()
            .flex()
            .items_center()
            .justify_end()
            .w_full()
            .gap(px(10.0))
            .pt(px(8.0))
            .border_t_2()
            .border_color(rgb(p.border))
            .child(
                self.button("u7-new-vote", i18n::NUEVA_VOTACION.get(idioma), AGAIN, false)
                    .on_click(cx.listener(|this, _ev, _w, cx| {
                        this.reset_vote();
                        cx.notify();
                    })),
            );

        if let Some(index) = self.winner {
            footer = footer.child(
                self.button(
                    "u7-choose-winner",
                    i18n::ELEGIR_GANADOR.get(idioma),
                    PLAY,
                    true,
                )
                    .when_some(self.choose_focus.as_ref(), |e, f| e.sofa_focus(f))
                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                        this.choose(index, cx);
                    })),
            );
        }

        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(14.0))
            .child(self.result_banner(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap(px(9.0))
                    .children(results),
            )
            .child(footer)
    }
}

impl Render for ModesModalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // La votación reserva su sitio al dibujarse.
        reserve_covers(CoverList::Vote, 0);
        if !self.open {
            return div().into_any_element();
        }

        let p = self.palette;

        let size = window.viewport_size();
        let width = f32::from(size.width).min(MODAL_WIDTH + 24.) - 24.;
        self.dialog_width = width;
        self.vote_columns = if width >= 680. {
            3
        } else if width >= 440. {
            2
        } else {
            1
        };
        let columns = self.vote_columns as f32;
        // Border, gutters, scrollbar and gaps are outside the cards.
        let available = width - 44. - 8. - 12. * (columns - 1.);
        self.vote_width = ((available / columns).floor() - 20.).max(1.);
        if self.player_focus.is_none() {
            let handle = cx.focus_handle();
            handle.focus(window, cx);
            self.player_focus = Some(handle);
            self.choose_focus = Some(cx.focus_handle());
        }
        let reduced = self.static_mode || cx.reduce_motion();
        self.reveal_opacity = 1.;
        let mut needs_next_frame = false;
        if let Some(r) = self.roll_motion {
            let ms = r.start.elapsed().as_secs_f32() * 1000.;
            if reduced || ms >= ROLL_MS {
                self.roll_motion = None;
                self.fade_start = (!reduced).then(Instant::now);
                if self.fade_start.is_some() {
                    needs_next_frame = true;
                }
                if let Some(f) = &self.choose_focus {
                    f.focus(window, cx);
                }
            } else {
                self.reveal_opacity = 1. - 0.28 * bezier(ms / 180., 0.23, 1., 0.32, 1.);
                needs_next_frame = true;
            }
        }
        if let Some(start) = self.fade_start {
            let ms = start.elapsed().as_secs_f32() * 1000.;
            if reduced || ms >= 180. {
                self.fade_start = None;
            } else {
                self.reveal_opacity = 0.72 + 0.28 * bezier(ms / 180., 0.23, 1., 0.32, 1.);
                needs_next_frame = true;
            }
        }
        if needs_next_frame {
            let entity = cx.entity().downgrade();
            window.on_next_frame(move |_, cx| {
                let _ = entity.update(cx, |_, cx| cx.notify());
            });
            window.request_animation_frame();
        }
        let content = match self.mode {
            DecisionMode::Surprise => self.render_surprise(cx),
            DecisionMode::Vote => match self.phase {
                VotePhase::Voting => self.render_voting(size.height.into(), cx),
                VotePhase::Tie | VotePhase::Winner | VotePhase::TieBreakerWinner => {
                    self.render_results(cx)
                }
            },
        };

        let modal = div()
            .id("u7-modes-dialog")
            .font_family(crate::fonts::family())
            .relative()
            .flex()
            .flex_col()
            .w(px(width.max(1.)))
            .max_w(relative(1.0))
            .max_h(px((f32::from(size.height) * 0.92).min(800.)))
            .min_h(px(0.0))
            .rounded(px(p.radio(shape::PANEL)))
            .shadow(p.drop_shadow(shape::DROP))
            .tab_group()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.close(cx);
                    cx.stop_propagation();
                }
            }))
            .border_2()
            .border_color(rgb(p.border))
            .bg(rgb(p.surface))
            .text_color(rgb(p.ink))
            .text_size(px(14.0))
            .overflow_hidden()
            .on_click(cx.listener(|_this, _ev, _w, cx| {
                cx.stop_propagation();
            }))
            .child(super::ambiente::panel(p, p.surface, p.radio(shape::PANEL)))
            .child(self.header(cx))
            .child(self.controls(cx))
            .child(
                div()
                    .id("u7-modes-content")
                    .w_full()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .px(px(20.))
                    .pt(px(18.))
                    .pb(px(20.))
                    .child(content.flex_shrink_0()),
            )
            .child(super::sections::scroll_indicator(&self.scroll, p.border));

        div()
            .id("u7-modes-backdrop")
            .occlude()
            .absolute()
            .top(px(0.0))
            .bottom(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .flex()
            .items_center()
            .justify_center()
            .p(px(12.))
            .bg(rgba(0x06080CE0))
            .on_click(cx.listener(|this, _ev, _w, cx| {
                this.close(cx);
            }))
            .child(sofa::only_from_here())
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(img(scrim_texture()).size_full().object_fit(ObjectFit::Fill)),
            )
            .child(modal)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{DecisionMode, GAMES, ModesModalView, VotePhase};

    fn game_index(id: &str) -> usize {
        GAMES
            .iter()
            .position(|game| game.id == id)
            .expect("Juego de prueba ausente")
    }

    fn voting_view(players: u8) -> ModesModalView {
        let mut view = ModesModalView::default();

        view.change_players(players);
        view.change_mode(DecisionMode::Vote);

        view
    }

    #[test]
    fn verified_catalog_matches_the_two_player_ballot() {
        let mut view = ModesModalView::default();
        view.use_verified_games();
        assert_eq!(
            view.compatible
                .iter()
                .map(|&i| GAMES[i].id)
                .collect::<Vec<_>>(),
            [
                "split-fiction",
                "valheim",
                "deep-rock",
                "overcooked-2",
                "street-racer"
            ]
        );
        view.static_mode = true;
        view.roll();
        assert!(view.roll_motion.is_none());
    }

    #[test]
    fn the_die_uses_the_real_library() {
        crate::idioma::con_idioma_global(crate::idioma::Idioma::Es, || {
            let samples = crate::state::CatalogStore::with_samples(crate::idioma::Idioma::Es);
            let mut real = crate::state::GameCardModel::clone(&samples.games[0]);
            real.canonical_id = "celeste".into();
            real.title = "Celeste".into();
            real.multiplayer = None;
            real.hours_played = None;
            let mut view = ModesModalView::default();
            view.use_verified_games();

            view.set_games(vec![(&real).into()]);
            view.roll();
            let game = view.revealed_game().unwrap();
            assert_eq!(game.title, "Celeste");
            assert_eq!(game.players_label, "Sin verificar");
            assert_eq!(game.hours, "Sin registro");

            view.set_games(Vec::new());
            view.roll();
            assert!(view.revealed_game().is_none());
        });
    }

    #[test]
    fn projected_faces_and_bevel_remain_valid_during_roll() {
        for (x, y) in super::ANGLES {
            let roll = super::Roll {
                start: std::time::Instant::now(),
                from: (90., 0.),
                to: (x + 720., y + 1080.),
            };
            for t in [0., 0.1, 0.42, 0.58, 0.76, 0.89, 1.] {
                let body = super::die_svg(roll.pose(t));
                assert!(body.contains("url(#ivory)"));
                let svg = format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="192" height="282">{body}</svg>"#
                );
                assert!(
                    resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).is_ok()
                );
            }
        }
    }

    #[::core::prelude::v1::test]
    fn die_motion_preserves_contact_and_rest() {
        let roll = super::Roll {
            start: std::time::Instant::now(),
            from: (90., 0.),
            to: (720., 1080.),
        };
        assert_eq!(roll.pose(0.).drop, [-112., 1.15, 1.15]);
        assert_eq!(roll.pose(0.).cube, [90., 0., 0.]);
        let impact = roll.pose(0.42).shadow;
        assert!((impact[0] - 1.12).abs() < 0.0001 && (impact[1] - 0.58).abs() < 0.0001);
        assert_eq!(roll.pose(1.).drop, [0., 1., 1.]);
        assert_eq!(roll.pose(1.).cube, [720., 1080., 0.]);

        // Verifica que la geometría canvas en tiempo real proyecta múltiples caras cambiando durante la tirada
        let mut seen_front_faces = std::collections::HashSet::new();
        for step in 0..=20 {
            let t = step as f32 / 20.0;
            let geom = super::build_die_geometry(roll.pose(t));
            assert!(!geom.bevel.is_empty());
            assert!(!geom.faces.is_empty());
            if let Some(front) = geom.faces.last() {
                seen_front_faces.insert(front.face_index);
            }
        }
        assert!(seen_front_faces.len() >= 4);
    }

    #[test]
    fn initial_surprise_has_a_compatible_game() {
        let view = ModesModalView::default();
        let game = view.revealed_game().expect("Falta juego inicial");

        assert!(view.open);
        assert_eq!(view.players, 2);
        assert_eq!(view.mode, DecisionMode::Surprise);
        assert_eq!(game.id, "street-racer");
        assert!(game.installed);
        assert!(game.max_players >= Some(view.players));
        assert!((1..=6).contains(&view.die_face()));
    }

    #[test]
    fn active_collection_can_supply_five_reference_games() {
        let view = ModesModalView::default().with_game_ids([
            "split-fiction",
            "valheim",
            "minecraft-local",
            "deep-rock",
            "street-racer",
        ]);

        assert_eq!(view.compatible_count(), 5);
    }

    #[test]
    fn compatibility_excludes_uninstalled_games() {
        let mut view = ModesModalView::default();

        view.change_players(8);

        assert_eq!(view.compatible_count(), 2);
        assert!(view.compatible.contains(&game_index("valheim")));
        assert!(view.compatible.contains(&game_index("minecraft-local")));
        assert!(!view.compatible.contains(&game_index("starcraft-2")));
    }

    #[test]
    fn rolls_stay_in_range_and_avoid_immediate_repetition() {
        let mut view = ModesModalView::default();

        for _ in 0..100 {
            let previous = view.revealed;
            let face = view.face;
            view.roll();
            assert_ne!(face, view.face);

            assert!((1..=6).contains(&view.face));
            assert_ne!(previous, view.revealed);
            assert!(view.compatible.contains(&view.revealed.unwrap()));
        }
    }

    #[test]
    fn one_player_returns_to_surprise() {
        let mut view = voting_view(4);

        view.change_players(1);

        assert_eq!(view.mode, DecisionMode::Surprise);
        assert_eq!(view.players, 1);
        assert!(view.votes.is_empty());
    }

    #[test]
    fn two_distinct_votes_produce_tie() {
        let mut view = voting_view(2);
        let first = game_index("split-fiction");
        let second = game_index("valheim");

        view.vote(first);

        assert_eq!(view.current_player(), Some(2));

        view.vote(second);

        assert_eq!(view.phase, VotePhase::Tie);
        assert_eq!(view.leaders().len(), 2);
        assert_eq!(view.winner, None);
        assert_eq!(view.votes_for("split-fiction"), 1);
        assert_eq!(view.votes_for("valheim"), 1);
    }

    #[test]
    fn majority_produces_winner() {
        let mut view = voting_view(3);
        let first = game_index("split-fiction");
        let second = game_index("valheim");

        view.vote(first);
        view.vote(second);
        view.vote(first);

        assert_eq!(view.phase, VotePhase::Winner);
        assert_eq!(view.winner, Some(first));
        assert_eq!(view.vote_count(first), 2);

        view.vote(second);

        assert_eq!(view.votes.len(), 3);
        assert_eq!(view.winner, Some(first));
    }

    #[test]
    fn tie_breaker_chooses_only_a_leader() {
        let mut view = voting_view(5);
        let first = game_index("minecraft-local");
        let second = game_index("valheim");
        let third = game_index("street-racer");

        for index in [first, second, third, first, second] {
            view.vote(index);
        }

        assert_eq!(view.phase, VotePhase::Tie);

        view.break_tie();

        assert_eq!(view.phase, VotePhase::TieBreakerWinner);
        assert!([first, second].contains(&view.winner.unwrap()));
        assert_eq!(view.ranking().first().copied(), view.winner);
        assert_eq!(view.votes.len(), 5);
    }

    #[test]
    fn runoff_only_keeps_tied_games() {
        let mut view = voting_view(5);
        let first = game_index("valheim");
        let second = game_index("minecraft-local");
        let third = game_index("street-racer");

        for index in [first, second, first, second, third] {
            view.vote(index);
        }

        view.runoff();

        assert_eq!(view.phase, VotePhase::Voting);
        assert_eq!(view.round, 2);
        assert_eq!(view.candidates.len(), 2);
        assert!(view.candidates.contains(&first));
        assert!(view.candidates.contains(&second));
        assert!(!view.candidates.contains(&third));
        assert!(view.votes.is_empty());

        view.vote(third);

        assert!(view.votes.is_empty());

        for _ in 0..5 {
            view.vote(first);
        }

        assert_eq!(view.phase, VotePhase::Winner);
        assert_eq!(view.winner, Some(first));

        view.reset_vote();

        assert_eq!(view.candidates, view.compatible);
        assert_eq!(view.round, 1);
        assert_eq!(view.winner, None);
    }

    #[test]
    fn changing_players_discards_previous_votes() {
        let mut view = voting_view(3);

        view.vote(game_index("valheim"));
        view.change_players(8);

        assert!(view.votes.is_empty());
        assert!(view.winner.is_none());
        assert_eq!(view.current_player(), Some(1));
        assert!(
            view.candidates
                .iter()
                .all(|&index| { GAMES[index].installed && GAMES[index].max_players >= 8 })
        );
    }

    #[test]
    fn empty_and_single_game_collections_are_safe() {
        let mut view = ModesModalView::default().with_game_ids(["witcher-3", "starcraft-2"]);

        view.roll();

        assert_eq!(view.compatible_count(), 0);
        assert!(view.revealed_game().is_none());

        view.replace_catalog(["valheim", "valheim"]);

        assert_eq!(view.compatible_count(), 1);

        for _ in 0..10 {
            view.roll();
            assert_eq!(view.revealed_game().unwrap().id, "valheim");
        }
    }

    #[test]
    fn voting_with_a_large_library_draws_only_the_cards_in_view() {
        let mut view = voting_view(2);
        view.candidates = (0..600).collect();
        let rows = view.vote_rows(1080.);
        assert_eq!(rows.rows, 200);
        let mut seen = std::collections::BTreeSet::new();
        for step in 0..200 {
            view.votes_top.set(200. - step as f32 * rows.step);
            let drawn = rows.rows_to_draw(view.vote_columns);
            assert!(!drawn.is_empty() && drawn.len() <= 9, "{step} {drawn:?}");
            seen.extend(drawn);
        }
        assert_eq!(seen.len(), 200);
    }
}
