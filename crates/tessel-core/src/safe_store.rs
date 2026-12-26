#![forbid(unsafe_code)]
//! Lectura y escritura comunes de los archivos de datos del usuario.
//! Un guardado deja siempre el archivo anterior o el nuevo, nunca uno a medias, y un
//! archivo ilegible se aparta con otro nombre antes de usar valores iniciales.
use anyhow::{Result, ensure};

use crate::reason::Because;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::fmt;
use std::fs::{self, File, TryLockError};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Error tipado de las operaciones de guardado seguro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SafeStoreError {
    LockIsSymlink(PathBuf),
    LockBusy,
    CreateDirFailed(PathBuf),
    CheckFileFailed(PathBuf),
    AlreadyExists(PathBuf),
    SaveOverSymlink(PathBuf),
    PrepareSaveFailed(PathBuf),
    SaveFailed(PathBuf),
    ReadFailed(PathBuf),
    MissingFileName,
    SetAsideFailed(PathBuf),
}

impl fmt::Display for SafeStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LockIsSymlink(path) => write!(f, "{} es un enlace", path.display()),
            Self::LockBusy => f.write_str("otra ventana del programa los está usando"),
            Self::CreateDirFailed(path) => write!(f, "No se pudo crear {}", path.display()),
            Self::CheckFileFailed(path) => write!(f, "No se pudo comprobar {}", path.display()),
            Self::AlreadyExists(path) => write!(f, "Ya existe {}. Elige otro nombre", path.display()),
            Self::SaveOverSymlink(path) => write!(f, "No se guarda sobre un enlace: {}", path.display()),
            Self::PrepareSaveFailed(path) => write!(f, "No se pudo preparar el guardado de {}", path.display()),
            Self::SaveFailed(path) => write!(f, "No se pudo guardar {}", path.display()),
            Self::ReadFailed(path) => write!(f, "No se puede leer {}", path.display()),
            Self::MissingFileName => f.write_str("Falta el nombre del archivo"),
            Self::SetAsideFailed(path) => write!(f, "No se pudo apartar el archivo dañado {}", path.display()),
        }
    }
}

impl std::error::Error for SafeStoreError {}

/// Aviso tipado cuando un archivo dañado se aparta con otro nombre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamagedFileNotice {
    pub file: PathBuf,
    pub aside: PathBuf,
}

impl fmt::Display for DamagedFileNotice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} estaba dañado. Se conservó como {}.",
            self.file.display(),
            self.aside.display()
        )
    }
}

/// Valor cargado y, si hubo que apartar un archivo dañado, el aviso para mostrar.
#[derive(Debug, Clone, Default)]
pub struct Loaded<T> {
    pub value: T,
    pub warning: Option<String>,
    pub warning_notice: Option<DamagedFileNotice>,
}

/// Toma el candado sin esperar.
#[cfg(not(test))]
pub(crate) fn try_lock(file: &File) -> Result<(), TryLockError> {
    file.try_lock()
}

/// Otras pruebas abren procesos. Hasta que cada uno arranca de verdad, que puede ser un momento
/// después de que vuelva `spawn`, tiene una copia de los archivos abiertos y sus candados siguen
/// tomados: aquí se espera un poco.
#[cfg(test)]
pub(crate) fn try_lock(file: &File) -> Result<(), TryLockError> {
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Err(TryLockError::WouldBlock) if start.elapsed() < Duration::from_millis(500) => {
                thread::sleep(Duration::from_millis(5));
            }
            result => return result,
        }
    }
}

/// Bloqueo entre ventanas del programa. Dura lo que dure el archivo devuelto, también si el
/// programa se corta. Espera como mucho `wait` y no escribe nada en `path`.
pub fn lock_file(path: &Path, wait: Duration) -> io::Result<File> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if fs::symlink_metadata(path).is_ok_and(|meta| meta.is_symlink()) {
        return Err(io::Error::other(SafeStoreError::LockIsSymlink(path.to_path_buf())));
    }
    let file = File::options().read(true).write(true).create(true).truncate(false).open(path)?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) if start.elapsed() < wait => {
                thread::sleep(Duration::from_millis(10));
            }
            Err(TryLockError::WouldBlock) => {
                return Err(io::Error::new(ErrorKind::TimedOut, SafeStoreError::LockBusy));
            }
            Err(TryLockError::Error(error)) => return Err(error),
        }
    }
}

/// Escribe en un temporal vecino y lo publica solo si `write` termina bien.
pub fn write_atomic_with<R>(file: &Path, write: impl FnOnce(&mut File) -> Result<R>) -> Result<R> {
    publish(file, true, write)
}

/// Lo mismo, pero falla si `file` ya existe, también si aparece mientras se escribe.
pub fn create_with<R>(file: &Path, write: impl FnOnce(&mut File) -> Result<R>) -> Result<R> {
    publish(file, false, write)
}

/// Sin `replace` falla si `file` ya existe, también si aparece mientras se escribe.
pub(crate) fn publish<R>(file: &Path, replace: bool, write: impl FnOnce(&mut File) -> Result<R>) -> Result<R> {
    let taken = || SafeStoreError::AlreadyExists(file.to_path_buf());
    let parent = match file.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent).because_with(|| SafeStoreError::CreateDirFailed(parent.to_path_buf()))?;
    let previous = match fs::symlink_metadata(file) {
        Ok(meta) => Some(meta),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e).because_with(|| SafeStoreError::CheckFileFailed(file.to_path_buf())),
    };
    ensure!(replace || previous.is_none(), taken());
    if let Some(meta) = &previous {
        // Publicar encima reemplazaría el enlace en vez del archivo al que apunta.
        ensure!(!meta.is_symlink(), SafeStoreError::SaveOverSymlink(file.to_path_buf()));
    }
    let mut temp = tempfile::Builder::new()
        .prefix(".tesselgg-")
        .suffix(".tmp")
        .tempfile_in(parent)
        .because_with(|| SafeStoreError::PrepareSaveFailed(file.to_path_buf()))?;
    let result = write(temp.as_file_mut())?;
    #[cfg(unix)]
    if let Some(meta) = &previous {
        temp.as_file().set_permissions(meta.permissions())?;
    }
    temp.as_file().sync_all()?;
    let published = if replace { temp.persist(file) } else { temp.persist_noclobber(file) };
    published.map_err(|e| e.error).because_with(|| {
        if !replace && fs::symlink_metadata(file).is_ok() {
            taken()
        } else {
            SafeStoreError::SaveFailed(file.to_path_buf())
        }
    })?;
    Ok(result)
}

pub fn save_toml<T: Serialize>(file: &Path, value: &T) -> Result<()> {
    let raw = toml::to_string_pretty(value)?;
    write_atomic_with(file, |out| Ok(out.write_all(raw.as_bytes())?))
}

/// Un archivo ausente da el valor inicial. Uno ilegible se aparta y se avisa. Un error
/// de lectura (permisos, disco) se devuelve: no demuestra que el contenido esté dañado.
pub fn load_toml<T: DeserializeOwned + Default>(file: &Path) -> Result<Loaded<T>> {
    let raw = match fs::read(file) {
        Ok(raw) => raw,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Loaded::default()),
        Err(e) => return Err(e).because_with(|| SafeStoreError::ReadFailed(file.to_path_buf())),
    };
    if let Some(value) = std::str::from_utf8(&raw).ok().and_then(|raw| toml::from_str(raw).ok()) {
        return Ok(Loaded { value, warning: None, warning_notice: None });
    }
    let aside = set_aside(file)?;
    let notice = DamagedFileNotice { file: file.to_path_buf(), aside };
    Ok(Loaded {
        value: T::default(),
        warning: Some(notice.to_string()),
        warning_notice: Some(notice),
    })
}

fn set_aside(file: &Path) -> Result<PathBuf> {
    let aside = aside_name(file)?;
    fs::rename(file, &aside)
        .because_with(|| SafeStoreError::SetAsideFailed(file.to_path_buf()))?;
    Ok(aside)
}

/// Deja una copia de `raw`, lo que había en `file`, con el nombre de los dañados. El original sigue en
/// su sitio: es para cuando solo se estropeó una parte y el resto se vuelve a guardar.
pub(crate) fn copy_aside(file: &Path, raw: &[u8]) -> Result<PathBuf> {
    let aside = aside_name(file)?;
    create_with(&aside, |out| Ok(out.write_all(raw)?))
        .because_with(|| SafeStoreError::SetAsideFailed(file.to_path_buf()))?;
    Ok(aside)
}

fn aside_name(file: &Path) -> Result<PathBuf> {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut name = file.file_name().because(SafeStoreError::MissingFileName)?.to_owned();
    name.push(format!(".danado-{secs}-{:016x}", rand::random::<u64>()));
    Ok(file.with_file_name(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use crate::library::GameLibrary;
    use anyhow::bail;

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn el_bloqueo_es_de_uno_solo_y_se_suelta_al_cerrar() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("nueva").join("a.lock");
        let held = lock_file(&path, Duration::ZERO)?;
        assert_eq!(lock_file(&path, Duration::ZERO).unwrap_err().kind(), ErrorKind::TimedOut);
        drop(held);
        lock_file(&path, Duration::from_millis(500))?;
        // Un archivo donde va la carpeta: no hay bloqueo, y se dice.
        assert!(lock_file(&path.join("b.lock"), Duration::ZERO).is_err());
        Ok(())
    }

    #[test]
    fn publicar_sin_reemplazar_respeta_lo_que_aparezca_a_ultima_hora() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("ana.tesselprofile");
        let late = publish(&file, false, |out| {
            out.write_all(b"exportado")?;
            // Otro programa crea el archivo después de comprobar que no existía.
            Ok(fs::write(&file, b"ajeno")?)
        });
        assert!(late.unwrap_err().to_string().contains("Ya existe"));
        assert_eq!(fs::read(&file)?, b"ajeno");
        // Si ya estaba, ni siquiera se empieza a escribir.
        assert!(publish(&file, false, |_| -> Result<()> { panic!("no debe escribir") }).is_err());
        assert_eq!(names(dir.path()), ["ana.tesselprofile"]);
        let new = dir.path().join("beto.tesselprofile");
        publish(&new, false, |out| Ok(out.write_all(b"exportado")?))?;
        assert_eq!(fs::read(&new)?, b"exportado");
        assert_eq!(names(dir.path()), ["ana.tesselprofile", "beto.tesselprofile"]);
        Ok(())
    }

    #[test]
    fn un_guardado_interrumpido_conserva_el_archivo_anterior() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("library.toml");
        fs::write(&file, b"anterior")?;
        let failed: Result<()> = write_atomic_with(&file, |out| {
            out.write_all(b"a medias")?;
            bail!("corte simulado")
        });
        assert!(failed.is_err());
        assert_eq!(fs::read(&file)?, b"anterior");
        assert_eq!(names(dir.path()), ["library.toml"]);
        write_atomic_with(&file, |out| Ok(out.write_all(b"nuevo")?))?;
        assert_eq!(fs::read(&file)?, b"nuevo");
        assert_eq!(names(dir.path()), ["library.toml"]);
        Ok(())
    }

    #[test]
    fn un_toml_danado_se_aparta_y_guardar_despues_no_lo_pisa() -> Result<()> {
        for damaged in [&b"incompleto = ["[..], &b"\xff\xfe"[..]] {
            let dir = tempfile::tempdir()?;
            let config = dir.path().join("tesselgg_config.toml");
            let library = dir.path().join("library.toml");
            fs::write(&config, damaged)?;
            fs::write(&library, damaged)?;
            let loaded_config = AppConfig::load(&config)?;
            let loaded_library = GameLibrary::load(&library)?;
            assert!(loaded_config.warning.is_some() && loaded_library.warning.is_some());
            loaded_config.value.save(&config)?;
            loaded_library.value.save(&library)?;
            let aside: Vec<_> =
                names(dir.path()).into_iter().filter(|n| n.contains(".danado-")).collect();
            assert_eq!(aside.len(), 2);
            for name in aside {
                assert_eq!(fs::read(dir.path().join(name))?, damaged);
            }
            assert!(AppConfig::load(&config)?.warning.is_none());
            assert!(GameLibrary::load(&library)?.warning.is_none());
        }
        Ok(())
    }

    #[test]
    fn un_error_de_lectura_no_se_confunde_con_un_archivo_vacio() -> Result<()> {
        let dir = tempfile::tempdir()?;
        assert!(GameLibrary::load(&dir.path().join("ausente.toml"))?.warning.is_none());
        let occupied = dir.path().join("library.toml");
        fs::create_dir(&occupied)?;
        assert!(GameLibrary::load(&occupied).is_err());
        assert!(occupied.is_dir());
        Ok(())
    }
}
