#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};

/// Modo de captura de audio hacia invitados / streaming.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AudioCaptureMode {
    /// Solo captura el árbol de procesos de los juegos activos (WASAPI Process Loopback),
    /// aislando Discord y notificaciones del SO para evitar eco en host e invitados.
    #[default]
    GameOnlyExcludeComms,
    /// Captura el audio completo del escritorio (configurable por el host en Ajustes).
    FullDesktop,
}

pub const DEFAULT_EXCLUDED_COMMS_EXES: &[&str] = &[
    "discord.exe",
    "discordptb.exe",
    "discordcanary.exe",
    "teams.exe",
    "ms-teams.exe",
    "zoom.exe",
    "mumble.exe",
    "ts3client_win64.exe",
];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SeatAudioChannel {
    pub seat_index: u8,
    pub volume: f32,
    pub muted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WasapiLoopbackPlan {
    IncludeProcessTrees(Vec<u32>),
    /// Aún no hay ningún juego: no se captura nada.
    Nothing,
    FullDesktopMix,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioRoutingPolicy {
    pub capture_mode: AudioCaptureMode,
    pub mute_secondary_instances: bool,
    pub excluded_exes: Vec<String>,
    pub seats: Vec<SeatAudioChannel>,
}

impl Default for AudioRoutingPolicy {
    fn default() -> Self {
        Self {
            capture_mode: AudioCaptureMode::GameOnlyExcludeComms,
            mute_secondary_instances: true,
            excluded_exes: DEFAULT_EXCLUDED_COMMS_EXES.iter().map(|s| (*s).to_owned()).collect(),
            seats: (0..8u8)
                .map(|seat_index| SeatAudioChannel {
                    seat_index,
                    volume: 1.0,
                    muted: seat_index > 0,
                })
                .collect(),
        }
    }
}

impl AudioRoutingPolicy {
    pub fn should_exclude_process(&self, exe_name: &str) -> bool {
        if self.capture_mode == AudioCaptureMode::FullDesktop {
            return false;
        }
        let lower = exe_name.trim().to_ascii_lowercase();
        self.excluded_exes.iter().any(|e| e.eq_ignore_ascii_case(&lower))
    }

    pub fn effective_seat_gain(&self, seat_index: u8) -> f32 {
        if let Some(ch) = self.seats.iter().find(|s| s.seat_index == seat_index) {
            if ch.muted || (self.mute_secondary_instances && seat_index > 0) {
                0.0
            } else {
                ch.volume.clamp(0.0, 1.0)
            }
        } else if self.mute_secondary_instances && seat_index > 0 {
            0.0
        } else {
            1.0
        }
    }

    pub fn set_seat_mix(&mut self, seat_index: u8, volume: f32, muted: bool) {
        let vol = volume.clamp(0.0, 1.0);
        if let Some(ch) = self.seats.iter_mut().find(|s| s.seat_index == seat_index) {
            ch.volume = vol;
            ch.muted = muted;
        } else {
            self.seats.push(SeatAudioChannel { seat_index, volume: vol, muted });
        }
    }

    /// Genera el plan de captura WASAPI según el modo elegido en Ajustes y los PIDs del juego.
    pub fn build_loopback_plan(&self, active_game_pids: &[u32]) -> WasapiLoopbackPlan {
        match self.capture_mode {
            AudioCaptureMode::FullDesktop => WasapiLoopbackPlan::FullDesktopMix,
            AudioCaptureMode::GameOnlyExcludeComms => {
                if !active_game_pids.is_empty() {
                    WasapiLoopbackPlan::IncludeProcessTrees(active_game_pids.to_vec())
                } else {
                    WasapiLoopbackPlan::Nothing
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_policy_excludes_discord_and_targets_game_pids() {
        let policy = AudioRoutingPolicy::default();
        assert!(policy.should_exclude_process("Discord.exe"));
        assert!(policy.should_exclude_process("discordcanary.exe"));
        assert!(!policy.should_exclude_process("Overcooked2.exe"));
        assert_eq!(
            policy.build_loopback_plan(&[1001, 1002]),
            WasapiLoopbackPlan::IncludeProcessTrees(vec![1001, 1002])
        );
    }

    #[test]
    fn without_a_game_only_the_desktop_mode_captures() {
        let mut policy = AudioRoutingPolicy::default();
        assert_eq!(policy.build_loopback_plan(&[]), WasapiLoopbackPlan::Nothing);
        policy.capture_mode = AudioCaptureMode::FullDesktop;
        assert_eq!(policy.build_loopback_plan(&[]), WasapiLoopbackPlan::FullDesktopMix);
    }

    #[test]
    fn full_desktop_mode_allows_all_audio_when_enabled_in_settings() {
        let mut policy = AudioRoutingPolicy::default();
        policy.capture_mode = AudioCaptureMode::FullDesktop;
        assert!(!policy.should_exclude_process("Discord.exe"));
        assert_eq!(policy.build_loopback_plan(&[1001]), WasapiLoopbackPlan::FullDesktopMix);
    }

    #[test]
    fn seat_gain_respects_secondary_mute_and_per_seat_volume() {
        let mut policy = AudioRoutingPolicy::default();
        assert_eq!(policy.effective_seat_gain(0), 1.0);
        assert_eq!(policy.effective_seat_gain(1), 0.0);
        policy.mute_secondary_instances = false;
        policy.set_seat_mix(1, 0.65, false);
        assert!((policy.effective_seat_gain(1) - 0.65).abs() < 1e-6);
    }
}
