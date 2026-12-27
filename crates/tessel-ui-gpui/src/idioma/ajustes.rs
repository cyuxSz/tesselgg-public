use super::Idioma;

pares! {
    // Panel de Ajustes
    pub const AJUSTES = ("Settings", "Ajustes");
    pub const PERSONALIZACION = ("PERSONALIZATION", "PERSONALIZACIÓN");
    pub const IDIOMA_TITULO = ("Language / Idioma", "Language / Idioma");
    pub const TEMA = ("Theme", "Tema");
    pub const OSCURO = ("Dark", "Oscuro");
    pub const CLARO = ("Light", "Claro");
    pub const AMBIENTE_VISUAL = ("Visual theme", "Ambiente visual");
    pub const LISTO = ("Done", "Listo");
    pub const CAMBIAR = ("Change", "Cambiar");
    pub const LINEAS_DE_TELE = ("Scanlines", "Líneas de tele");
    pub const INTENSIDAD = ("Intensity", "Intensidad");
    pub const FONDO_ANIMADO = ("Animated background", "Fondo animado");
    pub const FONDO_ANIMADO_NOTA = ("Only moves the backdrop", "Solo mueve el ambiente");
    pub const REDUCIR_MOVIMIENTO = ("Reduce motion", "Reducir movimiento");
    pub const REDUCIR_MOVIMIENTO_NOTA = ("Turns off all animations", "Apaga todas las animaciones");
    pub const ANCHO_TARJETAS = ("Card width", "Ancho de tarjetas");
    pub const ESTILO_VISTA = ("View style", "Estilo de vista");
    pub const MAZOS = ("Decks", "Mazos");
    pub const CLASICA = ("Classic", "Clásica");
    pub const ESTILO_COLECCION = ("Collection style", "Estilo de colección");
    pub const ORIGINAL = ("Original", "Original");
    pub const TARJETA = ("Card", "Tarjeta");
    pub const ESTILO_TABLERO = ("Board style", "Estilo del tablero");
    pub const AL_ABRIR_JUEGO = ("On game launch", "Al abrir un juego");
    pub const MODO_SOFA = ("Couch mode", "Modo sofá");
    pub const MODO_SOFA_NOTA = (
        "For playing from afar with a controller",
        "Para jugar desde lejos con el mando"
    );
    pub const PORTADAS_TIENDA = (
        "Store covers (internet)",
        "Portadas desde la tienda (internet)"
    );
    pub const PORTADAS_TIENDA_NOTA = (
        "If a store has no cover, looks up the game's name on Steam",
        "Si la tienda no da portada, busca el nombre del juego en Steam"
    );
    pub const JUEGOS_LOCALES = ("Local games", "Juegos locales");
    pub const ACERCA_DE = ("About", "Acerca de");
    pub const VER_VERSIONES = ("See new versions", "Ver versiones nuevas");
    pub const VER_VERSIONES_NOTA = (
        "TesselGG does not look for them by itself: this opens its page in your browser.",
        "TesselGG no las busca por su cuenta: esto abre su página en tu navegador."
    );
    pub const AJUSTES_AVANZADOS = ("Advanced settings", "Ajustes avanzados");
    pub const LAN_AUTOMATICO = ("Automatic LAN discovery", "Descubrimiento LAN automático");
    pub const SOLO_AUDIO_JUEGO = ("Game audio only", "Solo audio del juego");
    pub const PRIVACIDAD_ALT_TAB = (
        "Privacy on window switch",
        "Privacidad al cambiar de ventana"
    );
    pub const CERRAR_SELECTOR = ("Close picker", "Cerrar el selector");
    pub const ABRIR_CARPETA = ("Open folder", "Abrir carpeta");
    pub const VOLVER_A_CARGAR = ("Reload", "Volver a cargar");
    pub const DUPLICAR_PARA_EDITAR = ("Duplicate to edit", "Duplicar para editar");
    pub const COPIA_NO_SE_PUDO_USAR = (
        " Could not be used: check below which file has the problem.",
        " No se pudo usar: mira abajo qué archivo tiene el problema."
    );
    pub const SESION_SIN_CARPETA_DATOS = (
        "This session has no data folder.",
        "Esta sesión no tiene carpeta de datos."
    );

    // Avisos y errores de settings.rs
    pub const PORTADAS_APAGADAS = (
        "Online covers stay off in case you had turned them off; you can re-enable them in Settings.",
        "Las portadas de internet quedan apagadas por si las habías apagado; puedes encenderlas en Ajustes."
    );
    pub const CIERRA_OTRA_VEZ = (
        "Close again to exit without saving.",
        "Cierra otra vez para salir sin guardar."
    );
    pub const AJUSTES_ANTERIORES_DANADOS = (
        "Previous settings were damaged; using defaults.",
        "Los ajustes anteriores estaban dañados y se usan los de fábrica."
    );
    pub const GUARDADO_DETENIDO = (
        "Could not save settings: the save worker stopped",
        "No se pudieron guardar los ajustes: el guardado se detuvo"
    );
    pub const DISCO_NO_RESPONDE = (
        "Could not confirm that settings were saved: disk is not responding",
        "No se pudo confirmar que los ajustes se guardaran: el disco no responde"
    );

    // Errores y avisos de ambientes
    pub const AMB_COLOR_INVALIDO = (
        "invalid color: use the format \"#RRGGBB\"",
        "color inválido: usa la forma \"#RRGGBB\""
    );
    pub const AMB_SIN_RUTAS = (
        "URLs and paths are not allowed here",
        "aquí no se admiten direcciones ni rutas"
    );
    pub const AMB_FALTA_EN = (
        "missing English name: add en = \"...\" under [nombre]",
        "falta el nombre en inglés: añade en = \"...\" a [nombre]"
    );
    pub const AMB_FALTAN_COLORES = (
        "missing colors: add [claro], [oscuro], or both",
        "faltan los colores: añade [claro], [oscuro] o los dos"
    );
    pub const AMB_PESA_MAS_64 = (
        "larger than 64 KiB: trim what is not needed",
        "pesa más de 64 KiB: quita lo que sobre"
    );
    pub const AMB_CARPETA_DESAPARECIO = (
        "The themes folder disappeared right after creating it.",
        "La carpeta de ambientes desapareció al crearla."
    );
    pub const AMB_YA_NO_ESTA = (
        "That theme is no longer there. Click \"Reload\".",
        "Ese ambiente ya no está. Pulsa «Volver a cargar»."
    );
    pub const AMB_SIN_NOMBRE_LIBRE = (
        "Could not find a free name for the copy.",
        "No se encontró un nombre libre para la copia."
    );
    pub const AMB_CARPETA_ENLACE = (
        "the folder is a link: use a real folder",
        "la carpeta es un enlace: usa una carpeta de verdad"
    );
    pub const AMB_NO_ES_CARPETA = ("not a folder", "no es una carpeta");
    pub const AMB_ARCHIVO_ENLACE = (
        "it is a link: copy the real file here",
        "es un enlace: copia aquí el archivo de verdad"
    );
    pub const AMB_NO_ES_ARCHIVO = ("not a file", "no es un archivo");
    pub const AMB_TEXTO_BOTONES = ("button text", "el texto de los botones");
    pub const AMB_COPIA_CABECERA = (
        "# Edit this file and click \"Reload\" in the app.\n# Valid values and limits: docs/ambientes.md in the TesselGG repository.\n\n",
        "# Edita este archivo y pulsa «Volver a cargar» en la app.\n# Valores posibles y límites: docs/ambientes.md en el repositorio de TesselGG.\n\n"
    );
}

/// Parte dañada de `ajustes.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParteDanada {
    Mapeos,
    Locales,
    Ambos,
}

pub fn ambiente_autor(idioma: Idioma, author: &str, low_contrast: bool) -> String {
    match (idioma, low_contrast) {
        (Idioma::En, false) => format!("by {author}"),
        (Idioma::Es, false) => format!("de {author}"),
        (Idioma::En, true) => format!("low contrast · by {author}"),
        (Idioma::Es, true) => format!("poco contraste · de {author}"),
    }
}

pub fn ambiente_cuesta_leerlo(idioma: Idioma, name: &str) -> String {
    match idioma {
        Idioma::En => format!("\"{name}\" can be used, but it is hard to read"),
        Idioma::Es => format!("«{name}» se puede usar, pero cuesta leerlo"),
    }
}

pub fn ambiente_no_se_puede_usar(idioma: Idioma, file: &str) -> String {
    match idioma {
        Idioma::En => format!("{file} cannot be used"),
        Idioma::Es => format!("{file} no se puede usar"),
    }
}

pub fn ambiente_copia_creada(idioma: Idioma, id: &str, usable: bool) -> String {
    let mut base = match idioma {
        Idioma::En => format!("Created \"{id}.toml\" in the themes folder."),
        Idioma::Es => format!("Se creó «{id}.toml» en la carpeta de ambientes."),
    };
    if !usable {
        base.push_str(COPIA_NO_SE_PUDO_USAR.get(idioma));
    }
    base
}

// settings.rs
pub fn ajustes_error_leer_mapeo(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!(
            "Could not read controller mappings: {error}. Settings will not be saved in this session."
        ),
        Idioma::Es => format!(
            "No se pudo leer el mapeo de los mandos: {error}. Los ajustes no se guardarán en esta sesión."
        ),
    }
}

pub fn ajustes_error_leer(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not read settings: {error}."),
        Idioma::Es => format!("No se pudieron leer los ajustes: {error}."),
    }
}

pub fn ajustes_danados_apartados(idioma: Idioma, aside: &str) -> String {
    match idioma {
        Idioma::En => format!(
            "Settings were damaged. They were set aside in \"{aside}\" and defaults are in use."
        ),
        Idioma::Es => format!(
            "Los ajustes estaban dañados. Se apartaron en «{aside}» y se usan los de fábrica."
        ),
    }
}

pub fn ajustes_danados_no_apartados(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Settings are damaged and could not be set aside: {error}."),
        Idioma::Es => format!("Los ajustes están dañados y no se pudieron apartar: {error}."),
    }
}

pub fn ajustes_parte_danada_apartada(idioma: Idioma, part: ParteDanada, aside: &str) -> String {
    match (idioma, part) {
        (Idioma::En, ParteDanada::Mapeos) => format!(
            "Part of the controller mappings was damaged and was skipped. The original file was saved as \"{aside}\"."
        ),
        (Idioma::En, ParteDanada::Locales) => format!(
            "Part of the local games list was damaged and was skipped. The original file was saved as \"{aside}\"."
        ),
        (Idioma::En, ParteDanada::Ambos) => format!(
            "Part of the controller mappings and local games list was damaged and was skipped. The original file was saved as \"{aside}\"."
        ),
        (Idioma::Es, ParteDanada::Mapeos) => format!(
            "Una parte del mapeo de los mandos estaba dañada y no se usó. El archivo original quedó en «{aside}»."
        ),
        (Idioma::Es, ParteDanada::Locales) => format!(
            "Una parte de la lista de juegos locales estaba dañada y no se usó. El archivo original quedó en «{aside}»."
        ),
        (Idioma::Es, ParteDanada::Ambos) => format!(
            "Una parte del mapeo de los mandos y de la lista de juegos locales estaba dañada y no se usó. El archivo original quedó en «{aside}»."
        ),
    }
}

pub fn ajustes_parte_danada_no_copiada(idioma: Idioma, part: ParteDanada, error: &str) -> String {
    match (idioma, part) {
        (Idioma::En, ParteDanada::Mapeos) => format!(
            "Part of the controller mappings is damaged and the file could not be copied: {error}. Settings will not be saved in this session."
        ),
        (Idioma::En, ParteDanada::Locales) => format!(
            "Part of the local games list is damaged and the file could not be copied: {error}. Settings will not be saved in this session."
        ),
        (Idioma::En, ParteDanada::Ambos) => format!(
            "Part of the controller mappings and local games list is damaged and the file could not be copied: {error}. Settings will not be saved in this session."
        ),
        (Idioma::Es, ParteDanada::Mapeos) => format!(
            "Una parte del mapeo de los mandos está dañada y no se pudo copiar el archivo: {error}. Los ajustes no se guardarán en esta sesión."
        ),
        (Idioma::Es, ParteDanada::Locales) => format!(
            "Una parte de la lista de juegos locales está dañada y no se pudo copiar el archivo: {error}. Los ajustes no se guardarán en esta sesión."
        ),
        (Idioma::Es, ParteDanada::Ambos) => format!(
            "Una parte del mapeo de los mandos y de la lista de juegos locales está dañada y no se pudo copiar el archivo: {error}. Los ajustes no se guardarán en esta sesión."
        ),
    }
}

pub fn ajustes_error_guardar(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not save settings: {error}"),
        Idioma::Es => format!("No se pudieron guardar los ajustes: {error}"),
    }
}

pub fn ajustes_con_portadas_apagadas(idioma: Idioma, notice: &str) -> String {
    format!("{notice} {}", PORTADAS_APAGADAS.get(idioma))
}

pub fn ajustes_aviso_cierre(idioma: Idioma, error: &str) -> String {
    format!("{error}. {}", CIERRA_OTRA_VEZ.get(idioma))
}

// Ambientes
pub fn amb_id_invalido(idioma: Idioma, max_id: usize) -> String {
    match idioma {
        Idioma::En => format!(
            "invalid id: use 1 to {max_id} ASCII letters, digits, or hyphens, not starting with a hyphen"
        ),
        Idioma::Es => format!(
            "id inválido: usa de 1 a {max_id} letras sin acento, números o guiones, sin empezar por guion"
        ),
    }
}

pub fn amb_entero_rango(idioma: Idioma, value: i64, min: i64, max: i64) -> String {
    match idioma {
        Idioma::En => format!("{value} is out of range: use {min} to {max}"),
        Idioma::Es => format!("{value} está fuera de rango: usa de {min} a {max}"),
    }
}

pub fn amb_grosor_rango(idioma: Idioma, value: f64) -> String {
    match idioma {
        Idioma::En => format!("{value} is out of range: use 1.0 to 4.0"),
        Idioma::Es => format!("{value} está fuera de rango: usa de 1.0 a 4.0"),
    }
}

pub fn amb_texto_invalido(idioma: Idioma, max: usize) -> String {
    match idioma {
        Idioma::En => format!("invalid text: use 1 to {max} visible characters on one line"),
        Idioma::Es => format!("texto inválido: usa de 1 a {max} caracteres visibles en una línea"),
    }
}

pub fn amb_muchos_idiomas(idioma: Idioma, max: usize) -> String {
    match idioma {
        Idioma::En => format!("more than {max} languages in [nombre]"),
        Idioma::Es => format!("hay más de {max} idiomas en [nombre]"),
    }
}

pub fn amb_idioma_invalido(idioma: Idioma, code: &str) -> String {
    match idioma {
        Idioma::En => format!("\"{code}\" is not a language code: use codes like en, es, or pt-BR"),
        Idioma::Es => format!("«{code}» no es un idioma: usa códigos como en, es o pt-BR"),
    }
}

pub fn amb_nombre_error(idioma: Idioma, code: &str, error: &str) -> String {
    match idioma {
        Idioma::En => format!("name \"{code}\": {error}"),
        Idioma::Es => format!("nombre «{code}»: {error}"),
    }
}

pub fn amb_formato_invalido(idioma: Idioma, format: i64) -> String {
    match idioma {
        Idioma::En => format!(
            "field \"formato\": this version of the app only supports formato = {format}"
        ),
        Idioma::Es => format!(
            "campo «formato»: esta versión de la app solo entiende formato = {format}"
        ),
    }
}

pub fn amb_falta_formato(idioma: Idioma, format: i64) -> String {
    match idioma {
        Idioma::En => format!("missing field \"formato\": add formato = {format} at the top"),
        Idioma::Es => format!("falta el campo «formato»: añade formato = {format} al principio"),
    }
}

pub fn amb_aviso_contraste(
    idioma: Idioma,
    oscuro: bool,
    color: &str,
    sobre: &str,
    medido: f32,
    minimo: f32,
) -> String {
    let variante = if oscuro { "oscuro" } else { "claro" };
    match idioma {
        Idioma::En => {
            format!("[{variante}] {color} on {sobre}: {medido:.1}:1, minimum {minimo:.1}:1")
        }
        Idioma::Es => {
            format!("[{variante}] {color} sobre {sobre}: {medido:.1}:1, mínimo {minimo:.1}:1")
        }
    }
}

pub fn amb_linea_campo(idioma: Idioma, line: usize, field: Option<&str>, message: &str) -> String {
    match (idioma, field) {
        (Idioma::En, Some(field)) => format!("line {line}, \"{field}\": {message}"),
        (Idioma::En, None) => format!("line {line}: {message}"),
        (Idioma::Es, Some(field)) => format!("línea {line}, «{field}»: {message}"),
        (Idioma::Es, None) => format!("línea {line}: {message}"),
    }
}

pub fn amb_falta_elegido(idioma: Idioma, id: &str) -> String {
    match idioma {
        Idioma::En => format!(
            "Theme \"{id}\" was not found or its file is damaged. Using Standard."
        ),
        Idioma::Es => format!(
            "No se encontró el ambiente «{id}» o su archivo está dañado. Se usa Estándar."
        ),
    }
}

pub fn amb_no_se_pudo_leer(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("could not be read: {error}"),
        Idioma::Es => format!("no se pudo leer: {error}"),
    }
}

pub fn amb_no_se_pudo_abrir(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("could not be opened: {error}"),
        Idioma::Es => format!("no se pudo abrir: {error}"),
    }
}

pub fn amb_no_es_utf8(idioma: Idioma, line: usize) -> String {
    match idioma {
        Idioma::En => format!("line {line}: not UTF-8 text, save it with that encoding"),
        Idioma::Es => format!("línea {line}: no es texto UTF-8, guárdalo con esa codificación"),
    }
}

pub fn amb_no_se_pudo_leer_entera(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("could not read the whole folder: {error}"),
        Idioma::Es => format!("no se pudo leer entera: {error}"),
    }
}

pub fn amb_demasiadas_entradas(idioma: Idioma, max: usize) -> String {
    match idioma {
        Idioma::En => format!("has more than {max} files: keep only themes in this folder"),
        Idioma::Es => format!("tiene más de {max} archivos: deja en ella solo los ambientes"),
    }
}

pub fn amb_tope_archivos(idioma: Idioma, total: usize, max: usize, skipped: usize) -> String {
    match idioma {
        Idioma::En => format!(
            "there are {total} files and the limit is {max}: skipped the last {skipped} alphabetically"
        ),
        Idioma::Es => format!(
            "hay {total} archivos y el tope es {max}: no se leyeron los últimos {skipped} por orden alfabético"
        ),
    }
}

pub fn amb_id_de_fabrica(idioma: Idioma, id: &str) -> String {
    match idioma {
        Idioma::En => format!(
            "field \"id\": \"{id}\" belongs to a built-in theme and cannot be replaced, choose another"
        ),
        Idioma::Es => format!(
            "campo «id»: «{id}» es de un ambiente de fábrica y no se puede reemplazar, elige otro"
        ),
    }
}

pub fn amb_id_repetido(idioma: Idioma, id: &str) -> String {
    match idioma {
        Idioma::En => format!("field \"id\": another file already uses \"{id}\", choose another"),
        Idioma::Es => format!("campo «id»: otro archivo ya usa «{id}», elige otro"),
    }
}

pub fn amb_carpeta_error(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Themes folder: {error}"),
        Idioma::Es => format!("Carpeta de ambientes: {error}"),
    }
}

pub fn amb_crear_carpeta_error(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not create themes folder: {error}"),
        Idioma::Es => format!("No se pudo crear la carpeta de ambientes: {error}"),
    }
}

pub fn amb_ya_hay_maximo(idioma: Idioma, max: usize) -> String {
    match idioma {
        Idioma::En => format!(
            "There are already {max} themes in the folder. Remove one before duplicating."
        ),
        Idioma::Es => format!(
            "Ya hay {max} ambientes en la carpeta. Quita alguno antes de duplicar."
        ),
    }
}

pub fn amb_duplicar_error(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not duplicate theme: {error}"),
        Idioma::Es => format!("No se pudo duplicar el ambiente: {error}"),
    }
}
