//! Textos de la pantalla de handlers y de sus errores.

use tessel_handlers::{
    apply::ApplyError,
    catalog::CatalogError,
    format::{Permission, Reason, Rejected},
    moved::FileState,
};

use super::Idioma;
use crate::handlers::Fallo;

pares! {
    pub const SUBTITULO = (
        "A handler prepares a game for several players on this PC. You see every change before accepting it, and you can undo it.",
        "Un handler prepara un juego para varios jugadores en esta PC. Ves cada cambio antes de aceptarlo y lo puedes deshacer."
    );
    pub const AGREGAR = ("Add handler…", "Agregar handler…");
    pub const SELECTOR = ("Choose a handler (.toml)", "Elige un handler (.toml)");
    pub const SIN_CARPETA = (
        "Handlers are not available in a temporary session: there would be nowhere to keep the backups.",
        "Los handlers no están disponibles en una sesión temporal: no habría dónde guardar los respaldos."
    );
    pub const LEYENDO = ("Loading…", "Cargando…");
    pub const VACIO = (
        "You have no handlers yet. Add a .toml file you trust, or create one.",
        "Todavía no tienes handlers. Agrega un archivo .toml en el que confíes o crea uno."
    );
    pub const TUS_HANDLERS = ("Your handlers", "Tus handlers");
    pub const APLICADOS = ("Applied to your games", "Aplicados en tus juegos");
    pub const LEJOS = ("Backups of games that are no longer there", "Respaldos de juegos que ya no están ahí");
    pub const RECONECTAR = ("Reconnect", "Reconectar");
    pub const RECONECTAR_QUE = (
        "Reconnecting does not change the game: it joins the backup to this folder, so you can undo it there.",
        "Reconectar no cambia el juego: une el respaldo con esta carpeta, para que puedas deshacerlo ahí."
    );
    pub const RECONECTADO = (
        "The backup is joined to the new folder. You can undo it whenever you want.",
        "El respaldo ya está unido a la carpeta nueva. Puedes deshacerlo cuando quieras."
    );
    pub const VARIAS_CARPETAS = (
        "More than one folder may be the game. Reconnect the one you moved.",
        "Más de una carpeta puede ser el juego. Reconecta la que moviste."
    );
    pub const NINGUNA_CARPETA = (
        "It was not found in your library. You can choose its folder.",
        "No se encontró en tu biblioteca. Puedes elegir su carpeta."
    );
    pub const POR_TIENDA = ("Its store says the game is here", "Su tienda dice que el juego está aquí");
    pub const POR_CARPETA = ("It is the same folder, moved or renamed", "Es la misma carpeta, movida o con otro nombre");
    pub const POR_ARCHIVOS = ("Recognized by its files", "Reconocido por sus archivos");
    pub const POR_PROGRAMA = (
        "It has the game program. This handler changes no files, so nothing else can be checked",
        "Tiene el programa del juego. Este handler no cambia archivos, así que no se puede comprobar nada más"
    );
    pub const QUITAR_RESPALDO = ("Remove this backup…", "Quitar este respaldo…");
    pub const NO_SE_PUEDE_QUITAR = (
        "It cannot be removed for now: the folder that held the game is not there either, or it was loose on a disk. The disk may be disconnected.",
        "Por ahora no se puede quitar: tampoco está la carpeta donde estaba el juego, o estaba suelto en un disco. El disco puede estar desconectado."
    );
    pub const BORRAR = ("Delete forever", "Borrar para siempre");
    pub const CANCELAR = ("Cancel", "Cancelar");
    pub const RESPALDO_BORRADO = ("The backup was deleted.", "Se borró el respaldo.");
    pub const DESHACER = ("Undo", "Deshacer");
    pub const DESHACER_TODO = ("Restore the originals anyway", "Devolver los originales de todos modos");
    pub const USAR = ("Use in a game", "Usar en un juego");
    pub const CERRAR = ("Close", "Cerrar");
    pub const QUITAR = ("Remove", "Quitar");
    pub const PIDE = ("It asks to:", "Pide poder:");
    pub const OPCIONES = ("Options for each copy", "Opciones de cada copia");
    pub const OPCIONES_CUANDO = (
        "Each copy opened in split screen receives them. What is between braces, such as the player number, is filled in for each one.",
        "Las recibe cada copia que se abre en pantalla dividida. Lo que va entre llaves, como el número de jugador, se rellena en cada una."
    );
    pub const ELIGE_JUEGO = ("Game", "Juego");
    pub const OTRA_CARPETA = ("Another folder…", "Otra carpeta…");
    pub const SELECTOR_JUEGO = ("Choose the game folder", "Elige la carpeta del juego");
    pub const JUGADORES = ("Players", "Jugadores");
    pub const MENOS = ("One player fewer", "Un jugador menos");
    pub const MAS = ("One player more", "Un jugador más");
    pub const VER_CAMBIOS = ("See the changes", "Ver los cambios");
    pub const CAMBIOS = ("This is what will change", "Esto es lo que va a cambiar");
    pub const ARCHIVO_NUEVO = ("New file", "Archivo nuevo");
    pub const ARCHIVO_CAMBIA = ("Changes", "Cambia");
    pub const APLICAR = ("Apply", "Aplicar");
    pub const SIN_CAMBIOS = (
        "There is nothing to change in this game.",
        "No hay nada que cambiar en este juego."
    );
    pub const OTRA_INSTALACION = (
        "This folder is not the one the handler was applied to: the game was reinstalled or replaced. Its files are not touched unless you ask. Restoring the originals puts the old settings in this installation.",
        "Esta carpeta no es en la que se aplicó el handler: el juego se reinstaló o se cambió por otra copia. Sus archivos no se tocan si no lo pides. Devolver los originales pone los ajustes de antes en esta instalación."
    );
    pub const INCOMPLETO = (
        "It was cut off before finishing: the game may have only some of the changes. Undo it, and apply it again if you want.",
        "Se cortó antes de terminar: el juego puede tener solo una parte de los cambios. Deshazlo y, si quieres, aplícalo otra vez."
    );
    pub const DESHACER_A_MEDIAS = (
        "Undoing was cut off before finishing: some files are back and others are not. You can finish it, and what changed since then will not be overwritten without asking.",
        "Deshacer se cortó antes de terminar: unos archivos ya volvieron y otros no. Puedes terminarlo, y lo que haya cambiado desde entonces no se pisa sin preguntar."
    );
    pub const TERMINAR_DE_DESHACER = ("Finish undoing", "Terminar de deshacer");
    pub const APLICADO = (
        "Done. You can undo it whenever you want.",
        "Listo. Puedes deshacerlo cuando quieras."
    );
    pub const DESHECHO = ("The game is back as it was.", "El juego volvió a como estaba.");
}

fn catalogo(idioma: Idioma, error: &CatalogError) -> &'static str {
    match (idioma, error) {
        (Idioma::En, CatalogError::Network(_)) => "The catalog could not be reached. Check your connection and try again.",
        (Idioma::Es, CatalogError::Network(_)) => "No se pudo llegar al catálogo. Revisa tu conexión e inténtalo otra vez.",
        (Idioma::En, CatalogError::BadIndex) => "The catalog is not understood. It may need a newer version of TesselGG.",
        (Idioma::Es, CatalogError::BadIndex) => "El catálogo no se entiende. Puede necesitar una versión más nueva de TesselGG.",
        (Idioma::En, CatalogError::Changed | CatalogError::Rejected(_)) => "What was downloaded is not what the catalog promised. It was not saved.",
        (Idioma::Es, CatalogError::Changed | CatalogError::Rejected(_)) => "Lo que se bajó no es lo que prometía el catálogo. No se guardó.",
    }
}

pub fn permiso(idioma: Idioma, permission: Permission) -> &'static str {
    match (idioma, permission) {
        (Idioma::En, Permission::Options) => "Pass options when opening the game",
        (Idioma::Es, Permission::Options) => "Pasar opciones al abrir el juego",
        (Idioma::En, Permission::ChangeFiles) => "Change settings files of the game",
        (Idioma::Es, Permission::ChangeFiles) => "Cambiar archivos de configuración del juego",
        (Idioma::En, Permission::CreateFiles) => "Create settings files in the game folder",
        (Idioma::Es, Permission::CreateFiles) => "Crear archivos de configuración en la carpeta del juego",
        (Idioma::En, Permission::SeparateSaves) => "Give each player except the first their own save folder",
        (Idioma::Es, Permission::SeparateSaves) => "Dar a cada jugador, menos al primero, su propia carpeta de partidas",
    }
}

pub fn ficha(idioma: Idioma, version: &str, author: &str, license: &str, [least, most]: [u8; 2]) -> String {
    let players = if least == most { least.to_string() } else { format!("{least}–{most}") };
    match idioma {
        Idioma::En => format!("v{version} · by {author} · {license} · {players} players"),
        Idioma::Es => format!("v{version} · de {author} · {license} · {players} jugadores"),
    }
}

pub fn ningun_juego(idioma: Idioma, program: &str) -> String {
    match idioma {
        Idioma::En => format!("No game in your library has {program}. You can choose its folder."),
        Idioma::Es => format!("Ningún juego de tu biblioteca tiene {program}. Puedes elegir su carpeta."),
    }
}

pub fn mas_lineas(idioma: Idioma, count: usize) -> String {
    match (idioma, count) {
        (Idioma::En, 1) => "and 1 more line".to_owned(),
        (Idioma::En, _) => format!("and {count} more lines"),
        (Idioma::Es, 1) => "y 1 línea más".to_owned(),
        (Idioma::Es, _) => format!("y {count} líneas más"),
    }
}

pub fn agregado(idioma: Idioma, name: &str) -> String {
    match idioma {
        Idioma::En => format!("“{name}” was added. Nothing has been changed in your games."),
        Idioma::Es => format!("Se agregó «{name}». No se cambió nada en tus juegos."),
    }
}

/// Lo que se pierde al borrar el respaldo de un juego desinstalado.
pub fn borrar_respaldo(idioma: Idioma, game: &str, files: usize, size: &str) -> String {
    match (idioma, files) {
        (Idioma::En, 1) => format!(
            "Delete the backup of “{game}”? 1 original file ({size}) will be deleted. It does not go to the recycle bin and cannot be recovered. If the game is still in another folder, the handler can no longer be undone there."
        ),
        (Idioma::En, _) => format!(
            "Delete the backup of “{game}”? {files} original files ({size}) will be deleted. They do not go to the recycle bin and cannot be recovered. If the game is still in another folder, the handler can no longer be undone there."
        ),
        (Idioma::Es, 1) => format!(
            "¿Borrar el respaldo de «{game}»? Se borrará 1 archivo original ({size}). No va a la papelera y no se puede recuperar. Si el juego sigue en otra carpeta, ahí ya no se podrá deshacer el handler."
        ),
        (Idioma::Es, _) => format!(
            "¿Borrar el respaldo de «{game}»? Se borrarán {files} archivos originales ({size}). No van a la papelera y no se pueden recuperar. Si el juego sigue en otra carpeta, ahí ya no se podrá deshacer el handler."
        ),
    }
}

/// La carpeta de antes y la de ahora.
pub fn de_una_a_otra(idioma: Idioma, before: &str, now: &str) -> String {
    match idioma {
        Idioma::En => format!("Before: {before}\nNow: {now}"),
        Idioma::Es => format!("Antes: {before}\nAhora: {now}"),
    }
}

/// Un archivo de esa carpeta comparado con el respaldo.
pub fn estado(idioma: Idioma, path: &str, state: FileState) -> String {
    let state = match (idioma, state) {
        (Idioma::En, FileState::AsLeft) => "as the handler left it",
        (Idioma::Es, FileState::AsLeft) => "como lo dejó el handler",
        (Idioma::En, FileState::Original) => "already as the original",
        (Idioma::Es, FileState::Original) => "ya está como el original",
        (Idioma::En, FileState::Changed) => "changed afterwards",
        (Idioma::Es, FileState::Changed) => "cambió después",
        (Idioma::En, FileState::Missing) => "is missing",
        (Idioma::Es, FileState::Missing) => "falta",
    };
    format!("{path}: {state}")
}

/// El juego se movió, cambió de nombre o su disco no está.
pub fn lejos(idioma: Idioma, game: &str, backup: &str) -> String {
    match idioma {
        Idioma::En => format!(
            "It was applied in {game}, and the game is no longer there under that name. The originals are still kept in {backup}. If you put the folder back with the same name, you can undo it here."
        ),
        Idioma::Es => format!(
            "Se aplicó en {game}, y el juego ya no está ahí con ese nombre. Los originales siguen guardados en {backup}. Si devuelves la carpeta a su sitio con el mismo nombre, podrás deshacerlo aquí."
        ),
    }
}

/// Las opciones que ya se aceptaron en un juego.
pub fn opciones_aplicadas(idioma: Idioma, players: u8, options: &[String]) -> String {
    let options = options.join("  ");
    match idioma {
        Idioma::En => format!("In split screen with {players} players: {options}"),
        Idioma::Es => format!("En pantalla dividida con {players} jugadores: {options}"),
    }
}

pub fn sin_separar(idioma: Idioma, fallo: &Fallo) -> String {
    let motivo = self::fallo(idioma, fallo);
    match idioma {
        Idioma::En => format!("No copies opened because saves might be shared. {motivo}. Apply the handler again for these players or undo it."),
        Idioma::Es => format!("No se abrió ninguna copia para evitar que se mezclen las partidas. {motivo}. Vuelve a aplicar el handler para estos jugadores o deshazlo."),
    }
}

/// El juego se abrió, pero sin las opciones de su handler.
pub fn sin_opciones(idioma: Idioma, fallo: &Fallo) -> String {
    let motivo = self::fallo(idioma, fallo);
    match idioma {
        Idioma::En => format!("It opens without the handler options. {motivo}."),
        Idioma::Es => format!("Se abre sin las opciones del handler. {motivo}."),
    }
}

/// Archivos que cambiaron después de aplicar el handler.
pub fn cambiaron_despues(idioma: Idioma, paths: &[String]) -> String {
    let paths = paths.join(", ");
    match idioma {
        Idioma::En => format!(
            "The rest is back, but these files changed afterwards and were left alone: {paths}. If you restore the originals, those later changes are lost."
        ),
        Idioma::Es => format!(
            "Lo demás ya volvió, pero estos archivos cambiaron después y no se tocaron: {paths}. Si devuelves los originales, se pierden esos cambios."
        ),
    }
}

pub fn fallo(idioma: Idioma, fallo: &Fallo) -> String {
    match fallo {
        Fallo::Rechazado(rejected) => rechazado(idioma, rejected),
        Fallo::Juego(error) => error_de_juego(idioma, error),
        Fallo::Disco(error) => match idioma {
            Idioma::En => format!("Could not read or save: {error}"),
            Idioma::Es => format!("No se pudo leer o guardar: {error}"),
        },
        Fallo::Lleno(max) => match idioma {
            Idioma::En => format!("There are already {max} handlers. Remove one to add another"),
            Idioma::Es => format!("Ya hay {max} handlers. Quita uno para agregar otro"),
        },
        Fallo::Catalogo(error) => catalogo(idioma, error).to_owned(),
    }
}

fn error_de_juego(idioma: Idioma, error: &ApplyError) -> String {
    use ApplyError::*;
    let Idioma::En = idioma else { return error.to_string() };
    match error {
        Players(n) => format!("The handler does not work for {n} players"),
        NoGameFolder => "The game folder was not found".to_owned(),
        NetworkFolder => "The game folder is on the network".to_owned(),
        NoProgram(path) => format!("The game does not have {path}"),
        AntiCheat(name) => format!("The game uses {name}: it is left alone"),
        MissingFile(path) => format!("{path} is missing. Open the game once so it creates it"),
        NotText(path) => format!("{path} is not a text file that can be changed"),
        TextNotFound(path) => format!("{path} does not have the text to change"),
        TextRepeated(path) => format!("{path} has the text to change more than once"),
        AlreadyExists(path) => format!("{path} already exists"),
        UnsafePath(path) => format!("{path} goes through a link or leaves the game folder"),
        AlreadyApplied(id) => format!("The game already has “{id}” applied. Undo it first"),
        NotApplied => "The game has no handler applied".to_owned(),
        ChangedMeanwhile(path) => format!("{path} changed in the meantime. Try again"),
        OtherPlayers { accepted, now } => {
            format!("The handler is applied for {accepted} players and now there are {now}")
        }
        OtherProgram(path) => format!("The handler is for {path} and the game opens with another program"),
        NotThisGame => {
            "No file changed by the handler is recognized in that folder: it may be another game".to_owned()
        }
        Incomplete(id) => format!("“{id}” was left halfway. Undo it and apply it again"),
        DamagedBackup => "The backup of this game is damaged: nothing was touched with it".to_owned(),
        Failed { path, error } => format!("{path} failed: {error}"),
        NotRestored(error) => format!(
            "{}. Not everything is back as it was: it still has to be undone",
            error_de_juego(idioma, error)
        ),
    }
}

fn rechazado(idioma: Idioma, rejected: &Rejected) -> String {
    let Idioma::En = idioma else { return rejected.to_string() };
    match rejected {
        Rejected::TooBig => "The handler is too big".to_owned(),
        Rejected::Unreadable(error) => format!("The handler cannot be understood: {error}"),
        Rejected::NoFormat => "“formato = 1” is missing".to_owned(),
        Rejected::Newer(format) => format!("The handler uses format {format}, from a newer version"),
        Rejected::Problems(problems) => problems
            .iter()
            .map(|problem| format!("{}: {}", problem.field, razon(&problem.reason)))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

/// En inglés; en español ya la dice el formato.
fn razon(reason: &Reason) -> String {
    match reason {
        Reason::Empty => "is empty".to_owned(),
        Reason::TooLong => "is too long".to_owned(),
        Reason::TooMany => "has too many items".to_owned(),
        Reason::ControlCharacters => "has line breaks or characters that cannot be seen".to_owned(),
        Reason::BadId => "can only have plain letters, numbers, “-” and “_”".to_owned(),
        Reason::BadVersion => "must look like 1.0.0".to_owned(),
        Reason::BadPlayers => "must go from fewer to more, between 1 and 8".to_owned(),
        Reason::UnsafePath => "is not a path inside the game folder, separated with “/”".to_owned(),
        Reason::NotAProgram => "must end in .exe".to_owned(),
        Reason::NotEditable => "can only be a settings text file".to_owned(),
        Reason::LoadsPrograms => "decides which programs the game loads: a handler cannot touch it".to_owned(),
        Reason::UnknownPlaceholder(name) => format!("“{{{name}}}” cannot be used here"),
        Reason::Undeclared(permission) => format!("“{}” has to be declared", permission.key()),
        Reason::Unused(permission) => format!("“{}” is not needed", permission.key()),
        Reason::CreatedTwice => "creates a file that another step also changes or creates".to_owned(),
        Reason::FileAsFolder => "uses a file of another step as a folder".to_owned(),
    }
}
