//! Pinta el estilo de un ambiente: la escena de fondo, la textura y el remate de paneles y barras.
//! Todo va detrás del contenido y nunca ocupa sitio: no mueve ni tapa nada.

use std::{sync::Arc, time::Duration};

use gpui_kit::*;

use super::theme::{ThemePalette, mix};
use crate::ambientes::{
    Adorno, Fondo, Movimiento, Textura, Trazo,
    contraste::Tintas,
    dibujo::{Capa, LOSETA, MARGEN, Subida, tiene_capa_movil},
    imagenes::{Clave, guardada, pedir, soltar_escena, vigente},
};

/// Cuánto se aparta la capa que se mueve; menos que lo que sobresale.
const VAIVEN: f32 = MARGEN * 0.75;
/// Las miniaturas no necesitan más detalle, y así caben cientos.
pub const ESCALA_MINI: f32 = 1.5;

type Punto = Point<Pixels>;

fn nada() -> Corners<Pixels> {
    Corners::default()
}

/// Repite la loseta de textura desde la esquina de `area`.
pub(super) fn pintar_textura(p: ThemePalette, base: u32, area: Bounds<Pixels>, window: &mut Window) {
    if p.estilo.textura == Textura::Ninguna || p.estilo.textura_pct == 0 {
        return;
    }
    let lado = LOSETA as f32;
    let clave = Clave::new(p, Capa::Textura(base), lado, lado, window.scale_factor());
    let Some((_, imagen)) = pedir(clave) else { return };
    // Fuera de la vista no se pinta: hay paneles más altos que la ventana.
    let visible = area.intersect(&window.content_mask().bounds);
    let desde = |total: Pixels, inicio: Pixels| (f32::from(inicio - total) / lado).floor().max(0.);
    let mut y = area.top() + px(desde(area.top(), visible.top()) * lado);
    while y < visible.bottom() {
        let mut x = area.left() + px(desde(area.left(), visible.left()) * lado);
        while x < visible.right() {
            let loseta = Bounds::new(point(x, y), size(px(lado), px(lado)));
            let _ = window.paint_image(area.intersect(&loseta), loseta, nada(), imagen.clone(), 0, false);
            x += px(lado);
        }
        y += px(lado);
    }
}

fn capa(p: ThemePalette, cual: Capa) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let escala = window.scale_factor();
            let clave = |cual, area: Bounds<Pixels>| {
                Clave::new(p, cual, area.size.width.into(), area.size.height.into(), escala)
            };
            let pedida = clave(cual, bounds);
            let lista = pedir(pedida);
            // Al pasar de quieto a animado, o al revés, se ve lo de antes hasta que está lo nuevo.
            if cual == Capa::Junta {
                if lista.is_none() {
                    for (cual, area) in [(Capa::Fija, bounds), (Capa::Movil, bounds.dilate(px(MARGEN)))] {
                        let pedida = clave(cual, area);
                        pintar_capa(guardada(pedida), &pedida, area, window);
                    }
                }
            } else {
                let junta = clave(Capa::Junta, bounds);
                if let Some(antes) = guardada(junta) {
                    if cual == Capa::Fija {
                        pintar_capa(Some(antes), &junta, bounds, window);
                    }
                    return;
                }
            }
            pintar_capa(lista, &pedida, bounds, window);
        },
    )
    .size_full()
}

fn pintar_capa(
    lista: Option<(Clave, Arc<RenderImage>)>,
    pedida: &Clave,
    area: Bounds<Pixels>,
    window: &mut Window,
) {
    let Some((clave, imagen)) = lista else { return };
    // Si la ventana creció y aún está la imagen de antes, se agranda para no dejar hueco.
    let factor = clave.cubrir(pedida);
    let lado = |v: u32| px(v as f32 * factor);
    let entera = Bounds::new(area.origin, size(lado(clave.ancho), lado(clave.alto)));
    let _ = window.paint_image(entera, entera, nada(), imagen, 0, false);
}

/// Un fondo sin escena no guarda las imágenes de la que hubo.
fn sin_escena() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |_, _, window, cx| {
            for imagen in soltar_escena() {
                cx.drop_image(imagen, Some(window));
            }
        },
    )
    .absolute()
    .size_0()
}

/// Qué se pinta de la escena de un ambiente.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Escena {
    Nada,
    Entera(Capa),
    /// La capa fija y, encima, la que se mueve: pide un cuadro tras otro.
    Animada,
}

fn escena(p: &ThemePalette, quieto: bool) -> Escena {
    if p.estilo.fondo == Fondo::Liso || p.estilo.fondo_pct == 0 {
        // No hay nada que dibujar: una imagen vacía pesaría lo que la ventana entera.
        Escena::Nada
    } else if !tiene_capa_movil(p.estilo.fondo) {
        Escena::Entera(Capa::Fija)
    } else if quieto || p.estilo.movimiento == Movimiento::Quieto {
        Escena::Entera(Capa::Junta)
    } else {
        Escena::Animada
    }
}

/// La escena del ambiente, detrás de toda la ventana. `quieto` no registra ninguna animación.
pub fn fondo(p: ThemePalette, intensidad_pct: u8, quieto: bool) -> Div {
    let raiz = div().absolute().inset_0().overflow_hidden();
    if intensidad_pct == 0 {
        return raiz;
    }
    // Sube pronto: a media intensidad la escena ya se reconoce.
    let falta = 1. - f32::from(intensidad_pct.min(100)) / 100.;
    let opacidad = 1. - falta * falta;
    let movimiento = p.estilo.movimiento;
    let raiz = raiz.opacity(opacidad);
    let raiz = match escena(&p, quieto) {
        Escena::Nada => raiz.child(sin_escena()),
        Escena::Entera(cual) => raiz.child(capa(p, cual)),
        Escena::Animada => {
            let raiz = raiz.child(capa(p, Capa::Fija));
            let movil = move |x: f32, y: f32| {
                div()
                    .absolute()
                    .left(px(x - MARGEN))
                    .right(px(-x - MARGEN))
                    .top(px(y - MARGEN))
                    .bottom(px(-y - MARGEN))
            };
            raiz.child(movil(0., 0.).child(capa(p, Capa::Movil)).with_animation(
                "ambiente-movil",
                Animation::new(Duration::from_secs(p.estilo.movimiento_s.into())).repeat(),
                move |capa, t| {
                    let (x, y, opacidad) = desplazamiento(movimiento, t);
                    capa.left(px(x - MARGEN))
                        .right(px(-x - MARGEN))
                        .top(px(y - MARGEN))
                        .bottom(px(-y - MARGEN))
                        .opacity(opacidad)
                },
            ))
        }
    };
    raiz.child(
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| pintar_textura(p, p.bg, bounds, window),
        )
        .absolute()
        .inset_0(),
    )
}

/// Dónde está la capa móvil en el momento `t` (0–1) de la vuelta: empieza y termina en su sitio.
fn desplazamiento(movimiento: Movimiento, t: f32) -> (f32, f32, f32) {
    let vuelta = std::f32::consts::TAU * t;
    match movimiento {
        Movimiento::Quieto => (0., 0., 1.),
        Movimiento::Deriva => (VAIVEN * vuelta.sin(), 0., 1.),
        Movimiento::Vaiven => (VAIVEN * vuelta.sin(), VAIVEN * 0.5 * (2. * vuelta).sin(), 1.),
        Movimiento::Respiro => (0., 0., 0.75 + 0.25 * vuelta.cos()),
    }
}

/// La escena encogida para una miniatura, sin animar.
pub fn miniatura(p: ThemePalette) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let escala = window.scale_factor().min(ESCALA_MINI);
            let (w, h) = (bounds.size.width.into(), bounds.size.height.into());
            if let Some((_, imagen)) = pedir(Clave::new(p, Capa::Miniatura, w, h, escala)) {
                let _ = window.paint_image(bounds, bounds, nada(), imagen, 0, false);
            }
        },
    )
    .absolute()
    .inset_0()
}

/// Los colores de un remate. Sobre un panel puede pasar texto por encima y van medidos; en el
/// filo de la barra no hay texto y van enteros.
#[derive(Clone, Copy)]
struct Colores {
    acento: u32,
    ok: u32,
    aviso: u32,
    borde: u32,
    tinta: u32,
    barras: [u32; 5],
}

impl Colores {
    fn plenos(p: &ThemePalette) -> Self {
        Self {
            acento: p.accent,
            ok: p.ok,
            aviso: p.warn,
            borde: p.border,
            tinta: p.ink,
            barras: Subida::colores(p),
        }
    }

    fn medidos(p: &ThemePalette, base: u32) -> Self {
        let tintas = Tintas::new(base, p);
        Self {
            acento: tintas.tinta(p.accent, 1.),
            ok: tintas.tinta(p.ok, 1.),
            aviso: tintas.tinta(p.warn, 1.),
            borde: tintas.tinta(p.border, 1.),
            tinta: tintas.tinta(p.ink, 0.8),
            barras: Subida::colores(p).map(|color| tintas.tinta(color, 1.)),
        }
    }
}

/// Varias figuras cerradas de un mismo color en un solo trazo.
fn rellenar(figuras: impl IntoIterator<Item = Vec<Punto>>, color: u32, window: &mut Window) {
    let mut camino = PathBuilder::fill();
    let mut vacio = true;
    for figura in figuras {
        let Some((primero, resto)) = figura.split_first() else {
            continue;
        };
        vacio = false;
        camino.move_to(*primero);
        for punto in resto {
            camino.line_to(*punto);
        }
        camino.close();
    }
    if !vacio && let Ok(camino) = camino.build() {
        window.paint_path(camino, rgb(color));
    }
}

fn caja(x: Pixels, y: Pixels, w: f32, h: f32) -> Bounds<Pixels> {
    Bounds::new(point(x, y), size(px(w), px(h)))
}

/// Un número fijo entre 0 y 1 para cada `i`: el temblor no cambia de un cuadro a otro.
pub(super) fn temblor(i: usize) -> f32 {
    let v = (i as u32).wrapping_mul(0x9E37_79B9) ^ 0x5BD1_E995;
    ((v ^ (v >> 13)).wrapping_mul(0x5BD1_E995) >> 16) as f32 / 65_535.
}

/// Borde izquierdo y ancho de cada color del remate de barras, desde el inicio de un filo de `w`.
/// Si detrás suben las franjas de la escena, cada color cae sobre la suya, y quien pinta recorta lo
/// que se salga. Si no están, o cabe menos de la mitad, van juntos a la derecha.
fn sitio_de_barras(escena: Option<&Subida>, x: f32, y: f32, w: f32) -> ([f32; 5], f32) {
    if let Some(s) = escena
        && y < s.hasta
        && s.x[0] >= x
        && s.x[2] + s.ancho <= x + w
    {
        return (s.x.map(|franja| franja - x), s.ancho);
    }
    (std::array::from_fn(|i| w - 176. + 30. * i as f32), 30.)
}

/// Las franjas de la escena que se ve en esta ventana, si las tiene.
fn franjas(p: &ThemePalette, window: &Window) -> Option<Subida> {
    if p.estilo.fondo != Fondo::Barras {
        return None;
    }
    let v = window.viewport_size();
    // La escena se dibuja un poco más grande que la ventana, y al cambiar de tamaño se sigue viendo
    // la anterior hasta que llega la nueva.
    let pedida = Clave::new(
        *p,
        Capa::Fija,
        v.width.into(),
        v.height.into(),
        window.scale_factor(),
    );
    let escena = vigente(pedida);
    Some(Subida::new(escena.ancho as f32, escena.alto as f32).agrandada(escena.cubrir(&pedida)))
}

/// Remate de 5 puntos de alto a lo largo de un filo.
fn pintar_tira(p: &ThemePalette, c: Colores, filo: Bounds<Pixels>, window: &mut Window) {
    let (x, y) = (filo.left(), filo.top());
    let (w, h): (f32, f32) = (filo.size.width.into(), filo.size.height.into());
    let cada = |paso: f32| (0..(w / paso) as usize).map(move |i| (i, i as f32 * paso));
    let en = |dx: f32, dy: f32| point(x + px(dx), y + px(dy));
    match p.estilo.adorno {
        Adorno::Ninguno => {}
        Adorno::BarrasColor => {
            let (sitios, ancho) = sitio_de_barras(franjas(p, window).as_ref(), x.into(), y.into(), w);
            for (desde, color) in sitios.into_iter().zip(c.barras) {
                let ancho = ancho.min(w - desde);
                if desde >= 0. && ancho > 0. {
                    window.paint_quad(fill(caja(x + px(desde), y, ancho, h), rgb(color)));
                }
            }
        }
        Adorno::Hojas => rellenar(
            cada(26.).map(|(i, dx)| {
                let alto = if i % 2 == 0 { 0. } else { h };
                vec![en(dx, h * 0.5), en(dx + 7., alto), en(dx + 17., h * 0.5), en(dx + 7., h - alto.min(h * 0.5))]
            }),
            c.ok,
            window,
        ),
        Adorno::Cortes => {
            let corte = |dx: f32, ancho: f32| vec![en(dx + h, 0.), en(dx + ancho + h, 0.), en(dx + ancho, h), en(dx, h)];
            rellenar([corte(w * 0.62, w * 0.22)], c.acento, window);
            rellenar((0..6).map(|i| corte(w * 0.85 + 12. * i as f32, 6.)), c.ok, window);
        }
        Adorno::Velocidad => rellenar(
            cada(46.).map(|(i, dx)| {
                let (largo, dy) = (24. + 70. * temblor(i), h * temblor(i + 99));
                vec![en(dx, dy), en((dx + largo).min(w), h * 0.5), en(dx, dy + 1.8)]
            }),
            c.tinta,
            window,
        ),
        Adorno::Horizonte => window.paint_quad(fill(
            caja(x, y + px(h - 3.), w, 3.),
            linear_gradient(
                90.,
                linear_color_stop(rgb(c.acento), 0.),
                linear_color_stop(rgb(c.ok), 1.),
            ),
        )),
        Adorno::Caracteres => {
            for (_, dx) in cada(12.) {
                for dy in [0., 3.] {
                    window.paint_quad(fill(caja(x + px(dx), y + px(dy), 10., 1.), rgb(c.acento)));
                }
            }
        }
        Adorno::LuzBaja => window.paint_quad(fill(
            caja(x, y + px(h - 3.), w, 3.),
            linear_gradient(
                90.,
                linear_color_stop(super::color_alpha(c.aviso, 0), 0.25),
                linear_color_stop(rgb(c.aviso), 1.),
            ),
        )),
        Adorno::Cotas => {
            for (i, dx) in cada(12.) {
                let alto = if i % 5 == 0 { h } else { h * 0.45 };
                window.paint_quad(fill(caja(x + px(dx), y + px(h - alto), 1., alto), rgb(c.borde)));
            }
        }
        Adorno::Desfase => {
            for (dx, dy, color) in [(0., 0., c.ok), (6., 2.2, c.acento)] {
                let borde = |abajo: bool| {
                    cada(9.).map(move |(i, x)| {
                        let salto = temblor(i + usize::from(abajo) * 77) * 1.1;
                        en(x + dx, dy + if abajo { 2.6 - salto } else { salto })
                    })
                };
                let mut figura: Vec<_> = borde(false).collect();
                figura.extend(borde(true).collect::<Vec<_>>().into_iter().rev());
                rellenar([figura], color, window);
            }
        }
        Adorno::Estrellas => {
            window.paint_quad(fill(
                caja(x, y + px(h - 2.), w, 2.),
                linear_gradient(
                    90.,
                    linear_color_stop(rgb(c.ok), 0.),
                    linear_color_stop(rgb(c.borde), 1.),
                ),
            ));
            for (i, dx) in cada(54.) {
                let lado = 1. + (temblor(i) * 2.).floor();
                let sitio = caja(x + px(dx + 40. * temblor(i + 7)), y, lado, lado);
                window.paint_quad(fill(sitio, rgb(c.tinta)).corner_radii(px(lado / 2.)));
            }
        }
        Adorno::Perforaciones => {
            for (_, dx) in cada(16.) {
                let hueco = caja(x + px(dx + 4.), y, 8., h - 1.);
                window.paint_quad(fill(hueco, rgb(c.borde)).corner_radii(px(1.5)));
            }
        }
        Adorno::Bloques => {
            for (i, dx) in cada(5.) {
                if temblor(i / 2) > 0.45 {
                    let color = if i % 7 == 0 { c.acento } else { c.borde };
                    window.paint_quad(fill(caja(x + px(dx), y + px(h - 5.), 5., 5.), rgb(color)));
                }
            }
        }
        Adorno::Sello => {
            // Una pincelada: entra gruesa y se seca.
            let largo = w * 0.72;
            let pasos = (largo / 14.).max(1.) as usize;
            let lado = |abajo: bool| {
                (0..=pasos).map(move |i| {
                    let v = i as f32 / pasos as f32;
                    let medio = h * 0.5 * (1. - v * v) * (0.7 + 0.3 * temblor(i + usize::from(abajo) * 31));
                    en(v * largo, h * 0.5 + if abajo { medio } else { -medio })
                })
            };
            let mut figura: Vec<_> = lado(false).collect();
            figura.extend(lado(true).collect::<Vec<_>>().into_iter().rev());
            rellenar([figura], c.tinta, window);
        }
    }
}

/// Dibujo de las esquinas de un panel.
fn pintar_esquinas(adorno: Adorno, c: Colores, area: Bounds<Pixels>, window: &mut Window) {
    let (izq, arr, der, aba) = (area.left(), area.top(), area.right(), area.bottom());
    // Desde la esquina de arriba a la derecha y desde la de abajo a la izquierda.
    let ne = |dx: f32, dy: f32| point(der - px(dx), arr + px(dy));
    let so = |dx: f32, dy: f32| point(izq + px(dx), aba - px(dy));
    match adorno {
        Adorno::Ninguno => {}
        Adorno::BarrasColor => {
            for (i, color) in [c.acento, c.aviso, c.ok, c.borde].into_iter().enumerate() {
                let r = 18. + 8. * i as f32;
                let mut arco = PathBuilder::stroke(px(6.));
                arco.move_to(point(der - px(r), aba));
                arco.curve_to(point(der, aba - px(r)), point(der - px(r), aba - px(r)));
                if let Ok(arco) = arco.build() {
                    window.paint_path(arco, rgb(color));
                }
            }
        }
        Adorno::Hojas => {
            for (color, hojas) in [(c.ok, [(8., 44.), (34., 38.)]), (c.borde, [(20., 52.), (48., 26.)])] {
                let mut camino = PathBuilder::fill();
                for (grados, largo) in hojas {
                    let (sen, cos) = f32::to_radians(grados).sin_cos();
                    let giro = |a: f32, b: f32| (a * cos - b * sen, a * sen + b * cos);
                    for esquina in [&ne as &dyn Fn(f32, f32) -> Punto, &so] {
                        let en = |a: f32, b: f32| {
                            let (dx, dy) = giro(a * largo, b * largo);
                            esquina(dx, dy)
                        };
                        camino.move_to(en(0., 0.));
                        camino.curve_to(en(1., 0.), en(0.45, -0.36));
                        camino.curve_to(en(0., 0.), en(0.45, 0.36));
                        camino.close();
                    }
                }
                if let Ok(camino) = camino.build() {
                    window.paint_path(camino, rgb(color));
                }
            }
        }
        Adorno::Cortes => {
            let banda = |a: f32, b: f32| vec![ne(b, 0.), ne(a, 0.), ne(0., a), ne(0., b)];
            rellenar([banda(0., 14.), banda(20., 23.)], c.acento, window);
            rellenar([banda(30., 32.), vec![so(0., 26.), so(0., 23.), so(23., 0.), so(26., 0.)]], c.ok, window);
        }
        Adorno::Velocidad => rellenar(
            (0..13).map(|i| {
                let a = (4. + 6.6 * i as f32 + 3. * temblor(i)).to_radians();
                let en = |a: f32, r: f32| ne(r * a.cos(), r * a.sin());
                vec![en(a - 0.022, 6.), en(a, 46. + 60. * temblor(i + 40)), en(a + 0.022, 6.)]
            }),
            c.tinta,
            window,
        ),
        Adorno::Horizonte => {
            for (i, dy) in [3., 8., 15., 25., 39.].into_iter().enumerate() {
                let color = mix(c.acento, c.ok, i as f32 / 4.);
                let linea = Bounds::from_corners(point(izq, aba - px(dy)), point(der, aba - px(dy - 1.)));
                window.paint_quad(fill(linea, rgb(color)));
            }
        }
        Adorno::Caracteres => {
            for dentro in [4., 7.] {
                let marco = area.inset(px(dentro));
                window.paint_quad(quad(marco, px(0.), transparent_black(), px(1.), rgb(c.acento), BorderStyle::Dashed));
            }
        }
        Adorno::LuzBaja => {
            let luz = linear_gradient(
                315.,
                linear_color_stop(super::color_alpha(c.aviso, 0), 0.45),
                linear_color_stop(super::color_alpha(c.aviso, 190), 1.),
            );
            window.paint_quad(fill(area, luz));
        }
        Adorno::Cotas => {
            for (x, y, sx, sy) in [(izq, arr, 1., 1.), (der, arr, -1., 1.), (izq, aba, 1., -1.), (der, aba, -1., -1.)] {
                let en = |dx: f32, dy: f32| point(x + px(dx * sx), y + px(dy * sy));
                for (a, b) in [((5., 7.), (20., 8.)), ((7., 5.), (8., 20.))] {
                    window.paint_quad(fill(Bounds::from_corners(
                        point(en(a.0, a.1).x.min(en(b.0, b.1).x), en(a.0, a.1).y.min(en(b.0, b.1).y)),
                        point(en(a.0, a.1).x.max(en(b.0, b.1).x), en(a.0, a.1).y.max(en(b.0, b.1).y)),
                    ), rgb(c.tinta)));
                }
            }
        }
        Adorno::Desfase => {
            for (dentro, color) in [(3., c.ok), (0., c.acento)] {
                let lado = |i: usize| temblor(i) * 1.6;
                let abajo = (0..=24).map(|i| {
                    let v = i as f32 / 24.;
                    point(izq + (der - izq) * v, aba - px(dentro + 3. + lado(i)))
                });
                let mut figura: Vec<_> = abajo.collect();
                figura.extend([point(der, aba - px(dentro)), point(izq, aba - px(dentro))]);
                rellenar([figura], color, window);
            }
            let trama = (0..6).flat_map(|i| (0..6 - i).map(move |j| (i, j)));
            for (i, j) in trama {
                let r = 2.6 - 0.36 * (i + j) as f32;
                let centro = ne(9. + 8. * i as f32, 9. + 8. * j as f32);
                let punto = caja(centro.x - px(r), centro.y - px(r), 2. * r, 2. * r);
                window.paint_quad(fill(punto, rgb(c.acento)).corner_radii(px(r)));
            }
        }
        Adorno::Estrellas => {
            for i in 0..26 {
                let lejos = temblor(i);
                let sitio = ne(8. + 190. * lejos * lejos, 8. + 90. * temblor(i + 50) * (1. - lejos));
                let lado = 1. + (temblor(i + 90) * 2.4).floor();
                let color = if i % 4 == 0 { c.ok } else { c.tinta };
                window.paint_quad(fill(caja(sitio.x, sitio.y, lado, lado), rgb(color)).corner_radii(px(lado / 2.)));
            }
        }
        Adorno::Perforaciones => {
            let ancho = f32::from(area.size.width);
            for i in 0..((ancho - 12.) / 16.).max(0.) as usize {
                let hueco = caja(izq + px(10. + 16. * i as f32), aba - px(7.), 8., 4.);
                window.paint_quad(fill(hueco, rgb(c.borde)).corner_radii(px(1.5)));
            }
        }
        Adorno::Bloques => {
            for (fila, largo) in [5_usize, 3, 2, 1, 1].into_iter().enumerate() {
                for i in 0..largo {
                    let color = if (i + fila) % 3 == 0 { c.acento } else { c.borde };
                    let (a, b) = (8. * i as f32, 8. * fila as f32);
                    window.paint_quad(fill(caja(ne(a + 8., 0.).x, arr + px(b), 8., 8.), rgb(color)));
                    window.paint_quad(fill(caja(izq + px(a), so(0., b + 8.).y, 8., 8.), rgb(color)));
                }
            }
        }
        Adorno::Sello => {
            let esquina = point(der - px(30.), aba - px(30.));
            let en = |dx: f32, dy: f32| esquina + point(px(dx), px(dy));
            rellenar([vec![en(1., 0.), en(21., 1.4), en(20., 21.), en(0., 20.)]], c.acento, window);
        }
    }
}

/// Un borde repasado a mano por dentro del panel.
fn pintar_trazo(p: &ThemePalette, color: u32, area: Bounds<Pixels>, radio: f32, window: &mut Window) {
    let extra = p.estilo.grosor() - 2.;
    match p.estilo.trazo {
        Trazo::Liso if extra > 0. => {
            let radio = px((radio - 2.).max(0.));
            window.paint_quad(quad(area, radio, transparent_black(), px(extra), rgb(p.border), BorderStyle::Solid));
        }
        Trazo::Liso => {}
        Trazo::Irregular => {
            let (w, h) = (f32::from(area.size.width), f32::from(area.size.height));
            let margen = 4. + radio * 0.12;
            let r = radio.min(w / 2. - margen).min(h / 2. - margen).max(0.);
            let mut camino = PathBuilder::stroke(px(p.estilo.grosor() * 0.6));
            for (i, (x, y)) in contorno(w - 2. * margen, h - 2. * margen, r, 22.).into_iter().enumerate() {
                let punto = area.origin
                    + point(
                        px(x + margen + 2.2 * (temblor(i) - 0.5)),
                        px(y + margen + 2.2 * (temblor(i + 500) - 0.5)),
                    );
                if i == 0 { camino.move_to(punto) } else { camino.line_to(punto) }
            }
            camino.close();
            if let Ok(camino) = camino.build() {
                window.paint_path(camino, rgb(color));
            }
        }
    }
}

/// Puntos a lo largo de un rectángulo de esquinas redondas, cada `paso` más o menos.
pub(super) fn contorno(w: f32, h: f32, r: f32, paso: f32) -> Vec<(f32, f32)> {
    let mut puntos = Vec::new();
    for (centro, desde, (dx, dy), largo) in [
        ((w - r, r), -90_f32, (0., 1.), h - 2. * r),
        ((w - r, h - r), 0., (-1., 0.), w - 2. * r),
        ((r, h - r), 90., (0., -1.), h - 2. * r),
        ((r, r), 180., (1., 0.), w - 2. * r),
    ] {
        let curva = if r > 0. { 4 } else { 0 };
        for i in 0..=curva {
            let a = (desde + 90. * i as f32 / 4_f32).to_radians();
            // Sin radio, la esquina es un solo punto.
            puntos.push((centro.0 + r * a.cos(), centro.1 + r * a.sin()));
        }
        let ultimo = (centro.0 + r * (desde + 90.).to_radians().cos(), centro.1 + r * (desde + 90.).to_radians().sin());
        for i in 1..(largo / paso).max(0.) as usize {
            let v = i as f32 * paso;
            puntos.push((ultimo.0 + dx * v, ultimo.1 + dy * v));
        }
    }
    puntos
}

/// Textura y remate de un panel de color `base`. Va como primer hijo, detrás del contenido.
/// `radio` es el de la esquina del panel, ya según el estilo.
pub(super) fn panel(p: ThemePalette, base: u32, radio: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            // Lo que no se redondea se mete hacia adentro para no asomar por las esquinas.
            let dentro = bounds.inset(px(radio * 0.3));
            pintar_textura(p, base, dentro, window);
            let c = Colores::medidos(&p, base);
            if bounds.size.width > px(150.) && bounds.size.height > px(90.) {
                pintar_esquinas(p.estilo.adorno, c, dentro, window);
            }
            let ancho = (f32::from(bounds.size.width) - 2. * radio).max(0.);
            pintar_tira(&p, c, caja(bounds.left() + px(radio), bounds.top() + px(2.), ancho, 5.), window);
            pintar_trazo(&p, c.borde, bounds, radio, window);
        },
    )
    .absolute()
    .inset_0()
}

/// Solo la textura, para superficies con una forma propia.
pub(super) fn textura(p: ThemePalette, base: u32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| pintar_textura(p, base, bounds, window),
    )
    .absolute()
    .inset_0()
}

/// Textura de una barra y, con `filo`, el remate a todo color en su borde de abajo.
pub(super) fn barra(p: ThemePalette, base: u32, filo: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            pintar_textura(p, base, bounds, window);
            if filo {
                let tira = caja(bounds.left(), bounds.bottom() - px(5.), bounds.size.width.into(), 5.);
                pintar_tira(&p, Colores::plenos(&p), tira, window);
            }
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn the_moving_layer_never_shows_its_edge_and_returns_to_its_place() {
        for movimiento in Movimiento::TODAS {
            for i in 0..=100 {
                let (x, y, opacidad) = desplazamiento(*movimiento, i as f32 / 100.);
                assert!(x.abs() <= VAIVEN && y.abs() <= VAIVEN && VAIVEN < MARGEN);
                assert!((0.5..=1.).contains(&opacidad));
            }
            let (inicio, fin) = (desplazamiento(*movimiento, 0.), desplazamiento(*movimiento, 1.));
            assert_eq!(inicio, (0., 0., 1.));
            assert!((inicio.0 - fin.0).abs() < 0.01 && (inicio.1 - fin.1).abs() < 0.01);
        }
    }

    #[::core::prelude::v1::test]
    fn an_invisible_scene_is_neither_drawn_nor_animated() {
        let mut animadas = 0;
        for ambiente in crate::ambientes::Catalogo::de_fabrica().ambientes {
            for oscuro in ambiente.variantes() {
                let mut p = ambiente.paleta(oscuro);
                animadas += usize::from(escena(&p, false) == Escena::Animada);
                assert_ne!(escena(&p, true), Escena::Animada);
                let textura = p.estilo.textura_pct;
                p.estilo.fondo_pct = 0;
                assert_eq!(escena(&p, false), Escena::Nada, "{}", ambiente.nombre(crate::idioma::Idioma::Es));
                // La textura es aparte: sigue.
                assert_eq!(p.estilo.textura_pct, textura);
                p.estilo.fondo_pct = 1;
                assert_eq!(escena(&p, false) == Escena::Nada, p.estilo.fondo == Fondo::Liso);
            }
        }
        assert!(animadas > 0);
    }

    #[::core::prelude::v1::test]
    fn the_color_strip_sits_on_the_bars_of_the_scene() {
        for (w, h) in [(1024., 640.), (1920., 1088.), (3840., 2176.), (1000., 832.)] {
            let s = Subida::new(w, h);
            // La barra de arriba y un panel que empieza más a la derecha.
            for x in [96., 140.] {
                let (sitios, ancho) = sitio_de_barras(Some(&s), x, 80., w - x);
                assert_eq!(ancho, s.ancho);
                for (sitio, franja) in sitios.into_iter().zip(s.x) {
                    assert!((x + sitio - franja).abs() < 0.01);
                }
            }
            // Más abajo las franjas ya doblaron, y en un panel angosto no caben: a la derecha.
            for (x, y, ancho) in [(96., h * 0.6, w - 96.), (100., 80., 300.)] {
                let juntas = sitio_de_barras(None, x, y, ancho);
                assert_eq!(sitio_de_barras(Some(&s), x, y, ancho), juntas);
                assert_eq!(juntas.0[4] + juntas.1, ancho - 26.);
            }
        }
    }

    #[::core::prelude::v1::test]
    fn outlines_stay_inside_their_box() {
        for (w, h, r) in [(300., 200., 18.), (300., 200., 0.), (10., 10., 5.)] {
            let puntos = contorno(w, h, r, 22.);
            assert!(puntos.len() >= 4);
            for (x, y) in puntos {
                assert!((-0.01..=w + 0.01).contains(&x) && (-0.01..=h + 0.01).contains(&y), "{x} {y}");
            }
        }
    }

    #[::core::prelude::v1::test]
    fn the_shake_is_fixed_and_bounded() {
        for i in 0..2000 {
            assert!((0. ..=1.).contains(&temblor(i)));
            assert_eq!(temblor(i), temblor(i));
        }
    }
}
