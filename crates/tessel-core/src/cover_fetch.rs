#![forbid(unsafe_code)]

use std::{
    collections::{HashMap, VecDeque},
    fs,
    io::{self, Cursor},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use image::{DynamicImage, ImageFormat, ImageReader, Limits};
use sha2::{Digest, Sha256};
use url::{Host, Url};

use crate::cover_hosts::{PublicResolver, redirect_policy, store_of_host};
use crate::cover_search::{Unreachable, is_search_url, steam_app, steam_covers};
use crate::safe_store::lock_file;
use crate::scanners::GameSource;
use crate::store_paths::read_limited;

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
    /// Nombre con el que buscar la portada en Steam si la tienda del juego no da ninguna.
    pub title: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CoverFetchConfig {
    pub enabled: bool,
    /// El ajuste vivo del usuario. Se mira antes de cada petición y de cada reintento.
    pub live: Option<Arc<AtomicBool>>,
    pub max_retries: u8,
    pub backoff_base: Duration,
    pub miss_ttl: Duration,
}

impl Default for CoverFetchConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            live: None,
            max_retries: 2,
            backoff_base: Duration::from_millis(250),
            miss_ttl: MISS_TTL,
        }
    }
}

impl CoverFetchConfig {
    fn allows_network(&self) -> bool {
        self.enabled && self.live.as_ref().is_none_or(|live| live.load(Ordering::Relaxed))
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

impl From<io::Error> for CoverFetchError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

pub trait CoverFetcher: Send + Sync {
    fn fetch(&self, url: &str) -> FetchResponse;

    /// Pregunta al catálogo de Steam. Sin catálogo no se encuentra nada.
    fn search(&self, _url: &str) -> FetchResponse {
        FetchResponse::NotFound
    }
}

pub struct ReqwestCoverFetcher {
    runtime: tokio::runtime::Runtime,
    client: reqwest::Client,
    live: Arc<AtomicBool>,
}

impl ReqwestCoverFetcher {
    pub fn new() -> anyhow::Result<Self> {
        Self::with_live(Arc::new(AtomicBool::new(true)))
    }

    /// `live` es el ajuste vivo del usuario, el mismo de `CoverFetchConfig`: si se apaga a mitad
    /// de una petición, no se sigue ninguna redirección ni se lee el resto.
    pub fn with_live(live: Arc<AtomicBool>) -> anyhow::Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(MAX_CONCURRENT_DOWNLOADS)
            .thread_name("tessel-cover-net")
            .enable_all()
            .build()?;

        let client = reqwest::Client::builder()
            .use_rustls_tls()
            .https_only(true)
            .redirect(redirect_policy(Arc::clone(&live)))
            // Un proxy resolvería el nombre por su cuenta y se saltaría `PublicResolver`.
            .no_proxy()
            .dns_resolver(PublicResolver)
            .timeout(FETCH_TIMEOUT)
            .user_agent(USER_AGENT)
            .build()?;

        Ok(Self {
            runtime,
            client,
            live,
        })
    }
}

impl CoverFetcher for ReqwestCoverFetcher {
    fn fetch(&self, url: &str) -> FetchResponse {
        if !is_valid_https_cover_url(url) {
            return FetchResponse::TransientError("invalid cover URL".to_owned());
        }
        self.get(url)
    }

    fn search(&self, url: &str) -> FetchResponse {
        if !is_search_url(url) {
            return FetchResponse::TransientError("invalid search URL".to_owned());
        }
        self.get(url)
    }
}

impl ReqwestCoverFetcher {
    fn get(&self, url: &str) -> FetchResponse {
        let client = self.client.clone();
        let url_owned = url.to_owned();

        self.runtime.block_on(async move {
            let mut response = match while_live(&self.live, client.get(&url_owned).send()).await {
                Some(Ok(resp)) => resp,
                Some(Err(err)) => return FetchResponse::TransientError(err.to_string()),
                None => return turned_off(),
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

            read_chunks(&self.live, async || response.chunk().await).await
        })
    }
}

/// Cada cuánto se mira, durante una espera, si las portadas siguen permitidas.
const LIVE_CHECK: Duration = Duration::from_millis(100);

fn turned_off() -> FetchResponse {
    FetchResponse::TransientError("covers turned off".to_owned())
}

/// Espera a `wait` mientras se permitan las portadas. `None` si se apagan: la espera se abandona.
async fn while_live<T>(live: &AtomicBool, wait: impl Future<Output = T>) -> Option<T> {
    let mut wait = std::pin::pin!(wait);
    loop {
        if !live.load(Ordering::Relaxed) {
            return None;
        }
        if let Ok(done) = tokio::time::timeout(LIVE_CHECK, wait.as_mut()).await {
            return Some(done);
        }
    }
}

/// Junta los fragmentos de una portada. Antes de pedir cada uno, y mientras llega, mira si todavía se
/// permite.
async fn read_chunks<C: AsRef<[u8]>, E: std::fmt::Display>(
    live: &AtomicBool,
    mut next: impl AsyncFnMut() -> Result<Option<C>, E>,
) -> FetchResponse {
    let mut buf = Vec::new();
    loop {
        let Some(chunk) = while_live(live, next()).await else {
            return turned_off();
        };
        match chunk {
            Ok(Some(chunk)) => {
                let chunk = chunk.as_ref();
                if buf.len().saturating_add(chunk.len()) > MAX_COVER_BYTES {
                    return FetchResponse::TooLarge;
                }
                buf.extend_from_slice(chunk);
            }
            Ok(None) => return FetchResponse::Ok(buf),
            Err(err) => return FetchResponse::TransientError(err.to_string()),
        }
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

/// Nombre de carpeta de un identificador. Si al limpiarlo se pierde algo, lleva una huella del
/// original: `上海` y `北京` se limpian igual y no pueden compartir carpeta.
pub fn cover_folder_name(id: &str) -> String {
    let clean = sanitize_cover_id(id);
    if clean == id {
        return clean;
    }
    let hash = Sha256::digest(id.as_bytes());
    let hash: String = hash[..8].iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{clean}-{hash}")
}

/// Clave determinista `<tienda>-<id>` sin traversal ni duplicación de prefijo de tienda.
pub fn cover_cache_key(source: GameSource, id: &str) -> String {
    let slug = store_slug(source);
    let own = id.strip_prefix(slug).and_then(|rest| rest.strip_prefix('-')).unwrap_or(id);
    format!("{slug}-{}", cover_folder_name(own))
}

pub const PERMANENT_COVERS_DIR: &str = "portadas";
const COVER_EXTENSIONS: [&str; 4] = ["jpg", "png", "webp", "jpeg"];
const SOURCE_META_FILE: &str = "source.meta";
/// Lleva una palabra o una dirección.
const MAX_SOURCE_META_BYTES: u64 = 64 * 1024;
/// Con punto delante no puede ser la carpeta de ningún juego.
const LOCKS_DIR: &str = ".bloqueos";
/// Guardar una portada dura mucho menos; pasado esto, la otra ventana está colgada.
const LOCK_WAIT: Duration = Duration::from_secs(10);

/// Carpeta permanente por juego en `<datos>/portadas/<game_id>/`.
pub fn permanent_cover_dir(data_dir: &Path, game_id: &str) -> PathBuf {
    data_dir.join(PERMANENT_COVERS_DIR).join(cover_folder_name(game_id))
}

/// Carpeta que usaban las versiones anteriores, sin huella: varios juegos podían compartirla.
pub fn legacy_cover_dir(data_dir: &Path, game_id: &str) -> PathBuf {
    data_dir.join(PERMANENT_COVERS_DIR).join(sanitize_cover_id(game_id))
}

/// Un solo cambio a la vez en la portada de cada juego, también entre dos ventanas del programa.
/// `change` recibe un error si no se pudo bloquear a las demás ventanas: entonces no debe guardar.
/// Tampoco puede llamar a otra función que guarde portadas de ese juego.
pub fn with_cover_lock<R>(
    data_dir: &Path,
    game_id: &str,
    change: impl FnOnce(io::Result<()>) -> R,
) -> R {
    static LOCKS: Mutex<Option<HashMap<PathBuf, Arc<Mutex<()>>>>> = Mutex::new(None);
    let lock = {
        let mut locks = LOCKS.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = permanent_cover_dir(data_dir, game_id);
        Arc::clone(locks.get_or_insert_default().entry(dir).or_default())
    };
    let _held = lock.lock().unwrap_or_else(PoisonError::into_inner);
    let shared = cover_lock_path(data_dir, game_id);
    match reject_link(shared.parent().unwrap_or(data_dir)).and_then(|()| lock_file(&shared, LOCK_WAIT)) {
        Ok(_shared) => change(Ok(())),
        Err(error) => change(Err(error)),
    }
}

fn cover_lock_path(data_dir: &Path, game_id: &str) -> PathBuf {
    let name = format!("{}.lock", cover_folder_name(game_id));
    data_dir.join(PERMANENT_COVERS_DIR).join(LOCKS_DIR).join(name)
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
    find_cover_in(&permanent_cover_dir(data_dir, game_id))
}

fn find_cover_in(dir: &Path) -> Option<PathBuf> {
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

/// Tienda dueña de una dirección HTTPS estricta, sin credenciales ni puerto propio.
fn store_of_cover_url(raw: &str) -> Option<GameSource> {
    let parsed = Url::parse(raw.trim()).ok()?;
    let strict = parsed.scheme() == "https"
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed.port().is_none();
    match parsed.host()? {
        // Una IP, también entre corchetes, nunca es una tienda.
        Host::Domain(host) if strict => store_of_host(host),
        _ => None,
    }
}

/// Valida que la URL sea HTTPS estricta y de una tienda conocida.
pub fn is_valid_https_cover_url(raw: &str) -> bool {
    store_of_cover_url(raw).is_some()
}

/// Lo mismo, pero de esa tienda en concreto: un manifiesto no puede mandar a los servidores de otra.
pub fn is_store_cover_url(source: GameSource, raw: &str) -> bool {
    store_of_cover_url(raw) == Some(source)
}

/// Selecciona únicamente URLs oficiales según la tienda:
/// - Steam: CDN público oficial en prioridad `library_600x900_2x.jpg` → `library_600x900.jpg` → `header.jpg`.
/// - Epic / GOG / Battle.net: solo si el escáner trae URL del manifiesto local.
/// - Local: ninguna; su portada se busca por nombre en [`crate::cover_search`].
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
                Some(url) if is_store_cover_url(req.source, url) => vec![url.trim().to_owned()],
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
    write_exclusive(miss_path, ts.to_string().as_bytes())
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

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

fn reject_link(path: &Path) -> io::Result<()> {
    if is_link(path) {
        return Err(io::Error::other(format!("{} is a link", path.display())));
    }
    Ok(())
}

/// Crea un archivo nuevo en `path`. Un resto anterior se quita y, si es un enlace, se quita el
/// enlace y no aquello a lo que apunta. Si alguien pone otro justo después, falla sin seguirlo.
fn create_exclusive(path: &Path) -> io::Result<fs::File> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => fs::OpenOptions::new().write(true).create_new(true).open(path),
    }
}

/// Crea `path` con lo que haya en `from`. Si se corta a la mitad quita lo que creó, y solo eso.
fn write_exclusive(path: &Path, mut from: impl io::Read) -> io::Result<()> {
    let mut file = create_exclusive(path)?;
    let written = io::copy(&mut from, &mut file);
    drop(file);
    if written.is_err() {
        let _ = fs::remove_file(path);
    }
    written.map(|_| ())
}

/// Guarda aparte lo que hay en `path` y recuerda dónde quedó, para poder devolverlo a su sitio.
fn set_aside(
    path: PathBuf,
    keep: bool,
    moved: &mut Vec<(PathBuf, PathBuf)>,
) -> std::io::Result<()> {
    reject_link(&path)?;
    if path.is_file() {
        let mut aside = path.clone().into_os_string();
        aside.push(".bak");
        let aside = PathBuf::from(aside);
        if keep {
            write_exclusive(&aside, fs::File::open(&path)?)?;
        } else {
            fs::rename(&path, &aside)?;
        }
        moved.push((path, aside));
    }
    Ok(())
}

/// Guarda juntas la imagen y su procedencia: si algo falla queda la portada anterior con la suya.
/// Se llama con el bloqueo del juego.
fn save_permanent_cover_bytes(
    data_dir: &Path,
    game_id: &str,
    bytes: &[u8],
    source_meta: &str,
) -> Result<PathBuf, CoverFetchError> {
    let (format, _decoded) = validate_cover_image_with_format(bytes)?;
    let ext = extension_for_format(format).ok_or(CoverFetchError::InvalidImage)?;
    let dir = permanent_cover_dir(data_dir, game_id);
    let dest = dir.join(format!("cover.{ext}"));
    let meta = dir.join(SOURCE_META_FILE);
    let tmp = dir.join(format!("cover.{ext}.tmp"));
    let meta_tmp = dir.join(format!("{SOURCE_META_FILE}.tmp"));

    // Si la carpeta del juego es un enlace, todo se escribiría o se borraría en otra parte.
    reject_link(&dir)?;
    fs::create_dir_all(&dir)?;

    let mut moved = Vec::new();
    // Lo que creó este guardado: si falla se quita, y nada más.
    let mut created = Vec::new();
    let saved: std::io::Result<()> = (|| {
        write_exclusive(&tmp, bytes)?;
        created.push(&tmp);
        write_exclusive(&meta_tmp, source_meta.as_bytes())?;
        created.push(&meta_tmp);
        // La procedencia sale primera y vuelve última, y siempre hay alguna imagen: si el
        // programa se corta a la mitad, queda una portada sin dueño conocido y ninguna descarga
        // la reemplaza.
        set_aside(meta.clone(), false, &mut moved)?;
        set_aside(dest.clone(), true, &mut moved)?;
        fs::rename(&tmp, &dest)?;
        created.push(&dest);
        for other in COVER_EXTENSIONS.into_iter().filter(|other| *other != ext) {
            set_aside(dir.join(format!("cover.{other}")), false, &mut moved)?;
        }
        fs::rename(&meta_tmp, &meta)
    })();
    match saved {
        Ok(()) => {
            for (_, aside) in moved {
                let _ = fs::remove_file(aside);
            }
            Ok(dest)
        }
        Err(error) => {
            for path in created {
                let _ = fs::remove_file(path);
            }
            // Primero las imágenes: la procedencia, que se apartó primero, vuelve al final.
            for (path, aside) in moved.into_iter().rev() {
                let _ = fs::rename(aside, path);
            }
            Err(CoverFetchError::Io(error.to_string()))
        }
    }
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
    replace_permanent_cover_bytes(data_dir, game_id, &bytes)
}

/// Reemplaza la portada permanente con bytes ya leídos (acción explícita del usuario).
pub fn replace_permanent_cover_bytes(
    data_dir: &Path,
    game_id: &str,
    bytes: &[u8],
) -> Result<PathBuf, CoverFetchError> {
    with_cover_lock(data_dir, game_id, |held| {
        held?;
        save_permanent_cover_bytes(data_dir, game_id, bytes, "user")
    })
}

/// Importa una portada descubierta localmente por el escáner una sola vez si el juego aún no tiene
/// portada permanente en `<datos>/portadas/<game_id>/cover.<ext>`.
/// Un error `Io` significa que la imagen sirve y lo que falló fue guardarla.
pub fn import_scanner_cover_if_missing(
    data_dir: &Path,
    game_id: &str,
    source_path: &Path,
) -> Result<PathBuf, CoverFetchError> {
    if let Some(existing) = find_permanent_cover(data_dir, game_id) {
        return Ok(existing);
    }
    // Una que no se puede leer no sirve más que una dañada.
    let bytes = read_limited(source_path, MAX_COVER_BYTES as u64).ok_or(CoverFetchError::InvalidImage)?;
    save_if_missing(data_dir, game_id, &bytes, "scanner").map_err(|error| {
        // Pudo fallar antes de mirar la imagen, por ejemplo al esperar a otra ventana.
        match validate_cover_image(&bytes) {
            Ok(_) => error,
            Err(invalid) => invalid,
        }
    })
}

/// Si mientras tanto llegó otra portada, se queda esa.
fn save_if_missing(
    data_dir: &Path,
    game_id: &str,
    bytes: &[u8],
    source_meta: &str,
) -> Result<PathBuf, CoverFetchError> {
    with_cover_lock(data_dir, game_id, |held| match find_permanent_cover(data_dir, game_id) {
        Some(existing) => Ok(existing),
        None => {
            held?;
            save_permanent_cover_bytes(data_dir, game_id, bytes, source_meta)
        }
    })
}

/// Imagen y procedencia guardadas en la carpeta sin huella de un identificador anterior.
fn legacy_cover(data_dir: &Path, old_id: &str) -> Option<(Vec<u8>, String)> {
    let old = find_cover_in(&legacy_cover_dir(data_dir, old_id))?;
    let bytes = read_limited(&old, MAX_COVER_BYTES as u64)?;
    let meta = old.with_file_name(SOURCE_META_FILE);
    // Sin procedencia conocida se trata como elegida por el usuario: nada la reemplaza. Si la hay
    // y no se puede leer ahora, no se adopta: el próximo escaneo lo intenta otra vez.
    let meta = match fs::symlink_metadata(&meta) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        _ => Some(read_limited(&meta, MAX_SOURCE_META_BYTES)?),
    };
    let meta = meta.and_then(|raw| String::from_utf8(raw).ok()).unwrap_or_else(|| "user".to_owned());
    Some((bytes, meta))
}

/// Copia la portada guardada en la carpeta sin huella de un identificador anterior del mismo
/// juego, con su procedencia. La anterior se queda donde estaba.
pub fn adopt_permanent_cover(data_dir: &Path, old_id: &str, game_id: &str) -> Option<PathBuf> {
    let (bytes, meta) = legacy_cover(data_dir, old_id)?;
    save_if_missing(data_dir, game_id, &bytes, &meta).ok()
}

/// Termina una adopción que se cortó con la imagen ya en su sitio y sin su procedencia. No toca
/// nada si la imagen no es la de la carpeta anterior.
pub fn finish_cover_adoption(data_dir: &Path, old_id: &str, game_id: &str) {
    let dir = permanent_cover_dir(data_dir, game_id);
    let missing = |name: &str| {
        fs::symlink_metadata(dir.join(name)).is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
    };
    if !missing(SOURCE_META_FILE) || dir == legacy_cover_dir(data_dir, old_id) {
        return;
    }
    let Some((bytes, meta)) = legacy_cover(data_dir, old_id) else { return };
    with_cover_lock(data_dir, game_id, |held| {
        // Con el bloqueo: antes, otra ventana podía estar guardándola todavía.
        if held.is_err() || !missing(SOURCE_META_FILE) || reject_link(&dir).is_err() {
            return;
        }
        // Lo que quedó a medias pudo ser otro cambio, como una portada del usuario.
        let tmp = dir.join(format!("{SOURCE_META_FILE}.tmp"));
        let pending = read_limited(&tmp, MAX_SOURCE_META_BYTES);
        if pending.is_some_and(|pending| pending != meta.as_bytes()) {
            return;
        }
        let current = find_cover_in(&dir).and_then(|path| read_limited(&path, MAX_COVER_BYTES as u64));
        if current.as_ref() == Some(&bytes) && write_exclusive(&tmp, meta.as_bytes()).is_ok() {
            let _ = fs::rename(&tmp, dir.join(SOURCE_META_FILE));
        }
    });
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
        Some(new_url) if is_store_cover_url(req.source, new_url) => new_url != recorded_url,
        _ => false,
    }
}

/// Lo que ofrece el catálogo de Steam cuando las direcciones conocidas no bastan: por su número si
/// el juego es de Steam, y si no, por su nombre.
fn searched_urls(
    req: &CoverFetchRequest,
    config: &CoverFetchConfig,
    fetcher: &dyn CoverFetcher,
) -> Result<Vec<String>, Unreachable> {
    let app = match (req.source, req.title.as_deref()) {
        (GameSource::Steam, _) => req.steam_app_id.filter(|&id| id > 0),
        (_, Some(title)) => steam_app(fetcher, title)?,
        (_, None) => None,
    };
    match app {
        // El usuario pudo apagar las portadas de internet entre una pregunta y la otra.
        Some(app) if config.allows_network() => steam_covers(fetcher, app),
        _ => Ok(Vec::new()),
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
        if !should_refresh_store_cover(data_dir, game_id, req) || !config.allows_network() {
            return CoverFetchOutcome::Cached(existing_path.clone());
        }
    }

    if !config.allows_network() {
        return CoverFetchOutcome::SkippedDisabled;
    }

    let miss_path = miss_marker_path(cache_dir, req.source, &req.store_id);
    if existing.is_none() && is_miss_active(&miss_path, now, config.miss_ttl) {
        return CoverFetchOutcome::NegativeCached;
    }

    let mut urls = VecDeque::from(candidate_urls(req));
    let can_search = existing.is_none() && (req.title.is_some() || req.source == GameSource::Steam);
    let mut searched = !can_search;
    if urls.is_empty() && !can_search {
        return match existing {
            Some(path) => CoverFetchOutcome::Cached(path),
            None => CoverFetchOutcome::SkippedNoOfficialSource,
        };
    }

    let mut all_not_found = true;

    loop {
        let Some(url) = urls.pop_front() else {
            if searched || !all_not_found || !config.allows_network() {
                break;
            }
            searched = true;
            match searched_urls(req, config, fetcher) {
                Ok(found) => urls.extend(found),
                Err(Unreachable) => all_not_found = false,
            }
            continue;
        };
        let mut attempt: u8 = 0;
        loop {
            if !config.allows_network() {
                return find_permanent_cover(data_dir, game_id)
                    .map_or(CoverFetchOutcome::SkippedDisabled, CoverFetchOutcome::Cached);
            }
            match fetcher.fetch(&url) {
                FetchResponse::Ok(bytes) => {
                    let meta = format!("store:{url}");
                    // Durante la descarga el usuario pudo poner la suya: se mira otra vez.
                    let saved: Result<_, CoverFetchError> = with_cover_lock(data_dir, game_id, |held| {
                        match find_permanent_cover(data_dir, game_id) {
                            Some(current) if !should_refresh_store_cover(data_dir, game_id, req) => {
                                Ok(CoverFetchOutcome::Cached(current))
                            }
                            // O apagar las portadas de internet: entonces no se guarda.
                            current if !config.allows_network() => Ok(current
                                .map_or(CoverFetchOutcome::SkippedDisabled, CoverFetchOutcome::Cached)),
                            _ => {
                                held?;
                                save_permanent_cover_bytes(data_dir, game_id, &bytes, &meta)
                                    .map(CoverFetchOutcome::Downloaded)
                            }
                        }
                    });
                    if let Ok(outcome) = saved {
                        let _ = fs::remove_file(&miss_path);
                        return outcome;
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

    if let Some(current) = find_permanent_cover(data_dir, game_id) {
        return CoverFetchOutcome::Cached(current);
    }

    if !config.allows_network() {
        return CoverFetchOutcome::SkippedDisabled;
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
    use std::sync::atomic::AtomicUsize;

    /// Descarga bien, pero mientras tanto el usuario apaga las portadas de internet.
    struct TurnedOff(Arc<AtomicBool>);

    impl CoverFetcher for TurnedOff {
        fn fetch(&self, _: &str) -> FetchResponse {
            self.0.store(false, Ordering::Relaxed);
            let mut png = Cursor::new(Vec::new());
            image::RgbImage::new(60, 90)
                .write_to(&mut png, ImageFormat::Png)
                .unwrap();
            FetchResponse::Ok(png.into_inner())
        }
    }

    #[test]
    fn turning_covers_off_during_a_download_saves_and_shows_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let live = Arc::new(AtomicBool::new(true));
        let req = CoverFetchRequest {
            source: GameSource::Steam,
            store_id: "620".to_owned(),
            steam_app_id: Some(620),
            manifest_cover_url: None,
            title: None,
        };
        let config = CoverFetchConfig {
            live: Some(Arc::clone(&live)),
            ..Default::default()
        };
        let fetch = || {
            fetch_cover_with_fetcher(
                dir.path(),
                dir.path(),
                "g",
                &req,
                &config,
                SystemTime::now(),
                &TurnedOff(live.clone()),
            )
        };
        assert_eq!(fetch(), CoverFetchOutcome::SkippedDisabled);
        assert!(find_permanent_cover(dir.path(), "g").is_none());
    }

    #[test]
    fn turning_covers_off_stops_a_download_between_two_chunks() {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        // Tres fragmentos; en `off` se apagan las portadas justo después de entregar ese.
        let download = |off: Option<usize>| {
            let (live, mut sent) = (AtomicBool::new(true), 0);
            let result = runtime.block_on(read_chunks(&live, async || {
                sent += 1;
                if off == Some(sent) {
                    live.store(false, Ordering::Relaxed);
                }
                Ok::<_, String>((sent <= 3).then_some([7_u8; 2]))
            }));
            (result, sent)
        };
        assert_eq!(download(None), (FetchResponse::Ok(vec![7; 6]), 4));
        for off in [1, 2] {
            let (result, sent) = download(Some(off));
            assert!(matches!(result, FetchResponse::TransientError(_)), "{result:?}");
            assert_eq!(sent, off, "se pidió otro fragmento");
        }
    }

    #[test]
    fn turning_covers_off_abandons_a_wait_that_never_ends() {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let live = AtomicBool::new(true);
        let start = std::time::Instant::now();
        let result = runtime.block_on(async {
            let stop = async {
                tokio::time::sleep(Duration::from_millis(50)).await;
                live.store(false, Ordering::Relaxed);
            };
            let never = read_chunks(&live, async || std::future::pending::<Result<Option<Vec<u8>>, String>>().await);
            tokio::join!(never, stop).0
        });
        assert!(matches!(result, FetchResponse::TransientError(_)), "{result:?}");
        assert!(start.elapsed() < Duration::from_secs(5));
    }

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
            "epic-mi_juego____evil-ece4c40d9ea7e63a"
        );
        assert!(cover_cache_key(GameSource::GogGalaxy, "").starts_with("gog-game-"));
        assert!(
            cover_cache_key(GameSource::BattleNet, "StarCraft II")
                .starts_with("battlenet-starcraft_ii-")
        );

        let path = cover_file_path(Path::new("datos"), GameSource::Steam, "620");
        assert!(path.ends_with(
            Path::new("portadas")
                .join("steam-620")
                .join("cover.jpg")
        ));

        for id in ["../portal-2", "..", "a/b", r"a\b", "上海"] {
            let dir = permanent_cover_dir(Path::new("datos"), id);
            let name = dir.file_name().unwrap().to_str().unwrap();
            assert_eq!(dir, Path::new("datos").join("portadas").join(name));
            assert!(name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)), "{name}");
        }
        let perm = permanent_cover_path(Path::new("datos"), "portal-2", "png");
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
            title: None,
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
                title: None,
            };
            assert!(candidate_urls(&no_url).is_empty());

            // HTTP (no HTTPS) o localhost rechazados
            let bad_http = CoverFetchRequest {
                source: src,
                store_id: "sample".into(),
                steam_app_id: None,
                manifest_cover_url: Some("http://images.gog.com/cover.jpg".into()),
                title: None,
            };
            assert!(candidate_urls(&bad_http).is_empty());

            let bad_local = CoverFetchRequest {
                source: src,
                store_id: "sample".into(),
                steam_app_id: None,
                manifest_cover_url: Some("https://127.0.0.1/cover.jpg".into()),
                title: None,
            };
            assert!(candidate_urls(&bad_local).is_empty());

            // HTTPS del manifiesto -> solo desde los servidores de esa misma tienda
            for (owner, url) in [
                (GameSource::Steam, "https://cdn.cloudflare.steamstatic.com/cover.jpg"),
                (GameSource::EpicGames, "https://cdn1.epicgames.com/art/cover.jpg"),
                (GameSource::EpicGames, "https://cdn2.unrealengine.com/cover.jpg"),
                (GameSource::GogGalaxy, "https://images.gog.com/cover.jpg"),
                (GameSource::GogGalaxy, "https://images-1.gog-statics.com/cover.jpg"),
            ] {
                let req = CoverFetchRequest {
                    source: src,
                    store_id: "sample".into(),
                    steam_app_id: None,
                    manifest_cover_url: Some(url.into()),
                    title: None,
                };
                let expected = if owner == src { vec![url] } else { Vec::new() };
                assert_eq!(candidate_urls(&req), expected, "{src:?} {url}");
            }
        }

        // Local siempre vacío
        let local = CoverFetchRequest {
            source: GameSource::LocalCustom,
            store_id: "local-1".into(),
            steam_app_id: None,
            manifest_cover_url: Some("https://example.com/a.jpg".into()),
            title: None,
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
            title: None,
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
            title: None,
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
            title: None,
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

    /// Entrega una imagen después de hacer algo, como si pasara durante la descarga.
    struct During<F: Fn() + Send + Sync>(Mutex<Vec<FetchResponse>>, AtomicUsize, F);

    impl<F: Fn() + Send + Sync> CoverFetcher for During<F> {
        fn fetch(&self, _: &str) -> FetchResponse {
            self.1.fetch_add(1, Ordering::SeqCst);
            (self.2)();
            self.0.lock().unwrap().pop().unwrap_or(FetchResponse::NotFound)
        }
    }

    fn steam_request(id: u32) -> CoverFetchRequest {
        CoverFetchRequest {
            source: GameSource::Steam,
            store_id: id.to_string(),
            steam_app_id: Some(id),
            manifest_cover_url: None,
            title: None,
        }
    }

    fn quick() -> CoverFetchConfig {
        CoverFetchConfig { backoff_base: Duration::ZERO, ..Default::default() }
    }

    fn owner(data_dir: &Path, id: &str) -> Option<String> {
        fs::read_to_string(permanent_cover_dir(data_dir, id).join(SOURCE_META_FILE)).ok()
    }

    #[test]
    fn different_ids_never_share_a_folder() {
        // Lo que no pierde nada conserva su carpeta de siempre.
        for plain in ["fortnite", "portal-2", "steam-620", "a_b", "game"] {
            assert_eq!(cover_folder_name(plain), plain);
        }
        let ids = [
            "game", "上海", "北京", "上海2", "北京2", "2", "id:epic-Quail", "id:epic-quail", "", "_a", "a",
            "pokémon", "pokèmon",
        ];
        let names: std::collections::HashSet<_> = ids.iter().map(|id| cover_folder_name(id)).collect();
        assert_eq!(names.len(), ids.len());
        // Fija: si cambiara, se perderían las portadas ya guardadas.
        assert_eq!(cover_folder_name("上海"), "game-4906a49adc5c472b");
    }

    #[test]
    fn a_cover_and_its_owner_are_saved_together_or_not_at_all() {
        let root = temp_cache_dir("juntas");
        let custom = root.join("mia.jpg");
        fs::write(&custom, valid_jpg_bytes(40, 60)).unwrap();
        let png = valid_png_bytes(40, 60);

        // Una carpeta donde va un archivo hace fallar cada paso del guardado.
        for blocked in ["source.meta", "source.meta.tmp", "cover.jpg", "cover.jpg.tmp", "cover.png.bak"] {
            let data = root.join(blocked.replace('.', "-"));
            let dir = permanent_cover_dir(&data, "a");
            save_permanent_cover_bytes(&data, "a", &png, "store:x").unwrap();
            if blocked == "source.meta" {
                fs::remove_file(dir.join(blocked)).unwrap();
            }
            fs::create_dir_all(dir.join(blocked).join("ocupada")).unwrap();
            let failed = import_permanent_cover(&data, "a", &custom);
            assert!(matches!(failed, Err(CoverFetchError::Io(_))), "{blocked}: {failed:?}");
            assert_eq!(fs::read(dir.join("cover.png")).unwrap(), png, "{blocked}");
            if blocked != "source.meta" {
                assert_eq!(owner(&data, "a").as_deref(), Some("store:x"), "{blocked}");
            }
            assert!(!dir.join("cover.jpg").is_file(), "{blocked}");
        }

        let data = root.join("bien");
        save_permanent_cover_bytes(&data, "a", &png, "store:x").unwrap();
        let saved = import_permanent_cover(&data, "a", &custom).unwrap();
        assert_eq!(owner(&data, "a").as_deref(), Some("user"));
        assert_eq!(fs::read_dir(saved.parent().unwrap()).unwrap().count(), 2);
        let _ = fs::remove_dir_all(&root);
    }

    /// Enlace a un archivo. En Windows sin permiso para crearlo devuelve `false`.
    fn link_file(target: &Path, link: &Path) -> bool {
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(target, link);
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(target, link);
        made.is_ok()
    }

    #[test]
    fn saving_a_cover_never_writes_through_a_link() {
        let root = temp_cache_dir("enlaces");
        let (jpg, png) = (valid_jpg_bytes(40, 60), valid_png_bytes(40, 60));

        // Nombres de paso: un enlace duro o simbólico puesto ahí se quita sin tocar el otro archivo.
        for (at, name) in ["cover.png.tmp", "source.meta.tmp", "source.meta.bak", "cover.png.bak"]
            .into_iter()
            .enumerate()
        {
            for symbolic in [false, true] {
                let data = root.join(format!("paso-{at}-{symbolic}"));
                let dir = permanent_cover_dir(&data, "a");
                let other = root.join(format!("ajeno-{at}-{symbolic}"));
                fs::write(&other, b"no tocar").unwrap();
                save_permanent_cover_bytes(&data, "a", &valid_png_bytes(20, 30), "store:x").unwrap();
                if !symbolic {
                    fs::hard_link(&other, dir.join(name)).unwrap();
                } else if !link_file(&other, &dir.join(name)) {
                    continue;
                }
                save_permanent_cover_bytes(&data, "a", &png, "user").unwrap();
                assert_eq!(fs::read(&other).unwrap(), b"no tocar", "{name}");
                assert_eq!(fs::read(dir.join("cover.png")).unwrap(), png, "{name}");
                assert_eq!(owner(&data, "a").as_deref(), Some("user"), "{name}");
                assert_eq!(fs::read_dir(&dir).unwrap().count(), 2, "{name}");
            }
        }

        // Los archivos guardados: si son un enlace se avisa y no cambia nada.
        for name in ["source.meta", "cover.png", "cover.jpg"] {
            let data = root.join(format!("guardado-{name}"));
            let dir = permanent_cover_dir(&data, "a");
            let other = root.join(format!("ajeno-{name}"));
            fs::write(&other, b"no tocar").unwrap();
            save_permanent_cover_bytes(&data, "a", &jpg, "store:x").unwrap();
            let _ = fs::remove_file(dir.join(name));
            if !link_file(&other, &dir.join(name)) {
                continue;
            }
            let failed = save_permanent_cover_bytes(&data, "a", &png, "user");
            assert!(matches!(failed, Err(CoverFetchError::Io(_))), "{name}: {failed:?}");
            assert_eq!(fs::read(&other).unwrap(), b"no tocar", "{name}");
            assert!(is_link(&dir.join(name)), "{name}");
            if name != "source.meta" {
                assert_eq!(owner(&data, "a").as_deref(), Some("store:x"), "{name}");
            }
        }

        // La marca de «sin portada» tampoco escribe en otro archivo.
        let (other, miss) = (root.join("ajeno-marca"), root.join("a.miss"));
        fs::write(&other, b"no tocar").unwrap();
        fs::hard_link(&other, &miss).unwrap();
        write_miss_marker(&miss, SystemTime::now()).unwrap();
        assert_eq!(fs::read(&other).unwrap(), b"no tocar");
        assert!(is_miss_active(&miss, SystemTime::now(), MISS_TTL));
        let _ = fs::remove_dir_all(&root);
    }

    /// Enlace a una carpeta. En Windows, una unión: no pide permisos especiales.
    fn link_dir(target: &Path, link: &Path) {
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        #[cfg(windows)]
        assert!(
            std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .args([link, target])
                .output()
                .unwrap()
                .status
                .success()
        );
    }

    #[test]
    fn a_failed_save_removes_only_what_it_created() {
        let root = temp_cache_dir("limpieza");
        let names = ["cover.png.tmp", "source.meta.tmp", "cover.png.bak", "source.meta.bak"];

        // La carpeta del juego lleva a otra: lo que haya allí con esos nombres no es nuestro.
        let (data, elsewhere) = (root.join("datos"), root.join("otra"));
        fs::create_dir_all(&elsewhere).unwrap();
        for name in names {
            fs::write(elsewhere.join(name), b"no tocar").unwrap();
        }
        link_dir(&elsewhere, &permanent_cover_dir(&data, "a"));
        let failed = replace_permanent_cover_bytes(&data, "a", &valid_png_bytes(40, 60));
        assert!(matches!(failed, Err(CoverFetchError::Io(_))), "{failed:?}");
        for name in names {
            assert_eq!(fs::read(elsewhere.join(name)).unwrap(), b"no tocar", "{name}");
        }

        // Falla en el primer paso: un resto que no llegó a reemplazar sigue ahí.
        let dir = permanent_cover_dir(&data, "b");
        fs::create_dir_all(dir.join("cover.png.tmp").join("ocupada")).unwrap();
        fs::write(dir.join("source.meta.tmp"), b"resto").unwrap();
        assert!(replace_permanent_cover_bytes(&data, "b", &valid_png_bytes(40, 60)).is_err());
        assert_eq!(fs::read(dir.join("source.meta.tmp")).unwrap(), b"resto");

        // Falla en el último: no queda nada de lo creado.
        let dir = permanent_cover_dir(&data, "c");
        fs::create_dir_all(dir.join("source.meta").join("ocupada")).unwrap();
        assert!(replace_permanent_cover_bytes(&data, "c", &valid_png_bytes(40, 60)).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);

        // Una copia que se corta tampoco deja su mitad.
        struct Cut;
        impl io::Read for Cut {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("corte"))
            }
        }
        assert!(write_exclusive(&root.join("a.bak"), Cut).is_err());
        assert!(!root.join("a.bak").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn two_windows_never_save_the_same_cover_at_once() {
        let root = temp_cache_dir("dos-ventanas");
        let (data, cache) = (root.join("datos"), root.join("cache"));
        let mine = valid_png_bytes(40, 60);
        // La otra ventana está guardando la imagen del usuario.
        let other = lock_file(&cover_lock_path(&data, "a"), Duration::ZERO).unwrap();
        thread::scope(|scope| {
            let download = scope.spawn(|| {
                let reply = FetchResponse::Ok(valid_jpg_bytes(80, 120));
                let fetcher = During(Mutex::new(vec![reply]), AtomicUsize::new(0), || ());
                fetch_cover_with_fetcher(
                    &data, &cache, "a", &steam_request(7), &quick(), SystemTime::now(), &fetcher,
                )
            });
            // Otro juego no espera.
            replace_permanent_cover_bytes(&data, "b", &mine).unwrap();
            thread::sleep(Duration::from_millis(200));
            assert!(!download.is_finished() && find_permanent_cover(&data, "a").is_none());
            let saved = save_permanent_cover_bytes(&data, "a", &mine, "user").unwrap();
            drop(other);
            assert_eq!(download.join().unwrap(), CoverFetchOutcome::Cached(saved.clone()));
            assert_eq!(fs::read(saved).unwrap(), mine);
            assert_eq!(owner(&data, "a").as_deref(), Some("user"));
        });

        // Si no se puede bloquear no se guarda, y se dice.
        for linked in [false, true] {
            let data = root.join(format!("sin-bloqueo-{linked}"));
            let locks = data.join(PERMANENT_COVERS_DIR).join(LOCKS_DIR);
            if linked {
                fs::create_dir_all(root.join("ajena")).unwrap();
                link_dir(&root.join("ajena"), &locks);
            } else {
                fs::create_dir_all(locks.parent().unwrap()).unwrap();
                fs::write(&locks, b"").unwrap();
            }
            let failed = replace_permanent_cover_bytes(&data, "a", &mine);
            assert!(matches!(failed, Err(CoverFetchError::Io(_))), "{failed:?}");
            assert!(!permanent_cover_dir(&data, "a").exists());
        }
        assert_eq!(fs::read_dir(root.join("ajena")).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_game_folder_that_is_a_link_is_rejected() {
        let root = temp_cache_dir("carpeta-enlace");
        let (data, elsewhere) = (root.join("datos"), root.join("otra"));
        fs::create_dir_all(&elsewhere).unwrap();
        fs::write(elsewhere.join("cover.png"), b"no tocar").unwrap();
        link_dir(&elsewhere, &permanent_cover_dir(&data, "a"));
        let failed = save_permanent_cover_bytes(&data, "a", &valid_png_bytes(40, 60), "user");
        assert!(matches!(failed, Err(CoverFetchError::Io(_))), "{failed:?}");
        assert_eq!(fs::read(elsewhere.join("cover.png")).unwrap(), b"no tocar");
        assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 1);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_download_never_replaces_a_cover_imported_meanwhile() {
        let root = temp_cache_dir("carrera");
        let (data, cache) = (root.join("datos"), root.join("cache"));
        let custom = root.join("mia.png");
        fs::write(&custom, valid_png_bytes(40, 60)).unwrap();
        let import = || {
            import_permanent_cover(&data, "a", &custom).unwrap();
        };
        // Tanto si llega la de la tienda como si no hay ninguna.
        for reply in [FetchResponse::Ok(valid_jpg_bytes(80, 120)), FetchResponse::NotFound] {
            let _ = fs::remove_dir_all(&data);
            let fetcher = During(Mutex::new(vec![reply]), AtomicUsize::new(0), import);
            let outcome = fetch_cover_with_fetcher(
                &data, &cache, "a", &steam_request(7), &quick(), SystemTime::now(), &fetcher,
            );
            let mine = permanent_cover_path(&data, "a", "png");
            assert_eq!(outcome, CoverFetchOutcome::Cached(mine.clone()));
            assert_eq!(fs::read(mine).unwrap(), fs::read(&custom).unwrap());
            assert_eq!(owner(&data, "a").as_deref(), Some("user"));
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn turning_covers_off_stops_the_batch_in_progress() {
        let root = temp_cache_dir("apagar");
        let (data, cache) = (root.join("datos"), root.join("cache"));
        let live = Arc::new(AtomicBool::new(true));
        let config = CoverFetchConfig { live: Some(Arc::clone(&live)), ..quick() };
        let fetch = |id: u32, reply: FetchResponse| {
            let off = || live.store(false, Ordering::Relaxed);
            let fetcher = During(Mutex::new(vec![reply]), AtomicUsize::new(0), off);
            let outcome = fetch_cover_with_fetcher(
                &data, &cache, "a", &steam_request(id), &config, SystemTime::now(), &fetcher,
            );
            (outcome, fetcher.1.into_inner())
        };
        // Se apaga durante la primera petición: ni se reintenta ni se prueba otra dirección.
        for reply in [FetchResponse::TransientError("corte".into()), FetchResponse::NotFound] {
            live.store(true, Ordering::Relaxed);
            assert_eq!(fetch(7, reply), (CoverFetchOutcome::SkippedDisabled, 1));
        }
        // Y los que faltaban no piden nada, ni queda anotado que no tengan portada.
        assert_eq!(fetch(7, FetchResponse::NotFound), (CoverFetchOutcome::SkippedDisabled, 0));
        assert!(!miss_marker_path(&cache, GameSource::Steam, "7").exists());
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
                title: None,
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

    #[test]
    fn an_interrupted_adoption_is_finished_by_the_next_scan() {
        let data = tempfile::tempdir().unwrap();
        let data = data.path();
        let (old_id, id) = ("epic-!!!", "id:epic-Quail");
        let old = legacy_cover_dir(data, old_id);
        let new = permanent_cover_dir(data, id);
        let (image, other) = (valid_png_bytes(4, 6), valid_png_bytes(5, 6));
        let meta = "store:https://cdn1.epicgames.com/a.jpg";
        let reset = |cover: &[u8], pending: Option<&str>| {
            let _ = fs::remove_dir_all(&new);
            fs::create_dir_all(&new).unwrap();
            fs::write(new.join("cover.png"), cover).unwrap();
            if let Some(pending) = pending {
                fs::write(new.join("source.meta.tmp"), pending).unwrap();
            }
            finish_cover_adoption(data, old_id, id);
        };
        // Sin carpeta anterior no hay nada que terminar.
        reset(&image, Some(meta));
        assert_eq!(owner(data, id), None);

        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("cover.png"), &image).unwrap();
        fs::write(old.join(SOURCE_META_FILE), meta).unwrap();
        for pending in [Some(meta), None] {
            reset(&image, pending);
            assert_eq!(owner(data, id).as_deref(), Some(meta));
            assert!(!new.join("source.meta.tmp").exists());
        }
        // Otra imagen, o un cambio del usuario a medias: no es esta adopción.
        reset(&other, None);
        assert_eq!(owner(data, id), None);
        reset(&image, Some("user"));
        assert_eq!(owner(data, id), None);
        // Con procedencia ya está terminada.
        fs::write(new.join(SOURCE_META_FILE), "user").unwrap();
        finish_cover_adoption(data, old_id, id);
        assert_eq!(owner(data, id).as_deref(), Some("user"));
        // Cortada antes de tener la imagen, se adopta desde el principio.
        fs::remove_dir_all(&new).unwrap();
        fs::create_dir_all(&new).unwrap();
        fs::write(new.join("cover.png.tmp"), &image[..9]).unwrap();
        fs::write(new.join("source.meta.tmp"), meta).unwrap();
        assert!(adopt_permanent_cover(data, old_id, id).is_some());
        assert_eq!(owner(data, id).as_deref(), Some(meta));

        // Si la procedencia anterior existe pero no se puede leer, no se adopta a ciegas.
        fs::remove_dir_all(&new).unwrap();
        fs::remove_file(old.join(SOURCE_META_FILE)).unwrap();
        fs::create_dir(old.join(SOURCE_META_FILE)).unwrap();
        assert_eq!(adopt_permanent_cover(data, old_id, id), None);
        assert_eq!(fs::read(old.join("cover.png")).unwrap(), image);
    }

    #[test]
    fn a_scanned_cover_reports_a_saving_error_only_if_the_image_is_good() {
        let dir = tempfile::tempdir().unwrap();
        // La carpeta de datos es un archivo: no se puede bloquear ni guardar nada.
        let data = dir.path().join("datos");
        fs::write(&data, b"").unwrap();
        let import = |bytes: Option<&[u8]>| {
            let source = dir.path().join("cover.png");
            let _ = fs::remove_file(&source);
            if let Some(bytes) = bytes {
                fs::write(&source, bytes).unwrap();
            }
            import_scanner_cover_if_missing(&data, "juego", &source).unwrap_err()
        };
        let good = valid_png_bytes(40, 60);
        assert!(matches!(import(Some(&good)), CoverFetchError::Io(_)));
        for bad in [None, Some(&b""[..]), Some(b"no es una imagen"), Some(&good[..good.len() / 2])] {
            assert!(matches!(import(bad), CoverFetchError::InvalidImage));
        }
        let folder = import_scanner_cover_if_missing(&data, "juego", dir.path()).unwrap_err();
        assert!(matches!(folder, CoverFetchError::InvalidImage));
    }
}
