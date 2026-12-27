#![forbid(unsafe_code)]
use crate::handler::SessionMode;
use serde::{Deserialize, Serialize};
use tessel_win32_ffi::resources;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    /// Bytes físicos totales y disponibles, de la misma lectura.
    pub ram: Option<(u64, u64)>,
    pub dedicated_vram: Option<u64>,
}

#[cfg(target_os = "linux")]
fn linux_ram(info: &str) -> Option<(u64, u64)> {
    let bytes = |key: &str| {
        let mut value = info.lines().find_map(|line| line.strip_prefix(key))?.split_whitespace();
        let kb = value.next()?.parse::<u64>().ok()?;
        (value.next()? == "kB").then_some(kb)?.checked_mul(1024)
    };
    Some((bytes("MemTotal:")?, bytes("MemAvailable:")?))
}

fn physical_memory() -> Option<(u64, u64)> {
    #[cfg(windows)]
    let ram = resources::physical_memory();
    #[cfg(target_os = "linux")]
    let ram = linux_ram(&std::fs::read_to_string("/proc/meminfo").ok()?);
    #[cfg(not(any(windows, target_os = "linux")))]
    let ram: Option<(u64, u64)> = None;
    ram.filter(|&(total, available)| total > 0 && available <= total)
}

pub fn memory() -> Memory {
    Memory {
        ram: physical_memory(),
        dedicated_vram: resources::dedicated_video_memory(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] pub enum HardwareTier { Entry, MidRange, HighEnd, Enthusiast }
impl HardwareTier { pub fn label(self) -> &'static str { match self { Self::Entry => "Entrada", Self::MidRange => "Gama Media", Self::HighEnd => "Gama Alta", Self::Enthusiast => "Entusiasta" } } }
#[derive(Debug, Clone, Serialize, Deserialize)] pub struct HardwareSpecs { pub logical_cores: usize, pub total_ram_gb: Option<f32>, pub available_ram_gb: Option<f32>, pub tier: HardwareTier }
pub fn detect_hardware() -> HardwareSpecs {
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let ram = physical_memory();
    let total_ram_gb = ram.map(|(total, _)| total as f32 / (1_u64 << 30) as f32);
    let available_ram_gb = ram.map(|(_, free)| free as f32 / (1_u64 << 30) as f32);
    let total_gb = total_ram_gb.unwrap_or_default();
    let tier = if cores >= 16 && total_gb >= 31.0 { HardwareTier::Enthusiast } else if cores >= 12 && total_gb >= 24.0 { HardwareTier::HighEnd } else if cores >= 8 && total_gb >= 15.0 { HardwareTier::MidRange } else { HardwareTier::Entry };
    HardwareSpecs { logical_cores: cores, total_ram_gb, available_ram_gb, tier }
}
pub fn advise_for_mode(specs: &HardwareSpecs, mode: SessionMode, players: u8) -> (String, bool) {
    match mode {
        SessionMode::SteamRemotePlayTogether => ("Zero-Hook: solo 1 instancia en Steam Overlay (solo el Host necesita el juego).".into(), true),
        SessionMode::SeparatePcsVirtualLan | SessionMode::ExperimentalInputSync => ("Óptimo: 1 copia nativa por PC.".into(), true),
        SessionMode::SpanAndSplitLocal => ("Recomendado: 1 instancia estirada.".into(), true),
        SessionMode::SinglePcSplitStream => { let max_p = match specs.tier { HardwareTier::Enthusiast | HardwareTier::HighEnd => 4, _ => 2 }; (format!("{} ({}): hasta {max_p}P recomendados.", if players <= max_p { "Adecuado" } else { "Exigente" }, specs.tier.label()), players <= max_p) }
        SessionMode::SinglePcPerPlayerScreen => { let ok = players <= 2 && specs.total_ram_gb.is_some_and(|gb| gb >= 15.5); (if ok { "Viable en 1080p a 60 FPS.".into() } else { "Alto consumo en Host.".into() }, ok) }
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn small_and_missing_memory_are_distinct() {
    assert_eq!(linux_ram("MemTotal: 1024 kB\nMemAvailable: 0 kB"), Some((1 << 20, 0)));
    assert_eq!(linux_ram("MemTotal: 1024 kB\nMemFree: 20 kB"), None);
}
