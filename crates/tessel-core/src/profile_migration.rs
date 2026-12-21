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

// El cambio de nombre se puede sustituir para simular un corte al publicar.
fn migrate_with(
    old: &Path,
    new: &Path,
    publish: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
) -> Result<LegacyMigration> {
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
}
