#![forbid(unsafe_code)]
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub const VID_MICROSOFT: u16 = 0x045E; pub const VID_SONY: u16 = 0x054C; pub const VID_NINTENDO: u16 = 0x057E;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PhysicalGamepadModel { Xbox360, XboxOneOrSeries, PlayStation4DualShock4, PlayStation5DualSense, Switch1ProController, Switch1JoyConPair, Switch2ProController, Switch2JoyConPair, JoyConLeft, JoyConRight, GenericSdlHid }

pub fn identify_gamepad_by_vid_pid(vid: u16, pid: u16) -> PhysicalGamepadModel {
    match (vid, pid) {
        (VID_MICROSOFT, 0x028E | 0x028F | 0x0719) => PhysicalGamepadModel::Xbox360,
        (VID_MICROSOFT, _) => PhysicalGamepadModel::XboxOneOrSeries,
        (VID_SONY, 0x05C4 | 0x09CC | 0x0BA0) => PhysicalGamepadModel::PlayStation4DualShock4,
        (VID_SONY, _) => PhysicalGamepadModel::PlayStation5DualSense,
        (VID_NINTENDO, 0x2009) => PhysicalGamepadModel::Switch1ProController,
        (VID_NINTENDO, 0x2006 | 0x2067) => PhysicalGamepadModel::JoyConLeft,
        (VID_NINTENDO, 0x2007 | 0x2066) => PhysicalGamepadModel::JoyConRight,
        (VID_NINTENDO, 0x2008 | 0x200E) => PhysicalGamepadModel::Switch1JoyConPair,
        (VID_NINTENDO, 0x2069) => PhysicalGamepadModel::Switch2ProController,
        (VID_NINTENDO, 0x2068 | 0x2073) => PhysicalGamepadModel::Switch2JoyConPair,
        (VID_NINTENDO, _) => PhysicalGamepadModel::Switch1ProController,
        _ => PhysicalGamepadModel::GenericSdlHid,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedPadState {
    pub south: bool, pub east: bool, pub west: bool, pub north: bool, pub lb: bool, pub rb: bool, pub back: bool, pub start: bool, pub l3: bool, pub r3: bool,
    pub dpad_up: bool, pub dpad_down: bool, pub dpad_left: bool, pub dpad_right: bool,
    pub left_trigger: u8, pub right_trigger: u8, pub thumb_lx: i16, pub thumb_ly: i16, pub thumb_rx: i16, pub thumb_ry: i16,
}
impl NormalizedPadState {
    pub fn with_radial_deadzone(mut self, pct: u8) -> Self {
        let th = (32767.0 * (pct.min(40) as f32 / 100.0)) as i32;
        let f = |v: i16| if (v as i32).abs() < th { 0 } else { v };
        self.thumb_lx = f(self.thumb_lx); self.thumb_ly = f(self.thumb_ly); self.thumb_rx = f(self.thumb_rx); self.thumb_ry = f(self.thumb_ry); self
    }
    pub fn to_xinput_buttons(self, swap_nintendo: bool) -> u16 {
        let (a, b, x, y) = if swap_nintendo { (self.east, self.south, self.north, self.west) } else { (self.south, self.east, self.west, self.north) };
        let mut m = 0u16;
        if self.dpad_up { m |= 0x0001; } if self.dpad_down { m |= 0x0002; } if self.dpad_left { m |= 0x0004; } if self.dpad_right { m |= 0x0008; }
        if self.start { m |= 0x0010; } if self.back { m |= 0x0020; } if self.l3 { m |= 0x0040; } if self.r3 { m |= 0x0080; }
        if self.lb { m |= 0x0100; } if self.rb { m |= 0x0200; } if a { m |= 0x1000; } if b { m |= 0x2000; } if x { m |= 0x4000; } if y { m |= 0x8000; }
        m
    }
}

#[derive(Debug, Default)] pub struct SdlControllerDatabase { pub entries: HashMap<String, String> }
impl SdlControllerDatabase {
    pub fn load_from_path(path: &Path) -> Result<Self> {
        let raw = fs::read_to_string(path)?; let mut entries = HashMap::new();
        for l in raw.lines() { let t = l.trim(); if !t.is_empty() && !t.starts_with('#') { if let Some((g, r)) = t.split_once(',') { if g.len() >= 16 { entries.insert(g.trim().into(), r.into()); } } } }
        Ok(Self { entries })
    }
}
