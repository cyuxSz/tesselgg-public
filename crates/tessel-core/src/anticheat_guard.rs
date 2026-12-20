#![forbid(unsafe_code)]
use std::fs;
use std::path::Path;
#[derive(Debug, Clone, PartialEq, Eq)] pub struct AntiCheatDetection { pub system_name: &'static str, pub matched_artifact: String }
const SIGNATURES: &[(&str, &str)] = &[("EasyAntiCheat", "easyanticheat"), ("BattlEye", "battleye"), ("BattlEye", "beservice"), ("Riot Vanguard", "vgk.sys"), ("EA Javelin", "eaanticheat"), ("nProtect GameGuard", "gameguard.des")];
pub fn inspect_game_dir_for_anticheat(game_exe: &Path) -> Option<AntiCheatDetection> { scan_depth(game_exe.parent()?, 0) }
fn scan_depth(dir: &Path, depth: u8) -> Option<AntiCheatDetection> {
    if depth > 2 { return None; }
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let lower = entry.file_name().to_string_lossy().to_lowercase();
        for &(sys, pat) in SIGNATURES { if lower.contains(pat) { return Some(AntiCheatDetection { system_name: sys, matched_artifact: entry.path().display().to_string() }); } }
        if entry.path().is_dir() && depth < 2 { if let Some(hit) = scan_depth(&entry.path(), depth + 1) { return Some(hit); } }
    }
    None
}
