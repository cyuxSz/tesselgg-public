#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tessel_core::scanners::GameSource;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SourceFacet { #[default] All, Steam, Gog, Epic, Local }
impl SourceFacet {
    pub const ALL: [Self; 5] = [Self::All, Self::Steam, Self::Gog, Self::Epic, Self::Local];
    pub fn label(self) -> &'static str { match self { Self::All => "Todos", Self::Steam => "Steam", Self::Gog => "GOG", Self::Epic => "Epic", Self::Local => "Local" } }
    pub fn matches(self, s: GameSource) -> bool { matches!((self, s), (Self::All, _) | (Self::Steam, GameSource::Steam) | (Self::Gog, GameSource::GogGalaxy) | (Self::Epic, GameSource::EpicGames) | (Self::Local, GameSource::LocalCustom | GameSource::BattleNet)) }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeckGameItem { pub id: String, pub title: String, pub subtitle: String, pub source: GameSource, pub exe_path: Option<PathBuf>, pub steam_app_id: Option<u32>, pub cover_path: Option<PathBuf>, pub max_players: u8, pub total_playtime_secs: u64 }
pub fn format_playtime_badge(secs: u64) -> String { if secs == 0 { "Nuevo".into() } else if secs < 3600 { format!("{} min", (secs / 60).max(1)) } else { format!("{:.1} h", secs as f64 / 3600.0) } }
