//! Compartir una partida con la sala, y ver la de otro.

use tessel_net::streaming::StreamError;

use super::Idioma;

pares! {
    pub const COMPARTIR_TITULO = ("Share your game", "Compartir tu partida");
    pub const COMPARTIR_TEXTO = (
        "Choose one window. The others see it, hear only that program and play with their own controller or keyboard. Nothing else on your screen is shared.",
        "Elige una ventana. Los demás la ven, oyen solo ese programa y juegan con su mando o su teclado. No se comparte nada más de tu pantalla."
    );
    pub const FLUIDA = ("Smooth (720p, 60 fps)", "Fluida (720p, 60 fps)");
    pub const NITIDA = ("Sharp (1080p, 30 fps)", "Nítida (1080p, 30 fps)");
    pub const ELEGIR = ("Choose a window", "Elegir ventana");
    pub const CUAL = ("Which one do you want to share?", "¿Cuál quieres compartir?");
    pub const SIN_VENTANAS = (
        "There are no open windows. Open the game and refresh the list.",
        "No hay ventanas abiertas. Abre el juego y actualiza la lista."
    );
    pub const COMPARTIR = ("Share", "Compartir");
    pub const ACTUALIZAR = ("Refresh", "Actualizar");
    pub const CANCELAR = ("Cancel", "Cancelar");
    pub const UN_MOMENTO = ("One moment…", "Un momento…");
    pub const DEJAR = ("Stop sharing", "Dejar de compartir");
    pub const SIN_SONIDO = (
        "The game's sound could not be shared. The picture goes on.",
        "No se pudo compartir el sonido del juego. La imagen sigue."
    );
    pub const SIN_CONTROLADOR = (
        "Someone wants to play, but this computer does not have the ViGEmBus driver, which creates their controllers. Until you install it, they can only watch.",
        "Alguien quiere jugar, pero a este equipo le falta el controlador ViGEmBus, que crea sus mandos. Hasta que lo instales solo pueden mirar."
    );
    pub const VER_TITULO = ("The host's game", "La partida de quien invita");
    pub const NO_HAY = (
        "When the host shares a game, you can watch it and play it here.",
        "Cuando quien invita comparta una partida, aquí podrás verla y jugarla."
    );
    pub const CON_QUE = ("What do you want to play with?", "¿Con qué quieres jugar?");
    pub const TECLADO = ("Keyboard", "Teclado");
    pub const VER = ("Watch and play", "Ver y jugar");
    pub const DEJAR_DE_VER = ("Stop watching", "Dejar de ver");
    pub const TECLAS = (
        "It is open in its own window: F11 for full screen, Esc to go back. With the keyboard: WASD to move, arrows for the D-pad, Space is A, L is B, J is X, I is Y, Q and E are the bumpers, Ctrl and Shift the triggers, and Enter is Start.",
        "Está abierta en su propia ventana: F11 para pantalla completa, Esc para volver. Con el teclado: WASD para moverse, flechas para la cruceta, Espacio es A, L es B, J es X, I es Y, Q y E son los botones superiores, Ctrl y Mayús los gatillos, e Intro es Start."
    );
    pub const TERMINO = ("The game is no longer being shown.", "La partida ya no se está viendo.");
}

pub fn mando(idioma: Idioma, numero: u32) -> String {
    match idioma {
        Idioma::En => format!("Controller {numero}"),
        Idioma::Es => format!("Mando {numero}"),
    }
}

/// Título de la ventana donde se ve.
pub fn partida_de(idioma: Idioma, nombre: &str) -> String {
    match idioma {
        Idioma::En => format!("{nombre}'s game - TesselGG"),
        Idioma::Es => format!("Partida de {nombre} - TesselGG"),
    }
}

pub fn miran(idioma: Idioma, nombres: &[&str]) -> String {
    let lista = nombres.join(", ");
    match (idioma, nombres.is_empty()) {
        (Idioma::En, true) => "Sharing. Nobody is watching yet.".to_owned(),
        (Idioma::Es, true) => "Compartiendo. Nadie está mirando todavía.".to_owned(),
        (Idioma::En, false) => format!("Watching: {lista}"),
        (Idioma::Es, false) => format!("Miran: {lista}"),
    }
}

pub fn fallo(idioma: Idioma, error: &StreamError) -> String {
    let texto = match (idioma, error) {
        (Idioma::En, StreamError::NotSupported) => "This version of the system cannot share a window.",
        (Idioma::Es, StreamError::NotSupported) => "Esta versión del sistema no puede compartir una ventana.",
        (Idioma::En, StreamError::AntiCheat(Some(name))) => {
            return format!("This game uses {name}. TesselGG does not touch games with anti-cheat, so it is not shared.");
        }
        (Idioma::Es, StreamError::AntiCheat(Some(name))) => {
            return format!("Este juego usa {name}. TesselGG no toca juegos con antitrampas, así que no se comparte.");
        }
        (Idioma::En, StreamError::AntiCheat(None)) => "It could not be checked whether this program uses anti-cheat, so it is not shared.",
        (Idioma::Es, StreamError::AntiCheat(None)) => "No se pudo comprobar si este programa usa antitrampas, así que no se comparte.",
        (Idioma::En, StreamError::NoWindow) => "That window was closed.",
        (Idioma::Es, StreamError::NoWindow) => "Esa ventana se cerró.",
        (Idioma::En, StreamError::AlreadySharing) => "You are already sharing another window.",
        (Idioma::Es, StreamError::AlreadySharing) => "Ya estás compartiendo otra ventana.",
        (Idioma::En, StreamError::Failed(error)) => return format!("The window could not be shared: {error}"),
        (Idioma::Es, StreamError::Failed(error)) => return format!("No se pudo compartir la ventana: {error}"),
    };
    texto.to_owned()
}
