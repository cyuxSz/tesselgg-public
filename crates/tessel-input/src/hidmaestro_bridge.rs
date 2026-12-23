#![forbid(unsafe_code)]
use crate::controller_profiles::NormalizedPadState;
use crate::virtual_bus::{detect_available_backends, EmulatedPersona, VirtualBusKind};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HidMaestroProfileSpec { pub profile_id: &'static str, pub vid: u16, pub pid: u16, pub display_name: &'static str }

pub fn resolve_hidmaestro_profile(persona: EmulatedPersona) -> HidMaestroProfileSpec {
    match persona {
        EmulatedPersona::Xbox360 => HidMaestroProfileSpec { profile_id: "xbox-360-wired", vid: 0x045E, pid: 0x028E, display_name: "Xbox 360 Wired (UMDF2)" },
        EmulatedPersona::XboxOneSeries => HidMaestroProfileSpec { profile_id: "xbox-one-wired", vid: 0x045E, pid: 0x02EA, display_name: "Xbox One/Series (UMDF2)" },
        EmulatedPersona::DualShock4 => HidMaestroProfileSpec { profile_id: "dualshock-4-v2", vid: 0x054C, pid: 0x09CC, display_name: "DualShock 4 v2 (UMDF2)" },
        EmulatedPersona::DualSensePs5 => HidMaestroProfileSpec { profile_id: "dualsense-wired", vid: 0x054C, pid: 0x0CE6, display_name: "PS5 DualSense (UMDF2)" },
        EmulatedPersona::SwitchPro => HidMaestroProfileSpec { profile_id: "nintendo-switch-pro", vid: 0x057E, pid: 0x2009, display_name: "Switch Pro (UMDF2)" },
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum HidMaestroBridgeCommand {
    Attach { seat: u8, profile_id: String, vid: u16, pid: u16 },
    UpdateState { seat: u8, buttons_mask: u16, lt: u8, rt: u8, lx: i16, ly: i16, rx: i16, ry: i16 },
    ReleaseAll { seat: u8 },
    Detach { seat: u8 },
}

pub fn find_hidmaestro_bridge_exe(ws: &Path) -> Option<PathBuf> {
    [ws.join("tools").join("hidmaestro").join("HIDMaestroBridge.exe"), PathBuf::from(r"C:\Program Files\HIDMaestro\HIDMaestroBridge.exe")].into_iter().find(|p| p.is_file())
}

pub struct HidMaestroSeatHandle { pub seat_index: u8, pub profile: HidMaestroProfileSpec, child: Child }
impl HidMaestroSeatHandle {
    pub fn spawn_for_seat(bridge: &Path, seat: u8, persona: EmulatedPersona) -> Result<Self> {
        if seat >= 4 || !bridge.is_file() { bail!("Asiento o puente HIDMaestro inválido"); }
        let profile = resolve_hidmaestro_profile(persona);
        let mut child = Command::new(bridge).args(["--stdio-bridge", "--seat", &seat.to_string()]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().context("HIDMaestroBridge")?;
        let line = serde_json::to_string(&HidMaestroBridgeCommand::Attach { seat, profile_id: profile.profile_id.into(), vid: profile.vid, pid: profile.pid })? + "\n";
        if let Some(st) = child.stdin.as_mut() { st.write_all(line.as_bytes())?; st.flush()?; }
        Ok(Self { seat_index: seat, profile, child })
    }
    pub fn send_pad_state(&mut self, state: NormalizedPadState, swap: bool) -> Result<()> {
        let line = serde_json::to_string(&HidMaestroBridgeCommand::UpdateState { seat: self.seat_index, buttons_mask: state.to_xinput_buttons(swap), lt: state.left_trigger, rt: state.right_trigger, lx: state.thumb_lx, ly: state.thumb_ly, rx: state.thumb_rx, ry: state.thumb_ry })? + "\n";
        if let Some(st) = self.child.stdin.as_mut() { st.write_all(line.as_bytes())?; st.flush()?; }
        Ok(())
    }
}
impl Drop for HidMaestroSeatHandle {
    fn drop(&mut self) {
        if let Some(st) = self.child.stdin.as_mut() {
            for cmd in [HidMaestroBridgeCommand::ReleaseAll { seat: self.seat_index }, HidMaestroBridgeCommand::Detach { seat: self.seat_index }] {
                if let Ok(s) = serde_json::to_string(&cmd) { let _ = st.write_all(format!("{s}\n").as_bytes()); }
            }
            let _ = st.flush();
        }
        let _ = self.child.kill(); let _ = self.child.wait();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtualInputRoutePlan { pub selected_bus: VirtualBusKind, pub requires_sunshine_gamepad: bool, pub advisory_note: String }

pub fn plan_virtual_input_route(ws: &Path, viiper_addr: &str, kernel_ac: bool) -> VirtualInputRoutePlan {
    if kernel_ac { return VirtualInputRoutePlan { selected_bus: VirtualBusKind::NoneAvailable, requires_sunshine_gamepad: false, advisory_note: "Anti-cheat de kernel detectado: usa mandos físicos o Steam Remote Play.".into() }; }
    let det = detect_available_backends(viiper_addr);
    if det.hidmaestro_installed && find_hidmaestro_bridge_exe(ws).is_some() {
        VirtualInputRoutePlan { selected_bus: VirtualBusKind::HidMaestroUmdf, requires_sunshine_gamepad: false, advisory_note: "HIDMaestro UMDF2 activo (sin reiniciar ni suscripción Sunshine).".into() }
    } else if det.viiper_available {
        VirtualInputRoutePlan { selected_bus: VirtualBusKind::ViiperUsbip, requires_sunshine_gamepad: false, advisory_note: "VIIPER USB/IP activo.".into() }
    } else if det.vigembus_installed {
        VirtualInputRoutePlan { selected_bus: VirtualBusKind::ViGEmBusLegacy, requires_sunshine_gamepad: false, advisory_note: "ViGEmBus 1.22.0 activo.".into() }
    } else {
        VirtualInputRoutePlan { selected_bus: VirtualBusKind::NoneAvailable, requires_sunshine_gamepad: true, advisory_note: "Sin bus virtual detectado (instala HIDMaestro o ViGEmBus).".into() }
    }
}
