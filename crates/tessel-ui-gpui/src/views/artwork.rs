#![forbid(unsafe_code)]

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use flume::Sender;
use gpui_kit::*;

use super::ambiente::{contorno, temblor};
use crate::{
    ambientes::{Esquinas, Estilo, Trazo},
    bridge::{
        cover_cache::{memory_cache_key, CoverLruCache, MAX_MEMORY_COVERS},
        raster_cache::{
            raster_cache_key, RasterDispatcher, RasterPriority, RasterRequest, RasterResult,
            RasterSource, TITLE_BAND_CLOSE, TITLE_BAND_OPEN,
        },
        BackendCommand,
    },
    segundo_plano::pausa,
    state::{GameCardModel, NavSection},
};

pub const RASTER_FADE_MS: u64 = 120;
const MAX_VECTOR_CACHE_ENTRIES: usize = 256;

pub const CLOUD_ICON: &str =
    r#"<path d="M6.5 18h11a4 4 0 0 0 .8-7.9A5.5 5.5 0 0 0 7.6 8.3 4.2 4.2 0 0 0 6.5 18Z"/>"#;

struct CoverMemoryRuntime {
    lru: CoverLruCache<Arc<RenderImage>>,
    arrived_at: HashMap<String, Instant>,
    pending_decodes: HashSet<String>,
    failed_decodes: HashSet<String>,
    loading_games: HashSet<String>,
    /// Las que pidió el dibujo en curso, y cuántas pidió el anterior.
    asked: HashSet<String>,
    asked_before: usize,
    /// Las que dibujan a la vez las listas largas.
    listed: usize,
    live_thumbnails: HashMap<String, PathBuf>,
    decode_tx: Option<Sender<BackendCommand>>,
    static_mode_hint: bool,
    dark_mode_hint: bool,
}

impl Default for CoverMemoryRuntime {
    fn default() -> Self {
        Self {
            lru: CoverLruCache::new(MAX_MEMORY_COVERS),
            arrived_at: HashMap::new(),
            pending_decodes: HashSet::new(),
            failed_decodes: HashSet::new(),
            loading_games: HashSet::new(),
            asked: HashSet::new(),
            asked_before: 0,
            listed: 0,
            live_thumbnails: HashMap::new(),
            decode_tx: None,
            static_mode_hint: true,
            dark_mode_hint: true,
        }
    }
}

impl CoverMemoryRuntime {
    /// Caben todas las que se ven a la vez, y unas pocas más para el tablero y la carta que vuela.
    fn room(&self) -> usize {
        let drawn = self.listed.max(self.asked.len()).max(self.asked_before);
        (drawn + 16).max(MAX_MEMORY_COVERS)
    }
}

/// Lo que pesan como mucho los dibujos guardados que ya no se ven.
const MAX_VECTOR_BYTES: usize = 16 * 1024 * 1024;

struct RasterMemoryRuntime {
    /// Los que se han enseñado desde el último dibujo de la biblioteca.
    asked: HashSet<String>,
    vector_lru: CoverLruCache<Arc<RenderImage>>,
    pending: HashSet<String>,
    failed: HashSet<String>,
    arrived_at: HashMap<String, Instant>,
    dispatcher: Option<RasterDispatcher>,
}

impl Default for RasterMemoryRuntime {
    fn default() -> Self {
        Self {
            asked: HashSet::new(),
            vector_lru: CoverLruCache::new(MAX_VECTOR_CACHE_ENTRIES),
            pending: HashSet::new(),
            failed: HashSet::new(),
            arrived_at: HashMap::new(),
            dispatcher: None,
        }
    }
}

thread_local! {
    static COVER_RUNTIME: RefCell<CoverMemoryRuntime> = RefCell::default();
    static RASTER_RUNTIME: RefCell<RasterMemoryRuntime> = RefCell::default();
    static GAME_ICONS: RefCell<HashMap<String, Arc<RenderImage>>> = RefCell::default();
    static ICON_PRINTS: RefCell<CoverLruCache<Arc<RenderImage>>> =
        RefCell::new(CoverLruCache::new(MAX_MEMORY_COVERS));
    /// Cartas ya inclinadas, por imagen y ángulo.
    static TILTS: RefCell<CoverLruCache<Arc<RenderImage>>> = RefCell::new(CoverLruCache::new(40));
}

/// Conecta el pool de hilos en segundo plano para rasterizar SVGs / leer caché PNG en disco.
pub fn attach_raster_dispatcher(dispatcher: RasterDispatcher) {
    RASTER_RUNTIME.with_borrow_mut(|rt| {
        rt.dispatcher = Some(dispatcher);
    });
}

/// Suelta todas las imágenes que se pueden volver a preparar y las devuelve, para liberar también
/// sus texturas. Lo pedido sigue en camino.
pub(crate) fn release_images() -> Vec<Arc<RenderImage>> {
    let mut out = COVER_RUNTIME.with_borrow_mut(|rt| rt.lru.take_all());
    out.extend(RASTER_RUNTIME.with_borrow_mut(|rt| rt.vector_lru.take_all()));
    out.extend(ICON_PRINTS.with_borrow_mut(CoverLruCache::take_all));
    out.extend(TILTS.with_borrow_mut(CoverLruCache::take_all));
    SYMBOLS.with_borrow_mut(|symbols| {
        out.extend(symbols.values_mut().filter_map(|symbol| symbol.image.take()));
    });
    // Un símbolo o una carta inclinada puede estar en dos sitios.
    let mut seen = HashSet::new();
    out.retain(|image| seen.insert(Arc::as_ptr(image)));
    out
}

/// Cuántas imágenes guarda cada caché y cuánto pesan, para `TESSEL_PERF`.
pub(crate) fn memory_report() -> String {
    fn weigh<'a>(name: &str, images: impl Iterator<Item = &'a Arc<RenderImage>>) -> String {
        let mut seen = HashSet::new();
        let bytes: usize = images
            .filter(|image| seen.insert(Arc::as_ptr(image)))
            .map(|image| image.as_bytes(0).map_or(0, <[u8]>::len))
            .sum();
        format!("{name}={}/{:.1}MB", seen.len(), bytes as f64 / 1_048_576.)
    }
    [
        COVER_RUNTIME.with_borrow(|rt| weigh("portadas", rt.lru.values())),
        RASTER_RUNTIME.with_borrow(|rt| weigh("dibujos", rt.vector_lru.values())),
        TILTS.with_borrow(|cache| weigh("inclinadas", cache.values())),
        ICON_PRINTS.with_borrow(|cache| weigh("con_icono", cache.values())),
        GAME_ICONS.with_borrow(|icons| weigh("iconos", icons.values())),
    ]
    .join(" ")
}

/// Inserta un raster completado fuera del hilo de UI en la caché LRU correspondiente.
pub fn insert_raster_result(result: RasterResult) {
    store_raster(result, !pausa::activa());
}

/// Sin `keep` solo anota que llegó: se vuelve a pedir cuando haga falta.
fn store_raster(result: RasterResult, keep: bool) {
    crate::perf::record_raster_hit(result.source == RasterSource::DiskCache);
    RASTER_RUNTIME.with_borrow_mut(|rt| {
        rt.pending.remove(&result.key);
        match result.image {
            Some(_) if !keep => {}
            Some(bitmap) => {
                rt.failed.remove(&result.key);
                rt.arrived_at.insert(result.key.clone(), Instant::now());
                rt.vector_lru.insert(result.key.clone(), bitmap);
            }
            None => {
                rt.failed.insert(result.key.clone());
            }
        }
    });
    if result.is_cover {
        crate::perf::mark_cover_key_ready(&result.key);
    }
}

/// Conecta el canal del bridge de fondo para decodificar portadas fuera del hilo de UI.
pub fn attach_cover_bridge(cmd_tx: Sender<BackendCommand>) {
    COVER_RUNTIME.with_borrow_mut(|rt| {
        rt.decode_tx = Some(cmd_tx);
    });
}

/// Registra la miniatura en disco preparada para un juego (permite resolver por ID desde `cover_for`).
pub fn register_game_thumbnail(game_id: &str, path: PathBuf) {
    COVER_RUNTIME.with_borrow_mut(|rt| {
        let key = memory_cache_key(game_id, &path);
        rt.failed_decodes.remove(&key);
        // La anterior ya no se enseña.
        if let Some((game, _)) = key.split_once("::") {
            rt.lru.forget_others(&format!("{game}::"), &key);
        }
        rt.live_thumbnails.insert(game_id.to_owned(), path);
    });
}

/// Inserta una imagen ya decodificada fuera del hilo de UI en la caché LRU (64, o las que se dibujen a la vez).
pub fn insert_decoded_cover(cache_key: String, image: Option<Arc<RenderImage>>) {
    store_cover(cache_key, image, !pausa::activa());
}

/// Sin `keep` solo anota que llegó: se vuelve a pedir cuando haga falta.
fn store_cover(cache_key: String, image: Option<Arc<RenderImage>>, keep: bool) {
    COVER_RUNTIME.with_borrow_mut(|rt| {
        rt.pending_decodes.remove(&cache_key);
        match image {
            Some(_) if !keep => {}
            Some(bitmap) => {
                rt.failed_decodes.remove(&cache_key);
                rt.arrived_at.insert(cache_key.clone(), Instant::now());
                rt.lru.insert(cache_key, bitmap);
            }
            None => {
                rt.failed_decodes.insert(cache_key);
            }
        }
    });
}

/// Listas largas de portadas que pueden estar a la vez en pantalla.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CoverList {
    Library,
    Vote,
}

/// Hace sitio en memoria para las portadas que cada lista dibuja a la vez: con menos, cada cuadro
/// echaría las que necesita el siguiente.
pub(super) fn reserve_covers(list: CoverList, drawn: usize) {
    thread_local! {
        static DRAWN: RefCell<[usize; 2]> = const { RefCell::new([0; 2]) };
    }
    let drawn: usize = DRAWN.with_borrow_mut(|lists| {
        lists[list as usize] = drawn;
        lists.iter().sum()
    });
    let wanted = COVER_RUNTIME.with_borrow_mut(|rt| {
        rt.listed = drawn;
        let room = rt.room();
        rt.lru.set_capacity(room);
        room
    });
    ICON_PRINTS.with_borrow_mut(|prints| prints.set_capacity(wanted));
    // Las ilustraciones comparten sitio con otros dibujos de la interfaz.
    let vectors = (wanted + MAX_VECTOR_CACHE_ENTRIES / 2).max(MAX_VECTOR_CACHE_ENTRIES);
    RASTER_RUNTIME.with_borrow_mut(|rt| rt.vector_lru.set_capacity(vectors));
}

/// Empieza un dibujo de la biblioteca: suelta las portadas que ya nadie enseña.
pub(super) fn begin_covers() {
    let room = COVER_RUNTIME.with_borrow_mut(|rt| {
        rt.asked_before = rt.asked.len();
        rt.asked.clear();
        let room = rt.room();
        rt.lru.set_capacity(room);
        rt.lru.trim();
        room
    });
    ICON_PRINTS.with_borrow_mut(|prints| {
        prints.set_capacity(room);
        prints.trim();
    });
    RASTER_RUNTIME.with_borrow_mut(|rt| {
        let shown = std::mem::take(&mut rt.asked);
        let weigh = |image: &Arc<RenderImage>| image.as_bytes(0).map_or(0, <[u8]>::len);
        rt.vector_lru.trim_weight(MAX_VECTOR_BYTES, weigh, |key| shown.contains(key));
    });
}

/// Marca si un juego está descargando su portada desde la nube (para skeleton mientras carga).
pub fn set_cover_loading(game_id: &str, loading: bool) {
    COVER_RUNTIME.with_borrow_mut(|rt| {
        if loading {
            rt.loading_games.insert(game_id.to_owned());
        } else {
            rt.loading_games.remove(game_id);
        }
    });
}

pub fn set_static_mode_hint(static_mode: bool) {
    COVER_RUNTIME.with_borrow_mut(|rt| {
        rt.static_mode_hint = static_mode;
    });
}

pub fn set_dark_mode_hint(dark_mode: bool) {
    COVER_RUNTIME.with_borrow_mut(|rt| {
        rt.dark_mode_hint = dark_mode;
    });
}

/// Duración del pulso de opacidad del skeleton (~1.2 s, ease-in-out).
pub const SKELETON_PULSE_MS: u64 = 1200;
pub const SKELETON_OPACITY_MIN: f32 = 0.44;
pub const SKELETON_OPACITY_MAX: f32 = 0.92;
pub const SKELETON_OPACITY_STATIC: f32 = 0.72;

/// Curva de opacidad ease-in-out periódica (0 → 1 → 0) para el pulso de skeleton.
pub fn skeleton_pulse_opacity(t: f32) -> f32 {
    let wave = 0.5 - 0.5 * (std::f32::consts::TAU * t.clamp(0.0, 1.0)).cos();
    SKELETON_OPACITY_MIN + (SKELETON_OPACITY_MAX - SKELETON_OPACITY_MIN) * wave
}

/// Color gris neutro para bloques skeleton adaptado al contraste del tema actual.
pub fn skeleton_color_for_palette(p: &super::theme::ThemePalette) -> Rgba {
    let r = (p.bg >> 16) & 0xFF;
    let g = (p.bg >> 8) & 0xFF;
    let b = p.bg & 0xFF;
    let is_light = (r * 3 + g * 6 + b) > 1280;
    if is_light {
        rgb(0xCFD6D8)
    } else {
        rgb(0x2D3643)
    }
}

fn default_skeleton_color() -> Rgba {
    let dark = COVER_RUNTIME.with_borrow(|rt| rt.dark_mode_hint);
    if dark {
        rgb(0x2D3643)
    } else {
        rgb(0xCFD6D8)
    }
}

/// Bloque gris redondeado con pulso suave (~1.2 s ease-in-out) o fijo en modo estático/reduced motion.
pub fn skeleton_block(
    id: impl Into<SharedString>,
    width: f32,
    height: f32,
    radius: f32,
    color: Rgba,
    static_mode: bool,
) -> AnyElement {
    let block = div()
        .flex_shrink_0()
        .w(px(width))
        .h(px(height))
        .rounded(px(radius))
        .bg(color);

    if static_mode {
        block.opacity(SKELETON_OPACITY_STATIC).into_any_element()
    } else {
        block
            .with_animation(
                id.into(),
                Animation::new(Duration::from_millis(SKELETON_PULSE_MS)).repeat(),
                |el, t| el.opacity(skeleton_pulse_opacity(t)),
            )
            .into_any_element()
    }
}

/// Barra horizontal redondeada (píldora) para placeholders de texto/título/meta.
pub fn skeleton_bar_rel(
    id: impl Into<SharedString>,
    width_frac: f32,
    height: f32,
    color: Rgba,
    static_mode: bool,
) -> AnyElement {
    let bar = div()
        .w(relative(width_frac.clamp(0.05, 1.0)))
        .h(px(height))
        .rounded_full()
        .bg(color);

    if static_mode {
        bar.opacity(SKELETON_OPACITY_STATIC).into_any_element()
    } else {
        bar.with_animation(
            id.into(),
            Animation::new(Duration::from_millis(SKELETON_PULSE_MS)).repeat(),
            |el, t| el.opacity(skeleton_pulse_opacity(t)),
        )
        .into_any_element()
    }
}

/// Círculo gris para avatares en listas mientras cargan datos (p. ej. Amigos).
pub fn skeleton_circle(
    id: impl Into<SharedString>,
    diameter: f32,
    color: Rgba,
    static_mode: bool,
) -> AnyElement {
    skeleton_block(id, diameter, diameter, diameter * 0.5, color, static_mode)
}

/// Barras skeleton de título y metadatos bajo una portada en carga.
pub fn skeleton_card_meta(id_prefix: &str, color: Rgba, static_mode: bool) -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(skeleton_bar_rel(
            format!("skel-title-{id_prefix}"),
            0.72,
            11.0,
            color,
            static_mode,
        ))
        .child(skeleton_bar_rel(
            format!("skel-meta-{id_prefix}"),
            0.48,
            9.0,
            color,
            static_mode,
        ))
}

/// Indica si la portada de un juego está en curso de descarga o decodificación (debe pintar skeleton).
pub fn is_cover_loading(game_id: &str, explicit_path: Option<&Path>) -> bool {
    COVER_RUNTIME.with_borrow(|rt| {
        let path_owned = explicit_path
            .map(Path::to_path_buf)
            .or_else(|| rt.live_thumbnails.get(game_id).cloned());

        if let Some(path) = path_owned {
            let key = memory_cache_key(game_id, &path);
            if rt.lru.contains_key(&key) {
                return false;
            }
            if rt.pending_decodes.contains(&key) {
                return true;
            }
        }
        rt.loading_games.contains(game_id)
    })
}

fn resolve_cached_cover(
    game_id: &str,
    explicit_path: Option<&Path>,
) -> (Option<Arc<RenderImage>>, bool) {
    COVER_RUNTIME.with_borrow_mut(|rt| {
        let path_owned = explicit_path
            .map(Path::to_path_buf)
            .or_else(|| rt.live_thumbnails.get(game_id).cloned());

        let cloud_loading = rt.loading_games.contains(game_id);

        let Some(path) = path_owned else {
            return (None, cloud_loading);
        };

        let key = memory_cache_key(game_id, &path);
        if rt.asked.insert(key.clone()) {
            // Antes de que llegue: si no cupiera, echaría a otra que también se ve.
            let room = rt.room();
            rt.lru.set_capacity(room.max(rt.lru.capacity()));
        }
        if let Some(hit) = rt.lru.get(&key) {
            return (Some(hit), false);
        }

        if rt.failed_decodes.contains(&key) || !path.is_file() {
            return (None, cloud_loading);
        }

        if rt.pending_decodes.contains(&key) {
            return (None, true);
        }

        if let Some(tx) = rt.decode_tx.as_ref() {
            if tx
                .try_send(BackendCommand::DecodeCover {
                    cache_key: key.clone(),
                    game_id: game_id.to_owned(),
                    path,
                })
                .is_ok()
            {
                rt.pending_decodes.insert(key);
                return (None, true);
            }
        }

        (None, cloud_loading)
    })
}

/// Símbolos de las cartas: cada dibujo se prepara una sola vez y todas lo comparten.
#[derive(Default)]
struct SharedSymbol {
    key: String,
    image: Option<Arc<RenderImage>>,
}

thread_local! {
    static SYMBOLS: RefCell<HashMap<&'static str, SharedSymbol>> = RefCell::default();
}

const SYMBOL_SIZE: u32 = 18;

fn shared_symbol(id: &'static str, mark: impl FnOnce() -> &'static str) -> Option<Arc<RenderImage>> {
    SYMBOLS.with_borrow_mut(|symbols| {
        if let Some(symbol) = symbols.get_mut(id) {
            if symbol.image.is_none() {
                symbol.image = RASTER_RUNTIME.with_borrow_mut(|rt| rt.vector_lru.get(&symbol.key));
            }
            let waiting = RASTER_RUNTIME.with_borrow(|rt| {
                rt.pending.contains(&symbol.key) || rt.failed.contains(&symbol.key)
            });
            if symbol.image.is_some() || waiting {
                return symbol.image.clone();
            }
        }
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{SYMBOL_SIZE}" height="{SYMBOL_SIZE}" viewBox="2 2 20 20"><g stroke="#F5F3FB" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round">{}</g></svg>"##,
            mark()
        );
        let key = raster_cache_key(&svg, SYMBOL_SIZE, SYMBOL_SIZE, 2.0);
        let image = request_or_get_raster(
            &key,
            SYMBOL_SIZE,
            SYMBOL_SIZE,
            2.0,
            svg,
            false,
            RasterPriority::High,
        );
        symbols.insert(id, SharedSymbol { key, image: image.clone() });
        image
    })
}

/// Borde de las insignias y fondo de las que llevan un logo a color.
pub(super) const BADGE_EDGE: u32 = 0x17132A;

/// Insignia redonda sobre una carátula: solo el símbolo, con su nombre al pasar el puntero.
pub(super) fn badge_frame(id: &'static str, name: &'static str, color: u32) -> Stateful<Div> {
    div()
        .id(id)
        .role(accesskit::Role::Image)
        .aria_label(name)
        .tooltip(move |_, cx| super::theme::hint(name, cx))
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .rounded(px(super::theme::shape::CHIP))
        .bg(rgb(color))
        .border_2()
        .border_color(rgb(BADGE_EDGE))
}

/// La nube de un juego sin instalar.
pub fn cloud_badge() -> Stateful<Div> {
    let id = "badge-cloud";
    badge_frame(id, "En la nube, sin instalar", 0x4A4270).child(
        div().size(px(SYMBOL_SIZE as f32)).children(
            shared_symbol(id, || CLOUD_ICON)
                .map(|image| img(image).size_full().object_fit(ObjectFit::Fill)),
        ),
    )
}

/// Chip "Nube" con ícono y texto, para la tabla de Detalles.
pub fn cloud_chip() -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(3.5))
        .px(px(7.0))
        .py(px(2.5))
        .rounded_full()
        .bg(rgba(0x0E1116DC))
        .border_1()
        .border_color(rgba(0xFFFFFF24))
        .text_color(rgb(0xF0F4F8))
        .text_size(px(10.5))
        .font_weight(FontWeight::SEMIBOLD)
        .child(line_icon(CLOUD_ICON, 0xF0F4F8, 11))
        .child("Nube")
}

#[derive(Clone, Debug)]
pub struct CoverSpec<'a> {
    pub game_id: &'a str,
    pub reference: &'a super::u7_data::Game,
    /// Nombre que se escribe en el dibujo si no hay portada. Los juegos de muestra no lo llevan.
    pub title: Option<&'a str>,
    pub thumbnail_path: Option<&'a Path>,
    pub installed: bool,
    pub radius: f32,
    pub static_mode: bool,
    pub show_cloud_chip: bool,
    pub hover_group: Option<SharedString>,
}

fn cover_vignette(w: u32, h: u32, rx: f32) -> Div {
    vector(
        w,
        h,
        format!(
            r##"<defs>
  <radialGradient id="cloud-vig" cx="50%" cy="46%" r="72%">
    <stop offset=".35" stop-color="#080b10" stop-opacity="0"/>
    <stop offset="1" stop-color="#080b10" stop-opacity=".62"/>
  </radialGradient>
</defs>
<rect width="{w}" height="{h}" rx="{rx:.1}" fill="url(#cloud-vig)"/>"##
        ),
    )
}

#[allow(dead_code)]
fn layer(color: u32, width: f32, height: f32) -> Div {
    div().w(px(width)).h(px(height)).bg(rgb(color))
}

#[allow(dead_code)]
fn geometric_cover(motif: &str, width: f32, height: f32) -> Div {
    let base = match motif {
        "horizon" => 0x18293A,
        "peaks" => 0x9FC2B5,
        "sigil" => 0x152B27,
        "arena" => 0x172742,
        "blocks" => 0x7DB9B4,
        "crystal" => 0x251F1B,
        "grid" => 0x17152D,
        "rings" => 0x2F817E,
        "blades" => 0x261518,
        "orbit" => 0x162230,
        _ => 0x1E222B,
    };

    let art = div()
        .relative()
        .w(px(width))
        .h(px(height))
        .overflow_hidden()
        .bg(rgb(base));

    let art = match motif {
        "horizon" => art
            .child(
                layer(0xF4C95D, width * 0.40, height * 0.28)
                    .rounded_full()
                    .absolute()
                    .top(px(height * 0.12))
                    .left(px(width * 0.30)),
            )
            .child(
                layer(0xD85A2A, width * 0.95, height * 0.20)
                    .absolute()
                    .top(px(height * 0.48))
                    .left(px(width * 0.03)),
            )
            .child(
                layer(0x26384A, width * 1.2, height * 0.42)
                    .absolute()
                    .bottom(px(0.))
                    .left(px(-width * 0.1)),
            )
            .child(
                layer(0x254C50, width * 0.48, height * 0.12)
                    .absolute()
                    .bottom(px(height * 0.14))
                    .left(px(width * 0.30)),
            ),
        "peaks" => art
            .child(
                layer(0xF5E2A8, width * 0.34, height * 0.26)
                    .absolute()
                    .top(px(height * 0.12))
                    .left(px(width * 0.40)),
            )
            .child(
                layer(0x325B59, width * 0.92, height * 0.30)
                    .absolute()
                    .top(px(height * 0.33))
                    .left(px(width * 0.04)),
            )
            .child(
                layer(0x142536, width * 0.98, height * 0.42)
                    .absolute()
                    .bottom(px(0.))
                    .left(px(width * 0.01)),
            )
            .child(
                layer(0xB73B25, width * 0.18, height * 0.25)
                    .absolute()
                    .bottom(px(height * 0.25))
                    .left(px(width * 0.41)),
            )
            .child(
                layer(0x162C39, width * 0.34, height * 0.07)
                    .absolute()
                    .bottom(px(height * 0.14))
                    .left(px(width * 0.31))
                    .rounded_full(),
            ),
        "sigil" => art
            .child(
                layer(0xE3D5A4, width * 0.50, height * 0.50)
                    .absolute()
                    .top(px(height * 0.18))
                    .left(px(width * 0.25))
                    .rounded_full(),
            )
            .child(
                layer(0xCDAE73, width * 0.08, height * 0.35)
                    .absolute()
                    .top(px(height * 0.58))
                    .left(px(width * 0.46)),
            )
            .child(
                layer(0xD85A2A, width * 0.18, height * 0.18)
                    .absolute()
                    .top(px(height * 0.34))
                    .left(px(width * 0.41))
                    .rounded_full(),
            ),
        "arena" => art
            .child(
                layer(0xF0932B, width * 0.46, height * 0.32)
                    .absolute()
                    .top(px(height * 0.14))
                    .left(px(width * 0.27))
                    .rounded_full(),
            )
            .child(
                layer(0x2E86DE, width * 0.72, height * 0.20)
                    .absolute()
                    .top(px(height * 0.34))
                    .left(px(width * 0.14)),
            )
            .child(
                layer(0x17203A, width * 0.92, height * 0.36)
                    .absolute()
                    .bottom(px(0.))
                    .left(px(width * 0.04)),
            )
            .child(
                layer(0x111923, width * 0.10, height * 0.22)
                    .absolute()
                    .top(px(height * 0.48))
                    .left(px(width * 0.45))
                    .rounded_full(),
            ),
        "blocks" => art
            .child(
                layer(0xCBE8E0, width * 0.20, height * 0.18)
                    .absolute()
                    .top(px(height * 0.15))
                    .left(px(width * 0.66)),
            )
            .child(
                layer(0x4D8D58, width * 0.28, height * 0.30)
                    .absolute()
                    .bottom(px(height * 0.16))
                    .left(px(width * 0.12)),
            )
            .child(
                layer(0x765237, width * 0.18, height * 0.30)
                    .absolute()
                    .bottom(px(0.))
                    .left(px(width * 0.17)),
            )
            .child(
                layer(0xA6CC43, width * 0.26, height * 0.10)
                    .absolute()
                    .bottom(px(height * 0.30))
                    .left(px(width * 0.13)),
            ),
        "crystal" => art
            .child(
                layer(0xE08A2B, width * 0.76, height * 0.30)
                    .absolute()
                    .bottom(px(0.))
                    .left(px(width * 0.12)),
            )
            .child(
                layer(0x5CA4A9, width * 0.16, height * 0.48)
                    .absolute()
                    .bottom(px(height * 0.22))
                    .left(px(width * 0.18)),
            )
            .child(
                layer(0x8BE8E8, width * 0.15, height * 0.34)
                    .absolute()
                    .bottom(px(height * 0.19))
                    .left(px(width * 0.55)),
            ),
        "grid" => art
            .child(
                layer(0xE5C636, width * 0.12, height * 0.12)
                    .absolute()
                    .top(px(height * 0.18))
                    .left(px(width * 0.43))
                    .rounded_full(),
            )
            .child(
                layer(0x2FA8CC, width * 0.90, height * 0.02)
                    .absolute()
                    .bottom(px(height * 0.26))
                    .left(px(width * 0.05)),
            )
            .child(
                layer(0x2FA8CC, width * 0.02, height * 0.38)
                    .absolute()
                    .bottom(px(0.))
                    .left(px(width * 0.50)),
            ),
        "rings" => art
            .child(
                layer(0xF6E3B0, width * 0.70, width * 0.70)
                    .absolute()
                    .top(px(height * 0.15))
                    .left(px(width * 0.15))
                    .rounded_full(),
            )
            .child(
                layer(0xD85A2A, width * 0.52, width * 0.52)
                    .absolute()
                    .top(px(height * 0.24))
                    .left(px(width * 0.24))
                    .rounded_full(),
            )
            .child(
                layer(0x3EB489, width * 0.13, height * 0.20)
                    .absolute()
                    .top(px(height * 0.39))
                    .left(px(width * 0.44))
                    .rounded_full(),
            ),
        "blades" => art
            .child(
                layer(0xC93B3B, width * 0.28, height * 0.42)
                    .absolute()
                    .top(px(height * 0.24))
                    .left(px(width * 0.36))
                    .rounded_full(),
            )
            .child(
                layer(0xC2955B, width * 0.06, height * 0.58)
                    .absolute()
                    .top(px(height * 0.18))
                    .left(px(width * 0.25)),
            )
            .child(
                layer(0xC2955B, width * 0.06, height * 0.58)
                    .absolute()
                    .top(px(height * 0.18))
                    .left(px(width * 0.69)),
            ),
        "orbit" => art
            .child(
                layer(0x3FA7D6, width * 0.54, width * 0.54)
                    .absolute()
                    .top(px(height * 0.20))
                    .left(px(width * 0.23))
                    .rounded_full(),
            )
            .child(
                layer(0xA7C6DA, width * 0.78, height * 0.05)
                    .absolute()
                    .top(px(height * 0.45))
                    .left(px(width * 0.11))
                    .rounded_full(),
            )
            .child(
                layer(0x162230, width * 0.20, height * 0.20)
                    .absolute()
                    .top(px(height * 0.37))
                    .left(px(width * 0.41))
                    .rounded_full(),
            ),
        _ => art
            .child(
                layer(0xD85A2A, width * 0.62, height * 0.12)
                    .absolute()
                    .bottom(px(height * 0.20))
                    .left(px(width * 0.19)),
            )
            .child(
                layer(0x62B6CB, width * 0.18, height * 0.20)
                    .absolute()
                    .bottom(px(height * 0.26))
                    .left(px(width * 0.41)),
            ),
    };

    art.child(div().absolute().inset_0().bg(rgba(0x00000022)))
}

pub fn render_game_cover(
    canonical_id: &str,
    title: &str,
    cover_path: Option<&PathBuf>,
    width: f32,
    height: f32,
) -> Div {
    let reference = super::u7_data::art_for(canonical_id);
    let static_mode = COVER_RUNTIME.with_borrow(|rt| rt.static_mode_hint);
    cover_for_spec(
        CoverSpec {
            game_id: canonical_id,
            reference,
            title: Some(title),
            thumbnail_path: cover_path.map(PathBuf::as_path),
            installed: reference.installed,
            radius: 8.0,
            static_mode,
            show_cloud_chip: !reference.installed,
            hover_group: None,
        },
        width,
        height,
    )
}

fn svg_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Parte un título en renglones de `width` letras. Los caracteres anchos cuentan doble y lo que no
/// cabe en `max_lines` termina en puntos suspensivos.
fn title_lines(title: &str, width: usize, max_lines: usize) -> Vec<String> {
    let cells = |text: &str| -> usize {
        text.chars().map(|c| if c >= '\u{1100}' { 2 } else { 1 }).sum()
    };
    let mut lines: Vec<String> = Vec::new();
    for word in title.split_whitespace() {
        if let Some(line) = lines.last_mut()
            && cells(line) + 1 + cells(word) <= width
        {
            line.push(' ');
            line.push_str(word);
            continue;
        }
        lines.push(String::new());
        for c in word.chars() {
            if lines.last().is_some_and(|line| cells(line) + cells(c.encode_utf8(&mut [0; 4])) > width) {
                lines.push(String::new());
            }
            if let Some(line) = lines.last_mut() {
                line.push(c);
            }
        }
    }
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        if let Some(last) = lines.last_mut() {
            while cells(last) + 1 > width {
                last.pop();
            }
            last.push('…');
        }
    }
    lines
}

/// Título al pie del dibujo de 240×300, sobre una franja oscura.
fn svg_title(title: &str) -> String {
    // Un carácter que XML no admite dejaría el dibujo entero en blanco.
    let title: String = title
        .chars()
        .map(|c| if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') { ' ' } else { c })
        .collect();
    let lines = title_lines(&title, 13, 3);
    if lines.is_empty() {
        return String::new();
    }
    let top = 284 - 28 * lines.len();
    let mut out = format!(
        r##"{TITLE_BAND_OPEN}<linearGradient id="title-shade" x2="0" y2="1"><stop stop-color="#0b0f1a" stop-opacity="0"/><stop offset=".45" stop-color="#0b0f1a" stop-opacity=".82"/><stop offset="1" stop-color="#0b0f1a" stop-opacity=".94"/></linearGradient><path fill="url(#title-shade)" d="M0 {}H240V300H0Z"/>"##,
        top - 44
    );
    for (i, line) in lines.iter().enumerate() {
        out.push_str(&format!(
            r##"<text x="16" y="{}" font-size="24" font-weight="bold" fill="#fff8ea">{}</text>"##,
            top + 24 + 28 * i,
            svg_escape(line)
        ));
    }
    out.push_str(TITLE_BAND_CLOSE);
    out
}

/// Guarda el ícono de un juego para dibujarlo mientras no tenga portada.
pub fn insert_game_icon(game_id: String, icon: Arc<RenderImage>) {
    GAME_ICONS.with_borrow_mut(|icons| icons.insert(game_id, icon));
}

/// El dibujo con el ícono del juego encima, si se conoce. Cada combinación se prepara una vez.
fn print_with_icon(game_id: &str, key: &str, print: Arc<RenderImage>) -> Arc<RenderImage> {
    let Some(icon) = GAME_ICONS.with_borrow(|icons| icons.get(game_id).cloned()) else {
        return print;
    };
    let key = format!("{key}/{:?}/{:?}", print.id, icon.id);
    if let Some(ready) = ICON_PRINTS.with_borrow_mut(|prints| prints.get(&key)) {
        return ready;
    }
    let composed = icon_over_print(&print, &icon).unwrap_or(print);
    ICON_PRINTS.with_borrow_mut(|prints| prints.insert(key, composed.clone()));
    composed
}

fn icon_over_print(print: &RenderImage, icon: &RenderImage) -> Option<Arc<RenderImage>> {
    let pixels = |source: &RenderImage| {
        let size = source.size(0);
        image::RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, source.as_bytes(0)?.to_vec())
    };
    // Los dos vienen en BGRA, así que se mezclan sin cambiar el orden.
    let mut canvas = pixels(print)?;
    let (w, h) = canvas.dimensions();
    let icon = crate::bridge::store_icons::fit(&pixels(icon)?, (w * 2 / 5).max(1));
    // Por encima del centro, para dejar libre el título.
    let x = (i64::from(w) - i64::from(icon.width())) / 2;
    let y = (i64::from(h) * 2 / 5 - i64::from(icon.height()) / 2).max(0);
    image::imageops::overlay(&mut canvas, &icon, x, y);
    Some(Arc::new(RenderImage::new([image::Frame::new(canvas)])))
}

fn svg_stars() -> String {
    let mut out = String::with_capacity(2048);
    for i in 0..44 {
        let x = (i * 89) % 239;
        let y = (i * 53) % 170;
        let r = if i % 7 == 0 { "1.2" } else { "0.55" };
        out.push_str(&format!(
            r##"<circle cx="{x}" cy="{y}" r="{r}" fill="#ffebc5"/>"##
        ));
    }
    out
}

fn svg_ridge(base: i32, color: &str) -> String {
    let mut d = String::from("M0 300 ");
    for i in 0..18 {
        let x = i * 15;
        let y = base
            - (25.0 * (i as f32 * 0.58).sin() + 19.0 * (i as f32 * 1.37 + base as f32).sin())
                .round() as i32;
        d.push_str(&format!("L{x} {y} "));
    }
    d.push_str("V300Z");
    format!(r#"<path fill="{color}" d="{d}"/>"#)
}

fn svg_pine(x: f32, y: f32, h: f32, color: &str) -> String {
    format!(
        r#"<path fill="{color}" d="M{x:.1} {y:.1}l{:.1} 0 {:.1} {:.1}h{:.1}l{:.1} {:.1} {:.1} {:.1}h{:.1}l{:.1} {:.1}z"/>"#,
        -h * 0.18,
        h * 0.12,
        -h * 0.3,
        -h * 0.065,
        h * 0.125,
        -h * 0.7,
        h * 0.125,
        h * 0.7,
        -h * 0.065,
        h * 0.12,
        h * 0.3,
    )
}

fn svg_scan_grain() -> String {
    let mut out = String::from(r##"<g opacity=".12">"##);
    for i in 0..48 {
        out.push_str(&format!(
            r##"<path fill="#111e2b" d="M0 {}h240v1H0Z"/>"##,
            i * 6
        ));
    }
    out.push_str("</g>");
    out
}

fn strip_svg_wrapper(raw: &str) -> &str {
    raw.split_once('>')
        .map(|(_, body)| body.trim_end().trim_end_matches("</svg>"))
        .unwrap_or(raw)
}

/// Cuerpo SVG 240×300 idéntico al `coverPrint` del prototipo (catalog.js) para los 12 juegos U7.
pub fn cover_print_body(game: &super::u7_data::Game) -> String {
    let motif = match game.id {
        "street-racer" => "racer",
        "witcher-3" => "wolf",
        _ => game.motif,
    };
    let ink = "#111e2b";
    let paper = "#ffebc5";

    match motif {
        "peaks" => strip_svg_wrapper(include_str!("prints/peaks.svg")).to_owned(),
        "sigil" => strip_svg_wrapper(include_str!("prints/sigil.svg")).to_owned(),
        "arena" => strip_svg_wrapper(include_str!("prints/arena.svg")).to_owned(),
        "blocks" => strip_svg_wrapper(include_str!("prints/blocks.svg")).to_owned(),
        "horizon" => strip_svg_wrapper(include_str!("prints/horizon.svg")).to_owned(),
        "crystal" => {
            let mut s = format!(
                r##"<path fill="#d46530" d="M0 0H240V300H0Z"/>{}<circle cx="120" cy="146" r="95" fill="#ffac3d"/>"##,
                svg_stars()
            );
            for i in 0..13 {
                s.push_str(&format!(
                    r#"<path fill="{ink}" d="M{} 0v{}l15 23 9 -90V0Z"/>"#,
                    i * 20,
                    38 + (i * 47) % 82
                ));
            }
            s.push_str(&svg_ridge(220, "#883630"));
            for i in 0..6 {
                let x = 23 + i * 37;
                let y = 122 + (i * 47) % 64;
                s.push_str(&format!(
                    r##"<path fill="#157c77" d="M{x} {y}l16 21 -5 102 -29 -8 4 -91Z"/><path fill="#97ebc7" d="M{x} {y}l16 21 -14 55 -3 -45 -13 -7Z"/>"##
                ));
            }
            s.push_str(&svg_ridge(270, ink));
            s.push_str(&svg_scan_grain());
            s
        }
        "grid" => {
            let mut s = String::from(
                r##"<path fill="#512855" d="M0 0H240V300H0Z"/><circle cx="160" cy="105" r="66" fill="#fb745a"/>"##,
            );
            for i in 0..13 {
                s.push_str(&format!(
                    r##"<path fill="#512855" d="M60 {}h170v3H60Z"/>"##,
                    100 + i * 6
                ));
            }
            for i in 0..12 {
                let y = 125 + (53.0 * (i as f32 * 0.83).sin()).round() as i32;
                s.push_str(&format!(
                    r#"<path fill="{ink}" d="M{} 250V{y}h7v-19h3v19h13V250Z"/>"#,
                    i * 21
                ));
                let win = if i % 2 == 1 { "#f7806b" } else { "#38aebe" };
                for j in 0..6 {
                    s.push_str(&format!(
                        r#"<path fill="{win}" d="M{} {}h11v2h-11Z"/>"#,
                        i * 21 + 4,
                        y + j * 8 + 5
                    ));
                }
            }
            s.push_str(&format!(r#"<path fill="{ink}" d="M0 200H240V300H0Z"/>"#));
            for i in 0..10 {
                s.push_str(&format!(
                    r##"<path fill="#388397" d="M120 200L{} 300h4Z"/>"##,
                    i * 54 - 115
                ));
            }
            for i in 0..7 {
                s.push_str(&format!(
                    r##"<path fill="#388397" d="M0 {}h240v1H0Z"/>"##,
                    204 + i * i * 2
                ));
            }
            s.push_str(&svg_scan_grain());
            s
        }
        "orbit" => {
            let mut s = format!(
                r##"<path fill="#192139" d="M0 0H240V300H0Z"/>{}<circle cx="110" cy="143" r="79" fill="#76b5c0"/><circle cx="98" cy="160" r="76" fill="#324869"/><g transform="rotate(-29 112 137)"><path d="M50 103C-120 133 57 207 220 151Q302 115 191 105Q274 127 167 143C30 165 -38 132 50 103" fill="#e8c091"/></g><circle cx="184" cy="69" r="15" fill="{paper}"/><circle cx="190" cy="65" r="12" fill="#be6e4e"/>"##,
                svg_stars()
            );
            s.push_str(&svg_ridge(264, ink));
            s.push_str(&svg_scan_grain());
            s
        }
        "blades" => {
            let mut s = format!(
                r##"<path fill="#461d2c" d="M0 0H240V300H0Z"/><circle cx="120" cy="140" r="95" fill="#a02c22"/>{}<path fill="{ink}" d="M0 56L87 117L120 55L153 117L240 56L172 192L120 246L68 192Z"/><path fill="#e06434" d="M25 70L92 129L120 82L147 129L215 70L165 151L120 113L75 151Z"/><path fill="{paper}" d="M67 147L110 162L89 168ZM173 147L130 162L151 168ZM120 144L137 196L120 231L103 196Z"/>"##,
                svg_stars()
            );
            s.push_str(&svg_ridge(281, ink));
            s.push_str(&svg_scan_grain());
            s
        }
        "wolf" => {
            let mut s = format!(
                r##"<path fill="#788895" d="M0 0H240V300H0Z"/><circle cx="98" cy="97" r="63" fill="{paper}"/>{}"##,
                svg_ridge(161, "#48566b")
            );
            for i in 0..26 {
                s.push_str(&svg_pine(
                    (i * 10) as f32,
                    255.0,
                    (45 + (i * 31) % 105) as f32,
                    ink,
                ));
            }
            s.push_str(&svg_ridge(235, ink));
            s.push_str(&format!(
                r#"<path fill="{paper}" d="M120 55L131 159L120 198L109 159ZM69 170L120 180L171 170L165 184L125 191V228H115V191L75 184Z"/>"#
            ));
            for i in 0..3 {
                s.push_str(&format!(
                    r##"<path fill="#ac3731" d="M{} 128l-74 116 18 -17Z"/>"##,
                    140 + i * 19
                ));
            }
            s.push_str(&svg_scan_grain());
            s
        }
        "racer" => {
            let mut s = format!(
                r##"<path fill="#dc6331" d="M0 0H240V300H0Z"/><circle cx="72" cy="84" r="55" fill="#ffda89"/>{}<path fill="{ink}" d="M0 165H240V300H0Z"/><path fill="{paper}" d="M100 165L0 224V240ZM130 165L240 231V250ZM114 174L94 260H111Z"/><path fill="#35aaad" d="M49 226L86 213L110 188H175L190 209L213 224V248H48Z"/><path fill="{ink}" d="M103 211L116 193H165L179 211ZM44 234H221V243H44Z"/><circle cx="78" cy="246" r="16" fill="{ink}"/><circle cx="187" cy="246" r="16" fill="{ink}"/><path fill="{paper}" d="M55 222H90V229H55ZM170 222H204V229H170Z"/>"##,
                svg_ridge(151, "#763640")
            );
            s.push_str(&svg_scan_grain());
            s
        }
        "rings" => {
            let mut s = String::from(r##"<path fill="#27736e" d="M0 0H240V300H0Z"/>"##);
            for i in 0..10 {
                s.push_str(&format!(
                    r##"<path fill="#33817e" d="M{} 0l-175 300h16L{} 0Z"/>"##,
                    i * 40,
                    i * 40 + 16
                ));
            }
            s.push_str(&format!(
                r##"<circle cx="120" cy="161" r="98" fill="{paper}"/><circle cx="120" cy="161" r="87" fill="#b9b296"/><circle cx="120" cy="161" r="80" fill="#f5dcb1"/><circle cx="120" cy="161" r="69" fill="#db6e28"/><circle cx="120" cy="161" r="60" fill="#ffba50"/>"##
            ));
            for i in 0..8 {
                let a = i as f32 * 0.785;
                let cx = 120.0 + a.cos() * 42.0;
                let cy = 161.0 + a.sin() * 42.0;
                s.push_str(&format!(
                    r##"<circle cx="{cx:.1}" cy="{cy:.1}" r="12" fill="#b7462b"/>"##
                ));
            }
            s.push_str(r##"<path fill="#277354" d="M80 162Q129 125 119 163Q139 112 158 145L122 170L145 195Q92 194 119 170Z"/>"##);
            s.push_str(&svg_scan_grain());
            s
        }
        _ => strip_svg_wrapper(include_str!("prints/horizon.svg")).to_owned(),
    }
}

/// Único resolutor visual de portadas para el catálogo U7.
/// Todas las superficies que representan el mismo juego deben pasar por aquí.
pub fn cover_for(game: &super::u7_data::Game, width: f32, height: f32) -> Div {
    cover_for_with_radius(game, width, height, 8.0)
}

/// Variante de `cover_for` con radio de recorte explícito para eliminar costuras en esquinas.
pub fn cover_for_with_radius(
    game: &super::u7_data::Game,
    width: f32,
    height: f32,
    radius: f32,
) -> Div {
    let static_mode = COVER_RUNTIME.with_borrow(|rt| rt.static_mode_hint);
    cover_for_spec(
        CoverSpec {
            game_id: game.id,
            reference: game,
            title: None,
            thumbnail_path: None,
            installed: game.installed,
            radius,
            static_mode,
            show_cloud_chip: !game.installed,
            hover_group: None,
        },
        width,
        height,
    )
}

/// Resolutor único de portada para `GameCardModel` (miniatura real en caché LRU o print SVG).
pub fn cover_for_model(
    game: &GameCardModel,
    reference: &super::u7_data::Game,
    width: f32,
    height: f32,
    radius: f32,
    static_mode: bool,
    show_cloud_chip: bool,
    hover_group: Option<SharedString>,
) -> Div {
    let disk_cover = game
        .thumbnail_path
        .as_deref()
        .or(game.preferred_cover.as_deref());
    cover_for_spec(
        CoverSpec {
            game_id: &game.canonical_id,
            reference,
            title: game.sample().is_none().then_some(&game.title),
            thumbnail_path: disk_cover,
            installed: game.installed,
            radius,
            static_mode,
            show_cloud_chip,
            hover_group,
        },
        width,
        height,
    )
}

/// Punto de entrada único que resuelve:
/// 1) Miniatura real desde la caché LRU en memoria (decodificada fuera de UI) con `ObjectFit::Cover`,
/// 2) Skeleton gris redondeado con pulso suave (~1.2 s ease-in-out, fijo en modo estático) mientras carga,
/// 3) Respaldo de ilustración SVG ("print") si no hay portada disponible tras finalizar la carga,
/// 4) Aspecto NO instalado: desaturación suave (~60 % menos saturación) + viñeta + chip "Nube",
///    con restauración del color al 100 % al hacer hover.
pub fn cover_for_spec(spec: CoverSpec<'_>, width: f32, height: f32) -> Div {
    let w = width.max(1.0).round() as u32;
    let h = height.max(1.0).round() as u32;
    let rx = spec.radius.clamp(0.0, (w.min(h) as f32) * 0.5);

    let (real_bitmap, is_loading) = resolve_cached_cover(spec.game_id, spec.thumbnail_path);

    if real_bitmap.is_none() && is_loading {
        let color = default_skeleton_color();
        return div()
            .relative()
            .flex_shrink_0()
            .w(px(width))
            .h(px(height))
            .rounded(px(rx))
            .overflow_hidden()
            .child(skeleton_block(
                format!("cover-skeleton-{}", spec.game_id),
                width,
                height,
                rx,
                color,
                spec.static_mode,
            ));
    }

    let (bitmap, is_real, fade_key) = if let Some(decoded) = real_bitmap {
        let key = spec
            .thumbnail_path
            .map(|p| memory_cache_key(spec.game_id, p))
            .unwrap_or_else(|| spec.game_id.to_owned());
        (decoded, true, key)
    } else {
        let (svg, key) = cover_print_svg_and_key(spec.reference, spec.title, width, height, rx);
        let Some(svg_bitmap) =
            request_or_get_raster(&key, w, h, 2.0, svg, true, RasterPriority::High)
        else {
            let color = default_skeleton_color();
            return div()
                .relative()
                .flex_shrink_0()
                .w(px(width))
                .h(px(height))
                .rounded(px(rx))
                .overflow_hidden()
                .child(skeleton_block(
                    format!("cover-skeleton-{}", spec.game_id),
                    width,
                    height,
                    rx,
                    color,
                    spec.static_mode,
                ));
        };
        (print_with_icon(spec.game_id, &key, svg_bitmap), false, key)
    };
    let object_fit = || {
        if is_real {
            ObjectFit::Cover
        } else {
            ObjectFit::Fill
        }
    };

    let own_group = if spec.hover_group.is_none() && !spec.installed {
        Some(SharedString::from(format!("cover-hover-{}", spec.game_id)))
    } else {
        None
    };
    let effective_group = spec.hover_group.clone().or_else(|| own_group.clone());

    let primary_img = render_image_with_optional_fade(
        img(bitmap.clone())
            .size_full()
            .rounded(px(rx))
            .object_fit(object_fit()),
        &fade_key,
        is_real,
        spec.static_mode,
    );

    let mut frame = div()
        .relative()
        .flex_shrink_0()
        .w(px(width))
        .h(px(height))
        .rounded(px(rx))
        .overflow_hidden()
        .child(primary_img);

    if let Some(group_name) = own_group {
        frame = frame.group(group_name);
    }

    if !spec.installed {
        let mut cloud_filter = div()
            .absolute()
            .inset_0()
            .rounded(px(rx))
            .overflow_hidden()
            .child(
                img(bitmap)
                    .size_full()
                    .rounded(px(rx))
                    .object_fit(object_fit())
                    .grayscale(true)
                    .opacity(0.60),
            )
            .child(div().absolute().inset_0().child(cover_vignette(w, h, rx)));

        if let Some(group_name) = effective_group {
            cloud_filter = cloud_filter.group_hover(group_name, |s| s.opacity(0.0));
        }

        frame = frame.child(cloud_filter);

        if spec.show_cloud_chip {
            frame = frame.child(
                div()
                    .absolute()
                    .top(px(7.0))
                    .right(px(7.0))
                    .child(cloud_badge()),
            );
        }
    }

    frame
}

/// Recorte de las portadas, rectas o inclinadas.
const COVER_FIT: ObjectFit = ObjectFit::Cover;

/// GPUI only rotates monochrome SVG sprites. Keep a small cache of rotated
/// cover textures so both the decoded thumbnails and prints use the same pivot.
fn tilted_cover(source: &Arc<RenderImage>, angle: f32) -> Option<Arc<RenderImage>> {
    use resvg::tiny_skia::{FilterQuality, Pixmap, PixmapPaint, PixmapRef, Transform};
    let size = source.size(0);
    let (w, h) = (size.width.0 as u32, size.height.0 as u32);
    let src = PixmapRef::from_bytes(source.as_bytes(0)?, w, h)?;
    // Mismo recorte que la portada recta, con margen transparente para las esquinas a ±4.2°.
    let mut pixmap = Pixmap::new(360, 440)?;
    let frame = Bounds::new(point(px(-160.), px(-200.)), gpui_kit::size(px(320.), px(400.)));
    let crop = COVER_FIT.get_bounds(frame, size);
    let transform = Transform::from_scale(
        f32::from(crop.size.width) / w as f32,
        f32::from(crop.size.height) / h as f32,
    )
    .post_translate(f32::from(crop.origin.x), f32::from(crop.origin.y))
    .post_rotate(angle)
    .post_translate(180., 220.);
    let mut path = resvg::tiny_skia::PathBuilder::new();
    path.move_to(36., 20.);
    path.line_to(324., 20.);
    path.quad_to(340., 20., 340., 36.);
    path.line_to(340., 404.);
    path.quad_to(340., 420., 324., 420.);
    path.line_to(36., 420.);
    path.quad_to(20., 420., 20., 404.);
    path.line_to(20., 36.);
    path.quad_to(20., 20., 36., 20.);
    path.close();
    let mut mask = resvg::tiny_skia::Mask::new(360, 440)?;
    mask.fill_path(
        &path.finish()?,
        resvg::tiny_skia::FillRule::Winding,
        true,
        Transform::from_rotate_at(angle, 180., 220.),
    );
    pixmap.draw_pixmap(
        0,
        0,
        src,
        &PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..Default::default()
        },
        transform,
        Some(&mask),
    );
    let frame = image::Frame::new(image::RgbaImage::from_raw(360, 440, pixmap.take())?);
    let bitmap = Arc::new(RenderImage::new(vec![frame]));

    Some(bitmap)
}

pub(crate) fn card_frame(
    w: f32,
    h: f32,
    angle: f32,
    r: f32,
    fill: u32,
    edge: u32,
    estilo: Estilo,
    selected: bool,
    drop: (Point<Pixels>, Rgba),
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let (sin, cos) = angle.to_radians().sin_cos();
            let at = |x: f32, y: f32| {
                let (x, y) = (x - w / 2., y - h / 2.);
                bounds.center() + point(px(x * cos - y * sin), px(y * cos + x * sin))
            };
            let none = Point::default();
            let stroke = estilo.grosor() + if selected { 1. } else { 0. };
            let cortada = estilo.esquinas == Esquinas::Cortadas;
            let r = if cortada { 9. } else { r };
            for (mut path, color, shift) in [
                (PathBuilder::fill(), drop.1, drop.0),
                (PathBuilder::fill(), rgb(fill), none),
                (PathBuilder::stroke(px(stroke)), rgb(edge), none),
            ] {
                let at = |x: f32, y: f32| at(x, y) + shift;
                if estilo.trazo == Trazo::Irregular {
                    for (i, (x, y)) in contorno(w, h, r, 16.).into_iter().enumerate() {
                        let punto = at(x + 1.6 * (temblor(i) - 0.5), y + 1.6 * (temblor(i + 300) - 0.5));
                        if i == 0 { path.move_to(punto) } else { path.line_to(punto) }
                    }
                } else {
                    let esquina = |path: &mut PathBuilder, to, ctrl| {
                        if cortada { path.line_to(to) } else { path.curve_to(to, ctrl) }
                    };
                    path.move_to(at(r, 0.));
                    path.line_to(at(w - r, 0.));
                    esquina(&mut path, at(w, r), at(w, 0.));
                    path.line_to(at(w, h - r));
                    esquina(&mut path, at(w - r, h), at(w, h));
                    path.line_to(at(r, h));
                    esquina(&mut path, at(0., h - r), at(0., h));
                    path.line_to(at(0., r));
                    esquina(&mut path, at(r, 0.), at(0., 0.));
                }
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

/// Reuse a stable source resolution during hover and press. Only the destination changes.
pub(crate) fn card_media(
    spec: CoverSpec<'_>,
    w: f32,
    h: f32,
    angle: f32,
    muted: f32,
    cx: &mut Context<super::library::LibraryView>,
) -> Div {
    let (real, loading) = resolve_cached_cover(spec.game_id, spec.thumbnail_path);
    let bitmap = real.or_else(|| {
        if loading {
            return None;
        }
        let (svg, key) = cover_print_svg_and_key(spec.reference, spec.title, 160., 200., 8.);
        request_or_get_raster(&key, 160, 200, 2., svg, true, RasterPriority::High)
            .map(|print| print_with_icon(spec.game_id, &key, print))
    });
    let Some(bitmap) = bitmap else {
        return div().size_full().child(skeleton_block(
            format!("card-{}", spec.game_id),
            w,
            h,
            spec.radius,
            default_skeleton_color(),
            spec.static_mode,
        ));
    };
    let tilted = if angle != 0. {
        thread_local! {
            static PENDING: RefCell<HashSet<String>> = RefCell::default();
        }
        let key = format!("{:?}/{angle:.1}", bitmap.id);
        // Mientras se prepara un ángulo nuevo sigue el anterior, para que la imagen no salte.
        let last = format!("{:?}", bitmap.id);
        let hit = TILTS.with_borrow_mut(|cache| cache.get(&key));
        let shown = hit
            .clone()
            .or_else(|| TILTS.with_borrow_mut(|cache| cache.get(&last)));
        if let Some(image) = &hit {
            TILTS.with_borrow_mut(|cache| cache.insert(last.clone(), image.clone()));
        }
        if hit.is_none() && PENDING.with_borrow_mut(|pending| pending.insert(key.clone())) {
            let source = bitmap.clone();
            let task = cx
                .background_executor()
                .spawn(async move { tilted_cover(&source, angle) });
            cx.spawn(async move |view, cx| {
                let rotated = task.await;
                PENDING.with_borrow_mut(|pending| pending.remove(&key));
                if let Some(image) = rotated.filter(|_| !pausa::activa()) {
                    TILTS.with_borrow_mut(|cache| {
                        cache.insert(last, image.clone());
                        cache.insert(key, image);
                    });
                    let _ = view.update(cx, |_, cx| cx.notify());
                }
            })
            .detach();
        }
        shown
    } else {
        None
    };
    let layer = |gray| {
        if let Some(image) = &tilted {
            div()
                .absolute()
                .left(px(-w / 16.))
                .top(px(-h / 20.))
                .w(px(w * 1.125))
                .h(px(h * 1.1))
                .child(
                    img(image.clone())
                        .size_full()
                        .object_fit(ObjectFit::Fill)
                        .grayscale(gray),
                )
        } else {
            div()
                .absolute()
                .inset_0()
                .rounded(px(spec.radius))
                .overflow_hidden()
                .child(
                    img(bitmap.clone())
                        .size_full()
                        .rounded(px(spec.radius))
                        .object_fit(COVER_FIT)
                        .grayscale(gray),
                )
        }
    };
    let mut media = div()
        .relative()
        .size_full()
        .opacity(1. - 0.25 * muted)
        .child(layer(false));
    if muted > 0. {
        media = media.child(layer(true).opacity(0.60 * muted));
    }
    media
}

/// Cabecera de "sobre rasgado" (variante Tarjeta) con borde serrado y brillo metálico limpio.
pub fn torn_pack_header_art(accent: u32, surface: u32, _bg: u32) -> Div {
    // One continuous contour in logical pixels, independent of raster aspect ratio.
    div()
        .size_full()
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let width = f32::from(bounds.size.width);
                    let count = (width / 32.).round().max(1.) as usize;
                    let step = width / count as f32;
                    let at = |x, y| bounds.origin + point(px(x), px(y));
                    let teeth = |path: &mut PathBuilder| {
                        path.move_to(at(0., 74.));
                        for i in 0..count {
                            path.line_to(at((i as f32 + 0.5) * step, 63.));
                            path.line_to(at((i + 1) as f32 * step, 74.));
                        }
                    };
                    let mut foil = PathBuilder::fill();
                    teeth(&mut foil);
                    foil.line_to(at(width, 12.));
                    foil.curve_to(at(width - 12., 0.), at(width, 0.));
                    foil.line_to(at(12., 0.));
                    foil.curve_to(at(0., 12.), at(0., 0.));
                    foil.close();
                    if let Ok(path) = foil.build() {
                        window.paint_path(
                            path,
                            linear_gradient(
                                125.,
                                linear_color_stop(
                                    rgb(super::theme::mix(surface, accent, 0.48)),
                                    0.,
                                ),
                                linear_color_stop(rgb(surface), 1.),
                            ),
                        );
                    }
                    let mut edge = PathBuilder::stroke(px(1.6));
                    teeth(&mut edge);
                    if let Ok(path) = edge.build() {
                        window.paint_path(path, rgb(accent));
                    }
                },
            )
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(6.))
                .bg(rgb(accent)),
        )
        .child(
            div()
                .absolute()
                .top(px(14.))
                .left(px(12.))
                .right(px(12.))
                .flex()
                .justify_between()
                .children((0..80).map(|_| div().h(px(1.)).w(px(5.)).bg(rgba(0xffffff55)))),
        )
}

/// Variante de `cover_for` que conserva la composición de carta del abanico de Recientes.
pub fn fan_card_for_game(
    index: usize,
    game: &super::u7_data::Game,
    real_game: Option<&GameCardModel>,
    static_mode: bool,
    meta: &str,
    p: &super::theme::ThemePalette,
) -> Div {
    let game_id = real_game
        .map(|g| g.canonical_id.as_str())
        .unwrap_or(game.id);
    let title = real_game
        .map(|g| g.title.clone())
        .unwrap_or_else(|| game.title.to_owned());
    let store = real_game
        .map(|g| g.source.label().to_owned())
        .unwrap_or_else(|| game.store_label.to_owned());
    let installed = real_game.map(|g| g.installed).unwrap_or(game.installed);
    let cover_path =
        real_game.and_then(|g| g.thumbnail_path.as_deref().or(g.preferred_cover.as_deref()));

    let hover_group = SharedString::from(format!("recent-card-hover-{index}-{game_id}"));
    let loading = is_cover_loading(game_id, cover_path);
    let skel_color = skeleton_color_for_palette(p);
    let art = cover_for_spec(
        CoverSpec {
            game_id,
            reference: game,
            title: real_game.filter(|g| g.sample().is_none()).map(|g| g.title.as_str()),
            thumbnail_path: cover_path,
            installed,
            radius: 8.0,
            static_mode,
            show_cloud_chip: !installed,
            hover_group: Some(hover_group.clone()),
        },
        148.,
        185.,
    );

    let mut media = div()
        .absolute()
        .top(px(7.))
        .left(px(7.))
        .w(px(148.))
        .h(px(185.))
        .child(art);
    if !loading {
        media = media.child(
            div()
                .absolute()
                .top(px(8.))
                .left(px(8.))
                .child(super::store_logo::store_badge(&store)),
        );
    }

    let footer = if loading {
        div()
            .absolute()
            .left(px(8.))
            .right(px(8.))
            .bottom(px(9.))
            .child(skeleton_card_meta(
                &format!("recent-{index}-{game_id}"),
                skel_color,
                static_mode,
            ))
    } else {
        div()
            .absolute()
            .left(px(8.))
            .right(px(8.))
            .bottom(px(7.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .w_full()
                    .truncate()
                    .text_color(rgb(p.ink))
                    .text_size(px(13.))
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            )
            .child(
                div()
                    .w_full()
                    .truncate()
                    .text_color(rgb(p.ink_muted))
                    .text_size(px(11.))
                    .child(meta.to_owned()),
            )
    };

    div()
        .group(hover_group)
        .relative()
        .w(px(162.))
        .h(px(243.))
        .overflow_hidden()
        .rounded(px(11.))
        .bg(rgb(p.surface))
        .border_1()
        .border_color(rgb(p.border))
        .child(media)
        .child(footer)
}

fn should_fade_key(key: &str, is_real_cover: bool, static_mode: bool) -> bool {
    if static_mode {
        return false;
    }
    let fade_window = Duration::from_millis(RASTER_FADE_MS + 80);
    if is_real_cover {
        COVER_RUNTIME.with_borrow_mut(|rt| {
            let Some(&arrived) = rt.arrived_at.get(key) else {
                return false;
            };
            if arrived.elapsed() < fade_window {
                true
            } else {
                rt.arrived_at.remove(key);
                false
            }
        })
    } else {
        RASTER_RUNTIME.with_borrow_mut(|rt| {
            let Some(&arrived) = rt.arrived_at.get(key) else {
                return false;
            };
            if arrived.elapsed() < fade_window {
                true
            } else {
                rt.arrived_at.remove(key);
                false
            }
        })
    }
}

fn render_image_with_optional_fade(
    element: Img,
    key: &str,
    is_real_cover: bool,
    static_mode: bool,
) -> AnyElement {
    if should_fade_key(key, is_real_cover, static_mode) {
        element
            .with_animation(
                SharedString::from(format!("raster-fade-{key}")),
                Animation::new(Duration::from_millis(RASTER_FADE_MS)),
                |el, t| el.opacity(t),
            )
            .into_any_element()
    } else {
        element.into_any_element()
    }
}

fn cover_print_svg_and_key(
    game: &super::u7_data::Game,
    title: Option<&str>,
    width: f32,
    height: f32,
    radius: f32,
) -> (String, String) {
    let w = width.max(1.0).round() as u32;
    let h = height.max(1.0).round() as u32;
    let rx = radius.clamp(0.0, (w.min(h) as f32) * 0.5);
    let mut body = cover_print_body(game);
    // En las miniaturas de la tabla no se leería, y el nombre ya está al lado.
    if let Some(title) = title.filter(|_| width >= 64.) {
        body.push_str(&svg_title(title));
    }
    let sx = (width + 2.0) / 240.0;
    let sy = (height + 2.0) / 300.0;
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" font-family="Chakra Petch, Segoe UI"><clipPath id="cover-frame"><rect width="{w}" height="{h}" rx="{rx:.1}"/></clipPath><g clip-path="url(#cover-frame)"><g transform="translate(-1 -1) scale({sx:.6} {sy:.6})">{body}</g></g></svg>"#,
    );
    let key = raster_cache_key(&svg, w, h, 2.0);
    (svg, key)
}

fn request_or_get_raster(
    key: &str,
    w: u32,
    h: u32,
    scale: f32,
    svg: String,
    is_cover: bool,
    priority: RasterPriority,
) -> Option<Arc<RenderImage>> {
    RASTER_RUNTIME.with_borrow_mut(|rt| {
        if !rt.asked.contains(key) {
            rt.asked.insert(key.to_owned());
        }
        if let Some(bitmap) = rt.vector_lru.get(key) {
            return Some(bitmap);
        }
        if rt.failed.contains(key) || rt.pending.contains(key) {
            return None;
        }
        if let Some(dispatcher) = rt.dispatcher.as_ref() {
            rt.pending.insert(key.to_owned());
            dispatcher.submit(RasterRequest {
                key: key.to_owned(),
                svg,
                width: w.max(1),
                height: h.max(1),
                scale,
                is_cover,
                priority,
            });
        }
        None
    })
}

/// Precalienta en segundo plano las portadas visibles primero y luego los íconos y fondo inicial.
pub fn preheat_visible_startup_rasters(
    palette: &super::theme::ThemePalette,
    demo: bool,
) {
    let mut visible_cover_keys = Vec::new();
    for game in super::u7_data::recent_games().into_iter().filter(|_| demo) {
        let (svg, key) = cover_print_svg_and_key(game, None, 148.0, 185.0, 8.0);
        visible_cover_keys.push(key.clone());
        let _ = request_or_get_raster(&key, 148, 185, 2.0, svg, true, RasterPriority::High);
    }
    if visible_cover_keys.is_empty() {
        // Biblioteca aún vacía: no hay portadas que esperar.
        crate::perf::mark_visible_covers_ready();
    }
    crate::perf::register_visible_cover_keys(visible_cover_keys);

    // Íconos visibles del shell (rail + topbar) en prioridad alta tras las portadas.
    let _ = render_nav_icon(NavSection::Bibliotecas, palette.accent_text);
    for section in [
        NavSection::Handlers,
        NavSection::Mods,
        NavSection::Amigos,
        NavSection::Doctor,
        NavSection::Mandos,
    ]
    .into_iter()
    .filter(|section| section.available(demo))
    {
        let _ = render_nav_icon(section, palette.ink_muted);
    }
    let _ = line_icon(
        r#"<circle cx="12" cy="12" r="4"/><path d="M9 4l1-2h4l1 2 3 1 2 3-1 3 2 3-2 4-3 1-2 3h-4l-2-3-3-1-2-4 2-3-1-3 2-3z"/>"#,
        palette.ink_muted,
        22,
    );
    let _ = line_icon(
        r#"<circle cx="10" cy="10" r="7"/><path d="M15 15l6 6"/>"#,
        palette.ink_muted,
        16,
    );
    let _ = line_icon(
        r#"<g transform="rotate(-15 12 12)"><rect x="3" y="3" width="18" height="18" rx="4"/><path d="M7 7h1M12 12h1M16 17h1"/></g>"#,
        palette.ink_muted,
        18,
    );
    let _ = line_icon(
        r#"<path d="M3 6h18M6 12h12M10 18h4"/>"#,
        palette.ink_muted,
        18,
    );
}

pub fn vector(w: u32, h: u32, body: String) -> Div {
    let w = w.max(1);
    let h = h.max(1);
    let static_mode = COVER_RUNTIME.with_borrow(|rt| rt.static_mode_hint);
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" font-family="Chakra Petch, Segoe UI">{body}</svg>"#
    );
    let key = raster_cache_key(&svg, w, h, 2.0);
    let priority = if w <= 72 && h <= 72 {
        RasterPriority::High
    } else {
        RasterPriority::Normal
    };
    let container = div().flex_shrink_0().w(px(w as f32)).h(px(h as f32));

    if let Some(bitmap) = request_or_get_raster(&key, w, h, 2.0, svg, false, priority) {
        container.child(render_image_with_optional_fade(
            img(bitmap).size_full().object_fit(ObjectFit::Fill),
            &key,
            false,
            static_mode,
        ))
    } else {
        container
    }
}
/// Logo de TesselGG en su dibujo para tamaños chicos; conserva sus colores en todos los temas.
pub fn app_logo(size: u32) -> Div {
    vector(
        size,
        size,
        format!(
            r#"<g transform="scale({})">{}</g>"#,
            size as f32 / 200.,
            strip_svg_wrapper(include_str!("../../assets/logo-chico.svg"))
        ),
    )
}
pub fn line_icon(mark: &str, color: u32, size: u32) -> Div {
    vector(
        size,
        size,
        format!(
            r##"<g transform="scale({})" stroke="#{color:06x}" stroke-width="1.7" fill="none" stroke-linecap="round" stroke-linejoin="round">{mark}</g>"##,
            size as f32 / 24.
        ),
    )
}
pub fn render_nav_icon(section: NavSection, color: u32) -> Div {
    let path = match section {
        NavSection::Bibliotecas => "M3 4h6v16H3zM12 4h9v7h-9zM12 14h9v6h-9z",
        NavSection::Handlers => {
            "M8 17H6Q2 17 2 10T8 4H16Q22 4 22 10T16 17H14L11 21Z M7 10h4M9 8v4M15 9h.5M17 11h.5"
        }
        NavSection::Mods => {
            "M12 2v6M12 16v6M3 7l5 3M16 14l5 3M3 17l5-3M16 10l5-3M8 12a4 4 0 1 0 8 0a4 4 0 1 0-8 0"
        }
        NavSection::Amigos => {
            "M5 8a3.5 3.5 0 1 0 7 0a3.5 3.5 0 1 0-7 0M2 20q1-10 13 0M16 6a3 3 0 0 1 0 6M17 15q4 0 5 5"
        }
        NavSection::Doctor => "M12 2l8 4v6q0 6-8 10Q4 18 4 12V6zM12 8v5M12 16v.2",
        NavSection::Mandos => {
            "M6 6h12q3 0 4 11q0 5-5-1H7q-5 6-5 1Q3 6 6 6M6 11h4M8 9v4M15 12h.2M18 10h.2"
        }
    };
    line_icon(&format!(r#"<path d="{path}"/>"#), color, 21)
}
pub fn fan_card(
    index: usize,
    motif: &str,
    title: &str,
    store: &str,
    meta: &str,
    p: &super::theme::ThemePalette,
) -> Div {
    let print = match motif {
        "peaks" => include_str!("prints/peaks.svg"),
        "sigil" => include_str!("prints/sigil.svg"),
        "arena" => include_str!("prints/arena.svg"),
        "blocks" => include_str!("prints/blocks.svg"),
        _ => include_str!("prints/horizon.svg"),
    };
    let escape = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let print = print
        .split_once('>')
        .unwrap()
        .1
        .trim_end()
        .trim_end_matches("</svg>");
    let title = if title.chars().count() > 20 {
        format!("{}…", title.chars().take(17).collect::<String>())
    } else {
        title.to_owned()
    };
    let font_size = if title.chars().count() > 16 { 11 } else { 13 };
    let title = escape(&title);
    let store = escape(store);
    let angle = (index as f32 - 2.) * 1.5;
    let chip = store.chars().count() * 7 + 14;
    vector(
        162,
        243,
        format!(
            r##"
 <g transform="scale(.92) rotate({angle} 88 132)">
 <rect x="8" y="8" width="160" height="248" rx="11" fill="#{:06x}" stroke="#{:06x}"/>
 <clipPath id="art"><rect x="14" y="14" width="148" height="185" rx="7"/></clipPath>
 <g clip-path="url(#art)" transform="translate(0 0)"><g transform="translate(14 14) scale(.616667)">{print}</g></g>
 <rect x="20" y="20" width="{chip}" height="22" rx="11" fill="#10151e" opacity=".87"/>
 <text x="27" y="35" font-weight="bold" font-size="12" fill="white">{store}</text>
 <clipPath id="caption"><rect x="16" y="200" width="143" height="52"/></clipPath>
 <g clip-path="url(#caption)">
 <text x="17" y="220" font-size="{font_size}" font-weight="bold" fill="#{:06x}">{title}</text>
 <text x="17" y="239" font-size="11" fill="#{:06x}">{meta}</text>
 </g></g>"##,
            p.surface, p.border, p.ink, p.ink_muted
        ),
    )
}

/// Brillo de un sobre, con las esquinas de abajo redondeadas: GPUI no recorta las imágenes a la curva del contenedor.
pub fn foil(accent: u32, width: f32, height: f32, radius: f32) -> Div {
    let (w, h) = (width.max(1.).round(), height.max(1.).round());
    let (sx, sy) = (w / 320., h / 320.);
    let (right, bottom) = (w - radius, h - radius);
    let grain = (0..100)
        .map(|i| format!("M{} 0l-180 320", i * 6))
        .collect::<String>();
    let layer = vector(
        w as u32,
        h as u32,
        format!(
            r##"<defs><clipPath id="corners"><path d="M0 0H{w}V{bottom}A{radius} {radius} 0 0 1 {right} {h}H{radius}A{radius} {radius} 0 0 1 0 {bottom}Z"/></clipPath><linearGradient id="foil" x2=".55" y2=".9"><stop stop-color="#{accent:06x}" stop-opacity=".27"/><stop offset=".5" stop-color="#{accent:06x}" stop-opacity=".12"/><stop offset="1" stop-color="#000" stop-opacity=".23"/></linearGradient></defs><g clip-path="url(#corners)"><g transform="scale({sx} {sy})"><rect width="320" height="320" fill="url(#foil)"/><path d="M0 0H248L0 320Z" fill="white" opacity=".04"/><path d="{grain}" stroke="white" opacity=".024"/></g></g>"##
        ),
    );
    layer.size_full()
}

#[cfg(test)]
mod tests {
    use super::super::store_logo::store_mark;
    use super::*;

    #[::core::prelude::v1::test]
    fn skeleton_pulse_is_smooth_periodic_and_within_bounds() {
        assert_eq!(SKELETON_PULSE_MS, 1200);
        let start = skeleton_pulse_opacity(0.0);
        let quarter = skeleton_pulse_opacity(0.25);
        let peak = skeleton_pulse_opacity(0.5);
        let end = skeleton_pulse_opacity(1.0);

        assert!((start - SKELETON_OPACITY_MIN).abs() < 0.001);
        assert!((end - SKELETON_OPACITY_MIN).abs() < 0.001);
        assert!((peak - SKELETON_OPACITY_MAX).abs() < 0.001);
        assert!(quarter > start && quarter < peak);
    }

    #[::core::prelude::v1::test]
    fn straight_and_tilted_covers_share_the_crop() {
        // Miniatura 2:3 como las reales: cada fila lleva su número en el rojo y el verde.
        let source = image::RgbaImage::from_fn(300, 450, |_, y| {
            image::Rgba([(y / 2) as u8, (y % 2) as u8, 0, 255])
        });
        let source = Arc::new(RenderImage::new(vec![image::Frame::new(source)]));
        let tilted = tilted_cover(&source, 0.).unwrap();
        let pixels = tilted.as_bytes(0).unwrap();
        // Una portada recta de 320×400 recorta 40 px arriba y abajo de los 480 escalados.
        for y in [30, 150, 220, 300, 410] {
            let row = f32::from(pixels[(y * 360 + 180) * 4]) * 2.;
            let expected = (y as f32 - 20. + 40.) * 450. / 480.;
            assert!((row - expected).abs() <= 3., "fila {y}: {row} y {expected}");
        }
        let straight = COVER_FIT.get_bounds(
            Bounds::new(point(px(0.), px(0.)), gpui_kit::size(px(320.), px(400.))),
            source.size(0),
        );
        assert_eq!(f32::from(straight.origin.x), 0.);
        assert!((f32::from(straight.origin.y) + 40.).abs() < 0.01);
        assert!((f32::from(straight.size.height) - 480.).abs() < 0.01);
    }

    #[::core::prelude::v1::test]
    fn a_hidden_window_keeps_no_covers_and_asks_for_them_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.png");
        std::fs::write(&path, b"x").unwrap();
        let (tx, orders) = flume::unbounded();
        attach_cover_bridge(tx);
        let image = || {
            let pixels = image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]));
            Arc::new(RenderImage::new([image::Frame::new(pixels)]))
        };
        let key = memory_cache_key("a", &path);
        let raster = |keep| {
            let result = RasterResult {
                key: "dibujo".into(),
                is_cover: false,
                image: Some(image()),
                source: RasterSource::Resvg,
            };
            store_raster(result, keep);
        };
        assert!(resolve_cached_cover("a", Some(&path)).0.is_none());
        assert_eq!(orders.drain().count(), 1);
        store_cover(key.clone(), Some(image()), true);
        raster(true);
        assert!(resolve_cached_cover("a", Some(&path)).0.is_some());

        assert_eq!(release_images().len(), 2);
        assert!(release_images().is_empty());
        // Lo que ya venía en camino tampoco se guarda.
        store_cover(key.clone(), Some(image()), false);
        raster(false);
        assert!(release_images().is_empty());

        // Al volver se pide otra vez, una sola, y mientras tanto se ve que está cargando.
        let (cover, loading) = resolve_cached_cover("a", Some(&path));
        assert!(cover.is_none() && loading);
        let _ = resolve_cached_cover("a", Some(&path));
        assert_eq!(orders.drain().count(), 1);
        store_cover(key, Some(image()), true);
        assert!(resolve_cached_cover("a", Some(&path)).0.is_some());
    }

    #[::core::prelude::v1::test]
    fn cover_loading_flag_controls_skeleton_detection() {
        let id = "unit-test-skeleton-game";
        assert!(!is_cover_loading(id, None));
        set_cover_loading(id, true);
        assert!(is_cover_loading(id, None));
        set_cover_loading(id, false);
        assert!(!is_cover_loading(id, None));
    }

    #[::core::prelude::v1::test]
    fn raster_fade_is_120ms_and_disabled_in_static_mode() {
        assert_eq!(RASTER_FADE_MS, 120);
        let key = "unit-test-fade-key".to_owned();
        let img_frame = image::Frame::new(image::RgbaImage::from_pixel(
            2,
            2,
            image::Rgba([0, 0, 0, 255]),
        ));
        insert_raster_result(RasterResult {
            key: key.clone(),
            is_cover: false,
            image: Some(Arc::new(RenderImage::new([img_frame]))),
            source: RasterSource::DiskCache,
        });
        assert!(!should_fade_key(&key, false, true));
        assert!(should_fade_key(&key, false, false));
    }

    #[::core::prelude::v1::test]
    fn a_store_symbol_is_made_once_and_shared() {
        let mut made = 0;
        let mut ask = || {
            shared_symbol("prueba-simbolo", || {
                made += 1;
                store_mark("GOG")
            })
        };
        assert!(ask().is_none());
        let key = SYMBOLS.with_borrow(|symbols| symbols["prueba-simbolo"].key.clone());
        let frame = image::Frame::new(image::RgbaImage::from_pixel(2, 2, image::Rgba([0; 4])));
        insert_raster_result(RasterResult {
            key,
            is_cover: false,
            image: Some(Arc::new(RenderImage::new([frame]))),
            source: RasterSource::DiskCache,
        });
        let (first, second) = (ask().unwrap(), ask().unwrap());
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(made, 1);
    }

    #[::core::prelude::v1::test]
    fn titles_wrap_and_end_in_an_ellipsis_only_if_they_do_not_fit() {
        assert_eq!(title_lines("Overwatch", 13, 3), ["Overwatch"]);
        assert_eq!(title_lines("Deep Rock Galactic", 13, 3), ["Deep Rock", "Galactic"]);
        assert_eq!(title_lines("  ", 13, 3), Vec::<String>::new());
        assert_eq!(title_lines("Supercalifragilístico", 13, 3), ["Supercalifrag", "ilístico"]);
        assert_eq!(title_lines("上海上海上海上海", 13, 3), ["上海上海上海", "上海"]);
        let long = title_lines("Uno dos tres cuatro cinco seis siete ocho nueve diez once", 13, 3);
        assert_eq!(long.len(), 3);
        assert!(long[2].ends_with('…') && long.iter().all(|line| line.chars().count() <= 13));
        // Justo tres renglones: no falta nada.
        assert!(!title_lines("aaaaaaaaaaaaa bbbbbbbbbbbbb ccccccccccccc", 13, 3)[2].contains('…'));
    }

    #[::core::prelude::v1::test]
    fn a_game_without_a_cover_shows_its_own_title() {
        use crate::bridge::raster_cache::load_or_rasterize_svg;
        let game = crate::views::u7_data::art_for("sin-portada");
        let pixels = |title: Option<&str>| {
            let (svg, key) = cover_print_svg_and_key(game, title, 160., 200., 8.);
            let image = load_or_rasterize_svg(None, &key, &svg, 160, 200, 2.).unwrap().image;
            image.as_bytes(0).unwrap().to_vec()
        };
        let plain = pixels(None);
        let titles = ["Juego", "Otro", "<b>&\"'", "Con\u{1}control\u{ffff}", "!!!"].map(|title| pixels(Some(title)));
        for (i, titled) in titles.iter().enumerate() {
            assert!(titled.chunks_exact(4).filter(|pixel| pixel[3] == 255).count() > 60_000, "{i}");
            assert_ne!(*titled, plain, "{i}");
            assert!(titles[..i].iter().all(|other| other != titled), "{i}");
        }
        assert_eq!(pixels(Some("   ")), plain);
        // En la miniatura de la tabla no cabe.
        let small = |title| cover_print_svg_and_key(game, title, 28., 35., 5.).1;
        assert_eq!(small(Some("Juego")), small(None));
    }

    #[::core::prelude::v1::test]
    fn the_game_icon_goes_over_the_print_until_there_is_a_cover() {
        let solid = |w, h, color| {
            let pixels = image::RgbaImage::from_pixel(w, h, image::Rgba(color));
            Arc::new(RenderImage::new([image::Frame::new(pixels)]))
        };
        let print = solid(320, 400, [1, 2, 3, 255]);
        let same = print_with_icon("icono-prueba", "k", print.clone());
        assert!(Arc::ptr_eq(&same, &print));

        insert_game_icon("icono-prueba".to_owned(), solid(256, 256, [200, 100, 50, 255]));
        let composed = print_with_icon("icono-prueba", "k", print.clone());
        let at = |x: usize, y: usize| composed.as_bytes(0).unwrap()[(y * 320 + x) * 4..][..4].to_vec();
        assert_eq!(composed.size(0), print.size(0));
        assert_eq!(at(160, 160), [200, 100, 50, 255]);
        assert_eq!(at(4, 160), [1, 2, 3, 255]);
        assert_eq!(at(160, 330), [1, 2, 3, 255]);
        assert!(Arc::ptr_eq(&composed, &print_with_icon("icono-prueba", "k", print.clone())));
        assert!(Arc::ptr_eq(&print, &print_with_icon("otro", "k", print.clone())));
    }

    #[::core::prelude::v1::test]
    fn six_hundred_games_without_a_cover_stop_asking_for_drawings() {
        use crate::views::library::visible_rows;
        attach_raster_dispatcher(RasterDispatcher::idle());
        let game = crate::views::u7_data::art_for("sin-portada");
        let blank = image::RgbaImage::from_pixel(1, 1, image::Rgba([0; 4]));
        let blank = Arc::new(RenderImage::new([image::Frame::new(blank)]));
        let asked = std::cell::Cell::new(0);
        // Un cuadro: pide lo que dibuja y después llega todo lo pedido.
        let frame = |lists: &[(CoverList, std::ops::Range<usize>, f32)]| {
            for (list, titles, _) in lists {
                reserve_covers(*list, titles.len());
            }
            for (_, titles, width) in lists {
                for i in titles.clone() {
                    let title = format!("Juego {i}");
                    let (svg, key) = cover_print_svg_and_key(game, Some(&title), *width, 200., 8.);
                    request_or_get_raster(&key, 160, 200, 2., svg, true, RasterPriority::High);
                }
            }
            let pending = RASTER_RUNTIME.with_borrow(|rt| rt.pending.clone());
            for key in &pending {
                insert_raster_result(RasterResult {
                    key: key.clone(),
                    is_cover: false,
                    image: Some(blank.clone()),
                    source: RasterSource::Resvg,
                });
            }
            asked.set(asked.get() + pending.len());
            pending.len()
        };
        // Todas a la vez no caben: así se pedían sin fin.
        let covers = |rows: std::ops::Range<usize>, columns: usize| rows.start * columns..(rows.end * columns).min(600);
        // La biblioteca detrás y la votación delante, las dos con 600 juegos.
        for step in 0..60 {
            let top = -(step as f32) * 900.;
            let library = covers(visible_rows(100, 260., top, 1080., 2), 6);
            let vote = covers(visible_rows(200, 366., top, 1080., 2), 3);
            assert!(library.len() + vote.len() < 100);
            let lists = [(CoverList::Library, library, 160.), (CoverList::Vote, vote, 229.)];
            frame(&lists);
            for _ in 0..3 {
                assert_eq!(frame(&lists), 0, "{step}");
            }
        }
        assert!((600..=1200).contains(&asked.get()), "{}", asked.get());
        reserve_covers(CoverList::Library, 0);
        reserve_covers(CoverList::Vote, 0);
    }

    #[::core::prelude::v1::test]
    fn a_title_no_font_can_write_leaves_no_empty_band() {
        use crate::bridge::raster_cache::{drawn_letters, parse_svg, shared_fontdb};
        let game = crate::views::u7_data::art_for("sin-portada");
        let texts = |title: &str| {
            let (svg, _) = cover_print_svg_and_key(game, Some(title), 160., 200., 8.);
            // Las fuentes de siempre, que no traen estas letras.
            let (tree, complete) = parse_svg(&svg, shared_fontdb()).unwrap();
            let mut letters = Vec::new();
            drawn_letters(tree.root(), &mut letters);
            (!letters.is_empty(), complete)
        };
        for title in ["上海", "東京 ゲーム", "서울", "上海上海上海上海上海上海上海上海上海上海"] {
            assert_eq!(texts(title), (false, false), "{title}");
        }
        assert_eq!(texts("上海 Juego"), (true, false));
        for title in ["Juego", "!!!", "Año…"] {
            assert_eq!(texts(title), (true, true), "{title}");
        }
    }
}
