#![forbid(unsafe_code)]
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const STREAM_BUF_SIZE: usize = 64 * 1024;
const HEX_LUT: &[u8; 16] = b"0123456789abcdef";

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "x86", target_arch = "riscv64")
))]
const UNIX_O_NOFOLLOW: i32 = 0o400_000;
#[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "arm")))]
const UNIX_O_NOFOLLOW: i32 = 0o100_000;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd"
))]
const UNIX_O_NOFOLLOW: i32 = 0x0100;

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

#[inline]
fn is_windows_drive_prefix(seg: &str) -> bool {
    let bytes = seg.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Validates that a manifest relative path cannot escape `saves/` via traversal (`..`),
/// root prefixes, backslashes, Windows drive prefixes (e.g. `C:foo`), or NUL bytes,
/// while permitting valid Unix/macOS filenames containing non-drive colons (e.g. `slot:1.sav`).
pub fn is_safe_rel_path(rel: &str) -> bool {
    if rel.is_empty()
        || rel.contains('\0')
        || rel.contains('\\')
        || rel.starts_with('/')
        || rel.ends_with('/')
    {
        return false;
    }
    let path = Path::new(rel);
    let mut comp_idx = 0usize;
    for comp in path.components() {
        match comp {
            Component::Normal(seg) => {
                let Some(seg_str) = seg.to_str() else {
                    return false;
                };
                if seg_str.is_empty() || seg_str.contains('\\') || seg_str.contains('\0') {
                    return false;
                }
                if comp_idx == 0 && is_windows_drive_prefix(seg_str) {
                    return false;
                }
                comp_idx += 1;
            }
            Component::ParentDir | Component::RootDir | Component::Prefix(_) | Component::CurDir => {
                return false;
            }
        }
    }
    comp_idx > 0
}

fn sha256_hex_streaming_file(file: &mut File, buf: &mut [u8]) -> Result<(String, u64)> {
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

/// Validates that `saves_dir` exists as a real (non-symlink) directory and returns its
/// canonical path. Returns `Ok(None)` only when `saves_dir` does not exist.
fn ensure_safe_saves_root(saves_dir: &Path) -> Result<Option<PathBuf>> {
    let meta = match fs::symlink_metadata(saves_dir) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("Inspeccionando {}", saves_dir.display())),
    };
    if meta.file_type().is_symlink() {
        bail!(
            "Symlink rechazado como directorio saves en delta_sync: {}",
            saves_dir.display()
        );
    }
    if !meta.is_dir() {
        bail!(
            "La ruta saves no es un directorio regular en delta_sync: {}",
            saves_dir.display()
        );
    }
    let canon = fs::canonicalize(saves_dir)
        .with_context(|| format!("Canonicalizando {}", saves_dir.display()))?;
    Ok(Some(canon))
}

fn open_file_no_follow(path: &Path) -> io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(any(
        all(
            target_os = "linux",
            any(
                target_arch = "x86_64",
                target_arch = "x86",
                target_arch = "aarch64",
                target_arch = "arm",
                target_arch = "riscv64"
            )
        ),
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd"
    ))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(UNIX_O_NOFOLLOW);
    }
    opts.open(path)
}

/// Validates every ancestor component plus the leaf under `saves_root`, opens the target
/// regular file once without following symlinks, verifies handle identity & canonical
/// containment under `canon_root`, and returns the opened `File` handle directly.
fn open_safe_save_file(saves_root: &Path, canon_root: &Path, rel: &str) -> Result<File> {
    if !is_safe_rel_path(rel) {
        bail!("Ruta relativa insegura rechazada en delta_sync: {rel:?}");
    }
    let parts: Vec<&str> = rel.split('/').collect();
    let mut cur = saves_root.to_path_buf();
    let mut leaf_lstat = None;

    for (idx, seg) in parts.iter().enumerate() {
        cur.push(seg);
        let meta = fs::symlink_metadata(&cur)
            .with_context(|| format!("Inspeccionando componente de save {rel:?}"))?;
        if meta.file_type().is_symlink() {
            bail!("Symlink rechazado en ruta de save delta_sync: {rel:?}");
        }
        let is_last = idx + 1 == parts.len();
        if is_last {
            if !meta.is_file() {
                bail!("La ruta de save no es un archivo regular en delta_sync: {rel:?}");
            }
            leaf_lstat = Some(meta);
        } else if !meta.is_dir() {
            bail!("Componente intermedio de save no es un directorio en delta_sync: {rel:?}");
        }
    }

    let file = open_file_no_follow(&cur)
        .with_context(|| format!("Abriendo de forma segura save {rel:?}"))?;
    let fmeta = file
        .metadata()
        .with_context(|| format!("Leyendo metadatos del handle {rel:?}"))?;
    if !fmeta.is_file() {
        bail!("El handle abierto no corresponde a un archivo regular: {rel:?}");
    }
    #[cfg(unix)]
    if let Some(lmeta) = leaf_lstat.as_ref() {
        use std::os::unix::fs::MetadataExt;
        if fmeta.dev() != lmeta.dev() || fmeta.ino() != lmeta.ino() {
            bail!("Cambio concurrente detectado (TOCTOU) al abrir save {rel:?}");
        }
    }
    let canon_file = fs::canonicalize(&cur)
        .with_context(|| format!("Canonicalizando archivo de save {rel:?}"))?;
    if !canon_file.starts_with(canon_root) {
        bail!("El archivo de save escapa de la raíz permitida: {rel:?}");
    }
    Ok(file)
}

fn canonical_rel_key(root: &Path, full_path: &Path) -> Result<String> {
    let rel_path = full_path
        .strip_prefix(root)
        .with_context(|| format!("Calculando ruta relativa para {}", full_path.display()))?;
    let mut segments = Vec::new();
    for comp in rel_path.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_str().ok_or_else(|| {
                    anyhow::anyhow!(
                        "Nombre de archivo no UTF-8 no soportado en delta_sync: {}",
                        full_path.display()
                    )
                })?;
                if s.contains('\\') || s.contains('\0') {
                    bail!(
                        "Nombre de archivo con carácter reservado ('\\\\' o NUL) no soportado en delta_sync: {:?}",
                        s
                    );
                }
                segments.push(s);
            }
            _ => bail!(
                "Componente de ruta inválido encontrado durante el escaneo: {}",
                full_path.display()
            ),
        }
    }
    let rel = segments.join("/");
    if !is_safe_rel_path(&rel) {
        bail!("Ruta relativa no soportada en delta_sync: {rel:?}");
    }
    Ok(rel)
}

pub fn scan_saves_manifest(profile_id: &str, saves_dir: &Path) -> Result<SaveManifest> {
    let mut files = BTreeMap::new();
    if let Some(canon_root) = ensure_safe_saves_root(saves_dir)? {
        let mut buf = vec![0u8; STREAM_BUF_SIZE];
        walk_m(saves_dir, &canon_root, saves_dir, &mut files, &mut buf)?;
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
    canon_root: &Path,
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
            walk_m(root, canon_root, &p, out, buf)?;
        } else if meta.is_file() {
            let rel = canonical_rel_key(root, &p)?;
            let mut file = open_safe_save_file(root, canon_root, &rel)?;
            let (sha256, size_bytes) = sha256_hex_streaming_file(&mut file, buf)?;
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
    let Some(canon_root) = ensure_safe_saves_root(&saves)? else {
        return Ok(None);
    };
    let m = scan_saves_manifest("rollback", &saves)?;
    if m.files.is_empty() {
        return Ok(None);
    }
    let zpath = pdir.join(format!("rollback_{}.zip", m.generated_at_unix));
    let build_res = (|| -> Result<()> {
        let mut zip = ZipWriter::new(File::create(&zpath)?);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for rel in m.files.keys() {
            let mut file = open_safe_save_file(&saves, &canon_root, rel)?;
            zip.start_file(format!("saves/{rel}"), opts)?;
            io::copy(&mut file, &mut zip)?;
        }
        zip.finish()?;
        Ok(())
    })();
    if let Err(err) = build_res {
        let _ = fs::remove_file(&zpath);
        return Err(err);
    }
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
    let targets: Vec<String> = if force_full {
        cur.files.keys().cloned().collect()
    } else {
        delta.changed_paths()
    };
    let canon_root = if targets.is_empty() {
        None
    } else {
        Some(ensure_safe_saves_root(&saves)?.ok_or_else(|| {
            anyhow::anyhow!(
                "El directorio saves no existe para empaquetar {} archivo(s) planificados",
                targets.len()
            )
        })?)
    };

    let build_res = (|| -> Result<usize> {
        let mut zip = ZipWriter::new(
            File::create(out).with_context(|| format!("Creando {}", out.display()))?,
        );
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file("profile.toml", opts)?;
        zip.write_all(profile_toml.as_bytes())?;
        zip.start_file("manifest.toml", opts)?;
        zip.write_all(toml::to_string_pretty(cur)?.as_bytes())?;
        let mut n = 0;
        if let Some(canon) = canon_root.as_deref() {
            for rel in &targets {
                let mut file = open_safe_save_file(&saves, canon, rel)?;
                zip.start_file(format!("saves/{rel}"), opts)?;
                io::copy(&mut file, &mut zip)?;
                n += 1;
            }
        }
        zip.finish()?;
        Ok(n)
    })();
    if let Err(err) = build_res {
        let _ = fs::remove_file(out);
        return Err(err);
    }
    build_res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_path_traversal_and_unsafe_paths_but_allows_unix_colons() {
        assert!(is_safe_rel_path("slot1/save.dat"));
        assert!(is_safe_rel_path("profile.sav"));
        assert!(is_safe_rel_path("slot:1.sav"));
        assert!(is_safe_rel_path("sub/backup:2026.dat"));
        assert!(!is_safe_rel_path(""));
        assert!(!is_safe_rel_path("../secret.txt"));
        assert!(!is_safe_rel_path("slot1/../../etc/passwd"));
        assert!(!is_safe_rel_path("/etc/passwd"));
        assert!(!is_safe_rel_path("\\windows\\system32"));
        assert!(!is_safe_rel_path("dir\\file.sav"));
        assert!(!is_safe_rel_path("C:secret.txt"));
        assert!(!is_safe_rel_path("save\0.dat"));
    }

    #[test]
    fn write_delta_bundle_errors_when_planned_target_is_missing() {
        let dir = std::env::temp_dir().join(format!(
            "tessel_delta_missing_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let saves = dir.join("saves");
        fs::create_dir_all(&saves).unwrap();
        let mut cur = SaveManifest::default();
        cur.files.insert(
            "vanished.sav".to_string(),
            SaveFileRecord {
                rel_path: "vanished.sav".to_string(),
                sha256: "0".repeat(64),
                size_bytes: 12,
            },
        );
        let delta = SaveDeltaSet {
            added: vec!["vanished.sav".to_string()],
            ..Default::default()
        };
        let out_zip = dir.join("bundle.zip");
        let res = write_delta_bundle(&dir, "name = \"p\"\n", &cur, &delta, false, &out_zip);
        assert!(res.is_err(), "missing planned target must return Err");
        assert!(!out_zip.exists(), "partial zip must be cleaned up on Err");
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinked_saves_root_and_intermediate_ancestor_and_backslash_filename() {
        use std::os::unix::fs::symlink;
        let dir = std::env::temp_dir().join(format!(
            "tessel_delta_sec_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let real_outside = dir.join("outside");
        fs::create_dir_all(&real_outside).unwrap();
        fs::write(real_outside.join("secret.sav"), b"secret").unwrap();

        // 1. Symlinked saves root must fail scan & rollback
        let link_root = dir.join("saves_link");
        symlink(&real_outside, &link_root).unwrap();
        assert!(scan_saves_manifest("p", &link_root).is_err());

        // 2. Intermediate symlink ancestor must fail open_safe_save_file
        let saves = dir.join("saves");
        fs::create_dir_all(&saves).unwrap();
        symlink(&real_outside, saves.join("linked_dir")).unwrap();
        let canon = ensure_safe_saves_root(&saves).unwrap().unwrap();
        assert!(open_safe_save_file(&saves, &canon, "linked_dir/secret.sav").is_err());

        // 3. Literal backslash in Unix filename must return explicit error (not silently rewritten)
        let bad_saves = dir.join("bad_saves");
        fs::create_dir_all(&bad_saves).unwrap();
        fs::write(bad_saves.join("foo\\bar.sav"), b"data").unwrap();
        assert!(scan_saves_manifest("p", &bad_saves).is_err());

        // 4. Valid colon filename is scanned and bundled cleanly
        let ok_saves = dir.join("ok_saves");
        fs::create_dir_all(&ok_saves).unwrap();
        fs::write(ok_saves.join("slot:1.sav"), b"payload").unwrap();
        let m = scan_saves_manifest("p", &ok_saves).unwrap();
        assert!(m.files.contains_key("slot:1.sav"));

        let _ = fs::remove_dir_all(&dir);
    }
}
