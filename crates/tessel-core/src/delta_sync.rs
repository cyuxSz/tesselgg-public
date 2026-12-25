#![forbid(unsafe_code)]
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const STREAM_BUF_SIZE: usize = 64 * 1024;
const HEX_LUT: &[u8; 16] = b"0123456789abcdef";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SaveFileRecord {
    pub rel_path: String,
    pub sha256: String,
    pub size_bytes: u64,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SaveManifest {
    pub profile_id: String,
    pub generated_at_unix: u64,
    #[serde(default)]
    pub files: BTreeMap<String, SaveFileRecord>,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaveDeltaSet {
    pub added: Vec<String>,
    pub modified: Vec<String>,
    pub deleted: Vec<String>,
    pub unchanged: Vec<String>,
}
impl SaveDeltaSet {
    pub fn changed_paths(&self) -> Vec<String> {
        let mut o = Vec::with_capacity(self.added.len() + self.modified.len());
        o.extend(self.added.iter().cloned());
        o.extend(self.modified.iter().cloned());
        o
    }
}

/// Validates that a manifest relative path cannot escape `saves/` via traversal (`..`),
/// root prefixes, Windows drive letters, or NUL bytes.
pub fn is_safe_rel_path(rel: &str) -> bool {
    if rel.is_empty() || rel.contains('\0') || rel.starts_with('/') || rel.starts_with('\\') {
        return false;
    }
    let path = Path::new(rel);
    let mut has_normal = false;
    for comp in path.components() {
        match comp {
            Component::Normal(seg) => {
                if seg.to_string_lossy().contains(':') {
                    return false;
                }
                has_normal = true;
            }
            Component::ParentDir | Component::RootDir | Component::Prefix(_) | Component::CurDir => {
                return false;
            }
        }
    }
    has_normal
}

fn sha256_hex_streaming(path: &Path, buf: &mut [u8]) -> Result<(String, u64)> {
    let mut file = File::open(path).with_context(|| format!("Abriendo {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut total: u64 = 0;
    loop {
        let n = file.read(buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total = total.saturating_add(n as u64);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        hex.push(HEX_LUT[(byte >> 4) as usize] as char);
        hex.push(HEX_LUT[(byte & 0x0f) as usize] as char);
    }
    Ok((hex, total))
}

fn resolve_safe_save_file(saves_root: &Path, rel: &str) -> Result<Option<PathBuf>> {
    if !is_safe_rel_path(rel) {
        bail!("Ruta relativa insegura rechazada en delta_sync: {rel:?}");
    }
    let candidate = saves_root.join(rel);
    let meta = match fs::symlink_metadata(&candidate) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if meta.file_type().is_symlink() {
        bail!("Symlink rechazado en delta_sync: {rel:?}");
    }
    if !meta.is_file() {
        return Ok(None);
    }
    Ok(Some(candidate))
}

pub fn scan_saves_manifest(profile_id: &str, saves_dir: &Path) -> Result<SaveManifest> {
    let mut files = BTreeMap::new();
    if saves_dir.exists() {
        let mut buf = vec![0u8; STREAM_BUF_SIZE];
        walk_m(saves_dir, saves_dir, &mut files, &mut buf)?;
    }
    Ok(SaveManifest {
        profile_id: profile_id.into(),
        generated_at_unix: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        files,
    })
}

fn walk_m(
    root: &Path,
    cur: &Path,
    out: &mut BTreeMap<String, SaveFileRecord>,
    buf: &mut [u8],
) -> Result<()> {
    for ent in fs::read_dir(cur)? {
        let p = ent?.path();
        let meta = fs::symlink_metadata(&p)?;
        if meta.file_type().is_symlink() {
            // Skip symlinks to prevent directory loops and out-of-tree exfiltration.
            continue;
        }
        if meta.is_dir() {
            walk_m(root, &p, out, buf)?;
        } else if meta.is_file() {
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            if !is_safe_rel_path(&rel) {
                continue;
            }
            let (sha256, size_bytes) = sha256_hex_streaming(&p, buf)?;
            out.insert(
                rel.clone(),
                SaveFileRecord {
                    rel_path: rel,
                    sha256,
                    size_bytes,
                },
            );
        }
    }
    Ok(())
}

pub fn compute_save_delta(cur: &SaveManifest, base: &SaveManifest) -> SaveDeltaSet {
    let mut d = SaveDeltaSet::default();
    for (rel, c) in &cur.files {
        match base.files.get(rel) {
            None => d.added.push(rel.clone()),
            Some(o) if o.sha256 != c.sha256 => d.modified.push(rel.clone()),
            Some(_) => d.unchanged.push(rel.clone()),
        }
    }
    for rel in base.files.keys() {
        if !cur.files.contains_key(rel) {
            d.deleted.push(rel.clone());
        }
    }
    d
}

pub fn load_baseline_manifest(pdir: &Path) -> SaveManifest {
    fs::read_to_string(pdir.join("last_synced_manifest.toml"))
        .ok()
        .and_then(|r| toml::from_str(&r).ok())
        .unwrap_or_default()
}

pub fn save_baseline_manifest(pdir: &Path, m: &SaveManifest) -> Result<()> {
    fs::create_dir_all(pdir)?;
    fs::write(
        pdir.join("last_synced_manifest.toml"),
        toml::to_string_pretty(m)?,
    )?;
    Ok(())
}

pub fn create_rollback_snapshot(pdir: &Path) -> Result<Option<PathBuf>> {
    let saves = pdir.join("saves");
    if !saves.exists() {
        return Ok(None);
    }
    let m = scan_saves_manifest("rollback", &saves)?;
    if m.files.is_empty() {
        return Ok(None);
    }
    let zpath = pdir.join(format!("rollback_{}.zip", m.generated_at_unix));
    let mut zip = ZipWriter::new(File::create(&zpath)?);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for rel in m.files.keys() {
        if let Some(src) = resolve_safe_save_file(&saves, rel)? {
            zip.start_file(format!("saves/{rel}"), opts)?;
            let mut file = File::open(&src)?;
            io::copy(&mut file, &mut zip)?;
        }
    }
    zip.finish()?;
    Ok(Some(zpath))
}

pub fn write_delta_bundle(
    pdir: &Path,
    profile_toml: &str,
    cur: &SaveManifest,
    delta: &SaveDeltaSet,
    force_full: bool,
    out: &Path,
) -> Result<usize> {
    let saves = pdir.join("saves");
    let mut zip =
        ZipWriter::new(File::create(out).with_context(|| format!("Creando {}", out.display()))?);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("profile.toml", opts)?;
    zip.write_all(profile_toml.as_bytes())?;
    zip.start_file("manifest.toml", opts)?;
    zip.write_all(toml::to_string_pretty(cur)?.as_bytes())?;
    let targets: Vec<String> = if force_full {
        cur.files.keys().cloned().collect()
    } else {
        delta.changed_paths()
    };
    let mut n = 0;
    for rel in targets {
        if let Some(src) = resolve_safe_save_file(&saves, &rel)? {
            zip.start_file(format!("saves/{rel}"), opts)?;
            let mut file = File::open(&src)?;
            io::copy(&mut file, &mut zip)?;
            n += 1;
        }
    }
    zip.finish()?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_path_traversal_and_unsafe_paths() {
        assert!(is_safe_rel_path("slot1/save.dat"));
        assert!(is_safe_rel_path("profile.sav"));
        assert!(!is_safe_rel_path(""));
        assert!(!is_safe_rel_path("../secret.txt"));
        assert!(!is_safe_rel_path("slot1/../../etc/passwd"));
        assert!(!is_safe_rel_path("/etc/passwd"));
        assert!(!is_safe_rel_path("\\windows\\system32"));
        assert!(!is_safe_rel_path("C:secret.txt"));
        assert!(!is_safe_rel_path("save\0.dat"));
    }
}
