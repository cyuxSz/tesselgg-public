use super::{Idioma, Par};

pares! {
    // Colores (adornos, fondos y pelaje)
    pub const COL_ROJO = ("Red", "Rojo");
    pub const COL_AZUL = ("Blue", "Azul");
    pub const COL_VERDE = ("Green", "Verde");
    pub const COL_AMARILLO = ("Yellow", "Amarillo");
    pub const COL_VIOLETA = ("Violet", "Violeta");
    pub const COL_ROSA = ("Pink", "Rosa");
    pub const COL_TINTA = ("Ink", "Tinta");
    pub const COL_CREMA = ("Cream", "Crema");
    pub const COL_BLANCO = ("White", "Blanco");
    pub const COL_NARANJA = ("Orange", "Naranja");
    pub const COL_GRIS = ("Gray", "Gris");
    pub const COL_NOCHE = ("Night", "Noche");
    pub const COL_MENTA = ("Mint", "Menta");
    pub const COL_CAFE = ("Brown", "Café");
    pub const COL_CIELO = ("Sky", "Cielo");
    pub const COL_LIMON = ("Lemon", "Limón");

    // Animales
    pub const ANIMAL_GATO = ("Cat", "Gato");
    pub const ANIMAL_PERRO = ("Dog", "Perro");
    pub const ANIMAL_CONEJO = ("Rabbit", "Conejo");
    pub const ANIMAL_OSO = ("Bear", "Oso");
    pub const ANIMAL_ZORRO = ("Fox", "Zorro");

    // Pelaje
    pub const PELAJE_CORTO = ("Short", "Corto");
    pub const PELAJE_ESPONJOSO = ("Fluffy", "Esponjoso");
    pub const PELAJE_RIZADO = ("Curly", "Rizado");
    pub const PELAJE_PECHO_CLARO = ("Light chest", "Pecho claro");

    // Orejas
    pub const OREJAS_PUNTIAGUDAS = ("Pointed", "Puntiagudas");
    pub const OREJAS_REDONDAS = ("Round", "Redondas");
    pub const OREJAS_DOBLADAS = ("Folded", "Dobladas");
    pub const OREJAS_LINCE = ("Lynx", "De lince");
    pub const OREJAS_UNA_CAIDA = ("One floppy", "Una caída");
    pub const OREJAS_COLGANTES = ("Floppy", "Colgantes");
    pub const OREJAS_LARGAS = ("Long", "Largas");
    pub const OREJAS_GRANDES = ("Big", "Grandes");

    // Pelo
    pub const PELO_SIN = ("None", "Sin pelo");
    pub const PELO_FLEQUILLO = ("Bangs", "Flequillo");
    pub const PELO_MECHON = ("Tuft", "Mechón");
    pub const PELO_CRESTA = ("Mohawk", "Cresta");
    pub const PELO_RIZOS = ("Curls", "Rizos");
    pub const PELO_MELENA = ("Mane", "Melena");

    // Manchas
    pub const MANCHAS_SIN = ("None", "Sin manchas");
    pub const MANCHAS_ANTIFAZ = ("Mask", "Antifaz");
    pub const MANCHAS_PARCHE = ("Patch", "Parche");
    pub const MANCHAS_RAYAS = ("Stripes", "Rayas");
    pub const MANCHAS_MITAD = ("Split", "Mitad");
    pub const MANCHAS_LUNARES = ("Spots", "Lunares");
    pub const MANCHAS_LUCERO = ("Blaze", "Lucero");

    // Ojos
    pub const OJOS_PUNTO = ("Dot", "Punto");
    pub const OJOS_BRILLO = ("Sparkle", "Brillo");
    pub const OJOS_FELIZ = ("Happy", "Feliz");
    pub const OJOS_DORMIDO = ("Sleepy", "Dormido");
    pub const OJOS_SERIO = ("Serious", "Serio");
    pub const OJOS_ESTRELLA = ("Star", "Estrella");
    pub const OJOS_CORAZON = ("Heart", "Corazón");
    pub const OJOS_FIERO = ("Fierce", "Fiero");
    pub const OJOS_LENTE = ("Glasses", "Lente");
    pub const OJOS_CRUZ = ("Cross", "Cruz");
    pub const OJOS_FELINO = ("Feline", "Felino");
    pub const OJOS_MAREADO = ("Dizzy", "Mareado");

    // Boca
    pub const BOCA_SENCILLA = ("Simple", "Sencilla");
    pub const BOCA_SONRISA = ("Smile", "Sonrisa");
    pub const BOCA_SORPRESA = ("Surprised", "Sorpresa");
    pub const BOCA_LENGUA = ("Tongue", "Lengua");
    pub const BOCA_COLMILLO = ("Fang", "Colmillo");
    pub const BOCA_CARCAJADA = ("Laugh", "Carcajada");
    pub const BOCA_DIENTES = ("Grin", "Dientes");

    // Mejillas
    pub const MEJILLAS_LISAS = ("Plain", "Lisas");
    pub const MEJILLAS_BIGOTES = ("Whiskers", "Bigotes");
    pub const MEJILLAS_RUBOR = ("Blush", "Rubor");
    pub const MEJILLAS_PECAS = ("Freckles", "Pecas");

    // Dibujo de fondo
    pub const FONDO_LISO = ("Solid", "Liso");
    pub const FONDO_PUNTOS = ("Dots", "Puntos");
    pub const FONDO_RAYOS = ("Rays", "Rayos");
    pub const FONDO_MOSAICO = ("Tiles", "Mosaico");
    pub const FONDO_FRANJAS = ("Stripes", "Franjas");
    pub const FONDO_SOL = ("Sun", "Sol");

    // Tesos listos (presets)
    pub const LISTO_NUBE = ("Cloud", "Nube");
    pub const LISTO_CANELA = ("Cinnamon", "Canela");
    pub const LISTO_COPO = ("Flake", "Copo");
    pub const LISTO_MIEL = ("Honey", "Miel");
    pub const LISTO_BRASA = ("Ember", "Brasa");
    pub const LISTO_LUNA = ("Luna", "Luna");

    // Adornos
    pub const ADORNO_CORONA = ("Crown", "Corona");
    pub const ADORNO_ANTENAS = ("Antennae", "Antenas");
    pub const ADORNO_AUDIFONOS = ("Headphones", "Audífonos");
    pub const ADORNO_MONO = ("Bow", "Moño");
    pub const ADORNO_GORRA = ("Cap", "Gorra");
    pub const ADORNO_FIESTA = ("Party hat", "Gorro de fiesta");
    pub const ADORNO_AUREOLA = ("Halo", "Aureola");
    pub const ADORNO_CUERNOS = ("Horns", "Cuernos");
    pub const ADORNO_LENTES = ("Glasses", "Lentes");
    pub const ADORNO_BIGOTE = ("Mustache", "Bigote");
    pub const ADORNO_PANUELO = ("Bandana", "Pañuelo");
    pub const ADORNO_ESTRELLA = ("Star", "Estrella");
    pub const ADORNO_CORAZON = ("Heart", "Corazón");
    pub const ADORNO_RAYO = ("Bolt", "Rayo");
    pub const ADORNO_FLOR = ("Flower", "Flor");
    pub const ADORNO_DADO = ("Die", "Dado");
    pub const ADORNO_PEZ = ("Fish", "Pez");
    pub const ADORNO_CURITA = ("Bandage", "Curita");

    // Errores de código de Teso
    pub const COD_VACIO = ("No code copied.", "No hay ningún código copiado.");
    pub const COD_LARGO = ("The code is too long.", "El código es demasiado largo.");
    pub const COD_CORTO = ("The code is incomplete.", "Al código le falta una parte.");
    pub const COD_CARACTER = (
        "The code contains invalid characters.",
        "El código tiene letras que no corresponden."
    );
    pub const COD_DANADO = (
        "The code is damaged: copy it again.",
        "El código está dañado: vuelve a copiarlo."
    );
    pub const COD_RANGO = (
        "The code asks for parts that do not exist.",
        "El código pide piezas que no existen."
    );

    // Editor de Tu Teso
    pub const TU_TESO = ("Your Teso", "Tu Teso");
    pub const LIMITE_ADORNOS = (
        "Already has 12 accessories: remove one to add another.",
        "Ya tiene 12 adornos: quita uno para añadir otro."
    );
    pub const TAB_PELAJE = ("Fur", "Pelaje");
    pub const TAB_PELO = ("Hair", "Pelo");
    pub const TAB_MANCHAS = ("Markings", "Manchas");
    pub const TAB_OJOS = ("Eyes", "Ojos");
    pub const TAB_BOCA = ("Mouth", "Boca");
    pub const TAB_MEJILLAS = ("Cheeks", "Mejillas");
    pub const TAB_FONDO = ("Background", "Fondo");
    pub const TAB_ANIMAL = ("Animal", "Animal");
    pub const TAB_OREJAS = ("Ears", "Orejas");
    pub const TAB_ADORNOS = ("Accessories", "Adornos");
    pub const TAB_LISTOS = ("Presets", "Listos");

    pub const PARTE_ANIMAL = ("Animal", "Animal");
    pub const PARTE_TIPO_PELAJE = ("Fur type", "Tipo de pelaje");
    pub const PARTE_COLOR_PELAJE = ("Fur color", "Color del pelaje");
    pub const PARTE_OREJAS = ("Ears", "Orejas");
    pub const PARTE_PEINADO = ("Hairstyle", "Peinado");
    pub const PARTE_COLOR_PELO = ("Hair color", "Color del pelo");
    pub const PARTE_MANCHAS = ("Markings", "Manchas");
    pub const PARTE_COLOR_MANCHAS = ("Marking color", "Color de las manchas");
    pub const PARTE_OJO_IZQ = ("Left eye", "Ojo izquierdo");
    pub const PARTE_OJO_DER = ("Right eye", "Ojo derecho");
    pub const PARTE_BOCA = ("Mouth", "Boca");
    pub const PARTE_MEJILLAS = ("Cheeks", "Mejillas");
    pub const PARTE_DIBUJO_FONDO = ("Background pattern", "Dibujo del fondo");
    pub const PARTE_COLOR_FONDO = ("Background color", "Color del fondo");

    pub const GUARDANDO = ("Saving…", "Guardando…");
    pub const CODIGO_COPIADO = ("Code copied.", "Código copiado.");
    pub const TESO_CARGADO_CODIGO = ("Teso loaded from code.", "Teso cargado del código.");
    pub const ELIGE_UNO_Y_CAMBIALO = (
        "Pick one and customize it your way",
        "Elige uno y cámbialo a tu gusto"
    );
    pub const ANADE_Y_ARRASTRA = (
        "Add one and drag it anywhere on your Teso",
        "Añade uno y arrástralo donde quieras sobre tu Teso"
    );
    pub const TAMANO = ("Size", "Tamaño");
    pub const GIRO = ("Rotate", "Giro");
    pub const VOLTEAR = ("Flip", "Voltear");
    pub const AL_FRENTE = ("Bring forward", "Al frente");
    pub const DUPLICAR = ("Duplicate", "Duplicar");
    pub const QUITAR = ("Remove", "Quitar");
    pub const AYUDA_TECLAS_ADORNOS = (
        "Keys: arrows move, + and − resize, R rotates, V flips, F brings forward, D duplicates, Del removes, and PgDn selects next.",
        "Teclas: flechas mueven, + y − cambian el tamaño, R gira, V voltea, F al frente, D duplica, Supr quita y Av Pág pasa a otro."
    );
    pub const CODIGO_PARA_COMPARTIR = ("Share code", "Código para compartir");
    pub const COPIAR = ("Copy", "Copiar");
    pub const PEGAR = ("Paste", "Pegar");
    pub const DESHACER = ("Undo", "Deshacer");
    pub const REHACER = ("Redo", "Rehacer");
    pub const AL_AZAR = ("Random", "Al azar");
    pub const RESTABLECER = ("Reset", "Restablecer");
    pub const CANCELAR = ("Cancel", "Cancelar");
    pub const GUARDAR = ("Save", "Guardar");
    pub const LOS_OCHO_ASIENTOS = ("All eight seats", "Los ocho asientos");
    pub const HOJA_DE_TESOS = ("Teso sheet", "Hoja de Tesos");
    pub const CERRAR = ("Close", "Cerrar");

    // Perfiles: pestaña y diálogos
    pub const TAB_TESO = ("Teso", "Teso");
    pub const TAB_PERFILES = ("Profiles", "Perfiles");
    pub const ESCRIBE_UN_NOMBRE = ("Enter a name.", "Escribe un nombre.");
    pub const TESO_SIN_GUARDAR = (
        "Your Teso has unsaved changes. Save or discard them in the Teso tab.",
        "Tu Teso tiene cambios sin guardar. Guárdalos o deshazlos en la pestaña Teso."
    );
    pub const MUESTRA_SIN_CARPETA = (
        "This is a demo: there is no folder to open.",
        "Es una muestra: no hay ninguna carpeta que abrir."
    );
    pub const IMPORTAR_PERFIL = ("Import profile", "Importar perfil");
    pub const ABRIENDO_PERFILES = ("Opening your profiles…", "Abriendo tus perfiles…");
    pub const SESION_SIN_PERFILES = (
        "This session does not save anything on your PC, so there are no profiles.",
        "Esta sesión no guarda nada en tu PC, así que no hay perfiles."
    );
    pub const PERFILES_NO_ABRIERON = (
        "Your profiles could not be opened",
        "Tus perfiles no se pudieron abrir"
    );
    pub const NO_SE_CAMBIO_NADA = (
        "Nothing was changed or replaced.",
        "No se cambió ni se reemplazó nada."
    );
    pub const VOLVER_A_INTENTAR = ("Try again", "Volver a intentar");
    pub const PARTIDA_RECUPERADA = ("Recovered save", "Partida recuperada");
    pub const ABRIR_CARPETA = ("Open folder", "Abrir carpeta");
    pub const YA_LA_REVISE = ("I checked it", "Ya la revisé");
    pub const COPIAS_CONSERVADAS_DESC = (
        "These are the saves from before importing or restoring. They are kept in case a game was still writing to them.",
        "Son las partidas que había antes de importar o restaurar. Se guardan por si un juego seguía escribiendo en ellas."
    );
    pub const LIMPIAR = ("Clean up", "Limpiar");
    pub const PERFIL_ACTIVO_ETIQUETA = ("Active profile", "Perfil activo");
    pub const CREAR_PERFIL = ("Create profile", "Crear perfil");
    pub const IMPORTAR = ("Import", "Importar");
    pub const RENOMBRAR = ("Rename", "Renombrar");
    pub const EN_USO = ("In use", "En uso");
    pub const USAR = ("Use", "Usar");
    pub const EXPORTAR = ("Export", "Exportar");
    pub const RESTAURAR_RESPALDO = ("Restore backup", "Restaurar respaldo");
    pub const MINIMO_UN_PERFIL = (
        "At least one profile must remain",
        "Tiene que quedar al menos un perfil"
    );
    pub const ES_TU_PERFIL_TESO = (
        "This is your profile: edit its Teso in the Teso tab.",
        "Es tu perfil: su Teso se cambia en la pestaña Teso."
    );
    pub const USALO_PRIMERO_TESO = (
        "Use it first to change its Teso.",
        "Para cambiar su Teso, úsalo primero."
    );
    pub const MANDO_PREFERIDO = ("Preferred controller", "Mando preferido");
    pub const MAPEO = ("Button map", "Mapeo");
    pub const NOTA_PERFILES_MANDO = (
        "TesselGG does not isolate saves per profile when launching a game yet: each game uses its regular saves. The preferred controller is just a note.",
        "TesselGG aún no separa las partidas por perfil al abrir un juego: cada juego usa las de siempre. El mando preferido solo queda anotado."
    );
    pub const NOMBRE_DEL_PERFIL = ("Profile name", "Nombre del perfil");
    pub const ESTE_PERFIL = ("this profile", "este perfil");
    pub const COMPROBANDO_PARTIDAS = (
        "Checking for saved games…",
        "Comprobando si tiene partidas…"
    );
    pub const SIN_PARTIDAS_GUARDADAS = ("No saved games.", "No tiene partidas guardadas.");
    pub const QUITAR_PERFIL_DESC = (
        "Its name, Teso, and button map will be removed from the list. Export it first if you want to keep them.",
        "Se quitan de la lista su nombre, su Teso y su mapeo. Si quieres conservarlos, expórtalo antes."
    );
    pub const QUITAR_PERFIL_BTN = ("Remove profile", "Quitar perfil");
    pub const ANTES_DE_IMPORTAR = ("Before importing", "Antes de importar");
    pub const ANTES_DE_IMPORTAR_DESC = (
        "Close the game that uses this profile. If it stays open it might save during import, stopping the import.",
        "Cierra el juego que usa ese perfil. Si sigue abierto podría guardar mientras se importa, y la importación se detendría."
    );
    pub const ANTES_DE_IMPORTAR_CONFLICTO = (
        "If the profile already exists, we will ask before changing anything.",
        "Si el perfil ya existe, antes de cambiar nada te preguntaremos."
    );
    pub const YA_LO_CERRE = ("I closed it: choose file", "Ya lo cerré: elegir archivo");
    pub const MUESTRA_NO_IMPORTA = (
        "This is a demo: nothing will be imported.",
        "Es una muestra: no se importa nada."
    );
    pub const FUERA_DE_LA_LISTA = ("Not in the list", "Fuera de la lista");
    pub const SIN_MAPEO_GUARDADO = ("No saved mapping", "Sin mapeo guardado");
    pub const LO_DE_ESTA_PC = ("what is on this PC", "lo de esta PC");
    pub const PERFIL_YA_EN_PC = (
        "That profile is already on this PC",
        "Ese perfil ya está en esta PC"
    );
    pub const EN_ESTA_PC = ("On this PC", "En esta PC");
    pub const EN_EL_ARCHIVO = ("In the file", "En el archivo");
    pub const CONFLICTO_EXPLICACION = (
        "\"Replace\" applies the file version and backs up the saves on this PC first. Anything missing from the file is kept. \"Add as new\" keeps both.",
        "«Reemplazar» pone la versión del archivo y antes guarda un respaldo de las partidas de esta PC. Lo que el archivo no traiga se conserva. «Agregar como nuevo» deja las dos."
    );
    pub const CONFLICTO_CERRAR_JUEGO = (
        "The game using this profile must be closed.",
        "El juego que usa este perfil tiene que estar cerrado."
    );
    pub const AGREGAR_COMO_NUEVO = ("Add as new", "Agregar como nuevo");
    pub const BUSCANDO_RESPALDOS = ("Looking for backups…", "Buscando respaldos…");
    pub const SIN_RESPALDOS = (
        "No backups yet. TesselGG creates one whenever you replace or restore a profile's saves.",
        "Todavía no hay respaldos. TesselGG hace uno cada vez que reemplazas o restauras las partidas de un perfil."
    );
    pub const ELIGE_MOMENTO_VOLVER = (
        "Choose which point to restore. Most recent is first.",
        "Elige a qué momento quieres volver. El más reciente va primero."
    );
    pub const VOLVER = ("Back", "Volver");
    pub const RESTAURAR_CERRAR_JUEGO = (
        "Close the game using this profile first.",
        "Cierra antes el juego que usa este perfil."
    );
    pub const RESTAURAR = ("Restore", "Restaurar");
    pub const BORRAR_COPIAS_DESC = (
        "They will be permanently deleted. Dated backups and current saves are not touched. Close all games first.",
        "Se borran para siempre. Los respaldos con fecha y las partidas actuales no se tocan. Cierra antes todos los juegos."
    );
    pub const BORRAR_COPIAS_BTN = ("Delete copies", "Borrar copias");

    // perfiles/disco.rs y perfiles/estado.rs
    pub const PERFIL_YA_NO_EXISTE = ("That profile no longer exists", "Ese perfil ya no existe");
    pub const TESO_ANTERIOR_GUARDADO = (
        "This version did not understand the previous Teso: it was kept inside the profile.",
        "Esta versión no entendía el Teso anterior: quedó guardado dentro del perfil."
    );
    pub const MI_PERFIL = ("My profile", "Mi perfil");
    pub const NO_PASAR_TESO_MAPEO = (
        "Could not move your Teso and button map to the profile",
        "No se pudieron pasar tu Teso y tu mapeo al perfil"
    );
    pub const PERFILES_YA_ABIERTOS = (
        "Profiles were already opened",
        "Los perfiles ya se abrieron"
    );
    pub const NO_IMPORTA_PIERDE_TESO = (
        "Not imported: the Teso on this PC's profile is from a newer version of TesselGG and replacing it would erase it. You can add the bundle as new",
        "No se importó: el Teso del perfil de esta PC es de una versión más nueva de TesselGG y reemplazarlo lo borraría. Puedes agregar el paquete como nuevo"
    );
    pub const NO_SE_IMPORTO = ("Import failed", "No se importó");
    pub const REVISADA_OK = (
        "Done. The save stays in its folder.",
        "Listo. La partida sigue en su carpeta."
    );
    pub const FALTA_NOMBRE_ARCHIVO = ("Missing file name", "Falta el nombre del archivo");
    pub const CARPETA_ELEGIDA_NO_EXISTE = (
        "Selected folder not found",
        "No se encuentra la carpeta elegida"
    );
    pub const CARPETA_NO_PERFILES = (
        "Choose a folder outside the profiles folder",
        "Elige una carpeta que no sea la de los perfiles"
    );
    pub const FECHA_DESCONOCIDA = ("Unknown date", "Fecha desconocida");
    pub const MUESTRA_SIN_GUARDAR = (
        "This is a demo: no files are opened or saved here.",
        "Es una muestra: aquí no se guarda ni se abre ningún archivo."
    );
    pub const PERFILES_AUN_ABRIENDO = (
        "Your profiles are still opening. Try again in a moment.",
        "Tus perfiles aún se están abriendo. Inténtalo en un momento."
    );
    pub const PERFILES_NO_ABRIERON_PESTANA = (
        "Your profiles could not be opened. Check the Profiles tab.",
        "Tus perfiles no se pudieron abrir. Mira la pestaña Perfiles."
    );
    pub const GUARDADO_PERFILES_DETENIDO = (
        "Profile saving stopped. Restart TesselGG.",
        "El guardado de perfiles se detuvo. Reinicia TesselGG."
    );
    pub const EXPORTANDO = ("Exporting…", "Exportando…");
    pub const IMPORTANDO = ("Importing…", "Importando…");
    pub const RESTAURANDO = ("Restoring…", "Restaurando…");
    pub const LIMPIANDO = ("Cleaning up…", "Limpiando…");
    pub const IMPORTACION_CANCELADA = (
        "Import cancelled. Nothing was changed.",
        "Importación cancelada. No se cambió nada."
    );
    pub const AVISO_PARTIDA_RECUPERADA = (
        "There is a recovered save from an interrupted import. Check Your Teso › Profiles.",
        "Hay una partida recuperada de una importación que no terminó. Mírala en Tu Teso › Perfiles."
    );
    pub const PERFILES_AUN_GUARDANDO = (
        "Your profiles are still being saved",
        "Aún se están guardando tus perfiles"
    );
    pub const NOMBRE_PERFIL_DEFECTO_ARCHIVO = ("profile", "perfil");
    pub const PERFIL_MUESTRA_CARPETA = ("sample", "muestra");
}

/// Traduce un valor de mando preferido conocido para mostrarlo; guarda la clave original.
pub fn etiqueta_mando_preferido(idioma: Idioma, valor: &str) -> &str {
    match valor {
        "Teclado y ratón" => super::mandos::DISP_TECLADO_RATON.get(idioma),
        "Genérico" => super::mandos::MANDO_GENERICO.get(idioma),
        otro => otro,
    }
}

pub fn cod_prefijo_invalido(idioma: Idioma, prefijo: &str) -> String {
    match idioma {
        Idioma::En => format!("That is not a Teso: the code starts with \"{prefijo}\"."),
        Idioma::Es => format!("Eso no es un Teso: el código empieza con «{prefijo}»."),
    }
}

pub fn cod_version_desconocida(idioma: Idioma, version: u8) -> String {
    match idioma {
        Idioma::En => format!("This version of TesselGG does not know that code (v{version})."),
        Idioma::Es => format!("Esta versión de TesselGG no conoce ese código (v{version})."),
    }
}

pub fn teso_no_se_guardo(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not save: {error}. Your Teso is still here."),
        Idioma::Es => format!("No se guardó: {error}. Tu Teso sigue aquí."),
    }
}

pub fn en_tu_teso(idioma: Idioma, count: usize, max: usize) -> String {
    match idioma {
        Idioma::En => format!("On your Teso ({count} of {max})"),
        Idioma::Es => format!("En tu Teso ({count} de {max})"),
    }
}

pub fn animales_a_px(idioma: Idioma, size: u32) -> String {
    match idioma {
        Idioma::En => format!("Animals at {size} px"),
        Idioma::Es => format!("Animales a {size} px"),
    }
}

pub fn archivos_de_partida(idioma: Idioma, n: usize) -> String {
    match idioma {
        Idioma::En => {
            if n == 1 {
                "1 save file".to_owned()
            } else {
                format!("{n} save files")
            }
        }
        Idioma::Es => {
            if n == 1 {
                "1 archivo de partida".to_owned()
            } else {
                format!("{n} archivos de partida")
            }
        }
    }
}

pub fn conteo_respaldos(idioma: Idioma, n: usize) -> String {
    match idioma {
        Idioma::En => {
            if n == 1 {
                "1 backup".to_owned()
            } else {
                format!("{n} backups")
            }
        }
        Idioma::Es => {
            if n == 1 {
                "1 respaldo".to_owned()
            } else {
                format!("{n} respaldos")
            }
        }
    }
}

pub fn copias_conservadas(idioma: Idioma, n: usize) -> String {
    match idioma {
        Idioma::En => {
            if n == 1 {
                "1 kept copy".to_owned()
            } else {
                format!("{n} kept copies")
            }
        }
        Idioma::Es => {
            if n == 1 {
                "1 copia conservada".to_owned()
            } else {
                format!("{n} copias conservadas")
            }
        }
    }
}

pub fn copias_borradas(idioma: Idioma, n: usize) -> String {
    match idioma {
        Idioma::En => {
            if n == 1 {
                "1 copy deleted.".to_owned()
            } else {
                format!("{n} copies deleted.")
            }
        }
        Idioma::Es => {
            if n == 1 {
                "1 copia borrada.".to_owned()
            } else {
                format!("{n} copias borradas.")
            }
        }
    }
}

pub fn no_se_borra_nada_carpeta(idioma: Idioma, folder: &str) -> String {
    match idioma {
        Idioma::En => format!("Nothing is deleted: its folder stays at {folder}."),
        Idioma::Es => format!("No se borra nada: su carpeta queda en {folder}."),
    }
}

pub fn tiene_partidas_y_respaldos(
    idioma: Idioma,
    saves: usize,
    backups: usize,
    folder: &str,
) -> String {
    let p = archivos_de_partida(idioma, saves);
    let r = conteo_respaldos(idioma, backups);
    let queda = no_se_borra_nada_carpeta(idioma, folder);
    match idioma {
        Idioma::En => format!("Has {p} and {r}. {queda}"),
        Idioma::Es => format!("Tiene {p} y {r}. {queda}"),
    }
}

pub fn no_comprobar_partidas(idioma: Idioma, error: &str, folder: &str) -> String {
    let queda = no_se_borra_nada_carpeta(idioma, folder);
    match idioma {
        Idioma::En => format!("Could not check for saved games: {error}. {queda}"),
        Idioma::Es => format!("No se pudo comprobar si tiene partidas: {error}. {queda}"),
    }
}

pub fn no_se_encuentra_ruta(idioma: Idioma, path: &str) -> String {
    match idioma {
        Idioma::En => format!("Not found: {path}"),
        Idioma::Es => format!("No se encuentra {path}"),
    }
}

pub fn partida_recuperada_desc(idioma: Idioma, path: &str) -> String {
    match idioma {
        Idioma::En => format!(
            "An import did not finish and the previous profile was restored. The game saved in the meantime, and that save is at {path}. Copy whatever you need."
        ),
        Idioma::Es => format!(
            "Una importación no terminó y volvió el perfil anterior. El juego guardó mientras tanto, y esa partida está en {path}. Copia lo que necesites."
        ),
    }
}

pub fn perfil_activo_y_asiento(idioma: Idioma, seat: usize) -> String {
    match idioma {
        Idioma::En => format!("Active profile · P{seat}"),
        Idioma::Es => format!("Perfil activo · P{seat}"),
    }
}

pub fn perfil_en_p(idioma: Idioma, seat: usize) -> String {
    match idioma {
        Idioma::En => format!("On P{seat}"),
        Idioma::Es => format!("En P{seat}"),
    }
}

pub fn mapeo_se_cambia_en_mandos(idioma: Idioma, summary: &str) -> String {
    match idioma {
        Idioma::En => format!("{summary}. Change it in Controllers, on the seat using it."),
        Idioma::Es => format!("{summary}. Se cambia en Mandos, en el asiento que lo use."),
    }
}

pub fn quitar_a_perfil(idioma: Idioma, name: &str) -> String {
    match idioma {
        Idioma::En => format!("Remove {name}?"),
        Idioma::Es => format!("¿Quitar a {name}?"),
    }
}

pub fn no_contar_partidas(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Could not count its saves: {error}"),
        Idioma::Es => format!("No se pudieron contar sus partidas: {error}"),
    }
}

pub fn reemplazar_perfil(idioma: Idioma, name: &str) -> String {
    match idioma {
        Idioma::En => format!("Replace {name}"),
        Idioma::Es => format!("Reemplazar {name}"),
    }
}

pub fn respaldos_de(idioma: Idioma, name: &str) -> String {
    match idioma {
        Idioma::En => format!("{name}'s backups"),
        Idioma::Es => format!("Respaldos de {name}"),
    }
}

pub fn volver_al_respaldo_del(idioma: Idioma, date: &str) -> String {
    match idioma {
        Idioma::En => format!("Restore backup from {date}?"),
        Idioma::Es => format!("¿Volver al respaldo del {date}?"),
    }
}

pub fn restaurar_respaldo_desc(idioma: Idioma, name: &str) -> String {
    match idioma {
        Idioma::En => format!(
            "{name}'s saves will return to how they were on that day. Current ones are saved in a new backup first, so you can undo it. Name, Teso, and button map will not change."
        ),
        Idioma::Es => format!(
            "Las partidas de {name} quedarán como estaban ese día. Las de ahora se guardan antes en un respaldo nuevo, así que podrás deshacerlo. Su nombre, su Teso y su mapeo no cambian."
        ),
    }
}

pub fn borrar_n_copias(idioma: Idioma, n: usize) -> String {
    let cuantas = copias_conservadas(idioma, n);
    match idioma {
        Idioma::En => format!("Delete {cuantas}?"),
        Idioma::Es => format!("¿Borrar {cuantas}?"),
    }
}

pub fn perfil_exportado(idioma: Idioma, nickname: &str, saves: usize, dest: &str) -> String {
    let p = archivos_de_partida(idioma, saves);
    match idioma {
        Idioma::En => format!("{nickname} was exported with {p} to {dest}"),
        Idioma::Es => format!("{nickname} se exportó con {p} en {dest}"),
    }
}

pub fn respaldo_restaurado(idioma: Idioma, saves: usize) -> String {
    let p = archivos_de_partida(idioma, saves);
    match idioma {
        Idioma::En => {
            format!("Backup restored with {p}. Previous saves were kept in a new backup.")
        }
        Idioma::Es => {
            format!("Respaldo restaurado con {p}. Lo que había antes quedó en un respaldo nuevo.")
        }
    }
}

pub fn paso_de_p_a_p1(idioma: Idioma, seat: usize) -> String {
    match idioma {
        Idioma::En => format!("Moved from P{seat} to P1."),
        Idioma::Es => format!("Pasó de P{seat} a P1."),
    }
}

pub fn jugador_n(idioma: Idioma, n: usize) -> String {
    match idioma {
        Idioma::En => format!("Player {n}"),
        Idioma::Es => format!("Jugador {n}"),
    }
}

pub fn perfiles_no_se_pudieron_abrir_aviso(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!(
            "Could not open your profiles: {error}. Using settings without a profile in the meantime. You can retry in Your Teso › Profiles."
        ),
        Idioma::Es => format!(
            "No se pudieron abrir tus perfiles: {error}. Mientras tanto se usan los ajustes sin perfil. Puedes reintentar en Tu Teso › Perfiles."
        ),
    }
}

pub fn perfiles_prefijo_error(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("Profiles: {error}"),
        Idioma::Es => format!("Perfiles: {error}"),
    }
}

pub fn perfil_se_importo(idioma: Idioma, nickname: &str) -> String {
    match idioma {
        Idioma::En => format!("{nickname} was imported."),
        Idioma::Es => format!("{nickname} se importó."),
    }
}

pub fn cambio_perfil_no_guardado(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::En => format!("A profile change was not saved: {error}"),
        Idioma::Es => format!("No se guardó un cambio de tus perfiles: {error}"),
    }
}

pub fn perfil_muestra_portatil(idioma: Idioma, name: &str) -> String {
    match idioma {
        Idioma::En => format!("{name} (laptop)"),
        Idioma::Es => format!("{name} (portátil)"),
    }
}

pub fn mapeo_resumen(idioma: Idioma, changes: usize) -> String {
    match idioma {
        Idioma::En => match changes {
            0 => "Default mapping".to_owned(),
            1 => "Custom mapping · 1 change".to_owned(),
            n => format!("Custom mapping · {n} changes"),
        },
        Idioma::Es => match changes {
            0 => "Mapeo predeterminado".to_owned(),
            1 => "Mapeo propio · 1 cambio".to_owned(),
            n => format!("Mapeo propio · {n} cambios"),
        },
    }
}

pub const PALETA_ADORNOS: [Par; 8] = [
    COL_ROJO,
    COL_AZUL,
    COL_VERDE,
    COL_AMARILLO,
    COL_VIOLETA,
    COL_ROSA,
    COL_TINTA,
    COL_CREMA,
];

pub const PALETA_PELAJE: [Par; 10] = [
    COL_BLANCO,
    COL_CREMA,
    COL_NARANJA,
    COL_GRIS,
    COL_NOCHE,
    COL_ROSA,
    COL_MENTA,
    COL_CAFE,
    COL_CIELO,
    COL_LIMON,
];

pub const NOMBRES_ANIMALES: [Par; 5] = [
    ANIMAL_GATO,
    ANIMAL_PERRO,
    ANIMAL_CONEJO,
    ANIMAL_OSO,
    ANIMAL_ZORRO,
];

pub const NOMBRES_PELAJE: [Par; 4] = [
    PELAJE_CORTO,
    PELAJE_ESPONJOSO,
    PELAJE_RIZADO,
    PELAJE_PECHO_CLARO,
];

pub const NOMBRES_OREJAS: [Par; 8] = [
    OREJAS_PUNTIAGUDAS,
    OREJAS_REDONDAS,
    OREJAS_DOBLADAS,
    OREJAS_LINCE,
    OREJAS_UNA_CAIDA,
    OREJAS_COLGANTES,
    OREJAS_LARGAS,
    OREJAS_GRANDES,
];

pub const NOMBRES_PELO: [Par; 6] = [
    PELO_SIN,
    PELO_FLEQUILLO,
    PELO_MECHON,
    PELO_CRESTA,
    PELO_RIZOS,
    PELO_MELENA,
];

pub const NOMBRES_MANCHAS: [Par; 7] = [
    MANCHAS_SIN,
    MANCHAS_ANTIFAZ,
    MANCHAS_PARCHE,
    MANCHAS_RAYAS,
    MANCHAS_MITAD,
    MANCHAS_LUNARES,
    MANCHAS_LUCERO,
];

pub const NOMBRES_OJOS: [Par; 12] = [
    OJOS_PUNTO,
    OJOS_BRILLO,
    OJOS_FELIZ,
    OJOS_DORMIDO,
    OJOS_SERIO,
    OJOS_ESTRELLA,
    OJOS_CORAZON,
    OJOS_FIERO,
    OJOS_LENTE,
    OJOS_CRUZ,
    OJOS_FELINO,
    OJOS_MAREADO,
];

pub const NOMBRES_BOCA: [Par; 7] = [
    BOCA_SENCILLA,
    BOCA_SONRISA,
    BOCA_SORPRESA,
    BOCA_LENGUA,
    BOCA_COLMILLO,
    BOCA_CARCAJADA,
    BOCA_DIENTES,
];

pub const NOMBRES_MEJILLAS: [Par; 4] = [
    MEJILLAS_LISAS,
    MEJILLAS_BIGOTES,
    MEJILLAS_RUBOR,
    MEJILLAS_PECAS,
];

pub const NOMBRES_FONDO: [Par; 6] = [
    FONDO_LISO,
    FONDO_PUNTOS,
    FONDO_RAYOS,
    FONDO_MOSAICO,
    FONDO_FRANJAS,
    FONDO_SOL,
];

pub const NOMBRES_LISTOS: [Par; 6] = [
    LISTO_NUBE,
    LISTO_CANELA,
    LISTO_COPO,
    LISTO_MIEL,
    LISTO_BRASA,
    LISTO_LUNA,
];

pub const NOMBRES_ADORNOS: [Par; 18] = [
    ADORNO_CORONA,
    ADORNO_ANTENAS,
    ADORNO_AUDIFONOS,
    ADORNO_MONO,
    ADORNO_GORRA,
    ADORNO_FIESTA,
    ADORNO_AUREOLA,
    ADORNO_CUERNOS,
    ADORNO_LENTES,
    ADORNO_BIGOTE,
    ADORNO_PANUELO,
    ADORNO_ESTRELLA,
    ADORNO_CORAZON,
    ADORNO_RAYO,
    ADORNO_FLOR,
    ADORNO_DADO,
    ADORNO_PEZ,
    ADORNO_CURITA,
];
