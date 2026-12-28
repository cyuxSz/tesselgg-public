//! Ver la partida de quien invita: imagen y sonido hacia los invitados, y sus mandos de vuelta.
//!
//! Va por otra conexión con la sala, igual de cifrada, para que un cuadro grande no retrase los avisos.
//! A quien se atrasa se le saltan cuadros hasta uno que se vea solo: así no acumula retraso ni frena a los
//! demás.

use std::{
    collections::VecDeque,
    sync::{
        atomic::AtomicBool,
        mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender},
    },
};

use tessel_win32_ffi::xinput::XInputPad;

use super::*;

const VIDEO: u8 = 1;
const SOUND: u8 = 2;
const ALIVE: u8 = 3;
const PAD: u8 = 4;
const SEEN: u8 = 5;
const KEY: u8 = 6;

const MAX_MEDIA: usize = 4 << 20;
/// Lo que un invitado manda es siempre pequeño.
const MAX_BACK: usize = 32;
/// Lo que un cuadro puede tardar en verse, además de la ida y vuelta de esa red. Con más, se atrasa. Una pausa
/// corta cabe: saltarse cuadros por ella costaría más que esperarla.
const LATE: Duration = Duration::from_millis(250);
/// Con menos que esto ya está al día.
const CAUGHT_UP: Duration = Duration::from_millis(50);
/// La ida y vuelta, hasta que llega la primera respuesta.
const UNKNOWN_TRIP: Duration = Duration::from_millis(500);
/// Cada cuánto se olvida la ida y vuelta más corta: la red puede cambiar a media partida.
const TRIP_WINDOW: Duration = Duration::from_secs(10);
/// Cuadros enviados que el invitado aún no enseña, por mucho que tarde su red.
const MAX_FLYING: usize = 48;
/// Cuadros y sonidos por escribir a cada invitado.
const QUEUE: usize = 128;
const VIDEO_HEAD: usize = 14;
/// Sin nada que enviar, avisa de que sigue ahí.
const STILL_HERE: Duration = Duration::from_secs(1);

/// Un cuadro comprimido.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Video {
    pub time_us: u64,
    pub width: u16,
    pub height: u16,
    /// Se ve sin los anteriores.
    pub key: bool,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Video(Video),
    Sound(Vec<u8>),
}

fn pack(video: &Video) -> Vec<u8> {
    let mut out = Vec::with_capacity(VIDEO_HEAD + video.data.len());
    out.push(VIDEO);
    out.extend(video.time_us.to_be_bytes());
    out.extend(video.width.to_be_bytes());
    out.extend(video.height.to_be_bytes());
    out.push(video.key.into());
    out.extend(&video.data);
    out
}

fn unpack(mut raw: Vec<u8>) -> Option<Video> {
    if raw.len() < VIDEO_HEAD {
        return None;
    }
    let data = raw.split_off(VIDEO_HEAD);
    Some(Video {
        time_us: u64::from_be_bytes(raw[1..9].try_into().ok()?),
        width: u16::from_be_bytes([raw[9], raw[10]]),
        height: u16::from_be_bytes([raw[11], raw[12]]),
        key: raw[13] != 0,
        data,
    })
}

fn pack_pad(pad: &XInputPad) -> [u8; 13] {
    let mut out = [PAD; 13];
    out[1..3].copy_from_slice(&pad.buttons.to_be_bytes());
    (out[3], out[4]) = pad.triggers;
    for (to, axis) in out[5..].chunks_exact_mut(2).zip([pad.left.0, pad.left.1, pad.right.0, pad.right.1]) {
        to.copy_from_slice(&axis.to_be_bytes());
    }
    out
}

fn unpack_pad(raw: &[u8]) -> Option<XInputPad> {
    let raw: &[u8; 13] = raw.try_into().ok()?;
    let axis = |at: usize| i16::from_be_bytes([raw[at], raw[at + 1]]);
    Some(XInputPad {
        buttons: u16::from_be_bytes([raw[1], raw[2]]),
        triggers: (raw[3], raw[4]),
        left: (axis(5), axis(7)),
        right: (axis(9), axis(11)),
    })
}

// ---- Quien invita

/// El mando de cada lugar, en orden. `None`: esa persona dejó de mirar.
pub type Inputs = Receiver<(u8, Option<XInputPad>)>;

#[derive(Default)]
pub(super) struct Hub(Mutex<State>);

#[derive(Default)]
struct State {
    /// Hay partida mientras exista.
    inputs: Option<Sender<(u8, Option<XInputPad>)>>,
    viewers: BTreeMap<u8, Viewer>,
    entered: usize,
    /// Alguien necesita un cuadro que se vea solo.
    key: bool,
    /// Las veces que alguien dejó de ir al día desde que se preguntó.
    late: u32,
}

/// Los cuadros enviados que el invitado aún no enseña. Se mide el tiempo y no cuántos son: con una red lejana
/// siempre hay varios en camino, aunque vaya al día.
#[derive(Default)]
struct Flight {
    sent: VecDeque<Instant>,
    /// La ida y vuelta más corta: lo que tarda la red cuando nada se acumula.
    trip: Option<Duration>,
    /// La más corta de las últimas respuestas y desde cuándo se junta.
    recent: Option<(Instant, Duration)>,
}

impl Flight {
    fn seen(&mut self, now: Instant) {
        if let Some(sent) = self.sent.pop_front() {
            let took = now.saturating_duration_since(sent);
            let (since, best) = self.recent.map_or((now, took), |(since, best)| (since, best.min(took)));
            if now.saturating_duration_since(since) >= TRIP_WINDOW {
                // Si en todo este rato ninguna fue más corta, así es la red ahora.
                (self.trip, self.recent) = (Some(best), None);
            } else {
                self.trip = Some(self.trip.map_or(took, |trip| trip.min(took)));
                self.recent = Some((since, best));
            }
        }
    }

    /// Si el más viejo espera más de `extra` sobre lo normal.
    fn over(&self, extra: Duration, now: Instant) -> bool {
        let limit = self.trip.unwrap_or(UNKNOWN_TRIP) + extra;
        self.sent.front().is_some_and(|sent| now.saturating_duration_since(*sent) > limit)
    }

    fn late(&self, now: Instant) -> bool {
        self.sent.len() >= MAX_FLYING || self.over(LATE, now)
    }

    fn caught_up(&self, now: Instant) -> bool {
        self.sent.len() < MAX_FLYING && !self.over(CAUGHT_UP, now)
    }
}

struct Viewer {
    id: usize,
    queue: SyncSender<Arc<[u8]>>,
    stream: TcpStream,
    flight: Arc<Mutex<Flight>>,
    /// Se le saltan cuadros hasta uno completo.
    behind: bool,
}

impl Drop for Viewer {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

impl Hub {
    pub(super) fn on(&self) -> bool {
        guard(&self.0).inputs.is_some()
    }

    fn send_pad(&self, seat: u8, id: usize, pad: XInputPad) -> bool {
        let state = guard(&self.0);
        state.viewers.get(&seat).is_some_and(|viewer| viewer.id == id)
            && state.inputs.as_ref().is_some_and(|inputs| inputs.send((seat, Some(pad))).is_ok())
    }

    pub(super) fn stop(&self) {
        let mut state = guard(&self.0);
        // Los números no se repiten: una conexión vieja que aún termina no debe sacar a una nueva.
        *state = State { entered: state.entered, ..State::default() };
    }

    pub(super) fn keep(&self, stays: impl Fn(u8) -> bool) {
        guard(&self.0).viewers.retain(|seat, _| stays(*seat));
    }
}

impl Shared {
    /// Atiende a quien mira hasta que se va.
    pub(super) fn watch(&self, seat: u8, pass: u64, mut reader: Reader, mut writer: Writer, waiting: Waiting<'_>) {
        let (queue, pending) = mpsc::sync_channel::<Arc<[u8]>>(QUEUE);
        let flight = Arc::<Mutex<Flight>>::default();
        let Ok(stream) = reader.stream.try_clone() else { return };
        let (id, inputs) = {
            let members = guard(&self.members);
            if members.get(&seat).is_none_or(|member| member.pass != pass) {
                return;
            }
            let mut state = guard(&self.hub.0);
            let Some(inputs) = state.inputs.clone() else { return };
            let id = state.entered;
            state.entered += 1;
            state.key = true;
            // Si ya miraba, esta conexión reemplaza a la anterior.
            state.viewers.insert(seat, Viewer { id, queue, stream, flight: flight.clone(), behind: true });
            (id, inputs)
        };
        drop(waiting);
        let sending = thread::Builder::new().name("tessel-imagen".into()).spawn(move || {
            loop {
                let sent = match pending.recv_timeout(STILL_HERE) {
                    Ok(data) => writer.send_bytes(&data),
                    Err(RecvTimeoutError::Timeout) => writer.send_bytes(&[ALIVE]),
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                if sent.is_err() {
                    break;
                }
            }
            let _ = writer.stream.shutdown(Shutdown::Both);
        });
        while sending.is_ok()
            && let Some(raw) = reader.receive_bytes(SILENCE, MAX_BACK)
        {
            match raw.first() {
                Some(&PAD) => {
                    let Some(pad) = unpack_pad(&raw) else { break };
                    if !self.hub.send_pad(seat, id, pad) {
                        break;
                    }
                }
                Some(&SEEN) => guard(&flight).seen(Instant::now()),
                Some(&KEY) => {
                    let mut state = guard(&self.hub.0);
                    if let Some(viewer) = state.viewers.get_mut(&seat).filter(|viewer| viewer.id == id) {
                        viewer.behind = true;
                    }
                }
                Some(&ALIVE) => {}
                _ => break,
            }
        }
        let mut state = guard(&self.hub.0);
        // Si volvió a entrar, el mando ya es de la conexión nueva.
        if state.viewers.get(&seat).is_none_or(|viewer| viewer.id == id) {
            state.viewers.remove(&seat);
            let _ = inputs.send((seat, None));
        }
    }
}

/// Una partida que los invitados pueden ver. Al soltarla se deja de compartir y la sala sigue.
pub struct Sharing(Arc<Shared>);

impl Room {
    /// `None` si ya se está compartiendo otra.
    pub fn share(&self) -> Option<(Sharing, Inputs)> {
        let (tx, inputs) = mpsc::channel();
        let mut members = guard(&self.shared.members);
        {
            let mut state = guard(&self.shared.hub.0);
            if state.inputs.is_some() {
                return None;
            }
            state.inputs = Some(tx);
        }
        members.values_mut().for_each(|member| _ = member.writer.send(&Message::Sharing(true)));
        Some((Sharing(self.shared.clone()), inputs))
    }
}

impl Sharing {
    /// Los lugares que están mirando.
    pub fn viewers(&self) -> Vec<u8> {
        guard(&self.0.hub.0).viewers.keys().copied().collect()
    }

    /// Falso si la sala se cerró.
    pub fn on(&self) -> bool {
        self.0.hub.on()
    }

    /// Si el próximo cuadro tiene que verse solo. Preguntarlo lo da por atendido.
    pub fn key_wanted(&self) -> bool {
        let mut state = guard(&self.0.hub.0);
        let now = Instant::now();
        let ready = |viewer: &Viewer| viewer.behind && guard(&viewer.flight).caught_up(now);
        std::mem::take(&mut state.key) || state.viewers.values().any(ready)
    }

    /// Cuántas veces alguien se atrasó desde la última pregunta: su conexión, o su equipo, no puede con tanto.
    pub fn take_late(&self) -> u32 {
        std::mem::take(&mut guard(&self.0.hub.0).late)
    }

    /// Si a alguien se le siguen saltando cuadros.
    pub fn behind(&self) -> bool {
        guard(&self.0.hub.0).viewers.values().any(|viewer| viewer.behind)
    }

    /// No espera a nadie.
    pub fn video(&self, video: &Video) {
        let packed: Arc<[u8]> = pack(video).into();
        let now = Instant::now();
        let mut state = guard(&self.0.hub.0);
        let State { viewers, late, .. } = &mut *state;
        for viewer in viewers.values_mut() {
            if viewer.behind && !video.key {
                continue;
            }
            // Sujeto hasta anotar el envío: la respuesta puede llegar enseguida.
            let mut flight = guard(&viewer.flight);
            viewer.behind =
                flight.late(now) || packed.len() > MAX_MEDIA || viewer.queue.try_send(packed.clone()).is_err();
            if viewer.behind {
                *late += 1;
            } else {
                flight.sent.push_back(now);
            }
        }
    }

    /// Muestras de 16 bits, dos canales, 48 000 por segundo. No espera a nadie.
    pub fn sound(&self, data: &[u8]) {
        let packed: Arc<[u8]> = [&[SOUND], data].concat().into();
        for viewer in guard(&self.0.hub.0).viewers.values() {
            let _ = viewer.queue.try_send(packed.clone());
        }
    }
}

impl Drop for Sharing {
    fn drop(&mut self) {
        let mut members = guard(&self.0.members);
        self.0.hub.stop();
        members.values_mut().for_each(|member| _ = member.writer.send(&Message::Sharing(false)));
    }
}

// ---- Quien mira

/// La partida de quien invita. Al soltarla se deja de ver y se sigue en la sala.
pub struct Watching {
    reader: Reader,
    writer: Arc<Mutex<Writer>>,
    /// El último cuadro se entregó y todavía no se dice que se vio.
    shown: bool,
}

/// Envía el mando propio. Vale en cualquier hilo.
#[derive(Clone)]
pub struct PadSender(Arc<Mutex<Writer>>, Arc<AtomicBool>);

impl PadSender {
    /// Falso si ya no se está mirando.
    pub fn send(&self, pad: &XInputPad) -> bool {
        let sent = guard(&self.0).send_bytes(&pack_pad(pad)).is_ok();
        if !sent {
            self.1.store(true, Ordering::SeqCst);
        }
        sent && !self.1.load(Ordering::SeqCst)
    }
}

impl PadSender {
    /// Termina lo que se está viendo, aunque alguien espere lo siguiente.
    pub fn close(&self) {
        let _ = guard(&self.0).stream.shutdown(Shutdown::Both);
    }
}

impl Guest {
    /// Si quien invita está compartiendo una partida.
    pub fn sharing(&self) -> bool {
        let seen = guard(&self.seen);
        seen.sharing && seen.end.is_none()
    }

    /// Espera a conectar: no se llama desde el hilo de la ventana.
    pub fn watch(&self) -> Result<Watching> {
        let stream = TcpStream::connect_timeout(&self.address.into(), HANDSHAKE).map_err(|_| RoomError::Unreachable)?;
        let (reader, mut writer) = channel(stream, &self.secret, false).ok_or(RoomError::Refused)?;
        writer.send(&Message::Media { version: VERSION, seat: self.seat, pass: self.pass })?;
        Ok(Watching { reader, writer: Arc::new(Mutex::new(writer)), shown: false })
    }
}

impl Watching {
    pub fn pads(&self) -> PadSender {
        PadSender(self.writer.clone(), Arc::default())
    }

    /// Pide un cuadro que se vea solo: lo recibido no se entiende.
    pub fn lost(&mut self) {
        let _ = guard(&self.writer).send_bytes(&[KEY]);
    }

    /// Espera lo siguiente. `None` cuando se acabó. Volver a llamar dice que el cuadro anterior ya se vio,
    /// y con eso quien invita sabe si este equipo se atrasa.
    pub fn next(&mut self) -> Option<Event> {
        if std::mem::take(&mut self.shown) {
            guard(&self.writer).send_bytes(&[SEEN]).ok()?;
        }
        loop {
            let mut raw = self.reader.receive_bytes(SILENCE, MAX_MEDIA)?;
            match raw.first()? {
                &VIDEO => {
                    self.shown = true;
                    return unpack(raw).map(Event::Video);
                }
                &SOUND => {
                    raw.remove(0);
                    return Some(Event::Sound(raw));
                }
                &ALIVE => guard(&self.writer).send_bytes(&[ALIVE]).ok()?,
                _ => return None,
            }
        }
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        let _ = self.reader.stream.shutdown(Shutdown::Both);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !done() {
            assert!(Instant::now() < end, "no pasó: {what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn video(number: u64, key: bool) -> Video {
        Video { time_us: number, width: 640, height: 360, key, data: vec![number as u8; 5000] }
    }

    #[test]
    fn picture_sound_and_pads_cross_the_room() {
        let room = Room::open(Ipv4Addr::LOCALHOST, "Ana", 4).unwrap();
        let guest = Guest::join(room.code(), "Beto").unwrap();
        assert!(!guest.sharing());
        let (sharing, inputs) = room.share().unwrap();
        assert!(room.share().is_none());
        until("Beto sabe que hay partida", || guest.sharing());
        // Quien entra después también se entera.
        let late = Guest::join(room.code(), "Caro").unwrap();
        until("Caro también", || late.sharing());

        let mut watching = guest.watch().unwrap();
        until("Beto mira", || sharing.viewers() == [2]);
        let hub = &sharing.0.hub;
        let id = guard(&hub.0).viewers[&2].id;
        assert!(!hub.send_pad(2, id.wrapping_sub(1), XInputPad::default()));
        assert!(inputs.try_recv().is_err());
        assert!(sharing.key_wanted());
        // Hasta el primero completo no recibe nada.
        sharing.video(&video(1, false));
        sharing.video(&video(2, true));
        sharing.sound(&[1, 2, 3, 4]);
        sharing.video(&video(3, false));
        assert_eq!(watching.next(), Some(Event::Video(video(2, true))));
        assert_eq!(watching.next(), Some(Event::Sound(vec![1, 2, 3, 4])));
        assert_eq!(watching.next(), Some(Event::Video(video(3, false))));

        let pad = XInputPad { buttons: 0x1001, triggers: (7, 255), left: (-32768, 32767), right: (1, -2) };
        assert!(watching.pads().send(&pad));
        assert_eq!(inputs.recv_timeout(HANDSHAKE), Ok((2, Some(pad))));
        // Al dejar de mirar suelta el mando, y sigue en la sala.
        drop(watching);
        assert_eq!(inputs.recv_timeout(HANDSHAKE), Ok((2, None)));
        until("ya no mira", || sharing.viewers().is_empty());
        assert_eq!(room.players().len(), 3);

        let mut watching = guest.watch().unwrap();
        until("vuelve a mirar", || sharing.viewers() == [2]);
        drop(sharing);
        assert_eq!(watching.next(), None);
        until("Beto sabe que terminó", || !guest.sharing());
        assert!(room.share().is_some());
    }

    #[test]
    fn a_slow_viewer_skips_to_a_whole_picture_without_holding_the_rest() {
        let room = Room::open(Ipv4Addr::LOCALHOST, "Ana", 4).unwrap();
        let (slow, fast) = (Guest::join(room.code(), "Beto").unwrap(), Guest::join(room.code(), "Caro").unwrap());
        let (sharing, _inputs) = room.share().unwrap();
        let (mut slow, mut fast) = (slow.watch().unwrap(), fast.watch().unwrap());
        until("los dos miran", || sharing.viewers() == [2, 3]);
        assert!(sharing.key_wanted());
        for number in 0..MAX_FLYING as u64 + 10 {
            sharing.video(&video(number, number == 0));
            assert_eq!(fast.next(), Some(Event::Video(video(number, number == 0))));
            // Que la respuesta llegue antes del siguiente.
            fast.shown = false;
            guard(&fast.writer).send_bytes(&[SEEN]).unwrap();
            until("Caro al día", || guard(&guard(&room.shared.hub.0).viewers[&3].flight).sent.is_empty());
        }
        // El lento recibió los primeros y nada más, aunque no los haya visto.
        let sent = {
            let state = guard(&room.shared.hub.0);
            assert!(state.viewers[&2].behind && !state.viewers[&3].behind);
            guard(&state.viewers[&2].flight).sent.len() as u64
        };
        assert!((1..=MAX_FLYING as u64).contains(&sent));
        // Se cuenta una vez, no por cada cuadro que se le salta.
        assert_eq!((sharing.take_late(), sharing.take_late()), (1, 0));
        for number in 0..sent {
            assert_eq!(slow.next(), Some(Event::Video(video(number, number == 0))));
        }
        guard(&slow.writer).send_bytes(&[SEEN]).unwrap();
        until("pide uno completo", || sharing.key_wanted());
        sharing.video(&video(90, false));
        sharing.video(&video(91, true));
        slow.shown = false;
        assert_eq!(slow.next(), Some(Event::Video(video(91, true))));
    }

    #[test]
    fn a_far_viewer_is_not_a_late_one() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        // 60 por segundo y 300 ms de ida y vuelta: siempre hay unos 18 en camino.
        let mut flight = Flight::default();
        for ms in (0..3_000).step_by(16) {
            while flight.sent.front().is_some_and(|sent| *sent + Duration::from_millis(300) <= at(ms)) {
                flight.seen(at(ms));
            }
            assert!(!flight.late(at(ms)), "a los {ms} ms");
            flight.sent.push_back(at(ms));
        }
        assert!(flight.sent.len() > 15);
        // Una pausa de 200 ms se espera; si sigue, se atrasa y no se pone al día hasta que salen los viejos.
        let trip = flight.trip.unwrap();
        let oldest = *flight.sent.front().unwrap();
        assert!(!flight.late(oldest + trip + Duration::from_millis(200)));
        let stuck = oldest + trip + Duration::from_millis(251);
        assert!(flight.late(stuck) && !flight.caught_up(stuck));
        while !flight.caught_up(stuck) {
            flight.seen(stuck);
        }
        assert!(flight.sent.front().is_none_or(|sent| stuck - *sent <= trip + CAUGHT_UP));
        // Lo que tardó atrasado no cuenta como lo normal.
        assert_eq!(flight.trip, Some(trip));
    }

    #[test]
    fn a_connection_that_becomes_slower_stops_being_late() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut flight = Flight::default();
        let mut late = Vec::new();
        for ms in (0..40_000).step_by(100) {
            // De 40 ms de ida y vuelta pasa a 400 y así se queda.
            let trip = Duration::from_millis(if ms < 5_000 { 40 } else { 400 });
            while flight.sent.front().is_some_and(|sent| *sent + trip <= at(ms)) {
                let seen = *flight.sent.front().unwrap() + trip;
                flight.seen(seen);
            }
            if flight.late(at(ms)) {
                late.push(ms);
            } else {
                flight.sent.push_back(at(ms));
            }
        }
        assert!(!late.is_empty());
        assert!(late.iter().all(|ms| *ms < 26_000), "{late:?}");
        assert_eq!(flight.trip, Some(Duration::from_millis(400)));
    }

    #[test]
    fn nobody_can_watch_or_play_from_the_place_of_another() {
        let room = Room::open(Ipv4Addr::LOCALHOST, "Ana", 4).unwrap();
        let guest = Guest::join(room.code(), "Beto").unwrap();
        let mut other = Guest::join(room.code(), "Caro").unwrap();
        // Sin partida no hay nada que ver.
        assert_eq!(guest.watch().unwrap().next(), None);
        let (sharing, inputs) = room.share().unwrap();
        other.seat = guest.seat;
        let mut stolen = other.watch().unwrap();
        assert_eq!(stolen.next(), None);
        assert!(sharing.viewers().is_empty() && inputs.try_recv().is_err());
        // Quien sale de la sala deja de ver.
        let mut watching = guest.watch().unwrap();
        until("Beto mira", || sharing.viewers() == [2]);
        drop(guest);
        assert_eq!(watching.next(), None);
        until("no queda nadie", || sharing.viewers().is_empty());
    }

    #[test]
    fn a_broken_message_is_not_a_picture_or_a_pad() {
        assert_eq!(unpack(vec![VIDEO; VIDEO_HEAD - 1]), None);
        assert_eq!(unpack(pack(&video(9, true))), Some(video(9, true)));
        assert_eq!(unpack_pad(&[PAD; 12]), None);
        assert_eq!(unpack_pad(&[PAD; 14]), None);
    }
}
