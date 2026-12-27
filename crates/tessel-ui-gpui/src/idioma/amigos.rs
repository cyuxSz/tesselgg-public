//! Los amigos por internet.

use tessel_net::online::OnlineError;

use super::Idioma;

pares! {
    pub const TITULO = ("Friends over the internet", "Amigos por internet");
    pub const TEXTO = (
        "Connect to see your friends and invite them even if they are not at your house. No account needed.",
        "Conéctate para ver a tus amigos e invitarlos aunque no estén en tu casa. No hace falta una cuenta."
    );
    pub const PRIVACIDAD = (
        "To find each other it uses the public servers of iroh, another company. What you play travels encrypted. Your friends can see your IP address.",
        "Para encontrarse usa los servidores públicos de iroh, otra empresa. Lo que juegan viaja cifrado. Tus amigos pueden ver tu dirección IP."
    );
    pub const CONECTAR = ("Connect", "Conectarme");
    pub const CONECTANDO = ("Connecting…", "Conectando…");
    pub const DESCONECTAR = ("Disconnect", "Desconectarme");
    pub const SIN_GUARDAR = (
        "You are disconnected, but your choice could not be saved. You will connect automatically next time.",
        "Te desconectaste, pero no se pudo guardar tu elección. La próxima vez te conectarás automáticamente."
    );
    pub const TU_CODIGO = ("Your friend code", "Tu código de amigo");
    pub const TU_CODIGO_TEXTO = (
        "It is always the same. Whoever has it can ask to be your friend, and you decide.",
        "Siempre es el mismo. Quien lo tenga puede pedirte ser tu amigo, y tú decides."
    );
    pub const CODIGO = ("Your friend's code", "Código de tu amigo");
    pub const AGREGAR = ("Add", "Agregar");
    pub const QUIERE = ("Wants to be your friend", "Quiere ser tu amigo");
    pub const ACEPTAR = ("Accept", "Aceptar");
    pub const RECHAZAR = ("Decline", "Rechazar");
    pub const NADIE = (
        "You have no friends yet. Send them your code, or add theirs.",
        "Todavía no tienes amigos. Pásales tu código o agrega el suyo."
    );
    pub const EN_LINEA = ("Online", "En línea");
    pub const CON_REPETIDOR = ("Online, slower path", "En línea, camino más lento");
    pub const SIN_ACEPTAR = ("Has not accepted yet", "Todavía no acepta");
    pub const SIN_CONEXION = ("Offline", "Sin conexión");
    pub const TE_INVITA = ("Invites you to play", "Te invita a jugar");
    pub const INVITAR = ("Invite", "Invitar");
    pub const INVITADO = ("Invited", "Invitado");
    pub const ENTRAR = ("Join", "Entrar");
    pub const QUITAR = ("Remove", "Quitar");
    pub const SEGURO = ("Remove for sure", "Sí, quitar");
    pub const SIN_LLEGAR = (
        "Your friend's room could not be reached. Ask to be invited again.",
        "No se pudo llegar a la sala de tu amigo. Pídele que te invite otra vez."
    );
}

/// Quien todavía no dice cómo se llama.
pub fn sin_nombre(idioma: Idioma, codigo: &str) -> String {
    match idioma {
        Idioma::En => format!("Friend {codigo}"),
        Idioma::Es => format!("Amigo {codigo}"),
    }
}

pub fn cuantos(idioma: Idioma, en_linea: usize, todos: usize) -> String {
    match idioma {
        Idioma::En => format!("{en_linea} of {todos} online"),
        Idioma::Es => format!("{en_linea} de {todos} en línea"),
    }
}

pub fn fallo(idioma: Idioma, error: &OnlineError) -> String {
    let texto = match (idioma, error) {
        (Idioma::En, OnlineError::BadCode) => "That is not a friend code, or it was copied wrong. It has 56 letters and numbers.",
        (Idioma::Es, OnlineError::BadCode) => "Ese no es un código de amigo, o se copió mal. Lleva 56 letras y números.",
        (Idioma::En, OnlineError::Yourself) => "That is your own code. Add your friend's.",
        (Idioma::Es, OnlineError::Yourself) => "Ese es tu propio código. Agrega el de tu amigo.",
        (Idioma::En, OnlineError::TooMany) => "Your list is full. Remove someone first.",
        (Idioma::Es, OnlineError::TooMany) => "Tu lista está llena. Quita a alguien primero.",
        (Idioma::En, OnlineError::InUse) => "Another TesselGG window is already connected.",
        (Idioma::Es, OnlineError::InUse) => "Otra ventana de TesselGG ya está conectada.",
        (Idioma::En, OnlineError::Damaged(aside)) => return format!("Your friends file was damaged. A copy is in {aside}. Connect again to start a new one."),
        (Idioma::Es, OnlineError::Damaged(aside)) => return format!("Tu archivo de amigos estaba dañado. Hay una copia en {aside}. Conéctate otra vez para empezar uno nuevo."),
        (Idioma::En, OnlineError::Failed(error)) => return format!("Could not do it: {error}"),
        (Idioma::Es, OnlineError::Failed(error)) => return format!("No se pudo: {error}"),
    };
    texto.to_owned()
}
