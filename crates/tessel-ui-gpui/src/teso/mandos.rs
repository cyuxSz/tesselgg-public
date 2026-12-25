//! Mandos que sostiene un Teso, centrados en el origen. El tipo llega como dato.

use super::dibujo::{hex, TINTA};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mando {
    Teclado,
    Xbox,
    PlayStation,
    Nintendo,
    Generico,
    Telefono,
}

const ROJO: &str = "#d92c54";
const AZUL: &str = "#3e78c9";
const VERDE: &str = "#3aa88a";
const AMARILLO: &str = "#f2b632";

fn palanca(x: f32, y: f32) -> String {
    format!(
        r##"<circle cx="{x}" cy="{y}" r="7.500" fill="{}"/><circle cx="{x}" cy="{y}" r="4.500" fill="#7468a8"/>"##,
        hex(TINTA)
    )
}

fn cruceta(x: f32, y: f32, color: &str) -> String {
    format!(
        r#"<path transform="translate({x} {y})" d="M-2.500-8H2.500V-2.500H8V2.500H2.500V8H-2.500V2.500H-8V-2.500H-2.500Z" fill="{color}"/>"#
    )
}

/// Cuatro botones en rombo: arriba, derecha, abajo, izquierda.
fn botones(x: f32, y: f32, colores: [&str; 4]) -> String {
    [(0., -6.), (6., 0.), (0., 6.), (-6., 0.)]
        .iter()
        .zip(colores)
        .map(|((dx, dy), c)| {
            format!(r#"<circle cx="{}" cy="{}" r="3.200" fill="{c}"/>"#, x + dx, y + dy)
        })
        .collect()
}

impl Mando {
    pub const TODOS: [Self; 6] = [
        Self::Teclado,
        Self::Xbox,
        Self::PlayStation,
        Self::Nintendo,
        Self::Generico,
        Self::Telefono,
    ];

    pub fn nombre(self, idioma: crate::idioma::Idioma) -> &'static str {
        match self {
            Self::Teclado => crate::idioma::mandos::MANDO_TECLADO.get(idioma),
            Self::Xbox => "Xbox",
            Self::PlayStation => "PlayStation",
            Self::Nintendo => "Nintendo",
            Self::Generico => crate::idioma::mandos::MANDO_GENERICO.get(idioma),
            Self::Telefono => crate::idioma::mandos::MANDO_TELEFONO.get(idioma),
        }
    }

    /// Dibujo de unos 104 × 46, con los controles en el centro para que las patas no los tapen.
    pub(super) fn svg(self, color: u32) -> String {
        let c = hex(color);
        let k = hex(TINTA);
        let borde = format!(r#"stroke="{k}" stroke-width="4" stroke-linejoin="round""#);
        match self {
            Self::Teclado => {
                // WASD resaltado, también sobre un teclado amarillo.
                let resaltado = if color == 0xF2B632 { ROJO } else { AMARILLO };
                let teclas: String = (0..24)
                    .map(|i| {
                        let (fila, columna) = (i / 8, i % 8);
                        let wasd = i == 2 || (9..12).contains(&i);
                        format!(
                            r#"<rect x="{}" y="{}" width="9" height="8" rx="2" fill="{}"/>"#,
                            -46.5 + columna as f32 * 12.,
                            -15.5 + fila as f32 * 11.5,
                            if wasd { resaltado } else { "#ffffff" }
                        )
                    })
                    .collect();
                format!(
                    r#"<rect x="-53" y="-21" width="106" height="42" rx="7" fill="{c}" {borde}/>{teclas}"#
                )
            }
            Self::Xbox => format!(
                r##"<path d="M-32-20H32C44-20 51 0 52 13C52 25 40 26 33 18L28 14H-28L-33 18C-40 26-52 25-52 13C-51 0-44-20-32-20Z" fill="{c}" {borde}/><circle cy="-12" r="3.500" fill="#ffffff"/>{}{}{}{}"##,
                palanca(-27., -7.),
                cruceta(-12., 4., "#ffffff"),
                palanca(12., 4.),
                botones(27., -7., [AMARILLO, ROJO, VERDE, AZUL]).replace(
                    "/>",
                    &format!(r#" stroke="{k}" stroke-width="1.200"/>"#)
                ),
            ),
            Self::PlayStation => format!(
                r##"<path d="M-34-20H34C45-20 51 2 52 15C52 27 39 27 34 18L30 12H-30L-34 18C-39 27-52 27-52 15C-51 2-45-20-34-20Z" fill="#ffffff" {borde}/><path d="M-15-18H15L12-6H-12Z" fill="{c}" stroke="{k}" stroke-width="2" stroke-linejoin="round"/>{}{}{}{}"##,
                cruceta(-28., -7., &k),
                botones(28., -7., [VERDE, ROJO, AZUL, "#e07a9b"]),
                palanca(-13., 5.),
                palanca(13., 5.),
            ),
            Self::Nintendo => format!(
                r##"<rect x="-20" y="-17" width="40" height="34" fill="#574c86" {borde}/><path d="M-18-21V21H-40Q-52 21-52 9V-9Q-52-21-40-21Z" fill="{AZUL}" {borde}/><path d="M18-21V21H40Q52 21 52 9V-9Q52-21 40-21Z" fill="{ROJO}" {borde}/><circle cx="-6" cy="0" r="3" fill="#ffffff"/><circle cx="6" cy="0" r="3" fill="#ffffff"/>{}{}{}{}"##,
                palanca(-29., -9.),
                botones(-29., 9., ["#ffffff"; 4]),
                botones(29., -9., ["#ffffff"; 4]),
                palanca(29., 9.),
            ),
            Self::Generico => format!(
                r##"<rect x="-52" y="-18" width="104" height="36" rx="18" fill="{c}" {borde}/><g fill="#ffffff"><rect x="-10" y="-2" width="8" height="4" rx="2"/><rect x="2" y="-2" width="8" height="4" rx="2"/></g>{}<g stroke="{k}" stroke-width="2"><circle cx="21" cy="5" r="5" fill="{AMARILLO}"/><circle cx="31" cy="-5" r="5" fill="#ffffff"/></g>"##,
                cruceta(-26., 0., "#ffffff"),
            ),
            Self::Telefono => format!(
                r##"<rect x="-53" y="-22" width="106" height="44" rx="9" fill="{k}" {borde}/><rect x="-46" y="-17" width="92" height="34" rx="4" fill="{c}"/><circle cx="-24" cy="2" r="11" fill="#ffffff" opacity=".4"/><circle cx="-24" cy="2" r="5" fill="#ffffff"/><path d="M-4-7L7 0L-4 7Z" fill="#ffffff"/>{}"##,
                botones(25., 2., ["#ffffff"; 4]),
            ),
        }
    }
}
