//! Los mods de los juegos.

use super::Idioma;

pares! {
    pub const SUBTITULO = (
        "The mods you already have in your games. Turning one off does not delete it: it counts the next time you open the game.",
        "Los mods que ya tienes en tus juegos. Apagar uno no lo borra: cuenta la próxima vez que abras el juego."
    );
    pub const BUSCAR = ("Search again", "Buscar otra vez");
    pub const LEYENDO = ("Looking in your games…", "Buscando en tus juegos…");
    pub const VACIO = (
        "None of your games has mods that TesselGG recognizes. It looks for those of BepInEx, MelonLoader, Stardew Valley, Minecraft and Unreal.",
        "Ninguno de tus juegos tiene mods que TesselGG reconozca. Busca los de BepInEx, MelonLoader, Stardew Valley, Minecraft y Unreal."
    );
}

/// Lo que hace su interruptor.
pub fn cambiar(idioma: Idioma, nombre: &str, activo: bool) -> String {
    match (idioma, activo) {
        (Idioma::En, true) => format!("Turn off {nombre}"),
        (Idioma::En, false) => format!("Turn on {nombre}"),
        (Idioma::Es, true) => format!("Apagar {nombre}"),
        (Idioma::Es, false) => format!("Encender {nombre}"),
    }
}
