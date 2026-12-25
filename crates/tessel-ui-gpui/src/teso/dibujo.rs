//! Dibujo de un Teso en SVG. Medidas en unidades del lienzo; todos los contornos miden 4.

use super::{
    adornos::ADORNOS,
    mandos::Mando,
    modelo::{Parte, Teso, COLORES, PELAJES},
};

pub(super) const TINTA: u32 = 0x211C38;
/// Radio de las esquinas del cuadro, como parte de su lado.
pub const ESQUINA: f32 = 0.24;
const ROJO: u32 = 0xD92C54;
const ROSA: u32 = 0xE07A9B;
const AMARILLO: u32 = 0xF2B632;

/// Qué se ve del Teso.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Vista {
    /// Cabeza y hombros.
    Busto,
    /// De cuerpo entero, con su mando.
    Mando(Mando),
    /// Busto con el recuadro del adorno elegido.
    Editor(Option<usize>),
}

impl Vista {
    /// Esquina superior izquierda y lado del cuadro visible.
    pub fn marco(self) -> (f32, f32, f32) {
        match self {
            Self::Busto | Self::Editor(_) => (-71., -86., 142.),
            Self::Mando(_) => (-94., -88., 188.),
        }
    }
}

pub(super) fn hex(color: u32) -> String {
    format!("#{color:06x}")
}

pub(super) fn linea(d: &str, color: u32, grosor: f32) -> String {
    format!(
        r#"<path d="{d}" fill="none" stroke="{}" stroke-width="{grosor:.1}" stroke-linecap="round" stroke-linejoin="round"/>"#,
        hex(color)
    )
}

pub(super) fn estrella(x: f32, y: f32, r: f32, color: &str, borde: f32) -> String {
    let puntos: Vec<String> = (0..10)
        .map(|i| {
            let a = (i as f32 * 36. - 90.).to_radians();
            let q = if i % 2 == 1 { r * 0.52 } else { r };
            format!("{:.1} {:.1}", x + q * a.cos(), y + q * a.sin())
        })
        .collect();
    format!(
        r#"<path d="M{}Z" fill="{color}" stroke="{}" stroke-width="{borde:.1}" stroke-linejoin="round"/>"#,
        puntos.join("L"),
        hex(TINTA)
    )
}

fn mezcla(a: u32, b: u32, t: f32) -> u32 {
    [16, 8, 0].iter().fold(0, |total, shift| {
        let canal = |c: u32| ((c >> shift) & 255) as f32;
        total | (((canal(a) + (canal(b) - canal(a)) * t).round() as u32) << shift)
    })
}

fn oscuro(c: u32) -> bool {
    (c >> 16) * 30 + (c >> 8 & 255) * 59 + (c & 255) * 11 < 12000
}

/// Trazo que se distingue sobre ese color.
fn tinta_sobre(c: u32) -> u32 {
    if oscuro(c) { 0xFFFFFF } else { TINTA }
}

/// Une varias formas en una sola silueta: primero el contorno de todas y luego los rellenos.
fn unidas(formas: &str, color: u32) -> String {
    format!(
        r#"<g fill="{t}" stroke="{t}" stroke-width="8" stroke-linejoin="round">{formas}</g><g fill="{}">{formas}</g>"#,
        hex(color),
        t = hex(TINTA)
    )
}

/// La forma y su reflejo.
fn a_los_lados(forma: &str) -> String {
    format!(r#"{forma}<g transform="scale(-1 1)">{forma}</g>"#)
}

fn camino(d: &str) -> String {
    format!(r#"<path d="{d}"/>"#)
}

fn con_borde(d: &str, color: u32) -> String {
    format!(
        r#"<path d="{d}" fill="{}" stroke="{}" stroke-width="4" stroke-linejoin="round"/>"#,
        hex(color),
        hex(TINTA)
    )
}

// ---- Piezas ----

const CUERPO: &str =
    "M-40 26C-58 36-67 56-67 76C-67 90-58 95-44 95H44C58 95 67 90 67 76C67 56 58 36 40 26Z";

const CABEZAS: [&str; 5] = [
    // Gato
    "M0-37C30-37 51-22 53 4C54 29 34 44 0 44C-34 44-54 29-53 4C-51-22-30-37 0-37Z",
    // Perro
    "M0-38C28-38 46-25 48-1C49 12 46 20 44 28C39 41 21 46 0 46C-21 46-39 41-44 28C-46 20-49 12-48-1C-46-25-28-38 0-38Z",
    // Conejo
    "M0-35C25-35 42-21 47 2C54 30 32 45 0 45C-32 45-54 30-47 2C-42-21-25-35 0-35Z",
    // Oso
    "M0-39C33-39 54-20 54 6C54 31 32 45 0 45C-32 45-54 31-54 6C-54-20-33-39 0-39Z",
    // Zorro
    "M0-36C28-36 49-24 54-3C57 10 47 20 37 28C24 39 11 47 0 47C-11 47-24 39-37 28C-47 20-57 10-54-3C-49-24-28-36 0-36Z",
];

const MECHONES: &str = "M44-4L61 5L52 12L61 21L49 24L47 34L24 32Z";

/// Lado derecho de cada oreja: contorno, interior y si cae por delante de la cabeza.
struct Oreja {
    forma: &'static str,
    interior: &'static str,
    delante: bool,
}

const PUNTIAGUDA: Oreja = Oreja {
    forma: "M6-20L34-59Q42-68 46-57L46 4Z",
    interior: "M19-22L36-52Q39.500-56 41-50.500L42-4Z",
    delante: false,
};
const DOBLADA: Oreja = Oreja {
    forma: "M13-38Q34-53 48-32Q53-22 50-7Q44-12 38-13Q24-20 13-38Z",
    interior: "",
    delante: true,
};

/// Orejas izquierda y derecha.
fn orejas(indice: u8) -> [Oreja; 2] {
    let par = |forma, interior, delante| {
        [(); 2].map(|()| Oreja {
            forma,
            interior,
            delante,
        })
    };
    match indice {
        0 => [PUNTIAGUDA, PUNTIAGUDA],
        1 => par(
            "M18-34A19 19 0 1 1 52-18L30 0Z",
            "M28-36A10.500 10.500 0 0 1 47-28L34-8Z",
            false,
        ),
        2 => [DOBLADA, DOBLADA],
        3 => par(
            "M6-20L38-68Q44-80 47-67L46 4Z",
            "M20-22L38-56Q41-60 42-54L42-4Z",
            false,
        ),
        4 => [PUNTIAGUDA, DOBLADA],
        5 => par(
            "M28-35Q48-46 58-24Q68 4 61 23Q54 35 46 25Q42 8 37-8Q34-22 28-35Z",
            "",
            true,
        ),
        6 => par(
            "M5-26C1-58 7-81 21-81C37-81 40-56 36-20Z",
            "M13-20C12-56 15-71 21-71C28-71 30-54 28-20Z",
            false,
        ),
        _ => par(
            "M3-22L36-64Q46-74 50-61L46 6Z",
            "M18-22L38-55Q42-60 44-54L43-4Z",
            false,
        ),
    }
}

/// Las dos orejas de atrás o de delante, con la izquierda reflejada.
fn por_oreja(indice: u8, delante: bool, forma: impl Fn(&Oreja) -> String) -> String {
    let [izquierda, derecha] = orejas(indice);
    let mut svg = String::new();
    if izquierda.delante == delante {
        svg += &format!(r#"<g transform="scale(-1 1)">{}</g>"#, forma(&izquierda));
    }
    if derecha.delante == delante {
        svg += &forma(&derecha);
    }
    svg
}

fn melena() -> String {
    let rizos: String = (0..16)
        .map(|i| {
            let a = (i as f32 * 22.5).to_radians();
            format!(r#"<circle cx="{:.1}" cy="{:.1}" r="13"/>"#, a.cos() * 51., 4. + a.sin() * 46.)
        })
        .collect();
    format!(r#"<ellipse cy="4" rx="50" ry="46"/>{rizos}"#)
}

fn pelo(indice: u8, color: u32) -> String {
    match indice {
        1 => con_borde(
            "M-33-29C-24-47 24-47 33-29C31-19 24-14 18-22C13-10 4-10 0-20C-4-10-13-10-18-22C-24-14-31-19-33-29Z",
            color,
        ),
        2 => con_borde(
            "M-13-31C-19-47-6-60 9-61C3-54 7-49 16-51C11-44 16-39 13-31Q0-25-13-31Z",
            color,
        ),
        3 => con_borde(
            "M-12-30L-19-49L-7-45L0-64L7-45L19-49L12-30Q0-23-12-30Z",
            color,
        ),
        4 => {
            let rizos = [(-24, -29, 10), (-9, -37, 12), (9, -37, 12), (24, -29, 10)]
                .map(|(x, y, r)| format!(r#"<circle cx="{x}" cy="{y}" r="{r}"/>"#))
                .concat();
            // Borde de 4, como el de las piezas sueltas.
            unidas(&rizos, color).replace(r#"stroke-width="8""#, r#"stroke-width="4""#)
                + &linea("M-13-36Q-8-42-5-36M6-36Q10-42 13-36", tinta_sobre(color), 2.5)
        }
        _ => String::new(),
    }
}

fn manchas(indice: u8, color: u32) -> String {
    let c = hex(color);
    match indice {
        1 => format!(
            r#"<path d="M-60-4C-46-20-14-20 0-8C14-20 46-20 60-4C56 20 26 25 8 15Q0 10-8 15C-26 25-56 20-60-4Z" fill="{c}"/>"#
        ),
        2 => format!(r#"<ellipse cx="25" cy="0" rx="23" ry="21" fill="{c}"/>"#),
        3 => linea(
            "M0-42V-20M-15-42V-24M15-42V-24M-60 14L-42 13M-60 27L-40 23M60 14L42 13M60 27L40 23",
            color,
            6.5,
        ),
        4 => format!(r#"<rect y="-90" width="80" height="150" fill="{c}"/>"#),
        5 => [(-31, -21, 8), (35, -17, 7), (43, 22, 7), (-41, 25, 8), (3, -27, 5)]
            .map(|(x, y, r)| format!(r#"<circle cx="{x}" cy="{y}" r="{r}" fill="{c}"/>"#))
            .concat(),
        6 => format!(r#"<path d="M-11-50H11L6 6Q0 13-6 6Z" fill="{c}"/>"#),
        _ => String::new(),
    }
}

fn manchas_del_cuerpo(indice: u8, color: u32) -> String {
    let c = hex(color);
    match indice {
        3 => linea("M-72 58L-55 60M-72 72L-55 73M72 58L55 60M72 72L55 73", color, 6.5),
        4 => format!(r#"<rect y="20" width="80" height="80" fill="{c}"/>"#),
        5 => format!(
            r#"<circle cx="-57" cy="58" r="8" fill="{c}"/><circle cx="58" cy="80" r="8" fill="{c}"/>"#
        ),
        _ => String::new(),
    }
}

/// Color sobre el que queda un ojo: su trazo debe distinguirse también sobre las manchas.
fn bajo_el_ojo(teso: &Teso, derecho: bool) -> u32 {
    let cubierto = match teso.parte(Parte::Manchas) {
        1 => true,
        2 | 4 => derecho,
        _ => false,
    };
    pelaje(teso, if cubierto { Parte::ColorManchas } else { Parte::Color })
}

fn ojo(indice: u8, derecho: bool, fondo: u32) -> String {
    let tinta = tinta_sobre(fondo);
    // Sobre pelaje oscuro el ojo sigue siendo oscuro, con un aro claro.
    let globo = |r: f32| {
        let aro = if tinta == TINTA { 0. } else { 3. };
        format!(
            r##"<circle r="{r}" fill="{}" stroke="#ffffff" stroke-width="{aro}"/>"##,
            hex(TINTA)
        )
    };
    // Hacia fuera de la cara.
    let s = if derecho { 1. } else { -1. };
    let dibujo = match indice {
        0 => globo(8.5),
        1 => {
            globo(11.)
                + r##"<g fill="#ffffff"><circle cx="3.500" cy="-4" r="4"/><circle cx="-4" cy="4" r="2"/></g>"##
        }
        2 => linea("M-9 3C-5.500-6 5.500-6 9 3", tinta, 5.),
        3 => linea("M-9-2C-5.500 7 5.500 7 9-2", tinta, 5.),
        4 => linea("M-9 0H9", tinta, 5.),
        5 => estrella(0., 0., 11.5, &hex(AMARILLO), 2.5),
        6 => format!(
            r#"<path d="M0 10L-10 0A5.700 5.700 0 0 1 0-6.500A5.700 5.700 0 0 1 10 0Z" fill="{}" stroke="{}" stroke-width="2.500" stroke-linejoin="round"/>"#,
            hex(ROJO),
            hex(TINTA)
        ),
        7 => format!(r#"<g transform="translate(0 2)">{}</g>"#, globo(7.5))
            + &linea(&format!("M{} -11L{} -4", 11. * s, -9. * s), tinta, 4.5),
        8 => format!(
            r##"<path d="M{} -5H{}M{} -4L{} -8" stroke="{t}" stroke-width="4" stroke-linecap="round"/><rect x="-14.500" y="-11" width="29" height="21" rx="7" fill="{t}" stroke="{}" stroke-width="1.500"/><path d="M-7 3L1-5" stroke="#ffffff" stroke-opacity=".75" stroke-width="3.500" stroke-linecap="round"/>"##,
            -14. * s,
            -19. * s,
            14. * s,
            26. * s,
            hex(mezcla(TINTA, 0xFFFFFF, 0.35)),
            t = hex(TINTA),
        ),
        9 => linea("M-6.500-6.500L6.500 6.500M6.500-6.500L-6.500 6.500", tinta, 5.),
        10 => format!(
            r#"<circle r="10" fill="{}" stroke="{}" stroke-width="2.500"/><ellipse rx="3" ry="7.500" fill="{}"/>"#,
            hex(AMARILLO),
            hex(TINTA),
            hex(TINTA)
        ),
        _ => linea(
            "M0 0C2.500-2.500 5 1.500 2 4S-6.500 3.500-5.500-2.500S4-9 8-3S7 9 1 10",
            tinta,
            3.2,
        ),
    };
    format!(r#"<g transform="translate({} 3)">{dibujo}</g>"#, 19. * s)
}

/// Zona clara de la cara. La nariz y la boca siempre van encima, así que siempre contrastan.
fn hocico(especie: u8, color: u32) -> String {
    let c = hex(mezcla(color, 0xFFFFFF, 0.7));
    match especie {
        4 => format!(
            r#"<path d="M-64 17C-46 12-27 15-15 20Q-7 11 0 11Q7 11 15 20C27 15 46 12 64 17V60H-64Z" fill="{c}"/>"#
        ),
        _ => {
            let (cy, rx, ry) = [(26, 21, 13), (27, 25, 16), (27, 19, 13), (26, 24, 15)]
                [usize::from(especie.min(3))];
            format!(r#"<ellipse cy="{cy}" rx="{rx}" ry="{ry}" fill="{c}"/>"#)
        }
    }
}

fn nariz(especie: u8) -> String {
    match especie {
        0 | 2 => format!(
            r#"<path d="M-4.500 15.500H4.500L0 20Z" fill="{c}" stroke="{c}" stroke-width="3.500" stroke-linejoin="round"/>"#,
            c = hex(if especie == 0 { ROJO } else { ROSA })
        ),
        _ => format!(
            r##"<ellipse cy="17.500" rx="7.500" ry="5.500" fill="{}"/><ellipse cx="-2" cy="15.500" rx="2.500" ry="1.300" fill="#ffffff" opacity=".8"/>"##,
            hex(TINTA)
        ),
    }
}

fn boca(indice: u8) -> String {
    const SONRISA: &str = "M0 22V26M-10 26Q-5 33 0 26Q5 33 10 26";
    let k = hex(TINTA);
    let risa = format!(
        r#"<path d="M-13 26H13Q12 38 0 38T-13 26Z" fill="{k}" stroke="{k}" stroke-width="3" stroke-linejoin="round"/>"#
    );
    match indice {
        0 => linea("M0 22V27M-5 28.500H5", TINTA, 3.5),
        1 => linea(SONRISA, TINTA, 3.5),
        2 => format!(r#"<ellipse cy="31" rx="5" ry="5.500" fill="{k}"/>"#),
        3 => format!(
            r#"<path d="M-6 28H6V33A6 6 0 0 1-6 33Z" fill="{}" stroke="{k}" stroke-width="2.500"/>"#,
            hex(ROJO)
        ) + &linea("M0 22V27M-10 27H10", TINTA, 3.5),
        4 => format!(
            r##"<path d="M3 29L10 27L7.500 36Z" fill="#ffffff" stroke="{k}" stroke-width="2" stroke-linejoin="round"/>"##
        ) + &linea(SONRISA, TINTA, 3.5),
        5 => risa
            + &format!(
                r##"<path d="M-11 27H11V30H-11Z" fill="#ffffff"/><ellipse cy="36" rx="5.500" ry="2.200" fill="{}"/>"##,
                hex(ROSA)
            ),
        _ => format!(
            r##"<path d="M-5 28H5V36H-5Z" fill="#ffffff" stroke="{k}" stroke-width="2.200" stroke-linejoin="round"/>"##
        ) + &linea("M0 28V35", TINTA, 1.8)
            + &linea(SONRISA, TINTA, 3.5),
    }
}

fn mejillas(indice: u8, tinta: u32) -> String {
    match indice {
        1 => a_los_lados(&linea("M30 22L42 19M30 29L40 30", tinta, 3.)),
        2 => a_los_lados(&format!(
            r##"<ellipse cx="36" cy="20" rx="8" ry="5" fill="#f2688f" opacity=".7"/>"##
        )),
        3 => a_los_lados(&format!(
            r#"<g fill="{}"><circle cx="33" cy="19" r="2"/><circle cx="40" cy="18" r="2"/><circle cx="36" cy="25" r="2"/></g>"#,
            hex(tinta)
        )),
        _ => String::new(),
    }
}

/// Fondo para un marco de esquina `(x, y)` y lado `l`.
fn fondo(indice: u8, color: u32, (x, y, l): (f32, f32, f32)) -> String {
    let c = if oscuro(color) || color != COLORES[7].0 { "#ffffff" } else { "#c9a978" };
    let (cx, cy) = (x + l / 2., y + l / 2.);
    let figuras = match indice {
        1 => (0..72)
            .map(|i| {
                let (fila, columna) = (i / 8, i % 8);
                format!(
                    r#"<circle cx="{:.1}" cy="{:.1}" r="4"/>"#,
                    x + 4. + columna as f32 * 26. + (fila % 2) as f32 * 13.,
                    y + 6. + fila as f32 * 23.
                )
            })
            .collect(),
        2 => (0..8)
            .map(|i| {
                let punto = |grados: f32| {
                    let a = grados.to_radians();
                    format!("{:.1} {:.1}", cx + a.cos() * l, cy + a.sin() * l)
                };
                let a = i as f32 * 45.;
                format!(r#"<path d="M{cx} {cy}L{}L{}Z"/>"#, punto(a), punto(a + 22.5))
            })
            .collect(),
        3 => (0..64)
            .filter(|i| (i % 8 * 5 + i / 8 * 3) % 4 < 2)
            .map(|i| {
                format!(
                    r#"<rect x="{}" y="{}" width="21" height="21" rx="5" opacity="{}"/>"#,
                    x + 1. + (i % 8) as f32 * 24.,
                    y + 1. + (i / 8) as f32 * 24.,
                    if (i + i / 8) % 2 == 0 { 1. } else { 0.55 }
                )
            })
            .collect(),
        4 => (0..6)
            .map(|i| {
                let a = x - l + i as f32 * 62.;
                format!(
                    r#"<path d="M{a} {}L{} {y}H{}L{} {}Z"/>"#,
                    y + l,
                    a + l,
                    a + l + 30.,
                    a + 30.,
                    y + l
                )
            })
            .collect(),
        5 => format!(r#"<circle cx="{cx}" cy="{cy}" r="{}"/>"#, l * 0.43),
        _ => String::new(),
    };
    format!(
        r#"<rect x="{x}" y="{y}" width="{l}" height="{l}" fill="{}"/><g fill="{c}" fill-opacity=".22">{figuras}</g>"#,
        hex(color)
    )
}

fn cola(especie: u8, color: u32) -> String {
    let (d, grosor) = match especie {
        0 => ("M56 84C84 86 84 62 76 48", 12.),
        1 => ("M58 76Q74 72 76 54", 13.),
        4 => ("M58 82C78 82 82 66 76 50", 22.),
        _ => return String::new(),
    };
    linea(d, TINTA, grosor + 8.) + &linea(d, color, grosor)
}

// ---- Montaje ----

fn pelaje(teso: &Teso, parte: Parte) -> u32 {
    PELAJES[usize::from(teso.parte(parte))].0
}

fn color_del_mando(teso: &Teso) -> u32 {
    // Tinta y Crema se confundirían con el contorno o con los botones.
    let fondo = teso.parte(Parte::ColorFondo);
    COLORES[if fondo < 6 { usize::from(fondo) } else { 0 }].0
}

/// Formas de la cabeza que comparten contorno: cráneo, orejas de atrás y mechones.
fn formas_de_cabeza(teso: &Teso) -> String {
    let mut formas = por_oreja(teso.parte(Parte::Orejas), false, |oreja| camino(oreja.forma));
    if teso.parte(Parte::Pelaje) == 1 {
        formas += &a_los_lados(&camino(MECHONES));
    }
    formas + &camino(CABEZAS[usize::from(teso.parte(Parte::Especie))])
}

fn cuerpo(teso: &Teso) -> String {
    let color = pelaje(teso, Parte::Color);
    let mut svg = unidas(&camino(CUERPO), color);
    svg += &format!(
        r#"<clipPath id="cuerpo"><path d="{CUERPO}"/></clipPath><g clip-path="url(#cuerpo)">{}"#,
        manchas_del_cuerpo(teso.parte(Parte::Manchas), pelaje(teso, Parte::ColorManchas))
    );
    if teso.parte(Parte::Pelaje) == 3 {
        svg += &format!(
            r#"<ellipse cy="62" rx="40" ry="40" fill="{}"/>"#,
            hex(mezcla(color, 0xFFFFFF, 0.7))
        );
    }
    svg + "</g>"
}

/// Todo lo que va dentro de la cara, sin la cabeza.
fn cara(teso: &Teso) -> String {
    let color = pelaje(teso, Parte::Color);
    let especie = teso.parte(Parte::Especie);
    let mut dentro = manchas(teso.parte(Parte::Manchas), pelaje(teso, Parte::ColorManchas));
    match teso.parte(Parte::Pelaje) {
        2 => {
            dentro += &a_los_lados(&linea(
                "M37-20Q43-26 45-18M42-6Q49-11 50-3M8-29Q14-35 17-28",
                mezcla(color, TINTA, 0.35),
                3.,
            ))
        }
        3 => {
            dentro += &format!(
                r#"<ellipse cy="40" rx="38" ry="20" fill="{}"/>"#,
                hex(mezcla(color, 0xFFFFFF, 0.7))
            )
        }
        _ => {}
    }
    dentro += &hocico(especie, color);
    // Las mejillas de zorro y las de pecho claro caen sobre la zona clara.
    let sobre_claro = especie == 4 || teso.parte(Parte::Pelaje) == 3;
    let tinta = if sobre_claro { TINTA } else { tinta_sobre(color) };
    dentro += &mejillas(teso.parte(Parte::Mejillas), tinta);
    for (parte, derecho) in [(Parte::OjoIzquierdo, false), (Parte::OjoDerecho, true)] {
        dentro += &ojo(teso.parte(parte), derecho, bajo_el_ojo(teso, derecho));
    }
    format!(
        r#"<clipPath id="cabeza">{}</clipPath><g clip-path="url(#cabeza)">{dentro}{}{}</g>"#,
        camino(CABEZAS[usize::from(especie)]),
        boca(teso.parte(Parte::Boca)),
        nariz(especie),
    )
}

fn cabeza(teso: &Teso) -> String {
    let color = pelaje(teso, Parte::Color);
    let interior = por_oreja(teso.parte(Parte::Orejas), false, |oreja| {
        format!(
            r#"<path d="{}" fill="{}" opacity=".6"/>"#,
            oreja.interior,
            hex(if color == PELAJES[5].0 { ROJO } else { ROSA })
        )
    });
    // El cráneo tapa la base de las orejas para que nazcan de la cabeza.
    let craneo = format!(
        r#"<path d="{}" fill="{}"/>"#,
        CABEZAS[usize::from(teso.parte(Parte::Especie))],
        hex(color)
    );
    unidas(&formas_de_cabeza(teso), color)
        + &interior
        + &craneo
        + &cara(teso)
        + &orejas_de_delante(teso)
}

fn orejas_de_delante(teso: &Teso) -> String {
    let [color, manchado] = [Parte::Color, Parte::ColorManchas].map(|p| pelaje(teso, p));
    // Un tono más oscuro, para que se lean sobre la cara.
    let tono = mezcla(color, TINTA, if oscuro(color) { 0.3 } else { 0.14 });
    let tono = if teso.parte(Parte::Manchas) == 1 { manchado } else { tono };
    por_oreja(teso.parte(Parte::Orejas), true, |oreja| con_borde(oreja.forma, tono))
}

fn adornos(teso: &Teso, elegido: Option<usize>) -> String {
    let mut svg = String::new();
    for (i, adorno) in teso.adornos().iter().enumerate() {
        let info = &ADORNOS[usize::from(adorno.tipo())];
        let escala = f32::from(adorno.tamano()) / 100.;
        let (x, y) = adorno.posicion();
        svg += &format!(
            r#"<g transform="translate({x} {y}) rotate({}) scale({} {escala})">{}"#,
            adorno.giro(),
            if adorno.espejo() { -escala } else { escala },
            info.svg(COLORES[usize::from(adorno.color())].0, escala)
        );
        if elegido == Some(i) {
            let (x0, y0, x1, y1) = info.caja;
            for (color, guiones) in [("#211c38", ""), ("#ffffff", r#"stroke-dasharray="5 4""#)] {
                svg += &format!(
                    r#"<rect x="{}" y="{}" width="{}" height="{}" rx="5" fill="none" stroke="{color}" stroke-width="{:.2}" {guiones}/>"#,
                    x0 - 3.,
                    y0 - 3.,
                    x1 - x0 + 6.,
                    y1 - y0 + 6.,
                    1.6 / escala
                );
            }
        }
        svg += "</g>";
    }
    svg
}

/// Mando centrado sobre el cuerpo y las dos patas por delante.
fn mando_en_patas(teso: &Teso, mando: Mando) -> String {
    let color = pelaje(teso, Parte::Color);
    let derecha = if teso.parte(Parte::Manchas) == 4 {
        pelaje(teso, Parte::ColorManchas)
    } else {
        color
    };
    let pata = |lado: f32, color: u32| {
        let brazo = format!("M{} 57L{} 73", 50. * lado, 48. * lado);
        let dedos = format!("M{} 74V79M{} 74V79", 45. * lado, 51. * lado);
        linea(&brazo, TINTA, 22.)
            + &linea(&brazo, color, 14.)
            + &linea(&dedos, tinta_sobre(color), 2.5)
    };
    format!(
        r#"<g transform="translate(0 68)">{}</g>{}{}"#,
        mando.svg(color_del_mando(teso)),
        pata(-1., color),
        pata(1., derecha)
    )
}

fn documento((x, y, l): (f32, f32, f32), lado: u32, dentro: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{lado}" height="{lado}" viewBox="{x} {y} {l} {l}">{dentro}</svg>"#
    )
}

/// El Teso dentro de su cuadro redondeado, a `lado` píxeles.
pub fn svg(teso: &Teso, vista: Vista, lado: u32) -> String {
    let marco @ (x, y, l) = vista.marco();
    let color_fondo = COLORES[usize::from(teso.parte(Parte::ColorFondo))].0;
    let mut dentro = fondo(teso.parte(Parte::Fondo), color_fondo, marco);
    if let Vista::Mando(_) = vista {
        dentro += r##"<ellipse cy="95" rx="78" ry="6" fill="#0a0716" opacity=".3"/>"##;
        dentro += &cola(teso.parte(Parte::Especie), pelaje(teso, Parte::Color));
    }
    dentro += &cuerpo(teso);
    if teso.parte(Parte::Pelo) == 5 {
        dentro += &unidas(&melena(), pelaje(teso, Parte::ColorPelo));
    }
    dentro += &cabeza(teso);
    dentro += &pelo(teso.parte(Parte::Pelo), pelaje(teso, Parte::ColorPelo));
    dentro += &adornos(teso, if let Vista::Editor(elegido) = vista { elegido } else { None });
    if let Vista::Mando(mando) = vista {
        dentro += &mando_en_patas(teso, mando);
    }
    documento(
        marco,
        lado,
        &format!(
            r#"<clipPath id="marco"><rect x="{x}" y="{y}" width="{l}" height="{l}" rx="{}"/></clipPath><g clip-path="url(#marco)">{dentro}</g>"#,
            l * ESQUINA
        ),
    )
}

/// Un adorno solo, para elegirlo en el editor.
pub fn svg_adorno(tipo: u8, lado: u32) -> String {
    let info = &ADORNOS[usize::from(tipo) % ADORNOS.len()];
    let (x0, y0, x1, y1) = info.caja;
    let l = (x1 - x0).max(y1 - y0) + 8.;
    let marco = ((x0 + x1 - l) / 2., (y0 + y1 - l) / 2., l);
    documento(marco, lado, &info.svg(COLORES[usize::from(info.color)].0, 48. / l))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        bridge::raster_cache::load_or_rasterize_svg,
        teso::{modelo::MAX_ADORNOS, Adorno, LISTOS},
    };

    /// Opacidad de cada píxel.
    fn alfa(marco: (f32, f32, f32), lado: u32, dentro: &str) -> Vec<u8> {
        let svg = documento(marco, lado, dentro);
        let salida = load_or_rasterize_svg(None, "", &svg, lado, lado, 1.).unwrap();
        let bytes = salida.image.as_bytes(0).unwrap();
        bytes.chunks(4).map(|pixel| pixel[3]).collect()
    }

    fn assert_dentro(capa: &[u8], silueta: &[u8], que: &str) {
        assert!(capa.iter().any(|a| *a > 200), "{que}: vacío");
        for (i, (a, s)) in capa.iter().zip(silueta).enumerate() {
            // Margen de redondeo del suavizado.
            assert!(u16::from(*a) <= u16::from(*s) + 6, "{que}: sobresale en {i}");
        }
    }

    fn assert_valido(svg: &str) {
        use resvg::usvg;
        if let Err(error) = usvg::Tree::from_str(svg, &usvg::Options::default()) {
            panic!("{error}: {svg}");
        }
    }

    #[test]
    fn every_option_is_a_valid_drawing() {
        for especie in 0..Parte::Especie.cantidad() {
            let base = Teso::default().con(Parte::Especie, especie);
            for parte in Parte::TODAS {
                for valor in 0..parte.cantidad() {
                    let teso = base.con(parte, valor);
                    assert_valido(&svg(&teso, Vista::Busto, 48));
                    assert_valido(&svg(&teso, Vista::Mando(Mando::Xbox), 48));
                }
            }
        }
        let mut teso = Teso::default();
        for tipo in 0..ADORNOS.len() as u8 {
            assert_valido(&svg_adorno(tipo, 48));
            if teso.adornos().len() == MAX_ADORNOS {
                teso = teso.sin_adornos();
            }
            teso.poner_adorno(Adorno::de_tipo(tipo).unwrap());
            let elegido = Some(teso.adornos().len() - 1);
            assert_valido(&svg(&teso, Vista::Editor(elegido), 48));
        }
    }

    #[test]
    fn controllers_and_paws_stay_centered_inside_every_animal() {
        for especie in 0..Parte::Especie.cantidad() {
            let teso = Teso::default().con(Parte::Especie, especie);
            for mando in Mando::TODOS {
                let marco = Vista::Mando(mando).marco();
                for lado in [24, 32, 46, 48, 72, 96, 256] {
                    let que = format!("{especie} {mando:?} {lado}");
                    let silueta = alfa(marco, lado, &(cuerpo(&teso) + &cabeza(&teso)));
                    let capa = alfa(marco, lado, &mando_en_patas(&teso, mando));
                    assert_dentro(&capa, &silueta, &que);
                    let ancho = lado as usize;
                    let hay = |x: usize| (0..ancho).any(|y| capa[y * ancho + x] > 40);
                    let izquierda = (0..ancho).position(hay).unwrap();
                    let derecha = (0..ancho).rev().position(hay).unwrap();
                    assert!(izquierda.abs_diff(derecha) <= 1, "{que}: descentrado");
                }
            }
        }
    }

    #[test]
    fn buttons_stay_inside_their_controller() {
        for mando in Mando::TODOS {
            let capa = alfa((-64., -64., 128.), 128, &mando.svg(COLORES[0].0));
            for (i, a) in capa.iter().enumerate() {
                let (x, y) = (i as i32 % 128 - 64, i as i32 / 128 - 64);
                assert!(*a == 0 || (x.abs() <= 56 && y.abs() <= 27), "{mando:?} {x} {y}");
            }
        }
    }

    #[test]
    fn faces_stay_inside_the_head() {
        let marco = Vista::Busto.marco();
        for especie in 0..Parte::Especie.cantidad() {
            let base = Teso::default().con(Parte::Especie, especie);
            for lado in [24, 48, 96, 256] {
                let silueta = alfa(marco, lado, &unidas(&formas_de_cabeza(&base), 0));
                for parte in [
                    Parte::Manchas,
                    Parte::OjoIzquierdo,
                    Parte::OjoDerecho,
                    Parte::Boca,
                    Parte::Mejillas,
                ] {
                    for valor in 0..parte.cantidad() {
                        let capa = alfa(marco, lado, &cara(&base.con(parte, valor)));
                        let que = format!("{especie} {parte:?} {valor} {lado}");
                        assert_dentro(&capa, &silueta, &que);
                    }
                }
            }
        }
    }

    #[test]
    fn eyes_and_mouth_contrast_with_any_fur() {
        let luz =
            |c: u32| (((c >> 16) * 30 + (c >> 8 & 255) * 59 + (c & 255) * 11) / 100) as i32;
        for (color, nombre) in PELAJES {
            let ojos = (luz(color) - luz(tinta_sobre(color))).abs();
            let boca = luz(mezcla(color, 0xFFFFFF, 0.7)) - luz(TINTA);
            assert!(ojos > 90 && boca > 150, "{}: {ojos} {boca}", nombre.es);
        }
    }

    #[test]
    fn the_frame_hides_everything_outside_it() {
        // Un adorno enorme en la esquina no pinta fuera del cuadro redondeado.
        let mut teso = LISTOS[0].1.clone();
        teso.poner_adorno(Adorno::new(15, (-75, -90), 220, 0, 0, false).unwrap());
        for vista in [Vista::Busto, Vista::Mando(Mando::Teclado)] {
            let svg = svg(&teso, vista, 96);
            let salida = load_or_rasterize_svg(None, "", &svg, 96, 96, 1.).unwrap();
            assert_eq!(salida.image.as_bytes(0).unwrap()[3], 0);
        }
    }
}
