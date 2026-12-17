#![forbid(unsafe_code)]
use crate::handler::SessionMode;
use crate::resources::ResourceAllocation;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub theme_name: String, pub last_handler_id: String, pub last_game_exe_portable: Option<String>,
    pub last_mode: SessionMode, pub players: u8, pub sunshine_user: String, pub sync_sunshine: bool,
    pub host_resources: Option<ResourceAllocation>, pub guest_resources: Option<ResourceAllocation>,
}
impl Default for AppConfig {
    fn default() -> Self {
        Self { theme_name: "AppleDark".into(), last_handler_id: "ejemplo-universal".into(), last_game_exe_portable: None, last_mode: SessionMode::SinglePcSplitStream, players: 2, sunshine_user: String::new(), sync_sunshine: false, host_resources: None, guest_resources: None }
    }
}
impl AppConfig {
    pub fn load(file: &Path) -> Self { fs::read_to_string(file).ok().and_then(|r| toml::from_str(&r).ok()).unwrap_or_default() }
    pub fn save(&self, file: &Path) { if let Ok(s) = toml::to_string_pretty(self) { let _ = fs::write(file, s); } }
}
