//! Lectura de mandos en un hilo propio, sin saber de qué sistema vienen.
//!
//! [`PadSource`] es la fuente (SDL, XInput o una simulada en las pruebas), [`PadPoller`]
//! decide cuándo consultarla y qué contar, y [`PadReader`] lo corre en su hilo.

use std::{
    io,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crate::controller_profiles::{NormalizedPadState, PhysicalGamepadModel};

/// Huecos que se consultan: uno por jugador del tablero.
pub const MAX_PADS: usize = 8;
/// Cada cuánto se lee un mando conectado.
pub const CONNECTED_TICK: Duration = Duration::from_millis(10);
/// Un hueco vacío no se consulta más seguido que esto: preguntar por él es caro.
pub const EMPTY_TICK: Duration = Duration::from_secs(1);
/// Lo que dura la vibración de prueba.
pub const RUMBLE_TIME: Duration = Duration::from_millis(300);
const RUMBLE_STRENGTH: u16 = 38_000;
const STOP_RETRY: Duration = Duration::from_millis(100);
const STOP_ATTEMPTS: usize = 3;
/// Al cerrar se insiste en detener la vibración, pero sin retrasar el cierre más que esto.
const CLOSE_LIMIT: Duration = Duration::from_millis(500);
const CLOSE_RETRY: Duration = Duration::from_millis(20);

/// Espera antes de repetir una dirección mantenida, y entre repeticiones.
pub const REPEAT_DELAY: Duration = Duration::from_millis(400);
pub const REPEAT_EVERY: Duration = Duration::from_millis(130);
/// La palanca cuenta como dirección al pasar de `STICK_ON` y deja de contar bajo `STICK_OFF`.
const STICK_ON: i32 = 18_000;
const STICK_OFF: i32 = 12_000;
/// Zona muerta con la que se dibujan las palancas.
const STICK_DEAD: f32 = 8_000.;

pub const DPAD_UP: u16 = 0x0001;
pub const DPAD_DOWN: u16 = 0x0002;
pub const DPAD_LEFT: u16 = 0x0004;
pub const DPAD_RIGHT: u16 = 0x0008;
pub const SOUTH: u16 = 0x1000;
pub const EAST: u16 = 0x2000;

impl NormalizedPadState {
    pub fn from_xinput(buttons: u16, triggers: (u8, u8), left: (i16, i16), right: (i16, i16)) -> Self {
        let on = |bit: u16| buttons & bit != 0;
        Self {
            south: on(SOUTH),
            east: on(EAST),
            west: on(0x4000),
            north: on(0x8000),
            lb: on(0x0100),
            rb: on(0x0200),
            back: on(0x0020),
            start: on(0x0010),
            l3: on(0x0040),
            r3: on(0x0080),
            dpad_up: on(DPAD_UP),
            dpad_down: on(DPAD_DOWN),
            dpad_left: on(DPAD_LEFT),
            dpad_right: on(DPAD_RIGHT),
            left_trigger: triggers.0,
            right_trigger: triggers.1,
            thumb_lx: left.0,
            thumb_ly: left.1,
            thumb_rx: right.0,
            thumb_ry: right.1,
        }
    }

    pub fn buttons(self) -> u16 {
        self.to_xinput_buttons(false)
    }
}

/// Posición de una palanca de -1 a 1, con `y` hacia arriba. Dentro de la zona muerta es cero.
pub fn stick_position(x: i16, y: i16) -> (f32, f32) {
    let (x, y) = (f32::from(x), f32::from(y));
    let length = x.hypot(y);
    if length <= STICK_DEAD {
        return (0., 0.);
    }
    let reach = ((length - STICK_DEAD) / (32_767. - STICK_DEAD)).min(1.);
    (x / length * reach, y / length * reach)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

/// Convierte cruceta y palanca izquierda en pasos, con repetición.
#[derive(Clone, Copy, Debug, Default)]
struct NavRepeat {
    held: Option<(Direction, Instant)>,
    /// Hay que soltar antes de que vuelva a contar.
    blocked: bool,
    /// La palanca pasó de `STICK_ON` y no ha bajado de `STICK_OFF`. No depende de la cruceta.
    stick: bool,
}

impl NavRepeat {
    /// Una dirección que ya venía puesta no cuenta hasta soltarla.
    fn starting_at(pad: &NormalizedPadState) -> Self {
        let mut nav = Self::default();
        nav.blocked = nav.direction(pad).is_some();
        nav
    }

    fn direction(&mut self, pad: &NormalizedPadState) -> Option<Direction> {
        use Direction::*;
        let (x, y) = (i32::from(pad.thumb_lx), i32::from(pad.thumb_ly));
        let limit = if self.stick { STICK_OFF } else { STICK_ON };
        self.stick = x.abs().max(y.abs()) >= limit;
        for (on, direction) in [
            (pad.dpad_up, Up),
            (pad.dpad_down, Down),
            (pad.dpad_left, Left),
            (pad.dpad_right, Right),
        ] {
            if on {
                return Some(direction);
            }
        }
        if !self.stick {
            None
        } else if x.abs() > y.abs() {
            Some(if x > 0 { Right } else { Left })
        } else {
            Some(if y > 0 { Up } else { Down })
        }
    }

    fn step(&mut self, pad: &NormalizedPadState, now: Instant) -> Option<Direction> {
        let Some(direction) = self.direction(pad) else {
            *self = Self::default();
            return None;
        };
        if self.blocked {
            return None;
        }
        let wait = match self.held {
            Some((held, next)) if held == direction => {
                if now < next {
                    return None;
                }
                REPEAT_EVERY
            }
            _ => REPEAT_DELAY,
        };
        self.held = Some((direction, now + wait));
        Some(direction)
    }
}

/// Algo que el usuario debe saber y que no es de un solo hueco.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadNotice {
    /// En este sistema no hay forma de leer mandos.
    Unavailable,
    /// Solo se pueden leer mandos de tipo Xbox.
    OnlyXbox,
    /// Se conectó un mando igual a otro que falta y no se puede saber si es el mismo.
    Twins,
    /// Todos los huecos tienen un mando conectado: el nuevo no se usa.
    TooMany,
}

/// De dónde salen los mandos. Se usa siempre desde el hilo de mandos.
pub trait PadSource {
    /// Pone al día todos los huecos. Se llama antes de leerlos, y nunca en pausa.
    fn refresh(&mut self) {}
    /// Aviso pendiente. Cada uno se entrega una vez.
    fn take_notice(&mut self) -> Option<PadNotice> {
        None
    }
    /// Estado del hueco, o `None` si está vacío.
    fn read(&mut self, slot: usize) -> Option<NormalizedPadState>;
    fn model(&mut self, slot: usize) -> PhysicalGamepadModel;
    /// Fuerza de los motores; 0 los detiene. Devuelve si el mando lo aceptó.
    fn rumble(&mut self, slot: usize, strength: u16) -> bool;
    /// Falso si se sabe que el mando no tiene vibración.
    fn can_rumble(&self, _slot: usize) -> bool {
        true
    }
    /// Cierto una vez si en el hueco hay un mando que no es, o no se sabe si es, el que se fue.
    fn take_stranger(&mut self, _slot: usize) -> bool {
        false
    }
    /// Cierto una vez si el mando del hueco parece el de antes, pero otro igual diría lo mismo.
    fn take_lookalike(&mut self, _slot: usize) -> bool {
        false
    }
}

/// Lo que hay que avisar del mando que llegó a un hueco. Si es otro, ya no importa a quién se
/// parece.
fn doubt(source: &mut impl PadSource, slot: usize) -> Option<PadEvent> {
    let lookalike = source.take_lookalike(slot);
    if source.take_stranger(slot) {
        Some(PadEvent::Stranger { slot })
    } else {
        lookalike.then_some(PadEvent::Lookalike { slot })
    }
}

impl<S: PadSource + ?Sized> PadSource for Box<S> {
    fn refresh(&mut self) {
        (**self).refresh();
    }
    fn take_notice(&mut self) -> Option<PadNotice> {
        (**self).take_notice()
    }
    fn read(&mut self, slot: usize) -> Option<NormalizedPadState> {
        (**self).read(slot)
    }
    fn model(&mut self, slot: usize) -> PhysicalGamepadModel {
        (**self).model(slot)
    }
    fn rumble(&mut self, slot: usize, strength: u16) -> bool {
        (**self).rumble(slot, strength)
    }
    fn can_rumble(&self, slot: usize) -> bool {
        (**self).can_rumble(slot)
    }
    fn take_stranger(&mut self, slot: usize) -> bool {
        (**self).take_stranger(slot)
    }
    fn take_lookalike(&mut self, slot: usize) -> bool {
        (**self).take_lookalike(slot)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RumbleStatus {
    Started,
    Stopped,
    NotConnected,
    Failed,
    /// El mando no tiene vibración.
    Unsupported,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadEvent {
    /// Apareció, o se volvió a leer tras una pausa. Lo que ya venía pulsado no cuenta.
    Seen {
        slot: usize,
        model: PhysicalGamepadModel,
        state: NormalizedPadState,
    },
    Gone { slot: usize },
    /// El mando que llega a este hueco no es, o no se sabe si es, el que se fue: quien esperaba al
    /// otro no lo hereda.
    Stranger { slot: usize },
    /// Parece el mando de antes, pero otro igual diría lo mismo: quien lo esperaba lo recibe solo
    /// si alguien lo confirma.
    Lookalike { slot: usize },
    Notice(PadNotice),
    State { slot: usize, state: NormalizedPadState },
    /// Botones que se acaban de pulsar.
    Pressed { slot: usize, buttons: u16 },
    /// Un paso de la cruceta o de la palanca izquierda.
    Moved { slot: usize, direction: Direction },
    Rumble { slot: usize, status: RumbleStatus },
}

#[derive(Default)]
struct Slot {
    state: Option<NormalizedPadState>,
    /// Vacío: cuándo se vuelve a consultar.
    next_look: Option<Instant>,
    /// La próxima lectura es un punto de partida.
    fresh: bool,
    nav: NavRepeat,
    /// Hasta cuándo vibra. Sigue puesto mientras no se logre detener, aunque el mando se vaya.
    rumble_until: Option<Instant>,
    /// Se detuvo al entrar en pausa y falta contarlo.
    stopped: bool,
}

impl Slot {
    /// Detiene la vibración pendiente. Solo se olvida si el mando aceptó la orden; devuelve si
    /// ya no queda nada por detener.
    fn stop_rumble(&mut self, index: usize, source: &mut impl PadSource, attempts: usize) -> bool {
        if self.rumble_until.is_some() && (0..attempts).any(|_| source.rumble(index, 0)) {
            self.rumble_until = None;
        }
        self.rumble_until.is_none()
    }
}

pub struct PadPoller<S: PadSource> {
    source: S,
    slots: [Slot; MAX_PADS],
    active: bool,
}

impl<S: PadSource> PadPoller<S> {
    pub fn new(source: S) -> Self {
        Self {
            source,
            slots: Default::default(),
            active: false,
        }
    }

    /// Sin permiso para leer no se toca ningún hueco y se detiene toda vibración. Lo que se detuvo
    /// se cuenta en el próximo `tick`.
    pub fn set_active(&mut self, active: bool) {
        if active && !self.active {
            for slot in &mut self.slots {
                slot.fresh = true;
            }
        }
        self.active = active;
        if !active {
            // Los ausentes esperan su turno en `tick`.
            for (i, slot) in self.slots.iter_mut().enumerate() {
                if slot.state.is_some() && slot.rumble_until.is_some() {
                    slot.stopped = slot.stop_rumble(i, &mut self.source, STOP_ATTEMPTS);
                }
            }
        }
    }

    pub fn rumble(&mut self, slot: usize, now: Instant, emit: &mut dyn FnMut(PadEvent)) {
        let status = match self.slots.get_mut(slot) {
            Some(pad) if self.active && pad.state.is_some() => {
                // Se anota antes de pedirlo: si falla a medias, también se detiene.
                pad.rumble_until = Some(now + RUMBLE_TIME);
                if self.source.rumble(slot, RUMBLE_STRENGTH) {
                    RumbleStatus::Started
                } else {
                    if self.source.rumble(slot, 0) {
                        pad.rumble_until = None;
                    }
                    if self.source.can_rumble(slot) {
                        RumbleStatus::Failed
                    } else {
                        RumbleStatus::Unsupported
                    }
                }
            }
            _ => RumbleStatus::NotConnected,
        };
        emit(PadEvent::Rumble { slot, status });
    }

    /// En pausa solo se detiene lo que quedó vibrando. Dice cuándo reintentar, si hace falta.
    fn stop_pending(&mut self, now: Instant, emit: &mut dyn FnMut(PadEvent)) -> Option<Duration> {
        let mut wait: Option<Duration> = None;
        for (i, slot) in self.slots.iter_mut().enumerate() {
            let retry = if slot.rumble_until.is_none() {
                continue;
            } else if slot.state.is_some() {
                if slot.stop_rumble(i, &mut self.source, STOP_ATTEMPTS) {
                    emit(PadEvent::Rumble { slot: i, status: RumbleStatus::Stopped });
                    continue;
                }
                STOP_RETRY
            // De un ausente ya se dijo que no está conectado.
            } else if let Some(next) = slot.next_look.filter(|next| *next > now) {
                next - now
            } else if slot.stop_rumble(i, &mut self.source, 1) {
                continue;
            } else {
                slot.next_look = Some(now + EMPTY_TICK);
                EMPTY_TICK
            };
            wait = Some(wait.map_or(retry, |wait| wait.min(retry)));
        }
        wait
    }

    /// Lee lo que toca y dice cuánto esperar. `None`: hasta la próxima orden.
    pub fn tick(&mut self, now: Instant, emit: &mut dyn FnMut(PadEvent)) -> Option<Duration> {
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if std::mem::take(&mut slot.stopped) {
                emit(PadEvent::Rumble { slot: i, status: RumbleStatus::Stopped });
            }
        }
        if !self.active {
            return self.stop_pending(now, emit);
        }
        self.source.refresh();
        while let Some(notice) = self.source.take_notice() {
            emit(PadEvent::Notice(notice));
        }
        let mut wait = EMPTY_TICK;
        for (i, slot) in self.slots.iter_mut().enumerate() {
            // Cambió de mando entre dos lecturas, o pudo cambiar, sin que se viera irse al de antes.
            if slot.state.is_some()
                && let Some(doubt) = doubt(&mut self.source, i)
            {
                if slot.rumble_until.is_some() {
                    emit(PadEvent::Rumble { slot: i, status: RumbleStatus::NotConnected });
                }
                *slot = Slot { rumble_until: slot.rumble_until, ..Default::default() };
                emit(PadEvent::Gone { slot: i });
                emit(doubt);
            }
            let Some(before) = slot.state else {
                if let Some(next) = slot.next_look.filter(|next| *next > now) {
                    wait = wait.min(next - now);
                    continue;
                }
                match self.source.read(i) {
                    Some(state) => {
                        // Pudo desconectarse vibrando: si no obedece, la parada sigue pendiente.
                        // También si vibraba en otro hueco: eso solo lo sabe la fuente.
                        if self.source.rumble(i, 0) {
                            slot.rumble_until = None;
                        } else {
                            slot.rumble_until.get_or_insert(now);
                        }
                        *slot = Slot {
                            state: Some(state),
                            rumble_until: slot.rumble_until,
                            ..Default::default()
                        };
                        slot.nav = NavRepeat::starting_at(&state);
                        if let Some(doubt) = doubt(&mut self.source, i) {
                            emit(doubt);
                        }
                        let model = self.source.model(i);
                        emit(PadEvent::Seen { slot: i, model, state });
                        wait = wait.min(CONNECTED_TICK);
                    }
                    None => {
                        slot.stop_rumble(i, &mut self.source, 1);
                        slot.next_look = Some(now + EMPTY_TICK);
                    }
                }
                continue;
            };
            let Some(state) = self.source.read(i) else {
                if slot.rumble_until.is_some() {
                    slot.stop_rumble(i, &mut self.source, 1);
                    emit(PadEvent::Rumble { slot: i, status: RumbleStatus::NotConnected });
                }
                *slot = Slot {
                    next_look: Some(now + EMPTY_TICK),
                    rumble_until: slot.rumble_until,
                    ..Default::default()
                };
                emit(PadEvent::Gone { slot: i });
                continue;
            };
            wait = wait.min(CONNECTED_TICK);
            slot.state = Some(state);
            if std::mem::take(&mut slot.fresh) {
                slot.nav = NavRepeat::starting_at(&state);
                let model = self.source.model(i);
                emit(PadEvent::Seen { slot: i, model, state });
                continue;
            }
            if state != before {
                emit(PadEvent::State { slot: i, state });
            }
            if let Some(direction) = slot.nav.step(&state, now) {
                emit(PadEvent::Moved { slot: i, direction });
            }
            let buttons = state.buttons() & !before.buttons();
            if buttons != 0 {
                emit(PadEvent::Pressed { slot: i, buttons });
            }
            if slot.rumble_until.is_some_and(|until| now >= until) && self.source.rumble(i, 0) {
                slot.rumble_until = None;
                emit(PadEvent::Rumble { slot: i, status: RumbleStatus::Stopped });
            }
        }
        Some(wait)
    }
}

/// También corre si el hilo falla. Insiste un momento con el mando que no obedece o que se fue
/// vibrando: después ya nadie podría detenerlo.
impl<S: PadSource> Drop for PadPoller<S> {
    fn drop(&mut self) {
        let limit = Instant::now() + CLOSE_LIMIT;
        loop {
            let mut done = true;
            for (i, slot) in self.slots.iter_mut().enumerate() {
                done &= slot.stop_rumble(i, &mut self.source, 1);
            }
            if done || Instant::now() >= limit {
                return;
            }
            thread::sleep(CLOSE_RETRY);
        }
    }
}

enum PadCommand {
    /// El turno en que se lee, o `None` en pausa.
    Turn(Option<u64>),
    Rumble(usize),
}

/// El hilo que lee los mandos. Al soltarlo se detiene la vibración y el hilo termina.
#[derive(Debug)]
pub struct PadReader {
    tx: Option<Sender<PadCommand>>,
    thread: Option<JoinHandle<()>>,
}

impl PadReader {
    /// Empieza en pausa. `emit` se llama desde el hilo propio, con el turno en que se leyó cada
    /// cosa: lo que siga en camino al empezar otro turno se distingue de lo nuevo.
    pub fn start(
        source: impl PadSource + Send + 'static,
        emit: impl FnMut(u64, PadEvent) + Send + 'static,
    ) -> io::Result<Self> {
        Self::start_with(move || Some(source), emit)
    }

    /// Igual, con una fuente que nace, se usa y termina en el hilo propio. Si no hay ninguna,
    /// avisa y el hilo acaba.
    pub fn start_with<S: PadSource>(
        make: impl FnOnce() -> Option<S> + Send + 'static,
        mut emit: impl FnMut(u64, PadEvent) + Send + 'static,
    ) -> io::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("tessel-mandos".to_owned())
            .spawn(move || match make() {
                Some(source) => run(PadPoller::new(source), &rx, emit),
                None => emit(0, PadEvent::Notice(PadNotice::Unavailable)),
            })?;
        Ok(Self {
            tx: Some(tx),
            thread: Some(thread),
        })
    }

    fn send(&self, command: PadCommand) -> bool {
        self.tx.as_ref().is_some_and(|tx| tx.send(command).is_ok())
    }

    /// Lee desde ahora en este turno, o se detiene con `None`.
    pub fn set_turn(&self, turn: Option<u64>) {
        self.send(PadCommand::Turn(turn));
    }

    /// Pide una vibración corta. Falso si el hilo ya no existe.
    pub fn rumble(&self, slot: usize) -> bool {
        self.send(PadCommand::Rumble(slot))
    }
}

impl Drop for PadReader {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run<S: PadSource>(
    mut poller: PadPoller<S>,
    rx: &Receiver<PadCommand>,
    mut emit: impl FnMut(u64, PadEvent),
) {
    let mut turn = 0;
    loop {
        let command = match poller.tick(Instant::now(), &mut |event| emit(turn, event)) {
            Some(wait) => match rx.recv_timeout(wait) {
                Ok(command) => command,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match rx.recv() {
                Ok(command) => command,
                Err(_) => return,
            },
        };
        match command {
            PadCommand::Turn(next) => {
                poller.set_active(next.is_some());
                turn = next.unwrap_or(turn);
            }
            PadCommand::Rumble(slot) => {
                poller.rumble(slot, Instant::now(), &mut |event| emit(turn, event));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct World {
        pads: [Option<NormalizedPadState>; MAX_PADS],
        reads: [usize; MAX_PADS],
        /// Fuerza actual de cada motor.
        motors: [u16; MAX_PADS],
        /// Rechaza las próximas N órdenes de vibración.
        refuse: usize,
        /// Órdenes de vibración recibidas, aceptadas o no.
        orders: usize,
        /// Rechaza encender, pero no apagar.
        refuse_start: bool,
        panic_on_read: bool,
    }

    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<World>>);

    impl Fake {
        fn set(&self, slot: usize, pad: Option<NormalizedPadState>) {
            self.0.lock().unwrap().pads[slot] = pad;
        }
        fn motors(&self) -> [u16; MAX_PADS] {
            self.0.lock().unwrap_or_else(|e| e.into_inner()).motors
        }
        fn reads(&self) -> [usize; MAX_PADS] {
            self.0.lock().unwrap().reads
        }
        fn refuse(&self, orders: usize) {
            self.0.lock().unwrap().refuse = orders;
        }
        fn orders(&self) -> usize {
            self.0.lock().unwrap().orders
        }
    }

    impl PadSource for Fake {
        fn read(&mut self, slot: usize) -> Option<NormalizedPadState> {
            let mut world = self.0.lock().unwrap();
            world.reads[slot] += 1;
            if world.panic_on_read {
                drop(world);
                panic!("fallo simulado");
            }
            world.pads[slot]
        }
        fn model(&mut self, _: usize) -> PhysicalGamepadModel {
            PhysicalGamepadModel::XboxOneOrSeries
        }
        fn rumble(&mut self, slot: usize, strength: u16) -> bool {
            let mut world = self.0.lock().unwrap();
            world.orders += 1;
            if world.refuse > 0 {
                world.refuse -= 1;
                return false;
            }
            if world.pads[slot].is_none() {
                // Desconectado: el motor no obedece.
                return false;
            }
            if world.refuse_start && strength > 0 {
                return false;
            }
            world.motors[slot] = strength;
            true
        }
    }

    fn pad(buttons: u16) -> NormalizedPadState {
        NormalizedPadState::from_xinput(buttons, (0, 0), (0, 0), (0, 0))
    }
    fn stick(x: i16, y: i16) -> NormalizedPadState {
        NormalizedPadState::from_xinput(0, (0, 0), (x, y), (0, 0))
    }
    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    struct Bench {
        fake: Fake,
        poller: PadPoller<Fake>,
        start: Instant,
    }

    impl Bench {
        fn new() -> Self {
            let fake = Fake::default();
            let mut poller = PadPoller::new(fake.clone());
            poller.set_active(true);
            Self { fake, poller, start: Instant::now() }
        }
        fn at(&mut self, t: u64) -> Vec<PadEvent> {
            let mut events = Vec::new();
            self.poller.tick(self.start + ms(t), &mut |event| events.push(event));
            events
        }
        fn moves(&mut self, range: std::ops::Range<u64>) -> Vec<(u64, Direction)> {
            let mut found = Vec::new();
            for t in range.step_by(10) {
                for event in self.at(t) {
                    if let PadEvent::Moved { direction, .. } = event {
                        found.push((t, direction));
                    }
                }
            }
            found
        }
        fn rumble(&mut self, slot: usize, t: u64) -> Vec<PadEvent> {
            let mut events = Vec::new();
            self.poller.rumble(slot, self.start + ms(t), &mut |event| events.push(event));
            events
        }
        /// El mando 0 se fue vibrando en t=20 y todavía no ha vuelto.
        fn gone_while_rumbling() -> Self {
            let mut bench = Self::new();
            bench.fake.set(0, Some(pad(0)));
            bench.at(0);
            bench.rumble(0, 10);
            bench.fake.set(0, None);
            assert!(bench.at(20).contains(&PadEvent::Gone { slot: 0 }));
            assert!(bench.fake.motors()[0] > 0);
            bench
        }
    }

    #[test]
    fn xinput_bits_survive_the_round_trip() {
        for bit in (0..16).filter(|bit| ![10, 11].contains(bit)) {
            assert_eq!(pad(1 << bit).buttons(), 1 << bit);
        }
        let full = NormalizedPadState::from_xinput(0, (12, 255), (-32768, 32767), (5, -6));
        assert_eq!((full.left_trigger, full.right_trigger), (12, 255));
        assert_eq!((full.thumb_lx, full.thumb_ly, full.thumb_rx, full.thumb_ry), (-32768, 32767, 5, -6));
    }

    #[test]
    fn without_pads_each_slot_is_asked_once_per_second() {
        let mut bench = Bench::new();
        for t in (0..3000).step_by(10) {
            assert!(bench.at(t).is_empty());
        }
        assert_eq!(bench.fake.reads(), [3; MAX_PADS]);
        // Y el hilo duerme hasta entonces.
        let wait = bench.poller.tick(bench.start + ms(3000), &mut |_| {});
        assert_eq!(wait, Some(EMPTY_TICK));
        // Entrar y salir de la ventana no lo acelera.
        for _ in 0..20 {
            bench.poller.set_active(false);
            bench.poller.set_active(true);
            bench.at(3500);
        }
        assert_eq!(bench.fake.reads(), [4; MAX_PADS]);
    }

    #[test]
    fn a_connected_pad_does_not_speed_up_the_empty_slots() {
        let mut bench = Bench::new();
        bench.fake.set(1, Some(pad(0)));
        for t in (0..2000).step_by(10) {
            bench.at(t);
        }
        let mut expected = [2; MAX_PADS];
        expected[1] = 200;
        assert_eq!(bench.fake.reads(), expected);
    }

    #[test]
    fn without_focus_nothing_is_read_and_held_buttons_do_not_count_on_return() {
        let mut bench = Bench::new();
        bench.fake.set(0, Some(pad(0)));
        bench.at(0);
        let before = bench.fake.reads();
        bench.poller.set_active(false);
        bench.fake.set(0, Some(pad(SOUTH | DPAD_DOWN)));
        let wait = bench.poller.tick(bench.start + ms(5000), &mut |_| panic!("sin foco"));
        assert_eq!(wait, None);
        assert_eq!(bench.fake.reads(), before);

        bench.poller.set_active(true);
        assert!(matches!(bench.at(5010)[..], [PadEvent::Seen { slot: 0, .. }]));
        assert!(bench.moves(5020..7000).is_empty());
        // Al soltar y volver a pulsar, sí.
        bench.fake.set(0, Some(pad(0)));
        bench.at(7000);
        bench.fake.set(0, Some(pad(SOUTH | DPAD_DOWN)));
        let events = bench.at(7010);
        assert!(events.contains(&PadEvent::Pressed { slot: 0, buttons: SOUTH | DPAD_DOWN }));
        assert!(events.contains(&PadEvent::Moved { slot: 0, direction: Direction::Down }));
    }

    #[test]
    fn a_pad_that_leaves_comes_back_to_the_same_slot() {
        let mut bench = Bench::new();
        bench.fake.set(2, Some(pad(0)));
        assert!(matches!(bench.at(0)[..], [PadEvent::Seen { slot: 2, .. }]));
        bench.fake.set(2, None);
        assert_eq!(bench.at(10), [PadEvent::Gone { slot: 2 }]);
        bench.fake.set(2, Some(pad(SOUTH)));
        assert!(bench.at(500).is_empty());
        assert!(matches!(bench.at(1010)[..], [PadEvent::Seen { slot: 2, .. }]));
    }

    #[test]
    fn two_pads_press_at_the_same_time() {
        let mut bench = Bench::new();
        bench.fake.set(0, Some(pad(0)));
        bench.fake.set(3, Some(pad(0)));
        bench.at(0);
        bench.fake.set(0, Some(pad(SOUTH)));
        bench.fake.set(3, Some(pad(EAST)));
        let pressed: Vec<_> = bench
            .at(10)
            .into_iter()
            .filter(|event| matches!(event, PadEvent::Pressed { .. }))
            .collect();
        assert_eq!(
            pressed,
            [
                PadEvent::Pressed { slot: 0, buttons: SOUTH },
                PadEvent::Pressed { slot: 3, buttons: EAST }
            ]
        );
        assert!(bench.at(20).is_empty());
    }

    #[test]
    fn a_held_direction_waits_and_then_repeats() {
        let mut bench = Bench::new();
        bench.fake.set(0, Some(pad(0)));
        bench.at(0);
        bench.fake.set(0, Some(pad(DPAD_RIGHT)));
        let right = Direction::Right;
        assert_eq!(bench.moves(10..700), [(10, right), (410, right), (540, right), (670, right)]);
        // Cambiar de dirección es inmediato y vuelve a esperar.
        bench.fake.set(0, Some(pad(DPAD_UP)));
        assert_eq!(bench.moves(700..1100), [(700, Direction::Up)]);
        bench.fake.set(0, Some(pad(0)));
        assert!(bench.moves(1100..2000).is_empty());
    }

    #[test]
    fn the_stick_ignores_drift_and_does_not_flicker_at_the_edge() {
        let mut bench = Bench::new();
        bench.fake.set(0, Some(stick(0, 0)));
        bench.at(0);
        bench.fake.set(0, Some(stick(9_000, -17_000)));
        assert!(bench.moves(10..1000).is_empty());
        bench.fake.set(0, Some(stick(0, -19_000)));
        assert_eq!(bench.moves(1000..1010), [(1000, Direction::Down)]);
        // Baja un poco y vuelve: sigue siendo el mismo gesto.
        for (t, y) in [(1010, -15_000), (1020, -19_000), (1030, -15_000)] {
            bench.fake.set(0, Some(stick(0, y)));
            assert!(bench.moves(t..t + 10).is_empty());
        }
        bench.fake.set(0, Some(stick(0, -5_000)));
        assert!(bench.moves(1040..1050).is_empty());
        bench.fake.set(0, Some(stick(i16::MIN, 0)));
        assert_eq!(bench.moves(1050..1060), [(1050, Direction::Left)]);
    }

    #[test]
    fn releasing_the_cross_does_not_wake_a_half_tilted_stick() {
        let half = |buttons| NormalizedPadState::from_xinput(buttons, (0, 0), (0, 15_000), (0, 0));
        let mut bench = Bench::new();
        bench.fake.set(0, Some(half(0)));
        bench.at(0);
        bench.fake.set(0, Some(half(DPAD_RIGHT)));
        assert_eq!(bench.moves(10..20), [(10, Direction::Right)]);
        bench.fake.set(0, Some(half(0)));
        assert!(bench.moves(20..1000).is_empty());
        // Igual si la cruceta ya venía pulsada al volver de una pausa.
        bench.fake.set(0, Some(half(DPAD_RIGHT)));
        bench.poller.set_active(false);
        bench.poller.set_active(true);
        bench.at(1000);
        bench.fake.set(0, Some(half(0)));
        assert!(bench.moves(1010..2000).is_empty());

        // La que sí pasó del límite sigue contando al soltar la cruceta, aunque haya bajado.
        bench.fake.set(0, Some(stick(0, 19_000)));
        assert_eq!(bench.moves(2000..2010), [(2000, Direction::Up)]);
        bench.fake.set(0, Some(half(DPAD_RIGHT)));
        assert_eq!(bench.moves(2010..2020), [(2010, Direction::Right)]);
        bench.fake.set(0, Some(half(0)));
        assert_eq!(bench.moves(2020..2030), [(2020, Direction::Up)]);
    }

    #[test]
    fn sticks_rest_inside_the_dead_zone_and_never_pass_the_edge() {
        assert_eq!(stick_position(3_000, -4_000), (0., 0.));
        assert_eq!(stick_position(32_767, 0), (1., 0.));
        for (x, y) in [(i16::MIN, i16::MIN), (i16::MAX, i16::MIN), (0, i16::MIN), (20_000, 9_000)] {
            let (px, py) = stick_position(x, y);
            assert!(px.hypot(py) <= 1.0001, "{x} {y}");
            assert!(px * f32::from(x) >= 0. && py * f32::from(y) >= 0.);
        }
    }

    #[test]
    fn rumble_is_short_and_retries_until_it_stops() {
        let mut bench = Bench::new();
        bench.fake.set(1, Some(pad(0)));
        bench.at(0);
        assert_eq!(
            bench.rumble(1, 10),
            [PadEvent::Rumble { slot: 1, status: RumbleStatus::Started }]
        );
        assert!(bench.fake.motors()[1] > 0);
        assert!(bench.at(300).is_empty() && bench.fake.motors()[1] > 0);
        bench.fake.0.lock().unwrap().refuse = 2;
        assert!(bench.at(310).is_empty() && bench.at(320).is_empty());
        assert!(bench.fake.motors()[1] > 0);
        assert_eq!(
            bench.at(330),
            [PadEvent::Rumble { slot: 1, status: RumbleStatus::Stopped }]
        );
        assert_eq!(bench.fake.motors(), [0; MAX_PADS]);
    }

    #[test]
    fn rumble_stops_without_focus_on_reconnect_and_on_close() {
        let mut bench = Bench::new();
        bench.fake.set(0, Some(pad(0)));
        bench.at(0);
        bench.rumble(0, 10);
        bench.poller.set_active(false);
        assert_eq!(bench.fake.motors(), [0; MAX_PADS]);

        bench.poller.set_active(true);
        bench.at(20);
        bench.rumble(0, 30);
        // Se va vibrando: al volver se apaga antes que nada.
        bench.fake.set(0, None);
        assert!(bench.at(40).contains(&PadEvent::Rumble { slot: 0, status: RumbleStatus::NotConnected }));
        assert!(bench.fake.motors()[0] > 0);
        bench.fake.set(0, Some(pad(0)));
        bench.at(1100);
        assert_eq!(bench.fake.motors(), [0; MAX_PADS]);

        bench.rumble(0, 1110);
        assert!(bench.fake.motors()[0] > 0);
        drop(bench.poller);
        assert_eq!(bench.fake.motors(), [0; MAX_PADS]);
    }

    #[test]
    fn a_stop_during_a_pause_is_told_once() {
        // Obedece al pausar, o hasta después de varios intentos.
        for refused in [0, STOP_ATTEMPTS + 1] {
            let mut bench = Bench::new();
            bench.fake.set(1, Some(pad(0)));
            bench.at(0);
            bench.rumble(1, 10);
            bench.fake.refuse(refused);
            bench.poller.set_active(false);
            assert_eq!(
                bench.at(20),
                [PadEvent::Rumble { slot: 1, status: RumbleStatus::Stopped }],
                "{refused}"
            );
            assert_eq!(bench.fake.motors(), [0; MAX_PADS]);
            assert!(bench.at(30).is_empty());
        }
        // Una pausa sin vibración no dice nada, y una muy corta no se lo calla.
        let mut bench = Bench::new();
        bench.fake.set(1, Some(pad(0)));
        bench.at(0);
        bench.poller.set_active(false);
        assert!(bench.at(10).is_empty());
        bench.poller.set_active(true);
        bench.at(20);
        bench.rumble(1, 30);
        bench.poller.set_active(false);
        bench.poller.set_active(true);
        assert!(matches!(
            bench.at(40)[..],
            [
                PadEvent::Rumble { slot: 1, status: RumbleStatus::Stopped },
                PadEvent::Seen { slot: 1, .. }
            ]
        ));
    }

    #[test]
    fn a_failed_stop_on_reconnect_is_retried_until_it_works() {
        let mut bench = Bench::gone_while_rumbling();
        // Sigue pendiente aunque tarde varias consultas en volver.
        for t in (30..3000).step_by(10) {
            assert!(bench.at(t).is_empty());
        }
        bench.fake.set(0, Some(pad(0)));
        bench.fake.refuse(3);
        assert!(matches!(bench.at(3020)[..], [PadEvent::Seen { slot: 0, .. }]));
        assert!(bench.at(3030).is_empty() && bench.at(3040).is_empty());
        assert!(bench.fake.motors()[0] > 0);
        assert_eq!(
            bench.at(3050),
            [PadEvent::Rumble { slot: 0, status: RumbleStatus::Stopped }]
        );
        assert_eq!(bench.fake.motors(), [0; MAX_PADS]);
        // Ya detenido, no se insiste.
        let orders = bench.fake.orders();
        assert!(bench.at(3060).is_empty());
        assert_eq!(bench.fake.orders(), orders);
    }

    #[test]
    fn a_failed_stop_is_retried_even_in_a_slot_that_never_rumbled() {
        // El mando vibraba en otro hueco y vuelve en el 2.
        let mut bench = Bench::new();
        bench.fake.set(2, Some(pad(0)));
        bench.fake.0.lock().unwrap().motors[2] = 900;
        bench.fake.refuse(2);
        // Los otros huecos no gastan rechazos: están vacíos y no se les pide nada.
        bench.at(0);
        bench.at(10);
        assert_eq!(bench.fake.motors()[2], 900);
        let stopped = PadEvent::Rumble {
            slot: 2,
            status: RumbleStatus::Stopped,
        };
        assert!(bench.at(20).contains(&stopped));
        assert_eq!(bench.fake.motors()[2], 0);
        let orders = bench.fake.orders();
        bench.at(30);
        assert_eq!(bench.fake.orders(), orders);
    }

    #[test]
    fn a_pending_stop_survives_leaving_again() {
        let mut bench = Bench::gone_while_rumbling();
        bench.fake.set(0, Some(pad(0)));
        bench.fake.refuse(1);
        bench.at(1020);
        bench.fake.set(0, None);
        bench.at(1030);
        assert!(bench.fake.motors()[0] > 0);
        bench.fake.set(0, Some(pad(0)));
        bench.at(2030);
        assert_eq!(bench.fake.motors(), [0; MAX_PADS]);
    }

    #[test]
    fn a_pad_that_returns_without_focus_is_stopped_and_barely_asked() {
        let mut bench = Bench::gone_while_rumbling();
        let (reads, orders) = (bench.fake.reads(), bench.fake.orders());
        let mut t = 30;
        while t < 5000 {
            bench.poller.set_active(false);
            let wait = bench.poller.tick(bench.start + ms(t), &mut |_| panic!("sin foco"));
            t += wait.expect("la parada sigue pendiente").as_millis() as u64;
        }
        assert_eq!(bench.fake.orders() - orders, 4);
        bench.fake.set(0, Some(pad(0)));
        let wait = bench.poller.tick(bench.start + ms(t), &mut |_| panic!("sin foco"));
        assert_eq!(wait, None);
        assert_eq!(bench.fake.motors(), [0; MAX_PADS]);
        assert_eq!(bench.fake.reads(), reads);
    }

    #[test]
    fn a_failed_stop_on_reconnect_is_finished_without_focus_or_on_close() {
        for close in [false, true] {
            let mut bench = Bench::gone_while_rumbling();
            bench.fake.set(0, Some(pad(0)));
            bench.fake.refuse(1);
            bench.at(1020);
            assert!(bench.fake.motors()[0] > 0);
            if close {
                drop(bench.poller);
            } else {
                bench.poller.set_active(false);
            }
            assert_eq!(bench.fake.motors(), [0; MAX_PADS], "cerrar: {close}");
        }
    }

    #[test]
    fn closing_stops_a_pad_that_returned_and_was_not_read_yet() {
        let bench = Bench::gone_while_rumbling();
        bench.fake.set(0, Some(pad(0)));
        drop(bench.poller);
        assert_eq!(bench.fake.motors(), [0; MAX_PADS]);
    }

    #[test]
    fn closing_insists_but_not_forever() {
        for (refused, stops) in [(STOP_ATTEMPTS * 3, true), (usize::MAX, false)] {
            let mut bench = Bench::new();
            bench.fake.set(0, Some(pad(0)));
            bench.at(0);
            bench.rumble(0, 10);
            bench.fake.refuse(refused);
            let start = Instant::now();
            drop(bench.poller);
            assert!(start.elapsed() < CLOSE_LIMIT * 6, "{:?}", start.elapsed());
            assert_eq!(bench.fake.motors()[0] == 0, stops);
        }
    }

    #[test]
    fn rumble_that_cannot_start_says_why() {
        let mut bench = Bench::new();
        for slot in [0, 3, MAX_PADS, usize::MAX] {
            assert_eq!(
                bench.rumble(slot, 0),
                [PadEvent::Rumble { slot, status: RumbleStatus::NotConnected }]
            );
        }
        bench.fake.set(0, Some(pad(0)));
        bench.at(10);
        bench.fake.0.lock().unwrap().refuse_start = true;
        assert_eq!(
            bench.rumble(0, 20),
            [PadEvent::Rumble { slot: 0, status: RumbleStatus::Failed }]
        );
        assert_eq!(bench.fake.motors(), [0; MAX_PADS]);
    }

    #[test]
    fn a_pad_without_motors_says_so() {
        /// Un mando que no vibra, en un hueco que dejó otro.
        struct Still(bool, Option<PadNotice>);
        impl PadSource for Still {
            fn take_notice(&mut self) -> Option<PadNotice> {
                self.1.take()
            }
            fn read(&mut self, slot: usize) -> Option<NormalizedPadState> {
                (slot == 7).then(|| pad(0))
            }
            fn model(&mut self, _: usize) -> PhysicalGamepadModel {
                PhysicalGamepadModel::GenericSdlHid
            }
            fn rumble(&mut self, _: usize, strength: u16) -> bool {
                strength == 0
            }
            fn can_rumble(&self, _: usize) -> bool {
                false
            }
            fn take_stranger(&mut self, _: usize) -> bool {
                std::mem::take(&mut self.0)
            }
        }
        let source: Box<dyn PadSource> = Box::new(Still(true, Some(PadNotice::Twins)));
        let mut poller = PadPoller::new(source);
        poller.set_active(true);
        let (now, mut events) = (Instant::now(), Vec::new());
        poller.tick(now, &mut |event| events.push(event));
        poller.rumble(7, now, &mut |event| events.push(event));
        poller.tick(now + CONNECTED_TICK, &mut |event| events.push(event));
        assert!(matches!(
            events[..],
            [
                PadEvent::Notice(PadNotice::Twins),
                PadEvent::Stranger { slot: 7 },
                PadEvent::Seen { slot: 7, .. },
                PadEvent::Rumble { slot: 7, status: RumbleStatus::Unsupported },
            ]
        ));
    }

    #[test]
    fn a_swap_between_two_reads_is_noticed() {
        struct Swapped(Fake, bool);
        impl PadSource for Swapped {
            fn read(&mut self, slot: usize) -> Option<NormalizedPadState> {
                self.0.read(slot)
            }
            fn model(&mut self, slot: usize) -> PhysicalGamepadModel {
                self.0.model(slot)
            }
            fn rumble(&mut self, slot: usize, strength: u16) -> bool {
                self.0.rumble(slot, strength)
            }
            fn take_stranger(&mut self, slot: usize) -> bool {
                slot == 0 && std::mem::take(&mut self.1)
            }
        }
        let fake = Fake::default();
        fake.set(0, Some(pad(0)));
        let mut poller = PadPoller::new(Swapped(fake.clone(), false));
        poller.set_active(true);
        let now = Instant::now();
        poller.tick(now, &mut |_| {});
        poller.rumble(0, now, &mut |_| {});
        poller.source.1 = true;
        fake.set(0, Some(pad(SOUTH)));
        let mut events = Vec::new();
        poller.tick(now + CONNECTED_TICK, &mut |event| events.push(event));
        // Lo que el nuevo trae pulsado no cuenta, y no se queda vibrando.
        assert_eq!(
            events,
            [
                PadEvent::Rumble { slot: 0, status: RumbleStatus::NotConnected },
                PadEvent::Gone { slot: 0 },
                PadEvent::Stranger { slot: 0 },
                PadEvent::Seen {
                    slot: 0,
                    model: PhysicalGamepadModel::XboxOneOrSeries,
                    state: pad(SOUTH),
                },
            ]
        );
        assert_eq!(fake.motors()[0], 0);
    }

    /// Una fuente que duda de los mandos que se le digan.
    #[derive(Default)]
    struct Unsure {
        fake: Fake,
        lookalike: [bool; MAX_PADS],
        stranger: [bool; MAX_PADS],
    }

    impl PadSource for Unsure {
        fn read(&mut self, slot: usize) -> Option<NormalizedPadState> {
            self.fake.read(slot)
        }
        fn model(&mut self, slot: usize) -> PhysicalGamepadModel {
            self.fake.model(slot)
        }
        fn rumble(&mut self, slot: usize, strength: u16) -> bool {
            self.fake.rumble(slot, strength)
        }
        fn take_stranger(&mut self, slot: usize) -> bool {
            std::mem::take(&mut self.stranger[slot])
        }
        fn take_lookalike(&mut self, slot: usize) -> bool {
            std::mem::take(&mut self.lookalike[slot])
        }
    }

    #[test]
    fn a_stranger_is_never_announced_as_a_lookalike() {
        let mut source = Unsure::default();
        source.fake.set(0, Some(pad(0)));
        (source.stranger[0], source.lookalike[0]) = (true, true);
        let mut poller = PadPoller::new(source);
        poller.active = true;
        let mut events = Vec::new();
        for i in 0..2 {
            poller.tick(Instant::now() + CONNECTED_TICK * i, &mut |event| events.push(event));
        }
        assert!(matches!(
            events[..],
            [PadEvent::Stranger { slot: 0 }, PadEvent::Seen { slot: 0, .. }]
        ));
    }

    #[test]
    fn without_a_source_the_thread_says_so_and_ends() {
        let (tx, rx) = mpsc::channel();
        let reader = PadReader::start_with(|| None::<Fake>, move |_, event| {
            let _ = tx.send(event);
        })
        .unwrap();
        let next = || rx.recv_timeout(Duration::from_secs(5));
        assert_eq!(next(), Ok(PadEvent::Notice(PadNotice::Unavailable)));
        assert_eq!(next(), Err(RecvTimeoutError::Disconnected));
        assert!(!reader.rumble(0));
    }

    #[test]
    fn a_crash_while_rumbling_stops_the_motors() {
        let fake = Fake::default();
        fake.set(0, Some(pad(0)));
        let (tx, rx) = mpsc::channel();
        let reader = PadReader::start(fake.clone(), move |_, event| {
            let _ = tx.send(event);
        })
        .unwrap();
        reader.set_turn(Some(1));
        let next = || rx.recv_timeout(Duration::from_secs(5));
        assert!(matches!(next(), Ok(PadEvent::Seen { slot: 0, .. })));
        assert!(reader.rumble(0));
        assert_eq!(next(), Ok(PadEvent::Rumble { slot: 0, status: RumbleStatus::Started }));
        fake.0.lock().unwrap().panic_on_read = true;
        // El hilo termina y cierra el canal.
        while next().is_ok() {}
        drop(reader);
        assert_eq!(fake.motors(), [0; MAX_PADS]);
    }

    #[test]
    fn everything_says_the_turn_it_was_read_in() {
        let fake = Fake::default();
        fake.set(0, Some(pad(0)));
        let (tx, rx) = mpsc::channel();
        let reader = PadReader::start(fake.clone(), move |turn, event| {
            let _ = tx.send((turn, event));
        })
        .unwrap();
        let next = || rx.recv_timeout(Duration::from_secs(5));
        reader.set_turn(Some(4));
        assert!(matches!(next(), Ok((4, PadEvent::Seen { .. }))));
        fake.set(0, Some(pad(SOUTH)));
        assert!(matches!(next(), Ok((4, PadEvent::State { .. }))));
        assert!(matches!(next(), Ok((4, PadEvent::Pressed { .. }))));
        reader.set_turn(None);
        reader.set_turn(Some(5));
        assert!(matches!(next(), Ok((5, PadEvent::Seen { .. }))));
    }

    #[test]
    fn the_thread_reads_only_when_asked_and_ends_on_drop() {
        let fake = Fake::default();
        fake.set(0, Some(pad(0)));
        let (tx, rx) = mpsc::channel();
        let reader = PadReader::start(fake.clone(), move |_, event| {
            let _ = tx.send(event);
        })
        .unwrap();
        assert!(rx.recv_timeout(ms(60)).is_err());
        assert_eq!(fake.reads(), [0; MAX_PADS]);
        reader.set_turn(Some(1));
        assert!(matches!(rx.recv_timeout(Duration::from_secs(5)), Ok(PadEvent::Seen { .. })));
        reader.rumble(0);
        drop(reader);
        assert_eq!(fake.motors(), [0; MAX_PADS]);
        while rx.try_recv().is_ok() {}
        assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }
}
