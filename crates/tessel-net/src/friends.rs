#![forbid(unsafe_code)]
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tessel_core::handler::SessionMode;
use tessel_core::room_validation::{current_unix_secs, validate_room_code_raw, validate_room_fields, DEFAULT_ROOM_TTL_SECS};
use tessel_core::safe_store::{load_toml, save_toml, Loaded};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TailscalePeer {
    pub ip: String,
    pub online: bool,
    pub relay: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TailscaleState {
    #[serde(default)]
    pub peers: Vec<TailscalePeer>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FriendEntry { pub id: String, pub nickname: String, pub tailscale_ip: String, pub steam_id: u64, #[serde(default)] pub mac_address: String }
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FriendStore { #[serde(default)] pub friends: Vec<FriendEntry> }
impl FriendStore {
    pub fn load(file: &Path) -> Result<Loaded<Self>> { load_toml(file) }
    pub fn save(&self, file: &Path) -> Result<()> { save_toml(file, self) }
    pub fn upsert(&mut self, e: FriendEntry) { if let Some(ex) = self.friends.iter_mut().find(|f| f.tailscale_ip == e.tailscale_ip || f.id == e.id) { *ex = e; } else { self.friends.push(e); } }
}

#[derive(Debug, Clone)] pub struct FriendLiveStatus { pub entry: FriendEntry, pub online: bool, pub status_label: &'static str }
pub fn resolve_friends_status(store: &FriendStore, ts: &TailscaleState) -> Vec<FriendLiveStatus> {
    store.friends.iter().map(|f| match ts.peers.iter().find(|p| p.ip == f.tailscale_ip) {
        Some(p) if p.online && p.relay.trim().is_empty() => FriendLiveStatus { entry: f.clone(), online: true, status_label: "En línea · Directo P2P" },
        Some(p) if p.online => FriendLiveStatus { entry: f.clone(), online: true, status_label: "En línea · Relay DERP" },
        _ => FriendLiveStatus { entry: f.clone(), online: false, status_label: "Desconectado" },
    }).collect()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RoomInvite { pub host_name: String, pub host_ip: String, pub game_title: String, pub handler_id: String, pub mode: SessionMode, pub players: u8, pub udp_port: u16, pub room_secret: String, pub sunshine_app_name: String, pub expires_at_unix: u64 }
impl RoomInvite {
    pub fn with_default_ttl(host_name: String, host_ip: String, game_title: String, handler_id: String, mode: SessionMode, players: u8, udp_port: u16, room_secret: String) -> Self {
        Self { host_name, host_ip, game_title, handler_id, mode, players, udp_port, room_secret, sunshine_app_name: "TesselGG Desktop".into(), expires_at_unix: current_unix_secs() + DEFAULT_ROOM_TTL_SECS }
    }
}

pub fn encode_friend_code(e: &FriendEntry) -> Result<String> { Ok(format!("TESSEL-FRIEND-{}", b64e(&serde_json::to_vec(e)?))) }
pub fn decode_friend_code(c: &str) -> Result<FriendEntry> {
    let p = c.trim().strip_prefix("TESSEL-FRIEND-").context("Prefijo TESSEL-FRIEND-")?;
    let mut e: FriendEntry = serde_json::from_slice(&b64d(p)?)?;
    e.id = e.nickname.to_lowercase().chars().map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' }).collect(); Ok(e)
}
pub fn encode_room_code(inv: &RoomInvite) -> Result<String> { Ok(format!("TESSEL-ROOM-{}", b64e(&serde_json::to_vec(inv)?))) }
pub fn decode_room_code(c: &str) -> Result<RoomInvite> {
    validate_room_code_raw(c)?;
    let inv: RoomInvite = serde_json::from_slice(&b64d(c.trim().strip_prefix("TESSEL-ROOM-").unwrap())?)?;
    let _ = validate_room_fields(&inv.host_ip, &inv.sunshine_app_name, inv.expires_at_unix)?; Ok(inv)
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
fn b64e(inp: &[u8]) -> String {
    let mut o = String::new();
    for c in inp.chunks(3) {
        let (b0, b1, b2) = (c[0], if c.len() > 1 { c[1] } else { 0 }, if c.len() > 2 { c[2] } else { 0 });
        o.push(B64[(b0 >> 2) as usize] as char); o.push(B64[(((b0 & 3) << 4) | (b1 >> 4)) as usize] as char);
        if c.len() > 1 { o.push(B64[(((b1 & 15) << 2) | (b2 >> 6)) as usize] as char); }
        if c.len() > 2 { o.push(B64[(b2 & 63) as usize] as char); }
    }
    o
}
fn b64v(c: u8) -> Option<u8> { match c { b'A'..=b'Z' => Some(c - b'A'), b'a'..=b'z' => Some(c - b'a' + 26), b'0'..=b'9' => Some(c - b'0' + 52), b'-' => Some(62), b'_' => Some(63), _ => None } }
fn b64d(inp: &str) -> Result<Vec<u8>> {
    let b = inp.trim_end_matches('=').as_bytes(); let (mut o, mut i) = (Vec::new(), 0);
    while i < b.len() {
        let r = b.len() - i; if r == 1 { bail!("b64"); }
        let (v0, v1) = (b64v(b[i]).context("b64")?, b64v(b[i + 1]).context("b64")?);
        o.push((v0 << 2) | (v1 >> 4));
        if r > 2 { let v2 = b64v(b[i + 2]).context("b64")?; o.push(((v1 & 15) << 4) | (v2 >> 2)); if r > 3 { let v3 = b64v(b[i + 3]).context("b64")?; o.push(((v2 & 3) << 6) | v3); } }
        i += 4;
    }
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn una_lista_de_amigos_danada_se_aparta_antes_de_guardar() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("tessel-amigos-{}-{}", std::process::id(), current_unix_secs()));
        std::fs::create_dir(&dir)?;
        let file = dir.join("friends.toml");
        std::fs::write(&file, b"friends = [")?;
        let loaded = FriendStore::load(&file)?;
        assert!(loaded.warning.is_some());
        loaded.value.save(&file)?;
        let mut kept = Vec::new();
        for entry in std::fs::read_dir(&dir)? { kept.push(std::fs::read(entry?.path())?); }
        std::fs::remove_dir_all(&dir)?;
        assert_eq!(kept.len(), 2);
        assert!(kept.iter().any(|raw| raw == b"friends = ["));
        Ok(())
    }
}
