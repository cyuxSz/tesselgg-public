#![forbid(unsafe_code)]

use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use image::{DynamicImage, ImageFormat, ImageReader, Limits};
use url::Url;

use crate::cover_hosts::{PublicResolver, is_store_host, redirect_policy};
use crate::scanners::GameSource;

pub const USER_AGENT: &str = "TesselGG";
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(8);
pub const MAX_CONCURRENT_DOWNLOADS: usize = 2;
pub const MAX_COVER_BYTES: usize = 8 * 1024 * 1024;
pub const MISS_TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);
pub const MAX_IMAGE_DIMENSION: u32 = 4096;
pub const MAX_IMAGE_ALLOC_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverFetchRequest {
    pub source: GameSource,
    pub store_id: String,
    pub steam_app_id: Option<u32>,
    pub manifest_cover_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverFetchConfig {
    pub enabled: bool,
    pub max_retries: u8,
    pub backoff_base: Duration,
    pub miss_ttl: Duration,
}

impl Default for CoverFetchConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_retries: 2,
            backoff_base: Duration::from_millis(250),
            miss_ttl: MISS_TTL,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchResponse {
    Ok(Vec<u8>),
    NotFound,
    TooLarge,
    TransientError(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoverFetchOutcome {
    Cached(PathBuf),
    Downloaded(PathBuf),
    NegativeCached,
    SkippedDisabled,
    SkippedNoOfficialSource,
    FailedTransient,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoverFetchError {
    TooLarge,
    InvalidImage,
    InvalidUrl,
    Io(String),
}

pub trait CoverFetcher: Send + Sync {
    fn fetch(&self, url: &str) -> FetchResponse;
}

pub struct ReqwestCoverFetcher {
    runtime: tokio::runtime::Runtime,
    client: reqwest::Client,
}

impl ReqwestCoverFetcher {
    pub fn new() -> anyhow::Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(MAX_CONCURRENT_DOWNLOADS)
            .thread_name("tessel-cover-net")
            .enable_all()
            .build()?;

        let client = reqwest::Client::builder()
            .use_rustls_tls()
            .https_only(true)
            .redirect(redirect_policy())
            // Un proxy resolvería el nombre por su cuenta y se saltaría `PublicResolver`.
            .no_proxy()
            .dns_resolver(PublicResolver)
            .timeout(FETCH_TIMEOUT)
            .user_agent(USER_AGENT)
            .build()?;

        Ok(Self { runtime, client })
    }
}

impl CoverFetcher for ReqwestCoverFetcher {
    fn fetch(&self, url: &str) -> FetchResponse {
        if !is_valid_https_cover_url(url) {
            return FetchResponse::TransientError("invalid cover URL".to_owned());
        }

        let client = self.client.clone();
        let url_owned = url.to_owned();

        self.runtime.block_on(async move {
            let mut response = match client.get(&url_owned).send().await {
                Ok(resp) => resp,
                Err(err) => return FetchResponse::TransientError(err.to_string()),
            };

            let status = response.status();
            if status == reqwest::StatusCode::NOT_FOUND || status == reqwest::StatusCode::GONE {
                return FetchResponse::NotFound;
            }
            if !status.is_success() {
                return FetchResponse::TransientError(format!("http status {}", status.as_u16()));
            }

            if let Some(len) = response.content_length() {
                if len > MAX_COVER_BYTES as u64 {
                    return FetchResponse::TooLarge;
                }
            }

            let mut buf = Vec::new();
            loop {
                match response.chunk().await {
                    Ok(Some(chunk)) => {
                        if buf.len().saturating_add(chunk.len()) > MAX_COVER_BYTES {
                            return FetchResponse::TooLarge;
                        }
                        buf.extend_from_slice(&chunk);
                    }
                    Ok(None) => break,
                    Err(err) => return FetchResponse::TransientError(err.to_string()),
                }
            }

            FetchResponse::Ok(buf)
        })
    }
}

pub fn store_slug(source: GameSource) -> &'static str {
    match source {
        GameSource::Steam => "steam",
        GameSource::GogGalaxy => "gog",
        GameSource::EpicGames => "epic",
        GameSource::BattleNet => "battlenet",
        GameSource::LocalCustom => "local",
    }
}

pub fn sanitize_cover_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' {
            out.push(byte.to_ascii_lowercase() as char);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "game".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Clave determinista `<tienda>-<id>` sin traversal ni duplicación de prefijo de tienda.
pub fn cover_cache_key(source: GameSource, id: &str) -> String {
    let slug = store_slug(source);
    let sanitized = sanitize_cover_id(id);
    let prefix = format!("{slug}-");
    let stripped = sanitized.strip_prefix(&prefix).unwrap_or(&sanitized);
    let final_id = if stripped.is_empty() { "game" } else { stripped };
    format!("{slug}-{final_id}")
}

pub const PERMANENT_COVERS_DIR: &str = "portadas";
const COVER_EXTENSIONS: [&str; 4] = ["jpg", "png", "webp", "jpeg"];
const SOURCE_META_FILE: &str = "source.meta";

/// Carpeta permanente por juego en `<datos>/portadas/<game_id>/`.
pub fn permanent_cover_dir(data_dir: &Path, game_id: &str) -> PathBuf {
    data_dir
        .join(PERMANENT_COVERS_DIR)
        .join(sanitize_cover_id(game_id))
}

/// Ruta del archivo original permanente `<datos>/portadas/<game_id>/cover.<ext>`.
pub fn permanent_cover_path(data_dir: &Path, game_id: &str, ext: &str) -> PathBuf {
    let clean_ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    let final_ext = match clean_ext.as_str() {
        "jpg" | "jpeg" => "jpg",
        "png" => "png",
        "webp" => "webp",
        _ => "jpg",
    };
    permanent_cover_dir(data_dir, game_id).join(format!("cover.{final_ext}"))
}

/// Busca la portada original permanente existente en `<datos>/portadas/<game_id>/cover.<ext>`.
pub fn find_permanent_cover(data_dir: &Path, game_id: &str) -> Option<PathBuf> {
    let dir = permanent_cover_dir(data_dir, game_id);
    for ext in COVER_EXTENSIONS {
        let candidate = dir.join(format!("cover.{ext}"));
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Ruta canónica de portada para una tienda+id en `<datos>/portadas/<tienda>-<id>/cover.jpg`.
pub fn cover_file_path(data_dir: &Path, source: GameSource, id: &str) -> PathBuf {
    let key = cover_cache_key(source, id);
    permanent_cover_path(data_dir, &key, "jpg")
}

/// Ruta del marcador negativo `.miss` en `cache_dir/covers/<tienda>-<id>.miss` (borrable).
pub fn miss_marker_path(cache_dir: &Path, source: GameSource, id: &str) -> PathBuf {
    let key = cover_cache_key(source, id);
    cache_dir.join("covers").join(format!("{key}.miss"))
}

/// Valida que la URL sea HTTPS estricta, sin credenciales ni puerto propio, y de una tienda conocida.
pub fn is_valid_https_cover_url(raw: &str) -> bool {
    let Ok(parsed) = Url::parse(raw.trim()) else {
        return false;
    };
    parsed.scheme() == "https"
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed.port().is_none()
        && parsed.host_str().is_some_and(is_store_host)
}

/// Selecciona únicamente URLs oficiales según la tienda:
/// - Steam: CDN público oficial en prioridad `library_600x900_2x.jpg` → `library_600x900.jpg` → `header.jpg`.
/// - Epic / GOG / Battle.net: solo si el escáner trae URL del manifiesto local.
/// - Local: sin descarga.
pub fn candidate_urls(req: &CoverFetchRequest) -> Vec<String> {
    match req.source {
        GameSource::Steam => {
            let Some(app_id) = req.steam_app_id.filter(|&id| id > 0) else {
                return Vec::new();
            };
            vec![
                format!(
                    "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_600x900_2x.jpg"
                ),
                format!(
                    "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_600x900.jpg"
                ),
                format!(
                    "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/{app_id}/header.jpg"
                ),
                format!(
                    "https://cdn.cloudflare.steamstatic.com/steam/apps/{app_id}/library_600x900_2x.jpg"
                ),
                format!(
                    "https://cdn.cloudflare.steamstatic.com/steam/apps/{app_id}/library_600x900.jpg"
                ),
                format!(
                    "https://cdn.cloudflare.steamstatic.com/steam/apps/{app_id}/header.jpg"
                ),
            ]
        }
        GameSource::EpicGames | GameSource::GogGalaxy | GameSource::BattleNet => {
            match req.manifest_cover_url.as_deref() {
                Some(url) if is_valid_https_cover_url(url) => vec![url.trim().to_owned()],
                _ => Vec::new(),
            }
        }
        GameSource::LocalCustom => Vec::new(),
    }
}

/// Valida tamaño (<= 8 MB), formato raster soportado y decodificabilidad bajo `image::Limits`.
pub fn validate_cover_image_with_format(
    bytes: &[u8],
) -> Result<(ImageFormat, DynamicImage), CoverFetchError> {
    if bytes.is_empty() {
        return Err(CoverFetchError::InvalidImage);
    }
    if bytes.len() > MAX_COVER_BYTES {
        return Err(CoverFetchError::TooLarge);
    }

    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| CoverFetchError::InvalidImage)?;

    let format = match reader.format() {
        Some(fmt @ (ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)) => fmt,
        _ => return Err(CoverFetchError::InvalidImage),
    };

    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_IMAGE_DIMENSION);
    limits.max_alloc = Some(MAX_IMAGE_ALLOC_BYTES);

    let mut limited = reader;
    limited.limits(limits);

    let decoded = limited
        .decode()
        .map_err(|_| CoverFetchError::InvalidImage)?;

    Ok((format, decoded))
}

/// Valida tamaño (<= 8 MB), formato raster soportado y decodificabilidad bajo `image::Limits`.
pub fn validate_cover_image(bytes: &[u8]) -> Result<DynamicImage, CoverFetchError> {
    validate_cover_image_with_format(bytes).map(|(_, decoded)| decoded)
}

pub fn write_miss_marker(miss_path: &Path, now: SystemTime) -> std::io::Result<()> {
    if let Some(parent) = miss_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let ts = now
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    fs::write(miss_path, ts.to_string())
}

pub fn is_miss_active(miss_path: &Path, now: SystemTime, ttl: Duration) -> bool {
    if !miss_path.is_file() {
        return false;
    }

    let recorded = fs::read_to_string(miss_path)
        .ok()
        .and_then(|raw| raw.trim().parse::<u64>().ok())
        .map(|secs| UNIX_EPOCH + Duration::from_secs(secs))
        .or_else(|| fs::metadata(miss_path).ok().and_then(|m| m.modified().ok()));

    let Some(recorded) = recorded else {
        return false;
    };

    match now.duration_since(recorded) {
        Ok(elapsed) => elapsed < ttl,
        // Reloj retrocedió ligeramente: mantener bloqueo conservador.
        Err(_) => true,
    }
}

fn extension_for_format(format: ImageFormat) -> Option<&'static str> {
    match format {
        ImageFormat::Jpeg => Some("jpg"),
        ImageFormat::Png => Some("png"),
        ImageFormat::WebP => Some("webp"),
        _ => None,
    }
}

fn save_permanent_cover_bytes(
    data_dir: &Path,
    game_id: &str,
    bytes: &[u8],
    source_meta: &str,
) -> Result<PathBuf, CoverFetchError> {
    let (format, _decoded) = validate_cover_image_with_format(bytes)?;
    let ext = extension_for_format(format).ok_or(CoverFetchError::InvalidImage)?;
    let dir = permanent_cover_dir(data_dir, game_id);
    fs::create_dir_all(&dir).map_err(|e| CoverFetchError::Io(e.to_string()))?;

    let dest = dir.join(format!("cover.{ext}"));
    let tmp = dir.join(format!("cover.{ext}.tmp"));
    fs::write(&tmp, bytes).map_err(|e| CoverFetchError::Io(e.to_string()))?;

    if dest.exists() {
        let _ = fs::remove_file(&dest);
    }
    fs::rename(&tmp, &dest).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        CoverFetchError::Io(e.to_string())
    })?;

    for other_ext in COVER_EXTENSIONS {
        if other_ext != ext {
            let stale = dir.join(format!("cover.{other_ext}"));
            if stale.is_file() {
                let _ = fs::remove_file(stale);
            }
        }
    }

    let _ = fs::write(dir.join(SOURCE_META_FILE), source_meta);
    Ok(dest)
}

/// Importa o reemplaza explícitamente la portada permanente del usuario en `<datos>/portadas/<game_id>/cover.<ext>`.
/// Nunca se sobreescribe automáticamente por descargas de tienda.
pub fn import_permanent_cover(
    data_dir: &Path,
    game_id: &str,
    source_path: &Path,
) -> Result<PathBuf, CoverFetchError> {
    let meta = fs::symlink_metadata(source_path).map_err(|e| CoverFetchError::Io(e.to_string()))?;
    if !meta.file_type().is_file() {
        return Err(CoverFetchError::InvalidImage);
    }
    if meta.len() > MAX_COVER_BYTES as u64 {
        return Err(CoverFetchError::TooLarge);
    }
    let bytes = fs::read(source_path).map_err(|e| CoverFetchError::Io(e.to_string()))?;
    save_permanent_cover_bytes(data_dir, game_id, &bytes, "user")
}

/// Reemplaza la portada permanente con bytes ya leídos (acción explícita del usuario).
pub fn replace_permanent_cover_bytes(
    data_dir: &Path,
    game_id: &str,
    bytes: &[u8],
) -> Result<PathBuf, CoverFetchError> {
    save_permanent_cover_bytes(data_dir, game_id, bytes, "user")
}

/// Importa una portada descubierta localmente por el escáner una sola vez si el juego aún no tiene
/// portada permanente en `<datos>/portadas/<game_id>/cover.<ext>`.
pub fn import_scanner_cover_if_missing(
    data_dir: &Path,
    game_id: &str,
    source_path: &Path,
) -> Result<PathBuf, CoverFetchError> {
    if let Some(existing) = find_permanent_cover(data_dir, game_id) {
        return Ok(existing);
    }
    let meta = fs::symlink_metadata(source_path).map_err(|e| CoverFetchError::Io(e.to_string()))?;
    if !meta.file_type().is_file() {
        return Err(CoverFetchError::InvalidImage);
    }
    if meta.len() > MAX_COVER_BYTES as u64 {
        return Err(CoverFetchError::TooLarge);
    }
    let bytes = fs::read(source_path).map_err(|e| CoverFetchError::Io(e.to_string()))?;
    save_permanent_cover_bytes(data_dir, game_id, &bytes, "scanner")
}

/// Copia la portada guardada con un identificador anterior del mismo juego, con su procedencia.
/// La anterior se queda donde estaba.
pub fn adopt_permanent_cover(data_dir: &Path, old_id: &str, game_id: &str) -> Option<PathBuf> {
    let old = find_permanent_cover(data_dir, old_id)?;
    let bytes = crate::store_paths::read_limited(&old, MAX_COVER_BYTES as u64)?;
    // Sin procedencia conocida se trata como elegida por el usuario: nada la reemplaza.
    let meta = fs::read_to_string(old.with_file_name(SOURCE_META_FILE))
        .unwrap_or_else(|_| "user".to_owned());
    save_permanent_cover_bytes(data_dir, game_id, &bytes, &meta).ok()
}

fn should_refresh_store_cover(data_dir: &Path, game_id: &str, req: &CoverFetchRequest) -> bool {
    let meta_path = permanent_cover_dir(data_dir, game_id).join(SOURCE_META_FILE);
    let recorded = fs::read_to_string(meta_path).ok();
    let Some(recorded) = recorded else {
        return false;
    };
    let recorded = recorded.trim();
    if recorded == "user" {
        return false;
    }
    let Some(recorded_url) = recorded.strip_prefix("store:") else {
        return false;
    };
    match req.manifest_cover_url.as_deref().map(str::trim) {
        Some(new_url) if is_valid_https_cover_url(new_url) => new_url != recorded_url,
        _ => false,
    }
}

/// Descarga (una sola vez) la portada oficial de un juego y la guarda de forma permanente en
/// `<datos>/portadas/<game_id>/cover.<ext>` (sin caducidad).
/// Los marcadores negativos `.miss` se guardan en `cache_dir` (borrable).
pub fn fetch_cover_with_fetcher(
    data_dir: &Path,
    cache_dir: &Path,
    game_id: &str,
    req: &CoverFetchRequest,
    config: &CoverFetchConfig,
    now: SystemTime,
    fetcher: &dyn CoverFetcher,
) -> CoverFetchOutcome {
    let existing = find_permanent_cover(data_dir, game_id);
    if let Some(ref existing_path) = existing {
        if !should_refresh_store_cover(data_dir, game_id, req) || !config.enabled {
            return CoverFetchOutcome::Cached(existing_path.clone());
        }
    }

    if !config.enabled {
        return CoverFetchOutcome::SkippedDisabled;
    }

    let miss_path = miss_marker_path(cache_dir, req.source, &req.store_id);
    if existing.is_none() && is_miss_active(&miss_path, now, config.miss_ttl) {
        return CoverFetchOutcome::NegativeCached;
    }

    let urls = candidate_urls(req);
    if urls.is_empty() {
        return match existing {
            Some(path) => CoverFetchOutcome::Cached(path),
            None => CoverFetchOutcome::SkippedNoOfficialSource,
        };
    }

    let mut all_not_found = true;

    for url in &urls {
        let mut attempt: u8 = 0;
        loop {
            match fetcher.fetch(url) {
                FetchResponse::Ok(bytes) => {
                    let meta = format!("store:{url}");
                    if let Ok(saved) = save_permanent_cover_bytes(data_dir, game_id, &bytes, &meta)
                    {
                        let _ = fs::remove_file(&miss_path);
                        return CoverFetchOutcome::Downloaded(saved);
                    }
                    all_not_found = false;
                    break;
                }
                FetchResponse::NotFound => {
                    break;
                }
                FetchResponse::TooLarge => {
                    all_not_found = false;
                    break;
                }
                FetchResponse::TransientError(_) => {
                    all_not_found = false;
                    if attempt >= config.max_retries {
                        break;
                    }
                    let shift = u32::from(attempt).min(6);
                    let delay = config.backoff_base.saturating_mul(1u32 << shift);
                    if !delay.is_zero() {
                        thread::sleep(delay);
                    }
                    attempt = attempt.saturating_add(1);
                }
            }
        }
    }

    if let Some(existing_path) = existing {
        return CoverFetchOutcome::Cached(existing_path);
    }

    if all_not_found {
        let _ = write_miss_marker(&miss_path, now);
        return CoverFetchOutcome::NegativeCached;
    }

    CoverFetchOutcome::FailedTransient
}

/// Ejecuta un lote de descargas de portadas limitando la concurrencia a `MAX_CONCURRENT_DOWNLOADS` (2).
/// Las portadas permanentes existentes en `data_dir/portadas/<game_id>/cover.<ext>` se devuelven sin red
/// aunque las descargas desde la tienda estén desactivadas.
pub fn fetch_covers_batch<F, Cb>(
    data_dir: &Path,
    cache_dir: &Path,
    requests: Vec<(String, CoverFetchRequest)>,
    config: CoverFetchConfig,
    fetcher: Arc<F>,
    on_ready: Cb,
) where
    F: CoverFetcher + 'static,
    Cb: Fn(String, PathBuf) + Send + Sync + 'static,
{
    if requests.is_empty() {
        return;
    }

    let worker_count = MAX_CONCURRENT_DOWNLOADS.min(requests.len()).max(1);
    let queue = Arc::new(Mutex::new(requests.into_iter()));
    let on_ready = Arc::new(on_ready);
    let data_dir = data_dir.to_path_buf();
    let cache_dir = cache_dir.to_path_buf();

    let mut handles = Vec::with_capacity(worker_count);
    for idx in 0..worker_count {
        let queue = Arc::clone(&queue);
        let fetcher = Arc::clone(&fetcher);
        let on_ready = Arc::clone(&on_ready);
        let data_dir = data_dir.clone();
        let cache_dir = cache_dir.clone();
        let config = config.clone();

        if let Ok(handle) = thread::Builder::new()
            .name(format!("tessel-cover-worker-{idx}"))
            .spawn(move || loop {
                let next = {
                    let Ok(mut guard) = queue.lock() else {
                        break;
                    };
                    guard.next()
                };
                let Some((game_id, req)) = next else {
                    break;
                };
                let outcome = fetch_cover_with_fetcher(
                    &data_dir,
                    &cache_dir,
                    &game_id,
                    &req,
                    &config,
                    SystemTime::now(),
                    fetcher.as_ref(),
                );
                if let CoverFetchOutcome::Cached(path) | CoverFetchOutcome::Downloaded(path) =
                    outcome
                {
                    on_ready(game_id, path);
                }
            })
        {
            handles.push(handle);
        }
    }

    for handle in handles {
        let _ = handle.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct FakeFetcher {
        responses: Mutex<HashMap<String, Vec<FetchResponse>>>,
        calls: Mutex<Vec<String>>,
        in_flight: AtomicUsize,
        peak_in_flight: AtomicUsize,
        delay: Duration,
    }

    impl FakeFetcher {
        fn new(responses: HashMap<String, Vec<FetchResponse>>) -> Self {
            Self {
                responses: Mutex::new(responses),
                calls: Mutex::new(Vec::new()),
                in_flight: AtomicUsize::new(0),
                peak_in_flight: AtomicUsize::new(0),
                delay: Duration::ZERO,
            }
        }

        fn with_delay(mut self, delay: Duration) -> Self {
            self.delay = delay;
            self
        }

        fn call_log(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl CoverFetcher for FakeFetcher {
        fn fetch(&self, url: &str) -> FetchResponse {
            let active = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            self.peak_in_flight.fetch_max(active, Ordering::SeqCst);
            if !self.delay.is_zero() {
                thread::sleep(self.delay);
            }
            self.calls.lock().unwrap().push(url.to_owned());
            let mut map = self.responses.lock().unwrap();
            let resp = map
                .get_mut(url)
                .and_then(|list| {
                    if list.len() > 1 {
                        Some(list.remove(0))
                    } else {
                        list.first().cloned()
                    }
                })
                .unwrap_or(FetchResponse::NotFound);
            self.in_flight.fetch_sub(1, Ordering::SeqCst);
            resp
        }
    }

    fn temp_cache_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "tessel-cover-fetch-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn valid_png_bytes(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([40, 120, 210, 255]));
        let mut cursor = Cursor::new(Vec::new());
        img.write_to(&mut cursor, ImageFormat::Png).unwrap();
        cursor.into_inner()
    }

    fn valid_jpg_bytes(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb([190, 90, 40]));
        let mut cursor = Cursor::new(Vec::new());
        img.write_to(&mut cursor, ImageFormat::Jpeg).unwrap();
        cursor.into_inner()
    }

    #[test]
    fn cache_keys_are_sanitized_and_never_traverse_paths() {
        assert_eq!(cover_cache_key(GameSource::Steam, "620"), "steam-620");
        assert_eq!(cover_cache_key(GameSource::Steam, "steam-620"), "steam-620");
        assert_eq!(
            cover_cache_key(GameSource::EpicGames, "../Mi Juego/..\\evil"),
            "epic-mi_juego____evil"
        );
        assert_eq!(cover_cache_key(GameSource::GogGalaxy, ""), "gog-game");
        assert_eq!(
            cover_cache_key(GameSource::BattleNet, "StarCraft II"),
            "battlenet-starcraft_ii"
        );

        let path = cover_file_path(Path::new("datos"), GameSource::Steam, "../620");
        assert!(path.ends_with(
            Path::new("portadas")
                .join("steam-620")
                .join("cover.jpg")
        ));

        let perm = permanent_cover_path(Path::new("datos"), "../portal-2", "png");
        assert!(perm.ends_with(
            Path::new("portadas")
                .join("portal-2")
                .join("cover.png")
        ));
    }

    #[test]
    fn selects_official_urls_per_store_only() {
        let steam = CoverFetchRequest {
            source: GameSource::Steam,
            store_id: "620".into(),
            steam_app_id: Some(620),
            manifest_cover_url: None,
        };
        let urls = candidate_urls(&steam);
        assert_eq!(urls.len(), 6);
        assert_eq!(
            urls[0],
            "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/620/library_600x900_2x.jpg"
        );
        assert_eq!(
            urls[1],
            "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/620/library_600x900.jpg"
        );
        assert_eq!(
            urls[2],
            "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/620/header.jpg"
        );
        assert!(urls[3].starts_with("https://cdn.cloudflare.steamstatic.com/"));

        // Epic / GOG / Battle.net sin URL de manifiesto -> sin descarga
        for src in [
            GameSource::EpicGames,
            GameSource::GogGalaxy,
            GameSource::BattleNet,
        ] {
            let no_url = CoverFetchRequest {
                source: src,
                store_id: "sample".into(),
                steam_app_id: None,
                manifest_cover_url: None,
            };
            assert!(candidate_urls(&no_url).is_empty());

            // HTTP (no HTTPS) o localhost rechazados
            let bad_http = CoverFetchRequest {
                source: src,
                store_id: "sample".into(),
                steam_app_id: None,
                manifest_cover_url: Some("http://images.gog.com/cover.jpg".into()),
            };
            assert!(candidate_urls(&bad_http).is_empty());

            let bad_local = CoverFetchRequest {
                source: src,
                store_id: "sample".into(),
                steam_app_id: None,
                manifest_cover_url: Some("https://127.0.0.1/cover.jpg".into()),
            };
            assert!(candidate_urls(&bad_local).is_empty());

            // HTTPS oficial del manifiesto -> aceptado
            let ok = CoverFetchRequest {
                source: src,
                store_id: "sample".into(),
                steam_app_id: None,
                manifest_cover_url: Some("https://cdn1.epicgames.com/art/cover.jpg".into()),
            };
            assert_eq!(
                candidate_urls(&ok),
                vec!["https://cdn1.epicgames.com/art/cover.jpg"]
            );
        }

        // Local siempre vacío
        let local = CoverFetchRequest {
            source: GameSource::LocalCustom,
            store_id: "local-1".into(),
            steam_app_id: None,
            manifest_cover_url: Some("https://example.com/a.jpg".into()),
        };
        assert!(candidate_urls(&local).is_empty());
    }

    #[test]
    fn a_configured_proxy_is_never_used_for_covers() {
        const CHILD: &str = "TESSEL_TEST_COVER_PROXY_CHILD";
        // Con más de 63 letras seguidas el nombre no existe: la prueba no sale a internet.
        let url = format!("https://{}.epicgames.com/a.jpg", "a".repeat(64));
        assert!(is_valid_https_cover_url(&url));
        if std::env::var_os(CHILD).is_some() {
            let response = ReqwestCoverFetcher::new().unwrap().fetch(&url);
            assert!(matches!(response, FetchResponse::TransientError(_)), "{response:?}");
            return;
        }

        // El proxy se configura con variables de entorno, así que se prueba en otro proceso.
        let proxy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        proxy.set_nonblocking(true).unwrap();
        let address = format!("http://{}", proxy.local_addr().unwrap());
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child
            .args(["--exact", "cover_fetch::tests::a_configured_proxy_is_never_used_for_covers"])
            .env(CHILD, "1");
        for name in ["NO_PROXY", "no_proxy"] {
            child.env_remove(name);
        }
        for name in ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"] {
            child.env(name, &address);
        }
        let output = child.output().unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success() && text.contains("1 passed"), "{text}");
        let connection = proxy.accept();
        assert!(
            matches!(&connection, Err(err) if err.kind() == std::io::ErrorKind::WouldBlock),
            "{connection:?}"
        );
    }

    #[test]
    fn validates_image_size_and_format_with_limits() {
        let ok_png = valid_png_bytes(64, 96);
        assert!(validate_cover_image(&ok_png).is_ok());

        // Rechaza HTML o basura no-imagen
        assert_eq!(
            validate_cover_image(b"<html><body>404</body></html>").unwrap_err(),
            CoverFetchError::InvalidImage
        );
        assert_eq!(
            validate_cover_image(b"").unwrap_err(),
            CoverFetchError::InvalidImage
        );

        // Rechaza archivos > 8 MB
        let oversized = vec![0xFFu8; MAX_COVER_BYTES + 1];
        assert_eq!(
            validate_cover_image(&oversized).unwrap_err(),
            CoverFetchError::TooLarge
        );
    }

    #[test]
    fn miss_marker_prevents_refetch_for_seven_days_and_expires_after() {
        let root = temp_cache_dir("miss");
        let data_dir = root.join("datos");
        let cache_dir = root.join("cache");
        let req = CoverFetchRequest {
            source: GameSource::Steam,
            store_id: "999999".into(),
            steam_app_id: Some(999999),
            manifest_cover_url: None,
        };
        let cfg = CoverFetchConfig {
            backoff_base: Duration::ZERO,
            ..Default::default()
        };
        let fetcher = FakeFetcher::new(HashMap::new());
        let t0 = UNIX_EPOCH + Duration::from_secs(1_700_000_000);

        let first = fetch_cover_with_fetcher(&data_dir, &cache_dir, "steam-999999", &req, &cfg, t0, &fetcher);
        assert_eq!(first, CoverFetchOutcome::NegativeCached);
        let calls_after_first = fetcher.call_log().len();
        assert_eq!(calls_after_first, 6);
        assert!(miss_marker_path(&cache_dir, GameSource::Steam, "999999").is_file());

        // 6 días después: el marcador .miss sigue activo, NO debe hacer ninguna petición
        let t_six_days = t0 + Duration::from_secs(6 * 24 * 60 * 60);
        let second = fetch_cover_with_fetcher(
            &data_dir,
            &cache_dir,
            "steam-999999",
            &req,
            &cfg,
            t_six_days,
            &fetcher,
        );
        assert_eq!(second, CoverFetchOutcome::NegativeCached);
        assert_eq!(fetcher.call_log().len(), calls_after_first);

        // 7 días + 1 segundo después: expira y vuelve a consultar
        let t_expired = t0 + MISS_TTL + Duration::from_secs(1);
        let third = fetch_cover_with_fetcher(
            &data_dir,
            &cache_dir,
            "steam-999999",
            &req,
            &cfg,
            t_expired,
            &fetcher,
        );
        assert_eq!(third, CoverFetchOutcome::NegativeCached);
        assert_eq!(fetcher.call_log().len(), calls_after_first * 2);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn permanent_cover_preserves_original_format_never_expires_and_survives_cache_wipe() {
        let root = temp_cache_dir("fallback");
        let data_dir = root.join("datos");
        let cache_dir = root.join("cache");
        let req = CoverFetchRequest {
            source: GameSource::Steam,
            store_id: "620".into(),
            steam_app_id: Some(620),
            manifest_cover_url: None,
        };
        let urls = candidate_urls(&req);
        let original_png = valid_png_bytes(120, 180);
        let mut responses = HashMap::new();
        responses.insert(urls[0].clone(), vec![FetchResponse::NotFound]);
        responses.insert(
            urls[1].clone(),
            vec![
                FetchResponse::TransientError("timeout".into()),
                FetchResponse::Ok(original_png.clone()),
            ],
        );
        let fetcher = FakeFetcher::new(responses);
        let now = UNIX_EPOCH + Duration::from_secs(1_700_000_000);

        // Si el ajuste está desactivado y no existe portada permanente, no toca la red
        let disabled = CoverFetchConfig {
            enabled: false,
            backoff_base: Duration::ZERO,
            ..Default::default()
        };
        assert_eq!(
            fetch_cover_with_fetcher(&data_dir, &cache_dir, "portal-2", &req, &disabled, now, &fetcher),
            CoverFetchOutcome::SkippedDisabled
        );
        assert!(fetcher.call_log().is_empty());

        // Activado: prueba 2x (404), luego 600x900 (reintenta y guarda el PNG original en <datos>/portadas/<game_id>/cover.png)
        let enabled = CoverFetchConfig {
            enabled: true,
            backoff_base: Duration::ZERO,
            ..Default::default()
        };
        let outcome =
            fetch_cover_with_fetcher(&data_dir, &cache_dir, "portal-2", &req, &enabled, now, &fetcher);
        let saved = match outcome {
            CoverFetchOutcome::Downloaded(p) => p,
            other => panic!("expected Downloaded, got {other:?}"),
        };
        assert!(saved.is_file());
        assert_eq!(saved, permanent_cover_path(&data_dir, "portal-2", "png"));
        assert_eq!(fs::read(&saved).unwrap(), original_png);
        assert_eq!(fetcher.call_log().len(), 3);

        // Borrar toda la caché y avanzar 10 años: la portada permanente NO caduca ni vuelve a descargar
        let _ = fs::remove_dir_all(&cache_dir);
        let ten_years_later = now + Duration::from_secs(10 * 365 * 24 * 60 * 60);
        assert_eq!(
            fetch_cover_with_fetcher(
                &data_dir,
                &cache_dir,
                "portal-2",
                &req,
                &enabled,
                ten_years_later,
                &fetcher
            ),
            CoverFetchOutcome::Cached(saved.clone())
        );
        // Incluso con "Portadas desde la tienda" desactivado, usa la portada permanente ya guardada
        assert_eq!(
            fetch_cover_with_fetcher(
                &data_dir,
                &cache_dir,
                "portal-2",
                &req,
                &disabled,
                ten_years_later,
                &fetcher
            ),
            CoverFetchOutcome::Cached(saved)
        );
        assert_eq!(fetcher.call_log().len(), 3);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn user_cover_is_preserved_while_store_update_replaces_store_cover() {
        let root = temp_cache_dir("replace");
        let data_dir = root.join("datos");
        let cache_dir = root.join("cache");
        let now = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let cfg = CoverFetchConfig {
            enabled: true,
            backoff_base: Duration::ZERO,
            ..Default::default()
        };

        let url_v1 = "https://cdn1.epicgames.com/art/cover-v1.png";
        let url_v2 = "https://cdn1.epicgames.com/art/cover-v2.jpg";
        let mut responses = HashMap::new();
        responses.insert(url_v1.to_owned(), vec![FetchResponse::Ok(valid_png_bytes(80, 120))]);
        responses.insert(url_v2.to_owned(), vec![FetchResponse::Ok(valid_jpg_bytes(80, 120))]);
        let fetcher = FakeFetcher::new(responses);

        let req_v1 = CoverFetchRequest {
            source: GameSource::EpicGames,
            store_id: "epic-sample".into(),
            steam_app_id: None,
            manifest_cover_url: Some(url_v1.into()),
        };
        let first = fetch_cover_with_fetcher(&data_dir, &cache_dir, "sample", &req_v1, &cfg, now, &fetcher);
        let first_path = match first {
            CoverFetchOutcome::Downloaded(p) => p,
            other => panic!("expected Downloaded v1, got {other:?}"),
        };
        assert_eq!(first_path, permanent_cover_path(&data_dir, "sample", "png"));

        // La tienda publica una nueva URL -> reemplaza cover.png por cover.jpg y borra la antigua
        let req_v2 = CoverFetchRequest {
            manifest_cover_url: Some(url_v2.into()),
            ..req_v1.clone()
        };
        let second = fetch_cover_with_fetcher(&data_dir, &cache_dir, "sample", &req_v2, &cfg, now, &fetcher);
        let second_path = match second {
            CoverFetchOutcome::Downloaded(p) => p,
            other => panic!("expected Downloaded v2, got {other:?}"),
        };
        assert_eq!(second_path, permanent_cover_path(&data_dir, "sample", "jpg"));
        assert!(!first_path.exists());

        // El usuario importa su propia portada -> nunca debe ser sobreescrita por la tienda
        let custom_src = root.join("custom.png");
        let custom_bytes = valid_png_bytes(100, 150);
        fs::write(&custom_src, &custom_bytes).unwrap();
        let imported = import_permanent_cover(&data_dir, "sample", &custom_src).unwrap();
        assert_eq!(imported, permanent_cover_path(&data_dir, "sample", "png"));
        assert!(!second_path.exists());

        let calls_before = fetcher.call_log().len();
        let after_user = fetch_cover_with_fetcher(&data_dir, &cache_dir, "sample", &req_v1, &cfg, now, &fetcher);
        assert_eq!(after_user, CoverFetchOutcome::Cached(imported));
        assert_eq!(fetcher.call_log().len(), calls_before);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn batch_enforces_max_two_concurrent_downloads() {
        let root = temp_cache_dir("batch");
        let data_dir = root.join("datos");
        let cache_dir = root.join("cache");
        let mut responses = HashMap::new();
        let mut reqs = Vec::new();
        for id in 100..106u32 {
            let req = CoverFetchRequest {
                source: GameSource::Steam,
                store_id: id.to_string(),
                steam_app_id: Some(id),
                manifest_cover_url: None,
            };
            let first_url = candidate_urls(&req)[0].clone();
            responses.insert(first_url, vec![FetchResponse::Ok(valid_png_bytes(60, 90))]);
            reqs.push((format!("steam-{id}"), req));
        }

        let fetcher = Arc::new(FakeFetcher::new(responses).with_delay(Duration::from_millis(15)));
        let ready = Arc::new(Mutex::new(Vec::new()));
        let ready_cb = Arc::clone(&ready);
        let cfg = CoverFetchConfig {
            backoff_base: Duration::ZERO,
            ..Default::default()
        };

        fetch_covers_batch(
            &data_dir,
            &cache_dir,
            reqs,
            cfg,
            Arc::clone(&fetcher),
            move |gid, path| {
                ready_cb.lock().unwrap().push((gid, path));
            },
        );

        assert_eq!(ready.lock().unwrap().len(), 6);
        assert!(fetcher.peak_in_flight.load(Ordering::SeqCst) <= MAX_CONCURRENT_DOWNLOADS);

        let _ = fs::remove_dir_all(&root);
    }
}
