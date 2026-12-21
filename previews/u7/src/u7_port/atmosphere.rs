use eframe::egui;
use egui::{Color32, CornerRadius, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[allow(dead_code)]
impl Theme {
    pub const ALL: [Self; 2] = [Self::Dark, Self::Light];

    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Oscuro",
            Self::Light => "Claro",
        }
    }

    pub fn is_light(self) -> bool {
        matches!(self, Self::Light)
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Ambient {
    #[default]
    Standard,
    RetroTv,
    Solarpunk,
    Cyberpunk,
    Anime,
    Vaporwave,
    Phosphor,
    GoldenHour,
    Blueprint,
    Paper,
    Aurora,
    Film,
    Handheld,
    Sumi,
}

impl Ambient {
    pub const ALL: [Self; 14] = [
        Self::Standard,
        Self::RetroTv,
        Self::Solarpunk,
        Self::Cyberpunk,
        Self::Anime,
        Self::Vaporwave,
        Self::Phosphor,
        Self::GoldenHour,
        Self::Blueprint,
        Self::Paper,
        Self::Aurora,
        Self::Film,
        Self::Handheld,
        Self::Sumi,
    ];

    #[allow(dead_code)]
    pub fn id(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::RetroTv => "retro-tv",
            Self::Solarpunk => "solarpunk",
            Self::Cyberpunk => "cyberpunk",
            Self::Anime => "anime",
            Self::Vaporwave => "vaporwave",
            Self::Phosphor => "phosphor",
            Self::GoldenHour => "golden-hour",
            Self::Blueprint => "blueprint",
            Self::Paper => "paper",
            Self::Aurora => "aurora",
            Self::Film => "film",
            Self::Handheld => "handheld",
            Self::Sumi => "sumi",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "Estándar",
            Self::RetroTv => "Retro TV",
            Self::Solarpunk => "Solarpunk",
            Self::Cyberpunk => "Cyberpunk",
            Self::Anime => "Anime",
            Self::Vaporwave => "Vaporwave",
            Self::Phosphor => "Fósforo verde",
            Self::GoldenHour => "Hora dorada",
            Self::Blueprint => "Plano técnico",
            Self::Paper => "Serigrafía",
            Self::Aurora => "Aurora boreal",
            Self::Film => "Celuloide",
            Self::Handheld => "Consola portátil",
            Self::Sumi => "Tinta japonesa",
        }
    }

    fn cycle_duration(self) -> f64 {
        match self {
            Self::Standard => 0.0,
            Self::RetroTv => 22.0,
            Self::Solarpunk => 28.0,
            Self::Cyberpunk => 18.0,
            Self::Anime => 24.0,
            Self::Vaporwave => 16.0,
            Self::Phosphor => 20.0,
            Self::GoldenHour => 26.0,
            Self::Blueprint => 30.0,
            Self::Paper => 0.0,
            Self::Aurora => 26.0,
            Self::Film => 20.0,
            Self::Handheld => 28.0,
            Self::Sumi => 32.0,
        }
    }
}

/// Design tokens matching `ui-proto/styles.css` and `ui-proto/atmospheres.css`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub struct Palette {
    pub bg: Color32,
    pub surface: Color32,
    pub surface_2: Color32,
    pub mat_bg: Color32,
    pub border: Color32,
    pub ink: Color32,
    pub ink_muted: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_ink: Color32,
    pub accent_text: Color32,
    pub accent_soft: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub danger: Color32,
    pub accent_2: Color32,
}

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb(
        ((rgb >> 16) & 0xFF) as u8,
        ((rgb >> 8) & 0xFF) as u8,
        (rgb & 0xFF) as u8,
    )
}

fn hexa(rgb: u32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(
        ((rgb >> 16) & 0xFF) as u8,
        ((rgb >> 8) & 0xFF) as u8,
        (rgb & 0xFF) as u8,
        alpha,
    )
}

/// Returns the semantic color palette for an atmosphere and Dark/Light theme.
pub fn palette(ambient: Ambient, theme: Theme) -> Palette {
    let dark_status = (hex(0x2EAD6B), hex(0xE0A024), hex(0xE04F5F));
    let light_status = (hex(0x1E7E4A), hex(0x9E6800), hex(0xB82E3E));
    let (ok, warn, danger) = match theme {
        Theme::Dark => dark_status,
        Theme::Light => light_status,
    };

    match (ambient, theme) {
        (Ambient::Standard, Theme::Dark) => Palette {
            bg: hex(0x0E1116),
            surface: hex(0x161B22),
            surface_2: hex(0x1F2733),
            mat_bg: hex(0x131922),
            border: hex(0x2B3544),
            ink: hex(0xF0F4F8),
            ink_muted: hex(0x94A3B8),
            accent: hex(0xC94718),
            accent_hover: hex(0xB33D13),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0xFF8A5B),
            accent_soft: hexa(0xC94718, 46),
            ok,
            warn,
            danger,
            accent_2: hex(0x5680D2),
        },
        (Ambient::Standard, Theme::Light) => Palette {
            bg: hex(0xF2F4F7),
            surface: hex(0xFFFFFF),
            surface_2: hex(0xE6EAEF),
            mat_bg: hex(0xEAEEF4),
            border: hex(0xD0D7E2),
            ink: hex(0x12161E),
            ink_muted: hex(0x525E70),
            accent: hex(0xC94718),
            accent_hover: hex(0xB33D13),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0xA8360D),
            accent_soft: hexa(0xC94718, 31),
            ok,
            warn,
            danger,
            accent_2: hex(0x5680D2),
        },
        (Ambient::RetroTv, Theme::Dark) => Palette {
            bg: hex(0x05070C),
            surface: hexa(0x0C1119, 230),
            surface_2: hex(0x141D2B),
            mat_bg: hex(0x090F17),
            border: hex(0x26364B),
            ink: hex(0xF2F6FA),
            ink_muted: hex(0x9FB0C4),
            accent: hex(0x186FA1),
            accent_hover: hex(0x135A84),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0x78D2F0),
            accent_soft: hexa(0x28B4E8, 41),
            ok,
            warn,
            danger,
            accent_2: hex(0xB03A76),
        },
        (Ambient::RetroTv, Theme::Light) => Palette {
            bg: hex(0xEDF2F7),
            surface: hexa(0xFFFFFF, 235),
            surface_2: hex(0xE0E8F0),
            mat_bg: hex(0xE6EDF5),
            border: hex(0xB8C8D8),
            ink: hex(0x101720),
            ink_muted: hex(0x47586D),
            accent: hex(0x146696),
            accent_hover: hex(0x0F527A),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0x0D5078),
            accent_soft: hexa(0x146696, 31),
            ok,
            warn,
            danger,
            accent_2: hex(0x8C2D60),
        },
        (Ambient::Solarpunk, Theme::Light) => Palette {
            bg: hex(0xEEECDD),
            surface: hex(0xFBF9EF),
            surface_2: hex(0xE4E9D5),
            mat_bg: hex(0xDEE6D0),
            border: hex(0xBAC7A8),
            ink: hex(0x1A2A1E),
            ink_muted: hex(0x4A5D4C),
            accent: hex(0xB4551B),
            accent_hover: hex(0x974616),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0x8E3F10),
            accent_soft: hexa(0xB4551B, 36),
            ok: hex(0x1E7E4A),
            warn: hex(0x8A6200),
            danger: hex(0xA83232),
            accent_2: hex(0x2F6B45),
        },
        (Ambient::Solarpunk, Theme::Dark) => Palette {
            bg: hex(0x121A14),
            surface: hex(0x1A251D),
            surface_2: hex(0x233126),
            mat_bg: hex(0x162019),
            border: hex(0x364A3B),
            ink: hex(0xF2F0E2),
            ink_muted: hex(0xA6B8A8),
            accent: hex(0xC96725),
            accent_hover: hex(0xAF561B),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0xF0A66A),
            accent_soft: hexa(0xC96725, 44),
            ok,
            warn,
            danger,
            accent_2: hex(0x67B07F),
        },
        (Ambient::Cyberpunk, Theme::Dark) => Palette {
            bg: hex(0x06060E),
            surface: hex(0x0D0D1A),
            surface_2: hex(0x15152A),
            mat_bg: hex(0x0A0A16),
            border: hex(0x2B2B4D),
            ink: hex(0xF4F2FF),
            ink_muted: hex(0xA6A3CC),
            accent: hex(0xFF2E88),
            accent_hover: hex(0xE01E74),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0xFF7AB4),
            accent_soft: hexa(0xFF2E88, 41),
            ok: hex(0x2CE8A6),
            warn,
            danger,
            accent_2: hex(0x22E6FF),
        },
        (Ambient::Cyberpunk, Theme::Light) => Palette {
            bg: hex(0xF2EFFA),
            surface: hex(0xFFFFFF),
            surface_2: hex(0xE5DFF5),
            mat_bg: hex(0xECE7F8),
            border: hex(0xC2BAE0),
            ink: hex(0x16142A),
            ink_muted: hex(0x524E73),
            accent: hex(0xCC1B68),
            accent_hover: hex(0xAA1556),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0xA61354),
            accent_soft: hexa(0xCC1B68, 30),
            ok,
            warn,
            danger,
            accent_2: hex(0x0B7A94),
        },
        (Ambient::Anime, Theme::Light) => Palette {
            bg: hex(0xFFF6F1),
            surface: hex(0xFFFFFF),
            surface_2: hex(0xFFE9F1),
            mat_bg: hex(0xFFF1F6),
            border: hex(0x14151C),
            ink: hex(0x14151C),
            ink_muted: hex(0x5A5C6E),
            accent: hex(0xFF4F87),
            accent_hover: hex(0xE63A73),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0xC31F55),
            accent_soft: hexa(0xFF4F87, 41),
            ok: hex(0x14804A),
            warn: hex(0xA86200),
            danger: hex(0xC02335),
            accent_2: hex(0x3D7BF7),
        },
        (Ambient::Anime, Theme::Dark) => Palette {
            bg: hex(0x181522),
            surface: hex(0x231E30),
            surface_2: hex(0x312842),
            mat_bg: hex(0x1E1929),
            border: hex(0x4E3F68),
            ink: hex(0xFFF5F8),
            ink_muted: hex(0xC3B5CF),
            accent: hex(0xFF4F87),
            accent_hover: hex(0xE63A73),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0xFF8EB2),
            accent_soft: hexa(0xFF4F87, 46),
            ok,
            warn,
            danger,
            accent_2: hex(0x6CA0FF),
        },
        (Ambient::Vaporwave, Theme::Dark) => Palette {
            bg: hex(0x150726),
            surface: hex(0x21103A),
            surface_2: hex(0x2E1750),
            mat_bg: hex(0x1A0C30),
            border: hex(0x4A2A72),
            ink: hex(0xFFF0FF),
            ink_muted: hex(0xC6A9E0),
            accent: hex(0xFF71CE),
            accent_hover: hex(0xE85AB6),
            accent_ink: hex(0x2A0F3D),
            accent_text: hex(0xFF9EDD),
            accent_soft: hexa(0xFF71CE, 46),
            ok: hex(0x6FF7C8),
            warn,
            danger,
            accent_2: hex(0x01CDFE),
        },
        (Ambient::Vaporwave, Theme::Light) => Palette {
            bg: hex(0xF6EEFA),
            surface: hex(0xFFF9FF),
            surface_2: hex(0xEADAF2),
            mat_bg: hex(0xF1E4F7),
            border: hex(0xC8AED9),
            ink: hex(0x2A1040),
            ink_muted: hex(0x62447A),
            accent: hex(0xC23090),
            accent_hover: hex(0xA42578),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0x9E2173),
            accent_soft: hexa(0xC23090, 30),
            ok,
            warn,
            danger,
            accent_2: hex(0x067C9E),
        },
        (Ambient::Phosphor, Theme::Dark) => Palette {
            bg: hex(0x04100A),
            surface: hex(0x081A10),
            surface_2: hex(0x0D2718),
            mat_bg: hex(0x071710),
            border: hex(0x1E5232),
            ink: hex(0xC8FFD8),
            ink_muted: hex(0x7FBF95),
            accent: hex(0x46F08A),
            accent_hover: hex(0x2FD873),
            accent_ink: hex(0x04120A),
            accent_text: hex(0x7CFFAB),
            accent_soft: hexa(0x46F08A, 41),
            ok: hex(0x46F08A),
            warn,
            danger,
            accent_2: hex(0x9BFFC2),
        },
        (Ambient::Phosphor, Theme::Light) => Palette {
            bg: hex(0xE6F4EA),
            surface: hex(0xF6FCF8),
            surface_2: hex(0xD3EBD9),
            mat_bg: hex(0xDCEFE1),
            border: hex(0x92BF9E),
            ink: hex(0x0C2615),
            ink_muted: hex(0x3A6147),
            accent: hex(0x157A42),
            accent_hover: hex(0x106134),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0x106335),
            accent_soft: hexa(0x157A42, 30),
            ok: hex(0x157A42),
            warn,
            danger,
            accent_2: hex(0x2E8C57),
        },
        (Ambient::GoldenHour, Theme::Dark) => Palette {
            bg: hex(0x17120E),
            surface: hex(0x211A13),
            surface_2: hex(0x30261A),
            mat_bg: hex(0x1C1711),
            border: hex(0x4A3B29),
            ink: hex(0xFFF7E8),
            ink_muted: hex(0xC6B79E),
            accent: hex(0xD6A84B),
            accent_hover: hex(0xB98A35),
            accent_ink: hex(0x17120E),
            accent_text: hex(0xF1C76F),
            accent_soft: hexa(0xD6A84B, 41),
            ok: hex(0x77C98B),
            warn,
            danger,
            accent_2: hex(0xFFD98A),
        },
        (Ambient::GoldenHour, Theme::Light) => Palette {
            bg: hex(0xF6EFE2),
            surface: hex(0xFFFBF2),
            surface_2: hex(0xEBDEC8),
            mat_bg: hex(0xF1E6D2),
            border: hex(0xCEBC9C),
            ink: hex(0x261C12),
            ink_muted: hex(0x66543D),
            accent: hex(0x9E6B15),
            accent_hover: hex(0x82570F),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0x7F540D),
            accent_soft: hexa(0x9E6B15, 32),
            ok,
            warn,
            danger,
            accent_2: hex(0xB87F24),
        },
        (Ambient::Blueprint, Theme::Dark) => Palette {
            bg: hex(0x092247),
            surface: hex(0x102E58),
            surface_2: hex(0x183D68),
            mat_bg: hex(0x0C2547),
            border: hex(0x517DA1),
            ink: hex(0xF4FCFF),
            ink_muted: hex(0xB0D3EE),
            accent: hex(0x15618D),
            accent_hover: hex(0x104B75),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0x83EBFF),
            accent_soft: hexa(0x72DDFF, 38),
            ok,
            warn,
            danger,
            accent_2: hex(0x83EBFF),
        },
        (Ambient::Blueprint, Theme::Light) => Palette {
            bg: hex(0xE8F1F8),
            surface: hex(0xF7FBFF),
            surface_2: hex(0xD7E6F2),
            mat_bg: hex(0xE0ECF6),
            border: hex(0x8FB0CA),
            ink: hex(0x0B2444),
            ink_muted: hex(0x3B5E80),
            accent: hex(0x105780),
            accent_hover: hex(0x0C4363),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0x0D4B70),
            accent_soft: hexa(0x105780, 30),
            ok,
            warn,
            danger,
            accent_2: hex(0x1E7CA8),
        },
        (Ambient::Paper, Theme::Light) => Palette {
            bg: hex(0xEFE5D2),
            surface: hex(0xFFF9EA),
            surface_2: hex(0xE9DBC2),
            mat_bg: hex(0xF6ECD6),
            border: hex(0xA5927C),
            ink: hex(0x27201F),
            ink_muted: hex(0x655343),
            accent: hex(0xA33020),
            accent_hover: hex(0x7F2319),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0x942816),
            accent_soft: hexa(0xAA3919, 26),
            ok,
            warn,
            danger,
            accent_2: hex(0x4E3D2E),
        },
        (Ambient::Paper, Theme::Dark) => Palette {
            bg: hex(0x191512),
            surface: hex(0x241E19),
            surface_2: hex(0x312922),
            mat_bg: hex(0x1E1915),
            border: hex(0x52453A),
            ink: hex(0xF4ECDD),
            ink_muted: hex(0xB8AA98),
            accent: hex(0xC24332),
            accent_hover: hex(0xA33425),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0xF09282),
            accent_soft: hexa(0xC24332, 44),
            ok,
            warn,
            danger,
            accent_2: hex(0xD4C1A3),
        },
        (Ambient::Aurora, Theme::Dark) => Palette {
            bg: hex(0x071018),
            surface: hexa(0x0E1A24, 224),
            surface_2: hex(0x162735),
            mat_bg: hex(0x0B1620),
            border: hex(0x223C4D),
            ink: hex(0xEEF6F8),
            ink_muted: hex(0x96B4C2),
            accent: hex(0x127860),
            accent_hover: hex(0x0E614E),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0x5CE0BA),
            accent_soft: hexa(0x2EE6A6, 38),
            ok,
            warn,
            danger,
            accent_2: hex(0x79B8FF),
        },
        (Ambient::Aurora, Theme::Light) => Palette {
            bg: hex(0xEAF3F5),
            surface: hexa(0xFAFDFE, 230),
            surface_2: hex(0xDCEBF0),
            mat_bg: hex(0xE3EFF3),
            border: hex(0xB5CED8),
            ink: hex(0x102029),
            ink_muted: hex(0x445F6C),
            accent: hex(0x106E58),
            accent_hover: hex(0x0C5846),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0x0C5746),
            accent_soft: hexa(0x106E58, 31),
            ok,
            warn,
            danger,
            accent_2: hex(0x3B6FD4),
        },
        (Ambient::Film, Theme::Dark) => Palette {
            bg: hex(0x110F0E),
            surface: hex(0x1A1715),
            surface_2: hex(0x25201D),
            mat_bg: hex(0x161311),
            border: hex(0x3B342E),
            ink: hex(0xF5F0E8),
            ink_muted: hex(0xB2A79B),
            accent: hex(0xB54322),
            accent_hover: hex(0x99361A),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0xF2A06B),
            accent_soft: hexa(0xDA6C38, 43),
            ok,
            warn,
            danger,
            accent_2: hex(0xD4A24E),
        },
        (Ambient::Film, Theme::Light) => Palette {
            bg: hex(0xF2EDE3),
            surface: hex(0xFCF9F2),
            surface_2: hex(0xE5DDD0),
            mat_bg: hex(0xEBE4D7),
            border: hex(0xC7BCAE),
            ink: hex(0x1C1815),
            ink_muted: hex(0x5B5248),
            accent: hex(0xA1381A),
            accent_hover: hex(0x862D14),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0x8C2D12),
            accent_soft: hexa(0xA1381A, 31),
            ok,
            warn,
            danger,
            accent_2: hex(0x8F651A),
        },
        (Ambient::Handheld, Theme::Dark) => Palette {
            bg: hex(0x12141B),
            surface: hex(0x1B1E28),
            surface_2: hex(0x262A38),
            mat_bg: hex(0x161922),
            border: hex(0x383E52),
            ink: hex(0xF2F4F8),
            ink_muted: hex(0x9FA8BC),
            accent: hex(0x544CC4),
            accent_hover: hex(0x443DA8),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0xA5A1FF),
            accent_soft: hexa(0x6E66F0, 46),
            ok,
            warn,
            danger,
            accent_2: hex(0xD14D72),
        },
        (Ambient::Handheld, Theme::Light) => Palette {
            bg: hex(0xE8E5DC),
            surface: hex(0xF7F5EF),
            surface_2: hex(0xDAD6CB),
            mat_bg: hex(0xE1DDD2),
            border: hex(0xB3AEA1),
            ink: hex(0x181A22),
            ink_muted: hex(0x515562),
            accent: hex(0x4840B0),
            accent_hover: hex(0x3A3394),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0x3B3499),
            accent_soft: hexa(0x4840B0, 31),
            ok,
            warn,
            danger,
            accent_2: hex(0xB0365A),
        },
        (Ambient::Sumi, Theme::Dark) => Palette {
            bg: hex(0x0F0F10),
            surface: hex(0x181716),
            surface_2: hex(0x232120),
            mat_bg: hex(0x141312),
            border: hex(0x363330),
            ink: hex(0xF2EDE4),
            ink_muted: hex(0xA8A095),
            accent: hex(0xB83528),
            accent_hover: hex(0x9B2B20),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0xF08E80),
            accent_soft: hexa(0xC43E30, 43),
            ok,
            warn,
            danger,
            accent_2: hex(0xC8B99B),
        },
        (Ambient::Sumi, Theme::Light) => Palette {
            bg: hex(0xF4EFE6),
            surface: hex(0xFAF7F0),
            surface_2: hex(0xEAE3D5),
            mat_bg: hex(0xEFE8DA),
            border: hex(0xC9C0B0),
            ink: hex(0x1A1816),
            ink_muted: hex(0x5C554C),
            accent: hex(0xAF2E22),
            accent_hover: hex(0x91241A),
            accent_ink: hex(0xFFFFFF),
            accent_text: hex(0x98251A),
            accent_soft: hexa(0xAF2E22, 31),
            ok,
            warn,
            danger,
            accent_2: hex(0x3A352F),
        },
    }
}

#[derive(Clone, Copy)]
struct AtmoPrefs {
    ambient: Ambient,
    theme: Theme,
    intensity: f32,
    static_mode: bool,
}

impl Default for AtmoPrefs {
    fn default() -> Self {
        Self {
            ambient: Ambient::Standard,
            theme: Theme::Dark,
            intensity: 1.0,
            static_mode: false,
        }
    }
}

fn prefs_id() -> egui::Id {
    egui::Id::unique("u7-atmosphere-prefs")
}

fn reduced_id() -> egui::Id {
    egui::Id::unique("u7-reduced-motion")
}

fn load_prefs(ctx: &egui::Context) -> AtmoPrefs {
    ctx.data(|data| data.get_temp::<AtmoPrefs>(prefs_id()))
        .unwrap_or_default()
}

fn save_prefs(ctx: &egui::Context, prefs: AtmoPrefs) {
    ctx.data_mut(|data| {
        data.insert_temp(prefs_id(), prefs);
    });
}

#[allow(dead_code)]
pub fn current_theme(ctx: &egui::Context) -> Theme {
    load_prefs(ctx).theme
}

#[allow(dead_code)]
pub fn current_ambient(ctx: &egui::Context) -> Ambient {
    load_prefs(ctx).ambient
}

pub fn current_palette(ctx: &egui::Context) -> Palette {
    let prefs = load_prefs(ctx);
    palette(prefs.ambient, prefs.theme)
}

pub fn is_reduced_motion(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(reduced_id()))
        .unwrap_or(false)
}

#[allow(dead_code)]
pub fn set_theme(ctx: &egui::Context, theme: Theme) {
    let mut prefs = load_prefs(ctx);
    prefs.theme = theme;
    save_prefs(ctx, prefs);
}

#[allow(dead_code)]
pub fn set_ambient(ctx: &egui::Context, ambient: Ambient) {
    let mut prefs = load_prefs(ctx);
    prefs.ambient = ambient;
    save_prefs(ctx, prefs);
}

pub fn paint(ui: &egui::Ui) {
    let ctx = ui.ctx().clone();
    let prefs = load_prefs(&ctx);
    let reduced = is_reduced_motion(&ctx);
    let rect = ui.max_rect();
    let painter = ui.painter();
    let now = ctx.input(|input| input.time);
    let light = prefs.theme.is_light();

    if prefs.intensity <= 0.0 {
        return;
    }

    let duration = prefs.ambient.cycle_duration();
    let moving = !prefs.static_mode && !reduced && duration > 0.0;
    if moving {
        ctx.request_repaint_after(Duration::from_millis(33));
    }

    let p = phase(now, duration, moving);
    let intensity = prefs.intensity.clamp(0.0, 1.0);

    match prefs.ambient {
        Ambient::Standard => standard(painter, rect, intensity, light),
        Ambient::RetroTv => retro_tv(painter, rect, p, intensity, light),
        Ambient::Solarpunk => solarpunk(painter, rect, p, intensity, light),
        Ambient::Cyberpunk => cyberpunk(painter, rect, p, intensity, light),
        Ambient::Anime => anime(painter, rect, p, intensity, light),
        Ambient::Vaporwave => vaporwave(painter, rect, p, intensity, light),
        Ambient::Phosphor => phosphor(painter, rect, p, intensity, light),
        Ambient::GoldenHour => golden_hour(painter, rect, p, intensity, light),
        Ambient::Blueprint => blueprint(painter, rect, p, intensity, light),
        Ambient::Paper => paper(painter, rect, intensity, light),
        Ambient::Aurora => aurora(painter, rect, p, intensity, light),
        Ambient::Film => film(painter, rect, p, intensity, light),
        Ambient::Handheld => handheld(painter, rect, p, intensity, light),
        Ambient::Sumi => sumi(painter, rect, p, intensity, light),
    }
}

pub fn settings(ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let mut prefs = load_prefs(&ctx);
    let mut reduced = is_reduced_motion(&ctx);

    ui.horizontal(|ui| {
        ui.label("Tema");
        ui.selectable_value(&mut prefs.theme, Theme::Dark, Theme::Dark.label());
        ui.selectable_value(&mut prefs.theme, Theme::Light, Theme::Light.label());
    });

    ui.horizontal(|ui| {
        ui.label("Ambiente");
        egui::ComboBox::from_id_salt("u7-atmo-choice")
            .selected_text(prefs.ambient.label())
            .width(150.0)
            .show_ui(ui, |ui| {
                for ambient in Ambient::ALL {
                    ui.selectable_value(&mut prefs.ambient, ambient, ambient.label());
                }
            });
    });

    ui.horizontal(|ui| {
        ui.label("Intensidad");
        ui.add(
            egui::Slider::new(&mut prefs.intensity, 0.0..=1.0)
                .show_value(true)
                .fixed_decimals(2),
        );
    });

    ui.horizontal(|ui| {
        ui.checkbox(&mut prefs.static_mode, "Estático");
        ui.checkbox(&mut reduced, "Reducir movimiento");
    });

    prefs.intensity = prefs.intensity.clamp(0.0, 1.0);
    save_prefs(&ctx, prefs);
    ctx.data_mut(|data| {
        data.insert_temp(reduced_id(), reduced);
    });
}

fn phase(time: f64, duration: f64, moving: bool) -> f32 {
    if !moving || duration <= 0.0 {
        0.0
    } else {
        1.0 - ((time / duration).rem_euclid(2.0) - 1.0).abs() as f32
    }
}

fn wave(p: f32) -> f32 {
    // CSS ease-in-out = cubic-bezier(.42,0,.58,1).
    if p <= 0. || p >= 1. {
        return p.clamp(0., 1.);
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..16 {
        let t = (lo + hi) * 0.5;
        let x = t * (1.26 + t * (-0.78 + 0.52 * t));
        if x < p {
            lo = t;
        } else {
            hi = t;
        }
    }
    let t = (lo + hi) * 0.5;
    t * t * (3. - 2. * t)
}

fn rgba(color: [u8; 3], alpha: f32, intensity: f32) -> Color32 {
    let a = (alpha.clamp(0.0, 1.0) * intensity.clamp(0.0, 1.0) * 255.0) as u8;
    Color32::from_rgba_unmultiplied(color[0], color[1], color[2], a)
}

fn gradient(painter: &egui::Painter, rect: Rect, colors: [Color32; 4]) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), colors[0]);
    mesh.colored_vertex(rect.right_top(), colors[1]);
    mesh.colored_vertex(rect.right_bottom(), colors[2]);
    mesh.colored_vertex(rect.left_bottom(), colors[3]);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

fn radial_glow(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    rgb: [u8; 3],
    alpha: f32,
    intensity: f32,
) {
    let segments = 32;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, rgba(rgb, alpha, intensity));
    let edge = rgba(rgb, 0.0, intensity);
    for i in 0..=segments {
        let angle = (i as f32 / segments as f32) * std::f32::consts::TAU;
        let (s, c) = angle.sin_cos();
        mesh.colored_vertex(Pos2::new(center.x + c * radius, center.y + s * radius), edge);
    }
    for i in 1..=segments as u32 {
        mesh.add_triangle(0, i, i + 1);
    }
    painter.add(Shape::mesh(mesh));
}

/// Cinta de altura constante triangulada por tramos: sus bordes ondulados forman
/// un polígono cóncavo que un abanico de triángulos rellenaría con solapes.
fn ribbon(top: &[Pos2], height: f32, color: Color32) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    for point in top {
        mesh.colored_vertex(*point, color);
        mesh.colored_vertex(Pos2::new(point.x, point.y + height), color);
    }
    for step in 1..top.len() as u32 {
        let i = step * 2;
        mesh.add_triangle(i - 2, i - 1, i);
        mesh.add_triangle(i - 1, i + 1, i);
    }
    mesh
}

fn standard(painter: &egui::Painter, rect: Rect, intensity: f32, light: bool) {
    let alpha_scale = if light { 0.45 } else { 1.0 };
    let max_dim = rect.width().max(rect.height());
    radial_glow(
        painter,
        Pos2::new(
            rect.left() + rect.width() * 0.08,
            rect.top() - rect.height() * 0.08,
        ),
        max_dim * 0.46,
        [201, 71, 24],
        0.022 * alpha_scale,
        intensity,
    );
    radial_glow(
        painter,
        Pos2::new(rect.right(), rect.top()),
        max_dim * 0.38,
        [86, 128, 210],
        0.016 * alpha_scale,
        intensity,
    );
}

fn retro_tv(painter: &egui::Painter, rect: Rect, phase: f32, intensity: f32, light: bool) {
    let scale = if light { intensity * 0.20 } else { intensity };
    if light {
        gradient(
            painter,
            rect,
            [
                rgba([237, 242, 247], 1.0, intensity),
                rgba([210, 226, 244], 0.9, intensity),
                rgba([235, 216, 232], 0.8, intensity),
                rgba([237, 242, 247], 1.0, intensity),
            ],
        );
    } else {
        gradient(
            painter,
            rect,
            [
                rgba([4, 6, 10], 1.0, scale),
                rgba([22, 104, 204], 0.7, scale),
                rgba([155, 40, 104], 0.7, scale),
                rgba([4, 6, 10], 1.0, scale),
            ],
        );
    }

    let drift = (wave(phase) - 0.5) * rect.height() * 0.025;
    for (index, color) in [
        [41, 203, 245],
        [22, 96, 200],
        [126, 35, 120],
        [176, 58, 118],
    ]
    .into_iter()
    .enumerate()
    {
        let y = rect.top() + rect.height() * (0.13 + index as f32 * 0.22) + drift;
        let amplitude = rect.height() * (0.025 + index as f32 * 0.006);
        let points = (0..=12)
            .map(|step| {
                let x = rect.left() - 24.0 + rect.width() * step as f32 / 12.0;
                let yy = y + (step as f32 * 0.85 + phase * 6.0).sin() * amplitude;
                Pos2::new(x, yy)
            })
            .collect::<Vec<_>>();
        painter.add(Shape::mesh(ribbon(
            &points,
            rect.height() * 0.09,
            rgba(color, 0.42, scale),
        )));
    }

    let spacing = 5.0;
    let dot_color = if light { [20, 102, 150] } else { [124, 232, 255] };
    let dot = rgba(dot_color, if light { 0.14 } else { 0.22 }, intensity);
    let mut y = rect.top() + 2.0;
    while y < rect.bottom() {
        let mut x = rect.left() + 2.0;
        while x < rect.right() {
            painter.circle_filled(Pos2::new(x, y), 0.7, dot);
            x += spacing;
        }
        y += spacing;
    }
}

fn solarpunk(painter: &egui::Painter, rect: Rect, phase: f32, intensity: f32, light: bool) {
    if light {
        gradient(
            painter,
            rect,
            [
                rgba([244, 242, 229], 1.0, intensity),
                rgba([238, 236, 221], 1.0, intensity),
                rgba([220, 231, 208], 1.0, intensity),
                rgba([232, 238, 218], 1.0, intensity),
            ],
        );
    } else {
        gradient(
            painter,
            rect,
            [
                rgba([18, 26, 20], 1.0, intensity),
                rgba([28, 42, 30], 0.96, intensity),
                rgba([36, 52, 34], 0.92, intensity),
                rgba([14, 22, 16], 1.0, intensity),
            ],
        );
    }

    let sway = (wave(phase) - 0.5) * rect.width() * 0.025;
    painter.circle_filled(
        Pos2::new(
            rect.left() + rect.width() * 0.88 + sway,
            rect.top() - rect.height() * 0.06,
        ),
        rect.width().max(rect.height()) * 0.36,
        rgba(
            [255, 213, 120],
            if light { 0.45 } else { 0.16 },
            intensity,
        ),
    );
    painter.circle_filled(
        Pos2::new(
            rect.left() + rect.width() * 0.04,
            rect.bottom() + rect.height() * 0.04,
        ),
        rect.width().max(rect.height()) * 0.34,
        rgba(
            [70, 130, 90],
            if light { 0.20 } else { 0.18 },
            intensity,
        ),
    );
    let rib_color = if light { [47, 107, 69] } else { [103, 176, 127] };
    let rib = Stroke::new(1.0, rgba(rib_color, 0.10, intensity));
    for i in 0..6 {
        let offset = i as f32 * rect.width() * 0.18;
        painter.line_segment(
            [
                Pos2::new(rect.left() + offset, rect.bottom()),
                Pos2::new(rect.left() + offset + rect.height() * 0.32, rect.top()),
            ],
            rib,
        );
    }
}

fn cyberpunk(painter: &egui::Painter, rect: Rect, phase: f32, intensity: f32, light: bool) {
    if light {
        gradient(
            painter,
            rect,
            [
                rgba([242, 239, 250], 1.0, intensity),
                rgba([234, 224, 248], 1.0, intensity),
                rgba([220, 242, 248], 1.0, intensity),
                rgba([242, 239, 250], 1.0, intensity),
            ],
        );
    } else {
        gradient(
            painter,
            rect,
            [
                rgba([6, 6, 14], 1.0, intensity),
                rgba([8, 8, 18], 1.0, intensity),
                rgba([12, 11, 27], 1.0, intensity),
                rgba([6, 6, 14], 1.0, intensity),
            ],
        );
    }

    let shift = (wave(phase) - 0.5) * rect.width() * 0.03;
    let glow_scale = if light { 0.14 } else { 0.22 };
    painter.circle_filled(
        Pos2::new(rect.left() + rect.width() * 0.05 + shift, rect.top()),
        rect.width().max(rect.height()) * 0.38,
        rgba([255, 46, 136], glow_scale, intensity),
    );
    painter.circle_filled(
        Pos2::new(
            rect.right() - rect.width() * 0.02 - shift,
            rect.top() + rect.height() * 0.05,
        ),
        rect.width().max(rect.height()) * 0.36,
        rgba([34, 230, 255], glow_scale * 0.85, intensity),
    );
    let accent_line = Stroke::new(
        1.0,
        rgba(
            if light { [204, 27, 104] } else { [34, 230, 255] },
            0.09,
            intensity,
        ),
    );
    for i in 1..6 {
        let y = rect.bottom() - i as f32 * 24.0;
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            accent_line,
        );
    }
}

fn anime(painter: &egui::Painter, rect: Rect, phase: f32, intensity: f32, light: bool) {
    if light {
        gradient(
            painter,
            rect,
            [
                rgba([255, 249, 245], 1.0, intensity),
                rgba([255, 240, 246], 1.0, intensity),
                rgba([244, 248, 255], 1.0, intensity),
                rgba([255, 246, 241], 1.0, intensity),
            ],
        );
    } else {
        gradient(
            painter,
            rect,
            [
                rgba([24, 21, 34], 1.0, intensity),
                rgba([42, 26, 48], 1.0, intensity),
                rgba([26, 32, 54], 1.0, intensity),
                rgba([22, 19, 32], 1.0, intensity),
            ],
        );
    }

    let drift = (wave(phase) - 0.5) * rect.width() * 0.02;
    painter.circle_filled(
        Pos2::new(
            rect.left() + rect.width() * 0.84 + drift,
            rect.top() - rect.height() * 0.05,
        ),
        rect.width().max(rect.height()) * 0.42,
        rgba(
            [255, 150, 190],
            if light { 0.34 } else { 0.14 },
            intensity,
        ),
    );

    let dot_rgb = if light { [20, 21, 28] } else { [255, 142, 178] };
    let dot = rgba(dot_rgb, if light { 0.11 } else { 0.08 }, intensity);
    let mut y = rect.top() + 6.0;
    while y < rect.bottom() {
        let mut x = rect.left() + 6.0;
        while x < rect.right() {
            painter.circle_filled(Pos2::new(x, y), 1.0, dot);
            x += 12.0;
        }
        y += 12.0;
    }
}

fn vaporwave(painter: &egui::Painter, rect: Rect, phase: f32, intensity: f32, light: bool) {
    if light {
        gradient(
            painter,
            rect,
            [
                rgba([246, 238, 250], 1.0, intensity),
                rgba([242, 224, 246], 0.96, intensity),
                rgba([224, 240, 250], 1.0, intensity),
                rgba([246, 238, 250], 1.0, intensity),
            ],
        );
    } else {
        gradient(
            painter,
            rect,
            [
                rgba([27, 10, 51], 1.0, intensity),
                rgba([42, 17, 80], 0.96, intensity),
                rgba([18, 5, 31], 1.0, intensity),
                rgba([12, 6, 28], 1.0, intensity),
            ],
        );
    }

    let drift = -wave(phase) * 18.0;
    let sun = Pos2::new(
        rect.left() + rect.width() * 0.68 + drift,
        rect.top() + rect.height() * 0.25 + wave(phase) * 14.0,
    );
    painter.circle_filled(
        sun,
        rect.width().min(rect.height()) * 0.21,
        rgba(
            [255, 198, 92],
            if light { 0.36 } else { 0.50 },
            intensity,
        ),
    );
    for i in 0..5 {
        let y = sun.y - 18.0 + i as f32 * 9.0;
        painter.line_segment(
            [Pos2::new(sun.x - 80.0, y), Pos2::new(sun.x + 80.0, y)],
            Stroke::new(
                3.0,
                rgba([185, 103, 255], if light { 0.22 } else { 0.34 }, intensity),
            ),
        );
    }

    let horizon = rect.top() + rect.height() * 0.62;
    let pink = if light { [194, 48, 144] } else { [255, 113, 206] };
    let cyan = if light { [6, 124, 158] } else { [1, 205, 254] };
    for i in 0..13 {
        let y = horizon + (i as f32).powf(1.45) * 5.0;
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(1.0, rgba(pink, if light { 0.14 } else { 0.22 }, intensity)),
        );
    }
    for i in -12..=12 {
        let x = rect.center().x + i as f32 * 54.0;
        painter.line_segment(
            [
                Pos2::new(rect.center().x, horizon),
                Pos2::new(x, rect.bottom()),
            ],
            Stroke::new(1.0, rgba(cyan, if light { 0.12 } else { 0.20 }, intensity)),
        );
    }
}

fn phosphor(painter: &egui::Painter, rect: Rect, phase: f32, intensity: f32, light: bool) {
    if light {
        gradient(
            painter,
            rect,
            [
                rgba([230, 244, 234], 1.0, intensity),
                rgba([220, 240, 226], 1.0, intensity),
                rgba([208, 232, 216], 1.0, intensity),
                rgba([230, 244, 234], 1.0, intensity),
            ],
        );
    } else {
        gradient(
            painter,
            rect,
            [
                rgba([4, 16, 10], 1.0, intensity),
                rgba([7, 23, 16], 1.0, intensity),
                rgba([4, 16, 10], 1.0, intensity),
                rgba([3, 12, 8], 1.0, intensity),
            ],
        );
    }

    let pulse = 0.85 + wave(phase) * 0.3;
    let bloom_rgb = if light { [21, 122, 66] } else { [70, 240, 138] };
    painter.circle_filled(
        Pos2::new(rect.center().x, rect.top() + rect.height() * 0.18),
        rect.width().max(rect.height()) * 0.44,
        rgba(
            bloom_rgb,
            if light { 0.08 } else { 0.12 } * pulse,
            intensity,
        ),
    );
    let line_rgb = if light { [16, 97, 52] } else { [70, 240, 138] };
    let scan = Stroke::new(
        0.5,
        rgba(line_rgb, if light { 0.045 } else { 0.05 }, intensity),
    );
    let mut y = rect.top();
    while y < rect.bottom() {
        painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], scan);
        y += 4.0;
    }
}

fn golden_hour(painter: &egui::Painter, rect: Rect, phase: f32, intensity: f32, light: bool) {
    if light {
        gradient(
            painter,
            rect,
            [
                rgba([246, 239, 226], 1.0, intensity),
                rgba([242, 226, 198], 1.0, intensity),
                rgba([234, 218, 192], 1.0, intensity),
                rgba([246, 239, 226], 1.0, intensity),
            ],
        );
    } else {
        gradient(
            painter,
            rect,
            [
                rgba([23, 18, 14], 1.0, intensity),
                rgba([38, 28, 18], 1.0, intensity),
                rgba([28, 22, 16], 1.0, intensity),
                rgba([20, 15, 11], 1.0, intensity),
            ],
        );
    }

    let drift = (wave(phase) - 0.5) * rect.width() * 0.02;
    painter.circle_filled(
        Pos2::new(
            rect.left() + rect.width() * 0.82 + drift,
            rect.top() - rect.height() * 0.04,
        ),
        rect.width().max(rect.height()) * 0.44,
        rgba(
            [255, 200, 110],
            if light { 0.24 } else { 0.26 },
            intensity,
        ),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(
            8.0,
            rgba(
                if light { [130, 87, 15] } else { [0, 0, 0] },
                if light { 0.06 } else { 0.22 },
                intensity,
            ),
        ),
        StrokeKind::Inside,
    );
}

fn blueprint(painter: &egui::Painter, rect: Rect, phase: f32, intensity: f32, light: bool) {
    let bg_rgb = if light { [232, 241, 248] } else { [9, 34, 71] };
    painter.rect_filled(rect, CornerRadius::ZERO, rgba(bg_rgb, 1.0, intensity));

    let grid_rgb = if light { [16, 87, 128] } else { [130, 218, 255] };
    let grid_alpha = (if light { 0.12 } else { 0.10 }) + wave(phase) * 0.02;
    let stroke = Stroke::new(1.0, rgba(grid_rgb, grid_alpha, intensity));

    let step = 24.0;
    let mut x = rect.left();
    while x <= rect.right() {
        painter.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], stroke);
        x += step;
    }
    let mut y = rect.top();
    while y <= rect.bottom() {
        painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], stroke);
        y += step;
    }

    // Technical crop marks in corners.
    let mark = Stroke::new(1.5, rgba(grid_rgb, 0.34, intensity));
    let m = 18.0;
    let inset = 14.0;
    for (cx, cy, dx, dy) in [
        (rect.left() + inset, rect.top() + inset, m, m),
        (rect.right() - inset, rect.top() + inset, -m, m),
        (rect.left() + inset, rect.bottom() - inset, m, -m),
        (rect.right() - inset, rect.bottom() - inset, -m, -m),
    ] {
        painter.line_segment([Pos2::new(cx, cy), Pos2::new(cx + dx, cy)], mark);
        painter.line_segment([Pos2::new(cx, cy), Pos2::new(cx, cy + dy)], mark);
    }
}

fn paper(painter: &egui::Painter, rect: Rect, intensity: f32, light: bool) {
    let bg_rgb = if light { [239, 229, 210] } else { [25, 21, 18] };
    painter.rect_filled(rect, CornerRadius::ZERO, rgba(bg_rgb, 1.0, intensity));

    let dot_rgb = if light { [55, 36, 19] } else { [212, 193, 163] };
    let dot = rgba(dot_rgb, if light { 0.13 } else { 0.08 }, intensity);
    let spacing = 5.0;
    let mut y = rect.top() + 2.0;
    while y < rect.bottom() {
        let mut x = rect.left() + 2.0;
        while x < rect.right() {
            painter.circle_filled(Pos2::new(x, y), 0.75, dot);
            x += spacing;
        }
        y += spacing;
    }
}

fn aurora(painter: &egui::Painter, rect: Rect, phase: f32, intensity: f32, light: bool) {
    if light {
        gradient(
            painter,
            rect,
            [
                rgba([234, 243, 245], 1.0, intensity),
                rgba([220, 235, 240], 0.95, intensity),
                rgba([227, 239, 243], 0.90, intensity),
                rgba([234, 243, 245], 1.0, intensity),
            ],
        );
    } else {
        gradient(
            painter,
            rect,
            [
                rgba([7, 16, 24], 1.0, intensity),
                rgba([11, 38, 42], 0.95, intensity),
                rgba([19, 50, 54], 0.85, intensity),
                rgba([5, 15, 23], 1.0, intensity),
            ],
        );
    }

    let sway = (wave(phase) - 0.5) * rect.width() * 0.04;
    let bands = if light {
        [
            (0.18, [16, 185, 129]),
            (0.42, [59, 130, 246]),
            (0.66, [124, 58, 237]),
            (0.86, [16, 185, 129]),
        ]
    } else {
        [
            (0.18, [46, 230, 166]),
            (0.42, [56, 189, 248]),
            (0.66, [139, 92, 246]),
            (0.86, [46, 230, 166]),
        ]
    };
    for (i, (x, color)) in bands.into_iter().enumerate() {
        let center = Pos2::new(
            rect.left() + rect.width() * x + sway,
            rect.top() + rect.height() * (0.16 + i as f32 * 0.08),
        );
        painter.circle_filled(
            center,
            rect.width() * (0.28 - i as f32 * 0.025),
            rgba(color, if light { 0.14 } else { 0.12 }, intensity),
        );
    }

    let stripe = rgba(
        if light { [16, 32, 41] } else { [180, 255, 235] },
        if light { 0.04 } else { 0.08 },
        intensity,
    );
    for i in 0..8 {
        let x = rect.left() + rect.width() * i as f32 / 7.0;
        painter.line_segment(
            [
                Pos2::new(x, rect.top()),
                Pos2::new(x + rect.width() * 0.18, rect.bottom()),
            ],
            Stroke::new(2.0, stripe),
        );
    }

    let dot_rgb = if light { [16, 32, 41] } else { [238, 246, 248] };
    let dot_alpha = if light { 0.06 } else { 0.10 };
    for y in (rect.top() as i32..rect.bottom() as i32).step_by(16) {
        for x in (rect.left() as i32..rect.right() as i32).step_by(16) {
            painter.circle_filled(
                Pos2::new(x as f32, y as f32),
                0.7,
                rgba(dot_rgb, dot_alpha, intensity),
            );
        }
    }
}

fn film(painter: &egui::Painter, rect: Rect, phase: f32, intensity: f32, light: bool) {
    if light {
        gradient(
            painter,
            rect,
            [
                rgba([242, 237, 227], 1.0, intensity),
                rgba([235, 228, 215], 1.0, intensity),
                rgba([229, 221, 208], 0.92, intensity),
                rgba([242, 237, 227], 1.0, intensity),
            ],
        );
    } else {
        gradient(
            painter,
            rect,
            [
                rgba([17, 15, 14], 1.0, intensity),
                rgba([44, 31, 24], 1.0, intensity),
                rgba([95, 45, 27], 0.8, intensity),
                rgba([16, 13, 11], 1.0, intensity),
            ],
        );
    }

    let drift = (wave(phase) - 0.5) * rect.width() * 0.012;
    painter.circle_filled(
        Pos2::new(
            rect.left() + rect.width() * 0.2 + drift,
            rect.top() + rect.height() * 0.1,
        ),
        rect.width() * 0.32,
        rgba(
            if light { [161, 56, 26] } else { [212, 162, 78] },
            if light { 0.08 } else { 0.12 },
            intensity,
        ),
    );

    let vignette = rgba(
        if light { [80, 62, 42] } else { [0, 0, 0] },
        if light { 0.10 } else { 0.18 },
        intensity,
    );
    painter.rect_stroke(
        rect.shrink(12.0),
        CornerRadius::ZERO,
        Stroke::new(rect.width().min(3.0), vignette),
        StrokeKind::Inside,
    );

    let hole_color = rgba(
        if light { [28, 24, 21] } else { [245, 240, 232] },
        if light { 0.08 } else { 0.15 },
        intensity,
    );
    for side in [rect.left() + 10.0, rect.right() - 10.0] {
        let mut y = rect.top() + 12.0;
        while y < rect.bottom() - 8.0 {
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(side, y), Vec2::new(6.0, 9.0)),
                CornerRadius::same(1),
                hole_color,
            );
            y += 34.0;
        }
    }

    let grain_rgb = if light { [28, 24, 21] } else { [245, 240, 232] };
    for i in 0..110 {
        let x = rect.left() + ((i * 73) % 997) as f32 / 997.0 * rect.width();
        let y = rect.top() + ((i * 47) % 991) as f32 / 991.0 * rect.height();
        painter.circle_filled(
            Pos2::new(x, y),
            0.5,
            rgba(grain_rgb, if light { 0.05 } else { 0.08 }, intensity),
        );
    }
}

fn handheld(painter: &egui::Painter, rect: Rect, phase: f32, intensity: f32, light: bool) {
    if light {
        gradient(
            painter,
            rect,
            [
                rgba([232, 229, 220], 1.0, intensity),
                rgba([225, 221, 210], 1.0, intensity),
                rgba([218, 214, 203], 0.90, intensity),
                rgba([232, 229, 220], 1.0, intensity),
            ],
        );
    } else {
        gradient(
            painter,
            rect,
            [
                rgba([18, 20, 27], 1.0, intensity),
                rgba([38, 42, 56], 1.0, intensity),
                rgba([84, 76, 196], 0.38, intensity),
                rgba([20, 18, 29], 1.0, intensity),
            ],
        );
    }

    let sheen = (wave(phase) - 0.5) * rect.width() * 0.03;
    painter.add(Shape::convex_polygon(
        vec![
            Pos2::new(rect.left() + sheen, rect.top()),
            Pos2::new(rect.left() + rect.width() * 0.42 + sheen, rect.top()),
            Pos2::new(rect.left() + rect.width() * 0.72 + sheen, rect.bottom()),
            Pos2::new(rect.left() + rect.width() * 0.22 + sheen, rect.bottom()),
        ],
        rgba(
            if light { [72, 64, 176] } else { [165, 161, 255] },
            if light { 0.05 } else { 0.07 },
            intensity,
        ),
        Stroke::NONE,
    ));

    let scan_rgb = if light { [24, 26, 34] } else { [255, 255, 255] };
    for y in (rect.top() as i32..rect.bottom() as i32).step_by(4) {
        painter.line_segment(
            [
                Pos2::new(rect.left(), y as f32),
                Pos2::new(rect.right(), y as f32),
            ],
            Stroke::new(0.5, rgba(scan_rgb, 0.035, intensity)),
        );
    }

    let speaker_rgb = if light { [24, 26, 34] } else { [165, 161, 255] };
    let origin = Pos2::new(rect.right() - 54.0, rect.bottom() - 48.0);
    for row in 0..4 {
        for column in 0..7 {
            painter.circle_filled(
                origin + Vec2::new(column as f32 * 8.0, row as f32 * 8.0),
                1.5,
                rgba(speaker_rgb, if light { 0.14 } else { 0.18 }, intensity),
            );
        }
    }
}

fn sumi(painter: &egui::Painter, rect: Rect, phase: f32, intensity: f32, light: bool) {
    if light {
        gradient(
            painter,
            rect,
            [
                rgba([244, 239, 230], 1.0, intensity),
                rgba([239, 232, 218], 0.96, intensity),
                rgba([234, 227, 213], 0.98, intensity),
                rgba([244, 239, 230], 1.0, intensity),
            ],
        );
    } else {
        gradient(
            painter,
            rect,
            [
                rgba([15, 15, 16], 1.0, intensity),
                rgba([35, 33, 31], 0.92, intensity),
                rgba([24, 22, 20], 0.96, intensity),
                rgba([12, 12, 13], 1.0, intensity),
            ],
        );
    }

    let drift = (wave(phase) - 0.5) * rect.width() * 0.012;
    painter.circle_filled(
        Pos2::new(
            rect.left() + rect.width() * 0.18 + drift,
            rect.bottom() - rect.height() * 0.18,
        ),
        rect.width() * 0.34,
        rgba(
            if light { [58, 53, 47] } else { [200, 185, 155] },
            if light { 0.06 } else { 0.08 },
            intensity,
        ),
    );
    painter.circle_filled(
        Pos2::new(
            rect.right() - rect.width() * 0.18,
            rect.top() + rect.height() * 0.14,
        ),
        rect.width() * 0.25,
        rgba(
            if light { [175, 46, 34] } else { [184, 53, 40] },
            if light { 0.06 } else { 0.08 },
            intensity,
        ),
    );

    painter.rect_stroke(
        rect.shrink(12.0),
        CornerRadius::ZERO,
        Stroke::new(
            1.0,
            rgba(
                if light { [26, 24, 22] } else { [200, 185, 155] },
                if light { 0.09 } else { 0.14 },
                intensity,
            ),
        ),
        StrokeKind::Inside,
    );

    let seal = Pos2::new(rect.right() - 72.0, rect.top() + 64.0);
    painter.circle_filled(
        seal,
        18.0,
        rgba(
            if light { [175, 46, 34] } else { [194, 59, 43] },
            0.82,
            intensity,
        ),
    );
    painter.line_segment(
        [seal + Vec2::new(-9.0, -8.0), seal + Vec2::new(9.0, 8.0)],
        Stroke::new(2.0, rgba([255, 224, 190], 0.55, intensity)),
    );
    painter.line_segment(
        [seal + Vec2::new(8.0, -9.0), seal + Vec2::new(-8.0, 9.0)],
        Stroke::new(2.0, rgba([255, 224, 190], 0.55, intensity)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_fourteen_atmospheres_are_defined() {
        assert_eq!(Ambient::ALL.len(), 14);
        let mut ids = std::collections::HashSet::new();
        for ambient in Ambient::ALL {
            assert!(ids.insert(ambient.id()));
            assert!(!ambient.label().is_empty());
        }
    }

    #[test]
    fn light_and_dark_palettes_differ_for_every_atmosphere() {
        for ambient in Ambient::ALL {
            let dark = palette(ambient, Theme::Dark);
            let light = palette(ambient, Theme::Light);
            assert_ne!(dark.bg, light.bg, "{ambient:?} bg must adapt to theme");
            assert_ne!(dark.ink, light.ink, "{ambient:?} ink must adapt to theme");
        }
    }

    #[test]
    fn static_phase_is_zero() {
        assert_eq!(phase(13.0, 22.0, false), 0.0);
    }

    #[test]
    fn phase_wraps_to_unit_interval() {
        assert_eq!(phase(22., 22., true), 1.);
        assert_eq!(phase(44., 22., true), 0.);
        let value = phase(22.0 * 1.5, 22.0, true);
        assert!((value - 0.5).abs() < 0.001);
    }

    #[test]
    fn phase_handles_invalid_duration() {
        assert_eq!(phase(3.0, 0.0, true), 0.0);
    }

    #[test]
    fn wave_stays_bounded() {
        for i in 0..100 {
            let value = wave(i as f32 / 100.0);
            assert!((0.0..=1.0).contains(&value));
        }
    }

    #[test]
    fn retro_ribbons_cover_their_band_without_overlapping_triangles() {
        let ctx = egui::Context::default();
        set_ambient(&ctx, Ambient::RetroTv);
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 480.0))),
                ..Default::default()
            },
            |ui| paint(ui),
        );
        out.textures_delta.clear();
        let ribbons: Vec<_> = out
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Mesh(mesh) if mesh.vertices.len() == 26 => Some(mesh),
                _ => None,
            })
            .collect();
        assert_eq!(ribbons.len(), 4);
        for mesh in ribbons {
            let area: f32 = mesh
                .indices
                .chunks(3)
                .map(|t| {
                    let [a, b, c] = [t[0], t[1], t[2]].map(|i| mesh.vertices[i as usize].pos);
                    ((b - a).x * (c - a).y - (b - a).y * (c - a).x).abs() * 0.5
                })
                .sum();
            let width = mesh.vertices[24].pos.x - mesh.vertices[0].pos.x;
            let height = mesh.vertices[1].pos.y - mesh.vertices[0].pos.y;
            assert!((area - width * height).abs() < 1.0, "{area} != {width}×{height}");
        }
    }

    #[test]
    fn all_atmospheres_render_shapes_in_dark_and_light() {
        let ctx = egui::Context::default();
        for theme in Theme::ALL {
            for ambient in Ambient::ALL {
                set_theme(&ctx, theme);
                set_ambient(&ctx, ambient);
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 480.0))),
                        ..Default::default()
                    },
                    |ui| paint(ui),
                );
                out.textures_delta.clear();
                assert!(
                    !out.shapes.is_empty(),
                    "expected shapes for {ambient:?} / {theme:?}"
                );
            }
        }
    }
}
