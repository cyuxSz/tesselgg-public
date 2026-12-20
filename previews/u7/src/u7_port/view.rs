//! The same egui scene is used by the native example and by offscreen validation.
use eframe::egui;

pub fn draw(ui: &mut egui::Ui, state: &mut super::model::State) {
    // A single opaque background makes a repaint independent of the native clear color.
    let bounds = ui.max_rect();
    ui.painter()
        .rect_filled(bounds, 0, egui::Color32::from_rgb(14, 17, 21));
    let ctx = ui.ctx().clone();
    super::shell::dashboard(&ctx, ui, state);
}
