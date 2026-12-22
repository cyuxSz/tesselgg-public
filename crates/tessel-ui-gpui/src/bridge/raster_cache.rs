#![forbid(unsafe_code)]

use std::{
    collections::VecDeque,
    fs,
    io::BufWriter,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc, Condvar, Mutex, OnceLock,
    },
    thread,
};

use flume::Receiver;
use gpui_kit::RenderImage;
use image::{
    codecs::png::{CompressionType, FilterType, PngEncoder},
    ColorType, Frame, ImageEncoder, ImageReader, Limits, RgbaImage,
};
use resvg::{tiny_skia, usvg};
use sha2::{Digest, Sha256};

const MAX_RASTER_PNG_BYTES: u64 = 16 * 1024 * 1024;
const MAX_RASTER_DIMENSION: u32 = 4096;
const MAX_RASTER_ALLOC_BYTES: u64 = 64 * 1024 * 1024;

static SHARED_FONTDB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
static EMPTY_FONTDB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
static FONTDB_INIT_COUNT: AtomicUsize = AtomicUsize::new(0);
static TMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Base de fuentes compartida en todo el proceso (carga única, nunca por hilo). Segoe UI cubre lo que falte.
pub fn shared_fontdb() -> Arc<usvg::fontdb::Database> {
    Arc::clone(SHARED_FONTDB.get_or_init(|| {
        FONTDB_INIT_COUNT.fetch_add(1, Ordering::Relaxed);
        let mut db = usvg::fontdb::Database::new();
        let fonts = PathBuf::from(
            std::env::var_os("WINDIR").unwrap_or_else(|| "C:/Windows".into()),
        )
        .join("Fonts");
        for file in ["segoeui.ttf", "segoeuib.ttf"] {
            let _ = db.load_font_file(fonts.join(file));
        }
        for font in crate::fonts::FILES {
            db.load_font_data(font.to_vec());
        }
        Arc::new(db)
    }))
}

fn empty_fontdb() -> Arc<usvg::fontdb::Database> {
    Arc::clone(EMPTY_FONTDB.get_or_init(|| Arc::new(usvg::fontdb::Database::new())))
}

/// Clave determinista en disco y memoria: `hash(svg) + ancho + alto + escala`.
pub fn raster_cache_key(svg: &str, width: u32, height: u32, scale: f32) -> String {
    let mut hasher = Sha256::new();
    hasher.update(svg.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(32);
    for byte in &digest[..16] {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    let scale_x100 = (scale.max(0.01) * 100.0).round() as u32;
    format!("{hex}_{}x{}_s{scale_x100}", width.max(1), height.max(1))
}

/// Ruta del archivo PNG en `cache_dir/raster/`.
pub fn raster_disk_path(raster_dir: &Path, key: &str) -> PathBuf {
    raster_dir.join(format!("{key}.png"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RasterSource {
    DiskCache,
    Resvg,
}

#[derive(Clone)]
pub struct RasterOutput {
    pub image: Arc<RenderImage>,
    pub source: RasterSource,
}

/// Decodifica un PNG cacheado en disco y lo convierte a BGRA para `gpui_kit::RenderImage`.
pub fn decode_cached_png(path: &Path) -> Option<Arc<RenderImage>> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.len() == 0 || meta.len() > MAX_RASTER_PNG_BYTES {
        return None;
    }

    let mut reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_RASTER_DIMENSION);
    limits.max_image_height = Some(MAX_RASTER_DIMENSION);
    limits.max_alloc = Some(MAX_RASTER_ALLOC_BYTES);
    reader.limits(limits);

    let decoded = reader.decode().ok()?;
    let mut bgra = decoded.into_rgba8();
    for pixel in bgra.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let frame = Frame::new(bgra);
    Some(Arc::new(RenderImage::new([frame])))
}

fn save_png_atomic(raster_dir: &Path, key: &str, width: u32, height: u32, rgba: &[u8]) {
    if fs::create_dir_all(raster_dir).is_err() {
        return;
    }
    let final_path = raster_disk_path(raster_dir, key);
    if final_path.is_file() {
        return;
    }
    let seq = TMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = raster_dir.join(format!(".{key}.{}.{seq}.tmp", std::process::id()));
    let write_ok = fs::File::create(&tmp_path).ok().is_some_and(|file| {
        let writer = BufWriter::new(file);
        let encoder = PngEncoder::new_with_quality(writer, CompressionType::Fast, FilterType::Sub);
        encoder
            .write_image(rgba, width, height, ColorType::Rgba8.into())
            .is_ok()
    });
    if write_ok {
        if fs::rename(&tmp_path, &final_path).is_err() {
            let _ = fs::remove_file(&tmp_path);
        }
    } else {
        let _ = fs::remove_file(&tmp_path);
    }
}

/// Carga un raster desde el disco (`cache_dir/raster/`) si existe; si no, lo rasteriza con `resvg`
/// usando la base de fuentes compartida y guarda el PNG resultante en disco.
pub fn load_or_rasterize_svg(
    raster_dir: Option<&Path>,
    key: &str,
    svg: &str,
    width: u32,
    height: u32,
    scale: f32,
) -> Option<RasterOutput> {
    if let Some(dir) = raster_dir {
        let path = raster_disk_path(dir, key);
        if let Some(image) = decode_cached_png(&path) {
            return Some(RasterOutput {
                image,
                source: RasterSource::DiskCache,
            });
        }
    }

    let w = width.max(1);
    let h = height.max(1);
    let scale = scale.max(0.1);
    let px_w = ((w as f32) * scale).round().max(1.0) as u32;
    let px_h = ((h as f32) * scale).round().max(1.0) as u32;

    let mut opts = usvg::Options::default();
    opts.fontdb = if svg.contains("<text") {
        shared_fontdb()
    } else {
        empty_fontdb()
    };

    let tree = usvg::Tree::from_str(svg, &opts).ok();
    let mut pix = tiny_skia::Pixmap::new(px_w, px_h)?;
    if let Some(tree) = tree {
        let transform = if (scale - 1.0).abs() < 0.001 {
            tiny_skia::Transform::identity()
        } else {
            tiny_skia::Transform::from_scale(scale, scale)
        };
        resvg::render(&tree, transform, &mut pix.as_mut());
    }

    let mut rgba = pix.take();
    // tiny_skia devuelve RGBA premultiplicado; convertimos a RGBA recto para PNG y GPUI.
    for pixel in rgba.chunks_exact_mut(4) {
        let alpha = pixel[3] as u16;
        if alpha > 0 && alpha < 255 {
            for c in &mut pixel[..3] {
                *c = ((*c as u16 * 255) / alpha).min(255) as u8;
            }
        }
    }

    if let Some(dir) = raster_dir {
        save_png_atomic(dir, key, px_w, px_h, &rgba);
    }

    // GPUI espera BGRA.
    for pixel in rgba.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }

    let frame = Frame::new(RgbaImage::from_raw(px_w, px_h, rgba)?);
    Some(RasterOutput {
        image: Arc::new(RenderImage::new([frame])),
        source: RasterSource::Resvg,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RasterPriority {
    /// Portadas visibles e íconos principales del shell.
    High,
    /// Capas de atmósfera, foil y resto de ilustraciones.
    Normal,
}

#[derive(Clone, Debug)]
pub struct RasterRequest {
    pub key: String,
    pub svg: String,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub is_backdrop: bool,
    pub is_cover: bool,
    pub priority: RasterPriority,
}

pub struct RasterResult {
    pub key: String,
    pub is_backdrop: bool,
    pub is_cover: bool,
    pub image: Option<Arc<RenderImage>>,
    pub source: RasterSource,
}

struct SharedQueue {
    high: VecDeque<RasterRequest>,
    normal: VecDeque<RasterRequest>,
    closed: bool,
}

#[derive(Clone)]
pub struct RasterDispatcher {
    queue: Arc<(Mutex<SharedQueue>, Condvar)>,
}

impl RasterDispatcher {
    pub fn submit(&self, request: RasterRequest) {
        let (lock, cvar) = &*self.queue;
        if let Ok(mut guard) = lock.lock() {
            if guard.closed {
                return;
            }
            match request.priority {
                RasterPriority::High => guard.high.push_back(request),
                RasterPriority::Normal => guard.normal.push_back(request),
            }
            cvar.notify_one();
        }
    }
}

/// Inicia un pool ligero de hilos en segundo plano para decodificar PNGs de caché o rasterizar SVGs
/// fuera del hilo de UI, priorizando portadas visibles. Sin carpeta, no usa caché en disco.
pub fn start_raster_workers(
    raster_dir: Option<PathBuf>,
) -> (RasterDispatcher, Receiver<RasterResult>) {
    let queue = Arc::new((
        Mutex::new(SharedQueue {
            high: VecDeque::new(),
            normal: VecDeque::new(),
            closed: false,
        }),
        Condvar::new(),
    ));
    let (res_tx, res_rx) = flume::unbounded();

    let worker_count = thread::available_parallelism()
        .map(|n| (n.get() / 2).clamp(2, 3))
        .unwrap_or(2);

    for idx in 0..worker_count {
        let queue_clone = Arc::clone(&queue);
        let dir_clone = raster_dir.clone();
        let tx_clone = res_tx.clone();
        let _ = thread::Builder::new()
            .name(format!("tessel-raster-{idx}"))
            .spawn(move || loop {
                let job = {
                    let (lock, cvar) = &*queue_clone;
                    let Ok(mut guard) = lock.lock() else {
                        break;
                    };
                    loop {
                        if let Some(req) = guard.high.pop_front() {
                            break Some(req);
                        }
                        if let Some(req) = guard.normal.pop_front() {
                            break Some(req);
                        }
                        if guard.closed {
                            break None;
                        }
                        guard = match cvar.wait(guard) {
                            Ok(g) => g,
                            Err(_) => return,
                        };
                    }
                };

                let Some(req) = job else {
                    break;
                };

                let output = load_or_rasterize_svg(
                    dir_clone.as_deref(),
                    &req.key,
                    &req.svg,
                    req.width,
                    req.height,
                    req.scale,
                );
                let (image, source) = match output {
                    Some(out) => (Some(out.image), out.source),
                    None => (None, RasterSource::Resvg),
                };

                if tx_clone
                    .send(RasterResult {
                        key: req.key,
                        is_backdrop: req.is_backdrop,
                        is_cover: req.is_cover,
                        image,
                        source,
                    })
                    .is_err()
                {
                    break;
                }
            });
    }

    (RasterDispatcher { queue }, res_rx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_key_changes_with_svg_size_or_scale() {
        let svg_a = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><rect width="24" height="24" fill="#fff"/></svg>"##;
        let svg_b = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><rect width="24" height="24" fill="#000"/></svg>"##;

        let k1 = raster_cache_key(svg_a, 24, 24, 2.0);
        let k2 = raster_cache_key(svg_a, 24, 24, 2.0);
        let k_svg = raster_cache_key(svg_b, 24, 24, 2.0);
        let k_w = raster_cache_key(svg_a, 48, 24, 2.0);
        let k_h = raster_cache_key(svg_a, 24, 48, 2.0);
        let k_s = raster_cache_key(svg_a, 24, 24, 1.0);

        assert_eq!(k1, k2);
        assert_ne!(k1, k_svg);
        assert_ne!(k1, k_w);
        assert_ne!(k1, k_h);
        assert_ne!(k1, k_s);
    }

    #[test]
    fn disk_cache_persists_png_and_second_load_skips_resvg() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "tessel-raster-cache-test-{}-{nanos}",
            std::process::id()
        ));
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><circle cx="16" cy="16" r="14" fill="#c94718"/></svg>"##;
        let key = raster_cache_key(svg, 32, 32, 2.0);

        let first = load_or_rasterize_svg(Some(&dir), &key, svg, 32, 32, 2.0)
            .expect("first render must succeed");
        assert_eq!(first.source, RasterSource::Resvg);
        assert!(raster_disk_path(&dir, &key).is_file());

        let second = load_or_rasterize_svg(Some(&dir), &key, svg, 32, 32, 2.0)
            .expect("second load must succeed from disk");
        assert_eq!(second.source, RasterSource::DiskCache);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn shared_fontdb_initializes_once_across_threads() {
        let handles: Vec<_> = (0..4)
            .map(|_| thread::spawn(|| Arc::as_ptr(&shared_fontdb()) as usize))
            .collect();
        let ptrs: Vec<usize> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        for ptr in &ptrs[1..] {
            assert_eq!(*ptr, ptrs[0]);
        }
        assert_eq!(FONTDB_INIT_COUNT.load(Ordering::Relaxed), 1);
    }
}
