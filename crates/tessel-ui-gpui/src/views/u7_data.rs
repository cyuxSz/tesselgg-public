#![forbid(unsafe_code)]

use std::sync::LazyLock;

use crate::teso::{Adorno, Teso};

#[derive(Clone, Debug)]
pub struct Game {
    pub id: &'static str,
    pub title: &'static str,
    pub store: &'static str,
    pub store_label: &'static str,
    pub store_color: u32,
    pub installed: bool,
    pub hours: u32,
    pub max_players: u8,
    pub max_players_label: &'static str,
    pub default_players: u8,
    pub default_launch: &'static str,
    pub palette: [u32; 3],
    pub motif: &'static str,
    pub last_played_order: u8,
}

#[derive(Clone, Debug)]
pub struct Handler {
    pub id: &'static str,
    pub name: &'static str,
    pub version: &'static str,
    pub kind: &'static str,
    pub players: u8,
    pub status: &'static str,
    pub status_label: &'static str,
    pub description: &'static str,
    pub games: &'static [&'static str],
}

#[derive(Clone, Debug)]
pub struct ModEntry {
    pub id: &'static str,
    pub game_id: &'static str,
    pub name: &'static str,
    pub author: &'static str,
    pub version: &'static str,
    pub size_mb: u16,
    pub enabled: bool,
    pub description: &'static str,
}

#[derive(Clone, Debug)]
pub struct Friend {
    pub id: &'static str,
    pub name: &'static str,
    pub teso: Teso,
    pub status: &'static str,
    pub status_label: &'static str,
    pub activity: &'static str,
}

#[derive(Clone, Debug)]
pub struct DoctorFinding {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub severity: &'static str,
    pub severity_label: &'static str,
    pub resolved: bool,
}

pub const GAMES: &[Game] = &[
    Game { id: "split-fiction", title: "Split Horizon", store: "steam", store_label: "Steam", store_color: 0x2A6EA6, installed: true, hours: 64, max_players: 4, max_players_label: "1–4P", default_players: 4, default_launch: "split-screen", palette: [0x18293A, 0xD85A2A, 0xF4C95D], motif: "horizon", last_played_order: 1 },
    Game { id: "valheim", title: "Valheim", store: "steam", store_label: "Steam", store_color: 0x2A6EA6, installed: true, hours: 142, max_players: 8, max_players_label: "1–8P", default_players: 6, default_launch: "multi-instance", palette: [0x1B2D24, 0x3D9970, 0xD9B15F], motif: "peaks", last_played_order: 2 },
    Game { id: "deadlock", title: "Deadlock", store: "steam", store_label: "Steam", store_color: 0x2A6EA6, installed: true, hours: 39, max_players: 6, max_players_label: "1–6P", default_players: 2, default_launch: "coop-stream", palette: [0x152B27, 0x3E8E7E, 0xE3D5A4], motif: "sigil", last_played_order: 3 },
    Game { id: "fortnite", title: "Fortnite", store: "epic", store_label: "Epic", store_color: 0x9E7622, installed: true, hours: 210, max_players: 4, max_players_label: "1–4P", default_players: 4, default_launch: "split-screen", palette: [0x172742, 0x2E86DE, 0xF0932B], motif: "arena", last_played_order: 4 },
    Game { id: "minecraft-local", title: "Minecraft LAN", store: "local", store_label: "Local", store_color: 0x5C6F82, installed: true, hours: 175, max_players: 8, max_players_label: "1–8P", default_players: 8, default_launch: "multi-instance", palette: [0x1B2B1E, 0x57A64A, 0x9A7B4F], motif: "blocks", last_played_order: 6 },
    Game { id: "deep-rock", title: "Deep Rock Galactic", store: "steam", store_label: "Steam", store_color: 0x2A6EA6, installed: true, hours: 118, max_players: 4, max_players_label: "1–4P", default_players: 4, default_launch: "multi-instance", palette: [0x251F1B, 0xE08A2B, 0x5CA4A9], motif: "crystal", last_played_order: 7 },
    Game { id: "cyberpunk-2077", title: "Cyberpunk 2077", store: "gog", store_label: "GOG", store_color: 0x26865A, installed: true, hours: 96, max_players: 1, max_players_label: "1P", default_players: 1, default_launch: "single", palette: [0x262316, 0xE5C636, 0x2FA8CC], motif: "grid", last_played_order: 8 },
    Game { id: "overcooked-2", title: "Overcooked! 2", store: "epic", store_label: "Epic", store_color: 0x9E7622, installed: true, hours: 34, max_players: 4, max_players_label: "1–4P", default_players: 4, default_launch: "split-screen", palette: [0x2F1E1A, 0xD85A2A, 0x3EB489], motif: "rings", last_played_order: 9 },
    Game { id: "diablo-4", title: "Diablo IV", store: "battlenet", store_label: "Battle.net", store_color: 0x1F7BA3, installed: true, hours: 87, max_players: 4, max_players_label: "1–4P", default_players: 2, default_launch: "coop-stream", palette: [0x261518, 0xC93B3B, 0xC2955B], motif: "blades", last_played_order: 10 },
    Game { id: "starcraft-2", title: "StarCraft II", store: "battlenet", store_label: "Battle.net", store_color: 0x1F7BA3, installed: false, hours: 53, max_players: 8, max_players_label: "1–8P", default_players: 4, default_launch: "multi-instance", palette: [0x162230, 0x3FA7D6, 0xA7C6DA], motif: "orbit", last_played_order: 11 },
    Game { id: "witcher-3", title: "The Witcher 3", store: "gog", store_label: "GOG", store_color: 0x26865A, installed: false, hours: 124, max_players: 1, max_players_label: "1P", default_players: 1, default_launch: "single", palette: [0x212328, 0xC84B31, 0xD6C7B2], motif: "blades", last_played_order: 12 },
    Game { id: "street-racer", title: "Circuit Drift Local", store: "local", store_label: "Local", store_color: 0x5C6F82, installed: true, hours: 19, max_players: 6, max_players_label: "1–6P", default_players: 4, default_launch: "split-screen", palette: [0x1E222B, 0xD85A2A, 0x62B6CB], motif: "arena", last_played_order: 13 },
    Game { id: "portal-2", title: "Portal 2", store: "steam", store_label: "Steam", store_color: 0x2A6EA6, installed: false, hours: 28, max_players: 2, max_players_label: "1–2P", default_players: 2, default_launch: "split-screen", palette: [0x162230, 0x3FA7D6, 0xE08A2B], motif: "orbit", last_played_order: 5 },
    Game { id: "hades-2", title: "Hades II", store: "steam", store_label: "Steam", store_color: 0x2A6EA6, installed: false, hours: 14, max_players: 1, max_players_label: "1P", default_players: 1, default_launch: "single", palette: [0x152B27, 0x3E8E7E, 0xE3D5A4], motif: "blades", last_played_order: 14 },
];

pub const HANDLERS: &[Handler] = &[
    Handler { id: "nucleus", name: "Nucleus Co-Op", version: "2.4.1", kind: "Multi-instancia", players: 8, status: "ready", status_label: "Listo", description: "Traduce el multijugador local del juego a instancias aisladas con mandos virtuales.", games: &["valheim", "minecraft-local", "deep-rock", "starcraft-2"] },
    Handler { id: "hidmaestro", name: "HIDMaestro", version: "1.0.7", kind: "Driver UMDF2", players: 8, status: "ready", status_label: "Listo", description: "Crea hasta 8 mandos virtuales con perfiles por asiento y nombre propio en el juego.", games: &["valheim", "minecraft-local", "deadlock", "starcraft-2"] },
    Handler { id: "viigem", name: "ViGEmBus", version: "1.22.0", kind: "Bus de mandos", players: 4, status: "warn", status_label: "Revisar", description: "Bus heredado de Xbox 360. Necesario para juegos que no aceptan HID genérico.", games: &["fortnite", "overcooked-2", "street-racer"] },
    Handler { id: "viiper", name: "VIIPER", version: "0.9.3", kind: "Puente móvil", players: 4, status: "ready", status_label: "Listo", description: "Convierte un móvil en mando o pantalla de invitado sin instalar nada en el teléfono.", games: &["split-fiction", "fortnite", "overcooked-2", "diablo-4"] },
    Handler { id: "protoinput", name: "ProtoInput", version: "1.4.0", kind: "Inyección de entrada", players: 2, status: "idle", status_label: "Inactivo", description: "Inyecta teclado y ratón en segundo plano para pantalla dividida sin foco compartido.", games: &["split-fiction", "deadlock"] },
];

pub const MODS: &[ModEntry] = &[
    ModEntry { id: "valheim-plus", game_id: "valheim", name: "Valheim Plus", author: "Grantapher", version: "0.9.13", size_mb: 38, enabled: true, description: "Ajustes de cámara, inventario y red sin perder progreso al migrar la partida." },
    ModEntry { id: "bepinex", game_id: "valheim", name: "BepInEx + Harmony", author: "BepInEx Team", version: "5.4.22", size_mb: 12, enabled: true, description: "Cargador base para mods de Valheim. Necesario para el resto de la lista." },
    ModEntry { id: "bdl", game_id: "minecraft-local", name: "BambooDL", author: "Community", version: "2.1.0", size_mb: 24, enabled: true, description: "Carga mods de cliente compatibles con la sesión LAN sin tocar el servidor." },
    ModEntry { id: "valks-netics", game_id: "deep-rock", name: "Valve Netsync Fix", author: "GSG Modders", version: "1.3.4", size_mb: 6, enabled: false, description: "Corrige la sincronización de plataformas en sesiones de más de 4 jugadores." },
    ModEntry { id: "cyber-lut", game_id: "cyberpunk-2077", name: "Neon LUT Pack", author: "VegaCL", version: "3.0.1", size_mb: 340, enabled: false, description: "Corrección de color estilo cine para el modo solitario." },
    ModEntry { id: "drg-handler", game_id: "deep-rock", name: "Co-op Handler Tweak", author: "Tessel Community", version: "0.3.0", size_mb: 3, enabled: true, description: "Reduce la latencia de entrada del asiento P4 con mandos virtuales." },
];

/// El Teso va con cada amigo: cambiar el orden de la lista no se lo cambia.
pub static FRIENDS: LazyLock<[Friend; 4]> = LazyLock::new(|| {
    let teso = |partes, adorno: Option<u8>| {
        let adornos = adorno.map(|tipo| Adorno::de_tipo(tipo).expect("adorno conocido"));
        Teso::new(partes, adornos.into_iter().collect()).expect("Teso en rango")
    };
    // especie, pelaje, color, orejas, pelo, su color, manchas, su color, ojos, boca, mejillas, fondo, su color
    [
        Friend { id: "f1", name: "Mateo Lara", teso: teso([0, 0, 7, 0, 3, 4, 2, 1, 1, 1, 5, 1, 4, 1], Some(4)), status: "playing", status_label: "Jugando", activity: "Deep Rock Galactic (2/4 en sala)" },
        Friend { id: "f2", name: "Sofía Vega", teso: teso([0, 0, 1, 3, 1, 5, 5, 5, 2, 2, 1, 2, 1, 4], None), status: "online", status_label: "En línea", activity: "Disponible para cooperativo" },
        Friend { id: "f3", name: "Diego Ríos", teso: teso([0, 3, 3, 2, 2, 4, 1, 4, 8, 8, 1, 0, 3, 2], Some(2)), status: "online", status_label: "En línea", activity: "En Biblioteca — Windows 11" },
        Friend { id: "f4", name: "Camila Méndez", teso: teso([0, 3, 5, 4, 5, 7, 6, 0, 6, 6, 3, 3, 2, 3], None), status: "offline", status_label: "Desconectada", activity: "Última vez hace 3 h" },
    ]
});

pub const DOCTOR_FINDINGS: &[DoctorFinding] = &[
    DoctorFinding { id: "doc-firewall", title: "Regla de Firewall de Windows incompleta", description: "El puerto UDP 41820 necesita permiso en redes privadas para descubrimiento LAN.", severity: "warn", severity_label: "Atención", resolved: false },
    DoctorFinding { id: "doc-vigem", title: "Controlador de mandos virtuales sin inicializar", description: "Los asientos P2 a P8 requieren activar el servicio HIDMaestro/ViGEmBus.", severity: "error", severity_label: "Crítico", resolved: false },
    DoctorFinding { id: "doc-overlay", title: "Conflicto de superposición en pantalla dividida", description: "La superposición de terceros puede bloquear el foco del ratón en multi-instancia.", severity: "warn", severity_label: "Atención", resolved: false },
    DoctorFinding { id: "doc-dpapi", title: "Bóveda local y firmas SHA-256", description: "Integridad verificada en todos los perfiles locales.", severity: "ok", severity_label: "Correcto", resolved: true },
];

pub fn game_by_id(id: &str) -> Option<&'static Game> {
    GAMES.iter().find(|game| game.id == id)
}

/// Ilustración de respaldo: la propia del juego de muestra o una fija según el ID.
pub fn art_for(id: &str) -> &'static Game {
    game_by_id(id).unwrap_or_else(|| {
        let hash = id.bytes().fold(2166136261u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(16777619)
        });
        &GAMES[hash as usize % GAMES.len()]
    })
}

pub fn games_for_store(store: &str) -> Vec<&'static Game> {
    GAMES.iter().filter(|game| game.store == store).collect()
}

pub fn recent_games() -> Vec<&'static Game> {
    let mut games: Vec<_> = GAMES.iter().collect();
    games.sort_by_key(|game| game.last_played_order);
    games
}

pub fn cover_palette(game: &Game) -> [u32; 3] {
    game.palette
}

/// Los motivos se dibujan con `canvas`, `PathBuilder` o SVG en `artwork.rs`.
/// Esto evita dependencias externas y conserva portadas geométricas nítidas.
pub fn cover_motif(game: &Game) -> &'static str {
    game.motif
}

pub fn game_source_for_store(store: &str) -> crate::state::GameSource {
    match store {
        "steam" => crate::state::GameSource::Steam,
        "epic" => crate::state::GameSource::EpicGames,
        "gog" => crate::state::GameSource::GogGalaxy,
        "battlenet" => crate::state::GameSource::BattleNet,
        _ => crate::state::GameSource::LocalCustom,
    }
}

pub fn steam_app_id_for_u7(id: &str) -> Option<u32> {
    match id {
        "valheim" => Some(892970),
        "deep-rock" => Some(548430),
        "portal-2" => Some(620),
        "hades-2" => Some(1145350),
        _ => None,
    }
}

pub fn store_id_for_u7(id: &str) -> &'static str {
    match id {
        "portal-2" => "620",
        "hades-2" => "1145350",
        "valheim" => "892970",
        "deep-rock" => "548430",
        "starcraft-2" => "S2",
        "witcher-3" => "1207664643",
        "cyberpunk-2077" => "1423049311",
        "fortnite" => "Fortnite",
        "overcooked-2" => "Overcooked2",
        "diablo-4" => "Fen",
        _ => "demo",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::teso::LISTOS;

    #[test]
    fn friends_have_valid_stable_and_different_tesos() {
        // Los códigos fijan qué Teso es de quién, sin importar el orden de la lista.
        let codes = [
            ("f1", "TESO-AQAABwADBAIBAQEFAQQBAQT-3GQAAAH_QTjD"),
            ("f2", "TESO-AQAAAQMBBQUFAgIBAgEEAKhL1IQ"),
            ("f3", "TESO-AQADAwICBAEECAgBAAMCAQIA_GQAAACWaR4k"),
            ("f4", "TESO-AQADBQQFBwYABgYDAwIDALd1xlg"),
        ];
        assert_eq!(FRIENDS.len(), codes.len());
        for (id, code) in codes {
            let friend = FRIENDS.iter().find(|friend| friend.id == id).unwrap();
            assert_eq!(friend.teso.codigo(), code, "{id}");
            assert_eq!(Teso::desde_codigo(code).as_ref(), Ok(&friend.teso), "{id}");
        }
        for (i, friend) in FRIENDS.iter().enumerate() {
            assert_ne!(friend.teso, Teso::default(), "{}", friend.id);
            // Tampoco los que el usuario puede elegir ya hechos.
            assert!(LISTOS.iter().all(|(_, listo)| *listo != friend.teso), "{}", friend.id);
            assert!(FRIENDS[..i].iter().all(|other| other.teso != friend.teso), "{}", friend.id);
        }
    }
}
