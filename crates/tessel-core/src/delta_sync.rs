#![forbid(unsafe_code)]
use crate::zip_guard::ZipExtractPolicy;
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)] pub struct SaveFileRecord { pub rel_path: String, pub sha256: String, pub size_bytes: u64 }
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)] pub struct SaveManifest { pub profile_id: String, pub generated_at_unix: u64, #[serde(default)] pub files: BTreeMap<String, SaveFileRecord> }
#[derive(Debug, Clone, Default, PartialEq, Eq)] pub struct SaveDeltaSet { pub added: Vec<String>, pub modified: Vec<String>, pub deleted: Vec<String>, pub unchanged: Vec<String> }
impl SaveDeltaSet { pub fn changed_paths(&self) -> Vec<String> { let mut o = self.added.clone(); o.extend(self.modified.iter().cloned()); o } }

pub fn scan_saves_manifest(profile_id: &str, saves_dir: &Path) -> Result<SaveManifest> {
    let mut files = BTreeMap::new();
    if saves_dir.try_exists()? { walk_m(saves_dir, saves_dir, &mut files)?; }
    Ok(SaveManifest { profile_id: profile_id.into(), generated_at_unix: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0), files })
}
fn walk_m(root: &Path, cur: &Path, out: &mut BTreeMap<String, SaveFileRecord>) -> Result<()> {
    for ent in fs::read_dir(cur)? {
        let p = ent?.path();
        if p.is_dir() { walk_m(root, &p, out)?; } else {
            let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
            let data = fs::read(&p)?;
            let mut h = Sha256::new(); h.update(&data);
            out.insert(rel.clone(), SaveFileRecord { rel_path: rel, sha256: h.finalize().iter().map(|b| format!("{b:02x}")).collect(), size_bytes: data.len() as u64 });
        }
    }
    Ok(())
}
pub fn compute_save_delta(cur: &SaveManifest, base: &SaveManifest) -> SaveDeltaSet {
    let mut d = SaveDeltaSet::default();
    for (rel, c) in &cur.files {
        match base.files.get(rel) { None => d.added.push(rel.clone()), Some(o) if o.sha256 != c.sha256 => d.modified.push(rel.clone()), Some(_) => d.unchanged.push(rel.clone()) }
    }
    for rel in base.files.keys() { if !cur.files.contains_key(rel) { d.deleted.push(rel.clone()); } }
    d
}
pub fn load_baseline_manifest(pdir: &Path) -> SaveManifest { fs::read_to_string(pdir.join("last_synced_manifest.toml")).ok().and_then(|r| toml::from_str(&r).ok()).unwrap_or_default() }
pub(crate) fn save_baseline_manifest(pdir: &Path, m: &SaveManifest) -> Result<()> { fs::create_dir_all(pdir)?; fs::write(pdir.join("last_synced_manifest.toml"), toml::to_string_pretty(m)?)?; Ok(()) }
pub fn create_rollback_snapshot(pdir: &Path) -> Result<Option<PathBuf>> {
    create_rollback_snapshot_in(pdir, pdir)
}

pub(crate) fn create_rollback_snapshot_in(pdir: &Path, output_dir: &Path) -> Result<Option<PathBuf>> {
    let saves = pdir.join("saves");
    let m = scan_saves_manifest("rollback", &saves)?;
    if m.files.is_empty() { return Ok(None); }

    // Two imports in the same second must not replace the earlier recovery point.
    let zpath = output_dir.join(format!("rollback_{}_{:016x}.zip", m.generated_at_unix, rand::random::<u64>()));
    let file = File::create_new(&zpath)?;
    if let Err(error) = write_rollback(file, &saves, &m) {
        let _ = fs::remove_file(&zpath);
        return Err(error);
    }
    Ok(Some(zpath))
}

fn write_rollback(file: File, saves: &Path, manifest: &SaveManifest) -> Result<()> {
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for rel in manifest.files.keys() {
        zip.start_file(format!("saves/{rel}"), opts)?;
        zip.write_all(&fs::read(saves.join(rel))?)?;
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
/// Read the saves to send, or fail if the importer would reject a bundle with them.
fn read_bundle_saves(saves: &Path, targets: Vec<String>) -> Result<Vec<(String, Vec<u8>)>> {
    const METADATA_ENTRIES: usize = 2;
    let limits = ZipExtractPolicy::PROFILE_STRICT;
    ensure!(targets.len() + METADATA_ENTRIES <= limits.max_files, "Demasiados archivos de partida para un solo paquete: {}", targets.len());
    let (mut files, mut total) = (Vec::new(), 0u64);
    for rel in targets {
        let src = saves.join(&rel);
        ensure!(src.is_file(), "La partida {rel} ya no existe; repita la exportación");
        ensure!(fs::metadata(&src)?.len() <= limits.max_entry_bytes, "La partida {rel} es demasiado grande para exportarla");
        let data = fs::read(&src)?;
        total += data.len() as u64;
        ensure!(data.len() as u64 <= limits.max_entry_bytes && total <= limits.max_total_bytes, "Las partidas son demasiado grandes para un solo paquete");
        files.push((rel, data));
    }
    Ok(files)
}
pub fn write_delta_bundle(pdir: &Path, profile_toml: &str, cur: &SaveManifest, delta: &SaveDeltaSet, force_full: bool, out: &Path) -> Result<usize> {
    let targets: Vec<String> = if force_full { cur.files.keys().cloned().collect() } else { delta.changed_paths() };
    // Before creating the output, so a refused export does not replace an earlier bundle.
    let files = read_bundle_saves(&pdir.join("saves"), targets)?;
    let mut zip = ZipWriter::new(File::create(out).with_context(|| format!("Creando {}", out.display()))?);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("profile.toml", opts)?; zip.write_all(profile_toml.as_bytes())?;
    zip.start_file("manifest.toml", opts)?; zip.write_all(toml::to_string_pretty(cur)?.as_bytes())?;
    for (rel, data) in &files { zip.start_file(format!("saves/{rel}"), bundle_save_options(data)?)?; zip.write_all(data)?; }
    zip.finish()?; Ok(files.len())
}
