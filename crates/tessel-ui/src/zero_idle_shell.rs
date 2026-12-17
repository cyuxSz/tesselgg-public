#![forbid(unsafe_code)]
use eframe::egui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraySleepPolicy { pub in_tray_or_minimized: bool, pub game_session_active: bool }
impl TraySleepPolicy {
    pub fn should_skip_ui_pass(self, h: f32) -> bool { self.in_tray_or_minimized || h < 64.0 }
    pub fn should_purge_cover_vram(self) -> bool { self.game_session_active || self.in_tray_or_minimized }
}

pub fn build_glow_native_options(start_fullscreen: bool) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title(concat!("TesselGG v", env!("CARGO_PKG_VERSION"))).with_inner_size([1020.0, 840.0]).with_min_inner_size([760.0, 620.0]).with_fullscreen(start_fullscreen),
        dithering: true,
        ..Default::default()
    }
}
