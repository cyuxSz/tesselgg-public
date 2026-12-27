#![forbid(unsafe_code)]
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslatedNucleusHandler {
    pub game_name: String, pub executable_name: String, pub steam_app_id: u32, pub max_players: u8,
    pub use_goldberg: bool, pub supports_keyboard: bool, pub force_focus: bool,
    pub launch_args: Vec<String>, pub kill_mutexes: Vec<String>, pub symlink_exclusions: Vec<String>,
    pub generated_rhai_script: String, pub compatibility_score_pct: u8, pub manual_review_notes: Vec<String>,
}

pub fn translate_nucleus_script(js: &str) -> Result<TranslatedNucleusHandler> {
    if js.len() > 256 * 1024 { bail!("Script .js excede 256 KiB."); }
    let mut out = TranslatedNucleusHandler { game_name: String::new(), executable_name: "Game.exe".into(), steam_app_id: 0, max_players: 2, use_goldberg: false, supports_keyboard: false, force_focus: true, launch_args: Vec::new(), kill_mutexes: Vec::new(), symlink_exclusions: Vec::new(), generated_rhai_script: String::new(), compatibility_score_pct: 85, manual_review_notes: Vec::new() };
    for raw in js.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") { continue; }
        if let Some(v) = grab_str(line, "Game.GameName") { out.game_name = v; }
        else if let Some(v) = grab_str(line, "Game.ExecutableName") { out.executable_name = v; }
        else if let Some(v) = grab_str(line, "Game.SteamID") { if let Ok(id) = v.parse::<u32>() { out.steam_app_id = id; } }
        else if let Some(n) = grab_u32(line, "Game.MaxPlayers") { out.max_players = n.clamp(1, 4) as u8; }
        else if line.starts_with("Game.UseGoldberg") { out.use_goldberg = line.contains("true"); }
        else if line.starts_with("Game.SupportsKeyboard") { out.supports_keyboard = line.contains("true"); }
        else if line.starts_with("Game.Hook.ForceFocus") { out.force_focus = line.contains("true"); }
        else if let Some(v) = grab_str(line, "Game.StartArguments") { out.launch_args = v.split_whitespace().map(String::from).collect(); }
        else if line.starts_with("Game.KillMutex") { out.kill_mutexes.extend(all_quoted(line)); }
        else if line.starts_with("Game.FileSymlinkExclusions") { out.symlink_exclusions.extend(all_quoted(line)); }
    }
    if out.game_name.is_empty() { bail!("No se encontró Game.GameName en el script."); }
    for path in std::iter::once(&out.executable_name).chain(&out.symlink_exclusions) {
        if !crate::format::is_portable_path(path) {
            bail!("El script contiene una ruta no permitida.");
        }
    }
    let mut rhai = String::from("// Script Rhai generado desde Nucleus Co-Op\n");
    for arg in &out.launch_args { rhai.push_str(&format!("add_arg(\"{}\");\n", arg.replace('"', ""))); }
    if js.contains("Context.ModifySaveFile") || js.contains("Context.ReplaceLinesInTextFile") {
        out.compatibility_score_pct = 70;
        out.manual_review_notes.push("Revisa las ediciones de configuración usando patch_ini(...) en Rhai.".into());
    }
    out.generated_rhai_script = rhai;
    Ok(out)
}

fn grab_str(line: &str, key: &str) -> Option<String> { let rhs = line.strip_prefix(key)?.trim_start().strip_prefix('=')?.trim(); all_quoted(rhs).into_iter().next() }
fn grab_u32(line: &str, key: &str) -> Option<u32> { line.strip_prefix(key)?.trim_start().strip_prefix('=')?.trim().trim_end_matches(';').trim().parse().ok() }
fn all_quoted(s: &str) -> Vec<String> {
    let (mut res, ch, mut i) = (Vec::new(), s.chars().collect::<Vec<_>>(), 0usize);
    while i < ch.len() {
        if ch[i] == '"' || ch[i] == '\'' {
            let q = ch[i]; i += 1; let st = i;
            while i < ch.len() && ch[i] != q { i += 1; }
            if i < ch.len() { res.push(ch[st..i].iter().collect()); }
        }
        i += 1;
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas_rutas;

    #[test]
    fn se_revisan_el_programa_y_cada_exclusion() {
        let js = r#"Game.GameName = "Mi juego";
Game.ExecutableName = "bin/juego.exe";
Game.FileSymlinkExclusions = ["uno.ini", "datos/dos.txt"];"#;
        let bueno = translate_nucleus_script(js).unwrap();
        assert_eq!(bueno.executable_name, "bin/juego.exe");
        assert_eq!(bueno.symlink_exclusions, ["uno.ini", "datos/dos.txt"]);
        for &ruta in pruebas_rutas::RUTAS.iter().chain(&["../otro.exe", "C:/otro.exe"]) {
            for original in ["bin/juego.exe", "uno.ini", "datos/dos.txt"] {
                assert!(translate_nucleus_script(&js.replace(original, ruta)).is_err(), "{original} por {ruta}");
            }
        }
    }
}
