//! Mandos que este equipo ve como si estuvieran conectados: así juega quien está en otro.
//!
//! Hace falta el controlador ViGEmBus, que instala cada quien. TesselGG no lo trae ni lo descarga.

use std::io;

use crate::xinput::XInputPad;

/// Un mando de Xbox 360. Al soltarlo se desconecta.
#[cfg(windows)]
pub struct VirtualPad(vigem_client::Xbox360Wired<vigem_client::Client>);

#[cfg(windows)]
fn failed(error: vigem_client::Error) -> io::Error {
    match error {
        vigem_client::Error::BusNotFound => io::ErrorKind::NotFound.into(),
        error => io::Error::other(error.to_string()),
    }
}

#[cfg(windows)]
impl VirtualPad {
    /// `NotFound` si falta el controlador.
    pub fn plug() -> io::Result<Self> {
        let client = vigem_client::Client::connect().map_err(failed)?;
        let mut pad = vigem_client::Xbox360Wired::new(client, vigem_client::TargetId::XBOX360_WIRED);
        pad.plugin().map_err(failed)?;
        pad.wait_ready().map_err(failed)?;
        Ok(Self(pad))
    }

    pub fn set(&mut self, pad: &XInputPad) -> io::Result<()> {
        let state = vigem_client::XGamepad {
            buttons: vigem_client::XButtons { raw: pad.buttons },
            left_trigger: pad.triggers.0,
            right_trigger: pad.triggers.1,
            thumb_lx: pad.left.0,
            thumb_ly: pad.left.1,
            thumb_rx: pad.right.0,
            thumb_ry: pad.right.1,
        };
        self.0.update(&state).map_err(failed)
    }
}

/// Si el controlador está instalado.
pub fn available() -> bool {
    #[cfg(windows)]
    return vigem_client::Client::connect().is_ok();
    #[cfg(not(windows))]
    false
}

#[cfg(not(windows))]
pub struct VirtualPad(std::convert::Infallible);
#[cfg(not(windows))]
impl VirtualPad {
    pub fn plug() -> io::Result<Self> {
        Err(io::ErrorKind::Unsupported.into())
    }
    pub fn set(&mut self, _pad: &XInputPad) -> io::Result<()> {
        match self.0 {}
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::xinput::poll_xinput_slot;

    #[test]
    fn a_virtual_pad_is_seen_as_a_real_one_or_the_driver_is_missing() {
        if !available() {
            assert_eq!(VirtualPad::plug().err().map(|error| error.kind()), Some(io::ErrorKind::NotFound));
            println!("mando virtual: sin controlador");
            return;
        }
        // Windows Server tiene el controlador, pero no la parte que crea mandos de Xbox.
        let mut pad = match VirtualPad::plug() {
            Ok(pad) => pad,
            Err(error) => return println!("mando virtual: este Windows no los crea: {error}"),
        };
        let state = XInputPad { buttons: 0x1010, triggers: (9, 200), left: (12000, -12000), right: (-32768, 32767) };
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !(0..4).any(|slot| poll_xinput_slot(slot) == Some(state)) {
            assert!(std::time::Instant::now() < end, "XInput no lo ve");
            let _ = pad.set(&state);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        println!("mando virtual: visto por XInput");
    }
}
