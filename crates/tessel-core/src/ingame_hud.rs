#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HudHotkey {
    Keyboard {
        ctrl: bool,
        shift: bool,
        alt: bool,
        key: char,
    },
    Guide,
}

impl Default for HudHotkey {
    fn default() -> Self {
        Self::Keyboard {
            ctrl: true,
            shift: true,
            alt: false,
            key: 'T',
        }
    }
}

impl HudHotkey {
    pub fn matches(
        &self,
        ctrl: bool,
        shift: bool,
        alt: bool,
        key: Option<char>,
        guide: bool,
    ) -> bool {
        match self {
            Self::Guide => guide,
            Self::Keyboard {
                ctrl: expected_ctrl,
                shift: expected_shift,
                alt: expected_alt,
                key: expected_key,
            } => {
                !guide
                    && ctrl == *expected_ctrl
                    && shift == *expected_shift
                    && alt == *expected_alt
                    && key.is_some_and(|pressed| {
                        pressed.eq_ignore_ascii_case(expected_key)
                    })
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum HudAction {
    RefocusWindows,
    ToggleMuteSeat(u8),
    SetSeatVolume(u8, f32),
    CleanStopSession,
    TogglePrivacyCurtain,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HudSeatState {
    pub connected: bool,
    pub muted: bool,
    pub volume: f32,
    pub ping_ms: Option<u32>,
}

impl Default for HudSeatState {
    fn default() -> Self {
        Self {
            connected: false,
            muted: false,
            volume: 1.0,
            ping_ms: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PingSummary {
    pub connected_seats: usize,
    pub min_ms: u32,
    pub average_ms: u32,
    pub max_ms: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HudCommand {
    pub sequence: u64,
    pub action: HudAction,
    pub trace: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IngameHudState {
    pub overlay_visible: bool,
    pub privacy_curtain: bool,
    pub hotkey: HudHotkey,
    pub seats: BTreeMap<u8, HudSeatState>,
    pub ping_summary: Option<PingSummary>,
    pub command_log: Vec<HudCommand>,
    /// Los registros guardados antes no lo traían: ver `take_sequence`.
    #[serde(default)]
    next_sequence: u64,
}

impl Default for IngameHudState {
    fn default() -> Self {
        Self::new()
    }
}

impl IngameHudState {
    pub fn new() -> Self {
        Self {
            overlay_visible: false,
            privacy_curtain: false,
            hotkey: HudHotkey::default(),
            seats: BTreeMap::new(),
            ping_summary: None,
            command_log: Vec::new(),
            next_sequence: 1,
        }
    }

    pub fn handle_hotkey(
        &mut self,
        ctrl: bool,
        shift: bool,
        alt: bool,
        key: Option<char>,
        guide: bool,
    ) -> bool {
        if self.hotkey.matches(ctrl, shift, alt, key, guide) {
            self.overlay_visible = !self.overlay_visible;
            true
        } else {
            false
        }
    }

    pub fn set_seat_status(
        &mut self,
        seat: u8,
        connected: bool,
        ping_ms: Option<u32>,
    ) -> Result<()> {
        validate_seat(seat)?;

        let state = self.seats.entry(seat).or_default();
        state.connected = connected;
        state.ping_ms = if connected { ping_ms } else { None };
        self.recompute_ping_summary();
        Ok(())
    }

    pub fn seat_state(&self, seat: u8) -> Option<&HudSeatState> {
        self.seats.get(&seat)
    }

    pub fn dispatch(&mut self, action: HudAction) -> Result<HudCommand> {
        match &action {
            HudAction::RefocusWindows => {}
            HudAction::ToggleMuteSeat(seat) => {
                let state = self.connected_seat_mut(*seat)?;
                state.muted = !state.muted;
            }
            HudAction::SetSeatVolume(seat, volume) => {
                if !volume.is_finite() || !(0.0..=1.0).contains(volume) {
                    return Err(anyhow!("el volumen debe estar entre 0.0 y 1.0"));
                }

                let state = self.connected_seat_mut(*seat)?;
                state.volume = *volume;
            }
            HudAction::CleanStopSession => {
                self.overlay_visible = false;
            }
            HudAction::TogglePrivacyCurtain => {
                self.privacy_curtain = !self.privacy_curtain;
            }
        }

        let command = HudCommand {
            sequence: self.take_sequence(),
            trace: trace_for(&action),
            action,
        };

        self.command_log.push(command.clone());
        Ok(command)
    }

    /// Siempre mayor que los del registro, también si se restauró de un archivo.
    fn take_sequence(&mut self) -> u64 {
        let logged = self.command_log.iter().map(|command| command.sequence).max().unwrap_or(0);
        let sequence = self.next_sequence.max(logged.saturating_add(1));
        self.next_sequence = sequence.saturating_add(1);
        sequence
    }

    fn connected_seat_mut(&mut self, seat: u8) -> Result<&mut HudSeatState> {
        validate_seat(seat)?;

        let state = self
            .seats
            .get_mut(&seat)
            .ok_or_else(|| anyhow!("el asiento P{seat} no está conectado"))?;

        if !state.connected {
            return Err(anyhow!("el asiento P{seat} no está conectado"));
        }

        Ok(state)
    }

    fn recompute_ping_summary(&mut self) {
        let connected_seats = self.seats.values().filter(|seat| seat.connected).count();
        let mut pings: Vec<u32> = self
            .seats
            .values()
            .filter(|seat| seat.connected)
            .filter_map(|seat| seat.ping_ms)
            .collect();

        pings.sort_unstable();

        self.ping_summary = pings.first().map(|min_ms| {
            let max_ms = *pings.last().unwrap_or(min_ms);
            let average_ms = (pings.iter().map(|ping| u64::from(*ping)).sum::<u64>()
                / pings.len() as u64) as u32;

            PingSummary {
                connected_seats,
                min_ms: *min_ms,
                average_ms,
                max_ms,
            }
        });
    }
}

fn validate_seat(seat: u8) -> Result<()> {
    if (1..=8).contains(&seat) {
        Ok(())
    } else {
        Err(anyhow!("el asiento debe estar entre P1 y P8"))
    }
}

fn trace_for(action: &HudAction) -> String {
    match action {
        HudAction::RefocusWindows => "hud.refocus_windows".to_owned(),
        HudAction::ToggleMuteSeat(seat) => format!("hud.toggle_mute:P{seat}"),
        HudAction::SetSeatVolume(seat, volume) => {
            format!("hud.set_volume:P{seat}:{volume:.3}")
        }
        HudAction::CleanStopSession => "hud.clean_stop_session".to_owned(),
        HudAction::TogglePrivacyCurtain => "hud.toggle_privacy_curtain".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_hotkey_is_ctrl_shift_t() {
        let mut state = IngameHudState::new();

        assert!(state.handle_hotkey(true, true, false, Some('t'), false));
        assert!(state.overlay_visible);
        assert!(!state.handle_hotkey(false, true, false, Some('t'), false));
    }

    #[test]
    fn mute_dispatch_updates_seat_and_trace() {
        let mut state = IngameHudState::new();
        state.set_seat_status(2, true, Some(42)).unwrap();

        let command = state.dispatch(HudAction::ToggleMuteSeat(2)).unwrap();

        assert_eq!(command.sequence, 1);
        assert_eq!(command.trace, "hud.toggle_mute:P2");
        assert!(state.seat_state(2).unwrap().muted);
        assert_eq!(state.command_log.len(), 1);
    }

    #[test]
    fn ping_summary_is_deterministic() {
        let mut state = IngameHudState::new();
        state.set_seat_status(1, true, Some(20)).unwrap();
        state.set_seat_status(2, true, Some(40)).unwrap();
        state.set_seat_status(3, true, Some(60)).unwrap();

        assert_eq!(
            state.ping_summary,
            Some(PingSummary {
                connected_seats: 3,
                min_ms: 20,
                average_ms: 40,
                max_ms: 60,
            })
        );
    }

    #[test]
    fn invalid_volume_does_not_emit_a_command() {
        let mut state = IngameHudState::new();
        state.set_seat_status(1, true, None).unwrap();

        assert!(state.dispatch(HudAction::SetSeatVolume(1, 1.5)).is_err());
        assert!(state.command_log.is_empty());
    }

    #[test]
    fn a_restored_log_never_repeats_a_sequence() {
        let mut state = IngameHudState::new();
        for _ in 0..3 {
            state.dispatch(HudAction::RefocusWindows).unwrap();
        }
        let saved = serde_json::to_value(&state).unwrap();
        let mut old = saved.clone();
        old.as_object_mut().unwrap().remove("next_sequence");
        for json in [saved.clone(), old] {
            let mut restored: IngameHudState = serde_json::from_value(json).unwrap();
            for expected in [4, 5] {
                let command = restored.dispatch(HudAction::RefocusWindows).unwrap();
                assert_eq!(command.sequence, expected);
            }
        }
        // Aunque se haya vaciado el registro.
        let mut cleared = saved;
        cleared["command_log"] = serde_json::json!([]);
        let mut restored: IngameHudState = serde_json::from_value(cleared).unwrap();
        assert_eq!(restored.dispatch(HudAction::RefocusWindows).unwrap().sequence, 4);
    }

    #[test]
    fn guide_hotkey_toggles_overlay() {
        let mut state = IngameHudState::new();
        state.hotkey = HudHotkey::Guide;

        assert!(state.handle_hotkey(false, false, false, None, true));
        assert!(state.overlay_visible);
    }
}
