#![forbid(unsafe_code)]
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignedHandlerRecord { pub id: String, pub name: String, pub version: String, pub min_tessel_version: String, pub download_url: String, pub sha256: String, pub author: String, pub zero_hook_compatible: bool }
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SignedHandlerRegistry { #[serde(default)] pub handlers: Vec<SignedHandlerRecord> }

pub fn verify_handler_payload(record: &SignedHandlerRecord, bytes: &[u8]) -> Result<()> {
    if !record.download_url.starts_with("https://") { bail!("Solo HTTPS permitido"); }
    let exp = record.sha256.trim();
    if exp.len() != 64 || !exp.chars().all(|c| c.is_ascii_hexdigit()) { bail!("SHA-256 inválido"); }
    let mut h = Sha256::new(); h.update(bytes);
    let act: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if !act.eq_ignore_ascii_case(exp) { bail!("Integridad SHA-256 fallida"); }
    Ok(())
}
