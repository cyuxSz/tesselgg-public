use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

#[cfg(test)]
const KEYS: [&str; 10] = [
    "library",
    "handlers",
    "mods",
    "friends",
    "doctor",
    "settings",
    "search",
    "filter",
    "grid",
    "list",
];

#[cfg(test)]
const EXTENDED_KEYS: [&str; 9] = [
    "modes",
    "split",
    "profiles",
    "diff",
    "devices",
    "dice",
    "surprise",
    "collections",
    "filters",
];

pub fn paint(ui: &egui::Ui, key: &str, rect: egui::Rect, color: egui::Color32) {
    let painter = ui.painter();

    match key {
        "library" => library(painter, rect, color),
        "handlers" => handlers(painter, rect, color),
        "mods" => mods(painter, rect, color),
        "friends" => friends(painter, rect, color),
        "doctor" => doctor(painter, rect, color),
        "settings" => settings(painter, rect, color),
        "search" => search(painter, rect, color),
        "filter" | "filters" => filter(painter, rect, color),
        "grid" => grid(painter, rect, color),
        "list" => list(painter, rect, color),
        "modes" => modes(painter, rect, color),
        "split" => split(painter, rect, color),
        "profiles" => profiles(painter, rect, color),
        "diff" => diff(painter, rect, color),
        "devices" => devices(painter, rect, color),
        "dice" | "surprise" => dice(painter, rect, color),
        "collections" => collections(painter, rect, color),
        _ => {}
    }
}

fn point(rect: Rect, x: f32, y: f32) -> Pos2 {
    Pos2::new(
        rect.left() + rect.width() * x / 24.0,
        rect.top() + rect.height() * y / 24.0,
    )
}

fn scale(rect: Rect) -> f32 {
    rect.width().abs().min(rect.height().abs()) / 24.0
}

fn stroke(rect: Rect, width: f32, color: Color32) -> Stroke {
    Stroke::new(width * scale(rect), color)
}

fn radius(value: f32, rect: Rect) -> CornerRadius {
    CornerRadius::same((value * scale(rect)).round().clamp(0.0, 255.0) as u8)
}

fn rounded_rect(
    painter: &Painter,
    rect: Rect,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    rounding: f32,
    color: Color32,
    fill: bool,
    line_width: f32,
) {
    let r = Rect::from_min_max(point(rect, x, y), point(rect, x + width, y + height));

    if fill {
        painter.rect_filled(r, radius(rounding, rect), color);
    } else {
        painter.rect_stroke(
            r,
            radius(rounding, rect),
            stroke(rect, line_width, color),
            StrokeKind::Inside,
        );
    }
}

fn polyline(
    painter: &Painter,
    rect: Rect,
    coordinates: &[(f32, f32)],
    color: Color32,
    width: f32,
    closed: bool,
) {
    if coordinates.len() < 2 {
        return;
    }

    let mut points: Vec<Pos2> = coordinates
        .iter()
        .map(|&(x, y)| point(rect, x, y))
        .collect();

    if closed {
        points.push(points[0]);
    }

    painter.add(Shape::line(points, stroke(rect, width, color)));

    let cap_radius = width * scale(rect) * 0.5;
    for &(x, y) in coordinates {
        painter.circle_filled(point(rect, x, y), cap_radius, color);
    }
}

fn circle_stroke(
    painter: &Painter,
    rect: Rect,
    x: f32,
    y: f32,
    radius_value: f32,
    color: Color32,
    width: f32,
) {
    painter.circle_stroke(
        point(rect, x, y),
        radius_value * scale(rect),
        stroke(rect, width, color),
    );
}

fn library(painter: &Painter, rect: Rect, color: Color32) {
    rounded_rect(
        painter, rect, 3.0, 4.0, 6.0, 16.0, 1.5, color, false, 1.8,
    );
    rounded_rect(
        painter, rect, 11.0, 4.0, 10.0, 7.0, 1.5, color, false, 1.8,
    );
    rounded_rect(
        painter, rect, 11.0, 13.0, 10.0, 7.0, 1.5, color, false, 1.8,
    );
}

fn handlers(painter: &Painter, rect: Rect, color: Color32) {
    let path = [
        (8.0, 4.0),
        (16.0, 4.0),
        (18.7, 5.1),
        (20.0, 8.0),
        (20.0, 11.0),
        (18.8, 13.3),
        (16.0, 15.0),
        (15.0, 15.0),
        (13.5, 19.0),
        (8.5, 19.0),
        (7.0, 15.0),
        (6.0, 15.0),
        (3.2, 13.3),
        (2.0, 11.0),
        (2.0, 8.0),
        (3.3, 5.1),
        (6.0, 4.0),
        (8.0, 4.0),
    ];

    polyline(painter, rect, &path, color, 1.8, true);
    polyline(painter, rect, &[(9.0, 9.0), (11.0, 9.0)], color, 1.8, false);
    polyline(painter, rect, &[(14.0, 9.0), (15.0, 9.0)], color, 1.8, false);
}

fn friends(painter: &Painter, rect: Rect, color: Color32) {
    circle_stroke(painter, rect, 9.0, 8.0, 3.5, color, 1.8);
    circle_stroke(painter, rect, 17.5, 9.0, 2.5, color, 1.8);

    polyline(
        painter,
        rect,
        &[
            (3.0, 19.0),
            (3.2, 17.1),
            (4.2, 15.6),
            (6.0, 14.5),
            (9.0, 14.0),
            (12.0, 14.5),
            (13.8, 15.6),
            (14.8, 17.1),
            (15.0, 19.0),
        ],
        color,
        1.8,
        false,
    );

    polyline(
        painter,
        rect,
        &[
            (16.0, 14.3),
            (17.6, 14.5),
            (19.2, 15.4),
            (20.2, 17.0),
            (20.5, 19.0),
        ],
        color,
        1.8,
        false,
    );
}

fn doctor(painter: &Painter, rect: Rect, color: Color32) {
    polyline(
        painter,
        rect,
        &[
            (12.0, 3.0),
            (19.0, 6.0),
            (19.0, 12.0),
            (18.4, 14.5),
            (17.0, 17.0),
            (14.8, 19.2),
            (12.0, 21.0),
            (9.2, 19.2),
            (7.0, 17.0),
            (5.6, 14.5),
            (5.0, 12.0),
            (5.0, 6.0),
            (12.0, 3.0),
        ],
        color,
        1.8,
        false,
    );

    polyline(painter, rect, &[(12.0, 9.0), (12.0, 13.0)], color, 1.8, false);
    painter.circle_filled(point(rect, 12.0, 16.0), scale(rect) * 0.45, color);
}

fn settings(painter: &Painter, rect: Rect, color: Color32) {
    let mut gear = Vec::with_capacity(24);

    for i in 0..16 {
        let angle = -std::f32::consts::FRAC_PI_2
            + i as f32 * std::f32::consts::TAU / 16.0;
        let radius_value = if i % 2 == 0 { 9.0 } else { 7.6 };
        gear.push((
            12.0 + radius_value * angle.cos(),
            12.0 + radius_value * angle.sin(),
        ));
    }

    polyline(painter, rect, &gear, color, 1.8, true);
    circle_stroke(painter, rect, 12.0, 12.0, 3.2, color, 1.8);
}

fn search(painter: &Painter, rect: Rect, color: Color32) {
    circle_stroke(painter, rect, 11.0, 11.0, 7.0, color, 2.0);
    polyline(
        painter,
        rect,
        &[(16.0, 16.0), (20.0, 20.0)],
        color,
        2.0,
        false,
    );
}

fn filter(painter: &Painter, rect: Rect, color: Color32) {
    // Matches ui-proto/index.html:119 (<path d="M4 6h16M7 12h10M10 18h4" />).
    for segment in [
        [(4.0, 6.0), (20.0, 6.0)],
        [(7.0, 12.0), (17.0, 12.0)],
        [(10.0, 18.0), (14.0, 18.0)],
    ] {
        polyline(painter, rect, &segment, color, 1.9, false);
    }
}

fn grid(painter: &Painter, rect: Rect, color: Color32) {
    let center = point(rect, 12.0, 12.0);
    let angle = -14.0_f32.to_radians();
    let half = 9.0;

    let corners = [
        (-half, -half),
        (half, -half),
        (half, half),
        (-half, half),
        (-half, -half),
    ];

    let rotated: Vec<(f32, f32)> = corners
        .iter()
        .map(|&(x, y)| {
            (
                12.0 + x * angle.cos() - y * angle.sin(),
                12.0 + x * angle.sin() + y * angle.cos(),
            )
        })
        .collect();

    polyline(painter, rect, &rotated, color, 1.7, false);

    for &(x, y) in &[(7.5, 7.5), (16.5, 16.5), (12.0, 12.0)] {
        let rotated_x = 12.0 + (x - 12.0) * angle.cos() - (y - 12.0) * angle.sin();
        let rotated_y = 12.0 + (x - 12.0) * angle.sin() + (y - 12.0) * angle.cos();
        painter.circle_filled(point(rect, rotated_x, rotated_y), scale(rect) * 1.0, color);
    }

    let _ = center;
}

fn mods(painter: &Painter, rect: Rect, color: Color32) {
    for line in [
        [(12., 3.), (12., 7.)],
        [(12., 17.), (12., 21.)],
        [(4.5, 7.5), (7.5, 9.5)],
        [(16.5, 14.5), (19.5, 16.5)],
        [(4.5, 16.5), (7.5, 14.5)],
        [(16.5, 9.5), (19.5, 7.5)],
    ] {
        polyline(painter, rect, &line, color, 1.8, false);
    }
    circle_stroke(painter, rect, 12., 12., 3.5, color, 1.8);
}

fn list(painter: &Painter, rect: Rect, color: Color32) {
    for y in [6., 12., 18.] {
        polyline(painter, rect, &[(4., y), (5., y)], color, 2., false);
        polyline(painter, rect, &[(9., y), (20., y)], color, 1.8, false);
    }
}

fn modes(painter: &Painter, rect: Rect, color: Color32) {
    let rotate = |x: f32, y: f32| {
        let a = (-14_f32).to_radians();
        (
            12. + (x - 12.) * a.cos() - (y - 12.) * a.sin(),
            12. + (x - 12.) * a.sin() + (y - 12.) * a.cos(),
        )
    };
    let p = [
        (7., 3.),
        (17., 3.),
        (21., 7.),
        (21., 17.),
        (17., 21.),
        (7., 21.),
        (3., 17.),
        (3., 7.),
    ]
    .map(|(x, y)| rotate(x, y));
    polyline(painter, rect, &p, color, 1.7, true);
    for (x, y) in [(7.5, 7.5), (16.5, 16.5), (12., 12.)] {
        let (x, y) = rotate(x, y);
        painter.circle_filled(point(rect, x, y), 1.5 * scale(rect), color);
    }
}

fn split(painter: &Painter, rect: Rect, color: Color32) {
    rounded_rect(painter, rect, 3.0, 4.0, 18.0, 16.0, 2.0, color, false, 1.8);
    polyline(
        painter,
        rect,
        &[(12.0, 4.5), (12.0, 19.5)],
        color,
        1.8,
        false,
    );
    painter.circle_filled(point(rect, 7.5, 12.0), scale(rect) * 1.1, color);
    painter.circle_filled(point(rect, 16.5, 12.0), scale(rect) * 1.1, color);
}

fn profiles(painter: &Painter, rect: Rect, color: Color32) {
    rounded_rect(painter, rect, 2.5, 5.0, 19.0, 14.0, 2.2, color, false, 1.8);
    circle_stroke(painter, rect, 8.8, 10.2, 2.1, color, 1.6);
    polyline(
        painter,
        rect,
        &[(5.6, 15.8), (6.8, 14.1), (8.8, 13.7), (10.8, 14.1), (12.0, 15.8)],
        color,
        1.6,
        false,
    );
    polyline(painter, rect, &[(14.2, 9.8), (18.4, 9.8)], color, 1.7, false);
    polyline(
        painter,
        rect,
        &[(14.2, 13.4), (17.4, 13.4)],
        color,
        1.7,
        false,
    );
}

fn diff(painter: &Painter, rect: Rect, color: Color32) {
    polyline(painter, rect, &[(12.0, 3.5), (12.0, 13.5)], color, 1.9, false);
    polyline(painter, rect, &[(7.0, 8.5), (17.0, 8.5)], color, 1.9, false);
    polyline(painter, rect, &[(7.0, 19.0), (17.0, 19.0)], color, 1.9, false);
}

fn devices(painter: &Painter, rect: Rect, color: Color32) {
    // Monitor / laptop + handheld phone, echoing ui-proto/app.js deviceIconSvg.
    rounded_rect(painter, rect, 2.5, 5.0, 12.5, 9.5, 1.6, color, false, 1.8);
    polyline(painter, rect, &[(5.5, 18.0), (12.0, 18.0)], color, 1.8, false);
    polyline(painter, rect, &[(8.75, 14.5), (8.75, 18.0)], color, 1.8, false);
    rounded_rect(painter, rect, 16.5, 7.5, 5.2, 11.0, 1.5, color, false, 1.8);
    polyline(
        painter,
        rect,
        &[(18.6, 16.2), (19.6, 16.2)],
        color,
        1.6,
        false,
    );
}

fn dice(painter: &Painter, rect: Rect, color: Color32) {
    // Matches ui-proto/index.html:115 tilted rounded die with diagonal 3 pips.
    let angle = (-14.0_f32).to_radians();
    let rotate = |x: f32, y: f32| {
        (
            12.0 + (x - 12.0) * angle.cos() - (y - 12.0) * angle.sin(),
            12.0 + (x - 12.0) * angle.sin() + (y - 12.0) * angle.cos(),
        )
    };
    let contour = [
        (7.0, 3.0),
        (17.0, 3.0),
        (19.8, 4.2),
        (21.0, 7.0),
        (21.0, 17.0),
        (19.8, 19.8),
        (17.0, 21.0),
        (7.0, 21.0),
        (4.2, 19.8),
        (3.0, 17.0),
        (3.0, 7.0),
        (4.2, 4.2),
    ]
    .map(|(x, y)| rotate(x, y));
    polyline(painter, rect, &contour, color, 1.8, true);
    for (x, y) in [(7.5, 7.5), (12.0, 12.0), (16.5, 16.5)] {
        let (rx, ry) = rotate(x, y);
        painter.circle_filled(point(rect, rx, ry), scale(rect) * 1.45, color);
    }
}

fn collections(painter: &Painter, rect: Rect, color: Color32) {
    // Stacked deck cards representing TesselGG collections ("Mazos").
    rounded_rect(painter, rect, 3.0, 8.5, 14.0, 12.0, 2.0, color, false, 1.8);
    polyline(
        painter,
        rect,
        &[(6.5, 8.5), (6.5, 5.5), (19.0, 5.5), (19.0, 16.5), (17.0, 16.5)],
        color,
        1.7,
        false,
    );
    polyline(
        painter,
        rect,
        &[(6.5, 12.8), (13.5, 12.8)],
        color,
        1.6,
        false,
    );
    polyline(
        painter,
        rect,
        &[(6.5, 16.2), (11.0, 16.2)],
        color,
        1.6,
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_requested_keys_are_present() {
        for key in [
            "library",
            "handlers",
            "mods",
            "friends",
            "doctor",
            "settings",
            "search",
            "filter",
            "grid",
            "list",
        ] {
            assert!(KEYS.contains(&key));
        }
        assert_eq!(KEYS.len(), 10);
    }

    #[test]
    fn viewbox_24_maps_to_rect_bounds() {
        let rect = Rect::from_min_max(Pos2::new(10.0, 20.0), Pos2::new(110.0, 220.0));

        assert_eq!(point(rect, 0.0, 0.0), rect.left_top());
        assert_eq!(point(rect, 24.0, 24.0), rect.right_bottom());
    }

    #[test]
    fn geometry_preserves_linear_scaling() {
        let rect = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(240.0, 120.0));
        let a = point(rect, 6.0, 6.0);
        let b = point(rect, 18.0, 18.0);

        assert_eq!(a, Pos2::new(60.0, 30.0));
        assert_eq!(b, Pos2::new(180.0, 90.0));
    }

    #[test]
    fn stroke_scale_uses_uniform_viewbox_scale() {
        let rect = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(240.0, 120.0));
        assert_eq!(scale(rect), 5.0);
        assert_eq!(stroke(rect, 1.8, Color32::WHITE).width, 9.0);
    }

    #[test]
    fn extended_icons_emit_geometry() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(24.0, 24.0));
        for key in KEYS.into_iter().chain(EXTENDED_KEYS) {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(rect),
                    ..Default::default()
                },
                |ui| {
                    paint(ui, key, rect, Color32::WHITE);
                },
            );
            out.textures_delta.clear();
            assert!(!out.shapes.is_empty(), "icon '{key}' produced no shapes");
        }
    }
}
