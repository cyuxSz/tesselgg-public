//! U7 dashboard chrome. All interactions below only change in-memory example state.
use super::{
    cards,
    model::{Section, State},
};
use eframe::egui::{
    self, Align, Align2, Button, Color32, FontId, Frame, Id, Layout, RichText, Sense, Stroke, Ui,
    Vec2, pos2, vec2,
};

const CANVAS: Color32 = Color32::from_rgb(14, 17, 21);
const PANEL: Color32 = Color32::from_rgb(22, 27, 34);
const SURFACE: Color32 = Color32::from_rgb(21, 26, 34);
const INSET: Color32 = Color32::from_rgb(31, 39, 51);
const EDGE: Color32 = Color32::from_rgb(45, 57, 73);
const MUTED: Color32 = Color32::from_rgb(155, 170, 191);
const TEXT: Color32 = Color32::from_rgb(236, 240, 245);
const ACCENT: Color32 = Color32::from_rgb(199, 75, 23);
const ORANGE: Color32 = Color32::from_rgb(252, 136, 83);
const OPEN: &str = "tessel_u7_session_open";
const PREFS: &str = "tessel_u7_shell_preferences";
const BREAKPOINT: f32 = 900.0;
const MODES: [&str; 3] = ["Pantalla dividida", "Multi-instancia aislada", "Un jugador"];
const MIN_SEATS: u8 = 1;
const MAX_SEATS: u8 = 8;

#[derive(Clone)]
struct Preferences {
    search: bool,
    host: bool,
    ram: u8,
    cpu: u8,
    mode: usize,
    profile: Option<usize>,
    extra_pads: [bool; 5],
    last: Option<(usize, u8, usize)>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            search: false,
            host: true,
            ram: 8,
            cpu: 6,
            mode: 0,
            profile: None,
            extra_pads: [false; 5],
            last: None,
        }
    }
}

fn row_text(x: impl Into<String>, size: f32) -> RichText {
    RichText::new(x).size(size).color(TEXT)
}
fn muted(x: impl Into<String>) -> RichText {
    RichText::new(x).size(12.0).color(MUTED)
}
fn box_frame(color: Color32) -> Frame {
    Frame::new()
        .fill(color)
        .stroke(Stroke::new(1.0, EDGE))
        .corner_radius(8)
        .inner_margin(10)
}
fn button(ui: &mut Ui, title: &str, on: bool, size: Vec2) -> egui::Response {
    let fill = if on {
        Color32::from_rgb(54, 37, 31)
    } else {
        PANEL
    };
    let ink = if on { ORANGE } else { TEXT };
    ui.add_sized(
        size,
        Button::new(RichText::new(title).size(12.0).strong().color(ink))
            .fill(fill)
            .corner_radius(6)
            .stroke(Stroke::new(1.0, if on { ACCENT } else { EDGE })),
    )
}
fn open(ctx: &egui::Context, value: bool) {
    ctx.data_mut(|d| d.insert_temp(Id::unique(OPEN), value));
}
fn navigate(state: &mut State, ctx: &egui::Context, section: Section) {
    state.section = section;
    if section == Section::Library {
        state.collection = None;
    }
    open(ctx, section == Section::Couch);
}
fn skin(ui: &mut Ui) {
    let vis = ui.visuals_mut();
    vis.override_text_color = Some(TEXT);
    vis.panel_fill = CANVAS;
    vis.window_fill = PANEL;
    vis.extreme_bg_color = CANVAS;
    vis.selection.bg_fill = ACCENT;
    vis.widgets.active.bg_fill = ACCENT;
    vis.widgets.active.fg_stroke.color = TEXT;
    vis.widgets.hovered.bg_fill = INSET;
    vis.widgets.inactive.bg_fill = INSET;
    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
}
fn nav_icon(section: Section, center: egui::Pos2, color: Color32) -> Vec<egui::Shape> {
    use egui::{Rect, Shape, StrokeKind};
    let stroke = Stroke::new(1.55, color);
    let point = |x, y| center + vec2(x, y);
    let outline = |x0, y0, x1, y1| {
        Shape::rect_stroke(
            Rect::from_min_max(point(x0, y0), point(x1, y1)),
            2,
            stroke,
            StrokeKind::Inside,
        )
    };
    let line = |x0, y0, x1, y1| Shape::line_segment([point(x0, y0), point(x1, y1)], stroke);
    let dot = |x, y| Shape::circle_filled(point(x, y), 1.0, color);
    match section {
        Section::Library => vec![
            outline(-8., -8., 8., 8.),
            line(-2.5, -7., -2.5, 7.),
            line(-2.5, 1., 7., 1.),
        ],
        Section::Collections => vec![
            outline(-8., -4., 8., 7.),
            line(-6., -5.5, -6., -7.),
            line(-6., -7., 6., -7.),
            line(6., -7., 6., -5.5),
            line(-2., 0., 2., 0.),
        ],
        Section::Couch => vec![
            Shape::circle_stroke(point(0., -4.), 2.6, stroke),
            Shape::circle_stroke(point(5.9, -2.), 2.2, stroke),
            egui::epaint::QuadraticBezierShape::from_points_stroke(
                [point(-5.5, 7.), point(0., -2.), point(5.5, 7.)],
                false,
                Color32::TRANSPARENT,
                stroke,
            )
            .into(),
            egui::epaint::QuadraticBezierShape::from_points_stroke(
                [point(4.5, 2.), point(8., 2.), point(9., 6.)],
                false,
                Color32::TRANSPARENT,
                stroke,
            )
            .into(),
        ],
        Section::Devices => vec![
            outline(-9., -5., 9., 6.),
            line(-6.5, 0., -2., 0.),
            line(-4.25, -2.2, -4.25, 2.2),
            dot(4., -1.8),
            dot(6., 1.3),
        ],
    }
}
fn nav_item(ui: &mut Ui, s: &mut State, section: Section, title: &str, compact: bool) {
    let active = s.section == section;
    let res = button(
        ui,
        if compact { title } else { "" },
        active,
        if compact {
            vec2(68.0, 31.0)
        } else {
            vec2(40.0, 42.0)
        },
    )
    .on_hover_text(title)
    .accessible_name(title);
    if !compact {
        let color = if active {
            ORANGE
        } else if res.hovered() || res.has_focus() {
            TEXT
        } else {
            MUTED
        };
        ui.painter()
            .extend(nav_icon(section, res.rect.center(), color));
    }
    if res.clicked() {
        navigate(s, ui.ctx(), section);
    }
}
fn rail(ui: &mut Ui, s: &mut State, compact: bool) {
    let body = |ui: &mut Ui, s: &mut State| {
        nav_item(ui, s, Section::Library, "Biblioteca", compact);
        nav_item(ui, s, Section::Collections, "Colecciones", compact);
        nav_item(ui, s, Section::Couch, "Sesión", compact);
        nav_item(ui, s, Section::Devices, "Dispositivos", compact);
    };
    if compact {
        ui.horizontal_wrapped(|ui| {
            body(ui, s);
        });
    } else {
        ui.vertical_centered(|ui| {
            ui.add_space(8.0);
            let (r, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
            for (i, col) in [TEXT, ACCENT, Color32::from_gray(140), TEXT]
                .into_iter()
                .enumerate()
            {
                let min = r.min + vec2((i % 2) as f32 * 11.0, (i / 2) as f32 * 11.0);
                ui.painter()
                    .rect_filled(egui::Rect::from_min_size(min, vec2(9.0, 9.0)), 2.0, col);
            }
            ui.add_space(16.0);
            body(ui, s);
            ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                ui.label(muted("v0.1"));
                ui.label(muted("LOCAL"));
            });
        });
    }
}
fn toolbar(ui: &mut Ui, s: &mut State, p: &mut Preferences, compact: bool) {
    ui.horizontal_wrapped(|ui| {
        if button(ui, "Buscar", p.search, vec2(62.0, 30.0)).clicked() {
            p.search = !p.search;
        }
        if p.search {
            let width = ui.available_width().clamp(72., 150.);
            ui.add(
                egui::TextEdit::singleline(&mut s.query)
                    .hint_text("Buscar un juego…")
                    .desired_width(width),
            );
        }
        ui.menu_button("Modos", |ui| {
            for (i, name) in MODES.iter().enumerate() {
                if ui.selectable_label(p.mode == i, *name).clicked() {
                    p.mode = i;
                    ui.close();
                }
            }
        });
        ui.menu_button("Filtros", |ui| {
            ui.checkbox(&mut s.installed_only, "Solo instalados");
            ui.separator();
            if ui
                .selectable_label(s.collection.is_none(), "Todos los juegos")
                .clicked()
            {
                s.collection = None;
                ui.close();
            }
            let mut decks: Vec<&'static str> = s.games.iter().map(|g| g.deck).collect();
            decks.sort_unstable();
            decks.dedup();
            for deck in decks {
                if ui
                    .selectable_label(s.collection == Some(deck), deck)
                    .clicked()
                {
                    s.collection = Some(deck);
                    ui.close();
                }
            }
        });
        let is_open = ui
            .ctx()
            .data_mut(|d| d.get_temp::<bool>(Id::unique(OPEN)))
            .unwrap_or(!compact);
        if !is_open
            && button(
                ui,
                if compact { "Sesión" } else { "Abrir tablero" },
                false,
                vec2(75., 30.),
            )
            .clicked()
        {
            open(ui.ctx(), true);
        }
    });
}
fn library_pane(ui: &mut Ui, s: &mut State, p: &mut Preferences, compact: bool) {
    toolbar(ui, s, p, compact);
    ui.separator();
    egui::ScrollArea::vertical()
        .id_salt("tessel-u7-main")
        .auto_shrink([false, false])
        .show(ui, |ui| match s.section {
            Section::Library => cards::library(ui, s),
            Section::Collections => {
                ui.heading("Colecciones");
                ui.label(muted("Elige un mazo para ver sus juegos."));
                ui.add_space(8.);
                let mut decks: Vec<&'static str> = s.games.iter().map(|g| g.deck).collect();
                decks.sort_unstable();
                decks.dedup();
                for d in decks {
                    let total = s.games.iter().filter(|g| g.in_collection(d)).count();
                    let width = ui.available_width();
                    if button(
                        ui,
                        &format!("{d}   ·   {total} juegos"),
                        false,
                        vec2(width, 42.),
                    )
                    .clicked()
                    {
                        s.collection = Some(d);
                        s.section = Section::Library;
                    }
                }
            }
            Section::Couch => {
                ui.heading("Sesión local");
                ui.label(muted(
                    "Organiza los puestos y prueba el recorrido sin iniciar ningún juego.",
                ));
                if ui.button("Abrir tablero de sesión").clicked() {
                    open(ui.ctx(), true);
                }
            }
            Section::Devices => devices(ui, s, p),
        });
}
fn devices(ui: &mut Ui, s: &mut State, p: &mut Preferences) {
    ui.heading("Dispositivos");
    ui.label(muted(
        "Banco de prueba local · No se detectan ni se conectan dispositivos reales.",
    ));
    ui.add_space(8.);
    box_frame(SURFACE).show(ui, |ui| {
        ui.label(row_text("Mando M1", 16.).strong());
        ui.label(muted(if s.device_linked {
            "Vinculado en esta demo."
        } else {
            "Sin vincular en esta demo."
        }));
        if ui
            .button(if s.device_linked {
                "Desvincular mando de prueba"
            } else {
                "Vincular mando de prueba"
            })
            .clicked()
        {
            s.device_linked = !s.device_linked;
            if !s.device_linked {
                s.connected = false;
            }
            s.notice = if s.device_linked {
                "Mando de prueba conectado."
            } else {
                "Mando de prueba desconectado."
            }
            .to_owned();
        }
    });
    ui.add_space(8.);
    seat_controls(ui, s);
    avatars(ui, s, p);
    if s.seats > 3 {
        for seat in 3..usize::from(s.seats.min(MAX_SEATS)) {
            let checked = &mut p.extra_pads[seat - 3];
            if ui
                .checkbox(
                    checked,
                    format!("P{} · Asignar mando de prueba {}", seat + 1, seat - 1),
                )
                .changed()
            {
                if !*checked {
                    s.connected = false;
                }
                s.notice = format!("Asignación de P{} actualizada solo en esta demo.", seat + 1);
            }
        }
    }
    if ui.button("Volver al tablero").clicked() {
        s.section = Section::Couch;
        open(ui.ctx(), true);
    }
}
fn seat_controls(ui: &mut Ui, s: &mut State) {
    s.seats = s.seats.clamp(MIN_SEATS, MAX_SEATS);
    ui.horizontal(|ui| {
        ui.label(muted("Jugadores"));
        if ui
            .add_enabled(s.seats > MIN_SEATS, Button::new("−"))
            .on_hover_text("Quitar un puesto de prueba")
            .clicked()
        {
            s.seats -= 1;
        }
        ui.label(row_text(s.seats.to_string(), 13.).strong());
        if ui
            .add_enabled(s.seats < MAX_SEATS, Button::new("+"))
            .on_hover_text("Añadir un puesto de prueba")
            .clicked()
        {
            s.seats += 1;
        }
    });
}
const AVATAR_NAMES: [&str; 8] = [
    "Teléfono",
    "M1",
    "Teclado",
    "Revisar",
    "Revisar",
    "Revisar",
    "Revisar",
    "Revisar",
];
const AVATAR_COLORS: [Color32; 8] = [
    Color32::from_rgb(233, 132, 94),
    Color32::from_rgb(125, 179, 235),
    Color32::from_rgb(87, 196, 165),
    Color32::from_rgb(229, 181, 94),
    Color32::from_rgb(169, 151, 217),
    Color32::from_rgb(214, 140, 175),
    Color32::from_rgb(159, 197, 127),
    Color32::from_rgb(130, 202, 221),
];
fn avatar_icon(ui: &Ui, center: egui::Pos2, seat: usize, color: Color32) {
    let pen = Stroke::new(1.7, color);
    let at = |x: f32, y: f32| center + vec2(x, y);
    let paint = ui.painter();
    let line = |a, b| {
        paint.line_segment([a, b], pen);
    };
    match seat {
        0 => {
            paint.circle_stroke(at(0., -4.), 4., pen);
            line(at(-7., 7.), at(-4., 3.));
            line(at(-4., 3.), at(4., 3.));
            line(at(4., 3.), at(7., 7.));
        }
        1 => {
            let r = egui::Rect::from_center_size(center, vec2(15., 11.));
            paint.rect_stroke(r, 2., pen, egui::StrokeKind::Inside);
            line(at(0., -6.), at(0., -9.));
            paint.circle_filled(at(-3., 0.), 1.5, color);
            paint.circle_filled(at(3., 0.), 1.5, color);
        }
        2 => {
            let pts = [
                (-8., -6.),
                (-3., -3.),
                (3., -3.),
                (8., -6.),
                (8., 2.),
                (4., 7.),
                (-4., 7.),
                (-8., 2.),
                (-8., -6.),
            ];
            for pair in pts.windows(2) {
                line(at(pair[0].0, pair[0].1), at(pair[1].0, pair[1].1));
            }
            paint.circle_filled(at(-3., 0.), 1., color);
            paint.circle_filled(at(3., 0.), 1., color);
        }
        _ => {
            let marks = ["!", "?", "*", "+", "~"];
            paint.text(
                center,
                Align2::CENTER_CENTER,
                marks[(seat - 3) % marks.len()],
                FontId::proportional(19.),
                color,
            );
        }
    }
}
fn seat_label(s: &State, p: &Preferences, i: usize) -> &'static str {
    const PAD_NAMES: [&str; 5] = ["M2", "M3", "M4", "M5", "M6"];
    match i {
        1 if !s.device_linked => "Revisar",
        3..=7 if p.extra_pads[i - 3] => PAD_NAMES[i - 3],
        _ => AVATAR_NAMES.get(i).copied().unwrap_or("Revisar"),
    }
}
fn needs_assignment(s: &State, p: &Preferences) -> bool {
    (0..usize::from(s.seats.min(MAX_SEATS))).any(|i| seat_label(s, p, i) == "Revisar")
}
fn avatars(ui: &mut Ui, s: &mut State, p: &mut Preferences) {
    let count = usize::from(s.seats.clamp(MIN_SEATS, MAX_SEATS));
    let cols = count.min(if ui.available_width() < 220.0 { 2 } else { 4 });
    let stride = ui.spacing().item_spacing.x;
    let w = ((ui.available_width() - stride * (cols - 1) as f32) / cols as f32).max(30.);
    for first in (0..count).step_by(cols) {
        ui.horizontal(|ui| {
            for seat in first..(first + cols).min(count) {
                let (r, hit) = ui.allocate_exact_size(vec2(w, 68.), Sense::click());
                let c = AVATAR_COLORS[seat];
                let at = pos2(r.center().x, r.top() + 22.);
                ui.painter().circle_filled(
                    at,
                    18.,
                    Color32::from_rgb(c.r() / 4 + 12, c.g() / 4 + 12, c.b() / 4 + 12),
                );
                ui.painter().circle_stroke(
                    at,
                    18.,
                    Stroke::new(
                        if p.profile == Some(seat) || hit.hovered() {
                            2.
                        } else {
                            1.
                        },
                        c,
                    ),
                );
                avatar_icon(ui, at, seat, c);
                let label = seat_label(s, p, seat);
                ui.painter().text(
                    pos2(r.center().x, r.top() + 52.),
                    Align2::CENTER_CENTER,
                    format!("P{} · {}", seat + 1, label),
                    FontId::proportional(10.),
                    if label == "Revisar" { ORANGE } else { TEXT },
                );
                let hit = hit
                    .on_hover_text(format!("Perfil de prueba P{}: {label}", seat + 1))
                    .accessible_name(format!("Perfil P{}, {label}", seat + 1));
                if hit.clicked() {
                    p.profile = Some(seat);
                }
            }
        });
    }
    if let Some(i) = p.profile.filter(|i| *i < count) {
        ui.horizontal_wrapped(|ui| {
            let label = seat_label(s, p, i);
            ui.label(muted(format!("Perfil P{} · {}", i + 1, label)));
            if ui.small_button("Cerrar perfil").clicked() {
                p.profile = None;
            }
        });
    }
}
fn status(ui: &mut Ui, s: &State, p: &Preferences) {
    let missing = needs_assignment(s, p);
    let (title, desc, col) = if missing {
        (
            "Falta algo",
            "Conecta un mando o cambia de dispositivo",
            Color32::from_rgb(224, 105, 120),
        )
    } else if s.connected {
        (
            "Sesión de prueba activa",
            "Todo ocurre en memoria",
            Color32::from_rgb(86, 191, 152),
        )
    } else {
        (
            "Sin verificar",
            "Comprueba la conexión de prueba",
            Color32::from_rgb(233, 174, 56),
        )
    };
    Frame::new()
        .fill(Color32::from_rgb(
            col.r() / 5 + 14,
            col.g() / 5 + 14,
            col.b() / 5 + 14,
        ))
        .corner_radius(6)
        .inner_margin(8)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(8., 14.), Sense::hover());
                ui.painter().circle_filled(rect.center(), 3.4, col);
                ui.label(row_text(title, 12.).color(col).strong());
            });
            ui.label(muted(desc));
        });
}
fn setting_value(ui: &mut Ui, name: &str, value: String) {
    ui.horizontal(|ui| {
        ui.label(muted(name).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(row_text(value, 12.));
        });
    });
}
fn settings(ui: &mut Ui, s: &State, p: &mut Preferences) {
    ui.label(muted("Rol de sesión").strong());
    ui.horizontal(|ui| {
        let w = ((ui.available_width() - ui.spacing().item_spacing.x) / 2.).max(1.);
        if button(ui, "Host", p.host, vec2(w, 34.)).clicked() {
            p.host = true;
        }
        if button(ui, "Guest", !p.host, vec2(w, 34.)).clicked() {
            p.host = false;
        }
    });
    setting_value(ui, "Límite RAM", format!("{} GB", p.ram));
    ui.spacing_mut().slider_width = ui.available_width().max(1.);
    ui.add(egui::Slider::new(&mut p.ram, 2..=32).show_value(false))
        .on_hover_text("Límite simulado; no reserva memoria");
    setting_value(ui, "Hilos CPU", format!("{} hilos", p.cpu));
    ui.add(egui::Slider::new(&mut p.cpu, 1..=16).show_value(false))
        .on_hover_text("No modifica procesos ni afinidad");
    ui.label(muted("Tipo de lanzamiento").strong());
    egui::ComboBox::from_id_salt("u7-launch-mode")
        .width(ui.available_width())
        .selected_text(MODES[p.mode])
        .show_ui(ui, |ui| {
            for (i, m) in MODES.iter().enumerate() {
                ui.selectable_value(&mut p.mode, i, *m);
            }
        });
    ui.label(muted(format!(
        "{} jugadores · {} mandos de prueba",
        s.seats,
        usize::from(s.device_linked && s.seats >= 2)
            + p.extra_pads
                .iter()
                .take(usize::from(s.seats.saturating_sub(3)))
                .filter(|b| **b)
                .count()
    )));
}
fn launch(ui: &mut Ui, s: &mut State, p: &mut Preferences) {
    let blocked = needs_assignment(s, p);
    let installed = s
        .games
        .get(s.selected)
        .is_some_and(|g| g.installed_in(s.collection));
    let name = if !installed {
        "Ver disponibilidad"
    } else if blocked {
        "Revisar dispositivos"
    } else if s.connected {
        "Terminar prueba"
    } else {
        "Jugar"
    };
    if ui
        .add_sized(
            vec2(ui.available_width(), 42.),
            Button::new(row_text(name, 14.).strong())
                .fill(ACCENT)
                .corner_radius(6),
        )
        .on_hover_text("Simulación: no abre ni instala juegos")
        .clicked()
    {
        if !installed {
            s.notice =
                "No instalado en esta colección de prueba. Esta demo no descarga ni abre tiendas."
                    .to_owned();
        } else if blocked {
            navigate(s, ui.ctx(), Section::Devices);
        } else {
            s.connected = !s.connected;
            if s.connected {
                p.last = Some((s.selected, s.seats, p.mode));
            }
            s.notice = if s.connected {
                "Sesión simulada. No se ha iniciado el juego."
            } else {
                "Sesión simulada terminada."
            }
            .to_owned();
        }
    }
}
fn session_panel(ui: &mut Ui, s: &mut State, p: &mut Preferences, compact: bool) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(row_text("Tablero de sesión", 15.).strong());
            if !compact {
                ui.label(muted("Preparación local"));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if button(ui, "×", false, vec2(32., 32.))
                .on_hover_text("Cerrar tablero de sesión")
                .clicked()
            {
                open(ui.ctx(), false);
                if s.section == Section::Couch {
                    s.section = Section::Library;
                }
            }
        });
    });
    ui.separator();
    egui::ScrollArea::vertical()
        .id_salt("u7-session")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if s.games.get(s.selected).is_none() {
                ui.label(muted("Selecciona un juego en Biblioteca."));
                return;
            }
            box_frame(SURFACE).show(ui, |ui| {
                let narrow = compact || ui.available_width() < 470.;
                if narrow {
                    ui.horizontal(|ui| {
                        let g = &s.games[s.selected];
                        let (r, _) = ui.allocate_exact_size(vec2(68., 90.), Sense::hover());
                        cards::cover(ui, r, g);
                        ui.vertical(|ui| {
                            ui.label(row_text(g.title, 19.).strong());
                            ui.label(muted(format!(
                                "{} · {} h · {}",
                                g.deck, g.hours, g.last_played
                            )));
                            status(ui, s, p);
                        });
                    });
                    launch(ui, s, p);
                    settings(ui, s, p);
                } else {
                    let cover_w = (ui.available_width() * 0.44).clamp(155., 290.);
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            vec2(cover_w, 0.),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(cover_w);
                                ui.add_space(18.);
                                let (r, _) = ui.allocate_exact_size(
                                    vec2(cover_w, cover_w * 1.24),
                                    Sense::hover(),
                                );
                                cards::cover(ui, r, &s.games[s.selected]);
                                launch(ui, s, p);
                            },
                        );
                        ui.vertical(|ui| {
                            let g = &s.games[s.selected];
                            ui.label(row_text(g.title, 25.).strong());
                            ui.label(muted(format!(
                                "{} · {} · {} h · {}",
                                g.deck,
                                if g.installed {
                                    "Instalado"
                                } else {
                                    "No instalado"
                                },
                                g.hours,
                                g.last_played
                            )));
                            status(ui, s, p);
                            settings(ui, s, p);
                        });
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("Vista dividida").clicked() {
                        p.mode = 0;
                    }
                    if ui.small_button("Perfiles").clicked() {
                        p.profile = Some(0);
                    }
                    let last = p.last.filter(|(i, _, _)| *i < s.games.len());
                    if ui
                        .add_enabled(last.is_some(), Button::new("Repetir última"))
                        .clicked()
                    {
                        if let Some((i, n, m)) = last {
                            s.selected = i;
                            s.seats = n;
                            p.mode = m;
                            s.notice = "Configuración de prueba restaurada (sin iniciar juego)."
                                .to_owned();
                        }
                    }
                });
                ui.separator();
                seat_controls(ui, s);
                if ui.button("Asignar jugadores").clicked() {
                    navigate(s, ui.ctx(), Section::Devices);
                }
                ui.separator();
                avatars(ui, s, p);
                ui.label(muted("Demo local · perfiles, mandos y recursos simulados."));
                if !s.notice.is_empty() {
                    ui.label(muted(&s.notice));
                }
            });
        });
}
/// Render within an existing central Ui. Does not create a viewport, install hooks, or open files.
pub fn dashboard(ctx: &egui::Context, ui: &mut Ui, s: &mut State) {
    let mut prefs = ctx
        .data_mut(|d| d.get_temp::<Preferences>(Id::unique(PREFS)))
        .unwrap_or_default();
    let wide = ui.available_width() >= BREAKPOINT;
    let panel = ctx
        .data_mut(|d| d.get_temp::<bool>(Id::unique(OPEN)))
        .unwrap_or(wide);
    let before = s.selected;
    ui.scope(|ui| {
        skin(ui);
        if wide {
            let full = ui.available_size();
            let rail_w = 54.;
            let gap = 8.;
            let body = (full.x - rail_w - 2. * gap).max(1.);
            let side = if panel { (body * 0.545).min(780.) } else { 0. };
            let mid = (body - side - if panel { gap } else { 0. }).max(1.);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(rail_w, full.y),
                    Layout::top_down(Align::Center),
                    |ui| {
                        ui.set_width(rail_w);
                        ui.painter().rect_filled(ui.max_rect(), 0, PANEL);
                        rail(ui, s, false);
                    },
                );
                ui.allocate_ui_with_layout(vec2(mid, full.y), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(mid);
                    library_pane(ui, s, &mut prefs, false);
                });
                if panel {
                    ui.allocate_ui_with_layout(
                        vec2(side, full.y),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(side);
                            let r = ui.max_rect();
                            ui.painter().rect_filled(r, 0, PANEL);
                            ui.painter().line_segment(
                                [r.left_top(), r.left_bottom()],
                                Stroke::new(1., EDGE),
                            );
                            session_panel(ui, s, &mut prefs, false);
                        },
                    );
                }
            });
        } else {
            let area = ui.available_size();
            let content_h = (area.y - 52.).max(1.);
            ui.allocate_ui_with_layout(
                vec2(area.x, content_h),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_max_height(content_h);
                    if panel {
                        session_panel(ui, s, &mut prefs, true);
                    } else {
                        library_pane(ui, s, &mut prefs, true);
                    }
                },
            );
            ui.separator();
            rail(ui, s, true);
        }
    });
    if s.selected != before {
        s.connected = false;
        open(ctx, true);
    }
    ctx.data_mut(|d| d.insert_temp(Id::unique(PREFS), prefs));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigation_can_open_and_close_session_without_losing_fixture_selection() {
        let ctx = egui::Context::default();
        let mut s = State::default();
        let selected = s.selected;
        navigate(&mut s, &ctx, Section::Couch);
        assert!(s.section == Section::Couch);
        assert_eq!(
            ctx.data_mut(|d| d.get_temp::<bool>(Id::unique(OPEN))),
            Some(true)
        );
        navigate(&mut s, &ctx, Section::Devices);
        assert_eq!(
            ctx.data_mut(|d| d.get_temp::<bool>(Id::unique(OPEN))),
            Some(false)
        );
        assert_eq!(s.selected, selected);
    }
    #[test]
    fn defaults_match_reference_without_system_side_effects() {
        let p = Preferences::default();
        assert_eq!((p.ram, p.cpu, p.mode), (8, 6, 0));
        assert!(p.host);
        assert!(p.last.is_none());
    }
    #[test]
    fn desktop_and_compact_sections_paint_with_synthetic_state() {
        for &(width, height) in &[(1280., 800.), (375., 812.)] {
            for section in [
                Section::Library,
                Section::Collections,
                Section::Couch,
                Section::Devices,
            ] {
                let ctx = egui::Context::default();
                let mut s = State::default();
                navigate(&mut s, &ctx, section);
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(width, height),
                    )),
                    ..Default::default()
                };
                let out = ctx.run_ui(input, |ui| dashboard(&ctx, ui, &mut s));
                assert!(!out.shapes.is_empty());
                out.drop_without_applying_deltas();
            }
        }
    }
    #[test]
    fn extra_seats_can_be_assigned_and_unassigned_without_a_device() {
        let mut p = Preferences::default();
        let mut s = State::default();
        s.seats = 8;
        s.device_linked = true;
        assert!(needs_assignment(&s, &p));
        p.extra_pads.fill(true);
        assert!(!needs_assignment(&s, &p));
        p.extra_pads[4] = false;
        assert!(needs_assignment(&s, &p));
        assert_eq!(seat_label(&s, &p, 7), "Revisar");
        s.seats = 1;
        s.device_linked = false;
        assert!(!needs_assignment(&s, &p));
    }
    #[test]
    fn all_four_navigation_icons_are_distinct_geometry_and_require_no_glyphs() {
        let sections = [
            Section::Library,
            Section::Collections,
            Section::Couch,
            Section::Devices,
        ];
        let icons = sections.map(|section| nav_icon(section, egui::Pos2::ZERO, TEXT));
        for (i, icon) in icons.iter().enumerate() {
            assert!(!icon.is_empty());
            assert!(
                icon.iter()
                    .all(|shape| !matches!(shape, egui::Shape::Text(_)))
            );
            assert!(icons[..i].iter().all(|earlier| earlier != icon));
        }
    }
    #[test]
    fn every_supported_seat_has_a_badge() {
        assert_eq!(AVATAR_NAMES.len(), usize::from(MAX_SEATS));
        assert_eq!(AVATAR_COLORS.len(), AVATAR_NAMES.len());
    }
}
