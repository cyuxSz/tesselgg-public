#![forbid(unsafe_code)]
use crate::faceted_filters::contains_ignore_case;
use crate::theme::ApplePalette;
use egui::{CornerRadius, Stroke};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteCommandId {
    HostCurrentGame,
    OpenGuestJoin,
    ScanAllLaunchers,
    ReapplyWindowGrid,
    ToggleFullscreen,
    RunDoctor,
}
#[derive(Debug, Clone)]
pub struct PaletteEntry {
    pub id: PaletteCommandId,
    pub category: &'static str,
    pub title: String,
}

#[derive(Default)]
pub struct CommandPaletteState {
    pub open: bool,
    pub query: String,
    pub selected_idx: usize,
    focus_req: bool,
}
impl CommandPaletteState {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            self.query.clear();
            self.selected_idx = 0;
            self.focus_req = true;
        }
    }
    pub fn draw(
        &mut self,
        ctx: &egui::Context,
        p: ApplePalette,
        entries: &[PaletteEntry],
    ) -> Option<PaletteCommandId> {
        if !self.open {
            return None;
        }
        let q = self.query.trim();
        let filtered: Vec<&PaletteEntry> = entries
            .iter()
            .filter(|e| q.is_empty() || contains_ignore_case(&e.title, q))
            .collect();
        let mut chosen = None;
        ctx.input(|i| {
            if i.key_pressed(egui::Key::Escape) {
                self.open = false;
            } else if !filtered.is_empty() && i.key_pressed(egui::Key::Enter) {
                chosen = Some(filtered[self.selected_idx.min(filtered.len() - 1)].id.clone());
            }
        });
        if !self.open {
            return None;
        }
        egui::Window::new("tessel_cmd_pal")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 68.0])
            .frame(
                egui::Frame::new()
                    .fill(p.card)
                    .stroke(Stroke::new(1.3, p.accent))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(egui::Margin::same(16)),
            )
            .show(ctx, |ui| {
                ui.set_min_width(440.0);
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text("Buscar acción (Hostear, Doctor, Escanear...)")
                        .desired_width(430.0),
                );
                if self.focus_req {
                    r.request_focus();
                    self.focus_req = false;
                }
                ui.add_space(6.0);
                for item in filtered.iter().take(6) {
                    if ui
                        .selectable_label(false, format!("[{}] {}", item.category, item.title))
                        .clicked()
                    {
                        chosen = Some(item.id.clone());
                    }
                }
            });
        if chosen.is_some() {
            self.open = false;
        }
        chosen
    }
}
