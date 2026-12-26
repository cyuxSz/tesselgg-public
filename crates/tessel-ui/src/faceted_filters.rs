#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FilterFacet {
    Players2,
    Players3,
    Players4Plus,
    SplitScreenNative,
    MultiInstanceTessel,
    MultiKbm,
    XInputOnly,
    DualSenseHidNative,
    MixedKbmGamepad,
    WebTouchReady,
    LocalSingleMonitor,
    MultiMonitor,
    RemoteIrohP2p,
    SunshineMoonlight,
    SteamRemotePlayTogether,
    VerifiedHandler,
    ZeroHookSacSafe,
    NoKernelAntiCheat,
    OfflineUsbReady,
    VramLow,
    VramMedium,
    VramHigh,
}

/// 5 static axis masks covering all 22 `FilterFacet` variants in a single `u32`.
const AXIS_MASKS: [u32; 5] = [
    0b00_0000_0000_0000_0001_1111, // Capacidad (bits 0..=4)
    0b00_0000_0000_0011_1110_0000, // Periféricos (bits 5..=9)
    0b00_0000_0111_1100_0000_0000, // Topología (bits 10..=14)
    0b00_0111_1000_0000_0000_0000, // Seguridad (bits 15..=18)
    0b11_1000_0000_0000_0000_0000, // Hardware (bits 19..=21)
];

impl FilterFacet {
    #[inline]
    pub const fn bit(self) -> u32 {
        1u32 << (self as u32)
    }

    pub fn axis(self) -> &'static str {
        match self {
            Self::Players2
            | Self::Players3
            | Self::Players4Plus
            | Self::SplitScreenNative
            | Self::MultiInstanceTessel => "Capacidad",
            Self::MultiKbm
            | Self::XInputOnly
            | Self::DualSenseHidNative
            | Self::MixedKbmGamepad
            | Self::WebTouchReady => "Periféricos",
            Self::LocalSingleMonitor
            | Self::MultiMonitor
            | Self::RemoteIrohP2p
            | Self::SunshineMoonlight
            | Self::SteamRemotePlayTogether => "Topología",
            Self::VerifiedHandler
            | Self::ZeroHookSacSafe
            | Self::NoKernelAntiCheat
            | Self::OfflineUsbReady => "Seguridad",
            Self::VramLow | Self::VramMedium | Self::VramHigh => "Hardware",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Players2 => "2P",
            Self::Players3 => "3P",
            Self::Players4Plus => "4P+",
            Self::SplitScreenNative => "Split Nativo",
            Self::MultiInstanceTessel => "Multi-Instancia",
            Self::MultiKbm => "Multi-KBM",
            Self::XInputOnly => "Solo XInput",
            Self::DualSenseHidNative => "DualSense / HID",
            Self::MixedKbmGamepad => "KBM + Mando",
            Self::WebTouchReady => "Táctil Web",
            Self::LocalSingleMonitor => "Local 1 Monitor",
            Self::MultiMonitor => "Multi-Monitor",
            Self::RemoteIrohP2p => "Remoto iroh P2P",
            Self::SunshineMoonlight => "Sunshine/Moonlight",
            Self::SteamRemotePlayTogether => "Steam Remote Play",
            Self::VerifiedHandler => "Handler Verificado",
            Self::ZeroHookSacSafe => "Zero-Hook (SAC)",
            Self::NoKernelAntiCheat => "Sin Anti-Cheat",
            Self::OfflineUsbReady => "USB Offline",
            Self::VramLow => "VRAM Baja",
            Self::VramMedium => "VRAM Media",
            Self::VramHigh => "VRAM Alta",
        }
    }
}

#[inline]
fn facets_to_mask(facets: &HashSet<FilterFacet>) -> u32 {
    let mut mask = 0u32;
    for &f in facets {
        mask |= f.bit();
    }
    mask
}

/// Zero-allocation case-insensitive substring check for ASCII inputs,
/// with exact Unicode fallback when either haystack or needle is non-ASCII.
#[inline]
pub(crate) fn contains_ignore_case(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle.is_ascii() {
        let hb = haystack.as_bytes();
        let nb = needle.as_bytes();
        if nb.len() > hb.len() {
            return false;
        }
        return hb
            .windows(nb.len())
            .any(|w| w.eq_ignore_ascii_case(nb));
    }
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FacetedDeckEntry {
    pub id: String,
    pub title: String,
    pub source_label: String,
    pub exe_path: Option<PathBuf>,
    pub steam_app_id: Option<u32>,
    pub max_players: u8,
    pub facets: HashSet<FilterFacet>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FacetedQuery {
    pub search_text: String,
    pub include: HashSet<FilterFacet>,
    pub exclude: HashSet<FilterFacet>,
}

/// Precompiled query state for filtering large libraries with zero per-item heap allocations.
#[derive(Debug, Clone)]
pub struct CompiledFacetedQuery<'a> {
    needle: &'a str,
    needle_lower_unicode: Option<String>,
    include_mask: u32,
    exclude_mask: u32,
}

impl<'a> CompiledFacetedQuery<'a> {
    #[inline]
    pub fn matches(&self, item: &FacetedDeckEntry) -> bool {
        if !self.needle.is_empty() {
            let text_ok = match &self.needle_lower_unicode {
                None => {
                    contains_ignore_case(&item.title, self.needle)
                        || contains_ignore_case(&item.source_label, self.needle)
                }
                Some(q_lower) => {
                    item.title.to_lowercase().contains(q_lower)
                        || item.source_label.to_lowercase().contains(q_lower)
                }
            };
            if !text_ok {
                return false;
            }
        }
        let item_mask = facets_to_mask(&item.facets);
        if (item_mask & self.exclude_mask) != 0 {
            return false;
        }
        if self.include_mask != 0 {
            for &axis_mask in &AXIS_MASKS {
                let req = self.include_mask & axis_mask;
                if req != 0 && (item_mask & req) == 0 {
                    return false;
                }
            }
        }
        true
    }
}

impl FacetedQuery {
    pub fn toggle_include(&mut self, f: FilterFacet) {
        self.exclude.remove(&f);
        if !self.include.remove(&f) {
            self.include.insert(f);
        }
    }

    /// Precomputes bitmasks and trimmed query once before scanning a deck of entries.
    pub fn compile(&self) -> CompiledFacetedQuery<'_> {
        let needle = self.search_text.trim();
        let needle_lower_unicode = if !needle.is_empty() && !needle.is_ascii() {
            Some(needle.to_lowercase())
        } else {
            None
        };
        CompiledFacetedQuery {
            needle,
            needle_lower_unicode,
            include_mask: facets_to_mask(&self.include),
            exclude_mask: facets_to_mask(&self.exclude),
        }
    }

    pub fn matches(&self, item: &FacetedDeckEntry) -> bool {
        self.compile().matches(item)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartDeckPreset {
    pub id: String,
    pub name: String,
    pub query: FacetedQuery,
}

pub fn default_smart_decks() -> Vec<SmartDeckPreset> {
    let mut s4 = FacetedQuery::default();
    s4.include.insert(FilterFacet::Players4Plus);
    let mut usb = FacetedQuery::default();
    usb.include.insert(FilterFacet::OfflineUsbReady);
    let mut zh = FacetedQuery::default();
    zh.include.insert(FilterFacet::ZeroHookSacSafe);
    let mut rpt = FacetedQuery::default();
    rpt.include.insert(FilterFacet::SteamRemotePlayTogether);
    vec![
        SmartDeckPreset {
            id: "sofa-4p".into(),
            name: "Noche de Sofá 4P".into(),
            query: s4,
        },
        SmartDeckPreset {
            id: "usb-offline".into(),
            name: "Listos en USB Offline".into(),
            query: usb,
        },
        SmartDeckPreset {
            id: "zero-hook".into(),
            name: "Zero-Hook SAC-Safe".into(),
            query: zh,
        },
        SmartDeckPreset {
            id: "steam-rpt".into(),
            name: "Steam Remote Play".into(),
            query: rpt,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_entry(title: &str, src: &str, facets: &[FilterFacet]) -> FacetedDeckEntry {
        FacetedDeckEntry {
            id: "g1".into(),
            title: title.into(),
            source_label: src.into(),
            exe_path: None,
            steam_app_id: None,
            max_players: 4,
            facets: facets.iter().copied().collect(),
        }
    }

    #[test]
    fn matches_multi_axis_or_within_and_across_axes() {
        let mut q = FacetedQuery::default();
        q.include.insert(FilterFacet::Players2);
        q.include.insert(FilterFacet::Players4Plus);
        q.include.insert(FilterFacet::OfflineUsbReady);
        q.exclude.insert(FilterFacet::XInputOnly);

        let ok = sample_entry(
            "Borderlands 2 Tessel",
            "Local USB",
            &[FilterFacet::Players4Plus, FilterFacet::OfflineUsbReady],
        );
        let missing_axis = sample_entry("Borderlands 2", "Steam", &[FilterFacet::Players4Plus]);
        let excluded = sample_entry(
            "Borderlands 2",
            "Local USB",
            &[
                FilterFacet::Players2,
                FilterFacet::OfflineUsbReady,
                FilterFacet::XInputOnly,
            ],
        );

        assert!(q.matches(&ok));
        assert!(!q.matches(&missing_axis));
        assert!(!q.matches(&excluded));
    }

    #[test]
    fn matches_ascii_and_unicode_case_insensitively() {
        let mut q_ascii = FacetedQuery {
            search_text: "  LAN  ".into(),
            ..Default::default()
        };
        let entry = sample_entry("Borderlands 2", "Steam", &[]);
        assert!(q_ascii.matches(&entry));

        q_ascii.search_text = "sofá".into();
        let unicode_entry = sample_entry("Noche de SOFÁ 4P", "Local", &[]);
        assert!(q_ascii.matches(&unicode_entry));
    }
}
