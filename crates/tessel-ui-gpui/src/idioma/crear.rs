//! Textos para escribir un handler, bajarlo del catálogo y repartir los teclados.

use super::Idioma;

pares! {
    pub const BOTON = ("Create one…", "Crear uno…");
    pub const TITULO = ("Create a handler", "Crear un handler");
    pub const CUAL = ("Which game is it for? Only its files are read; nothing changes.", "¿Para qué juego es? Solo se leen sus archivos; no cambia nada.");
    pub const SIN_JUEGOS = (
        "No game in your library can be opened directly. Split screen needs that.",
        "Ningún juego de tu biblioteca se puede abrir directamente. La pantalla dividida lo necesita."
    );
    pub const SIN_MOTOR = (
        "Its engine was not recognized, so there are no window options to suggest.",
        "No se reconoció su motor, así que no hay opciones de ventana que sugerir."
    );
    pub const VENTANA = ("Open each copy in a window of its player's size", "Abrir cada copia en una ventana del tamaño de su jugador");
    pub const SEPARAR = ("Separate saves for each player", "Partidas separadas para cada jugador");
    pub const SEPARAR_QUE = (
        "The first player keeps the usual saves. The others get their own folder, if the game respects it: some always save in the same place.",
        "El primer jugador conserva las partidas de siempre. Los demás tienen su propia carpeta, si el juego la respeta: algunos guardan siempre en el mismo sitio."
    );
    pub const HASTA = ("Up to how many players", "Hasta cuántos jugadores");
    pub const CREAR = ("Create", "Crear");
    pub const CATALOGO = ("Catalog", "Catálogo");
    pub const CATALOGO_QUE = (
        "Handlers shared by other people. Each one is checked when downloaded, and you see its changes before applying it.",
        "Handlers que compartieron otras personas. Cada uno se comprueba al bajarlo, y ves sus cambios antes de aplicarlo."
    );
    pub const VER_CATALOGO = ("Look for my games", "Buscar para mis juegos");
    pub const BAJAR = ("Download", "Bajar");
    pub const TECLADOS = ("One keyboard per player", "Un teclado por jugador");
    pub const TECLADOS_QUE = (
        "Several keyboards and mice on this PC, each one as a controller. It works while its small window is in front, and the game has to accept controllers without being in front.",
        "Varios teclados y ratones en esta PC, cada uno como un mando. Funciona mientras su ventana pequeña está delante, y el juego tiene que aceptar mandos sin estar delante."
    );
    pub const TECLADOS_ABRIR = ("Hand out keyboards", "Repartir teclados");
    pub const TECLADOS_CERRAR = ("Stop", "Terminar");
    pub const TECLADOS_GUIA = (
        "Leave this window in front while you play.\nPress Space on each keyboard to join. Click inside to add your mouse and lock the pointer. Alt+Tab releases it.\nWASD moves, the mouse looks, Space is A, Enter is Start.",
        "Deja esta ventana delante mientras juegan.\nPulsa Espacio en cada teclado para entrar. Haz clic dentro para sumar tu ratón y encerrar el puntero. Alt+Tab lo suelta.\nWASD mueve, el ratón mira, Espacio es A, Intro es Start."
    );
    pub const JUGADOR = ("Player", "Jugador");
    pub const CON_RATON = ("with mouse", "con ratón");
}

pub fn motor(idioma: Idioma, engine: &str) -> String {
    match idioma {
        Idioma::En => format!("It looks made with {engine}."),
        Idioma::Es => format!("Parece hecho con {engine}."),
    }
}

pub fn ajuste(idioma: Idioma, path: &str, key: &str, now: &str, value: &str) -> String {
    match idioma {
        Idioma::En => format!("Turn off full screen: {path}, {key} from {now} to {value}"),
        Idioma::Es => format!("Quitar la pantalla completa: {path}, {key} de {now} a {value}"),
    }
}

pub fn del_catalogo(idioma: Idioma, name: &str, version: &str, author: &str) -> String {
    match idioma {
        Idioma::En => format!("{name} · v{version} · by {author}"),
        Idioma::Es => format!("{name} · v{version} · de {author}"),
    }
}

pub fn cuantos(idioma: Idioma, suyos: usize, todos: usize) -> String {
    match idioma {
        Idioma::En => format!("For your games: {suyos}. In the whole catalog: {todos}."),
        Idioma::Es => format!("Para tus juegos: {suyos}. En todo el catálogo: {todos}."),
    }
}

pub fn sin_teclados(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("A controller could not be created: {error}"),
        Idioma::Es => format!("No se pudo crear un mando: {error}"),
    }
}
