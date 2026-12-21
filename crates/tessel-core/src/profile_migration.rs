#![forbid(unsafe_code)]
//! Copia única de los perfiles que versiones anteriores guardaban en la carpeta temporal.
//! El origen nunca se modifica y el destino aparece completo, con un solo cambio de nombre.
use crate::authorized_backup::{copy_tree_except, ordinary, verify_tree_except};
use crate::profiles::{IMPORT_LOCK, lock_without_recovery};
use crate::safe_store::write_atomic_with;
use anyhow::{Context, Result, ensure};
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::Path;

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
    /// Otra cuenta del equipo pudo crear o modificar los datos anteriores: no se copió nada.
    Untrusted,
}

pub fn migrate_legacy_profiles(old: &Path, new: &Path) -> Result<LegacyMigration> {
    migrate_with(old, new, |from, to| fs::rename(from, to))
}

fn has_entries(dir: &Path, skip: &[&str]) -> Result<bool> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e).with_context(|| format!("No se puede leer {}", dir.display())),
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
/// En Unix la carpeta temporal es común a todas las cuentas; en Windows debe estar en la carpeta personal.
#[cfg(unix)]
fn is_ours(path: &Path, whole: bool) -> Result<bool> {
    use std::os::unix::fs::MetadataExt;
    if matches!(fs::symlink_metadata(path), Err(e) if e.kind() == ErrorKind::NotFound) {
        return Ok(true);
    }
    // Un archivo recién creado pertenece a la cuenta actual.
    let uid = tempfile::tempfile()?.metadata()?.uid();
    Ok(only_written_by(path, uid, whole)?)
}

// La carpeta temporal se puede redirigir a una ubicación compartida: solo se acepta dentro de la
// carpeta personal, donde Windows impide escribir a las demás cuentas sin privilegios.
#[cfg(not(unix))]
fn is_ours(path: &Path, _whole: bool) -> Result<bool> {
    if matches!(fs::symlink_metadata(path), Err(e) if e.kind() == ErrorKind::NotFound) {
        return Ok(true);
    }
    Ok(std::env::home_dir().is_some_and(|home| inside(path, &home)))
}

// Compara las rutas reales: un enlace que sale de `root` queda fuera.
#[cfg(not(unix))]
fn inside(path: &Path, root: &Path) -> bool {
    match (fs::canonicalize(path), fs::canonicalize(root)) {
        (Ok(path), Ok(root)) => path != root && path.starts_with(root),
        _ => false,
    }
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

// El cambio de nombre se puede sustituir para simular un corte al publicar.
fn migrate_with(
    old: &Path,
    new: &Path,
    publish: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
) -> Result<LegacyMigration> {
    // Antes de leerla: una carpeta ajena no debe impedir que se abra la aplicación.
    if !is_ours(old, false)? {
        return Ok(LegacyMigration::Untrusted);
    }
    if !has_entries(old, SKIP)? {
        return Ok(LegacyMigration::NotNeeded);
    }
    let parent = new.parent().context("La carpeta de perfiles no tiene carpeta superior")?;
    fs::create_dir_all(parent).with_context(|| format!("No se pudo crear {}", parent.display()))?;
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(parent.join(LOCK))?;
    lock.try_lock().context("Otra ventana está copiando los perfiles")?;

    if new.join(MARKER).is_file() {
        return Ok(LegacyMigration::AlreadyDone);
    }
    if has_entries(new, &[])? {
        return Ok(LegacyMigration::BothHaveData);
    }
    if !is_ours(old, true)? {
        return Ok(LegacyMigration::Untrusted);
    }

    ensure!(
        ordinary(old).context("La ubicación anterior no es una carpeta local")?.is_dir(),
        "La ubicación anterior no es una carpeta"
    );
    let _source = lock_without_recovery(old)
        .context("Los perfiles de la ubicación anterior están en uso; cierra la otra ventana")?;
    let partial = parent.join(PARTIAL);
    match fs::symlink_metadata(&partial) {
        // Restos de una copia interrumpida: solo se descarta la copia, nunca el origen.
        Ok(_) => {
            ordinary(&partial).context("La copia parcial no es una carpeta local")?;
            fs::remove_dir_all(&partial).context("No se pudo descartar la copia interrumpida")?;
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    fs::create_dir(&partial)?;
    copy_tree_except(old, &partial, SKIP).context("No se pudieron copiar los perfiles anteriores")?;
    verify_tree_except(old, &partial, SKIP)
        .context("La copia de los perfiles anteriores no coincide con el original")?;
    write_atomic_with(&partial.join(MARKER), |out| {
        Ok(out.write_all("Perfiles copiados desde la ubicación anterior.\n".as_bytes())?)
    })?;
    match fs::symlink_metadata(new) {
        Ok(_) => {
            ordinary(new).context("La carpeta de perfiles no es una carpeta local")?;
            fs::remove_dir(new)?; // Solo funciona si sigue vacía.
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    publish(&partial, new).context("No se pudo publicar la copia de los perfiles")?;
    Ok(LegacyMigration::Copied)
}

#[cfg(test)]
mod tests {
    use super::*;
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

    #[cfg(not(unix))]
    #[test]
    fn en_windows_solo_se_acepta_la_carpeta_personal() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (home, shared) = (dir.path().join("ana"), dir.path().join("ana-compartida"));
        fs::create_dir_all(home.join("temp/perfiles"))?;
        fs::create_dir_all(shared.join("perfiles"))?;
        assert!(inside(&home.join("temp/perfiles"), &home));
        assert!(!inside(&shared.join("perfiles"), &home));
        assert!(!inside(&home.join("temp/../../ana-compartida/perfiles"), &home));
        assert!(!inside(&home, &home));
        assert!(!inside(&home.join("no-existe"), &home));

        // Una carpeta real fuera de la carpeta personal no se copia.
        let windows = std::env::var_os("SystemRoot").context("Falta SystemRoot")?;
        let new = dir.path().join("nuevos");
        let result = migrate_legacy_profiles(Path::new(&windows), &new)?;
        assert_eq!(result, LegacyMigration::Untrusted);
        assert!(!new.exists());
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
        make_private(&old)?;
        Ok(Fixture { _dir: dir, old, new })
    }

    const SLOT: &str = "host--p1-/saves/nivel/slot.dat";

    #[test]
    fn copia_una_vez_conserva_el_original_y_el_identificador() -> Result<()> {
        let f = fixture()?;
        assert_eq!(migrate_legacy_profiles(&f.old, &f.new)?, LegacyMigration::Copied);
        assert_eq!(fs::read(f.new.join(SLOT))?, b"partida");
        assert_eq!(fs::read(f.old.join(SLOT))?, b"partida");
        assert!(!f.new.join("cover-cache").exists());
        let store = ProfileStore::open(&f.new)?;
        assert_eq!(store.value.profiles[0].id, "host--p1-");
        assert_eq!(store.value.profiles[0].nickname, "Host (P1)");

        fs::write(f.new.join(SLOT), b"avance nuevo")?;
        assert_eq!(migrate_legacy_profiles(&f.old, &f.new)?, LegacyMigration::AlreadyDone);
        assert_eq!(fs::read(f.new.join(SLOT))?, b"avance nuevo");
        Ok(())
    }

    #[test]
    fn una_copia_interrumpida_se_repite_completa() -> Result<()> {
        let f = fixture()?;
        let partial = f.new.parent().unwrap().join(PARTIAL);
        fs::create_dir_all(partial.join("host--p1-/saves"))?;
        fs::write(partial.join("host--p1-/saves/resto"), b"a medias")?;
        let cut = migrate_with(&f.old, &f.new, |_, _| Err(ErrorKind::PermissionDenied.into()));
        assert!(cut.is_err());
        assert!(!f.new.exists() && partial.is_dir());
        assert_eq!(fs::read(f.old.join(SLOT))?, b"partida");

        assert_eq!(migrate_legacy_profiles(&f.old, &f.new)?, LegacyMigration::Copied);
        assert_eq!(fs::read(f.new.join(SLOT))?, b"partida");
        assert!(!f.new.join("host--p1-/saves/resto").exists());
        assert!(!partial.exists());
        Ok(())
    }

    #[test]
    fn no_mezcla_ni_pisa_un_destino_con_datos() -> Result<()> {
        let f = fixture()?;
        fs::create_dir_all(&f.new)?;
        fs::write(f.new.join("profiles.toml"), b"profiles = []")?;
        assert_eq!(migrate_legacy_profiles(&f.old, &f.new)?, LegacyMigration::BothHaveData);
        assert_eq!(fs::read(f.new.join("profiles.toml"))?, b"profiles = []");
        assert_eq!(fs::read_dir(&f.new)?.count(), 1);
        assert_eq!(fs::read(f.old.join(SLOT))?, b"partida");
        Ok(())
    }

    #[test]
    fn sin_datos_anteriores_no_crea_nada() -> Result<()> {
        let f = fixture()?;
        fs::remove_dir_all(f.old.join("host--p1-"))?;
        assert_eq!(migrate_legacy_profiles(&f.old, &f.new)?, LegacyMigration::NotNeeded);
        assert!(!f.new.parent().unwrap().exists());
        Ok(())
    }

    #[test]
    fn no_copia_mientras_otra_ventana_usa_el_origen() -> Result<()> {
        let f = fixture()?;
        let held = lock_without_recovery(&f.old)?.context("falta el bloqueo de prueba")?;
        assert!(migrate_legacy_profiles(&f.old, &f.new).is_err());
        assert!(!f.new.exists());
        drop(held);
        assert_eq!(migrate_legacy_profiles(&f.old, &f.new)?, LegacyMigration::Copied);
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
            let result = migrate_legacy_profiles(&f.old, &f.new)?;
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

        assert_eq!(migrate_legacy_profiles(&f.old, &f.new)?, LegacyMigration::Copied);
        assert_eq!(fs::read(f.new.join(SLOT))?, b"partida");
        Ok(())
    }
}
