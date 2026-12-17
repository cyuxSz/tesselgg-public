#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] pub enum TouchLayoutPreset { StandardGamepad, Arcade2D, TwinStick, MinimalParty }
#[derive(Debug, Clone, Serialize, Deserialize)] pub struct TouchControlRegion { pub id: String, pub label: String, pub x: f32, pub y: f32, pub radius: f32, pub xinput_bit: u16 }
#[derive(Debug, Clone, Serialize, Deserialize)] pub struct TouchOverlayProfile { pub preset: TouchLayoutPreset, pub opacity: f32, pub haptic_vibrate_ms: u16, pub stick_deadzone_pct: u8, pub regions: Vec<TouchControlRegion> }
impl TouchOverlayProfile {
    pub fn from_preset(preset: TouchLayoutPreset) -> Self {
        let mut regions = vec![
            TouchControlRegion { id: "A".into(), label: "A".into(), x: 0.84, y: 0.74, radius: 0.065, xinput_bit: 0x1000 },
            TouchControlRegion { id: "B".into(), label: "B".into(), x: 0.92, y: 0.60, radius: 0.065, xinput_bit: 0x2000 },
            TouchControlRegion { id: "X".into(), label: "X".into(), x: 0.76, y: 0.60, radius: 0.065, xinput_bit: 0x4000 },
            TouchControlRegion { id: "Y".into(), label: "Y".into(), x: 0.84, y: 0.46, radius: 0.065, xinput_bit: 0x8000 },
        ];
        if matches!(preset, TouchLayoutPreset::StandardGamepad | TouchLayoutPreset::TwinStick) {
            regions.push(TouchControlRegion { id: "LB".into(), label: "LB".into(), x: 0.12, y: 0.16, radius: 0.055, xinput_bit: 0x0100 });
            regions.push(TouchControlRegion { id: "RB".into(), label: "RB".into(), x: 0.88, y: 0.16, radius: 0.055, xinput_bit: 0x0200 });
        }
        Self { preset, opacity: 0.65, haptic_vibrate_ms: 12, stick_deadzone_pct: 12, regions }
    }
}
