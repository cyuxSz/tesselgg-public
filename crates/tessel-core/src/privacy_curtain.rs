#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};

/// Configuración de la cortina de privacidad en Ajustes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyCurtainSettings {
    /// Activa por defecto: oculta el escritorio si el host hace Alt+Tab con invitados conectados.
    /// El host puede desactivarla en Ajustes si desea compartir toda la PC.
    pub enabled: bool,
    pub pause_remote_input_when_hidden: bool,
    pub blur_radius_px: u8,
}

impl Default for PrivacyCurtainSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            pause_remote_input_when_hidden: true,
            blur_radius_px: 24,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurtainReason {
    DisabledByHostSetting,
    NoRemoteGuests,
    GameWindowFocused,
    HostSwitchedAwayFromGame,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurtainDecision {
    pub show_curtain: bool,
    pub pause_remote_input: bool,
    pub reason: CurtainReason,
}

/// Evalúa si debe activarse la cortina borrosa y pausar el input remoto.
pub fn evaluate_privacy_curtain(
    settings: PrivacyCurtainSettings,
    foreground_pid: Option<u32>,
    active_game_pids: &[u32],
    remote_guests_connected: usize,
) -> CurtainDecision {
    if !settings.enabled {
        return CurtainDecision {
            show_curtain: false,
            pause_remote_input: false,
            reason: CurtainReason::DisabledByHostSetting,
        };
    }
    if remote_guests_connected == 0 {
        return CurtainDecision {
            show_curtain: false,
            pause_remote_input: false,
            reason: CurtainReason::NoRemoteGuests,
        };
    }
    let in_game = foreground_pid.is_some_and(|pid| active_game_pids.contains(&pid));
    if in_game {
        CurtainDecision {
            show_curtain: false,
            pause_remote_input: false,
            reason: CurtainReason::GameWindowFocused,
        }
    } else {
        CurtainDecision {
            show_curtain: true,
            pause_remote_input: settings.pause_remote_input_when_hidden,
            reason: CurtainReason::HostSwitchedAwayFromGame,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activates_curtain_on_alt_tab_with_remote_guests_and_clears_on_return() {
        let cfg = PrivacyCurtainSettings::default();
        let away = evaluate_privacy_curtain(cfg, Some(9999), &[1001, 1002], 2);
        assert!(away.show_curtain);
        assert!(away.pause_remote_input);
        assert_eq!(away.reason, CurtainReason::HostSwitchedAwayFromGame);

        let back = evaluate_privacy_curtain(cfg, Some(1002), &[1001, 1002], 2);
        assert!(!back.show_curtain);
        assert!(!back.pause_remote_input);
        assert_eq!(back.reason, CurtainReason::GameWindowFocused);
    }

    #[test]
    fn host_can_disable_curtain_in_settings_to_share_full_pc() {
        let cfg = PrivacyCurtainSettings { enabled: false, ..Default::default() };
        let res = evaluate_privacy_curtain(cfg, Some(9999), &[1001], 1);
        assert!(!res.show_curtain);
        assert!(!res.pause_remote_input);
        assert_eq!(res.reason, CurtainReason::DisabledByHostSetting);
    }

    #[test]
    fn local_only_session_never_shows_curtain() {
        let res = evaluate_privacy_curtain(PrivacyCurtainSettings::default(), Some(9999), &[1001], 0);
        assert!(!res.show_curtain);
        assert_eq!(res.reason, CurtainReason::NoRemoteGuests);
    }
}
