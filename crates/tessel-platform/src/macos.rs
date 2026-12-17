#![forbid(unsafe_code)]
use anyhow::{bail, Result};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacOsLaunchPlan { pub program: String, pub args: Vec<String> }

pub fn default_macos_game_roots(home: &Path) -> Vec<PathBuf> {
    vec![home.join("Library/Application Support/Steam/steamapps"), PathBuf::from("/Applications"), home.join("Applications")]
}

pub fn build_macos_open_app_plan(app_bundle: &Path, extra_args: &[String]) -> Result<MacOsLaunchPlan> {
    let app_str = app_bundle.to_str().ok_or_else(|| anyhow::anyhow!("Ruta .app inválida"))?;
    if !app_str.ends_with(".app") || app_str.starts_with('-') || app_str.contains('\0') { bail!("Paquete .app inválido"); }
    let mut args = vec!["-n".into(), "-a".into(), app_str.into()];
    if !extra_args.is_empty() {
        args.push("--args".into());
        for a in extra_args { if a.contains('\0') || a.contains('\n') { bail!("Argumento inválido"); } args.push(a.clone()); }
    }
    Ok(MacOsLaunchPlan { program: "/usr/bin/open".into(), args })
}

pub fn find_macos_moonlight_binary() -> Option<PathBuf> {
    let p = PathBuf::from("/Applications/Moonlight.app/Contents/MacOS/Moonlight");
    p.is_file().then_some(p)
}
