use tessel_core::split_screen::Side;

use super::Idioma;

pares! {
    pub const ACOMODAR_PANTALLAS = ("Arrange screens", "Acomodar pantallas");
    pub const NOTA_SOLO_GUARDA = (
        "TesselGG does not move game windows yet: for now it only saves the layout.",
        "TesselGG todavía no mueve las ventanas del juego: por ahora solo guarda el acomodo."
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
