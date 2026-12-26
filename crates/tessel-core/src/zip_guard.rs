#![forbid(unsafe_code)]
use anyhow::{Result, bail};

use crate::reason::Because;
use std::fmt;
use std::fs::{self, File};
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

pub fn extract_archive_safely<R: Read + Seek>(archive: &mut ZipArchive<R>, dest_root: &Path, policy: ZipExtractPolicy) -> Result<usize> {
    if archive.len() > policy.max_files { bail!(ZipGuardError::TooManyEntries); }
    if archive.has_overlapping_entries().because(ZipGuardError::OverlappingCheckFailed)? { bail!(ZipGuardError::OverlappingEntries); }
    fs::create_dir_all(dest_root)?;
    let canon_root = fs::canonicalize(dest_root)?;
    let (mut count, mut total_written) = (0usize, 0u64);
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        let raw_name = entry.name().because(ZipGuardError::ReadEntryNameFailed)?.into_owned();
        if let Some(pfx) = policy.required_prefix { if !raw_name.starts_with(pfx) { continue; } }
        if entry.is_symlink() { bail!(ZipGuardError::SymlinkForbidden); }
        let enclosed: PathBuf = entry.enclosed_name().because_with(|| ZipGuardError::ZipSlip(raw_name.clone()))?;
        if enclosed.is_absolute() || !enclosed.components().all(|c| matches!(c, Component::Normal(_))) { bail!(ZipGuardError::InvalidPath); }
        let (comp, uncomp) = (entry.compressed_size(), entry.size());
        if uncomp > policy.max_entry_bytes || policy.exceeds_ratio(uncomp, comp) { bail!(ZipGuardError::ZipBombBlocked); }
        let target = canon_root.join(&enclosed);
        if entry.is_dir() { fs::create_dir_all(&target)?; continue; }
        if let Some(p) = target.parent() { fs::create_dir_all(p)?; if !fs::canonicalize(p)?.starts_with(&canon_root) { bail!(ZipGuardError::PathEscape); } }
        let cap = policy.max_entry_bytes.min(policy.max_total_bytes.saturating_sub(total_written));
        let mut out = File::create(&target)?;
        let written = std::io::copy(&mut entry.take(cap.saturating_add(1)), &mut out)?;
        if written > cap { drop(out); let _ = fs::remove_file(&target); bail!(ZipGuardError::ExtractionCapExceeded); }
        total_written += written; count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;
    use std::io::{Cursor, Write};
    use std::time::{SystemTime, UNIX_EPOCH};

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
