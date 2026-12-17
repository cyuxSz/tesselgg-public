#![forbid(unsafe_code)]
use anyhow::{bail, Result};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const INPUT_DGRAM_MAGIC: u8 = 0x49;
pub const INPUT_DGRAM_VERSION: u8 = 0x02;
pub const PIGGYBACK_DEPTH: usize = 4;
pub const WATCHDOG_TIMEOUT_MS: u64 = 250;
pub const SAMPLE_WIRE_LEN: usize = 24;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InputTickSample {
    pub tick: u32, pub pad_buttons: u16, pub left_trigger: u8, pub right_trigger: u8,
    pub thumb_lx: i16, pub thumb_ly: i16, pub thumb_rx: i16, pub thumb_ry: i16,
    pub mouse_dx: i16, pub mouse_dy: i16, pub mouse_buttons: u8, pub key_event_flags: u8, pub key_vk: u16,
}
impl InputTickSample {
    pub fn neutral(tick: u32) -> Self { Self { tick, ..Default::default() } }
    pub fn write_to(&self, d: &mut [u8]) {
        d[0..4].copy_from_slice(&self.tick.to_le_bytes()); d[4..6].copy_from_slice(&self.pad_buttons.to_le_bytes());
        d[6] = self.left_trigger; d[7] = self.right_trigger;
        d[8..10].copy_from_slice(&self.thumb_lx.to_le_bytes()); d[10..12].copy_from_slice(&self.thumb_ly.to_le_bytes());
        d[12..14].copy_from_slice(&self.thumb_rx.to_le_bytes()); d[14..16].copy_from_slice(&self.thumb_ry.to_le_bytes());
        d[16..18].copy_from_slice(&self.mouse_dx.to_le_bytes()); d[18..20].copy_from_slice(&self.mouse_dy.to_le_bytes());
        d[20] = self.mouse_buttons; d[21] = self.key_event_flags; d[22..24].copy_from_slice(&self.key_vk.to_le_bytes());
    }
    pub fn read_from(s: &[u8]) -> Option<Self> {
        if s.len() < SAMPLE_WIRE_LEN { return None; }
        Some(Self {
            tick: u32::from_le_bytes([s[0], s[1], s[2], s[3]]), pad_buttons: u16::from_le_bytes([s[4], s[5]]), left_trigger: s[6], right_trigger: s[7],
            thumb_lx: i16::from_le_bytes([s[8], s[9]]), thumb_ly: i16::from_le_bytes([s[10], s[11]]), thumb_rx: i16::from_le_bytes([s[12], s[13]]), thumb_ry: i16::from_le_bytes([s[14], s[15]]),
            mouse_dx: i16::from_le_bytes([s[16], s[17]]), mouse_dy: i16::from_le_bytes([s[18], s[19]]), mouse_buttons: s[20], key_event_flags: s[21], key_vk: u16::from_le_bytes([s[22], s[23]]),
        })
    }
}

pub struct PiggybackInputSender { seat: u8, next_tick: u32, hist: VecDeque<InputTickSample> }
impl PiggybackInputSender {
    pub fn new(seat: u8) -> Self { Self { seat, next_tick: 1, hist: VecDeque::with_capacity(PIGGYBACK_DEPTH) } }
    pub fn push_and_build(&mut self, mut s: InputTickSample, ack: u32, bits: u32, max_dgram: usize) -> Result<Vec<u8>> {
        s.tick = self.next_tick; self.next_tick = self.next_tick.wrapping_add(1).max(1);
        if self.hist.len() == PIGGYBACK_DEPTH { self.hist.pop_front(); }
        self.hist.push_back(s);
        let len = 12 + self.hist.len() * SAMPLE_WIRE_LEN;
        if len > max_dgram { bail!("Excede max_datagram_size"); }
        let mut buf = vec![0u8; len];
        buf[0] = INPUT_DGRAM_MAGIC; buf[1] = INPUT_DGRAM_VERSION; buf[2] = self.seat; buf[3] = self.hist.len() as u8;
        buf[4..8].copy_from_slice(&ack.to_le_bytes()); buf[8..12].copy_from_slice(&bits.to_le_bytes());
        for (i, item) in self.hist.iter().enumerate() { item.write_to(&mut buf[12 + i * SAMPLE_WIRE_LEN..12 + (i + 1) * SAMPLE_WIRE_LEN]); }
        Ok(buf)
    }
}

#[derive(Default)]
pub struct AdaptiveInputReceiver { highest: u32, ack_bits: u32, last_rx: Option<Instant>, tripped: bool }
impl AdaptiveInputReceiver {
    pub fn ingest(&mut self, buf: &[u8]) -> Result<Vec<InputTickSample>> {
        if buf.len() < 12 + SAMPLE_WIRE_LEN || buf[0] != INPUT_DGRAM_MAGIC || buf[1] != INPUT_DGRAM_VERSION { bail!("Datagrama inválido"); }
        let count = buf[3] as usize;
        if count == 0 || count > PIGGYBACK_DEPTH || buf.len() < 12 + count * SAMPLE_WIRE_LEN { bail!("Conteo inválido"); }
        self.last_rx = Some(Instant::now()); self.tripped = false;
        let mut out = Vec::new();
        for i in 0..count {
            if let Some(s) = InputTickSample::read_from(&buf[12 + i * SAMPLE_WIRE_LEN..12 + (i + 1) * SAMPLE_WIRE_LEN]) {
                if s.tick > self.highest {
                    let diff = s.tick - self.highest;
                    self.ack_bits = if diff >= 32 { 1 } else { (self.ack_bits << diff) | 1 };
                    self.highest = s.tick; out.push(s);
                }
            }
        }
        Ok(out)
    }
    pub fn poll_watchdog(&mut self) -> Option<InputTickSample> {
        if !self.tripped && self.last_rx?.elapsed() >= Duration::from_millis(WATCHDOG_TIMEOUT_MS) { self.tripped = true; return Some(InputTickSample::neutral(self.highest)); }
        None
    }
}
