//! El formato de un handler: qué opciones pasar a un juego y qué archivos de configuración tocar para
//! jugar varios en la misma PC. Es solo una descripción: no lleva programas, scripts ni descargas, y
//! leerlo no cambia nada.
//!
//! Lo que necesita se deduce de lo que hace y tiene que coincidir con los permisos que declara.

use std::{collections::BTreeSet, fmt};

use serde::{Deserialize, Serialize};
use tessel_core::security::is_safe_handler_id;

/// La versión del formato que se entiende.
pub const FORMAT: i64 = 1;
/// Lo que puede medir el archivo de un handler.
pub const MAX_BYTES: usize = 64 * 1024;
const MAX_ARGUMENTS: usize = 32;
const MAX_CHANGES: usize = 32;
/// Un nombre, una clave o una opción.
const MAX_SHORT: usize = 256;
/// Un texto que se busca o se escribe.
const MAX_LONG: usize = 16 * 1024;
const MAX_PLAYERS: u8 = 8;

/// Los únicos archivos que un handler puede crear o cambiar: texto de configuración.
const EDITABLE: &[&str] =
    &["cfg", "conf", "config", "ini", "json", "properties", "settings", "toml", "txt", "xml", "yaml", "yml"];

/// También son texto, pero le dicen al juego qué programas cargar, aunque estén en otra carpeta o en otro equipo.
const LOADERS: &[&str] = &[
    ".exe.config", ".dll.config", ".deps.json", ".runtimeconfig.json", ".runtimeconfig.dev.json", "doorstop_config.ini",
];

/// Lo que se sabe al abrir cada copia.
const PER_COPY: &[&str] = &["jugador", "jugadores", "ancho", "alto", "x", "y"];
/// Los archivos los comparten todas las copias.
const SHARED: &[&str] = &["jugadores"];

/// Lo que un handler pide poder hacer.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum Permission {
    /// Pasar opciones al abrir el juego.
    #[serde(rename = "opciones")]
    Options,
    /// Cambiar archivos de configuración que ya existen.
    #[serde(rename = "cambiar-archivos")]
    ChangeFiles,
    /// Crear archivos de configuración nuevos.
    #[serde(rename = "crear-archivos")]
    CreateFiles,
    /// Dar a cada jugador, menos al primero, su propia carpeta de partidas.
    #[serde(rename = "separar-partidas")]
    SeparateSaves,
}

impl Permission {
    pub fn key(self) -> &'static str {
        match self {
            Self::Options => "opciones",
            Self::ChangeFiles => "cambiar-archivos",
            Self::CreateFiles => "crear-archivos",
            Self::SeparateSaves => "separar-partidas",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Name {
    pub en: String,
    pub es: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Game {
    /// El programa, desde la carpeta del juego.
    #[serde(rename = "programa")]
    pub program: String,
    /// De cuántos a cuántos jugadores.
    #[serde(rename = "jugadores")]
    pub players: [u8; 2],
}

/// Un cambio en un archivo de la carpeta del juego.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "accion", deny_unknown_fields)]
pub enum FileChange {
    /// Un archivo que no existía.
    #[serde(rename = "crear")]
    Create {
        #[serde(rename = "ruta")]
        path: String,
        #[serde(rename = "texto")]
        text: String,
    },
    /// Cambia un texto que tiene que aparecer una sola vez.
    #[serde(rename = "cambiar")]
    Replace {
        #[serde(rename = "ruta")]
        path: String,
        #[serde(rename = "buscar")]
        find: String,
        #[serde(rename = "poner")]
        put: String,
    },
    /// Pone `clave=valor` en un archivo como los `.ini`. Sin sección, antes de la primera.
    #[serde(rename = "opcion")]
    Set {
        #[serde(rename = "ruta")]
        path: String,
        #[serde(rename = "seccion")]
        #[serde(skip_serializing_if = "Option::is_none")]
        section: Option<String>,
        #[serde(rename = "clave")]
        key: String,
        #[serde(rename = "valor")]
        value: String,
    },
}

impl FileChange {
    pub fn path(&self) -> &str {
        match self {
            Self::Create { path, .. } | Self::Replace { path, .. } | Self::Set { path, .. } => path,
        }
    }

    pub fn permission(&self) -> Permission {
        match self {
            Self::Create { .. } => Permission::CreateFiles,
            Self::Replace { .. } | Self::Set { .. } => Permission::ChangeFiles,
        }
    }
}

/// Dónde guarda cada copia.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub enum Saves {
    /// Donde siempre, todas en el mismo sitio.
    #[default]
    #[serde(rename = "juntas")]
    Shared,
    /// La primera donde siempre y cada una de las demás en su carpeta.
    #[serde(rename = "separadas")]
    Separate,
}

impl Saves {
    fn is_shared(&self) -> bool {
        *self == Self::Shared
    }
}

/// Lo sencillo va antes que las tablas: así se escribe en TOML.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Raw {
    #[serde(rename = "formato")]
    pub(crate) format: i64,
    pub(crate) id: String,
    pub(crate) version: String,
    #[serde(rename = "autor")]
    pub(crate) author: String,
    #[serde(rename = "licencia")]
    pub(crate) license: String,
    #[serde(rename = "permisos")]
    pub(crate) permissions: Vec<Permission>,
    #[serde(rename = "partidas", default, skip_serializing_if = "Saves::is_shared")]
    pub(crate) saves: Saves,
    #[serde(rename = "argumentos", default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) arguments: Vec<String>,
    #[serde(rename = "nombre")]
    pub(crate) name: Name,
    #[serde(rename = "juego")]
    pub(crate) game: Game,
    #[serde(rename = "archivo", default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) changes: Vec<FileChange>,
}

/// Un handler que ya pasó todas las comprobaciones. Solo se obtiene con [`Handler::parse`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handler(Raw);

impl Handler {
    pub fn parse(raw: &str) -> Result<Self, Rejected> {
        #[derive(Deserialize)]
        struct Version {
            formato: Option<i64>,
        }
        if raw.len() > MAX_BYTES {
            return Err(Rejected::TooBig);
        }
        // Los textos no dependen de con qué saltos de línea se guardó el handler.
        let raw = &raw.replace("\r\n", "\n");
        // Uno más nuevo puede traer campos que aquí parecerían errores.
        let version: Version = toml::from_str(raw).map_err(unreadable)?;
        match version.formato {
            Some(FORMAT) => {}
            Some(newer) if newer > FORMAT => return Err(Rejected::Newer(newer)),
            _ => return Err(Rejected::NoFormat),
        }
        let raw: Raw = toml::from_str(raw).map_err(unreadable)?;
        let problems = check(&raw);
        if problems.is_empty() { Ok(Self(raw)) } else { Err(Rejected::Problems(problems)) }
    }

    pub fn id(&self) -> &str {
        &self.0.id
    }

    pub fn version(&self) -> &str {
        &self.0.version
    }

    pub fn author(&self) -> &str {
        &self.0.author
    }

    pub fn license(&self) -> &str {
        &self.0.license
    }

    pub fn name(&self) -> &Name {
        &self.0.name
    }

    pub fn program(&self) -> &str {
        &self.0.game.program
    }

    /// De cuántos a cuántos jugadores.
    pub fn players(&self) -> [u8; 2] {
        self.0.game.players
    }

    pub fn allows(&self, players: u8) -> bool {
        let [least, most] = self.0.game.players;
        (least..=most).contains(&players)
    }

    /// Lo que hay que enseñar antes de aceptarlo.
    pub fn permissions(&self) -> BTreeSet<Permission> {
        needed(&self.0)
    }

    pub fn changes(&self) -> &[FileChange] {
        &self.0.changes
    }

    pub fn saves(&self) -> Saves {
        self.0.saves
    }

    /// Las opciones como están escritas, sin rellenar.
    pub fn options(&self) -> &[String] {
        &self.0.arguments
    }

    /// Las opciones de una copia. Cada una llega entera al juego: nunca pasan por una consola.
    pub fn arguments(&self, seat: &Seat) -> Vec<String> {
        seat.fill(&self.0.arguments)
    }
}

/// Lo que cambia de una copia del juego a otra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seat {
    /// Desde 1.
    pub player: u8,
    pub players: u8,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
}

impl Seat {
    pub(crate) fn fill(&self, options: &[String]) -> Vec<String> {
        options.iter().map(|option| fill(option, |name| self.value(name))).collect()
    }

    fn value(&self, name: &str) -> Option<String> {
        Some(match name {
            "jugador" => self.player.to_string(),
            "jugadores" => self.players.to_string(),
            "ancho" => self.width.to_string(),
            "alto" => self.height.to_string(),
            "x" => self.x.to_string(),
            "y" => self.y.to_string(),
            _ => return None,
        })
    }
}

/// Un texto para un archivo compartido por todas las copias.
pub(crate) fn shared_text(text: &str, players: u8) -> String {
    fill(text, |name| (name == "jugadores").then(|| players.to_string()))
}

/// Los nombres entre llaves de un texto. Unas llaves con otra cosa dentro, como en JSON, son texto.
fn placeholders(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.match_indices('{').filter_map(|(start, _)| {
        let rest = &text[start + 1..];
        let name = &rest[..rest.find('}')?];
        (!name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase())).then_some((start, name))
    })
}

fn fill(text: &str, value: impl Fn(&str) -> Option<String>) -> String {
    let (mut out, mut done) = (String::with_capacity(text.len()), 0);
    for (start, name) in placeholders(text) {
        if let Some(value) = value(name) {
            out.push_str(&text[done..start]);
            out.push_str(&value);
            done = start + name.len() + 2;
        }
    }
    out.push_str(&text[done..]);
    out
}

fn unreadable(error: toml::de::Error) -> Rejected {
    Rejected::Unreadable(error.to_string())
}

/// Por qué no se acepta un handler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rejected {
    TooBig,
    /// No es TOML, le falta un campo o tiene uno que no existe. Dice la línea.
    Unreadable(String),
    NoFormat,
    /// Es de una versión más nueva del formato.
    Newer(i64),
    Problems(Vec<Problem>),
}

/// Algo que corregir y en qué campo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub field: String,
    pub reason: Reason,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    Empty,
    TooLong,
    TooMany,
    /// Saltos de línea u otros caracteres que no se ven.
    ControlCharacters,
    BadId,
    BadVersion,
    BadPlayers,
    /// Sale de la carpeta del juego o Windows no la entiende igual que los demás.
    UnsafePath,
    NotAProgram,
    NotEditable,
    /// Decide qué programas carga el juego.
    LoadsPrograms,
    UnknownPlaceholder(String),
    /// Hace algo que no declaró.
    Undeclared(Permission),
    /// Pide algo que no usa.
    Unused(Permission),
    /// Un archivo que se crea no puede tener otro cambio.
    CreatedTwice,
    /// Otro paso usa este archivo como carpeta, o al revés.
    FileAsFolder,
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("está vacío"),
            Self::TooLong => f.write_str("es demasiado largo"),
            Self::TooMany => f.write_str("tiene demasiados elementos"),
            Self::ControlCharacters => f.write_str("tiene saltos de línea o caracteres que no se ven"),
            Self::BadId => f.write_str("solo puede tener letras sin acento, números, «-» y «_»"),
            Self::BadVersion => f.write_str("debe ser como 1.0.0"),
            Self::BadPlayers => write!(f, "debe ir de menos a más, entre 1 y {MAX_PLAYERS}"),
            Self::UnsafePath => f.write_str("no es una ruta dentro de la carpeta del juego, separada con «/»"),
            Self::NotAProgram => f.write_str("debe terminar en .exe"),
            Self::NotEditable => write!(f, "solo puede ser un archivo de texto: {}", EDITABLE.join(", ")),
            Self::LoadsPrograms => f.write_str("decide qué programas carga el juego: un handler no puede tocarlo"),
            Self::UnknownPlaceholder(name) => write!(f, "«{{{name}}}» no se puede usar aquí"),
            Self::Undeclared(permission) => write!(f, "falta declarar «{}»", permission.key()),
            Self::Unused(permission) => write!(f, "«{}» no hace falta", permission.key()),
            Self::CreatedTwice => f.write_str("crea un archivo que también cambia o crea en otro paso"),
            Self::FileAsFolder => f.write_str("usa como carpeta un archivo de otro paso"),
        }
    }
}

impl fmt::Display for Rejected {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooBig => write!(f, "El handler pasa de {} KiB", MAX_BYTES / 1024),
            Self::Unreadable(error) => write!(f, "El handler no se entiende: {error}"),
            Self::NoFormat => write!(f, "Falta «formato = {FORMAT}»"),
            Self::Newer(format) => write!(f, "El handler usa el formato {format}, de una versión más nueva"),
            Self::Problems(problems) => {
                for (i, problem) in problems.iter().enumerate() {
                    let start = if i == 0 { "" } else { "\n" };
                    write!(f, "{start}{}: {}", problem.field, problem.reason)?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for Rejected {}

pub(crate) fn needed(raw: &Raw) -> BTreeSet<Permission> {
    let options = (!raw.arguments.is_empty()).then_some(Permission::Options);
    let saves = (raw.saves == Saves::Separate).then_some(Permission::SeparateSaves);
    raw.changes.iter().map(FileChange::permission).chain(options).chain(saves).collect()
}

#[derive(Default)]
struct Check(Vec<Problem>);

impl Check {
    fn add(&mut self, field: &str, reason: Reason) {
        self.0.push(Problem { field: field.to_owned(), reason });
    }

    /// Una sola línea que se puede enseñar.
    fn line(&mut self, field: &str, text: &str) {
        if text.trim().is_empty() {
            self.add(field, Reason::Empty);
        } else if text.len() > MAX_SHORT {
            self.add(field, Reason::TooLong);
        } else if text.chars().any(hides) {
            self.add(field, Reason::ControlCharacters);
        }
    }

    fn long(&mut self, field: &str, text: &str) {
        if text.len() > MAX_LONG {
            self.add(field, Reason::TooLong);
        }
        if text.contains('\0') {
            self.add(field, Reason::ControlCharacters);
        }
    }

    /// Lo que se escribe en un archivo: varias líneas, sin nada que no se vea al enseñarlo.
    fn written(&mut self, field: &str, text: &str) {
        self.long(field, text);
        let hidden = |c| hides(c) && !matches!(c, '\0' | '\n' | '\t');
        if text.replace("\r\n", "\n").chars().any(hidden) {
            self.add(field, Reason::ControlCharacters);
        }
    }

    fn placeholders(&mut self, field: &str, text: &str, allowed: &[&str]) {
        for (_, name) in placeholders(text) {
            if !allowed.contains(&name) {
                self.add(field, Reason::UnknownPlaceholder(name.to_owned()));
            }
        }
    }

    /// Cierto si la ruta sirve.
    fn path(&mut self, field: &str, path: &str) -> bool {
        let safe = is_portable_path(path);
        if !safe {
            self.add(field, Reason::UnsafePath);
        }
        safe
    }
}

/// Controles y marcas de dirección, que harían leer otra cosa de la que hay.
pub(crate) fn hides(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}'
        )
}

/// Una ruta que significa lo mismo en todos los sistemas y no sale de su carpeta. Windows quita los
/// puntos y espacios del final, reserva nombres como `CON`, abre otra parte del archivo con `:` y da a los
/// nombres largos otro corto, como `PARTID~1.TXT`, que esconde su nombre y su extensión.
pub(crate) fn is_portable_path(path: &str) -> bool {
    let reserved = |stem: &str| {
        let stem = stem.trim_end().to_ascii_uppercase();
        matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
            || ["COM", "LPT"].iter().any(|port| {
                stem.strip_prefix(port).is_some_and(|n| {
                    let mut n = n.chars();
                    matches!((n.next(), n.next()), (Some('0'..='9' | '¹' | '²' | '³'), None))
                })
            })
    };
    let short = |part: &str| {
        let (stem, ext) = part.rsplit_once('.').unwrap_or((part, ""));
        stem.len() <= 8
            && ext.len() <= 3
            && stem.rsplit_once('~').is_some_and(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    path.len() <= MAX_SHORT
        && path.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with(' ')
                && !part.ends_with(['.', ' '])
                && !part.chars().any(|c| hides(c) || r#"<>:"\|?*"#.contains(c))
                && !reserved(part.split('.').next().unwrap_or(part))
                && !short(part)
        })
}

pub(crate) fn extension(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase()).unwrap_or_default()
}

fn is_version(version: &str) -> bool {
    let parts: Vec<_> = version.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|part| {
            (1..=5).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit())
        })
}

pub(crate) fn valid_id(id: &str) -> bool {
    is_safe_handler_id(id) && id.trim() == id && is_portable_path(id)
}

fn check(raw: &Raw) -> Vec<Problem> {
    let mut check = Check::default();
    // Sin espacios alrededor: el id también da nombre a la carpeta de su respaldo.
    if !valid_id(&raw.id) {
        check.add("id", Reason::BadId);
    }
    if !is_version(&raw.version) {
        check.add("version", Reason::BadVersion);
    }
    for (field, text) in [
        ("autor", &raw.author),
        ("licencia", &raw.license),
        ("nombre.en", &raw.name.en),
        ("nombre.es", &raw.name.es),
    ] {
        check.line(field, text);
    }
    if check.path("juego.programa", &raw.game.program) && extension(&raw.game.program) != "exe" {
        check.add("juego.programa", Reason::NotAProgram);
    }
    let [least, most] = raw.game.players;
    if least == 0 || least > most || most > MAX_PLAYERS {
        check.add("juego.jugadores", Reason::BadPlayers);
    }
    check_arguments(raw, &mut check);
    check_changes(raw, &mut check);

    let (needed, declared) = (needed(raw), raw.permissions.iter().copied().collect::<BTreeSet<_>>());
    for &permission in needed.difference(&declared) {
        check.add("permisos", Reason::Undeclared(permission));
    }
    for &permission in declared.difference(&needed) {
        check.add("permisos", Reason::Unused(permission));
    }
    check.0
}

fn check_arguments(raw: &Raw, check: &mut Check) {
    if raw.arguments.len() > MAX_ARGUMENTS {
        check.add("argumentos", Reason::TooMany);
    }
    for (i, argument) in raw.arguments.iter().enumerate() {
        let field = format!("argumentos[{}]", i + 1);
        check.line(&field, argument);
        check.placeholders(&field, argument, PER_COPY);
    }
}

fn check_changes(raw: &Raw, check: &mut Check) {
    if raw.changes.len() > MAX_CHANGES {
        check.add("archivo", Reason::TooMany);
    }
    for (i, change) in raw.changes.iter().enumerate() {
        let at = |name: &str| format!("archivo[{}].{name}", i + 1);
        if check.path(&at("ruta"), change.path()) {
            let path = change.path().to_lowercase();
            if !EDITABLE.contains(&extension(&path).as_str()) {
                check.add(&at("ruta"), Reason::NotEditable);
            } else if LOADERS.iter().any(|end| path.ends_with(end)) {
                check.add(&at("ruta"), Reason::LoadsPrograms);
            }
        }
        let same = |other: &FileChange| other.path().to_lowercase() == change.path().to_lowercase();
        let created = |change: &FileChange| matches!(change, FileChange::Create { .. });
        if raw.changes[..i].iter().any(|other| same(other) && (created(other) || created(change))) {
            check.add(&at("ruta"), Reason::CreatedTwice);
        }
        // Aplicarlo dejaría una carpeta donde va el archivo, y deshacerlo no podría quitarla.
        let within = |file: &str, folder: &str| {
            file.to_lowercase().strip_prefix(&folder.to_lowercase()).is_some_and(|rest| rest.starts_with('/'))
        };
        let crossed =
            |other: &FileChange| within(other.path(), change.path()) || within(change.path(), other.path());
        if raw.changes[..i].iter().any(crossed) {
            check.add(&at("ruta"), Reason::FileAsFolder);
        }
        match change {
            FileChange::Create { text, .. } => {
                check.written(&at("texto"), text);
                check.placeholders(&at("texto"), text, SHARED);
            }
            FileChange::Replace { find, put, .. } => {
                if find.trim().is_empty() {
                    check.add(&at("buscar"), Reason::Empty);
                }
                check.long(&at("buscar"), find);
                check.written(&at("poner"), put);
                check.placeholders(&at("poner"), put, SHARED);
            }
            FileChange::Set { section, key, value, .. } => {
                if let Some(section) = section {
                    check.line(&at("seccion"), section);
                    if section.contains(['[', ']']) {
                        check.add(&at("seccion"), Reason::ControlCharacters);
                    }
                }
                check.line(&at("clave"), key);
                if key.contains('=') || key.trim_start().starts_with(['[', ';', '#']) {
                    check.add(&at("clave"), Reason::ControlCharacters);
                }
                // Un valor vacío es válido.
                if !value.is_empty() {
                    check.line(&at("valor"), value);
                }
                check.placeholders(&at("valor"), value, SHARED);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas_rutas;

    const OPTIONS: &str = include_str!("../ejemplos/opciones-por-jugador.toml");
    const SETUP: &str = include_str!("../ejemplos/configuracion-local.toml");

    fn problems(raw: &str) -> Vec<(String, Reason)> {
        match Handler::parse(raw) {
            Err(Rejected::Problems(all)) => all.into_iter().map(|p| (p.field, p.reason)).collect(),
            other => panic!("{other:?}"),
        }
    }

    /// El ejemplo con un trozo cambiado, y su único problema.
    fn only(raw: &str, from: &str, to: &str) -> (String, Reason) {
        assert_eq!(raw.matches(from).count(), 1, "{from}");
        let found = problems(&raw.replace(from, to));
        assert_eq!(found.len(), 1, "{found:?}");
        found.into_iter().next().unwrap()
    }

    #[test]
    fn the_examples_are_valid_and_say_what_they_need() {
        let options = Handler::parse(OPTIONS).unwrap();
        assert_eq!(options.permissions(), [Permission::Options].into());
        assert!(options.allows(2) && options.allows(4) && !options.allows(1) && !options.allows(5));
        let seat = Seat { player: 2, players: 4, width: 960, height: 540, x: -960, y: 0 };
        assert_eq!(options.arguments(&seat), ["-windowed", "-w=960", "-h=540", "-player=2"]);

        let setup = Handler::parse(SETUP).unwrap();
        assert_eq!(setup.permissions().len(), 3);
        assert_eq!(setup.changes().len(), 3);
        assert_eq!((setup.id(), setup.program()), ("configuracion-local", "bin/juego.exe"));
    }

    #[test]
    fn permissions_have_to_match_what_it_does() {
        assert_eq!(
            only(OPTIONS, r#"["opciones"]"#, "[]"),
            ("permisos".into(), Reason::Undeclared(Permission::Options))
        );
        assert_eq!(
            only(OPTIONS, r#"["opciones"]"#, r#"["opciones", "crear-archivos"]"#),
            ("permisos".into(), Reason::Unused(Permission::CreateFiles))
        );
        let unknown = OPTIONS.replace(r#"["opciones"]"#, r#"["opciones", "red"]"#);
        assert!(matches!(Handler::parse(&unknown), Err(Rejected::Unreadable(_))));
    }

    #[test]
    fn paths_never_leave_the_game_folder() {
        for bad in [
            "", "/x.ini", "../x.ini", "a/../x.ini", "./x.ini", "a//x.ini", "C:/x.ini", "x.ini:otro.ini",
            r"a\\x.ini", "a./x.ini", "a /x.ini", "x.ini.", "con.ini", "a/NUL.txt", "com1.cfg", "LPT9 .ini", "a?.ini",
            "~/../x.ini",
        ] {
            let (field, reason) = only(SETUP, "config/video.ini", bad);
            assert_eq!((field.as_str(), reason), ("archivo[1].ruta", Reason::UnsafePath), "{bad}");
        }
        for &bad in pruebas_rutas::RUTAS {
            for (original, field) in [
                ("bin/juego.exe", "juego.programa"),
                ("config/video.ini", "archivo[1].ruta"),
                ("config/red.cfg", "archivo[2].ruta"),
                ("config/tessel.txt", "archivo[3].ruta"),
            ] {
                let (found, reason) = only(SETUP, original, bad);
                assert_eq!((found.as_str(), reason), (field, Reason::UnsafePath), "{bad}");
            }
            // El id da nombre a la carpeta de partidas separadas.
            assert_eq!(only(SETUP, "configuracion-local", bad), ("id".into(), Reason::BadId), "{bad}");
        }
        for good in ["x.ini", "Mi juego/ajustes.INI", "a/console.cfg", ".oculto/x.json"] {
            Handler::parse(&SETUP.replace("config/video.ini", good)).unwrap();
        }
    }

    #[test]
    fn only_text_settings_can_be_touched_and_only_an_exe_opened() {
        for bad in ["steam_api64.dll", "abrir.bat", "x.ps1", "guardado", "x.ini.exe", "x.lnk"] {
            let (_, reason) = only(SETUP, "config/video.ini", bad);
            assert_eq!(reason, Reason::NotEditable, "{bad}");
        }
        for bad in [
            "bin/juego.exe.config", "Juego.EXE.Config", "motor.dll.config", "juego.deps.json",
            "juego.runtimeconfig.json", "juego.runtimeconfig.dev.json", "doorstop_config.ini",
        ] {
            for original in ["config/video.ini", "config/red.cfg", "config/tessel.txt"] {
                let (_, reason) = only(SETUP, original, bad);
                assert_eq!(reason, Reason::LoadsPrograms, "{bad}");
            }
        }
        for good in ["config/juego.config", "deps.json", "exe.config"] {
            Handler::parse(&SETUP.replace("config/video.ini", good)).unwrap();
        }
        let (_, reason) = only(OPTIONS, "juego.exe", "juego.bat");
        assert_eq!(reason, Reason::NotAProgram);
    }

    #[test]
    fn a_name_in_braces_has_to_exist_but_json_is_just_text() {
        assert_eq!(
            only(OPTIONS, "{ancho}", "{clave}"),
            ("argumentos[2]".into(), Reason::UnknownPlaceholder("clave".into()))
        );
        // Los archivos los comparten todas las copias: ahí no hay «jugador».
        assert_eq!(
            only(SETUP, "max_jugadores {jugadores}", "{jugador}"),
            ("archivo[2].poner".into(), Reason::UnknownPlaceholder("jugador".into()))
        );
        assert_eq!(shared_text(r#"{"a": {}, "n": {jugadores}} {"#, 3), r#"{"a": {}, "n": 3} {"#);
    }

    #[test]
    fn a_created_file_has_no_other_change() {
        let (field, reason) = only(SETUP, "config/tessel.txt", "CONFIG/Red.cfg");
        assert_eq!((field.as_str(), reason), ("archivo[3].ruta", Reason::CreatedTwice));
    }

    #[test]
    fn a_file_is_not_also_the_folder_of_another() {
        for (created, changed) in
            [("config/red.cfg/a.txt", "config/red.cfg"), ("ajustes.txt", "Ajustes.TXT/red.cfg")]
        {
            let raw = SETUP.replace("config/tessel.txt", created).replace("config/red.cfg\"", &format!("{changed}\""));
            assert!(matches!(Handler::parse(&raw), Err(Rejected::Problems(_))), "{created}");
        }
    }

    #[test]
    fn short_windows_names_are_not_accepted() {
        // `PARTID~1.TXT` puede ser `partida.txtguardado`: ni la ruta ni la extensión dicen cuál es.
        for bad in ["PARTID~1.TXT", "CONFIG~1/video.ini", "config/a~12.ini"] {
            let (field, reason) = only(SETUP, "config/video.ini", bad);
            assert_eq!((field.as_str(), reason), ("archivo[1].ruta", Reason::UnsafePath), "{bad}");
        }
        for good in ["guardado~1.ini", "a~b.ini", "~1 copia.ini", "ajuste~1.config"] {
            Handler::parse(&SETUP.replace("config/video.ini", good)).unwrap();
        }
    }

    #[test]
    fn what_is_written_is_what_is_shown() {
        for hidden in ["\\u202E", "\\u2028", "\\u061C", "\\u00AD", "\\r"] {
            let author = format!("autor = \"A{hidden}b\"");
            assert_eq!(
                only(OPTIONS, "autor = \"TesselGG\"", &author),
                ("autor".into(), Reason::ControlCharacters),
                "{hidden}"
            );
            assert_eq!(
                only(SETUP, "\"max_jugadores {jugadores}\"", &format!("\"a{hidden}b\"")),
                ("archivo[2].poner".into(), Reason::ControlCharacters),
                "{hidden}"
            );
        }
        let lines = SETUP.replace("\"max_jugadores {jugadores}\"", r#""a\tb\r\nc\nd""#);
        Handler::parse(&lines).unwrap();
    }

    #[test]
    fn unknown_fields_and_other_formats_are_not_accepted() {
        for extra in ["script = \"x\"\n", "descarga = \"https://ejemplo.invalid\"\n"] {
            let raw = format!("{extra}{OPTIONS}");
            assert!(matches!(Handler::parse(&raw), Err(Rejected::Unreadable(_))), "{extra}");
        }
        let newer = OPTIONS.replace("formato = 1", "formato = 2\nnuevo = 1");
        assert_eq!(Handler::parse(&newer), Err(Rejected::Newer(2)));
        assert_eq!(Handler::parse(&OPTIONS.replace("formato = 1", "")), Err(Rejected::NoFormat));
        assert_eq!(Handler::parse(&" ".repeat(MAX_BYTES + 1)), Err(Rejected::TooBig));
    }

    #[test]
    fn every_problem_is_told_at_once_with_its_field() {
        let raw = OPTIONS
            .replace("id = \"opciones-por-jugador\"", "id = \"../otro\"")
            .replace("1.0.0", "uno")
            .replace("[2, 4]", "[4, 9]")
            .replace("autor = \"TesselGG\"", "autor = \"A\\u202Eb\"");
        let fields: Vec<_> = problems(&raw).into_iter().map(|(field, _)| field).collect();
        assert_eq!(fields, ["id", "version", "autor", "juego.jugadores"]);
        let text = Handler::parse(&raw).unwrap_err().to_string();
        assert_eq!(text.lines().count(), 4, "{text}");
    }
}
