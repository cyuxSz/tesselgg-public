//! Offline, deterministic U7 board model. Titles, storefronts and platform counts are
//! presentation fixtures: they are never used to discover games, open a launcher or log in.
#[path = "catalog_bridge.rs"]
pub mod catalog_bridge;

use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Section {
    #[default]
    Library,
    Collections,
    Couch,
    Devices,
    Handlers,
    Mods,
    Friends,
    Doctor,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    pub id: &'static str,
    pub title: &'static str,
    pub genre: &'static str,
    /// The primary storefront in this example, not proof of a license.
    pub deck: &'static str,
    pub installed: bool,
    /// Ordinal of the original procedural demo cover.
    pub cover: usize,
    pub last_played: &'static str,
    pub hours: u32,
    extra_decks: &'static [&'static str],
    pub max_players: u8,
    pub stores: &'static [&'static str],
    pub default_launch: &'static str,
}

impl Game {
    /// A single title can be offered by two collections; total games are counted by ID.
    pub fn in_collection(&self, name: &str) -> bool {
        name.eq_ignore_ascii_case("Todos")
            || self.deck.eq_ignore_ascii_case(name)
            || self
                .extra_decks
                .iter()
                .any(|s| s.eq_ignore_ascii_case(name))
    }
    /// Alternate storefront rows in the U7 fixture are not installed.
    pub fn installed_in(&self, collection: Option<&str>) -> bool {
        self.installed
            && collection.is_none_or(|s| {
                s.eq_ignore_ascii_case("Todos") || self.deck.eq_ignore_ascii_case(s)
            })
    }

    pub fn max_players_label(&self) -> String {
        if self.max_players <= 1 {
            "1P".to_owned()
        } else {
            format!("1–{}P", self.max_players)
        }
    }

    pub fn supports_offline(&self) -> bool {
        matches!(
            self.id,
            "split-horizon"
                | "valheim"
                | "minecraft-lan"
                | "deep-rock"
                | "cyberpunk"
                | "overcooked"
                | "witcher-3"
                | "circuit-drift"
        )
    }

    pub fn has_handler(&self, handlers: &[Handler]) -> bool {
        handlers.iter().any(|h| h.games.contains(&self.id))
    }

    pub fn has_mods(&self, mods: &[ModEntry]) -> bool {
        mods.iter().any(|m| m.game_id == self.id)
    }

    pub fn compat_spec(&self, collection: Option<&str>) -> catalog_bridge::GameCompatSpec {
        catalog_bridge::GameCompatSpec::from_fixture(
            self.id,
            self.title,
            self.installed_in(collection),
            self.max_players,
        )
    }

    pub fn compat_report(
        &self,
        seats: &catalog_bridge::ActiveSeats,
        collection: Option<&str>,
    ) -> catalog_bridge::CompatReport {
        catalog_bridge::evaluate_compatibility(&self.compat_spec(collection), seats)
    }

    /// Evaluates compatibility readiness following `ui-proto/catalog.js` and `catalog_bridge`.
    pub fn readiness(&self, count: u8, pads: u8, collection: Option<&str>) -> &'static str {
        let spec = self.compat_spec(collection);
        let seats = catalog_bridge::ActiveSeats::new(
            count,
            pads,
            u8::from(spec.supports_kbm && count > 0),
            0,
            0,
        );
        catalog_bridge::evaluate_compatibility(&spec, &seats)
            .status
            .filter_key()
    }
}

#[derive(Clone, Debug)]
pub struct Handler {
    pub name: &'static str,
    pub version: &'static str,
    pub kind: &'static str,
    pub players: u8,
    pub status: super::routes::HandlerStatus,
    pub description: &'static str,
    pub games: &'static [&'static str],
}

#[derive(Clone, Debug)]
pub struct ModEntry {
    pub game_id: &'static str,
    pub name: &'static str,
    pub author: &'static str,
    pub version: &'static str,
    pub size_mb: u32,
    pub enabled: bool,
    pub description: &'static str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FriendStatus {
    Playing,
    Online,
    Offline,
}

impl FriendStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Playing => "Jugando",
            Self::Online => "En línea",
            Self::Offline => "Desconectada",
        }
    }

    #[allow(dead_code)]
    pub fn color(self) -> eframe::egui::Color32 {
        match self {
            Self::Playing => eframe::egui::Color32::from_rgb(75, 183, 121),
            Self::Online => eframe::egui::Color32::from_rgb(82, 151, 221),
            Self::Offline => eframe::egui::Color32::from_rgb(155, 170, 191),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Friend {
    pub initials: &'static str,
    pub name: &'static str,
    pub status: FriendStatus,
    pub activity: &'static str,
    pub invited: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DoctorSeverity {
    Error,
    Warn,
    Ok,
}

impl DoctorSeverity {
    pub fn label(self) -> &'static str {
        match self {
            Self::Error => "Crítico",
            Self::Warn => "Atención",
            Self::Ok => "Correcto",
        }
    }

    #[allow(dead_code)]
    pub fn color(self) -> eframe::egui::Color32 {
        match self {
            Self::Error => eframe::egui::Color32::from_rgb(220, 91, 83),
            Self::Warn => eframe::egui::Color32::from_rgb(225, 171, 71),
            Self::Ok => eframe::egui::Color32::from_rgb(75, 183, 121),
        }
    }
}

#[derive(Clone, Debug)]
pub struct DoctorFinding {
    pub title: &'static str,
    pub description: &'static str,
    pub severity: DoctorSeverity,
    pub resolved: bool,
}

#[derive(Debug, Clone)]
pub struct State {
    pub games: Vec<Game>,
    pub selected: usize,
    pub section: Section,
    pub collection: Option<&'static str>,
    pub query: String,
    pub connected: bool,
    pub device_linked: bool,
    pub seats: u8,
    pub notice: String,
    pub installed_only: bool,
    pub handlers: Vec<Handler>,
    pub mods: Vec<ModEntry>,
    pub friends: Vec<Friend>,
    pub doctor_findings: Vec<DoctorFinding>,
    pub catalog: catalog_bridge::CatalogBridge,
    pub active_seats: catalog_bridge::ActiveSeats,
}

impl Default for State {
    fn default() -> Self {
        // Local synthetic metadata: never any credentials, SDK calls, platform IDs,
        // save paths, shell commands, user-specific artwork, installed games or accounts.
        let inputs: &[(
            &str,
            &str,
            &str,
            &str,
            bool,
            &[&str],
            &str,
            u32,
            u8,
            &[&str],
            &str,
        )] = &[
            (
                "split-horizon",
                "Split Horizon",
                "Cooperativo",
                "Steam",
                true,
                &[],
                "hace 4 días",
                64,
                4,
                &["Steam"],
                "split-screen",
            ),
            (
                "valheim",
                "Valheim",
                "Supervivencia",
                "Steam",
                true,
                &[],
                "hace 4 días",
                142,
                8,
                &["Steam"],
                "multi-instance",
            ),
            (
                "deadlock",
                "Deadlock",
                "Acción",
                "Steam",
                true,
                &[],
                "hace 6 días",
                39,
                6,
                &["Steam"],
                "coop-stream",
            ),
            (
                "fortnite",
                "Fortnite",
                "Acción",
                "Epic",
                true,
                &[],
                "hace 1 sem.",
                210,
                4,
                &["Epic"],
                "split-screen",
            ),
            (
                "minecraft-lan",
                "Minecraft LAN",
                "Construcción",
                "Local",
                true,
                &[],
                "hace 1 sem.",
                175,
                8,
                &["Local"],
                "multi-instance",
            ),
            (
                "deep-rock",
                "Deep Rock Galactic",
                "Cooperativo",
                "Steam",
                true,
                &["Local"],
                "5 dic. 2026",
                118,
                4,
                &["Steam", "Local"],
                "multi-instance",
            ),
            (
                "cyberpunk",
                "Cyberpunk 2077",
                "Rol",
                "GOG",
                true,
                &["Steam"],
                "28 nov. 2026",
                96,
                1,
                &["GOG", "Steam"],
                "single",
            ),
            (
                "overcooked",
                "Overcooked! 2",
                "Cooperativo",
                "Epic",
                true,
                &["Steam"],
                "20 nov. 2026",
                34,
                4,
                &["Epic", "Steam"],
                "split-screen",
            ),
            (
                "diablo-iv",
                "Diablo IV",
                "Rol",
                "Battle.net",
                true,
                &[],
                "12 nov. 2026",
                87,
                4,
                &["Battle.net"],
                "coop-stream",
            ),
            (
                "starcraft-ii",
                "StarCraft II",
                "Estrategia",
                "Battle.net",
                false,
                &[],
                "30 oct. 2026",
                53,
                8,
                &["Battle.net"],
                "multi-instance",
            ),
            (
                "witcher-3",
                "The Witcher 3",
                "Rol",
                "GOG",
                false,
                &["Steam"],
                "18 oct. 2026",
                124,
                1,
                &["GOG", "Steam"],
                "single",
            ),
            (
                "circuit-drift",
                "Circuit Drift Local",
                "Carreras",
                "Local",
                true,
                &[],
                "29 sep. 2026",
                19,
                6,
                &["Local"],
                "split-screen",
            ),
        ];
        let games = inputs
            .iter()
            .enumerate()
            .map(
                |(
                    i,
                    &(
                        id,
                        title,
                        genre,
                        deck,
                        installed,
                        extra_decks,
                        last_played,
                        hours,
                        max_players,
                        stores,
                        default_launch,
                    ),
                )| Game {
                    id,
                    title,
                    genre,
                    deck,
                    installed,
                    cover: i,
                    last_played,
                    hours,
                    extra_decks,
                    max_players,
                    stores,
                    default_launch,
                },
            )
            .collect();
        Self {
            games,
            selected: 0,
            section: Section::Library,
            collection: None,
            query: String::new(),
            connected: false,
            device_linked: false,
            seats: 3,
            notice: String::new(),
            installed_only: false,
            catalog: catalog_bridge::CatalogBridge::default(),
            active_seats: catalog_bridge::ActiveSeats::default_for_count(3),
            handlers: vec![
                Handler {
                    name: "Nucleus Co-Op",
                    version: "2.4.1",
                    kind: "Multi-instancia",
                    players: 8,
                    status: super::routes::HandlerStatus::Ready,
                    description: "Traduce el multijugador local del juego a instancias aisladas con mandos virtuales.",
                    games: &["valheim", "minecraft-lan", "deep-rock", "starcraft-ii"],
                },
                Handler {
                    name: "HIDMaestro",
                    version: "1.0.7",
                    kind: "Driver UMDF2",
                    players: 8,
                    status: super::routes::HandlerStatus::Ready,
                    description: "Crea hasta 8 mandos virtuales con perfiles por asiento.",
                    games: &["valheim", "minecraft-lan", "deadlock", "starcraft-ii"],
                },
                Handler {
                    name: "ViGEmBus",
                    version: "1.22.0",
                    kind: "Bus de mandos",
                    players: 4,
                    status: super::routes::HandlerStatus::Warn,
                    description: "Bus heredado de Xbox 360 para juegos que no aceptan HID genérico.",
                    games: &["fortnite", "overcooked", "circuit-drift"],
                },
                Handler {
                    name: "VIIPER",
                    version: "0.9.3",
                    kind: "Puente móvil",
                    players: 4,
                    status: super::routes::HandlerStatus::Ready,
                    description: "Convierte un móvil en mando o pantalla de invitado.",
                    games: &["split-horizon", "fortnite", "overcooked", "diablo-iv"],
                },
                Handler {
                    name: "ProtoInput",
                    version: "1.4.0",
                    kind: "Inyección de entrada",
                    players: 2,
                    status: super::routes::HandlerStatus::Idle,
                    description: "Inyecta teclado y ratón en segundo plano para pantalla dividida.",
                    games: &["split-horizon", "deadlock"],
                },
            ],

            mods: vec![
                ModEntry {
                    game_id: "valheim",
                    name: "Valheim Plus",
                    author: "Grantapher",
                    version: "0.9.13",
                    size_mb: 38,
                    enabled: true,
                    description: "Ajustes de cámara, inventario y red.",
                },
                ModEntry {
                    game_id: "valheim",
                    name: "BepInEx + Harmony",
                    author: "BepInEx Team",
                    version: "5.4.22",
                    size_mb: 12,
                    enabled: true,
                    description: "Cargador base para mods de Valheim.",
                },
                ModEntry {
                    game_id: "minecraft-lan",
                    name: "BambooDL",
                    author: "Community",
                    version: "2.1.0",
                    size_mb: 24,
                    enabled: true,
                    description: "Carga mods de cliente compatibles con sesiones LAN.",
                },
                ModEntry {
                    game_id: "deep-rock",
                    name: "Valve Netsync Fix",
                    author: "GSG Modders",
                    version: "1.3.4",
                    size_mb: 6,
                    enabled: false,
                    description: "Corrige la sincronización de plataformas.",
                },
                ModEntry {
                    game_id: "cyberpunk",
                    name: "Neon LUT Pack",
                    author: "VegaCL",
                    version: "3.0.1",
                    size_mb: 340,
                    enabled: false,
                    description: "Corrección de color estilo cine para modo solitario.",
                },
                ModEntry {
                    game_id: "deep-rock",
                    name: "Co-op Handler Tweak",
                    author: "Tessel Community",
                    version: "0.3.0",
                    size_mb: 3,
                    enabled: true,
                    description: "Reduce la latencia de entrada del asiento P4.",
                },
            ],

            friends: vec![
                Friend {
                    initials: "ML",
                    name: "Mateo Lara",
                    status: FriendStatus::Playing,
                    activity: "Deep Rock Galactic (2/4 en sala)",
                    invited: false,
                },
                Friend {
                    initials: "SV",
                    name: "Sofía Vega",
                    status: FriendStatus::Online,
                    activity: "Disponible para cooperativo",
                    invited: false,
                },
                Friend {
                    initials: "DR",
                    name: "Diego Ríos",
                    status: FriendStatus::Online,
                    activity: "En Biblioteca — Windows 11",
                    invited: false,
                },
                Friend {
                    initials: "CM",
                    name: "Camila Méndez",
                    status: FriendStatus::Offline,
                    activity: "Última vez hace 3 h",
                    invited: false,
                },
            ],

            doctor_findings: vec![
                DoctorFinding {
                    title: "Regla de Firewall de Windows incompleta",
                    description: "El puerto UDP 41820 necesita permiso en redes privadas para descubrimiento LAN.",
                    severity: DoctorSeverity::Warn,
                    resolved: false,
                },
                DoctorFinding {
                    title: "Controlador de mandos virtuales sin inicializar",
                    description: "Los asientos P2 a P8 requieren activar HIDMaestro/ViGEmBus.",
                    severity: DoctorSeverity::Error,
                    resolved: false,
                },
                DoctorFinding {
                    title: "Conflicto de superposición en pantalla dividida",
                    description: "Una superposición de terceros puede bloquear el foco del ratón.",
                    severity: DoctorSeverity::Warn,
                    resolved: false,
                },
                DoctorFinding {
                    title: "Bóveda local y firmas SHA-256",
                    description: "Integridad verificada en todos los perfiles locales.",
                    severity: DoctorSeverity::Ok,
                    resolved: true,
                },
            ],
        }
    }
}

impl State {
    pub fn visible_indices(&self) -> Vec<usize> {
        let query = self.query.trim().to_lowercase();
        self.games
            .iter()
            .enumerate()
            .filter_map(|(idx, g)| {
                let allowed = self.collection.is_none_or(|s| g.in_collection(s))
                    && (!self.installed_only || g.installed_in(self.collection));
                let matched = query.is_empty()
                    || [g.title, g.genre, g.deck]
                        .iter()
                        .any(|s| s.to_lowercase().contains(&query));
                (allowed && matched).then_some(idx)
            })
            .collect()
    }

    pub fn effective_active_seats(&self) -> catalog_bridge::ActiveSeats {
        self.active_seats.resized(self.seats)
    }

    #[allow(dead_code)]
    pub fn add_synthetic_acf(
        &mut self,
        manifest: catalog_bridge::ParsedAcfManifest,
    ) -> Result<&catalog_bridge::CatalogGame, catalog_bridge::AcfError> {
        let added = self.catalog.add_from_parsed_acf(manifest)?;
        self.notice = format!(
            "Añadido manifiesto sintético: {} (AppID {}, {})",
            added.title,
            added.app_id.as_deref().unwrap_or("—"),
            added.install_state.label()
        );
        Ok(added)
    }

    pub fn check_invariants(&self) -> Result<(), String> {
        if self.games.is_empty() || self.selected >= self.games.len() {
            return Err("Selección fuera del catálogo de muestra".into());
        }
        if !(1..=8).contains(&self.seats) {
            return Err("Número de puestos fuera de 1–8".into());
        }
        let ids: HashSet<_> = self.games.iter().map(|g| g.id).collect();
        if ids.len() != self.games.len() {
            return Err("Hay IDs repetidos".into());
        }
        self.catalog.check_invariants()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_run_is_offline_and_has_unique_games() {
        let s = State::default();
        s.check_invariants().unwrap();
        assert_eq!(s.games.len(), 12);
        assert_eq!(s.games[s.selected].title, "Split Horizon");
        assert_eq!(
            s.games.iter().map(|g| g.hours).collect::<Vec<_>>(),
            [64, 142, 39, 210, 175, 118, 96, 34, 87, 53, 124, 19]
        );
        assert!(!s.connected && !s.device_linked && !s.installed_only);
    }
    #[test]
    fn totals_match_the_u7_cartridges_without_double_counting_owners() {
        let mut s = State::default();
        for (collection, count) in [
            ("Todos", 12),
            ("Steam", 7),
            ("GOG", 2),
            ("Epic", 2),
            ("Battle.net", 2),
            ("Local", 3),
        ] {
            s.collection = Some(collection);
            assert_eq!(s.visible_indices().len(), count, "{collection}");
        }
        s.collection = Some("Desconocida");
        assert!(s.visible_indices().is_empty());
    }
    #[test]
    fn alternate_store_membership_does_not_imply_it_is_installed() {
        let mut s = State::default();
        s.query = "  CYBERPUNK ".into();
        s.collection = Some("Steam");
        assert_eq!(s.visible_indices(), [6]);
        s.installed_only = true;
        assert!(s.visible_indices().is_empty());
        s.collection = Some("GOG");
        assert_eq!(s.visible_indices(), [6]);
        s.query.clear();
        s.collection = None;
        assert_eq!(s.visible_indices().len(), 10);
    }
    #[test]
    fn model_search_filters_and_never_spawns_external_work() {
        let mut s = State::default();
        s.query = "local".into();
        assert_eq!(s.visible_indices(), [4, 11]);
        s.query = "ninguna coincidencia".into();
        assert!(s.visible_indices().is_empty());
        assert!(!s.connected && !s.device_linked);
    }

    #[test]
    fn extended_game_fields_are_consistent() {
        let s = State::default();
        assert_eq!(s.games[0].max_players, 4);
        assert_eq!(s.games[0].default_launch, "split-screen");
        assert_eq!(s.games[5].stores, &["Steam", "Local"]);
        assert_eq!(s.games[6].max_players_label(), "1P");
        assert_eq!(s.games[1].max_players_label(), "1–8P");
        assert!(s.games[0].supports_offline());
        assert!(!s.games[2].supports_offline());

        s.check_invariants().unwrap();
    }

    #[test]
    fn catalog_bridge_compatibility_and_synthetic_acf_integrate_with_state() {
        let mut s = State::default();
        let active = s.effective_active_seats();
        assert_eq!(active.seat_count, 3);
        let rep = s.games[0].compat_report(&active, s.collection);
        assert_eq!(
            Some(rep),
            s.catalog.evaluate_for(s.games[0].id, &active)
        );

        let added = s
            .add_synthetic_acf(catalog_bridge::ParsedAcfManifest::new(
                "730",
                "Counter-Strike 2",
                Some(4),
            ))
            .unwrap();
        assert_eq!(
            added.install_state.label(),
            "Instalado (según manifiesto)"
        );
        s.check_invariants().unwrap();
    }
}
