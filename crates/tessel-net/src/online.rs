//! Los amigos, y jugar con ellos aunque no estén en la misma casa.
//!
//! Cada equipo tiene una clave propia, y su parte pública es su código de amigo: no hay cuentas ni un
//! servidor de TesselGG. La conexión la hace iroh: directa entre los dos equipos si se puede, y si no, por
//! un repetidor público suyo, que solo ve datos cifrados. Para encontrarse, publica ahí qué repetidor usa
//! este equipo, sin su dirección.
//!
//! Nada de esto pasa hasta que alguien se conecta, y a quien no es amigo no se le dice nada.
//! Una invitación lleva el código de la sala. Con ella se abre un túnel hasta la sala de siempre
//! ([`crate::room`]), que sigue pidiendo su secreto.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    fs::File,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

pub use iroh::EndpointId;
use iroh::{
    Endpoint, SecretKey,
    address_lookup::memory::MemoryLookup,
    endpoint::{Connection, QuicTransportConfig, RecvStream, RelayMode, SendStream, VarInt, presets},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tessel_core::safe_store::{load_toml, lock_file, save_toml};
use tokio::{
    net::{TcpListener, TcpStream},
    runtime::Runtime,
    sync::{Notify, Semaphore, watch},
    task::JoinHandle,
    time::timeout,
};

use crate::room::{ALPHABET, Guest, RoomError, clean, decode, encode, guard, values};

/// Cambian con cualquier cambio que no entienda la versión anterior.
const TALK: &[u8] = b"tesselgg/amigos/1";
const ROOM: &[u8] = b"tesselgg/sala/1";
/// Cada cuánto se pregunta a un amigo cómo está.
const EVERY: Duration = Duration::from_secs(20);
const ANSWER: Duration = Duration::from_secs(10);
/// Encontrar a alguien al otro lado de internet tarda más que hablarle.
const REACH: Duration = Duration::from_secs(20);
const GOODBYE: Duration = Duration::from_secs(2);
/// Si se acaba de desconectar, puede seguir despidiéndose.
const LEAVING: Duration = Duration::from_secs(4);
const MAX_CARD: usize = 1024;
const MAX_FRIENDS: usize = 200;
/// Solicitudes sin contestar que se guardan. Son de cualquiera que tenga el código.
const MAX_REQUESTS: usize = 20;
/// Rechazados que se recuerdan. Después se olvida al más antiguo, que podría volver a pedirlo.
const MAX_IGNORED: usize = 500;
/// Conexiones de quien no es amigo.
const MAX_STRANGERS: usize = 32;
/// Lo que puede ir en camino por un túnel. Más solo retrasaría la imagen cuando la red no da.
const WINDOW: u32 = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OnlineError {
    /// No es un código de amigo, o se copió mal.
    BadCode,
    /// Es el propio.
    Yourself,
    /// No caben más.
    TooMany,
    /// Otra ventana de TesselGG ya está conectada.
    InUse,
    /// La lista o la clave estaban dañadas y se apartaron en este archivo. La próxima vez se empieza de
    /// cero.
    Damaged(String),
    Failed(String),
}

impl fmt::Display for OnlineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadCode => f.write_str("El código de amigo no es válido"),
            Self::Yourself => f.write_str("Es tu propio código"),
            Self::TooMany => f.write_str("No caben más amigos"),
            Self::InUse => f.write_str("Otra ventana ya está conectada"),
            Self::Damaged(aside) => write!(f, "Los datos de amigos estaban dañados; quedaron en {aside}"),
            Self::Failed(error) => f.write_str(error),
        }
    }
}

impl std::error::Error for OnlineError {}

type Result<T> = std::result::Result<T, OnlineError>;

fn failed(error: impl fmt::Display) -> OnlineError {
    OnlineError::Failed(error.to_string())
}

// ---- Lo que se guarda

#[derive(Clone, Default, Serialize, Deserialize)]
struct Identity {
    /// Quien la tenga puede hacerse pasar por este equipo.
    #[serde(deserialize_with = "read_secret")]
    secret: String,
}

fn read_secret<'de, D: serde::Deserializer<'de>>(reader: D) -> std::result::Result<String, D::Error> {
    let secret = String::deserialize(reader)?;
    if from_hex(&secret).is_none() {
        return Err(serde::de::Error::custom("La clave no es válida"));
    }
    Ok(secret)
}

#[derive(Clone, Serialize, Deserialize)]
struct Friend {
    id: EndpointId,
    /// El último que dijo. Vacío hasta que acepta.
    #[serde(default)]
    name: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    /// Conectarse solo al abrir la aplicación.
    connect: bool,
    friends: Vec<Friend>,
    /// A quien se rechazó o se quitó: sus solicitudes no vuelven a salir.
    ignored: Vec<EndpointId>,
}

fn friends_file(folder: &Path) -> PathBuf {
    folder.join("amigos.toml")
}

/// Lo dañado no se toma por vacío sin decirlo.
fn load<T: serde::de::DeserializeOwned + Default>(file: &Path) -> Result<T> {
    let loaded = load_toml::<T>(file).map_err(failed)?;
    match loaded.warning_notice {
        Some(notice) => Err(OnlineError::Damaged(notice.aside.display().to_string())),
        None => Ok(loaded.value),
    }
}

fn identity(folder: &Path) -> Result<SecretKey> {
    let file = folder.join("identidad.toml");
    let saved: Identity = load(&file)?;
    if let Some(bytes) = from_hex(&saved.secret) {
        return Ok(SecretKey::from_bytes(&bytes));
    }
    let key = SecretKey::generate();
    let secret = key.to_bytes().iter().map(|byte| format!("{byte:02x}")).collect();
    save_toml(&file, &Identity { secret }).map_err(failed)?;
    Ok(key)
}

fn from_hex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.bytes().all(|letter| letter.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(bytes)
}

/// Si la última vez se quedó conectado.
pub fn connects_by_itself(folder: &Path) -> bool {
    let Ok(raw) = std::fs::read(friends_file(folder)) else { return false };
    // Si está dañado, al conectar se dice. Aquí no se aparta: nadie se enteraría.
    let saved = std::str::from_utf8(&raw).ok().and_then(|raw| toml::from_str::<Saved>(raw).ok());
    saved.is_none_or(|saved| saved.connect)
}

// ---- Código de amigo

fn check(id: &EndpointId) -> [u8; 3] {
    let sum = Sha256::new().chain_update(b"tesselgg amigo 1").chain_update(id.as_bytes()).finalize();
    [sum[0], sum[1], sum[2]]
}

/// 32 bytes de la clave y 3 para notar un error: 56 letras justas.
fn friend_code(id: &EndpointId) -> String {
    let (mut letters, mut bits, mut have) = (Vec::new(), 0u32, 0);
    for byte in id.as_bytes().iter().chain(&check(id)) {
        bits = bits << 8 | u32::from(*byte);
        have += 8;
        while have >= 5 {
            have -= 5;
            letters.push(ALPHABET[(bits >> have & 31) as usize]);
        }
    }
    let groups: Vec<_> = letters.chunks(8).map(String::from_utf8_lossy).collect();
    groups.join("-")
}

fn read_friend_code(code: &str) -> Result<EndpointId> {
    let (mut bytes, mut bits, mut have) = (Vec::new(), 0u32, 0);
    for value in values(code) {
        bits = bits << 5 | u32::from(value.ok_or(OnlineError::BadCode)?);
        have += 5;
        if have >= 8 {
            have -= 8;
            bytes.push((bits >> have) as u8);
        }
        if bytes.len() > 35 {
            return Err(OnlineError::BadCode);
        }
    }
    if bytes.len() != 35 || have != 0 {
        return Err(OnlineError::BadCode);
    }
    let mut key = [0; 32];
    key.copy_from_slice(&bytes[..32]);
    let id = EndpointId::from_bytes(&key).map_err(|_| OnlineError::BadCode)?;
    if bytes[32..] == check(&id) { Ok(id) } else { Err(OnlineError::BadCode) }
}

// ---- Lo que se dicen

/// Cómo está quien habla. `room` es el código de su sala, solo si invitó a quien lo lee.
#[derive(Serialize, Deserialize)]
struct Card {
    name: String,
    room: Option<String>,
}

#[derive(Serialize, Deserialize)]
enum Reply {
    Friend(Card),
    /// Todavía no te acepta, o no quiere. No dice cuál.
    Stranger,
}

async fn send<T: Serialize>(stream: &mut SendStream, message: &T) -> Option<()> {
    stream.write_all(&serde_json::to_vec(message).ok()?).await.ok()?;
    stream.finish().ok()
}

async fn receive<T: for<'a> Deserialize<'a>>(stream: &mut RecvStream) -> Option<T> {
    serde_json::from_slice(&stream.read_to_end(MAX_CARD).await.ok()?).ok()
}

// ---- Lo que se sabe ahora

struct Live {
    seen: Instant,
    /// También me tiene de amigo.
    mutual: bool,
    room: Option<String>,
    /// Sin repetidor de por medio.
    direct: bool,
}

struct State {
    name: String,
    saved: Saved,
    live: BTreeMap<EndpointId, Live>,
    requests: BTreeMap<EndpointId, String>,
    /// El código de la sala propia, mientras esté abierta.
    hosting: Option<String>,
    invited: BTreeSet<EndpointId>,
    /// Quien pregunta a cada amigo, y cómo despertarlo.
    asking: BTreeMap<EndpointId, (JoinHandle<()>, Arc<Notify>)>,
}

impl State {
    fn is_friend(&self, id: &EndpointId) -> bool {
        self.saved.friends.iter().any(|friend| friend.id == *id)
    }

    fn card_for(&self, id: &EndpointId) -> Card {
        let room = self.hosting.clone().filter(|_| self.invited.contains(id));
        Card { name: self.name.clone(), room }
    }

    /// Lo que dice un amigo de sí mismo. Devuelve si cambió su nombre, que se guarda.
    fn heard(&mut self, id: EndpointId, card: Card, direct: Option<bool>) -> bool {
        // Un código que no se entiende es como no invitar.
        let room = card.room.filter(|room| decode(room).is_ok());
        let direct = direct.unwrap_or_else(|| self.live.get(&id).is_some_and(|live| live.direct));
        self.live.insert(id, Live { seen: Instant::now(), mutual: true, room, direct });
        let name = clean(&card.name);
        match self.saved.friends.iter_mut().find(|friend| friend.id == id) {
            Some(friend) if friend.name != name => {
                friend.name = name;
                true
            }
            _ => false,
        }
    }
}

struct Shared {
    file: PathBuf,
    state: Mutex<State>,
    /// Cambia al quitar a un amigo: sus conexiones se cortan.
    removed: watch::Sender<u64>,
    strangers: Semaphore,
}

impl Shared {
    fn save(&self, state: &State) -> Result<()> {
        save_toml(&self.file, &state.saved).map_err(failed)
    }

    /// Responde a quien pregunta. A un desconocido no le dice ni el nombre.
    fn answer(&self, id: EndpointId, card: Card) -> Reply {
        let mut state = guard(&self.state);
        if state.is_friend(&id) {
            if state.heard(id, card, None) {
                let _ = self.save(&state);
            }
            return Reply::Friend(state.card_for(&id));
        }
        let known = state.requests.contains_key(&id);
        if !state.saved.ignored.contains(&id) && (known || state.requests.len() < MAX_REQUESTS) {
            state.requests.insert(id, clean(&card.name));
        }
        Reply::Stranger
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Offline,
    /// Está conectado, pero todavía no te acepta.
    Asked,
    /// `direct`: sin repetidor de por medio.
    Online { direct: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FriendView {
    pub id: EndpointId,
    /// Vacío si nunca lo ha dicho.
    pub name: String,
    pub presence: Presence,
    /// Te invita a su sala.
    pub invites: bool,
    /// Lo invitaste a la tuya.
    pub invited: bool,
}

impl FriendView {
    /// Para distinguirlo mientras no se sepa cómo se llama.
    pub fn short(&self) -> String {
        short(&self.id)
    }
}

pub fn short(id: &EndpointId) -> String {
    friend_code(id).chars().take(8).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overview {
    /// Primero quien está conectado.
    pub friends: Vec<FriendView>,
    pub requests: Vec<(EndpointId, String)>,
}

/// Hasta dónde se llega.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Internet,
    /// Solo por el repetidor, aunque se pueda directo. Para probarlo.
    RelayOnly,
    /// Solo entre los de este mismo programa. Para las pruebas: no sale a la red.
    SameProcess,
}

static NEARBY: LazyLock<MemoryLookup> = LazyLock::new(MemoryLookup::new);

/// Este equipo, conectado. Al soltarlo se desconecta, y puede esperar a la red.
pub struct Online {
    endpoint: Endpoint,
    shared: Arc<Shared>,
    code: String,
    /// `Some` hasta que se suelta.
    runtime: Option<Runtime>,
    _only_one: File,
}

impl Online {
    /// Puede tardar: no se llama desde el hilo de la ventana.
    pub fn start(folder: &Path, name: &str, reach: Reach) -> Result<Self> {
        let only_one = lock_file(&folder.join("conectado.lock"), LEAVING)
            .map_err(|error| if error.kind() == std::io::ErrorKind::TimedOut { OnlineError::InUse } else { failed(error) })?;
        let key = identity(folder)?;
        let file = friends_file(folder);
        let mut saved: Saved = load(&file)?;
        saved.friends.retain(|friend| friend.id != key.public());
        saved.friends.truncate(MAX_FRIENDS);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("tessel-amigos")
            .enable_all()
            .build()
            .map_err(failed)?;
        let code = friend_code(&key.public());
        let endpoint = runtime.block_on(bind(key, reach)).map_err(failed)?;
        let state = State {
            name: clean(name),
            live: BTreeMap::new(),
            requests: BTreeMap::new(),
            hosting: None,
            invited: BTreeSet::new(),
            asking: BTreeMap::new(),
            saved: Saved { connect: true, ..saved },
        };
        let shared = Arc::new(Shared { file, state: Mutex::new(state), removed: watch::Sender::new(0), strangers: Semaphore::new(MAX_STRANGERS) });
        let online = Self { endpoint, shared, code, runtime: Some(runtime), _only_one: only_one };
        let ids: Vec<_> = {
            let state = guard(&online.shared.state);
            online.shared.save(&state)?;
            state.saved.friends.iter().map(|friend| friend.id).collect()
        };
        online.spawn(listen(online.endpoint.clone(), online.shared.clone()));
        ids.into_iter().for_each(|id| online.ask(id));
        Ok(online)
    }

    /// La próxima vez no se conecta solo.
    pub fn forget_connection(&self) -> Result<()> {
        let mut state = guard(&self.shared.state);
        state.saved.connect = false;
        self.shared.save(&state)
    }

    fn spawn(&self, task: impl Future<Output = ()> + Send + 'static) -> Option<JoinHandle<()>> {
        self.runtime.as_ref().map(|runtime| runtime.spawn(task))
    }

    fn ask(&self, id: EndpointId) {
        let wake = Arc::new(Notify::new());
        let task = self.spawn(keep_asking(self.endpoint.clone(), self.shared.clone(), id, wake.clone()));
        if let Some(task) = task
            && let Some((old, _)) = guard(&self.shared.state).asking.insert(id, (task, wake))
        {
            old.abort();
        }
    }

    /// El código que se le pasa a un amigo. No cambia.
    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn set_name(&self, name: &str) {
        guard(&self.shared.state).name = clean(name);
    }

    pub fn overview(&self) -> Overview {
        let state = guard(&self.shared.state);
        let mut friends: Vec<_> = state.saved.friends.iter().map(|friend| {
            let live = state.live.get(&friend.id);
            FriendView {
                id: friend.id,
                name: friend.name.clone(),
                presence: match live {
                    None => Presence::Offline,
                    Some(live) if live.mutual => Presence::Online { direct: live.direct },
                    Some(_) => Presence::Asked,
                },
                invites: live.is_some_and(|live| live.room.is_some()),
                invited: state.hosting.is_some() && state.invited.contains(&friend.id),
            }
        }).collect();
        friends.sort_by_cached_key(|friend| {
            (!matches!(friend.presence, Presence::Online { .. }), friend.name.is_empty(), friend.name.to_lowercase())
        });
        Overview { friends, requests: state.requests.iter().map(|(id, name)| (*id, name.clone())).collect() }
    }

    /// Guarda a quien tiene ese código y le manda la solicitud. Si ya la había mandado, quedan de amigos.
    pub fn add(&self, code: &str) -> Result<()> {
        self.befriend(read_friend_code(code)?)
    }

    pub fn accept(&self, id: EndpointId) -> Result<()> {
        self.befriend(id)
    }

    fn befriend(&self, id: EndpointId) -> Result<()> {
        if id == self.endpoint.id() {
            return Err(OnlineError::Yourself);
        }
        {
            let mut state = guard(&self.shared.state);
            if state.is_friend(&id) {
                return Ok(());
            }
            if state.saved.friends.len() >= MAX_FRIENDS {
                return Err(OnlineError::TooMany);
            }
            let before = state.saved.clone();
            let name = state.requests.get(&id).cloned().unwrap_or_default();
            state.saved.friends.push(Friend { id, name });
            state.saved.ignored.retain(|ignored| *ignored != id);
            if let Err(error) = self.shared.save(&state) {
                state.saved = before;
                return Err(error);
            }
            state.requests.remove(&id);
        }
        self.ask(id);
        Ok(())
    }

    /// Rechaza su solicitud. No se le avisa.
    pub fn reject(&self, id: EndpointId) -> Result<()> {
        self.ignore(id)
    }

    /// Deja de ser amigo: ya no ve si estás, y si estaba en tu sala, sale.
    pub fn remove(&self, id: EndpointId) -> Result<()> {
        self.ignore(id)
    }

    fn ignore(&self, id: EndpointId) -> Result<()> {
        let mut state = guard(&self.shared.state);
        let before = state.saved.clone();
        state.saved.friends.retain(|friend| friend.id != id);
        if !state.saved.ignored.contains(&id) {
            state.saved.ignored.push(id);
            let extra = state.saved.ignored.len().saturating_sub(MAX_IGNORED);
            state.saved.ignored.drain(..extra);
        }
        if let Err(error) = self.shared.save(&state) {
            state.saved = before;
            return Err(error);
        }
        state.requests.remove(&id);
        state.live.remove(&id);
        state.invited.remove(&id);
        if let Some((task, _)) = state.asking.remove(&id) {
            task.abort();
        }
        drop(state);
        self.shared.removed.send_modify(|times| *times += 1);
        Ok(())
    }

    /// La sala propia, o `None` al cerrarla: las invitaciones dejan de servir.
    pub fn host(&self, code: Option<&str>) {
        let mut state = guard(&self.shared.state);
        state.hosting = code.map(str::to_owned);
        for id in std::mem::take(&mut state.invited) {
            if let Some((_, wake)) = state.asking.get(&id) {
                wake.notify_one();
            }
        }
    }

    /// Se entera enseguida si está conectado.
    pub fn invite(&self, id: EndpointId) {
        let mut state = guard(&self.shared.state);
        if state.hosting.is_some() && state.is_friend(&id) {
            state.invited.insert(id);
            if let Some((_, wake)) = state.asking.get(&id) {
                wake.notify_one();
            }
        }
    }

    /// Entra en la sala a la que invita ese amigo. Espera a la red.
    pub fn join(&self, id: EndpointId, name: &str) -> std::result::Result<Guest, RoomError> {
        let room = guard(&self.shared.state).live.get(&id).and_then(|live| live.room.clone());
        let (_, secret) = decode(&room.ok_or(RoomError::Refused)?)?;
        let runtime = self.runtime.as_ref().ok_or(RoomError::Unreachable)?;
        let (address, tunnel) = runtime.block_on(open_tunnel(&self.endpoint, id))?;
        let mut guest = Guest::join(&encode(address, &secret), name)?;
        guest.tunnel = Some(tunnel);
        Ok(guest)
    }
}

impl Drop for Online {
    fn drop(&mut self) {
        let Some(runtime) = self.runtime.take() else { return };
        for (task, _) in std::mem::take(&mut guard(&self.shared.state).asking).into_values() {
            task.abort();
        }
        // Los amigos se enteran enseguida en vez de esperar a que no conteste.
        let _ = runtime.block_on(async { timeout(GOODBYE, self.endpoint.close()).await });
        runtime.shutdown_background();
    }
}

async fn bind(key: SecretKey, reach: Reach) -> std::result::Result<Endpoint, String> {
    let builder = match reach {
        Reach::Internet => Endpoint::builder(presets::N0),
        Reach::RelayOnly => Endpoint::builder(presets::N0).clear_ip_transports(),
        Reach::SameProcess => Endpoint::builder(presets::Minimal)
            .relay_mode(RelayMode::Disabled)
            .address_lookup(NEARBY.clone())
            .clear_ip_transports()
            .bind_addr("127.0.0.1:0")
            .map_err(|error| error.to_string())?,
    };
    let transport = QuicTransportConfig::builder()
        .max_concurrent_bidi_streams(VarInt::from_u32(16))
        .max_concurrent_uni_streams(VarInt::from_u32(0))
        .stream_receive_window(VarInt::from_u32(WINDOW))
        .send_window(u64::from(WINDOW) * 2)
        .build();
    let endpoint = builder
        .secret_key(key)
        .alpns(vec![TALK.to_vec(), ROOM.to_vec()])
        .transport_config(transport)
        .bind()
        .await
        .map_err(|error| error.to_string())?;
    if reach == Reach::SameProcess {
        NEARBY.set_endpoint_info(endpoint.addr());
    }
    Ok(endpoint)
}

fn is_direct(connection: &Connection) -> bool {
    connection.paths().iter().any(|path| path.is_selected() && path.is_ip())
}

async fn keep_asking(endpoint: Endpoint, shared: Arc<Shared>, id: EndpointId, wake: Arc<Notify>) {
    let mut talking: Option<Connection> = None;
    loop {
        let connection = match talking.take().filter(|connection| connection.close_reason().is_none()) {
            Some(connection) => Some(connection),
            None => timeout(REACH, endpoint.connect(id, TALK)).await.ok().and_then(|connected| connected.ok()),
        };
        let mut reply = None;
        if let Some(connection) = &connection {
            let card = guard(&shared.state).card_for(&id);
            reply = timeout(ANSWER, async {
                let (mut to, mut from) = connection.open_bi().await.ok()?;
                send(&mut to, &card).await?;
                receive::<Reply>(&mut from).await
            })
            .await
            .ok()
            .flatten();
        }
        {
            let mut state = guard(&shared.state);
            if !state.is_friend(&id) {
                return;
            }
            match reply {
                Some(Reply::Friend(card)) => {
                    let direct = connection.as_ref().map(is_direct);
                    if state.heard(id, card, direct) {
                        let _ = shared.save(&state);
                    }
                    talking = connection;
                }
                Some(Reply::Stranger) => {
                    state.live.insert(id, Live { seen: Instant::now(), mutual: false, room: None, direct: false });
                    talking = connection;
                }
                // Puede que él sí haya preguntado hace poco.
                None if state.live.get(&id).is_some_and(|live| live.seen.elapsed() < EVERY + ANSWER) => {}
                None => {
                    state.live.remove(&id);
                }
            }
        }
        let gone = async {
            match &talking {
                Some(connection) => _ = connection.closed().await,
                None => std::future::pending().await,
            }
        };
        let left = tokio::select! {
            () = tokio::time::sleep(EVERY) => false,
            () = wake.notified() => false,
            () = gone => true,
        };
        if left {
            guard(&shared.state).live.remove(&id);
        }
    }
}

async fn listen(endpoint: Endpoint, shared: Arc<Shared>) {
    while let Some(incoming) = endpoint.accept().await {
        let shared = shared.clone();
        tokio::spawn(async move {
            let Ok(accepting) = incoming.accept() else { return };
            let Ok(Ok(connection)) = timeout(ANSWER, accepting).await else { return };
            let mut removed = shared.removed.subscribe();
            let id = connection.remote_id();
            let friend = || guard(&shared.state).is_friend(&id);
            let serving = async {
                match connection.alpn() {
                    TALK if friend() => talk(&connection, &shared, id).await,
                    TALK => {
                        if let Ok(_place) = shared.strangers.try_acquire() {
                            talk(&connection, &shared, id).await;
                        }
                    }
                    ROOM if friend() => let_in(&connection, &shared, id).await,
                    _ => {}
                }
            };
            let cut = async {
                while removed.changed().await.is_ok() && friend() {}
            };
            tokio::select! {
                () = serving => {}
                () = cut => {}
            }
            connection.close(VarInt::from_u32(0), b"");
        });
    }
}

/// Una pregunta tras otra, nunca varias a la vez.
async fn talk(connection: &Connection, shared: &Shared, id: EndpointId) {
    while let Ok((mut to, mut from)) = connection.accept_bi().await {
        let answered = timeout(ANSWER, async {
            let card = receive::<Card>(&mut from).await?;
            send(&mut to, &shared.answer(id, card)).await
        });
        if !matches!(answered.await, Ok(Some(()))) {
            return;
        }
    }
}

// ---- El túnel hasta la sala

/// Solo un amigo invitado llega a la sala, y solo a ella.
async fn let_in(connection: &Connection, shared: &Shared, id: EndpointId) {
    while let Ok((to, from)) = connection.accept_bi().await {
        let room = {
            let state = guard(&shared.state);
            state.hosting.clone().filter(|_| state.is_friend(&id) && state.invited.contains(&id))
        };
        let Some((address, _)) = room.and_then(|room| decode(&room).ok()) else { return };
        tokio::spawn(async move {
            if let Ok(Ok(stream)) = timeout(ANSWER, TcpStream::connect(address)).await {
                carry(stream, to, from).await;
            }
        });
    }
}

async fn carry(mut stream: TcpStream, to: SendStream, from: RecvStream) {
    let _ = stream.set_nodelay(true);
    let _ = tokio::io::copy_bidirectional(&mut stream, &mut tokio::io::join(from, to)).await;
}

/// La sala de un amigo, puesta en este equipo como si estuviera en la misma red. Al soltarlo ya no se
/// puede entrar por aquí; lo que ya pasa termina solo.
pub struct Tunnel(JoinHandle<()>);

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn open_tunnel(endpoint: &Endpoint, id: EndpointId) -> std::result::Result<(SocketAddrV4, Tunnel), RoomError> {
    let connection = timeout(REACH, endpoint.connect(id, ROOM)).await.ok().and_then(|connected| connected.ok());
    let connection = connection.ok_or(RoomError::Unreachable)?;
    let io = |error: std::io::Error| RoomError::Failed(error.to_string());
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.map_err(io)?;
    let SocketAddr::V4(address) = listener.local_addr().map_err(io)? else { return Err(RoomError::Unreachable) };
    let accepting = tokio::spawn(async move {
        loop {
            let accepted = tokio::select! {
                accepted = listener.accept() => accepted,
                _ = connection.closed() => return,
            };
            let Ok((stream, _)) = accepted else { continue };
            let connection = connection.clone();
            tokio::spawn(async move {
                if let Ok((to, from)) = connection.open_bi().await {
                    carry(stream, to, from).await;
                }
            });
        }
    });
    Ok((address, Tunnel(accepting)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room::{End, Room, local_address};

    fn until(what: &str, limit: u64, mut done: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(limit);
        while !done() {
            assert!(Instant::now() < end, "no pasó: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn presence(online: &Online, who: &Online) -> Option<Presence> {
        online.overview().friends.iter().find(|friend| friend.id == who.endpoint.id()).map(|friend| friend.presence)
    }

    fn sees(online: &Online, who: &Online) -> bool {
        matches!(presence(online, who), Some(Presence::Online { .. }))
    }

    /// Ana manda la solicitud y Beto la acepta.
    fn befriend(ana: &Online, beto: &Online, limit: u64) {
        ana.add(&beto.code().to_lowercase()).unwrap();
        until("llega la solicitud", limit, || beto.overview().requests == [(ana.endpoint.id(), "Ana".to_owned())]);
        // Mientras no acepte, Ana solo sabe que la solicitud llegó.
        until("Ana espera", limit, || presence(ana, beto) == Some(Presence::Asked));
        assert_eq!(ana.overview().friends[0].name, "");
        beto.accept(ana.endpoint.id()).unwrap();
        until("se ven", limit, || sees(ana, beto) && sees(beto, ana));
        assert_eq!((ana.overview().friends[0].name.as_str(), beto.overview().requests.len()), ("Beto", 0));
    }

    fn play_together(ana: &Online, beto: &Online, limit: u64) {
        let room = Room::open(local_address().unwrap_or(Ipv4Addr::LOCALHOST), "Ana", 4).unwrap();
        let (a, b) = (ana.endpoint.id(), beto.endpoint.id());
        ana.host(Some(room.code()));
        assert_eq!(beto.join(a, "Beto").err(), Some(RoomError::Refused));
        ana.invite(b);
        until("llega la invitación", limit, || beto.overview().friends[0].invites);
        assert!(ana.overview().friends[0].invited);
        let guest = beto.join(a, "Beto").unwrap();
        until("los dos se ven en la sala", limit, || guest.players().len() == 2 && room.players().len() == 2);

        // La partida pasa por el mismo túnel: imagen de ida y mando de vuelta.
        let (sharing, inputs) = room.share().unwrap();
        until("Beto sabe que hay partida", limit, || guest.sharing());
        let mut watching = guest.watch().unwrap();
        until("Beto está mirando", limit, || sharing.viewers() == [2]);
        let pad = tessel_win32_ffi::xinput::XInputPad { buttons: 0x1000, ..Default::default() };
        until("llega el mando", limit, || {
            watching.pads().send(&pad);
            inputs.recv_timeout(Duration::from_millis(100)).is_ok_and(|(seat, got)| seat == 2 && got.is_some_and(|got| got.buttons == 0x1000))
        });
        sharing.sound(&[7; 300]);
        until("llega el sonido", limit, || matches!(watching.next(), Some(crate::room::Event::Sound(data)) if data == [7; 300]));

        drop((watching, sharing));
        ana.host(None);
        drop(room);
        until("la sala se cierra", limit, || guest.end() == Some(End::Closed));
        until("la invitación se va", limit, || !beto.overview().friends[0].invites);
    }

    #[test]
    fn an_invalid_identity_is_kept_aside() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("identidad.toml");
        for raw in ["", "secret = ''", "secret = 'otra'", &format!("secret = '{}'", "z".repeat(64))] {
            std::fs::write(&file, raw).unwrap();
            let Err(OnlineError::Damaged(aside)) = identity(folder.path()) else { panic!("no se dijo") };
            assert!(!file.exists());
            assert_eq!(std::fs::read_to_string(aside).unwrap(), raw);
        }
        let key = identity(folder.path()).unwrap();
        assert_eq!(identity(folder.path()).unwrap().public(), key.public());
    }

    #[test]
    fn a_damaged_friend_list_is_told_and_kept_aside() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(friends_file(folder.path()), "dañado").unwrap();
        // Mirar si se conecta solo no lo aparta: quien conecta lo tiene que decir.
        assert!(connects_by_itself(folder.path()));
        let Err(OnlineError::Damaged(aside)) = Online::start(folder.path(), "Ana", Reach::SameProcess) else {
            panic!("no se dijo");
        };
        assert_eq!(std::fs::read_to_string(aside).unwrap(), "dañado");
        assert!(Online::start(folder.path(), "Ana", Reach::SameProcess).is_ok());
    }

    #[test]
    fn a_friend_code_survives_being_copied_and_notices_mistakes() {
        let id = SecretKey::from_bytes(&[9; 32]).public();
        let code = friend_code(&id);
        assert_eq!(code.len(), 56 + 6);
        assert_eq!(read_friend_code(&code), Ok(id));
        assert_eq!(read_friend_code(&code.to_lowercase().replace('-', " \n")), Ok(id));
        let first = if code.starts_with('0') { "1" } else { "0" };
        for bad in ["", "hola", &code[1..], &format!("{code}0"), &format!("{first}{}", &code[1..]), &code.replace('-', "U")] {
            assert_eq!(read_friend_code(bad), Err(OnlineError::BadCode), "{bad}");
        }
    }

    #[test]
    fn friends_find_each_other_and_play_through_the_tunnel() {
        let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let ana = Online::start(one.path(), "Ana", Reach::SameProcess).unwrap();
        let beto = Online::start(two.path(), "Beto", Reach::SameProcess).unwrap();
        assert_eq!(ana.add(ana.code()), Err(OnlineError::Yourself));
        befriend(&ana, &beto, 40);
        play_together(&ana, &beto, 40);

        // Dos ventanas con la misma identidad se estorbarían.
        assert_eq!(Online::start(one.path(), "Ana", Reach::SameProcess).err(), Some(OnlineError::InUse));
        // Al desconectarse se nota enseguida, y al volver sigue siendo quien era.
        let code = ana.code().to_owned();
        drop(ana);
        until("Beto lo nota", 15, || beto.overview().friends[0].presence == Presence::Offline);
        assert!(connects_by_itself(one.path()));
        let ana = Online::start(one.path(), "Ana", Reach::SameProcess).unwrap();
        assert_eq!(ana.code(), code);
        until("se ven otra vez", 60, || sees(&ana, &beto) && sees(&beto, &ana));
        ana.forget_connection().unwrap();
        assert!(!connects_by_itself(one.path()));
    }

    #[test]
    fn who_is_not_a_friend_learns_nothing_and_cannot_reach_the_room() {
        let folders = [(); 2].map(|()| tempfile::tempdir().unwrap());
        let ana = Online::start(folders[0].path(), "Ana", Reach::SameProcess).unwrap();
        let malo = Online::start(folders[1].path(), "Malo", Reach::SameProcess).unwrap();
        let room = Room::open(Ipv4Addr::LOCALHOST, "Ana", 4).unwrap();
        ana.host(Some(room.code()));
        malo.add(ana.code()).unwrap();
        until("pide", 40, || ana.overview().requests.len() == 1);
        until("espera", 40, || presence(&malo, &ana) == Some(Presence::Asked));
        // Invitar a quien no es amigo no hace nada.
        ana.invite(malo.endpoint.id());
        assert!(guard(&ana.shared.state).invited.is_empty());
        // Ni siquiera se queda esperando a que el desconocido abra un canal.
        malo.runtime.as_ref().unwrap().block_on(async {
            let connection = malo.endpoint.connect(ana.endpoint.id(), ROOM).await.unwrap();
            timeout(Duration::from_secs(2), connection.closed()).await.expect("no se cerró");
        });
        // Aunque supiera el código de la sala, el túnel no lo deja llegar.
        guard(&malo.shared.state).live.get_mut(&ana.endpoint.id()).unwrap().room = Some(room.code().to_owned());
        assert!(malo.join(ana.endpoint.id(), "Malo").is_err());
        assert_eq!(room.players().len(), 1);

        // Rechazado, no vuelve a salir por más que insista.
        ana.reject(malo.endpoint.id()).unwrap();
        let reply = ana.shared.answer(malo.endpoint.id(), Card { name: "Malo".into(), room: None });
        assert!(matches!(reply, Reply::Stranger) && ana.overview().requests.is_empty());
        assert_eq!(malo.overview().friends[0].name, "");
    }

    #[test]
    fn removing_a_friend_takes_them_out_of_the_room() {
        let folders = [(); 2].map(|()| tempfile::tempdir().unwrap());
        let ana = Online::start(folders[0].path(), "Ana", Reach::SameProcess).unwrap();
        let beto = Online::start(folders[1].path(), "Beto", Reach::SameProcess).unwrap();
        befriend(&ana, &beto, 40);
        let room = Room::open(Ipv4Addr::LOCALHOST, "Ana", 4).unwrap();
        ana.host(Some(room.code()));
        ana.invite(beto.endpoint.id());
        until("invitación", 40, || beto.overview().friends[0].invites);
        let guest = beto.join(ana.endpoint.id(), "Beto").unwrap();
        until("dentro", 40, || room.players().len() == 2);
        ana.remove(beto.endpoint.id()).unwrap();
        until("fuera", 40, || room.players().len() == 1 && guest.end().is_some());
        until("Beto ya no lo ve", 60, || !sees(&beto, &ana) && !beto.overview().friends[0].invites);
        assert!(ana.overview().friends.is_empty());
    }

    #[test]
    fn what_strangers_send_is_limited() {
        let folder = tempfile::tempdir().unwrap();
        let ana = Online::start(folder.path(), "Ana", Reach::SameProcess).unwrap();
        for seed in 1..=60 {
            let id = SecretKey::from_bytes(&[seed; 32]).public();
            let name = format!("{seed}\n\u{202e}{}", "x".repeat(200));
            assert!(matches!(ana.shared.answer(id, Card { name, room: None }), Reply::Stranger));
        }
        let requests = ana.overview().requests;
        assert_eq!(requests.len(), MAX_REQUESTS);
        assert!(requests.iter().all(|(_, name)| name.chars().count() <= 32 && !name.contains(['\n', '\u{202e}'])));
        // Un amigo que manda un código que no lleva a una red local no invita a nada.
        ana.accept(requests[0].0).unwrap();
        for room in ["hola", "https://ejemplo.com"] {
            ana.shared.answer(requests[0].0, Card { name: "Beto".into(), room: Some(room.into()) });
            assert!(!ana.overview().friends[0].invites);
        }
    }

    /// Sale a internet: pasa por un repetidor público de verdad, sin camino directo.
    #[test]
    #[ignore = "usa internet"]
    fn friends_play_through_a_real_relay() {
        let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let ana = Online::start(one.path(), "Ana", Reach::RelayOnly).unwrap();
        let beto = Online::start(two.path(), "Beto", Reach::RelayOnly).unwrap();
        befriend(&ana, &beto, 120);
        assert_eq!(presence(&ana, &beto), Some(Presence::Online { direct: false }));
        play_together(&ana, &beto, 60);
    }
}
