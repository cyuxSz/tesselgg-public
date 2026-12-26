#![forbid(unsafe_code)]
use crate::delta_sync::{compute_save_delta, load_baseline_manifest, save_baseline_manifest, scan_saves_manifest, write_delta_bundle};
use crate::zip_guard::{extract_archive_safely, ZipExtractPolicy};
use anyhow::{bail, Context, Result};
use image::{ImageReader, Limits};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use zip::ZipArchive;

#[path = "profile_import_tx.rs"]
mod import_tx;

const MAX_PROFILE_ID: usize = 64;

/// Long nicknames keep a hash of their full ID, so two of them never share a profile.
fn bounded_profile_id(id: String) -> String {
    if id.len() <= MAX_PROFILE_ID { return id; }
    let hash: String = Sha256::digest(&id).iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("{}-{hash}", &id[..MAX_PROFILE_ID - hash.len() - 1])
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerProfile { pub id: String, pub nickname: String, pub avatar_rgb: [u8; 3], pub steam_id: u64, pub preferred_controller: String, pub swap_nintendo_abxy: bool }
impl PlayerProfile {
    pub fn new(nick: impl Into<String>, seed: u64) -> Self {
        let nickname = nick.into();
        let id: String = nickname.trim().to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        let id = bounded_profile_id(id);
        let pal = [[0, 113, 227], [48, 209, 88], [255, 159, 10], [191, 90, 242]];
        Self { id, nickname, avatar_rgb: pal[(seed as usize) % 4], steam_id: 76561197960287930u64 + seed * 17, preferred_controller: "Xbox".into(), swap_nintendo_abxy: true }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProfileStore { #[serde(default)] pub profiles: Vec<PlayerProfile> }
impl ProfileStore {
    /// The desktop must finish a prior interrupted import before exposing the store.
    /// Saves set aside meanwhile stay available through `load_with_recovered_saves`.
    pub fn load_after_import_recovery(dir: &Path) -> Result<Self> {
        Ok(Self::load_with_recovered_saves(dir)?.0)
    }
    /// Also returns where recovery kept the saves that the game wrote during an interrupted
    /// import: the desktop must tell the user, because the profile goes back to the older one.
    /// Every load returns them until `dismiss_recovered_save`.
    pub fn load_with_recovered_saves(dir: &Path) -> Result<(Self, Vec<PathBuf>)> {
        // Reading an installation with no import state must not create a lock or a directory.
        let (_guard, kept) = if import_tx::has_state(dir)? {
            let root = dir.canonicalize()?;
            let guard = import_tx::lock_and_recover(&root)?;
            let kept = import_tx::recovered_saves(&root)?;
            (Some(guard), kept)
        } else { (None, Vec::new()) };
        let saved = match fs::read_to_string(dir.join("profiles.toml")) {
            Ok(raw) => toml::from_str(&raw).context("El índice de perfiles no se puede interpretar")?,
            Err(e) if e.kind() == ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e).context("No se puede leer el índice de perfiles"),
        };
        Ok((saved.with_initial_profiles(), kept))
    }
    /// Call once the user knows where `saves` is. It is no longer reported, but never deleted.
    pub fn dismiss_recovered_save(dir: &Path, saves: &Path) -> Result<()> {
        let root = dir.canonicalize()?;
        let _guard = import_tx::lock_and_recover(&root)?;
        import_tx::dismiss_recovered(&root, saves)
    }
    pub fn load(dir: &Path) -> Self {
        fs::read_to_string(dir.join("profiles.toml")).ok()
            .and_then(|raw| toml::from_str::<Self>(&raw).ok())
            .unwrap_or_default().with_initial_profiles()
    }
    fn with_initial_profiles(mut self) -> Self {
        if self.profiles.is_empty() {
            self.profiles.push(PlayerProfile::new("Host (P1)", 0));
            self.profiles.push(PlayerProfile::new("Invitado (P2)", 1));
        }
        self
    }
    /// Fails while an import is running: its staged index would replace this change.
    pub fn save(&self, dir: &Path) -> Result<()> {
        fs::create_dir_all(dir)?;
        let _guard = import_tx::lock_and_recover(&dir.canonicalize()?)?;
        self.write_index(dir)
    }
    fn write_index(&self, dir: &Path) -> Result<()> { fs::write(dir.join("profiles.toml"), toml::to_string_pretty(self)?)?; Ok(()) }
    pub fn upsert(&mut self, p: PlayerProfile) { if let Some(e) = self.profiles.iter_mut().find(|x| x.id == p.id) { *e = p; } else { self.profiles.push(p); } }
}

pub fn decode_safe_profile_image_rgba(path: &Path) -> Result<(u32, u32, Vec<u8>)> {
    let mut lim = Limits::default(); lim.max_image_width = Some(4096); lim.max_image_height = Some(4096); lim.max_alloc = Some(128 * 1024 * 1024);
    let mut r = ImageReader::open(path)?.with_guessed_format()?; r.limits(lim);
    let rgba = r.decode()?.to_rgba8(); let (w, h) = rgba.dimensions(); Ok((w, h, rgba.into_raw()))
}

pub fn export_tesselprofile_delta(profiles_dir: &Path, profile: &PlayerProfile, out: &Path) -> Result<usize> {
    validate_profile_metadata(profile)?;
    // An unfinished import may have published saves that recovery takes back.
    fs::create_dir_all(profiles_dir)?;
    let _guard = import_tx::lock_and_recover(&profiles_dir.canonicalize()?)?;
    let pdir = profiles_dir.join(&profile.id);
    let cur = scan_saves_manifest(&profile.id, &pdir.join("saves"))?;
    let base = load_baseline_manifest(&pdir);
    let delta = compute_save_delta(&cur, &base);
    let n = write_delta_bundle(&pdir, &toml::to_string_pretty(profile)?, &cur, &delta, base.files.is_empty(), out)?;
    let _ = save_baseline_manifest(&pdir, &cur);
    Ok(n)
}

pub fn import_tesselprofile_safe(profiles_dir: &Path, bundle: &Path, store: &mut ProfileStore) -> Result<PlayerProfile> {
    let mut archive = ZipArchive::new(File::open(bundle)?)?;
    let mut raw = String::new();
    {
        let profile_entry = archive.by_name("profile.toml").context("Falta profile.toml")?;
        if profile_entry.is_symlink() {
            bail!("profile.toml no puede ser un enlace simbólico");
        }
        profile_entry.take(64 * 1024).read_to_string(&mut raw)?;
    }
    if raw.is_empty() { bail!("profile.toml vacío"); }
    let profile: PlayerProfile = toml::from_str(&raw)?;
    validate_profile_metadata(&profile)?;
    // Storage may not exist on first import. Prepare only the caller's root;
    // check the particular profile and prepare staging after recovery locks it.
    fs::create_dir_all(profiles_dir).context("No se pudo preparar el directorio de perfiles")?;
    let root = profiles_dir.canonicalize().context("No se pudo resolver el directorio de perfiles")?;
    let _guard = import_tx::lock_and_recover(&root)?;
    let mut stage = import_tx::Stage::new(&root, &profile.id)?;
    stage.check_store(store)?;
    let mut next_store = store.clone();
    next_store.upsert(profile.clone());
    stage.copy_existing_saves().context("No se pudo preparar el respaldo de las partidas")?;
    stage.create_snapshot().context(
        "No se pudo completar el respaldo de las partidas. No se importó el perfil.",
    )?;
    extract_archive_safely(&mut archive, stage.next(), ZipExtractPolicy::PROFILE_STRICT)?;
    let manifest = scan_saves_manifest(&profile.id, &stage.next().join("saves"))?;
    save_baseline_manifest(stage.next(), &manifest)?;
    next_store.write_index(stage.next())?;
    stage.commit()?;
    *store = next_store;
    Ok(profile)
}

pub(crate) fn validate_profile_id(id: &str) -> Result<()> {
    // Keep the slug format emitted by PlayerProfile::new, including repeated hyphens.
    if id.is_empty() || id.len() > MAX_PROFILE_ID || !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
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
    fn a_long_nickname_still_gets_an_id_that_can_be_exported() {
        assert!(validate_profile_metadata(&PlayerProfile::new("a".repeat(65), 0)).is_ok());
        assert_eq!(PlayerProfile::new("a".repeat(64), 0).id, "a".repeat(64));
        let ids = ["", "b", "c"].map(|end| PlayerProfile::new("a".repeat(64) + end, 0).id);
        assert!(ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2]);
    }

    #[test]
    fn export_rejects_invalid_profile_id() {
        let mut p = PlayerProfile::new("Host (P1)", 0);
        p.id = "../escape".into();
        let tmp = std::env::temp_dir();
        assert!(export_tesselprofile_delta(&tmp, &p, &tmp.join("unused.zip")).is_err());
    }
}
