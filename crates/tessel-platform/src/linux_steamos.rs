#![forbid(unsafe_code)]
use crate::SeatLaunchSpec;
use anyhow::{bail, Result};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinuxCommandPlan { pub program: String, pub args: Vec<String>, pub env_overrides: Vec<(String, String)> }

pub fn is_running_on_steamos() -> bool {
    if std::env::var("SteamDeck").ok().as_deref() == Some("1") { return true; }
    fs::read_to_string("/etc/os-release").map(|s| s.to_lowercase().contains("steamos")).unwrap_or(false)
}

fn clean_arg(a: &str) -> Result<()> {
    if a.chars().any(|c| matches!(c, '\0' | '\n' | '\r' | ';' | '|' | '&' | '`')) { bail!("Argumento inseguro: '{a}'"); }
    Ok(())
}

pub fn build_gamescope_bwrap_plan(spec: &SeatLaunchSpec, use_bwrap: bool) -> Result<LinuxCommandPlan> {
    if !(640..=7680).contains(&spec.width) || !(480..=4320).contains(&spec.height) { bail!("Resolución inválida"); }
    let exe_str = spec.game_exe.to_str().ok_or_else(|| anyhow::anyhow!("Exe inválido"))?;
    let save_str = spec.instance_save_dir.to_str().ok_or_else(|| anyhow::anyhow!("Saves inválido"))?;
    clean_arg(exe_str)?; clean_arg(save_str)?;
    let mut args = vec!["-W".into(), spec.width.to_string(), "-H".into(), spec.height.to_string(), "-w".into(), spec.width.to_string(), "-h".into(), spec.height.to_string(), "-r".into(), spec.refresh_hz.clamp(30, 240).to_string(), "--force-grab-cursor".into(), "--".into()];
    if use_bwrap {
        args.extend(["bwrap".into(), "--ro-bind".into(), "/usr".into(), "/usr".into(), "--ro-bind".into(), "/lib".into(), "/lib".into(), "--dev".into(), "/dev".into(), "--proc".into(), "/proc".into(), "--bind".into(), save_str.into(), "/home/tessel_seat".into(), "--unshare-pid".into(), "--die-with-parent".into(), "--".into()]);
    }
    args.push(exe_str.into());
    for a in &spec.extra_args { clean_arg(a)?; args.push(a.clone()); }
    Ok(LinuxCommandPlan { program: "gamescope".into(), args, env_overrides: vec![("TESSEL_SEAT_INDEX".into(), spec.seat_index.to_string()), ("XDG_DATA_HOME".into(), save_str.into()), ("SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS".into(), "1".into())] })
}

pub fn default_linux_steam_roots(home: &Path) -> Vec<PathBuf> {
    vec![home.join(".local/share/Steam"), home.join(".steam/steam"), home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam")]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> SeatLaunchSpec {
        SeatLaunchSpec {
            seat_index: 1,
            game_exe: PathBuf::from("/fixture/Example Game"),
            instance_save_dir: PathBuf::from("/fixture/Seat 2"),
            width: 1920,
            height: 1080,
            refresh_hz: 60,
            extra_args: vec!["--windowed".into()],
        }
    }

    #[test]
    fn plans_a_single_executable_argument_with_or_without_isolation() -> Result<()> {
        let spec = fixture();
        let ordinary = build_gamescope_bwrap_plan(&spec, false)?;
        let isolated = build_gamescope_bwrap_plan(&spec, true)?;
        for plan in [&ordinary, &isolated] {
            assert_eq!(plan.program, "gamescope");
            assert_eq!(
                &plan.args[plan.args.len() - 2..],
                &["/fixture/Example Game", "--windowed"]
            );
        }
        assert!(!ordinary.args.iter().any(|arg| arg == "bwrap"));
        assert!(isolated.args.windows(3).any(|args| args == [
            "--bind",
            "/fixture/Seat 2",
            "/home/tessel_seat",
        ]));
        Ok(())
    }

    #[test]
    fn rejects_out_of_range_resolution_before_building_a_plan() {
        let mut spec = fixture();
        spec.width = 639;
        assert!(build_gamescope_bwrap_plan(&spec, true).is_err());
    }
}
