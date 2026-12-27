use tessel_core::split_screen::{Side, placement::Status};

use super::Idioma;

pares! {
    pub const ACOMODAR_PANTALLAS = ("Arrange screens", "Acomodar pantallas");
    pub const NOTA_ACOMODO = (
        if cfg!(windows) {
            "When you play, one copy opens per player and each window fills its zone, without bars. Some games do not allow it. Ctrl+Shift+F4 closes every copy; Alt+F4, only one."
        } else {
            "TesselGG does not move game windows here yet: for now it only saves the layout."
        },
        if cfg!(windows) {
            "Al jugar se abre una copia por jugador y cada ventana llena su zona, sin barras. Algunos juegos no lo permiten. Ctrl+Shift+F4 cierra todas las copias; Alt+F4, solo una."
        } else {
            "Aquí TesselGG todavía no mueve las ventanas del juego: por ahora solo guarda el acomodo."
        }
    );
    pub const COPIAS_ABIERTAS = ("The copies of the game are open", "Las copias del juego están abiertas");
    pub const CERRAR_COPIAS = ("Close all", "Cerrar todas");
    pub const VENTANAS_EN_SU_LUGAR = ("Every window is in place", "Cada ventana está en su lugar");
    pub const NO_SE_PUDO_ACOMODAR = (
        "TesselGG couldn't arrange the game windows. You can move them manually.",
        "TesselGG no pudo acomodar las ventanas del juego. Puedes moverlas a mano."
    );
    pub const NO_SE_VEN_PANTALLAS = ("your screens cannot be read", "no se pueden ver tus pantallas");
    pub const SIN_ACOMODO = (
        "there is no layout for that many players",
        "no hay un acomodo para esos jugadores"
    );
    pub const AVISO_ACOMODO_AJUSTADO = (
        "Your screens changed: the layout was adjusted to your current ones.",
        "Tus pantallas cambiaron: el acomodo se ajustó a las de ahora."
    );
    pub const AVISO_ADAPTADO_GUARDADO = (
        "This layout was saved with different screens. It was adjusted to your current ones: review and save it.",
        "Este acomodo se guardó con otras pantallas. Se ajustó a las de ahora: revísalo y guárdalo."
    );
    pub const AVISO_PANTALLAS_CAMBIARON = (
        "Your screens changed. The layout was adjusted to your current ones.",
        "Tus pantallas cambiaron. El acomodo se ajustó a las de ahora."
    );

    // Guías de alineación
    pub const GUIA_MITAD = ("at the halfway point", "a la mitad");
    pub const GUIA_UN_TERCIO = ("at one third", "a un tercio");
    pub const GUIA_DOS_TERCIOS = ("at two thirds", "a dos tercios");
    pub const GUIA_UN_CUARTO = ("at one quarter", "a un cuarto");
    pub const GUIA_TRES_CUARTOS = ("at three quarters", "a tres cuartos");
    pub const GUIA_ALINEADO = ("aligned with another edge", "alineado con otro borde");

    // Lados
    pub const LADO_IZQUIERDA = ("On the left", "A la izquierda");
    pub const LADO_DERECHA = ("On the right", "A la derecha");
    pub const LADO_ARRIBA = ("At the top", "Arriba");
    pub const LADO_ABAJO = ("At the bottom", "Abajo");

    // Plantillas
    pub const PLANTILLA_CUADRICULA = ("Grid", "Cuadrícula");
    pub const PLANTILLA_COLUMNAS = ("Columns", "Columnas");
    pub const PLANTILLA_FILAS = ("Rows", "Filas");
    pub const PLANTILLA_UNO_GRANDE = ("One large", "Uno grande");
    pub const PLANTILLA_UNA_POR_JUGADOR = ("One screen per player", "Una pantalla por jugador");

    // Menú de acciones
    pub const CAMBIAR_CON_PUNTOS = ("Swap with…", "Cambiar con…");
    pub const PASAR_OTRA_PANTALLA = ("Move to another screen", "Pasar a otra pantalla");
    pub const PASAR_OTRA_PANTALLA_PUNTOS = ("Move to another screen…", "Pasar a otra pantalla…");
    pub const PONER_AL_LADO_PUNTOS = ("Place next to…", "Ponerlo al lado de…");
    pub const SOLTAR = ("Drop", "Soltar");

    // Estados y barras
    pub const SIN_PANTALLAS_TITULO = ("No screens detected", "Sin pantallas a la vista");
    pub const SIN_PANTALLAS_DESC = (
        "TesselGG cannot inspect displays on this system yet, so there is nothing to arrange here.",
        "TesselGG todavía no puede ver las pantallas de este sistema, así que aquí no hay nada que acomodar."
    );
    pub const LIBRE = ("Free", "Libre");
    pub const BORDE_ENTRE_ZONAS = ("Edge between zones", "Borde entre zonas");
    pub const SOLTAR_DONDE_QUIERAS = (
        "Drop it anywhere. Esc puts it back.",
        "Suéltalo donde quieras. Esc lo devuelve a su sitio."
    );
    pub const AYUDA_TECLADO_BORDE = (
        "Arrows: move. Shift + arrow: snap to guide. Enter: drop. Esc: cancel.",
        "Flechas: mover. Mayús + flecha: ir a la guía. Enter: soltar. Esc: devolverlo."
    );
    pub const AYUDA_MANDO_INICIAL = (
        "Choose a player or an edge to move it.",
        "Elige un jugador o un borde para moverlo."
    );
    pub const AYUDA_RATON_INICIAL = (
        "Drag a player or an edge. With keyboard: Tab or arrows to reach it, Enter to grab it.",
        "Arrastra un jugador o un borde. Con el teclado: Tab o flechas para llegar y Enter para tomarlo."
    );
    pub const DESHACER = ("Undo", "Deshacer");
    pub const REHACER = ("Redo", "Rehacer");
    pub const RESTABLECER = ("Reset", "Restablecer");
    pub const CANCELAR = ("Cancel", "Cancelar");
    pub const GUARDANDO = ("Saving…", "Guardando…");
    pub const GUARDAR = ("Save", "Guardar");
}

pub fn no_se_guardo_juego(idioma: Idioma, title: &str, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not save layout for \"{title}\": {error}"),
        Idioma::Es => format!("No se guardó el acomodo de «{title}»: {error}"),
    }
}

pub fn no_se_guardo_sigue_aqui(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not save: {error}. Your layout is still here."),
        Idioma::Es => format!("No se guardó: {error}. Tu acomodo sigue aquí."),
    }
}

pub fn titulo_pantalla(idioma: Idioma, number: usize, primary: bool, wide: bool) -> String {
    match (idioma, primary, wide) {
        (Idioma::En, true, true) => format!("Screen {number} · Primary"),
        (Idioma::En, true, false) => format!("{number} · Primary"),
        (Idioma::En, false, _) => format!("Screen {number}"),
        (Idioma::Es, true, true) => format!("Pantalla {number} · Principal"),
        (Idioma::Es, true, false) => format!("{number} · Principal"),
        (Idioma::Es, false, _) => format!("Pantalla {number}"),
    }
}

pub fn cambiar_con(idioma: Idioma, other: &str) -> String {
    match idioma {
        Idioma::En => format!("Swap with {other}"),
        Idioma::Es => format!("Cambiar con {other}"),
    }
}

pub fn poner_al_lado_de(idioma: Idioma, other: &str) -> String {
    match idioma {
        Idioma::En => format!("Place next to {other}…"),
        Idioma::Es => format!("Ponerlo al lado de {other}…"),
    }
}

pub fn pantalla_con_tamano(idioma: Idioma, number: usize, width: u32, height: u32) -> String {
    match idioma {
        Idioma::En => format!("Screen {number} ({width} × {height})"),
        Idioma::Es => format!("Pantalla {number} ({width} × {height})"),
    }
}

pub fn tomaste_a(idioma: Idioma, own: &str) -> String {
    match idioma {
        Idioma::En => format!("Picked up {own}:"),
        Idioma::Es => format!("Tomaste a {own}:"),
    }
}

pub fn cambiar_a_con(idioma: Idioma, own: &str) -> String {
    match idioma {
        Idioma::En => format!("Swap {own} with:"),
        Idioma::Es => format!("Cambiar a {own} con:"),
    }
}

pub fn pasar_a_pantalla(idioma: Idioma, own: &str) -> String {
    match idioma {
        Idioma::En => format!("Move {own} to:"),
        Idioma::Es => format!("Pasar a {own} a:"),
    }
}

pub fn poner_a_al_lado(idioma: Idioma, own: &str) -> String {
    match idioma {
        Idioma::En => format!("Place {own} next to:"),
        Idioma::Es => format!("Poner a {own} al lado de:"),
    }
}

pub fn poner_a_al_lado_de(idioma: Idioma, own: &str, other: &str) -> String {
    match idioma {
        Idioma::En => format!("Place {own} next to {other}:"),
        Idioma::Es => format!("Poner a {own} al lado de {other}:"),
    }
}

pub fn lleva_a_otra_zona(idioma: Idioma, own: &str) -> String {
    match idioma {
        Idioma::En => format!("Move {own} to another zone, beside it, or to another screen."),
        Idioma::Es => format!("Lleva a {own} a otra zona, a un lado de ella o a otra pantalla."),
    }
}

pub fn cambia_de_sitio_con(idioma: Idioma, own: &str, other: &str) -> String {
    match idioma {
        Idioma::En => format!("{own} swaps places with {other}."),
        Idioma::Es => format!("{own} cambia de sitio con {other}."),
    }
}

pub fn pasa_a_la_pantalla(idioma: Idioma, own: &str, screen: usize) -> String {
    match idioma {
        Idioma::En => format!("{own} moves to screen {screen}."),
        Idioma::Es => format!("{own} pasa a la pantalla {screen}."),
    }
}

pub fn queda_al_lado_de(idioma: Idioma, own: &str, side: Side, other: &str) -> String {
    match (idioma, side) {
        (Idioma::En, Side::Left) => format!("{own} goes to the left of {other}."),
        (Idioma::En, Side::Right) => format!("{own} goes to the right of {other}."),
        (Idioma::En, Side::Top) => format!("{own} goes above {other}."),
        (Idioma::En, Side::Bottom) => format!("{own} goes below {other}."),
        (Idioma::Es, Side::Left) => format!("{own} queda a la izquierda de {other}."),
        (Idioma::Es, Side::Right) => format!("{own} queda a la derecha de {other}."),
        (Idioma::Es, Side::Top) => format!("{own} queda arriba de {other}."),
        (Idioma::Es, Side::Bottom) => format!("{own} queda abajo de {other}."),
    }
}

pub fn zona_en_pantalla_aria(idioma: Idioma, name: &str, screen: usize) -> String {
    match idioma {
        Idioma::En => format!("{name}, screen {screen}"),
        Idioma::Es => format!("{name}, pantalla {screen}"),
    }
}

pub fn mover_borde_mando(idioma: Idioma, choose: &str, back: &str) -> String {
    match idioma {
        Idioma::En => format!("Move it with the controller. {choose}: drop. {back}: cancel."),
        Idioma::Es => format!("Muévelo con el mando. {choose}: soltar. {back}: devolverlo."),
    }
}

pub fn borde_en_guia(idioma: Idioma, guide: Option<&str>) -> String {
    match (idioma, guide) {
        (Idioma::En, Some(name)) => format!("Edge {name}"),
        (Idioma::En, None) => "Edge".to_owned(),
        (Idioma::Es, Some(name)) => format!("Borde {name}"),
        (Idioma::Es, None) => "Borde".to_owned(),
    }
}

/// Lo que pasó con las ventanas que no quedaron en su sitio. El primer jugador es el 0.
pub fn ventanas_con_problema(idioma: Idioma, problemas: &[(Status, Vec<usize>)]) -> String {
    let frase = |(estado, jugadores): &(Status, Vec<usize>)| {
        let numeros: Vec<_> = jugadores.iter().map(|jugador| (jugador + 1).to_string()).collect();
        let quien = match (idioma, numeros.split_last()) {
            (_, None) => return None,
            (Idioma::En, Some((uno, []))) => format!("Player {uno}"),
            (Idioma::Es, Some((uno, []))) => format!("Jugador {uno}"),
            (Idioma::En, Some((ultimo, otros))) => format!("Players {} and {ultimo}", otros.join(", ")),
            (Idioma::Es, Some((ultimo, otros))) => format!("Jugadores {} y {ultimo}", otros.join(", ")),
        };
        let que = match (idioma, estado) {
            (_, Status::Waiting | Status::Placed) => return None,
            (Idioma::En, Status::Missing) => "the window did not appear",
            (Idioma::Es, Status::Missing) => "no apareció su ventana",
            (Idioma::En, Status::Closed) => "the game closed; it may not allow several copies",
            (Idioma::Es, Status::Closed) => "el juego se cerró; puede que no deje abrir varias copias",
            (Idioma::En, Status::Refused) => {
                "the game did not let its window be arranged; try setting it to windowed mode"
            }
            (Idioma::Es, Status::Refused) => {
                "el juego no dejó acomodar su ventana; prueba a ponerlo en modo ventana"
            }
            (Idioma::En, Status::NoScreen) => {
                "its screen was unplugged or changed size, so the window stayed where it was"
            }
            (Idioma::Es, Status::NoScreen) => {
                "su pantalla se desconectó o cambió de tamaño, así que la ventana se quedó donde estaba"
            }
            (Idioma::En, Status::Moved) => "the window was moved and was left there",
            (Idioma::Es, Status::Moved) => "su ventana cambió de sitio y se dejó así",
        };
        Some(format!("{quien}: {que}."))
    };
    problemas.iter().filter_map(frase).collect::<Vec<_>>().join(" ")
}

pub fn no_se_lanzo_dividida(idioma: Idioma, titulo: &str, motivo: &str) -> String {
    match idioma {
        Idioma::En => format!("Did not launch \"{titulo}\" in split screen: {motivo}"),
        Idioma::Es => format!("No se lanzó «{titulo}» en pantalla dividida: {motivo}"),
    }
}

pub fn sin_carpeta_de_partidas(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Its own save folder could not be prepared: {error}"),
        Idioma::Es => format!("No se pudo preparar su carpeta de partidas: {error}"),
    }
}

pub fn solo_desde_tienda(idioma: Idioma, tienda: &str) -> String {
    match idioma {
        Idioma::En => format!("it can only be opened from {tienda}, which does not allow several copies"),
        Idioma::Es => {
            format!("solo se puede abrir desde {tienda}, que no deja abrir varias copias")
        }
    }
}

pub fn copias_abiertas(idioma: Idioma, abiertas: usize, total: usize, motivo: &str) -> String {
    match idioma {
        Idioma::En => format!("Only {abiertas} of {total} copies opened. {motivo}."),
        Idioma::Es => format!("Solo se abrieron {abiertas} de {total} copias. {motivo}."),
    }
}

pub fn lanzado_dividida(idioma: Idioma, titulo: &str, copias: usize) -> String {
    match (idioma, copias) {
        (Idioma::En, 1) => format!("Launched \"{titulo}\" for 1 player. Arranging windows…"),
        (Idioma::Es, 1) => format!("Se lanzó «{titulo}» para 1 jugador. Acomodando ventanas…"),
        (Idioma::En, _) => format!("Launched \"{titulo}\" for {copias} players. Arranging windows…"),
        (Idioma::Es, _) => format!("Se lanzó «{titulo}» para {copias} jugadores. Acomodando ventanas…"),
    }
}

pub fn sin_programa_que_abrir(idioma: Idioma, titulo: &str) -> String {
    match idioma {
        Idioma::En => format!("\"{titulo}\" no longer has a program to open"),
        Idioma::Es => format!("«{titulo}» ya no tiene un programa que abrir"),
    }
}
