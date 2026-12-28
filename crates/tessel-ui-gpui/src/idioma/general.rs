use super::Idioma;

pares! {
    // Navegación y barra superior
    pub const NAV_BIBLIOTECAS = ("Libraries", "Bibliotecas");
    pub const NAV_HANDLERS = ("Handlers", "Handlers");
    pub const NAV_MODS = ("Mods", "Mods");
    pub const NAV_AMIGOS = ("Friends", "Amigos");
    pub const NAV_DOCTOR = ("Doctor", "Doctor");
    pub const NAV_MANDOS = ("Controllers", "Mandos");
    pub const LAN = ("LAN", "LAN");
    pub const AJUSTES = ("Settings", "Ajustes");
    pub const BUSCAR_JUEGOS_PLACEHOLDER = ("Search games...", "Buscar juegos...");
    pub const BUSCAR_CORTO = ("Search...", "Buscar...");
    pub const BUSCAR_JUEGOS = ("Search games", "Buscar juegos");
    pub const MODO_SOFA = ("Couch mode", "Modo sofá");
    pub const SOFA_ELEGIR = ("Select", "Elegir");
    pub const SOFA_VOLVER = ("Back", "Volver");
    pub const MODOS = ("Modes", "Modos");
    pub const FILTROS = ("Filters", "Filtros");
    pub const SIN_JUEGO = ("No game", "Sin juego");
    pub const MOSTRAR_TABLERO = ("Show board", "Mostrar tablero");
    pub const SUELTA_AQUI_PARA_JUGAR = ("Drop here to play", "Suelta aquí para jugar");
    pub const AHORA_NO = ("Not now", "Ahora no");
    pub const ENTENDIDO = ("Got it", "Entendido");

    // Estado de juegos y catálogo
    pub const SIN_REGISTRO = ("No record", "Sin registro");
    pub const MULTIJUGADOR = ("Multiplayer", "Multijugador");
    pub const SIN_VERIFICAR = ("Unverified", "Sin verificar");
    pub const HOY = ("today", "hoy");
    pub const AYER = ("yesterday", "ayer");
    pub const HACE_5_DIAS = ("5 days ago", "hace 5 días");
    pub const HACE_1_SEM = ("1 wk ago", "hace 1 sem.");
    pub const HACE_2_SEM = ("2 wks ago", "hace 2 sem.");
    pub const HACE_3_SEM = ("3 wks ago", "hace 3 sem.");
    pub const HACE_4_SEM = ("4 wks ago", "hace 4 sem.");
    pub const HACE_1_MES = ("1 mo ago", "hace 1 mes");
    pub const LISTO_PARA_ESCANEAR = ("Ready to scan libraries", "Listo para escanear bibliotecas");
    pub const ESCANEANDO_BIBLIOTECAS = ("Scanning libraries…", "Escaneando bibliotecas…");
    pub const BIBLIOTECA_DEMO = ("Showing demo library", "Mostrando biblioteca de demostración");
    pub const NO_SE_GUARDO = ("Not saved", "No se guardó");

    // Etiquetas de ajustes de presentación
    pub const TABLERO_MESA = ("Table", "Mesa");
    pub const TABLERO_BANDEJA = ("Tray", "Bandeja");
    pub const TABLERO_LATERAL = ("Side", "Lateral");
    pub const TABLERO_LIBRO = ("Book", "Libro");

    pub const ANCHO_DELGADO = ("Slim", "Delgado");
    pub const ANCHO_NORMAL = ("Normal", "Normal");
    pub const ANCHO_ANCHO = ("Wide", "Ancho");

    pub const AL_ABRIR_ESCONDER = ("Hide to tray", "Esconder junto al reloj");
    pub const AL_ABRIR_MINIMIZAR = ("Minimize", "Minimizar");
    pub const AL_ABRIR_DEJAR = ("Keep open", "Dejar abierta");

    pub const RETRO_APAGADO = ("Off", "Apagado");
    pub const RETRO_SUAVE = ("Soft", "Suave");
    pub const RETRO_INTERMEDIO = ("Medium", "Intermedio");
    pub const RETRO_MARCADO = ("Bold", "Marcado");
    pub const RETRO_FUERTE = ("Strong", "Fuerte");

    // Portadas en la nube
    pub const EN_LA_NUBE_SIN_INSTALAR = ("In the cloud, not installed", "En la nube, sin instalar");
    pub const NUBE = ("Cloud", "Nube");

    // Sesión temporal
    pub const SESION_TEMPORAL = (
        "Your user folder could not be found. This session is temporary: settings, collections, and covers will not be kept.",
        "No se encontró tu carpeta de usuario. Esta sesión es temporal: los ajustes, las colecciones y las portadas no se conservarán."
    );
}

pub fn juego_en_tablero(idioma: Idioma, title: &str) -> String {
    match idioma {
        Idioma::En => format!("✓  {title} on the board"),
        Idioma::Es => format!("✓  {title} en el tablero"),
    }
}

pub fn sesion_temporal_sin_carpeta(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!(
            "{} A temporary folder could not be created either: {error}",
            SESION_TEMPORAL.en
        ),
        Idioma::Es => format!(
            "{} Tampoco se pudo crear una carpeta temporal: {error}",
            SESION_TEMPORAL.es
        ),
    }
}

pub fn no_se_pudieron_leer_mandos(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not read controllers: {error}"),
        Idioma::Es => format!("No se pudieron leer los mandos: {error}"),
    }
}

/// Cuánto hace de una partida, en días del calendario.
pub fn hace_dias(idioma: Idioma, dias: u64) -> String {
    match (dias, idioma) {
        (0, _) => HOY.get(idioma).to_owned(),
        (1, _) => AYER.get(idioma).to_owned(),
        (2..7, Idioma::En) => format!("{dias} days ago"),
        (2..7, Idioma::Es) => format!("hace {dias} días"),
        (7..14, _) => HACE_1_SEM.get(idioma).to_owned(),
        (14..30, Idioma::En) => format!("{} wks ago", dias / 7),
        (14..30, Idioma::Es) => format!("hace {} sem.", dias / 7),
        (30..60, _) => HACE_1_MES.get(idioma).to_owned(),
        (_, Idioma::En) => format!("{} mos ago", dias / 30),
        (_, Idioma::Es) => format!("hace {} meses", dias / 30),
    }
}
