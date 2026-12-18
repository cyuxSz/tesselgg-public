#![forbid(unsafe_code)]
use crate::handler::{GameHandler, SessionMode, SpanOrientation};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LibraryEntry { pub id: String, pub title: String, pub exe_path: PathBuf, pub handler_id: String, pub mode: SessionMode, pub players: u8, pub span_orientation: SpanOrientation, #[serde(default)] pub last_played_unix: u64, #[serde(default)] pub total_playtime_secs: u64 }
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GameLibrary { #[serde(default)] pub entries: Vec<LibraryEntry> }
impl GameLibrary {
    pub fn load(file: &Path) -> Self { fs::read_to_string(file).ok().and_then(|r| toml::from_str(&r).ok()).unwrap_or_default() }
    pub fn save(&self, file: &Path) -> Result<()> { fs::write(file, toml::to_string_pretty(self)?)?; Ok(()) }
}
pub fn suggest_handler_for_exe(exe: &Path, handlers: &[GameHandler]) -> Option<usize> {
    let f = exe.file_name()?.to_str()?; handlers.iter().position(|h| h.launch.executable_name.eq_ignore_ascii_case(f))
}
pub fn derive_title_from_exe(exe: &Path) -> String {
    if let Some(s) = exe.file_stem().and_then(|s| s.to_str()) { if !s.eq_ignore_ascii_case("game") && !s.eq_ignore_ascii_case("launcher") { return s.replace('_', " "); } }
    exe.parent().and_then(|p| p.file_name()).and_then(|s| s.to_str()).map(|s| s.replace('_', " ")).unwrap_or_else(|| "Juego".into())
}
