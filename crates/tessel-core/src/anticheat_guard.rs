#![forbid(unsafe_code)]
use anyhow::{bail, Context, Result};
use std::fs;
use std::path::Path;
#[derive(Debug, Clone, PartialEq, Eq)] pub struct AntiCheatDetection { pub system_name: &'static str, pub matched_artifact: String }
const SIGNATURES: &[(&str, &str)] = &[("EasyAntiCheat", "easyanticheat"), ("BattlEye", "battleye"), ("BattlEye", "beservice"), ("Riot Vanguard", "vgk.sys"), ("EA Javelin", "eaanticheat"), ("nProtect GameGuard", "gameguard.des")];
fn is_link_or_reparse(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    false
}
pub fn inspect_game_dir_for_anticheat(game_exe: &Path) -> Result<Option<AntiCheatDetection>> {
    let dir = game_exe.parent().context("El ejecutable no tiene carpeta padre")?;
    scan_depth(dir, 0)
}
fn scan_depth(dir: &Path, depth: u8) -> Result<Option<AntiCheatDetection>> {
    if depth > 2 { return Ok(None); }
    for entry in fs::read_dir(dir).with_context(|| format!("No se pudo inspeccionar {}", dir.display()))? {
        let entry = entry.with_context(|| format!("Error leyendo entrada en {}", dir.display()))?;
        let lower = entry.file_name().to_string_lossy().to_lowercase();
        for &(sys, pat) in SIGNATURES {
            if lower.contains(pat) {
                return Ok(Some(AntiCheatDetection { system_name: sys, matched_artifact: entry.path().display().to_string() }));
            }
        }
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .with_context(|| format!("Error leyendo metadatos de {}", path.display()))?;
        if is_link_or_reparse(&meta) {
            if path.is_dir() {
                bail!("Enlace de directorio no permitido durante inspección anti-cheat: {}", path.display());
            }
            continue;
        }
        if meta.is_dir() && depth < 2 {
            if let Some(hit) = scan_depth(&path, depth + 1)? {
                return Ok(Some(hit));
            }
        }
    }
    Ok(None)
}
