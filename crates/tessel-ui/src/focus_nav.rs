#![forbid(unsafe_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavAction { Up, Down, Left, Right, Confirm, Back, NextTab, PrevTab, ToggleCommandPalette, ToggleFullscreen }
#[derive(Debug, Clone, Default)]
pub struct FocusManager { pub focused_card_index: usize, pub gamepad_nav_active: bool, prev_mask: u16 }
impl FocusManager {
    pub fn poll_actions(&mut self, ctx: &egui::Context, xmask: u16) -> Vec<NavAction> {
        let mut acts = Vec::new();
        let newly = xmask & !self.prev_mask; self.prev_mask = xmask;
        if newly != 0 {
            self.gamepad_nav_active = true;
            if (newly & 0x0001) != 0 { acts.push(NavAction::Up); } if (newly & 0x0002) != 0 { acts.push(NavAction::Down); }
            if (newly & 0x0004) != 0 { acts.push(NavAction::Left); } if (newly & 0x0008) != 0 { acts.push(NavAction::Right); }
            if (newly & 0x1000) != 0 { acts.push(NavAction::Confirm); } if (newly & 0x2000) != 0 { acts.push(NavAction::Back); }
            if (newly & 0x0100) != 0 { acts.push(NavAction::PrevTab); } if (newly & 0x0200) != 0 { acts.push(NavAction::NextTab); }
            if (newly & 0x8000) != 0 { acts.push(NavAction::ToggleCommandPalette); }
        }
        let wants_kb = ctx.egui_wants_keyboard_input();
        ctx.input(|i| {
            if (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::K) { acts.push(NavAction::ToggleCommandPalette); }
            if i.key_pressed(egui::Key::F11) { acts.push(NavAction::ToggleFullscreen); }
            if !wants_kb {
                if i.key_pressed(egui::Key::ArrowUp) { self.gamepad_nav_active = true; acts.push(NavAction::Up); }
                if i.key_pressed(egui::Key::ArrowDown) { self.gamepad_nav_active = true; acts.push(NavAction::Down); }
                if i.key_pressed(egui::Key::ArrowLeft) { self.gamepad_nav_active = true; acts.push(NavAction::Left); }
                if i.key_pressed(egui::Key::ArrowRight) { self.gamepad_nav_active = true; acts.push(NavAction::Right); }
                if i.key_pressed(egui::Key::Enter) { acts.push(NavAction::Confirm); }
            }
        });
        acts
    }
    pub fn move_in_grid(&mut self, act: NavAction, cols: usize, total: usize) -> bool {
        if total == 0 { self.focused_card_index = 0; return false; }
        let c = cols.max(1); let cur = self.focused_card_index.min(total - 1);
        let next = match act { NavAction::Left => cur.saturating_sub(1), NavAction::Right => (cur + 1).min(total - 1), NavAction::Up => cur.saturating_sub(c), NavAction::Down => (cur + c).min(total - 1), _ => cur };
        if next != cur { self.focused_card_index = next; true } else { false }
    }
}
