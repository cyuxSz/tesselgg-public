#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardwareBudget {
    pub logical_cores: usize,
    pub ram_gb: u32,
    pub vram_mb: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstancePerfPreset {
    pub players: u8,
    pub per_instance_width: u32,
    pub per_instance_height: u32,
    pub suggested_fps_cap: u32,
    pub cores_per_instance: usize,
    pub vram_budget_mb_per_instance: u32,
}

/// Calcula presupuestos automáticos de resolución, FPS, núcleos y VRAM por instancia
/// según el número de jugadores (1P..8P) y los recursos del equipo.
pub fn compute_perf_preset(
    hw: HardwareBudget,
    players: u8,
    display_w: u32,
    display_h: u32,
) -> InstancePerfPreset {
    let p = players.clamp(1, 8);
    let (cols, rows) = match p {
        1 => (1, 1),
        2 => (2, 1),
        3 | 4 => (2, 2),
        5 | 6 => (3, 2),
        _ => (4, 2),
    };
    let raw_w = (display_w.max(640) / cols).max(640);
    let raw_h = (display_h.max(360) / rows).max(360);

    let vram_usable = hw.vram_mb.saturating_sub(1024).max(512);
    let vram_per = (vram_usable / u32::from(p)).max(256);

    let suggested_fps_cap = if p <= 2 && hw.vram_mb >= 6144 && hw.ram_gb >= 16 {
        60
    } else if p <= 4 && hw.vram_mb >= 6144 && hw.ram_gb >= 16 {
        60
    } else if p <= 4 {
        45
    } else {
        30
    };

    let reserved_host_cores = if hw.logical_cores >= 8 { 2 } else { 1 };
    let avail_cores = hw.logical_cores.saturating_sub(reserved_host_cores).max(1);
    let cores_per_instance = (avail_cores / usize::from(p)).max(1);

    InstancePerfPreset {
        players: p,
        per_instance_width: raw_w,
        per_instance_height: raw_h,
        suggested_fps_cap,
        cores_per_instance,
        vram_budget_mb_per_instance: vram_per,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_balanced_presets_for_2p_4p_and_8p() {
        let hw = HardwareBudget { logical_cores: 16, ram_gb: 16, vram_mb: 8192 };
        let p2 = compute_perf_preset(hw, 2, 1920, 1080);
        assert_eq!((p2.per_instance_width, p2.per_instance_height), (960, 1080));
        assert_eq!(p2.suggested_fps_cap, 60);
        assert_eq!(p2.cores_per_instance, 7);

        let p4 = compute_perf_preset(hw, 4, 1920, 1080);
        assert_eq!((p4.per_instance_width, p4.per_instance_height), (960, 540));
        assert_eq!(p4.suggested_fps_cap, 60);
        assert_eq!(p4.cores_per_instance, 3);

        let p8 = compute_perf_preset(hw, 8, 2560, 1440);
        assert_eq!((p8.per_instance_width, p8.per_instance_height), (640, 720));
        assert_eq!(p8.suggested_fps_cap, 30);
        assert!(p8.vram_budget_mb_per_instance >= 256);
    }
}
