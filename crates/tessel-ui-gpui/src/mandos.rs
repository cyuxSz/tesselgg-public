//! Fuentes de mandos de este sistema.
//!
//! SDL lee todos los mandos. XInput solo entra si SDL no arranca: nunca las dos a la vez, para que
//! un mismo mando no aparezca dos veces.

mod huecos;
mod sdl;

use std::collections::VecDeque;

use tessel_input::{
    controller_profiles::{NormalizedPadState, PhysicalGamepadModel},
    gamepad::{MAX_PADS, PadNotice, PadSource},
};
use tessel_win32_ffi::xinput;

/// La fuente que se pueda usar. Se llama desde el hilo de mandos, que es donde vive.
pub fn source() -> Option<Box<dyn PadSource>> {
    choose(sdl::SdlSource::start, xinput::AVAILABLE)
}

fn choose<S: PadSource + 'static, E>(
    main: impl FnOnce() -> Result<S, E>,
    xinput: bool,
) -> Option<Box<dyn PadSource>> {
    match main() {
        Ok(source) => Some(Box::new(source)),
        Err(_) if xinput => Some(Box::new(XInputSource::new())),
        Err(_) => None,
    }
}

/// Mandos por XInput, de respaldo. Solo existe en Windows y solo tiene cuatro huecos.
struct XInputSource {
    notices: VecDeque<PadNotice>,
    places: [Place; MAX_PADS],
}

/// XInput no distingue un mando de otro: el que llega a un hueco usado puede ser un sustituto, así que se
/// pregunta. Si el cambio se hace entero durante una pausa no se nota, y el nuevo conserva el asiento:
/// preguntar a todos al volver de cada juego molestaría mucho más.
#[derive(Clone, Copy, Default)]
struct Place {
    /// Lo tuvo un mando que ya se fue.
    left: bool,
    here: bool,
    lookalike: bool,
}

impl Place {
    /// Anota si hay un mando. Cierto si acaba de llegar a un hueco que dejó otro.
    fn note(&mut self, here: bool) -> bool {
        let back = here && self.left;
        self.lookalike |= back;
        self.left = !here && (self.left || self.here);
        self.here = here;
        back
    }
}

impl XInputSource {
    fn new() -> Self {
        Self {
            notices: VecDeque::from([PadNotice::OnlyXbox]),
            places: Default::default(),
        }
    }
}

impl PadSource for XInputSource {
    fn take_notice(&mut self) -> Option<PadNotice> {
        self.notices.pop_front()
    }

    fn take_lookalike(&mut self, slot: usize) -> bool {
        std::mem::take(&mut self.places[slot].lookalike)
    }

    fn read(&mut self, slot: usize) -> Option<NormalizedPadState> {
        let pad = xinput::poll_xinput_slot(slot as u32);
        if self.places[slot].note(pad.is_some()) {
            self.notices.push_back(PadNotice::Twins);
        }
        let pad = pad?;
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

#[cfg(test)]
mod tests {
    use super::*;

    struct Main;
    impl PadSource for Main {
        fn read(&mut self, _: usize) -> Option<NormalizedPadState> {
            None
        }
        fn model(&mut self, _: usize) -> PhysicalGamepadModel {
            PhysicalGamepadModel::GenericSdlHid
        }
        fn rumble(&mut self, _: usize, _: u16) -> bool {
            false
        }
    }

    #[test]
    fn whoever_comes_back_by_xinput_may_be_another() {
        let mut place = Place::default();
        // El primero de un hueco sin estrenar no sustituye a nadie.
        for here in [false, true, true] {
            assert!(!place.note(here) && !place.lookalike);
        }
        assert!(!place.note(false));
        assert!(!place.note(false));
        assert!(place.note(true) && place.lookalike);
        // Se avisa una vez por llegada, y no se pierde si se va antes.
        assert!(!place.note(true));
        assert!(!place.note(false) && place.lookalike);
    }

    #[test]
    fn xinput_is_only_the_backup() {
        // Con la fuente principal no se toca XInput, aunque exista.
        let mut source = choose(|| Ok::<_, ()>(Main), true).unwrap();
        assert_eq!(source.model(0), PhysicalGamepadModel::GenericSdlHid);
        assert_eq!(source.take_notice(), None);
        // Si no arranca, XInput entra y lo dice una sola vez.
        let mut source = choose(|| Err::<Main, _>(()), true).unwrap();
        assert_eq!(source.model(0), PhysicalGamepadModel::XboxOneOrSeries);
        assert_eq!(source.take_notice(), Some(PadNotice::OnlyXbox));
        assert_eq!(source.take_notice(), None);
        // XInput solo conoce cuatro huecos; los demás están vacíos.
        assert!((4..8).all(|slot| source.read(slot).is_none()));
        // Sin ninguna de las dos no se inventa nada.
        assert!(choose(|| Err::<Main, _>(()), false).is_none());
    }
}
