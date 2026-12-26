#![forbid(unsafe_code)]
//! Copia única de los perfiles que versiones anteriores guardaban en la carpeta temporal.
//! El origen nunca se modifica y el destino aparece completo, con un solo cambio de nombre.
use crate::authorized_backup::{copy_tree_except, ordinary, verify_tree_except};
use crate::profiles::{IMPORT_LOCK, ProfileStore, create_private_dir, lock_without_recovery};
use crate::reason::Because;
use crate::safe_store::{DamagedFileNotice, write_atomic_with};
use anyhow::{Result, ensure};
use std::fmt;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// Aviso tipado de apertura o migración de perfiles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MigrationNotice {
    Copied(PathBuf),
    BothHaveData(PathBuf),
    Untrusted(PathBuf),
    DamagedIndex(DamagedFileNotice),
}

/// Error tipado al migrar perfiles de versiones anteriores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MigrationError {
    ReadDirFailed(PathBuf),
    NoParentDir,
    CreateParentFailed(PathBuf),
    CopyInProgress,
    LegacyNotLocalDir,
    LegacyNotDir,
    LegacyInUse,
    PartialNotLocalDir,
    RemovePartialFailed,
    CopyFailed,
    VerifyFailed,
    TargetNotLocalDir,
    PublishFailed,
}

impl fmt::Display for MigrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadDirFailed(path) => write!(f, "No se puede leer {}", path.display()),
            Self::NoParentDir => f.write_str("La carpeta de perfiles no tiene carpeta superior"),
            Self::CreateParentFailed(path) => write!(f, "No se pudo crear {}", path.display()),
            Self::CopyInProgress => f.write_str("Otra ventana está copiando los perfiles"),
            Self::LegacyNotLocalDir => f.write_str("La ubicación anterior no es una carpeta local"),
            Self::LegacyNotDir => f.write_str("La ubicación anterior no es una carpeta"),
            Self::LegacyInUse => f.write_str("Los perfiles de la ubicación anterior están en uso; cierra la otra ventana"),
            Self::PartialNotLocalDir => f.write_str("La copia parcial no es una carpeta local"),
            Self::RemovePartialFailed => f.write_str("No se pudo descartar la copia interrumpida"),
            Self::CopyFailed => f.write_str("No se pudieron copiar los perfiles anteriores"),
            Self::VerifyFailed => f.write_str("La copia de los perfiles anteriores no coincide con el original"),
            Self::TargetNotLocalDir => f.write_str("La carpeta de perfiles no es una carpeta local"),
            Self::PublishFailed => f.write_str("No se pudo publicar la copia de los perfiles"),
        }
    }
}

impl std::error::Error for MigrationError {}

const MARKER: &str = "migracion-perfiles-v1.txt";
const PARTIAL: &str = ".migracion-perfiles-v1.parcial";
const LOCK: &str = ".migracion-perfiles-v1.lock";
// La caché de carátulas se regenera, y el bloqueo solo sirve en su propia carpeta.
const SKIP: &[&str] = &["cover-cache", IMPORT_LOCK];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegacyMigration {
    /// No hay datos en la ubicación anterior.
    NotNeeded,
    AlreadyDone,
    Copied,
    /// Hay datos en ambas ubicaciones: no se tocó ninguna.
    BothHaveData,
    /// Los datos anteriores no se pueden leer u otra cuenta pudo crearlos o modificarlos: no se copió nada.
    Untrusted,
}

pub fn migrate_legacy_profiles(old: &Path, new: &Path) -> Result<LegacyMigration> {
    migrate_with(old, new, is_ours, |from, to| fs::rename(from, to))
}

/// Carpeta temporal que usaban las versiones anteriores.
pub fn legacy_profiles_dir() -> PathBuf {
    std::env::temp_dir().join("tesselgg-public-sandbox-profiles")
}

#[derive(Debug, Clone, Default)]
pub struct OpenedProfiles {
    pub store: ProfileStore,
    pub notices: Vec<String>,
    pub typed_notices: Vec<MigrationNotice>,
    /// Partidas que un juego guardó durante una importación que no terminó.
    pub recovered: Vec<PathBuf>,
}

/// Copia primero los perfiles de la ubicación anterior. Si esa copia falla no se abre ni se
/// crea nada en la nueva, para que se pueda repetir.
/// Los avisos van aparte del resultado de cada operación para que ninguna los tape.
pub fn open_profiles(dir: &Path, legacy: Option<&Path>) -> Result<OpenedProfiles> {
    let mut notices = Vec::new();
    let mut typed_notices = Vec::new();
    if let Some(old) = legacy {
        match migrate_legacy_profiles(old, dir)? {
            LegacyMigration::NotNeeded | LegacyMigration::AlreadyDone => {}
            LegacyMigration::Copied => {
                typed_notices.push(MigrationNotice::Copied(old.to_path_buf()));
                notices.push(format!(
                    "Se copiaron los perfiles de {}; el original se conserva.",
                    old.display()
                ));
            }
            LegacyMigration::BothHaveData => {
                typed_notices.push(MigrationNotice::BothHaveData(old.to_path_buf()));
                notices.push(format!(
                    "Aviso: también hay perfiles en {}. No se mezclaron ni se modificaron.",
                    old.display()
                ));
            }
            LegacyMigration::Untrusted => {
                typed_notices.push(MigrationNotice::Untrusted(old.to_path_buf()));
                notices.push(format!(
                    "Aviso: hay perfiles de una versión anterior en {}. No se copiaron porque no se puede comprobar que solo tu cuenta los haya modificado. Siguen ahí, sin cambios.",
                    old.display()
                ));
            }
        }
    }
    let (loaded, recovered) = ProfileStore::open_with_recovered_saves(dir)?;
    if let Some(notice) = loaded.warning_notice {
        typed_notices.push(MigrationNotice::DamagedIndex(notice));
    }
    if let Some(warning) = loaded.warning {
        notices.push(format!("Aviso: {warning}"));
    }
    Ok(OpenedProfiles { store: loaded.value, notices, typed_notices, recovered })
}

fn has_entries(dir: &Path, skip: &[&str]) -> Result<bool> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e).because_with(|| MigrationError::ReadDirFailed(dir.to_path_buf())),
    };
    for entry in entries {
        let name = entry?.file_name();
        if !skip.iter().any(|s| name == *s) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Indica si solo la cuenta actual pudo escribir en `path` y, con `whole`, en todo su contenido.
/// La carpeta temporal puede ser común a todas las cuentas, también en Windows si se redirige.
#[cfg(unix)]
fn is_ours(path: &Path, whole: bool) -> Result<bool> {
    use std::os::unix::fs::MetadataExt;
    // Un archivo recién creado pertenece a la cuenta actual.
    let uid = tempfile::tempfile()?.metadata()?.uid();
    let absolute = std::path::absolute(path)?;
    let parent = absolute.parent().because(MigrationError::NoParentDir)?;
    Ok(trusted_parents(parent, uid, 40)? && only_written_by(&absolute, uid, whole)?)
}

// De arriba abajo: en una carpeta compartida con bit pegajoso también importa el dueño de cada hijo.
#[cfg(unix)]
fn trusted_parents(path: &Path, uid: u32, links: usize) -> std::io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    let mut current = PathBuf::new();
    for part in path.components() {
        current.push(part);
        let meta = fs::symlink_metadata(&current)?;
        if meta.uid() != uid && meta.uid() != 0 {
            return Ok(false);
        }
        if meta.is_symlink() {
            // En macOS /var y /tmp suelen ser enlaces del sistema.
            let target = fs::read_link(&current)?;
            current.pop();
            current.push(target);
            if links == 0 || !trusted_parents(&current, uid, links - 1)? {
                return Ok(false);
            }
        } else if !meta.is_dir() || (meta.mode() & 0o022 != 0 && meta.mode() & 0o1000 == 0) {
            return Ok(false);
        }
    }
    Ok(true)
}

// En Windows el propietario y los permisos no se pueden consultar sin `unsafe`: nunca se da por propia.
#[cfg(not(unix))]
fn is_ours(_path: &Path, whole: bool) -> Result<bool> {
    Ok(!whole)
}

// No sigue enlaces, y sus permisos no significan nada: los rechaza la copia. La escritura del grupo
// tampoco se admite: el propietario y el modo no revelan si otra cuenta de ese grupo cambió algo.
#[cfg(unix)]
fn only_written_by(path: &Path, uid: u32, whole: bool) -> std::io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    let meta = fs::symlink_metadata(path)?;
    if meta.uid() != uid || (!meta.is_symlink() && meta.mode() & 0o022 != 0) {
        return Ok(false);
    }
    if whole && meta.is_dir() {
        for entry in fs::read_dir(path)? {
            if !only_written_by(&entry?.path(), uid, true)? {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

// Un origen sin permiso de lectura no debe impedir que se abra la aplicación.
fn unless_denied(result: Result<bool>, denied: bool) -> Result<bool> {
    match result {
        Err(e)
            if e.chain()
                .find_map(|link| link.downcast_ref::<std::io::Error>())
                .is_some_and(|e| e.kind() == ErrorKind::PermissionDenied) =>
        {
            Ok(denied)
        }
        other => other,
    }
}

// Las pruebas sustituyen la comprobación del origen y simulan un corte al publicar.
fn migrate_with(
    old: &Path,
    new: &Path,
    is_ours: impl Fn(&Path, bool) -> Result<bool>,
    publish: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
) -> Result<LegacyMigration> {
    // Lo primero: después de copiar, el origen ya no importa aunque no se pueda leer.
    if new.join(MARKER).is_file() {
        return Ok(LegacyMigration::AlreadyDone);
    }
    match fs::symlink_metadata(old) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(LegacyMigration::NotNeeded),
        Ok(meta) if meta.is_symlink() => return Ok(LegacyMigration::Untrusted),
        _ => {}
    }
    // Antes de leerla: una carpeta ajena no debe impedir que se abra la aplicación.
    if !unless_denied(is_ours(old, false), false)? {
        return Ok(LegacyMigration::Untrusted);
    }
    match unless_denied(has_entries(old, SKIP), true) {
        Ok(false) => return Ok(LegacyMigration::NotNeeded),
        // En Windows no se va a copiar: ningún fallo del origen debe impedir que se abra la aplicación.
        Err(_) if cfg!(not(unix)) => return Ok(LegacyMigration::Untrusted),
        other => other?,
    };
    // En Windows se decide aquí, sin crear carpetas ni bloqueos.
    if cfg!(not(unix)) && !is_ours(old, true)? {
        return Ok(LegacyMigration::Untrusted);
    }
    let parent = new.parent().because(MigrationError::NoParentDir)?;
    fs::create_dir_all(parent).because_with(|| MigrationError::CreateParentFailed(parent.to_path_buf()))?;
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(parent.join(LOCK))?;
    crate::safe_store::try_lock(&lock).because(MigrationError::CopyInProgress)?;

    if new.join(MARKER).is_file() {
        return Ok(LegacyMigration::AlreadyDone);
    }
    if has_entries(new, &[])? {
        return Ok(LegacyMigration::BothHaveData);
    }
    if !unless_denied(is_ours(old, true), false)? {
        return Ok(LegacyMigration::Untrusted);
    }

    ensure!(
        ordinary(old).because(MigrationError::LegacyNotLocalDir)?.is_dir(),
        MigrationError::LegacyNotDir
    );
    let _source = lock_without_recovery(old)
        .because(MigrationError::LegacyInUse)?;
    let partial = parent.join(PARTIAL);
    match fs::symlink_metadata(&partial) {
        // Restos de una copia interrumpida: solo se descarta la copia, nunca el origen.
        Ok(_) => {
            ordinary(&partial).because(MigrationError::PartialNotLocalDir)?;
            fs::remove_dir_all(&partial).because(MigrationError::RemovePartialFailed)?;
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    // Privada desde antes de copiar y también al publicarla: nadie más puede entrar a su contenido.
    create_private_dir(&partial)?;
    copy_tree_except(old, &partial, SKIP).because(MigrationError::CopyFailed)?;
    verify_tree_except(old, &partial, SKIP)
        .because(MigrationError::VerifyFailed)?;
    write_atomic_with(&partial.join(MARKER), |out| {
        Ok(out.write_all("Perfiles copiados desde la ubicación anterior.\n".as_bytes())?)
    })?;
    match fs::symlink_metadata(new) {
        Ok(_) => {
            ordinary(new).because(MigrationError::TargetNotLocalDir)?;
            fs::remove_dir(new)?; // Solo funciona si sigue vacía.
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    publish(&partial, new).because(MigrationError::PublishFailed)?;
    Ok(LegacyMigration::Copied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;
    use crate::profiles::ProfileStore;
    use std::path::PathBuf;

    struct Fixture {
        _dir: tempfile::TempDir,
        old: PathBuf,
        new: PathBuf,
    }

    // Los permisos de la prueba no deben depender del umask de quien la ejecuta.
    #[cfg(unix)]
    fn make_private(path: &Path) -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
        if path.is_dir() {
            for entry in fs::read_dir(path)? {
                make_private(&entry?.path())?;
            }
        }
        Ok(())
    }

    // En Windows se da por propio el origen para probar la copia; en Unix se comprueba de verdad.
    fn migrate(old: &Path, new: &Path) -> Result<LegacyMigration> {
        migrate_with(old, new, trusted, |from, to| fs::rename(from, to))
    }

    fn trusted(path: &Path, whole: bool) -> Result<bool> {
        if cfg!(unix) { is_ours(path, whole) } else { Ok(true) }
    }

    #[cfg(not(unix))]
    #[test]
    fn en_windows_no_se_copia_y_el_original_se_conserva() -> Result<()> {
        let f = fixture()?;
        assert_eq!(migrate_legacy_profiles(&f.old, &f.new)?, LegacyMigration::Untrusted);
        assert!(!f.new.exists());
        assert!(f.old.join("host--p1-/saves/nivel/slot.dat").is_file());
        // Sin perfiles anteriores no hay nada que avisar.
        let empty = f.old.with_extension("vacia");
        fs::create_dir(&empty)?;
        assert_eq!(migrate_legacy_profiles(&empty, &f.new)?, LegacyMigration::NotNeeded);
        Ok(())
    }

    // Una versión anterior podía tener partidas sin haber escrito el índice.
    fn fixture() -> Result<Fixture> {
        let dir = tempfile::tempdir()?;
        let old = dir.path().join("temporal/perfiles");
        let new = dir.path().join("datos/TesselGG/profiles");
        let saves = old.join("host--p1-/saves/nivel");
        fs::create_dir_all(&saves)?;
        fs::write(saves.join("slot.dat"), b"partida")?;
        fs::create_dir(old.join("cover-cache"))?;
        fs::write(old.join("cover-cache/a.webp"), b"miniatura")?;
        fs::write(old.join(IMPORT_LOCK), b"")?;
        #[cfg(unix)]
        make_private(dir.path())?;
        Ok(Fixture { _dir: dir, old, new })
    }

    const SLOT: &str = "host--p1-/saves/nivel/slot.dat";

    #[test]
    fn copia_una_vez_conserva_el_original_y_el_identificador() -> Result<()> {
        let f = fixture()?;
        assert_eq!(migrate(&f.old, &f.new)?, LegacyMigration::Copied);
        assert_eq!(fs::read(f.new.join(SLOT))?, b"partida");
        assert_eq!(fs::read(f.old.join(SLOT))?, b"partida");
        assert!(!f.new.join("cover-cache").exists());
        let store = ProfileStore::open(&f.new)?;
        assert_eq!(store.value.profiles[0].id, "host--p1-");
        assert_eq!(store.value.profiles[0].nickname, "Host (P1)");

        fs::write(f.new.join(SLOT), b"avance nuevo")?;
        assert_eq!(migrate(&f.old, &f.new)?, LegacyMigration::AlreadyDone);
        assert_eq!(fs::read(f.new.join(SLOT))?, b"avance nuevo");
        Ok(())
    }

    #[test]
    fn una_copia_interrumpida_se_repite_completa() -> Result<()> {
        let f = fixture()?;
        let partial = f.new.parent().unwrap().join(PARTIAL);
        fs::create_dir_all(partial.join("host--p1-/saves"))?;
        fs::write(partial.join("host--p1-/saves/resto"), b"a medias")?;
        let cut = migrate_with(&f.old, &f.new, trusted, |_, _| Err(ErrorKind::PermissionDenied.into()));
        assert!(cut.is_err());
        assert!(!f.new.exists() && partial.is_dir());
        assert_eq!(fs::read(f.old.join(SLOT))?, b"partida");

        assert_eq!(migrate(&f.old, &f.new)?, LegacyMigration::Copied);
        assert_eq!(fs::read(f.new.join(SLOT))?, b"partida");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&f.new)?.permissions().mode() & 0o777, 0o700);
        }
        assert!(!f.new.join("host--p1-/saves/resto").exists());
        assert!(!partial.exists());
        Ok(())
    }

    #[test]
    fn no_mezcla_ni_pisa_un_destino_con_datos() -> Result<()> {
        let f = fixture()?;
        fs::create_dir_all(&f.new)?;
        fs::write(f.new.join("profiles.toml"), b"profiles = []")?;
        assert_eq!(migrate(&f.old, &f.new)?, LegacyMigration::BothHaveData);
        assert_eq!(fs::read(f.new.join("profiles.toml"))?, b"profiles = []");
        assert_eq!(fs::read_dir(&f.new)?.count(), 1);
        assert_eq!(fs::read(f.old.join(SLOT))?, b"partida");
        Ok(())
    }

    #[test]
    fn sin_datos_anteriores_no_crea_nada() -> Result<()> {
        let f = fixture()?;
        fs::remove_dir_all(f.old.join("host--p1-"))?;
        assert_eq!(migrate(&f.old, &f.new)?, LegacyMigration::NotNeeded);
        assert!(!f.new.parent().unwrap().exists());
        Ok(())
    }

    #[test]
    fn no_copia_mientras_otra_ventana_usa_el_origen() -> Result<()> {
        let f = fixture()?;
        let held = lock_without_recovery(&f.old)?.context("falta el bloqueo de prueba")?;
        assert!(migrate(&f.old, &f.new).is_err());
        assert!(!f.new.exists());
        drop(held);
        assert_eq!(migrate(&f.old, &f.new)?, LegacyMigration::Copied);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn un_antepasado_compartido_necesita_bit_pegajoso() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let f = fixture()?;
        let parent = f.old.parent().unwrap();
        for dir in [parent, parent.parent().unwrap()] {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o770))?;
            assert_eq!(migrate(&f.old, &f.new)?, LegacyMigration::Untrusted);
            assert!(!f.new.exists());
            fs::set_permissions(dir, fs::Permissions::from_mode(0o1777))?;
        }
        assert_eq!(migrate(&f.old, &f.new)?, LegacyMigration::Copied);
        assert_eq!(fs::read(f.new.join(SLOT))?, b"partida");
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn no_copia_datos_que_otra_cuenta_pudo_escribir() -> Result<()> {
        use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
        let f = fixture()?;
        let saves = f.old.join("host--p1-/saves");
        let slot = f.old.join(SLOT);
        // Escritura solo del grupo y solo de las demás cuentas.
        for (path, mode) in [
            (&f.old, 0o775),
            (&saves, 0o775),
            (&slot, 0o664),
            (&f.old, 0o757),
            (&saves, 0o757),
            (&slot, 0o646),
        ] {
            let original = fs::metadata(path)?.permissions();
            fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
            let result = migrate(&f.old, &f.new)?;
            assert_eq!(result, LegacyMigration::Untrusted, "{} {mode:o}", path.display());
            assert!(!f.new.exists());
            fs::set_permissions(path, original)?;
        }

        // Sin privilegios no se puede cambiar el propietario: se compara con otra cuenta.
        let uid = fs::metadata(&f.old)?.uid();
        assert!(only_written_by(&f.old, uid, true)?);
        assert!(!only_written_by(&f.old, uid + 1, false)?);
        let link = f.old.with_file_name("enlace");
        symlink(&f.old, &link)?;
        assert!(!only_written_by(&link, uid + 1, false)?);

        assert_eq!(migrate(&f.old, &f.new)?, LegacyMigration::Copied);
        assert_eq!(fs::read(f.new.join(SLOT))?, b"partida");
        Ok(())
    }
}
