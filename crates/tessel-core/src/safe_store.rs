#![forbid(unsafe_code)]
//! Lectura y escritura comunes de los archivos de datos del usuario.
//! Un guardado deja siempre el archivo anterior o el nuevo, nunca uno a medias, y un
//! archivo ilegible se aparta con otro nombre antes de usar valores iniciales.
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Valor cargado y, si hubo que apartar un archivo dañado, el aviso para mostrar.
#[derive(Debug, Clone, Default)]
pub struct Loaded<T> {
    pub value: T,
    pub warning: Option<String>,
}

/// Escribe en un temporal vecino y lo publica solo si `write` termina bien.
pub fn write_atomic_with<R>(file: &Path, write: impl FnOnce(&mut File) -> Result<R>) -> Result<R> {
    let parent = match file.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent).with_context(|| format!("No se pudo crear {}", parent.display()))?;
    let previous = match fs::symlink_metadata(file) {
        Ok(meta) => Some(meta),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e).with_context(|| format!("No se pudo comprobar {}", file.display())),
    };
    if let Some(meta) = &previous {
        // Publicar encima reemplazaría el enlace en vez del archivo al que apunta.
        ensure!(!meta.is_symlink(), "No se guarda sobre un enlace: {}", file.display());
    }
    let mut temp = tempfile::Builder::new()
        .prefix(".tesselgg-")
        .suffix(".tmp")
        .tempfile_in(parent)
        .with_context(|| format!("No se pudo preparar el guardado de {}", file.display()))?;
    let result = write(temp.as_file_mut())?;
    #[cfg(unix)]
    if let Some(meta) = &previous {
        temp.as_file().set_permissions(meta.permissions())?;
    }
    temp.as_file().sync_all()?;
    temp.persist(file)
        .map_err(|e| e.error)
        .with_context(|| format!("No se pudo guardar {}", file.display()))?;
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
        Err(e) => return Err(e).with_context(|| format!("No se puede leer {}", file.display())),
    };
    if let Some(value) = std::str::from_utf8(&raw).ok().and_then(|raw| toml::from_str(raw).ok()) {
        return Ok(Loaded { value, warning: None });
    }
    let aside = set_aside(file)?;
    Ok(Loaded {
        value: T::default(),
        warning: Some(format!(
            "{} estaba dañado. Se conservó como {}.",
            file.display(),
            aside.display()
        )),
    })
}

fn set_aside(file: &Path) -> Result<PathBuf> {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut name = file.file_name().context("Falta el nombre del archivo")?.to_owned();
    name.push(format!(".danado-{secs}-{:016x}", rand::random::<u64>()));
    let aside = file.with_file_name(name);
    fs::rename(file, &aside)
        .with_context(|| format!("No se pudo apartar el archivo dañado {}", file.display()))?;
    Ok(aside)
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
