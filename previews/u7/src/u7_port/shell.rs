//! U7 dashboard chrome. All interactions below only change in-memory example state.
#[path = "shell_modes.rs"]
mod shell_modes;
#[path = "shell_seats.rs"]
mod shell_seats;

use super::{
    atmosphere::{self, Palette},
    cards, icons,
    model::{Section, State, catalog_bridge::CompatStatus},
    routes, view,
};
use eframe::egui::{
    self, Align, Align2, Button, Color32, CornerRadius, FontId, Frame, Id, Key, Layout, RichText,
    Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use shell_modes::{ModesState, PaletteAction, PaletteState};
use shell_seats::{
    ConnectionState, MAX_SEATS, MIN_SEATS, MODES, SeatState, clear_modal_anim, draw_diff_modal,
    draw_profiles_modal, draw_seat_dock, draw_seat_editor_modal, draw_split_screen_modal,
};
use std::time::Duration;

const OPEN: &str = "tessel_u7_session_open";
const PREFS: &str = "tessel_u7_shell_preferences";
const BREAKPOINT: f32 = 900.0;
const FOCUS_STACK: &str = "u7-focus-stack";
const SETTINGS: &str = "u7-settings";
const SETTINGS_RECT: &str = "u7-settings-rect";
const MODES_OPEN: &str = "u7-modes-open";
const PALETTE_OPEN: &str = "u7-palette-open";
const SPLIT_OPEN: &str = "u7-split-open";
const PROFILES_OPEN: &str = "u7-profiles-open";
const DIFF_OPEN: &str = "u7-diff-open";
const SEAT_EDITOR_OPEN: &str = "u7-seat-editor-open";
const DRAWER_ANIM: &str = "u7-drawer-anim";
/// Modales en primer plano, con la clave de su animación de entrada.
const MODALS: [(&str, &str); 6] = [
    (SEAT_EDITOR_OPEN, "seat-editor"),
    (SPLIT_OPEN, "split-screen"),
    (PROFILES_OPEN, "profiles"),
    (DIFF_OPEN, "diff"),
    (MODES_OPEN, "modes"),
    (PALETTE_OPEN, "palette"),
];

#[derive(Clone)]
struct Preferences {
    host: bool,
    ram: u8,
    cpu: u8,
    mode: usize,
    last_game: Option<usize>,
    seats: SeatState,
    modes: ModesState,
    palette: PaletteState,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            host: true,
            ram: 8,
            cpu: 6,
            mode: 0,
            last_game: None,
            seats: SeatState::default(),
            modes: ModesState::default(),
            palette: PaletteState::default(),
        }
    }
}

fn id_of(name: &str) -> Id {
    Id::unique(name)
}

fn is_overlay_open(ctx: &egui::Context, name: &str) -> bool {
    ctx.data(|d| d.get_temp::<bool>(id_of(name)))
        .unwrap_or(false)
}

fn set_overlay(ctx: &egui::Context, name: &str, value: bool) {
    let key = id_of(name);
    let was_open = ctx.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
    if name == SETTINGS && value != was_open {
        ctx.data_mut(|d| d.remove::<egui::Rect>(id_of(SETTINGS_RECT)));
    }
    if value && !was_open {
        let previous = ctx.memory(|m| m.focused());
        ctx.data_mut(|d| {
            let mut stack = d
                .get_temp::<Vec<(String, Option<Id>)>>(id_of(FOCUS_STACK))
                .unwrap_or_default();
            stack.retain(|(entry, _)| entry != name);
            stack.push((name.to_owned(), previous));
            d.insert_temp(id_of(FOCUS_STACK), stack);
        });
    }
    ctx.data_mut(|d| d.insert_temp(key, value));
    if !value && was_open {
        let restore = ctx.data_mut(|d| {
            let mut stack = d
                .get_temp::<Vec<(String, Option<Id>)>>(id_of(FOCUS_STACK))
                .unwrap_or_default();
            let popped = stack
                .iter()
                .rposition(|(entry, _)| entry == name)
                .map(|idx| stack.remove(idx).1)
                .flatten();
            d.insert_temp(id_of(FOCUS_STACK), stack);
            popped
        });
        if let Some(id) = restore {
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }
}

fn open(ctx: &egui::Context, value: bool) {
    set_overlay(ctx, OPEN, value);
}

fn navigate(state: &mut State, ctx: &egui::Context, section: Section) {
    state.section = section;
    if section == Section::Library {
        cards::select_storefront(ctx, state, None);
    }
    open(ctx, section == Section::Couch);
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8,
    )
}

fn row_text(x: impl Into<String>, size: f32, pal: &Palette) -> RichText {
    RichText::new(x).size(size).color(pal.ink)
}

fn muted(x: impl Into<String>, pal: &Palette) -> RichText {
    RichText::new(x).size(12.0).color(pal.ink_muted)
}

fn box_frame(fill: Color32, pal: &Palette) -> Frame {
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(8)
        .inner_margin(10)
}

fn button(ui: &mut Ui, title: &str, on: bool, size: Vec2, pal: &Palette) -> egui::Response {
    let fill = if on { pal.accent_soft } else { pal.surface };
    let ink = if on { pal.accent_text } else { pal.ink };
    ui.add_sized(
        size,
        Button::new(RichText::new(title).size(12.0).strong().color(ink))
            .fill(fill)
            .corner_radius(6)
            .stroke(Stroke::new(1.0, if on { pal.accent } else { pal.border })),
    )
}

fn icon(ui: &mut Ui, key: &str, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    icons::paint(ui, key, rect, color);
}

fn hover_time(ctx: &egui::Context) -> f32 {
    if view::reduced_motion(ctx) {
        0.0
    } else {
        0.14
    }
}

fn skin(ui: &mut Ui, pal: &Palette) {
    skin_visuals(ui.visuals_mut(), pal);
    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
}

fn skin_visuals(vis: &mut egui::Visuals, pal: &Palette) {
    vis.override_text_color = Some(pal.ink);
    vis.panel_fill = pal.bg;
    vis.window_fill = pal.surface;
    vis.extreme_bg_color = pal.mat_bg;
    vis.selection.bg_fill = pal.accent;
    vis.selection.stroke = Stroke::new(1.0, pal.accent_ink);
    vis.widgets.active.bg_fill = pal.accent;
    vis.widgets.active.fg_stroke.color = pal.accent_ink;
    vis.widgets.hovered.bg_fill = pal.surface_2;
    vis.widgets.inactive.bg_fill = pal.surface_2;
    vis.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.border);
}

/// Estilo de las ventanas de egui, que se dibujan fuera del `skin` del panel.
fn window_style(ctx: &egui::Context, pal: &Palette) -> egui::Style {
    let mut style = (*ctx.global_style()).clone();
    style.visuals = if atmosphere::current_theme(ctx).is_light() {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    skin_visuals(&mut style.visuals, pal);
    style.visuals.window_stroke = Stroke::new(1.0, pal.border);
    let widgets = &mut style.visuals.widgets;
    for widget in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.open] {
        widget.weak_bg_fill = pal.surface_2;
        widget.fg_stroke.color = pal.ink;
    }
    style
}

/// The 6 rail items aligned with `ui-proto/index.html`:
/// Biblioteca, Handlers, Mods, Amigos, Tessel Doctor + Ajustes in footer.
const RAIL_SECTIONS: [(Section, &str, &str); 5] = [
    (Section::Library, "library", "Biblioteca"),
    (Section::Handlers, "handlers", "Handlers"),
    (Section::Mods, "mods", "Mods"),
    (Section::Friends, "friends", "Amigos"),
    (Section::Doctor, "doctor", "Tessel Doctor"),
];

fn u7_logo(ui: &mut Ui, pal: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
    let origin = rect.center() - vec2(8.5, 8.5);
    let cells = [
        (0.0, 0.0, pal.ink),
        (10.0, 0.0, pal.accent),
        (0.0, 10.0, pal.ink_muted),
        (10.0, 10.0, pal.ink),
    ];
    for (x, y, color) in cells {
        ui.painter().rect_filled(
            egui::Rect::from_min_size(origin + vec2(x, y), vec2(7.0, 7.0)),
            1.5,
            color,
        );
    }
}

fn u7_nav_item(
    ui: &mut Ui,
    s: &mut State,
    section: Section,
    icon_key: &str,
    title: &str,
    pal: &Palette,
) {
    let active = s.section == section;
    let (rect, response) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
    let hovered = response.hovered() || response.has_focus();
    let progress = ui.ctx().animate_bool_with_time(
        Id::unique(("tessel-u7-nav", icon_key)),
        active || hovered,
        hover_time(ui.ctx()),
    );
    let fill = if active {
        pal.accent.gamma_multiply(0.14)
    } else if hovered {
        pal.surface_2.gamma_multiply(progress)
    } else {
        Color32::TRANSPARENT
    };
    let stroke = if active {
        Stroke::new(1.0, pal.accent.gamma_multiply(0.45))
    } else if hovered {
        Stroke::new(1.0, pal.border.gamma_multiply(0.6 * progress))
    } else {
        Stroke::NONE
    };

    ui.painter().rect_filled(rect, 8.0, fill);
    if stroke != Stroke::NONE {
        ui.painter()
            .rect_stroke(rect, 8.0, stroke, StrokeKind::Inside);
    }

    let color = if active {
        pal.accent_text
    } else if hovered {
        pal.ink
    } else {
        pal.ink_muted
    };
    icons::paint(
        ui,
        icon_key,
        egui::Rect::from_center_size(rect.center(), vec2(20.0, 20.0)),
        color,
    );

    let response = response.on_hover_text(title).accessible_name(title);
    if response.clicked() {
        navigate(s, ui.ctx(), section);
    }
}

fn u7_rail_status(ui: &mut Ui, pal: &Palette) {
    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
        ui.add_space(6.0);
        ui.label(RichText::new("v0.1").size(10.0).color(pal.ink_muted));
        ui.add_space(4.0);

        let settings_open = is_overlay_open(ui.ctx(), SETTINGS);
        let (gear_rect, gear_response) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
        let hovered = gear_response.hovered() || gear_response.has_focus();
        let progress = ui.ctx().animate_bool_with_time(
            Id::unique("tessel-u7-nav-settings"),
            settings_open || hovered,
            hover_time(ui.ctx()),
        );
        let gear_fill = if settings_open {
            pal.accent.gamma_multiply(0.14)
        } else if hovered {
            pal.surface_2.gamma_multiply(progress)
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(gear_rect, 8.0, gear_fill);
        if settings_open {
            ui.painter().rect_stroke(
                gear_rect,
                8.0,
                Stroke::new(1.0, pal.accent.gamma_multiply(0.45)),
                StrokeKind::Inside,
            );
        }
        let gear_color = if settings_open {
            pal.accent_text
        } else if hovered {
            pal.ink
        } else {
            pal.ink_muted
        };
        icons::paint(
            ui,
            "settings",
            egui::Rect::from_center_size(gear_rect.center(), vec2(20.0, 20.0)),
            gear_color,
        );
        if gear_response
            .on_hover_text("Ajustes")
            .accessible_name("Ajustes")
            .clicked()
        {
            set_overlay(ui.ctx(), SETTINGS, !settings_open);
        }

        ui.add_space(6.0);

        let (lan, _) = ui.allocate_exact_size(vec2(44.0, 28.0), Sense::hover());
        ui.painter()
            .circle_filled(pos2(lan.center().x, lan.top() + 7.0), 4.0, pal.ok);
        ui.painter().text(
            pos2(lan.center().x, lan.bottom() - 3.0),
            Align2::CENTER_BOTTOM,
            "LAN",
            FontId::proportional(9.0),
            pal.ink_muted,
        );
    });
}

fn rail(ui: &mut Ui, s: &mut State, compact: bool, pal: &Palette) {
    if compact {
        ui.horizontal_wrapped(|ui| {
            for (section, icon_key, title) in RAIL_SECTIONS {
                let active = s.section == section;
                let (rect, resp) = ui.allocate_exact_size(vec2(52.0, 38.0), Sense::click());
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(6),
                    if active { pal.accent_soft } else { pal.surface },
                );
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(6),
                    Stroke::new(1.0, if active { pal.accent } else { pal.border }),
                    StrokeKind::Inside,
                );
                icons::paint(
                    ui,
                    icon_key,
                    egui::Rect::from_center_size(rect.center(), vec2(18.0, 18.0)),
                    if active { pal.accent_text } else { pal.ink_muted },
                );
                if resp.on_hover_text(title).accessible_name(title).clicked() {
                    navigate(s, ui.ctx(), section);
                }
            }
            let settings_open = is_overlay_open(ui.ctx(), SETTINGS);
            let (rect, resp) = ui.allocate_exact_size(vec2(44.0, 38.0), Sense::click());
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(6),
                if settings_open { pal.accent_soft } else { pal.surface },
            );
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(1.0, if settings_open { pal.accent } else { pal.border }),
                StrokeKind::Inside,
            );
            icons::paint(
                ui,
                "settings",
                egui::Rect::from_center_size(rect.center(), vec2(18.0, 18.0)),
                if settings_open { pal.accent_text } else { pal.ink_muted },
            );
            if resp.on_hover_text("Ajustes").accessible_name("Ajustes").clicked() {
                set_overlay(ui.ctx(), SETTINGS, !settings_open);
            }
        });
        return;
    }

    let width = ui.available_width().min(64.0);
    ui.set_width(width);
    ui.painter().rect_filled(ui.max_rect(), 0.0, pal.surface);
    ui.painter().line_segment(
        [ui.max_rect().right_top(), ui.max_rect().right_bottom()],
        Stroke::new(1.0, pal.border),
    );

    ui.vertical_centered(|ui| {
        ui.add_space(14.0);
        u7_logo(ui, pal);
        ui.add_space(16.0);

        for (section, icon_key, title) in RAIL_SECTIONS {
            u7_nav_item(ui, s, section, icon_key, title, pal);
            ui.add_space(8.0);
        }

        u7_rail_status(ui, pal);
    });
}

fn seat_controls(ui: &mut Ui, s: &mut State, pal: &Palette) {
    s.seats = s.seats.clamp(MIN_SEATS, MAX_SEATS);
    ui.horizontal(|ui| {
        ui.label(muted("Jugadores", pal));
        if ui
            .add_enabled(s.seats > MIN_SEATS, Button::new("−"))
            .on_hover_text("Quitar un puesto de prueba")
            .clicked()
        {
            s.seats -= 1;
        }
        ui.label(row_text(s.seats.to_string(), 13.0, pal).strong());
        if ui
            .add_enabled(s.seats < MAX_SEATS, Button::new("+"))
            .on_hover_text("Añadir un puesto de prueba")
            .clicked()
        {
            s.seats += 1;
        }
    });
}

/// Abre el editor de un asiento como lo hace la interfaz, con su borrador.
pub(crate) fn open_seat_editor_at(ctx: &egui::Context, seat: usize) {
    let mut prefs = ctx
        .data(|d| d.get_temp::<Preferences>(id_of(PREFS)))
        .unwrap_or_default();
    open_seat_editor(ctx, &mut prefs, seat, false);
    ctx.data_mut(|d| d.insert_temp(id_of(PREFS), prefs));
}

/// Asiento cuyo borrador está abierto en el editor, si lo hay.
pub(crate) fn open_seat_draft(ctx: &egui::Context) -> Option<usize> {
    if !is_overlay_open(ctx, SEAT_EDITOR_OPEN) {
        return None;
    }
    ctx.data(|d| d.get_temp::<Preferences>(id_of(PREFS)))?
        .seats
        .editor
        .map(|draft| draft.seat)
}

fn open_modes(ctx: &egui::Context, s: &State, p: &mut Preferences) {
    let now = ctx.input(|i| i.time);
    p.modes.open_for_seats(s, now, view::reduced_motion(ctx));
    set_overlay(ctx, MODES_OPEN, true);
}

fn open_seat_editor(ctx: &egui::Context, p: &mut Preferences, seat: usize, sequential: bool) {
    p.seats.open_editor(seat, sequential);
    set_overlay(ctx, SEAT_EDITOR_OPEN, true);
}

fn devices(ui: &mut Ui, s: &mut State, p: &mut Preferences, pal: &Palette) {
    ui.horizontal(|ui| {
        icon(ui, "devices", pal.accent_text, 26.0);
        ui.vertical(|ui| {
            ui.label(row_text("Dispositivos y asientos", 22.0, pal).strong());
            ui.label(muted(
                "Simulación de mandos, reconexión por asiento y perfiles individuales (P1–P8).",
                pal,
            ));
        });
    });
    ui.add_space(10.0);

    box_frame(pal.surface, pal).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            seat_controls(ui, s, pal);
            if ui.button("Asignar en secuencia (Guardar y seguir)").clicked() {
                open_seat_editor(ui.ctx(), p, 0, true);
            }
            if button(ui, "Vista dividida 16:9", false, vec2(150.0, 28.0), pal).clicked() {
                set_overlay(ui.ctx(), SPLIT_OPEN, true);
            }
            let sofa_on = p.seats.sofa_mode;
            if button(
                ui,
                if sofa_on { "Sofá: Activo" } else { "Modo Sofá" },
                sofa_on,
                vec2(106.0, 28.0),
                pal,
            )
            .clicked()
            {
                p.seats.sofa_mode = !sofa_on;
                s.notice = if p.seats.sofa_mode {
                    "Modo Sofá activado (navegación por mando/flechas)."
                } else {
                    "Modo Sofá desactivado."
                }
                .to_owned();
            }
        });
    });

    ui.add_space(8.0);
    let mut editor_req = None;
    draw_seat_dock(ui, s, &mut p.seats, pal, &mut editor_req);
    if let Some((seat, seq)) = editor_req {
        open_seat_editor(ui.ctx(), p, seat, seq);
    }

    ui.add_space(8.0);
    ui.label(row_text("Estado de conexión por asiento", 14.0, pal).strong());
    let count = usize::from(s.seats.clamp(MIN_SEATS, MAX_SEATS));
    let now = ui.ctx().input(|i| i.time);
    for seat in 0..count {
        let name = p.seats.configs[seat].name.clone();
        let dev_label = p.seats.configs[seat].device.label();
        let conn = p.seats.configs[seat].connection;
        box_frame(pal.surface, pal).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(row_text(format!("P{} · {name}", seat + 1), 13.0, pal).strong());
                ui.label(muted(dev_label, pal));
                ui.label(
                    RichText::new(conn.label())
                        .size(11.5)
                        .strong()
                        .color(conn.color(pal)),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("Editar").clicked() {
                        open_seat_editor(ui.ctx(), p, seat, false);
                    }
                    if ui.small_button("Señal").clicked() {
                        p.seats.trigger_signal(seat, now);
                        s.notice = p.seats.split_live_msg.clone();
                    }
                    let next = match conn {
                        ConnectionState::Connected => ConnectionState::Disconnected,
                        ConnectionState::Disconnected => ConnectionState::Reconnecting,
                        ConnectionState::Reconnecting => ConnectionState::Connected,
                    };
                    let btn_label = match conn {
                        ConnectionState::Connected => "Desconectar",
                        ConnectionState::Disconnected => "Reconectar",
                        ConnectionState::Reconnecting => "Completar",
                    };
                    if ui.small_button(btn_label).clicked() {
                        p.seats.set_seat_connection(seat, next);
                        if seat == 1 {
                            s.device_linked = next == ConnectionState::Connected;
                        }
                        s.notice = format!("P{} → {}.", seat + 1, next.label());
                    }
                });
            });
        });
        ui.add_space(4.0);
    }

    ui.add_space(8.0);
    if ui.button("Volver al tablero").clicked() {
        s.section = Section::Couch;
        open(ui.ctx(), true);
    }
}

fn status(ui: &mut Ui, s: &State, p: &Preferences, pal: &Palette) {
    let compat = p.seats.compat_for_selected(s);
    let (title, desc, col) = match compat.as_ref().map(|c| c.status) {
        Some(CompatStatus::Missing) => (
            "Falta algo",
            compat
                .as_ref()
                .map(|c| c.reason.as_str())
                .unwrap_or("Revisa conexión o asignaciones en los asientos"),
            pal.danger,
        ),
        Some(CompatStatus::Unknown) => (
            "Sin verificar",
            compat
                .as_ref()
                .map(|c| c.reason.as_str())
                .unwrap_or("Multijugador pendiente de verificar"),
            pal.warn,
        ),
        _ if s.connected => ("Sesión de prueba activa", "Todo ocurre en memoria", pal.ok),
        _ => ("Jugable ahora", "Configuración válida en local", pal.ok),
    };
    Frame::new()
        .fill(col.gamma_multiply(0.16))
        .stroke(Stroke::new(1.0, col.gamma_multiply(0.5)))
        .corner_radius(6)
        .inner_margin(8)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 3.4, col);
                ui.label(row_text(title, 12.0, pal).color(col).strong());
            });
            ui.label(muted(desc, pal));
        });
}

fn setting_value(ui: &mut Ui, name: &str, value: String, pal: &Palette) {
    ui.horizontal(|ui| {
        ui.label(muted(name, pal).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(row_text(value, 12.0, pal));
        });
    });
}

fn settings(ui: &mut Ui, s: &mut State, p: &mut Preferences, pal: &Palette) {
    ui.horizontal(|ui| {
        icon(ui, "settings", pal.accent_text, 18.0);
        ui.label(row_text("Ajustes", 15.0, pal).strong());
    });
    let sofa_on = p.seats.sofa_mode;
    if button(
        ui,
        if sofa_on {
            "Modo Sofá: Activado"
        } else {
            "Activar Modo Sofá"
        },
        sofa_on,
        vec2(ui.available_width(), 32.0),
        pal,
    )
    .clicked()
    {
        p.seats.sofa_mode = !sofa_on;
        s.notice = if p.seats.sofa_mode {
            "Modo Sofá activado."
        } else {
            "Modo Sofá desactivado."
        }
        .to_owned();
    }
    atmosphere::settings(ui);
    ui.label(muted("Rol de sesión", pal).strong());
    ui.horizontal(|ui| {
        let w = ((ui.available_width() - ui.spacing().item_spacing.x) / 2.0).max(1.0);
        if button(ui, "Host", p.host, vec2(w, 34.0), pal).clicked() {
            p.host = true;
        }
        if button(ui, "Guest", !p.host, vec2(w, 34.0), pal).clicked() {
            p.host = false;
        }
    });
    setting_value(ui, "Límite RAM", format!("{} GB", p.ram), pal);
    ui.spacing_mut().slider_width = ui.available_width().max(1.0);
    ui.add(egui::Slider::new(&mut p.ram, 2..=32).show_value(false))
        .on_hover_text("Límite simulado; no reserva memoria");
    setting_value(ui, "Hilos CPU", format!("{} hilos", p.cpu), pal);
    ui.add(egui::Slider::new(&mut p.cpu, 1..=16).show_value(false))
        .on_hover_text("No modifica procesos ni afinidad");
    ui.label(muted("Tipo de lanzamiento", pal).strong());
    egui::ComboBox::from_id_salt("u7-launch-mode")
        .width(ui.available_width())
        .selected_text(MODES[p.mode])
        .show_ui(ui, |ui| {
            for (i, m) in MODES.iter().enumerate() {
                ui.selectable_value(&mut p.mode, i, *m);
            }
        });
    ui.label(muted(
        format!(
            "{} jugadores · {} mandos conectados",
            s.seats,
            p.seats.active_pad_count(s.seats)
        ),
        pal,
    ));
}

fn launch(ui: &mut Ui, s: &mut State, p: &mut Preferences, pal: &Palette) {
    let requires_gamepad = s
        .games
        .get(s.selected)
        .is_some_and(|g| !g.compat_spec(s.collection).supports_kbm);
    let blocked = p.seats.needs_attention(s.seats, requires_gamepad)
        || p.seats
            .compat_for_selected(s)
            .is_some_and(|c| c.status == CompatStatus::Missing);
    let installed = s
        .games
        .get(s.selected)
        .is_some_and(|g| g.installed_in(s.collection));
    let name = if s.connected {
        "Terminar prueba"
    } else if !installed {
        "Ver disponibilidad"
    } else if blocked {
        "Revisar dispositivos"
    } else {
        "Jugar"
    };
    if ui
        .add_sized(
            vec2(ui.available_width(), 42.0),
            Button::new(RichText::new(name).size(14.0).strong().color(pal.accent_ink))
                .fill(pal.accent)
                .corner_radius(6),
        )
        .on_hover_text("Simulación: no abre ni instala juegos")
        .clicked()
    {
        if s.connected {
            s.connected = false;
            s.notice = "Sesión simulada terminada.".to_owned();
        } else if !installed {
            s.notice =
                "No instalado en esta colección de prueba. Esta demo no descarga ni abre tiendas."
                    .to_owned();
        } else if blocked {
            navigate(s, ui.ctx(), Section::Devices);
        } else {
            s.connected = true;
            p.last_game = Some(s.selected);
            p.seats.last_snapshot = Some(p.seats.snapshot(s, p.host, p.ram, p.cpu, p.mode));
            s.notice = "Sesión simulada. No se ha iniciado el juego.".to_owned();
        }
    }
}

fn session_panel(ui: &mut Ui, s: &mut State, p: &mut Preferences, compact: bool, pal: &Palette) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(row_text("Tablero de sesión", 15.0, pal).strong());
            if !compact {
                ui.label(muted("Preparación local", pal));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if button(ui, "×", false, vec2(32.0, 32.0), pal)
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
                ui.label(muted("Selecciona un juego en Biblioteca.", pal));
                return;
            }
            box_frame(pal.surface, pal).show(ui, |ui| {
                let narrow = compact || ui.available_width() < 470.0;
                if narrow {
                    ui.horizontal(|ui| {
                        let g = &s.games[s.selected];
                        let (r, _) = ui.allocate_exact_size(vec2(68.0, 90.0), Sense::hover());
                        cards::cover(ui, r, g);
                        ui.vertical(|ui| {
                            ui.label(row_text(g.title, 19.0, pal).strong());
                            ui.label(muted(
                                format!("{} · {} h · {}", g.deck, g.hours, g.last_played),
                                pal,
                            ));
                            status(ui, s, p, pal);
                        });
                    });
                    launch(ui, s, p, pal);
                    settings(ui, s, p, pal);
                } else {
                    let cover_w = (ui.available_width() * 0.42).clamp(145.0, 260.0);
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            vec2(cover_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(cover_w);
                                ui.add_space(12.0);
                                let (r, _) = ui.allocate_exact_size(
                                    vec2(cover_w, cover_w * 1.24),
                                    Sense::hover(),
                                );
                                cards::cover(ui, r, &s.games[s.selected]);
                                launch(ui, s, p, pal);
                            },
                        );
                        ui.vertical(|ui| {
                            let g = &s.games[s.selected];
                            ui.label(row_text(g.title, 23.0, pal).strong());
                            ui.label(muted(
                                format!(
                                    "{} · {} · {} h · {}",
                                    g.deck,
                                    if g.installed {
                                        "Instalado"
                                    } else {
                                        "No instalado"
                                    },
                                    g.hours,
                                    g.last_played
                                ),
                                pal,
                            ));
                            status(ui, s, p, pal);
                            settings(ui, s, p, pal);
                        });
                    });
                }

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .small_button("Vista dividida")
                        .on_hover_text("Previsualización 16:9 con zonas 1P–8P")
                        .clicked()
                    {
                        set_overlay(ui.ctx(), SPLIT_OPEN, true);
                    }
                    let profiles_label = if p.seats.profiles.is_empty() {
                        "Perfiles".to_owned()
                    } else {
                        format!("Perfiles ({})", p.seats.profiles.len())
                    };
                    if ui.small_button(profiles_label).clicked() {
                        set_overlay(ui.ctx(), PROFILES_OPEN, true);
                    }
                    let has_last = p.seats.last_snapshot.is_some();
                    if ui
                        .add_enabled(has_last, Button::new("Repetir última").small())
                        .clicked()
                    {
                        if let Some(snap) = p.seats.last_snapshot.clone() {
                            if let Some(idx) = s.games.iter().position(|g| g.id == snap.game_id) {
                                s.selected = idx;
                            } else if let Some(idx) = p.last_game.filter(|i| *i < s.games.len()) {
                                s.selected = idx;
                            }
                            let (n, h, r, c, m) = p.seats.apply_snapshot(&snap);
                            s.seats = n;
                            s.device_linked = p.seats.legacy_linked;
                            p.host = h;
                            p.ram = r;
                            p.cpu = c;
                            p.mode = m;
                            s.notice =
                                "Última configuración restaurada (sin iniciar juego).".to_owned();
                        }
                    }
                    let diff_count = p.seats.last_snapshot.as_ref().map_or(0, |prev| {
                        let curr = p.seats.snapshot(s, p.host, p.ram, p.cpu, p.mode);
                        shell_seats::compute_diff(prev, &curr).total()
                    });
                    let diff_label = if diff_count > 0 {
                        format!("¿Qué cambió? ({diff_count})")
                    } else {
                        "¿Qué cambió?".to_owned()
                    };
                    if ui
                        .add_enabled(has_last, Button::new(diff_label).small())
                        .clicked()
                    {
                        set_overlay(ui.ctx(), DIFF_OPEN, true);
                    }
                });

                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    seat_controls(ui, s, pal);
                    if ui.button("Asignar jugadores").clicked() {
                        open_seat_editor(ui.ctx(), p, 0, true);
                    }
                    if ui.small_button("Conexión").clicked() {
                        navigate(s, ui.ctx(), Section::Devices);
                    }
                });
                ui.separator();
                let mut editor_req = None;
                let board = draw_seat_dock(ui, s, &mut p.seats, pal, &mut editor_req);
                if let Some((seat, seq)) = editor_req {
                    open_seat_editor(ui.ctx(), p, seat, seq);
                }
                cards::set_board_rect(ui.ctx(), board);
                ui.label(muted(
                    "Demo local · perfiles, mandos y recursos simulados.",
                    pal,
                ));
                if !s.notice.is_empty() {
                    ui.label(RichText::new(&s.notice).size(12.0).color(pal.accent_text));
                }
            });
        });
}

fn toolbar_icon_button(
    ui: &mut Ui,
    icon_key: &str,
    label: &str,
    active: bool,
    size: Vec2,
    pal: &Palette,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hovered = response.hovered() || response.has_focus();
    let fill = if active {
        pal.accent_soft
    } else if hovered {
        pal.surface_2
    } else {
        pal.surface
    };
    let stroke_color = if active {
        pal.accent.gamma_multiply(0.75)
    } else if hovered {
        mix(pal.border, pal.ink_muted, 0.5)
    } else {
        pal.border
    };
    let content_color = if active { pal.accent_text } else { pal.ink };
    ui.painter().rect_filled(rect, 8.0, fill);
    ui.painter().rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, stroke_color),
        StrokeKind::Inside,
    );

    let icon_size = 15.0;
    let gap = 7.0;
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::proportional(12.5),
        content_color,
    );
    let total_w = icon_size + gap + galley.size().x;
    let start_x = rect.center().x - total_w * 0.5;
    let icon_rect = egui::Rect::from_center_size(
        pos2(start_x + icon_size * 0.5, rect.center().y),
        vec2(icon_size, icon_size),
    );
    icons::paint(
        ui,
        icon_key,
        icon_rect,
        if active {
            pal.accent_text
        } else {
            pal.ink_muted
        },
    );
    ui.painter().galley(
        pos2(start_x + icon_size + gap, rect.center().y - galley.size().y * 0.5),
        galley,
        content_color,
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .accessible_name(label)
}

fn search_box(
    ui: &mut Ui,
    s: &mut State,
    p: &mut Preferences,
    width: f32,
    height: f32,
    pal: &Palette,
) {
    let chip_w = 48.0;
    let icon_w = 15.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    ui.painter().rect_filled(rect, 8.0, pal.surface);

    let edit_id = Id::unique("u7-toolbar-search");
    let focused = ui.ctx().memory(|m| m.has_focus(edit_id));
    let stroke_col = if focused {
        mix(pal.border, pal.accent, 0.7)
    } else {
        pal.border
    };
    ui.painter().rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, stroke_col),
        StrokeKind::Inside,
    );

    let icon_rect = egui::Rect::from_center_size(
        pos2(rect.left() + 14.0 + icon_w * 0.5, rect.center().y),
        vec2(icon_w, icon_w),
    );
    icons::paint(ui, "search", icon_rect, pal.ink_muted);

    let chip_rect = egui::Rect::from_center_size(
        pos2(rect.right() - 10.0 - chip_w * 0.5, rect.center().y),
        vec2(chip_w, 22.0),
    );
    let chip_resp = ui
        .interact(
            chip_rect,
            Id::unique("u7-toolbar-ctrlk"),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Abrir paleta rápida (Ctrl+K)")
        .accessible_name("Paleta rápida");
    ui.painter().rect_filled(
        chip_rect,
        5.0,
        if chip_resp.hovered() {
            pal.surface_2
        } else {
            pal.bg
        },
    );
    ui.painter().rect_stroke(
        chip_rect,
        5.0,
        Stroke::new(
            1.0,
            if chip_resp.hovered() {
                mix(pal.border, pal.ink_muted, 0.5)
            } else {
                pal.border
            },
        ),
        StrokeKind::Inside,
    );
    ui.painter().text(
        chip_rect.center(),
        Align2::CENTER_CENTER,
        "Ctrl+K",
        FontId::proportional(10.5),
        if chip_resp.hovered() {
            pal.ink
        } else {
            pal.ink_muted
        },
    );
    if chip_resp.clicked() {
        p.palette.focus_input = true;
        set_overlay(ui.ctx(), PALETTE_OPEN, true);
    }

    let edit_rect = egui::Rect::from_min_max(
        pos2(icon_rect.right() + 9.0, rect.top() + 4.0),
        pos2(chip_rect.left() - 8.0, rect.bottom() - 4.0),
    );
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(edit_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut s.query)
                    .id(edit_id)
                    .frame(Frame::NONE)
                    .font(FontId::proportional(13.0))
                    .hint_text(RichText::new("Buscar juegos...").color(pal.ink_muted))
                    .desired_width(edit_rect.width())
                    .align(Align2::LEFT_CENTER),
            );
        },
    );
}

fn toolbar(ui: &mut Ui, s: &mut State, p: &mut Preferences, compact: bool, pal: &Palette) {
    ui.set_width(ui.available_width());

    let draw_filters = |ui: &mut Ui, s: &mut State, height: f32| {
        let active = s.installed_only
            || s.collection.is_some()
            || cards::is_filters_open(ui.ctx())
            || cards::is_details_view(ui.ctx());
        let resp = toolbar_icon_button(ui, "filter", "Filtros", active, vec2(88.0, height), pal)
            .on_hover_text("Filtros de biblioteca");
        egui::Popup::menu(&resp).show(|ui| {
            ui.set_min_width(180.0);
            if ui
                .checkbox(&mut s.installed_only, "Solo instalados")
                .changed()
            {
                cards::set_installed_filter(ui.ctx(), s.installed_only);
            }
            ui.separator();
            if ui
                .selectable_label(s.collection.is_none(), "Todos los juegos")
                .clicked()
            {
                cards::select_storefront(ui.ctx(), s, None);
                ui.close();
            }
            let mut decks: Vec<&'static str> = s.games.iter().map(|game| game.deck).collect();
            decks.sort_unstable();
            decks.dedup();
            for deck in decks {
                if ui
                    .selectable_label(s.collection == Some(deck), deck)
                    .clicked()
                {
                    cards::select_storefront(ui.ctx(), s, Some(deck));
                    ui.close();
                }
            }
            ui.separator();
            let details_view = cards::is_details_view(ui.ctx());
            ui.label(muted("Vista", pal));
            if ui.selectable_label(!details_view, "Juegos").clicked() {
                cards::set_details_view(ui.ctx(), false);
                ui.close();
            }
            if ui.selectable_label(details_view, "Detalles").clicked() {
                cards::set_details_view(ui.ctx(), true);
                ui.close();
            }
            ui.separator();
            let adv_label = if cards::is_filters_open(ui.ctx()) {
                "Ocultar más filtros"
            } else {
                "Más filtros..."
            };
            if ui.button(adv_label).clicked() {
                cards::toggle_filters_open(ui.ctx());
                ui.close();
            }
            if ui.button("Colecciones").clicked() {
                navigate(s, ui.ctx(), Section::Collections);
                ui.close();
            }
            if ui.button("Dispositivos").clicked() {
                navigate(s, ui.ctx(), Section::Devices);
                ui.close();
            }
        });
    };

    if compact {
        ui.horizontal_wrapped(|ui| {
            let search_width = ui.available_width().min(260.0).max(160.0);
            search_box(ui, s, p, search_width, 34.0, pal);
            if toolbar_icon_button(
                ui,
                "modes",
                "Modos",
                is_overlay_open(ui.ctx(), MODES_OPEN),
                vec2(84.0, 34.0),
                pal,
            )
            .on_hover_text("Sorpresa y votación por turnos")
            .clicked()
            {
                open_modes(ui.ctx(), s, p);
            }
            draw_filters(ui, s, 34.0);

            if !is_overlay_open(ui.ctx(), OPEN)
                && button(ui, "Sesión", false, vec2(68.0, 34.0), pal)
                    .on_hover_text("Abrir tablero de sesión")
                    .clicked()
            {
                open(ui.ctx(), true);
            }
        });
        return;
    }

    ui.horizontal(|ui| {
        let search_width = (ui.available_width() * 0.42).clamp(260.0, 460.0);
        search_box(ui, s, p, search_width, 36.0, pal);

        if p.seats.sofa_mode {
            ui.add_space(6.0);
            Frame::new()
                .fill(pal.accent_soft)
                .stroke(Stroke::new(1.0, pal.accent))
                .corner_radius(12)
                .inner_margin([10_i8, 4_i8])
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Sofá · ▲▼◄► Navegar · Esc Volver")
                            .size(11.0)
                            .strong()
                            .color(pal.accent_text),
                    );
                });
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            draw_filters(ui, s, 36.0);
            ui.add_space(8.0);
            if toolbar_icon_button(
                ui,
                "modes",
                "Modos",
                is_overlay_open(ui.ctx(), MODES_OPEN),
                vec2(88.0, 36.0),
                pal,
            )
            .on_hover_text("Abrir Sorpresa (dado) y Votación por turnos")
            .clicked()
            {
                open_modes(ui.ctx(), s, p);
            }
        });
    });
}

fn u7_session_dock(ui: &mut Ui, pal: &Palette) {
    let (rect, response) =
        ui.allocate_exact_size(vec2(64.0, ui.available_height()), Sense::click());
    cards::set_board_rect(ui.ctx(), rect);
    let hover = ui.ctx().animate_bool_with_time(
        Id::unique("tessel-u7-session-dock"),
        response.hovered(),
        hover_time(ui.ctx()),
    );

    ui.painter()
        .rect_filled(rect, 0.0, mix(pal.surface, pal.surface_2, hover));
    ui.painter().line_segment(
        [rect.left_top(), rect.left_bottom()],
        Stroke::new(1.0, pal.border),
    );

    let center = pos2(rect.center().x, rect.top() + 28.0);
    ui.painter().rect_stroke(
        egui::Rect::from_center_size(center, vec2(14.0, 14.0)),
        3.0,
        Stroke::new(1.4, pal.ink),
        StrokeKind::Inside,
    );
    ui.painter().line_segment(
        [center + vec2(-4.0, 0.0), center + vec2(4.0, 0.0)],
        Stroke::new(1.3, pal.ink),
    );
    ui.painter().line_segment(
        [center + vec2(0.0, -4.0), center + vec2(0.0, 4.0)],
        Stroke::new(1.3, pal.ink),
    );

    ui.painter().text(
        pos2(rect.center().x, rect.center().y + 18.0),
        Align2::CENTER_CENTER,
        "Tablero",
        FontId::proportional(11.0),
        pal.ink_muted,
    );

    let response = response
        .on_hover_text("Abrir tablero de sesión")
        .accessible_name("Abrir tablero de sesión");

    if response.clicked() {
        open(ui.ctx(), true);
    }
}

fn u7_library_content(
    ui: &mut Ui,
    s: &mut State,
    p: &mut Preferences,
    compact: bool,
    pal: &Palette,
) {
    egui::ScrollArea::vertical()
        .id_salt("tessel-u7-main")
        .auto_shrink([false, false])
        .show(ui, |ui| match s.section {
            Section::Library => {
                cards::library(ui, s);
            }
            Section::Collections => {
                ui.heading("Colecciones");
                ui.label(muted("Elige un mazo para ver sus juegos.", pal));
                ui.add_space(8.0);

                let mut decks: Vec<&'static str> = s.games.iter().map(|game| game.deck).collect();
                decks.sort_unstable();
                decks.dedup();

                for deck in decks {
                    let total = s
                        .games
                        .iter()
                        .filter(|game| game.in_collection(deck))
                        .count();
                    if button(
                        ui,
                        &format!("{deck}   ·   {total} juegos"),
                        false,
                        vec2(ui.available_width(), 42.0),
                        pal,
                    )
                    .clicked()
                    {
                        cards::select_storefront(ui.ctx(), s, Some(deck));
                        s.section = Section::Library;
                    }
                }
            }
            Section::Couch => {
                ui.heading("Sesión local");
                ui.label(muted(
                    "Organiza los puestos y prueba el recorrido sin iniciar ningún juego.",
                    pal,
                ));

                if ui.button("Abrir tablero de sesión").clicked() {
                    open(ui.ctx(), true);
                }
            }
            Section::Devices => devices(ui, s, p, pal),
            Section::Handlers | Section::Mods | Section::Friends | Section::Doctor => {
                routes::show(ui, s);
            }
        });

    if compact {
        ui.add_space(4.0);
    }
}

fn execute_palette_action(
    ctx: &egui::Context,
    s: &mut State,
    p: &mut Preferences,
    action: PaletteAction,
) {
    match action {
        PaletteAction::SelectGame(idx) => {
            if idx < s.games.len() {
                s.section = Section::Library;
                s.selected = idx;
                open(ctx, true);
            }
        }
        PaletteAction::Navigate(section) => navigate(s, ctx, section),
        PaletteAction::OpenModes => open_modes(ctx, s, p),
        PaletteAction::OpenSettings => set_overlay(ctx, SETTINGS, true),
        PaletteAction::OpenSplit => set_overlay(ctx, SPLIT_OPEN, true),
        PaletteAction::OpenProfiles => set_overlay(ctx, PROFILES_OPEN, true),
        PaletteAction::OpenDiff => set_overlay(ctx, DIFF_OPEN, true),
        PaletteAction::ToggleSofa => {
            p.seats.sofa_mode = !p.seats.sofa_mode;
            s.notice = if p.seats.sofa_mode {
                "Modo Sofá activado."
            } else {
                "Modo Sofá desactivado."
            }
            .to_owned();
        }
        PaletteAction::SetAmbient(amb) => atmosphere::set_ambient(ctx, amb),
        PaletteAction::SetTheme(theme) => atmosphere::set_theme(ctx, theme),
    }
}

/// Closes the topmost open overlay and restores focus to its trigger.
fn close_top_overlay(ctx: &egui::Context, s: &mut State, p: &mut Preferences) -> bool {
    // Los modales se apilan en el orden en que se abren; Ajustes y el tablero quedan
    // siempre por debajo. Sin registro en la pila se usa el orden fijo de MODALS.
    let stack = ctx
        .data(|d| d.get_temp::<Vec<(String, Option<Id>)>>(id_of(FOCUS_STACK)))
        .unwrap_or_default();
    let is_open_modal = |(name, _): &&(&str, &str)| is_overlay_open(ctx, name);
    let top = stack
        .iter()
        .rev()
        .filter_map(|(entry, _)| MODALS.iter().find(|(name, _)| entry == name))
        .find(is_open_modal)
        .or_else(|| MODALS.iter().find(is_open_modal));
    if let Some(&(name, anim)) = top {
        if name == SEAT_EDITOR_OPEN {
            p.seats.editor = None;
        }
        clear_modal_anim(ctx, anim);
        set_overlay(ctx, name, false);
        return true;
    }
    if is_overlay_open(ctx, SETTINGS) {
        set_overlay(ctx, SETTINGS, false);
        return true;
    }
    if is_overlay_open(ctx, OPEN) {
        open(ctx, false);
        if s.section == Section::Couch {
            s.section = Section::Library;
        }
        return true;
    }
    false
}

/// Smooth eased drawer progress using `view::ease_drawer` and `view::reduced_motion`.
fn drawer_progress(ctx: &egui::Context, panel_open: bool) -> f32 {
    let key = id_of(DRAWER_ANIM);
    let now = ctx.input(|i| i.time);
    let endpoint = |open: bool| if open { 1.0 } else { 0.0 };
    let end = endpoint(panel_open);
    let stored = ctx.data(|d| d.get_temp::<(bool, f32, f64)>(key));

    let (current, from, started) = match stored {
        Some(stored) if !view::reduced_motion(ctx) => stored,
        _ => {
            ctx.data_mut(|d| d.insert_temp(key, (panel_open, end, now)));
            return end;
        }
    };

    let position = |from: f32, to: f32, started: f64| {
        let t = (now - started) as f32 / 0.24;
        if t >= 1.0 {
            to
        } else {
            from + (to - from) * view::ease_drawer(t)
        }
    };
    let (from, started) = if current != panel_open {
        // Un cambio a mitad de la animación continúa desde la posición visible.
        let from = position(from, endpoint(current), started);
        ctx.data_mut(|d| d.insert_temp(key, (panel_open, from, now)));
        (from, now)
    } else {
        (from, started)
    };
    let value = position(from, end, started);
    if value != end {
        ctx.request_repaint_after(Duration::from_millis(16));
    }
    value
}

pub fn dashboard(ctx: &egui::Context, ui: &mut Ui, s: &mut State) {
    let mut prefs = ctx
        .data_mut(|data| data.get_temp::<Preferences>(id_of(PREFS)))
        .unwrap_or_default();
    prefs.seats.sync_legacy_link(s.device_linked);
    s.active_seats = prefs.seats.to_active_seats(s.seats);

    let pal = atmosphere::current_palette(ctx);
    let wide = ui.available_width() >= BREAKPOINT;
    let panel = is_overlay_open(ctx, OPEN);

    // Ctrl+K / Cmd+K opens or toggles the command palette.
    let ctrl_k = ctx.input(|i| i.modifiers.command && i.key_pressed(Key::K));
    if ctrl_k {
        let next = !is_overlay_open(ctx, PALETTE_OPEN);
        if next {
            prefs.palette.focus_input = true;
            prefs.palette.query.clear();
            prefs.palette.selected = 0;
        }
        set_overlay(ctx, PALETTE_OPEN, next);
    }

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        close_top_overlay(ctx, s, &mut prefs);
    }

    let before = s.selected;
    let drawer_t = drawer_progress(ctx, panel);

    ui.scope(|ui| {
        skin(ui, &pal);

        if wide {
            let full = ui.available_size();
            ui.spacing_mut().item_spacing = Vec2::ZERO;

            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(64.0, full.y),
                    Layout::top_down(Align::Center),
                    |ui| rail(ui, s, false, &pal),
                );

                let remaining = (full.x - 64.0).max(1.0);

                ui.allocate_ui_with_layout(
                    vec2(remaining, full.y),
                    Layout::top_down(Align::Min),
                    |ui| {
                        let toolbar_height = 62.0;
                        ui.allocate_ui_with_layout(
                            vec2(remaining, toolbar_height),
                            Layout::top_down(Align::Min),
                            |ui| {
                                Frame::new()
                                    .inner_margin(egui::Margin::symmetric(24, 12))
                                    .show(ui, |ui| {
                                        ui.set_width((remaining - 48.0).max(1.0));
                                        ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                                        ui.spacing_mut().interact_size.y = 36.0;
                                        ui.visuals_mut().widgets.inactive.bg_fill = pal.surface;
                                        ui.visuals_mut().extreme_bg_color = pal.surface;
                                        toolbar(ui, s, &mut prefs, false, &pal);
                                    });
                            },
                        );

                        ui.painter().hline(
                            ui.max_rect().x_range(),
                            ui.cursor().top(),
                            Stroke::new(1.0, pal.border),
                        );

                        let body_height = ui.available_height().max(1.0);
                        let target_panel_w = (remaining * 0.42).clamp(390.0, 520.0);
                        let panel_width = 64.0 + (target_panel_w - 64.0) * drawer_t;
                        let center_width = (ui.available_width() - panel_width).max(1.0);

                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), body_height),
                            Layout::left_to_right(Align::Min),
                            |ui| {
                                ui.allocate_ui_with_layout(
                                    vec2(center_width, body_height),
                                    Layout::top_down(Align::Min),
                                    |ui| {
                                        Frame::new()
                                            .inner_margin(egui::Margin::symmetric(24, 14))
                                            .show(ui, |ui| {
                                                ui.set_width((center_width - 48.0).max(1.0));
                                                ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                                                u7_library_content(
                                                    ui,
                                                    s,
                                                    &mut prefs,
                                                    false,
                                                    &pal,
                                                );
                                            });
                                    },
                                );
                                if panel || drawer_t > 0.05 {
                                    ui.allocate_ui_with_layout(
                                        vec2(panel_width, body_height),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            let rect = ui.max_rect();
                                            ui.painter().rect_filled(rect, 0.0, pal.surface);
                                            ui.painter().line_segment(
                                                [rect.left_top(), rect.left_bottom()],
                                                Stroke::new(1.0, pal.border),
                                            );
                                            ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                                            if panel_width >= 260.0 {
                                                session_panel(ui, s, &mut prefs, false, &pal);
                                            }
                                        },
                                    );
                                } else {
                                    ui.allocate_ui_with_layout(
                                        vec2(64.0, body_height),
                                        Layout::top_down(Align::Min),
                                        |ui| u7_session_dock(ui, &pal),
                                    );
                                }
                            },
                        );
                    },
                );
            });
        } else {
            let area = ui.available_size();
            let content_height = (area.y - 54.0).max(1.0);

            ui.allocate_ui_with_layout(
                vec2(area.x, content_height),
                Layout::top_down(Align::Min),
                |ui| {
                    if panel {
                        session_panel(ui, s, &mut prefs, true, &pal);
                    } else {
                        toolbar(ui, s, &mut prefs, true, &pal);
                        ui.separator();
                        ui.add_space(6.0);
                        u7_library_content(ui, s, &mut prefs, true, &pal);
                    }
                },
            );

            ui.separator();
            rail(ui, s, true, &pal);
        }
    });

    if s.selected != before {
        s.connected = false;
        open(ctx, true);
    }

    // Settings popover window
    let mut show_settings = is_overlay_open(ctx, SETTINGS);
    if show_settings {
        // La barra de título, el marco y los desplegables toman el estilo del contexto.
        let previous_style = ctx.global_style();
        ctx.set_global_style(window_style(ctx, &pal));
        let window = egui::Window::new("Ajustes")
            .open(&mut show_settings)
            .default_width(340.0)
            .vscroll(true)
            .show(ctx, |ui| settings(ui, s, &mut prefs, &pal));
        ctx.set_global_style(previous_style);
        let previous_rect = ctx.data(|d| d.get_temp::<egui::Rect>(id_of(SETTINGS_RECT)));
        let click = ctx.input(|i| {
            if i.pointer.primary_clicked() {
                i.pointer.interact_pos()
            } else {
                None
            }
        });
        let outside = previous_rect.zip(click).is_some_and(|(rect, pos)| {
            !rect.contains(pos)
                && !ctx
                    .layer_id_at(pos)
                    .is_some_and(|layer| layer.order == egui::Order::Foreground)
        });
        if !show_settings || outside {
            set_overlay(ctx, SETTINGS, false);
        } else if let Some(window) = window {
            ctx.data_mut(|d| d.insert_temp(id_of(SETTINGS_RECT), window.response.rect));
        }
    }

    // Modos modal (Sorpresa + Votación por turnos)
    if is_overlay_open(ctx, MODES_OPEN) {
        let (keep, picked) = shell_modes::draw_modes_modal(ctx, s, &mut prefs.modes, &pal);
        if let Some(game_idx) = picked {
            s.section = Section::Library;
            s.selected = game_idx;
            s.seats = prefs.modes.player_count.clamp(MIN_SEATS, MAX_SEATS);
            s.connected = false;
            open(ctx, true);
            s.notice = format!("Elegido: {} ({}P).", s.games[game_idx].title, s.seats);
        }
        if !keep {
            set_overlay(ctx, MODES_OPEN, false);
        }
    }

    // Paleta rápida Ctrl+K
    if is_overlay_open(ctx, PALETTE_OPEN) {
        let (keep, action) = shell_modes::draw_command_palette(ctx, s, &mut prefs.palette, &pal);
        if !keep {
            set_overlay(ctx, PALETTE_OPEN, false);
        }
        if let Some(act) = action {
            execute_palette_action(ctx, s, &mut prefs, act);
        }
    }

    // Split-screen 16:9 interactive preview modal
    if is_overlay_open(ctx, SPLIT_OPEN) {
        let keep = draw_split_screen_modal(ctx, s, &mut prefs.seats, prefs.mode, &pal);
        if !keep {
            set_overlay(ctx, SPLIT_OPEN, false);
        }
    }

    // Named profiles modal
    if is_overlay_open(ctx, PROFILES_OPEN) {
        let keep = draw_profiles_modal(
            ctx,
            s,
            &mut prefs.seats,
            &mut prefs.host,
            &mut prefs.ram,
            &mut prefs.cpu,
            &mut prefs.mode,
            &pal,
        );
        if !keep {
            set_overlay(ctx, PROFILES_OPEN, false);
        }
    }

    // "¿Qué cambió?" diff modal
    if is_overlay_open(ctx, DIFF_OPEN) {
        let keep = draw_diff_modal(
            ctx,
            s,
            &mut prefs.seats,
            &mut prefs.host,
            &mut prefs.ram,
            &mut prefs.cpu,
            &mut prefs.mode,
            &pal,
        );
        if !keep {
            set_overlay(ctx, DIFF_OPEN, false);
        }
    }

    // Individual seat editor (#seat-editor) modal
    if is_overlay_open(ctx, SEAT_EDITOR_OPEN) {
        let keep = draw_seat_editor_modal(ctx, s, &mut prefs.seats, &pal);
        if !keep {
            set_overlay(ctx, SEAT_EDITOR_OPEN, false);
        }
    }

    cards::end_drag_frame(ctx);
    s.active_seats = prefs.seats.to_active_seats(s.seats);
    ctx.data_mut(|data| data.insert_temp(id_of(PREFS), prefs));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_driver::Driver;

    #[test]
    fn navigation_can_open_and_close_session_without_losing_fixture_selection() {
        let ctx = egui::Context::default();
        let mut s = State::default();
        let selected = s.selected;
        navigate(&mut s, &ctx, Section::Couch);
        assert!(s.section == Section::Couch);
        assert_eq!(ctx.data(|d| d.get_temp::<bool>(id_of(OPEN))), Some(true));
        navigate(&mut s, &ctx, Section::Devices);
        assert_eq!(ctx.data(|d| d.get_temp::<bool>(id_of(OPEN))), Some(false));
        assert_eq!(s.selected, selected);
    }

    #[test]
    fn defaults_match_reference_without_system_side_effects() {
        let p = Preferences::default();
        assert_eq!((p.ram, p.cpu, p.mode), (8, 6, 0));
        assert!(p.host);
        assert!(p.last_game.is_none());
    }

    #[test]
    fn desktop_and_compact_sections_paint_with_synthetic_state() {
        for &(width, height) in &[(1280.0, 800.0), (375.0, 812.0)] {
            for section in [
                Section::Library,
                Section::Collections,
                Section::Couch,
                Section::Devices,
                Section::Handlers,
                Section::Mods,
                Section::Friends,
                Section::Doctor,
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
    fn rail_has_six_ui_proto_items_and_distinct_icon_geometry() {
        assert_eq!(RAIL_SECTIONS.len() + 1, 6);
        let keys = [
            "library", "handlers", "mods", "friends", "doctor", "settings",
        ];
        let mut geometries = Vec::new();
        for key in keys {
            let ctx = egui::Context::default();
            let out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(64.0, 64.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    icons::paint(
                        ui,
                        key,
                        egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(24.0, 24.0)),
                        Color32::WHITE,
                    );
                },
            );
            assert!(!out.shapes.is_empty(), "missing icon geometry for {key}");
            assert!(
                out.shapes
                    .iter()
                    .all(|clipped| !matches!(clipped.shape, egui::Shape::Text(_)))
            );
            let repr = format!("{:?}", out.shapes);
            assert!(
                !geometries.contains(&repr),
                "duplicate icon geometry for {key}"
            );
            geometries.push(repr);
            out.drop_without_applying_deltas();
        }
    }

    #[test]
    fn escape_closes_overlays_in_stack_order_and_restores_focus() {
        let ctx = egui::Context::default();
        let mut s = State::default();
        let mut p = Preferences::default();

        let trigger_id = Id::unique("u7-test-trigger");
        let draw_trigger = |ctx: &egui::Context| {
            let out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.interact(
                    egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(80.0, 24.0)),
                    trigger_id,
                    Sense::click(),
                );
            });
            out.drop_without_applying_deltas();
        };
        draw_trigger(&ctx);
        ctx.memory_mut(|m| m.request_focus(trigger_id));
        draw_trigger(&ctx);
        assert_eq!(ctx.memory(|m| m.focused()), Some(trigger_id));

        open(&ctx, true);
        set_overlay(&ctx, MODES_OPEN, true);
        set_overlay(&ctx, SPLIT_OPEN, true);

        assert!(close_top_overlay(&ctx, &mut s, &mut p));
        assert!(!is_overlay_open(&ctx, SPLIT_OPEN));
        assert!(is_overlay_open(&ctx, MODES_OPEN));

        assert!(close_top_overlay(&ctx, &mut s, &mut p));
        assert!(!is_overlay_open(&ctx, MODES_OPEN));
        assert!(is_overlay_open(&ctx, OPEN));

        assert!(close_top_overlay(&ctx, &mut s, &mut p));
        assert!(!is_overlay_open(&ctx, OPEN));
        draw_trigger(&ctx);
        assert_eq!(ctx.memory(|m| m.focused()), Some(trigger_id));
    }

    #[test]
    fn drawer_progress_snaps_when_reduced_motion_is_enabled() {
        let ctx = egui::Context::default();
        view::set_reduced_motion(&ctx, true);
        assert_eq!(drawer_progress(&ctx, true), 1.0);
        assert_eq!(drawer_progress(&ctx, false), 0.0);
    }

    #[test]
    fn drawer_animates_between_endpoints_and_rests_when_idle() {
        let ctx = egui::Context::default();
        let step = |time: f64, open: bool| {
            let mut value = 0.0;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |_| value = drawer_progress(&ctx, open),
            );
            out.textures_delta.clear();
            let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            (value, delay <= Duration::from_millis(16))
        };
        // Los primeros fotogramas de egui piden repintado por su cuenta.
        for i in 0..4 {
            assert_eq!(step(i as f64 * 0.01, false).0, 0.0);
        }
        assert_eq!(step(0.05, false), (0.0, false));

        assert_eq!(step(1.0, true), (0.0, true));
        let (half, repaint) = step(1.05, true);
        assert!(half > 0.0 && half < 1.0 && repaint);
        // Cerrar a mitad parte de la posición visible.
        assert_eq!(step(1.05, false).0, half);
        let (closing, _) = step(1.1, false);
        assert!(closing > 0.0 && closing < half);
        assert_eq!(step(2.0, false), (0.0, false));
        step(3.0, true);
        assert_eq!(step(4.0, true), (1.0, false));
    }

    fn prefs(d: &Driver) -> Preferences {
        d.ctx
            .data(|data| data.get_temp::<Preferences>(id_of(PREFS)))
            .unwrap_or_default()
    }

    fn edit_prefs(d: &Driver, change: impl FnOnce(&mut Preferences)) {
        let mut p = prefs(d);
        change(&mut p);
        d.ctx.data_mut(|data| data.insert_temp(id_of(PREFS), p));
    }

    #[test]
    fn escape_closes_the_palette_opened_over_modes() {
        let mut d = Driver::new(1280., 800.);
        d.click("Modos");
        assert!(is_overlay_open(&d.ctx, MODES_OPEN));
        set_overlay(&d.ctx, PALETTE_OPEN, true);
        // Ajustes se dibuja bajo los modales aunque se abra después.
        set_overlay(&d.ctx, SETTINGS, true);
        d.frame(vec![]);
        d.key(Key::Escape);
        assert!(!is_overlay_open(&d.ctx, PALETTE_OPEN));
        assert!(is_overlay_open(&d.ctx, MODES_OPEN));
        d.key(Key::Escape);
        assert!(!is_overlay_open(&d.ctx, MODES_OPEN));
        assert!(is_overlay_open(&d.ctx, SETTINGS));
        d.key(Key::Escape);
        assert!(!is_overlay_open(&d.ctx, SETTINGS));
    }

    #[test]
    fn active_session_can_end_after_losing_a_device() {
        let mut d = Driver::new(1280., 800.);
        d.state.seats = 1;
        d.click("Tablero");
        d.click("Jugar");
        assert!(d.state.connected);
        edit_prefs(&d, |p| {
            p.seats.set_seat_connection(0, ConnectionState::Disconnected);
        });
        d.click("Terminar prueba");
        assert!(!d.state.connected);
        assert!(d.state.section == Section::Library);
        // Sin sesión activa, los requisitos siguen bloqueando el inicio.
        d.click("Revisar dispositivos");
        assert!(!d.state.connected);
        assert!(d.state.section == Section::Devices);
    }

    #[test]
    fn p2_can_finish_reconnecting_from_devices() {
        let mut d = Driver::new(1280., 800.);
        d.state.seats = 2;
        d.state.section = Section::Devices;
        d.click("Reconectar");
        d.frame(vec![]);
        assert_eq!(prefs(&d).seats.configs[1].connection, ConnectionState::Reconnecting);
        d.click("Completar");
        d.frame(vec![]);
        assert_eq!(prefs(&d).seats.configs[1].connection, ConnectionState::Connected);
        assert!(d.state.device_linked);
    }

    #[test]
    fn virtual_pad_is_registered_only_when_the_editor_saves() {
        for finish in ["Cancelar", "×", "Esc", "fondo", "Guardar"] {
            let mut d = Driver::new(1280., 800.);
            d.state.seats = 1;
            edit_prefs(&d, |p| {
                p.seats.configs[0].device = shell_seats::SeatDevice::Auto;
            });
            open_seat_editor_at(&d.ctx, 0);
            d.click("Vincular mando virtual");
            assert!(prefs(&d).seats.connected_pads.is_empty());
            match finish {
                "Esc" => d.key(Key::Escape),
                "fondo" => {
                    d.press(pos2(5.0, 795.0));
                    d.release(pos2(5.0, 795.0));
                }
                label => d.click(label),
            }
            assert_eq!(open_seat_draft(&d.ctx), None, "{finish}");
            let seats = prefs(&d).seats;
            let saved = finish == "Guardar";
            assert_eq!(seats.connected_pads.len(), usize::from(saved), "{finish}");
            assert_eq!(seats.resolve(1, false)[0].pad_index.is_some(), saved, "{finish}");
        }
    }

    #[test]
    fn vote_fallback_to_one_player_returns_to_surprise() {
        let mut d = Driver::new(1280., 800.);
        d.state.seats = 2;
        d.state.collection = Some("GOG");
        d.click("Modos");
        d.click("Votación por turnos");
        assert_eq!(prefs(&d).modes.tab, shell_modes::ModesTab::Vote);
        d.click("Probar con 1 jugadores");
        let modes = prefs(&d).modes;
        assert_eq!((modes.player_count, modes.tab), (1, shell_modes::ModesTab::Surprise));
        assert_eq!(modes.revealed_game, Some(6));
    }

    #[test]
    fn both_modes_entry_points_discard_results_for_another_player_count() {
        for from_palette in [false, true] {
            let mut d = Driver::new(1280., 800.);
            d.click("Modos");
            d.click("Votación por turnos");
            edit_prefs(&d, |p| (0..3).for_each(|_| p.modes.cast_vote(0)));
            d.frame(vec![]);
            assert!(d.find("Elegir ganador").is_some());
            d.key(Key::Escape);
            d.state.seats = 8;
            if from_palette {
                edit_prefs(&d, |p| p.palette.query = "abrir modos".to_owned());
                set_overlay(&d.ctx, PALETTE_OPEN, true);
                d.click("Abrir Modos (Sorpresa / Votación)");
            } else {
                d.click("Modos");
            }
            d.frame(vec![]);
            assert!(is_overlay_open(&d.ctx, MODES_OPEN));
            assert_eq!(prefs(&d).modes.player_count, 8);
            assert!(!prefs(&d).modes.vote_results);
            assert!(d.find("Elegir ganador").is_none());
        }
    }

    #[test]
    fn settings_window_uses_the_active_palette() {
        let contrast = |a: Color32, b: Color32| {
            let [a, b] = [a, b].map(|c| egui::Rgba::from(c).intensity() + 0.05);
            a.max(b) / a.min(b)
        };
        for theme in atmosphere::Theme::ALL {
            let mut d = Driver::new(1280., 800.);
            atmosphere::set_theme(&d.ctx, theme);
            let pal = atmosphere::current_palette(&d.ctx);
            let style_before = d.ctx.global_style();
            set_overlay(&d.ctx, SETTINGS, true);
            d.frame(vec![]);
            d.frame(vec![]);
            let window = d
                .ctx
                .data(|data| data.get_temp::<egui::Rect>(id_of(SETTINGS_RECT)))
                .unwrap();
            assert!(
                d.rects().iter().any(|r| r.fill == pal.surface
                    && r.rect.width() > window.width() - 4.0
                    && r.rect.height() > window.height() - 4.0
                    && window.expand(2.0).contains_rect(r.rect)),
                "{theme:?}: marco sin la paleta"
            );
            // Título, etiqueta y desplegable legibles sobre los fondos de la ventana.
            for label in ["Ajustes", "Intensidad", "Estándar"] {
                let color = d
                    .text_color(label)
                    .unwrap_or_else(|| panic!("falta {label}"));
                assert!(contrast(color, pal.surface) > 4.5, "{theme:?} {label}");
            }
            let widgets = window_style(&d.ctx, &pal).visuals.widgets;
            assert!(contrast(pal.ink, widgets.inactive.weak_bg_fill) > 4.5);
            assert_eq!(style_before.visuals, d.ctx.global_style().visuals);
        }
    }

    #[test]
    fn all_modals_render_without_panicking() {
        let ctx = egui::Context::default();
        let mut s = State::default();
        for overlay in [
            MODES_OPEN,
            PALETTE_OPEN,
            SPLIT_OPEN,
            PROFILES_OPEN,
            DIFF_OPEN,
            SEAT_EDITOR_OPEN,
            SETTINGS,
        ] {
            let mut prefs = Preferences::default();
            if overlay == SEAT_EDITOR_OPEN {
                prefs.seats.open_editor(0, true);
            }
            ctx.data_mut(|d| d.insert_temp(id_of(PREFS), prefs));
            set_overlay(&ctx, overlay, true);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(1280.0, 800.0),
                )),
                ..Default::default()
            };
            let out = ctx.run_ui(input, |ui| dashboard(&ctx, ui, &mut s));
            assert!(!out.shapes.is_empty(), "empty render for overlay {overlay}");
            out.drop_without_applying_deltas();
            set_overlay(&ctx, overlay, false);
        }
    }
}
