//! Centrado óptico, esquinas concéntricas y cifras que no bailan. Lo usan todas las pantallas.

use std::{cell::RefCell, collections::HashMap};

use gpui_kit::*;
use resvg::{tiny_skia, usvg};

/// Lado de la rejilla en la que se dibujan los iconos.
pub(crate) const REJILLA: f32 = 24.;
/// Lo que ocupa el dígito más ancho de Chakra Petch, en partes del tamaño de letra. La letra no trae
/// cifras de ancho fijo: un «1» mide poco más de la mitad que un «0».
const ANCHO_CIFRA: f32 = 0.652;

/// Lo que hay que mover un triángulo hacia su punta para que su masa quede en el centro: el centro
/// de masa está a un tercio de la base y el de la caja, a la mitad. `radio` es el de sus puntas.
#[cfg(test)]
fn corrimiento_triangulo(ancho: f32, radio: f32) -> f32 {
    ((ancho - 2. * radio) / 6.).max(0.)
}

/// Radio de una esquina que va dentro de otra a `separacion` de distancia, contando el borde.
pub(crate) fn radio_interior(exterior: f32, separacion: f32) -> f32 {
    (exterior - separacion).max(0.)
}

/// Cuánto mover un icono de la rejilla para centrarlo por su masa y no por su caja. No acerca su
/// trazo a menos de `margen` del borde. Se mide una vez por icono.
pub(crate) fn corrimiento(marca: &str, margen: f32) -> (f32, f32) {
    thread_local! {
        static MEDIDOS: RefCell<HashMap<String, Option<Medida>>> = RefCell::default();
    }
    let medida = MEDIDOS.with_borrow_mut(|medidos| {
        if let Some(medida) = medidos.get(marca) {
            return *medida;
        }
        let medida = medir(marca);
        medidos.insert(marca.to_owned(), medida);
        medida
    });
    medida.map_or((0., 0.), |m| {
        let eje = |masa: f32, (desde, hasta): (f32, f32)| {
            let (menos, mas) = ((margen - desde).min(0.), (REJILLA - margen - hasta).max(0.));
            (REJILLA / 2. - masa).clamp(menos, mas)
        };
        (eje(m.masa.0, m.x), eje(m.masa.1, m.y))
    })
}

/// El trazo común de los iconos, en unidades de la rejilla.
pub(crate) fn trazo(marca: &str, color: u32) -> String {
    format!(
        r##"<g stroke="#{color:06x}" stroke-width="1.7" fill="none" stroke-linecap="round" stroke-linejoin="round">{marca}</g>"##
    )
}

#[derive(Clone, Copy)]
struct Medida {
    masa: (f32, f32),
    x: (f32, f32),
    y: (f32, f32),
}

fn medir(marca: &str) -> Option<Medida> {
    const PUNTOS: f32 = 4.;
    /// Aire para ver también lo que se sale de la rejilla.
    const AIRE: f32 = 2.;
    let lado = ((REJILLA + 2. * AIRE) * PUNTOS) as u32;
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{lado}" height="{lado}"><g transform="scale({PUNTOS}) translate({AIRE} {AIRE})">{}</g></svg>"#,
        trazo(marca, 0)
    );
    let arbol = usvg::Tree::from_str(&svg, &usvg::Options::default()).ok()?;
    let mut imagen = tiny_skia::Pixmap::new(lado, lado)?;
    resvg::render(&arbol, tiny_skia::Transform::identity(), &mut imagen.as_mut());
    let (mut total, mut sx, mut sy) = (0., 0., 0.);
    let (mut x, mut y) = ((f32::MAX, f32::MIN), (f32::MAX, f32::MIN));
    for (i, punto) in imagen.pixels().iter().enumerate() {
        let peso = f32::from(punto.alpha());
        if peso == 0. {
            continue;
        }
        let en = |n: usize| (n as f32 + 0.5) / PUNTOS - AIRE;
        let (px, py) = (en(i % lado as usize), en(i / lado as usize));
        total += peso;
        sx += peso * px;
        sy += peso * py;
        let medio = 0.5 / PUNTOS;
        x = (x.0.min(px - medio), x.1.max(px + medio));
        y = (y.0.min(py - medio), y.1.max(py + medio));
    }
    (total > 0.).then(|| Medida { masa: (sx / total, sy / total), x, y })
}

/// Un texto cuyas cifras ocupan todas lo mismo: al cambiar no mueve lo que tiene al lado.
/// `letra` es el tamaño del texto.
pub(crate) fn cifras(texto: &str, letra: f32) -> Div {
    let mut fila = div().flex().flex_shrink_0().whitespace_nowrap();
    for (es_cifra, tramo) in tramos(texto) {
        if es_cifra {
            fila = fila.children(tramo.chars().map(|cifra| {
                div()
                    .flex()
                    .flex_shrink_0()
                    .justify_center()
                    .w(px(letra * ANCHO_CIFRA))
                    .child(cifra.to_string())
            }));
        } else {
            // Un espacio al borde de un tramo no ocupa nada: se pone el que no se corta.
            fila = fila.child(tramo.replace(' ', "\u{a0}"));
        }
    }
    fila
}

/// Parte un texto en tramos de cifras y de lo demás.
fn tramos(texto: &str) -> Vec<(bool, String)> {
    let mut tramos: Vec<(bool, String)> = Vec::new();
    for letra in texto.chars() {
        let cifra = letra.is_ascii_digit();
        match tramos.last_mut() {
            Some((igual, tramo)) if *igual == cifra => tramo.push(letra),
            _ => tramos.push((cifra, letra.to_string())),
        }
    }
    tramos
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ambientes::Catalogo;
    use crate::views::session_dock::{ICON_KEYBOARD, ICON_PAD, ICON_PLAY};
    use crate::views::store_logo::store_mark;

    #[::core::prelude::v1::test]
    fn un_triangulo_se_mueve_un_sexto_de_su_ancho_hacia_la_punta() {
        assert_eq!(corrimiento_triangulo(12., 0.), 2.);
        assert_eq!(corrimiento_triangulo(12., 1.5), 1.5);
        // Con puntas tan redondas ya es un círculo: está centrado.
        assert_eq!(corrimiento_triangulo(3., 1.5), 0.);
        assert_eq!(corrimiento_triangulo(3., 9.), 0.);
    }

    #[::core::prelude::v1::test]
    fn el_triangulo_de_jugar_queda_donde_dice_la_formula() {
        // De 7 a 19: su caja está centrada en 13 y la rejilla en 12.
        let (dx, dy) = corrimiento(ICON_PLAY, 0.);
        let desde_su_caja = 13. + dx - 12.;
        assert!((desde_su_caja - corrimiento_triangulo(12., 0.)).abs() < 0.1, "{dx}");
        assert!(dy.abs() < 0.05, "{dy}");
    }

    #[::core::prelude::v1::test]
    fn los_iconos_quedan_centrados_por_su_masa_y_dentro_de_la_rejilla() {
        let lupa = r#"<circle cx="10" cy="10" r="7"/><path d="M15 15l6 6"/>"#;
        let tiendas = ["HUB", "STM", "GOG", "EPC", "BNET", "LOC"].map(store_mark);
        for marca in [lupa, ICON_KEYBOARD, ICON_PAD, ICON_PLAY].into_iter().chain(tiendas) {
            for margen in [0., 2.] {
                let m = medir(marca).unwrap();
                let (dx, dy) = corrimiento(marca, margen);
                for (masa, d, (desde, hasta)) in [(m.masa.0, dx, m.x), (m.masa.1, dy, m.y)] {
                    // Centrado, o pegado al margen si no cabe más allá.
                    let centrado = (masa + d - 12.).abs() < 0.01;
                    let al_borde = (desde + d - margen).abs() < 0.01
                        || (hasta + d - (REJILLA - margen)).abs() < 0.01;
                    let sin_sitio = d == 0. && (desde < margen || hasta > REJILLA - margen);
                    assert!(centrado || al_borde || sin_sitio, "{marca} {margen}: {masa} {d}");
                    assert!((masa + d - 12.).abs() <= (masa - 12.).abs() + 0.01, "{marca}");
                }
            }
        }
        // Uno simétrico no se mueve, y uno que no se entiende tampoco.
        let (x, y) = corrimiento(r#"<path d="M5 5l14 14M5 19L19 5"/>"#, 0.);
        assert!(x.abs() < 0.05 && y.abs() < 0.05);
        assert_eq!(corrimiento("<path", 0.), (0., 0.));
        assert_eq!(corrimiento("", 0.), (0., 0.));
    }

    #[::core::prelude::v1::test]
    fn las_esquinas_de_dentro_son_concentricas() {
        assert_eq!(radio_interior(16., 2.), 14.);
        assert_eq!(radio_interior(11., 5.), 6.);
        // Más separación que radio: recta, nunca negativa.
        assert_eq!(radio_interior(9., 12.), 0.);
        assert_eq!(radio_interior(0., 4.), 0.);
        for ambiente in Catalogo::de_fabrica().ambientes {
            for oscuro in ambiente.variantes() {
                let fuera = ambiente.paleta(oscuro).radio(16.);
                assert!(radio_interior(fuera, 2.) <= fuera);
            }
        }
    }

    #[::core::prelude::v1::test]
    fn las_cifras_se_separan_sin_perder_nada() {
        for texto in ["", "8 GB", "100%", "9999 juegos", "P1", "sin cifras", "1–4P", "12:05"] {
            let partes = tramos(texto);
            assert_eq!(partes.iter().map(|(_, t)| t.as_str()).collect::<String>(), texto);
            assert!(partes.windows(2).all(|par| par[0].0 != par[1].0));
        }
        assert_eq!(tramos("8 GB"), [(true, "8".to_owned()), (false, " GB".to_owned())]);
    }

    /// Ninguna cifra de la letra de la app se sale de su casilla.
    #[::core::prelude::v1::test]
    fn cada_cifra_cabe_en_su_casilla() {
        for cifra in '0'..='9' {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><text x="0" y="80" font-family="Chakra Petch" font-weight="700" font-size="100">{cifra}</text></svg>"#
            );
            let mut opciones = usvg::Options::default();
            for letra in crate::fonts::FILES {
                opciones.fontdb_mut().load_font_data(letra.to_vec());
            }
            let arbol = usvg::Tree::from_str(&svg, &opciones).unwrap();
            let caja = arbol.root().abs_bounding_box();
            assert!(caja.width() > 0. && caja.width() <= ANCHO_CIFRA * 100., "{cifra}: {}", caja.width());
        }
    }
}
