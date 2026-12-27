//! Escenas y texturas de los ambientes, dibujadas con código en SVG. Todos los colores pasan por
//! `Tintas`: ninguna baja el contraste del texto que quede encima.

use std::{
    f32::consts::{PI, TAU},
    fmt::Write as _,
};

use super::{Fondo, Textura, contraste::Tintas};
use crate::views::theme::{ThemePalette, mix};

/// Lado de una loseta de textura. Lo dividen los períodos de todas las tramas, y por las escalas
/// de pantalla habituales da píxeles enteros.
pub const LOSETA: u32 = 240;
/// Cuánto sobresale la capa que se mueve, para que nunca se vea su borde.
pub const MARGEN: f32 = 32.;
/// Ancho de la escena que se encoge en una miniatura.
const ESCENA_MINI: f32 = 560.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Capa {
    Fija,
    Movil,
    /// Las dos en una sola imagen, para cuando nada se mueve.
    Junta,
    /// Una loseta sobre este color de base.
    Textura(u32),
    Miniatura,
}

/// Números que parecen al azar y salen siempre iguales.
struct Azar(u32);

impl Azar {
    fn entre(&mut self, desde: f32, hasta: f32) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        desde + (hasta - desde) * (self.0 % 10_000) as f32 / 10_000.
    }

    fn uno<T: Copy>(&mut self, de: &[T]) -> T {
        de[(self.entre(0., de.len() as f32) as usize).min(de.len() - 1)]
    }
}

struct Lienzo {
    w: f32,
    h: f32,
    /// El lado corto: la medida de las figuras.
    u: f32,
    p: ThemePalette,
    tintas: Tintas,
    fuerza: f32,
    azar: Azar,
    svg: String,
}

macro_rules! pon {
    ($l:expr, $($arg:tt)*) => {{ let _ = write!($l.svg, $($arg)*); }};
}

impl Lienzo {
    fn new(p: ThemePalette, base: u32, w: f32, h: f32, pct: u8) -> Self {
        Self {
            w,
            h,
            u: w.min(h),
            p,
            tintas: Tintas::new(base, &p),
            fuerza: f32::from(pct) / 100.,
            azar: Azar(0x9E37_79B9),
            svg: String::new(),
        }
    }

    fn c(&self, color: u32, t: f32) -> String {
        format!("#{:06x}", self.tintas.tinta(color, t * self.fuerza))
    }

    /// Un degradado del color a nada. `forma` son los atributos de su posición.
    fn degradado(&mut self, id: &str, tipo: &str, forma: &str, color: &str, opacidad: f32) {
        pon!(
            self,
            r#"<defs><{tipo}Gradient id="{id}" {forma}><stop offset="0" stop-color="{color}" stop-opacity="{opacidad}"/><stop offset="1" stop-color="{color}" stop-opacity="0"/></{tipo}Gradient></defs>"#
        );
    }

    fn halo(&mut self, id: &str, (x, y): (f32, f32), r: f32, color: &str, opacidad: f32) {
        let forma = format!(r#"gradientUnits="userSpaceOnUse" cx="{x:.0}" cy="{y:.0}" r="{r:.0}""#);
        self.degradado(id, "radial", &forma, color, opacidad);
        pon!(self, r#"<circle cx="{x:.0}" cy="{y:.0}" r="{r:.0}" fill="url(#{id})"/>"#);
    }

    fn poligono(&mut self, puntos: &[(f32, f32)], relleno: &str, extra: &str) {
        self.svg.push_str(r#"<polygon points=""#);
        for (x, y) in puntos {
            pon!(self, "{x:.1},{y:.1} ");
        }
        pon!(self, r#"" fill="{relleno}" {extra}/>"#);
    }

    /// Un contorno cerrado con el borde temblado, como hecho a mano.
    fn mancha(&mut self, (x, y): (f32, f32), r: f32, lados: usize, temblor: f32) -> Vec<(f32, f32)> {
        (0..lados)
            .map(|i| {
                let a = TAU * i as f32 / lados as f32;
                let r = r + self.azar.entre(-temblor, temblor);
                (x + r * a.cos(), y + r * a.sin())
            })
            .collect()
    }

    fn hoja(&mut self, (x, y): (f32, f32), largo: f32, grados: f32, relleno: &str, nervio: &str) {
        let (a, b, c) = (largo * 0.3, largo * 0.34, largo * 0.75);
        pon!(
            self,
            r#"<g transform="translate({x:.1} {y:.1}) rotate({grados:.0})"><path d="M0 0C{a:.1} {:.1} {c:.1} {:.1} {largo:.1} 0C{c:.1} {:.1} {a:.1} {b:.1} 0 0Z" fill="{relleno}"/><path d="M0 0H{:.1}" stroke="{nervio}" stroke-width="1.4" fill="none"/></g>"#,
            -b,
            -b * 0.8,
            b * 0.8,
            largo * 0.86
        );
    }

    /// Una cordillera de `x = 0` a `x = w` cerrada por abajo.
    fn sierra(&mut self, base: f32, alto: f32, paso: f32) -> Vec<(f32, f32)> {
        let mut puntos = vec![(-MARGEN, self.h + MARGEN)];
        let mut x = -MARGEN;
        while x < self.w + MARGEN + paso {
            let ola = (x / self.w * 7.3 + base).sin() * 0.5 + (x / self.w * 17. + base).sin() * 0.25;
            puntos.push((x, base - alto * (0.5 + ola) + self.azar.entre(-alto, alto) * 0.1));
            x += paso;
        }
        puntos.push((x, self.h + MARGEN));
        puntos
    }
}

/// Dónde suben las franjas de `barras` en una escena de `w` × `h`, para que los remates de encima
/// caigan justo sobre ellas.
pub struct Subida {
    /// Borde izquierdo de cada franja.
    pub x: [f32; 5],
    pub ancho: f32,
    /// De aquí hacia arriba van rectas.
    pub hasta: f32,
}

impl Subida {
    const SEPARACION: f32 = 3.;

    pub fn new(w: f32, h: f32) -> Self {
        let u = w.min(h);
        let grueso = u * 0.045;
        Self {
            x: std::array::from_fn(|i| {
                w * 0.7 + u * 0.16 + i as f32 * grueso + Self::SEPARACION / 2.
            }),
            ancho: grueso - Self::SEPARACION,
            hasta: h * 0.5,
        }
    }

    /// La misma escena con su imagen agrandada.
    pub fn agrandada(self, factor: f32) -> Self {
        Self {
            x: self.x.map(|x| x * factor),
            ancho: self.ancho * factor,
            hasta: self.hasta * factor,
        }
    }

    pub fn colores(p: &ThemePalette) -> [u32; 5] {
        [p.accent, p.warn, p.ok, p.accent_text, p.border]
    }
}

/// Franjas de color que cruzan abajo y doblan hacia arriba.
fn barras(l: &mut Lienzo) {
    let subida = Subida::new(l.w, l.h);
    let (cx, cy) = (l.w * 0.7, subida.hasta);
    for (x, color) in subida.x.into_iter().zip(Subida::colores(&l.p)) {
        let r = x + subida.ancho / 2. - cx;
        let color = l.c(color, 0.75);
        pon!(
            l,
            r#"<path d="M-10 {y:.1}H{cx:.1}A{r:.1} {r:.1} 0 0 0 {x:.1} {cy:.1}V-10" fill="none" stroke="{color}" stroke-width="{:.1}"/>"#,
            subida.ancho,
            y = cy + r,
            x = cx + r
        );
    }
}

/// Un rosetón de vidrio arriba y plantas abajo.
fn vitral(l: &mut Lienzo) {
    let (x, y) = (l.w * 0.83, l.h * 0.24);
    // El emplomado se ve por contraste con el vidrio: claro sobre claro, oscuro sobre oscuro.
    let plomo = l.c(if l.p.is_dark() { 0x000000 } else { 0xFFFFFF }, 1.);
    let vidrios = [l.p.warn, l.p.ok, l.p.accent, l.p.ok, l.p.warn].map(|c| (c, 0.62));
    for (anillo, (desde, hasta, piezas)) in
        [(0.11, 0.2, 8), (0.2, 0.31, 14), (0.31, 0.45, 20)].into_iter().enumerate()
    {
        for i in 0..piezas {
            let giro = anillo as f32 * 0.2;
            let en = |i: usize, r: f32| {
                let a = TAU * i as f32 / piezas as f32 + giro;
                (x + a.cos() * r * l.u, y + a.sin() * r * l.u)
            };
            let punta = hasta + 0.035;
            let medio = {
                let a = TAU * (i as f32 + 0.5) / piezas as f32 + giro;
                (x + a.cos() * punta * l.u, y + a.sin() * punta * l.u)
            };
            let puntos = [en(i, desde), en(i, hasta), medio, en(i + 1, hasta), en(i + 1, desde)];
            let (color, t) = vidrios[(i + anillo) % vidrios.len()];
            let relleno = l.c(color, t - 0.12 * anillo as f32 + if i % 2 == 0 { 0.1 } else { 0. });
            l.poligono(&puntos, &relleno, &format!(r#"stroke="{plomo}" stroke-width="4" stroke-linejoin="round""#));
        }
    }
    let sol = l.c(l.p.warn, 0.9);
    pon!(l, r#"<circle cx="{x:.0}" cy="{y:.0}" r="{:.0}" fill="{sol}" stroke="{plomo}" stroke-width="5"/>"#, l.u * 0.11);

    let tallo = l.c(l.p.ok, 0.8);
    for i in 0..7 {
        let x = l.w * (0.07 + 0.045 * i as f32);
        let alto = l.u * (0.42 - 0.045 * i as f32);
        let curva = 26. + 10. * i as f32;
        pon!(l, r#"<path d="M{x:.0} {:.0}q0 {:.0} {curva:.0} {:.0}" fill="none" stroke="{tallo}" stroke-width="2.5"/>"#, l.h, -alto * 0.6, -alto);
        for n in 1..6 {
            let v = n as f32 / 6.;
            let punto = (x + curva * v * v, l.h - alto * v * (1.2 - 0.2 * v));
            let relleno = l.c(if n % 2 == 0 { l.p.ok } else { l.p.border }, 0.42 + 0.05 * n as f32);
            let grados = if n % 2 == 0 { -28. } else { -152. };
            l.hoja(punto, 52. - 5. * n as f32, grados, &relleno, &tallo);
        }
    }
}

fn vitral_movil(l: &mut Lienzo) {
    let luz = l.c(l.p.warn, 0.55);
    l.halo("luz", (l.w * 0.83, l.h * 0.24), l.u * 0.95, &luz, 0.6);
    for (x, y, grados) in [(0.42, 0.3, 24.), (0.55, 0.72, -40.), (0.68, 0.86, 12.), (0.3, 0.52, 70.)] {
        let (relleno, nervio) = (l.c(l.p.ok, 0.4), l.c(l.p.ok, 0.7));
        l.hoja((l.w * x, l.h * y), 30., grados, &relleno, &nervio);
    }
}

/// Cortes en diagonal y pistas que doblan a 45 grados.
fn circuito(l: &mut Lienzo) {
    for (x, ancho, color, t) in [
        (0.62, 0.16, l.p.accent, 0.3),
        (0.8, 0.03, l.p.ok, 0.45),
        (0.85, 0.09, l.p.border, 0.4),
        (0.12, 0.05, l.p.accent, 0.22),
    ] {
        let (x, ancho, caida) = (l.w * x, l.w * ancho, l.h * 0.6);
        let color = l.c(color, t);
        l.poligono(&[(x + caida, 0.), (x + caida + ancho, 0.), (x + ancho, l.h), (x, l.h)], &color, "");
    }
    for i in 0..22 {
        let y = l.h * (0.1 + 0.042 * i as f32);
        let desde_derecha = i % 3 == 0;
        let (mut x, signo) = if desde_derecha { (l.w, -1.) } else { (0., 1.) };
        let color = l.p.ok;
        let color = l.c(if i % 4 == 1 { l.p.accent } else { color }, 0.75);
        let (a, b, c) = (l.w * l.azar.entre(0.08, 0.3), l.azar.uno(&[-48.0_f32, -24., 24., 48., 72.]), l.w * l.azar.entre(0.04, 0.2));
        pon!(l, r#"<path d="M{x:.0} {y:.0}h{:.0}l{:.0} {b:.0}h{:.0}" fill="none" stroke="{color}" stroke-width="1.5"/>"#, a * signo, b.abs() * signo, c * signo);
        x += (a + b.abs() + c) * signo;
        pon!(l, r#"<circle cx="{x:.0}" cy="{:.0}" r="4" fill="none" stroke="{color}" stroke-width="1.5"/>"#, y + b);
    }
}

fn circuito_movil(l: &mut Lienzo) {
    for (x, color) in [(0.3, l.p.accent), (0.33, l.p.ok), (0.76, l.p.accent_text), (0.97, l.p.accent)] {
        let color = l.c(color, 1.);
        let (x, caida) = (l.w * x, l.h * 0.6);
        let y = l.h + MARGEN;
        pon!(l, r#"<path d="M{:.0} {y:.0}L{:.0} {:.0}" stroke="{color}" stroke-width="2"/>"#, x - MARGEN * 0.6, x + caida + MARGEN * 0.6, -MARGEN);
    }
}

/// Líneas de velocidad hacia un punto.
fn velocidad(l: &mut Lienzo) {
    let foco = (l.w * 0.66, l.h * 0.42);
    let lejos = l.w + l.h;
    for i in 0..96 {
        let a = TAU * i as f32 / 96. + l.azar.entre(-0.02, 0.02);
        let ancho = l.azar.entre(0.003, 0.016);
        let r = l.u * l.azar.entre(0.42, 0.72);
        let en = |a: f32, r: f32| (foco.0 + a.cos() * r * 1.3, foco.1 + a.sin() * r);
        let color = l.c(l.p.ink, 0.34);
        l.poligono(&[en(a, r), en(a - ancho, lejos), en(a + ancho, lejos)], &color, "");
    }
}

/// Puntos de trama que se achican al alejarse de la esquina.
fn velocidad_movil(l: &mut Lienzo) {
    let color = l.c(l.p.accent, 0.8);
    let alcance = l.u * 0.8;
    let mut fila = 0;
    let mut y = l.h + MARGEN;
    while y > l.h - alcance {
        let mut x = -MARGEN + if fila % 2 == 0 { 0. } else { 8. };
        while x < alcance * 1.4 {
            let lejos = (x / 1.4).hypot(l.h - y) / alcance;
            let r = 6.4 * (1. - lejos);
            if r > 0.6 {
                pon!(l, r#"<circle cx="{x:.0}" cy="{y:.0}" r="{r:.1}" fill="{color}"/>"#);
            }
            x += 16.;
        }
        y -= 8.;
        fila += 1;
    }
}

const HORIZONTE: f32 = 0.7;

/// Cielo de magenta a cian y suelo en perspectiva.
fn atardecer(l: &mut Lienzo) {
    let y = l.h * HORIZONTE;
    let (magenta, cian) = (l.c(l.p.accent, 0.3), l.c(l.p.ok, 0.4));
    let arriba = l.c(l.p.border, 0.3);
    pon!(
        l,
        r#"<defs><linearGradient id="cielo" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{arriba}"/><stop offset=".72" stop-color="{magenta}"/><stop offset="1" stop-color="{cian}"/></linearGradient></defs><rect width="{:.0}" height="{y:.0}" fill="url(#cielo)"/>"#,
        l.w
    );
    let suelo = l.c(l.p.bg, 1.);
    pon!(l, r#"<rect y="{y:.0}" width="{:.0}" height="{:.0}" fill="{suelo}"/>"#, l.w, l.h - y);
    let linea = l.c(l.p.ok, 1.);
    pon!(l, r#"<g stroke="{linea}" stroke-width="1.5">"#);
    for i in -24..=24 {
        let i = i as f32;
        pon!(l, r#"<path d="M{:.0} {y:.0}L{:.0} {:.0}"/>"#, l.w * 0.5 + i * l.w * 0.028, l.w * 0.5 + i * l.w * 0.16, l.h);
    }
    for i in 0..9 {
        let v = i as f32 / 8.5;
        let y = y + (l.h - y) * v * v;
        pon!(l, r#"<path d="M0 {y:.1}H{:.0}"/>"#, l.w);
    }
    l.svg.push_str("</g>");
}

/// Sol cortado en rayas.
fn atardecer_movil(l: &mut Lienzo) {
    let r = l.u * 0.23;
    let (x, y) = (l.w * 0.68, l.h * (HORIZONTE - 0.06) - r);
    let (alto, bajo) = (l.c(mix(l.p.warn, l.p.accent, 0.4), 1.), l.c(l.p.accent, 1.));
    pon!(l, r#"<defs><linearGradient id="sol" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{alto}"/><stop offset="1" stop-color="{bajo}"/></linearGradient><clipPath id="rayas">"#);
    let mut desde = y - r;
    for i in 0..8 {
        let v = i as f32 / 8.;
        let hasta = y - r + 2. * r * (0.42 + 0.58 * (i + 1) as f32 / 8.);
        let corte = 2. + 11. * v * r / 160.;
        pon!(l, r#"<rect x="{:.0}" y="{desde:.1}" width="{:.0}" height="{:.1}"/>"#, x - r, 2. * r, (hasta - desde - corte).max(1.));
        desde = hasta;
    }
    pon!(l, r#"</clipPath></defs><circle cx="{x:.0}" cy="{y:.0}" r="{r:.0}" fill="url(#sol)" clip-path="url(#rayas)"/>"#);
}

/// Marcos de rayas dobles y un volcado de bloques, como en un monitor viejo.
fn terminal(l: &mut Lienzo) {
    let brillo = l.c(l.p.accent, 0.4);
    l.halo("brillo", (l.w * 0.5, l.h * 0.4), l.w * 0.6, &brillo, 0.7);
    let raya = l.c(l.p.accent, 0.8);
    for (x, y, w, h) in [(0.09, 0.14, 0.87, 0.8), (0.68, 0.2, 0.25, 0.5)] {
        let (x, y, w, h) = (l.w * x, l.h * y, l.w * w, l.h * h);
        for dentro in [0., 5.] {
            pon!(
                l,
                r#"<rect x="{:.0}" y="{:.0}" width="{:.0}" height="{:.0}" fill="none" stroke="{raya}" stroke-width="1.5" stroke-dasharray="14 2"/>"#,
                x + dentro,
                y + dentro,
                w - 2. * dentro,
                h - 2. * dentro
            );
        }
    }
    let (x0, y0) = (l.w * 0.68 + 20., l.h * 0.2 + 22.);
    let columnas = ((l.w * 0.25 - 40.) / 10.) as usize;
    let filas = ((l.h * 0.5 - 40.) / 18.) as usize;
    for fila in 0..filas {
        let largo = l.azar.entre(0.3, 1.) * columnas as f32;
        for columna in 0..columnas {
            if columna as f32 > largo || columna % 5 == 4 {
                continue;
            }
            let t = l.azar.uno(&[0.25, 0.4, 0.6]);
            let color = l.c(l.p.accent, t);
            let alto = l.azar.uno(&[4., 7., 10.]);
            pon!(l, r#"<rect x="{:.0}" y="{:.0}" width="7" height="{alto}" fill="{color}"/>"#, x0 + columna as f32 * 10., y0 + fila as f32 * 18. + 10. - alto);
        }
    }
}

/// Sol casi en el horizonte, lomas y sombras largas.
fn sol_bajo(l: &mut Lienzo) {
    let (x, y) = (l.w * 0.76, l.h * 0.62);
    let luz = l.c(l.p.accent, 0.95);
    l.halo("tarde", (x, y), l.w * 0.72, &luz, 0.55);
    let sol = l.c(l.p.warn, 1.);
    pon!(l, r#"<circle cx="{x:.0}" cy="{y:.0}" r="{:.0}" fill="{sol}"/>"#, l.u * 0.12);
    for (i, (base, alto, t)) in [(0.76, 0.1, 0.5), (0.86, 0.09, 0.3), (0.97, 0.08, 0.12)].into_iter().enumerate() {
        let loma = l.sierra(l.h * base, l.h * alto, 24.);
        let color = l.c(l.p.accent, t);
        l.poligono(&loma, &color, "");
        // Árboles y su sombra, estirada en contra del sol.
        for n in 0..4 {
            let en = loma[4 + (n * 9 + i * 5) % (loma.len() - 6)];
            let alto = l.u * (0.05 + 0.02 * i as f32);
            let sombra = l.c(l.p.bg, 1.);
            let hacia = if en.0 < x { -1. } else { 1. };
            l.poligono(&[(en.0 - 3., en.1), (en.0 + 3., en.1), (en.0 + hacia * alto * 5., en.1 + alto * 0.9), (en.0 + hacia * alto * 5.4, en.1 + alto * 0.6)], &sombra, r#"fill-opacity=".55""#);
            l.poligono(&[(en.0 - alto * 0.22, en.1 + 4.), (en.0, en.1 - alto), (en.0 + alto * 0.22, en.1 + 4.)], &sombra, "");
        }
    }
}

fn sol_bajo_movil(l: &mut Lienzo) {
    let (x, y) = (l.w * 0.76, l.h * 0.62);
    let luz = l.c(l.p.warn, 0.8);
    let forma = format!(r#"gradientUnits="userSpaceOnUse" cx="{x:.0}" cy="{y:.0}" r="{:.0}""#, l.w * 0.8);
    l.degradado("rayo", "radial", &forma, &luz, 0.34);
    for (a, ancho) in [(3.3, 0.05), (3.55, 0.09), (3.95, 0.05), (4.3, 0.08), (4.8, 0.06), (5.3, 0.09)] {
        let en = |a: f32| (x + a.cos() * l.w, y + a.sin() * l.w);
        let puntos = [(x, y), en(a - ancho), en(a + ancho)];
        l.poligono(&puntos, "url(#rayo)", "");
    }
}

/// Una pieza acotada, ejes y marcas de esquina de la hoja.
fn plano(l: &mut Lienzo) {
    let (fina, fuerte) = (l.c(l.p.border, 0.8), l.c(l.p.accent_text, 1.));
    let (x, y, r) = (l.w * 0.72, l.h * 0.47, l.u * 0.27);
    pon!(l, r#"<g fill="none" stroke="{fuerte}" stroke-width="1.6"><circle cx="{x:.0}" cy="{y:.0}" r="{r:.0}"/><circle cx="{x:.0}" cy="{y:.0}" r="{:.0}"/>"#, r * 0.32);
    for i in 0..6 {
        let a = TAU * i as f32 / 6.;
        pon!(l, r#"<circle cx="{:.0}" cy="{:.0}" r="{:.0}"/>"#, x + a.cos() * r * 0.68, y + a.sin() * r * 0.68, r * 0.11);
    }
    let (ax, ay, aw, ah) = (l.w * 0.12, l.h * 0.6, l.w * 0.26, l.h * 0.24);
    pon!(l, r#"<path d="M{ax:.0} {ay:.0}h{:.0}l{:.0} {:.0}v{:.0}H{ax:.0}Z"/><path d="M{ax:.0} {:.0}h{:.0}v{:.0}"/></g>"#, aw * 0.7, aw * 0.3, ah * 0.4, ah * 0.6, ay + ah * 0.5, aw * 0.4, ah * 0.5);
    pon!(l, r#"<g fill="none" stroke="{fina}" stroke-width="1.2"><circle cx="{x:.0}" cy="{y:.0}" r="{:.0}" stroke-dasharray="12 5 2 5"/>"#, r * 0.68);
    pon!(l, r#"<path stroke-dasharray="18 5 3 5" d="M{:.0} {y:.0}H{:.0}M{x:.0} {:.0}V{:.0}"/>"#, x - r * 1.25, x + r * 1.25, y - r * 1.25, y + r * 1.25);
    // Cotas: línea, topes y flechas.
    for (x1, x2, yc) in [(x - r, x + r, y + r * 1.42), (ax, ax + aw, ay + ah + 26.)] {
        pon!(l, r#"<path d="M{x1:.0} {yc:.0}H{x2:.0}M{x1:.0} {:.0}V{:.0}M{x2:.0} {:.0}V{:.0}"/>"#, yc - 22., yc + 6., yc - 22., yc + 6.);
        pon!(l, r#"<path fill="{fina}" d="M{x1:.0} {yc:.0}l12 -4v8zM{x2:.0} {yc:.0}l-12 -4v8z"/>"#);
    }
    let (m, w, h) = (22., l.w, l.h);
    pon!(l, r#"</g><g fill="none" stroke="{fuerte}" stroke-width="2">"#);
    for (x, y, sx, sy) in [(76., 70., 1., 1.), (w - m, 70., -1., 1.), (76., h - m, 1., -1.), (w - m, h - m, -1., -1.)] {
        pon!(l, r#"<path d="M{x:.0} {:.0}V{y:.0}H{:.0}"/>"#, y + 28. * sy, x + 28. * sx);
    }
    // Cajetín vacío.
    let (cx, cy) = (w - m - 190., h - m - 58.);
    pon!(l, r#"<path stroke-width="1.2" d="M{cx:.0} {cy:.0}h182v50h-182zM{cx:.0} {:.0}h182M{:.0} {cy:.0}v50"/></g>"#, cy + 24., cx + 64.);
}

/// Dos tintas que no calzan, con el borde comido.
fn tintas(l: &mut Lienzo) {
    let (rojo, verde, ocre) = (l.c(l.p.accent, 0.85), l.c(l.p.ok, 0.85), l.c(l.p.warn, 0.7));
    let calce = l.u * 0.022;
    let sol = l.mancha((l.w * 0.76, l.h * 0.42), l.u * 0.27, 150, 2.2);
    let corrido: Vec<_> = sol.iter().map(|(x, y)| (x + calce, y + calce * 0.7)).collect();
    l.poligono(&corrido, &verde, r#"fill-opacity=".75""#);
    l.poligono(&sol, &rojo, r#"fill-opacity=".8""#);
    let loma = l.sierra(l.h * 0.86, l.h * 0.16, 9.);
    let corrida: Vec<_> = loma.iter().map(|(x, y)| (x - calce, y - calce * 0.8)).collect();
    l.poligono(&corrida, &ocre, r#"fill-opacity=".85""#);
    l.poligono(&loma, &verde, r#"fill-opacity=".75""#);
    // Motas sin tinta.
    let papel = l.c(l.p.bg, 1.);
    for _ in 0..170 {
        let (x, y, r) = (l.azar.entre(0., l.w), l.azar.entre(0., l.h), l.azar.entre(0.6, 2.6));
        pon!(l, r#"<circle cx="{x:.0}" cy="{y:.0}" r="{r:.1}" fill="{papel}"/>"#);
    }
    for i in 0..9 {
        for j in 0..9 - i {
            let r = 5. - 0.45 * (i + j) as f32;
            pon!(l, r#"<circle cx="{:.0}" cy="{:.0}" r="{r:.1}" fill="{rojo}"/>"#, l.w * 0.44 + 15. * i as f32, l.h * 0.13 + 15. * j as f32);
        }
    }
}

/// Cielo estrellado y una sierra en sombra.
fn aurora(l: &mut Lienzo) {
    for _ in 0..(l.w * l.h / 5200.) as usize {
        let (x, y) = (l.azar.entre(0., l.w), l.azar.entre(0., l.h * 0.85));
        let (r, t) = (l.azar.uno(&[0.8, 0.8, 1.2, 1.8]), l.azar.uno(&[0.35, 0.6, 1.]));
        let color = l.c(if l.p.is_dark() { l.p.ink } else { l.p.accent }, t);
        pon!(l, r#"<circle cx="{x:.0}" cy="{y:.0}" r="{r}" fill="{color}"/>"#);
    }
    for (base, alto, t) in [(0.93, 0.13, 0.4), (0.99, 0.1, 0.22)] {
        let sierra = l.sierra(l.h * base, l.h * alto, 34.);
        let color = l.c(l.p.border, t);
        l.poligono(&sierra, &color, "");
    }
}

/// Cortinas de luz: un borde brillante abajo y rayos que se apagan hacia arriba.
fn aurora_movil(l: &mut Lienzo) {
    let colores = [l.p.accent_text, l.p.accent, l.p.border, l.p.ok];
    for (i, color) in colores.into_iter().enumerate() {
        let color = l.c(color, 1.);
        let i = i as f32;
        l.degradado(&format!("cortina{i}"), "linear", r#"x1="0" y1="1" x2="0" y2="0""#, &color, 0.85 - 0.12 * i);
        let (w, h) = (l.w, l.h);
        let borde = |x: f32| {
            let v = x / w;
            h * (0.42 + 0.1 * i) + h * 0.09 * (v * 5.2 + i * 1.7).sin() + h * 0.04 * (v * 12. + i).sin()
        };
        let mut x = -MARGEN;
        let ancho = 12.;
        let mut rayo = 1.0_f32;
        while x < l.w + MARGEN {
            rayo = (rayo + l.azar.entre(-0.16, 0.16)).clamp(0.5, 1.);
            let alto = l.h * 0.36 * rayo;
            let (y1, y2) = (borde(x), borde(x + ancho));
            l.poligono(&[(x, y1), (x + ancho + 0.4, y2), (x + ancho + 0.4, y2 - alto), (x, y1 - alto)], &format!("url(#cortina{i})"), &format!(r#"fill-opacity="{rayo:.2}""#));
            x += ancho;
        }
    }
}

/// Una tira de película cruzada y otra por el borde.
fn pelicula(l: &mut Lienzo) {
    let (tira, hueco, cuadro) = (l.c(l.p.border, 0.42), l.c(l.p.bg, 1.), l.c(l.p.accent, 0.4));
    let raya = l.c(l.p.border, 0.9);
    let ancho = l.u * 0.36;
    let largo = l.w * 1.4;
    pon!(l, r#"<g transform="translate({:.0} {:.0}) rotate(-14)"><rect width="{largo:.0}" height="{ancho:.0}" fill="{tira}"/>"#, -l.w * 0.1, l.h * 0.72);
    let paso = ancho * 0.12;
    for i in 0..(largo / paso) as usize {
        for y in [ancho * 0.045, ancho * 0.885] {
            pon!(l, r#"<rect x="{:.1}" y="{y:.1}" width="{:.1}" height="{:.1}" rx="2" fill="{hueco}"/>"#, (i as f32 + 0.25) * paso, paso * 0.5, ancho * 0.07);
        }
    }
    let lado = ancho * 0.98;
    for i in 0..(largo / lado) as usize {
        pon!(l, r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="4" fill="{cuadro}" stroke="{raya}" stroke-width="1.5"/>"#, (i as f32 + 0.04) * lado, ancho * 0.16, lado * 0.92, ancho * 0.68);
    }
    l.svg.push_str("</g>");
    pon!(l, r#"<rect x="{:.0}" width="30" height="{:.0}" fill="{tira}"/>"#, l.w - 30., l.h);
    let mut y = 8.;
    while y < l.h {
        pon!(l, r#"<rect x="{:.0}" y="{y:.0}" width="14" height="18" rx="3" fill="{hueco}"/>"#, l.w - 22.);
        y += 34.;
    }
}

/// Una fuga de luz y rayones.
fn pelicula_movil(l: &mut Lienzo) {
    let (calida, clara) = (l.c(l.p.accent, 1.), l.c(l.p.warn, 0.9));
    l.halo("fuga", (l.w * 0.98, l.h * 0.12), l.u * 0.8, &calida, 0.75);
    l.halo("fuga2", (l.w * 0.8, -l.h * 0.05), l.u * 0.42, &clara, 0.65);
    let raya = l.c(l.p.ink_muted, 0.4);
    for _ in 0..7 {
        let (x, y, largo) = (l.azar.entre(0.1, 0.95) * l.w, l.azar.entre(0., 0.6) * l.h, l.azar.entre(0.1, 0.4) * l.h);
        pon!(l, r#"<path d="M{x:.0} {y:.0}v{largo:.0}" stroke="{raya}" stroke-width="1"/>"#);
    }
}

/// Lado del píxel grande de la consola.
const PIXEL: f32 = 16.;

fn bloque(l: &mut Lienzo, x: i32, y: i32, w: i32, h: i32, color: &str) {
    let [x, y, w, h] = [x, y, w, h].map(|v| v as f32 * PIXEL);
    pon!(l, r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{color}"/>"#);
}

fn pixeles(l: &mut Lienzo) {
    let (columnas, filas) = ((l.w / PIXEL).ceil() as i32, (l.h / PIXEL).ceil() as i32);
    let sol = l.c(l.p.accent, 0.85);
    let (cx, cy) = (columnas * 3 / 4, filas / 4);
    for (dy, medio) in [(-4, 2), (-3, 3), (-2, 4), (-1, 4), (0, 4), (1, 4), (2, 3), (3, 2)] {
        bloque(l, cx - medio, cy + dy, medio * 2, 1, &sol);
    }
    for (piso, t, vuelta) in [(9, 0.32, 5.), (6, 0.55, 9.), (3, 0.8, 14.)] {
        let color = l.c(l.p.border, t);
        for x in 0..columnas {
            let ola = (x as f32 / columnas as f32 * vuelta + piso as f32).sin() * 2.6;
            // Escalones de dos en dos columnas.
            let ola = if x % 2 == 0 { ola } else { ((x - 1) as f32 / columnas as f32 * vuelta + piso as f32).sin() * 2.6 };
            let alto = piso + ola.round() as i32;
            bloque(l, x, filas - alto, 1, alto, &color);
        }
    }
}

fn pixeles_movil(l: &mut Lienzo) {
    let color = l.c(l.p.ink_muted, 0.38);
    let (columnas, filas) = ((l.w / PIXEL) as i32, (l.h / PIXEL) as i32);
    for (x, y) in [(columnas / 7, filas / 4), (columnas / 2, filas / 6), (columnas * 5 / 8, filas * 2 / 5), (columnas * 7 / 8, filas / 2)] {
        bloque(l, x, y, 8, 1, &color);
        bloque(l, x + 1, y - 1, 5, 1, &color);
        bloque(l, x + 2, y - 2, 2, 1, &color);
    }
}

/// Montes de tinta aguada, un círculo de un solo trazo y un sello sin letras.
fn pincel(l: &mut Lienzo) {
    for (i, (base, alto, t)) in [(0.72, 0.26, 0.5), (0.84, 0.2, 0.7), (0.98, 0.16, 0.95)].into_iter().enumerate() {
        let sierra = l.sierra(l.h * base, l.h * alto, 15.);
        let color = l.c(l.p.ink_muted, t);
        let id = format!("agua{i}");
        l.degradado(&id, "linear", r#"x1="0" y1="0" x2="0" y2="1""#, &color, 0.95);
        l.poligono(&sierra, &format!("url(#{id})"), "");
    }
    // El trazo empieza cargado y se seca; no llega a cerrar.
    let (x, y, r) = (l.w * 0.74, l.h * 0.36, l.u * 0.2);
    let tinta = l.c(l.p.ink, 1.);
    for hebra in 0..15 {
        let lado = hebra as f32 / 14. - 0.5;
        // Cada cerda se queda sin tinta en un punto distinto.
        let fin = 5.8 - l.azar.entre(0., 2.6) * (0.4 + lado.abs());
        let mut puntos = String::new();
        for i in 0..=70 {
            let v = i as f32 / 70.;
            let a = 2.2 + v * fin;
            let ancho = l.u * (0.03 + 0.045 * (PI * v).sin() + 0.02 * v);
            let r = r + lado * ancho + (a * 3.).sin() * 1.6;
            let _ = write!(puntos, "{:.1},{:.1} ", x + a.cos() * r, y + a.sin() * r * 0.97);
        }
        pon!(l, r#"<polyline points="{puntos}" fill="none" stroke="{tinta}" stroke-width="{:.1}" stroke-linecap="round"/>"#, l.u * if hebra % 3 == 1 { 0.0022 } else { 0.0046 });
    }
    let rojo = l.c(l.p.accent, 1.);
    let papel = l.c(l.p.bg, 1.);
    let lado = l.u * 0.075;
    pon!(l, r#"<g transform="translate({:.0} {:.0}) rotate(-3)"><rect width="{lado:.0}" height="{lado:.0}" rx="4" fill="{rojo}"/>"#, l.w * 0.9, l.h * 0.56);
    pon!(l, r#"<g fill="none" stroke="{papel}" stroke-width="{:.1}"><circle cx="{:.1}" cy="{:.1}" r="{:.1}"/><path d="M{:.1} {:.1}H{:.1}"/></g></g>"#, lado * 0.07, lado * 0.5, lado * 0.42, lado * 0.2, lado * 0.2, lado * 0.78, lado * 0.8);
}

fn pincel_movil(l: &mut Lienzo) {
    let niebla = l.c(l.p.surface_2, 1.);
    for (i, (x, y, r)) in [(0.25, 0.7, 0.3), (0.6, 0.8, 0.36), (0.95, 0.68, 0.26)].into_iter().enumerate() {
        let id = format!("niebla{i}");
        l.degradado(&id, "radial", "", &niebla, 0.9);
        pon!(l, r#"<ellipse cx="{:.0}" cy="{:.0}" rx="{:.0}" ry="{:.0}" fill="url(#{id})"/>"#, l.w * x, l.h * y, l.w * r, l.h * 0.09);
    }
}

/// La escena del ambiente en una de sus dos capas. Vacía si esa capa no dibuja nada.
fn escena(p: ThemePalette, movil: bool, w: f32, h: f32) -> String {
    let mut l = Lienzo::new(p, p.bg, w, h, p.estilo.fondo_pct);
    let dibujar = match (p.estilo.fondo, movil) {
        (Fondo::Barras, false) => barras,
        (Fondo::Vitral, false) => vitral,
        (Fondo::Vitral, true) => vitral_movil,
        (Fondo::Circuito, false) => circuito,
        (Fondo::Circuito, true) => circuito_movil,
        (Fondo::Velocidad, false) => velocidad,
        (Fondo::Velocidad, true) => velocidad_movil,
        (Fondo::Atardecer, false) => atardecer,
        (Fondo::Atardecer, true) => atardecer_movil,
        (Fondo::Terminal, false) => terminal,
        (Fondo::SolBajo, false) => sol_bajo,
        (Fondo::SolBajo, true) => sol_bajo_movil,
        (Fondo::Plano, false) => plano,
        (Fondo::Tintas, false) => tintas,
        (Fondo::Aurora, false) => aurora,
        (Fondo::Aurora, true) => aurora_movil,
        (Fondo::Pelicula, false) => pelicula,
        (Fondo::Pelicula, true) => pelicula_movil,
        (Fondo::Pixeles, false) => pixeles,
        (Fondo::Pixeles, true) => pixeles_movil,
        (Fondo::Pincel, false) => pincel,
        (Fondo::Pincel, true) => pincel_movil,
        (Fondo::Liso, _) | (Fondo::Barras | Fondo::Terminal | Fondo::Plano | Fondo::Tintas, true) => {
            return String::new();
        }
    };
    dibujar(&mut l);
    l.svg
}

pub fn tiene_capa_movil(fondo: Fondo) -> bool {
    !matches!(
        fondo,
        Fondo::Liso | Fondo::Barras | Fondo::Terminal | Fondo::Plano | Fondo::Tintas
    )
}

/// Una loseta que se repite sin costura.
fn loseta(p: ThemePalette, base: u32) -> String {
    let lado = LOSETA as f32;
    let mut l = Lienzo::new(p, base, lado, lado, p.estilo.textura_pct);
    let veces = |paso: usize| (0..LOSETA as usize).step_by(paso).map(|v| v as f32);
    match p.estilo.textura {
        Textura::Ninguna => {}
        Textura::Barrido => {
            let color = l.c(if p.is_dark() { p.border } else { p.ink }, 0.4);
            for y in veces(5) {
                pon!(l, r#"<rect y="{y}" width="{lado}" height="2" fill="{color}" shape-rendering="crispEdges"/>"#);
            }
        }
        Textura::Puntos => {
            let color = l.c(p.ink_muted, 0.42);
            for (i, y) in veces(6).enumerate() {
                for x in veces(12) {
                    pon!(l, r#"<circle cx="{}" cy="{}" r="1.5" fill="{color}"/>"#, x + if i % 2 == 0 { 3. } else { 9. }, y + 3.);
                }
            }
        }
        Textura::Papel => {
            for i in 0..110 {
                let color = l.c(if i % 3 == 0 { p.accent } else { p.ink_muted }, 0.24);
                let (x, y) = (l.azar.entre(16., lado - 16.), l.azar.entre(16., lado - 16.));
                let [a, b, c, d] = [0; 4].map(|_| l.azar.entre(-5., 5.));
                pon!(l, r#"<path d="M{x:.1} {y:.1}q{a:.1} {b:.1} {c:.1} {d:.1}" stroke="{color}" stroke-width=".7" fill="none"/>"#);
            }
        }
        Textura::Grano => {
            for i in 0..1500 {
                let color = l.c(if i % 2 == 0 { p.ink } else { p.border }, 0.36);
                let (x, y) = (l.azar.entre(0., lado - 1.).floor(), l.azar.entre(0., lado - 1.).floor());
                pon!(l, r#"<rect x="{x}" y="{y}" width="1" height="1" fill="{color}"/>"#);
            }
        }
        Textura::Circuito => {
            let (linea, nodo) = (l.c(p.border, 0.5), l.c(p.ok, 0.5));
            pon!(l, r#"<g fill="none" stroke="{linea}" stroke-width="1">"#);
            for (x, y, d) in [
                (0., 40., "h50l20 20h60l20 -20h90"),
                (0., 120., "h30l30 30h70"),
                (240., 120., "h-60l-20 -20h-30"),
                (0., 200., "h110l20 -20h60l20 20h30"),
                (80., 0., "v30l20 20v0"),
                (80., 240., "v-20l-20 -20v-10"),
            ] {
                pon!(l, r#"<path d="M{x} {y}{d}"/>"#);
            }
            l.svg.push_str("</g>");
            for (x, y) in [(130., 150.), (130., 100.), (100., 50.), (60., 190.)] {
                pon!(l, r#"<circle cx="{x}" cy="{y}" r="3" fill="{nodo}"/>"#);
            }
        }
        Textura::Cuadricula => {
            let (fina, gruesa) = (l.c(p.border, 0.3), l.c(p.border, 0.6));
            for v in veces(24) {
                let color = if v % 120. == 0. { &gruesa } else { &fina };
                pon!(l, r#"<path d="M{v} 0h1v{lado}h-1zM0 {v}h{lado}v1h-{lado}z" fill="{color}" shape-rendering="crispEdges"/>"#);
            }
        }
        Textura::Pixeles => {
            let color = l.c(p.border, 0.3);
            for y in veces(4) {
                pon!(l, r#"<rect y="{y}" width="{lado}" height="1" fill="{color}" shape-rendering="crispEdges"/><rect x="{y}" width="1" height="{lado}" fill="{color}" shape-rendering="crispEdges"/>"#);
            }
        }
    }
    l.svg
}

/// El SVG completo de una capa de `w` por `h` puntos.
pub fn svg(p: ThemePalette, capa: Capa, w: u32, h: u32) -> String {
    let (ancho, alto) = (w as f32, h as f32);
    let (cuerpo, vista) = match capa {
        Capa::Fija => (escena(p, false, ancho, alto), [0., 0., ancho, alto]),
        Capa::Movil => {
            let (w, h) = (ancho - 2. * MARGEN, alto - 2. * MARGEN);
            (escena(p, true, w.max(1.), h.max(1.)), [-MARGEN, -MARGEN, ancho, alto])
        }
        Capa::Junta => (
            escena(p, false, ancho, alto) + &escena(p, true, ancho, alto),
            [0., 0., ancho, alto],
        ),
        Capa::Textura(base) => (loseta(p, base), [0., 0., ancho, alto]),
        Capa::Miniatura => {
            let alto = ESCENA_MINI * alto / ancho;
            let cuerpo = escena(p, false, ESCENA_MINI, alto) + &escena(p, true, ESCENA_MINI, alto);
            (cuerpo, [0., 0., ESCENA_MINI, alto])
        }
    };
    let [x, y, vw, vh] = vista;
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{x} {y} {vw} {vh}" preserveAspectRatio="none">{cuerpo}</svg>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ambientes::{Catalogo, contraste::{TEXTO, contraste}};
    use crate::bridge::raster_cache::load_or_rasterize_svg;

    /// Los píxeles en RGBA recto.
    fn pixeles_de(svg: &str, w: u32, h: u32) -> Vec<[u8; 4]> {
        let imagen = load_or_rasterize_svg(None, "", svg, w, h, 1.).expect("se dibuja").image;
        let bytes = imagen.as_bytes(0).unwrap();
        bytes.chunks_exact(4).map(|p| [p[2], p[1], p[0], p[3]]).collect()
    }

    fn sobre(fondo: u32, [r, g, b, a]: [u8; 4]) -> u32 {
        crate::views::theme::mix(fondo, u32::from_be_bytes([0, r, g, b]), f32::from(a) / 255.)
    }

    #[test]
    fn scenes_and_textures_keep_the_text_readable_in_every_pixel() {
        const W: u32 = 480;
        const H: u32 = 320;
        for ambiente in Catalogo::de_fabrica().ambientes {
            for oscuro in ambiente.variantes() {
                let p = ambiente.paleta(oscuro);
                let fija = pixeles_de(&svg(p, Capa::Fija, W, H), W, H);
                let movil = pixeles_de(&svg(p, Capa::Movil, W, H), W, H);
                let mut vistos: Vec<u32> = fija
                    .iter()
                    .zip(&movil)
                    .map(|(a, b)| sobre(sobre(p.bg, *a), *b))
                    .collect();
                for base in [p.bg, p.surface] {
                    let trama = svg(p, Capa::Textura(base), LOSETA, LOSETA);
                    vistos.extend(pixeles_de(&trama, LOSETA, LOSETA).iter().map(|c| sobre(base, *c)));
                }
                vistos.sort_unstable();
                vistos.dedup();
                assert!(vistos.len() > 2 || p.estilo.fondo == Fondo::Liso);
                for fondo in vistos {
                    for texto in [p.ink, p.ink_muted, p.accent_text, p.ok, p.warn, p.danger] {
                        assert!(
                            contraste(texto, fondo) >= TEXTO,
                            "{} {oscuro}: {texto:06x} sobre {fondo:06x}",
                            ambiente.nombre(crate::idioma::Idioma::Es)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn every_choice_draws_and_only_declared_layers_move() {
        let base = Catalogo::de_fabrica().ambientes[0].paleta(true);
        for fondo in Fondo::TODAS {
            let mut p = base;
            p.estilo.fondo = *fondo;
            p.estilo.fondo_pct = 100;
            // También en una ventana mínima.
            for (w, h) in [(1280., 832.), (64., 64.)] {
                assert_eq!(escena(p, false, w, h).is_empty(), *fondo == Fondo::Liso);
                assert_eq!(escena(p, true, w, h).is_empty(), !tiene_capa_movil(*fondo));
                assert!(!escena(p, false, w, h).contains("NaN"));
            }
        }
        for textura in Textura::TODAS {
            let mut p = base;
            p.estilo.textura = *textura;
            p.estilo.textura_pct = 100;
            assert_eq!(loseta(p, p.bg).is_empty(), *textura == Textura::Ninguna);
        }
    }

    #[test]
    fn drawings_are_repeatable() {
        let p = Catalogo::de_fabrica().ambientes[10].paleta(true);
        assert_eq!(svg(p, Capa::Movil, 640, 480), svg(p, Capa::Movil, 640, 480));
    }
}
