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
    /// Los datos anteriores no se pueden leer u otra cuenta pudo crearlos o modificarlos: no se copió nada.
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
/// La carpeta temporal puede ser común a todas las cuentas, también en Windows si se redirige.
#[cfg(unix)]
fn is_ours(path: &Path, whole: bool) -> Result<bool> {
    use std::os::unix::fs::MetadataExt;
    // Un archivo recién creado pertenece a la cuenta actual.
    let uid = tempfile::tempfile()?.metadata()?.uid();
    Ok(only_written_by(path, uid, whole)?)
}

#[cfg(not(unix))]
fn is_ours(path: &Path, whole: bool) -> Result<bool> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_symlink() || !tessel_win32_ffi::file_access::only_we_can_write(path) {
        return Ok(false);
    }
    if whole && meta.is_dir() {
        for entry in fs::read_dir(path)? {
            if !is_ours(&entry?.path(), true)? {
                return Ok(false);
            }
        }
    } else if whole {
        // Un archivo que no se puede leer detendría la copia.
        File::open(path)?;
    }
    Ok(true)
}

/// Mientras siga abierta, Windows no deja borrar, renombrar ni sustituir la carpeta ni las que la
/// contienen: lo que se comprueba es lo que se copia.
#[cfg(windows)]
fn hold(dir: &Path) -> std::io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARE_READ_WRITE: u32 = 0x3;
    const BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    File::options()
        .read(true)
        .share_mode(SHARE_READ_WRITE)
        .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
        .open(dir)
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
            if e.downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == ErrorKind::PermissionDenied) =>
        {
            Ok(denied)
        }
        other => other,
    }
}

// El cambio de nombre se puede sustituir para simular un corte al publicar.
fn migrate_with(
    old: &Path,
    new: &Path,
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
    // La ruta real no pasa por enlaces que otra cuenta pudiera redirigir durante la copia.
    #[cfg(windows)]
    let (real, _held) = match fs::canonicalize(old).and_then(|real| Ok((hold(&real)?, real))) {
        Ok((held, real)) => (real, held),
        Err(e) if e.kind() == ErrorKind::PermissionDenied => return Ok(LegacyMigration::Untrusted),
        Err(e) => return Err(e).with_context(|| format!("No se puede abrir {}", old.display())),
    };
    #[cfg(windows)]
    let old = real.as_path();
    // Antes de leerla: una carpeta ajena no debe impedir que se abra la aplicación.
    if !unless_denied(is_ours(old, false), false)? {
        return Ok(LegacyMigration::Untrusted);
    }
    if !unless_denied(has_entries(old, SKIP), true)? {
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
    if !unless_denied(is_ours(old, true), false)? {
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

    #[cfg(windows)]
    fn icacls(path: &Path, args: &[&str]) -> Result<()> {
        let out = std::process::Command::new("icacls").arg(path).args(args).output()?;
        ensure!(out.status.success(), "icacls: {}", String::from_utf8_lossy(&out.stdout));
        Ok(())
    }

    // Los permisos heredados de la carpeta temporal dependen del equipo.
    #[cfg(windows)]
    fn make_private(path: &Path) -> Result<()> {
        let user = format!("{}\\{}", std::env::var("USERDOMAIN")?, std::env::var("USERNAME")?);
        icacls(path, &["/inheritance:r", "/grant:r", &format!("{user}:(OI)(CI)F")])
    }

    // *S-1-1-0 es «Todos» en cualquier idioma.
    #[cfg(windows)]
    #[test]
    fn en_windows_no_se_copia_lo_que_otra_cuenta_pudo_cambiar() -> Result<()> {
        for (shared, rights) in [
            ("", "(M)"),
            ("host--p1-/saves/nivel/slot.dat", "(W)"),
            ("host--p1-/saves", "(WDAC)"),
        ] {
            let f = fixture()?;
            icacls(&f.old.join(shared), &["/grant", &format!("*S-1-1-0:{rights}")])?;
            assert_eq!(migrate_legacy_profiles(&f.old, &f.new)?, LegacyMigration::Untrusted, "{shared}");
            assert!(!f.new.exists());
        }
        // Un archivo que no se puede leer no impide abrir la aplicación.
        let f = fixture()?;
        let slot = f.old.join("host--p1-/saves/nivel/slot.dat");
        icacls(&slot, &["/deny", "*S-1-1-0:(RD)"])?;
        assert_eq!(migrate_legacy_profiles(&f.old, &f.new)?, LegacyMigration::Untrusted);

        // La carpeta comprobada no se puede cambiar por otra, ni moviendo la que la contiene.
        let f = fixture()?;
        let result = migrate_with(&f.old, &f.new, |from, to| {
            assert!(fs::rename(&f.old, f.old.with_extension("otra")).is_err());
            let parent = f.old.parent().expect("tiene carpeta superior");
            assert!(fs::rename(parent, parent.with_extension("otra")).is_err());
            fs::rename(from, to)
        })?;
        assert_eq!(result, LegacyMigration::Copied);

        // Que otras cuentas puedan leer no impide la copia.
        let f = fixture()?;
        icacls(&f.old, &["/grant", "*S-1-1-0:(OI)(CI)(RX)"])?;
        assert_eq!(migrate_legacy_profiles(&f.old, &f.new)?, LegacyMigration::Copied);
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn un_origen_ilegible_no_impide_abrir_los_perfiles() -> Result<()> {
        let f = fixture()?;
        icacls(&f.old, &["/inheritance:r"])?;
        let before = migrate_legacy_profiles(&f.old, &f.new);
        icacls(&f.old, &["/reset"])?;
        assert_eq!(before?, LegacyMigration::Untrusted);
        assert_eq!(migrate_legacy_profiles(&f.old, &f.new)?, LegacyMigration::Copied);
        icacls(&f.old, &["/inheritance:r"])?;
        let after = migrate_legacy_profiles(&f.old, &f.new);
        icacls(&f.old, &["/reset"])?;
        assert_eq!(after?, LegacyMigration::AlreadyDone);
        Ok(())
    }

    // Una versión anterior podía tener partidas sin haber escrito el índice.
    fn fixture() -> Result<Fixture> {
        let dir = tempfile::tempdir()?;
        #[cfg(windows)]
        make_private(dir.path())?;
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
