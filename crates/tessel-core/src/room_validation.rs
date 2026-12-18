#![forbid(unsafe_code)]
use anyhow::{bail, Result};
use std::net::IpAddr;
use std::time::{SystemTime, UNIX_EPOCH};
pub const MAX_ROOM_CODE_LEN: usize = 4096;
pub const DEFAULT_ROOM_TTL_SECS: u64 = 15 * 60;
pub fn current_unix_secs() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }
pub fn validate_room_code_raw(code: &str) -> Result<()> {
    let t = code.trim();
    if t.is_empty() || t.len() > MAX_ROOM_CODE_LEN || !t.starts_with("TESSEL-ROOM-") { bail!("Código inválido o > 4 KB."); }
    Ok(())
}
pub fn validate_room_fields(host_ip: &str, app_name: &str, expires_at_unix: u64) -> Result<IpAddr> {
    let ip: IpAddr = host_ip.trim().parse().map_err(|_| anyhow::anyhow!("IP del Host inválida"))?;
    let app = app_name.trim();
    if app.len() > 80 || app.starts_with('-') || app.chars().any(|c| c.is_control() || matches!(c, '"' | '\'' | '&' | '|' | ';' | '`')) { bail!("App Sunshine insegura"); }
    if expires_at_unix > 0 && current_unix_secs() > expires_at_unix { bail!("Código de sala expirado."); }
    Ok(ip)
}
