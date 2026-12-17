#![forbid(unsafe_code)]
use crate::handler::SessionMode;
use serde::{Deserialize, Serialize};
use tessel_win32_ffi::job_guard::SafeJobGuard;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] pub enum HardwareTier { Entry, MidRange, HighEnd, Enthusiast }
impl HardwareTier { pub fn label(self) -> &'static str { match self { Self::Entry => "Entrada", Self::MidRange => "Gama Media", Self::HighEnd => "Gama Alta", Self::Enthusiast => "Entusiasta" } } }
#[derive(Debug, Clone, Serialize, Deserialize)] pub struct HardwareSpecs { pub logical_cores: usize, pub total_ram_gb: f32, pub available_ram_gb: f32, pub tier: HardwareTier }
pub fn detect_hardware() -> HardwareSpecs {
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let tel = SafeJobGuard::new_for_game().map(|g| g.query_telemetry()).unwrap_or_default();
    let total_gb = (tel.system_total_mb as f32 / 1024.0).max(8.0);
    let avail_gb = (tel.system_available_mb as f32 / 1024.0).max(4.0);
    let tier = if cores >= 16 && total_gb >= 31.0 { HardwareTier::Enthusiast } else if cores >= 12 && total_gb >= 24.0 { HardwareTier::HighEnd } else if cores >= 8 && total_gb >= 15.0 { HardwareTier::MidRange } else { HardwareTier::Entry };
    HardwareSpecs { logical_cores: cores, total_ram_gb: total_gb, available_ram_gb: avail_gb, tier }
}
pub fn advise_for_mode(specs: &HardwareSpecs, mode: SessionMode, players: u8) -> (String, bool) {
    match mode {
        SessionMode::SteamRemotePlayTogether => ("Zero-Hook: solo 1 instancia en Steam Overlay (solo el Host necesita el juego).".into(), true),
        SessionMode::SeparatePcsVirtualLan | SessionMode::ExperimentalInputSync => ("Óptimo: 1 copia nativa por PC.".into(), true),
        SessionMode::SpanAndSplitLocal => ("Recomendado: 1 instancia estirada.".into(), true),
        SessionMode::SinglePcSplitStream => { let max_p = match specs.tier { HardwareTier::Enthusiast | HardwareTier::HighEnd => 4, _ => 2 }; (format!("{} ({}): hasta {max_p}P recomendados.", if players <= max_p { "Adecuado" } else { "Exigente" }, specs.tier.label()), players <= max_p) }
        SessionMode::SinglePcPerPlayerScreen => { let ok = players <= 2 && specs.total_ram_gb >= 15.5; (if ok { "Viable en 1080p a 60 FPS.".into() } else { "Alto consumo en Host.".into() }, ok) }
    }
}
