#![forbid(unsafe_code)]
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_WEB_GUESTS: usize = 3;
pub const WEB_INPUT_MAGIC: u8 = 0x57;
pub const WEB_INPUT_PACKET_LEN: usize = 16;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WebGuestTicket { pub seat_index: u8, pub room_id: String, pub host_local_url: String, pub auth_pin: String, pub expires_at_unix: u64 }
impl WebGuestTicket {
    pub fn new(seat_index: u8, room_id: String, host_local_url: String, auth_pin: String) -> Result<Self> {
        if seat_index == 0 || seat_index > MAX_WEB_GUESTS as u8 { bail!("Asiento web fuera de rango (1..=3)."); }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        Ok(Self { seat_index, room_id, host_local_url, auth_pin, expires_at_unix: now + 15 * 60 })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WebTouchPadPacket { pub seat_index: u8, pub buttons_mask: u16, pub left_trigger: u8, pub right_trigger: u8, pub thumb_lx: i16, pub thumb_ly: i16, pub thumb_rx: i16, pub thumb_ry: i16, pub seq: u16 }
impl WebTouchPadPacket {
    pub fn encode(self) -> [u8; WEB_INPUT_PACKET_LEN] {
        let mut b = [0u8; WEB_INPUT_PACKET_LEN];
        b[0] = WEB_INPUT_MAGIC; b[1] = self.seat_index; b[2..4].copy_from_slice(&self.buttons_mask.to_le_bytes());
        b[4] = self.left_trigger; b[5] = self.right_trigger;
        b[6..8].copy_from_slice(&self.thumb_lx.to_le_bytes()); b[8..10].copy_from_slice(&self.thumb_ly.to_le_bytes());
        b[10..12].copy_from_slice(&self.thumb_rx.to_le_bytes()); b[12..14].copy_from_slice(&self.thumb_ry.to_le_bytes());
        b[14..16].copy_from_slice(&self.seq.to_le_bytes()); b
    }
    pub fn decode(buf: &[u8]) -> Result<Self> {
        if buf.len() != WEB_INPUT_PACKET_LEN || buf[0] != WEB_INPUT_MAGIC { bail!("Paquete web inválido."); }
        Ok(Self {
            seat_index: buf[1], buttons_mask: u16::from_le_bytes([buf[2], buf[3]]), left_trigger: buf[4], right_trigger: buf[5],
            thumb_lx: i16::from_le_bytes([buf[6], buf[7]]), thumb_ly: i16::from_le_bytes([buf[8], buf[9]]),
            thumb_rx: i16::from_le_bytes([buf[10], buf[11]]), thumb_ry: i16::from_le_bytes([buf[12], buf[13]]),
            seq: u16::from_le_bytes([buf[14], buf[15]]),
        })
    }
}
