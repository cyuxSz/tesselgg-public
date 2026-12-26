use super::{Idioma, Par};

pares! {
    // Avisos y pistas de state/mandos.rs
    pub const PISTA_VINCULAR = ("Press to link your device", "Toca para vincular el dispositivo");
    pub const PISTA_RECONECTAR = ("Reconnect the controller", "Reconecta el mando");
    pub const PISTA_CONFIRMAR = ("Same controller? Press a button", "¿Es el mismo mando? Pulsa un botón");
    pub const ASIENTOS_LLENOS = (
        "All eight seats are full. Unlink a device to add this controller.",
        "Los ocho asientos están ocupados. Desvincula un dispositivo para sumar este mando."
    );
    pub const MANDOS_NO_DISPONIBLES = (
        "Reading controllers is not available on this system yet.",
        "Leer mandos aún no está disponible en este sistema."
    );
    pub const NOTA_JUEGOS_XBOX = (
        "TesselGG detects your controller, but games that only accept Xbox controllers may need Steam Input.",
        "TesselGG reconoce tu mando, pero un juego que solo acepta mandos de Xbox puede necesitar Steam Input."
    );
    pub const AVISO_SOLO_XBOX = (
        "Full controller support could not start. Only Xbox-style controllers work for now.",
        "No arrancó la lectura completa de mandos. Por ahora solo funcionan los de tipo Xbox."
    );
    pub const AVISO_GEMELOS = (
        "A controller matching a missing one was connected and it is unclear if it is the same. Press a button on it: if a player is waiting for theirs, TesselGG asks before giving it a seat.",
        "Se conectó un mando igual a otro que falta y no se puede saber si es el mismo. Pulsa un botón en él: si un jugador espera el suyo, TesselGG pregunta antes de darle asiento."
    );
    pub const AVISO_DEMASIADOS = (
        "Eight controllers are already connected. Unplug one to use the new one.",
        "Ya hay ocho mandos conectados. Para usar el nuevo, desconecta uno."
    );
    pub const ASIENTO_OCUPADO = (
        "That seat already has a device.",
        "Ese asiento ya tiene un dispositivo."
    );

    // Tipos de dispositivo
    pub const DISP_TECLADO_RATON = ("Keyboard & mouse", "Teclado y ratón");
    pub const DISP_XBOX = ("Xbox controller", "Mando tipo Xbox");
    pub const DISP_PLAYSTATION = ("PlayStation controller", "Mando PlayStation");
    pub const DISP_NINTENDO = ("Nintendo controller", "Mando Nintendo");
    pub const DISP_JOYCON_PAR = ("Joy-Con pair", "Par de Joy-Con");
    pub const DISP_JOYCON_IZQ = ("Left Joy-Con", "Joy-Con izquierdo");
    pub const DISP_JOYCON_DER = ("Right Joy-Con", "Joy-Con derecho");
    pub const DISP_PORTATIL = ("Handheld", "Consola portátil");
    pub const DISP_TELEFONO = ("Phone", "Teléfono");
    pub const DISP_GENERICO = ("Generic controller", "Mando genérico");

    // Nombres cortos de Mando (Teso)
    pub const MANDO_TECLADO = ("Keyboard", "Teclado");
    pub const MANDO_GENERICO = ("Generic", "Genérico");
    pub const MANDO_TELEFONO = ("Phone", "Teléfono");

    // Vibración
    pub const VIBRAR_VINCULA = (
        "Link a controller to test rumble.",
        "Vincula un mando para probar la vibración."
    );
    pub const VIBRAR_TECLADO = (
        "Keyboard & mouse cannot rumble.",
        "El teclado y el ratón no vibran."
    );
    pub const VIBRAR_DESCONECTADO = (
        "The controller is disconnected. Reconnect it to test.",
        "El mando está desconectado. Reconéctalo para probarlo."
    );
    pub const VIBRAR_MUESTRA = (
        "This is a demo controller: it cannot rumble.",
        "Es un mando de muestra: no puede vibrar."
    );
    pub const VIBRAR_LISTO_BT = (
        "Rumbles briefly and stops on its own. If connected via Bluetooth, turn it off and back on after testing: until then, some games may not detect it properly.",
        "Vibra un momento y se detiene sola. Si lo usas por Bluetooth, apágalo y préndelo después de probar: hasta entonces, algunos juegos pueden no reconocerlo bien."
    );
    pub const VIBRAR_LISTO = (
        "Rumbles briefly and stops on its own.",
        "Vibra un momento y se detiene sola."
    );
    pub const VIBRAR_EN_CURSO = ("Rumbling…", "Vibrando…");
    pub const VIBRAR_HECHO = (
        "Done: the controller rumbled and stopped.",
        "Listo: el mando recibió la vibración y ya se detuvo."
    );
    pub const VIBRAR_NO_CONECTADO = (
        "Could not test: the controller is not connected.",
        "No se pudo: el mando no está conectado."
    );
    pub const VIBRAR_NO_SOPORTADO = (
        "This controller does not support rumble.",
        "Este mando no tiene vibración."
    );
    pub const VIBRAR_RECHAZADO = (
        "Could not test: this controller rejected rumble.",
        "No se pudo: este mando no aceptó la vibración."
    );

    // Perfil de mapeo
    pub const PERFIL_PREDETERMINADO = ("Default profile", "Perfil predeterminado");

    // Acciones de remapeo (para mostrar; la clave guardada en disco se conserva)
    pub const ACCION_CONFIRMAR = ("Confirm", "Confirmar");
    pub const ACCION_CANCELAR = ("Cancel", "Cancelar");
    pub const ACCION_1 = ("Action 1", "Acción 1");
    pub const ACCION_2 = ("Action 2", "Acción 2");
    pub const ACCION_MENU = ("Menu", "Menú");
    pub const ACCION_DISPARO = ("Fire", "Disparo");
    pub const ACCION_PAUSA = ("Pause", "Pausa");
    pub const ACCION_APUNTAR = ("Aim", "Apuntar");
    pub const ACCION_MOVIMIENTO = ("Move", "Movimiento");
    pub const ACCION_CAMARA = ("Camera", "Cámara");
    pub const ACCION_IZQUIERDA = ("Left", "Izquierda");
    pub const ACCION_DERECHA = ("Right", "Derecha");
    pub const ACCION_AVANZAR = ("Forward", "Avanzar");
    pub const ACCION_RETROCEDER = ("Back", "Retroceder");
    pub const ACCION_CORRER = ("Sprint", "Correr");
    pub const ACCION_SALTAR = ("Jump", "Saltar");
    pub const ACCION_INTERACTUAR = ("Interact", "Interactuar");
    pub const ACCION_DESPLAZAR = ("Scroll", "Desplazar");

    // Títulos de botones en Controller Lab
    pub const BTN_A = ("A button · Confirm", "Botón A · Confirmar");
    pub const BTN_B = ("B button · Cancel", "Botón B · Cancelar");
    pub const BTN_X = ("X button · Action 1", "Botón X · Acción 1");
    pub const BTN_Y = ("Y button · Action 2", "Botón Y · Acción 2");
    pub const BTN_LS = ("Left stick · Move", "Stick izquierdo · Movimiento");
    pub const BTN_RS = ("Right stick · Camera", "Stick derecho · Cámara");
    pub const BTN_DPAD_UP = ("D-Pad up · Menu", "Cruceta arriba · Menú");
    pub const BTN_DPAD_DOWN = ("D-Pad down · Pause", "Cruceta abajo · Pausa");
    pub const BTN_DPAD_LEFT = ("D-Pad left", "Cruceta izquierda");
    pub const BTN_DPAD_RIGHT = ("D-Pad right", "Cruceta derecha");
    pub const BTN_LT = ("Left trigger · Fire", "Gatillo izquierdo · Disparo");
    pub const BTN_LB = ("Left bumper", "Bumper izquierdo");
    pub const BTN_RB = ("Right bumper", "Bumper derecho");
    pub const BTN_RT = ("Right trigger · Fire", "Gatillo derecho · Disparo");
    pub const BTN_VIEW = ("View · Menu", "View · Menú");
    pub const BTN_MENU = ("Menu · Pause", "Menu · Pausa");
    pub const BTN_KEY_A = ("A key", "Tecla A");
    pub const BTN_SHIFT = ("Shift", "Mayúsculas");
    pub const BTN_ESC = ("Escape", "Escape");
    pub const BTN_TOUCH = ("Touchpad", "Panel táctil");
    pub const BTN_WHEEL = ("Wheel", "Rueda");
    pub const BTN_L_CLICK = ("Left click", "Clic izquierdo");
    pub const BTN_R_CLICK = ("Right click", "Clic derecho");

    // Etiquetas de diagrama y secciones de Controller Lab
    pub const LAB_INTERCAMBIAR_ABXY = ("Swap ABXY", "Intercambiar ABXY");
    pub const LAB_VOLVER_TABLERO = ("←  Back to board", "←  Volver al tablero");
    pub const LAB_TODOS_MANDOS = ("All controllers", "Todos los mandos");
    pub const LAB_CREAR = ("Create", "Crear");
    pub const LAB_OPC = ("Opt.", "Opc.");
    pub const LAB_MENU = ("Menu", "Menú");
    pub const LAB_ESPACIO = ("Space", "Espacio");
    pub const LAB_GRP_MOVIMIENTO = ("MOVEMENT", "MOVIMIENTO");
    pub const LAB_GRP_ACCIONES = ("ACTIONS", "ACCIONES");
    pub const LAB_GRP_SISTEMA = ("SYSTEM", "SISTEMA");
    pub const LAB_GRP_RATON = ("MOUSE", "RATÓN");
    pub const LAB_GRP_STICK_IZQ = ("LEFT STICK", "STICK IZQUIERDO");
    pub const LAB_GRP_CRUCETA = ("D-PAD", "CRUCETA");
    pub const LAB_GRP_STICK_DER = ("RIGHT STICK", "STICK DERECHO");
    pub const LAB_GRP_TACTIL = ("TOUCHPAD", "PANEL TÁCTIL");
    pub const LAB_GRP_FRONTALES = ("FACE BUTTONS", "BOTONES FRONTALES");
    pub const LAB_CONFIRMA_MISMO_MANDO = (
        "Confirm first that it is the same controller.",
        "Confirma antes que es el mismo mando."
    );
    pub const LAB_INSPECTOR_REMAPEO = ("Inspector & remapping", "Inspector y remapeo");
    pub const LAB_ACCIONES_RAPIDAS = ("QUICK ACTIONS", "ACCIONES RÁPIDAS");
    pub const LAB_RESTABLECER = ("Reset to default", "Restablecer predeterminado");
    pub const LAB_PROBAR_VIBRACION = ("Test rumble", "Probar vibración");

    // Portada de Mandos (controller_lab/cover.rs)
    pub const COVER_LISTO = ("Ready", "Listo");
    pub const COVER_ES_MISMO = ("Same one", "Es el mismo");
    pub const COVER_ES_OTRO = ("Different one", "Es otro");
    pub const COVER_DESVINCULAR = ("Unlink", "Desvincular");
    pub const COVER_USAR_TECLADO = ("Use keyboard & mouse", "Usar teclado y ratón");
    pub const COVER_PERFIL = ("Profile", "Perfil");
    pub const COVER_SIN_PERFIL_MAPEO = ("No profile · Map", "Sin perfil · Mapeo");
    pub const COVER_TITULO = ("Controllers", "Mandos");
    pub const COVER_SUBTITULO = (
        "Press any button on a controller to seat it. Open a card to test it and remap controls.",
        "Pulsa cualquier botón de un mando para sentarlo. Abre una tarjeta para probarlo y cambiar su mapeo."
    );
}

/// Traduce una clave de acción conocida al idioma activo; si es personalizada la deja igual.
pub fn etiqueta_accion(idioma: Idioma, clave: &str) -> &str {
    const TABLA: &[(&str, Par)] = &[
        ("Confirmar", ACCION_CONFIRMAR),
        ("Cancelar", ACCION_CANCELAR),
        ("Acción 1", ACCION_1),
        ("Acción 2", ACCION_2),
        ("Menú", ACCION_MENU),
        ("Disparo", ACCION_DISPARO),
        ("Pausa", ACCION_PAUSA),
        ("Apuntar", ACCION_APUNTAR),
        ("Movimiento", ACCION_MOVIMIENTO),
        ("Cámara", ACCION_CAMARA),
        ("Izquierda", ACCION_IZQUIERDA),
        ("Derecha", ACCION_DERECHA),
        ("Avanzar", ACCION_AVANZAR),
        ("Retroceder", ACCION_RETROCEDER),
        ("Correr", ACCION_CORRER),
        ("Saltar", ACCION_SALTAR),
        ("Interactuar", ACCION_INTERACTUAR),
        ("Desplazar", ACCION_DESPLAZAR),
    ];
    TABLA
        .iter()
        .find(|(k, _)| *k == clave)
        .map_or(clave, |(_, par)| par.get(idioma))
}

pub fn pregunta_mismo_mando(idioma: Idioma, seat: usize, same: &str, other: &str) -> String {
    match idioma {
        Idioma::En => format!(
            "Is this controller for P{seat}? It looks like the same one, though another identical one would look the same. Press {same} if it is, or {other} to seat it separately."
        ),
        Idioma::Es => format!(
            "¿Este mando es el de P{seat}? Parece el mismo, pero otro igual se vería así. Pulsa {same} si lo es, o {other} para sentarlo aparte."
        ),
    }
}

pub fn teclado_en_uso(idioma: Idioma, seat: usize) -> String {
    match idioma {
        Idioma::En => format!("Keyboard & mouse are already used by P{seat}. Unlink them there first."),
        Idioma::Es => format!("El teclado y el ratón ya los usa P{seat}. Desvincúlalos ahí primero."),
    }
}

pub fn resumen_perfil_propio(idioma: Idioma, changes: usize) -> String {
    match idioma {
        Idioma::En => match changes {
            0 => PERFIL_PREDETERMINADO.en.to_owned(),
            1 => "Custom profile · 1 change".to_owned(),
            n => format!("Custom profile · {n} changes"),
        },
        Idioma::Es => match changes {
            0 => PERFIL_PREDETERMINADO.es.to_owned(),
            1 => "Perfil propio · 1 cambio".to_owned(),
            n => format!("Perfil propio · {n} cambios"),
        },
    }
}

pub fn resumen_sin_perfil(idioma: Idioma, changes: usize) -> String {
    match idioma {
        Idioma::En => match changes {
            0 => "No profile · Default mapping".to_owned(),
            1 => "No profile · Custom mapping · 1 change".to_owned(),
            n => format!("No profile · Custom mapping · {n} changes"),
        },
        Idioma::Es => match changes {
            0 => "Sin perfil · Mapeo predeterminado".to_owned(),
            1 => "Sin perfil · Mapeo propio · 1 cambio".to_owned(),
            n => format!("Sin perfil · Mapeo propio · {n} cambios"),
        },
    }
}

pub fn boton_generico(idioma: Idioma, label: &str) -> String {
    match idioma {
        Idioma::En => format!("Button {label}"),
        Idioma::Es => format!("Botón {label}"),
    }
}

pub fn lab_titulo(idioma: Idioma, seat: usize) -> String {
    match idioma {
        Idioma::En => format!("Controller Lab · P{seat}"),
        Idioma::Es => format!("Controller Lab · P{seat}"),
    }
}

pub fn lab_ayuda_sofa(
    idioma: Idioma,
    single_joycon: bool,
    choose: &str,
    back: &str,
) -> String {
    match (idioma, single_joycon) {
        (Idioma::En, true) => format!(
            "Select a control on the diagram or list to remap it. This Joy-Con is used horizontally. In couch mode, {choose} selects and {back} goes back."
        ),
        (Idioma::En, false) => format!(
            "Select a control on the diagram or list to remap it. In couch mode, {choose} selects and {back} goes back."
        ),
        (Idioma::Es, true) => format!(
            "Selecciona un control en el diagrama o en la lista para cambiar su asignación. Este Joy-Con se usa en horizontal. En el modo sofá, {choose} elige y {back} vuelve."
        ),
        (Idioma::Es, false) => format!(
            "Selecciona un control en el diagrama o en la lista para cambiar su asignación. En el modo sofá, {choose} elige y {back} vuelve."
        ),
    }
}

pub fn lab_ayuda_simple(idioma: Idioma) -> &'static str {
    match idioma {
        Idioma::En => "Select a control on the diagram or list to remap it.",
        Idioma::Es => "Selecciona un control en el diagrama o en la lista para cambiar su asignación.",
    }
}

pub fn usar_mando_n(idioma: Idioma, pad: usize) -> String {
    match idioma {
        Idioma::En => format!("Use controller {pad}"),
        Idioma::Es => format!("Usar mando {pad}"),
    }
}
