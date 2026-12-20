//! Offline, deterministic U7 board model. Titles, storefronts and platform counts are
//! presentation fixtures: they are never used to discover games, open a launcher or log in.
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Section {
    #[default]
    Library,
    Collections,
    Couch,
    Devices,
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
}

impl Default for State {
    fn default() -> Self {
        // Local synthetic metadata: never any credentials, SDK calls, platform IDs,
        // save paths, shell commands, user-specific artwork, installed games or accounts.
        let inputs: &[(&str, &str, &str, &str, bool, &[&str], &str, u32)] = &[
            (
                "split-horizon",
                "Split Horizon",
                "Cooperativo",
                "Steam",
                true,
                &[],
                "ayer",
                64,
            ),
            (
                "valheim",
                "Valheim",
                "Supervivencia",
                "Steam",
                true,
                &[],
                "ayer",
                142,
            ),
            (
                "deadlock",
                "Deadlock",
                "Acción",
                "Steam",
                true,
                &[],
                "hace 3 días",
                39,
            ),
            (
                "fortnite",
                "Fortnite",
                "Acción",
                "Epic",
                true,
                &[],
                "hace 5 días",
                210,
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
            ),
        ];
        let games = inputs
            .iter()
            .enumerate()
            .map(
                |(i, &(id, title, genre, deck, installed, extra_decks, last_played, hours))| Game {
                    id,
                    title,
                    genre,
                    deck,
                    installed,
                    cover: i,
                    last_played,
                    hours,
                    extra_decks,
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
}
