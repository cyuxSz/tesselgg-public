#![forbid(unsafe_code)]
use anyhow::{bail, Context, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

pub const VAULT_FORMAT_VERSION: u8 = 1;
pub const OWASP_MEMORY_KIB: u32 = 19 * 1024;
pub const OWASP_TIME_COST: u32 = 2;
pub const OWASP_FIXED_PARALLELISM: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VaultHeader { pub version: u8, pub memory_kib: u32, pub time_cost: u32, pub parallelism: u32, pub salt: [u8; 16], pub nonce: [u8; 12] }
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncryptedVaultFile { pub header: VaultHeader, pub ciphertext: Vec<u8> }

fn derive_key(pass: &str, h: &VaultHeader) -> Result<Zeroizing<[u8; 32]>> {
    if pass.is_empty() || h.parallelism == 0 || h.memory_kib < 8 * 1024 || h.time_cost == 0 { bail!("Parámetros Argon2id inválidos."); }
    let params = Params::new(h.memory_kib, h.time_cost, h.parallelism, Some(32)).map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params).hash_password_into(pass.as_bytes(), &h.salt, key.as_mut()).map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(key)
}

pub fn seal_portable_vault(passphrase: &str, plaintext: &[u8]) -> Result<EncryptedVaultFile> {
    let (mut salt, mut nonce) = ([0u8; 16], [0u8; 12]);
    OsRng.fill_bytes(&mut salt); OsRng.fill_bytes(&mut nonce);
    let header = VaultHeader { version: VAULT_FORMAT_VERSION, memory_kib: OWASP_MEMORY_KIB, time_cost: OWASP_TIME_COST, parallelism: OWASP_FIXED_PARALLELISM, salt, nonce };
    let key = derive_key(passphrase, &header)?;
    let cipher = ChaCha20Poly1305::new_from_slice(key.as_ref()).map_err(|_| anyhow::anyhow!("Clave AEAD inválida"))?;
    let aad = serde_json::to_vec(&header).context("AAD")?;
    let ciphertext = cipher.encrypt(Nonce::from_slice(&header.nonce), Payload { msg: plaintext, aad: &aad }).map_err(|_| anyhow::anyhow!("Encrypt error"))?;
    Ok(EncryptedVaultFile { header, ciphertext })
}

pub fn open_portable_vault(passphrase: &str, vault: &EncryptedVaultFile) -> Result<Zeroizing<Vec<u8>>> {
    if vault.header.version != VAULT_FORMAT_VERSION { bail!("Versión de bóveda no soportada"); }
    let key = derive_key(passphrase, &vault.header)?;
    let cipher = ChaCha20Poly1305::new_from_slice(key.as_ref()).map_err(|_| anyhow::anyhow!("Clave AEAD inválida"))?;
    let aad = serde_json::to_vec(&vault.header).context("AAD")?;
    let pt = cipher.decrypt(Nonce::from_slice(&vault.header.nonce), Payload { msg: &vault.ciphertext, aad: &aad }).map_err(|_| anyhow::anyhow!("Contraseña incorrecta o bóveda alterada"))?;
    Ok(Zeroizing::new(pt))
}
