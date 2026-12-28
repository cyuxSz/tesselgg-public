use super::Idioma;

pares! {
    // Bandeja del sistema (segundo_plano)
    pub const BANDEJA_ABRIR = ("Open TesselGG", "Abrir TesselGG");
    // Tras el tabulador va el atajo de `tessel_win32_ffi::hotkeys`.
    pub const BANDEJA_CERRAR_COPIAS = (
        "Close every copy of the game\tCtrl+Shift+F4",
        "Cerrar todas las copias del juego\tCtrl+Shift+F4"
    );
    pub const BANDEJA_SALIR = ("Quit", "Salir");

    // Modos de lanzamiento y avisos del tablero
    pub const MODO_MULTI_INSTANCIA = ("Isolated multi-instance", "Multi-instancia aislada");
    pub const MODO_PANTALLA_DIVIDIDA = ("Split screen", "Pantalla dividida");
    pub const MODO_STREAMING_P2P = ("P2P co-op streaming", "Streaming cooperativo P2P");
    pub const MODO_INDIVIDUAL = ("Local single-player", "Individual local");
    pub const NOTA_STREAMING = (
        "First open a room in Friends. Then open the game and share its window there: the others play from their computers.",
        "Primero abre una sala en Amigos. Luego abre el juego y comparte ahí su ventana: los demás juegan desde su equipo."
    );
    pub const NOTA_INVITADO = (
        "The game opens on the host's computer. Join their room in Friends to see it and play from here.",
        "El juego se abre en el equipo del anfitrión. Entra a su sala en Amigos para verlo y jugar desde aquí."
    );
    pub const INVITADO_NO_ABRE = (
        "As a guest you do not open the game: join the host's room in Friends.",
        "Como invitado no abres el juego: entra a la sala del anfitrión en Amigos."
    );
    pub const IR_A_AMIGOS = ("Go to Friends", "Ir a Amigos");
    pub const MULTIJUGADOR_NO_DISPONIBLE = (
        if cfg!(windows) {
            "Choose \"Split screen\", \"P2P co-op streaming\" or play solo."
        } else {
            "Multiplayer launch is not available yet. Turn it off to play solo."
        },
        if cfg!(windows) {
            "Elige «Pantalla dividida», «Streaming cooperativo P2P» o juega en individual."
        } else {
            "Jugar en multijugador aún no está disponible. Cierra ese modo para jugar en individual."
        }
    );
    pub const JUEGO_MUESTRA_NO_LANZA = (
        "Demo game: cannot be launched",
        "Juego de muestra: no se puede lanzar"
    );
    pub const LANZANDO = ("Launching…", "Lanzando…");
    pub const ELEGIR_PROGRAMA = ("Choose executable", "Elegir programa");
    pub const SIN_PROGRAMA_ELEGIDO = ("No executable was selected", "No se eligió ningún programa");
    pub const ELEGIR_CARATULA = ("Choose cover", "Elegir carátula");

    // Contenido del tablero
    pub const PISTA_VINCULAR = (
        "Press a controller button, or click to use keyboard & mouse",
        "Pulsa un botón del mando, o haz clic para usar teclado y ratón"
    );
    pub const NOTA_PERFILES = (
        "Each profile carries its Teso and button map. TesselGG does not isolate saves per profile or game yet: when launched, the game uses its regular saves.",
        "Cada perfil lleva su Teso y su mapeo. TesselGG aún no separa las partidas por perfil ni por juego: al abrirlo, el juego usa las de siempre."
    );
    pub const SOLO_UN_JUGADOR = (
        "This game only supports one player",
        "Este juego solo admite un jugador"
    );
    pub const SOLO_TU = ("Just you", "Solo tú");
    pub const ARRASTRA_REDUCIR = ("Drag to collapse the board", "Arrastra para reducir el tablero");
    pub const ARRASTRA_EXPANDIR = (
        "Drag to see all options",
        "Arrastra para ver todas las opciones"
    );
    pub const ELIGE_UN_JUEGO = ("Pick a game", "Elige un juego");
    pub const INSTALAR = ("Install", "Instalar");
    pub const JUGAR = ("Play", "Jugar");
    pub const ELIGE_JUEGO_PRIMERO = ("Pick a game first", "Elige un juego primero");
    pub const VOLVER_A_JUGAR_SOLO = ("Back to solo play", "Volver a jugar solo");
    pub const JUGAR_CON_AMIGOS_SIN_VERIFICAR = (
        "Play with friends (unverified multiplayer)",
        "Jugar con amigos (multijugador sin verificar)"
    );
    pub const JUGAR_CON_AMIGOS = ("Play with friends", "Jugar con amigos");
    pub const CON_AMIGOS = ("With friends", "Con amigos");
    pub const SUMAR_AMIGOS = ("Add friends", "Sumar amigos");
    pub const TODAS_LAS_OPCIONES = ("All options", "Todas las opciones");
    pub const CERRAR_TABLERO = ("Close board", "Cerrar tablero");
    pub const SUELTA_UNA_CARTA = ("Drop a card here", "Suelta una carta aquí");
    pub const ARRASTRA_O_CLIC_CARTA = (
        "Drag any card from your library or click\u{a0}it.",
        "Arrastra cualquier carta de tu biblioteca o haz clic en\u{a0}ella."
    );
    pub const ARRASTRA_O_CLIC_CORTO = (
        "Drag or click a card from your library.",
        "Arrastra o haz clic en una carta de tu biblioteca."
    );
    pub const REDUCIR = ("Collapse", "Reducir");
    pub const CERRAR = ("Close", "Cerrar");
    pub const INSTALADO = ("Installed", "Instalado");
    pub const SIN_INSTALAR = ("Not installed", "Sin instalar");
    pub const MULTIJUGADOR_SIN_VERIFICAR = ("Unverified multiplayer", "Multijugador sin verificar");
    pub const CAMBIAR_CARATULA = ("Change cover", "Cambiar carátula");
    pub const FALTA_ALGO = ("Missing something", "Falta algo");
    pub const NO_DISPONIBLE = ("Unavailable", "No disponible");
    pub const LISTO = ("Ready", "Listo");
    pub const LISTO_PARA_JUGAR = ("Ready to play", "Listo para jugar");
    pub const REINTENTAR = ("Retry", "Reintentar");
    pub const ABRIR_IGUAL = ("Open anyway", "Abrir de todos modos");
    pub const JUGADORES = ("Players", "Jugadores");
    pub const UN_JUGADOR_MENOS = ("One player fewer", "Un jugador menos");
    pub const UN_JUGADOR_MAS = ("One player more", "Un jugador más");
    pub const VOLUMEN = ("Volume", "Volumen");
    pub const SALIDA_AUDIO = ("Audio output", "Salida de audio");
    pub const PERFILES = ("Profiles", "Perfiles");
    pub const SESION_SIN_PERFILES = (
        "This session does not save profiles.",
        "Esta sesión no guarda perfiles."
    );
    pub const ABRIENDO_PERFILES = ("Opening your profiles…", "Abriendo tus perfiles…");
    pub const PERFILES_NO_ABRIERON = (
        "Your profiles could not be opened. Check Your Teso › Profiles.",
        "Tus perfiles no se pudieron abrir. Mira Tu Teso › Perfiles."
    );
    pub const SIN_PERFIL = ("No profile", "Sin perfil");
    pub const QUITAR = ("Remove", "Quitar");
    pub const ELIGE_OTRA_CARTA = (
        "Pick another card to add players.",
        "Elige otra carta para sumar gente."
    );
    pub const JUEGAS_CON_AMIGOS = ("Playing with friends?", "¿Juegas con amigos?");
    pub const JUEGAS_CON_AMIGOS_DESC = (
        "Turn it on to add seats, split the screen, and allocate memory.",
        "Actívalo para sumar asientos, dividir la pantalla y repartir la memoria."
    );
    pub const ANFITRION = ("Host", "Anfitrión");
    pub const INVITADO = ("Guest", "Invitado");
    pub const TIPO_LANZAMIENTO = ("Launch mode", "Tipo de lanzamiento");
    pub const ROL_SESION = ("Session role", "Rol de sesión");
    pub const LIMITE_RAM = ("RAM limit", "Límite RAM");
    pub const HILOS_CPU = ("CPU threads", "Hilos CPU");
    pub const HILOS = ("threads", "hilos");
    pub const VISTA_DIVIDIDA = ("Split screen", "Vista dividida");
    pub const REPETIR_ULTIMA = ("Repeat last", "Repetir última");
    pub const SIN_SESION_QUE_REPETIR = (
        "No previous session to repeat yet",
        "Aún no hay una sesión que repetir"
    );
    pub const QUE_CAMBIO = ("What changed?", "¿Qué cambió?");
    pub const SALIDA_PREDETERMINADA = ("Default output", "Salida predeterminada");

    // Modal de modos (Sorpresa / Votación)
    pub const QUE_JUGAMOS = ("What should we play?", "¿Qué jugamos?");
    pub const ELIGE_CUANTOS = ("Pick how many are playing.", "Elige cuántos van a jugar.");
    pub const SORPRESA = ("Surprise", "Sorpresa");
    pub const LANZAR_DADO = ("Roll the die", "Lanzar el dado");
    pub const MODO_VOTACION = ("Voting mode", "Modo votación");
    pub const POR_TURNOS = ("Take turns (2–8)", "Por turnos (2–8)");
    pub const MODO_DECISION = ("Decision mode", "Modo de decisión");
    pub const MESA_SORTEO = ("Roll table", "Mesa de sorteo");
    pub const SIN_JUEGOS_COMPATIBLES = ("No compatible games", "Sin juegos compatibles");
    pub const PRUEBA_MENOS_JUGADORES = (
        "Try fewer players or switch collections.",
        "Prueba con menos jugadores o cambia de colección."
    );
    pub const ELEGIR_JUEGO = ("Pick game", "Elegir juego");
    pub const VOLVER_A_LANZAR = ("Roll again", "Volver a lanzar");
    pub const LANZANDO_DADO = ("Rolling the die...", "Lanzando el dado...");
    pub const NUEVA_VOTACION = ("New vote", "Nueva votación");
    pub const EMPATE_RECUENTO = ("Tied vote", "Empate en el recuento");
    pub const GANADOR_DESEMPATE = ("Tiebreaker winner", "Ganador por desempate");
    pub const GANADOR = ("Winner", "Ganador");
    pub const VOTACION_FINALIZADA = ("Voting complete", "Votación finalizada");
    pub const DESEMPATE = ("Tiebreaker", "Desempate");
    pub const SEGUNDA_VUELTA = ("Runoff", "Segunda vuelta");
    pub const ELEGIR_ESTE = ("Pick this one", "Elegir este");
    pub const ELEGIR_GANADOR = ("Pick winner", "Elegir ganador");

    // Bridge: escaneo, portadas y lanzamiento
    pub const BRIDGE_SIN_CARPETA_CARATULA = (
        "This session has no data folder: the cover cannot be saved",
        "Esta sesión no tiene carpeta de datos: la carátula no se puede guardar"
    );
    pub const BRIDGE_IMAGEN_GRANDE = (
        "The image is larger than 8 MB",
        "La imagen pesa más de 8 MB"
    );
    pub const BRIDGE_IMAGEN_INVALIDA = (
        "That image could not be used as a cover",
        "No se pudo usar esa imagen como carátula"
    );
    pub const BRIDGE_MINIATURA_FALLO = (
        "The cover was saved, but its thumbnail could not be created",
        "La carátula se guardó, pero no se pudo preparar su miniatura"
    );
    pub const BRIDGE_ESCANEO_OK = (
        "Libraries scanned successfully",
        "Bibliotecas escaneadas correctamente"
    );
    pub const BRIDGE_STEAM_ID_INSTALAR = (
        "invalid Steam App ID for installation",
        "el Steam App ID no es válido para instalar"
    );
    pub const BRIDGE_EPIC_ID_INVALIDO = (
        "invalid Epic identifier",
        "el identificador de Epic no es válido"
    );
    pub const BRIDGE_GOG_ID_INVALIDO = (
        "invalid GOG identifier",
        "el identificador de GOG no es válido"
    );
    pub const BRIDGE_BNET_ID_INVALIDO = (
        "invalid Battle.net identifier",
        "el identificador de Battle.net no es válido"
    );
    pub const BRIDGE_LOCAL_SIN_INSTALADOR = (
        "local games do not have a store installer",
        "los juegos locales no tienen instalador en tienda"
    );
    pub const BRIDGE_EXE_NO_REGULAR = (
        "The selected executable is not a regular file",
        "El ejecutable indicado no es un archivo regular"
    );
    pub const BRIDGE_EXE_EXTENSION = (
        "The selected executable must have a .exe extension",
        "El ejecutable indicado debe tener extensión .exe"
    );
    pub const BRIDGE_EXE_SIN_CARPETA = (
        "The executable does not have a valid parent folder",
        "El ejecutable no tiene una carpeta contenedora válida"
    );
    pub const BRIDGE_EXE_CARPETA_NO_EXISTE = (
        "The executable folder does not exist",
        "La carpeta del ejecutable no existe"
    );
}

pub fn conteo_jugadores(idioma: Idioma, n: u8) -> String {
    match idioma {
        Idioma::En => {
            if n == 1 {
                "1 player".to_owned()
            } else {
                format!("{n} players")
            }
        }
        Idioma::Es => {
            if n == 1 {
                "1 jugador".to_owned()
            } else {
                format!("{n} jugadores")
            }
        }
    }
}

pub fn error_con_mensaje(idioma: Idioma, message: &str) -> String {
    match idioma {
        Idioma::En => format!("Error: {message}"),
        Idioma::Es => format!("Error: {message}"),
    }
}

/// Antes de abrir una copia por jugador. El primer asiento es el 0.
pub fn jugadores_sin_mando(idioma: Idioma, asientos: &[usize]) -> String {
    let nombres: Vec<_> = asientos.iter().map(|asiento| format!("P{}", asiento + 1)).collect();
    let quien = match nombres.split_last() {
        None => String::new(),
        Some((uno, [])) => uno.clone(),
        Some((ultimo, otros)) => {
            let y = match idioma {
                Idioma::En => "and",
                Idioma::Es => "y",
            };
            format!("{} {y} {ultimo}", otros.join(", "))
        }
    };
    match (idioma, asientos.len()) {
        (Idioma::En, 0 | 1) => format!(
            "{quien} has no controller connected. Press Play again to open the game anyway, for example if someone uses the keyboard."
        ),
        (Idioma::En, _) => format!(
            "{quien} have no controller connected. Press Play again to open the game anyway, for example if someone uses the keyboard."
        ),
        (Idioma::Es, 0 | 1) => format!(
            "{quien} no tiene un mando conectado. Pulsa Jugar otra vez para abrir el juego de todos modos, por ejemplo si alguien usa el teclado."
        ),
        (Idioma::Es, _) => format!(
            "{quien} no tienen un mando conectado. Pulsa Jugar otra vez para abrir el juego de todos modos, por ejemplo si alguien usa el teclado."
        ),
    }
}

pub fn no_se_pudo_lanzar(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not launch: {error}"),
        Idioma::Es => format!("No se pudo lanzar: {error}"),
    }
}

pub fn abriendo_tienda_instalar(idioma: Idioma, store: &str) -> String {
    match idioma {
        Idioma::En => format!("Opening {store} to install…"),
        Idioma::Es => format!("Abriendo {store} para instalar…"),
    }
}

pub fn no_se_pudo_abrir_tienda(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not open store: {error}"),
        Idioma::Es => format!("No se pudo abrir la tienda: {error}"),
    }
}

pub fn elige_programa_de_juego(idioma: Idioma, title: &str, store: &str) -> String {
    match idioma {
        Idioma::En => format!("Choose the executable for \"{title}\" in {store}"),
        Idioma::Es => format!("Elige el programa de «{title}» en {store}"),
    }
}

pub fn selector_archivos_error(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not open file picker: {error}"),
        Idioma::Es => format!("No se pudo abrir el selector de archivos: {error}"),
    }
}

pub fn no_instalado_en(idioma: Idioma, store: &str) -> String {
    match idioma {
        Idioma::En => format!("Not installed on {store}"),
        Idioma::Es => format!("No instalado en {store}"),
    }
}

pub fn mandos_conectados(idioma: Idioma, pads: usize) -> String {
    match idioma {
        Idioma::En => {
            if pads == 1 {
                "1 controller connected".to_owned()
            } else {
                format!("{pads} controllers connected")
            }
        }
        Idioma::Es => {
            if pads == 1 {
                "1 mando conectado".to_owned()
            } else {
                format!("{pads} mandos conectados")
            }
        }
    }
}

pub fn perfil_activo(idioma: Idioma, name: &str) -> String {
    match idioma {
        Idioma::En => format!("Active profile: {name}"),
        Idioma::Es => format!("Perfil activo: {name}"),
    }
}

pub fn perfil_de_asiento(idioma: Idioma, seat: usize, name: &str) -> String {
    match idioma {
        Idioma::En => format!("P{seat} profile: {name}"),
        Idioma::Es => format!("Perfil de P{seat}: {name}"),
    }
}

pub fn perfil_en_asiento(idioma: Idioma, name: &str, seat: usize) -> String {
    match idioma {
        Idioma::En => format!("{name} (on P{seat})"),
        Idioma::Es => format!("{name} (en P{seat})"),
    }
}

pub fn desvincular_dispositivo(idioma: Idioma, label: &str) -> String {
    match idioma {
        Idioma::En => format!("Unlink {label}"),
        Idioma::Es => format!("Desvincular {label}"),
    }
}

pub fn clic_para_desvincular(idioma: Idioma, label: &str) -> String {
    match idioma {
        Idioma::En => format!("{label} · Click to unlink"),
        Idioma::Es => format!("{label} · Clic para desvincular"),
    }
}

pub fn asiento_pista_vincular(idioma: Idioma, seat: usize) -> String {
    match idioma {
        Idioma::En => format!("P{seat}: {}", PISTA_VINCULAR.en),
        Idioma::Es => format!("P{seat}: {}", PISTA_VINCULAR.es),
    }
}

pub fn resumen_recursos(idioma: Idioma, ram_gb: u16, threads: u8, mode: &str) -> String {
    match idioma {
        Idioma::En => {
            if threads == 1 {
                format!("{ram_gb} GB · 1 thread · {mode}")
            } else {
                format!("{ram_gb} GB · {threads} threads · {mode}")
            }
        }
        Idioma::Es => {
            if threads == 1 {
                format!("{ram_gb} GB · 1 hilo · {mode}")
            } else {
                format!("{ram_gb} GB · {threads} hilos · {mode}")
            }
        }
    }
}

// Modal de modos
pub fn compatibles_conteo(idioma: Idioma, count: usize) -> String {
    match idioma {
        Idioma::En => format!("{count} compatible"),
        Idioma::Es => format!("{count} compatibles"),
    }
}

pub fn cara_y_opciones(idioma: Idioma, face: u8, options: usize) -> String {
    match idioma {
        Idioma::En => {
            if options == 1 {
                format!("Face {face} · 1 compatible option")
            } else {
                format!("Face {face} · {options} compatible options")
            }
        }
        Idioma::Es => {
            if options == 1 {
                format!("Cara {face} · 1 opción compatible")
            } else {
                format!("Cara {face} · {options} opciones compatibles")
            }
        }
    }
}

pub fn detalle_juego_instalado(idioma: Idioma, store: &str, players: &str) -> String {
    match idioma {
        Idioma::En => format!("{store} · {players} · Installed"),
        Idioma::Es => format!("{store} · {players} · Instalado"),
    }
}

pub fn para_jugadores_revisa(idioma: Idioma, players: u8) -> String {
    let label = conteo_jugadores(idioma, players);
    match idioma {
        Idioma::En => format!("For {label}. Check your devices on the board."),
        Idioma::Es => format!("Para {label}. Revisa los dispositivos en el tablero."),
    }
}

pub fn turno_de(idioma: Idioma, player: u8) -> String {
    match idioma {
        Idioma::En => format!("P{player}'s turn"),
        Idioma::Es => format!("Turno de P{player}"),
    }
}

pub fn paso_votacion(idioma: Idioma, step: u8, total: u8) -> String {
    match idioma {
        Idioma::En => format!("Step {step} of {total} · Pick a cover to cast your vote."),
        Idioma::Es => format!("Paso {step} de {total} · Elige una carátula para registrar tu voto."),
    }
}

pub fn conteo_votos(idioma: Idioma, count: usize) -> String {
    match idioma {
        Idioma::En => {
            if count == 1 {
                "1 vote".to_owned()
            } else {
                format!("{count} votes")
            }
        }
        Idioma::Es => {
            if count == 1 {
                "1 voto".to_owned()
            } else {
                format!("{count} votos")
            }
        }
    }
}

pub fn empate_entre_juegos(idioma: Idioma, count: usize) -> String {
    match idioma {
        Idioma::En => format!("Tie between {count} games"),
        Idioma::Es => format!("Empate entre {count} juegos"),
    }
}

pub fn empate_votos_cada_uno(idioma: Idioma, votes: usize) -> String {
    let label = conteo_votos(idioma, votes);
    match idioma {
        Idioma::En => format!("{label} each · Choose how to break the tie."),
        Idioma::Es => format!("{label} cada uno · Elige cómo resolver el empate."),
    }
}

pub fn votos_de_total(idioma: Idioma, votes: usize, total: usize) -> String {
    match idioma {
        Idioma::En => format!("{votes} of {total} votes · Set up the session on the board."),
        Idioma::Es => format!("{votes} de {total} votos · Prepara la sesión en el tablero."),
    }
}

pub fn resuelto_por_dado(idioma: Idioma, tied: usize, votes: usize) -> String {
    let label = conteo_votos(idioma, votes);
    match idioma {
        Idioma::En => format!("Decided by die roll among {tied} tied games ({label})."),
        Idioma::Es => format!("Resuelto por dado entre {tied} empatados ({label})."),
    }
}

// Bridge
pub fn bridge_escaneo_error(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not start scan: {error}"),
        Idioma::Es => format!("No se pudo iniciar el escaneo: {error}"),
    }
}

pub fn bridge_caratula_guardar_error(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not save cover: {error}"),
        Idioma::Es => format!("No se pudo guardar la carátula: {error}"),
    }
}

pub fn bridge_portadas_ajenas(idioma: Idioma, count: usize) -> String {
    match idioma {
        Idioma::En => format!(
            ". Covers skipped because their host is not the game store: {count}"
        ),
        Idioma::Es => format!(
            ". Portadas sin descargar porque su servidor no es de la tienda: {count}"
        ),
    }
}

pub fn bridge_abrio_instalar(idioma: Idioma, store: &str, title: &str) -> String {
    match idioma {
        Idioma::En => format!("Opened {store} to install \"{title}\""),
        Idioma::Es => format!("Se abrió {store} para instalar «{title}»"),
    }
}

pub fn bridge_no_pudo_instalar(idioma: Idioma, title: &str, reason: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not install \"{title}\": {reason}"),
        Idioma::Es => format!("No se pudo instalar «{title}»: {reason}"),
    }
}

pub fn bridge_fuera_de_carpeta(idioma: Idioma, title: &str, store: &str) -> String {
    match idioma {
        Idioma::En => {
            format!("Did not launch \"{title}\": its executable is outside the folder where {store} installed it")
        }
        Idioma::Es => {
            format!("No se lanzó «{title}»: su programa está fuera de la carpeta donde {store} lo instaló")
        }
    }
}

pub fn bridge_no_comprobar_programa(idioma: Idioma, title: &str, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Did not launch \"{title}\": could not verify its executable: {error}"),
        Idioma::Es => format!("No se lanzó «{title}»: no se pudo comprobar su programa: {error}"),
    }
}

pub fn bridge_lanzo_ok(idioma: Idioma, title: &str) -> String {
    match idioma {
        Idioma::En => format!("Launched \"{title}\" successfully"),
        Idioma::Es => format!("Se lanzó «{title}» correctamente"),
    }
}

pub fn bridge_no_lanzo(idioma: Idioma, title: &str, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not launch \"{title}\": {error}"),
        Idioma::Es => format!("No se pudo lanzar «{title}»: {error}"),
    }
}

pub fn bridge_no_lanzo_steam_id(idioma: Idioma, title: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not launch \"{title}\": invalid Steam App ID"),
        Idioma::Es => format!("No se pudo lanzar «{title}»: el Steam App ID no es válido"),
    }
}

pub fn bridge_abrio_steam(idioma: Idioma, title: &str) -> String {
    match idioma {
        Idioma::En => format!("Opened Steam to launch \"{title}\""),
        Idioma::Es => format!("Se abrió Steam para lanzar «{title}»"),
    }
}

pub fn bridge_no_lanzo_epic_id(idioma: Idioma, title: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not launch \"{title}\": invalid Epic identifier"),
        Idioma::Es => format!("No se pudo lanzar «{title}»: el identificador de Epic no es válido"),
    }
}

pub fn bridge_abrio_epic(idioma: Idioma, title: &str) -> String {
    match idioma {
        Idioma::En => format!("Opened Epic Games to launch \"{title}\""),
        Idioma::Es => format!("Se abrió Epic Games para lanzar «{title}»"),
    }
}

pub fn bridge_no_lanzo_gog_id(idioma: Idioma, title: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not launch \"{title}\": invalid GOG identifier"),
        Idioma::Es => format!("No se pudo lanzar «{title}»: el identificador de GOG no es válido"),
    }
}

pub fn bridge_abrio_gog(idioma: Idioma, title: &str) -> String {
    match idioma {
        Idioma::En => format!("Opened GOG Galaxy to launch \"{title}\""),
        Idioma::Es => format!("Se abrió GOG Galaxy para lanzar «{title}»"),
    }
}

pub fn bridge_sin_ejecutable(idioma: Idioma, title: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not launch \"{title}\": no valid executable found"),
        Idioma::Es => format!("No se pudo lanzar «{title}»: no hay un ejecutable válido"),
    }
}

pub fn bridge_programa_no_dentro(idioma: Idioma, folder: &str) -> String {
    match idioma {
        Idioma::En => format!("That executable is not inside {folder}"),
        Idioma::Es => format!("Ese programa no está dentro de {folder}"),
    }
}

pub fn bridge_exe_no_leer(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Executable cannot be read: {error}"),
        Idioma::Es => format!("El ejecutable no se puede leer: {error}"),
    }
}

pub fn bridge_no_abrir_lanzador(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not open launcher: {error}"),
        Idioma::Es => format!("No se pudo abrir el lanzador: {error}"),
    }
}

pub fn aviso_memoria(idioma: Idioma, copias: u8, ram: Option<u64>, vram: Option<u64>) -> Option<String> {
    let gb = |bytes: u64| bytes as f64 / (1_u64 << 30) as f64;
    let libres = ram.map(gb);
    let total = vram.map(gb);
    let mut aviso = match (idioma, libres, total) {
        (_, None, None) => return None,
        (Idioma::Es, Some(r), _) => format!("Quedan {r:.1} GB de RAM libres y vas a abrir {copias} copias."),
        (Idioma::En, Some(r), _) => format!("{r:.1} GB of RAM available for {copias} copies."),
        (Idioma::Es, None, _) => format!("Vas a abrir {copias} copias."),
        (Idioma::En, None, _) => format!("You are about to open {copias} copies."),
    };
    if let Some(v) = total {
        aviso.push_str(&match idioma {
            Idioma::Es => format!(" La gráfica tiene {v:.1} GB de VRAM dedicada en total."),
            Idioma::En => format!(" The GPU has {v:.1} GB of dedicated VRAM in total."),
        });
    }
    Some(aviso)
}
