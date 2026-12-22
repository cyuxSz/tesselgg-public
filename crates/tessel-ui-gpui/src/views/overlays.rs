#![forbid(unsafe_code)]

use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{prelude::FluentBuilder, *};

use crate::bridge::BackendCommand;
use crate::views::sofa::{self, SofaTarget};
use crate::state::{
    AppStores, AtmospherePreset, CardWidth, CollectionStyle, DockStyle, RETRO_LEVELS,
};
use crate::views::{
    artwork, color_alpha,
    theme::{ThemePalette, shape},
};

#[derive(Clone, Copy)]
struct OverlayPalette {
    surface: u32,
    border: u32,
    text: u32,
    muted: u32,
    accent: u32,
}

fn overlay_palette(dark_mode: bool) -> OverlayPalette {
    if dark_mode {
        OverlayPalette {
            surface: 0x171A20,
            border: 0x343A46,
            text: 0xF4F6FA,
            muted: 0x9AA3B2,
            accent: 0x78A9FF,
        }
    } else {
        OverlayPalette {
            surface: 0xF7F8FA,
            border: 0xD7DCE5,
            text: 0x20242C,
            muted: 0x667085,
            accent: 0x3B68C5,
        }
    }
}

#[derive(Clone)]
pub struct AtmosphereInfo {
    pub preset: AtmospherePreset,
    pub label: &'static str,
    pub swatches: (u32, u32),
}

pub fn all_atmospheres() -> [AtmosphereInfo; 14] {
    [
        AtmosphereInfo {
            preset: AtmospherePreset::Estandar,
            label: "Estándar",
            swatches: swatch_colors(AtmospherePreset::Estandar),
        },
        AtmosphereInfo {
            preset: AtmospherePreset::RetroTv,
            label: "Retro TV",
            swatches: swatch_colors(AtmospherePreset::RetroTv),
        },
        AtmosphereInfo {
            preset: AtmospherePreset::Solarpunk,
            label: "Solarpunk",
            swatches: swatch_colors(AtmospherePreset::Solarpunk),
        },
        AtmosphereInfo {
            preset: AtmospherePreset::Cyberpunk,
            label: "Cyberpunk",
            swatches: swatch_colors(AtmospherePreset::Cyberpunk),
        },
        AtmosphereInfo {
            preset: AtmospherePreset::Anime,
            label: "Anime",
            swatches: swatch_colors(AtmospherePreset::Anime),
        },
        AtmosphereInfo {
            preset: AtmospherePreset::Vaporwave,
            label: "Vaporwave",
            swatches: swatch_colors(AtmospherePreset::Vaporwave),
        },
        AtmosphereInfo {
            preset: AtmospherePreset::FosforoVerde,
            label: "Fósforo verde",
            swatches: swatch_colors(AtmospherePreset::FosforoVerde),
        },
        AtmosphereInfo {
            preset: AtmospherePreset::HoraDorada,
            label: "Hora dorada",
            swatches: swatch_colors(AtmospherePreset::HoraDorada),
        },
        AtmosphereInfo {
            preset: AtmospherePreset::PlanoTecnico,
            label: "Plano técnico",
            swatches: swatch_colors(AtmospherePreset::PlanoTecnico),
        },
        AtmosphereInfo {
            preset: AtmospherePreset::Serigrafia,
            label: "Serigrafía",
            swatches: swatch_colors(AtmospherePreset::Serigrafia),
        },
        AtmosphereInfo {
            preset: AtmospherePreset::AuroraBoreal,
            label: "Aurora boreal",
            swatches: swatch_colors(AtmospherePreset::AuroraBoreal),
        },
        AtmosphereInfo {
            preset: AtmospherePreset::Celuloide,
            label: "Celuloide",
            swatches: swatch_colors(AtmospherePreset::Celuloide),
        },
        AtmosphereInfo {
            preset: AtmospherePreset::ConsolaPortatil,
            label: "Consola portátil",
            swatches: swatch_colors(AtmospherePreset::ConsolaPortatil),
        },
        AtmosphereInfo {
            preset: AtmospherePreset::TintaJaponesa,
            label: "Tinta japonesa",
            swatches: swatch_colors(AtmospherePreset::TintaJaponesa),
        },
    ]
}

pub fn swatch_colors(preset: AtmospherePreset) -> (u32, u32) {
    match preset {
        AtmospherePreset::Estandar => (0x211C38, 0xD92C54),
        AtmospherePreset::RetroTv => (0x3E78C9, 0xD92C54),
        AtmospherePreset::Solarpunk => (0x487B64, 0xD5B56D),
        AtmospherePreset::Cyberpunk => (0x3C2B65, 0xD94F82),
        AtmospherePreset::Anime => (0x587DC8, 0xF3A6B8),
        AtmospherePreset::Vaporwave => (0x584A9B, 0xE58AC7),
        AtmospherePreset::FosforoVerde => (0x173B2A, 0x73D18A),
        AtmospherePreset::HoraDorada => (0x8B5E36, 0xE8C17B),
        AtmospherePreset::PlanoTecnico => (0x3D6482, 0xA8C4D8),
        AtmospherePreset::Serigrafia => (0xA14B42, 0xE4C66A),
        AtmospherePreset::AuroraBoreal => (0x245C66, 0x8ED2B5),
        AtmospherePreset::Celuloide => (0x4B3D3A, 0xC6A980),
        AtmospherePreset::ConsolaPortatil => (0x596B58, 0xD8D1A4),
        AtmospherePreset::TintaJaponesa => (0x282B32, 0xC5A989),
    }
}

pub fn effective_alpha(intensity_pct: u8) -> f32 {
    ((intensity_pct.min(100) as f32 / 100.0) * 0.35).min(0.35)
}

fn atmosphere_svg_layers(preset: &AtmospherePreset, dark_mode: bool) -> (String, Option<String>) {
    match preset {
        AtmospherePreset::Estandar => (
            r##"<defs>
  <radialGradient id="std-a" cx="8%" cy="0%" r="62%">
    <stop offset="0" stop-color="#d92c54" stop-opacity=".14"/>
    <stop offset="1" stop-color="#d92c54" stop-opacity="0"/>
  </radialGradient>
  <radialGradient id="std-b" cx="100%" cy="2%" r="54%">
    <stop offset="0" stop-color="#3e78c9" stop-opacity=".09"/>
    <stop offset="1" stop-color="#3e78c9" stop-opacity="0"/>
  </radialGradient>
</defs>
<rect width="960" height="640" fill="url(#std-a)"/>
<rect width="960" height="640" fill="url(#std-b)"/>"##
                .to_owned(),
            None,
        ),
        // Solo líneas, y van encima de todo: ver `render_retro_lines`.
        AtmospherePreset::RetroTv => (String::new(), None),
        AtmospherePreset::AuroraBoreal => {
            let (g1, g2, g3, dot_col) = if dark_mode {
                (
                    ("#2EE6A6", ".30"),
                    ("#38BDF8", ".26"),
                    ("#8B5CF6", ".19"),
                    ("#EEF6F8", ".10"),
                )
            } else {
                (
                    ("#10B981", ".20"),
                    ("#3B82F6", ".18"),
                    ("#7C3AED", ".11"),
                    ("#102029", ".06"),
                )
            };
            let primary = format!(
                r##"<defs>
  <radialGradient id="au-1" cx="22%" cy="14%" r="58%">
    <stop offset="0" stop-color="{}" stop-opacity="{}"/>
    <stop offset="1" stop-color="{}" stop-opacity="0"/>
  </radialGradient>
  <radialGradient id="au-2" cx="74%" cy="8%" r="52%">
    <stop offset="0" stop-color="{}" stop-opacity="{}"/>
    <stop offset="1" stop-color="{}" stop-opacity="0"/>
  </radialGradient>
  <radialGradient id="au-3" cx="52%" cy="22%" r="44%">
    <stop offset="0" stop-color="{}" stop-opacity="{}"/>
    <stop offset="1" stop-color="{}" stop-opacity="0"/>
  </radialGradient>
  <linearGradient id="au-curtain" x1="0" y1="0" x2="1" y2="1">
    <stop offset=".18" stop-color="#2EE6A6" stop-opacity="0"/>
    <stop offset=".38" stop-color="#2EE6A6" stop-opacity=".12"/>
    <stop offset=".56" stop-color="#38BDF8" stop-opacity=".10"/>
    <stop offset=".78" stop-color="#38BDF8" stop-opacity="0"/>
  </linearGradient>
</defs>
<rect width="960" height="640" fill="url(#au-1)"/>
<rect width="960" height="640" fill="url(#au-2)"/>
<rect width="960" height="640" fill="url(#au-3)"/>
<rect width="960" height="640" fill="url(#au-curtain)"/>"##,
                g1.0, g1.1, g1.0, g2.0, g2.1, g2.0, g3.0, g3.1, g3.0
            );
            let overlay = format!(
                r##"<defs>
  <pattern id="au-stars" width="16" height="16" patternUnits="userSpaceOnUse">
    <circle cx="8" cy="8" r="0.8" fill="{}" fill-opacity="{}"/>
  </pattern>
</defs>
<rect width="960" height="640" fill="url(#au-stars)" opacity=".55"/>"##,
                dot_col.0, dot_col.1
            );
            (primary, Some(overlay))
        }
        AtmospherePreset::Celuloide => {
            let (leak_col, leak_op, vig_col, vig_op, perf_col) = if dark_mode {
                ("#D4A24E", ".14", "#000000", ".42", "#F5F0E8")
            } else {
                ("#A1381A", ".09", "#503E2A", ".14", "#1C1815")
            };
            let primary = format!(
                r##"<defs>
  <radialGradient id="fm-leak" cx="18%" cy="8%" r="58%">
    <stop offset="0" stop-color="{leak_col}" stop-opacity="{leak_op}"/>
    <stop offset="1" stop-color="{leak_col}" stop-opacity="0"/>
  </radialGradient>
  <radialGradient id="fm-vig" cx="50%" cy="50%" r="72%">
    <stop offset=".54" stop-color="{vig_col}" stop-opacity="0"/>
    <stop offset="1" stop-color="{vig_col}" stop-opacity="{vig_op}"/>
  </radialGradient>
</defs>
<rect width="960" height="640" fill="url(#fm-leak)"/>
<rect width="960" height="640" fill="url(#fm-vig)"/>"##
            );
            let mut perf = String::new();
            for y in (10..640).step_by(34) {
                perf.push_str(&format!(
                    r#"<rect x="945" y="{y}" width="7" height="10" rx="1.5" fill="{perf_col}" fill-opacity=".10"/>"#
                ));
            }
            (primary, Some(perf))
        }
        AtmospherePreset::ConsolaPortatil => {
            let (dot_col, sheen_a, sheen_b, grille_col) = if dark_mode {
                ("#FFFFFF", "#A5A1FF", "#D14D72", "#A5A1FF")
            } else {
                ("#181A22", "#FFFFFF", "#4840B0", "#181A22")
            };
            let primary = format!(
                r##"<defs>
  <pattern id="hh-lcd" width="4" height="4" patternUnits="userSpaceOnUse">
    <circle cx="2" cy="2" r="0.7" fill="{dot_col}" fill-opacity=".06"/>
  </pattern>
  <linearGradient id="hh-sh" x1="0" y1="0" x2="1" y2="1">
    <stop offset="0" stop-color="{sheen_a}" stop-opacity=".11"/>
    <stop offset=".45" stop-color="{sheen_a}" stop-opacity="0"/>
    <stop offset="1" stop-color="{sheen_b}" stop-opacity=".08"/>
  </linearGradient>
</defs>
<rect width="960" height="640" fill="url(#hh-lcd)"/>
<rect width="960" height="640" fill="url(#hh-sh)"/>"##
            );
            let mut grille = String::from(r#"<g transform="translate(874 580) rotate(-18)">"#);
            for gx in 0..8 {
                for gy in 0..4 {
                    grille.push_str(&format!(
                        r#"<circle cx="{}" cy="{}" r="1.6" fill="{grille_col}" fill-opacity=".22"/>"#,
                        gx * 8,
                        gy * 8
                    ));
                }
            }
            grille.push_str("</g>");
            (primary, Some(grille))
        }
        AtmospherePreset::TintaJaponesa => {
            let (wash_a, wash_b, frame_col) = if dark_mode {
                ("#B83528", "#C8B99B", "#C8B99B")
            } else {
                ("#AF2E22", "#3A352F", "#1A1816")
            };
            let primary = format!(
                r##"<defs>
  <radialGradient id="sm-a" cx="84%" cy="12%" r="54%">
    <stop offset="0" stop-color="{wash_a}" stop-opacity=".12"/>
    <stop offset="1" stop-color="{wash_a}" stop-opacity="0"/>
  </radialGradient>
  <radialGradient id="sm-b" cx="14%" cy="88%" r="48%">
    <stop offset="0" stop-color="{wash_b}" stop-opacity=".09"/>
    <stop offset="1" stop-color="{wash_b}" stop-opacity="0"/>
  </radialGradient>
</defs>
<rect width="960" height="640" fill="url(#sm-a)"/>
<rect width="960" height="640" fill="url(#sm-b)"/>"##
            );
            let frame = format!(
                r#"<rect x="12" y="12" width="936" height="616" fill="none" stroke="{frame_col}" stroke-opacity=".13" stroke-width="1"/>"#
            );
            (primary, Some(frame))
        }
        AtmospherePreset::Vaporwave => {
            // Sol retro rebanado (deriva) + cielo malva + rejilla en perspectiva abajo.
            let primary = r##"<defs>
  <linearGradient id="vw-sky" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#1B0A33"/>
    <stop offset=".52" stop-color="#2A1150"/>
    <stop offset="1" stop-color="#12051F"/>
  </linearGradient>
  <radialGradient id="vw-glow-a" cx="76%" cy="8%" r="46%">
    <stop offset="0" stop-color="#FF71CE" stop-opacity=".34"/>
    <stop offset="1" stop-color="#FF71CE" stop-opacity="0"/>
  </radialGradient>
  <radialGradient id="vw-glow-b" cx="10%" cy="96%" r="44%">
    <stop offset="0" stop-color="#01CDFE" stop-opacity=".24"/>
    <stop offset="1" stop-color="#01CDFE" stop-opacity="0"/>
  </radialGradient>
</defs>
<rect width="960" height="640" fill="url(#vw-sky)"/>
<rect width="960" height="640" fill="url(#vw-glow-a)"/>
<rect width="960" height="640" fill="url(#vw-glow-b)"/>"##
                .to_owned();
            let mut grid = String::from(
                r##"<defs>
  <linearGradient id="vw-grid-fade" x1="0" y1="450" x2="0" y2="640" gradientUnits="userSpaceOnUse">
    <stop offset="0" stop-color="#FF71CE" stop-opacity="0"/>
    <stop offset="1" stop-color="#FF71CE" stop-opacity=".28"/>
  </linearGradient>
</defs>
<g stroke="url(#vw-grid-fade)" stroke-width="1">"##,
            );
            for i in -8..=8 {
                let x_top = 480 + i * 36;
                let x_bot = 480 + i * 110;
                grid.push_str(&format!(
                    r#"<line x1="{x_top}" y1="455" x2="{x_bot}" y2="640"/>"#
                ));
            }
            for row in 0..7 {
                let y = 468 + row * row * 4 + row * 8;
                grid.push_str(&format!(r#"<line x1="0" y1="{y}" x2="960" y2="{y}"/>"#));
            }
            grid.push_str("</g>");
            (primary, Some(grid))
        }
        AtmospherePreset::Cyberpunk => {
            let mut body = String::from(
                r##"<defs>
  <linearGradient id="cp-bg" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#06060E"/>
    <stop offset=".68" stop-color="#080812"/>
    <stop offset="1" stop-color="#0C0B1B"/>
  </linearGradient>
  <radialGradient id="cp-m" cx="4%" cy="0%" r="55%">
    <stop offset="0" stop-color="#FF2E88" stop-opacity=".24"/>
    <stop offset="1" stop-color="#FF2E88" stop-opacity="0"/>
  </radialGradient>
  <radialGradient id="cp-c" cx="98%" cy="0%" r="52%">
    <stop offset="0" stop-color="#22E6FF" stop-opacity=".20"/>
    <stop offset="1" stop-color="#22E6FF" stop-opacity="0"/>
  </radialGradient>
  <radialGradient id="cp-bot" cx="50%" cy="100%" r="44%">
    <stop offset="0" stop-color="#FF2E88" stop-opacity=".26"/>
    <stop offset="1" stop-color="#FF2E88" stop-opacity="0"/>
  </radialGradient>
</defs>
<rect width="960" height="640" fill="url(#cp-bg)"/>
<rect width="960" height="640" fill="url(#cp-m)"/>
<rect width="960" height="640" fill="url(#cp-c)"/>
<rect width="960" height="640" fill="url(#cp-bot)"/>
<g stroke="#22E6FF" stroke-opacity=".18" stroke-width="1">"##,
            );
            for i in -8..=8 {
                let x_top = 480 + i * 34;
                let x_bot = 480 + i * 116;
                body.push_str(&format!(
                    r#"<line x1="{x_top}" y1="440" x2="{x_bot}" y2="640"/>"#
                ));
            }
            for row in 0..7 {
                let y = 456 + row * row * 4 + row * 9;
                body.push_str(&format!(r#"<line x1="0" y1="{y}" x2="960" y2="{y}"/>"#));
            }
            body.push_str("</g>");
            (body, None)
        }
        AtmospherePreset::Solarpunk => (
            r##"<defs>
  <linearGradient id="sp-bg" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#F4F2E5"/>
    <stop offset=".58" stop-color="#E8EEDA"/>
    <stop offset="1" stop-color="#DCE7D0"/>
  </linearGradient>
  <radialGradient id="sp-sun" cx="88%" cy="0%" r="55%">
    <stop offset="0" stop-color="#FFD578" stop-opacity=".55"/>
    <stop offset="1" stop-color="#FFD578" stop-opacity="0"/>
  </radialGradient>
  <radialGradient id="sp-leaf" cx="2%" cy="100%" r="52%">
    <stop offset="0" stop-color="#46825A" stop-opacity=".22"/>
    <stop offset="1" stop-color="#46825A" stop-opacity="0"/>
  </radialGradient>
</defs>
<rect width="960" height="640" fill="url(#sp-bg)"/>
<rect width="960" height="640" fill="url(#sp-sun)"/>
<rect width="960" height="640" fill="url(#sp-leaf)"/>"##
                .to_owned(),
            None,
        ),
        AtmospherePreset::Anime => (
            r##"<defs>
  <linearGradient id="an-bg" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#FFF9F5"/>
    <stop offset="1" stop-color="#F4F8FF"/>
  </linearGradient>
  <radialGradient id="an-pink" cx="84%" cy="0%" r="58%">
    <stop offset="0" stop-color="#FF96BE" stop-opacity=".38"/>
    <stop offset="1" stop-color="#FF96BE" stop-opacity="0"/>
  </radialGradient>
  <pattern id="an-dots" width="12" height="12" patternUnits="userSpaceOnUse">
    <circle cx="6" cy="6" r="1.1" fill="#14151C" fill-opacity=".12"/>
  </pattern>
</defs>
<rect width="960" height="640" fill="url(#an-bg)"/>
<rect width="960" height="640" fill="url(#an-pink)"/>
<rect width="960" height="640" fill="url(#an-dots)"/>"##
                .to_owned(),
            None,
        ),
        AtmospherePreset::FosforoVerde => (
            r##"<defs>
  <radialGradient id="ph-glow" cx="50%" cy="10%" r="60%">
    <stop offset="0" stop-color="#46F08A" stop-opacity=".14"/>
    <stop offset="1" stop-color="#46F08A" stop-opacity="0"/>
  </radialGradient>
  <radialGradient id="ph-vig" cx="50%" cy="50%" r="72%">
    <stop offset=".50" stop-color="#000000" stop-opacity="0"/>
    <stop offset="1" stop-color="#000000" stop-opacity=".54"/>
  </radialGradient>
  <pattern id="ph-scan" width="4" height="4" patternUnits="userSpaceOnUse">
    <rect width="4" height="1" fill="#46F08A" fill-opacity=".04"/>
  </pattern>
</defs>
<rect width="960" height="640" fill="url(#ph-glow)"/>
<rect width="960" height="640" fill="url(#ph-scan)"/>
<rect width="960" height="640" fill="url(#ph-vig)"/>"##
                .to_owned(),
            None,
        ),
        AtmospherePreset::HoraDorada => (
            r##"<defs>
  <radialGradient id="gh-sun" cx="82%" cy="0%" r="58%">
    <stop offset="0" stop-color="#FFC86E" stop-opacity=".30"/>
    <stop offset="1" stop-color="#FFC86E" stop-opacity="0"/>
  </radialGradient>
  <radialGradient id="gh-vig" cx="50%" cy="50%" r="72%">
    <stop offset=".52" stop-color="#000000" stop-opacity="0"/>
    <stop offset="1" stop-color="#000000" stop-opacity=".44"/>
  </radialGradient>
</defs>
<rect width="960" height="640" fill="url(#gh-sun)"/>
<rect width="960" height="640" fill="url(#gh-vig)"/>"##
                .to_owned(),
            None,
        ),
        AtmospherePreset::PlanoTecnico => (
            r##"<defs>
  <pattern id="bp-grid" width="24" height="24" patternUnits="userSpaceOnUse">
    <path d="M24 0H0V24" fill="none" stroke="#82DAFF" stroke-opacity=".12" stroke-width="1"/>
  </pattern>
</defs>
<rect width="960" height="640" fill="#092247"/>
<rect width="960" height="640" fill="url(#bp-grid)"/>"##
                .to_owned(),
            None,
        ),
        AtmospherePreset::Serigrafia => (
            r##"<defs>
  <pattern id="pp-dots" width="6" height="6" patternUnits="userSpaceOnUse">
    <circle cx="3" cy="3" r="0.85" fill="#372413" fill-opacity=".14"/>
  </pattern>
</defs>
<rect width="960" height="640" fill="#EFE5D2"/>
<rect width="960" height="640" fill="url(#pp-dots)"/>"##
                .to_owned(),
            None,
        ),
    }
}

fn vaporwave_sun_svg() -> Div {
    artwork::cached_backdrop_layer("atmo:vaporwave:sun", 320, 320, || {
        r##"<defs>
  <linearGradient id="vw-sun" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#FFE45C"/>
    <stop offset=".46" stop-color="#FF9BD2"/>
    <stop offset="1" stop-color="#B967FF"/>
  </linearGradient>
  <mask id="vw-slice">
    <rect width="320" height="320" fill="#ffffff"/>
    <rect y="173" width="320" height="19" fill="#000000"/>
    <rect y="224" width="320" height="19" fill="#000000"/>
  </mask>
</defs>
<circle cx="160" cy="160" r="156" fill="url(#vw-sun)" opacity=".42" mask="url(#vw-slice)"/>"##
            .to_owned()
    })
}

fn atmosphere_has_secondary_layer(preset: &AtmospherePreset) -> bool {
    matches!(
        preset,
        AtmospherePreset::AuroraBoreal
            | AtmospherePreset::Celuloide
            | AtmospherePreset::ConsolaPortatil
            | AtmospherePreset::TintaJaponesa
            | AtmospherePreset::Vaporwave
    )
}

fn atmosphere_layer_opacity(preset: &AtmospherePreset, intensity_pct: u8) -> f32 {
    match preset {
        AtmospherePreset::RetroTv => 0.0,
        _ => intensity_pct.min(100) as f32 / 100.0,
    }
}

/// Opacidad de las líneas: en claro pesan menos (15 % → 7 %).
fn retro_line_alpha(level_pct: u8, dark_mode: bool) -> f32 {
    let alpha = level_pct.min(100) as f32 / 100.0;
    if dark_mode { alpha } else { alpha * 0.45 }
}

/// Filtro Retro TV: 2 de cada 5 px con líneas horizontales. Es quieto y deja pasar los clics.
pub fn render_retro_lines(level_pct: u8, dark_mode: bool) -> impl IntoElement {
    let color = color_alpha(
        0x0A0716,
        (retro_line_alpha(level_pct, dark_mode) * 255.0).round() as u8,
    );
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let mut y = bounds.top();
            while y < bounds.bottom() {
                let line = Bounds::new(point(bounds.left(), y), size(bounds.size.width, px(2.0)));
                window.paint_quad(fill(line, color));
                y += px(5.0);
            }
        },
    )
    .absolute()
    .inset_0()
}

pub fn render_atmosphere_backdrop(
    preset: AtmospherePreset,
    intensity_pct: u8,
    static_mode: bool,
    dark_mode: bool,
) -> Div {
    let layer_opacity = atmosphere_layer_opacity(&preset, intensity_pct);
    if layer_opacity <= 0.001 {
        return div().absolute().inset_0();
    }

    let primary_alias = format!("atmo:{preset:?}:{dark_mode}:primary");
    let primary_art = artwork::cached_backdrop_layer(&primary_alias, 960, 640, || {
        atmosphere_svg_layers(&preset, dark_mode).0
    });
    let secondary_art = if atmosphere_has_secondary_layer(&preset) {
        let secondary_alias = format!("atmo:{preset:?}:{dark_mode}:secondary");
        Some(artwork::cached_backdrop_layer(
            &secondary_alias,
            960,
            640,
            || {
                atmosphere_svg_layers(&preset, dark_mode)
                    .1
                    .unwrap_or_default()
            },
        ))
    } else {
        None
    };

    let mut backdrop = div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .opacity(layer_opacity);

    // En modo estático: cero animaciones registradas (0 % CPU/GPU en reposo).
    if static_mode {
        backdrop = backdrop.child(div().absolute().inset_0().child(primary_art));
        if preset == AtmospherePreset::Vaporwave {
            backdrop = backdrop.child(
                div()
                    .absolute()
                    .left(relative(0.62))
                    .top(relative(0.04))
                    .w(px(320.0))
                    .h(px(320.0))
                    .child(vaporwave_sun_svg()),
            );
        }
        if let Some(overlay) = secondary_art {
            backdrop = backdrop.child(div().absolute().inset_0().child(overlay));
        }
        return backdrop;
    }

    // Deriva real (traslación X/Y en ping-pong suave ease-in-out) sobre la imagen YA cacheada:
    // nunca re-rasteriza por frame.
    if preset == AtmospherePreset::Vaporwave {
        let sun = div()
            .absolute()
            .left(relative(0.62))
            .top(relative(0.04))
            .w(px(320.0))
            .h(px(320.0))
            .child(vaporwave_sun_svg())
            .with_animation(
                "vw-drift",
                Animation::new(Duration::from_millis(32_000))
                    .repeat()
                    .with_easing(|t| {
                        super::sections::bezier(1. - (2. * t - 1.).abs(), 0.42, 0., 0.58, 1.)
                    }),
                |layer, v| layer.ml(px(-18.0 * v)).mt(px(14.0 * v)),
            );
        backdrop = backdrop
            .child(div().absolute().inset_0().child(primary_art))
            .child(sun);
        if let Some(overlay) = secondary_art {
            backdrop = backdrop.child(div().absolute().inset_0().child(overlay));
        }
        return backdrop;
    }

    let drift_spec = match preset {
        AtmospherePreset::AuroraBoreal => Some((
            "aurora-sway",
            52_000,
            -0.080,
            0.040,
            -0.110,
            0.025,
            1.14,
            1.20,
        )),
        AtmospherePreset::Celuloide => Some((
            "film-gate-drift",
            40_000,
            -0.040,
            -0.006,
            -0.040,
            0.006,
            1.08,
            1.08,
        )),
        AtmospherePreset::ConsolaPortatil => Some((
            "handheld-sheen",
            56_000,
            -0.050,
            0.020,
            -0.045,
            0.010,
            1.08,
            1.08,
        )),
        AtmospherePreset::TintaJaponesa => Some((
            "sumi-wash-drift",
            64_000,
            -0.040,
            -0.008,
            -0.040,
            0.008,
            1.08,
            1.08,
        )),
        _ => None,
    };

    if let Some((id, period_ms, x0, dx, y0, dy, w_rel, h_rel)) = drift_spec {
        let moving = div()
            .absolute()
            .left(relative(x0))
            .top(relative(y0))
            .w(relative(w_rel))
            .h(relative(h_rel))
            .child(primary_art)
            .with_animation(
                id,
                Animation::new(Duration::from_millis(period_ms))
                    .repeat()
                    .with_easing(|t| {
                        super::sections::bezier(1. - (2. * t - 1.).abs(), 0.42, 0., 0.58, 1.)
                    }),
                move |layer, v| {
                    let scale = match id {
                        "aurora-sway" => 1.03 + 0.03 * v,
                        _ => 1.,
                    };
                    layer
                        .left(relative(x0 + dx * v - w_rel * (scale - 1.) * 0.5))
                        .top(relative(y0 + dy * v - h_rel * (scale - 1.) * 0.5))
                        .w(relative(w_rel * scale))
                        .h(relative(h_rel * scale))
                },
            );
        backdrop = backdrop.child(moving);
    } else {
        backdrop = backdrop.child(div().absolute().inset_0().child(primary_art));
    }

    if let Some(overlay) = secondary_art {
        backdrop = backdrop.child(div().absolute().inset_0().child(overlay));
    }

    backdrop
}

pub struct AudioPopoverView {
    pub stores: AppStores,
    pub open: bool,
    pub volume_pct: u8,
    pub selected_output: Option<String>,
    pub on_backend_command: Option<Rc<dyn Fn(BackendCommand)>>,
}

impl AudioPopoverView {
    pub fn new(stores: AppStores) -> Self {
        Self {
            stores,
            open: true,
            volume_pct: 70,
            selected_output: None,
            on_backend_command: None,
        }
    }

    pub fn with_backend_dispatcher(
        mut self,
        dispatcher: impl Fn(BackendCommand) + 'static,
    ) -> Self {
        self.on_backend_command = Some(Rc::new(dispatcher));
        self
    }

    fn segmented_option(
        &self,
        label: &'static str,
        selected: bool,
        id: &'static str,
        game_only: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let audio_privacy = self.stores.audio_privacy.clone();
        let background = if selected { 0x345B96 } else { 0x252A33 };

        div()
            .id(SharedString::from(id))
            .flex_1()
            .p_2()
            .rounded_md()
            .bg(rgb(background))
            .text_color(rgb(0xF4F6FA))
            .child(label)
            .on_click(cx.listener(move |_this, _event, _window, cx| {
                audio_privacy.update(cx, |state, _| {
                    state.game_only_no_discord_echo = game_only;
                });
                cx.notify();
            }))
    }

    fn privacy_switch(&self, enabled: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let audio_privacy = self.stores.audio_privacy.clone();

        div()
            .id("audio-privacy-curtain")
            .w(px(42.0))
            .h(px(24.0))
            .rounded_full()
            .bg(rgb(if enabled { 0x4B82D1 } else { 0x4A515D }))
            .child(
                div()
                    .w(px(18.0))
                    .h(px(18.0))
                    .m_1()
                    .rounded_full()
                    .bg(rgb(0xFFFFFF)),
            )
            .on_click(cx.listener(move |_this, _event, _window, cx| {
                audio_privacy.update(cx, |state, _| {
                    state.privacy_curtain_alt_tab = !state.privacy_curtain_alt_tab;
                });
                cx.notify();
            }))
    }

    fn volume_bar(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let volume = self.volume_pct;

        div()
            .id("audio-volume-bar")
            .w(px(190.0))
            .h(px(8.0))
            .rounded_full()
            .bg(rgb(0x343A46))
            .child(
                div()
                    .w(relative(volume as f32 / 100.0))
                    .h(px(8.0))
                    .rounded_full()
                    .bg(rgb(0x78A9FF)),
            )
            .on_click(cx.listener(|this, _event, _window, cx| {
                this.volume_pct = ((this.volume_pct / 10 + 1) % 11) * 10;
                cx.notify();
            }))
    }
}

impl Render for AudioPopoverView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div();
        }

        let (game_only, privacy_curtain, outputs) = {
            let audio = self.stores.audio_privacy.read(cx);

            (
                audio.game_only_no_discord_echo,
                audio.privacy_curtain_alt_tab,
                audio.available_outputs.clone(),
            )
        };

        let palette = overlay_palette(self.stores.theme_atmosphere.read(cx).dark_mode);
        let selected_output = self.selected_output.clone();
        let refresh_dispatcher = self.on_backend_command.clone();

        let output_rows: Vec<Stateful<Div>> = outputs
            .into_iter()
            .enumerate()
            .map(|(index, output)| {
                let is_selected = selected_output.as_deref() == Some(output.as_str());
                let output_for_click = output.clone();

                div()
                    .id(SharedString::from(format!("audio-output-{index}")))
                    .w_full()
                    .p_2()
                    .rounded_md()
                    .bg(rgb(if is_selected {
                        palette.accent
                    } else {
                        palette.surface
                    }))
                    .text_color(rgb(palette.text))
                    .child(output)
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.selected_output = Some(output_for_click.clone());
                        cx.notify();
                    }))
            })
            .collect();

        let refresh_button = div()
            .id("refresh-audio-outputs")
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(rgb(palette.border))
            .text_color(rgb(palette.text))
            .child("Refrescar salidas")
            .on_click(cx.listener(move |_this, _event, _window, cx| {
                if let Some(dispatcher) = refresh_dispatcher.as_ref() {
                    dispatcher(BackendCommand::RefreshAudioDevices);
                }
                cx.notify();
            }));

        div()
            .w(px(320.0))
            .p_4()
            .rounded_lg()
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.surface))
            .shadow_lg()
            .text_color(rgb(palette.text))
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().child("Audio y privacidad"))
                    .child(
                        div()
                            .id("close-audio-popover")
                            .p_1()
                            .text_color(rgb(palette.muted))
                            .child("×")
                            .on_click(cx.listener(|this, _event, _window, cx| {
                                this.open = false;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(self.segmented_option(
                        "Solo juego (Discord sin eco)",
                        game_only,
                        "audio-game-only",
                        true,
                        cx,
                    ))
                    .child(self.segmented_option(
                        "Toda la PC",
                        !game_only,
                        "audio-whole-pc",
                        false,
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child("Cortina de privacidad en Alt+Tab")
                            .child(
                                div().text_color(rgb(palette.muted)).child(
                                    "Oculta tu escritorio a invitados si cambias de ventana",
                                ),
                            ),
                    )
                    .child(self.privacy_switch(privacy_curtain, cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(format!("Volumen {}%", self.volume_pct))
                    .child(self.volume_bar(cx)),
            )
            .child(
                div()
                    .text_color(rgb(palette.muted))
                    .child("Salidas de audio Windows"),
            )
            .children(output_rows)
            .child(refresh_button)
    }
}

pub struct SettingsPopoverView {
    pub stores: AppStores,
    pub open: bool,
}

impl SettingsPopoverView {
    pub fn new(stores: AppStores) -> Self {
        Self { stores, open: true }
    }

    fn toggle_button(
        &self,
        label: &'static str,
        enabled: bool,
        id: &'static str,
        cx: &mut Context<Self>,
        action: impl Fn(&mut crate::state::ThemeAtmosphereStore) + 'static,
    ) -> Stateful<Div> {
        let theme_store = self.stores.theme_atmosphere.clone();

        div()
            .id(SharedString::from(id))
            .w_full()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(rgb(0x343A46))
            .bg(rgb(if enabled { 0x345B96 } else { 0x252A33 }))
            .text_color(rgb(0xF4F6FA))
            .child(label)
            .on_click(cx.listener(move |_this, _event, _window, cx| {
                theme_store.update(cx, |state, _| action(state));
                cx.notify();
            }))
    }

    fn segmented_theme_option(
        &self,
        label: &'static str,
        selected: bool,
        id: &'static str,
        action: impl Fn(&mut crate::state::ThemeAtmosphereStore) + 'static,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme_store = self.stores.theme_atmosphere.clone();

        div()
            .id(SharedString::from(id))
            .flex_1()
            .p_2()
            .rounded_md()
            .bg(rgb(if selected { 0x345B96 } else { 0x252A33 }))
            .text_color(rgb(0xF4F6FA))
            .child(label)
            .on_click(cx.listener(move |_this, _event, _window, cx| {
                theme_store.update(cx, |state, _| action(state));
                cx.notify();
            }))
    }

    fn atmosphere_tile(
        &self,
        info: AtmosphereInfo,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme_store = self.stores.theme_atmosphere.clone();
        let (first, second) = info.swatches;

        div()
            .id(SharedString::from(format!("atmosphere-{:?}", info.preset)))
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(rgb(if selected { 0x78A9FF } else { 0x343A46 }))
            .bg(rgb(if selected { 0x252F42 } else { 0x20242C }))
            .child(
                div()
                    .flex()
                    .gap_1()
                    .child(div().w(px(18.0)).h(px(8.0)).bg(rgb(first)))
                    .child(div().w(px(18.0)).h(px(8.0)).bg(rgb(second))),
            )
            .child(info.label)
            .on_click(cx.listener(move |_this, _event, _window, cx| {
                theme_store.update(cx, |state, _| {
                    state.atmosphere = info.preset.clone();
                });
                cx.notify();
            }))
    }

    fn intensity_bar(&self, intensity: u8, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme_store = self.stores.theme_atmosphere.clone();

        div()
            .id("atmosphere-intensity")
            .w_full()
            .h(px(10.0))
            .rounded_full()
            .bg(rgb(0x343A46))
            .child(
                div()
                    .w(relative(intensity as f32 / 100.0))
                    .h(px(10.0))
                    .rounded_full()
                    .bg(rgb(0x78A9FF)),
            )
            .on_click(cx.listener(move |_this, _event, _window, cx| {
                theme_store.update(cx, |state, _| {
                    state.intensity_pct = match state.intensity_pct {
                        0 => 20,
                        20 => 40,
                        40 => 50,
                        50 => 60,
                        60 => 80,
                        80 => 100,
                        _ => 0,
                    };
                });
                cx.notify();
            }))
    }

    fn static_switch(&self, enabled: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme_store = self.stores.theme_atmosphere.clone();

        div()
            .id("static-atmosphere-mode")
            .w(px(42.0))
            .h(px(24.0))
            .rounded_full()
            .bg(rgb(if enabled { 0x4B82D1 } else { 0x4A515D }))
            .child(
                div()
                    .w(px(18.0))
                    .h(px(18.0))
                    .m_1()
                    .rounded_full()
                    .bg(rgb(0xFFFFFF)),
            )
            .on_click(cx.listener(move |_this, _event, _window, cx| {
                theme_store.update(cx, |state, _| {
                    state.reduce_motion = !state.reduce_motion;
                });
                cx.notify();
            }))
    }
}

impl Render for SettingsPopoverView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div().id("settings-popover");
        }

        let theme = self.stores.theme_atmosphere.read(cx).clone();
        let palette = overlay_palette(theme.dark_mode);
        let current_preset = theme.atmosphere.clone();
        let intensity = theme.intensity_pct;
        let static_mode = theme.reduce_motion;

        let atmosphere_tiles: Vec<Stateful<Div>> = all_atmospheres()
            .into_iter()
            .map(|info| {
                let selected = info.preset == current_preset;
                self.atmosphere_tile(info, selected, cx)
            })
            .collect();

        div()
            .id("settings-popover")
            .w(px(320.0))
            .max_h(px(680.0))
            .p_4()
            .rounded_lg()
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.surface))
            .shadow_lg()
            .text_color(rgb(palette.text))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().child("Ajustes"))
                    .child(
                        div()
                            .id("close-settings-popover")
                            .p_1()
                            .text_color(rgb(palette.muted))
                            .child("×")
                            .on_click(cx.listener(|this, _event, _window, cx| {
                                this.open = false;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .text_color(rgb(palette.muted))
                    .child("PERSONALIZACIÓN"),
            )
            .child(
                self.toggle_button("Modo sofá", theme.couch_mode, "couch-mode", cx, |state| {
                    state.couch_mode = !state.couch_mode
                }),
            )
            .child(div().child("Tema"))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(self.segmented_theme_option(
                        "Oscuro",
                        theme.dark_mode,
                        "theme-dark",
                        |state| state.dark_mode = true,
                        cx,
                    ))
                    .child(self.segmented_theme_option(
                        "Claro",
                        !theme.dark_mode,
                        "theme-light",
                        |state| state.dark_mode = false,
                        cx,
                    )),
            )
            .child(div().child("Estilo de vista"))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(self.segmented_theme_option(
                        "Mazos",
                        theme.deck_view,
                        "view-decks",
                        |state| state.deck_view = true,
                        cx,
                    ))
                    .child(self.segmented_theme_option(
                        "Clásica",
                        !theme.deck_view,
                        "view-classic",
                        |state| state.deck_view = false,
                        cx,
                    )),
            )
            .child(div().child("Estilo de colección"))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(self.segmented_theme_option(
                        "Original",
                        theme.collection_style == CollectionStyle::Original,
                        "collection-style-original",
                        |state| state.collection_style = CollectionStyle::Original,
                        cx,
                    ))
                    .child(self.segmented_theme_option(
                        "Tarjeta",
                        theme.collection_style == CollectionStyle::Tarjeta,
                        "collection-style-tarjeta",
                        |state| state.collection_style = CollectionStyle::Tarjeta,
                        cx,
                    )),
            )
            .child(div().child("Ambiente visual"))
            .child(div().grid().grid_cols(2).gap_2().children(atmosphere_tiles))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child("Intensidad")
                    .child(format!("{intensity}%")),
            )
            .child(self.intensity_bar(intensity, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child("Reducir movimiento")
                    .child(self.static_switch(static_mode, cx)),
            )
            .child(self.toggle_button(
                "Portadas desde la tienda (internet)",
                theme.fetch_store_covers,
                "fetch-store-covers",
                cx,
                |state| state.fetch_store_covers = !state.fetch_store_covers,
            ))
    }
}

/// Popover flotante de Ajustes anclado al engranaje del NavRail (fiel al prototipo U7),
/// con selector "Estilo de colección: Original | Tarjeta" junto a Mazos / Clásica.
#[derive(Default)]
pub struct SettingsPopoverLayer {
    visible: bool,
    changed: Option<Instant>,
    advanced: Rc<Cell<bool>>,
    /// El selector de ambientes está abierto.
    atmospheres: Rc<Cell<bool>>,
    picker: super::theme::Transition,
    switches: std::collections::HashMap<&'static str, [super::theme::Transition; 2]>,
    tiles: std::collections::HashMap<&'static str, super::theme::Transition>,
}

impl SettingsPopoverLayer {
    fn ease_out(t: f32) -> f32 {
        super::theme::ease_out(t)
    }

    pub fn layer(
        &mut self,
        open: bool,
        stores: &AppStores,
        command_tx: &flume::Sender<BackendCommand>,
        window: &mut Window,
        cx: &mut Context<super::shell::MainWindow>,
        close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let theme = stores.theme_atmosphere.read(cx).clone();
        let p = ThemePalette::for_preset(theme.atmosphere.clone(), theme.dark_mode);
        if self.visible != open {
            self.visible = open;
            self.changed = Some(Instant::now());
        }
        let mut opacity = if open { 1.0 } else { 0.0 };
        if let Some(start) = self.changed {
            let ms = start.elapsed().as_secs_f32() * 1000.0;
            if theme.reduce_motion || cx.reduce_motion() || ms >= if open { 160.0 } else { 170.0 } {
                self.changed = None;
            } else {
                let progress = Self::ease_out(ms / 160.0);
                opacity = if open { progress } else { 1.0 - progress };
                window.request_animation_frame();
            }
        }
        if !open && self.changed.is_none() {
            self.atmospheres.set(false);
            self.picker = Default::default();
            return div().absolute().into_any_element();
        }
        let picking = self.atmospheres.get();
        let picker_in = self.picker.sample(
            picking as u8 as f32,
            160.,
            super::theme::ease_out,
            theme.reduce_motion || cx.reduce_motion(),
            window,
        );
        let scale = 0.96 + 0.04 * opacity;
        let store = stores.theme_atmosphere.clone();
        let demo = stores.catalog.read(cx).demo;

        let field = |label: &'static str| {
            div()
                .text_size(px(12.0))
                .line_height(px(17.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(p.ink_muted))
                .child(label)
        };
        let control = |id: &'static str| {
            div()
                .id(id)
                .sofa()
                .flex()
                .items_center()
                .justify_center()
                .h(px(38.0))
                .gap(px(6.0))
                .rounded(px(shape::CONTROL))
                .border_2()
                .border_color(rgb(p.border))
                .overflow_hidden()
                .cursor_pointer()
                .text_size(px(13.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(p.ink))
                .hover(move |s| s.border_color(rgb(p.ink_muted)))
        };
        let retro = theme.atmosphere == AtmospherePreset::RetroTv;
        let retro_name = RETRO_LEVELS
            .iter()
            .find(|(level, _)| *level == theme.retro_lines_pct)
            .map_or("", |(_, name)| *name);
        let segment = |id: SharedString, label: String, active: bool| {
            div()
                .id(id)
                .sofa()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .h(px(32.0))
                .rounded(px(7.0))
                .cursor_pointer()
                .text_size(px(12.5))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(if active { p.on_accent() } else { p.ink_muted }))
                .when(active, |e| e.bg(rgb(p.accent)))
                .when(!active, |e| e.hover(move |s| s.text_color(rgb(p.ink))))
                .child(label)
        };
        let option = |id: &'static str,
                      label: &'static str,
                      active: bool,
                      action: fn(&mut crate::state::ThemeAtmosphereStore)| {
            let store = store.clone();
            segment(id.into(), label.to_owned(), active).on_click(move |_, _, cx| {
                    store.update(cx, |t, cx| {
                        action(t);
                        cx.notify();
                    })
                })
        };
        let group = || {
            div()
                .flex()
                .items_center()
                .gap(px(3.0))
                .rounded(px(shape::CONTROL))
                .overflow_hidden()
                .p(px(3.0))
                .border_2()
                .border_color(rgb(p.border))
                .bg(rgb(p.surface))
        };
        let section = |label: &'static str| {
            div()
                .flex()
                .flex_col()
                .min_w(px(0.0))
                .gap(px(6.0))
                .child(field(label))
        };
        let instant = theme.reduce_motion || cx.reduce_motion();
        let height = (f32::from(window.viewport_size().height) - 28.0).max(1.0);
        let mut switch_pill = |id: &'static str, enabled: bool| {
            let tracks = self.switches.entry(id).or_default();
            let target = enabled as u8 as f32;
            let bg = tracks[0].sample(target, 150., super::theme::ease, instant, window);
            let knob = tracks[1].sample(target, 160., super::theme::ease_out, instant, window);
            div()
                .id(id)
                .sofa()
                .relative()
                .w(px(44.0))
                .h(px(24.0))
                .rounded_full()
                .border_1()
                .border_color(rgb(super::theme::mix(p.border, p.accent, bg)))
                .bg(rgb(super::theme::mix(p.surface_2, p.accent, bg)))
                .cursor_pointer()
                .child(
                    div()
                        .absolute()
                        .top(px(2.0))
                        .left(px(2. + 20. * knob))
                        .size(px(18.0))
                        .rounded_full()
                        .bg(rgb(super::theme::mix(p.ink_muted, 0xffffff, bg))),
                )
        };

        let intensity_ratio = theme.intensity_pct.min(100) as f32 / 100.0;
        let intensity_bounds = Rc::new(Cell::new(None::<Bounds<Pixels>>));
        let intensity_pos = intensity_bounds.clone();
        let intensity_store = store.clone();
        let apply_intensity = Rc::new(move |x: Pixels, cx: &mut App| {
            if let Some(b) = intensity_pos.get() {
                let frac =
                    (f32::from(x - b.origin.x) / f32::from(b.size.width).max(1.0)).clamp(0.0, 1.0);
                let val = (frac * 100.0).round() as u8;
                intensity_store.update(cx, |t, cx| {
                    if t.intensity_pct != val {
                        t.set_intensity(val);
                        cx.notify();
                    }
                });
            }
        });
        let press_intensity = apply_intensity.clone();
        let intensity_slider = div()
            .on_children_prepainted(move |children, _, _| {
                intensity_bounds.set(children.first().copied())
            })
            .id("atmosphere-intensity")
            .h(px(18.0))
            .w_full()
            .px(px(7.5))
            .flex()
            .items_center()
            .cursor_pointer()
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(6.0))
                    .rounded_full()
                    .bg(rgb(p.surface_2))
                    .child(
                        div()
                            .h_full()
                            .w(relative(intensity_ratio))
                            .rounded_full()
                            .bg(rgb(p.accent)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(relative(intensity_ratio))
                            .ml(px(-7.5))
                            .top(px(-4.5))
                            .size(px(15.0))
                            .rounded_full()
                            .bg(rgb(p.accent)),
                    ),
            )
            .on_mouse_down(MouseButton::Left, move |ev, _, cx| {
                press_intensity(ev.position.x, cx)
            })
            .on_mouse_move(move |ev, _, cx| {
                if ev.dragging() {
                    apply_intensity(ev.position.x, cx)
                }
            });

        let sofa = store.clone();
        let static_store = store.clone();
        let background_store = store.clone();
        let covers_store = store.clone();
        let covers_tx = command_tx.clone();
        let advanced = self.advanced.clone();

        let switch_row = |label: &'static str, note: &'static str, pill: Stateful<Div>| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(field(label).text_color(rgb(p.ink)))
                        .when(!note.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_size(px(11.5))
                                    .line_height(px(15.0))
                                    .text_color(rgb(p.ink_muted))
                                    .child(note),
                            )
                        }),
                )
                .child(pill.flex_shrink_0())
        };
        let choose = self.atmospheres.clone();
        let current = all_atmospheres()
            .into_iter()
            .find(|info| info.preset == theme.atmosphere)
            .map_or("", |info| info.label);
        let atmosphere = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(atmosphere_thumb(&theme.atmosphere, theme.dark_mode, 64.0, 42.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::BOLD)
                    .child(current),
            )
            .child(
                control("choose-atmosphere")
                    .px(px(14.0))
                    .bg(rgb(if picking { p.accent } else { p.surface }))
                    .text_color(rgb(if picking { p.on_accent() } else { p.ink }))
                    .child(if picking { "Listo" } else { "Cambiar" })
                    .on_click(cx.listener(move |_, _, _, cx| {
                        choose.set(!choose.get());
                        cx.notify();
                    })),
            );

        let mut panel = div()
            .flex()
            .flex_col()
            .min_w(px(0.0))
            .gap(px(14.0 * scale))
            .p(px(16.0 * scale))
            .text_color(rgb(p.ink))
            .text_size(px(12.5))
            .line_height(px(17.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(20.0))
                            .line_height(px(24.0))
                            .font_weight(FontWeight::BOLD)
                            .child("Ajustes"),
                    )
                    .child(
                        control("close-settings-popover")
                            .size(px(36.0))
                            .child(artwork::line_icon(
                                r#"<path d="M5 5l14 14M5 19L19 5"/>"#,
                                p.ink_muted,
                                15,
                            ))
                            .on_click(close),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(p.accent_text))
                    .child("PERSONALIZACIÓN"),
            )
            .child(
                section("Tema").child(
                    group()
                        .child(option("theme-dark", "Oscuro", theme.dark_mode, |t| {
                            t.dark_mode = true
                        }))
                        .child(option("theme-light", "Claro", !theme.dark_mode, |t| {
                            t.dark_mode = false
                        })),
                ),
            )
            .child(section("Ambiente visual").child(atmosphere))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(field(if retro { "Líneas de tele" } else { "Intensidad" }))
                            .child(if retro {
                                retro_name.to_owned()
                            } else {
                                format!("{}%", theme.intensity_pct)
                            }),
                    )
                    .child(if retro {
                        group()
                            .children(RETRO_LEVELS.map(|(level, _)| {
                                let store = store.clone();
                                let id = format!("retro-lines-{level}");
                                let active = theme.retro_lines_pct == level;
                                segment(id.into(), format!("{level}%"), active)
                                    .on_click(move |_, _, cx| {
                                        store.update(cx, |t, cx| {
                                            t.retro_lines_pct = level;
                                            cx.notify();
                                        })
                                    })
                            }))
                            .into_any_element()
                    } else {
                        intensity_slider.into_any_element()
                    }),
            )
            .child(switch_row(
                "Fondo animado",
                "Solo mueve el ambiente",
                switch_pill("animated-background", theme.animated_background).on_click(
                    move |_, _, cx| {
                        background_store.update(cx, |t, cx| {
                            t.animated_background = !t.animated_background;
                            cx.notify();
                        })
                    },
                ),
            ))
            .child(switch_row(
                "Reducir movimiento",
                "Apaga todas las animaciones",
                switch_pill("reduce-motion", theme.reduce_motion).on_click(move |_, _, cx| {
                    static_store.update(cx, |t, cx| {
                        t.reduce_motion = !t.reduce_motion;
                        cx.notify();
                    })
                }),
            ))
            .child(section("Ancho de tarjetas").child(group().children(
                CardWidth::ALL.map(|width| {
                    let store = store.clone();
                    let id = format!("card-width-{}", width.label());
                    segment(id.into(), width.label().into(), theme.card_width == width)
                        .on_click(move |_, _, cx| {
                            store.update(cx, |t, cx| {
                                t.card_width = width;
                                cx.notify();
                            })
                        })
                }),
            )))
            .child(
                section("Estilo de vista").child(
                    group()
                        .child(option("view-decks", "Mazos", theme.deck_view, |t| {
                            t.deck_view = true
                        }))
                        .child(option("view-classic", "Clásica", !theme.deck_view, |t| {
                            t.deck_view = false
                        })),
                ),
            )
            .child(
                section("Estilo de colección").child(
                    group()
                        .child(option(
                            "collection-style-original",
                            "Original",
                            theme.collection_style == CollectionStyle::Original,
                            |t| t.collection_style = CollectionStyle::Original,
                        ))
                        .child(option(
                            "collection-style-tarjeta",
                            "Tarjeta",
                            theme.collection_style == CollectionStyle::Tarjeta,
                            |t| t.collection_style = CollectionStyle::Tarjeta,
                        )),
                ),
            )
            .child(section("Estilo del tablero").child(group().children(
                DockStyle::ALL.map(|style| {
                    let store = store.clone();
                    let id = format!("dock-style-{}", style.label());
                    segment(id.into(), style.label().into(), theme.dock_style == style)
                        .on_click(move |_, _, cx| {
                            store.update(cx, |t, cx| {
                                t.dock_style = style;
                                cx.notify();
                            })
                        })
                }),
            )))
            .child(switch_row(
                "Modo sofá",
                "Para jugar desde lejos con el mando",
                switch_pill("couch-mode", theme.couch_mode).on_click(move |_, _, cx| {
                    sofa.update(cx, |t, cx| {
                        t.couch_mode = !t.couch_mode;
                        cx.notify();
                    })
                }),
            ))
            .child(switch_row(
                "Portadas desde la tienda (internet)",
                "",
                switch_pill("fetch-store-covers", theme.fetch_store_covers).on_click(
                    move |_, _, cx| {
                        let mut next = true;
                        covers_store.update(cx, |t, cx| {
                            t.fetch_store_covers = !t.fetch_store_covers;
                            next = t.fetch_store_covers;
                            cx.notify();
                        });
                        let _ = covers_tx.try_send(BackendCommand::SetFetchStoreCovers(next));
                    },
                ),
            ))
            // LAN, audio y privacidad aún no actúan: solo en la demostración.
            .when(demo, |el| el.child(
                div()
                    .id("settings-advanced")
                    .sofa()
                    .border_t_1()
                    .border_color(rgb(p.border))
                    .pt(px(10.0))
                    .cursor_pointer()
                    .child(field("Ajustes avanzados"))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        advanced.set(!advanced.get());
                        cx.notify();
                    })),
            ));

        if demo && self.advanced.get() {
            let session = stores.session.clone();
            let audio = stores.audio_privacy.clone();
            let privacy = audio.read(cx).clone();
            let lan = session.read(cx).lan_enabled;
            panel = panel.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(field("Descubrimiento LAN automático"))
                    .child(switch_pill("auto-lan", lan).on_click(move |_, _, cx| {
                        session.update(cx, |s, cx| {
                            s.lan_enabled = !s.lan_enabled;
                            cx.notify();
                        })
                    })),
            );
            for (id, label, value, game_only) in [
                (
                    "adv-game-audio",
                    "Solo audio del juego",
                    privacy.game_only_no_discord_echo,
                    true,
                ),
                (
                    "adv-privacy-curtain",
                    "Privacidad al cambiar de ventana",
                    privacy.privacy_curtain_alt_tab,
                    false,
                ),
            ] {
                let audio = audio.clone();
                panel = panel.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(field(label))
                        .child(
                            switch_pill(id, value).on_click(cx.listener(move |_, _, _, cx| {
                                audio.update(cx, |s, cx| {
                                    if game_only {
                                        s.game_only_no_discord_echo = !s.game_only_no_discord_echo;
                                    } else {
                                        s.privacy_curtain_alt_tab = !s.privacy_curtain_alt_tab;
                                    }
                                    cx.notify();
                                });
                                cx.notify();
                            })),
                        ),
                );
            }
        }

        let picker = (picker_in > 0.001).then(|| {
            self.atmosphere_picker(&theme, stores, p, picker_in * opacity, instant, window, cx)
        });
        let panel = div()
            .absolute()
            .left(px(SETTINGS_LEFT))
            .bottom(px(14.0))
            .w(px(SETTINGS_WIDTH * scale))
            .max_h(px(height))
            .shadow(p.drop_shadow(shape::DROP))
            .opacity(opacity)
            .bg(rgb(p.surface))
            .rounded(px(shape::PANEL))
            .border_2()
            .border_color(rgb(p.border))
            .overflow_hidden()
            .occlude()
            .child(
                div()
                    .id("settings-popover")
                    .max_h(px((height - 4.0).max(1.0)))
                    .overflow_y_scroll()
                    .child(panel),
            );
        div()
            .absolute()
            .inset_0()
            .when(open, |el| el.child(sofa::only_from_here()))
            .child(panel)
            .children(picker)
            .into_any_element()
    }

    /// Las 14 miniaturas en su propio panel, al lado de Ajustes o encima si no cabe.
    #[allow(clippy::too_many_arguments)]
    fn atmosphere_picker(
        &mut self,
        theme: &crate::state::ThemeAtmosphereStore,
        stores: &AppStores,
        p: ThemePalette,
        opacity: f32,
        instant: bool,
        window: &mut Window,
        cx: &mut Context<super::shell::MainWindow>,
    ) -> Div {
        let view = window.viewport_size();
        let (left, width) = picker_place(view.width.into());
        let columns = (((width - 32.0 + 10.0) / 130.0).floor() as usize).clamp(2, 4);
        let tile_w = ((width - 36.0 - 10.0 * (columns - 1) as f32) / columns as f32).floor();
        let mut tiles = div().flex().flex_col().gap(px(10.0));
        for line in all_atmospheres().chunks(columns) {
            let mut row = div().flex().gap(px(10.0));
            for info in line {
                let selected = theme.atmosphere == info.preset;
                let level = self.tiles.entry(info.label).or_default().sample(
                    selected as u8 as f32,
                    140.,
                    super::theme::ease,
                    instant,
                    window,
                );
                let preset = info.preset.clone();
                let store = stores.theme_atmosphere.clone();
                row = row.child(
                    div()
                        .id(info.label)
                        .sofa()
                        .role(Role::Button)
                        .aria_label(info.label)
                        .w(px(tile_w))
                        .p(px(5.0))
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .rounded(px(shape::CARD))
                        .border_2()
                        .border_color(rgb(super::theme::mix(p.border, p.accent, level)))
                        .bg(rgb(super::theme::mix(
                            p.surface,
                            p.accent,
                            0.22 * level,
                        )))
                        .cursor_pointer()
                        .when(!selected, |el| {
                            el.hover(move |s| s.border_color(rgb(p.ink_muted)))
                        })
                        .child(atmosphere_thumb(
                            &info.preset,
                            theme.dark_mode,
                            tile_w - 14.0,
                            62.0,
                        ))
                        .child(
                            div()
                                .px(px(3.0))
                                .truncate()
                                .text_size(px(12.5))
                                .line_height(px(17.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(super::theme::mix(p.ink_muted, p.ink, level)))
                                .child(info.label),
                        )
                        .on_click(move |_, _, cx| {
                            store.update(cx, |t, cx| {
                                t.atmosphere = preset.clone();
                                cx.notify();
                            })
                        }),
                );
            }
            tiles = tiles.child(row);
        }
        let open = self.atmospheres.clone();
        let height = (f32::from(view.height) - 28.0).max(1.0);
        div()
            .absolute()
            .left(px(left - 10.0 * (1.0 - opacity)))
            .bottom(px(14.0))
            .w(px(width))
            .max_h(px(height))
            .opacity(opacity)
            .bg(rgb(p.surface))
            .rounded(px(shape::PANEL))
            .border_2()
            .border_color(rgb(p.border))
            .shadow(p.drop_shadow(shape::DROP))
            .overflow_hidden()
            .occlude()
            .text_color(rgb(p.ink))
            .when(self.atmospheres.get(), |el| el.child(sofa::only_from_here()))
            .child(
                div()
                    .id("atmosphere-picker")
                    .max_h(px((height - 4.0).max(1.0)))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .p(px(16.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(18.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child("Ambiente visual"),
                            )
                            .child(
                                div()
                                    .id("close-atmosphere-picker")
                                    .sofa()
                                    .role(Role::Button)
                                    .aria_label("Cerrar el selector")
                                    .size(px(36.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(shape::CONTROL))
                                    .border_2()
                                    .border_color(rgb(p.border))
                                    .cursor_pointer()
                                    .hover(move |s| s.border_color(rgb(p.ink_muted)))
                                    .child(artwork::line_icon(
                                        r#"<path d="M5 5l14 14M5 19L19 5"/>"#,
                                        p.ink_muted,
                                        15,
                                    ))
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        open.set(false);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(tiles),
            )
    }

    /// Abre o cierra el selector de ambientes.
    pub fn show_atmospheres(&self, open: bool) {
        self.atmospheres.set(open);
    }

    /// Cierra el selector y dice si estaba abierto.
    pub fn close_atmospheres(&self) -> bool {
        self.atmospheres.replace(false)
    }
}

const SETTINGS_LEFT: f32 = 72.0;
const SETTINGS_WIDTH: f32 = 330.0;

/// Posición y ancho del selector de ambientes: junto a Ajustes o, sin sitio, encima.
fn picker_place(view_width: f32) -> (f32, f32) {
    let beside = SETTINGS_LEFT + SETTINGS_WIDTH + 18.0;
    let room = view_width - beside - 18.0;
    if room >= 310.0 {
        (beside, room.min(560.0))
    } else {
        let width = (view_width - SETTINGS_LEFT - 14.0).clamp(1.0, 420.0);
        (SETTINGS_LEFT, width)
    }
}

/// Miniatura de un ambiente: una ventana de juguete con sus colores.
fn atmosphere_thumb(preset: &AtmospherePreset, dark_mode: bool, w: f32, h: f32) -> Div {
    let p = ThemePalette::for_preset(preset.clone(), dark_mode);
    let (first, second) = swatch_colors(preset.clone());
    let unit = h / 6.0;
    let card = |color: u32| {
        div()
            .flex_1()
            .h_full()
            .rounded(px(unit * 0.5))
            .border_1()
            .border_color(rgb(p.border))
            .bg(rgb(color))
    };
    div()
        .flex_shrink_0()
        .flex()
        .w(px(w))
        .h(px(h))
        .rounded(px(10.0))
        .overflow_hidden()
        .border_2()
        .border_color(rgb(p.border))
        .bg(rgb(p.bg))
        .child(
            div()
                .w(px(unit * 1.5))
                .h_full()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(unit * 0.4))
                .pt(px(unit * 0.6))
                .rounded_l(px(8.0))
                .bg(rgb(p.surface))
                .child(div().size(px(unit * 0.8)).rounded(px(2.0)).bg(rgb(p.accent)))
                .child(div().size(px(unit * 0.8)).rounded(px(2.0)).bg(rgb(p.border))),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(unit * 0.6))
                .p(px(unit * 0.7))
                .child(
                    div()
                        .w(relative(0.55))
                        .h(px(unit * 0.6))
                        .rounded_full()
                        .bg(rgb(p.ink)),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .gap(px(unit * 0.5))
                        .child(card(first))
                        .child(card(second))
                        .child(card(p.surface_2)),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn all_atmospheres_contains_exactly_the_fourteen_presets() {
        let atmospheres = all_atmospheres();
        let labels = atmospheres.each_ref().map(|item| item.label);

        assert_eq!(atmospheres.len(), 14);
        assert_eq!(
            labels,
            [
                "Estándar",
                "Retro TV",
                "Solarpunk",
                "Cyberpunk",
                "Anime",
                "Vaporwave",
                "Fósforo verde",
                "Hora dorada",
                "Plano técnico",
                "Serigrafía",
                "Aurora boreal",
                "Celuloide",
                "Consola portátil",
                "Tinta japonesa",
            ]
        );

        for (index, atmosphere) in atmospheres.iter().enumerate() {
            for other in atmospheres.iter().skip(index + 1) {
                assert_ne!(atmosphere.swatches, other.swatches);
            }
        }
    }

    #[::core::prelude::v1::test]
    fn the_atmosphere_picker_stays_inside_the_window() {
        for width in [640., 800., 1024., 1280., 1920.] {
            let (left, w) = picker_place(width);
            assert!(left >= SETTINGS_LEFT && left + w <= width, "{width}: {left} {w}");
            assert!(w >= 300., "{width}: {w}");
        }
        // Con sitio no tapa Ajustes.
        assert!(picker_place(1280.).0 > SETTINGS_LEFT + SETTINGS_WIDTH);
        let layer = SettingsPopoverLayer::default();
        assert!(!layer.close_atmospheres());
        layer.show_atmospheres(true);
        assert!(layer.close_atmospheres() && !layer.close_atmospheres());
    }

    #[::core::prelude::v1::test]
    fn retro_tv_is_only_lines_and_weighs_less_in_light_mode() {
        assert_eq!(atmosphere_layer_opacity(&AtmospherePreset::RetroTv, 100), 0.0);
        assert!((retro_line_alpha(15, true) - 0.15).abs() < 0.001);
        assert!((retro_line_alpha(15, false) - 0.07).abs() < 0.004);
        assert_eq!(RETRO_LEVELS.map(|(level, _)| level), [0, 10, 15, 20, 36]);
        assert_eq!(retro_line_alpha(0, true), 0.0);
    }

    #[::core::prelude::v1::test]
    fn atmosphere_alpha_is_subtle_and_zero_at_zero_intensity() {
        assert_eq!(effective_alpha(0), 0.0);
        assert!(effective_alpha(100) <= 0.35);
        assert!(effective_alpha(40) < effective_alpha(100));
        assert_eq!(effective_alpha(180), 0.35);
    }
}
