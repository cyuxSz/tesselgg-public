#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonGlyphScheme {
    StandardAbxy,
    InvertedBayx,
    GeometricSymbols,
    GenericNumeric,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaceButton {
    South,
    East,
    West,
    North,
}

pub fn scheme_label(scheme: ButtonGlyphScheme) -> &'static str {
    match scheme {
        ButtonGlyphScheme::StandardAbxy => "Estándar ABXY",
        ButtonGlyphScheme::InvertedBayx => "Invertido BA/YX",
        ButtonGlyphScheme::GeometricSymbols => "Símbolos (△ ○ × □)",
        ButtonGlyphScheme::GenericNumeric => "Genérico 1-4",
    }
}

pub fn glyph_label(scheme: ButtonGlyphScheme, button: FaceButton) -> &'static str {
    match (scheme, button) {
        (ButtonGlyphScheme::StandardAbxy, FaceButton::South) => "A",
        (ButtonGlyphScheme::StandardAbxy, FaceButton::East) => "B",
        (ButtonGlyphScheme::StandardAbxy, FaceButton::West) => "X",
        (ButtonGlyphScheme::StandardAbxy, FaceButton::North) => "Y",

        (ButtonGlyphScheme::InvertedBayx, FaceButton::South) => "B",
        (ButtonGlyphScheme::InvertedBayx, FaceButton::East) => "A",
        (ButtonGlyphScheme::InvertedBayx, FaceButton::West) => "Y",
        (ButtonGlyphScheme::InvertedBayx, FaceButton::North) => "X",

        (ButtonGlyphScheme::GeometricSymbols, FaceButton::South) => "×",
        (ButtonGlyphScheme::GeometricSymbols, FaceButton::East) => "○",
        (ButtonGlyphScheme::GeometricSymbols, FaceButton::West) => "□",
        (ButtonGlyphScheme::GeometricSymbols, FaceButton::North) => "△",

        (ButtonGlyphScheme::GenericNumeric, FaceButton::South) => "1",
        (ButtonGlyphScheme::GenericNumeric, FaceButton::East) => "2",
        (ButtonGlyphScheme::GenericNumeric, FaceButton::West) => "3",
        (ButtonGlyphScheme::GenericNumeric, FaceButton::North) => "4",
    }
}

pub fn remap_face_button(button: FaceButton, swap_abxy: bool) -> FaceButton {
    if !swap_abxy {
        return button;
    }

    match button {
        FaceButton::South => FaceButton::East,
        FaceButton::East => FaceButton::South,
        FaceButton::West => FaceButton::North,
        FaceButton::North => FaceButton::West,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GamepadLiveState {
    pub buttons: u16,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub left_stick_x: i16,
    pub left_stick_y: i16,
    pub right_stick_x: i16,
    pub right_stick_y: i16,
    pub connected: bool,
    pub rumble_test_active: bool,
}

impl Default for GamepadLiveState {
    fn default() -> Self {
        Self {
            buttons: 0,
            left_trigger: 0,
            right_trigger: 0,
            left_stick_x: 0,
            left_stick_y: 0,
            right_stick_x: 0,
            right_stick_y: 0,
            connected: false,
            rumble_test_active: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControllerSeat {
    P1,
    P2,
    P3,
    P4,
    P5,
    P6,
    P7,
    P8,
}

impl ControllerSeat {
    pub const ALL: [Self; 8] = [
        Self::P1,
        Self::P2,
        Self::P3,
        Self::P4,
        Self::P5,
        Self::P6,
        Self::P7,
        Self::P8,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControllerLabSeat {
    pub seat: ControllerSeat,
    pub state: GamepadLiveState,
}

impl ControllerLabSeat {
    pub fn new(seat: ControllerSeat) -> Self {
        Self {
            seat,
            state: GamepadLiveState::default(),
        }
    }

    pub fn apply_xinput_poll(&mut self, poll: GamepadLiveState) {
        let rumble_test_active = self.state.rumble_test_active;
        self.state = poll;
        self.state.rumble_test_active = rumble_test_active && poll.connected;
    }

    pub fn trigger_rumble_test(&mut self) -> bool {
        if self.state.connected {
            self.state.rumble_test_active = true;
            true
        } else {
            false
        }
    }

    pub fn clear_rumble_test(&mut self) {
        self.state.rumble_test_active = false;
    }

    pub fn is_any_button_pressed(&self) -> bool {
        self.state.connected && self.state.buttons != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyph_schemes_return_expected_labels() {
        assert_eq!(scheme_label(ButtonGlyphScheme::StandardAbxy), "Estándar ABXY");
        assert_eq!(
            glyph_label(
                ButtonGlyphScheme::GeometricSymbols,
                FaceButton::North
            ),
            "△"
        );
        assert_eq!(
            glyph_label(ButtonGlyphScheme::GenericNumeric, FaceButton::West),
            "3"
        );
    }

    #[test]
    fn remapping_swaps_abxy_pairs() {
        assert_eq!(
            remap_face_button(FaceButton::South, true),
            FaceButton::East
        );
        assert_eq!(
            remap_face_button(FaceButton::West, true),
            FaceButton::North
        );
        assert_eq!(
            remap_face_button(FaceButton::South, false),
            FaceButton::South
        );
    }

    #[test]
    fn seat_applies_poll_and_detects_buttons() {
        let mut seat = ControllerLabSeat::new(ControllerSeat::P1);
        seat.apply_xinput_poll(GamepadLiveState {
            buttons: 0x1000,
            connected: true,
            ..GamepadLiveState::default()
        });

        assert!(seat.is_any_button_pressed());
        assert!(seat.trigger_rumble_test());
        assert!(seat.state.rumble_test_active);
    }
}
