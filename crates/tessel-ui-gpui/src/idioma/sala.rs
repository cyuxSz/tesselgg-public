//! La sala en la misma red.

use tessel_net::room::{End, RoomError};

use super::Idioma;

pares! {
    pub const TITULO = ("Play on the same network", "Jugar en la misma red");
    pub const SUBTITULO = (
        "Open a room, share its code and see who is in. Everyone has to be on the same home network.",
        "Abre una sala, comparte su código y mira quién está. Todos tienen que estar en la misma red de casa."
    );
    pub const NOMBRE = ("Your name in the room", "Tu nombre en la sala");
    pub const JUGADOR = ("Player", "Jugador");
    pub const CREAR_TITULO = ("Invite others", "Invitar a otros");
    pub const CREAR_TEXTO = (
        "You get a new code. Whoever has it can come in while your room is open.",
        "Recibes un código nuevo. Quien lo tenga puede entrar mientras tu sala siga abierta."
    );
    pub const CREAR = ("Open a room", "Abrir una sala");
    pub const ENTRAR_TITULO = ("Join with a code", "Entrar con un código");
    pub const ENTRAR_TEXTO = (
        "Ask for it from whoever opened the room, and paste or type it here.",
        "Pídeselo a quien abrió la sala, y pégalo o escríbelo aquí."
    );
    pub const CODIGO = ("Room code", "Código de la sala");
    pub const PEGAR = ("Paste", "Pegar");
    pub const ENTRAR = ("Join", "Entrar");
    pub const ABRIENDO = ("Opening the room…", "Abriendo la sala…");
    pub const ENTRANDO = ("Looking for the room…", "Buscando la sala…");
    pub const CANCELAR = ("Cancel", "Cancelar");
    pub const TU_SALA = ("Your room is open", "Tu sala está abierta");
    pub const COMPARTE = (
        "Send this code to whoever is going to play. If Windows asks, allow TesselGG on private networks.",
        "Pásale este código a quien vaya a jugar. Si Windows pregunta, permite TesselGG en redes privadas."
    );
    pub const COPIAR = ("Copy code", "Copiar código");
    pub const COPIADO = ("Copied", "Copiado");
    pub const CERRAR = ("Close the room", "Cerrar la sala");
    pub const SALIR = ("Leave the room", "Salir de la sala");
    pub const QUIEN_ESTA = ("Who is in", "Quién está");
    pub const ANFITRION = ("Host", "Anfitrión");
    pub const TU = ("You", "Tú");
    pub const SIN_JUEGO = (
        "For now the room only brings you together: it does not share the game's screen.",
        "Por ahora la sala solo los reúne: no comparte la pantalla del juego."
    );
    pub const SIN_RED = (
        "This computer is not connected to a home network.",
        "Este equipo no está conectado a una red de casa."
    );
}

pub fn sala_de(idioma: Idioma, nombre: &str) -> String {
    match idioma {
        Idioma::En => format!("You are in {nombre}'s room"),
        Idioma::Es => format!("Estás en la sala de {nombre}"),
    }
}

pub fn cuantos(idioma: Idioma, hay: usize, caben: u8) -> String {
    match idioma {
        Idioma::En => format!("{hay} of {caben} players"),
        Idioma::Es => format!("{hay} de {caben} jugadores"),
    }
}

/// Por qué dejaste de estar en la sala de otro.
pub fn fin(idioma: Idioma, fin: End) -> &'static str {
    match (idioma, fin) {
        (Idioma::En, End::Closed) => "The room was closed.",
        (Idioma::Es, End::Closed) => "La sala se cerró.",
        (Idioma::En, End::Lost) => "The connection to the room was lost. You can join again with the same code if it is still open.",
        (Idioma::Es, End::Lost) => "Se perdió la conexión con la sala. Si sigue abierta, puedes volver a entrar con el mismo código.",
    }
}

pub fn fallo(idioma: Idioma, error: &RoomError) -> String {
    let texto = match (idioma, error) {
        (Idioma::En, RoomError::BadCode) => "That is not a room code, or it was copied wrong. It has 26 letters and numbers.",
        (Idioma::Es, RoomError::BadCode) => "Ese no es un código de sala, o se copió mal. Lleva 26 letras y números.",
        (Idioma::En, RoomError::NotLocal) => "That code does not lead to a home network.",
        (Idioma::Es, RoomError::NotLocal) => "Ese código no lleva a una red de casa.",
        (Idioma::En, RoomError::Unreachable) => {
            "Nobody answers. Check that the room is still open, that you are both on the same network, and that Windows Firewall allows TesselGG on the other computer."
        }
        (Idioma::Es, RoomError::Unreachable) => {
            "Nadie responde. Revisa que la sala siga abierta, que los dos estén en la misma red y que el firewall de Windows permita TesselGG en el otro equipo."
        }
        (Idioma::En, RoomError::Refused) => "That code no longer works. Ask for a new one.",
        (Idioma::Es, RoomError::Refused) => "Ese código ya no sirve. Pide uno nuevo.",
        (Idioma::En, RoomError::Full) => "The room is full.",
        (Idioma::Es, RoomError::Full) => "La sala está llena.",
        (Idioma::En, RoomError::OtherVersion) => "The other computer has a different version of TesselGG. Update both.",
        (Idioma::Es, RoomError::OtherVersion) => "El otro equipo tiene otra versión de TesselGG. Actualicen los dos.",
        (Idioma::En, RoomError::Failed(error)) => return format!("The network could not be used: {error}"),
        (Idioma::Es, RoomError::Failed(error)) => return format!("No se pudo usar la red: {error}"),
    };
    texto.to_owned()
}
