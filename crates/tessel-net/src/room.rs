//! Una sala en la misma red: quien invita la abre y comparte un código; los demás entran con él.
//!
//! No hay servidor, cuenta ni búsqueda en la red: el código lleva la dirección y un secreto nuevo por
//! sala. Con el secreto se cifra todo, en los dos sentidos, y quien no lo tiene no recibe ni la lista de
//! jugadores. La sala solo escucha mientras está abierta y solo acepta direcciones de la red local.

mod media;

pub use media::{Event, Inputs, PadSender, Sharing, Video, Watching};

use std::{
    collections::BTreeMap,
    fmt,
    io::{ErrorKind, Read, Write},
    net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream, ToSocketAddrs, UdpSocket},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use chacha20poly1305::{
    ChaCha20Poly1305, KeyInit, Nonce,
    aead::{Aead, OsRng, rand_core::RngCore},
};
use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

/// Cambia con cualquier cambio que no entienda la versión anterior.
const VERSION: u8 = 2;
pub const MAX_PLAYERS: u8 = 8;
const MAX_NAME: usize = 32;
const MAX_FRAME: usize = 4096;
/// Conexiones que todavía no demuestran tener el código.
const MAX_PENDING: usize = 16;
const HANDSHAKE: Duration = Duration::from_secs(5);
const PING_EVERY: Duration = Duration::from_secs(3);
/// Sin noticias en este tiempo, se da por perdido.
const SILENCE: Duration = Duration::from_secs(10);
const WRITE: Duration = Duration::from_secs(2);
const TICK: Duration = Duration::from_millis(50);

const SECRET: usize = 10;
pub(crate) type Secret = [u8; SECRET];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoomError {
    /// No es un código de sala, o se copió mal.
    BadCode,
    /// La dirección no es de una red local.
    NotLocal,
    /// Nadie responde ahí.
    Unreachable,
    /// Responde, pero no con este código: la sala se cerró y hay otra.
    Refused,
    Full,
    /// La otra aplicación es de una versión que no se entiende con esta.
    OtherVersion,
    Failed(String),
}

impl fmt::Display for RoomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadCode => f.write_str("El código no es válido"),
            Self::NotLocal => f.write_str("La dirección no es de una red local"),
            Self::Unreachable => f.write_str("No se encontró la sala"),
            Self::Refused => f.write_str("La sala no aceptó el código"),
            Self::Full => f.write_str("La sala está llena"),
            Self::OtherVersion => f.write_str("La sala es de otra versión"),
            Self::Failed(error) => f.write_str(error),
        }
    }
}

impl std::error::Error for RoomError {}

pub type Result<T> = std::result::Result<T, RoomError>;

fn failed(error: std::io::Error) -> RoomError {
    RoomError::Failed(error.to_string())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    /// El 1 es quien invita.
    pub seat: u8,
    pub name: String,
}

/// Por qué un invitado ya no está en la sala.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// Quien invita la cerró.
    Closed,
    /// Se perdió la conexión.
    Lost,
}

#[derive(Debug, Serialize, Deserialize)]
enum Message {
    Hello { version: u8, name: String },
    /// `pass` prueba después que otra conexión es de este mismo invitado.
    Welcome { seat: u8, pass: u64 },
    /// En lugar de `Hello`: la conexión por la que se ve la partida.
    Media { version: u8, seat: u8, pass: u64 },
    /// Si hay una partida que ver.
    Sharing(bool),
    Full,
    OtherVersion,
    Players(Vec<Player>),
    Ping,
    Bye,
}

// ---- Código de invitación

/// Sin I, L, O ni U: se confunden al dictarlo.
pub(crate) const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

pub(crate) fn encode(address: SocketAddrV4, secret: &Secret) -> String {
    let mut raw = [0; 16];
    raw[..4].copy_from_slice(&address.ip().octets());
    raw[4..6].copy_from_slice(&address.port().to_be_bytes());
    raw[6..].copy_from_slice(secret);
    // 128 bits en 26 letras de 5: sobran 2, que van en cero.
    let bits = u128::from_be_bytes(raw);
    let letters: Vec<u8> = (0..26).rev().map(|i| ALPHABET[(bits >> (5 * i) & 31) as usize]).collect();
    let groups: Vec<_> = letters.chunks(5).map(String::from_utf8_lossy).collect();
    groups.join("-")
}

/// Lo que vale cada letra de un código, con las que se confunden ya resueltas. `None` si no es de código.
pub(crate) fn values(code: &str) -> impl Iterator<Item = Option<u8>> + '_ {
    code.bytes().filter(|letter| *letter != b'-' && !letter.is_ascii_whitespace()).map(|letter| {
        let letter = match letter.to_ascii_uppercase() {
            b'O' => b'0',
            b'I' | b'L' => b'1',
            letter => letter,
        };
        ALPHABET.iter().position(|known| *known == letter).map(|value| value as u8)
    })
}

pub(crate) fn decode(code: &str) -> Result<(SocketAddrV4, Secret)> {
    let mut bits: u128 = 0;
    let mut letters = 0;
    for value in values(code) {
        let value = value.ok_or(RoomError::BadCode)?;
        letters += 1;
        if letters > 26 || (letters == 1 && value > 7) {
            return Err(RoomError::BadCode);
        }
        bits = bits << 5 | u128::from(value);
    }
    if letters != 26 {
        return Err(RoomError::BadCode);
    }
    let raw = bits.to_be_bytes();
    let ip = Ipv4Addr::new(raw[0], raw[1], raw[2], raw[3]);
    let port = u16::from_be_bytes([raw[4], raw[5]]);
    if port == 0 {
        return Err(RoomError::BadCode);
    }
    if !is_local(ip) {
        return Err(RoomError::NotLocal);
    }
    let mut secret = [0; SECRET];
    secret.copy_from_slice(&raw[6..]);
    Ok((SocketAddrV4::new(ip, port), secret))
}

fn is_local(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_loopback() || ip.is_link_local()
}

/// La dirección de este equipo en su red. No envía nada: solo pregunta por dónde saldría.
pub fn local_address() -> Option<Ipv4Addr> {
    // Sin puerta de enlace no hay por dónde salir, pero los equipos de la red sí se ven entre ellos.
    address_by_route().or_else(|| preferred(own_addresses()))
}

/// Las direcciones de todas las conexiones de este equipo.
fn own_addresses() -> Vec<Ipv4Addr> {
    // Con el nombre vacío, Windows devuelve las suyas.
    let Ok(all) = ("", 0).to_socket_addrs() else { return Vec::new() };
    all.filter_map(|address| match address.ip() {
        IpAddr::V4(ip) => Some(ip),
        IpAddr::V6(_) => None,
    })
    .collect()
}

/// La que sirve para una sala. Las que se pone el propio equipo cuando nadie le da una, al final.
fn preferred(all: Vec<Ipv4Addr>) -> Option<Ipv4Addr> {
    all.into_iter().filter(|ip| is_local(*ip) && !ip.is_loopback()).min_by_key(Ipv4Addr::is_link_local)
}

fn address_by_route() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(10, 254, 254, 254), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if is_local(ip) && !ip.is_loopback() => Some(ip),
        _ => None,
    }
}

// ---- Canal cifrado

/// Un sentido de la conexión. Cada mensaje lleva su número en el cifrado: repetir, quitar o cambiar de
/// orden uno lo invalida.
struct Seal {
    key: ChaCha20Poly1305,
    count: u64,
}

impl Seal {
    fn nonce(&mut self) -> Nonce {
        let mut nonce = [0; 12];
        nonce[4..].copy_from_slice(&self.count.to_be_bytes());
        self.count += 1;
        nonce.into()
    }
}

struct Writer {
    stream: TcpStream,
    seal: Seal,
}

impl Writer {
    fn send(&mut self, message: &Message) -> Result<()> {
        let plain = serde_json::to_vec(message).map_err(|error| RoomError::Failed(error.to_string()))?;
        let nonce = self.seal.nonce();
        let sealed = self.seal.key.encrypt(&nonce, plain.as_slice()).map_err(|_| RoomError::Refused)?;
        let mut frame = (sealed.len() as u16).to_be_bytes().to_vec();
        frame.extend(sealed);
        self.stream.write_all(&frame).map_err(failed)
    }

    /// Lo que no es texto: imagen, sonido y mandos.
    fn send_bytes(&mut self, plain: &[u8]) -> Result<()> {
        let nonce = self.seal.nonce();
        let sealed = self.seal.key.encrypt(&nonce, plain).map_err(|_| RoomError::Refused)?;
        let mut frame = Vec::with_capacity(sealed.len() + 4);
        frame.extend((sealed.len() as u32).to_be_bytes());
        frame.extend(sealed);
        self.stream.write_all(&frame).map_err(failed)
    }

    /// Avisa y deja de escribir. Quien lee al otro lado recibe el aviso y corta.
    fn close(&mut self) {
        let _ = self.send(&Message::Bye);
        let _ = self.stream.shutdown(Shutdown::Write);
    }
}

struct Reader {
    stream: TcpStream,
    seal: Seal,
}

impl Reader {
    /// `None` si no llega entero a tiempo o no se puede descifrar.
    fn receive(&mut self, wait: Duration) -> Option<Message> {
        let until = Instant::now() + wait;
        let mut len = [0; 2];
        read_full(&mut self.stream, &mut len, until)?;
        let len = usize::from(u16::from_be_bytes(len));
        if len > MAX_FRAME {
            return None;
        }
        let mut sealed = vec![0; len];
        read_full(&mut self.stream, &mut sealed, until)?;
        let nonce = self.seal.nonce();
        serde_json::from_slice(&self.seal.key.decrypt(&nonce, sealed.as_slice()).ok()?).ok()
    }

    fn receive_bytes(&mut self, wait: Duration, max: usize) -> Option<Vec<u8>> {
        let until = Instant::now() + wait;
        let mut len = [0; 4];
        read_full(&mut self.stream, &mut len, until)?;
        let len = u32::from_be_bytes(len) as usize;
        if len > max + 16 {
            return None;
        }
        let mut sealed = vec![0; len];
        read_full(&mut self.stream, &mut sealed, until)?;
        let nonce = self.seal.nonce();
        self.seal.key.decrypt(&nonce, sealed.as_slice()).ok()
    }
}

/// El plazo es para todo, no para cada pedazo: mandar de a poco no lo alarga.
fn read_full(stream: &mut TcpStream, mut buffer: &mut [u8], until: Instant) -> Option<()> {
    while !buffer.is_empty() {
        let left = until.checked_duration_since(Instant::now()).filter(|left| !left.is_zero())?;
        stream.set_read_timeout(Some(left)).ok()?;
        match stream.read(buffer) {
            Ok(0) => return None,
            Ok(read) => buffer = &mut buffer[read..],
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
    Some(())
}

/// Cada lado pone una parte al azar, así que las claves son otras en cada conexión.
fn channel(mut stream: TcpStream, secret: &Secret, hosting: bool) -> Option<(Reader, Writer)> {
    stream.set_nodelay(true).ok()?;
    stream.set_write_timeout(Some(WRITE)).ok()?;
    let (mut own, mut other) = ([0; 16], [0; 16]);
    OsRng.fill_bytes(&mut own);
    stream.write_all(&own).ok()?;
    read_full(&mut stream, &mut other, Instant::now() + HANDSHAKE)?;
    let (host, guest) = if hosting { (own, other) } else { (other, own) };
    let derived = Hkdf::<Sha256>::new(Some(&[host, guest].concat()), secret);
    let seal = |from: &[u8]| {
        let mut key = [0; 32];
        derived.expand(from, &mut key).ok()?;
        Some(Seal { key: ChaCha20Poly1305::new(&key.into()), count: 0 })
    };
    let (from_host, from_guest) = (seal(b"tesselgg sala 1 anfitrion")?, seal(b"tesselgg sala 1 invitado")?);
    let (incoming, outgoing) = if hosting { (from_guest, from_host) } else { (from_host, from_guest) };
    Some((Reader { stream: stream.try_clone().ok()?, seal: incoming }, Writer { stream, seal: outgoing }))
}

/// Lo que llega de fuera se enseña en pantalla: sin saltos ni símbolos de control, y corto.
pub(crate) fn clean(name: &str) -> String {
    let visible = name.chars().filter(|c| !c.is_control() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'));
    let name: String = visible.collect::<String>().trim().chars().take(MAX_NAME).collect();
    if name.is_empty() { "?".to_owned() } else { name }
}

pub(crate) fn guard<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---- Quien invita

struct Member {
    /// Su lugar puede pasar a otro; su número no.
    id: usize,
    name: String,
    pass: u64,
    writer: Writer,
}

struct Shared {
    secret: Secret,
    name: String,
    limit: u8,
    closed: AtomicBool,
    pending: AtomicUsize,
    entered: AtomicUsize,
    members: Mutex<BTreeMap<u8, Member>>,
    /// Quién mira la partida. Si hacen falta los dos, primero `members`.
    hub: media::Hub,
}

/// Quien todavía no demuestra tener el código ocupa un lugar en la fila.
struct Waiting<'a>(&'a AtomicUsize);

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Shared {
    fn players(&self, members: &BTreeMap<u8, Member>) -> Vec<Player> {
        let host = Player { seat: 1, name: self.name.clone() };
        let guests = members.iter().map(|(seat, member)| Player { seat: *seat, name: member.name.clone() });
        std::iter::once(host).chain(guests).collect()
    }

    /// A quien no se le puede escribir, sale. Los demás se enteran.
    fn tell(&self, members: &mut BTreeMap<u8, Member>, ping: bool) {
        let mut ping = ping;
        loop {
            let message = if ping { Message::Ping } else { Message::Players(self.players(members)) };
            let before = members.len();
            members.retain(|_, member| {
                let sent = member.writer.send(&message).is_ok();
                if !sent {
                    let _ = member.writer.stream.shutdown(Shutdown::Both);
                }
                sent
            });
            self.hub.keep(|seat| members.contains_key(&seat));
            if members.len() == before {
                return;
            }
            ping = false;
        }
    }

    fn serve(&self, stream: TcpStream) {
        let waiting = Waiting(&self.pending);
        let entered = self.enter(stream, waiting);
        let Some((seat, id, mut reader)) = entered else { return };
        while let Some(message) = reader.receive(SILENCE) {
            if matches!(message, Message::Bye) {
                break;
            }
        }
        let _ = reader.stream.shutdown(Shutdown::Both);
        let mut members = guard(&self.members);
        if members.get(&seat).is_some_and(|member| member.id == id) {
            members.remove(&seat);
            self.hub.keep(|other| other != seat);
            self.tell(&mut members, false);
        }
    }

    fn enter(&self, stream: TcpStream, waiting: Waiting<'_>) -> Option<(u8, usize, Reader)> {
        let (mut reader, mut writer) = channel(stream, &self.secret, true)?;
        let (version, name) = match reader.receive(HANDSHAKE)? {
            Message::Hello { version, name } => (version, name),
            Message::Media { version, seat, pass } if version == VERSION => {
                self.watch(seat, pass, reader, writer, waiting);
                return None;
            }
            _ => return None,
        };
        if version != VERSION {
            let _ = writer.send(&Message::OtherVersion);
            return None;
        }
        let mut members = guard(&self.members);
        if self.closed.load(Ordering::SeqCst) {
            return None;
        }
        let Some(seat) = (2..=self.limit).find(|seat| !members.contains_key(seat)) else {
            let _ = writer.send(&Message::Full);
            return None;
        };
        let pass = OsRng.next_u64();
        writer.send(&Message::Welcome { seat, pass }).ok()?;
        if self.hub.on() {
            writer.send(&Message::Sharing(true)).ok()?;
        }
        let id = self.entered.fetch_add(1, Ordering::SeqCst);
        members.insert(seat, Member { id, name: clean(&name), pass, writer });
        self.tell(&mut members, false);
        Some((seat, id, reader))
    }
}

/// Una sala abierta. Al soltarla se cierra y los invitados se enteran.
pub struct Room {
    shared: Arc<Shared>,
    code: String,
    listening: Option<JoinHandle<()>>,
}

impl Room {
    /// Escucha solo en esa dirección de este equipo, en un puerto que elige el sistema.
    pub fn open(address: Ipv4Addr, name: &str, players: u8) -> Result<Self> {
        if !is_local(address) {
            return Err(RoomError::NotLocal);
        }
        let listener = TcpListener::bind((address, 0)).map_err(failed)?;
        listener.set_nonblocking(true).map_err(failed)?;
        let port = listener.local_addr().map_err(failed)?.port();
        let mut secret = [0; SECRET];
        OsRng.fill_bytes(&mut secret);
        let shared = Arc::new(Shared {
            secret,
            name: clean(name),
            limit: players.clamp(2, MAX_PLAYERS),
            closed: AtomicBool::new(false),
            pending: AtomicUsize::new(0),
            entered: AtomicUsize::new(0),
            members: Mutex::default(),
            hub: media::Hub::default(),
        });
        let listening = {
            let shared = shared.clone();
            thread::Builder::new().name("tessel-sala".into()).spawn(move || listen(&listener, &shared)).map_err(failed)?
        };
        Ok(Self { code: encode(SocketAddrV4::new(address, port), &secret), shared, listening: Some(listening) })
    }

    /// Quien lo tenga puede entrar mientras la sala siga abierta.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// Quién está, empezando por quien invita.
    pub fn players(&self) -> Vec<Player> {
        self.shared.players(&guard(&self.shared.members))
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        {
            let mut members = guard(&self.shared.members);
            self.shared.closed.store(true, Ordering::SeqCst);
            members.values_mut().for_each(|member| member.writer.close());
            members.clear();
            self.shared.hub.stop();
        }
        // Al terminar deja de escuchar.
        if let Some(listening) = self.listening.take() {
            let _ = listening.join();
        }
    }
}

fn listen(listener: &TcpListener, shared: &Arc<Shared>) {
    let mut pinged = Instant::now();
    while !shared.closed.load(Ordering::SeqCst) {
        if pinged.elapsed() >= PING_EVERY {
            shared.tell(&mut guard(&shared.members), true);
            pinged = Instant::now();
        }
        let Ok((stream, from)) = listener.accept() else {
            thread::sleep(TICK);
            continue;
        };
        let local = matches!(from, SocketAddr::V4(from) if is_local(*from.ip()));
        // En Windows hereda no esperar.
        if !local || shared.pending.load(Ordering::SeqCst) >= MAX_PENDING || stream.set_nonblocking(false).is_err() {
            continue;
        }
        shared.pending.fetch_add(1, Ordering::SeqCst);
        let serving = shared.clone();
        if thread::Builder::new().name("tessel-invitado".into()).spawn(move || serving.serve(stream)).is_err() {
            shared.pending.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

// ---- Quien entra

#[derive(Default)]
struct Seen {
    players: Vec<Player>,
    sharing: bool,
    end: Option<End>,
}

/// Un lugar en la sala de otro. Al soltarlo se sale.
pub struct Guest {
    seat: u8,
    pass: u64,
    address: SocketAddrV4,
    secret: Secret,
    seen: Arc<Mutex<Seen>>,
    writer: Arc<Mutex<Writer>>,
    /// Por dónde se llega, si la sala es de un amigo que no está en esta red.
    pub(crate) tunnel: Option<crate::online::Tunnel>,
}

impl Guest {
    /// Espera la respuesta: no se llama desde el hilo de la ventana.
    pub fn join(code: &str, name: &str) -> Result<Self> {
        let (address, secret) = decode(code)?;
        let stream = TcpStream::connect_timeout(&address.into(), HANDSHAKE).map_err(|_| RoomError::Unreachable)?;
        let (mut reader, mut writer) = channel(stream, &secret, false).ok_or(RoomError::Refused)?;
        writer.send(&Message::Hello { version: VERSION, name: clean(name) })?;
        let (seat, pass) = match reader.receive(HANDSHAKE) {
            Some(Message::Welcome { seat, pass }) => (seat, pass),
            Some(Message::Full) => return Err(RoomError::Full),
            Some(Message::OtherVersion) => return Err(RoomError::OtherVersion),
            _ => return Err(RoomError::Refused),
        };
        let guest = Self { seat, pass, address, secret, seen: Arc::default(), writer: Arc::new(Mutex::new(writer)), tunnel: None };
        let (seen, writer) = (guest.seen.clone(), guest.writer.clone());
        thread::Builder::new()
            .name("tessel-sala".into())
            .spawn(move || {
                let end = follow(&mut reader, &seen, &writer);
                guard(&seen).end = Some(end);
                let _ = reader.stream.shutdown(Shutdown::Both);
            })
            .map_err(failed)?;
        Ok(guest)
    }

    pub fn seat(&self) -> u8 {
        self.seat
    }

    /// Los últimos que dijo quien invita.
    pub fn players(&self) -> Vec<Player> {
        guard(&self.seen).players.clone()
    }

    /// `None` mientras siga en la sala.
    pub fn end(&self) -> Option<End> {
        guard(&self.seen).end
    }
}

impl Drop for Guest {
    fn drop(&mut self) {
        guard(&self.writer).close();
    }
}

fn follow(reader: &mut Reader, seen: &Mutex<Seen>, writer: &Mutex<Writer>) -> End {
    loop {
        match reader.receive(SILENCE) {
            Some(Message::Players(players)) => {
                // Quien invita ya los limpia, pero puede ser otro programa.
                let players = players.into_iter().take(MAX_PLAYERS.into());
                guard(seen).players = players.map(|player| Player { name: clean(&player.name), ..player }).collect();
            }
            Some(Message::Sharing(on)) => guard(seen).sharing = on,
            Some(Message::Ping) if guard(writer).send(&Message::Ping).is_ok() => {}
            Some(Message::Bye) => return End::Closed,
            _ => return End::Lost,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: Ipv4Addr = Ipv4Addr::LOCALHOST;

    #[test]
    fn a_network_without_a_gateway_still_has_an_address() {
        let [public, own, linked] = [[8, 8, 8, 8], [192, 168, 1, 7], [169, 254, 1, 2]].map(Ipv4Addr::from);
        assert_eq!(preferred(vec![HERE, public, linked, own]), Some(own));
        assert_eq!(preferred(vec![linked]), Some(linked));
        assert_eq!(preferred(vec![HERE, public]), None);
        // La que da la ruta es una de las de este equipo.
        #[cfg(windows)]
        if let Some(ip) = address_by_route() {
            assert!(own_addresses().contains(&ip), "{ip} {:?}", own_addresses());
        }
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !done() {
            assert!(Instant::now() < end, "no pasó: {what}");
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn names(players: &[Player]) -> Vec<(u8, &str)> {
        players.iter().map(|player| (player.seat, player.name.as_str())).collect()
    }

    #[test]
    fn a_code_survives_being_dictated() {
        let address = SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 20), 50123);
        let secret = [255, 0, 1, 2, 3, 4, 5, 6, 7, 254];
        let code = encode(address, &secret);
        assert_eq!(code.len(), 31);
        assert_eq!(decode(&code), Ok((address, secret)));
        let dictated = code.to_lowercase().replace('-', " ").replace('0', "o").replace('1', "l");
        assert_eq!(decode(&dictated), Ok((address, secret)));
        for bad in ["", "hola", &code[1..], &format!("{code}0"), &format!("Z{}", &code[1..]), &code.replace('-', "U")] {
            assert_eq!(decode(bad), Err(RoomError::BadCode), "{bad}");
        }
        // Un código no puede mandar a nadie fuera de su red.
        let outside = encode(SocketAddrV4::new(Ipv4Addr::new(8, 8, 8, 8), 443), &secret);
        assert_eq!(decode(&outside), Err(RoomError::NotLocal));
        assert!(matches!(Room::open(Ipv4Addr::UNSPECIFIED, "Ana", 4), Err(RoomError::NotLocal)));
    }

    #[test]
    fn guests_come_and_go_and_everyone_sees_who_is_in() {
        let room = Room::open(HERE, "Ana", 3).unwrap();
        let beto = Guest::join(room.code(), "  Beto\n").unwrap();
        let caro = Guest::join(room.code(), "Caro").unwrap();
        assert_eq!((beto.seat(), caro.seat()), (2, 3));
        let all = [(1, "Ana"), (2, "Beto"), (3, "Caro")];
        assert_eq!(names(&room.players()), all);
        until("todos se ven", || names(&beto.players()) == all && names(&caro.players()) == all);
        assert_eq!(Guest::join(room.code(), "Dani").err(), Some(RoomError::Full));

        // Queda libre su lugar, y el siguiente lo toma.
        drop(beto);
        until("Beto sale", || names(&caro.players()) == [(1, "Ana"), (3, "Caro")]);
        assert_eq!(names(&room.players()), [(1, "Ana"), (3, "Caro")]);
        let dani = Guest::join(room.code(), "Dani").unwrap();
        assert_eq!((dani.seat(), dani.end()), (2, None));

        let code = room.code().to_owned();
        drop(room);
        until("la sala se cierra", || [&caro, &dani].iter().all(|guest| guest.end() == Some(End::Closed)));
        assert_eq!(Guest::join(&code, "Eli").err(), Some(RoomError::Unreachable));
    }

    #[test]
    fn without_the_secret_nobody_gets_in_or_learns_who_is_there() {
        let room = Room::open(HERE, "Ana", 4).unwrap();
        let (address, mut secret) = decode(room.code()).unwrap();
        secret[0] ^= 1;
        assert_eq!(Guest::join(&encode(address, &secret), "Intruso").err(), Some(RoomError::Refused));
        // Quien habla sin cifrar solo recibe la parte al azar.
        let mut stream = TcpStream::connect(address).unwrap();
        stream.write_all(&[7; 200]).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut seen = Vec::new();
        let _ = stream.read_to_end(&mut seen);
        assert_eq!(seen.len(), 16);
        assert_eq!(names(&room.players()), [(1, "Ana")]);
        // Y la sala sigue.
        assert!(Guest::join(room.code(), "Beto").is_ok());
    }

    #[test]
    fn a_repeated_message_is_rejected() {
        let listener = TcpListener::bind((HERE, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let guest = thread::spawn(move || channel(TcpStream::connect(address).unwrap(), &[1; SECRET], false).unwrap());
        let (mut reader, _keep) = channel(listener.accept().unwrap().0, &[1; SECRET], true).unwrap();
        let (_other, mut writer) = guest.join().unwrap();
        writer.send(&Message::Ping).unwrap();
        writer.seal.count = 0;
        writer.send(&Message::Ping).unwrap();
        assert!(matches!(reader.receive(HANDSHAKE), Some(Message::Ping)));
        assert!(reader.receive(HANDSHAKE).is_none());
    }

    #[test]
    fn a_full_waiting_line_empties_by_itself() {
        let room = Room::open(HERE, "Ana", 4).unwrap();
        let address = decode(room.code()).unwrap().0;
        let silent: Vec<_> = (0..MAX_PENDING).map(|_| TcpStream::connect(address).unwrap()).collect();
        until("la fila se llena", || room.shared.pending.load(Ordering::SeqCst) == MAX_PENDING);
        until("se vacía sola", || room.shared.pending.load(Ordering::SeqCst) == 0);
        assert!(Guest::join(room.code(), "Beto").is_ok());
        drop(silent);
    }

    #[test]
    fn a_guest_does_not_trust_the_names_it_is_told() {
        let listener = TcpListener::bind((HERE, 0)).unwrap();
        let SocketAddr::V4(address) = listener.local_addr().unwrap() else { panic!("no es IPv4") };
        let host = thread::spawn(move || {
            let (mut reader, mut writer) = channel(listener.accept().unwrap().0, &[1; SECRET], true).unwrap();
            assert!(matches!(reader.receive(HANDSHAKE), Some(Message::Hello { .. })));
            let player = |seat| Player { seat, name: format!("Ana\n\u{202e}{seat}") };
            writer.send(&Message::Welcome { seat: 2, pass: 0 }).unwrap();
            writer.send(&Message::Players((1..=50).map(player).collect())).unwrap();
            (reader, writer)
        });
        let guest = Guest::join(&encode(address, &[1; SECRET]), "Beto").unwrap();
        let _keep = host.join().unwrap();
        until("la lista", || !guest.players().is_empty());
        let players = guest.players();
        assert_eq!((players.len(), players[1].name.as_str()), (usize::from(MAX_PLAYERS), "Ana2"));
    }

    #[test]
    fn names_are_shown_without_tricks() {
        assert_eq!(clean(" Ana\r\n\u{202e}María "), "AnaMaría");
        assert_eq!(clean("\u{200b}\n"), "?");
        assert_eq!(clean(&"ñ".repeat(100)).chars().count(), MAX_NAME);
    }
}
