use super::Idioma;

pares! {
    // Biblioteca principal y colecciones
    pub const BIBLIOTECAS = ("Libraries", "Bibliotecas");
    pub const TODAS = ("All", "Todas");
    pub const TODOS = ("All", "Todos");
    pub const ESCANEANDO_BIBLIOTECAS = ("Scanning libraries…", "Escaneando bibliotecas…");
    pub const SUBTITULO_DEMO = (
        "Open a collection or jump back into your last game.",
        "Abre una colección o continúa tu última partida."
    );
    pub const SUBTITULO_REAL = (
        "Open a collection or pick a game.",
        "Abre una colección o elige un juego."
    );
    pub const RECIENTES = ("Recent", "Recientes");
    pub const TUS_JUEGOS = ("Your games", "Tus juegos");
    pub const ULTIMA_SESION_UN_CLIC = (
        "Your last session, one click away",
        "Tu última sesión, a un clic"
    );
    pub const SIN_REGISTRO_RECIENTES = (
        "No recent games recorded",
        "Sin registro de partidas recientes"
    );
    pub const COLECCIONES = ("Collections", "Colecciones");
    pub const NUEVA_COLECCION = ("+ New collection", "+ Nueva colección");
    pub const ESCANEAR = ("Scan", "Escanear");
    pub const JUEGOS = ("Games", "Juegos");
    pub const DETALLES = ("Details", "Detalles");
    pub const SIN_JUEGOS_COLECCION = (
        "No games in this collection match the current search and filters.",
        "No hay juegos en esta colección con la búsqueda y los filtros actuales."
    );
    pub const STAT_JUEGOS = ("games", "juegos");
    pub const STAT_INSTALADOS = ("installed", "instalados");
    pub const HORAS_ACUMULADAS = ("total hours", "horas acumuladas");
    pub const JUGADORES_MAX = ("max players", "jugadores máx.");
    pub const COL_JUEGO = ("Game", "Juego");
    pub const COL_TIENDA = ("Store", "Tienda");
    pub const COL_ESTADO = ("Status", "Estado");
    pub const COL_HORAS = ("Hours", "Horas");
    pub const COL_JUGADORES = ("Players", "Jugadores");
    pub const COL_ACCION = ("Action", "Acción");
    pub const INSTALADO = ("Installed", "Instalado");
    pub const AL_TABLERO = ("To board", "Al tablero");
    pub const VER_BIBLIOTECAS = ("View libraries", "Ver bibliotecas");
    pub const ARRASTRA_PARA_VER_TODOS = (
        "Drag the backdrop down to view all",
        "Arrastra el fondo hacia abajo para ver todos"
    );
    pub const VER_TODOS = ("View all", "Ver todos");
    pub const ELIGE_O_ARRASTRA_AL_TABLERO = (
        "Pick a game or drag it to the board.",
        "Elige un juego o arrástralo al tablero."
    );
    pub const ABANICO = ("Fan", "Abanico");
    pub const SOBRE_RASGADO = ("Torn pack", "Sobre rasgado");
    pub const REVISA_ANTES_DE_JUGAR = (
        "Check profiles, seats, and availability before playing.",
        "Revisa perfiles, asientos y disponibilidad antes de jugar."
    );
    pub const VISTA_DIVIDIDA = ("Split screen", "Vista dividida");
    pub const VISTA_DIVIDIDA_DESC = (
        "Split screen ready for up to 8 players.",
        "Vista dividida lista para hasta 8 jugadores."
    );
    pub const PERFILES = ("Profiles", "Perfiles");
    pub const PERFIL_ACTIVO_PREDETERMINADO = (
        "Active profile: Default.",
        "Perfil activo: Predeterminado."
    );
    pub const REPETIR_ULTIMA = ("Repeat last", "Repetir última");
    pub const REPETIR_ULTIMA_DESC = (
        "Ready to repeat the last session.",
        "Preparado para repetir la última sesión."
    );
    pub const QUE_CAMBIO = ("What changed?", "¿Qué cambió?");
    pub const SIN_CAMBIOS_COLECCION = (
        "No pending changes in this collection.",
        "Sin cambios pendientes en esta colección."
    );
    pub const FALTA_ALGO = ("Missing something", "Falta algo");
    pub const SIN_RESULTADOS_TITULO = ("No results", "Sin resultados");
    pub const SIN_RESULTADOS_DESC = (
        "No games in your library match the search and filters.",
        "Ningún juego de tu biblioteca coincide con la búsqueda y los filtros."
    );
    pub const SIN_JUEGOS_FILTROS_TITULO = ("No games match these filters", "Sin juegos con estos filtros");
    pub const SIN_JUEGOS_FILTROS_DESC = (
        "Change or clear filters to see your library.",
        "Cambia o limpia los filtros para ver tu biblioteca."
    );
    pub const ESCANEANDO_DESC = (
        "Looking for your installed games. This may take a moment.",
        "Buscamos tus juegos instalados. Puede tardar un momento."
    );
    pub const AUN_NO_HAY_JUEGOS_TITULO = ("No games yet", "Aún no hay juegos");
    pub const AUN_NO_HAY_JUEGOS_DESC = (
        "Scan your libraries to see them here.",
        "Escanea tus bibliotecas para verlos aquí."
    );

    // Filtros y colecciones automáticas
    pub const CUALQUIERA = ("Any", "Cualquiera");
    pub const TECLADO_Y_RATON = ("Keyboard & mouse", "Teclado y ratón");
    pub const MANDO = ("Controller", "Mando");
    pub const JUGABLE_AHORA = ("Playable now", "Jugable ahora");
    pub const INSTALADOS = ("Installed", "Instalados");
    pub const SIN_INSTALAR = ("Not installed", "Sin instalar");
    pub const CON_HANDLER = ("With handler", "Con handler");
    pub const CON_MODS = ("With mods", "Con mods");
    pub const SIN_CONEXION = ("Offline", "Sin conexión");
    pub const MAS_HORAS = ("Most hours", "Más horas");
    pub const ORDEN = ("Sort", "Orden");
    pub const PREDETERMINADO = ("Default", "Predeterminado");
    pub const NOMBRE = ("Name", "Nombre");
    pub const INSTALACION = ("Install", "Instalación");
    pub const VER_TODOS_FILTRO = ("Show all", "Ver todos");
    pub const TIENDA = ("Store", "Tienda");
    pub const JUGADORES = ("Players", "Jugadores");
    pub const MODO_Y_EXTRAS = ("Mode & extras", "Modo y extras");
    pub const DISPOSITIVO = ("Input", "Dispositivo");
    pub const COMPATIBILIDAD = ("Compatibility", "Compatibilidad");
    pub const NOMBRE_COLECCION_PLACEHOLDER = ("Collection name...", "Nombre de la colección...");
    pub const NUEVA_COLECCION_AUTO = ("New smart collection", "Nueva colección automática");
    pub const CANCELAR = ("Cancel", "Cancelar");
    pub const GUARDAR_AUTO = ("Save AUTO", "Guardar AUTO");
    pub const CONFIRMAR = ("Confirm", "Confirmar");
    pub const COLECCIONES_AUTO_TITULO = ("Smart collections (AUTO)", "Colecciones automáticas (AUTO)");
    pub const ESCANEANDO_BIBLIOTECAS_PUNTOS = ("Scanning libraries...", "Escaneando bibliotecas...");
    pub const EN_CURSO = ("In progress", "En curso");
    pub const FILTROS_DE_BIBLIOTECA = ("Library filters", "Filtros de biblioteca");
    pub const GUARDAR_COMO_COLECCION = ("Save as collection", "Guardar como colección");
    pub const LIMPIAR = ("Clear", "Limpiar");
    pub const ESCANEANDO_PUNTOS = ("Scanning...", "Escaneando...");
    pub const ESCANEAR_BIBLIOTECAS = ("Scan libraries", "Escanear bibliotecas");
    pub const COLECCION_AUTO_ELIMINADA = ("Smart collection deleted", "Colección automática eliminada");

    // Juegos locales
    pub const LOCAL_RESPONSABILIDAD = (
        "You choose which games to add. Make sure you have the right to use them. TesselGG does not include, download, or verify games, and using them is your responsibility.",
        "Tú eliges qué juegos agregas. Asegúrate de tener derecho a usarlos. TesselGG no incluye, descarga ni verifica juegos, y usarlos es bajo tu responsabilidad."
    );
    pub const LOCAL_LEER_AVISO = (
        "Read the notice before adding games.",
        "Antes de agregar juegos hay que leer el aviso."
    );
    pub const LOCAL_NOMBRE_NO_GUARDABLE = (
        "That folder name contains characters that cannot be saved.",
        "El nombre de esa carpeta tiene letras que no se pueden guardar."
    );
    pub const LOCAL_YA_EN_LISTA = (
        "That folder is already in the list.",
        "Esa carpeta ya está en la lista."
    );
    pub const LOCAL_ACEPTO = ("I read and agree", "Lo leí y estoy de acuerdo");
    pub const LOCAL_ACEPTO_MARCADA = (
        "Checked: I read and agree",
        "Marcada: lo leí y estoy de acuerdo"
    );
    pub const LOCAL_QUITAR_LISTA = ("Remove from list", "Quitar de la lista");
    pub const LOCAL_AGREGAR_CARPETA = ("Add folder", "Agregar carpeta");
    pub const LOCAL_ES_MUESTRA = (
        "This is a demo: folders cannot be added here.",
        "Es una muestra: aquí no se agregan carpetas."
    );
    pub const LOCAL_ENTIENDO_AGREGAR = ("I understand, add", "Entiendo, agregar");
    pub const LOCAL_MARCA_CASILLA = ("Check the box first", "Marca antes la casilla");
    pub const LOCAL_ANTES_DE_AGREGAR = ("Before adding games", "Antes de agregar juegos");
    pub const LOCAL_JUEGOS_LOCALES = ("Local games", "Juegos locales");
    pub const LOCAL_TITULO_SELECTOR = ("Add games folder", "Agregar carpeta de juegos");

    // Errores de almacenamiento de colecciones
    pub const COL_GUARDADAS_DANADAS = (
        "saved collections are damaged. Reopen the app to set them aside",
        "las guardadas están dañadas. Vuelve a abrir la app para apartarlas"
    );
    pub const COL_SESION_TEMPORAL = (
        "this session is temporary and changes would be lost on close",
        "esta sesión es temporal y se perderían al cerrar"
    );
}

pub fn conteo_juegos(idioma: Idioma, count: usize) -> String {
    match idioma {
        Idioma::En => {
            if count == 1 {
                "1 game".to_owned()
            } else {
                format!("{count} games")
            }
        }
        Idioma::Es => {
            if count == 1 {
                "1 juego".to_owned()
            } else {
                format!("{count} juegos")
            }
        }
    }
}

pub fn conteo_resultados(idioma: Idioma, count: usize) -> String {
    match idioma {
        Idioma::En => {
            if count == 1 {
                "1 result".to_owned()
            } else {
                format!("{count} results")
            }
        }
        Idioma::Es => {
            if count == 1 {
                "1 resultado".to_owned()
            } else {
                format!("{count} resultados")
            }
        }
    }
}

pub fn ver_todos_con_conteo(idioma: Idioma, count: usize) -> String {
    match idioma {
        Idioma::En => format!("View all ({count})"),
        Idioma::Es => format!("Ver todos ({count})"),
    }
}

pub fn tarjeta_aria(idioma: Idioma, title: &str, store: &str, cloud: bool) -> String {
    match (idioma, cloud) {
        (Idioma::En, true) => format!("{title}, {store}, in the cloud"),
        (Idioma::Es, true) => format!("{title}, {store}, en la nube"),
        (_, false) => format!("{title}, {store}"),
    }
}

pub fn coleccion_auto_defecto(idioma: Idioma, number: usize) -> String {
    match idioma {
        Idioma::En => format!("Smart collection {number}"),
        Idioma::Es => format!("Colección automática {number}"),
    }
}

pub fn coleccion_guardada(idioma: Idioma, name: &str) -> String {
    match idioma {
        Idioma::En => format!("Collection \"{name}\" saved (AUTO)"),
        Idioma::Es => format!("Colección «{name}» guardada (AUTO)"),
    }
}

pub fn no_se_pudieron_guardar_colecciones(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not save collections: {error}"),
        Idioma::Es => format!("No se pudieron guardar las colecciones: {error}"),
    }
}

pub fn coleccion_aplicada(idioma: Idioma, name: &str) -> String {
    match idioma {
        Idioma::En => format!("Applied \"{name}\" (AUTO)"),
        Idioma::Es => format!("Aplicada «{name}» (AUTO)"),
    }
}

pub fn juegos_y_mandos_detectados(idioma: Idioma, games_count: usize, pads: usize) -> String {
    let games = conteo_juegos(idioma, games_count);
    match idioma {
        Idioma::En => match pads {
            1 => format!("{games} · 1 controller detected"),
            n => format!("{games} · {n} controllers detected"),
        },
        Idioma::Es => match pads {
            1 => format!("{games} · 1 mando detectado"),
            n => format!("{games} · {n} mandos detectados"),
        },
    }
}

pub fn local_carpeta_no_encontrada(idioma: Idioma, path: &str) -> String {
    match idioma {
        Idioma::En => format!("Folder not found: {path}"),
        Idioma::Es => format!("No se encuentra la carpeta {path}"),
    }
}

pub fn local_quitar_carpeta(idioma: Idioma, folder: &str) -> String {
    match idioma {
        Idioma::En => format!("Remove {folder} from list"),
        Idioma::Es => format!("Quitar {folder} de la lista"),
    }
}

pub fn local_selector_error(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not open folder picker: {error}"),
        Idioma::Es => format!("No se pudo abrir el selector de carpetas: {error}"),
    }
}

pub fn local_carpeta_agregada(idioma: Idioma, name: &str, games: usize) -> String {
    match idioma {
        Idioma::En => match games {
            0 => format!(
                "Added \"{name}\", but none of its folders contain an executable. Choose the folder where your game folders live."
            ),
            1 => format!("Added \"{name}\": 1 game."),
            n => format!("Added \"{name}\": {n} games."),
        },
        Idioma::Es => match games {
            0 => format!(
                "Se agregó «{name}», pero ninguna de las carpetas que contiene tiene un programa. Elige la carpeta donde están las de tus juegos."
            ),
            1 => format!("Se agregó «{name}»: 1 juego."),
            n => format!("Se agregó «{name}»: {n} juegos."),
        },
    }
}

pub fn local_carpeta_ilegible(idioma: Idioma, name: &str, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Added \"{name}\", but it could not be read: {error}"),
        Idioma::Es => format!("Se agregó «{name}», pero no se pudo leer: {error}"),
    }
}

// Colecciones en disco
pub fn col_no_se_pueden_leer(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("saved collections cannot be read: {error}"),
        Idioma::Es => format!("las guardadas no se pueden leer: {error}"),
    }
}

pub fn col_siguen_apartadas(idioma: Idioma, aside: &str) -> String {
    match idioma {
        Idioma::En => format!("Collections were damaged and remain set aside in \"{aside}\"."),
        Idioma::Es => format!("Las colecciones estaban dañadas y siguen apartadas en «{aside}»."),
    }
}

pub fn col_se_apartaron(idioma: Idioma, aside: &str) -> String {
    match idioma {
        Idioma::En => format!("Collections were damaged. They were set aside in \"{aside}\"."),
        Idioma::Es => format!("Las colecciones estaban dañadas. Se apartaron en «{aside}»."),
    }
}

pub fn col_tampoco_lista_nueva(idioma: Idioma, notice: &str, error: &str) -> String {
    match idioma {
        Idioma::En => format!("{notice} Could not start a new list either: {error}"),
        Idioma::Es => format!("{notice} Tampoco se pudo empezar una lista nueva: {error}"),
    }
}

pub fn col_bloqueadas_aviso(idioma: Idioma, why: &str) -> String {
    match idioma {
        Idioma::En => format!("Collections {why}. Changes will not be saved in this session."),
        Idioma::Es => format!("Las colecciones {why}. No se guardarán cambios en esta sesión."),
    }
}

pub fn col_bloqueadas_destino(idioma: Idioma, why: &str) -> String {
    match idioma {
        Idioma::En => format!("existing collections {why}"),
        Idioma::Es => format!("las que ya había {why}"),
    }
}

pub fn col_motivo_no_abrir(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("could not be opened: {error}"),
        Idioma::Es => format!("no se pueden abrir: {error}"),
    }
}

pub fn col_motivo_no_apartar(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("are damaged and could not be set aside: {error}"),
        Idioma::Es => format!("están dañadas y no se pudieron apartar: {error}"),
    }
}

pub fn col_motivo_no_leer(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("cannot be read: {error}"),
        Idioma::Es => format!("no se pueden leer: {error}"),
    }
}

pub fn col_copiadas(idioma: Idioma, count: usize, place: &str) -> String {
    match idioma {
        Idioma::En => {
            if count == 1 {
                format!(
                    "Copied 1 collection from \"{place}\" to this data folder. The original is still there."
                )
            } else {
                format!(
                    "Copied {count} collections from \"{place}\" to this data folder. The originals are still there."
                )
            }
        }
        Idioma::Es => format!(
            "Se copiaron a esta carpeta de datos {count} colecciones que estaban en «{place}». Las originales siguen ahí."
        ),
    }
}

pub fn col_no_copiadas(idioma: Idioma, place: &str, error: &str) -> String {
    match idioma {
        Idioma::En => format!(
            "Collections remain in \"{place}\": they could not be copied to this data folder: {error}"
        ),
        Idioma::Es => format!(
            "Las colecciones siguen en «{place}»: no se pudieron copiar a esta carpeta de datos: {error}"
        ),
    }
}

pub fn col_origen_danadas(idioma: Idioma, place: &str) -> String {
    match idioma {
        Idioma::En => format!("Collections in \"{place}\" are damaged and were not copied."),
        Idioma::Es => format!("Las colecciones de «{place}» están dañadas y no se copiaron."),
    }
}

pub fn col_origen_no_leidas(idioma: Idioma, place: &str, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Collections in \"{place}\" could not be read: {error}"),
        Idioma::Es => format!("Las colecciones de «{place}» no se pudieron leer: {error}"),
    }
}
