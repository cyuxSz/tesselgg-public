#![forbid(unsafe_code)]
use crate::handler::SessionMode;
use crate::resources::ResourceAllocation;
use crate::safe_store::{load_toml, save_toml, Loaded};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub theme_name: String, pub last_handler_id: String, pub last_game_exe_portable: Option<String>,
    pub last_mode: SessionMode, pub players: u8, pub sunshine_user: String, pub sync_sunshine: bool,
    pub host_resources: Option<ResourceAllocation>, pub guest_resources: Option<ResourceAllocation>,
    #[serde(default = "default_true")]
    pub fetch_store_covers: bool,
}
impl Default for AppConfig {
    fn default() -> Self {
        Self { theme_name: "AppleDark".into(), last_handler_id: "ejemplo-universal".into(), last_game_exe_portable: None, last_mode: SessionMode::SinglePcSplitStream, players: 2, sunshine_user: String::new(), sync_sunshine: false, host_resources: None, guest_resources: None, fetch_store_covers: true }
    }
}
impl AppConfig {
    pub fn load(file: &Path) -> Result<Loaded<Self>> { load_toml(file) }
    pub fn save(&self, file: &Path) -> Result<()> { save_toml(file, self) }
}
