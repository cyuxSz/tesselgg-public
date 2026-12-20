#![forbid(unsafe_code)]
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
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
    let p = Path::new(t);
    if p.is_absolute() { return false; }
    let mut depth = 0i32;
    for comp in p.components() {
        match comp { Component::Normal(_) => depth += 1, Component::CurDir => {}, _ => return false }
    }
    depth > 0
}
fn is_reparse_or_symlink(meta: &fs::Metadata) -> bool {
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

pub fn resolve_confined_path(base_dir: &Path, rel: &str) -> Result<PathBuf> {
    if !is_safe_relative_subpath(rel) { bail!("Path Traversal bloqueado: '{rel}'"); }
    let canonical_base = if base_dir.exists() {
        let base_meta = fs::symlink_metadata(base_dir)
            .with_context(|| format!("No se pudo inspeccionar base {}", base_dir.display()))?;
        if is_reparse_or_symlink(&base_meta) {
            bail!("Enlace simbólico o junction bloqueado en directorio base: '{}'", base_dir.display());
        }
        Some(fs::canonicalize(base_dir).with_context(|| format!("No se pudo resolver base {}", base_dir.display()))?)
    } else {
        None
    };
    let mut cursor = base_dir.to_path_buf();
    for comp in Path::new(rel).components() {
        if let Component::Normal(seg) = comp {
            cursor.push(seg);
            if let Ok(meta) = fs::symlink_metadata(&cursor) {
                if is_reparse_or_symlink(&meta) {
                    bail!("Enlace simbólico o junction bloqueado en ruta confinada: '{}'", cursor.display());
                }
                if let Some(ref cbase) = canonical_base {
                    let resolved = fs::canonicalize(&cursor)
                        .with_context(|| format!("No se pudo verificar confinamiento de {}", cursor.display()))?;
                    if !resolved.starts_with(cbase) {
                        bail!("Escape de ruta confinada bloqueado: '{rel}'");
                    }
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
