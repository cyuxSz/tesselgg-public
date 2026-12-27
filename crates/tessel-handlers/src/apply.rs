//! Aplica un handler a la carpeta de un juego, y lo deshace.
//!
//! [`plan`] calcula en memoria cómo queda cada archivo, sin tocar nada. [`apply`] guarda antes el
//! original de todo lo que va a cambiar; si algo falla a la mitad, lo devuelve. [`undo`] solo devuelve lo
//! que sigue como se dejó: si el juego o alguien lo cambió después, avisa en vez de pisarlo.

use std::{
    fmt, fs,
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tessel_core::{
    anticheat_guard::inspect_game_dir_for_anticheat,
    safe_store::{create_with, lock_file, save_toml, write_atomic_with},
    security::resolve_confined_path,
    store_paths::{folder_id, is_network_path},
};

use crate::format::{FileChange, Handler, Saves, Seat, shared_text};

/// Lo que puede medir un archivo de configuración que se cambia.
const MAX_FILE: u64 = 4 * 1024 * 1024;
const JOURNAL: &str = "respaldo.toml";
const LOCK_WAIT: Duration = Duration::from_secs(2);
/// Mientras otra ventana copia los originales de otro juego.
const OWNERS_WAIT: Duration = Duration::from_secs(15);

/// Un archivo antes y después.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// Desde la carpeta del juego.
    pub path: String,
    /// `None` si no existía.
    pub before: Option<String>,
    pub after: String,
}

/// Lo que cambiaría un handler en un juego, para enseñarlo antes de aceptarlo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    root: PathBuf,
    /// Junto a él también se buscan antitrampas.
    program: String,
    /// El id del juego en su tienda.
    game: Option<String>,
    handler: String,
    version: String,
    steps: Vec<Step>,
    launch: Option<Launch>,
}

/// Las opciones que se aceptaron para abrir un juego. Se guardan con el respaldo: cambiar o quitar
/// después el archivo del handler no cambia lo que se aceptó.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Launch {
    /// El único programa que las recibe, desde la carpeta del juego.
    program: String,
    /// Para cuántos jugadores se aceptaron.
    pub players: u8,
    /// Sin rellenar.
    pub options: Vec<String>,
    /// El nombre de la carpeta donde guardan las copias que no son la primera. Ausente si guardan todas
    /// donde siempre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saves: Option<String>,
}

/// Las carpetas donde un juego de Windows suele guardar, desde la del usuario, y cómo se le dicen.
const SAVE_FOLDERS: [(Option<&str>, &str); 6] = [
    (Some("USERPROFILE"), ""),
    (Some("APPDATA"), "AppData/Roaming"),
    (Some("LOCALAPPDATA"), "AppData/Local"),
    (None, "AppData/LocalLow"),
    (None, "Documents"),
    (None, "Saved Games"),
];

impl Launch {
    /// Las de una copia.
    pub fn arguments(&self, seat: &Seat) -> Vec<String> {
        seat.fill(&self.options)
    }

    /// Dónde guarda la copia de un jugador, como variables para abrirla. Vacío para la primera, que usa las
    /// partidas de siempre. Crea sus carpetas dentro de `store`; al deshacer el handler no se borran.
    ///
    /// Un juego que le pregunta su carpeta a Windows sin mirar estas variables guardará donde siempre.
    pub fn save_folders(&self, store: &Path, player: u8) -> std::io::Result<Vec<(&'static str, PathBuf)>> {
        let Some(game) = self.saves.as_ref().filter(|_| player > 1) else { return Ok(Vec::new()) };
        // El respaldo es un archivo que otro programa pudo cambiar.
        if game.contains(['/', '\\']) || !crate::format::is_portable_path(game) {
            return Err(ErrorKind::InvalidData.into());
        }
        let home = format!("{game}/jugador-{player}");
        let mut said = Vec::new();
        for (name, path) in SAVE_FOLDERS {
            let relative = if path.is_empty() { home.clone() } else { format!("{home}/{path}") };
            let folder = resolve_confined_path(store, &relative).map_err(|_| ErrorKind::InvalidData)?;
            fs::create_dir_all(&folder)?;
            said.extend(name.map(|name| (name, folder)));
        }
        Ok(said)
    }

    pub(crate) fn is_in(&self, root: &Path) -> bool {
        inside(root, &self.program).is_ok_and(|program| program.is_file())
    }
}

impl Plan {
    /// Guarda qué juego es en su tienda, para reconocerlo si se mueve.
    pub fn of_game(self, id: Option<String>) -> Self {
        Self { game: id, ..self }
    }

    /// Vacío si no hace falta tocar ningún archivo.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// Las opciones que recibirá cada copia, sin rellenar.
    pub fn options(&self) -> &[String] {
        self.launch.as_ref().map(|launch| launch.options.as_slice()).unwrap_or_default()
    }

    /// Ni archivos ni opciones.
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty() && self.launch.is_none()
    }
}

/// Lo que hay aplicado en un juego.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    pub handler: String,
    pub version: String,
    pub paths: Vec<String>,
    pub launch: Option<Launch>,
    /// Se cortó antes de terminar: el juego puede tener solo una parte de los cambios.
    pub incomplete: bool,
    /// Deshacer se cortó: una parte de los originales ya volvió y falta el resto.
    pub undoing: bool,
    /// Distingue este respaldo de otro del mismo handler en la misma carpeta.
    pub mark: String,
    /// La carpeta ya no es la misma en que se aplicó: el juego se reinstaló o se cambió por otra copia.
    pub replaced: bool,
}

/// Un respaldo entero de un juego que ya no está donde se aplicó el handler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Away {
    /// Para qué carpeta se hizo.
    pub root: PathBuf,
    /// Dónde siguen los originales.
    pub backup: PathBuf,
    pub applied: Applied,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApplyError {
    Players(u8),
    NoGameFolder,
    /// Está en la red: ahí no se puede asegurar el respaldo.
    NetworkFolder,
    NoProgram(String),
    AntiCheat(&'static str),
    MissingFile(String),
    /// No es texto UTF-8 o es demasiado grande.
    NotText(String),
    TextNotFound(String),
    TextRepeated(String),
    AlreadyExists(String),
    /// Pasa por un enlace o sale de la carpeta del juego.
    UnsafePath(String),
    /// Ya hay uno aplicado: primero se deshace.
    AlreadyApplied(String),
    NotApplied,
    /// Cambió entre que se enseñó el plan y se aceptó.
    ChangedMeanwhile(String),
    /// Las opciones se aceptaron para `accepted` jugadores y ahora son `now`.
    OtherPlayers { accepted: u8, now: u8 },
    /// Las opciones son para este programa y se abre otro.
    OtherProgram(String),
    /// Nada en la carpeta dice que sea el juego del respaldo.
    NotThisGame,
    /// Aplicarlo se cortó a la mitad.
    Incomplete(String),
    DamagedBackup,
    Failed { path: String, error: String },
    /// Falló y además no se pudo devolver todo: el respaldo sigue guardado.
    NotRestored(Box<ApplyError>),
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Players(n) => write!(f, "El handler no sirve para {n} jugadores"),
            Self::NoGameFolder => f.write_str("No se encuentra la carpeta del juego"),
            Self::NetworkFolder => f.write_str("La carpeta del juego está en la red"),
            Self::NoProgram(path) => write!(f, "El juego no tiene {path}"),
            Self::AntiCheat(name) => write!(f, "El juego usa {name}: no se toca"),
            Self::MissingFile(path) => write!(f, "Falta {path}. Abre el juego una vez para que lo cree"),
            Self::NotText(path) => write!(f, "{path} no es un archivo de texto que se pueda cambiar"),
            Self::TextNotFound(path) => write!(f, "{path} no tiene el texto que hay que cambiar"),
            Self::TextRepeated(path) => write!(f, "{path} tiene varias veces el texto que hay que cambiar"),
            Self::AlreadyExists(path) => write!(f, "{path} ya existe"),
            Self::UnsafePath(path) => write!(f, "{path} pasa por un enlace o sale de la carpeta del juego"),
            Self::AlreadyApplied(id) => write!(f, "El juego ya tiene aplicado «{id}». Deshazlo primero"),
            Self::NotApplied => f.write_str("El juego no tiene ningún handler aplicado"),
            Self::ChangedMeanwhile(path) => write!(f, "{path} cambió mientras tanto. Inténtalo otra vez"),
            Self::OtherPlayers { accepted, now } => {
                write!(f, "El handler está aplicado para {accepted} jugadores y ahora son {now}")
            }
            Self::OtherProgram(path) => write!(f, "El handler es para {path} y el juego se abre con otro programa"),
            Self::NotThisGame => f.write_str(
                "En esa carpeta no se reconoce ningún archivo que haya cambiado el handler: puede ser otro juego",
            ),
            Self::Incomplete(id) => write!(f, "«{id}» se quedó a medias. Deshazlo y aplícalo otra vez"),
            Self::DamagedBackup => f.write_str("El respaldo del juego está dañado: no se tocó nada con él"),
            Self::Failed { path, error } => write!(f, "No se pudo con {path}: {error}"),
            Self::NotRestored(error) => write!(f, "{error}. No todo volvió a como estaba: falta deshacer"),
        }
    }
}

impl std::error::Error for ApplyError {}

pub(crate) type Result<T> = std::result::Result<T, ApplyError>;

pub(crate) fn failed(path: &Path) -> impl Fn(std::io::Error) -> ApplyError {
    move |error| ApplyError::Failed { path: path.display().to_string(), error: error.to_string() }
}

/// Lo mismo para los errores que traen su causa debajo: de esos, la causa.
fn not_saved(path: &Path) -> impl Fn(anyhow::Error) -> ApplyError {
    move |error| ApplyError::Failed { path: path.display().to_string(), error: error.root_cause().to_string() }
}

pub(crate) fn game_root(dir: &Path) -> Result<PathBuf> {
    if is_network_path(dir) {
        return Err(ApplyError::NetworkFolder);
    }
    let root = dir.canonicalize().map_err(|_| ApplyError::NoGameFolder)?;
    if root.is_dir() { Ok(root) } else { Err(ApplyError::NoGameFolder) }
}

/// Un archivo dentro del juego, sin pasar por enlaces.
pub(crate) fn inside(root: &Path, path: &str) -> Result<PathBuf> {
    resolve_confined_path(root, path).map_err(|_| ApplyError::UnsafePath(path.to_owned()))
}

/// `None` si no existe.
pub(crate) fn read(root: &Path, path: &str) -> Result<Option<Vec<u8>>> {
    let file = inside(root, path)?;
    let found = match fs::File::open(&file) {
        Ok(found) => found,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(failed(&file)(error)),
    };
    if !found.metadata().map_err(failed(&file))?.is_file() {
        return Err(ApplyError::NotText(path.to_owned()));
    }
    let mut raw = Vec::new();
    found.take(MAX_FILE + 1).read_to_end(&mut raw).map_err(failed(&file))?;
    if raw.len() as u64 > MAX_FILE {
        return Err(ApplyError::NotText(path.to_owned()));
    }
    Ok(Some(raw))
}

fn read_text(root: &Path, path: &str) -> Result<Option<String>> {
    let not_text = |_| ApplyError::NotText(path.to_owned());
    let text = read(root, path)?.map(|raw| String::from_utf8(raw).map_err(not_text)).transpose()?;
    // UTF-16 sin marca también puede pasar por UTF-8.
    if text.as_ref().is_some_and(|text| text.contains('\0')) {
        return Err(ApplyError::NotText(path.to_owned()));
    }
    Ok(text)
}

/// Los juegos con antitrampas no se tocan. Se mira toda la carpeta y la del programa.
pub(crate) fn refuse_anticheat(root: &Path, program: &Path) -> Result<()> {
    refuse_near(&root.join("juego"))?;
    refuse_near(program)
}

pub(crate) fn refuse_near(program: &Path) -> Result<()> {
    if let Some(found) = inspect_game_dir_for_anticheat(program).map_err(not_saved(program.parent().unwrap_or(program)))? {
        return Err(ApplyError::AntiCheat(found.system_name));
    }
    Ok(())
}

/// Calcula qué cambiaría, sin tocar nada.
pub fn plan(handler: &Handler, game_dir: &Path, players: u8) -> Result<Plan> {
    if !handler.allows(players) {
        return Err(ApplyError::Players(players));
    }
    let root = game_root(game_dir)?;
    let program = inside(&root, handler.program())?;
    if !program.is_file() {
        return Err(ApplyError::NoProgram(handler.program().to_owned()));
    }
    refuse_anticheat(&root, &program)?;

    // En Windows, dos rutas que solo cambian en mayúsculas son el mismo archivo.
    let same = |a: &str, b: &str| {
        if cfg!(windows) { a.to_lowercase() == b.to_lowercase() } else { a == b }
    };
    let mut steps: Vec<Step> = Vec::new();
    for change in handler.changes() {
        let path = change.path();
        let i = match steps.iter().position(|step| same(&step.path, path)) {
            Some(i) => i,
            None => {
                let before = read_text(&root, path)?;
                let after = before.clone().unwrap_or_default();
                steps.push(Step { path: path.to_owned(), before, after });
                steps.len() - 1
            }
        };
        let step = &mut steps[i];
        step.after = match change {
            FileChange::Create { text, .. } => {
                if step.before.is_some() {
                    return Err(ApplyError::AlreadyExists(path.to_owned()));
                }
                shared_text(text, players)
            }
            _ if step.before.is_none() => return Err(ApplyError::MissingFile(path.to_owned())),
            FileChange::Replace { find, put, .. } => {
                replace_once(&step.after, find, &shared_text(put, players), path)?
            }
            FileChange::Set { section, key, value, .. } => {
                set(&step.after, section.as_deref(), key, &shared_text(value, players))
            }
        };
    }
    steps.retain(|step| step.before.as_ref() != Some(&step.after));
    // Lo que no se podría volver a leer, tampoco se podría deshacer.
    if let Some(step) = steps.iter().find(|step| step.after.len() as u64 > MAX_FILE) {
        return Err(ApplyError::NotText(step.path.clone()));
    }
    Ok(Plan {
        root,
        program: handler.program().to_owned(),
        game: None,
        handler: handler.id().to_owned(),
        version: handler.version().to_owned(),
        steps,
        launch: (!handler.options().is_empty() || handler.saves() == Saves::Separate).then(|| Launch {
            program: handler.program().to_owned(),
            players,
            options: handler.options().to_vec(),
            saves: (handler.saves() == Saves::Separate).then(|| handler.id().to_lowercase()),
        }),
    })
}

fn line_end(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

fn replace_once(text: &str, find: &str, put: &str, path: &str) -> Result<String> {
    // El handler se escribe con saltos simples, tenga los que tenga el archivo.
    let end = line_end(text);
    let own = |part: &str| part.replace("\r\n", "\n").replace('\n', end);
    let (find, put) = (own(find), own(put));
    match text.matches(&find).count() {
        1 => Ok(text.replacen(&find, &put, 1)),
        0 => Err(ApplyError::TextNotFound(path.to_owned())),
        _ => Err(ApplyError::TextRepeated(path.to_owned())),
    }
}

/// Pone `key=value` en su sección. Si la clave está repetida, en todas: no se sabe cuál lee el juego.
fn set(text: &str, section: Option<&str>, key: &str, value: &str) -> String {
    let end = line_end(text);
    let header = |line: &str| {
        let line = line.trim_start_matches('\u{feff}').trim();
        line.strip_prefix('[')
            .and_then(|rest| Some(rest[..rest.find(']')?].trim().to_lowercase()))
    };
    let section_name = section.map(|name| name.trim().to_lowercase());
    let wanted_key = key.trim().to_lowercase();

    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_owned).collect();
    let mut current: Option<String> = None;
    // Después de qué línea va la clave si no está.
    let mut place = section.is_none().then_some(0);
    let mut found = false;
    for (i, line) in lines.iter_mut().enumerate() {
        if let Some(name) = header(line) {
            current = Some(name);
            if current == section_name && place.is_none() {
                place = Some(i + 1);
            }
            continue;
        }
        if current != section_name || line.trim_start_matches('\u{feff}').trim().is_empty() {
            continue;
        }
        place = Some(i + 1);
        if line.trim_start().starts_with([';', '#']) {
            continue;
        }
        let Some(equals) = line.find('=') else { continue };
        if line[..equals].trim_start_matches('\u{feff}').trim().to_lowercase() != wanted_key {
            continue;
        }
        let (rest, tail) = (&line[equals + 1..], line.len() - line.trim_end_matches(['\r', '\n']).len());
        let space = if rest.starts_with(' ') { " " } else { "" };
        *line = format!("{}={space}{value}{}", &line[..equals], &line[line.len() - tail..]);
        found = true;
    }
    if found {
        return lines.concat();
    }

    let new = format!("{}={value}{end}", key.trim());
    let new = match (place, section) {
        (Some(_), _) | (None, None) => new,
        (None, Some(section)) => format!("[{}]{end}{new}", section.trim()),
    };
    let place = place.unwrap_or(lines.len());
    if place == 0 && text.starts_with('\u{feff}') {
        // La marca del principio sigue siendo lo primero.
        return format!("\u{feff}{new}{}", &text['\u{feff}'.len_utf8()..]);
    }
    if let Some(last) = place.checked_sub(1).map(|i| &mut lines[i])
        && !last.ends_with('\n')
    {
        last.push_str(end);
    }
    lines.insert(place, new);
    lines.concat()
}

/// Lo que hace falta para deshacer. Se guarda antes de tocar el juego.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Journal {
    pub(crate) root: String,
    /// Distinta cada vez que se aplica, aunque los cambios sean los mismos. Ausente en los respaldos de
    /// antes.
    application: Option<String>,
    /// El id del juego en su tienda. Ausente en los juegos locales y en los respaldos de antes.
    pub(crate) game: Option<String>,
    /// La carpeta en su disco. Ausente si no se pudo saber y en los respaldos de antes.
    pub(crate) folder: Option<String>,
    /// De qué carpeta viene, solo mientras pasa a la nueva: la copia de antes todavía no se borró.
    pub(crate) moved_from: Option<String>,
    pub(crate) handler: String,
    version: String,
    /// Desde antes de tocar el juego hasta terminar. Solo se escribe si es cierto: los respaldos
    /// terminados y los de antes no lo llevan.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    incomplete: bool,
    /// Lo mismo mientras se deshace.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    undoing: bool,
    /// Carpetas que no existían, de fuera hacia dentro.
    folders: Vec<String>,
    /// Ausente si no pasa opciones o si ya se empezó a deshacer.
    launch: Option<Launch>,
    pub(crate) files: Vec<Entry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry {
    pub(crate) path: String,
    /// Huella del original, que está en el archivo `backup`. Ausente si no existía.
    pub(crate) before: Option<String>,
    pub(crate) after: String,
    pub(crate) backup: String,
}

impl Journal {
    /// En su lugar hay ahora otra carpeta. Si no se puede saber, se toma por la misma.
    fn is_replaced(&self, root: &Path) -> bool {
        self.folder.is_some() && folder_id(root).is_some_and(|now| Some(now) != self.folder)
    }

    fn describe(self, root: &Path) -> Applied {
        let replaced = self.is_replaced(root);
        Applied { replaced, ..self.into() }
    }

    /// Cambia si se aplicó otra vez o si cambian los archivos, sus originales o lo que se dejó en ellos.
    fn mark(&self) -> String {
        let one = |entry: &Entry| format!("{:?}\n", (&entry.path, &entry.before, &entry.after));
        let files: String = self.files.iter().map(one).collect();
        hash(format!("{}\n{files}", self.application.as_deref().unwrap_or_default()).as_bytes())
    }
}

pub(crate) fn hash(raw: &[u8]) -> String {
    Sha256::digest(raw).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// La carpeta de respaldo de un juego: la misma mientras no se mueva.
pub(crate) fn backup_dir(store: &Path, root: &Path) -> PathBuf {
    store.join(&hash(root.to_string_lossy().as_bytes())[..32])
}

pub(crate) fn lock(store: &Path, dir: &Path) -> Result<fs::File> {
    let path = dir.with_extension("lock");
    fs::create_dir_all(store).map_err(failed(store))?;
    lock_file(&path, LOCK_WAIT).map_err(failed(&path))
}

/// Mientras se decide de quién es cada archivo, no decide nadie más: desde otra carpeta se puede llegar a
/// los mismos. Va siempre antes que los candados de cada juego.
pub(crate) fn lock_owners(store: &Path) -> Result<fs::File> {
    fs::create_dir_all(store).map_err(failed(store))?;
    let path = store.join("todos.lock");
    lock_file(&path, OWNERS_WAIT).map_err(failed(&path))
}

fn new_application(root: &Path) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let text = format!("{}\n{now}\n{}\n{next}", root.display(), std::process::id());
    hash(text.as_bytes())[..16].to_owned()
}

pub(crate) fn load(dir: &Path, root: &Path) -> Result<Option<Journal>> {
    let file = dir.join(JOURNAL);
    let raw = match fs::read(&file) {
        Ok(raw) => raw,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(failed(&file)(error)),
    };
    match parse(&raw) {
        Some(journal) if journal.root == root.to_string_lossy() => Ok(Some(journal)),
        _ => Err(ApplyError::DamagedBackup),
    }
}

/// `None` si está dañado.
fn parse(raw: &[u8]) -> Option<Journal> {
    let journal: Journal = toml::from_str(std::str::from_utf8(raw).ok()?).ok()?;
    let own = |entry: &Entry| entry.backup.bytes().all(|b| b.is_ascii_digit()) && !entry.backup.is_empty();
    journal.files.iter().all(own).then_some(journal)
}

/// Qué hay aplicado en un juego, también si se cortó a la mitad.
pub fn applied(game_dir: &Path, store: &Path) -> Result<Option<Applied>> {
    let root = game_root(game_dir)?;
    Ok(load(&backup_dir(store, &root), &root)?.map(|journal| journal.describe(&root)))
}

impl From<Journal> for Applied {
    fn from(journal: Journal) -> Self {
        Self {
            mark: journal.mark(),
            replaced: false,
            handler: journal.handler,
            version: journal.version,
            paths: journal.files.into_iter().map(|entry| entry.path).collect(),
            launch: journal.launch,
            incomplete: journal.incomplete,
            undoing: journal.undoing,
        }
    }
}

/// Si abrir sin las opciones del respaldo juntaría las partidas.
pub fn separates_saves(game_dir: &Path, store: &Path) -> Result<bool> {
    let root = game_root(game_dir)?;
    let launch = load(&backup_dir(store, &root), &root)?.and_then(|journal| journal.launch);
    Ok(launch.is_some_and(|launch| launch.saves.is_some()))
}

/// Las opciones aceptadas para abrir `exe` con esos jugadores. `None` si el juego no tiene ninguna. Se
/// comprueba otra vez al abrir: el juego pudo cambiar desde que se aplicó el handler.
pub fn launch_options(game_dir: &Path, store: &Path, exe: &Path, players: u8) -> Result<Option<Launch>> {
    // En una carpeta que no está o está en la red no se aplica nada.
    let Ok(root) = game_root(game_dir) else { return Ok(None) };
    let Some(journal) = load(&backup_dir(store, &root), &root)? else { return Ok(None) };
    let Some(launch) = journal.launch else { return Ok(None) };
    if journal.incomplete {
        return Err(ApplyError::Incomplete(journal.handler));
    }
    let program = inside(&root, &launch.program)?;
    let same = match (program.canonicalize(), exe.canonicalize()) {
        (Ok(program), Ok(exe)) => program == exe,
        _ => false,
    };
    if !same {
        return Err(ApplyError::OtherProgram(launch.program));
    }
    if launch.players != players {
        return Err(ApplyError::OtherPlayers { accepted: launch.players, now: players });
    }
    refuse_anticheat(&root, &program)?;
    Ok(Some(launch))
}

/// Las carpetas de respaldo que hay. Al lado de cada una está su candado, que no lo es.
fn backups(store: &Path) -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(store) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(failed(store)(error)),
    };
    Ok(entries.filter_map(|entry| Some(entry.ok()?.path())).filter(|path| path.is_dir()).collect())
}

fn read_journal(dir: &Path) -> Option<Journal> {
    parse(&fs::read(dir.join(JOURNAL)).ok()?)
}

/// Las carpetas de los respaldos que no se entienden. Sus originales pueden seguir ahí.
pub fn damaged_backups(store: &Path) -> Result<Vec<PathBuf>> {
    let damaged = |dir: &PathBuf| match fs::read(dir.join(JOURNAL)) {
        Ok(raw) => parse(&raw).is_none_or(|journal| backup_dir(store, Path::new(&journal.root)) != *dir),
        // Sin lista no hay nada aplicado; si ahora no se puede leer, no se sabe.
        Err(_) => false,
    };
    let mut all = backups(store)?;
    all.retain(damaged);
    all.sort();
    Ok(all)
}

/// Todos los juegos con algo aplicado que siguen en su sitio, con su carpeta.
pub fn all_applied(store: &Path) -> Result<Vec<(PathBuf, Applied)>> {
    let mut all = Vec::new();
    for dir in backups(store)? {
        // Uno dañado no impide ver los demás: sale en `damaged_backups`.
        let Some(journal) = read_journal(&dir) else { continue };
        let root = PathBuf::from(&journal.root);
        if backup_dir(store, &root) == dir
            && let Ok(Some(found)) = applied(&root, store)
        {
            all.push((root, found));
        }
    }
    all.sort_by(|(a, _), (b, _)| a.cmp(b));
    Ok(all)
}

/// Los respaldos de juegos que ya no están en su carpeta, porque se movieron, cambiaron de nombre o su
/// disco no está. No se busca adónde fueron.
pub fn away_backups(store: &Path) -> Result<Vec<Away>> {
    let mut all = Vec::new();
    for backup in backups(store)? {
        let Some(journal) = read_journal(&backup) else { continue };
        let root = PathBuf::from(&journal.root);
        if backup_dir(store, &root) == backup && !matches!(applied(&root, store), Ok(Some(_))) {
            all.push(Away { root, backup, applied: journal.into() });
        }
    }
    all.sort_by(|a, b| a.root.cmp(&b.root));
    Ok(all)
}

/// Carpetas que faltan para poder crear los archivos del plan.
fn missing_folders(plan: &Plan) -> Result<Vec<String>> {
    let mut missing: Vec<String> = Vec::new();
    for step in &plan.steps {
        for (i, _) in step.path.match_indices('/') {
            let folder = &step.path[..i];
            if !inside(&plan.root, folder)?.exists() && !missing.iter().any(|known| known == folder) {
                missing.push(folder.to_owned());
            }
        }
    }
    Ok(missing)
}

/// Aplica lo que se enseñó en el plan. `store` es una carpeta de la aplicación, fuera del juego. Si algo
/// falla, el juego vuelve a como estaba.
pub fn apply(plan: &Plan, store: &Path) -> Result<()> {
    apply_with(plan, store, |_| ())
}

/// `before` se llama antes de escribir cada archivo: las pruebas cortan ahí.
fn apply_with(plan: &Plan, store: &Path, mut before: impl FnMut(&Step)) -> Result<()> {
    if plan.is_empty() {
        return Ok(());
    }
    let dir = backup_dir(store, &plan.root);
    let owners = lock_owners(store)?;
    let _lock = lock(store, &dir)?;
    if let Some(journal) = load(&dir, &plan.root)? {
        return Err(ApplyError::AlreadyApplied(journal.handler));
    }
    refuse_files_of_others(&plan.root, plan.steps.iter().map(|step| step.path.as_str()), store, &[])?;
    // Desde que se enseñó el plan pudieron cambiar el programa o una carpeta por un enlace.
    let program = inside(&plan.root, &plan.program)?;
    refuse_anticheat(&plan.root, &program)?;
    for step in &plan.steps {
        still_as_shown(plan, step)?;
    }
    fs::create_dir_all(&dir).map_err(failed(&dir))?;
    let mut files = Vec::with_capacity(plan.steps.len());
    for (i, step) in plan.steps.iter().enumerate() {
        let backup = i.to_string();
        if let Some(before) = &step.before {
            write(&dir.join(&backup), before.as_bytes())?;
        }
        files.push(Entry {
            path: step.path.clone(),
            before: step.before.as_ref().map(|text| hash(text.as_bytes())),
            after: hash(step.after.as_bytes()),
            backup,
        });
    }
    let mut journal = Journal {
        root: plan.root.to_string_lossy().into_owned(),
        application: Some(new_application(&plan.root)),
        game: plan.game.clone(),
        folder: folder_id(&plan.root),
        moved_from: None,
        handler: plan.handler.clone(),
        version: plan.version.clone(),
        incomplete: !plan.steps.is_empty(),
        undoing: false,
        folders: missing_folders(plan)?,
        launch: plan.launch.clone(),
        files,
    };
    save(&dir, &journal)?;
    // Ya consta qué archivos son suyos.
    drop(owners);

    // Desde aquí, lo que haya cambiado se puede deshacer aunque se corte la luz.
    let mut reached = 0;
    let result = plan.steps.iter().try_for_each(|step| {
        before(step);
        still_as_shown(plan, step)?;
        reached += 1;
        let file = inside(&plan.root, &step.path)?;
        if step.before.is_some() {
            write(&file, step.after.as_bytes())
        } else {
            create_with(&file, |out| Ok(out.write_all(step.after.as_bytes())?)).map_err(not_saved(&file))
        }
    });
    // Si no se puede decir que terminó, se devuelve como cualquier otro fallo.
    let result = result.and_then(|()| {
        if !journal.incomplete {
            return Ok(());
        }
        journal.incomplete = false;
        save(&dir, &journal)
    });
    let Err(error) = result else { return Ok(()) };
    journal.incomplete = true;
    // Lo que no se llegó a tocar no se deshace: si ahora está como lo dejaría el handler, fue otro.
    let untouched = journal.files.split_off(reached);
    let undone = undo_locked(&plan.root, &dir, journal, false, |_| ());
    for entry in &untouched {
        let _ = fs::remove_file(dir.join(&entry.backup));
    }
    let _ = fs::remove_dir(&dir);
    match undone {
        Ok(kept) if kept.is_empty() => Err(error),
        _ => Err(ApplyError::NotRestored(Box::new(error))),
    }
}

/// El mismo archivo se puede alcanzar eligiendo la carpeta del juego o una de fuera, cada una con su
/// respaldo. El segundo guardaría como original lo que dejó el primero.
/// `own` son las carpetas de respaldo que no cuentan como ajenas.
pub(crate) fn refuse_files_of_others<'a>(
    root: &Path,
    paths: impl Iterator<Item = &'a str>,
    store: &Path,
    own: &[&Path],
) -> Result<()> {
    let place = |root: &Path, path: &str| {
        let file = root.join(path).to_string_lossy().into_owned();
        if cfg!(windows) { file.replace('\\', "/").to_lowercase() } else { file }
    };
    let wanted: Vec<String> = paths.map(|path| place(root, path)).collect();
    for dir in backups(store)?.into_iter().filter(|dir| !own.contains(&dir.as_path())) {
        // Uno dañado no dice qué archivos tiene.
        let Some(journal) = read_journal(&dir) else { continue };
        let root = Path::new(&journal.root);
        if journal.files.iter().any(|entry| wanted.contains(&place(root, &entry.path))) {
            return Err(ApplyError::AlreadyApplied(journal.handler));
        }
    }
    Ok(())
}

fn still_as_shown(plan: &Plan, step: &Step) -> Result<()> {
    let now = read(&plan.root, &step.path)?;
    if now.as_deref() == step.before.as_ref().map(String::as_bytes) {
        Ok(())
    } else {
        Err(ApplyError::ChangedMeanwhile(step.path.clone()))
    }
}

pub(crate) fn write(file: &Path, raw: &[u8]) -> Result<()> {
    write_atomic_with(file, |out| Ok(out.write_all(raw)?)).map_err(not_saved(file))
}

/// Devuelve el juego a como estaba. Los archivos que cambiaron después de aplicar el handler se dejan
/// como están y se devuelven aquí, con su original todavía guardado: con `overwrite` también se
/// devuelven, y se pierde ese cambio. Si ahora hay otra carpeta en su lugar, tampoco se toca ninguno sin
/// `overwrite`: que estén igual que como se dejaron no dice que los cambiara el handler.
pub fn undo(game_dir: &Path, store: &Path, overwrite: bool) -> Result<Vec<String>> {
    undo_with(game_dir, store, overwrite, |_| ())
}

/// Lo mismo que `undo` con `overwrite`, pero solo si el respaldo sigue siendo el que se enseñó: lo que se
/// aceptó perder son los cambios de esos archivos, no los de otro handler que se aplicó después.
pub fn undo_shown(game_dir: &Path, store: &Path, shown: &Applied) -> Result<Vec<String>> {
    let root = game_root(game_dir)?;
    let dir = backup_dir(store, &root);
    let _lock = lock(store, &dir)?;
    let journal = load(&dir, &root)?.ok_or(ApplyError::NotApplied)?;
    if journal.clone().describe(&root) != *shown {
        return Err(ApplyError::ChangedMeanwhile(root.display().to_string()));
    }
    undo_locked(&root, &dir, journal, true, |_| ())
}

/// `before` se llama antes de mirar cada archivo: las pruebas cortan ahí.
fn undo_with(game_dir: &Path, store: &Path, overwrite: bool, before: impl FnMut(&Entry)) -> Result<Vec<String>> {
    let root = game_root(game_dir)?;
    let dir = backup_dir(store, &root);
    let _lock = lock(store, &dir)?;
    let journal = load(&dir, &root)?.ok_or(ApplyError::NotApplied)?;
    undo_locked(&root, &dir, journal, overwrite, before)
}

fn undo_locked(
    root: &Path,
    dir: &Path,
    mut journal: Journal,
    overwrite: bool,
    mut before: impl FnMut(&Entry),
) -> Result<Vec<String>> {
    // Primero se comprueba que todos los originales están enteros.
    let originals = originals(dir, &journal);
    // Las opciones dejan de pasarse aunque algún archivo no se pueda devolver. Si solo se deshace lo que
    // quedó a medias al aplicar, ya se sabe que está incompleto.
    journal.launch = None;
    journal.undoing |= originals.is_ok() && !journal.files.is_empty() && !journal.incomplete;
    // Aunque la lista no se pueda escribir se devuelve lo que se pueda: al final se escribe o se borra, y
    // ahí se dice.
    let _ = save(dir, &journal);
    let originals = originals?;

    let replaced = journal.is_replaced(root);
    let mut kept = Vec::new();
    for (entry, original) in journal.files.iter().zip(&originals) {
        before(entry);
        let (as_before, as_left) = match read(root, &entry.path) {
            Ok(now) => {
                let now = now.map(|raw| hash(&raw));
                (now == entry.before, now.as_ref() == Some(&entry.after) && !replaced)
            }
            // Creció o ya no es un archivo: tampoco es lo que se dejó.
            Err(ApplyError::NotText(_)) => (false, false),
            Err(error) => return Err(error),
        };
        if as_before {
            continue;
        }
        if !as_left && !overwrite {
            kept.push(entry.clone());
            continue;
        }
        let file = inside(root, &entry.path)?;
        match original {
            Some(raw) => write(&file, raw)?,
            None => fs::remove_file(&file).map_err(failed(&file))?,
        }
    }
    let paths = kept.iter().map(|entry| entry.path.clone()).collect();
    if kept.is_empty() {
        for folder in journal.folders.iter().rev() {
            // Solo si quedó vacía.
            let _ = fs::remove_dir(inside(root, folder)?);
        }
        discard(dir, &journal)?;
    } else {
        // Terminó: lo que queda es lo que cambió después, y se decide aparte.
        journal.undoing = false;
        let done = std::mem::replace(&mut journal.files, kept);
        save(dir, &journal)?;
        for entry in done.iter().filter(|entry| journal.files.iter().all(|kept| kept.backup != entry.backup)) {
            let _ = fs::remove_file(dir.join(&entry.backup));
        }
    }
    Ok(paths)
}

/// Los originales guardados, en el orden de la lista. Falla si falta uno o no está entero.
pub(crate) fn originals(dir: &Path, journal: &Journal) -> Result<Vec<Option<Vec<u8>>>> {
    let original = |entry: &Entry| {
        let Some(before) = &entry.before else { return Ok(None) };
        let raw = fs::read(dir.join(&entry.backup)).map_err(|_| ApplyError::DamagedBackup)?;
        if hash(&raw) == *before { Ok(Some(raw)) } else { Err(ApplyError::DamagedBackup) }
    };
    journal.files.iter().map(original).collect()
}

pub(crate) fn save(dir: &Path, journal: &Journal) -> Result<()> {
    let list = dir.join(JOURNAL);
    save_toml(&list, journal).map_err(not_saved(&list))
}

/// Borra un respaldo. Sin la lista ya no hay nada que deshacer: los originales sobran.
pub(crate) fn discard(dir: &Path, journal: &Journal) -> Result<()> {
    let list = dir.join(JOURNAL);
    fs::remove_file(&list).map_err(failed(&list))?;
    for entry in &journal.files {
        let _ = fs::remove_file(dir.join(&entry.backup));
    }
    let _ = fs::remove_dir(dir);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas_rutas;

    const SETUP: &str = include_str!("../ejemplos/configuracion-local.toml");
    const VIDEO: &str = "\u{feff}; ajustes\r\n[Audio]\r\nPantallaCompleta=9\r\n\r\n[video]\r\npantallacompleta = 1\r\nBrillo=3";
    const NET: &str = "puerto 1\nmax_jugadores 1\n";

    struct Table {
        dir: tempfile::TempDir,
        handler: Handler,
    }

    impl Table {
        fn new() -> Self {
            let table = Self { dir: tempfile::tempdir().unwrap(), handler: Handler::parse(SETUP).unwrap() };
            fs::create_dir_all(table.game().join("bin")).unwrap();
            fs::create_dir_all(table.game().join("config")).unwrap();
            fs::write(table.game().join("bin/juego.exe"), b"exe").unwrap();
            table.put("config/video.ini", VIDEO);
            table.put("config/red.cfg", NET);
            table
        }
        fn game(&self) -> PathBuf {
            self.dir.path().join("juego")
        }
        fn store(&self) -> PathBuf {
            self.dir.path().join("datos/respaldos")
        }
        fn put(&self, path: &str, text: &str) {
            fs::write(self.game().join(path), text).unwrap();
        }
        fn get(&self, path: &str) -> Option<String> {
            fs::read_to_string(self.game().join(path)).ok()
        }
        fn plan(&self) -> Result<Plan> {
            plan(&self.handler, &self.game(), 4)
        }
        fn is_original(&self) {
            assert_eq!(self.get("config/video.ini").as_deref(), Some(VIDEO));
            assert_eq!(self.get("config/red.cfg").as_deref(), Some(NET));
            assert_eq!(self.get("config/tessel.txt"), None);
        }
    }

    #[test]
    fn applying_the_same_again_is_not_what_was_shown() {
        let table = Table::new();
        let (game, store) = (table.game(), table.store());
        let shown = || applied(&game, &store).unwrap().unwrap();
        apply(&table.plan().unwrap(), &store).unwrap();
        let before = shown();
        assert_eq!(undo(&game, &store, false), Ok(vec![]));
        apply(&table.plan().unwrap(), &store).unwrap();
        assert_eq!(shown().paths, before.paths);
        assert!(matches!(undo_shown(&game, &store, &before), Err(ApplyError::ChangedMeanwhile(_))));
        assert_eq!(undo_shown(&game, &store, &shown()), Ok(vec![]));
        table.is_original();
    }

    #[test]
    fn an_anticheat_that_arrives_beside_the_program_stops_it() {
        let mut table = Table::new();
        table.handler = Handler::parse(&SETUP.replace("bin/juego.exe", "Juego/Binaries/Win64/juego.exe")).unwrap();
        let near = table.game().join("Juego/Binaries/Win64");
        fs::create_dir_all(&near).unwrap();
        fs::write(near.join("juego.exe"), b"exe").unwrap();
        let plan = table.plan().unwrap();
        fs::create_dir_all(near.join("EasyAntiCheat")).unwrap();
        assert!(matches!(apply(&plan, &table.store()), Err(ApplyError::AntiCheat(_))));
        table.is_original();
    }

    #[test]
    fn two_folders_cannot_take_the_same_file_at_once() {
        let table = Table::new();
        let outer = table.dir.path().to_path_buf();
        let text = SETUP
            .replace("bin/juego.exe", "juego/bin/juego.exe")
            .replace("config/", "juego/config/");
        let from_outside = plan(&Handler::parse(&text).unwrap(), &outer, 4).unwrap();
        let inside = table.plan().unwrap();
        // Fuera de las dos carpetas.
        let folder = tempfile::tempdir().unwrap();
        let store = folder.path();
        let results = std::thread::scope(|scope| {
            let tasks = [&inside, &from_outside].map(|plan| scope.spawn(move || apply(plan, store)));
            tasks.map(|task| task.join().unwrap())
        });
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1, "{results:?}");
    }

    #[test]
    fn each_player_but_the_first_gets_its_own_folder() {
        let table = Table::new();
        let text = include_str!("../ejemplos/configuracion-local.toml")
            .replace("permisos = [", "partidas = \"separadas\"\npermisos = [\"separar-partidas\", ");
        let handler = Handler::parse(&text).unwrap();
        assert!(Handler::parse(&text.replace("\"separar-partidas\", ", "")).is_err());
        let launch = plan(&handler, &table.game(), 2).unwrap().launch.unwrap();
        let (dir, written) = (tempfile::tempdir().unwrap(), toml::to_string(&launch).unwrap());
        assert_eq!(toml::from_str::<Launch>(&written).unwrap(), launch);
        assert!(launch.save_folders(dir.path(), 1).unwrap().is_empty());
        let own = |player| launch.save_folders(dir.path(), player).unwrap();
        assert!(own(2).iter().all(|(_, folder)| folder.is_dir()));
        assert!(own(2).iter().zip(own(3)).all(|(a, b)| a.0 == b.0 && a.1 != b.1));
        assert_eq!(own(2).iter().map(|(name, _)| *name).collect::<Vec<_>>(), ["USERPROFILE", "APPDATA", "LOCALAPPDATA"]);
        // Un respaldo manipulado no saca las partidas de su sitio.
        for bad in ["../fuera", "a/b", "..", "C:"].into_iter().chain(pruebas_rutas::RUTAS.iter().copied()) {
            let bad = Launch { saves: Some(bad.to_owned()), ..launch.clone() };
            assert_eq!(bad.save_folders(dir.path(), 2).unwrap_err().kind(), ErrorKind::InvalidData);
        }
    }

    #[test]
    fn applying_and_undoing_leaves_every_byte_as_it_was() {
        let table = Table::new();
        let plan = table.plan().unwrap();
        // Calcular no toca nada.
        table.is_original();
        assert!(!table.store().exists());
        assert_eq!(plan.steps().len(), 3);

        apply(&plan, &table.store()).unwrap();
        assert_eq!(table.get("config/video.ini").unwrap(), VIDEO.replace("completa = 1", "completa = 0"));
        assert_eq!(table.get("config/red.cfg").unwrap(), "puerto 1\nmax_jugadores 4\n");
        assert_eq!(table.get("config/tessel.txt").unwrap(), "jugadores=4\n");
        let found = applied(&table.game(), &table.store()).unwrap().unwrap();
        assert_eq!((found.handler.as_str(), found.paths.len()), ("configuracion-local", 3));
        let all = all_applied(&table.store()).unwrap();
        assert_eq!(all, [(table.game().canonicalize().unwrap(), found.clone())]);
        // Con la carpeta que da la lista también se deshace.
        assert_eq!(applied(&all[0].0, &table.store()), Ok(Some(found.clone())));
        assert_eq!(apply(&plan, &table.store()), Err(ApplyError::AlreadyApplied(found.handler)));

        assert!(undo(&table.game(), &table.store(), false).unwrap().is_empty());
        table.is_original();
        assert_eq!(applied(&table.game(), &table.store()), Ok(None));
        assert_eq!(undo(&table.game(), &table.store(), false), Err(ApplyError::NotApplied));
    }

    #[test]
    fn how_the_handler_was_saved_does_not_change_the_result() {
        let table = Table::new();
        let unix = SETUP.replace("\r\n", "\n");
        let result = |raw: &str| plan(&Handler::parse(raw).unwrap(), &table.game(), 4).unwrap();
        assert_eq!(result(&unix), result(&unix.replace('\n', "\r\n")));
    }

    #[test]
    fn what_changed_afterwards_is_not_overwritten_without_asking() {
        let table = Table::new();
        apply(&table.plan().unwrap(), &table.store()).unwrap();
        table.put("config/red.cfg", "lo guardó el juego");
        let undo = |overwrite| undo(&table.game(), &table.store(), overwrite).unwrap();
        assert_eq!(undo(false), ["config/red.cfg"]);
        assert_eq!(table.get("config/red.cfg").unwrap(), "lo guardó el juego");
        assert_eq!(table.get("config/video.ini").as_deref(), Some(VIDEO));
        // El original sigue guardado hasta que se decida.
        assert_eq!(undo(false), ["config/red.cfg"]);
        assert!(undo(true).is_empty());
        table.is_original();
    }

    #[test]
    fn a_failure_halfway_returns_the_game_to_how_it_was() {
        let table = Table::new();
        fs::remove_dir_all(table.game().join("config")).unwrap();
        fs::create_dir(table.game().join("config")).unwrap();
        table.put("config/video.ini", VIDEO);
        table.put("config/red.cfg", NET);
        let mut plan = table.plan().unwrap();
        // El último paso no se puede escribir: su carpeta es un archivo.
        plan.steps[2].path = "bin/juego.exe/tessel.txt".to_owned();
        assert!(apply(&plan, &table.store()).is_err());
        table.is_original();
        assert_eq!(applied(&table.game(), &table.store()), Ok(None));
    }

    #[test]
    fn an_interrupted_change_can_be_undone() {
        let table = Table::new();
        apply(&table.plan().unwrap(), &table.store()).unwrap();
        // Como si se hubiera cortado antes de los dos últimos.
        table.put("config/red.cfg", NET);
        fs::remove_file(table.game().join("config/tessel.txt")).unwrap();
        assert!(undo(&table.game(), &table.store(), false).unwrap().is_empty());
        table.is_original();
    }

    #[test]
    fn a_plan_is_only_applied_to_what_was_shown() {
        let table = Table::new();
        let plan = table.plan().unwrap();
        table.put("config/red.cfg", "otra cosa");
        assert_eq!(
            apply(&plan, &table.store()),
            Err(ApplyError::ChangedMeanwhile("config/red.cfg".into()))
        );
        assert_eq!(table.get("config/video.ini").as_deref(), Some(VIDEO));
        assert_eq!(applied(&table.game(), &table.store()), Ok(None));
    }

    #[test]
    fn a_damaged_backup_touches_nothing() {
        let table = Table::new();
        apply(&table.plan().unwrap(), &table.store()).unwrap();
        let root = table.game().canonicalize().unwrap();
        let dir = backup_dir(&table.store(), &root);
        let changed = table.get("config/video.ini");
        fs::write(dir.join("1"), b"roto").unwrap();
        assert_eq!(undo(&table.game(), &table.store(), true), Err(ApplyError::DamagedBackup));
        assert_eq!(table.get("config/video.ini"), changed);
        fs::write(dir.join(JOURNAL), b"roto").unwrap();
        assert_eq!(undo(&table.game(), &table.store(), true), Err(ApplyError::DamagedBackup));
        assert_eq!(table.get("config/video.ini"), changed);
    }

    #[test]
    fn games_with_anticheat_or_missing_pieces_are_refused() {
        let table = Table::new();
        assert_eq!(plan(&table.handler, &table.game(), 1), Err(ApplyError::Players(1)));
        table.put("config/red.cfg", "nada");
        assert_eq!(table.plan(), Err(ApplyError::TextNotFound("config/red.cfg".into())));
        table.put("config/red.cfg", "max_jugadores 1 max_jugadores 1");
        assert_eq!(table.plan(), Err(ApplyError::TextRepeated("config/red.cfg".into())));
        fs::write(table.game().join("config/red.cfg"), [0xff, 0xfe, b'a', 0]).unwrap();
        assert_eq!(table.plan(), Err(ApplyError::NotText("config/red.cfg".into())));
        fs::remove_file(table.game().join("config/red.cfg")).unwrap();
        assert_eq!(table.plan(), Err(ApplyError::MissingFile("config/red.cfg".into())));
        table.put("config/red.cfg", NET);
        table.put("config/tessel.txt", "");
        assert_eq!(table.plan(), Err(ApplyError::AlreadyExists("config/tessel.txt".into())));
        fs::remove_file(table.game().join("config/tessel.txt")).unwrap();

        let ready = table.plan().unwrap();
        fs::create_dir(table.game().join("EasyAntiCheat")).unwrap();
        assert_eq!(table.plan(), Err(ApplyError::AntiCheat("EasyAntiCheat")));
        // También si apareció después de enseñar el plan.
        assert_eq!(apply(&ready, &table.store()), Err(ApplyError::AntiCheat("EasyAntiCheat")));
        table.is_original();
        fs::remove_file(table.game().join("bin/juego.exe")).unwrap();
        assert_eq!(table.plan(), Err(ApplyError::NoProgram("bin/juego.exe".into())));
    }

    #[test]
    fn only_the_accepted_options_reach_the_game() {
        let table = Table::new();
        let (game, store, exe) = (table.game(), table.store(), table.game().join("bin/juego.exe"));
        let options = |players| launch_options(&game, &store, &exe, players);
        assert_eq!(options(4), Ok(None));
        apply(&table.plan().unwrap(), &store).unwrap();
        let launch = options(4).unwrap().unwrap();
        let seat = |player| Seat { player, players: 4, width: 960, height: 540, x: 0, y: 0 };
        assert_eq!(launch.arguments(&seat(1)), ["-player=1"]);
        assert_eq!(launch.arguments(&seat(4)), ["-player=4"]);
        assert_eq!(options(2), Err(ApplyError::OtherPlayers { accepted: 4, now: 2 }));

        // Otro programa del mismo juego no las recibe.
        fs::write(game.join("bin/otro.exe"), b"exe").unwrap();
        assert_eq!(
            launch_options(&game, &store, &game.join("bin/otro.exe"), 4),
            Err(ApplyError::OtherProgram("bin/juego.exe".into()))
        );
        // Un antitrampas que llegó después, tampoco.
        fs::create_dir(game.join("EasyAntiCheat")).unwrap();
        assert_eq!(options(4), Err(ApplyError::AntiCheat("EasyAntiCheat")));
        fs::remove_dir(game.join("EasyAntiCheat")).unwrap();

        // Al deshacer dejan de pasarse, aunque quede un archivo pendiente.
        table.put("config/red.cfg", "lo guardó el juego");
        assert_eq!(undo(&game, &store, false).unwrap(), ["config/red.cfg"]);
        assert_eq!(options(4), Ok(None));
        assert!(undo(&game, &store, true).unwrap().is_empty());
        table.is_original();
    }

    #[test]
    fn a_handler_with_only_options_is_applied_and_undone() {
        let table = Table::new();
        let raw = include_str!("../ejemplos/opciones-por-jugador.toml");
        let handler = Handler::parse(&raw.replace("\"juego.exe\"", "\"bin/juego.exe\"")).unwrap();
        let ready = plan(&handler, &table.game(), 2).unwrap();
        assert!(ready.steps().is_empty() && !ready.is_empty());
        assert_eq!(ready.options(), handler.options());
        apply(&ready, &table.store()).unwrap();
        let found = applied(&table.game(), &table.store()).unwrap().unwrap();
        assert!(found.paths.is_empty());
        assert_eq!(found.launch.unwrap().options, handler.options());
        assert!(matches!(apply(&ready, &table.store()), Err(ApplyError::AlreadyApplied(_))));
        assert!(undo(&table.game(), &table.store(), false).unwrap().is_empty());
        assert_eq!(applied(&table.game(), &table.store()), Ok(None));
        table.is_original();
    }

    #[test]
    fn a_backup_from_before_the_options_can_still_be_undone() {
        let table = Table::new();
        let raw = SETUP.replace("\r\n", "\n");
        let raw = raw.replace("[\"opciones\", ", "[").replace("argumentos = [\"-player={jugador}\"]\n", "");
        let handler = Handler::parse(&raw).unwrap();
        apply(&plan(&handler, &table.game(), 2).unwrap(), &table.store()).unwrap();
        let root = table.game().canonicalize().unwrap();
        let journal = fs::read_to_string(backup_dir(&table.store(), &root).join(JOURNAL)).unwrap();
        assert!(!journal.contains("launch"));
        let exe = table.game().join("bin/juego.exe");
        assert_eq!(launch_options(&table.game(), &table.store(), &exe, 2), Ok(None));
        assert!(undo(&table.game(), &table.store(), false).unwrap().is_empty());
        table.is_original();
    }

    #[test]
    fn new_folders_go_away_only_if_they_end_up_empty() {
        let table = Table::new();
        let raw = SETUP.replace("config/tessel.txt", "nuevo/dentro/tessel.txt");
        let handler = Handler::parse(&raw).unwrap();
        let go = || apply(&plan(&handler, &table.game(), 2).unwrap(), &table.store()).unwrap();
        go();
        assert!(table.get("nuevo/dentro/tessel.txt").is_some());
        undo(&table.game(), &table.store(), false).unwrap();
        assert!(!table.game().join("nuevo").exists());
        go();
        table.put("nuevo/partida.sav", "del juego");
        undo(&table.game(), &table.store(), false).unwrap();
        assert_eq!(table.get("nuevo/partida.sav").unwrap(), "del juego");
        assert!(!table.game().join("nuevo/dentro").exists());
    }

    #[test]
    fn a_file_that_grew_too_much_can_still_be_returned() {
        let table = Table::new();
        apply(&table.plan().unwrap(), &table.store()).unwrap();
        for path in ["config/red.cfg", "config/tessel.txt"] {
            table.put(path, &"x".repeat(MAX_FILE as usize + 1));
        }
        let undo = |overwrite| undo(&table.game(), &table.store(), overwrite);
        assert_eq!(undo(false), Ok(vec!["config/red.cfg".into(), "config/tessel.txt".into()]));
        assert_eq!(undo(true), Ok(vec![]));
        table.is_original();
    }

    #[test]
    fn a_result_too_big_to_undo_is_refused() {
        let table = Table::new();
        let raw = SETUP.replace("valor = \"0\"", &format!("valor = \"{}\"", "9".repeat(200)));
        let start = "[Video]\nPantallaCompleta=1\n;";
        let text = format!("{start}{}", "x".repeat(MAX_FILE as usize - start.len()));
        table.put("config/video.ini", &text);
        let result = plan(&Handler::parse(&raw).unwrap(), &table.game(), 4);
        // Sin enseñar los 4 MiB si falla.
        assert!(result == Err(ApplyError::NotText("config/video.ini".into())));
        // Justo en el límite sí se puede, y vuelve.
        apply(&table.plan().unwrap(), &table.store()).unwrap();
        assert_eq!(undo(&table.game(), &table.store(), false), Ok(vec![]));
        assert!(table.get("config/video.ini") == Some(text));
    }

    #[test]
    fn two_handlers_never_share_a_file_even_from_different_folders() {
        let table = Table::new();
        let outer = SETUP
            .replace("id = \"configuracion-local\"", "id = \"otro\"")
            .replace("bin/juego.exe", "juego/bin/juego.exe")
            .replace("config/tessel.txt", "juego/config/otro.txt")
            .replace("config/red.cfg", "juego/config/red.cfg")
            .replace("config/video.ini", "juego/config/video.ini")
            .replace("max_jugadores", "puerto");
        let outer = Handler::parse(&outer).unwrap();
        let outside = || plan(&outer, table.dir.path(), 2).unwrap();

        apply(&table.plan().unwrap(), &table.store()).unwrap();
        // Su «original» sería lo que dejó el primero.
        assert_eq!(
            apply(&outside(), &table.store()),
            Err(ApplyError::AlreadyApplied("configuracion-local".into()))
        );
        assert_eq!(undo(&table.game(), &table.store(), false), Ok(vec![]));
        table.is_original();

        // Al revés, lo mismo.
        apply(&outside(), &table.store()).unwrap();
        assert_eq!(
            apply(&table.plan().unwrap(), &table.store()),
            Err(ApplyError::AlreadyApplied("otro".into()))
        );
        assert_eq!(undo(table.dir.path(), &table.store(), false), Ok(vec![]));
        table.is_original();
    }

    #[test]
    fn undoing_in_two_steps_leaves_no_old_copies() {
        let table = Table::new();
        apply(&table.plan().unwrap(), &table.store()).unwrap();
        let dir = backup_dir(&table.store(), &table.game().canonicalize().unwrap());
        table.put("config/red.cfg", "lo guardó el juego");
        assert_eq!(undo(&table.game(), &table.store(), false), Ok(vec!["config/red.cfg".into()]));
        assert_eq!(undo(&table.game(), &table.store(), true), Ok(vec![]));
        table.is_original();
        assert!(!dir.exists());
    }

    /// Como cuando un antivirus lo está mirando o su disco está lleno.
    #[cfg(windows)]
    #[test]
    fn the_game_goes_back_even_if_the_backup_list_cannot_be_written() {
        use std::os::windows::fs::OpenOptionsExt;

        const FILE_SHARE_READ: u32 = 1;
        let table = Table::new();
        apply(&table.plan().unwrap(), &table.store()).unwrap();
        let dir = backup_dir(&table.store(), &table.game().canonicalize().unwrap());
        let busy = fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(dir.join(JOURNAL)).unwrap();
        assert!(undo(&table.game(), &table.store(), false).is_err());
        table.is_original();
        drop(busy);
        // Lo que faltaba se termina después.
        assert_eq!(undo(&table.game(), &table.store(), false), Ok(vec![]));
        assert_eq!(applied(&table.game(), &table.store()), Ok(None));
        table.is_original();
    }

    #[test]
    fn a_reinstalled_game_is_not_touched_without_asking() {
        let table = Table::new();
        let (game, store) = (table.game(), table.store());
        apply(&table.plan().unwrap(), &store).unwrap();
        assert!(!applied(&game, &store).unwrap().unwrap().replaced);
        // Otra instalación en el mismo sitio, que trae los mismos ajustes que dejaba el handler.
        let old = table.dir.path().join("vieja");
        fs::rename(&game, &old).unwrap();
        fs::create_dir_all(game.join("config")).unwrap();
        for path in ["config/video.ini", "config/red.cfg"] {
            fs::copy(old.join(path), game.join(path)).unwrap();
        }
        let before = table.get("config/video.ini");

        assert!(applied(&game, &store).unwrap().unwrap().replaced);
        assert_eq!(undo(&game, &store, false), Ok(vec!["config/video.ini".into(), "config/red.cfg".into()]));
        assert_eq!(table.get("config/video.ini"), before);
        // Al aceptarlo con lo que se enseñó, sí.
        let shown = applied(&game, &store).unwrap().unwrap();
        assert_eq!(undo_shown(&game, &store, &shown), Ok(vec![]));
        assert_eq!(table.get("config/video.ini").as_deref(), Some(VIDEO));
    }

    #[test]
    fn a_failed_apply_leaves_what_it_did_not_write() {
        let table = Table::new();
        let plan = table.plan().unwrap();
        let text = plan.steps.iter().find(|step| step.path == "config/tessel.txt").unwrap().after.clone();
        // Otro crea el tercer archivo, igual al que se iba a crear, mientras se escribe el segundo.
        let result = apply_with(&plan, &table.store(), |step| {
            if step.path == "config/red.cfg" {
                fs::write(table.game().join("config/tessel.txt"), &text).unwrap();
            }
        });
        assert_eq!(result, Err(ApplyError::ChangedMeanwhile("config/tessel.txt".into())));
        assert_eq!(table.get("config/tessel.txt"), Some(text));
        assert_eq!(table.get("config/video.ini").as_deref(), Some(VIDEO));
        assert_eq!(table.get("config/red.cfg").as_deref(), Some(NET));
        assert_eq!(applied(&table.game(), &table.store()), Ok(None));
        assert_eq!(backups(&table.store()), Ok(vec![]));
    }

    #[test]
    fn accepting_to_lose_changes_is_only_for_the_backup_that_was_shown() {
        let table = Table::new();
        let (game, store) = (table.game(), table.store());
        let edit = || fs::write(game.join("config/red.cfg"), "del juego").unwrap();
        apply(&table.plan().unwrap(), &store).unwrap();
        edit();
        assert_eq!(undo(&game, &store, false), Ok(vec!["config/red.cfg".into()]));
        let shown = applied(&game, &store).unwrap().unwrap();

        // Desde otra ventana se termina de deshacer y se aplica otra vez.
        assert_eq!(undo_shown(&game, &store, &shown), Ok(vec![]));
        table.is_original();
        apply(&table.plan().unwrap(), &store).unwrap();
        edit();
        assert!(matches!(undo_shown(&game, &store, &shown), Err(ApplyError::ChangedMeanwhile(_))));
        assert_eq!(table.get("config/red.cfg").as_deref(), Some("del juego"));
    }

    /// Corta de verdad al llegar al segundo archivo: ni termina ni devuelve lo hecho.
    fn cut_halfway(table: &Table) {
        let plan = table.plan().unwrap();
        let cut = std::panic::catch_unwind(|| {
            apply_with(&plan, &table.store(), |step| assert!(step.path != "config/red.cfg", "corte"))
        });
        assert!(cut.is_err());
        assert_ne!(table.get("config/video.ini").as_deref(), Some(VIDEO));
        assert_eq!(table.get("config/red.cfg").as_deref(), Some(NET));
    }

    #[test]
    fn an_apply_cut_halfway_is_told_and_can_be_undone() {
        let table = Table::new();
        let (game, store, exe) = (table.game(), table.store(), table.game().join("bin/juego.exe"));
        cut_halfway(&table);
        let found = applied(&game, &store).unwrap().unwrap();
        assert!(found.incomplete);
        assert_eq!(all_applied(&store).unwrap(), [(game.canonicalize().unwrap(), found)]);
        // Con la mitad de los archivos no se pasan las opciones, ni se aplica encima.
        assert_eq!(
            launch_options(&game, &store, &exe, 4),
            Err(ApplyError::Incomplete("configuracion-local".into()))
        );
        assert!(matches!(apply(&table.plan().unwrap(), &store), Err(ApplyError::AlreadyApplied(_))));
        assert_eq!(undo(&game, &store, false), Ok(vec![]));
        table.is_original();
        assert_eq!(applied(&game, &store), Ok(None));

        // Uno que termina no lleva la marca, ni en el archivo.
        apply(&table.plan().unwrap(), &store).unwrap();
        assert!(!applied(&game, &store).unwrap().unwrap().incomplete);
        let journal = backup_dir(&store, &game.canonicalize().unwrap()).join(JOURNAL);
        assert!(!fs::read_to_string(journal).unwrap().contains("incomplete"));
        assert!(launch_options(&game, &store, &exe, 4).unwrap().is_some());
    }

    #[test]
    fn an_undo_cut_halfway_is_told_and_can_be_finished() {
        let table = Table::new();
        let (game, store) = (table.game(), table.store());
        let ready = table.plan().unwrap();
        apply(&ready, &store).unwrap();
        let cut = std::panic::catch_unwind(|| {
            undo_with(&game, &store, false, |entry| assert!(entry.path != "config/red.cfg", "corte"))
        });
        assert!(cut.is_err());
        assert_eq!(table.get("config/video.ini").as_deref(), Some(VIDEO));
        assert_ne!(table.get("config/red.cfg").as_deref(), Some(NET));
        let found = applied(&game, &store).unwrap().unwrap();
        assert!(found.undoing && !found.incomplete && found.launch.is_none());
        assert_eq!(found.paths.len(), 3);
        assert!(matches!(apply(&ready, &store), Err(ApplyError::AlreadyApplied(_))));

        // Lo que el juego cambió entre medias no se pisa, aunque ya hubiera vuelto.
        table.put("config/video.ini", "lo guardó el juego");
        assert_eq!(undo(&game, &store, false), Ok(vec!["config/video.ini".into()]));
        let found = applied(&game, &store).unwrap().unwrap();
        assert!(!found.undoing && found.paths == ["config/video.ini"]);
        assert_eq!(undo(&game, &store, true), Ok(vec![]));
        table.is_original();
        assert_eq!(applied(&game, &store), Ok(None));
    }

    #[test]
    fn nothing_says_undoing_if_it_did_not_start() {
        let table = Table::new();
        let (game, store) = (table.game(), table.store());
        apply(&table.plan().unwrap(), &store).unwrap();
        let journal = backup_dir(&store, &game.canonicalize().unwrap()).join(JOURNAL);
        assert!(!fs::read_to_string(&journal).unwrap().contains("undoing"));
        // Con un original dañado no se devuelve ninguno: no quedó a medias.
        fs::write(journal.with_file_name("1"), "roto").unwrap();
        assert_eq!(undo(&game, &store, false), Err(ApplyError::DamagedBackup));
        assert!(!applied(&game, &store).unwrap().unwrap().undoing);
    }

    #[test]
    fn a_moved_game_keeps_its_backup_in_sight() {
        let table = Table::new();
        let (game, store) = (table.game(), table.store());
        apply(&table.plan().unwrap(), &store).unwrap();
        let root = game.canonicalize().unwrap();
        let found = applied(&game, &store).unwrap().unwrap();
        assert_eq!(away_backups(&store), Ok(vec![]));

        // Movido, o con otras mayúsculas, que en Windows es la misma carpeta con otro nombre.
        for name in ["movido", "Juego"] {
            let moved = table.dir.path().join(name);
            fs::rename(&game, &moved).unwrap();
            let away = Away { root: root.clone(), backup: backup_dir(&store, &root), applied: found.clone() };
            assert_eq!(away_backups(&store), Ok(vec![away]), "{name}");
            assert_eq!(all_applied(&store), Ok(vec![]));
            // En la carpeta nueva no se adivina ni se toca nada.
            assert_eq!(undo(&moved, &store, true), Err(ApplyError::NotApplied));
            assert_eq!(fs::read_to_string(moved.join("config/red.cfg")).unwrap(), "puerto 1\nmax_jugadores 4\n");
            fs::rename(&moved, &game).unwrap();
        }
        // De vuelta en su sitio se deshace como siempre.
        assert_eq!(away_backups(&store), Ok(vec![]));
        assert_eq!(undo(&game, &store, false), Ok(vec![]));
        table.is_original();
    }

    fn desviar_ruta(original: &str, carpeta: bool, union: bool) -> bool {
        let mut table = Table::new();
        let fuera = table.dir.path().join("fuera");
        // Más abajo de lo que mira el detector de antitrampas, para probar el rechazo de la ruta.
        let ruta = if carpeta { format!("a/b/c/paso/{original}") } else { original.to_owned() };
        let archivo = table.game().join(&ruta);
        if carpeta {
            fs::create_dir_all(archivo.parent().unwrap()).unwrap();
            if let Some(texto) = table.get(original) {
                table.put(&ruta, &texto);
            }
            table.handler = Handler::parse(&SETUP.replace(original, &ruta)).unwrap();
        }
        let listo = table.plan().unwrap();
        let enlace = if carpeta { table.game().join("a").join("b").join("c").join("paso") } else { archivo };
        if enlace.exists() {
            fs::rename(&enlace, &fuera).unwrap();
        }
        let externo = if carpeta { fuera.join(original) } else { fuera.clone() };
        let antes = fs::read(&externo).ok();
        if union {
            pruebas_rutas::unir(&fuera, &enlace);
        } else if !pruebas_rutas::enlazar(&fuera, &enlace) {
            return false;
        }
        assert_eq!(table.plan(), Err(ApplyError::UnsafePath(ruta.clone())));
        assert_eq!(apply(&listo, &table.store()), Err(ApplyError::UnsafePath(ruta)));
        assert_eq!(fs::read(externo).ok(), antes);
        assert_eq!(applied(&table.game(), &table.store()), Ok(None));
        if carpeta || original == "bin/juego.exe" {
            table.is_original();
        }
        true
    }

    #[test]
    fn links_out_of_the_game_are_not_followed() {
        for carpeta in [false, true] {
            for original in ["bin/juego.exe", "config/video.ini", "config/red.cfg", "config/tessel.txt"] {
                if !desviar_ruta(original, carpeta, false) {
                    break;
                }
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn una_union_intermedia_se_rechaza_incluso_despues_del_plan() {
        for original in ["bin/juego.exe", "config/video.ini", "config/red.cfg", "config/tessel.txt"] {
            assert!(desviar_ruta(original, true, true));
        }
    }

    #[test]
    fn las_partidas_no_siguen_enlaces_ni_uniones() {
        let mut launch = Table::new().plan().unwrap().launch.unwrap();
        launch.saves = Some("juego".into());
        for union in [true, false] {
            for parte in ["juego", "juego/jugador-2", "juego/jugador-2/AppData", "juego/jugador-2/Documents"] {
                let dir = tempfile::tempdir().unwrap();
                let base = dir.path().join("partidas");
                let fuera = dir.path().join("fuera");
                let enlace = base.join(parte);
                fs::create_dir_all(enlace.parent().unwrap()).unwrap();
                fs::create_dir(&fuera).unwrap();
                if union {
                    pruebas_rutas::unir(&fuera, &enlace);
                } else if !pruebas_rutas::enlazar(&fuera, &enlace) {
                    break;
                }
                assert_eq!(launch.save_folders(&base, 2).unwrap_err().kind(), ErrorKind::InvalidData, "{parte}");
                assert_eq!(fs::read_dir(&fuera).unwrap().count(), 0);
            }
        }
    }

    #[test]
    fn an_option_goes_to_its_section_and_keeps_the_rest() {
        let text = "a=1\n[Uno]\nb = 2\n; b=3\n\n[Dos]\nb=4\nB=5\n";
        assert_eq!(set(text, Some("uno"), "b", "x"), text.replace("b = 2", "b = x"));
        assert_eq!(set(text, Some("Dos"), "b", "x"), text.replace("b=4\nB=5", "b=x\nB=x"));
        assert_eq!(set(text, Some("Uno"), "c", "x"), text.replace("; b=3\n", "; b=3\nc=x\n"));
        assert_eq!(set(text, None, "a", "x"), text.replace("a=1", "a=x"));
        assert_eq!(set(text, None, "c", "x"), text.replace("a=1\n", "a=1\nc=x\n"));
        assert_eq!(set(text, Some("Tres"), "c", "x"), format!("{text}[Tres]\nc=x\n"));
        assert_eq!(set("[Uno]", Some("Uno"), "c", "x"), "[Uno]\nc=x\n");
        assert_eq!(set("", None, "c", "x"), "c=x\n");
        assert_eq!(set("\u{feff}[Uno]\r\n", None, "c", "x"), "\u{feff}c=x\r\n[Uno]\r\n");
    }
}
