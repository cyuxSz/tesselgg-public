#![forbid(unsafe_code)]
use crate::theme::ApplePalette;
use egui::{Align2, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy)]
pub struct Spring1D { pub value: f32, pub velocity: f32, pub target: f32, pub stiffness: f32, pub damping: f32 }
impl Spring1D {
    pub fn new(v: f32) -> Self { Self { value: v, velocity: 0.0, target: v, stiffness: 260.0, damping: 26.0 } }
    pub fn with_tuning(mut self, s: f32, d: f32) -> Self { self.stiffness = s; self.damping = d; self }
    pub fn set_target(&mut self, t: f32) { self.target = t; }
    pub fn step(&mut self, dt: f32) -> bool {
        let cdt = dt.clamp(0.001, 0.05); let disp = self.target - self.value;
        if disp.abs() < 0.001 && self.velocity.abs() < 0.001 { self.value = self.target; self.velocity = 0.0; return false; }
        let acc = self.stiffness * disp - self.damping * self.velocity;
        self.velocity += acc * cdt; self.value += self.velocity * cdt; true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum ToastLevel { Info, Success, Warning, Error }
pub struct ToastItem { pub level: ToastLevel, pub title: String, pub detail: String, pub created_at: Instant, pub ttl: Duration, pub slide: Spring1D }
#[derive(Default)] pub struct ToastQueue { items: Vec<ToastItem> }
impl ToastQueue {
    pub fn push(&mut self, level: ToastLevel, title: impl Into<String>, detail: impl Into<String>) {
        let mut s = Spring1D::new(0.0).with_tuning(280.0, 28.0); s.set_target(1.0);
        self.items.push(ToastItem { level, title: title.into(), detail: detail.into(), created_at: Instant::now(), ttl: Duration::from_millis(3600), slide: s });
        if self.items.len() > 4 { self.items.remove(0); }
    }
    pub fn draw_overlay(&mut self, ctx: &egui::Context, p: ApplePalette) {
        if self.items.is_empty() { return; }
        let dt = ctx.input(|i| i.unstable_dt);
        self.items.retain(|t| t.created_at.elapsed() < t.ttl);
        if self.items.is_empty() { return; }
        let screen = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("tessel_toast")));
        let (cw, ch, gap) = (320.0_f32.min(screen.width() - 32.0), 54.0, 8.0);
        for (idx, item) in self.items.iter_mut().rev().enumerate() {
            if item.ttl.saturating_sub(item.created_at.elapsed()) < Duration::from_millis(350) { item.slide.set_target(0.0); }
            item.slide.step(dt);
            let t = item.slide.value.clamp(0.0, 1.0);
            let col = match item.level { ToastLevel::Info => p.accent, ToastLevel::Success => p.success, ToastLevel::Warning => p.warning_text, ToastLevel::Error => p.danger };
            let by = screen.bottom() - 18.0 - (idx as f32) * (ch + gap) + (1.0 - t) * 18.0;
            let rect = Rect::from_min_size(Pos2::new(screen.right() - cw - 18.0, by - ch), Vec2::new(cw, ch));
            painter.rect_filled(rect, CornerRadius::same(14), p.card);
            painter.rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.2, col), StrokeKind::Inside);
            painter.text(Pos2::new(rect.left() + 14.0, rect.top() + 12.0), Align2::LEFT_TOP, &item.title, FontId::proportional(13.0), p.text_primary);
            if !item.detail.is_empty() { painter.text(Pos2::new(rect.left() + 14.0, rect.top() + 30.0), Align2::LEFT_TOP, &item.detail, FontId::proportional(11.0), p.text_secondary); }
        }
        ctx.request_repaint_after(Duration::from_millis(33));
    }
}
