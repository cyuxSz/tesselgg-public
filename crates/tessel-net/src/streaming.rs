//! Compartir la partida con la sala, y verla desde otro equipo.
//!
//! De un lado: la ventana elegida, el sonido de ese programa y un mando virtual por invitado. Del otro: una
//! ventana, los altavoces y el mando o el teclado de quien juega. Un juego con antitrampas no se comparte.

use std::{
    collections::BTreeMap,
    io,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use tessel_core::anticheat_guard::inspect_game_dir_for_anticheat;
use tessel_win32_ffi::{
    capture::{self, Shareable},
    game_sound::{Listener, Speaker},
    process_list::program_path,
    video::{Decoder, Encoder, Image},
    viewer::Viewer,
    virtual_pad::VirtualPad,
    xinput::XInputPad,
};

use crate::room::{Event, Guest, Inputs, PadSender, Room, RoomError, Sharing, Video};

/// Sin noticias de un mando pulsado en este tiempo, se suelta: su red puede haberse cortado.
const LET_GO: Duration = Duration::from_millis(500);
/// Una ventana quieta no da imágenes nuevas; se repite la última para que se vea nítida.
const REPEAT: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quality {
    /// Más cuadros: para juegos rápidos.
    #[default]
    Smooth,
    /// Más detalle: para juegos con texto o quietos.
    Sharp,
}

impl Quality {
    fn max(self) -> (u32, u32) {
        match self {
            Self::Smooth => (1280, 720),
            Self::Sharp => (1920, 1080),
        }
    }

    fn fps(self) -> u32 {
        match self {
            Self::Smooth => 60,
            Self::Sharp => 30,
        }
    }

    fn bits(self) -> u32 {
        match self {
            Self::Smooth => 8_000_000,
            Self::Sharp => 10_000_000,
        }
    }
}

/// Cuánto pesa la imagen: baja si alguien no puede con ella y vuelve poco a poco. Es una sola imagen para todos,
/// así que manda la conexión más lenta.
pub struct Rate {
    max: u32,
    bits: u32,
    changed: Instant,
    late: Option<Instant>,
}

impl Rate {
    /// Con menos ya no se distingue el juego.
    const MIN: u32 = 2_000_000;
    /// Un atraso suelto es una pausa de la red, no falta de sitio.
    const AGAIN: Duration = Duration::from_secs(5);
    /// Lo que tarda en notarse un cambio.
    const SETTLE: Duration = Duration::from_secs(1);
    const CALM: Duration = Duration::from_secs(10);

    pub fn new(max: u32, now: Instant) -> Self {
        Self { max, bits: max, changed: now, late: None }
    }

    pub fn bits(&self) -> u32 {
        self.bits
    }

    /// `late` son los atrasos desde la vez anterior. Verdadero si el peso cambió.
    pub fn update(&mut self, late: u32, now: Instant) -> bool {
        let before = self.bits;
        if late > 0 {
            let again = self.late.replace(now).is_some_and(|last| now.saturating_duration_since(last) < Self::AGAIN);
            if again && now.saturating_duration_since(self.changed) >= Self::SETTLE {
                self.bits = (self.bits / 10 * 7).max(Self::MIN.min(self.max));
                self.changed = now;
            }
        } else {
            let since = self.late.map_or(self.changed, |late| late.max(self.changed));
            if self.bits < self.max && now.saturating_duration_since(since) >= Self::CALM {
                self.bits = (self.bits + self.max / 20).min(self.max);
                self.changed = now;
            }
        }
        self.bits != before
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamError {
    /// Este sistema no sabe capturar una ventana.
    NotSupported,
    /// El juego trae este antitrampas, o no se pudo comprobar que no lo trae.
    AntiCheat(Option<&'static str>),
    /// La ventana ya no está.
    NoWindow,
    /// Ya se comparte otra.
    AlreadySharing,
    Failed(String),
}

impl From<io::Error> for StreamError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound => Self::NoWindow,
            io::ErrorKind::Unsupported => Self::NotSupported,
            _ => Self::Failed(error.to_string()),
        }
    }
}

fn guard<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Cómo va lo que se comparte.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// Los lugares que miran.
    pub viewers: Vec<u8>,
    /// No se pudo tomar el sonido del juego. La imagen sigue.
    pub no_sound: bool,
    /// Alguien quiso jugar y falta el controlador de mandos virtuales.
    pub no_driver: bool,
    /// Se acabó: la ventana se cerró o algo falló.
    pub end: Option<StreamError>,
}

/// La partida que se comparte. Al soltarla se deja de compartir.
pub struct Broadcast {
    sharing: Arc<Sharing>,
    status: Arc<Mutex<Status>>,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Broadcast {
    /// Lee la carpeta del juego: no se llama desde el hilo de la ventana.
    pub fn start(room: &Room, window: &Shareable, quality: Quality) -> Result<Self, StreamError> {
        if !capture::available() {
            return Err(StreamError::NotSupported);
        }
        let program = program_path(window.pid).ok_or(StreamError::AntiCheat(None))?;
        match inspect_game_dir_for_anticheat(&program) {
            Ok(None) => {}
            Ok(Some(found)) => return Err(StreamError::AntiCheat(Some(found.system_name))),
            Err(_) => return Err(StreamError::AntiCheat(None)),
        }
        Self::begin(room, window, quality)
    }

    fn begin(room: &Room, window: &Shareable, quality: Quality) -> Result<Self, StreamError> {
        let (sharing, inputs) = room.share().ok_or(StreamError::AlreadySharing)?;
        let mut broadcast =
            Self { sharing: Arc::new(sharing), status: Arc::default(), stop: Arc::default(), threads: Vec::new() };
        let (tx, opened) = mpsc::channel();
        let (id, pid) = (window.id, window.pid);
        broadcast.run("tessel-captura", move |sharing, status, stop| {
            if let Err(error) = send_video(id, quality, sharing, stop, &tx) {
                guard(status).end = Some(error.into());
            }
            stop.store(true, Ordering::SeqCst);
        })?;
        // La ventana pudo cerrarse mientras se elegía.
        if opened.recv().is_err() {
            let error = guard(&broadcast.status).end.take();
            return Err(error.unwrap_or(StreamError::NoWindow));
        }
        broadcast.run("tessel-sonido", move |sharing, status, stop| {
            if send_sound(pid, sharing, stop).is_err() {
                guard(status).no_sound = true;
            }
        })?;
        broadcast.run("tessel-mandos", move |_, status, stop| {
            play_inputs(&inputs, stop, VirtualPad::plug, |pad, state| pad.set(state), |missing| {
                guard(status).no_driver = missing;
            });
        })?;
        Ok(broadcast)
    }

    fn run(
        &mut self,
        name: &str,
        work: impl FnOnce(&Sharing, &Mutex<Status>, &AtomicBool) + Send + 'static,
    ) -> Result<(), StreamError> {
        let (sharing, status, stop) = (self.sharing.clone(), self.status.clone(), self.stop.clone());
        let thread = thread::Builder::new().name(name.into()).spawn(move || work(&sharing, &status, &stop))?;
        self.threads.push(thread);
        Ok(())
    }

    pub fn status(&self) -> Status {
        Status { viewers: self.sharing.viewers(), ..guard(&self.status).clone() }
    }
}

impl Drop for Broadcast {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

fn send_video(
    window: isize,
    quality: Quality,
    sharing: &Sharing,
    stop: &AtomicBool,
    opened: &mpsc::Sender<()>,
) -> io::Result<()> {
    let mut window = capture::Window::open(window)?;
    let _ = opened.send(());
    let start = Instant::now();
    let step = Duration::from_secs(1) / quality.fps();
    let mut image = Image::default();
    let mut encoder: Option<(Encoder, u32, u32)> = None;
    let mut rate = Rate::new(quality.bits(), start);
    let (mut due, mut sent) = (start, start);
    while !stop.load(Ordering::SeqCst) && sharing.on() {
        let now = Instant::now();
        if let Some(wait) = due.checked_duration_since(now) {
            thread::sleep(wait);
        }
        // Si un cuadro tardó de más, no se recupera el tiempo perdido con una ráfaga.
        due = (due + step).max(now);
        let new = window.grab(quality.max(), &mut image)?;
        if image.data.is_empty() || sharing.viewers().is_empty() {
            continue;
        }
        if rate.update(sharing.take_late(), now)
            && let Some((encoder, ..)) = &mut encoder
        {
            // Un códec que no sepa sigue igual: se saltan cuadros, como antes.
            encoder.set_bits(rate.bits());
        }
        let mut key = sharing.key_wanted();
        if !new && !key && sent.elapsed() < REPEAT {
            continue;
        }
        if encoder.as_ref().is_none_or(|(_, width, height)| (*width, *height) != (image.width, image.height)) {
            let made = Encoder::new(image.width, image.height, quality.fps(), rate.bits())?;
            encoder = Some((made, image.width, image.height));
            key = true;
        }
        let Some((encoder, width, height)) = &mut encoder else { continue };
        let time_us = start.elapsed().as_micros() as u64;
        for part in encoder.encode(&image, time_us, key)? {
            let (width, height) = (*width as u16, *height as u16);
            sharing.video(&Video { time_us, width, height, key: part.key, data: part.data });
        }
        sent = Instant::now();
    }
    Ok(())
}

fn send_sound(pid: u32, sharing: &Sharing, stop: &AtomicBool) -> io::Result<()> {
    let mut listener = Listener::open(pid)?;
    let mut heard = Vec::new();
    while !stop.load(Ordering::SeqCst) {
        heard.clear();
        listener.read(&mut heard)?;
        // El silencio no se envía.
        if heard.iter().any(|part| *part != 0) {
            sharing.sound(&heard);
        }
        thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

/// Un mando por lugar, desde que alguien pulsa algo hasta que deja de mirar.
fn play_inputs<P>(
    inputs: &Inputs,
    stop: &AtomicBool,
    plug: impl Fn() -> io::Result<P>,
    set: impl Fn(&mut P, &XInputPad) -> io::Result<()>,
    missing: impl Fn(bool),
) {
    let idle = XInputPad::default();
    let mut pads: BTreeMap<u8, (P, XInputPad, Instant)> = BTreeMap::new();
    let mut tried: Option<Instant> = None;
    while !stop.load(Ordering::SeqCst) {
        match inputs.recv_timeout(Duration::from_millis(50)) {
            Ok((seat, None)) => _ = pads.remove(&seat),
            Ok((seat, Some(state))) => {
                if !pads.contains_key(&seat) && state != idle && tried.is_none_or(|tried| tried.elapsed() > Duration::from_secs(2)) {
                    match plug() {
                        Ok(pad) => {
                            missing(false);
                            pads.insert(seat, (pad, idle, Instant::now()));
                        }
                        Err(_) => {
                            missing(true);
                            tried = Some(Instant::now());
                        }
                    }
                }
                if let Some((pad, last, when)) = pads.get_mut(&seat) {
                    *when = Instant::now();
                    if *last != state && set(pad, &state).is_ok() {
                        *last = state;
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        for (pad, last, when) in pads.values_mut() {
            if *last != idle && when.elapsed() > LET_GO && set(pad, &idle).is_ok() {
                *last = idle;
            }
        }
    }
}

// ---- Quien mira

/// Con qué se juega desde aquí.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Control {
    #[default]
    Keyboard,
    /// El hueco del mando, de 0 a 3.
    Pad(u32),
}

/// Mientras llega sonido, vuelve a buscar una salida si no hay ninguna.
fn play_sound<S>(
    speaker: &mut Option<S>,
    next: &mut Option<Instant>,
    now: Instant,
    open: impl FnOnce() -> Option<S>,
    play: impl FnOnce(&mut S) -> bool,
) {
    if speaker.is_none() && next.is_none_or(|when| now >= when) {
        *next = Some(now + Duration::from_secs(2));
        *speaker = open();
    }
    if speaker.as_mut().is_some_and(|output| !play(output)) {
        *speaker = None;
    }
}

/// La partida de otro, en su propia ventana. Al soltarla se cierra.
pub struct View {
    stop: Arc<AtomicBool>,
    ended: Arc<AtomicBool>,
    pictures: Arc<AtomicU64>,
    connection: PadSender,
    threads: Vec<JoinHandle<()>>,
}

impl View {
    /// Espera a conectar: no se llama desde el hilo de la ventana.
    pub fn open(guest: &Guest, title: &str, control: Control) -> Result<Self, RoomError> {
        let failed = |error: io::Error| RoomError::Failed(error.to_string());
        let mut watching = guest.watch()?;
        let mut viewer = Viewer::open(title).map_err(failed)?;
        let (watcher, pads) = (viewer.watcher(), watching.pads());
        let mut view = Self { stop: Arc::default(), ended: Arc::default(), pictures: Arc::default(), connection: pads.clone(), threads: Vec::new() };
        let (sound, heard) = mpsc::sync_channel::<Vec<u8>>(16);

        let ended = view.ended.clone();
        view.run("tessel-altavoz", move || {
            // Sin altavoces se ve igual: lo que llega se tira.
            let (mut speaker, mut next) = (None, None);
            while let Ok(data) = heard.recv() {
                play_sound(&mut speaker, &mut next, Instant::now(), || Speaker::open().ok(), |output| output.play(&data).is_ok());
            }
        })
        .map_err(failed)?;

        let stop = view.stop.clone();
        view.run("tessel-mando", move || {
            let mut last = (XInputPad::default(), Instant::now());
            let slot = match control {
                Control::Keyboard => None,
                Control::Pad(slot) => Some(slot),
            };
            while !stop.load(Ordering::SeqCst) && !watcher.closed() {
                let pad = watcher.pad(slot);
                // Pulsado, se repite aunque no cambie: del otro lado, el silencio lo suelta.
                let repeat = pad != XInputPad::default() && last.1.elapsed() > LET_GO / 4;
                if pad != last.0 || repeat {
                    if !pads.send(&pad) {
                        break;
                    }
                    last = (pad, Instant::now());
                }
                thread::sleep(Duration::from_millis(4));
            }
            // Cerraron la ventana: no hay que esperar a la siguiente imagen.
            pads.close();
        })
        .map_err(failed)?;

        let (stop, pictures) = (view.stop.clone(), view.pictures.clone());
        view.run("tessel-visor", move || {
            let mut decoder: Option<(Decoder, (u32, u32))> = None;
            while !stop.load(Ordering::SeqCst)
                && !viewer.closed()
                && let Some(event) = watching.next()
            {
                match event {
                    Event::Sound(data) => _ = sound.try_send(data),
                    Event::Video(video) => {
                        let size = (video.width.into(), video.height.into());
                        if decoder.as_ref().is_none_or(|(_, known)| *known != size) {
                            if !video.key {
                                watching.lost();
                                continue;
                            }
                            let Ok(made) = Decoder::new() else { break };
                            decoder = Some((made, size));
                        }
                        let Some((codec, _)) = &mut decoder else { continue };
                        match codec.decode(&video.data, video.time_us, size) {
                            Ok(images) => {
                                // Solo la última: las anteriores ya son viejas.
                                if let Some(image) = images.last() {
                                    viewer.show(image);
                                    pictures.fetch_add(1, Ordering::SeqCst);
                                }
                            }
                            Err(_) => {
                                decoder = None;
                                watching.lost();
                            }
                        }
                    }
                }
            }
            ended.store(true, Ordering::SeqCst);
        })
        .map_err(failed)?;
        Ok(view)
    }

    fn run(&mut self, name: &str, work: impl FnOnce() + Send + 'static) -> io::Result<()> {
        self.threads.push(thread::Builder::new().name(name.into()).spawn(work)?);
        Ok(())
    }

    /// Se cerró la ventana o se dejó de compartir.
    pub fn ended(&self) -> bool {
        self.ended.load(Ordering::SeqCst)
    }

    /// Cuántas imágenes se han enseñado.
    pub fn pictures(&self) -> u64 {
        self.pictures.load(Ordering::SeqCst)
    }
}

impl Drop for View {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.connection.close();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_weight_follows_the_slowest_connection() {
        let start = Instant::now();
        let at = |secs: u64| start + Duration::from_secs(secs);
        let mut rate = Rate::new(8_000_000, start);
        // Una pausa suelta de vez en cuando no la baja.
        for secs in [2, 9, 20] {
            assert!(!rate.update(1, at(secs)));
        }
        assert!(rate.update(1, at(22)));
        assert_eq!(rate.bits(), 5_600_000);
        // Lo que ya iba en camino no cuenta dos veces.
        assert!(!rate.update(1, at(22)));
        // Nunca menos de lo que se entiende.
        for secs in 23..40 {
            rate.update(1, at(secs));
        }
        assert_eq!(rate.bits(), Rate::MIN);
        // Con calma vuelve, despacio y sin pasarse.
        assert!(!rate.update(0, at(48)));
        assert!(rate.update(0, at(49)) && !rate.update(0, at(50)));
        assert_eq!(rate.bits(), 2_400_000);
        for secs in 50..400 {
            rate.update(0, at(secs));
        }
        assert_eq!(rate.bits(), 8_000_000);
        // Una que ya empieza por debajo del mínimo no sube al bajar.
        let mut small = Rate::new(1_000_000, start);
        small.update(1, at(2));
        assert!(!small.update(1, at(3)));
    }

    #[test]
    fn sound_returns_after_the_output_is_missing_or_lost() {
        let (mut speaker, mut next) = (None, None);
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        play_sound(&mut speaker, &mut next, start, || None, |_| panic!());
        play_sound(&mut speaker, &mut next, at(1), || panic!(), |_| panic!());
        play_sound(&mut speaker, &mut next, at(2), || Some(0), |n| { *n += 1; true });
        assert_eq!(speaker, Some(1));
        play_sound(&mut speaker, &mut next, at(3), || panic!(), |_| false);
        assert_eq!(speaker, None);
        play_sound(&mut speaker, &mut next, at(4), || Some(2), |_| true);
        assert_eq!(speaker, Some(2));
    }

    #[test]
    fn each_place_has_its_pad_until_it_leaves_and_a_cut_lets_go() {
        let (tx, inputs) = mpsc::channel();
        let held = XInputPad { buttons: 0x1000, ..Default::default() };
        let log: Arc<Mutex<Vec<(usize, u16)>>> = Arc::default();
        let (stop, seen) = (Arc::new(AtomicBool::new(false)), log.clone());
        let halt = stop.clone();
        let playing = thread::spawn(move || {
            let count = Mutex::new(0);
            let plug = || {
                *guard(&count) += 1;
                Ok(*guard(&count))
            };
            let set = |pad: &mut usize, state: &XInputPad| {
                guard(&seen).push((*pad, state.buttons));
                Ok(())
            };
            play_inputs(&inputs, &halt, plug, set, |missing| assert!(!missing));
        });
        // Quien solo mira no ocupa un mando.
        tx.send((2, Some(XInputPad::default()))).unwrap();
        tx.send((3, Some(held))).unwrap();
        tx.send((3, Some(held))).unwrap();
        tx.send((2, Some(held))).unwrap();
        tx.send((2, None)).unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        while guard(&log).len() < 3 {
            assert!(Instant::now() < end);
            thread::sleep(Duration::from_millis(10));
        }
        // El 3 se quedó pulsado sin noticias; el 2 se fue con su mando.
        assert_eq!(*guard(&log), [(1, 0x1000), (2, 0x1000), (1, 0)]);
        stop.store(true, Ordering::SeqCst);
        playing.join().unwrap();
    }

    #[test]
    fn without_the_driver_it_is_said_and_watching_goes_on() {
        let (tx, inputs) = mpsc::channel();
        tx.send((2, Some(XInputPad { buttons: 1, ..Default::default() }))).unwrap();
        drop(tx);
        let said = Mutex::new(None);
        let plug = || Err::<(), _>(io::ErrorKind::NotFound.into());
        play_inputs(&inputs, &AtomicBool::new(false), plug, |_, _| Ok(()), |missing| *guard(&said) = Some(missing));
        assert_eq!(*guard(&said), Some(true));
    }

    #[cfg(windows)]
    #[test]
    fn a_window_that_is_gone_is_not_shared() {
        let room = Room::open(std::net::Ipv4Addr::LOCALHOST, "Ana", 4).unwrap();
        let gone = Shareable { id: 0, pid: std::process::id(), title: String::new() };
        assert!(Broadcast::begin(&room, &gone, Quality::Smooth).is_err());
        // Y se puede compartir otra.
        assert!(room.share().is_some());
    }
}
