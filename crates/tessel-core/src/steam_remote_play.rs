#![forbid(unsafe_code)]
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::process::Command;

const LAUNCH_UNSUPPORTED: &str =
    "El inicio de Steam Remote Play desde TesselGG no está disponible en este sistema.";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SteamRemotePlayConfig { pub steam_app_id: u32, pub game_title: String, pub detected_controllers: u8, pub steam_client_running: bool }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamRemotePlayPreflight { pub ready_to_launch: bool, pub launch_uri: String, pub warnings: Vec<String>, pub overlay_steps: Vec<&'static str> }

pub fn build_steam_launch_uri(app_id: u32) -> Result<String> {
    if app_id == 0 { bail!("Se requiere Steam AppID > 0."); }
    Ok(format!("steam://rungameid/{app_id}"))
}

pub fn evaluate_remote_play_preflight(cfg: &SteamRemotePlayConfig) -> Result<SteamRemotePlayPreflight> {
    let launch_uri = build_steam_launch_uri(cfg.steam_app_id)?;
    let launch_supported = cfg!(windows);
    let mut warnings = Vec::new();
    if !launch_supported { warnings.push(LAUNCH_UNSUPPORTED.into()); }
    if !cfg.steam_client_running { warnings.push("Abre Steam y verifica que el Steam Overlay (Shift+Tab) esté activado.".into()); }
    if cfg.detected_controllers == 0 { warnings.push("Conecta al menos 1 mando físico o virtual (teclado y ratón se comparten en el Host).".into()); }
    Ok(SteamRemotePlayPreflight {
        ready_to_launch: launch_supported, launch_uri, warnings,
        overlay_steps: vec![
            "1. Inicia el juego preservando Steam Overlay (sin hooks de Goldberg/ProtoInput).",
            "2. Presiona Shift + Tab dentro del juego.",
            "3. Haz clic derecho en tu amigo y elige 'Remote Play Together' (o envía enlace móvil por Steam Chat / Steam Link).",
            "4. Asigna mandos o permisos de teclado/ratón en el panel de Remote Play.",
        ],
    })
}

#[cfg(windows)]
pub fn launch_steam_remote_play_session(app_id: u32) -> Result<String> {
    let uri = build_steam_launch_uri(app_id)?;
    Command::new("explorer.exe").arg(&uri).spawn()?;
    Ok(uri)
}
#[cfg(not(windows))]
pub fn launch_steam_remote_play_session(_app_id: u32) -> Result<String> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, LAUNCH_UNSUPPORTED).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_a_preview_without_launching_and_rejects_zero_app_id() {
        assert_eq!(build_steam_launch_uri(42).unwrap(), "steam://rungameid/42");
        assert!(build_steam_launch_uri(0).is_err());
    }

    #[cfg(not(windows))]
    #[test]
    fn preflight_preserves_uri_without_promising_a_launch() {
        let cfg = SteamRemotePlayConfig {
            steam_app_id: 42,
            game_title: "Fixture".into(),
            detected_controllers: 1,
            steam_client_running: true,
        };
        let report = evaluate_remote_play_preflight(&cfg).unwrap();
        assert_eq!(report.launch_uri, "steam://rungameid/42");
        assert!(!report.ready_to_launch);
        assert!(report.warnings.iter().any(|warning| warning == LAUNCH_UNSUPPORTED));
    }

    #[cfg(not(windows))]
    #[test]
    fn launch_on_unsupported_platform_reports_a_typed_error() {
        let err = launch_steam_remote_play_session(42).unwrap_err();
        let io = err.downcast_ref::<std::io::Error>().unwrap();
        assert_eq!(io.kind(), std::io::ErrorKind::Unsupported);
    }
}
