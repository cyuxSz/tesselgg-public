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
use tessel_core::portable_mode::{user_data_dir, StoragePaths};
use tessel_core::profile_migration::{migrate_legacy_profiles, LegacyMigration};
use tessel_core::profiles::{
    import_tesselprofile_confirmed, import_tesselprofile_safe, list_rollbacks, recovered_saves_notice, restore_rollback, ImportChoice, ProfileConflict,
    ProfileStore,
};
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

/// Importación detenida porque el perfil ya existe, a la espera de una elección.
struct PendingImport {
    bundle: PathBuf,
    conflict: ProfileConflict,
}

/// Copia primero los perfiles de la ubicación anterior. Si esa copia falla no se abre ni se
/// crea nada en la nueva, para que se pueda repetir.
/// Los avisos van aparte del resultado de cada operación para que ninguna los tape.
fn open_profiles(dir: &Path, legacy: Option<&Path>) -> anyhow::Result<(ProfileStore, Vec<String>)> {
    let mut notices = Vec::new();
    if let Some(old) = legacy {
        match migrate_legacy_profiles(old, dir)? {
            LegacyMigration::NotNeeded | LegacyMigration::AlreadyDone => {}
            LegacyMigration::Copied => notices.push(format!(
                "Se copiaron los perfiles de {}; el original se conserva.",
                old.display()
            )),
            LegacyMigration::BothHaveData => notices.push(format!(
                "Aviso: también hay perfiles en {}. No se mezclaron ni se modificaron.",
                old.display()
            )),
            LegacyMigration::Untrusted => notices.push(format!(
                "Aviso: hay perfiles de una versión anterior en {}. No se copiaron porque no se puede comprobar que solo tu cuenta los haya modificado. Siguen ahí, sin cambios.",
                old.display()
            )),
        }
    }
    let loaded = ProfileStore::open(dir)?;
    if let Some(warning) = loaded.warning {
        notices.push(format!("Aviso: {warning}"));
    }
    Ok((loaded.value, notices))
}

fn loaded_status(dir: &Path) -> String {
    format!("Perfiles cargados con verificación de recuperación ({}).", dir.display())
}

struct LauncherApp {
    profiles_dir: PathBuf,
    legacy_profiles_dir: Option<PathBuf>,
    pending_import: Option<PendingImport>,
    store: ProfileStore,
    selected_profile_idx: usize,
    profile_status: String,
    profile_notices: Vec<String>,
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
    fn new(
        profiles_dir: PathBuf,
        legacy_profiles_dir: Option<PathBuf>,
        cover_cache: Option<CoverTextureCache>,
    ) -> Self {
        let (store, profile_status, profile_notices, recovery_failed) =
            match open_profiles(&profiles_dir, legacy_profiles_dir.as_deref()) {
                Ok((store, notices)) => (store, loaded_status(&profiles_dir), notices, false),
                Err(err) => (
                    ProfileStore::default(),
                    format!(
                        "Recuperación de perfiles pendiente: {err:#}. No se cargaron perfiles de respaldo."
                    ),
                    Vec::new(),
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
            legacy_profiles_dir,
            pending_import: None,
            store,
            selected_profile_idx: 0,
            profile_status,
            profile_notices,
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
        let selected_id = self.store.profiles.get(self.selected_profile_idx).map(|p| p.id.clone());
        // Con la aplicación abierta, un índice ilegible detiene la operación sin apartarlo:
        // los perfiles en memoria siguen siendo válidos.
        let reopened = ProfileStore::load_with_recovered_saves(&self.profiles_dir).and_then(|_| {
            // Al abrir también se avisa de las partidas recuperadas.
            open_profiles(&self.profiles_dir, self.legacy_profiles_dir.as_deref())
        });
        match reopened {
            Ok((store, notices)) => {
                self.store = store;
                self.select_profile(selected_id.as_deref());
                self.refresh_occupied_seat_labels();
                self.profile_status = loaded_status(&self.profiles_dir);
                self.profile_notices = notices;
                true
            }
            Err(err) => {
                self.profile_status = format!(
                    "Recuperación de perfiles pendiente: {err:#}. No se puede continuar todavía."
                );
                false
            }
        }
    }

    fn select_profile(&mut self, id: Option<&str>) {
        self.selected_profile_idx = id
            .and_then(|id| self.store.profiles.iter().position(|p| p.id == id))
            .unwrap_or(0);
    }

    fn import_profile_from_dialog(&mut self) {
        let Some(bundle) = rfd::FileDialog::new()
            .set_title("Importar perfil TesselGG (.tesselprofile / .zip)")
            .add_filter("Paquete de perfil", &["tesselprofile", "zip"])
            .pick_file()
        else {
            return;
        };
        self.import_profile(bundle, None);
    }

    fn import_profile(&mut self, bundle: PathBuf, choice: Option<ImportChoice>) {
        // La elección solo vale para el perfil que se mostró.
        let shown = self.pending_import.take().filter(|p| p.bundle == bundle).map(|p| p.conflict);
        if !self.recover_profiles_for_import() {
            return;
        }
        let (dir, store) = (&self.profiles_dir, &mut self.store);
        let imported = match (choice, &shown) {
            (Some(choice), Some(shown)) => {
                import_tesselprofile_confirmed(dir, &bundle, store, choice, shown)
            }
            // Sin un conflicto a la vista no hay nada elegido.
            _ => import_tesselprofile_safe(dir, &bundle, store, None),
        };
        match imported {
            Ok(profile) => {
                self.select_profile(Some(&profile.id));
                self.refresh_occupied_seat_labels();
                self.profile_status = format!("Perfil importado correctamente: {}", profile.nickname);
            }
            Err(err) => {
                let msg = err.to_string();
                if let Some(conflict) = err.downcast_ref::<ProfileConflict>() {
                    self.pending_import =
                        Some(PendingImport { bundle, conflict: conflict.clone() });
                    self.profile_status = "Importación en espera de tu elección.".into();
                } else if msg.to_lowercase().contains("recuperaci") {
                    self.profile_status = format!("Importación interrumpida (requiere recuperación): {msg}");
                } else {
                    self.profile_status = format!("Importación rechazada: {msg}");
                }
            }
        }
    }

    /// Restaura el respaldo más reciente del perfil seleccionado.
    fn restore_selected_profile(&mut self) {
        let Some(id) = self.store.profiles.get(self.selected_profile_idx).map(|p| p.id.clone())
        else {
            self.profile_status = "No hay un perfil seleccionado.".into();
            return;
        };
        if !self.recover_profiles_for_import() {
            return;
        }
        let Some(nickname) =
            self.store.profiles.iter().find(|p| p.id == id).map(|p| p.nickname.clone())
        else {
            self.profile_status = "El perfil seleccionado ya no existe.".into();
            return;
        };
        let restored = list_rollbacks(&self.profiles_dir, &id).and_then(|backups| {
            let Some(name) = backups.first().and_then(|p| p.file_name()).and_then(|n| n.to_str())
            else {
                return Ok(None);
            };
            restore_rollback(&self.profiles_dir, &id, name, &self.store).map(Some)
        });
        self.profile_status = match restored {
            Ok(Some(count)) => format!(
                "Respaldo de {nickname} restaurado: {count} archivo(s) de partida. Las partidas anteriores quedaron en un respaldo nuevo."
            ),
            Ok(None) => format!("{nickname} no tiene respaldos para restaurar."),
            Err(err) => format!("No se restauró el respaldo de {nickname}: {err:#}"),
        };
    }

    fn draw_profile_controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Perfil:");
            for (idx, profile) in self.store.profiles.iter().enumerate() {
                ui.push_id(&profile.id, |ui| {
                    ui.selectable_value(&mut self.selected_profile_idx, idx, &profile.nickname);
                });
            }
            if ui.button("Restaurar último respaldo").clicked() {
                self.restore_selected_profile();
            }
        });
        let Some(pending) = &self.pending_import else {
            return;
        };
        let bundle = pending.bundle.clone();
        let local = pending.conflict.local_nickname.as_deref().unwrap_or("sin nombre");
        ui.label(format!("Ya tienes este perfil en tu PC: \"{local}\"."));
        ui.label(format!("El archivo lo trae con el nombre \"{}\".", pending.conflict.bundle_nickname));
        let replace = format!("Reemplazar \"{local}\"");
        ui.horizontal_wrapped(|ui| {
            if ui.button(replace).clicked() {
                self.import_profile(bundle, Some(ImportChoice::Replace));
            } else if ui.button("Agregar como nuevo").clicked() {
                self.import_profile(bundle, Some(ImportChoice::AddAsNew));
            } else if ui.button("Cancelar").clicked() {
                self.pending_import = None;
                self.profile_status = "Importación cancelada.".into();
            }
        });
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
            for notice in &self.profile_notices {
                ui.label(notice);
            }
            self.draw_profile_controls(ui);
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

/// Carpeta temporal que usaban las versiones anteriores.
fn legacy_profiles_dir() -> PathBuf {
    std::env::temp_dir().join("tesselgg-public-sandbox-profiles")
}

/// La misma carpeta escrita de otra forma (relativa, con `..` o por un enlace) da la misma ruta.
/// Puede no existir todavía, y no se crea.
fn resolved(path: &Path) -> PathBuf {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut result = PathBuf::new();
    for part in path.components() {
        // `..` se aplica después de seguir los enlaces, como hace el sistema.
        if part == std::path::Component::ParentDir {
            result.pop();
        } else {
            result.push(part);
            result = result.canonicalize().unwrap_or(result);
        }
    }
    result
}

fn storage_paths(args: &[String]) -> anyhow::Result<StoragePaths> {
    let exe = std::env::current_exe()?;
    let exe_dir = exe.parent().unwrap_or(Path::new("."));
    let portable = args.iter().skip(1).any(|arg| arg == "--portable");
    StoragePaths::resolve(exe_dir, portable, user_data_dir().as_deref())
}

fn run_cli_checks(args: &[String]) -> Option<Result<(), String>> {
    match args.get(1).map(String::as_str) {
        Some("--select-steam-manifest") => {
            Some(selected_manifest_dialog::run_standalone_dialog())
        }
        Some("--check-profiles-dir") => {
            let dir = match args.get(2).filter(|arg| *arg != "--portable") {
                Some(dir) => PathBuf::from(dir),
                None => match storage_paths(args) {
                    Ok(paths) => paths.profiles_dir,
                    Err(e) => return Some(Err(format!("RECOVERY_ERR: {e}"))),
                },
            };
            match ProfileStore::load_with_recovered_saves(&dir) {
                Ok((store, kept)) => {
                    if !kept.is_empty() {
                        eprintln!("Aviso: {}", recovered_saves_notice(&kept));
                    }
                    println!("RECOVERY_OK profiles={}", store.profiles.len());
                    Some(Ok(()))
                }
                Err(e) => Some(Err(format!("RECOVERY_ERR: {e}"))),
            }
        }
        Some("--import-profile-zip") => {
            const USAGE: &str =
                "Uso: --import-profile-zip <dir> <zip> [--reemplazar | --agregar-como-nuevo]";
            let (Some(dir), Some(zip_path)) = (args.get(2), args.get(3)) else {
                return Some(Err(USAGE.into()));
            };
            let choice = match args.get(4).map(String::as_str) {
                None => None,
                Some("--reemplazar") => Some(ImportChoice::Replace),
                Some("--agregar-como-nuevo") => Some(ImportChoice::AddAsNew),
                Some(_) => return Some(Err(USAGE.into())),
            };
            let dir_path = Path::new(dir);
            // En la carpeta que usa la ventana también hay que traer antes los perfiles anteriores.
            let shared = storage_paths(args)
                .is_ok_and(|paths| resolved(&paths.profiles_dir) == resolved(dir_path));
            let legacy = shared.then(legacy_profiles_dir);
            let mut store = match open_profiles(dir_path, legacy.as_deref()) {
                Ok((store, notices)) => {
                    for notice in notices {
                        eprintln!("{notice}");
                    }
                    store
                }
                Err(e) => return Some(Err(format!("RECOVERY_ERR: {e}"))),
            };
            match import_tesselprofile_safe(dir_path, Path::new(zip_path), &mut store, choice) {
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

    let paths = match storage_paths(&args) {
        Ok(paths) => paths,
        Err(err) => {
            eprintln!("No se pudo ubicar la carpeta de datos de TesselGG: {err:#}");
            std::process::exit(1);
        }
    };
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
            let cache_dir = paths.cache_dir.join("covers");
            let cache = CoverTextureCache::new(cache_dir, 32, &handle, cc.egui_ctx.clone());
            Ok(Box::new(LauncherApp::new(
                paths.profiles_dir,
                Some(legacy_profiles_dir()),
                Some(cache),
            )))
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
        let mut app = LauncherApp::new(dir.clone(), None, None);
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
    fn la_misma_carpeta_se_reconoce_aunque_se_escriba_distinto() {
        let tmp = TempDir::new("rutas");
        std::fs::create_dir(tmp.0.join("TesselGG")).unwrap();
        // Los perfiles todavía no existen: tampoco se crean por preguntar.
        let dir = tmp.0.join("TesselGG/profiles");
        for alias in ["TesselGG/../TesselGG/profiles", "./TesselGG/profiles", "TesselGG/profiles/x/.."] {
            assert_eq!(resolved(&tmp.0.join(alias)), resolved(&dir), "{alias}");
        }
        assert_ne!(resolved(&tmp.0.join("TesselGG")), resolved(&dir));
        assert!(!dir.exists());
        let relative = Path::new("TesselGG/profiles");
        assert_eq!(resolved(relative), resolved(&std::env::current_dir().unwrap().join(relative)));
    }

    #[test]
    fn import_refreshes_external_profile_changes() {
        let dir = std::env::temp_dir().join(format!(
            "tesselgg-launcher-refresh-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let mut app = LauncherApp::new(dir.clone(), None, None);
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
        let mut app = LauncherApp::new(dir.clone(), None, None);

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

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(label: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir = std::env::temp_dir()
                .join(format!("tesselgg-launcher-{label}-{}-{nanos}", std::process::id()));
            std::fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn importar_un_perfil_existente_espera_la_eleccion_y_se_puede_restaurar() {
        let tmp = TempDir::new("eleccion");
        let dir = tmp.0.join("perfiles");
        let bundle = tmp.0.join("p.tesselprofile");
        let mut app = LauncherApp::new(dir.clone(), None, None);
        let profile = app.store.profiles[1].clone();
        let saves = dir.join(&profile.id).join("saves");
        std::fs::create_dir_all(&saves).unwrap();
        let slot = saves.join("slot");
        std::fs::write(&slot, b"importada").unwrap();
        tessel_core::profiles::export_tesselprofile(&dir, &profile, &bundle).unwrap();
        std::fs::write(&slot, b"local").unwrap();

        app.import_profile(bundle.clone(), None);
        assert!(app.pending_import.is_some());
        assert_eq!(std::fs::read(&slot).unwrap(), b"local");

        app.import_profile(bundle.clone(), Some(ImportChoice::AddAsNew));
        assert!(app.pending_import.is_none());
        assert_eq!((app.store.profiles.len(), app.selected_profile_idx), (3, 2));
        assert_eq!(std::fs::read(&slot).unwrap(), b"local");

        app.import_profile(bundle.clone(), None);
        // Si el paquete cambia tras la pregunta, no reemplaza al otro perfil: vuelve a preguntar.
        let original = std::fs::read(&bundle).unwrap();
        let other = app.store.profiles[0].clone();
        tessel_core::profiles::export_tesselprofile(&dir, &other, &bundle).unwrap();
        app.import_profile(bundle.clone(), Some(ImportChoice::Replace));
        assert_eq!(app.pending_import.as_ref().unwrap().conflict.id, other.id);

        // Mismo identificador y nombre, pero otras partidas: tampoco vale la elección anterior.
        std::fs::write(&bundle, &original).unwrap();
        app.import_profile(bundle.clone(), None);
        std::fs::write(&slot, b"otra").unwrap();
        tessel_core::profiles::export_tesselprofile(&dir, &profile, &bundle).unwrap();
        std::fs::write(&slot, b"local").unwrap();
        app.import_profile(bundle.clone(), Some(ImportChoice::Replace));
        assert!(app.pending_import.is_some());
        assert_eq!(std::fs::read(&slot).unwrap(), b"local");

        // Un paquete con el nombre de otro perfil no cambia el nombre local que se muestra.
        let mut fake = profile.clone();
        fake.nickname = other.nickname.clone();
        tessel_core::profiles::export_tesselprofile(&dir, &fake, &bundle).unwrap();
        app.import_profile(bundle.clone(), None);
        let conflict = app.pending_import.as_ref().unwrap().conflict.clone();
        assert_eq!(conflict.local_nickname.as_ref(), Some(&profile.nickname));
        assert_eq!(conflict.bundle_nickname, other.nickname);
        assert_eq!(app.store.profiles.len(), 3);

        std::fs::write(&bundle, original).unwrap();
        app.import_profile(bundle.clone(), None);
        app.import_profile(bundle, Some(ImportChoice::Replace));
        assert_eq!(app.selected_profile_idx, 1);
        assert_eq!(std::fs::read(&slot).unwrap(), b"importada");
        app.restore_selected_profile();
        assert_eq!(std::fs::read(&slot).unwrap(), b"local", "{}", app.profile_status);
    }

    #[cfg(not(unix))]
    #[test]
    fn en_windows_avisa_de_los_perfiles_anteriores_y_abre_sin_copiarlos() {
        let tmp = TempDir::new("sin-copiar");
        let (old, new) = (tmp.0.join("anterior"), tmp.0.join("datos/profiles"));
        std::fs::create_dir_all(old.join("host--p1-/saves")).unwrap();
        std::fs::write(old.join("host--p1-/saves/slot"), b"partida").unwrap();
        let app = LauncherApp::new(new.clone(), Some(old.clone()), None);
        assert!(!app.store.profiles.is_empty(), "{}", app.profile_status);
        let warned = |app: &LauncherApp| app.profile_notices.iter().any(|n| n.contains("No se copiaron"));
        let mut app = app;
        assert!(warned(&app));
        // El resultado de otra operación no tapa el aviso.
        app.import_profile(tmp.0.join("no-existe.zip"), None);
        assert!(app.profile_status.contains("rechazada") && warned(&app), "{}", app.profile_status);
        assert!(!new.join("host--p1-").exists());
        assert!(old.join("host--p1-/saves/slot").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn si_falla_la_copia_inicial_no_se_crean_perfiles_y_se_puede_repetir() {
        let tmp = TempDir::new("migracion");
        let (old, new) = (tmp.0.join("anterior"), tmp.0.join("datos/profiles"));
        std::fs::create_dir_all(old.join("host--p1-/saves")).unwrap();
        std::fs::write(old.join("host--p1-/saves/slot"), b"partida").unwrap();
        // Con un umask que permita escribir al grupo, la copia se rechazaría.
        #[cfg(unix)]
        for path in ["", "host--p1-", "host--p1-/saves", "host--p1-/saves/slot"] {
            use std::os::unix::fs::PermissionsExt;
            let private = std::fs::Permissions::from_mode(0o700);
            std::fs::set_permissions(old.join(path), private).unwrap();
        }
        // Un archivo ocupa el lugar de la carpeta de datos.
        std::fs::write(tmp.0.join("datos"), b"ocupado").unwrap();
        let mut app = LauncherApp::new(new.clone(), Some(old.clone()), None);
        assert!(app.store.profiles.is_empty());
        assert!(!app.recover_profiles_for_import());

        std::fs::remove_file(tmp.0.join("datos")).unwrap();
        assert!(app.recover_profiles_for_import(), "{}", app.profile_status);
        assert_eq!(app.store.profiles[0].id, "host--p1-");
        assert_eq!(std::fs::read(new.join("host--p1-/saves/slot")).unwrap(), b"partida");
        assert!(old.join("host--p1-/saves/slot").is_file());
    }
}
