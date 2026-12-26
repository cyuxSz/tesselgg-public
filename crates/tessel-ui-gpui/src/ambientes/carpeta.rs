//! Una carpeta abierta y comprobada. Mientras vive, todo se hace dentro de ella: cambiarla por un
//! enlace, a ella o a una de más arriba, a mitad de una lectura o una copia no lleva a otro sitio.

use std::{
    ffi::{OsStr, OsString},
    fs::{self, File},
    io,
    path::Path,
};

use crate::idioma::{self, Idioma};

pub(super) fn es_enlace(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const PUNTO_DE_REANALISIS: u32 = 0x400;
        if meta.file_attributes() & PUNTO_DE_REANALISIS != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}

fn revisar(meta: &fs::Metadata, idioma: Idioma) -> Result<(), String> {
    if es_enlace(meta) {
        return Err(idioma::ajustes::AMB_CARPETA_ENLACE.get(idioma).to_owned());
    }
    if !meta.is_dir() {
        return Err(idioma::ajustes::AMB_NO_ES_CARPETA.get(idioma).to_owned());
    }
    Ok(())
}

pub(super) struct Carpeta(sistema::Abierta);

impl Carpeta {
    /// `None` si aún no existe.
    pub(super) fn abrir(dir: &Path, idioma: Idioma) -> Result<Option<Self>, String> {
        let no_se_pudo =
            |error: io::Error| idioma::ajustes::amb_no_se_pudo_abrir(idioma, &error.to_string());
        // Esta primera mirada da el motivo claro; la que protege es la de la carpeta ya abierta.
        match fs::symlink_metadata(dir) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(no_se_pudo(error)),
            Ok(meta) => revisar(&meta, idioma)?,
        }
        let abierta = sistema::Abierta::abrir(dir).map_err(no_se_pudo)?;
        revisar(&abierta.metadata().map_err(no_se_pudo)?, idioma)?;
        Ok(Some(Self(abierta)))
    }

    /// Deja de leer poco después de pasar de `tope`: la carpeta puede tener cualquier cosa.
    pub(super) fn nombres(&self, tope: usize) -> io::Result<Vec<OsString>> {
        self.0.nombres(tope)
    }

    /// Abre un archivo normal para leerlo. Nunca sigue un enlace ni espera a una tubería.
    pub(super) fn leer(&self, nombre: &OsStr, idioma: Idioma) -> Result<File, String> {
        let enlace = || idioma::ajustes::AMB_ARCHIVO_ENLACE.get(idioma).to_owned();
        let no_se_pudo =
            |error: io::Error| idioma::ajustes::amb_no_se_pudo_leer(idioma, &error.to_string());
        let archivo = match self.0.leer(nombre) {
            Ok(archivo) => archivo,
            Err(error) if sistema::rechazo_enlace(&error) => return Err(enlace()),
            Err(error) => return Err(no_se_pudo(error)),
        };
        let meta = archivo.metadata().map_err(no_se_pudo)?;
        if es_enlace(&meta) {
            return Err(enlace());
        }
        if !meta.is_file() {
            return Err(idioma::ajustes::AMB_NO_ES_ARCHIVO.get(idioma).to_owned());
        }
        Ok(archivo)
    }

    /// Crea un archivo nuevo. No sigue enlaces ni pisa uno que ya esté.
    pub(super) fn crear(&self, nombre: &OsStr) -> io::Result<File> {
        self.0.crear(nombre)
    }

    /// Quita un `archivo` recién creado. Si otro programa puso el suyo con ese nombre, lo respeta.
    pub(super) fn descartar(&self, nombre: &OsStr, archivo: File) -> io::Result<()> {
        self.0.descartar(nombre, archivo)
    }
}

#[cfg(unix)]
mod sistema {
    use super::*;
    use rustix::{
        fs::{AtFlags, CWD, Dir, Mode, OFlags, fstat, openat, statat, unlinkat},
        io::Errno,
    };
    use std::os::unix::ffi::OsStrExt;

    /// Cada operación parte del descriptor de la carpeta, no de su ruta.
    pub(super) struct Abierta(File);

    impl Abierta {
        pub(super) fn abrir(dir: &Path) -> io::Result<Self> {
            let modo = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
            Ok(Self(openat(CWD, dir, modo, Mode::empty())?.into()))
        }

        pub(super) fn metadata(&self) -> io::Result<fs::Metadata> {
            self.0.metadata()
        }

        pub(super) fn nombres(&self, tope: usize) -> io::Result<Vec<OsString>> {
            let mut nombres = Vec::new();
            for entrada in Dir::read_from(&self.0)? {
                let entrada = entrada?;
                let nombre = entrada.file_name().to_bytes();
                if nombre != b"." && nombre != b".." {
                    nombres.push(OsStr::from_bytes(nombre).to_owned());
                }
                if nombres.len() > tope {
                    break;
                }
            }
            Ok(nombres)
        }

        pub(super) fn leer(&self, nombre: &OsStr) -> io::Result<File> {
            let modo = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
            Ok(openat(&self.0, nombre, modo, Mode::empty())?.into())
        }

        pub(super) fn crear(&self, nombre: &OsStr) -> io::Result<File> {
            let modo = OFlags::WRONLY
                | OFlags::CREATE
                | OFlags::EXCL
                | OFlags::NOFOLLOW
                | OFlags::CLOEXEC;
            Ok(openat(&self.0, nombre, modo, Mode::from_raw_mode(0o666))?.into())
        }

        pub(super) fn descartar(&self, nombre: &OsStr, archivo: File) -> io::Result<()> {
            let (suyo, actual) = (
                fstat(&archivo)?,
                statat(&self.0, nombre, AtFlags::SYMLINK_NOFOLLOW)?,
            );
            if (suyo.st_dev, suyo.st_ino) == (actual.st_dev, actual.st_ino) {
                unlinkat(&self.0, nombre, AtFlags::empty())?;
            }
            Ok(())
        }
    }

    /// El sistema se negó a abrir porque era un enlace.
    pub(super) fn rechazo_enlace(error: &io::Error) -> bool {
        // FreeBSD responde MLINK; los demás, LOOP.
        [Errno::LOOP, Errno::MLINK]
            .iter()
            .any(|errno| error.raw_os_error() == Some(errno.raw_os_error()))
    }
}

#[cfg(windows)]
mod sistema {
    use super::*;
    use std::{fs::OpenOptions, os::windows::fs::OpenOptionsExt};
    use tessel_win32_ffi::open_dir;

    const FILE_SHARE_READ: u32 = 0x1;
    const FILE_SHARE_WRITE: u32 = 0x2;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;

    /// Cada operación parte del descriptor de la carpeta, no de su ruta. Además se abre sin
    /// permitir que otros la borren o la renombren mientras tanto.
    pub(super) struct Abierta(File);

    impl Abierta {
        pub(super) fn abrir(dir: &Path) -> io::Result<Self> {
            let abierta = OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
                .open(dir)?;
            Ok(Self(abierta))
        }

        pub(super) fn metadata(&self) -> io::Result<fs::Metadata> {
            self.0.metadata()
        }

        pub(super) fn nombres(&self, tope: usize) -> io::Result<Vec<OsString>> {
            open_dir::names(&self.0, tope)
        }

        pub(super) fn leer(&self, nombre: &OsStr) -> io::Result<File> {
            open_dir::open(&self.0, nombre)
        }

        pub(super) fn crear(&self, nombre: &OsStr) -> io::Result<File> {
            open_dir::create(&self.0, nombre)
        }

        pub(super) fn descartar(&self, _: &OsStr, archivo: File) -> io::Result<()> {
            open_dir::discard(&archivo)
        }
    }

    /// Aquí los enlaces se abren sin seguirlos y se reconocen por sus datos.
    pub(super) fn rechazo_enlace(_: &io::Error) -> bool {
        false
    }
}
