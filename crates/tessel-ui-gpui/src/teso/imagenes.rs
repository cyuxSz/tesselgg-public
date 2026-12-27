//! Imágenes de los Tesos: se dibujan en otro hilo y se guardan en una caché con tope de memoria.
//! Sin nada pedido, el hilo duerme.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    hash::Hash,
    sync::Arc,
    thread,
};

use flume::{Receiver, Sender};
use gpui_kit::{App, RenderImage};

use super::{
    dibujo::{self, Vista},
    modelo::Teso,
};
use crate::{bridge::raster_cache::load_or_rasterize_svg, segundo_plano::pausa};

const MAX_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Dibujo {
    Teso(Teso, Vista),
    Adorno(u8),
}

/// Un dibujo y su lado en píxeles.
type Clave = (Dibujo, u32);

/// Caché que expulsa lo menos usado al pasar de un tope de bytes.
pub(crate) struct Cache<K, V> {
    entradas: HashMap<K, (V, usize, u64)>,
    bytes: usize,
    tope: usize,
    reloj: u64,
}

impl<K: Clone + Eq + Hash, V: Clone> Cache<K, V> {
    pub(crate) fn new(tope: usize) -> Self {
        Self {
            entradas: HashMap::new(),
            bytes: 0,
            tope,
            reloj: 0,
        }
    }

    pub(crate) fn get(&mut self, clave: &K) -> Option<V> {
        self.reloj += 1;
        let entrada = self.entradas.get_mut(clave)?;
        entrada.2 = self.reloj;
        Some(entrada.0.clone())
    }

    /// Suelta todo y lo devuelve para liberar también sus texturas.
    pub(crate) fn vaciar(&mut self) -> Vec<V> {
        self.bytes = 0;
        self.entradas.drain().map(|(_, (valor, ..))| valor).collect()
    }

    /// Saca lo que cumpla la condición y lo devuelve para liberar también su textura.
    pub(crate) fn quitar(&mut self, sobra: impl Fn(&K) -> bool) -> Vec<V> {
        let claves: Vec<K> = self.entradas.keys().filter(|clave| sobra(clave)).cloned().collect();
        claves
            .iter()
            .filter_map(|clave| {
                let (valor, bytes, _) = self.entradas.remove(clave)?;
                self.bytes -= bytes;
                Some(valor)
            })
            .collect()
    }

    pub(crate) fn hay(&self, cual: impl Fn(&K) -> bool) -> bool {
        self.entradas.keys().any(cual)
    }

    pub(crate) fn bytes(&self) -> usize {
        self.bytes
    }

    /// Devuelve lo que salió para liberar también su textura.
    pub(crate) fn insert(&mut self, clave: K, valor: V, bytes: usize) -> Vec<V> {
        self.reloj += 1;
        let mut fuera = Vec::new();
        let entrada = (valor, bytes, self.reloj);
        if let Some((anterior, antes, _)) = self.entradas.insert(clave, entrada) {
            self.bytes -= antes;
            fuera.push(anterior);
        }
        self.bytes += bytes;
        while self.bytes > self.tope && self.entradas.len() > 1 {
            let vieja = self
                .entradas
                .iter()
                .min_by_key(|(_, entrada)| entrada.2)
                .map(|(clave, _)| clave.clone());
            if let Some((valor, bytes, _)) = vieja.and_then(|clave| self.entradas.remove(&clave)) {
                self.bytes -= bytes;
                fuera.push(valor);
            }
        }
        fuera
    }
}

struct Pedido {
    clave: Clave,
    ranura: Option<u32>,
}

/// Sin imagen: el pedido quedó viejo antes de dibujarse.
type Hecho = (Clave, Option<Arc<RenderImage>>);

struct Estado {
    cache: Cache<Clave, Arc<RenderImage>>,
    pendientes: HashSet<Clave>,
    /// Lo último que se vio en cada sitio, para no parpadear mientras llega lo nuevo.
    ranuras: HashMap<u32, Clave>,
    pedidos: Option<Sender<Pedido>>,
}

thread_local! {
    static ESTADO: RefCell<Estado> = RefCell::new(Estado {
        cache: Cache::new(MAX_BYTES),
        pendientes: HashSet::new(),
        ranuras: HashMap::new(),
        pedidos: None,
    });
}

/// Da la imagen si ya está; si no, la pide. Con `ranura`, mientras tanto repite la anterior
/// de ese sitio, y los pedidos viejos del mismo sitio se descartan.
pub fn pedir(dibujo: Dibujo, lado: u32, ranura: Option<u32>) -> Option<Arc<RenderImage>> {
    ESTADO.with_borrow_mut(|estado| {
        let clave = (dibujo, lado.max(1));
        if let Some(imagen) = estado.cache.get(&clave) {
            if let Some(ranura) = ranura {
                estado.ranuras.insert(ranura, clave);
            }
            return Some(imagen);
        }
        if let Some(pedidos) = &estado.pedidos
            && estado.pendientes.insert(clave.clone())
        {
            let _ = pedidos.send(Pedido { clave, ranura });
        }
        let anterior = estado.ranuras.get(&ranura?)?;
        estado.cache.get(anterior)
    })
}

fn dibujar((dibujo, lado): &Clave) -> Option<Arc<RenderImage>> {
    let svg = match dibujo {
        Dibujo::Teso(teso, vista) => dibujo::svg(teso, *vista, *lado),
        Dibujo::Adorno(tipo) => dibujo::svg_adorno(*tipo, *lado),
    };
    // Sin carpeta: si no, cada retoque del editor dejaría un archivo.
    load_or_rasterize_svg(None, "", &svg, *lado, *lado, 1.).map(|salida| salida.image)
}

/// Pone en cola un pedido y devuelve el que dejó viejo.
fn encolar(cola: &mut VecDeque<Pedido>, nuevo: Pedido) -> Option<Clave> {
    let viejo = nuevo
        .ranura
        .and_then(|ranura| cola.iter().position(|p| p.ranura == Some(ranura)))
        .and_then(|i| cola.remove(i));
    cola.push_back(nuevo);
    viejo.map(|pedido| pedido.clave)
}

fn trabajar(pedidos: Receiver<Pedido>, hechos: Sender<Hecho>) {
    let mut cola = VecDeque::new();
    while let Ok(primero) = pedidos.recv() {
        cola.push_back(primero);
        loop {
            for pedido in pedidos.try_iter() {
                if let Some(viejo) = encolar(&mut cola, pedido) {
                    let _ = hechos.send((viejo, None));
                }
            }
            let Some(pedido) = cola.pop_front() else {
                break;
            };
            pausa::esperar();
            // Lo que no se puede dibujar queda pendiente: así no se vuelve a intentar sin fin.
            let Some(imagen) = dibujar(&pedido.clave) else {
                continue;
            };
            if hechos.send((pedido.clave, Some(imagen))).is_err() {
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
            if let Some(imagen) = imagen {
                if !guardar {
                    fuera.push(imagen);
                    continue;
                }
                let bytes = clave.1 as usize * clave.1 as usize * 4;
                fuera.extend(estado.cache.insert(clave, imagen, bytes));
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
        .name("tessel-teso".to_owned())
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
                // También tras un descarte: ese dibujo pudo volver a hacer falta.
                app.refresh_windows();
            });
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::teso::Parte;

    #[test]
    fn the_cache_never_passes_its_limit_and_keeps_what_is_used() {
        let mut cache = Cache::new(1000);
        for i in 0..500 {
            cache.insert(i, i, 100);
            assert!(cache.bytes <= 1000 && cache.entradas.len() <= 10);
            assert_eq!(cache.get(&0), Some(0), "lo que se usa no se expulsa");
        }
        assert_eq!(cache.get(&3), None);
        assert_eq!(cache.insert(0, 7, 50), [0]);
        assert_eq!(cache.bytes, 950);
    }

    #[test]
    fn each_teso_and_size_is_its_own_image() {
        let mut cache = Cache::new(usize::MAX);
        let clave = |boca, lado| {
            let teso = Teso::default().con(Parte::Boca, boca);
            (Dibujo::Teso(teso, Vista::Busto), lado)
        };
        for lado in [24, 48] {
            for boca in 0..3 {
                cache.insert(clave(boca, lado), (boca, lado), 1);
            }
        }
        assert_eq!(cache.entradas.len(), 6);
        assert_eq!(cache.get(&clave(2, 48)), Some((2, 48)));
    }

    #[test]
    fn a_newer_request_for_the_same_place_replaces_the_waiting_one() {
        let pedido = |tipo, ranura| Pedido {
            clave: (Dibujo::Adorno(tipo), 10),
            ranura,
        };
        let mut cola = VecDeque::new();
        assert!(encolar(&mut cola, pedido(0, Some(1))).is_none());
        assert!(encolar(&mut cola, pedido(1, None)).is_none());
        assert!(encolar(&mut cola, pedido(2, None)).is_none());
        let viejo = encolar(&mut cola, pedido(3, Some(1))).unwrap();
        assert_eq!(viejo.0, Dibujo::Adorno(0));
        assert_eq!(cola.len(), 3);
    }

    #[test]
    fn a_place_repeats_its_last_image_until_the_new_one_arrives() {
        let (pedidos, por_hacer) = flume::unbounded();
        ESTADO.with_borrow_mut(|estado| estado.pedidos = Some(pedidos));
        let atender = || {
            let pedido: Pedido = por_hacer.try_recv().unwrap();
            let imagen = dibujar(&pedido.clave);
            recibir(vec![(pedido.clave, imagen)], true);
        };
        assert!(pedir(Dibujo::Adorno(0), 16, Some(1)).is_none());
        assert!(pedir(Dibujo::Adorno(0), 16, Some(1)).is_none());
        assert_eq!(por_hacer.len(), 1, "no se pide dos veces");
        atender();
        let primera = pedir(Dibujo::Adorno(0), 16, Some(1)).unwrap();
        let mientras = pedir(Dibujo::Adorno(1), 16, Some(1)).unwrap();
        assert!(Arc::ptr_eq(&primera, &mientras));
        atender();
        let nueva = pedir(Dibujo::Adorno(1), 16, Some(1)).unwrap();
        assert!(!Arc::ptr_eq(&primera, &nueva));
        assert!(por_hacer.is_empty(), "en reposo no hay trabajo");

        // Al esconder la ventana se suelta todo, y al volver se pide otra vez.
        assert_eq!(vaciar().len(), 2);
        assert!(vaciar().is_empty());
        assert!(pedir(Dibujo::Adorno(1), 16, Some(1)).is_none());
        // Lo que llega mientras está escondida no se guarda, y se puede volver a pedir.
        let pedido = por_hacer.try_recv().unwrap();
        let imagen = dibujar(&pedido.clave);
        assert_eq!(recibir(vec![(pedido.clave, imagen)], false).len(), 1);
        assert!(pedir(Dibujo::Adorno(1), 16, Some(1)).is_none());
        atender();
        assert!(pedir(Dibujo::Adorno(1), 16, Some(1)).is_some());
    }

    #[test]
    fn the_thread_draws_what_is_asked_and_ends_with_the_app() {
        let (pedidos, por_hacer) = flume::unbounded();
        let (hecho, hechos) = flume::unbounded();
        let hilo = thread::spawn(move || trabajar(por_hacer, hecho));
        let clave = (Dibujo::Teso(Teso::default(), Vista::Busto), 48);
        let pedido = Pedido {
            clave: clave.clone(),
            ranura: None,
        };
        pedidos.send(pedido).ok().unwrap();
        let (hecha, imagen) = hechos.recv().unwrap();
        assert_eq!(hecha, clave);
        let bytes = imagen.unwrap().as_bytes(0).unwrap().len();
        assert_eq!(bytes, 48 * 48 * 4);
        drop(pedidos);
        hilo.join().unwrap();
    }
}
