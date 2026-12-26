#![forbid(unsafe_code)]
//! Minimal public desktop entry point for TesselGG.
//! Integrates profile recovery/import (#12/#13), synchronized card+seat playability (#17),
//! explicit opt-in LAN consent (#6), and read-only Steam `.acf` manifest inspection.

mod selected_manifest_dialog;
mod selected_manifest_path;

use std::num::NonZeroU8;
use std::path::{Path, PathBuf};

use eframe::egui;
use tessel_core::playability::{assess, EditionEvidence, Input, Layout, Need, Player, Readiness, Seat};
use tessel_core::profiles::{import_tesselprofile_safe, ProfileStore};
use tessel_core::scanners::GameSource;
use tessel_core::selected_steam::{SelectedManifestOutcome, SelectedSteamGame};
use tessel_net::lan_consent::LanConsentState;
use tessel_ui::cover_cache::CoverTextureCache;
use tessel_ui::deck_filters::DeckGameItem;
use tessel_ui::seat_dock::{draw_seat_dock_with_readiness, SeatTileInfo};
use tessel_ui::tactile_deck::{draw_tactile_deck_card_with_readiness, DeckCardMotionMap};
use tessel_ui::theme::ThemePreset;

const SUPPORTED_COOP_LAYOUTS: &[Layout] = &[
    Layout { keyboard_seat: Some(1), gamepads: 0 },
    Layout { keyboard_seat: Some(1), gamepads: 1 },
    Layout { keyboard_seat: None, gamepads: 2 },
];

struct SampleGame {
    item: DeckGameItem,
    installed: Option<bool>,
}

struct LauncherApp {
    profiles_dir: PathBuf,
    store: ProfileStore,
    selected_profile_idx: usize,
    profile_status: String,
    games: Vec<SampleGame>,
    selected_game_idx: usize,
    seats: [SeatTileInfo; 4],
    connected_inputs: Vec<Input>,
    lan_consent: LanConsentState,
    lan_session_id: String,
    selected_manifest: Option<SelectedSteamGame>,
    manifest_status: String,
    cover_cache: Option<CoverTextureCache>,
    card_motion: DeckCardMotionMap,
}

impl LauncherApp {
    fn new(profiles_dir: PathBuf, cover_cache: Option<CoverTextureCache>) -> Self {
        let (store, profile_status, recovery_failed) =
            match ProfileStore::load_after_import_recovery(&profiles_dir) {
                Ok(store) => (
                    store,
                    format!(
                        "Perfiles cargados con verificación de recuperación ({}).",
                        profiles_dir.display()
                    ),
                    false,
                ),
                Err(err) => (
                    ProfileStore::default(),
                    format!(
                        "Recuperación de perfiles pendiente: {err}. No se cargaron perfiles de respaldo."
                    ),
                    true,
                ),
            };

        let games = vec![
            SampleGame {
                item: DeckGameItem {
                    id: "sample-coop-1".into(),
                    title: "Arena Local Sintética".into(),
                    subtitle: "Catálogo de prueba · Sin carátulas de terceros".into(),
                    source: GameSource::LocalCustom,
                    exe_path: None,
                    steam_app_id: None,
                    cover_path: None,
                    max_players: 2,
                    total_playtime_secs: 0,
                },
                installed: Some(true),
            },
            SampleGame {
                item: DeckGameItem {
                    id: "sample-steam-unverified".into(),
                    title: "Edición Sin Confirmar".into(),
                    subtitle: "Requiere verificar instalación".into(),
                    source: GameSource::Steam,
                    exe_path: None,
                    steam_app_id: Some(770001),
                    cover_path: None,
                    max_players: 2,
                    total_playtime_secs: 0,
                },
                installed: None,
            },
        ];

        let mut seats = [
            SeatTileInfo::empty(0),
            SeatTileInfo::empty(1),
            SeatTileInfo::empty(2),
            SeatTileInfo::empty(3),
        ];
        if !recovery_failed {
            seats[0].occupied = true;
            seats[0].player_name = store
                .profiles
                .first()
                .map(|p| p.nickname.clone())
                .unwrap_or_else(|| "Host (P1)".into());
            seats[0].device_label = "Teclado + Ratón".into();
        }

        Self {
            profiles_dir,
            store,
            selected_profile_idx: 0,
            profile_status,
            games,
            selected_game_idx: 0,
            seats,
            connected_inputs: vec![Input::Keyboard, Input::Gamepad(1)],
            lan_consent: LanConsentState::new(),
            lan_session_id: "local-session-1".into(),
            selected_manifest: None,
            manifest_status: "Sin manifiesto Steam seleccionado.".into(),
            cover_cache,
            card_motion: DeckCardMotionMap::default(),
        }
    }

    fn current_readiness(&self, game: &SampleGame) -> Readiness {
        let mut eval_seats = Vec::new();
        let mut visible_seat_numbers = Vec::new();
        for (idx, tile) in self.seats.iter().enumerate() {
            if !tile.occupied {
                continue;
            }
            visible_seat_numbers.push(idx + 1);
            let player = match self.store.profiles.get(idx) {
                Some(profile) => Player::Profile(profile),
                None => Player::Guest,
            };
            let binding = if idx == 0 {
                Some(Input::Keyboard)
            } else {
                Some(Input::Gamepad(idx as u32))
            };
            eval_seats.push(Seat { player, binding });
        }

        let evidence = EditionEvidence {
            installed: game.installed,
            max_players: NonZeroU8::new(game.item.max_players),
            supported: SUPPORTED_COOP_LAYOUTS,
            unsupported: &[],
        };
        let map_seat = |row: usize| -> usize {
            visible_seat_numbers
                .get(row.saturating_sub(1))
                .copied()
                .unwrap_or(row)
        };
        match assess(&evidence, &eval_seats, Some(&self.connected_inputs)) {
            Readiness::Missing(Need::SelectPlayer { seat }) => {
                Readiness::Missing(Need::SelectPlayer { seat: map_seat(seat) })
            }
            Readiness::Missing(Need::SelectInput { seat }) => {
                Readiness::Missing(Need::SelectInput { seat: map_seat(seat) })
            }
            Readiness::Missing(Need::AssignDistinctProfile { seat }) => {
                Readiness::Missing(Need::AssignDistinctProfile { seat: map_seat(seat) })
            }
            Readiness::Missing(Need::AssignDistinctInput { seat }) => {
                Readiness::Missing(Need::AssignDistinctInput { seat: map_seat(seat) })
            }
            Readiness::Missing(Need::ReconnectInput { seat }) => {
                Readiness::Missing(Need::ReconnectInput { seat: map_seat(seat) })
            }
            Readiness::Missing(Need::ChangeLayout { alternative }) => {
                let mapped = alternative.map(|layout| Layout {
                    keyboard_seat: layout.keyboard_seat.map(map_seat),
                    gamepads: layout.gamepads,
                });
                Readiness::Missing(Need::ChangeLayout { alternative: mapped })
            }
            other => other,
        }
    }

    fn refresh_occupied_seat_labels(&mut self) {
        for (idx, tile) in self.seats.iter_mut().enumerate() {
            if tile.occupied {
                tile.player_name = self
                    .store
                    .profiles
                    .get(idx)
                    .map(|p| p.nickname.clone())
                    .unwrap_or_else(|| format!("Invitado P{}", idx + 1));
            }
        }
    }

    fn toggle_seat(&mut self, seat_idx: u8) {
        let idx = seat_idx as usize;
        if idx >= self.seats.len() {
            return;
        }
        let tile = &mut self.seats[idx];
        tile.occupied = !tile.occupied;
        if tile.occupied {
            tile.player_name = self
                .store
                .profiles
                .get(idx)
                .map(|p| p.nickname.clone())
                .unwrap_or_else(|| format!("Invitado P{}", idx + 1));
            tile.device_label = if idx == 0 {
                "Teclado + Ratón".into()
            } else {
                format!("Mando #{idx}")
            };
        } else {
            *tile = SeatTileInfo::empty(seat_idx);
        }
    }

    fn recover_profiles_for_import(&mut self) -> bool {
        match ProfileStore::load_after_import_recovery(&self.profiles_dir) {
            Ok(recovered) => {
                self.store = recovered;
                self.refresh_occupied_seat_labels();
                self.profile_status = format!(
                    "Perfiles cargados con verificación de recuperación ({}).",
                    self.profiles_dir.display()
                );
                true
            }
            Err(err) => {
                self.profile_status = format!(
                    "Recuperación de perfiles pendiente: {err}. No se puede importar todavía."
                );
                false
            }
        }
    }

    fn import_profile_from_dialog(&mut self) {
        let Some(bundle) = rfd::FileDialog::new()
            .set_title("Importar perfil TesselGG (.tesselprofile / .zip)")
            .add_filter("Paquete de perfil", &["tesselprofile", "zip"])
            .pick_file()
        else {
            return;
        };
        if !self.recover_profiles_for_import() {
            return;
        }
        let previous_selection = self.selected_profile_idx;
        match import_tesselprofile_safe(&self.profiles_dir, &bundle, &mut self.store) {
            Ok(profile) => {
                self.refresh_occupied_seat_labels();
                self.profile_status = format!("Perfil importado correctamente: {}", profile.nickname);
            }
            Err(err) => {
                self.selected_profile_idx = previous_selection.min(self.store.profiles.len().saturating_sub(1));
                let msg = err.to_string();
                if msg.to_lowercase().contains("recuperaci") {
                    self.profile_status = format!("Importación interrumpida (requiere recuperación): {msg}");
                } else {
                    self.profile_status = format!("Importación rechazada: {msg}");
                }
            }
        }
    }

    fn inspect_steam_manifest_from_dialog(&mut self) {
        match selected_manifest_dialog::pick_and_inspect() {
            SelectedManifestOutcome::Cancelled => {
                self.manifest_status = "Selección de manifiesto cancelada.".into();
            }
            SelectedManifestOutcome::Selected(game) => {
                self.manifest_status = format!(
                    "{} (AppID {}) · {}",
                    game.title,
                    game.app_id,
                    game.install_state.label()
                );
                self.selected_manifest = Some(game);
            }
            SelectedManifestOutcome::Rejected { message, .. } => {
                self.manifest_status = format!("Manifiesto rechazado: {message}");
            }
        }
    }
}

impl eframe::App for LauncherApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let palette = ThemePreset::AppleDark.palette();
        let selected_readiness = self.current_readiness(&self.games[self.selected_game_idx]);

        egui::Panel::top("tessel_top_bar").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading("TesselGG · Lanzador Público");
                ui.separator();
                let lan_active = self.lan_consent.is_discovery_allowed(&self.lan_session_id);
                let lan_label = if lan_active {
                    "LAN: Activa (Revocar)"
                } else {
                    "LAN: Apagada por defecto (Activar sesión)"
                };
                if ui.button(lan_label).clicked() {
                    if lan_active {
                        self.lan_consent.revoke();
                    } else {
                        let _ = self.lan_consent.grant_for_session(&self.lan_session_id);
                    }
                }
                if ui.button("Importar perfil ZIP").clicked() {
                    self.import_profile_from_dialog();
                }
                if ui.button("Comprobar manifiesto Steam (.acf)").clicked() {
                    self.inspect_steam_manifest_from_dialog();
                }
            });
        });

        egui::Panel::bottom("tessel_seat_dock").show(ui, |ui| {
            if let Some(clicked_seat) =
                draw_seat_dock_with_readiness(ui, palette, &self.seats, &selected_readiness)
            {
                self.toggle_seat(clicked_seat);
            }
        });

        let readiness_list: Vec<Readiness> = self
            .games
            .iter()
            .map(|g| self.current_readiness(g))
            .collect();

        egui::CentralPanel::default().show(ui, |ui| {
            ui.label(&self.profile_status);
            ui.label(&self.manifest_status);
            ui.separator();

            if let Some(cache) = self.cover_cache.as_mut() {
                ui.horizontal_wrapped(|ui| {
                    for (idx, game) in self.games.iter().enumerate() {
                        let selected = idx == self.selected_game_idx;
                        if draw_tactile_deck_card_with_readiness(
                            ui,
                            palette,
                            &game.item,
                            (selected, selected),
                            cache,
                            &mut self.card_motion,
                            Some(&readiness_list[idx]),
                        ) {
                            self.selected_game_idx = idx;
                        }
                    }
                });
            }
        });
    }
}

fn default_profiles_dir() -> PathBuf {
    std::env::temp_dir().join("tesselgg-public-sandbox-profiles")
}

fn run_cli_checks(args: &[String]) -> Option<Result<(), String>> {
    match args.get(1).map(String::as_str) {
        Some("--select-steam-manifest") => {
            Some(selected_manifest_dialog::run_standalone_dialog())
        }
        Some("--check-profiles-dir") => {
            let dir = args.get(2).map(PathBuf::from).unwrap_or_else(default_profiles_dir);
            match ProfileStore::load_after_import_recovery(&dir) {
                Ok(store) => {
                    println!("RECOVERY_OK profiles={}", store.profiles.len());
                    Some(Ok(()))
                }
                Err(e) => Some(Err(format!("RECOVERY_ERR: {e}"))),
            }
        }
        Some("--import-profile-zip") => {
            let Some(dir) = args.get(2) else {
                return Some(Err("Uso: --import-profile-zip <dir> <zip>".into()));
            };
            let Some(zip_path) = args.get(3) else {
                return Some(Err("Uso: --import-profile-zip <dir> <zip>".into()));
            };
            let dir_path = Path::new(dir);
            let mut store = match ProfileStore::load_after_import_recovery(dir_path) {
                Ok(s) => s,
                Err(e) => return Some(Err(format!("RECOVERY_ERR: {e}"))),
            };
            match import_tesselprofile_safe(dir_path, Path::new(zip_path), &mut store) {
                Ok(p) => {
                    println!("IMPORT_OK profile={}", p.id);
                    Some(Ok(()))
                }
                Err(e) => Some(Err(format!("IMPORT_REJECTED: {e}"))),
            }
        }
        _ => None,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(res) = run_cli_checks(&args) {
        if let Err(msg) = res {
            eprintln!("{msg}");
            std::process::exit(1);
        }
        return;
    }

    let profiles_dir = default_profiles_dir();
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    let handle = rt.handle().clone();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1120.0, 720.0])
            .with_min_inner_size([840.0, 560.0]),
        ..Default::default()
    };

    if let Err(err) = eframe::run_native(
        "TesselGG",
        options,
        Box::new(move |cc| {
            let cache_dir = profiles_dir.join("cover-cache");
            let cache = CoverTextureCache::new(cache_dir, 32, &handle, cc.egui_ctx.clone());
            Ok(Box::new(LauncherApp::new(profiles_dir, Some(cache))))
        }),
    ) {
        eprintln!("No se pudo iniciar la ventana de TesselGG: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_and_dock_readiness_match_and_lan_starts_disabled() {
        let dir = std::env::temp_dir().join(format!(
            "tesselgg-launcher-unit-{}",
            std::process::id()
        ));
        let mut app = LauncherApp::new(dir.clone(), None);
        assert!(!app.lan_consent.is_discovery_allowed(&app.lan_session_id));

        let card_r = app.current_readiness(&app.games[0]);
        let dock_r = app.current_readiness(&app.games[app.selected_game_idx]);
        assert_eq!(card_r, dock_r);
        assert_eq!(card_r, Readiness::Ready);

        // Activating seat 2 updates both card and dock readiness identically
        app.toggle_seat(1);
        let card_r2 = app.current_readiness(&app.games[0]);
        let dock_r2 = app.current_readiness(&app.games[app.selected_game_idx]);
        assert_eq!(card_r2, dock_r2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_refreshes_external_profile_changes() {
        let dir = std::env::temp_dir().join(format!(
            "tesselgg-launcher-refresh-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let mut app = LauncherApp::new(dir.clone(), None);
        let mut external = app.store.clone();
        external.profiles[0].nickname = "Actualizado".into();
        external.save(&dir).unwrap();

        assert!(app.recover_profiles_for_import());
        assert_eq!(app.store.profiles, external.profiles);
        assert_eq!(app.seats[0].player_name, "Actualizado");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn successful_recovery_clears_error_before_import() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "tesselgg-launcher-recovery-{}-{nanos}",
            std::process::id()
        ));

        std::fs::create_dir(&dir).unwrap();
        let mut app = LauncherApp::new(dir.clone(), None);

        let index = dir.join("profiles.toml");
        std::fs::write(&index, "[").unwrap();
        assert!(!app.recover_profiles_for_import());
        std::fs::remove_file(index).unwrap();

        assert!(app.recover_profiles_for_import());
        assert_eq!(
            app.profile_status,
            format!(
                "Perfiles cargados con verificación de recuperación ({}).",
                dir.display()
            )
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
