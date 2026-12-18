#![forbid(unsafe_code)]
pub mod linux_steamos;
pub mod macos;

use serde::{Deserialize, Serialize};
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

pub fn detect_host_platform() -> PlatformCapabilities {
    #[cfg(target_os = "windows")]
    { PlatformCapabilities { platform: HostPlatform::Windows, supports_multi_instance_host: true, supports_p2p_guest_iroh: true, supports_steam_remote_play: true, supports_virtual_display: true, recommended_isolation_engine: "Win32 Job Objects + CPU Sets + HIDMaestro/ProtoInput" } }
    #[cfg(target_os = "linux")]
    { PlatformCapabilities { platform: if linux_steamos::is_running_on_steamos() { HostPlatform::SteamOsDeck } else { HostPlatform::LinuxDesktop }, supports_multi_instance_host: true, supports_p2p_guest_iroh: true, supports_steam_remote_play: true, supports_virtual_display: true, recommended_isolation_engine: "gamescope + bubblewrap (bwrap) + evdev" } }
    #[cfg(target_os = "macos")]
    { PlatformCapabilities { platform: if cfg!(target_arch = "aarch64") { HostPlatform::MacOsAppleSilicon } else { HostPlatform::MacOsIntel }, supports_multi_instance_host: false, supports_p2p_guest_iroh: true, supports_steam_remote_play: true, supports_virtual_display: false, recommended_isolation_engine: "macOS Guest P2P (iroh) + Steam Remote Play / App Launcher" } }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    { PlatformCapabilities { platform: HostPlatform::Unsupported, supports_multi_instance_host: false, supports_p2p_guest_iroh: false, supports_steam_remote_play: false, supports_virtual_display: false, recommended_isolation_engine: "Ninguno" } }
}
