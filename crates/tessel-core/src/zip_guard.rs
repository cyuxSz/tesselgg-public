#![forbid(unsafe_code)]
use anyhow::{Result, bail};

use crate::reason::Because;
use crate::security::is_reparse_or_symlink;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fmt;
use std::fs::File;
use std::io::{Read, Seek};
use std::path::{Component, Path, PathBuf};
use zip::ZipArchive;

/// Error tipado al validar o extraer paquetes ZIP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZipGuardError {
    TooManySaveFiles { name: String, max_files: usize },
    EntryTooLarge { name: String, size: u64, max_entry_bytes: u64 },
    TotalTooLarge { name: String, total: u64, max_total_bytes: u64 },
    TooManyEntries,
    OverlappingCheckFailed,
    OverlappingEntries,
    ReadEntryNameFailed,
    SymlinkForbidden,
    ZipSlip(String),
    InvalidPath,
    ZipBombBlocked,
    PathEscape,
    ExtractionCapExceeded,
}

impl fmt::Display for ZipGuardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManySaveFiles { name, max_files } => {
                write!(f, "No cabe '{name}': el paquete admite como máximo {max_files} archivos de partida")
            }
            Self::EntryTooLarge { name, size, max_entry_bytes } => {
                write!(f, "No cabe '{name}': ocupa {size} bytes y el máximo por archivo es {max_entry_bytes}")
            }
            Self::TotalTooLarge { name, total, max_total_bytes } => {
                write!(f, "No cabe '{name}': con ese archivo el paquete suma {total} bytes y el máximo total es {max_total_bytes}")
            }
            Self::TooManyEntries => f.write_str("Demasiadas entradas ZIP"),
            Self::OverlappingCheckFailed => f.write_str("No se pudieron verificar los solapes ZIP"),
            Self::OverlappingEntries => f.write_str("Entradas solapadas ZIP"),
            Self::ReadEntryNameFailed => f.write_str("No se pudo leer el nombre de la entrada ZIP"),
            Self::SymlinkForbidden => f.write_str("Symlink prohibido en ZIP"),
            Self::ZipSlip(name) => write!(f, "Zip Slip: '{name}'"),
            Self::InvalidPath => f.write_str("Ruta ZIP inválida"),
            Self::ZipBombBlocked => f.write_str("Zip Bomb bloqueado"),
            Self::PathEscape => f.write_str("Escape de ruta"),
            Self::ExtractionCapExceeded => f.write_str("Tope de extracción excedido"),
        }
    }
}

impl std::error::Error for ZipGuardError {}

#[derive(Debug, Clone, Copy)]
pub struct ZipExtractPolicy { pub max_files: usize, pub max_entry_bytes: u64, pub max_total_bytes: u64, pub max_expansion_ratio: u64, pub required_prefix: Option<&'static str> }
impl ZipExtractPolicy {
    pub const PROFILE_STRICT: Self = Self { max_files: 128, max_entry_bytes: 16 * 1024 * 1024, max_total_bytes: 32 * 1024 * 1024, max_expansion_ratio: 20, required_prefix: Some("saves/") };
    pub const MOD_VERIFIED: Self = Self { max_files: 2_000, max_entry_bytes: 100 * 1024 * 1024, max_total_bytes: 250 * 1024 * 1024, max_expansion_ratio: 25, required_prefix: None };
    /// Respaldos que crea la propia aplicación. Se exigen también al crearlos, para que todos se puedan
    /// restaurar: 4 GiB es lo máximo que se escribe por entrada y 1032:1 lo máximo que comprime Deflate.
    pub(crate) const LOCAL_ROLLBACK: Self = Self { max_files: 1_000_000, max_entry_bytes: 4 << 30, max_total_bytes: 64 << 30, max_expansion_ratio: 1032, required_prefix: Some("saves/") };
    /// Aplica al exportar los topes que se exigirán al importar. `reserved` cuenta las entradas de metadatos.
    pub(crate) fn check_fits<'a>(&self, files: impl Iterator<Item = (&'a str, u64)>, reserved: usize) -> Result<()> {
        let max_files = self.max_files.saturating_sub(reserved);
        let mut total = 0u64;
        for (index, (name, size)) in files.enumerate() {
            if index >= max_files {
                bail!(ZipGuardError::TooManySaveFiles { name: name.to_owned(), max_files });
            }
            if size > self.max_entry_bytes {
                bail!(ZipGuardError::EntryTooLarge {
                    name: name.to_owned(),
                    size,
                    max_entry_bytes: self.max_entry_bytes,
                });
            }
            total = total.saturating_add(size);
            if total > self.max_total_bytes {
                bail!(ZipGuardError::TotalTooLarge {
                    name: name.to_owned(),
                    total,
                    max_total_bytes: self.max_total_bytes,
                });
            }
        }
        Ok(())
    }
    pub(crate) fn exceeds_ratio(&self, uncompressed: u64, compressed: u64) -> bool { compressed > 0 && uncompressed / compressed > self.max_expansion_ratio }
}

#[derive(Default)]
pub(crate) struct ZipPaths(HashMap<PathBuf, bool>);

impl ZipPaths {
    pub(crate) fn add(&mut self, path: &Path, directory: bool) -> Result<()> {
        let text = path.to_str().because(ZipGuardError::InvalidPath)?;
        if text.is_empty() || text.contains('\0') { bail!(ZipGuardError::InvalidPath); }
        for part in path.components() {
            let Component::Normal(name) = part else { bail!(ZipGuardError::InvalidPath); };
            // En Unix una barra inversa es parte del nombre, pero el ZIP la convierte en separador.
            #[cfg(unix)]
            if name.as_encoded_bytes().contains(&b'\\') { bail!(ZipGuardError::InvalidPath); }
            #[cfg(windows)]
            crate::authorized_backup::validate_name(name).because(ZipGuardError::InvalidPath)?;
        }
        #[cfg(windows)]
        let key = PathBuf::from(text.to_uppercase());
        #[cfg(unix)]
        let key = path.to_owned();
        if self.0.insert(key, directory).is_some() { bail!(ZipGuardError::InvalidPath); }
        Ok(())
    }

    pub(crate) fn check_parents(&self) -> Result<()> {
        for path in self.0.keys() {
            if path.ancestors().skip(1).any(|p| self.0.get(p) == Some(&false)) {
                bail!(ZipGuardError::InvalidPath);
            }
        }
        Ok(())
    }
}

#[cfg(unix)]
mod output {
    use super::*;
    use rustix::fs::{AtFlags, CWD, Mode, OFlags, mkdirat, openat, unlinkat};
    use rustix::io::Errno;

    pub(super) fn root(path: &Path) -> std::io::Result<File> {
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        Ok(openat(CWD, path, flags, Mode::empty())?.into())
    }

    pub(super) fn directory(parent: &File, name: &OsStr) -> std::io::Result<File> {
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let open = || openat(parent, name, flags, Mode::empty());
        match open() {
            Err(Errno::NOENT) => {
                mkdirat(parent, name, Mode::from_raw_mode(0o777))?;
                Ok(open()?.into())
            }
            result => Ok(result?.into()),
        }
    }

    pub(super) fn file(parent: &File, name: &OsStr) -> std::io::Result<File> {
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        Ok(openat(parent, name, flags, Mode::from_raw_mode(0o666))?.into())
    }

    pub(super) fn discard(parent: &File, name: &OsStr, _file: &File) {
        let _ = unlinkat(parent, name, AtFlags::empty());
    }
}

#[cfg(windows)]
mod output {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    use tessel_win32_ffi::open_dir;
    pub(super) use tessel_win32_ffi::open_dir::{open_for_write as file, open_or_create_dir as directory};

    pub(super) fn root(path: &Path) -> std::io::Result<File> {
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        File::options().read(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
    }

    pub(super) fn discard(_parent: &File, _name: &OsStr, file: &File) {
        if open_dir::discard(file).is_err() { let _ = file.set_len(0); }
    }
}

fn checked_dir(dir: File) -> Result<File> {
    let meta = dir.metadata()?;
    if !meta.is_dir() || is_reparse_or_symlink(&meta) { bail!(ZipGuardError::PathEscape); }
    Ok(dir)
}

fn destination(path: &Path) -> Result<File> {
    let path = if path.as_os_str().is_empty() { Path::new(".") } else { path };
    match output::root(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let parent = destination(path.parent().because(ZipGuardError::InvalidPath)?)?;
            let name = path.file_name().because(ZipGuardError::InvalidPath)?;
            checked_dir(output::directory(&parent, name)?)
        }
        result => checked_dir(result?),
    }
}

pub fn extract_archive_safely<R: Read + Seek>(archive: &mut ZipArchive<R>, dest_root: &Path, policy: ZipExtractPolicy) -> Result<usize> {
    if archive.len() > policy.max_files { bail!(ZipGuardError::TooManyEntries); }
    if archive.has_overlapping_entries().because(ZipGuardError::OverlappingCheckFailed)? { bail!(ZipGuardError::OverlappingEntries); }
    let mut paths = ZipPaths::default();
    let mut plan = Vec::new();
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        let raw_name = entry.name().because(ZipGuardError::ReadEntryNameFailed)?.into_owned();
        if let Some(pfx) = policy.required_prefix { if !raw_name.starts_with(pfx) { continue; } }
        if entry.is_symlink() { bail!(ZipGuardError::SymlinkForbidden); }
        let enclosed: PathBuf = entry.enclosed_name().because_with(|| ZipGuardError::ZipSlip(raw_name.clone()))?;
        paths.add(&enclosed, entry.is_dir())?;
        let (comp, uncomp) = (entry.compressed_size(), entry.size());
        if uncomp > policy.max_entry_bytes || policy.exceeds_ratio(uncomp, comp) { bail!(ZipGuardError::ZipBombBlocked); }
        plan.push((i, enclosed, entry.is_dir()));
    }
    paths.check_parents()?;
    drop(paths);

    let root = destination(dest_root.components().as_path())?;
    let (mut count, mut total_written) = (0usize, 0u64);
    for (i, path, directory) in plan {
        let mut parent = root.try_clone()?;
        let dirs = if directory { path.as_path() } else { path.parent().because(ZipGuardError::InvalidPath)? };
        for name in dirs {
            parent = checked_dir(output::directory(&parent, name)?)?;
        }
        if directory { continue; }
        let name = path.file_name().because(ZipGuardError::InvalidPath)?;
        let entry = archive.by_index(i)?;
        let cap = policy.max_entry_bytes.min(policy.max_total_bytes.saturating_sub(total_written));
        if entry.size() > cap { bail!(ZipGuardError::ExtractionCapExceeded); }
        let mut out = output::file(&parent, name)?;
        let meta = out.metadata()?;
        if !meta.is_file() || is_reparse_or_symlink(&meta) { bail!(ZipGuardError::PathEscape); }
        out.set_len(0)?;
        let written = std::io::copy(&mut entry.take(cap.saturating_add(1)), &mut out)?;
        if written > cap {
            output::discard(&parent, name, &out);
            bail!(ZipGuardError::ExtractionCapExceeded);
        }
        total_written += written; count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;
    use std::fs;
    use std::io::{Cursor, Write};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn archive_with(names: &[&str]) -> Result<ZipArchive<Cursor<Vec<u8>>>> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for &name in names {
            let options = zip::write::SimpleFileOptions::default();
            if name.ends_with('/') {
                writer.add_directory(name, options)?;
            } else {
                writer.start_file(name, options)?;
                writer.write_all(b"nuevo")?;
            }
        }
        Ok(ZipArchive::new(writer.finish()?)?)
    }

    #[test]
    fn destinos_repetidos_fallan_antes_de_escribir() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let dest = dir.path().join("destino");
        let mut pairs = vec![
            (r"saves/slot\x.dat", "saves/slot/x.dat"),
            ("saves/slot/x.dat", "saves/slot"),
        ];
        if cfg!(windows) { pairs.push(("saves/Slot/X.dat", "saves/slot/x.dat")); }
        for (first, second) in pairs {
            let mut archive = archive_with(&["saves/previo", first, second])?;
            assert!(extract_archive_safely(&mut archive, &dest, ZipExtractPolicy::PROFILE_STRICT).is_err());
            assert!(!dest.exists());
        }
        Ok(())
    }

    #[test]
    fn no_crea_directorios_a_traves_de_un_enlace() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let outside = dir.path().join("fuera");
        let link = dir.path().join("saves");
        fs::create_dir(&outside)?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &link)?;
        #[cfg(windows)]
        {
            let made = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"]).args([&link, &outside]).output()?;
            assert!(made.status.success());
        }
        for name in ["saves/nivel/slot", "saves/nivel/"] {
            let mut archive = archive_with(&[name])?;
            assert!(extract_archive_safely(&mut archive, dir.path(), ZipExtractPolicy::PROFILE_STRICT).is_err());
            assert!(!outside.join("nivel").exists());
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn el_enlace_final_no_se_sigue_ni_se_trunca() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let outside = dir.path().join("fuera");
        let dest = dir.path().join("destino");
        fs::create_dir_all(dest.join("saves"))?;
        fs::write(&outside, b"intacto")?;
        std::os::unix::fs::symlink(&outside, dest.join("saves/slot"))?;
        let mut archive = archive_with(&["saves/slot"])?;
        assert!(extract_archive_safely(&mut archive, &dest, ZipExtractPolicy::PROFILE_STRICT).is_err());
        assert_eq!(fs::read(outside)?, b"intacto");
        Ok(())
    }

    #[test]
    fn sobrescribe_un_archivo_normal_completo() -> Result<()> {
        let dir = tempfile::tempdir()?;
        fs::create_dir(dir.path().join("saves"))?;
        let slot = dir.path().join("saves/slot");
        fs::write(&slot, b"anterior y mas largo")?;
        let mut archive = archive_with(&["saves/slot"])?;
        assert_eq!(extract_archive_safely(&mut archive, dir.path(), ZipExtractPolicy::PROFILE_STRICT)?, 1);
        assert_eq!(fs::read(slot)?, b"nuevo");
        Ok(())
    }

    #[test]
    fn extrae_con_zip_actual_y_respeta_el_limite_de_entradas() -> Result<()> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        writer.start_file("saves/prueba.txt", zip::write::SimpleFileOptions::default())?;
        writer.write_all(b"guardado ficticio")?;
        let mut archive = ZipArchive::new(writer.finish()?)?;

        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let dir = std::env::temp_dir().join(format!("tessel-zip-{}-{nonce}", std::process::id()));
        let mut policy = ZipExtractPolicy::PROFILE_STRICT;
        policy.max_files = 0;
        assert!(extract_archive_safely(&mut archive, &dir, policy).is_err());
        assert!(!dir.exists());

        let n = extract_archive_safely(&mut archive, &dir, ZipExtractPolicy::PROFILE_STRICT)?;
        let path = dir.join("saves").join("prueba.txt");
        let saved = fs::read(&path)?;
        fs::remove_file(path)?;
        fs::remove_dir(dir.join("saves"))?;
        fs::remove_dir(dir)?;
        assert_eq!(n, 1);
        assert_eq!(saved, b"guardado ficticio");
        Ok(())
    }

    #[test]
    fn un_respaldo_local_admite_la_compresion_maxima_y_rechaza_la_imposible() -> Result<()> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        writer.start_file("saves/ceros.dat", zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated))?;
        let zeros = vec![0u8; 8 * 1024 * 1024];
        writer.write_all(&zeros)?;
        let mut bytes = writer.finish()?.into_inner();
        let dir = tempfile::tempdir()?;
        let policy = ZipExtractPolicy::LOCAL_ROLLBACK;
        extract_archive_safely(&mut ZipArchive::new(Cursor::new(bytes.clone()))?, &dir.path().join("bien"), policy)?;
        assert!(fs::read(dir.path().join("bien/saves/ceros.dat"))? == zeros);

        // El directorio central declara casi 4 GiB para los mismos datos comprimidos.
        let central = bytes.windows(4).rposition(|w| w == b"PK\x01\x02").context("falta el directorio central")?;
        bytes[central + 24..central + 28].copy_from_slice(&0xffff_fff0u32.to_le_bytes());
        let error = extract_archive_safely(&mut ZipArchive::new(Cursor::new(bytes))?, &dir.path().join("mal"), policy).unwrap_err();
        assert!(error.to_string().contains("Zip Bomb"), "{error:#}");
        assert!(!dir.path().join("mal/saves").exists());
        Ok(())
    }

    #[test]
    fn un_respaldo_local_tiene_topes_de_entradas_y_tamano() {
        let policy = ZipExtractPolicy::LOCAL_ROLLBACK;
        let fits = |count, size| policy.check_fits(std::iter::repeat_n(("slot.dat", size), count), 0).is_ok();
        assert!(fits(1_000_000, 1) && !fits(1_000_001, 1));
        assert!(fits(16, 4 << 30) && !fits(17, 4 << 30));
        assert!(!fits(1, (4 << 30) + 1));
    }

    #[test]
    fn los_limites_maximos_no_desbordan_ni_truncan() -> Result<()> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        writer.start_file("saves/prueba.txt", zip::write::SimpleFileOptions::default())?;
        writer.write_all(b"guardado ficticio")?;
        let mut archive = ZipArchive::new(writer.finish()?)?;

        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let dir = std::env::temp_dir().join(format!("tessel-zip-max-{}-{nonce}", std::process::id()));
        let policy = ZipExtractPolicy { max_entry_bytes: u64::MAX, max_total_bytes: u64::MAX, ..ZipExtractPolicy::PROFILE_STRICT };
        let n = extract_archive_safely(&mut archive, &dir, policy)?;
        let saved = fs::read(dir.join("saves").join("prueba.txt"))?;
        fs::remove_dir_all(dir)?;
        assert_eq!(n, 1);
        assert_eq!(saved, b"guardado ficticio");
        Ok(())
    }
}
