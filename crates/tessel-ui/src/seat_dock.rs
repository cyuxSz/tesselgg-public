#![forbid(unsafe_code)]
use crate::playability::draw_seat_readiness;
use crate::theme::ApplePalette;
use tessel_core::playability::Readiness;
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Stroke, StrokeKind, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DeckViewMode { #[default] TactileGrid, OperationalTable, Couch10Foot, LayoutCanvas }
impl DeckViewMode {
    pub const ALL: [Self; 4] = [Self::TactileGrid, Self::OperationalTable, Self::Couch10Foot, Self::LayoutCanvas];
    pub fn label(self) -> &'static str { match self { Self::TactileGrid => "Deck Grid", Self::OperationalTable => "Tabla", Self::Couch10Foot => "Modo Sofá", Self::LayoutCanvas => "Lienzo" } }
}

#[derive(Debug, Clone)]
pub struct SeatTileInfo { pub seat_index: u8, pub occupied: bool, pub player_name: String, pub device_label: String, pub cpu_set_badge: String, pub rtt_ms: Option<u32>, pub input_pulse_active: bool }
impl SeatTileInfo {
    pub fn empty(seat_index: u8) -> Self { Self { seat_index, occupied: false, player_name: format!("Asiento P{}", seat_index + 1), device_label: "Libre · Conecta mando".into(), cpu_set_badge: "Auto".into(), rtt_ms: None, input_pulse_active: false } }
}

const SEAT_COLS: [Color32; 4] = [Color32::from_rgb(0, 113, 227), Color32::from_rgb(48, 209, 88), Color32::from_rgb(255, 159, 10), Color32::from_rgb(191, 90, 242)];

pub fn draw_seat_dock(ui: &mut egui::Ui, p: ApplePalette, seats: &[SeatTileInfo; 4]) -> Option<u8> {
    let mut clicked = None;
    let cw = ((ui.available_width() - 30.0) / 4.0).max(145.0);
    ui.horizontal(|ui| {
        for s in seats {
            let col = SEAT_COLS[(s.seat_index as usize) % 4];
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(cw, 66.0), egui::Sense::click());
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::accesskit::Role::Button,
                    ui.is_enabled(),
                    format!("P{}: {}. {}", s.seat_index + 1, s.player_name, s.device_label),
                )
            });
            let pt = ui.painter();
            pt.rect_filled(rect, CornerRadius::same(14), if s.occupied { p.card } else { p.canvas });
            let outline = if resp.has_focus() { p.accent } else if s.occupied { col } else { p.border };
            let width = if s.input_pulse_active || resp.has_focus() { 2.0 } else { 1.0 };
            pt.rect_stroke(rect, CornerRadius::same(14), Stroke::new(width, outline), StrokeKind::Inside);
            let c = Pos2::new(rect.left() + 20.0, rect.top() + 22.0);
            pt.circle_filled(c, 10.0, if s.occupied { col } else { p.border });
            pt.text(c, Align2::CENTER_CENTER, format!("P{}", s.seat_index + 1), FontId::proportional(10.0), Color32::WHITE);
            pt.text(Pos2::new(rect.left() + 38.0, rect.top() + 12.0), Align2::LEFT_TOP, &s.player_name, FontId::proportional(12.5), p.text_primary);
            pt.text(Pos2::new(rect.left() + 38.0, rect.top() + 28.0), Align2::LEFT_TOP, &s.device_label, FontId::proportional(10.5), p.text_secondary);
            let tel = match s.rtt_ms { Some(r) => format!("{} · {r} ms", s.cpu_set_badge), None => format!("{} · Local", s.cpu_set_badge) };
            pt.text(Pos2::new(rect.left() + 12.0, rect.bottom() - 16.0), Align2::LEFT_TOP, tel, FontId::monospace(9.5), if s.occupied { col } else { p.text_secondary });
            if resp.clicked() { clicked = Some(s.seat_index); }
        }
    });
    clicked
}

/// Renders a local setup issue beneath the existing seat controls, without changing what a
/// click on a seat does. Call with the selected edition's assessment, not a catalog-wide result.
pub fn draw_seat_dock_with_readiness(
    ui: &mut egui::Ui,
    p: ApplePalette,
    seats: &[SeatTileInfo; 4],
    readiness: &Readiness,
) -> Option<u8> {
    let clicked = draw_seat_dock(ui, p, seats);
    draw_seat_readiness(ui, readiness);
    clicked
}
