//! Quién usa qué dispositivo. Sin mandos ni ventana: todo se puede probar.

use std::collections::HashMap;

use serde::{Deserialize, Deserializer, Serialize};
use tessel_input::{
    controller_profiles::{NormalizedPadState, PhysicalGamepadModel},
    gamepad::{MAX_PADS, PadEvent, PadReader, RumbleStatus},
};

use super::SessionStore;
use crate::teso::Mando;

/// Lo que dice un asiento libre. En inglés: «Press to link your device».
pub const LINK_HINT: &str = "Toca para vincular el dispositivo";
pub const RECONNECT_HINT: &str = "Reconecta el mando";
pub const SEATS_FULL: &str =
    "Los ocho asientos están ocupados. Desvincula un dispositivo para sumar este mando.";
pub const PADS_UNAVAILABLE: &str = "Leer mandos aún no está disponible en este sistema.";

/// Tipo de dispositivo detectado. De aquí salen el dibujo y los nombres de los botones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind {
    KeyboardMouse,
    Xbox,
    PlayStation,
    Nintendo,
    JoyConPair,
    Handheld,
    Phone,
    Generic,
}

impl From<PhysicalGamepadModel> for DeviceKind {
    fn from(model: PhysicalGamepadModel) -> Self {
        use PhysicalGamepadModel::*;
        match model {
            Xbox360 | XboxOneOrSeries => Self::Xbox,
            PlayStation4DualShock4 | PlayStation5DualSense => Self::PlayStation,
            Switch1ProController | Switch2ProController => Self::Nintendo,
            Switch1JoyConPair | Switch2JoyConPair => Self::JoyConPair,
            GenericSdlHid => Self::Generic,
        }
    }
}

impl DeviceKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::KeyboardMouse => "Teclado y ratón",
            Self::Xbox => "Mando tipo Xbox",
            Self::PlayStation => "Mando PlayStation",
            Self::Nintendo => "Mando Nintendo",
            Self::JoyConPair => "Par de Joy-Con",
            Self::Handheld => "Consola portátil",
            Self::Phone => "Teléfono",
            Self::Generic => "Mando genérico",
        }
    }

    /// Lo que sostiene el Teso del asiento.
    pub fn mando(self) -> Mando {
        match self {
            Self::KeyboardMouse => Mando::Teclado,
            Self::Xbox => Mando::Xbox,
            Self::PlayStation => Mando::PlayStation,
            Self::Nintendo | Self::JoyConPair => Mando::Nintendo,
            Self::Handheld | Self::Generic => Mando::Generico,
            Self::Phone => Mando::Telefono,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeatDevice {
    pub kind: DeviceKind,
    /// Hueco del mando. `None` en el teclado y en los mandos de muestra.
    pub pad: Option<usize>,
    pub connected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// Tomó este asiento.
    New(usize),
    /// Ya tenía este.
    Already(usize),
    Full,
}

impl SessionStore {
    pub fn device(&self, seat: usize) -> Option<SeatDevice> {
        self.seats.get(seat)?.device
    }

    /// Mandos conectados, tengan asiento o no.
    pub fn connected_pads(&self) -> usize {
        let samples = self
            .seats
            .iter()
            .filter_map(|seat| seat.device)
            .filter(|d| d.connected && d.pad.is_none() && d.kind != DeviceKind::KeyboardMouse);
        self.pads.iter().flatten().count() + samples.count()
    }

    pub fn seat_of_pad(&self, pad: usize) -> Option<usize> {
        self.seats
            .iter()
            .position(|seat| seat.device.is_some_and(|d| d.pad == Some(pad)))
    }

    fn keyboard_seat(&self) -> Option<usize> {
        self.seats.iter().position(|seat| {
            seat.device
                .is_some_and(|d| d.kind == DeviceKind::KeyboardMouse)
        })
    }

    /// Mandos conectados que nadie usa todavía.
    pub fn loose_pads(&self) -> Vec<usize> {
        (0..MAX_PADS)
            .filter(|&pad| self.pads[pad].is_some() && self.seat_of_pad(pad).is_none())
            .collect()
    }

    /// Apareció un mando. Si su hueco ya tenía asiento, lo recupera.
    pub fn pad_seen(&mut self, pad: usize, kind: DeviceKind) {
        let Some(slot) = self.pads.get_mut(pad) else {
            return;
        };
        *slot = Some(kind);
        if let Some(seat) = self.seat_of_pad(pad) {
            self.seats[seat].device = Some(SeatDevice {
                kind,
                pad: Some(pad),
                connected: true,
            });
        }
    }

    /// Se fue un mando. El asiento lo espera.
    pub fn pad_gone(&mut self, pad: usize) {
        if let Some(slot) = self.pads.get_mut(pad) {
            *slot = None;
        }
        for device in self.seats.iter_mut().filter_map(|seat| seat.device.as_mut()) {
            if device.pad == Some(pad) {
                device.connected = false;
            }
        }
    }

    /// El mando pulsó un botón: toma el primer asiento libre.
    pub fn link_pad(&mut self, pad: usize) -> Link {
        if let Some(seat) = self.seat_of_pad(pad) {
            return Link::Already(seat);
        }
        match self.seats.iter().position(|seat| seat.device.is_none()) {
            Some(seat) if self.link_pad_to(seat, pad) => Link::New(seat),
            _ => Link::Full,
        }
    }

    /// Da un mando conectado y sin dueño a un asiento libre.
    pub fn link_pad_to(&mut self, seat: usize, pad: usize) -> bool {
        let Some(kind) = self.pads.get(pad).copied().flatten() else {
            return false;
        };
        self.seat_of_pad(pad).is_none()
            && self.sit(
                seat,
                SeatDevice {
                    kind,
                    pad: Some(pad),
                    connected: true,
                },
            )
    }

    /// El usuario eligió jugar con teclado y ratón. Solo hay uno: si otro lo usa, no se lo quita.
    pub fn link_keyboard(&mut self, seat: usize) -> Result<(), String> {
        match self.keyboard_seat() {
            Some(owner) if owner == seat => return Ok(()),
            Some(owner) => {
                return Err(format!(
                    "El teclado y el ratón ya los usa P{}. Desvincúlalos ahí primero.",
                    owner + 1
                ));
            }
            None => {}
        }
        let device = SeatDevice {
            kind: DeviceKind::KeyboardMouse,
            pad: None,
            connected: true,
        };
        if self.sit(seat, device) {
            Ok(())
        } else {
            Err("Ese asiento ya tiene un dispositivo.".to_owned())
        }
    }

    fn sit(&mut self, seat: usize, device: SeatDevice) -> bool {
        match self.seats.get_mut(seat) {
            Some(slot) if slot.device.is_none() => slot.device = Some(device),
            _ => return false,
        }
        // En grupo, quien se suma aparece en la mesa.
        if self.multi_mode && seat >= usize::from(self.player_count) {
            self.set_player_count(seat as u8 + 1);
        }
        true
    }

    pub fn unlink(&mut self, seat: usize) {
        if let Some(slot) = self.seats.get_mut(seat) {
            slot.device = None;
        }
    }

    /// Cuántas tarjetas enseña la portada de Mandos: la mesa, quien tenga dispositivo y uno libre.
    pub fn shown_seats(&self) -> usize {
        let table = if self.multi_mode { self.player_count } else { 1 };
        let last = self.seats.iter().rposition(|seat| seat.device.is_some());
        let used = usize::from(table).max(last.map_or(0, |i| i + 1));
        let has_free = self.seats[..used].iter().any(|seat| seat.device.is_none());
        (used + usize::from(!has_free)).min(self.seats.len())
    }

    /// Dispositivos de muestra; solo con `--demo`.
    pub fn seat_samples(&mut self) {
        for (seat, kind, connected) in [
            (0, DeviceKind::KeyboardMouse, true),
            (1, DeviceKind::Xbox, true),
            (2, DeviceKind::PlayStation, true),
            (3, DeviceKind::Nintendo, false),
        ] {
            self.seats[seat].device = Some(SeatDevice {
                kind,
                pad: None,
                connected,
            });
        }
    }
}

/// Lo que cambia muchas veces por segundo, aparte de la sesión para no redibujarlo todo.
#[derive(Debug, Default)]
pub struct ControllerStore {
    /// El hilo que lee. `None` si este sistema no puede o no arrancó.
    pub reader: Option<PadReader>,
    pub live: [Option<NormalizedPadState>; MAX_PADS],
    pub rumble: [Option<RumbleStatus>; MAX_PADS],
    window_active: bool,
    /// Se lanzó un juego: los mandos son suyos hasta que se vuelva a esta ventana.
    playing: bool,
    /// Cambia cada vez que se deja de leer.
    turn: u64,
}

impl ControllerStore {
    pub fn reading(&self) -> bool {
        self.window_active && !self.playing
    }

    /// El turno de lectura en curso. Lo que se deja para después solo vale si sigue siendo el
    /// mismo: perder el foco o lanzar un juego lo anula, aunque luego se vuelva a leer.
    pub fn turn(&self) -> Option<u64> {
        self.reading().then_some(self.turn)
    }

    fn sync(&mut self) {
        let reading = self.reading();
        if !reading {
            self.turn += 1;
            // Nada queda pulsado en el dibujo.
            for pad in self.live.iter_mut().flatten() {
                *pad = NormalizedPadState::default();
            }
        }
        if let Some(reader) = &self.reader {
            reader.set_active(reading);
        }
    }

    pub fn attach(&mut self, reader: PadReader) {
        self.reader = Some(reader);
        self.sync();
    }

    pub fn set_window_active(&mut self, active: bool) {
        if active && !self.window_active {
            self.playing = false;
        }
        self.window_active = active;
        self.sync();
    }

    pub fn game_launched(&mut self) {
        self.playing = true;
        self.sync();
    }

    /// El juego no arrancó, o el usuario volvió a usar esta ventana.
    pub fn back_from_game(&mut self) {
        if self.playing {
            self.playing = false;
            self.sync();
        }
    }

    /// Guarda lo leído. Falso si llegó tarde, cuando ya no se debía leer.
    pub fn apply(&mut self, event: &PadEvent) -> bool {
        match *event {
            PadEvent::Gone { slot } => self.live[slot] = None,
            PadEvent::Rumble { slot, status } => {
                if let Some(shown) = self.rumble.get_mut(slot) {
                    *shown = Some(status);
                }
            }
            _ if !self.reading() => return false,
            PadEvent::Seen { slot, state, .. } => {
                self.live[slot] = Some(state);
                self.rumble[slot] = None;
            }
            PadEvent::State { slot, state } => self.live[slot] = Some(state),
            PadEvent::Pressed { .. } | PadEvent::Moved { .. } => {}
        }
        true
    }

    /// Por qué no se puede probar la vibración de un asiento, o `None` si se puede.
    pub fn rumble_blocked(&self, device: Option<SeatDevice>) -> Option<&'static str> {
        match device {
            None => Some("Vincula un mando para probar la vibración."),
            Some(d) if d.kind == DeviceKind::KeyboardMouse => {
                Some("El teclado y el ratón no vibran.")
            }
            Some(d) if !d.connected => {
                Some("El mando está desconectado. Reconéctalo para probarlo.")
            }
            Some(d) if d.pad.is_none() => Some("Es un mando de muestra: no puede vibrar."),
            _ if self.reader.is_none() => Some(PADS_UNAVAILABLE),
            _ => None,
        }
    }

    pub fn rumble_text(&self, device: Option<SeatDevice>) -> &'static str {
        if let Some(why) = self.rumble_blocked(device) {
            return why;
        }
        let pad = device.and_then(|d| d.pad);
        match pad.and_then(|pad| self.rumble[pad]) {
            None => "Vibra un momento y se detiene sola.",
            Some(RumbleStatus::Started) => "Vibrando…",
            Some(RumbleStatus::Stopped) => "Listo: el mando recibió la vibración y ya se detuvo.",
            Some(RumbleStatus::NotConnected) => "No se pudo: el mando no está conectado.",
            Some(RumbleStatus::Failed) => "No se pudo: este mando no aceptó la vibración.",
        }
    }
}

pub type Remaps = HashMap<String, String>;

/// Lo que cambió un jugador. El teclado va aparte para que un dispositivo no pise al otro.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SeatProfile {
    pub pad: Remaps,
    pub keyboard: Remaps,
}

impl SeatProfile {
    pub fn remaps(&self, keyboard: bool) -> &Remaps {
        if keyboard { &self.keyboard } else { &self.pad }
    }

    pub fn remaps_mut(&mut self, keyboard: bool) -> &mut Remaps {
        if keyboard {
            &mut self.keyboard
        } else {
            &mut self.pad
        }
    }

    pub fn label(&self) -> String {
        match self.pad.len() + self.keyboard.len() {
            0 => "Perfil predeterminado".to_owned(),
            1 => "Perfil propio · 1 cambio".to_owned(),
            n => format!("Perfil propio · {n} cambios"),
        }
    }
}

/// Rescata lo que se entienda de los perfiles guardados. El segundo valor dice si se perdió algo.
/// Un botón o una acción que esta versión no conoce no es un error, y tampoco un noveno jugador.
pub fn read_profiles(value: &serde_json::Value) -> (Vec<SeatProfile>, bool) {
    use serde_json::Value;
    let mut lost = false;
    let seats = match value {
        Value::Null => return (Vec::new(), false),
        Value::Array(seats) => seats,
        _ => return (Vec::new(), true),
    };
    let mut profiles = Vec::with_capacity(seats.len());
    for seat in seats {
        let mut profile = SeatProfile::default();
        match seat {
            Value::Object(seat) => {
                for (name, map) in seat {
                    let keyboard = match name.as_str() {
                        "pad" => false,
                        "keyboard" => true,
                        _ => {
                            lost = true;
                            continue;
                        }
                    };
                    let Value::Object(map) = map else {
                        lost |= !map.is_null();
                        continue;
                    };
                    for (button, action) in map {
                        match action.as_str() {
                            Some(action) if !action.trim().is_empty() && !button.trim().is_empty() => {
                                profile
                                    .remaps_mut(keyboard)
                                    .insert(button.clone(), action.to_owned());
                            }
                            _ => lost = true,
                        }
                    }
                }
            }
            other => lost |= !other.is_null(),
        }
        // Aunque no se entienda, ocupa su lugar: los demás jugadores no se recorren.
        profiles.push(profile);
    }
    (profiles, lost)
}

pub(super) fn saved_profiles<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<SeatProfile>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(read_profiles(&value).0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        sync::{Arc, Mutex},
        time::{Duration, Instant},
    };
    use tessel_input::gamepad::{PadPoller, PadSource, SOUTH};

    /// Mandos simulados conectados a una sesión, como lo hace la ventana.
    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<[Option<u16>; MAX_PADS]>>);

    impl PadSource for Fake {
        fn read(&mut self, slot: usize) -> Option<NormalizedPadState> {
            self.0.lock().unwrap()[slot]
                .map(|b| NormalizedPadState::from_xinput(b, (0, 0), (0, 0), (0, 0)))
        }
        fn model(&mut self, _: usize) -> PhysicalGamepadModel {
            PhysicalGamepadModel::XboxOneOrSeries
        }
        fn rumble(&mut self, _: usize, _: u16) -> bool {
            true
        }
    }

    struct Table {
        fake: Fake,
        poller: PadPoller<Fake>,
        session: SessionStore,
        links: Vec<Link>,
        now: Instant,
    }

    impl Table {
        fn new() -> Self {
            let fake = Fake::default();
            let mut poller = PadPoller::new(fake.clone());
            poller.set_active(true);
            Self {
                fake,
                poller,
                session: SessionStore::default(),
                links: Vec::new(),
                now: Instant::now(),
            }
        }
        /// Deja los mandos así y espera lo bastante para que se noten.
        fn pads(&mut self, pads: [Option<u16>; MAX_PADS]) {
            *self.fake.0.lock().unwrap() = pads;
            self.now += Duration::from_secs(2);
            let (session, links) = (&mut self.session, &mut self.links);
            self.poller.tick(self.now, &mut |event| match event {
                PadEvent::Seen { slot, model, .. } => session.pad_seen(slot, model.into()),
                PadEvent::Gone { slot } => session.pad_gone(slot),
                PadEvent::Pressed { slot, .. } => links.push(session.link_pad(slot)),
                _ => {}
            });
        }
        fn seats(&self) -> Vec<Option<usize>> {
            self.session
                .seats
                .iter()
                .map(|s| s.device.and_then(|d| d.pad))
                .collect()
        }
    }

    const IDLE: Option<u16> = Some(0);
    const PRESS: Option<u16> = Some(SOUTH);

    #[test]
    fn without_pads_nobody_is_invented() {
        let mut table = Table::new();
        table.pads([None; 4]);
        assert!(table.session.seats.iter().all(|seat| seat.device.is_none()));
        assert_eq!(table.session.connected_pads(), 0);
        assert_eq!(table.session.shown_seats(), 1);
    }

    #[test]
    fn pressing_takes_the_first_free_seat() {
        let mut table = Table::new();
        table.pads([None, None, IDLE, None]);
        // Conectado no es vinculado.
        assert_eq!(table.session.connected_pads(), 1);
        assert_eq!(table.session.loose_pads(), [2]);
        assert!(table.links.is_empty());
        table.pads([None, None, PRESS, None]);
        assert_eq!(table.links, [Link::New(0)]);
        let device = table.session.device(0).unwrap();
        assert_eq!(
            (device.kind, device.pad, device.connected),
            (DeviceKind::Xbox, Some(2), true)
        );
        table.pads([None, None, IDLE, None]);
        table.pads([None, None, PRESS, None]);
        assert_eq!(table.links, [Link::New(0), Link::Already(0)]);
    }

    #[test]
    fn two_pads_at_once_get_different_seats() {
        let mut table = Table::new();
        table.session.link_keyboard(0).unwrap();
        table.pads([IDLE, IDLE, None, None]);
        table.pads([PRESS, PRESS, None, None]);
        assert_eq!(table.links, [Link::New(1), Link::New(2)]);
        assert_eq!(table.seats()[..4], [None, Some(0), Some(1), None]);
    }

    #[test]
    fn full_seats_are_never_taken_away() {
        let mut table = Table::new();
        for seat in &mut table.session.seats {
            seat.device = Some(SeatDevice {
                kind: DeviceKind::Generic,
                pad: None,
                connected: false,
            });
        }
        let before = table.session.seats.clone();
        table.pads([IDLE, None, None, None]);
        table.pads([PRESS, None, None, None]);
        assert_eq!(table.links, [Link::Full]);
        assert_eq!(table.session.seats, before);
        assert_eq!(table.session.shown_seats(), 8);
    }

    #[test]
    fn a_seat_waits_for_its_pad_and_gets_it_back() {
        let mut table = Table::new();
        table.pads([IDLE, IDLE, None, None]);
        table.pads([PRESS, IDLE, None, None]);
        table.pads([IDLE, PRESS, None, None]);
        table.pads([None, IDLE, None, None]);
        let lost = table.session.device(0).unwrap();
        assert!(!lost.connected && lost.pad == Some(0));
        assert_eq!(table.session.connected_pads(), 1);

        // Otro mando no se queda con el asiento que espera.
        table.pads([None, IDLE, IDLE, None]);
        table.pads([None, IDLE, PRESS, None]);
        assert_eq!(table.seats()[..3], [Some(0), Some(1), Some(2)]);

        table.pads([IDLE, IDLE, IDLE, None]);
        assert!(table.session.device(0).unwrap().connected);
        assert_eq!(table.links.len(), 3);
    }

    #[test]
    fn only_unlinking_frees_a_seat() {
        let mut table = Table::new();
        table.pads([IDLE, None, None, None]);
        table.pads([PRESS, None, None, None]);
        table.pads([None; 4]);
        assert!(table.session.device(0).is_some());
        table.session.unlink(0);
        assert!(table.session.device(0).is_none());
        table.session.unlink(99);
        // Al volver no recupera un asiento que ya se soltó.
        table.pads([IDLE, None, None, None]);
        assert!(table.session.device(0).is_none());
    }

    #[test]
    fn the_keyboard_sits_only_when_chosen_and_only_once() {
        let mut session = SessionStore::default();
        session.link_keyboard(2).unwrap();
        assert_eq!(session.connected_pads(), 0);
        assert!(session.link_keyboard(2).is_ok());
        assert!(session.link_keyboard(0).unwrap_err().contains("P3"));
        assert!(session.device(0).is_none());
        session.unlink(2);
        session.pad_seen(1, DeviceKind::Xbox);
        assert!(session.link_pad_to(0, 1));
        for pad in [1, 0, 9] {
            assert!(!session.link_pad_to(3, pad), "{pad}");
        }
        assert!(session.link_keyboard(0).is_err());
        assert!(session.link_keyboard(99).is_err());
    }

    #[test]
    fn joining_a_group_shows_the_new_player() {
        let mut session = SessionStore::default();
        session.pad_seen(0, DeviceKind::Xbox);
        session.pad_seen(1, DeviceKind::Xbox);
        session.link_pad(0);
        session.link_pad(1);
        assert_eq!((session.players(None), session.shown_seats()), (1, 3));
        session.unlink(1);
        session.multi_mode = true;
        session.link_pad(1);
        assert_eq!(session.players(None), 2);
        assert_eq!(session.players(Some(1)), 1);
    }

    #[test]
    fn samples_never_block_a_real_pad() {
        let mut session = SessionStore::default();
        session.seat_samples();
        assert_eq!(session.connected_pads(), 2);
        session.pad_seen(0, DeviceKind::Xbox);
        assert_eq!(session.link_pad(0), Link::New(4));
        assert_eq!(session.connected_pads(), 3);
    }

    #[test]
    fn a_game_keeps_the_pads_until_the_window_comes_back() {
        let mut store = ControllerStore::default();
        assert!(!store.reading());
        store.set_window_active(true);
        let held = NormalizedPadState {
            south: true,
            ..Default::default()
        };
        let model = PhysicalGamepadModel::Xbox360;
        assert!(store.apply(&PadEvent::Seen { slot: 0, model, state: held }));
        store.game_launched();
        assert!(!store.reading() && store.live[0] == Some(Default::default()));
        // Lo que ya venía en camino no cuenta, pero una desconexión sí.
        assert!(!store.apply(&PadEvent::Pressed { slot: 0, buttons: SOUTH }));
        assert!(!store.apply(&PadEvent::State { slot: 0, state: held }));
        assert!(store.apply(&PadEvent::Gone { slot: 0 }) && store.live[0].is_none());
        store.set_window_active(true);
        assert!(!store.reading());
        store.set_window_active(false);
        assert!(!store.reading());
        store.set_window_active(true);
        assert!(store.reading());
        store.game_launched();
        store.back_from_game();
        assert!(store.reading());
    }

    #[test]
    fn a_delayed_press_dies_when_the_pads_stop_being_ours() {
        let mut store = ControllerStore::default();
        assert_eq!(store.turn(), None);
        store.set_window_active(true);
        let pressed = store.turn();
        assert!(pressed.is_some());
        // Nada cambió: un aviso repetido o usar el teclado no la anulan.
        store.set_window_active(true);
        store.back_from_game();
        assert_eq!(store.turn(), pressed);
        // Sin foco, y tampoco al recuperarlo.
        store.set_window_active(false);
        assert_eq!(store.turn(), None);
        store.set_window_active(true);
        let pressed_again = store.turn();
        assert!(pressed_again.is_some() && pressed_again != pressed);
        // Con un juego lanzado, y tampoco si no arrancó.
        store.game_launched();
        assert_eq!(store.turn(), None);
        store.back_from_game();
        assert!(store.turn().is_some() && store.turn() != pressed_again);
    }

    #[test]
    fn rumble_explains_why_it_cannot() {
        let mut store = ControllerStore::default();
        let device = |kind, pad, connected| Some(SeatDevice { kind, pad, connected });
        let real = device(DeviceKind::Xbox, Some(0), true);
        for (device, why) in [
            (None, "Vincula"),
            (device(DeviceKind::KeyboardMouse, None, true), "no vibran"),
            (device(DeviceKind::Xbox, Some(0), false), "desconectado"),
            (device(DeviceKind::Xbox, None, true), "muestra"),
            (real, PADS_UNAVAILABLE),
        ] {
            assert!(store.rumble_text(device).contains(why), "{why}");
            assert!(store.rumble_blocked(device).is_some());
        }
        store.attach(PadReader::start(Fake::default(), |_| {}).unwrap());
        assert_eq!(store.rumble_blocked(real), None);
        store.apply(&PadEvent::Rumble { slot: 0, status: RumbleStatus::Failed });
        assert!(store.rumble_text(real).contains("no aceptó"));
        // Un hueco que no existe no rompe nada.
        assert!(store.apply(&PadEvent::Rumble { slot: 99, status: RumbleStatus::NotConnected }));
    }

    #[test]
    fn profiles_keep_everything_that_can_be_understood() {
        let x = Some(("X", "Confirmar"));
        // (caso, guardado, un cambio del primer jugador, perfiles, se perdió algo)
        let cases = [
            ("normal", json!([{"pad": {"X": "Confirmar"}, "keyboard": {}}]), x, 1, false),
            ("vacío", json!([]), None, 0, false),
            ("nulo", json!(null), None, 0, false),
            ("asiento nulo", json!([null, {}]), None, 2, false),
            ("no es lista", json!({"pad": {"X": "Confirmar"}}), None, 0, true),
            ("acción que no es texto", json!([{"pad": {"X": "Confirmar", "Y": 7}}]), x, 1, true),
            ("acción vacía", json!([{"pad": {"X": "Confirmar", "Y": "  "}}]), x, 1, true),
            ("asiento dañado", json!(["roto", {"pad": {}}]), None, 2, true),
            ("de otra versión", json!([{"pad": {"P4": "Bailar"}}]), Some(("P4", "Bailar")), 1, false),
            ("nueve jugadores", json!([{"pad": {"X": "Confirmar"}}, {}, {}, {}, {}, {}, {}, {}, {}]), x, 9, false),
        ];
        for (name, saved, change, count, lost) in cases {
            let (profiles, was_lost) = read_profiles(&saved);
            assert_eq!(profiles.len(), count, "{name}");
            let first = profiles.first().cloned().unwrap_or_default();
            let expected: Remaps = change
                .into_iter()
                .map(|(button, action)| (button.to_owned(), action.to_owned()))
                .collect();
            assert_eq!(first.pad, expected, "{name}");
            assert_eq!(was_lost, lost, "{name}");
        }
    }
}
