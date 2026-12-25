use super::Idioma;

pares! {
    // Amigos (demo)
    pub const AMIGOS_NO_LISTO = (
        "Peer-to-peer connection is not ready yet: you cannot add friends yet.",
        "La conexión entre equipos todavía no está lista: aún no se puede agregar a nadie."
    );
    pub const AMIGO_CODIGO_AYUDA = (
        "Paste the code your friend shared here.",
        "Pega aquí el código que te pasó tu amigo."
    );
    pub const AMIGO_CODIGO_INVALIDO = (
        "That code is not valid. It looks like: tsg-1a2b-3c4d",
        "Ese código no es válido. Se ve así: tsg-1a2b-3c4d"
    );
    pub const AMIGO_CODIGO_PROPIO = ("That is your own code.", "Ese es tu propio código.");
    pub const AMIGO_CODIGO_LISTO = ("Code ready to send.", "Código listo para enviar.");
    pub const AMIGO_CODIGO_PLACEHOLDER = ("Your friend's code", "Código de tu amigo");
    pub const AGREGAR_AMIGO = ("Add friend", "Agregar amigo");
    pub const PEGAR = ("Paste", "Pegar");
    pub const AGREGAR = ("Add", "Agregar");
    pub const TU = ("You", "Tú");
    pub const EN_LINEA = ("Online", "En línea");
    pub const TU_CODIGO_INVITAR = ("Your invite code:", "Tu código para invitar:");
    pub const COPIADO = ("Copied", "Copiado");
    pub const COPIAR_CODIGO = ("Copy code", "Copiar código");
    pub const ENVIADA = ("Sent", "Enviada");
    pub const INVITAR = ("Invite", "Invitar");
    pub const AMIGOS_TITULO = ("Friends", "Amigos");
    pub const AMIGOS_SUBTITULO = (
        "Direct connection with no external accounts. Invite to your session in one click.",
        "Conexión directa sin cuentas externas. Invita a tu sesión con un clic."
    );

    // Handlers (demo)
    pub const HANDLERS_TITULO = ("Handlers", "Handlers");
    pub const HANDLERS_SUBTITULO = (
        "Engines that turn a local game into seat-based multiplayer. Each handler declares how many players it can seat and with which inputs.",
        "Motores que convierten un juego local en multijugador por asientos. Cada handler declara cuántos jugadores puede sentar y con qué entrada."
    );
    pub const METRICA_ASIENTOS = ("seats", "asientos");
    pub const METRICA_JUEGOS = ("games", "juegos");

    // Mods (demo)
    pub const MODS_TITULO = ("Mods", "Mods");
    pub const MODS_SUBTITULO = (
        "Detected mods per game. They load when launching a match; you can disable them without uninstalling.",
        "Mods detectados por juego. Se cargan al lanzar la partida; puedes desactivarlos sin desinstalarlos."
    );

    // Doctor (demo)
    pub const DOCTOR_TITULO = ("Tessel Doctor", "Tessel Doctor");
    pub const DOCTOR_SUBTITULO = (
        "Checks permissions, virtual controllers, and files before launching a match.",
        "Revisa permisos, mandos virtuales y archivos antes de lanzar una partida."
    );
    pub const DOCTOR_SIN_HALLAZGOS = ("No pending findings", "Sin hallazgos pendientes");
    pub const DOCTOR_TODO_RESUELTO = (
        "All checks are resolved.",
        "Todas las comprobaciones están resueltas."
    );
    pub const DOCTOR_RESUELVE_CADA_PUNTO = (
        "Resolve each item to avoid local multiplayer drops.",
        "Resuelve cada punto para evitar cortes en multijugador local."
    );
    pub const DOCTOR_TODO_LISTO = ("All good", "Todo listo");
    pub const DOCTOR_REQUIERE_ATENCION = ("Needs attention", "Requiere atención");
    pub const DOCTOR_RESUELTO = ("Resolved", "Resuelto");
    pub const DOCTOR_RESOLVER = ("Resolve", "Resolver");
    pub const DOCTOR_RESTABLECER = ("Reset default settings", "Restablecer ajustes predeterminados");

    // Datos de muestra (u7_data.rs)
    pub const HANDLER_TIPO_MULTI = ("Multi-instance", "Multi-instancia");
    pub const HANDLER_TIPO_DRIVER = ("UMDF2 driver", "Driver UMDF2");
    pub const HANDLER_TIPO_BUS = ("Controller bus", "Bus de mandos");
    pub const HANDLER_TIPO_MOVIL = ("Mobile bridge", "Puente móvil");
    pub const HANDLER_TIPO_ENTRADA = ("Input injection", "Inyección de entrada");

    pub const HANDLER_ESTADO_LISTO = ("Ready", "Listo");
    pub const HANDLER_ESTADO_REVISAR = ("Review", "Revisar");
    pub const HANDLER_ESTADO_INACTIVO = ("Inactive", "Inactivo");

    pub const HANDLER_NUCLEUS_DESC = (
        "Turns a game's local multiplayer into isolated instances with virtual controllers.",
        "Traduce el multijugador local del juego a instancias aisladas con mandos virtuales."
    );
    pub const HANDLER_HIDMAESTRO_DESC = (
        "Creates up to 8 virtual controllers with per-seat profiles and custom in-game names.",
        "Crea hasta 8 mandos virtuales con perfiles por asiento y nombre propio en el juego."
    );
    pub const HANDLER_VIGEM_DESC = (
        "Legacy Xbox 360 bus. Required for games that do not accept generic HID.",
        "Bus heredado de Xbox 360. Necesario para juegos que no aceptan HID genérico."
    );
    pub const HANDLER_VIIPER_DESC = (
        "Turns a phone into a controller or guest screen with nothing to install on the phone.",
        "Convierte un móvil en mando o pantalla de invitado sin instalar nada en el teléfono."
    );
    pub const HANDLER_PROTOINPUT_DESC = (
        "Injects background keyboard and mouse input for split screen without shared focus.",
        "Inyecta teclado y ratón en segundo plano para pantalla dividida sin foco compartido."
    );

    pub const MOD_VALHEIM_PLUS_DESC = (
        "Camera, inventory, and network tweaks without losing progress when migrating saves.",
        "Ajustes de cámara, inventario y red sin perder progreso al migrar la partida."
    );
    pub const MOD_BEPINEX_DESC = (
        "Base loader for Valheim mods. Required for the rest of the list.",
        "Cargador base para mods de Valheim. Necesario para el resto de la lista."
    );
    pub const MOD_BAMBOODL_DESC = (
        "Loads client mods compatible with LAN sessions without touching the server.",
        "Carga mods de cliente compatibles con la sesión LAN sin tocar el servidor."
    );
    pub const MOD_NETSYNC_DESC = (
        "Fixes platform sync in sessions with more than 4 players.",
        "Corrige la sincronización de plataformas en sesiones de más de 4 jugadores."
    );
    pub const MOD_NEON_LUT_DESC = (
        "Cinema-style color grading for solo mode.",
        "Corrección de color estilo cine para el modo solitario."
    );
    pub const MOD_COOP_TWEAK_DESC = (
        "Reduces input latency on seat P4 with virtual controllers.",
        "Reduce la latencia de entrada del asiento P4 con mandos virtuales."
    );

    pub const AMIGO_JUGANDO = ("Playing", "Jugando");
    pub const AMIGO_DESCONECTADA = ("Offline", "Desconectada");
    pub const AMIGO_ACT_DRG = ("Deep Rock Galactic (2/4 in lobby)", "Deep Rock Galactic (2/4 en sala)");
    pub const AMIGO_ACT_COOP = ("Available for co-op", "Disponible para cooperativo");
    pub const AMIGO_ACT_BIBLIO = ("In Library — Windows 11", "En Biblioteca — Windows 11");
    pub const AMIGO_ACT_ULTIMA = ("Last seen 3 h ago", "Última vez hace 3 h");

    pub const DOC_FIREWALL_TITULO = (
        "Incomplete Windows Firewall rule",
        "Regla de Firewall de Windows incompleta"
    );
    pub const DOC_FIREWALL_DESC = (
        "UDP port 41820 needs permission on private networks for LAN discovery.",
        "El puerto UDP 41820 necesita permiso en redes privadas para descubrimiento LAN."
    );
    pub const DOC_VIGEM_TITULO = (
        "Virtual controller driver not initialized",
        "Controlador de mandos virtuales sin inicializar"
    );
    pub const DOC_VIGEM_DESC = (
        "Seats P2 through P8 require the HIDMaestro/ViGEmBus service to be active.",
        "Los asientos P2 a P8 requieren activar el servicio HIDMaestro/ViGEmBus."
    );
    pub const DOC_OVERLAY_TITULO = (
        "Split-screen overlay conflict",
        "Conflicto de superposición en pantalla dividida"
    );
    pub const DOC_OVERLAY_DESC = (
        "Third-party overlays can block mouse focus in multi-instance sessions.",
        "La superposición de terceros puede bloquear el foco del ratón en multi-instancia."
    );
    pub const DOC_BOVEDA_TITULO = (
        "Local vault and SHA-256 signatures",
        "Bóveda local y firmas SHA-256"
    );
    pub const DOC_BOVEDA_DESC = (
        "Integrity verified across all local profiles.",
        "Integridad verificada en todos los perfiles locales."
    );
    pub const DOC_SEV_ATENCION = ("Warning", "Atención");
    pub const DOC_SEV_CRITICO = ("Critical", "Crítico");
    pub const DOC_SEV_CORRECTO = ("OK", "Correcto");
}

pub fn solicitud_muestra_enviada(idioma: Idioma, code: &str) -> String {
    match idioma {
        Idioma::En => format!("Demo request sent to {code}"),
        Idioma::Es => format!("Solicitud de muestra enviada a {code}"),
    }
}

pub fn handlers_resumen(idioma: Idioma, total: usize, ready: usize) -> String {
    match idioma {
        Idioma::En => format!("{total} handlers · {ready} ready"),
        Idioma::Es => format!("{total} handlers · {ready} listos"),
    }
}

pub fn mods_resumen(idioma: Idioma, total: usize, active: usize) -> String {
    match idioma {
        Idioma::En => format!("{total} mods · {active} active"),
        Idioma::Es => format!("{total} mods · {active} activos"),
    }
}

pub fn juega_actividad(idioma: Idioma, activity: &str) -> String {
    match idioma {
        Idioma::En => format!("Playing {activity}"),
        Idioma::Es => format!("Juega {activity}"),
    }
}

pub fn doctor_hallazgos_pendientes(idioma: Idioma, n: usize) -> String {
    match idioma {
        Idioma::En => match n {
            0 => DOCTOR_SIN_HALLAZGOS.en.to_owned(),
            1 => "1 pending finding".to_owned(),
            n => format!("{n} pending findings"),
        },
        Idioma::Es => match n {
            0 => DOCTOR_SIN_HALLAZGOS.es.to_owned(),
            1 => "1 hallazgo pendiente".to_owned(),
            n => format!("{n} hallazgos pendientes"),
        },
    }
}
