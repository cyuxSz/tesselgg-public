#![forbid(unsafe_code)]
use crate::cover_cache::CoverTextureCache;
use crate::deck_filters::{format_playtime_badge, DeckGameItem};
use crate::playability::draw_game_readiness;
use crate::spring_anim::Spring1D;
use crate::theme::ApplePalette;
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2};
use std::collections::HashMap;
use tessel_core::playability::Readiness;
use tessel_core::scanners::GameSource;

pub fn source_color(s: GameSource) -> Color32 {
    match s { GameSource::Steam => Color32::from_rgb(102, 192, 244), GameSource::GogGalaxy => Color32::from_rgb(168, 85, 247), GameSource::EpicGames => Color32::from_rgb(148, 163, 184), GameSource::BattleNet => Color32::from_rgb(0, 174, 255), GameSource::LocalCustom => Color32::from_rgb(217, 42, 70) }
}

pub fn draw_animated_segmented_tabs(ui: &mut egui::Ui, p: ApplePalette, labels: &[&str], selected: &mut usize, spring: &mut Spring1D) -> bool {
    let count = labels.len().max(1);
    let total_w = (count as f32 * 116.0).min(ui.available_width());
    let tab_w = total_w / count as f32;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, 34.0), egui::Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(17), p.card);
    painter.rect_stroke(rect, CornerRadius::same(17), Stroke::new(1.0, p.border), StrokeKind::Inside);
    let mut changed = false;
    if resp.clicked() { if let Some(pos) = resp.interact_pointer_pos() { let idx = (((pos.x - rect.left()) / tab_w).floor() as usize).min(count - 1); if idx != *selected { *selected = idx; changed = true; } } }
    spring.set_target(*selected as f32);
    if spring.step(ui.ctx().input(|i| i.unstable_dt)) { ui.ctx().request_repaint(); }
    let pill = Rect::from_min_size(Pos2::new(rect.left() + spring.value * tab_w + 3.0, rect.top() + 3.0), Vec2::new(tab_w - 6.0, 28.0));
    painter.rect_filled(pill, CornerRadius::same(14), p.accent);
    for (i, lbl) in labels.iter().enumerate() {
        let cell = Rect::from_min_size(Pos2::new(rect.left() + i as f32 * tab_w, rect.top()), Vec2::new(tab_w, 34.0));
        painter.text(cell.center(), Align2::CENTER_CENTER, *lbl, FontId::proportional(12.0), if i == *selected { p.accent_text } else { p.text_primary });
    }
    changed
}

#[derive(Default)] pub struct DeckCardMotionMap { springs: HashMap<String, Spring1D> }
impl DeckCardMotionMap {
    pub fn step(&mut self, ctx: &egui::Context, id: &str, active: bool) -> f32 {
        let sp = self.springs.entry(id.into()).or_insert_with(|| Spring1D::new(0.0).with_tuning(300.0, 26.0));
        sp.set_target(if active { 1.0 } else { 0.0 });
        if sp.step(ctx.input(|i| i.unstable_dt)) { ctx.request_repaint(); }
        sp.value.clamp(0.0, 1.0)
    }
}

pub fn draw_tactile_deck_card(ui: &mut egui::Ui, p: ApplePalette, item: &DeckGameItem, selected: bool, focused: bool, cache: &mut CoverTextureCache, motion: &mut DeckCardMotionMap) -> bool {
    draw_tactile_deck_card_with_readiness(ui, p, item, (selected, focused), cache, motion, None)
}

/// The optional assessment is for this game's edition and active local mode, not a launch gate.
pub fn draw_tactile_deck_card_with_readiness(
    ui: &mut egui::Ui,
    p: ApplePalette,
    item: &DeckGameItem,
    (selected, focused): (bool, bool),
    cache: &mut CoverTextureCache,
    motion: &mut DeckCardMotionMap,
    readiness: Option<&Readiness>,
) -> bool {
    ui.push_id(&item.id, |ui| {
        ui.vertical(|ui| {
            ui.set_max_width(CARD_WIDTH);
            let clicked = draw_card(ui, p, item, selected, focused, cache, motion);
            draw_game_readiness(ui, readiness);
            clicked
        }).inner
    }).inner
}

const CARD_WIDTH: f32 = 216.0;

fn draw_card(ui: &mut egui::Ui, p: ApplePalette, item: &DeckGameItem, selected: bool, focused: bool, cache: &mut CoverTextureCache, motion: &mut DeckCardMotionMap) -> bool {
    let (alloc, resp) = ui.allocate_exact_size(Vec2::new(CARD_WIDTH, 214.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, ui.is_enabled(), &item.title));
    let focused = focused || resp.has_focus();
    let lift = motion.step(ui.ctx(), &item.id, resp.hovered() || focused);
    let rect = alloc.translate(Vec2::new(0.0, -3.5 * lift));
    let painter = ui.painter(); let accent = source_color(item.source);
    if lift > 0.01 { painter.rect_filled(rect.translate(Vec2::new(0.0, 4.0 * lift)), CornerRadius::same(16), Color32::from_black_alpha((26.0 * lift) as u8)); }
    painter.rect_filled(rect, CornerRadius::same(16), if selected { p.card_selected } else { p.card });
    painter.rect_stroke(rect, CornerRadius::same(16), Stroke::new(if selected || focused { 2.0 } else { 1.1 }, if selected || focused { p.accent } else if resp.hovered() { accent } else { p.border }), StrokeKind::Inside);
    let art = Rect::from_min_size(Pos2::new(rect.left() + 8.0, rect.top() + 8.0), Vec2::new(rect.width() - 16.0, 136.0));
    if let Some(tid) = item.cover_path.as_deref().and_then(|s| cache.get_or_request(&item.id, s)) {
        painter.image(tid, art, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    } else { painter.rect_filled(art, CornerRadius::same(10), accent.linear_multiply(0.15)); }
    painter.text(Pos2::new(rect.left() + 12.0, art.bottom() + 10.0), Align2::LEFT_TOP, &item.title, FontId::proportional(14.0), p.text_primary);
    painter.text(Pos2::new(rect.left() + 12.0, art.bottom() + 30.0), Align2::LEFT_TOP, format!("{} · 1–{}P · {}", item.source.label(), item.max_players, format_playtime_badge(item.total_playtime_secs)), FontId::proportional(11.0), p.text_secondary);
    resp.clicked()
}
