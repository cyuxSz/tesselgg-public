#![forbid(unsafe_code)]
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VirtualBusKind { HidMaestroUmdf, ViiperUsbip, ViGEmBusLegacy, NoneAvailable }
impl VirtualBusKind {
    pub fn label(self) -> &'static str {
        match self { Self::HidMaestroUmdf => "HIDMaestro (UMDF2 Modo Usuario)", Self::ViiperUsbip => "VIIPER (USB/IP Modo Usuario)", Self::ViGEmBusLegacy => "ViGEmBus 1.22.0 (Legado WHQL)", Self::NoneAvailable => "Sin bus virtual" }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EmulatedPersona { Xbox360, XboxOneSeries, DualShock4, DualSensePs5, SwitchPro }
impl EmulatedPersona { pub fn viiper_device_type(self) -> &'static str { match self { Self::DualShock4 | Self::DualSensePs5 => "ds4", _ => "xbox360" } } }
#[derive(Debug, Clone)]
pub struct DetectedInputBackends { pub hidmaestro_installed: bool, pub viiper_available: bool, pub vigembus_installed: bool, pub preferred: VirtualBusKind }

pub fn detect_available_backends(viiper_addr: &str) -> DetectedInputBackends {
    let hid = Path::new(r"C:\Windows\System32\drivers\UMDF\HIDMaestro.dll").is_file() || Path::new(r"C:\Program Files\HIDMaestro\HIDMaestro.Core.dll").is_file();
    let vii = TcpStream::connect_timeout(&viiper_addr.parse().unwrap_or_else(|_| "127.0.0.1:3242".parse().unwrap()), Duration::from_millis(100)).is_ok();
    let vig = Path::new(r"C:\Windows\System32\drivers\ViGEmBus.sys").is_file();
    let preferred = if hid { VirtualBusKind::HidMaestroUmdf } else if vii { VirtualBusKind::ViiperUsbip } else if vig { VirtualBusKind::ViGEmBusLegacy } else { VirtualBusKind::NoneAvailable };
    DetectedInputBackends { hidmaestro_installed: hid, viiper_available: vii, vigembus_installed: vig, preferred }
}

pub struct ViiperSessionClient { stream: TcpStream, bus_id: u32, device_id: String }
impl ViiperSessionClient {
    pub fn connect_and_spawn(addr: &str, bus_id: u32, persona: EmulatedPersona) -> Result<Self> {
        let sa = addr.parse().with_context(|| format!("Dirección VIIPER inválida: '{addr}'"))?;
        let mut stream = TcpStream::connect_timeout(&sa, Duration::from_millis(400))?;
        let _ = send_cmd(&mut stream, &format!("bus create {bus_id}"));
        let resp = send_cmd(&mut stream, &format!("device add {bus_id} {}", persona.viiper_device_type()))?;
        Ok(Self { stream, bus_id, device_id: resp.split_whitespace().last().unwrap_or("0").trim().to_string() })
    }
}
impl Drop for ViiperSessionClient { fn drop(&mut self) { let _ = send_cmd(&mut self.stream, &format!("device remove {} {}", self.bus_id, self.device_id)); } }
fn send_cmd(stream: &mut TcpStream, cmd: &str) -> Result<String> {
    if cmd.contains('\0') { bail!("Comando nulo"); }
    stream.write_all(cmd.as_bytes())?; stream.write_all(b"\0")?; stream.flush()?;
    let mut r = BufReader::new(stream); let mut buf = Vec::new(); r.read_until(0, &mut buf)?;
    if buf.last() == Some(&0) { buf.pop(); }
    Ok(String::from_utf8_lossy(&buf).trim().to_string())
}
