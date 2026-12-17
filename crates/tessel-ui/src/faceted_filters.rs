#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FilterFacet {
    Players2, Players3, Players4Plus, SplitScreenNative, MultiInstanceTessel,
    MultiKbm, XInputOnly, DualSenseHidNative, MixedKbmGamepad, WebTouchReady,
    LocalSingleMonitor, MultiMonitor, RemoteIrohP2p, SunshineMoonlight, SteamRemotePlayTogether,
    VerifiedHandler, ZeroHookSacSafe, NoKernelAntiCheat, OfflineUsbReady,
    VramLow, VramMedium, VramHigh,
}
impl FilterFacet {
    pub fn axis(self) -> &'static str {
        match self {
            Self::Players2 | Self::Players3 | Self::Players4Plus | Self::SplitScreenNative | Self::MultiInstanceTessel => "Capacidad",
            Self::MultiKbm | Self::XInputOnly | Self::DualSenseHidNative | Self::MixedKbmGamepad | Self::WebTouchReady => "Periféricos",
            Self::LocalSingleMonitor | Self::MultiMonitor | Self::RemoteIrohP2p | Self::SunshineMoonlight | Self::SteamRemotePlayTogether => "Topología",
            Self::VerifiedHandler | Self::ZeroHookSacSafe | Self::NoKernelAntiCheat | Self::OfflineUsbReady => "Seguridad",
            Self::VramLow | Self::VramMedium | Self::VramHigh => "Hardware",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Players2 => "2P", Self::Players3 => "3P", Self::Players4Plus => "4P+", Self::SplitScreenNative => "Split Nativo", Self::MultiInstanceTessel => "Multi-Instancia",
            Self::MultiKbm => "Multi-KBM", Self::XInputOnly => "Solo XInput", Self::DualSenseHidNative => "DualSense / HID", Self::MixedKbmGamepad => "KBM + Mando", Self::WebTouchReady => "Táctil Web",
            Self::LocalSingleMonitor => "Local 1 Monitor", Self::MultiMonitor => "Multi-Monitor", Self::RemoteIrohP2p => "Remoto iroh P2P", Self::SunshineMoonlight => "Sunshine/Moonlight", Self::SteamRemotePlayTogether => "Steam Remote Play",
            Self::VerifiedHandler => "Handler Verificado", Self::ZeroHookSacSafe => "Zero-Hook (SAC)", Self::NoKernelAntiCheat => "Sin Anti-Cheat", Self::OfflineUsbReady => "USB Offline",
            Self::VramLow => "VRAM Baja", Self::VramMedium => "VRAM Media", Self::VramHigh => "VRAM Alta",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FacetedDeckEntry { pub id: String, pub title: String, pub source_label: String, pub exe_path: Option<PathBuf>, pub steam_app_id: Option<u32>, pub max_players: u8, pub facets: HashSet<FilterFacet> }

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FacetedQuery { pub search_text: String, pub include: HashSet<FilterFacet>, pub exclude: HashSet<FilterFacet> }
impl FacetedQuery {
    pub fn toggle_include(&mut self, f: FilterFacet) { self.exclude.remove(&f); if !self.include.remove(&f) { self.include.insert(f); } }
    pub fn matches(&self, item: &FacetedDeckEntry) -> bool {
        let q = self.search_text.trim().to_lowercase();
        if !q.is_empty() && !item.title.to_lowercase().contains(&q) && !item.source_label.to_lowercase().contains(&q) { return false; }
        if self.exclude.iter().any(|f| item.facets.contains(f)) { return false; }
        if !self.include.is_empty() {
            let mut by_axis: BTreeMap<&'static str, Vec<FilterFacet>> = BTreeMap::new();
            for &f in &self.include { by_axis.entry(f.axis()).or_default().push(f); }
            for (_a, grp) in by_axis { if !grp.iter().any(|f| item.facets.contains(f)) { return false; } }
        }
        true
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartDeckPreset { pub id: String, pub name: String, pub query: FacetedQuery }
pub fn default_smart_decks() -> Vec<SmartDeckPreset> {
    let mut s4 = FacetedQuery::default(); s4.include.insert(FilterFacet::Players4Plus);
    let mut usb = FacetedQuery::default(); usb.include.insert(FilterFacet::OfflineUsbReady);
    let mut zh = FacetedQuery::default(); zh.include.insert(FilterFacet::ZeroHookSacSafe);
    let mut rpt = FacetedQuery::default(); rpt.include.insert(FilterFacet::SteamRemotePlayTogether);
    vec![
        SmartDeckPreset { id: "sofa-4p".into(), name: "Noche de Sofá 4P".into(), query: s4 },
        SmartDeckPreset { id: "usb-offline".into(), name: "Listos en USB Offline".into(), query: usb },
        SmartDeckPreset { id: "zero-hook".into(), name: "Zero-Hook SAC-Safe".into(), query: zh },
        SmartDeckPreset { id: "steam-rpt".into(), name: "Steam Remote Play".into(), query: rpt },
    ]
}
