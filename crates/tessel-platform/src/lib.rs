#![forbid(unsafe_code)]
pub mod macos;

use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostPlatform { Windows, LinuxDesktop, SteamOsDeck, MacOsAppleSilicon, MacOsIntel, Unsupported }
impl HostPlatform {
    pub fn label(self) -> &'static str {
        match self {
            Self::Windows => "Windows 10/11", Self::LinuxDesktop => "Linux Escritorio",
            Self::SteamOsDeck => "SteamOS / Steam Deck", Self::MacOsAppleSilicon => "macOS (Apple Silicon)",
            Self::MacOsIntel => "macOS (Intel)", Self::Unsupported => "No soportado",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlatformCapabilities {
    pub platform: HostPlatform, pub supports_multi_instance_host: bool, pub supports_p2p_guest_iroh: bool,
    pub supports_steam_remote_play: bool, pub supports_virtual_display: bool, pub recommended_isolation_engine: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatLaunchSpec {
    pub seat_index: u8, pub game_exe: PathBuf, pub instance_save_dir: PathBuf,
    pub width: u32, pub height: u32, pub refresh_hz: u32, pub extra_args: Vec<String>,
}

#[cfg(any(target_os = "linux", test))]
fn linux_platform(os_release: &str) -> HostPlatform {
    let id = os_release.lines().rev().find_map(|line| line.trim().strip_prefix("ID="));
    match id {
        Some("steamos" | "\"steamos\"" | "'steamos'") => HostPlatform::SteamOsDeck,
        _ => HostPlatform::LinuxDesktop,
    }
}

pub fn detect_host_platform() -> PlatformCapabilities {
    #[cfg(target_os = "windows")]
    { PlatformCapabilities { platform: HostPlatform::Windows, supports_multi_instance_host: true, supports_p2p_guest_iroh: true, supports_steam_remote_play: true, supports_virtual_display: true, recommended_isolation_engine: "Win32 Job Objects + CPU Sets + HIDMaestro/ProtoInput" } }
    #[cfg(target_os = "linux")]
    {
        let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        PlatformCapabilities { platform: linux_platform(&release), supports_multi_instance_host: true, supports_p2p_guest_iroh: true, supports_steam_remote_play: true, supports_virtual_display: true, recommended_isolation_engine: "gamescope + bubblewrap (bwrap) + evdev" }
    }
    #[cfg(target_os = "macos")]
    { PlatformCapabilities { platform: if cfg!(target_arch = "aarch64") { HostPlatform::MacOsAppleSilicon } else { HostPlatform::MacOsIntel }, supports_multi_instance_host: false, supports_p2p_guest_iroh: true, supports_steam_remote_play: true, supports_virtual_display: false, recommended_isolation_engine: "macOS Guest P2P (iroh) + Steam Remote Play / App Launcher" } }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    { PlatformCapabilities { platform: HostPlatform::Unsupported, supports_multi_instance_host: false, supports_p2p_guest_iroh: false, supports_steam_remote_play: false, supports_virtual_display: false, recommended_isolation_engine: "Ninguno" } }
}

/// Carpetas del usuario para guardar datos y caché.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserDirs {
    pub data: PathBuf,
    pub cache: PathBuf,
}

pub fn user_dirs() -> Option<UserDirs> {
    user_dirs_from(|name| std::env::var_os(name))
}

/// `var` lee el entorno; las pruebas pasan uno propio.
fn user_dirs_from(var: impl Fn(&str) -> Option<OsString>) -> Option<UserDirs> {
    let dir = |name: &str| var(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    #[cfg(windows)]
    {
        let local = dir("LOCALAPPDATA");
        let data = dir("APPDATA").or_else(|| local.clone())?;
        Some(UserDirs {
            cache: local.unwrap_or_else(|| data.clone()).join("TesselGG"),
            data: data.join("TesselGG"),
        })
    }
    #[cfg(target_os = "macos")]
    {
        let library = dir("HOME")?.join("Library");
        Some(UserDirs {
            data: library.join("Application Support/TesselGG"),
            cache: library.join("Caches/TesselGG"),
        })
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let home = dir("HOME");
        let base = |name: &str, fallback: &str| {
            dir(name)
                .filter(|path| path.is_absolute())
                .or_else(|| Some(home.as_ref()?.join(fallback)))
        };
        Some(UserDirs {
            data: base("XDG_DATA_HOME", ".local/share")?.join("tesselgg"),
            cache: base("XDG_CACHE_HOME", ".cache")?.join("tesselgg"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_el_id_exacto_identifica_steamos() {
        for release in ["ID=steamos", "NAME=SteamOS\nID=\"steamos\"\n", "ID='steamos'\r\n"] {
            assert_eq!(linux_platform(release), HostPlatform::SteamOsDeck);
        }
        for release in ["", "ID_LIKE=steamos", "NAME=SteamOS", "# ID=steamos",
                        "ID=steamos-dev", "OTHER_ID=steamos", "ID=steamos\nID=arch"] {
            assert_eq!(linux_platform(release), HostPlatform::LinuxDesktop);
        }
    }

    #[test]
    fn user_dirs_follow_each_platform() {
        assert_eq!(user_dirs_from(|_| None), None);
        assert_eq!(user_dirs_from(|_| Some(OsString::new())), None);

        let dirs = user_dirs_from(|name| match name {
            "APPDATA" => Some("roaming".into()),
            "LOCALAPPDATA" => Some("local".into()),
            "HOME" => Some("/home/ana".into()),
            _ => None,
        })
        .unwrap();
        let (data, cache) = if cfg!(windows) {
            ("roaming/TesselGG", "local/TesselGG")
        } else if cfg!(target_os = "macos") {
            (
                "/home/ana/Library/Application Support/TesselGG",
                "/home/ana/Library/Caches/TesselGG",
            )
        } else {
            ("/home/ana/.local/share/tesselgg", "/home/ana/.cache/tesselgg")
        };
        assert_eq!(dirs.data, PathBuf::from(data));
        assert_eq!(dirs.cache, PathBuf::from(cache));
    }
}
