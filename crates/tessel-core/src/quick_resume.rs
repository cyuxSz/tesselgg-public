#![forbid(unsafe_code)]
use crate::handler::{SessionMode, SpanOrientation};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QuickResumeSnapshot { pub game_title: String, pub exe_path: PathBuf, pub handler_id: String, pub mode: SessionMode, pub players: u8, pub span_orientation: SpanOrientation }
impl QuickResumeSnapshot {
    pub fn load(root: &Path) -> Option<Self> { fs::read_to_string(root.join("quick_resume.toml")).ok().and_then(|r| toml::from_str(&r).ok()) }
    pub fn save(&self, root: &Path) -> anyhow::Result<()> { fs::write(root.join("quick_resume.toml"), toml::to_string_pretty(self)?)?; Ok(()) }
}
