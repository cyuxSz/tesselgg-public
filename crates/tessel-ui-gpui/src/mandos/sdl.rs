//! Mandos por SDL: Xbox, PlayStation, Switch Pro y Joy-Con.
//!
//! Todo se crea, se usa y se cierra en el hilo de mandos. SDL añade por dentro dos hilos suyos,
//! uno que espera avisos de conexión y otro que envía la vibración; ambos duermen sin trabajo y
//! terminan al cerrarlo. No necesita el hilo principal porque aquí no hay video: en macOS busca
//! los mandos con el ciclo de eventos del hilo que lo inició.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    hash::{BuildHasher, RandomState},
    thread,
    time::{Duration, Instant},
};

use sdl3::{
    EventSubsystem, GamepadSubsystem,
    gamepad::{Axis, Button, Gamepad, GamepadType},
    hint,
};
use tessel_input::{
    controller_profiles::{NormalizedPadState, PhysicalGamepadModel},
    gamepad::{PadNotice, PadSource},
};

use super::huecos::{Identity, Seated, Slots};

/// Se fijan antes de iniciar SDL.
const HINTS: [(&str, &str); 5] = [
    // Sin ventanas propias, SDL no sabe si tenemos el foco: eso lo decide la app.
    ("SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", "1"),
    // Los mandos de PlayStation por Bluetooth no cambian de modo hasta que se pide vibrar: ese
    // cambio dura hasta apagarlos y rompe los juegos que los leen por DirectInput.
    ("SDL_JOYSTICK_ENHANCED_REPORTS", "auto"),
    // Un Joy-Con suelto se usa en horizontal, y dos se unen en un mando.
    ("SDL_JOYSTICK_HIDAPI_VERTICAL_JOY_CONS", "0"),
    // No acelera el reloj de todo el sistema ni toca las señales del proceso.
    ("SDL_TIMER_RESOLUTION", "0"),
    ("SDL_NO_SIGNAL_HANDLERS", "1"),
];
/// Si un mando no se deja abrir, cuánto esperar para insistir.
const OPEN_RETRY: Duration = Duration::from_secs(2);
/// Lo que tarda un mando recién abierto en contar qué tiene pulsado.
const SETTLE: Duration = Duration::from_millis(20);
/// SDL la corta solo si algo impide la parada normal.
const RUMBLE_LIMIT_MS: u32 = 1_000;
/// Varios mandos reciben la parada unos milisegundos después, y solo si se sigue atendiendo a SDL.
const STOP_STEPS: usize = 4;
const STOP_STEP: Duration = Duration::from_millis(10);

struct Pad {
    id: u32,
    gamepad: Gamepad,
    model: PhysicalGamepadModel,
    motor: Motor,
}

/// Lo que se sabe de la vibración de un mando desde que se abrió.
#[derive(Debug, Default)]
struct Motor {
    /// SDL dijo que no tiene.
    missing: bool,
    /// Ya se le pidió vibrar.
    asked: bool,
}

enum Answer {
    Done,
    Failed,
    /// El mando no tiene vibración.
    Never,
}

impl Motor {
    /// `vibrating` es del hueco: sigue puesto hasta que el mando acepta la parada. Devuelve si
    /// aceptó la orden y cuántos pasos hay que atender a SDL para que la parada llegue.
    fn drive(
        &mut self,
        vibrating: &mut bool,
        strength: u16,
        mut send: impl FnMut(u16) -> Answer,
    ) -> (bool, usize) {
        if strength > 0 {
            // Se anota antes: si falla a medias, también se detiene.
            *vibrating = true;
            self.asked = true;
            let answer = send(strength);
            if matches!(answer, Answer::Never) {
                self.missing = true;
                *vibrating = false;
            }
            return (matches!(answer, Answer::Done), 0);
        }
        if !*vibrating {
            return (true, 0);
        }
        let mut steps = STOP_STEPS;
        if !self.asked {
            // Se fue vibrando y volvió: SDL lo cree quieto y no le enviaría la parada. Antes se le
            // pide lo mínimo, que no se nota.
            steps *= 2;
            if matches!(send(1), Answer::Failed) {
                return (false, 0);
            }
        }
        if !matches!(send(0), Answer::Done) {
            return (false, 0);
        }
        *vibrating = false;
        (true, steps)
    }
}

pub(super) struct SdlSource {
    // Los mandos se cierran antes que SDL.
    slots: Slots<Pad>,
    /// Abiertos que esperan a que se libere su hueco.
    waiting: Vec<(Pad, Identity)>,
    /// Conectados que no caben, y de los que ya se avisó.
    ignored: HashSet<u32>,
    failed: HashMap<u32, Instant>,
    notices: VecDeque<PadNotice>,
    hasher: RandomState,
    gamepads: GamepadSubsystem,
    events: EventSubsystem,
}

fn model_of(kind: GamepadType, product: Option<u16>) -> PhysicalGamepadModel {
    use PhysicalGamepadModel as Model;
    match kind {
        GamepadType::Xbox360 => Model::Xbox360,
        GamepadType::XboxOne => Model::XboxOneOrSeries,
        // El de PS3 tiene los mismos símbolos.
        GamepadType::PS3 | GamepadType::PS4 => Model::PlayStation4DualShock4,
        GamepadType::PS5 => Model::PlayStation5DualSense,
        GamepadType::NintendoSwitchPro if product == Some(0x2069) => Model::Switch2ProController,
        GamepadType::NintendoSwitchPro => Model::Switch1ProController,
        GamepadType::NintendoSwitchJoyconLeft => Model::JoyConLeft,
        GamepadType::NintendoSwitchJoyconRight => Model::JoyConRight,
        GamepadType::NintendoSwitchJoyconPair if product == Some(0x2068) => Model::Switch2JoyConPair,
        GamepadType::NintendoSwitchJoyconPair => Model::Switch1JoyConPair,
        GamepadType::Unknown | GamepadType::Standard => Model::GenericSdlHid,
    }
}

/// Huella de cada número de serie. Un par de Joy-Con los trae separados por comas; los que son
/// solo ceros no identifican a nadie.
fn fingerprint(serial: &str, hasher: &RandomState) -> Vec<u64> {
    serial
        .split(',')
        .filter(|part| part.chars().any(|c| c.is_alphanumeric() && c != '0'))
        .map(|part| hasher.hash_one(part.trim().to_ascii_lowercase()))
        .collect()
}

/// SDL da la posición de cada botón, no su letra. Su eje vertical va hacia abajo.
fn state_of(gamepad: &Gamepad) -> NormalizedPadState {
    let on = |button| gamepad.button(button);
    let trigger = |axis| (gamepad.axis(axis).max(0) >> 7) as u8;
    let up = |axis| gamepad.axis(axis).saturating_neg();
    NormalizedPadState {
        south: on(Button::South),
        east: on(Button::East),
        west: on(Button::West),
        north: on(Button::North),
        lb: on(Button::LeftShoulder),
        rb: on(Button::RightShoulder),
        back: on(Button::Back),
        start: on(Button::Start),
        l3: on(Button::LeftStick),
        r3: on(Button::RightStick),
        dpad_up: on(Button::DPadUp),
        dpad_down: on(Button::DPadDown),
        dpad_left: on(Button::DPadLeft),
        dpad_right: on(Button::DPadRight),
        left_trigger: trigger(Axis::TriggerLeft),
        right_trigger: trigger(Axis::TriggerRight),
        thumb_lx: gamepad.axis(Axis::LeftX),
        thumb_ly: up(Axis::LeftY),
        thumb_rx: gamepad.axis(Axis::RightX),
        thumb_ry: up(Axis::RightY),
    }
}

impl SdlSource {
    pub fn start() -> Result<Self, sdl3::Error> {
        for (name, value) in HINTS {
            hint::set(name, value);
        }
        let sdl = sdl3::init()?;
        Ok(Self {
            slots: Slots::default(),
            waiting: Vec::new(),
            ignored: HashSet::new(),
            failed: HashMap::new(),
            notices: VecDeque::new(),
            hasher: RandomState::new(),
            events: sdl.event()?,
            gamepads: sdl.gamepad()?,
        })
    }

    /// Atiende a SDL. Sus eventos no se usan, así que se vacían para que no se acumulen.
    fn pump(&self) {
        self.gamepads.update();
        self.events.flush_events(0, 0xFFFF);
    }

    fn open(&self, id: sdl3::joystick::JoystickId) -> Result<(Pad, Identity), sdl3::Error> {
        let gamepad = self.gamepads.open(id)?;
        let (vendor, product) = (gamepad.vendor_id(), gamepad.product_id());
        let model = model_of(gamepad.r#type(), product);
        let serial = gamepad.serial_number().unwrap_or_default();
        let who = Identity {
            serial: fingerprint(&serial, &self.hasher),
            model,
            vendor,
            product,
        };
        let pad = Pad {
            id: id.raw(),
            gamepad,
            model,
            motor: Motor::default(),
        };
        Ok((pad, who))
    }

    fn seat(&mut self, pad: Pad, who: Identity) {
        let id = pad.id;
        match self.slots.seat(pad, who.clone()) {
            Seated::Yes => {}
            Seated::Unsure => self.notices.push_back(PadNotice::Twins),
            Seated::Wait(pad) => return self.waiting.push((pad, who)),
            Seated::Full => {
                if self.ignored.insert(id) {
                    self.notices.push_back(PadNotice::TooMany);
                }
                return;
            }
        }
        self.ignored.remove(&id);
    }
}

impl PadSource for SdlSource {
    fn refresh(&mut self) {
        self.pump();
        self.slots.drop_gone(|pad| pad.gamepad.connected());
        for (pad, who) in std::mem::take(&mut self.waiting) {
            if pad.gamepad.connected() {
                self.seat(pad, who);
            }
        }
        let Ok(ids) = self.gamepads.gamepads() else {
            return;
        };
        let here: HashSet<u32> = ids.iter().map(|id| id.raw()).collect();
        self.ignored.retain(|id| here.contains(id));
        self.failed.retain(|id, _| here.contains(id));
        let mut known: HashSet<u32> = self.waiting.iter().map(|(pad, _)| pad.id).collect();
        known.extend(self.slots.list.iter().filter_map(|slot| Some(slot.pad.as_ref()?.id)));
        // Al que no cupo se le vuelve a dar sitio en cuanto queda un hueco.
        let full = self.slots.list.iter().all(|slot| slot.pad.is_some());
        let mut opened = false;
        for id in ids {
            let raw = id.raw();
            let failed = self.failed.get(&raw).is_some_and(|at| at.elapsed() < OPEN_RETRY);
            if known.contains(&raw) || (full && self.ignored.contains(&raw)) || failed {
                continue;
            }
            match self.open(id) {
                Ok((pad, who)) => {
                    self.seat(pad, who);
                    opened = true;
                }
                Err(_) => {
                    self.failed.insert(raw, Instant::now());
                }
            }
        }
        if opened {
            thread::sleep(SETTLE);
            self.pump();
        }
    }

    fn take_notice(&mut self) -> Option<PadNotice> {
        self.notices.pop_front()
    }

    fn read(&mut self, slot: usize) -> Option<NormalizedPadState> {
        self.slots.read(slot).map(|pad| state_of(&pad.gamepad))
    }

    fn model(&mut self, slot: usize) -> PhysicalGamepadModel {
        self.slots.list[slot]
            .pad
            .as_ref()
            .map_or(PhysicalGamepadModel::GenericSdlHid, |pad| pad.model)
    }

    fn rumble(&mut self, slot: usize, strength: u16) -> bool {
        let Some(place) = self.slots.list.get(slot) else {
            return false;
        };
        // En pausa nadie más mira si ya volvió el que se fue vibrando.
        if place.pad.is_none() && place.vibrating && strength == 0 {
            self.refresh();
        }
        let place = &mut self.slots.list[slot];
        let Some(pad) = &mut place.pad else {
            return false;
        };
        let gamepad = &mut pad.gamepad;
        let (done, steps) = pad.motor.drive(&mut place.vibrating, strength, |strength| {
            match gamepad.set_rumble(strength, strength, RUMBLE_LIMIT_MS) {
                Ok(()) => Answer::Done,
                // SDL no tiene un código para esto: solo este texto fijo.
                Err(error) if error.to_string().contains("not supported") => Answer::Never,
                Err(_) => Answer::Failed,
            }
        });
        for _ in 0..steps {
            thread::sleep(STOP_STEP);
            self.pump();
        }
        done
    }

    fn can_rumble(&self, slot: usize) -> bool {
        let pad = self.slots.list.get(slot).and_then(|slot| slot.pad.as_ref());
        pad.is_none_or(|pad| !pad.motor.missing)
    }

    fn take_stranger(&mut self, slot: usize) -> bool {
        std::mem::take(&mut self.slots.list[slot].stranger)
    }

    fn take_lookalike(&mut self, slot: usize) -> bool {
        std::mem::take(&mut self.slots.list[slot].lookalike)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sdl3::{
        JoystickSubsystem,
        joystick::{
            Joystick, JoystickType, VirtualJoystickConnection, VirtualJoystickDescription,
        },
    };
    use std::sync::{Mutex, MutexGuard, mpsc};
    use tessel_input::gamepad::{
        EAST, MAX_PADS, PadEvent, PadPoller, PadReader, RumbleStatus, SOUTH,
    };

    use crate::state::{DeviceKind, Link, SessionStore};

    /// SDL es uno por proceso: las pruebas que lo usan van de una en una.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    const BUTTONS: [Button; 15] = [
        Button::South,
        Button::East,
        Button::West,
        Button::North,
        Button::Back,
        Button::Guide,
        Button::Start,
        Button::LeftStick,
        Button::RightStick,
        Button::LeftShoulder,
        Button::RightShoulder,
        Button::DPadUp,
        Button::DPadDown,
        Button::DPadLeft,
        Button::DPadRight,
    ];
    const AXES: [Axis; 6] = [
        Axis::LeftX,
        Axis::LeftY,
        Axis::RightX,
        Axis::RightY,
        Axis::TriggerLeft,
        Axis::TriggerRight,
    ];

    /// Un mando virtual de SDL. Al soltarlo se desconecta.
    struct Virtual {
        stick: Joystick,
        _connection: VirtualJoystickConnection,
    }

    impl Virtual {
        fn press(&self, button: Button, on: bool) {
            self.stick.set_virtual_button(button as u32, on).unwrap();
        }
        fn tilt(&self, axis: Axis, value: i16) {
            self.stick.set_virtual_axis(axis as u32, value).unwrap();
        }
    }

    /// Conecta un mando del tipo de SDL que se diga. Cada nombre es un modelo.
    fn attach(
        joysticks: &JoystickSubsystem,
        gamepads: &mut GamepadSubsystem,
        name: &str,
        kind: &str,
    ) -> Virtual {
        let connection = joysticks
            .attach_virtual_joystick(
                VirtualJoystickDescription::new()
                    .name(name)
                    .joystick_type(JoystickType::Gamepad)
                    .with_axes(AXES)
                    .with_buttons(BUTTONS),
            )
            .unwrap();
        let id = connection.id();
        let mapping = gamepads.mapping_for_id(id).unwrap();
        gamepads.set_mapping(id, &format!("{mapping},type:{kind},")).unwrap();
        Virtual { stick: joysticks.open(id).unwrap(), _connection: connection }
    }

    struct Bench {
        poller: PadPoller<SdlSource>,
        gamepads: GamepadSubsystem,
        joysticks: JoystickSubsystem,
        now: Instant,
        _turn: MutexGuard<'static, ()>,
    }

    /// Solo mandos virtuales: los que haya conectados a este equipo no cuentan.
    fn alone() -> MutexGuard<'static, ()> {
        let turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        for name in ["SDL_JOYSTICK_HIDAPI", "SDL_XINPUT_ENABLED", "SDL_JOYSTICK_DIRECTINPUT"] {
            hint::set(name, "0");
        }
        turn
    }

    impl Bench {
        fn new() -> Self {
            let turn = alone();
            let source = SdlSource::start().unwrap();
            let gamepads = source.gamepads.clone();
            let joysticks = sdl3::init().unwrap().joystick().unwrap();
            let mut poller = PadPoller::new(source);
            poller.set_active(true);
            Self { poller, gamepads, joysticks, now: Instant::now(), _turn: turn }
        }

        fn plug(&mut self, name: &str, kind: &str) -> Virtual {
            attach(&self.joysticks, &mut self.gamepads, name, kind)
        }

        fn events(&mut self) -> Vec<PadEvent> {
            let mut events = Vec::new();
            self.poller.tick(self.now, &mut |event| events.push(event));
            self.now += Duration::from_millis(10);
            events
        }

        /// Deja pasar lo bastante para que se note quién llegó y quién se fue.
        fn settle(&mut self) -> Vec<PadEvent> {
            let mut events = Vec::new();
            for _ in 0..3 {
                events.extend(self.events());
                self.now += Duration::from_secs(1);
            }
            events
        }

        fn state(&mut self) -> NormalizedPadState {
            for event in self.events() {
                if let PadEvent::State { state, .. } = event {
                    return state;
                }
            }
            panic!("el mando no cambió");
        }
    }

    fn seen(events: &[PadEvent]) -> Vec<(usize, PhysicalGamepadModel)> {
        events
            .iter()
            .filter_map(|event| match event {
                PadEvent::Seen { slot, model, .. } => Some((*slot, *model)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn each_kind_has_its_model_its_drawing_and_its_symbols() {
        use DeviceKind as Kind;
        use PhysicalGamepadModel as Model;
        let mut bench = Bench::new();
        let kinds = [
            ("xbox360", Model::Xbox360, Kind::Xbox, ["A", "B", "X", "Y"]),
            ("xboxone", Model::XboxOneOrSeries, Kind::Xbox, ["A", "B", "X", "Y"]),
            ("ps4", Model::PlayStation4DualShock4, Kind::PlayStation, ["✕", "○", "□", "△"]),
            ("ps5", Model::PlayStation5DualSense, Kind::PlayStation, ["✕", "○", "□", "△"]),
            ("switchpro", Model::Switch1ProController, Kind::Nintendo, ["B", "A", "Y", "X"]),
            ("joyconpair", Model::Switch1JoyConPair, Kind::JoyConPair, ["B", "A", "Y", "X"]),
            ("joyconleft", Model::JoyConLeft, Kind::JoyConLeft, ["←", "↓", "↑", "→"]),
            ("joyconright", Model::JoyConRight, Kind::JoyConRight, ["A", "X", "B", "Y"]),
        ];
        let pads: Vec<_> = kinds.iter().map(|kind| bench.plug(kind.0, kind.0)).collect();
        // Los ocho a la vez, cada uno en su hueco.
        let found = seen(&bench.settle());
        assert_eq!(found.len(), MAX_PADS);
        for (slot, (name, model, kind, symbols)) in kinds.into_iter().enumerate() {
            assert!(found.contains(&(slot, model)), "{name}: {found:?}");
            assert_eq!(DeviceKind::from(model), kind, "{name}");
            assert_eq!(kind.face_labels(), symbols, "{name}");
        }
        // En todos, el botón de abajo es el que elige y el de la derecha el que vuelve.
        for (slot, pad) in pads.iter().enumerate() {
            for (button, buttons) in [(Button::South, SOUTH), (Button::East, EAST)] {
                pad.press(button, true);
                assert!(bench.events().contains(&PadEvent::Pressed { slot, buttons }));
                pad.press(button, false);
                bench.events();
            }
        }
    }

    #[test]
    fn a_pad_of_no_known_brand_is_generic() {
        let mut bench = Bench::new();
        let _pad = bench.plug("otro", "standard");
        assert_eq!(seen(&bench.settle()), [(0, PhysicalGamepadModel::GenericSdlHid)]);
    }

    #[test]
    fn every_button_trigger_and_stick_lands_in_its_place() {
        let mut bench = Bench::new();
        let pad = bench.plug("uno", "ps5");
        bench.settle();
        type Read = fn(&NormalizedPadState) -> bool;
        let places: [(Button, Read); 14] = [
            (Button::South, |s| s.south),
            (Button::East, |s| s.east),
            (Button::West, |s| s.west),
            (Button::North, |s| s.north),
            (Button::Back, |s| s.back),
            (Button::Start, |s| s.start),
            (Button::LeftStick, |s| s.l3),
            (Button::RightStick, |s| s.r3),
            (Button::LeftShoulder, |s| s.lb),
            (Button::RightShoulder, |s| s.rb),
            (Button::DPadUp, |s| s.dpad_up),
            (Button::DPadDown, |s| s.dpad_down),
            (Button::DPadLeft, |s| s.dpad_left),
            (Button::DPadRight, |s| s.dpad_right),
        ];
        for (button, _) in places {
            pad.press(button, true);
            let state = bench.state();
            for (other, read) in places {
                assert_eq!(read(&state), other == button, "{button:?} {other:?}");
            }
            pad.press(button, false);
            assert_eq!(bench.state(), NormalizedPadState::default());
        }
        // En SDL arriba es negativo; aquí es positivo.
        pad.tilt(Axis::LeftY, i16::MIN);
        pad.tilt(Axis::RightY, i16::MAX);
        pad.tilt(Axis::LeftX, i16::MIN);
        pad.tilt(Axis::RightX, i16::MAX);
        let state = bench.state();
        assert_eq!((state.thumb_lx, state.thumb_ly), (i16::MIN, i16::MAX));
        assert_eq!((state.thumb_rx, state.thumb_ry), (i16::MAX, -i16::MAX));
        assert_eq!((state.left_trigger, state.right_trigger), (0, 0));
        pad.tilt(Axis::TriggerLeft, i16::MAX);
        assert_eq!(bench.state().left_trigger, 255);
        pad.tilt(Axis::TriggerRight, i16::MAX);
        let state = bench.state();
        assert_eq!((state.left_trigger, state.right_trigger), (255, 255));
    }

    #[test]
    fn eight_play_the_middle_one_leaves_and_comes_back() {
        let mut bench = Bench::new();
        let mut session = SessionStore::default();
        let mut pads: Vec<_> =
            (0..MAX_PADS).map(|i| Some(bench.plug(&format!("mando {i}"), "ps4"))).collect();
        for (slot, model) in seen(&bench.settle()) {
            session.pad_seen(slot, model.into());
            assert_eq!(session.link_pad(slot), Link::New(slot));
        }
        let players = session.seats.clone();
        assert_eq!((session.connected_pads(), session.shown_seats()), (8, 8));
        // El noveno no le quita el lugar a nadie, y se dice una sola vez.
        let ninth = bench.plug("noveno", "ps4");
        assert_eq!(bench.settle(), [PadEvent::Notice(PadNotice::TooMany)]);
        drop(ninth);

        pads[3] = None;
        let gone = bench.settle();
        assert_eq!(gone, [PadEvent::Gone { slot: 3 }]);
        tell(&mut session, &gone);
        // Los demás siguen en su sitio.
        for slot in [2, 4, 7] {
            pads[slot].as_ref().unwrap().press(Button::South, true);
            assert!(bench.events().contains(&PadEvent::Pressed { slot, buttons: SOUTH }));
        }
        pads[3] = Some(bench.plug("mando 3", "ps4"));
        // Sin número de serie puede ser otro igual: usa el hueco libre y se pregunta si es el mismo.
        let back = bench.settle();
        assert_eq!(seen(&back), [(3, PhysicalGamepadModel::PlayStation4DualShock4)]);
        assert!(back.contains(&PadEvent::Notice(PadNotice::Twins)));
        assert!(back.contains(&PadEvent::Lookalike { slot: 3 }));
        tell(&mut session, &back);
        assert_eq!(session.unsure_pad(3), Some(3));
        assert_eq!(session.settle_pad(3, true), Some(Link::Already(3)));
        assert_eq!(session.seats, players);
    }

    /// De quién es lo que se pulsó, por asiento.
    fn pressed_by_seat(session: &SessionStore, events: &[PadEvent]) -> Vec<(usize, u16)> {
        events
            .iter()
            .filter_map(|event| match event {
                PadEvent::Pressed { slot, buttons } => Some((session.seat_of_pad(*slot)?, *buttons)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn four_brands_sit_down_play_leave_and_come_back() {
        let mut bench = Bench::new();
        let mut session = SessionStore::default();
        let brands = [
            ("xbox uno", "xboxone", DeviceKind::Xbox),
            ("dualsense", "ps5", DeviceKind::PlayStation),
            ("switch pro", "switchpro", DeviceKind::Nintendo),
            ("xbox dos", "xboxone", DeviceKind::Xbox),
        ];
        let mut pads: Vec<_> =
            brands.iter().map(|(name, kind, _)| Some(bench.plug(name, kind))).collect();
        tell(&mut session, &bench.settle());
        assert_eq!(session.loose_pads(), [0, 1, 2, 3]);

        // Se sientan en otro orden: el asiento no es el hueco del mando.
        for (seat, pad) in [2, 0, 3, 1].into_iter().enumerate() {
            assert_eq!(session.link_pad(pad), Link::New(seat));
            // Volver a pulsar no da un segundo asiento.
            assert_eq!(session.link_pad(pad), Link::Already(seat));
            assert_eq!(session.device(seat).unwrap().kind, brands[pad].2);
        }
        assert!(session.loose_pads().is_empty());

        // Lo que pulsa cada uno solo llega a su asiento. En el de Nintendo, el de abajo dice «B» y elige.
        for (seat, pad) in [2, 0, 3, 1].into_iter().enumerate() {
            let stick = pads[pad].as_ref().unwrap();
            stick.press(Button::South, true);
            assert_eq!(pressed_by_seat(&session, &bench.events()), [(seat, SOUTH)]);
            stick.press(Button::South, false);
            bench.events();
        }
        // Los cuatro en la misma lectura, cada uno con su palanca.
        for (pad, stick) in pads.iter().enumerate() {
            stick.as_ref().unwrap().press(Button::East, true);
            stick.as_ref().unwrap().tilt(Axis::RightX, 5_000 * (pad as i16 + 1));
        }
        let events = bench.events();
        let mut players = pressed_by_seat(&session, &events);
        players.sort_unstable();
        assert_eq!(players, [(0, EAST), (1, EAST), (2, EAST), (3, EAST)]);
        for pad in 0..4 {
            let right = 5_000 * (pad as i16 + 1);
            assert!(
                events.iter().any(|event| matches!(event,
                    PadEvent::State { slot, state }
                        if *slot == pad && state.east && state.thumb_rx == right)),
                "{pad}: {events:?}"
            );
        }

        // Se va el segundo mando con el botón y la palanca puestos: nadie cambia de asiento.
        pads[1] = None;
        let gone = bench.settle();
        assert_eq!(gone, [PadEvent::Gone { slot: 1 }]);
        tell(&mut session, &gone);
        assert!(!session.device(3).unwrap().connected);
        assert_eq!([2, 0, 3].map(|pad| session.seat_of_pad(pad)), [Some(0), Some(1), Some(2)]);
        for pad in [0, 2, 3] {
            let stick = pads[pad].as_ref().unwrap();
            stick.press(Button::East, false);
            bench.events();
            stick.press(Button::East, true);
            let seat = session.seat_of_pad(pad).unwrap();
            assert_eq!(pressed_by_seat(&session, &bench.events()), [(seat, EAST)]);
        }

        // Vuelve suelto: ni el botón ni la palanca de antes siguen puestos.
        pads[1] = Some(bench.plug("dualsense", "ps5"));
        let back = bench.settle();
        assert!(
            back.iter().any(|event| matches!(event,
                PadEvent::Seen { slot: 1, state, .. } if *state == NormalizedPadState::default())),
            "{back:?}"
        );
        // Sin número de serie se pregunta, y al decir que sí recupera el suyo.
        assert!(back.contains(&PadEvent::Lookalike { slot: 1 }), "{back:?}");
        tell(&mut session, &back);
        assert_eq!(session.unsure_pad(3), Some(1));
        assert_eq!(session.settle_pad(1, true), Some(Link::Already(3)));
        pads[1].as_ref().unwrap().press(Button::South, true);
        assert_eq!(pressed_by_seat(&session, &bench.events()), [(3, SOUTH)]);
        assert!((0..4).all(|seat| session.device(seat).unwrap().connected));
    }

    #[test]
    fn who_did_not_fit_enters_when_a_slot_is_free() {
        let mut bench = Bench::new();
        let mut pads: Vec<_> = (0..MAX_PADS)
            .map(|i| Some(bench.plug(&format!("mando {i}"), "ps4")))
            .collect();
        bench.settle();
        let _others = [
            bench.plug("noveno", "xboxone"),
            bench.plug("décimo", "xboxone"),
        ];
        let too_many = PadEvent::Notice(PadNotice::TooMany);
        assert_eq!(bench.settle(), [too_many, too_many]);
        pads[3] = None;
        let events = [bench.settle(), bench.settle()].concat();
        assert_eq!(seen(&events), [(3, PhysicalGamepadModel::XboxOneOrSeries)]);
        // Del que sigue sin caber ya se había avisado.
        assert!(!events.contains(&too_many), "{events:?}");
        pads[5] = None;
        let events = [bench.settle(), bench.settle()].concat();
        assert_eq!(seen(&events), [(5, PhysicalGamepadModel::XboxOneOrSeries)]);
    }

    /// Lleva los avisos a la sesión como lo hace la ventana.
    fn tell(session: &mut SessionStore, events: &[PadEvent]) {
        for event in events {
            match *event {
                PadEvent::Seen { slot, model, .. } => session.pad_seen(slot, model.into()),
                PadEvent::Gone { slot } => session.pad_gone(slot),
                PadEvent::Stranger { slot } => session.pad_replaced(slot),
                PadEvent::Lookalike { slot } => session.pad_lookalike(slot),
                _ => {}
            }
        }
    }

    #[test]
    fn a_pad_without_serial_is_asked_if_it_is_the_same() {
        // El cambio puede verse mientras se lee, o entero durante una pausa.
        for paused in [false, true] {
            let mut bench = Bench::new();
            let mut session = SessionStore::default();
            let first = bench.plug("igual", "xboxone");
            tell(&mut session, &bench.settle());
            assert_eq!(session.link_pad(0), Link::New(0));

            bench.poller.set_active(!paused);
            drop(first);
            if !paused {
                tell(&mut session, &bench.settle());
            }
            let _other = bench.plug("igual", "xboxone");
            bench.poller.set_active(true);
            let events = bench.settle();
            assert!(events.contains(&PadEvent::Lookalike { slot: 0 }), "{paused} {events:?}");
            tell(&mut session, &events);
            // Está conectado, pero no maneja el asiento de quien se fue ni toma otro.
            assert_eq!((session.unsure_pad(0), session.device(1)), (Some(0), None));
            assert!(!session.device(0).unwrap().connected);
            let mut other = session.clone();
            assert_eq!(session.settle_pad(0, true), Some(Link::Already(0)));
            assert!(session.device(0).unwrap().connected);
            // Resulta ser otro: se sienta aparte y P1 sigue esperando.
            assert_eq!(other.settle_pad(0, false), Some(Link::New(1)));
            assert!(!other.device(0).unwrap().connected);
        }
    }

    #[test]
    fn who_stays_connected_during_a_pause_keeps_its_seat() {
        let _turn = alone();
        let source = SdlSource::start().unwrap();
        let mut gamepads = source.gamepads.clone();
        let joysticks = sdl3::init().unwrap().joystick().unwrap();
        let mut poller = PadPoller::new(source);
        let pads: Vec<_> = ["xboxone", "ps5"]
            .into_iter()
            .map(|kind| attach(&joysticks, &mut gamepads, kind, kind))
            .collect();
        let mut session = SessionStore::default();
        let mut now = Instant::now();
        let mut look = |session: &mut SessionStore, poller: &mut PadPoller<SdlSource>| {
            let mut events = Vec::new();
            for _ in 0..3 {
                poller.tick(now, &mut |event| events.push(event));
                now += Duration::from_secs(1);
            }
            tell(session, &events);
        };
        poller.set_active(true);
        look(&mut session, &mut poller);
        for slot in [0, 1] {
            assert_eq!(session.link_pad(slot), Link::New(slot));
        }
        let ready = |session: &SessionStore| [0, 1].map(|s| session.device(s).unwrap().connected);
        look(&mut session, &mut poller);
        assert_eq!(ready(&session), [true, true]);

        poller.set_active(false);
        poller.set_active(true);
        look(&mut session, &mut poller);
        assert_eq!(ready(&session), [true, true]);
        assert!(session.question(crate::idioma::Idioma::Es).is_none());
        drop(pads);
    }

    #[test]
    fn twins_that_leave_together_are_not_confused_in_silence() {
        let mut bench = Bench::new();
        let mut session = SessionStore::default();
        let mut pads = [bench.plug("igual", "xboxone"), bench.plug("igual", "xboxone")];
        tell(&mut session, &bench.settle());
        for slot in [0, 1] {
            assert_eq!(session.link_pad(slot), Link::New(slot));
        }
        // Se van y vuelven más veces que huecos hay: siempre se pregunta y nunca sobra un asiento.
        for turn in 0..MAX_PADS {
            drop(pads);
            tell(&mut session, &bench.settle());
            let first = bench.plug("igual", "xboxone");
            let events = bench.settle();
            assert!(events.contains(&PadEvent::Notice(PadNotice::Twins)), "{turn}");
            assert_eq!(seen(&events).len(), 1);
            tell(&mut session, &events);
            let second = bench.plug("igual", "xboxone");
            tell(&mut session, &bench.settle());
            assert!([0, 1].iter().all(|&seat| !session.device(seat).unwrap().connected), "{turn}");
            for slot in [0, 1] {
                assert!(matches!(session.settle_pad(slot, true), Some(Link::Already(_))), "{turn}");
            }
            assert!([0, 1].iter().all(|&seat| session.device(seat).unwrap().connected), "{turn}");
            assert_eq!(session.device(2), None);
            pads = [first, second];
        }
    }

    #[test]
    fn a_button_held_while_connecting_does_not_count() {
        let mut bench = Bench::new();
        let pad = bench.plug("uno", "xboxone");
        pad.press(Button::South, true);
        let events = bench.settle();
        assert!(matches!(events[..], [PadEvent::Seen { state, .. }] if state.south), "{events:?}");
    }

    #[test]
    fn a_pad_that_cannot_rumble_says_so() {
        let mut bench = Bench::new();
        let _pad = bench.plug("uno", "xboxone");
        bench.settle();
        let mut status = Vec::new();
        bench.poller.rumble(0, bench.now, &mut |event| status.push(event));
        bench.poller.rumble(5, bench.now, &mut |event| status.push(event));
        assert_eq!(
            status,
            [
                PadEvent::Rumble { slot: 0, status: RumbleStatus::Unsupported },
                PadEvent::Rumble { slot: 5, status: RumbleStatus::NotConnected },
            ]
        );
        assert!(bench.settle().is_empty());
    }

    /// Un motor visto por SDL: no reenvía lo que cree que el mando ya hace.
    struct Wire {
        believed: u16,
        real: u16,
        refuse: bool,
    }

    impl Wire {
        fn send(&mut self, strength: u16) -> Answer {
            if strength == self.believed {
                return Answer::Done;
            }
            if self.refuse {
                return Answer::Failed;
            }
            (self.believed, self.real) = (strength, strength);
            Answer::Done
        }
    }

    #[test]
    fn a_stop_really_reaches_the_motor() {
        let mut vibrating = false;
        let mut motor = Motor::default();
        let mut wire = Wire { believed: 0, real: 0, refuse: false };
        // Quieto no hay nada que mandar.
        assert_eq!(motor.drive(&mut vibrating, 0, |_| panic!("no hacía falta")), (true, 0));
        assert!(motor.drive(&mut vibrating, 900, |s| wire.send(s)).0 && wire.real == 900);
        // Una parada rechazada sigue pendiente.
        wire.refuse = true;
        assert!(!motor.drive(&mut vibrating, 0, |s| wire.send(s)).0 && vibrating);
        wire.refuse = false;
        let (done, steps) = motor.drive(&mut vibrating, 0, |s| wire.send(s));
        assert!(done && steps > 0 && !vibrating && wire.real == 0);

        // Se va vibrando y vuelve recién abierto: SDL cree que está quieto.
        let (mut vibrating, mut motor) = (true, Motor::default());
        let mut wire = Wire { believed: 0, real: 900, refuse: true };
        assert!(!motor.drive(&mut vibrating, 0, |s| wire.send(s)).0 && vibrating);
        wire.refuse = false;
        assert!(motor.drive(&mut vibrating, 0, |s| wire.send(s)).0);
        assert!(!vibrating && wire.real == 0);
    }

    #[test]
    fn nothing_piles_up_and_a_pause_reads_nothing() {
        let mut bench = Bench::new();
        let pad = bench.plug("uno", "xboxone");
        bench.settle();
        for i in 0..200 {
            pad.press(Button::South, i % 2 == 0);
            bench.events();
        }
        let sdl = sdl3::init().unwrap();
        let events: Vec<sdl3::event::Event> = sdl.event().unwrap().peek_events(10);
        assert!(events.is_empty(), "{events:?}");
        bench.poller.set_active(false);
        pad.press(Button::East, true);
        assert_eq!(bench.poller.tick(bench.now, &mut |_| panic!("en pausa")), None);
    }

    #[test]
    fn sdl_lives_and_dies_in_the_pad_thread() {
        let _turn = alone();
        // Dos veces: al cerrar no queda nada que impida volver a empezar en otro hilo.
        for _ in 0..2 {
            let (tx, rx) = mpsc::channel();
            let (seat, seated) = mpsc::channel();
            let reader = PadReader::start_with(
                move || {
                    let source = SdlSource::start().ok();
                    let _ = seat.send(source.is_some());
                    source
                },
                move |_, event| {
                    let _ = tx.send(event);
                },
            )
            .unwrap();
            reader.set_turn(Some(1));
            assert_eq!(seated.recv_timeout(Duration::from_secs(20)), Ok(true));
            drop(reader);
            assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Disconnected));
        }
    }

    #[test]
    fn serials_become_fingerprints() {
        let hasher = RandomState::new();
        let print = |serial| fingerprint(serial, &hasher);
        assert_eq!(print("AA-1").len(), 1);
        assert_eq!(print("AA-1"), print("aa-1"));
        assert_ne!(print("AA-1"), print("AA-2"));
        assert_eq!(print("AA-1,BB-2"), [print("AA-1"), print("BB-2")].concat());
        for nobody in ["", "0000", "00:00:00", ",", " "] {
            assert!(print(nobody).is_empty(), "{nobody:?}");
        }
        // En otro arranque la huella es distinta: no sirve para seguir a nadie.
        assert_ne!(print("AA-1"), fingerprint("AA-1", &RandomState::new()));
    }
}
