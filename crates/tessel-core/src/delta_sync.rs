#![forbid(unsafe_code)]
use crate::authorized_backup::ordinary;
use crate::profiles::ProfileError;
use crate::reason::Because;
use crate::safe_store::{publish, save_toml};
use crate::zip_guard::{ZipExtractPolicy, ZipPaths};
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)] pub struct SaveFileRecord { pub rel_path: String, pub sha256: String, pub size_bytes: u64 }
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)] pub struct SaveManifest { pub profile_id: String, pub generated_at_unix: u64, #[serde(default)] pub files: BTreeMap<String, SaveFileRecord> }
pub(crate) struct SaveFile { rel: String, path: PathBuf, size: u64 }

fn unix_now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

fn record(rel: &str, data: &[u8]) -> SaveFileRecord {
    SaveFileRecord { rel_path: rel.into(), sha256: hex(&Sha256::digest(data)), size_bytes: data.len() as u64 }
}
fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() }

struct HashWriter(Sha256);
impl Write for HashWriter {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> { self.0.update(data); Ok(data.len()) }
    fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
}

/// Lista las partidas en orden y sin seguir enlaces.
pub(crate) fn list_saves(saves_dir: &Path) -> Result<Vec<SaveFile>> {
    let mut files = Vec::new();
    if saves_dir.try_exists()? {
        ordinary(saves_dir).because_with(|| ProfileError::SavesDirNotLocal(saves_dir.to_path_buf()))?;
        walk_saves(saves_dir, "", &mut files)?;
    }
    files.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(files)
}
fn walk_saves(dir: &Path, prefix: &str, out: &mut Vec<SaveFile>) -> Result<()> {
    for ent in fs::read_dir(dir)? {
        let ent = ent?;
        let path = ent.path();
        let meta = ordinary(&path).because_with(|| ProfileError::SaveNotOrdinary(path.clone()))?;
        let name = ent.file_name();
        let name = name.to_str().because_with(|| ProfileError::SaveNameUnsupported(path.clone()))?;
        let rel = format!("{prefix}{name}");
        if meta.is_dir() { walk_saves(&path, &format!("{rel}/"), out)?; } else { out.push(SaveFile { rel, path, size: meta.len() }); }
    }
    Ok(())
}

pub fn scan_saves_manifest(profile_id: &str, saves_dir: &Path) -> Result<SaveManifest> {
    let mut files = BTreeMap::new();
    for SaveFile { rel, path, .. } in list_saves(saves_dir)? {
        let mut hash = HashWriter(Sha256::new());
        // Por partes: una partida restaurada puede ocupar gigabytes.
        let size_bytes = std::io::copy(&mut File::open(&path)?, &mut hash)?;
        files.insert(rel.clone(), SaveFileRecord { rel_path: rel, sha256: hex(&hash.0.finalize()), size_bytes });
    }
    Ok(SaveManifest { profile_id: profile_id.into(), generated_at_unix: unix_now(), files })
}
pub fn load_baseline_manifest(pdir: &Path) -> SaveManifest { fs::read_to_string(pdir.join("last_synced_manifest.toml")).ok().and_then(|r| toml::from_str(&r).ok()).unwrap_or_default() }
pub(crate) fn save_baseline_manifest(pdir: &Path, m: &SaveManifest) -> Result<()> { save_toml(&pdir.join("last_synced_manifest.toml"), m) }
/// Falla mientras hay una importación en curso: copiaría partidas a medio cambiar.
pub fn create_rollback_snapshot(pdir: &Path) -> Result<Option<PathBuf>> {
    let parent = pdir.parent().because(ProfileError::ProfileNoParentDir)?;
    // El de una ruta relativa de un solo nombre está vacío: es la carpeta actual.
    let parent = if parent.as_os_str().is_empty() { Path::new(".") } else { parent };
    let root = parent.canonicalize()?;
    let _guard = crate::profiles::lock_and_recover(&root)?;
    create_rollback_snapshot_in(pdir, pdir, false)
}

fn check_saves(files: &[SaveFile], policy: ZipExtractPolicy, reserved: usize) -> Result<()> {
    policy.check_fits(files.iter().map(|f| (f.rel.as_str(), f.size)), reserved)?;
    let mut paths = ZipPaths::default();
    for file in files {
        paths.add(Path::new(&file.rel), false)
            .because_with(|| ProfileError::SaveNameUnsupported(file.path.clone()))?;
    }
    paths.check_parents()
}

/// Con `keep_empty`, no tener partidas también es un estado al que se puede volver.
pub(crate) fn create_rollback_snapshot_in(pdir: &Path, output_dir: &Path, keep_empty: bool) -> Result<Option<PathBuf>> {
    let saves = pdir.join("saves");
    let files = list_saves(&saves)?;
    if files.is_empty() && !keep_empty { return Ok(None); }
    // Un respaldo que después no se pudiera restaurar no protege nada. Se comprueba antes de leer.
    check_saves(&files, ZipExtractPolicy::LOCAL_ROLLBACK, 0)?;

    let order = crate::profiles::next_snapshot_order(pdir)?;
    let zpath = output_dir.join(format!("rollback_{}_{order}_{:016x}.zip", unix_now(), rand::random::<u64>()));
    let file = File::create_new(&zpath)?;
    if let Err(error) = write_rollback(file, &files) {
        let _ = fs::remove_file(&zpath);
        return Err(error);
    }
    Ok(Some(zpath))
}

/// Única entrada de un respaldo hecho cuando no había partidas.
pub(crate) const EMPTY_SAVES: &str = "saves/";

// Copia por partes: una partida grande no se carga completa en memoria.
fn write_rollback(file: File, files: &[SaveFile]) -> Result<()> {
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    if files.is_empty() { zip.add_directory(EMPTY_SAVES, opts)?; }
    for SaveFile { rel, path, size } in files {
        zip.start_file(format!("saves/{rel}"), opts.large_file(*size >= u64::from(u32::MAX)))?;
        let copied = std::io::copy(&mut File::open(path)?.take(size.saturating_add(1)), &mut zip)?;
        ensure!(copied == *size, "'{rel}' cambió durante el respaldo; inténtalo de nuevo");
    }
    zip.finish()?.sync_all()?;
    Ok(())
}
/// The importer rejects entries above its expansion ratio, so store those saves uncompressed.
fn bundle_save_options(data: &[u8]) -> Result<SimpleFileOptions> {
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut probe = ZipWriter::new(Cursor::new(Vec::new()));
    probe.start_file("probe", deflated)?; probe.write_all(data)?;
    let compressed = probe.finish_into_readable()?.by_index(0)?.compressed_size();
    Ok(if ZipExtractPolicy::PROFILE_STRICT.exceeds_ratio(data.len() as u64, compressed) { deflated.compression_method(CompressionMethod::Stored) } else { deflated })
}
/// profile.toml y manifest.toml también cuentan para el tope de entradas del importador.
const BUNDLE_METADATA_ENTRIES: usize = 2;

/// Escribe un paquete con todas las partidas del perfil, o ninguno si algo falla. Quien llama
/// mantiene el bloqueo de importación.
pub(crate) fn write_full_bundle(pdir: &Path, profile_id: &str, profile_toml: &str, out: &Path, replace: bool) -> Result<usize> {
    let files = list_saves(&pdir.join("saves"))?;
    check_saves(&files, ZipExtractPolicy::PROFILE_STRICT, BUNDLE_METADATA_ENTRIES)?;
    publish(out, replace, |file| {
        let mut manifest = SaveManifest { profile_id: profile_id.into(), generated_at_unix: unix_now(), files: BTreeMap::new() };
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file("profile.toml", opts)?; zip.write_all(profile_toml.as_bytes())?;
        for SaveFile { rel, path, size } in &files {
            let mut data = Vec::new();
            File::open(path)?.take(size.saturating_add(1)).read_to_end(&mut data)?;
            // Los topes se comprobaron con el tamaño listado.
            ensure!(data.len() as u64 == *size, "'{rel}' cambió durante la exportación; inténtalo de nuevo");
            zip.start_file(format!("saves/{rel}"), bundle_save_options(&data)?)?; zip.write_all(&data)?;
            manifest.files.insert(rel.clone(), record(rel, &data));
        }
        zip.start_file("manifest.toml", opts)?; zip.write_all(toml::to_string_pretty(&manifest)?.as_bytes())?;
        zip.finish()?;
        Ok(files.len())
    })
}
