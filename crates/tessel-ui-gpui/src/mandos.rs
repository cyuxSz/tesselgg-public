//! Fuente de mandos de este sistema.

use tessel_input::{
    controller_profiles::{NormalizedPadState, PhysicalGamepadModel},
    gamepad::PadSource,
};
use tessel_win32_ffi::xinput;

/// Mandos por XInput. Solo existe en Windows; en los demás dice que no está disponible.
pub struct XInputSource;

impl PadSource for XInputSource {
    fn available(&self) -> bool {
        xinput::AVAILABLE
    }

    fn read(&mut self, slot: usize) -> Option<NormalizedPadState> {
        let pad = xinput::poll_xinput_slot(slot as u32)?;
        Some(NormalizedPadState::from_xinput(
            pad.buttons,
            pad.triggers,
            pad.left,
            pad.right,
        ))
    }

    /// XInput no dice el modelo: todo lo que llega por aquí se comporta como un mando de Xbox.
    fn model(&mut self, _slot: usize) -> PhysicalGamepadModel {
        PhysicalGamepadModel::XboxOneOrSeries
    }

    fn rumble(&mut self, slot: usize, strength: u16) -> bool {
        xinput::set_xinput_rumble(slot as u32, strength)
    }
}
