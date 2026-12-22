//! Mandos por XInput. En otros sistemas compila y dice que no hay.

/// Si este sistema puede leer mandos por aquí.
pub const AVAILABLE: bool = cfg!(windows);

/// Lectura completa de un mando, tal como la da el sistema.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XInputPad {
    pub buttons: u16,
    pub triggers: (u8, u8),
    pub left: (i16, i16),
    pub right: (i16, i16),
}

/// Estado del hueco 0 a 3, o `None` si está vacío. Preguntar por un hueco vacío es lento.
#[cfg(windows)]
pub fn poll_xinput_slot(slot: u32) -> Option<XInputPad> {
    use windows::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};
    let mut state = XINPUT_STATE::default();
    // SAFETY: `state` vive durante la llamada; un hueco inválido solo devuelve error.
    if unsafe { XInputGetState(slot, &mut state) } != 0 {
        return None;
    }
    let pad = state.Gamepad;
    Some(XInputPad {
        buttons: pad.wButtons.0,
        triggers: (pad.bLeftTrigger, pad.bRightTrigger),
        left: (pad.sThumbLX, pad.sThumbLY),
        right: (pad.sThumbRX, pad.sThumbRY),
    })
}
#[cfg(not(windows))]
pub fn poll_xinput_slot(_slot: u32) -> Option<XInputPad> {
    None
}

/// Pone los dos motores a la misma fuerza; 0 los detiene. Devuelve si el mando lo aceptó.
#[cfg(windows)]
pub fn set_xinput_rumble(slot: u32, strength: u16) -> bool {
    use windows::Win32::UI::Input::XboxController::{XINPUT_VIBRATION, XInputSetState};
    let vibration = XINPUT_VIBRATION {
        wLeftMotorSpeed: strength,
        wRightMotorSpeed: strength,
    };
    // SAFETY: `vibration` vive durante la llamada; un hueco inválido solo devuelve error.
    unsafe { XInputSetState(slot, &vibration) == 0 }
}
#[cfg(not(windows))]
pub fn set_xinput_rumble(_slot: u32, _strength: u16) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_out_of_range_are_empty() {
        assert_eq!(poll_xinput_slot(4), None);
        assert!(!set_xinput_rumble(u32::MAX, 0));
    }
}
