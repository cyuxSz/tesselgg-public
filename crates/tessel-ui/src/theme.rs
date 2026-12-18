#![forbid(unsafe_code)]
use egui::{Color32, CornerRadius, Margin, RichText, Stroke, Vec2, Visuals};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy)]
pub struct ApplePalette {
    pub canvas: Color32, pub card: Color32, pub card_selected: Color32, pub border: Color32,
    pub text_primary: Color32, pub text_secondary: Color32, pub accent: Color32, pub accent_text: Color32,
    pub success: Color32, pub warning_bg: Color32, pub warning_text: Color32, pub danger: Color32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemePreset { AppleLight, #[default] AppleDark, OledBlack, CrimsonDark, SteamOsSlate }

impl ThemePreset {
    pub const ALL: [Self; 5] = [Self::AppleLight, Self::AppleDark, Self::OledBlack, Self::CrimsonDark, Self::SteamOsSlate];
    pub fn label(self) -> &'static str {
        match self { Self::AppleLight => "Apple Claro", Self::AppleDark => "Apple Oscuro", Self::OledBlack => "OLED Negro", Self::CrimsonDark => "Crimson Plum", Self::SteamOsSlate => "SteamOS Slate" }
    }
    pub fn from_name(s: &str) -> Self { Self::ALL.into_iter().find(|p| format!("{p:?}").eq_ignore_ascii_case(s)).unwrap_or_default() }
    pub fn palette(self) -> ApplePalette {
        match self {
            Self::AppleLight => ApplePalette { canvas: Color32::from_rgb(245, 245, 247), card: Color32::WHITE, card_selected: Color32::from_rgb(235, 244, 255), border: Color32::from_rgb(210, 210, 215), text_primary: Color32::from_rgb(29, 29, 31), text_secondary: Color32::from_rgb(110, 110, 115), accent: Color32::from_rgb(0, 113, 227), accent_text: Color32::WHITE, success: Color32::from_rgb(40, 205, 65), warning_bg: Color32::from_rgb(255, 244, 229), warning_text: Color32::from_rgb(166, 85, 0), danger: Color32::from_rgb(215, 0, 21) },
            Self::AppleDark => ApplePalette { canvas: Color32::from_rgb(12, 12, 14), card: Color32::from_rgb(28, 28, 30), card_selected: Color32::from_rgb(22, 42, 68), border: Color32::from_rgb(56, 56, 58), text_primary: Color32::from_rgb(245, 245, 247), text_secondary: Color32::from_rgb(142, 142, 147), accent: Color32::from_rgb(10, 132, 255), accent_text: Color32::WHITE, success: Color32::from_rgb(48, 209, 88), warning_bg: Color32::from_rgb(58, 38, 12), warning_text: Color32::from_rgb(255, 179, 64), danger: Color32::from_rgb(255, 69, 58) },
            Self::OledBlack => ApplePalette { canvas: Color32::BLACK, card: Color32::from_rgb(18, 18, 20), card_selected: Color32::from_rgb(14, 34, 58), border: Color32::from_rgb(42, 42, 46), text_primary: Color32::from_rgb(250, 250, 252), text_secondary: Color32::from_rgb(142, 142, 147), accent: Color32::from_rgb(10, 132, 255), accent_text: Color32::WHITE, success: Color32::from_rgb(48, 209, 88), warning_bg: Color32::from_rgb(48, 32, 8), warning_text: Color32::from_rgb(255, 186, 73), danger: Color32::from_rgb(255, 69, 58) },
            Self::CrimsonDark => ApplePalette { canvas: Color32::from_rgb(24, 12, 20), card: Color32::from_rgb(48, 23, 40), card_selected: Color32::from_rgb(86, 26, 48), border: Color32::from_rgb(112, 42, 68), text_primary: Color32::from_rgb(248, 242, 245), text_secondary: Color32::from_rgb(188, 156, 172), accent: Color32::from_rgb(217, 42, 70), accent_text: Color32::WHITE, success: Color32::from_rgb(52, 211, 153), warning_bg: Color32::from_rgb(72, 34, 24), warning_text: Color32::from_rgb(255, 196, 112), danger: Color32::from_rgb(255, 82, 102) },
            Self::SteamOsSlate => ApplePalette { canvas: Color32::from_rgb(23, 26, 33), card: Color32::from_rgb(27, 40, 56), card_selected: Color32::from_rgb(38, 66, 94), border: Color32::from_rgb(54, 78, 102), text_primary: Color32::from_rgb(235, 242, 248), text_secondary: Color32::from_rgb(143, 152, 160), accent: Color32::from_rgb(102, 192, 244), accent_text: Color32::from_rgb(16, 24, 34), success: Color32::from_rgb(91, 163, 43), warning_bg: Color32::from_rgb(66, 52, 20), warning_text: Color32::from_rgb(255, 208, 92), danger: Color32::from_rgb(235, 87, 87) },
        }
    }
    pub fn apply(self, ctx: &egui::Context) {
        let p = self.palette();
        let mut v = if matches!(self, Self::AppleLight) { Visuals::light() } else { Visuals::dark() };
        v.panel_fill = p.canvas; v.window_fill = p.card; v.override_text_color = Some(p.text_primary); v.selection.bg_fill = p.accent;
        ctx.set_visuals(v);
    }
}

pub fn apple_card(p: ApplePalette) -> egui::Frame { egui::Frame::new().fill(p.card).stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(16)).inner_margin(Margin::same(16)) }
pub fn apple_pill_button(label: &str, fill: Color32, text_color: Color32, min_w: f32) -> egui::Button<'_> { egui::Button::new(RichText::new(label).size(13.5).strong().color(text_color)).fill(fill).corner_radius(CornerRadius::same(20)).min_size(Vec2::new(min_w, 38.0)) }
