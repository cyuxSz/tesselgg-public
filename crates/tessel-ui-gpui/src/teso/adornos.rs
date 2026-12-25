//! Adornos libres: su dibujo, dónde aparecen y cuánto ocupan.

use super::dibujo::{estrella, hex, linea, TINTA};
use crate::idioma::{self, Par};

pub struct AdornoInfo {
    pub nombre: Par,
    pub lugar: (i16, i16),
    pub color: u8,
    /// Caja que ocupa sin girar: x0, y0, x1, y1.
    pub caja: (f32, f32, f32, f32),
    /// Recibe el color y el grosor del trazo.
    dibujo: fn(&str, f32) -> String,
}

impl AdornoInfo {
    /// El grosor se compensa con la escala para que todos los trazos se vean iguales.
    pub fn svg(&self, color: u32, escala: f32) -> String {
        (self.dibujo)(&hex(color), (4. / escala).clamp(2.2, 6.))
    }
}

fn borde(t: f32) -> String {
    format!(r#"stroke="{}" stroke-width="{t:.1}" stroke-linejoin="round""#, hex(TINTA))
}

fn puntos(centros: &[(f32, f32)], r: f32, color: &str) -> String {
    centros
        .iter()
        .map(|(x, y)| format!(r#"<circle cx="{x}" cy="{y}" r="{r}" fill="{color}"/>"#))
        .collect()
}

macro_rules! adorno {
    ($nombre:expr, $lugar:expr, $color:literal, $caja:expr, $dibujo:expr) => {
        AdornoInfo {
            nombre: $nombre,
            lugar: $lugar,
            color: $color,
            caja: $caja,
            dibujo: $dibujo,
        }
    };
}

/// El orden es parte del código para compartir: los nuevos van al final.
pub static ADORNOS: [AdornoInfo; 18] = [
    adorno!(idioma::teso::ADORNO_CORONA, (0, -46), 3, (-31., -23., 31., 19.), |c, t| format!(
        r#"<path d="M-24 16L-28-13L-13-2L0-20L13-2L28-13L24 16Z" fill="{c}" {}/>{}"#,
        borde(t),
        puntos(&[(-12., 8.), (0., 8.), (12., 8.)], 2.6, &hex(TINTA))
    )),
    adorno!(idioma::teso::ADORNO_ANTENAS, (0, -48), 0, (-28., -23., 28., 20.), |c, t| {
        let b = borde(t);
        linea("M-8 18L-20-10M8 18L20-10", TINTA, t * 1.25)
            + &format!(
                r#"<circle cx="-20" cy="-14" r="7" fill="{c}" {b}/><circle cx="20" cy="-14" r="7" fill="{c}" {b}/>"#
            )
    }),
    adorno!(idioma::teso::ADORNO_AUDIFONOS, (0, -4), 0, (-65., -44., 65., 38.), |c, t| {
        let b = borde(t);
        format!(
            r#"<path d="M-54 10C-56-52 56-52 54 10" fill="none" stroke="{}" stroke-width="{:.1}"/><path d="M-54 10C-56-52 56-52 54 10" fill="none" stroke="{c}" stroke-width="{:.1}"/><rect x="-63" y="-4" width="17" height="30" rx="8" fill="{c}" {b}/><rect x="46" y="-4" width="17" height="30" rx="8" fill="{c}" {b}/>"#,
            hex(TINTA),
            t * 2.7,
            t * 0.9
        ) + &linea("M-54 28Q-50 38-30 36", TINTA, t)
    }),
    adorno!(idioma::teso::ADORNO_MONO, (32, -34), 0, (-23., -16., 23., 16.), |c, t| {
        let b = borde(t);
        format!(
            r#"<path d="M0 0L-20-13V13ZM0 0L20-13V13Z" fill="{c}" {b}/><circle r="6" fill="{c}" {b}/>"#
        )
    }),
    adorno!(idioma::teso::ADORNO_GORRA, (-2, -36), 1, (-35., -24., 60., 20.), |c, t| {
        let b = borde(t);
        format!(
            r#"<path d="M8 8Q34 1 53 9Q57 17 48 17H8Z" fill="{c}" {b}/><path d="M-32 15C-34-26 32-28 32 15Q0 8-32 15Z" fill="{c}" {b}/><circle cx="0" cy="-17" r="3.6" fill="{}"/>"#,
            hex(TINTA)
        )
    }),
    adorno!(idioma::teso::ADORNO_FIESTA, (0, -50), 4, (-21., -36., 21., 28.), |c, t| {
        format!(
            r##"<path d="M-18 22L0-26L18 22Q0 30-18 22Z" fill="{c}" {}/>{}<circle cy="-27" r="6.5" fill="#ffffff" {}/>"##,
            borde(t),
            linea("M-8 4L6 0M-12 16L11 10", 0xFFFFFF, 4.),
            borde(t)
        )
    }),
    adorno!(idioma::teso::ADORNO_AUREOLA, (0, -62), 3, (-32., -14., 32., 14.), |c, t| {
        let anillo = |color: &str, w: f32| {
            format!(
                r#"<ellipse rx="26" ry="8" fill="none" stroke="{color}" stroke-width="{w:.1}"/>"#
            )
        };
        anillo(&hex(TINTA), 5. + 2. * t) + &anillo(c, 5.)
    }),
    adorno!(idioma::teso::ADORNO_CUERNOS, (0, -40), 0, (-45., -25., 45., 15.), |c, t| format!(
        r#"<path d="M-38 12Q-46-14-24-22Q-28-4-18 8ZM38 12Q46-14 24-22Q28-4 18 8Z" fill="{c}" {}/>"#,
        borde(t)
    )),
    adorno!(idioma::teso::ADORNO_LENTES, (0, 4), 6, (-47., -18., 47., 18.), |c, t| format!(
        r##"<g fill="#ffffff" fill-opacity=".12" stroke="{c}" stroke-width="{:.1}" stroke-linecap="round"><circle cx="-19" r="14.500"/><circle cx="19" r="14.500"/><path d="M-4.500-1H4.500M-33.500-2L-45-6M33.500-2L45-6"/></g>"##,
        t * 1.15
    )),
    adorno!(idioma::teso::ADORNO_BIGOTE, (0, 25), 6, (-37., -12., 37., 14.), |c, _| format!(
        r#"<path d="M0-3C-8-12-22-8-24 2C-30 5-34 2-36-3C-36 14-10 14 0 5C10 14 36 14 36-3C34 2 30 5 24 2C22-8 8-12 0-3Z" fill="{c}"/>"#
    )),
    adorno!(idioma::teso::ADORNO_PANUELO, (0, 42), 0, (-48., -10., 48., 32.), |c, t| format!(
        r##"<path d="M-45-6Q0 10 45-6V5Q24 14 0 30Q-24 14-45 5Z" fill="{c}" {}/>{}"##,
        borde(t),
        puntos(&[(-24., 7.), (0., 11.), (0., 20.), (24., 7.)], 2.4, "#ffffff")
    )),
    adorno!(idioma::teso::ADORNO_ESTRELLA, (-50, -58), 3, (-18., -18., 18., 18.), |c, t| estrella(
        0., 0., 15., c, t
    )),
    adorno!(idioma::teso::ADORNO_CORAZON, (50, -58), 0, (-20., -15., 20., 20.), |c, t| format!(
        r#"<path d="M0 17L-15 2A9.500 9.500 0 0 1 0-9A9.500 9.500 0 0 1 15 2Z" fill="{c}" {}/>"#,
        borde(t)
    )),
    adorno!(idioma::teso::ADORNO_RAYO, (52, -52), 3, (-17., -25., 17., 25.), |c, t| format!(
        r#"<path d="M5-22L-14 4H-2L-6 22L14-6H2Z" fill="{c}" {}/>"#,
        borde(t)
    )),
    adorno!(idioma::teso::ADORNO_FLOR, (-34, -34), 5, (-20., -20., 20., 20.), |c, t| {
        let petalos: String = (0..5)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 5.;
                format!(r#"<circle cx="{:.1}" cy="{:.1}" r="7.500"/>"#, a.sin() * 10., -a.cos() * 10.)
            })
            .collect();
        // El centro tapa las uniones de los pétalos.
        format!(
            r##"<g fill="{c}" {}>{petalos}</g><circle r="9" fill="{c}"/><circle r="5.500" fill="#f2b632"/>"##,
            borde(t)
        )
    }),
    adorno!(idioma::teso::ADORNO_DADO, (52, 32), 0, (-18., -18., 18., 18.), |c, t| format!(
        r#"<rect x="-15" y="-15" width="30" height="30" rx="7" fill="{c}" {}/>{}"#,
        borde(t),
        puntos(&[(-7., -7.), (7., 7.), (0., 0.), (7., -7.), (-7., 7.)], 2.8, "#ffffff")
    )),
    adorno!(idioma::teso::ADORNO_PEZ, (-48, 36), 1, (-23., -14., 27., 14.), |c, t| format!(
        r#"<path d="M-20 0Q-4-16 12-1L24-10V10L12 1Q-4 16-20 0Z" fill="{c}" {}/><circle cx="-9" cy="-2" r="2.500" fill="{}"/>"#,
        borde(t),
        hex(TINTA)
    )),
    adorno!(idioma::teso::ADORNO_CURITA, (-32, -18), 7, (-20., -16., 20., 16.), |c, t| format!(
        r#"<g transform="rotate(-24)"><rect x="-17" y="-7" width="34" height="14" rx="7" fill="{c}" {}/>{}</g>"#,
        borde(t),
        puntos(&[(-3., -2.5), (3., -2.5), (-3., 2.5), (3., 2.5)], 1.4, &hex(TINTA))
    )),
];
