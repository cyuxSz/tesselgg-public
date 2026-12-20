#![forbid(unsafe_code)]
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::process::Command;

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
    let mut warnings = Vec::new();
    if !cfg.steam_client_running { warnings.push("Abre Steam y verifica que el Steam Overlay (Shift+Tab) esté activado.".into()); }
    if cfg.detected_controllers == 0 { warnings.push("Conecta al menos 1 mando físico o virtual (teclado y ratón se comparten en el Host).".into()); }
    Ok(SteamRemotePlayPreflight {
        ready_to_launch: cfg.steam_app_id > 0, launch_uri, warnings,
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
pub fn launch_steam_remote_play_session(app_id: u32) -> Result<String> { build_steam_launch_uri(app_id) }
