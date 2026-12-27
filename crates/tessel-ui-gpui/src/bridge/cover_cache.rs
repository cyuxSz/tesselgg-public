#![forbid(unsafe_code)]

use std::{
    collections::{HashMap, VecDeque},
    fs,
    path::Path,
    sync::Arc,
};

use gpui_kit::RenderImage;
use image::{Frame, ImageReader, Limits, imageops::FilterType};

use super::thumbnails::{THUMBNAIL_HEIGHT, THUMBNAIL_WIDTH};

/// Lo mínimo que se conserva. Cada portada de 300×450 pesa 0.5 MB, y otro tanto su textura: las
/// listas largas piden sitio para las que dibujan y el resto vuelve del disco.
pub const MAX_MEMORY_COVERS: usize = 24;
const MAX_DECODE_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_DECODE_DIMENSION: u32 = 4096;
const MAX_DECODE_ALLOC_BYTES: u64 = 64 * 1024 * 1024;

/// Clave determinista de caché en memoria para asociar juego + ruta de miniatura.
pub fn memory_cache_key(game_id: &str, path: &Path) -> String {
    let clean_id = crate::bridge::thumbnails::sanitize_game_id(game_id);
    let normalized_path = path.to_string_lossy().replace('\\', "/");
    format!("{clean_id}::{normalized_path}")
}

/// Caché LRU acotada en memoria para portadas decodificadas.
#[derive(Debug)]
pub struct CoverLruCache<V> {
    max_entries: usize,
    entries: HashMap<String, V>,
    order: VecDeque<String>,
}

impl<V: Clone> CoverLruCache<V> {
    pub fn new(max_entries: usize) -> Self {
        Self {
            max_entries: max_entries.max(1),
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub fn capacity(&self) -> usize {
        self.max_entries
    }

    /// Cambia el límite. Si baja, lo que sobra sale con la próxima entrada o con `trim`.
    pub fn set_capacity(&mut self, max_entries: usize) {
        self.max_entries = max_entries.max(1);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    /// Obtiene un valor y lo promueve a más recientemente usado.
    pub fn get(&mut self, key: &str) -> Option<V> {
        let value = self.entries.get(key)?.clone();
        self.touch(key);
        Some(value)
    }

    /// Inserta o actualiza una entrada y expulsa la menos reciente si se supera el límite.
    /// Devuelve las claves expulsadas en orden.
    pub fn insert(&mut self, key: String, value: V) -> Vec<String> {
        self.touch(&key);
        self.entries.insert(key, value);
        self.trim()
    }

    /// Expulsa lo menos reciente hasta caber en el límite y devuelve sus claves en orden.
    pub fn trim(&mut self) -> Vec<String> {
        let mut evicted = Vec::new();
        while self.entries.len() > self.max_entries {
            if let Some(oldest) = self.order.pop_front() {
                if self.entries.remove(&oldest).is_some() {
                    evicted.push(oldest);
                }
            } else {
                break;
            }
        }
        evicted
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.entries.values()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }

    /// La vacía y devuelve lo que tenía, para soltar también sus texturas.
    pub fn take_all(&mut self) -> Vec<V> {
        self.order.clear();
        self.entries.drain().map(|(_, value)| value).collect()
    }

    /// Expulsa lo menos reciente hasta pesar `limit`, sin tocar lo que `keep` diga.
    pub fn trim_weight(&mut self, limit: usize, weigh: impl Fn(&V) -> usize, keep: impl Fn(&str) -> bool) {
        let mut total: usize = self.entries.values().map(&weigh).sum();
        let entries = &mut self.entries;
        self.order.retain(|key| {
            if total <= limit || keep(key) {
                return true;
            }
            total -= entries.remove(key).map_or(0, |value| weigh(&value));
            false
        });
    }

    /// Quita las entradas cuya clave empieza así, menos `keep`.
    pub fn forget_others(&mut self, prefix: &str, keep: &str) {
        let gone = |key: &str| key != keep && key.starts_with(prefix);
        self.entries.retain(|key, _| !gone(key));
        self.order.retain(|key| !gone(key));
    }

    fn touch(&mut self, key: &str) {
        self.order.retain(|existing| existing != key);
        self.order.push_back(key.to_owned());
    }
}

impl<V: Clone> Default for CoverLruCache<V> {
    fn default() -> Self {
        Self::new(MAX_MEMORY_COVERS)
    }
}

/// Decodifica una imagen desde disco fuera del hilo de UI aplicando `image::Limits`
/// y convirtiendo RGBA → BGRA como espera `gpui_kit::RenderImage`. Mientras no hay miniatura llega la
/// portada original: se deja a su tamaño, que a 600×900 pesaría cuatro veces más.
pub fn decode_cover_render_image(path: &Path) -> Option<Arc<RenderImage>> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.len() == 0 || meta.len() > MAX_DECODE_FILE_BYTES {
        return None;
    }

    let mut reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DECODE_DIMENSION);
    limits.max_image_height = Some(MAX_DECODE_DIMENSION);
    limits.max_alloc = Some(MAX_DECODE_ALLOC_BYTES);
    reader.limits(limits);

    let mut decoded = reader.decode().ok()?;
    if decoded.width() > THUMBNAIL_WIDTH && decoded.height() > THUMBNAIL_HEIGHT {
        decoded = decoded.resize_to_fill(THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT, FilterType::Triangle);
    }
    let mut rgba = decoded.into_rgba8();
    for pixel in rgba.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }

    let frame = Frame::new(rgba);
    Some(Arc::new(RenderImage::new([frame])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn a_page_that_fits_is_decoded_only_once() {
        // Tres cuadros de la misma página: cuántas portadas hubo que decodificar.
        let decoded = |capacity: usize| {
            let mut lru = CoverLruCache::new(MAX_MEMORY_COVERS);
            lru.set_capacity(capacity);
            let mut misses = 0;
            for _ in 0..3 {
                for id in 0..100 {
                    let key = format!("juego-{id}");
                    if lru.get(&key).is_none() {
                        misses += 1;
                        lru.insert(key, id);
                    }
                }
            }
            misses
        };
        assert_eq!(decoded(MAX_MEMORY_COVERS), 300);
        assert_eq!(decoded(100), 100);
    }

    #[test]
    fn memory_keys_normalize_separators_and_sanitize_game_id() {
        let a = memory_cache_key("../Split Horizon", Path::new(r"C:\cache\split.jpg"));
        let b = memory_cache_key("../Split Horizon", Path::new("C:/cache/split.jpg"));
        assert_eq!(a, b);
        assert!(a.starts_with("___split_horizon::"));
    }

    #[test]
    fn lru_evicts_least_recently_used_entry_and_respects_touch_on_get() {
        let mut cache = CoverLruCache::new(3);
        assert!(cache.insert("k1".into(), 1u32).is_empty());
        assert!(cache.insert("k2".into(), 2u32).is_empty());
        assert!(cache.insert("k3".into(), 3u32).is_empty());
        assert_eq!(cache.len(), 3);

        // Tocar k1 hace que k2 sea el más antiguo.
        assert_eq!(cache.get("k1"), Some(1));

        let evicted = cache.insert("k4".into(), 4u32);
        assert_eq!(evicted, vec!["k2".to_owned()]);
        assert_eq!(cache.len(), 3);
        assert!(!cache.contains_key("k2"));
        assert!(cache.contains_key("k1"));
        assert!(cache.contains_key("k3"));
        assert!(cache.contains_key("k4"));
    }

    #[test]
    fn default_lru_keeps_only_a_few_entries() {
        let mut cache: CoverLruCache<usize> = CoverLruCache::default();
        assert_eq!(cache.capacity(), MAX_MEMORY_COVERS);
        assert_eq!(MAX_MEMORY_COVERS, 24);

        for i in 0..80 {
            cache.insert(format!("cover-{i}"), i);
        }
        assert_eq!(cache.len(), 24);
        assert!(!cache.contains_key("cover-55"));
        assert!(cache.contains_key("cover-56"));
        assert!(cache.contains_key("cover-79"));
        // Al volver a una pantalla con menos portadas, lo que sobra sale sin esperar a otra.
        cache.set_capacity(2);
        assert_eq!(cache.trim().len(), 22);
        assert!(cache.contains_key("cover-78") && cache.contains_key("cover-79"));
    }

    #[test]
    fn weight_is_trimmed_from_the_oldest_but_never_what_is_shown() {
        let mut cache = CoverLruCache::new(9);
        for (key, weight) in [("a", 4), ("b", 4), ("c", 4), ("d", 4)] {
            cache.insert(key.to_owned(), weight);
        }
        cache.trim_weight(16, |w| *w, |_| false);
        assert_eq!(cache.len(), 4);
        cache.trim_weight(8, |w| *w, |key| key == "a");
        assert!(cache.contains_key("a") && cache.contains_key("d"));
        assert_eq!((cache.len(), cache.order.len()), (2, 2));
        // Lo que se ve se queda aunque pase del límite.
        cache.trim_weight(1, |w| *w, |_| true);
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn a_new_cover_of_a_game_replaces_only_its_old_ones() {
        let mut cache = CoverLruCache::new(5);
        for key in ["a::vieja", "a::nueva", "ab::vieja"] {
            cache.insert(key.to_owned(), 0);
        }
        cache.forget_others("a::", "a::nueva");
        assert_eq!(cache.len(), 2);
        assert!(cache.contains_key("a::nueva") && cache.contains_key("ab::vieja"));
        assert_eq!(cache.order.len(), 2);
    }

    #[test]
    fn decodes_valid_image_on_disk_and_rejects_corrupt_files() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "tessel-cover-decode-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();

        let good: PathBuf = dir.join("ok.jpg");
        let img = image::RgbImage::from_pixel(16, 24, image::Rgb([180, 60, 20]));
        img.save_with_format(&good, image::ImageFormat::Jpeg)
            .unwrap();
        assert_eq!(decode_cover_render_image(&good).unwrap().size(0).width.0, 16);
        // Una original grande ocupa lo mismo que una miniatura.
        let big = dir.join("grande.jpg");
        image::RgbImage::from_pixel(600, 900, image::Rgb([180, 60, 20])).save(&big).unwrap();
        let big = decode_cover_render_image(&big).unwrap();
        assert_eq!(big.as_bytes(0).unwrap().len(), 300 * 450 * 4);

        let bad: PathBuf = dir.join("bad.jpg");
        fs::write(&bad, b"not an image").unwrap();
        assert!(decode_cover_render_image(&bad).is_none());

        let _ = fs::remove_dir_all(&dir);
    }
}
