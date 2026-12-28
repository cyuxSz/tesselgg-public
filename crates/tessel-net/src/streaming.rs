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

/// Cuánto pesa la imagen: baja si alguien no puede con ella y vuelve en cuanto cabe. Es una sola imagen para todos,
/// así que manda la conexión más lenta.
///
/// Recuerda con qué peso falló: hasta cerca de ahí sube rápido, y desde ahí tantea de a poco. Si un tanteo falla,
/// vuelve a lo que ya iba bien y espera cada vez más, para que la imagen no suba y baje.
pub struct Rate {
    max: u32,
    bits: u32,
    changed: Instant,
    late: Option<Instant>,
    /// Cuándo empezó la última pausa: una sola puede traer varios atrasos.
    paused: Option<Instant>,
    /// Con esto no pudo la última vez.
    ceiling: u32,
    /// Lo que iba bien antes de la última subida.
    before: Option<u32>,
    /// Con esto falló el último tanteo.
    failed: u32,
    /// Lo que se espera después de fallar.
    hold: Duration,
}

impl Rate {
    /// Con menos ya no se distingue el juego.
    const MIN: u32 = 2_000_000;
    /// Un atraso suelto es una pausa de la red, no falta de sitio.
    const AGAIN: Duration = Duration::from_secs(5);
    /// Lo que tarda en notarse un cambio, y lo que separa una pausa de otra.
    const SETTLE: Duration = Duration::from_secs(1);
    /// Un atraso tan seguido a una subida es por ella: si se pasa por poco, tarda en notarse.
    const FRESH: Duration = Duration::from_secs(15);
    /// Sin atrasos en este tiempo, se puede subir.
    const CALM: Duration = Duration::from_secs(4);
    /// Entre una subida y otra, lejos de donde falló.
    const STEP: Duration = Duration::from_secs(2);
    const HOLD: Duration = Duration::from_secs(5);
    const MAX_HOLD: Duration = Duration::from_secs(20);

    pub fn new(max: u32, now: Instant) -> Self {
        Self { max, bits: max, changed: now, late: None, paused: None, ceiling: max, before: None, failed: 0, hold: Self::HOLD }
    }

    pub fn bits(&self) -> u32 {
        self.bits
    }

    /// `late` son los atrasos desde la vez anterior. Verdadero si el peso cambió.
    pub fn update(&mut self, late: u32, now: Instant) -> bool {
        let was = self.bits;
        let since = now.saturating_duration_since(self.changed);
        let bits = if late > 0 { self.lower(since, now) } else { self.raise(since, now) };
        if let Some(bits) = bits {
            self.bits = bits;
            self.changed = now;
        }
        self.bits != was
    }

    /// Alguien sigue atrasado: todavía no hay calma.
    pub fn still_behind(&mut self, now: Instant) {
        self.late = Some(now);
    }

    fn lower(&mut self, since: Duration, now: Instant) -> Option<u32> {
        self.late = Some(now);
        let apart = self.paused.map(|last| now.saturating_duration_since(last));
        if apart.is_some_and(|apart| apart < Self::SETTLE) {
            return None;
        }
        self.paused = Some(now);
        if apart.is_none_or(|apart| apart >= Self::AGAIN) {
            return None;
        }
        let least = Self::MIN.min(self.max);
        let to = match self.before.take_if(|_| since < Self::FRESH) {
            Some(before) => before,
            None if since < Self::SETTLE || self.bits <= least => return None,
            None => (self.bits / 10 * 7).max(least),
        };
        // Falló cerca de donde mismo: insistir solo se notaría. Bastante más arriba es un fallo nuevo.
        let same = self.bits <= self.failed / 100 * 115;
        self.hold = if same { (self.hold * 2).min(Self::MAX_HOLD) } else { Self::HOLD };
        (self.failed, self.ceiling, self.before) = (self.bits, self.bits, None);
        Some(to)
    }

    fn raise(&mut self, since: Duration, now: Instant) -> Option<u32> {
        let calm = self.late.is_none_or(|last| now.saturating_duration_since(last) >= Self::CALM);
        if self.bits >= self.max || !calm {
            return None;
        }
        let safe = self.ceiling / 5 * 4;
        let (wait, to) = if self.bits < safe / 100 * 99 {
            (Self::STEP, (self.bits / 100 * 115).min(safe))
        } else {
            let step = if self.bits <= self.ceiling { 106 } else { 150 };
            (if self.before.is_some() { Self::CALM } else { self.hold }, self.bits / 100 * step)
        };
        (since >= wait).then(|| {
            self.before = Some(self.bits);
            to.min(self.max)
        })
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
        // Dormir y capturar pudieron tardar.
        let now = Instant::now();
        if sharing.behind() {
            rate.still_behind(now);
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
        // Con calma vuelve entera, sin pasarse.
        assert!(!rate.update(0, at(42)) && rate.update(0, at(43)));
        for secs in 44..90 {
            rate.update(0, at(secs));
            assert!(rate.bits() <= 8_000_000);
        }
        assert_eq!(rate.bits(), 8_000_000);
        // Una que ya empieza por debajo del mínimo no sube al bajar.
        let mut small = Rate::new(1_000_000, start);
        small.update(1, at(2));
        assert!(!small.update(1, at(3)));
    }

    /// Una conexión donde lo que no cabe espera. Devuelve cada cambio de peso con su segundo, y en qué segundo se
    /// saltó cada imagen.
    fn play_through(room: impl Fn(f64) -> f64, seconds: u32) -> (Vec<(f64, u32)>, Vec<f64>) {
        let start = Instant::now();
        let mut rate = Rate::new(8_000_000, start);
        let (mut queued, mut behind) = (0_f64, false);
        let (mut changes, mut skipped) = (Vec::new(), Vec::new());
        for frame in 0..seconds * 60 {
            let at = f64::from(frame) / 60.;
            let room = room(at);
            queued = (queued - room / 60.).max(0.);
            behind &= queued / room >= 0.05;
            let late = !behind && queued / room > 0.25;
            behind |= late;
            if behind {
                skipped.push(at);
            } else {
                queued += f64::from(rate.bits()) / 60.;
            }
            let now = start + Duration::from_secs_f64(at);
            if behind {
                rate.still_behind(now);
            }
            if rate.update(late.into(), now) {
                changes.push((at, rate.bits()));
            }
        }
        (changes, skipped)
    }

    #[test]
    fn nothing_goes_up_while_someone_is_behind() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut rate = Rate::new(8_000_000, start);
        assert!(!rate.update(1, at(2)) && rate.update(1, at(4)));
        let low = rate.bits();
        for second in 5..60 {
            rate.still_behind(at(second));
            assert!(!rate.update(0, at(second)));
        }
        assert!(!rate.update(0, at(62)) && rate.update(0, at(64)) && rate.bits() > low);
    }

    #[test]
    fn a_connection_that_recovers_is_used_soon() {
        for low in [2.2e6, 3e6, 4e6, 5e6, 6e6, 7e6] {
            for bad in [20, 60, 133, 200] {
                let (changes, _) = play_through(|at| if at < f64::from(bad) { low } else { 20e6 }, bad + 60);
                let back = changes.iter().rfind(|(_, bits)| *bits == 8_000_000).map(|(at, _)| at - f64::from(bad));
                assert!(back.is_some_and(|back| back < 40.), "{low} durante {bad} s: {back:?}");
            }
        }
    }

    #[test]
    fn a_narrow_connection_does_not_go_up_and_down() {
        // Muchas, porque pasarse por poco se nota distinto que pasarse por mucho.
        for room in (0..100).map(|step| 2.01e6 + 0.0593e6 * f64::from(step)) {
            let (changes, skipped) = play_through(|_| room, 600);
            let later: Vec<_> = changes.iter().filter(|(at, _)| *at >= 120.).map(|(_, bits)| f64::from(*bits)).collect();
            let (low, high) = later.iter().fold((f64::MAX, 0_f64), |(low, high), bits| (low.min(*bits), high.max(*bits)));
            // En ocho minutos, tanteos cortos y pequeños.
            assert!(later.len() <= 70 && (later.is_empty() || high <= low * 1.13), "{room}: {} cambios, de {low} a {high}", later.len());
            let lost = skipped.iter().filter(|at| **at >= 120.).count();
            assert!(lost < 480 * 60 / 20, "{room}: {lost} saltadas");
        }
    }

    /// Pausas de un tercio de segundo cada pocos segundos, con sitio de sobra: no se queda abajo.
    #[test]
    fn short_pauses_do_not_keep_it_low() {
        // A distintos ritmos: ninguno debe coincidir con los tanteos.
        for every in [61, 70, 83, 97, 107, 120, 131, 150, 170, 200, 300] {
            let pause = |at: f64| at > 60. && (at * 10.) as u32 % every < 4;
            let room = |at: f64| if (20. ..50.).contains(&at) { 2.2e6 } else if pause(at) { 1e5 } else { 20e6 };
            let (changes, _) = play_through(room, 600);
            let (mut last, mut total) = ((0., 8_000_000), 0.);
            for next in changes.iter().copied().chain([(600., 0)]) {
                total += (next.0.max(100.) - f64::max(last.0, 100.)) * f64::from(last.1);
                last = next;
            }
            assert!(total / 500. > 7_000_000., "cada {every}: {}", total / 500.);
        }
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
