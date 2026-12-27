//! Imágenes de los ambientes: cada capa se dibuja una vez por tamaño en otro hilo y se guarda en
//! una caché con tope de memoria. Sin nada pedido, el hilo duerme.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    sync::Arc,
    thread,
};

use flume::{Receiver, Sender};
use gpui_kit::{App, RenderImage};

use super::dibujo::{self, Capa};
use crate::{
    bridge::raster_cache::load_or_rasterize_svg, segundo_plano::pausa, teso::imagenes::Cache,
    views::theme::ThemePalette,
};

/// Alcanza para las dos capas de una ventana grande, sus texturas y las miniaturas.
const MAX_BYTES: usize = 64 * 1024 * 1024;
/// Una capa más grande se dibuja con menos detalle y se estira.
const MAX_PIXELES: f32 = 2560. * 1440.;
/// La ventana crece de a saltos: así, al estirarla, no se dibuja un tamaño por píxel.
const SALTO: f32 = 64.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Clave {
    paleta: ThemePalette,
    capa: Capa,
    pub ancho: u32,
    pub alto: u32,
    escala_pct: u32,
}

impl Clave {
    pub fn new(paleta: ThemePalette, capa: Capa, ancho: f32, alto: f32, escala: f32) -> Self {
        let salto = |v: f32| ((v - 0.5).max(1.) / SALTO).ceil() * SALTO;
        let (ancho, alto) = match capa {
            Capa::Fija | Capa::Movil | Capa::Junta => (salto(ancho), salto(alto)),
            Capa::Textura(_) | Capa::Miniatura => (ancho.max(1.).ceil(), alto.max(1.).ceil()),
        };
        let cabe = (MAX_PIXELES / (ancho * alto)).sqrt();
        Self {
            paleta,
            capa,
            ancho: ancho as u32,
            alto: alto as u32,
            escala_pct: (escala.min(cabe) * 100.).round().max(1.) as u32,
        }
    }

    /// Cuánto hay que agrandar esta imagen para que cubra lo que se `pidio`; nunca la encoge.
    pub fn cubrir(&self, pidio: &Self) -> f32 {
        let falta = |hay: u32, hace_falta: u32| hace_falta as f32 / hay as f32;
        falta(self.ancho, pidio.ancho)
            .max(falta(self.alto, pidio.alto))
            .max(1.)
    }

    fn escala(&self) -> f32 {
        self.escala_pct as f32 / 100.
    }

    fn bytes(&self) -> usize {
        let lado = |v: u32| (v as f32 * self.escala()).round().max(1.) as usize;
        lado(self.ancho) * lado(self.alto) * 4
    }

    /// Si con esta capa de ventana la `otra` ya no hace falta: es de otro tamaño, de otro ambiente
    /// o de cuando el fondo se movía (o no). Cada una pesa lo que la ventana entera.
    fn sustituye(&self, otra: &Self) -> bool {
        let (Some(una), Some(dos)) = (self.ranura(), otra.ranura()) else {
            return false;
        };
        let juntas = [una, dos].iter().filter(|capa| **capa == Capa::Junta).count();
        self != otra && (una == dos || juntas == 1 || self.paleta != otra.paleta)
    }

    /// Para qué forma de pintar la escena sirve; `None` si no es una capa de ventana.
    fn forma(&self) -> Option<Forma> {
        self.ranura().map(|capa| if capa == Capa::Junta { Forma::Junta } else { Forma::Separada })
    }

    /// Las capas del tamaño de la ventana: al cambiar de tamaño solo importa la última.
    fn ranura(&self) -> Option<Capa> {
        matches!(self.capa, Capa::Fija | Capa::Movil | Capa::Junta).then_some(self.capa)
    }
}

/// Cómo se pinta ahora la escena de la ventana.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Forma {
    Nada,
    /// En una sola imagen.
    Junta,
    /// En dos capas.
    Separada,
}

/// Sin imagen: el pedido quedó viejo antes de dibujarse.
type Hecho = (Clave, Option<Arc<RenderImage>>);

struct Estado {
    cache: Cache<Clave, Arc<RenderImage>>,
    pendientes: HashSet<Clave>,
    /// La última capa que se vio, para no parpadear mientras llega la del tamaño nuevo.
    ultimas: HashMap<Capa, Clave>,
    pedidos: Option<Sender<Clave>>,
    /// Lo que llegue para otra forma ya no se va a ver.
    forma: Forma,
}

thread_local! {
    static ESTADO: RefCell<Estado> = RefCell::new(Estado {
        cache: Cache::new(MAX_BYTES),
        pendientes: HashSet::new(),
        ultimas: HashMap::new(),
        pedidos: None,
        forma: Forma::Nada,
    });
}

/// Da la imagen y el tamaño con que se dibujó; si aún no está, la pide y mientras tanto repite la
/// anterior del mismo ambiente.
pub fn pedir(clave: Clave) -> Option<(Clave, Arc<RenderImage>)> {
    ESTADO.with_borrow_mut(|estado| {
        if let Some(forma) = clave.forma() {
            estado.forma = forma;
        }
        if let Some(imagen) = estado.cache.get(&clave) {
            if let Some(ranura) = clave.ranura() {
                estado.ultimas.insert(ranura, clave);
            }
            return Some((clave, imagen));
        }
        if let Some(pedidos) = &estado.pedidos
            && estado.pendientes.insert(clave)
        {
            let _ = pedidos.send(clave);
        }
        let anterior = *estado.ultimas.get(&clave.ranura()?)?;
        if anterior.paleta != clave.paleta {
            return None;
        }
        Some((anterior, estado.cache.get(&anterior)?))
    })
}

/// El tamaño de la imagen que da `pedir` para esa clave, sin pedir nada. Si no hay ninguna, el suyo.
pub fn vigente(clave: Clave) -> Clave {
    guardada(clave).map_or(clave, |(vista, _)| vista)
}

/// Lo que daría `pedir`, sin pedir nada.
pub fn guardada(clave: Clave) -> Option<(Clave, Arc<RenderImage>)> {
    ESTADO.with_borrow_mut(|estado| {
        if let Some(imagen) = estado.cache.get(&clave) {
            // Es la que se ve: si la ventana cambia de tamaño, se agranda esta y no una más vieja.
            if let Some(ranura) = clave.ranura() {
                estado.ultimas.insert(ranura, clave);
            }
            return Some((clave, imagen));
        }
        let anterior = *estado.ultimas.get(&clave.ranura()?)?;
        if anterior.paleta != clave.paleta {
            return None;
        }
        Some((anterior, estado.cache.get(&anterior)?))
    })
}

/// La ventana ya no lleva escena: devuelve sus imágenes para liberar también sus texturas, y las que
/// estén en camino no se guardan.
pub fn soltar_escena() -> Vec<Arc<RenderImage>> {
    ESTADO.with_borrow_mut(|estado| {
        if std::mem::replace(&mut estado.forma, Forma::Nada) == Forma::Nada {
            return Vec::new();
        }
        estado.cache.quitar(|clave| clave.forma().is_some())
    })
}

fn dibujar(clave: &Clave) -> Option<Arc<RenderImage>> {
    let svg = dibujo::svg(clave.paleta, clave.capa, clave.ancho, clave.alto);
    // Sin carpeta: cada tamaño de ventana dejaría un archivo.
    load_or_rasterize_svg(None, "", &svg, clave.ancho, clave.alto, clave.escala())
        .map(|salida| salida.image)
}

/// Quita de la cola las capas de ventana que ya tienen un pedido más nuevo.
fn descartar_viejos(cola: &mut Vec<Clave>) -> Vec<Clave> {
    let mut viejos = Vec::new();
    let mut i = 0;
    while i < cola.len() {
        let ranura = cola[i].ranura();
        if ranura.is_some() && cola[i + 1..].iter().any(|c| c.ranura() == ranura) {
            viejos.push(cola.remove(i));
        } else {
            i += 1;
        }
    }
    viejos
}

fn trabajar(pedidos: Receiver<Clave>, hechos: Sender<Hecho>) {
    let mut cola = Vec::new();
    while let Ok(primero) = pedidos.recv() {
        cola.push(primero);
        while !cola.is_empty() {
            cola.extend(pedidos.try_iter());
            for viejo in descartar_viejos(&mut cola) {
                let _ = hechos.send((viejo, None));
            }
            let clave = cola.remove(0);
            pausa::esperar();
            // Lo que no se puede dibujar queda pendiente: así no se vuelve a intentar sin fin.
            let Some(imagen) = dibujar(&clave) else {
                continue;
            };
            if hechos.send((clave, Some(imagen))).is_err() {
                return;
            }
        }
    }
}

/// Lo que pesan las imágenes guardadas.
pub(crate) fn bytes() -> usize {
    ESTADO.with_borrow(|estado| estado.cache.bytes())
}

/// Suelta las imágenes. Lo pedido sigue en camino y se vuelve a pedir si hace falta.
pub(crate) fn vaciar() -> Vec<Arc<RenderImage>> {
    ESTADO.with_borrow_mut(|estado| estado.cache.vaciar())
}

/// Guarda lo que llegó y devuelve las imágenes expulsadas. Si no se deben `guardar`, todas.
fn recibir(hechos: Vec<Hecho>, guardar: bool) -> Vec<Arc<RenderImage>> {
    ESTADO.with_borrow_mut(|estado| {
        let mut fuera = Vec::new();
        for (clave, imagen) in hechos {
            estado.pendientes.remove(&clave);
            match imagen {
                Some(imagen) if guardar && clave.forma().is_none_or(|forma| forma == estado.forma) => {
                    // La imagen única se sigue viendo hasta que están las dos capas.
                    let pareja = if clave.capa == Capa::Fija { Capa::Movil } else { Capa::Fija };
                    let falta = clave.forma() == Some(Forma::Separada)
                        && !estado.cache.hay(|otra| otra.capa == pareja && otra.paleta == clave.paleta);
                    let se_ve = |otra: &Clave| {
                        falta && otra.capa == Capa::Junta && otra.paleta == clave.paleta
                    };
                    fuera.extend(estado.cache.quitar(|otra| clave.sustituye(otra) && !se_ve(otra)));
                    fuera.extend(estado.cache.insert(clave, imagen, clave.bytes()));
                }
                sobra => fuera.extend(sobra),
            }
        }
        fuera
    })
}

/// Arranca el hilo de dibujo y repinta cuando llegan imágenes.
pub fn arrancar(cx: &mut App) {
    let (pedidos, por_hacer) = flume::unbounded();
    let (hecho, hechos) = flume::unbounded::<Hecho>();
    let hilo = thread::Builder::new()
        .name("tessel-ambiente".to_owned())
        .spawn(move || trabajar(por_hacer, hecho));
    if hilo.is_err() {
        return;
    }
    ESTADO.with_borrow_mut(|estado| estado.pedidos = Some(pedidos));
    cx.spawn(async move |cx| {
        while let Ok(primero) = hechos.recv_async().await {
            let mut nuevos = vec![primero];
            nuevos.extend(hechos.try_iter());
            cx.update(|app| {
                for imagen in recibir(nuevos, !pausa::activa()) {
                    app.drop_image(imagen, None);
                }
                // También tras un descarte: esa capa pudo volver a hacer falta.
                app.refresh_windows();
            });
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ambientes::{Catalogo, dibujo::LOSETA};

    fn paleta() -> ThemePalette {
        Catalogo::de_fabrica().ambientes[1].paleta(true)
    }

    #[test]
    fn layers_are_requested_once_per_size_and_reused_meanwhile() {
        let (tx, rx) = flume::unbounded();
        ESTADO.with_borrow_mut(|estado| estado.pedidos = Some(tx));
        let clave = |ancho| Clave::new(paleta(), Capa::Fija, ancho, 200., 1.);
        assert_eq!(clave(300.), clave(310.));
        assert!(pedir(clave(300.)).is_none() && pedir(clave(310.)).is_none());
        assert_eq!(rx.len(), 1);
        let imagen = dibujar(&rx.recv().unwrap()).unwrap();
        recibir(vec![(clave(300.), Some(imagen))], true);
        // Quieto: ni se pide ni se dibuja nada más.
        for _ in 0..5 {
            assert_eq!(pedir(clave(300.)).unwrap().0, clave(300.));
        }
        assert!(rx.is_empty());
        // Otro tamaño: se ve el anterior mientras llega.
        assert_eq!(pedir(clave(900.)).unwrap().0, clave(300.));
        assert_eq!(rx.len(), 1);
        // Los remates siguen a la que se ve, y mientras tanto tapa todo el hueco nuevo.
        assert_eq!(vigente(clave(900.)), clave(300.));
        assert_eq!(rx.len(), 1);
        let factor = clave(300.).cubrir(&clave(900.));
        assert!(clave(300.).ancho as f32 * factor >= clave(900.).ancho as f32);
        assert_eq!(
            (
                clave(900.).cubrir(&clave(300.)),
                clave(300.).cubrir(&clave(300.))
            ),
            (1., 1.)
        );
        // De otro ambiente no se reutiliza nada.
        let otra = Catalogo::de_fabrica().ambientes[4].paleta(false);
        let otra = Clave::new(otra, Capa::Fija, 300., 200., 1.);
        assert!(pedir(otra).is_none() && vigente(otra) == otra);

        // Escondida la ventana no queda nada; al volver se pide otra vez, una sola.
        assert_eq!(vaciar().len(), 1);
        while rx.try_recv().is_ok() {}
        assert!(pedir(clave(300.)).is_none() && pedir(clave(300.)).is_none());
        let imagen = dibujar(&rx.try_recv().unwrap()).unwrap();
        assert!(rx.is_empty());
        assert_eq!(recibir(vec![(clave(300.), Some(imagen))], false).len(), 1);
        assert!(pedir(clave(300.)).is_none());
        assert_eq!(rx.len(), 1);
    }

    #[test]
    fn a_window_layer_replaces_the_ones_it_makes_useless() {
        let imagen = || Some(dibujar(&Clave::new(paleta(), Capa::Fija, 64., 64., 1.)).unwrap());
        let clave = |capa, ancho| Clave::new(paleta(), capa, ancho, 64., 1.);
        let sale = |clave: Clave| {
            if let Some(forma) = clave.forma() {
                ESTADO.with_borrow_mut(|estado| estado.forma = forma);
            }
            recibir(vec![(clave, imagen())], true).len()
        };
        assert_eq!(sale(clave(Capa::Miniatura, 20.)), 0);
        assert_eq!(sale(clave(Capa::Fija, 64.)) + sale(clave(Capa::Movil, 64.)), 0);
        // Otro tamaño solo cambia su capa; la imagen única quita las dos.
        assert_eq!(sale(clave(Capa::Fija, 128.)), 1);
        assert_eq!(sale(clave(Capa::Junta, 128.)), 2);
        // Al revés, la única se queda hasta que llegan las dos.
        assert_eq!(sale(clave(Capa::Movil, 128.)), 0);
        assert!(guardada(clave(Capa::Junta, 128.)).is_some());
        assert_eq!(sale(clave(Capa::Fija, 128.)), 1);
        // Una que llega tarde, cuando ya se pinta de la otra forma, no se guarda.
        ESTADO.with_borrow_mut(|estado| estado.forma = Forma::Separada);
        assert_eq!(recibir(vec![(clave(Capa::Junta, 128.), imagen())], true).len(), 1);
        // Otro ambiente también, y las miniaturas se quedan.
        let otra = Catalogo::de_fabrica().ambientes[4].paleta(false);
        let otra = Clave::new(otra, Capa::Fija, 64., 64., 1.);
        assert_eq!(sale(otra), 2);
        // Un fondo liso no guarda ninguna, tampoco la que venía en camino.
        assert_eq!((soltar_escena().len(), soltar_escena().len()), (1, 0));
        assert_eq!(recibir(vec![(otra, imagen())], true).len(), 1);
        assert_eq!(vaciar().len(), 1);
    }

    #[test]
    fn what_a_huge_window_needs_fits_in_the_limit() {
        let ventana = [Capa::Fija, Capa::Movil].map(|c| Clave::new(paleta(), c, 7680., 4320., 2.));
        let losetas = [Capa::Textura(1); 2]
            .map(|c| Clave::new(paleta(), c, LOSETA as f32, LOSETA as f32, 3.));
        let minis = Clave::new(paleta(), Capa::Miniatura, 130., 62., 1.5).bytes() * 214;
        let total: usize = ventana.iter().chain(&losetas).map(Clave::bytes).sum();
        assert!(total + minis <= MAX_BYTES, "{total} + {minis}");
    }

    #[test]
    fn only_the_last_window_size_is_drawn() {
        let clave = |capa, ancho| Clave::new(paleta(), capa, ancho, 64., 1.);
        let mini = clave(Capa::Miniatura, 20.);
        let mut cola = vec![
            clave(Capa::Fija, 64.),
            mini,
            clave(Capa::Movil, 64.),
            clave(Capa::Fija, 128.),
            clave(Capa::Fija, 192.),
        ];
        let viejos = descartar_viejos(&mut cola);
        assert_eq!(viejos, [clave(Capa::Fija, 64.), clave(Capa::Fija, 128.)]);
        assert_eq!(cola, [mini, clave(Capa::Movil, 64.), clave(Capa::Fija, 192.)]);
    }
}
