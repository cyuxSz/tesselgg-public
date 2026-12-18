#![forbid(unsafe_code)]
use crate::spring_anim::Spring1D;
use crate::theme::ApplePalette;
use egui::{CornerRadius, RichText, Stroke};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LaunchStage { PreparingInstances, ConfiguringProfiles, SpawningProcesses, WaitingForWindows, Ready }
impl LaunchStage {
    pub fn label(self) -> &'static str {
        match self { Self::PreparingInstances => "1/4 Aislando instancias...", Self::ConfiguringProfiles => "2/4 Perfiles y Goldberg...", Self::SpawningProcesses => "3/4 Procesos + CPU Sets...", Self::WaitingForWindows => "4/4 Acomodando ventanas DPI v2...", Self::Ready => "Listo" }
    }
}

pub struct SplashCurtainState { pub active: bool, pub title: String, pub stage: LaunchStage, opacity: Spring1D }
impl Default for SplashCurtainState { fn default() -> Self { Self { active: false, title: String::new(), stage: LaunchStage::PreparingInstances, opacity: Spring1D::new(0.0) } } }
impl SplashCurtainState {
    pub fn begin(&mut self, t: impl Into<String>) { self.active = true; self.title = t.into(); self.stage = LaunchStage::PreparingInstances; self.opacity.set_target(1.0); }
    pub fn advance(&mut self, s: LaunchStage) { self.stage = s; if s == LaunchStage::Ready { self.opacity.set_target(0.0); } }
    pub fn draw(&mut self, ctx: &egui::Context, p: ApplePalette) {
        if !self.active { return; }
        let settling = self.opacity.step(ctx.input(|i| i.unstable_dt));
        if self.stage == LaunchStage::Ready && !settling && self.opacity.value <= 0.01 { self.active = false; return; }
        egui::Window::new("tessel_splash").title_bar(false).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(egui::Frame::new().fill(p.card).stroke(Stroke::new(1.3, p.accent)).corner_radius(CornerRadius::same(18)).inner_margin(egui::Margin::same(22)))
            .show(ctx, |ui| { ui.set_min_width(380.0); ui.label(RichText::new(&self.title).size(18.0).strong()); ui.add_space(8.0); ui.label(RichText::new(self.stage.label()).size(13.0).color(p.text_secondary)); });
        if settling { ctx.request_repaint(); }
    }
}
