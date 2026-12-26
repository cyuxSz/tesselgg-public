#![forbid(unsafe_code)]
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use subtle::ConstantTimeEq;

pub fn is_safe_handler_id(id: &str) -> bool {
    let t = id.trim();
    !t.is_empty() && t.len() <= 64 && t != "." && t != ".." && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}
pub fn is_safe_executable_name(name: &str) -> bool {
    let t = name.trim();
    !t.is_empty() && t.len() <= 128 && !t.contains('/') && !t.contains('\\') && !t.contains("..") && !t.contains(':') && !t.chars().any(|c| c.is_control())
}
pub fn is_safe_relative_subpath(rel: &str) -> bool {
    let t = rel.trim();
    if t.is_empty() || t.contains('\0') || t.starts_with('/') || t.starts_with('\\') { return false; }
    let p = Path::new(rel);
    if p.is_absolute() { return false; }
    let mut depth = 0i32;
    for comp in p.components() {
        match comp { Component::Normal(_) => depth += 1, Component::CurDir => {}, _ => return false }
    }
    depth > 0
}
pub(crate) fn is_reparse_or_symlink(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

pub(crate) fn non_link_metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if is_reparse_or_symlink(&meta) {
                bail!("Enlace simbólico o junction bloqueado en ruta confinada: '{}'", path.display());
            }
            Ok(Some(meta))
        }
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err)
            .with_context(|| format!("No se pudo inspeccionar {}", path.display())),
    }
}

pub fn resolve_confined_path(base_dir: &Path, rel: &str) -> Result<PathBuf> {
    if !is_safe_relative_subpath(rel) {
        bail!("Path Traversal bloqueado: '{rel}'");
    }

    let canonical_base = match non_link_metadata(base_dir)? {
        Some(meta) => {
            if !meta.is_dir() {
                bail!("La base de la ruta confinada no es un directorio: '{}'", base_dir.display());
            }
            Some(fs::canonicalize(base_dir).with_context(|| {
                format!("No se pudo resolver base {}", base_dir.display())
            })?)
        }
        None => None,
    };

    let mut cursor = base_dir.to_path_buf();

    for comp in Path::new(rel).components() {
        match comp {
            Component::Normal(seg) => cursor.push(seg),
            Component::CurDir => continue,
            _ => bail!("Path Traversal bloqueado: '{rel}'"),
        }

        if non_link_metadata(&cursor)?.is_some() {
            if let Some(ref cbase) = canonical_base {
                let resolved = fs::canonicalize(&cursor)
                    .with_context(|| format!("No se pudo verificar confinamiento de {}", cursor.display()))?;

                if !resolved.starts_with(cbase) {
                    bail!("Escape de ruta confinada bloqueado: '{rel}'");
                }
            }
        }
    }

    Ok(cursor)
}
pub fn sanitize_launch_args(raw: &[String]) -> Result<Vec<String>> {
    const BAD: &[char] = &['|', '&', ';', '`', '$', '\n', '\r', '\0'];
    let mut out = Vec::with_capacity(raw.len());
    for a in raw { if a.chars().any(|c| BAD.contains(&c)) { bail!("Argumento inseguro: '{a}'"); } out.push(a.clone()); }
    Ok(out)
}
pub fn generate_random_room_secret() -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let mut h = Sha256::new(); h.update(nanos.to_le_bytes()); h.update(std::process::id().to_le_bytes()); h.update(b"tesselgg-v091");
    let e = h.finalize();
    format!("tessel-{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}", e[0], e[1], e[2], e[3], e[4], e[5])
}
pub fn derive_hmac_key(pass: &str) -> [u8; 32] {
    let mut h = Sha256::new(); h.update(b"tesselgg-hmac-v1:"); h.update(pass.trim().as_bytes());
    let mut out = [0u8; 32]; out.copy_from_slice(&h.finalize()); out
}
pub fn compute_hmac_tag8(key: &[u8; 32], msg: &[u8]) -> [u8; 8] {
    let (mut ip, mut op) = ([0x36u8; 64], [0x5cu8; 64]);
    for i in 0..32 { ip[i] ^= key[i]; op[i] ^= key[i]; }
    let mut i_h = Sha256::new(); i_h.update(ip); i_h.update(msg);
    let mut o_h = Sha256::new(); o_h.update(op); o_h.update(i_h.finalize());
    let mut tag = [0u8; 8]; tag.copy_from_slice(&o_h.finalize()[..8]); tag
}
pub fn verify_hmac_tag8(key: &[u8; 32], msg: &[u8], provided: &[u8]) -> bool { provided.len() == 8 && bool::from(compute_hmac_tag8(key, msg).ct_eq(provided)) }
pub fn compute_file_sha256(path: &Path) -> Result<String> {
    let data = fs::read(path).with_context(|| format!("No se pudo leer {}", path.display()))?;
    let mut h = Sha256::new(); h.update(&data);
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToolsChecksums { #[serde(default)] pub sha256: HashMap<String, String> }
impl ToolsChecksums {
    pub fn load(ws: &Path) -> Self { fs::read_to_string(ws.join("tools").join("checksums.toml")).ok().and_then(|r| toml::from_str(&r).ok()).unwrap_or_default() }
    pub fn verify_tool(&self, ws: &Path, rel: &str) -> Result<Option<bool>> {
        let fp = ws.join("tools").join(rel); if !fp.exists() { return Ok(None); }
        let Some(exp) = self.sha256.get(rel) else { return Ok(None); };
        if compute_file_sha256(&fp)?.eq_ignore_ascii_case(exp.trim()) { Ok(Some(true)) } else { bail!("SHA-256 inválido en tools/{rel}"); }
    }
}
pub fn resolve_tailscale_binary() -> PathBuf {
    #[cfg(windows)] {
        for c in [PathBuf::from(r"C:\Program Files\Tailscale\tailscale.exe"), PathBuf::from(r"C:\Program Files (x86)\Tailscale\tailscale.exe")] { if c.is_file() { return c; } }
        PathBuf::from(r"C:\Program Files\Tailscale\tailscale.exe")
    }
    #[cfg(not(windows))] { PathBuf::from("tailscale") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            static NEXT_ID: AtomicU64 = AtomicU64::new(0);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();

            let path = std::env::temp_dir().join(format!(
                "tessel-security-{}-{nanos}-{}",
                std::process::id(),
                NEXT_ID.fetch_add(1, Ordering::Relaxed)
            ));

            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn confined_path_allows_missing_regular_components() {
        let temp = TestDir::new();

        assert_eq!(
            resolve_confined_path(&temp.0, "steam_settings/steam_appid.txt").unwrap(),
            temp.0.join("steam_settings").join("steam_appid.txt")
        );
    }

    #[test]
    fn confined_path_rejects_regular_file_as_base() {
        let temp = TestDir::new();
        let file = temp.0.join("file.txt");

        fs::write(&file, b"test").unwrap();

        assert!(resolve_confined_path(&file, "child.txt").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn confined_path_rejects_dangling_symlink_base() {
        use std::os::unix::fs::symlink;

        let temp = TestDir::new();
        let base = temp.0.join("instance");
        let missing = temp.0.join("missing");

        symlink(&missing, &base).unwrap();

        assert!(resolve_confined_path(&base, "steam_settings").is_err());
        assert!(!missing.exists());
    }

    #[cfg(unix)]
    #[test]
    fn confined_path_rejects_dangling_settings_file() {
        use std::os::unix::fs::symlink;

        let temp = TestDir::new();
        let settings = temp.0.join("steam_settings");
        let missing = temp.0.join("missing.txt");

        fs::create_dir(&settings).unwrap();
        symlink(&missing, settings.join("steam_appid.txt")).unwrap();

        assert!(resolve_confined_path(
            &temp.0,
            "steam_settings/steam_appid.txt"
        ).is_err());
    }
}