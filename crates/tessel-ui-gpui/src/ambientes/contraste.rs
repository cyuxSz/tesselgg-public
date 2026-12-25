//! Contraste WCAG de una paleta y colores de adorno que nunca lo bajan.

use crate::idioma::{self, Idioma};
use crate::views::theme::{ThemePalette, mix};

pub const TEXTO: f32 = 4.5;
pub const CONTROL: f32 = 3.0;
/// Margen para el redondeo a 8 bits al mezclar.
const TEXTO_CON_MARGEN: f32 = 4.6;

const PESOS: [f32; 3] = [0.2126, 0.7152, 0.0722];

fn canales(color: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.)
}

fn lineal(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn suma_pesada(canales: [f32; 3]) -> f32 {
    canales.into_iter().zip(PESOS).map(|(v, peso)| v * peso).sum()
}

pub fn luminancia(color: u32) -> f32 {
    suma_pesada(canales(color).map(lineal))
}

pub fn contraste(a: u32, b: u32) -> f32 {
    let (a, b) = (luminancia(a), luminancia(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Un par de colores que no llega al mínimo.
#[derive(Clone, Debug, PartialEq)]
pub struct Falla {
    pub color: &'static str,
    pub sobre: &'static str,
    pub medido: f32,
    pub minimo: f32,
}

/// El peor par de cada color que no llega. Vacío si la paleta cumple.
pub fn revisar(p: &ThemePalette, idioma: Idioma) -> Vec<Falla> {
    let fondos = [
        ("bg", p.bg),
        ("surface", p.surface),
        ("surface_2", p.surface_2),
        ("mat_bg", p.mat_bg),
    ];
    // La app escribe con `ok`, `warn` y `danger`: cuentan como texto.
    let colores = [
        ("ink", p.ink, TEXTO),
        ("ink_muted", p.ink_muted, TEXTO),
        ("accent_text", p.accent_text, TEXTO),
        ("ok", p.ok, TEXTO),
        ("warn", p.warn, TEXTO),
        ("danger", p.danger, TEXTO),
        ("border", p.border, CONTROL),
        ("accent", p.accent, CONTROL),
    ];
    let boton = Falla {
        color: idioma::ajustes::AMB_TEXTO_BOTONES.get(idioma),
        sobre: "accent",
        medido: contraste(p.on_accent(), p.accent),
        minimo: TEXTO,
    };
    colores
        .into_iter()
        .filter_map(|(color, valor, minimo)| {
            fondos
                .iter()
                .map(|(sobre, fondo)| Falla {
                    color,
                    sobre,
                    medido: contraste(valor, *fondo),
                    minimo,
                })
                .min_by(|a, b| a.medido.total_cmp(&b.medido))
        })
        .chain([boton])
        .filter(|falla| falla.medido < falla.minimo)
        .collect()
}

/// Colores para dibujar detrás del texto. Todo lo que sale de `tinta` cae en un conjunto convexo
/// que contiene a `base`: ninguna mezcla de tintas, con la opacidad que sea, baja el contraste de
/// los textos por debajo del mínimo.
#[derive(Clone, Copy, Debug)]
pub struct Tintas {
    base: u32,
    /// Luminancia máxima (textos claros). Es convexa: una mezcla nunca supera al más claro.
    techo: f32,
    /// Mínimo de la suma pesada de canales (textos oscuros). Como la luminancia es convexa,
    /// `luminancia(c) >= lineal(suma pesada de c)`.
    suelo: f32,
    /// Falso si `base` queda fuera del conjunto: entonces no hay mezcla que se pueda asegurar y
    /// solo se pinta `base`.
    hay: bool,
}

impl Tintas {
    pub fn new(base: u32, p: &ThemePalette) -> Self {
        let claridad = luminancia(base);
        let (mut techo, mut suelo) = (1.0_f32, 0.0_f32);
        for texto in [p.ink, p.ink_muted, p.accent_text, p.ok, p.warn, p.danger].map(luminancia) {
            if texto > claridad {
                techo = techo.min((texto + 0.05) / TEXTO_CON_MARGEN - 0.05);
            } else {
                suelo = suelo.max((texto + 0.05) * TEXTO_CON_MARGEN - 0.05);
            }
        }
        // A la escala de los canales: la inversa de `lineal`.
        let suelo = if suelo <= 0.003_130_8 {
            suelo * 12.92
        } else {
            1.055 * suelo.powf(1. / 2.4) - 0.055
        };
        let mut tintas = Self { base, techo, suelo, hay: false };
        tintas.hay = tintas.segura(base);
        tintas
    }

    fn segura(&self, color: u32) -> bool {
        luminancia(color) <= self.techo && suma_pesada(canales(color)) >= self.suelo
    }

    /// `base` llevada hacia `color` en `t`, hasta donde el texto se siga leyendo.
    pub fn tinta(&self, color: u32, t: f32) -> u32 {
        if !self.hay {
            return self.base;
        }
        (0..=32)
            .map(|paso| mix(self.base, color, t.clamp(0., 1.) * (1. - paso as f32 / 32.)))
            .find(|mezcla| self.segura(*mezcla))
            .unwrap_or(self.base)
    }
}
