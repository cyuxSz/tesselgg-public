#![forbid(unsafe_code)]

pub mod cover_cache;
pub mod raster_cache;
pub(crate) mod thumbnails;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
};

use flume::{Receiver, Sender};
use gpui_kit::{App, Entity, RenderImage};
use tessel_core::{
    cover_fetch::{
        fetch_covers_batch, find_permanent_cover, import_permanent_cover,
        import_scanner_cover_if_missing, CoverFetchConfig, CoverFetchRequest, ReqwestCoverFetcher,
    },
    scanners::{
        scan_all_sources, unify_discovered_games, DiscoveredGame, GameSource, UnifiedGameEntry,
    },
};

use crate::state::{CatalogStore, GameCardModel};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudCoverTarget {
    pub game_id: String,
    pub source: GameSource,
    pub store_id: String,
    pub steam_app_id: Option<u32>,
    pub manifest_cover_url: Option<String>,
}

pub enum BackendCommand {
    ScanLibraries,
    RefreshAudioDevices,
    SetFetchStoreCovers(bool),
    FetchCloudCovers(Vec<CloudCoverTarget>),
    ImportUserCover {
        game_id: String,
        source_path: PathBuf,
    },
    DecodeCover {
        cache_key: String,
        game_id: String,
        path: PathBuf,
    },
    LaunchGame {
        game_id: String,
        title: String,
        source: GameSource,
        exe_path: Option<PathBuf>,
        steam_app_id: Option<u32>,
        store_id: String,
    },
    InstallGame {
        game_id: String,
        title: String,
        source: GameSource,
        steam_app_id: Option<u32>,
        store_id: String,
    },
}

pub enum BackendEvent {
    ScanCompleted {
        games: Vec<GameCardModel>,
        status: String,
    },
    ThumbnailReady {
        game_id: String,
        thumbnail_path: PathBuf,
    },
    CoverDecoded {
        cache_key: String,
        game_id: String,
        image: Option<Arc<RenderImage>>,
    },
    CoverLoading {
        game_id: String,
        loading: bool,
    },
    AudioDevicesUpdated {
        devices: Vec<String>,
    },
    LaunchResult {
        game_id: String,
        ok: bool,
        message: String,
    },
    CoverImportFailed {
        game_id: String,
    },
}

/// Pide un escaneo y lo anuncia. No hace nada si ya hay uno en curso.
pub fn request_scan(
    catalog: &Entity<CatalogStore>,
    command_tx: &Sender<BackendCommand>,
    cx: &mut App,
) {
    catalog.update(cx, |catalog, cx| {
        if catalog.is_scanning {
            return;
        }
        catalog.begin_scan();
        if let Err(error) = command_tx.try_send(BackendCommand::ScanLibraries) {
            catalog.is_scanning = false;
            catalog.status_line = format!("No se pudo iniciar el escaneo: {error}");
        }
        cx.notify();
    });
}

/// Carpetas de datos y de portadas. Sin ellas, el puente no lee ni escribe portadas en disco.
type CoverDirs = Option<(PathBuf, PathBuf)>;

pub struct BackendBridge {
    pub cmd_tx: Sender<BackendCommand>,
    pub evt_rx: Receiver<BackendEvent>,
}

impl BackendBridge {
    pub fn start(dirs: CoverDirs) -> Self {
        Self::start_with_scanner(dirs, || scan_all_sources(&[]))
    }

    fn start_with_scanner(
        dirs: CoverDirs,
        scan: impl Fn() -> Vec<DiscoveredGame> + Send + 'static,
    ) -> Self {
        let (cmd_tx, all_rx) = flume::unbounded();
        let (work_tx, cmd_rx) = flume::unbounded();
        let (evt_tx, evt_rx) = flume::unbounded();

        // Lanzar e instalar tienen hilo propio: no esperan al escaneo ni a las portadas.
        let launch_evt_tx = evt_tx.clone();
        thread::Builder::new()
            .name("tessel-launcher".to_owned())
            .spawn(move || {
                while let Ok(command) = all_rx.recv() {
                    if let Some(command) = run_launch_command(command, &launch_evt_tx) {
                        let _ = work_tx.send(command);
                    }
                }
            })
            .expect("launcher worker must start");

        let fetch_enabled = Arc::new(AtomicBool::new(true));

        thread::Builder::new()
            .name("tessel-backend-bridge".to_owned())
            .spawn(move || {
                let mut last_cloud_targets: Vec<CloudCoverTarget> = Vec::new();

                while let Ok(command) = cmd_rx.recv() {
                    match command {
                        BackendCommand::ScanLibraries => {
                            let targets = scan_libraries(
                                scan(),
                                dirs.as_ref(),
                                &evt_tx,
                                fetch_enabled.load(Ordering::Relaxed),
                            );
                            last_cloud_targets = targets;
                        }
                        BackendCommand::SetFetchStoreCovers(enabled) => {
                            let previous = fetch_enabled.swap(enabled, Ordering::Relaxed);
                            if let Some((data_dir, cache_dir)) = &dirs
                                && enabled
                                && !previous
                                && !last_cloud_targets.is_empty()
                            {
                                spawn_cloud_cover_batch(
                                    data_dir.clone(),
                                    cache_dir.clone(),
                                    last_cloud_targets.clone(),
                                    Arc::clone(&fetch_enabled),
                                    evt_tx.clone(),
                                );
                            }
                        }
                        BackendCommand::FetchCloudCovers(targets) => {
                            if let Some((data_dir, cache_dir)) = &dirs
                                && !targets.is_empty()
                            {
                                for t in &targets {
                                    if !last_cloud_targets.iter().any(|e| e.game_id == t.game_id) {
                                        last_cloud_targets.push(t.clone());
                                    }
                                }
                                spawn_cloud_cover_batch(
                                    data_dir.clone(),
                                    cache_dir.clone(),
                                    targets,
                                    Arc::clone(&fetch_enabled),
                                    evt_tx.clone(),
                                );
                            }
                        }
                        BackendCommand::ImportUserCover {
                            game_id,
                            source_path,
                        } => {
                            let thumbnail = dirs.as_ref().and_then(|(data_dir, cache_dir)| {
                                let saved_path =
                                    import_permanent_cover(data_dir, &game_id, &source_path)
                                        .ok()?;
                                let stale = thumbnails::thumbnail_path(cache_dir, &game_id);
                                let _ = fs::remove_file(stale);
                                thumbnails::prepare_thumbnail(
                                    cache_dir,
                                    &game_id,
                                    Some(&saved_path),
                                )
                            });
                            match thumbnail {
                                Some(thumbnail_path) => {
                                    let cache_key =
                                        cover_cache::memory_cache_key(&game_id, &thumbnail_path);
                                    let decoded =
                                        cover_cache::decode_cover_render_image(&thumbnail_path);
                                    let _ = evt_tx.send(BackendEvent::CoverDecoded {
                                        cache_key,
                                        game_id: game_id.clone(),
                                        image: decoded,
                                    });
                                    let _ = evt_tx.send(BackendEvent::ThumbnailReady {
                                        game_id,
                                        thumbnail_path,
                                    });
                                }
                                None => {
                                    let _ = evt_tx
                                        .send(BackendEvent::CoverImportFailed { game_id });
                                }
                            }
                        }
                        BackendCommand::DecodeCover {
                            cache_key,
                            game_id,
                            path,
                        } => {
                            let image = cover_cache::decode_cover_render_image(&path);
                            let _ = evt_tx.send(BackendEvent::CoverDecoded {
                                cache_key,
                                game_id,
                                image,
                            });
                        }
                        BackendCommand::RefreshAudioDevices => {
                            let devices = tessel_win32_ffi::audio_mixer::enumerate_render_devices()
                                .into_iter()
                                .map(|device| device.name)
                                .collect();

                            let _ = evt_tx.send(BackendEvent::AudioDevicesUpdated { devices });
                        }
                        // Las atiende el hilo de lanzamiento.
                        BackendCommand::LaunchGame { .. } | BackendCommand::InstallGame { .. } => {}
                    }
                }
            })
            .expect("backend bridge worker must start");

        Self { cmd_tx, evt_rx }
    }
}

/// Atiende los lanzamientos y devuelve las demás órdenes para el otro hilo.
fn run_launch_command(
    command: BackendCommand,
    evt_tx: &Sender<BackendEvent>,
) -> Option<BackendCommand> {
    let (game_id, (ok, message)) = match command {
        BackendCommand::LaunchGame {
            game_id,
            title,
            source,
            exe_path,
            steam_app_id,
            store_id,
        } => (
            game_id,
            launch_game(&title, &source, exe_path.as_deref(), steam_app_id, &store_id),
        ),
        BackendCommand::InstallGame {
            game_id,
            title,
            source,
            steam_app_id,
            store_id,
        } => (
            game_id,
            install_game(&title, &source, steam_app_id, &store_id),
        ),
        other => return Some(other),
    };
    let _ = evt_tx.send(BackendEvent::LaunchResult {
        game_id,
        ok,
        message,
    });
    None
}

fn scan_libraries(
    raw: Vec<DiscoveredGame>,
    dirs: Option<&(PathBuf, PathBuf)>,
    evt_tx: &Sender<BackendEvent>,
    fetch_cloud_enabled: bool,
) -> Vec<CloudCoverTarget> {
    let unified = unify_discovered_games(raw);

    let games: Vec<GameCardModel> = unified.iter().filter_map(game_card_from_entry).collect();
    let status = "Bibliotecas escaneadas correctamente".to_owned();
    let Some((data_dir, cache_dir)) = dirs else {
        let _ = evt_tx.send(BackendEvent::ScanCompleted { games, status });
        return Vec::new();
    };

    let mut local_covers: Vec<(String, PathBuf)> = Vec::new();
    let mut cloud_targets: Vec<CloudCoverTarget> = Vec::new();

    for game in &games {
        let first = game.editions.first();
        let manifest_url = game.editions.iter().find_map(|e| e.cover_url.clone());

        if let Some(permanent) = find_permanent_cover(data_dir, &game.canonical_id) {
            local_covers.push((game.canonical_id.clone(), permanent));
            if manifest_url.is_some() {
                cloud_targets.push(CloudCoverTarget {
                    game_id: game.canonical_id.clone(),
                    source: game.source,
                    store_id: first
                        .map(|e| e.id.clone())
                        .unwrap_or_else(|| game.canonical_id.clone()),
                    steam_app_id: first.and_then(|e| e.steam_app_id),
                    manifest_cover_url: manifest_url,
                });
            }
        } else if let Some(cover) = game.preferred_cover.as_ref() {
            let stored = import_scanner_cover_if_missing(data_dir, &game.canonical_id, cover)
                .unwrap_or_else(|_| cover.clone());
            local_covers.push((game.canonical_id.clone(), stored));
        } else {
            cloud_targets.push(CloudCoverTarget {
                game_id: game.canonical_id.clone(),
                source: game.source,
                store_id: first
                    .map(|e| e.id.clone())
                    .unwrap_or_else(|| game.canonical_id.clone()),
                steam_app_id: first.and_then(|e| e.steam_app_id),
                manifest_cover_url: manifest_url,
            });
        }
    }

    if evt_tx
        .send(BackendEvent::ScanCompleted { games, status })
        .is_err()
    {
        return cloud_targets;
    }

    for (game_id, cover_path) in local_covers {
        if let Some(thumbnail_path) =
            thumbnails::prepare_thumbnail(cache_dir, &game_id, Some(&cover_path))
        {
            let cache_key = cover_cache::memory_cache_key(&game_id, &thumbnail_path);
            let decoded = cover_cache::decode_cover_render_image(&thumbnail_path);
            if evt_tx
                .send(BackendEvent::CoverDecoded {
                    cache_key,
                    game_id: game_id.clone(),
                    image: decoded,
                })
                .is_err()
            {
                return cloud_targets;
            }
            if evt_tx
                .send(BackendEvent::ThumbnailReady {
                    game_id,
                    thumbnail_path,
                })
                .is_err()
            {
                return cloud_targets;
            }
        }
    }

    if !cloud_targets.is_empty() {
        spawn_cloud_cover_batch(
            data_dir.clone(),
            cache_dir.clone(),
            cloud_targets.clone(),
            Arc::new(AtomicBool::new(fetch_cloud_enabled)),
            evt_tx.clone(),
        );
    }

    cloud_targets
}

fn spawn_cloud_cover_batch(
    data_dir: PathBuf,
    cache_dir: PathBuf,
    targets: Vec<CloudCoverTarget>,
    fetch_enabled: Arc<AtomicBool>,
    evt_tx: Sender<BackendEvent>,
) {
    let _ = thread::Builder::new()
        .name("tessel-cloud-covers".to_owned())
        .spawn(move || {
            let allow_network = fetch_enabled.load(Ordering::Relaxed);
            let mut network_targets: Vec<CloudCoverTarget> = Vec::new();

            for target in targets {
                if let Some(permanent) = find_permanent_cover(&data_dir, &target.game_id) {
                    if let Some(thumbnail_path) =
                        thumbnails::prepare_thumbnail(&cache_dir, &target.game_id, Some(&permanent))
                    {
                        let cache_key =
                            cover_cache::memory_cache_key(&target.game_id, &thumbnail_path);
                        let decoded = cover_cache::decode_cover_render_image(&thumbnail_path);
                        let _ = evt_tx.send(BackendEvent::CoverDecoded {
                            cache_key,
                            game_id: target.game_id.clone(),
                            image: decoded,
                        });
                        let _ = evt_tx.send(BackendEvent::ThumbnailReady {
                            game_id: target.game_id.clone(),
                            thumbnail_path,
                        });
                    }
                    if target.manifest_cover_url.is_some() && allow_network {
                        network_targets.push(target);
                    }
                } else if allow_network {
                    network_targets.push(target);
                }
            }

            if !allow_network || network_targets.is_empty() {
                return;
            }

            let Ok(fetcher) = ReqwestCoverFetcher::new() else {
                return;
            };
            let fetcher = Arc::new(fetcher);

            let mut loading_ids: Vec<String> = Vec::new();
            let requests: Vec<(String, CoverFetchRequest)> = network_targets
                .iter()
                .map(|target| {
                    if find_permanent_cover(&data_dir, &target.game_id).is_none() {
                        let _ = evt_tx.send(BackendEvent::CoverLoading {
                            game_id: target.game_id.clone(),
                            loading: true,
                        });
                        loading_ids.push(target.game_id.clone());
                    }
                    (
                        target.game_id.clone(),
                        CoverFetchRequest {
                            source: target.source,
                            store_id: target.store_id.clone(),
                            steam_app_id: target.steam_app_id,
                            manifest_cover_url: target.manifest_cover_url.clone(),
                        },
                    )
                })
                .collect();

            let cache_for_cb = cache_dir.clone();
            let evt_for_cb = evt_tx.clone();
            let cfg = CoverFetchConfig {
                enabled: fetch_enabled.load(Ordering::Relaxed),
                ..Default::default()
            };

            fetch_covers_batch(
                &data_dir,
                &cache_dir,
                requests,
                cfg,
                fetcher,
                move |game_id, downloaded_path| {
                    if let Some(thumbnail_path) = thumbnails::prepare_thumbnail(
                        &cache_for_cb,
                        &game_id,
                        Some(&downloaded_path),
                    ) {
                        let cache_key = cover_cache::memory_cache_key(&game_id, &thumbnail_path);
                        let decoded = cover_cache::decode_cover_render_image(&thumbnail_path);
                        let _ = evt_for_cb.send(BackendEvent::CoverDecoded {
                            cache_key,
                            game_id: game_id.clone(),
                            image: decoded,
                        });
                        let _ = evt_for_cb.send(BackendEvent::ThumbnailReady {
                            game_id,
                            thumbnail_path,
                        });
                    }
                },
            );

            for game_id in loading_ids {
                let _ = evt_tx.send(BackendEvent::CoverLoading {
                    game_id,
                    loading: false,
                });
            }
        });
}

fn game_card_from_entry(entry: &UnifiedGameEntry) -> Option<GameCardModel> {
    let edition = entry.editions.first()?;

    Some(GameCardModel {
        canonical_id: entry.canonical_id.clone(),
        title: entry.title.clone(),
        source: edition.source,
        editions: entry.editions.clone(),
        preferred_cover: entry.preferred_cover.clone(),
        thumbnail_path: None,
        installed: edition.install_dir.is_dir(),
        multiplayer: None,
        hours_played: None,
    })
}

pub fn store_install_uri(
    source: &GameSource,
    steam_app_id: Option<u32>,
    store_id: &str,
) -> Result<String, String> {
    match source {
        GameSource::Steam => {
            let parsed_from_id = store_id
                .strip_prefix("steam-")
                .unwrap_or(store_id)
                .parse::<u32>()
                .ok()
                .filter(|&id| id > 0);
            let app_id = steam_app_id
                .filter(|&id| id > 0)
                .or(parsed_from_id)
                .ok_or_else(|| "el Steam App ID no es válido para instalar".to_owned())?;
            Ok(format!("steam://install/{app_id}"))
        }
        GameSource::EpicGames => {
            let clean = store_id.strip_prefix("epic-").unwrap_or(store_id);
            if !is_safe_store_id(clean) {
                return Err("el identificador de Epic no es válido".to_owned());
            }
            Ok(format!(
                "com.epicgames.launcher://apps/{clean}?action=install"
            ))
        }
        GameSource::GogGalaxy => {
            let clean = store_id.strip_prefix("gog-").unwrap_or(store_id);
            if !is_safe_store_id(clean) {
                return Err("el identificador de GOG no es válido".to_owned());
            }
            Ok(format!("goggalaxy://openGameView/{clean}"))
        }
        GameSource::BattleNet => {
            let clean = store_id.strip_prefix("battlenet-").unwrap_or(store_id);
            if !is_safe_store_id(clean) {
                return Err("el identificador de Battle.net no es válido".to_owned());
            }
            Ok(format!("battlenet://{clean}"))
        }
        GameSource::LocalCustom => {
            Err("los juegos locales no tienen instalador en tienda".to_owned())
        }
    }
}

fn install_game(
    title: &str,
    source: &GameSource,
    steam_app_id: Option<u32>,
    store_id: &str,
) -> (bool, String) {
    match store_install_uri(source, steam_app_id, store_id) {
        Ok(uri) => open_uri(
            &uri,
            &format!("Se abrió {} para instalar «{title}»", source.label()),
        ),
        Err(reason) => (false, format!("No se pudo instalar «{title}»: {reason}")),
    }
}

fn launch_game(
    title: &str,
    source: &GameSource,
    exe_path: Option<&Path>,
    steam_app_id: Option<u32>,
    store_id: &str,
) -> (bool, String) {
    if let Some(exe) = exe_path {
        if exe.exists() {
            return match validate_executable(exe) {
                Ok(()) => {
                    let parent = exe.parent().unwrap_or_else(|| Path::new("."));

                    match Command::new(exe).current_dir(parent).spawn() {
                        Ok(_) => (true, format!("Se lanzó «{title}» correctamente")),
                        Err(error) => (false, format!("No se pudo lanzar «{title}»: {error}")),
                    }
                }
                Err(message) => (false, message),
            };
        }
    }

    // El escáner antepone la tienda al identificador.
    let store_id = store_id
        .strip_prefix("gog-")
        .or_else(|| store_id.strip_prefix("epic-"))
        .unwrap_or(store_id);
    match source {
        GameSource::Steam => {
            let app_id = match steam_app_id {
                Some(id) if id > 0 => id,
                _ => {
                    return (
                        false,
                        format!("No se pudo lanzar «{title}»: el Steam App ID no es válido"),
                    );
                }
            };

            open_uri(
                &format!("steam://rungameid/{app_id}"),
                &format!("Se abrió Steam para lanzar «{title}»"),
            )
        }
        GameSource::EpicGames => {
            if !is_safe_store_id(store_id) {
                return (
                    false,
                    format!("No se pudo lanzar «{title}»: el identificador de Epic no es válido"),
                );
            }

            open_uri(
                &format!("com.epicgames.launcher://apps/{store_id}?action=launch&silent=true"),
                &format!("Se abrió Epic Games para lanzar «{title}»"),
            )
        }
        GameSource::GogGalaxy => {
            if !is_safe_store_id(store_id) {
                return (
                    false,
                    format!("No se pudo lanzar «{title}»: el identificador de GOG no es válido"),
                );
            }

            open_uri(
                &format!("goggalaxy://runGame/{store_id}"),
                &format!("Se abrió GOG Galaxy para lanzar «{title}»"),
            )
        }
        GameSource::BattleNet | GameSource::LocalCustom => (
            false,
            format!("No se pudo lanzar «{title}»: no hay un ejecutable válido"),
        ),
    }
}

fn validate_executable(path: &Path) -> Result<(), String> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| format!("El ejecutable no se puede leer: {error}"))?;

    if !metadata.file_type().is_file() {
        return Err("El ejecutable indicado no es un archivo regular".to_owned());
    }

    #[cfg(windows)]
    {
        let is_exe = path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));

        if !is_exe {
            return Err("El ejecutable indicado debe tener extensión .exe".to_owned());
        }
    }

    let parent = path
        .parent()
        .ok_or_else(|| "El ejecutable no tiene una carpeta contenedora válida".to_owned())?;

    if !parent.is_dir() {
        return Err("La carpeta del ejecutable no existe".to_owned());
    }

    Ok(())
}

fn is_safe_store_id(store_id: &str) -> bool {
    !store_id.is_empty()
        && store_id != "."
        && !store_id.contains("..")
        && store_id.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' || byte == b'.'
        })
}

fn open_uri(uri: &str, success_message: &str) -> (bool, String) {
    #[cfg(windows)]
    let result = Command::new("explorer.exe").arg(uri).spawn();

    #[cfg(target_os = "macos")]
    let result = Command::new("open").arg(uri).spawn();

    #[cfg(not(any(windows, target_os = "macos")))]
    let result = Command::new("xdg-open").arg(uri).spawn();

    match result {
        Ok(_) => (true, success_message.to_owned()),
        Err(error) => (false, format!("No se pudo abrir el lanzador: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn maps_unified_entry_using_first_edition() {
        let entry = UnifiedGameEntry {
            canonical_id: "canonical-game".to_owned(),
            title: "Juego unificado".to_owned(),
            editions: vec![
                DiscoveredGame {
                    id: "steam-123".to_owned(),
                    title: "Edición Steam".to_owned(),
                    source: GameSource::Steam,
                    install_dir: PathBuf::from("games/steam"),
                    exe_path: Some(PathBuf::from("games/steam/game.exe")),
                    steam_app_id: Some(123),
                    cover_path: None,
                    cover_url: None,
                },
                DiscoveredGame {
                    id: "gog-456".to_owned(),
                    title: "Edición GOG".to_owned(),
                    source: GameSource::GogGalaxy,
                    install_dir: PathBuf::from("games/gog"),
                    exe_path: None,
                    steam_app_id: None,
                    cover_path: None,
                    cover_url: None,
                },
            ],
            preferred_cover: Some(PathBuf::from("covers/preferred.png")),
        };

        let game =
            game_card_from_entry(&entry).expect("entry with editions must produce a game card");

        assert_eq!(game.canonical_id, "canonical-game");
        assert_eq!(game.title, "Juego unificado");
        assert!(matches!(game.source, GameSource::Steam));
        assert_eq!(game.editions.len(), 2);
        assert_eq!(game.editions[0].install_dir, PathBuf::from("games/steam"));
        assert_eq!(
            game.editions[0].exe_path,
            Some(PathBuf::from("games/steam/game.exe"))
        );
        assert_eq!(game.editions[0].steam_app_id, Some(123));
        assert_eq!(game.preferred_cover, entry.preferred_cover);
        assert!(game.thumbnail_path.is_none());
    }

    #[test]
    fn launching_does_not_wait_for_the_scan() {
        let dir = tempfile::tempdir().unwrap();
        let (release, blocked) = flume::bounded::<()>(0);
        let bridge = BackendBridge::start_with_scanner(
            Some((dir.path().join("datos"), dir.path().join("cache"))),
            move || {
                let _ = blocked.recv();
                Vec::new()
            },
        );
        let wait = Duration::from_secs(10);

        bridge.cmd_tx.send(BackendCommand::ScanLibraries).unwrap();
        // Sin datos válidos: responde con error y no abre nada.
        bridge
            .cmd_tx
            .send(BackendCommand::LaunchGame {
                game_id: "a".into(),
                title: "A".into(),
                source: GameSource::LocalCustom,
                exe_path: None,
                steam_app_id: None,
                store_id: String::new(),
            })
            .unwrap();
        bridge
            .cmd_tx
            .send(BackendCommand::InstallGame {
                game_id: "b".into(),
                title: "B".into(),
                source: GameSource::LocalCustom,
                steam_app_id: None,
                store_id: String::new(),
            })
            .unwrap();
        for expected in ["a", "b"] {
            match bridge.evt_rx.recv_timeout(wait) {
                Ok(BackendEvent::LaunchResult { game_id, ok, .. }) => {
                    assert_eq!((game_id.as_str(), ok), (expected, false));
                }
                _ => panic!("el lanzamiento esperó al escaneo"),
            }
        }

        drop(release);
        assert!(matches!(
            bridge.evt_rx.recv_timeout(wait),
            Ok(BackendEvent::ScanCompleted { .. })
        ));
    }

    #[test]
    fn importing_a_cover_replaces_the_thumbnail_or_reports_the_error() {
        let dir = tempfile::tempdir().unwrap();
        let bridge = BackendBridge::start_with_scanner(
            Some((dir.path().join("datos"), dir.path().join("cache"))),
            Vec::new,
        );
        let good = dir.path().join("buena.png");
        image::RgbImage::from_pixel(600, 900, image::Rgb([200, 30, 30]))
            .save(&good)
            .unwrap();
        let bad = dir.path().join("mala.png");
        fs::write(&bad, b"no es una imagen").unwrap();
        let import = |source_path| {
            bridge
                .cmd_tx
                .send(BackendCommand::ImportUserCover {
                    game_id: "a".into(),
                    source_path,
                })
                .unwrap();
            bridge.evt_rx.recv_timeout(Duration::from_secs(10)).unwrap()
        };

        assert!(matches!(
            import(good),
            BackendEvent::CoverDecoded { image: Some(_), .. }
        ));
        match bridge.evt_rx.recv_timeout(Duration::from_secs(10)) {
            Ok(BackendEvent::ThumbnailReady { thumbnail_path, .. }) => {
                assert!(thumbnail_path.starts_with(dir.path()) && thumbnail_path.is_file());
            }
            _ => panic!("falta la miniatura"),
        }
        assert!(matches!(
            import(bad),
            BackendEvent::CoverImportFailed { .. }
        ));
    }

    #[test]
    fn without_folders_games_still_appear_and_covers_are_not_saved() {
        let dir = tempfile::tempdir().unwrap();
        let cover = dir.path().join("portada.png");
        image::RgbImage::from_pixel(600, 900, image::Rgb([200, 30, 30]))
            .save(&cover)
            .unwrap();
        let game = DiscoveredGame {
            id: "local-1".to_owned(),
            title: "Juego".to_owned(),
            source: GameSource::LocalCustom,
            install_dir: dir.path().to_path_buf(),
            exe_path: None,
            steam_app_id: None,
            cover_path: Some(cover.clone()),
            cover_url: None,
        };
        let bridge = BackendBridge::start_with_scanner(None, move || vec![game.clone()]);
        for command in [
            BackendCommand::ScanLibraries,
            BackendCommand::FetchCloudCovers(vec![CloudCoverTarget {
                game_id: "a".into(),
                source: GameSource::LocalCustom,
                store_id: "a".into(),
                steam_app_id: None,
                manifest_cover_url: None,
            }]),
            BackendCommand::ImportUserCover {
                game_id: "a".into(),
                source_path: cover,
            },
        ] {
            bridge.cmd_tx.send(command).unwrap();
        }

        let next = || bridge.evt_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(matches!(next(), BackendEvent::ScanCompleted { games, .. } if games.len() == 1));
        assert!(matches!(next(), BackendEvent::CoverImportFailed { .. }));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn skips_unified_entries_without_editions() {
        let entry = UnifiedGameEntry {
            canonical_id: "empty-game".to_owned(),
            title: "Juego sin ediciones".to_owned(),
            editions: Vec::new(),
            preferred_cover: None,
        };

        assert!(game_card_from_entry(&entry).is_none());
    }

    #[test]
    fn rejects_invalid_store_uris_and_paths() {
        assert!(is_safe_store_id("app-123_pc"));
        assert!(is_safe_store_id("game.1"));
        assert!(!is_safe_store_id(""));
        assert!(!is_safe_store_id("."));
        assert!(!is_safe_store_id("../game"));
        assert!(!is_safe_store_id(r"game\launch"));
        assert!(!is_safe_store_id("game id"));
        assert!(!is_safe_store_id(".."));
        assert!(!is_safe_store_id("game?launch=true"));
        assert!(!is_safe_store_id("game#fragment"));

        assert!(validate_executable(Path::new("missing.exe")).is_err());
        assert!(validate_executable(Path::new("../missing.exe")).is_err());
    }

    #[test]
    fn builds_protocol_install_uris_for_each_store() {
        assert_eq!(
            store_install_uri(&GameSource::Steam, Some(620), "portal-2").unwrap(),
            "steam://install/620"
        );
        assert_eq!(
            store_install_uri(&GameSource::Steam, None, "steam-892970").unwrap(),
            "steam://install/892970"
        );
        assert_eq!(
            store_install_uri(&GameSource::EpicGames, None, "epic-fortnite").unwrap(),
            "com.epicgames.launcher://apps/fortnite?action=install"
        );
        assert_eq!(
            store_install_uri(&GameSource::GogGalaxy, None, "gog-1207664643").unwrap(),
            "goggalaxy://openGameView/1207664643"
        );
        assert_eq!(
            store_install_uri(&GameSource::BattleNet, None, "battlenet-S2").unwrap(),
            "battlenet://S2"
        );
        assert!(store_install_uri(&GameSource::LocalCustom, None, "local-1").is_err());
        assert!(store_install_uri(&GameSource::EpicGames, None, "../bad").is_err());
    }

    #[test]
    fn rejects_launches_without_valid_launch_data() {
        assert!(!launch_game("Steam", &GameSource::Steam, None, None, "").0);
        assert!(!launch_game("Steam", &GameSource::Steam, None, Some(0), "").0);
        assert!(!launch_game("Epic", &GameSource::EpicGames, None, None, "../game").0);
        assert!(!launch_game("GOG", &GameSource::GogGalaxy, None, None, "").0);
        assert!(!launch_game("Battle.net", &GameSource::BattleNet, None, None, "").0);
        assert!(!launch_game("Local", &GameSource::LocalCustom, None, None, "").0);
    }
}
