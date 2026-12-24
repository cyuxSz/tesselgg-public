#![forbid(unsafe_code)]
use crate::delta_sync::{list_saves, save_baseline_manifest, scan_saves_manifest, write_full_bundle, SaveManifest, EMPTY_SAVES};
use crate::safe_store::{load_toml, save_toml, Loaded};
use crate::zip_guard::{extract_archive_safely, ZipExtractPolicy};
use anyhow::{bail, ensure, Context, Result};
use image::{ImageReader, Limits};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Cursor, ErrorKind, Read};
use std::path::{Path, PathBuf};
use zip::ZipArchive;

#[path = "profile_import_tx.rs"]
mod import_tx;
pub(crate) use import_tx::LOCK as IMPORT_LOCK;
#[cfg(test)]
pub(crate) use import_tx::LAUNCHING;

const INDEX_FILE: &str = "profiles.toml";
/// Clave del índice con el identificador del perfil del usuario.
const ACTIVE_KEY: &str = "activo";
const TESO_KEY: &str = "teso";
const REMAPS_KEY: &str = "mapeo";
/// Lo máximo que puede ocupar `profile.toml` dentro de un paquete.
const MAX_PROFILE_TOML: u64 = 64 * 1024;
// Identificadores que versiones anteriores derivaban del nombre de los perfiles iniciales.
const LEGACY_HOST_ID: &str = "host--p1-";
const LEGACY_GUEST_ID: &str = "invitado--p2-";
const HOST_NAME: &str = "Host (P1)";
const GUEST_NAME: &str = "Invitado (P2)";

fn random_profile_id() -> String { format!("{:032x}", rand::random::<u128>()) }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerProfile {
    pub id: String, pub nickname: String, pub avatar_rgb: [u8; 3], pub steam_id: u64, pub preferred_controller: String, pub swap_nintendo_abxy: bool,
    /// Lo que no traían los perfiles anteriores (Teso y mapeo) y lo que escriba una versión más
    /// nueva. Se guarda tal cual, así que un valor que no se entiende nunca se pierde.
    #[serde(flatten)]
    pub extra: toml::Table,
}
/// Un `nan` guardado en `extra` es igual a sí mismo. Si no, el índice que lo tenga parecería
/// cambiado para siempre y ya no se podría importar ni restaurar ningún perfil.
impl PartialEq for PlayerProfile {
    fn eq(&self, other: &Self) -> bool {
        let Self { id, nickname, avatar_rgb, steam_id, preferred_controller, swap_nintendo_abxy, extra } = self;
        *id == other.id
            && *nickname == other.nickname
            && *avatar_rgb == other.avatar_rgb
            && *steam_id == other.steam_id
            && *preferred_controller == other.preferred_controller
            && *swap_nintendo_abxy == other.swap_nintendo_abxy
            && same_table(extra, &other.extra)
    }
}

/// Lo que hace un botón cambiado, o `None` si esta versión no lo entiende.
fn remap_action<'a>(button: &str, action: &'a toml::Value) -> Option<&'a str> {
    action.as_str().filter(|action| !action.trim().is_empty() && !button.trim().is_empty())
}

/// Completa `new`, los datos de un paquete que reemplaza al perfil local, con lo que solo tiene
/// `local`, a cualquier profundidad. Un dispositivo que el paquete trae queda con los botones del
/// paquete. Falla si habría que borrar algo que esta versión no entiende.
fn keep_local(new: &mut toml::Table, local: &toml::Table, path: &[&str]) -> Result<()> {
    use toml::Value::Table;
    for (key, old) in local {
        if matches!(path, [REMAPS_KEY, _]) && remap_action(key, old).is_some() { continue; }
        let teso = path.is_empty() && key == TESO_KEY && old.is_str();
        match (new.get_mut(key), old) {
            (None, _) => { new.insert(key.clone(), old.clone()); }
            (Some(Table(new)), Table(old)) => keep_local(new, old, &[path, &[key.as_str()]].concat())?,
            (Some(new), _) => ensure!(
                teso || same_value(new, old),
                "El perfil de esta PC tiene datos de una versión más nueva de TesselGG («{key}») y reemplazarlo los borraría. Puedes agregar el paquete como nuevo"
            ),
        }
    }
    Ok(())
}

fn same_table(a: &toml::Table, b: &toml::Table) -> bool {
    a.len() == b.len() && a.iter().all(|(key, value)| b.get(key).is_some_and(|other| same_value(value, other)))
}

fn same_value(a: &toml::Value, b: &toml::Value) -> bool {
    use toml::Value::{Array, Float, Table};
    match (a, b) {
        (Float(a), Float(b)) => a == b || (a.is_nan() && b.is_nan()),
        (Array(a), Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_value(a, b)),
        (Table(a), Table(b)) => same_table(a, b),
        _ => a == b,
    }
}

impl PlayerProfile {
    pub fn new(nick: impl Into<String>, seed: u64) -> Self {
        Self::with_id(random_profile_id(), nick, seed)
    }
    fn with_id(id: String, nick: impl Into<String>, seed: u64) -> Self {
        let nickname = nick.into();
        let pal = [[0, 113, 227], [48, 209, 88], [255, 159, 10], [191, 90, 242]];
        Self { id, nickname, avatar_rgb: pal[(seed as usize) % 4], steam_id: 76561197960287930u64 + seed * 17, preferred_controller: "Xbox".into(), swap_nintendo_abxy: true, extra: toml::Table::new() }
    }

    /// Código del Teso, o `None` si el perfil todavía no tiene uno.
    pub fn teso(&self) -> Option<&str> { self.extra.get(TESO_KEY)?.as_str() }

    /// `readable` dice si se entiende el Teso guardado. Uno que no, quizá de una versión más
    /// nueva, se aparta en el mismo perfil. Devuelve si hizo falta apartarlo.
    pub fn set_teso(&mut self, code: &str, readable: impl FnOnce(&str) -> bool) -> bool {
        let old = self.extra.insert(TESO_KEY.into(), code.into());
        let Some(old) = old.filter(|old| !old.as_str().is_some_and(readable)) else { return false };
        let free = (1..).map(|n| format!("{TESO_KEY}_anterior_{n}")).find(|key| !self.extra.contains_key(key));
        self.extra.extend(free.map(|key| (key, old)));
        true
    }

    /// Si el perfil ya guarda un mapeo, aunque esté vacío.
    pub fn has_remaps(&self) -> bool { self.extra.contains_key(REMAPS_KEY) }

    /// Botones cambiados en un tipo de dispositivo. Lo que no se entiende se omite.
    pub fn remaps(&self, device: &str) -> BTreeMap<String, String> {
        let saved = self.extra.get(REMAPS_KEY).and_then(|all| all.get(device)).and_then(toml::Value::as_table);
        let known = saved.into_iter().flatten().filter_map(|(button, action)| Some((button, remap_action(button, action)?)));
        known.map(|(button, action)| (button.clone(), action.to_owned())).collect()
    }

    /// Cambia solo lo que esta versión entiende. Falla si el mapeo guardado tiene otra forma o si
    /// uno de los botones de `remaps` guarda algo que no se entiende.
    pub fn set_remaps(&mut self, device: &str, remaps: &BTreeMap<String, String>) -> Result<()> {
        const NEWER: &str = "El mapeo de este perfil lo guardó una versión más nueva de TesselGG. No se cambió";
        let table = || toml::Value::Table(toml::Table::new());
        let all = self.extra.entry(REMAPS_KEY).or_insert_with(table).as_table_mut().context(NEWER)?;
        let saved = all.entry(device).or_insert_with(table).as_table_mut().context(NEWER)?;
        let newer = |button: &str, action: &toml::Value| remap_action(button, action).is_none();
        ensure!(!saved.iter().any(|(button, action)| newer(button, action) && remaps.contains_key(button)), NEWER);
        saved.retain(|button, action| newer(button, action) || remaps.contains_key(button));
        saved.extend(remaps.iter().map(|(button, action)| (button.clone(), action.as_str().into())));
        Ok(())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProfileStore { #[serde(default)] pub profiles: Vec<PlayerProfile> }

/// Los perfiles y cuál es el del usuario.
#[derive(Debug, Clone, Default)]
pub struct ProfileIndex {
    pub store: ProfileStore,
    /// `None` si nunca se eligió. Puede nombrar un perfil que ya no existe.
    pub active: Option<String>,
}
impl ProfileIndex {
    /// El elegido o, si falta, el primero.
    pub fn active_profile(&self) -> Option<&PlayerProfile> {
        let chosen = self.active.as_deref().and_then(|id| self.store.profiles.iter().find(|p| p.id == id));
        chosen.or_else(|| self.store.profiles.first())
    }
}

impl ProfileStore {
    /// The desktop must finish a prior interrupted import before exposing the store.
    /// Saves set aside meanwhile stay available through `load_with_recovered_saves`.
    pub fn load_after_import_recovery(dir: &Path) -> Result<Self> {
        Ok(Self::load_with_recovered_saves(dir)?.0)
    }
    /// Also returns where recovery kept the saves that the game wrote during an interrupted
    /// import: the desktop must tell the user, because the profile goes back to the older one.
    /// Every load returns them until `dismiss_recovered_save` or until they are deleted.
    pub fn load_with_recovered_saves(dir: &Path) -> Result<(Self, Vec<PathBuf>)> {
        // Reading an installation with no import state must not create a lock or a directory.
        let (_guard, kept) = if import_tx::has_state(dir)? {
            let root = dir.canonicalize()?;
            let guard = import_tx::lock_and_recover(&root)?;
            let kept = import_tx::recovered_saves(&root)?;
            (Some(guard), kept)
        } else { (None, Vec::new()) };
        Ok((Self::load(dir)?, kept))
    }

    /// Call once the user knows where `saves` is. It is no longer reported, but never deleted.
    pub fn dismiss_recovered_save(dir: &Path, saves: &Path) -> Result<()> {
        let root = dir.canonicalize()?;
        let _guard = import_tx::lock_and_recover(&root)?;
        import_tx::dismiss_recovered(&root, saves)
    }

    /// Lectura estricta: un índice ilegible es un error y no se modifica nada.
    pub fn load(dir: &Path) -> Result<Self> {
        let saved: Self = match fs::read_to_string(dir.join(INDEX_FILE)) {
            Ok(raw) => toml::from_str(&raw).context("El índice de perfiles no se puede interpretar")?,
            Err(e) if e.kind() == ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e).context("No se puede leer el índice de perfiles"),
        };
        Ok(saved.with_initial_profiles())
    }

    /// Apertura de la aplicación: recupera una importación pendiente, aparta un índice
    /// dañado y guarda los perfiles iniciales para que su identificador no cambie.
    pub fn open(dir: &Path) -> Result<Loaded<Self>> {
        let (mut loaded, kept) = Self::open_with_recovered_saves(dir)?;
        if !kept.is_empty() {
            let aviso = recovered_saves_notice(&kept);
            loaded.warning = Some(match loaded.warning {
                Some(otro) => format!("{otro} {aviso}"),
                None => aviso,
            });
        }
        Ok(loaded)
    }

    /// Igual que `open`, con las partidas recuperadas aparte del aviso.
    pub fn open_with_recovered_saves(dir: &Path) -> Result<(Loaded<Self>, Vec<PathBuf>)> {
        fs::create_dir_all(dir).context("No se pudo preparar el directorio de perfiles")?;
        let root = dir.canonicalize()?;
        let _guard = import_tx::lock_and_recover(&root)?;
        let kept = import_tx::recovered_saves(&root)?;
        let mut loaded: Loaded<Self> = load_toml(&root.join(INDEX_FILE))?;
        if loaded.value.profiles.is_empty() {
            loaded.value = Self::rebuild_from_directories(&root)?;
            loaded.value.write_index(&root)?;
        }
        Ok((loaded, kept))
    }

    /// Lectura estricta, como `load`, con el perfil del usuario.
    pub fn load_index(dir: &Path) -> Result<ProfileIndex> {
        let active = index_extras(dir)?.get(ACTIVE_KEY).map(|id| id.as_str().unwrap_or_default().to_owned());
        Ok(ProfileIndex { store: Self::load(dir)?, active })
    }

    /// Cambia el índice partiendo siempre de lo que hay en disco, para no pisar lo que haya
    /// guardado otra ventana. Si `change` falla o deja algo inválido, no se escribe nada.
    pub fn edit<R>(dir: &Path, change: impl FnOnce(&mut ProfileIndex) -> Result<R>) -> Result<(ProfileIndex, R)> {
        let root = dir.canonicalize().context("No se encuentra la carpeta de perfiles")?;
        let _guard = import_tx::lock_and_recover(&root)?;
        ensure!(root.join(INDEX_FILE).is_file(), "El índice de perfiles ya no está. Vuelve a abrir los perfiles");
        let before = Self::load_index(&root)?;
        let mut index = before.clone();
        let result = change(&mut index)?;
        let profiles = &index.store.profiles;
        ensure!(!profiles.is_empty(), "Tiene que quedar al menos un perfil");
        for (i, profile) in profiles.iter().enumerate() {
            ensure!(profiles[..i].iter().all(|p| p.id != profile.id), "Hay dos perfiles con el mismo identificador");
            if !before.store.profiles.contains(profile) {
                validate_profile_metadata(profile)?;
                profile_toml(profile)?;
            }
        }
        let mut extras = index_extras(&root)?;
        if index.active != before.active {
            match &index.active {
                Some(id) => extras.insert(ACTIVE_KEY.into(), id.as_str().into()),
                None => extras.remove(ACTIVE_KEY),
            };
        }
        if index.active != before.active || *profiles != before.store.profiles {
            index.store.write_index_with(&root, extras)?;
        }
        Ok((index, result))
    }

    /// Lo que cada importación o restauración terminada dejó guardado, por si un juego seguía
    /// escribiendo ahí. Las que tienen un aviso pendiente no se cuentan.
    pub fn kept_copies(dir: &Path) -> Result<Vec<PathBuf>> {
        if !dir.try_exists()? { return Ok(Vec::new()); }
        import_tx::kept_copies(&dir.canonicalize()?)
    }

    /// Borra las copias de `shown` que sigan sin aviso pendiente. Llamar solo con la confirmación
    /// del usuario y los juegos cerrados.
    pub fn clean_kept_copies(dir: &Path, shown: &[PathBuf]) -> Result<usize> {
        let root = dir.canonicalize()?;
        let _guard = import_tx::lock_and_recover(&root)?;
        let mut cleaned = 0;
        for copy in import_tx::kept_copies(&root)?.iter().filter(|copy| shown.contains(copy)) {
            import_tx::delete_copy(copy).with_context(|| format!("No se pudo borrar {}", copy.display()))?;
            cleaned += 1;
        }
        import_tx::sweep_deleted(&root)?;
        Ok(cleaned)
    }

    /// Sin índice, las carpetas con partidas vuelven a tener un perfil con su mismo identificador.
    fn rebuild_from_directories(root: &Path) -> Result<Self> {
        let mut ids = Vec::new();
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            let Ok(id) = entry.file_name().into_string() else { continue };
            if validate_profile_id(&id).is_ok()
                && import_tx::ordinary(&entry.path(), true).unwrap_or(false)
                && import_tx::ordinary(&entry.path().join("saves"), true).unwrap_or(false)
            {
                ids.push(id);
            }
        }
        ids.sort_by_key(|id| (id != LEGACY_HOST_ID, id != LEGACY_GUEST_ID, id.clone()));
        let mut profiles: Vec<_> = ids.into_iter().zip(0u64..).map(|(id, seed)| {
            let nickname = match id.as_str() {
                LEGACY_HOST_ID => HOST_NAME.to_owned(),
                LEGACY_GUEST_ID => GUEST_NAME.to_owned(),
                other => format!("Recuperado {}", &other[..other.len().min(8)]),
            };
            PlayerProfile::with_id(id, nickname, seed)
        }).collect();
        if profiles.is_empty() { profiles.push(PlayerProfile::new(HOST_NAME, 0)); }
        if profiles.len() < 2 { profiles.push(PlayerProfile::new(GUEST_NAME, 1)); }
        Ok(Self { profiles })
    }

    // Vista de solo lectura mientras no hay índice: identificadores fijos, porque no se guardan.
    fn with_initial_profiles(mut self) -> Self {
        if self.profiles.is_empty() {
            self.profiles.push(PlayerProfile::with_id(LEGACY_HOST_ID.into(), HOST_NAME, 0));
            self.profiles.push(PlayerProfile::with_id(LEGACY_GUEST_ID.into(), GUEST_NAME, 1));
        }
        self
    }
    /// Falla mientras hay una importación en curso: su índice preparado reemplazaría este cambio.
    pub fn save(&self, dir: &Path) -> Result<()> {
        fs::create_dir_all(dir)?;
        let _guard = import_tx::lock_and_recover(&dir.canonicalize()?)?;
        self.write_index(dir)
    }
    // Conserva las claves del índice que no son perfiles. Uno ilegible no se pisa.
    fn write_index(&self, dir: &Path) -> Result<()> { self.write_index_with(dir, index_extras(dir)?) }
    fn write_index_with(&self, dir: &Path, mut index: toml::Table) -> Result<()> {
        index.extend(toml::Table::try_from(self)?);
        // Dentro del índice los datos van un nivel más adentro que en su paquete y podrían pasar
        // del límite de lectura. Un índice ilegible dejaría fuera a todos los perfiles.
        let read_back = toml::from_str::<Self>(&toml::to_string_pretty(&index)?);
        ensure!(
            read_back.is_ok_and(|saved| saved.profiles == self.profiles),
            "Los datos de un perfil no se podrían volver a leer. No se guardó nada"
        );
        save_toml(&dir.join(INDEX_FILE), &index)
    }
    pub fn upsert(&mut self, p: PlayerProfile) { if let Some(e) = self.profiles.iter_mut().find(|x| x.id == p.id) { *e = p; } else { self.profiles.push(p); } }
}

/// Las claves del índice que no son la lista de perfiles.
fn index_extras(dir: &Path) -> Result<toml::Table> {
    let raw = match fs::read_to_string(dir.join(INDEX_FILE)) {
        Ok(raw) => raw,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(toml::Table::new()),
        Err(e) => return Err(e).context("No se puede leer el índice de perfiles"),
    };
    let mut index: toml::Table = toml::from_str(&raw).context("El índice de perfiles no se puede interpretar")?;
    index.remove("profiles");
    Ok(index)
}

/// El perfil como va en un paquete. Uno que no se podría volver a importar es un error.
fn profile_toml(profile: &PlayerProfile) -> Result<String> {
    let raw = toml::to_string_pretty(profile)?;
    ensure!(raw.len() as u64 <= MAX_PROFILE_TOML, "Los datos del perfil son demasiado grandes");
    Ok(raw)
}

/// Archivos de partida guardados en la carpeta de un perfil.
pub fn count_saves(profiles_dir: &Path, id: &str) -> Result<usize> {
    if !profiles_dir.try_exists()? { return Ok(0); }
    Ok(list_saves(&profile_import_dir(profiles_dir, id)?.join("saves"))?.len())
}

/// Cuándo se hizo un respaldo de `list_rollbacks`, en segundos desde 1970.
pub fn rollback_time(archive: &Path) -> Option<u64> { import_tx::snapshot_time(archive.file_name()?.to_str()?) }

/// Aviso cuando el juego guardó durante una importación que no terminó.
pub fn recovered_saves_notice(kept: &[PathBuf]) -> String {
    let paths: Vec<_> = kept.iter().map(|path| path.display().to_string()).collect();
    format!("Una importación no terminó y se restauró el perfil anterior. El juego guardó mientras tanto y esa partida quedó en {}. Este aviso seguirá hasta que copies lo que necesites y borres esa carpeta.", paths.join(", "))
}

pub fn decode_safe_profile_image_rgba(path: &Path) -> Result<(u32, u32, Vec<u8>)> {
    let mut lim = Limits::default(); lim.max_image_width = Some(4096); lim.max_image_height = Some(4096); lim.max_alloc = Some(128 * 1024 * 1024);
    let mut r = ImageReader::open(path)?.with_guessed_format()?; r.limits(lim);
    let rgba = r.decode()?.to_rgba8(); let (w, h) = rgba.dimensions(); Ok((w, h, rgba.into_raw()))
}

pub(crate) use import_tx::create_private_dir;
pub(crate) fn lock_and_recover(root: &Path) -> Result<File> { import_tx::lock_and_recover(root) }
pub(crate) fn lock_without_recovery(root: &Path) -> Result<Option<File>> { import_tx::lock_existing(root) }

/// Exporta siempre todas las partidas, de modo que el paquete sirva en una PC sin datos previos.
pub fn export_tesselprofile(profiles_dir: &Path, profile: &PlayerProfile, out: &Path) -> Result<usize> {
    export_with(profiles_dir, profile, out, true)
}

/// Igual que `export_tesselprofile`, pero falla si `out` ya existe, aunque aparezca a última hora.
/// Para un nombre que el usuario no confirmó reemplazar.
pub fn export_tesselprofile_new(profiles_dir: &Path, profile: &PlayerProfile, out: &Path) -> Result<usize> {
    export_with(profiles_dir, profile, out, false)
}

fn export_with(profiles_dir: &Path, profile: &PlayerProfile, out: &Path, replace: bool) -> Result<usize> {
    validate_profile_metadata(profile)?;
    // No exportar a mitad de una importación, ni el estado que dejó una interrumpida. Se bloquea
    // aunque nunca haya habido una: la primera podría empezar mientras se escribe el paquete.
    let _guard = if profiles_dir.try_exists()? {
        Some(import_tx::lock_and_recover(&profiles_dir.canonicalize()?)?)
    } else { None };
    // Un enlace en lugar de la carpeta del perfil metería en el paquete partidas de otro sitio. Sin
    // carpeta de perfiles todavía no hay ninguna.
    let pdir = if profiles_dir.try_exists()? { profile_import_dir(profiles_dir, &profile.id)? } else { profiles_dir.join(&profile.id) };
    write_full_bundle(&pdir, &profile.id, &profile_toml(profile)?, out, replace)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportChoice {
    /// Reemplaza el perfil existente, con respaldo previo de sus partidas.
    Replace,
    /// Conserva el existente y agrega el importado con otro identificador.
    AddAsNew,
}

/// El perfil importado ya existe y falta elegir qué hacer. No se cambió nada.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileConflict {
    pub id: String,
    /// Nombre del perfil que ya está en esta PC; `None` si su carpeta existe pero no está en el índice.
    pub local_nickname: Option<String>,
    /// El perfil de esta PC sobre el que se pregunta. Si cambia, la elección ya no vale.
    pub local_profile: Option<PlayerProfile>,
    /// Nombre que trae el paquete. Puede ser engañoso: nunca identifica al perfil local.
    pub bundle_nickname: String,
    /// SHA-256 del paquete completo sobre el que se pregunta.
    pub bundle_sha256: [u8; 32],
    /// El perfil del paquete, para enseñarlo junto al local.
    pub bundle_profile: PlayerProfile,
    /// Archivos de partida que trae el paquete.
    pub bundle_saves: usize,
}
impl std::fmt::Display for ProfileConflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "El perfil '{}' ya existe (el paquete trae '{}'): elige reemplazarlo o agregarlo como nuevo",
            self.local_nickname.as_deref().unwrap_or("sin nombre"),
            self.bundle_nickname
        )
    }
}
impl std::error::Error for ProfileConflict {}

/// Si el identificador ya existe y `choice` es `None`, falla con [`ProfileConflict`].
pub fn import_tesselprofile_safe(profiles_dir: &Path, bundle: &Path, store: &mut ProfileStore, choice: Option<ImportChoice>) -> Result<PlayerProfile> {
    import_checked(profiles_dir, bundle, store, choice, None)
}

/// Importa con la elección hecha sobre `shown`. Si cambió cualquier byte del paquete o cualquier dato
/// del perfil local no importa nada:
/// vuelve a fallar con [`ProfileConflict`] o pide importarlo otra vez.
pub fn import_tesselprofile_confirmed(profiles_dir: &Path, bundle: &Path, store: &mut ProfileStore, choice: ImportChoice, shown: &ProfileConflict) -> Result<PlayerProfile> {
    import_checked(profiles_dir, bundle, store, Some(choice), Some(shown))
}

fn import_checked(profiles_dir: &Path, bundle: &Path, store: &mut ProfileStore, choice: Option<ImportChoice>, shown: Option<&ProfileConflict>) -> Result<PlayerProfile> {
    // Se lee una sola vez: lo que se comprueba es exactamente lo que se importa.
    let bytes = read_bundle(bundle)?;
    let bundle_sha256: [u8; 32] = Sha256::digest(&bytes).into();
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    let mut raw = String::new();
    {
        let profile_entry = archive.by_name("profile.toml").context("Falta profile.toml")?;
        if profile_entry.is_symlink() {
            bail!("profile.toml no puede ser un enlace simbólico");
        }
        // Cortado por la mitad podría leerse como un perfil válido al que le faltan datos.
        profile_entry.take(MAX_PROFILE_TOML + 1).read_to_string(&mut raw)?;
        ensure!(raw.len() as u64 <= MAX_PROFILE_TOML, "profile.toml es demasiado grande");
    }
    if raw.is_empty() { bail!("profile.toml vacío"); }
    let mut profile: PlayerProfile = toml::from_str(&raw)?;
    validate_profile_metadata(&profile)?;
    // Storage may not exist on first import. Prepare only the caller's root;
    // check the particular profile and prepare staging after recovery locks it.
    fs::create_dir_all(profiles_dir).context("No se pudo preparar el directorio de perfiles")?;
    let root = profiles_dir.canonicalize().context("No se pudo resolver el directorio de perfiles")?;
    let _guard = import_tx::lock_and_recover(&root)?;
    let taken = |id: &str| -> Result<bool> {
        Ok(profile_import_dir(&root, id)?.try_exists()? || store.profiles.iter().any(|p| p.id == id))
    };
    // El perfil local también se mostró: si ya es otro en algo, la elección no vale.
    let local_profile = store.profiles.iter().find(|p| p.id == profile.id).cloned();
    let changed = shown.is_some_and(|s| s.bundle_sha256 != bundle_sha256 || s.local_profile != local_profile);
    let mut fresh = !taken(&profile.id)?;
    if !fresh {
        match choice.filter(|_| !changed) {
            None => return Err(ProfileConflict {
                id: profile.id.clone(),
                local_nickname: local_profile.as_ref().map(|p| p.nickname.clone()),
                local_profile,
                bundle_nickname: profile.nickname.clone(),
                bundle_sha256,
                bundle_profile: profile,
                bundle_saves: archive.file_names().flatten().filter(|name| name.starts_with("saves/") && !name.ends_with('/')).count(),
            }.into()),
            Some(ImportChoice::Replace) => {
                // Un paquete anterior no trae Teso ni mapeo: eso no significa que haya que borrarlos.
                if let Some(local) = &local_profile { keep_local(&mut profile.extra, &local.extra, &[])?; }
            }
            Some(ImportChoice::AddAsNew) => {
                while taken(&profile.id)? { profile.id = random_profile_id(); }
                fresh = true;
            }
        }
    }
    ensure!(!changed, "El paquete o el perfil de esta PC cambió desde que lo elegiste. No se importó nada; vuelve a abrirlo.");
    // Con lo que se conservó puede pasar del límite: luego no se podría cambiar ni exportar.
    profile_toml(&profile)?;
    let mut stage = import_tx::Stage::new(&root, &profile.id)?;
    stage.check_store(store)?;
    let mut next_store = store.clone();
    next_store.upsert(profile.clone());
    stage.copy_existing_saves().context("No se pudo preparar el respaldo de las partidas")?;
    stage.create_snapshot(false).context(
        "No se pudo completar el respaldo de las partidas. No se importó el perfil.",
    )?;
    extract_archive_safely(&mut archive, stage.next(), ZipExtractPolicy::PROFILE_STRICT)?;
    let manifest = scan_saves_manifest(&profile.id, &stage.next().join("saves"))?;
    if fresh {
        // Un paquete antiguo podía traer solo lo que cambió y contar con las partidas que ya había.
        let listed = bundle_save_list(&mut archive);
        if let Some(missing) = listed.iter().find(|rel| !manifest.files.contains_key(*rel)) {
            bail!("El paquete está incompleto: falta la partida «{missing}». Expórtalo otra vez o impórtalo sobre el perfil que la tiene.");
        }
    }
    save_baseline_manifest(stage.next(), &manifest)?;
    next_store.write_index_with(stage.next(), index_extras(&root)?)?;
    stage.commit()?;
    *store = next_store;
    Ok(profile)
}

/// Partidas que el paquete dice tener. Vacío si no trae la lista o no se entiende.
fn bundle_save_list(archive: &mut ZipArchive<Cursor<Vec<u8>>>) -> Vec<String> {
    let mut raw = String::new();
    let Ok(entry) = archive.by_name("manifest.toml") else { return Vec::new() };
    if entry.take(ZipExtractPolicy::PROFILE_STRICT.max_entry_bytes).read_to_string(&mut raw).is_err() { return Vec::new(); }
    toml::from_str::<SaveManifest>(&raw).map(|m| m.files.into_keys().collect()).unwrap_or_default()
}

/// Lo máximo que puede ocupar un paquete válido, con margen para sus cabeceras.
const MAX_BUNDLE_BYTES: u64 = ZipExtractPolicy::PROFILE_STRICT.max_total_bytes + 1024 * 1024;

fn read_bundle(path: &Path) -> Result<Vec<u8>> {
    let mut options = File::options();
    options.read(true);
    // Abrir una tubería esperaría a quien escriba en ella; así responde al momento y se descarta abajo.
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        const O_NONBLOCK: i32 = if cfg!(any(target_os = "linux", target_os = "android")) { 0o4000 } else { 0x4 };
        options.custom_flags(O_NONBLOCK);
    }
    let file = options.open(path).context("No se pudo abrir el paquete")?;
    ensure!(file.metadata()?.is_file(), "El paquete no es un archivo");
    let mut bytes = Vec::new();
    file.take(MAX_BUNDLE_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX_BUNDLE_BYTES, "El paquete es demasiado grande para ser un perfil");
    Ok(bytes)
}

/// Respaldos previos a importaciones o restauraciones, del más reciente al más antiguo.
pub fn list_rollbacks(profiles_dir: &Path, id: &str) -> Result<Vec<PathBuf>> {
    validate_profile_id(id)?;
    if !profiles_dir.try_exists()? { return Ok(Vec::new()); }
    let entries = match fs::read_dir(profile_import_dir(profiles_dir, id)?) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).context("No se pueden leer los respaldos"),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry?;
        let Some(time) = entry.file_name().to_str().and_then(import_tx::snapshot_time) else { continue };
        if !import_tx::ordinary(&entry.path(), false).unwrap_or(false) { continue; }
        // Dos respaldos del mismo segundo se ordenan por la fecha del archivo.
        found.push((time, entry.metadata()?.modified()?, entry.path()));
    }
    found.sort_by(|a, b| b.cmp(a));
    Ok(found.into_iter().map(|(_, _, path)| path).collect())
}

/// Devuelve las partidas al contenido exacto del respaldo `archive_name`. Las actuales se
/// respaldan antes, así que restaurar también se puede deshacer.
pub fn restore_rollback(profiles_dir: &Path, id: &str, archive_name: &str, store: &ProfileStore) -> Result<usize> {
    validate_profile_id(id)?;
    let root = profiles_dir.canonicalize().context("No se pudo resolver el directorio de perfiles")?;
    let _guard = import_tx::lock_and_recover(&root)?;
    let (stage, count) = prepare_restore(&root, id, archive_name, store)?;
    stage.commit()?;
    Ok(count)
}

// El llamador mantiene el bloqueo de importación.
fn prepare_restore(root: &Path, id: &str, archive_name: &str, store: &ProfileStore) -> Result<(import_tx::Stage, usize)> {
    ensure!(import_tx::snapshot_time(archive_name).is_some(), "Nombre de respaldo inválido");
    ensure!(store.profiles.iter().any(|p| p.id == id), "El perfil ya no existe");
    let path = profile_import_dir(root, id)?.join(archive_name);
    ensure!(import_tx::ordinary(&path, false)?, "El respaldo ya no existe");
    let mut archive = ZipArchive::new(File::open(&path)?).context("El respaldo está dañado")?;
    let was_empty = archive.len() == 1 && archive.by_name(EMPTY_SAVES).is_ok();
    let mut stage = import_tx::Stage::new(root, id)?;
    stage.check_store(store)?;
    stage.create_snapshot(true).context("No se pudieron respaldar las partidas actuales. No se restauró nada.")?;
    let count = extract_archive_safely(&mut archive, stage.next(), ZipExtractPolicy::LOCAL_ROLLBACK)
        .context("No se pudo leer el respaldo. No se restauró nada.")?;
    ensure!(count > 0 || was_empty, "El respaldo no contiene partidas");
    let manifest = scan_saves_manifest(id, &stage.next().join("saves"))?;
    save_baseline_manifest(stage.next(), &manifest)?;
    store.write_index_with(stage.next(), index_extras(root)?)?;
    Ok((stage, count))
}

pub(crate) fn validate_profile_id(id: &str) -> Result<()> {
    // Accept random IDs and the older name-derived slugs, including repeated hyphens.
    if id.is_empty() || id.len() > 64 || !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
        bail!("Identificador de perfil inválido");
    }
    #[cfg(windows)]
    if matches!(
        id.as_bytes(),
        b"con" | b"prn" | b"aux" | b"nul"
            | [b'c', b'o', b'm', b'1'..=b'9']
            | [b'l', b'p', b't', b'1'..=b'9']
    ) {
        bail!("Identificador de perfil reservado en Windows");
    }

    Ok(())
}

fn validate_profile_metadata(profile: &PlayerProfile) -> Result<()> {
    validate_profile_id(&profile.id)?;
    // Check the stored strings themselves; trimming only decides whether they are blank.
    let nickname = &profile.nickname;
    if nickname.trim().is_empty() || nickname.len() > 96 || nickname.chars().any(|c| c.is_control()) {
        bail!("Nombre de perfil inválido");
    }
    let controller = &profile.preferred_controller;
    if controller.trim().is_empty() || controller.len() > 64 || controller.chars().any(|c| c.is_control()) {
        bail!("Controlador de perfil inválido");
    }
    Ok(())
}

fn profile_import_dir(profiles_dir: &Path, id: &str) -> Result<PathBuf> {
    // Also validate the ID when recovering a journal already on disk.
    validate_profile_id(id)?;
    let root = profiles_dir.canonicalize()?;
    let target = root.join(id);
    match fs::symlink_metadata(&target) {
        Ok(metadata) => {
            if !is_local_profile_directory(&metadata) {
                bail!("El destino del perfil no es un directorio local");
            }
            let resolved = target.canonicalize()?;
            if resolved.parent() != Some(root.as_path()) {
                bail!("El destino está fuera del directorio de perfiles");
            }
            Ok(resolved)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(target),
        Err(e) => Err(e).context("No se pudo comprobar el destino del perfil"),
    }
}

fn is_local_profile_directory(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // This also rejects directory junctions, not just symbolic links.
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return false;
        }
    }
    metadata.is_dir()
}

#[cfg(test)]
mod hardening_tests {
    use super::*;

    #[test]
    fn profile_id_and_metadata_validation_blocks_traversal_and_control_chars() {
        assert!(validate_profile_id("host-p1").is_ok());
        assert!(validate_profile_id("../escape").is_err());
        assert!(validate_profile_id("nested/path").is_err());
        assert!(validate_profile_id(&"a".repeat(65)).is_err());

        let mut p = PlayerProfile::new("Host (P1)", 0);
        assert!(validate_profile_metadata(&p).is_ok());
        p.nickname = "Bad\nName".into();
        assert!(validate_profile_metadata(&p).is_err());
        p.nickname = "Host (P1)".into();
        p.preferred_controller = "".into();
        assert!(validate_profile_metadata(&p).is_err());
    }

    #[test]
    fn metadata_validation_checks_the_stored_strings_not_the_trimmed_view() {
        let valid = PlayerProfile::new("Host (P1)", 0);
        let padding = " ".repeat(100);
        for bad in ["\nAlice\t".to_string(), format!("Alice{padding}"), padding.clone()] {
            let p = PlayerProfile { nickname: bad.clone(), ..valid.clone() };
            assert!(validate_profile_metadata(&p).is_err(), "{bad:?}");
            let p = PlayerProfile { preferred_controller: bad.clone(), ..valid.clone() };
            assert!(validate_profile_metadata(&p).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn export_rejects_invalid_profile_id() {
        let mut p = PlayerProfile::new("Host (P1)", 0);
        p.id = "../escape".into();
        let tmp = std::env::temp_dir();
        assert!(export_tesselprofile(&tmp, &p, &tmp.join("unused.zip")).is_err());
    }
}
