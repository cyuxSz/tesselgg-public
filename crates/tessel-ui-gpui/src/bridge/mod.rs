#![forbid(unsafe_code)]

pub mod cover_cache;
pub mod raster_cache;
pub mod store_icons;
pub(crate) mod thumbnails;

mod copias;
#[cfg(all(test, windows))]
mod de_punta_a_punta;

pub use copias::Reparto;

use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    thread,
};

use flume::{Receiver, Sender};
use gpui_kit::{App, Entity, RenderImage};
use tessel_core::{
    cover_fetch::{
        adopt_permanent_cover, candidate_urls, cover_folder_name, fetch_covers_batch,
        find_permanent_cover, finish_cover_adoption, import_permanent_cover, import_scanner_cover_if_missing,
        is_store_cover_url, sanitize_cover_id, with_cover_lock, CoverFetchConfig, CoverFetchError,
        CoverFetchRequest, ReqwestCoverFetcher,
    },
    scanners::{
        legacy_epic_id, normalize_title_key, other_local_covers, scan_all_sources, unify_discovered_games,
        DiscoveredGame, GameSource, UnifiedGameEntry,
    },
    store_paths::{self, Destination, EpicInstall},
};

use crate::{
    segundo_plano::{
        acomodo,
        partida::Estado,
        pausa,
        vigia::{self, Rastro, Seguimiento},
    },
    state::{CatalogStore, GameCardModel},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudCoverTarget {
    pub game_id: String,
    pub source: GameSource,
    pub store_id: String,
    pub steam_app_id: Option<u32>,
    pub manifest_cover_url: Option<String>,
    /// Para buscarla por nombre si la tienda no da ninguna.
    pub title: Option<String>,
}

impl CloudCoverTarget {
    fn request(&self) -> CoverFetchRequest {
        CoverFetchRequest {
            source: self.source,
            store_id: self.store_id.clone(),
            steam_app_id: self.steam_app_id,
            manifest_cover_url: self.manifest_cover_url.clone(),
            title: self.title.clone(),
        }
    }
}

pub enum BackendCommand {
    ScanLibraries,
    /// Las carpetas de juegos locales que incluirá el próximo escaneo.
    SetLocalFolders(Vec<PathBuf>),
    /// Lee los logos de las tiendas instaladas, en su propio hilo.
    LoadStoreLogos,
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
        /// Número de este lanzamiento; vuelve en los avisos `Partida`.
        turno: u64,
        game_id: String,
        title: String,
        source: GameSource,
        /// Carpeta de la edición elegida; su programa no puede estar fuera.
        install_dir: Option<PathBuf>,
        exe_path: Option<PathBuf>,
        steam_app_id: Option<u32>,
        store_id: String,
        /// Pantalla dividida: una copia por jugador. `None` abre una sola, como siempre.
        reparto: Option<Reparto>,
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
        /// El lanzamiento que responde; `None` si era una instalación.
        turno: Option<u64>,
        game_id: String,
        ok: bool,
        message: String,
    },
    /// Sin hilo propio, la app se encarga en segundo plano.
    AcomodoPendiente(acomodo::Pendiente),
    /// Cómo quedaron las ventanas de la pantalla dividida. Puede llegar más de una vez.
    Acomodo {
        turno: u64,
        game_id: String,
        bien: bool,
        mensaje: String,
    },
    /// Cambió lo que se sabe del juego lanzado en ese turno.
    Partida {
        turno: u64,
        game_id: String,
        estado: Estado,
        fecha: u64,
        /// Para que otro proceso pueda seguir mirándolo.
        rastro: Rastro,
    },
    /// Terminó de usarse una imagen del usuario como carátula; `error` dice qué falló.
    CoverImportFinished {
        game_id: String,
        error: Option<String>,
    },
    StoreLogoReady {
        source: GameSource,
        images: store_icons::LogoImages,
    },
    /// Ícono de un juego que no tiene portada.
    GameIconReady {
        game_id: String,
        icon: Arc<RenderImage>,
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
        let idioma = crate::idioma::actual();
        catalog.begin_scan(idioma);
        if let Err(error) = command_tx.try_send(BackendCommand::ScanLibraries) {
            catalog.is_scanning = false;
            catalog.status_line =
                crate::idioma::tablero::bridge_escaneo_error(idioma, &error.to_string());
        }
        cx.notify();
    });
}

/// Cambia las carpetas de juegos locales y vuelve a escanear. Si ya había un escaneo empezó sin este
/// cambio, así que se pide otro detrás.
pub fn change_local_folders(
    folders: Vec<PathBuf>,
    catalog: &Entity<CatalogStore>,
    command_tx: &Sender<BackendCommand>,
    cx: &mut App,
) {
    let _ = command_tx.try_send(BackendCommand::SetLocalFolders(folders));
    if catalog.read(cx).is_scanning {
        if command_tx.try_send(BackendCommand::ScanLibraries).is_ok() {
            catalog.update(cx, |catalog, _| catalog.scans_queued += 1);
        }
    } else {
        request_scan(catalog, command_tx, cx);
    }
}

/// Carpetas de datos y de portadas. Sin ellas, el puente no lee ni escribe portadas en disco.
type CoverDirs = Option<(PathBuf, PathBuf)>;

pub struct BackendBridge {
    pub cmd_tx: Sender<BackendCommand>,
    pub evt_rx: Receiver<BackendEvent>,
    /// El ajuste vivo de las portadas de internet.
    #[cfg(test)]
    fetch_enabled: Arc<AtomicBool>,
}

impl BackendBridge {
    pub fn start(dirs: CoverDirs) -> Self {
        Self::start_scanning(dirs, scan_all_sources)
    }

    #[cfg(test)]
    fn start_with_scanner(
        dirs: CoverDirs,
        scan: impl Fn() -> Vec<DiscoveredGame> + Send + 'static,
    ) -> Self {
        Self::start_scanning(dirs, move |_| scan())
    }

    /// `scan` recibe las carpetas de juegos locales.
    fn start_scanning(
        dirs: CoverDirs,
        scan: impl Fn(&[PathBuf]) -> Vec<DiscoveredGame> + Send + 'static,
    ) -> Self {
        let (cmd_tx, all_rx) = flume::unbounded();
        let (work_tx, cmd_rx) = flume::unbounded();
        let (evt_tx, evt_rx) = flume::unbounded();

        // Hasta conocer el ajuste del usuario no se descarga nada.
        let fetch_enabled = Arc::new(AtomicBool::new(false));

        // Lanzar e instalar tienen hilo propio: no esperan al escaneo ni a las portadas. Tampoco
        // espera apagar las portadas: los lotes en curso lo miran antes de cada petición.
        let launch_evt_tx = evt_tx.clone();
        let live_fetch = Arc::clone(&fetch_enabled);
        #[cfg(test)]
        let seen_by_tests = Arc::clone(&fetch_enabled);
        thread::Builder::new()
            .name("tessel-launcher".to_owned())
            .spawn(move || {
                // El último lanzamiento: los hilos que miran los anteriores se detienen.
                let vigente = Arc::new(AtomicU64::new(0));
                while let Ok(command) = all_rx.recv() {
                    if let BackendCommand::SetFetchStoreCovers(enabled) = command {
                        live_fetch.store(enabled, Ordering::Relaxed);
                    }
                    if let Some(command) = run_launch_command(command, &launch_evt_tx, &vigente) {
                        let _ = work_tx.send(command);
                    }
                }
            })
            .expect("launcher worker must start");

        thread::Builder::new()
            .name("tessel-backend-bridge".to_owned())
            .spawn(move || {
                let mut last_cloud_targets: Vec<CloudCoverTarget> = Vec::new();
                let mut covers_on = false;
                let mut local_folders: Vec<PathBuf> = Vec::new();

                while let Ok(command) = cmd_rx.recv() {
                    match command {
                        BackendCommand::ScanLibraries => {
                            let targets = scan_libraries(
                                scan(&local_folders),
                                dirs.as_ref(),
                                &evt_tx,
                                &fetch_enabled,
                            );
                            last_cloud_targets = targets;
                        }
                        BackendCommand::SetLocalFolders(folders) => local_folders = folders,
                        BackendCommand::LoadStoreLogos => {
                            let cache_dir = dirs.as_ref().map(|(_, cache_dir)| cache_dir.clone());
                            let evt_tx = evt_tx.clone();
                            // Si no arranca, las tiendas siguen con su símbolo.
                            let _ = thread::Builder::new()
                                .name("tessel-store-logos".to_owned())
                                .spawn(move || {
                                    store_icons::load_logos(
                                        cache_dir.as_deref(),
                                        store_paths::client_executable,
                                        store_icons::extract,
                                        |source, images| {
                                            let _ = evt_tx.send(BackendEvent::StoreLogoReady {
                                                source,
                                                images,
                                            });
                                        },
                                    );
                                });
                        }
                        BackendCommand::SetFetchStoreCovers(enabled) => {
                            let previous = std::mem::replace(&mut covers_on, enabled);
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
                            let error =
                                import_user_cover(dirs.as_ref(), &game_id, &source_path, &evt_tx)
                                    .err();
                            let _ = evt_tx
                                .send(BackendEvent::CoverImportFinished { game_id, error });
                        }
                        BackendCommand::DecodeCover {
                            cache_key,
                            game_id,
                            path,
                        } => {
                            pausa::esperar();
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

        Self {
            cmd_tx,
            evt_rx,
            #[cfg(test)]
            fetch_enabled: seen_by_tests,
        }
    }
}

/// Atiende los lanzamientos y devuelve las demás órdenes para el otro hilo.
fn run_launch_command(
    command: BackendCommand,
    evt_tx: &Sender<BackendEvent>,
    vigente: &Arc<AtomicU64>,
) -> Option<BackendCommand> {
    let mut partida = None;
    let mut lanzamiento = None;
    let mut ventanas = None;
    let (game_id, (ok, message)) = match command {
        BackendCommand::LaunchGame {
            turno,
            game_id,
            title,
            source,
            install_dir,
            exe_path,
            steam_app_id,
            store_id,
            reparto,
        } => {
            // Desde aquí el juego anterior ya no mueve la ventana.
            vigente.store(turno, Ordering::SeqCst);
            lanzamiento = Some(turno);
            let exe = exe_path.as_deref().filter(|exe| {
                opens_directly(
                    &source,
                    install_dir.as_deref(),
                    exe,
                    &title,
                    &store_id,
                    store_paths::epic_installs,
                )
            });
            let steam = steam_app_id.filter(|id| *id > 0 && source == GameSource::Steam);
            // Antes de abrirlo, para distinguir lo que ya estaba abierto.
            let seguimiento = Seguimiento::preparar(
                install_dir.as_deref(),
                steam,
                exe.is_some_and(Path::exists),
            );
            let open = |opciones: &[String], entorno: &copias::Entorno| {
                open_game(
                    &title, &source, install_dir.as_deref(), exe, steam_app_id, &store_id, opciones, entorno,
                )
            };
            let idioma = crate::idioma::actual();
            let opened = match &reparto {
                // Las opciones de un handler son de cada copia: una sola se abre como siempre.
                None => open(&[], &Vec::new()).map(|(hijo, message)| (hijo.into_iter().collect(), message)),
                Some(reparto) => copias::sin_programa(idioma, &title, source.label(), exe)
                    .and_then(|()| {
                        let pantallas = crate::views::split_editor::connected_screens();
                        let opciones = copias::opciones(idioma, reparto, install_dir.as_deref(), exe)?;
                        copias::abrir_copias(idioma, &game_id, &title, reparto, pantallas, opciones, |opciones, entorno| match open(opciones, entorno)? {
                            (Some(hijo), _) => Ok(hijo),
                            // El programa desapareció entre una copia y otra.
                            (None, _) => Err(crate::idioma::dividida::sin_programa_que_abrir(idioma, &title)),
                        })
                    })
                    .map(|copias| {
                        ventanas = Some((copias.acomodo, copias.aviso));
                        (copias.hijos, copias.mensaje)
                    }),
            };
            let result = match opened {
                Ok((hijos, message)) => {
                    partida = Some((turno, seguimiento.con_hijos(hijos)));
                    (true, message)
                }
                Err(message) => (false, message),
            };
            (game_id, result)
        }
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
        turno: lanzamiento,
        game_id: game_id.clone(),
        ok,
        message,
    });
    // Después del resultado: los avisos del juego llegan siempre detrás.
    if let Some((turno, seguimiento)) = partida {
        if let Some((ventanas, aviso)) = ventanas {
            let (avisos, vigente) = (evt_tx.clone(), Arc::clone(vigente));
            let game_id = game_id.clone();
            let sigue = move || vigente.load(Ordering::SeqCst) == turno;
            let resultado = acomodo::acomodar(ventanas.para(game_id.clone(), aviso), sigue, move |bien, mensaje| {
                let game_id = game_id.clone();
                avisos.send(BackendEvent::Acomodo { turno, game_id, bien, mensaje }).is_ok()
            });
            if let Err(pendiente) = resultado {
                let _ = evt_tx.send(BackendEvent::AcomodoPendiente(pendiente));
            }
        }
        let evt_tx = evt_tx.clone();
        vigia::vigilar(seguimiento, turno, Arc::clone(vigente), move |estado, rastro| {
            evt_tx.send(BackendEvent::Partida {
                turno,
                game_id: game_id.clone(),
                estado,
                fecha: crate::historial::ahora(),
                rastro: rastro.clone(),
            }).is_ok()
        });
    }
    None
}

/// Guarda la imagen elegida por el usuario y la muestra. El error distingue lo que falló.
fn import_user_cover(
    dirs: Option<&(PathBuf, PathBuf)>,
    game_id: &str,
    source_path: &Path,
    evt_tx: &Sender<BackendEvent>,
) -> Result<(), String> {
    let idioma = crate::idioma::actual();
    let (data_dir, cache_dir) = dirs.ok_or_else(|| {
        crate::idioma::tablero::BRIDGE_SIN_CARPETA_CARATULA
            .get(idioma)
            .to_owned()
    })?;
    import_permanent_cover(data_dir, game_id, source_path).map_err(|error| match error {
        CoverFetchError::Io(error) => {
            crate::idioma::tablero::bridge_caratula_guardar_error(idioma, &error.to_string())
        }
        CoverFetchError::TooLarge => {
            crate::idioma::tablero::BRIDGE_IMAGEN_GRANDE.get(idioma).to_owned()
        }
        _ => crate::idioma::tablero::BRIDGE_IMAGEN_INVALIDA.get(idioma).to_owned(),
    })?;
    if show_cover((data_dir, cache_dir), game_id, None, true, evt_tx) {
        Ok(())
    } else {
        Err(crate::idioma::tablero::BRIDGE_MINIATURA_FALLO.get(idioma).to_owned())
    }
}

/// Prepara la miniatura de la portada guardada (o de `other`, si no hay) y la manda a la
/// interfaz. Con el bloqueo del juego: una descarga no pisa la miniatura de una importación.
fn show_cover(
    (data_dir, cache_dir): (&Path, &Path),
    game_id: &str,
    other: Option<&Path>,
    renew: bool,
    evt_tx: &Sender<BackendEvent>,
) -> bool {
    pausa::esperar();
    // La miniatura se rehace sola: si otra ventana retiene el bloqueo, se muestra igual.
    with_cover_lock(data_dir, game_id, |_| {
        if renew {
            let _ = fs::remove_file(thumbnails::thumbnail_path(cache_dir, game_id));
        }
        let saved = find_permanent_cover(data_dir, game_id);
        let cover = saved.as_deref().or(other);
        let Some(thumbnail_path) = thumbnails::prepare_thumbnail(cache_dir, game_id, cover) else {
            return false;
        };
        let _ = evt_tx.send(BackendEvent::CoverDecoded {
            cache_key: cover_cache::memory_cache_key(game_id, &thumbnail_path),
            game_id: game_id.to_owned(),
            image: cover_cache::decode_cover_render_image(&thumbnail_path),
        });
        let _ = evt_tx.send(BackendEvent::ThumbnailReady {
            game_id: game_id.to_owned(),
            thumbnail_path,
        });
        true
    })
}

/// La edición cuya tienda ofrece una portada oficial; si ninguna, la primera.
fn cloud_target(game: &GameCardModel) -> CloudCoverTarget {
    let targets: Vec<CloudCoverTarget> = game
        .editions
        .iter()
        .map(|edition| CloudCoverTarget {
            game_id: game.canonical_id.clone(),
            source: edition.source,
            store_id: edition.id.clone(),
            steam_app_id: edition.steam_app_id,
            manifest_cover_url: edition.cover_url.clone(),
            title: Some(edition.title.clone()),
        })
        .collect();
    let official = targets.iter().position(|target| !candidate_urls(&target.request()).is_empty());
    targets.into_iter().nth(official.unwrap_or(0)).unwrap_or_else(|| CloudCoverTarget {
        game_id: game.canonical_id.clone(),
        source: game.source,
        store_id: game.canonical_id.clone(),
        steam_app_id: None,
        manifest_cover_url: None,
        title: None,
    })
}

/// Identificadores con los que pudo guardarse antes la portada de cada juego: el suyo, cuando la
/// carpeta no llevaba huella, los de Epic que salían del título y los locales que llevaban el nombre
/// entero de la carpeta. Si dos juegos compartían
/// carpeta no se sabe de cuál es, y se deja donde está.
fn legacy_covers(games: &[GameCardModel]) -> HashMap<String, Vec<String>> {
    let mut found: Vec<(&str, String)> = Vec::new();
    // Por nombre de carpeta en el disco, que es donde dos identificadores distintos chocan.
    let mut owners: HashMap<String, HashSet<&str>> = HashMap::new();
    for game in games {
        found.push((&game.canonical_id, game.canonical_id.clone()));
        for edition in game.editions.iter().filter(|e| e.source == GameSource::EpicGames) {
            let legacy = legacy_epic_id(&edition.title);
            // Una edición sin nombre interno sigue usando ese identificador: también es su dueña.
            for name in [sanitize_cover_id(&legacy), sanitize_cover_id(&format!("id:{legacy}"))] {
                owners.entry(name).or_default().insert(&game.canonical_id);
            }
            if legacy != edition.id {
                found.push((&game.canonical_id, format!("id:{legacy}")));
                found.push((&game.canonical_id, legacy));
            }
        }
    }
    for game in games {
        for edition in game.editions.iter().filter(|e| e.source == GameSource::LocalCustom) {
            let before = edition.id.strip_prefix("local-").map(normalize_title_key).unwrap_or_default();
            if !before.is_empty() && before != game.canonical_id {
                found.push((&game.canonical_id, cover_folder_name(&before)));
            }
        }
    }
    for (game_id, legacy) in &found {
        owners.entry(sanitize_cover_id(legacy)).or_default().insert(*game_id);
    }
    // La carpeta que hoy es de un juego no se reparte a otro.
    for game in games {
        let current = cover_folder_name(&game.canonical_id);
        owners.entry(current).or_default().insert(&game.canonical_id);
    }
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for (game_id, legacy) in &found {
        if owners[&sanitize_cover_id(legacy)].len() == 1 {
            out.entry((*game_id).to_owned()).or_default().push(legacy.clone());
        }
    }
    out
}

/// Una portada del equipo que se puede usar: la elegida al escanear o, si resulta dañada, la
/// siguiente que sirva. `None` deja el juego libre para usar la oficial o su ícono.
fn usable_local_cover(data_dir: &Path, game: &GameCardModel) -> Option<PathBuf> {
    let try_cover = |cover: &PathBuf| {
        match import_scanner_cover_if_missing(data_dir, &game.canonical_id, cover) {
            Ok(stored) => Some(stored),
            // No se pudo guardar, pero la imagen sirve.
            Err(CoverFetchError::Io(_)) => Some(cover.clone()),
            Err(_) => None,
        }
    };
    let chosen = game.preferred_cover.as_ref()?;
    try_cover(chosen).or_else(|| {
        game.editions
            .iter()
            .flat_map(|edition| edition.cover_path.clone().into_iter().chain(other_local_covers(edition)))
            .filter(|cover| cover != chosen)
            .find_map(|cover| try_cover(&cover))
    })
}

fn scan_libraries(
    raw: Vec<DiscoveredGame>,
    dirs: Option<&(PathBuf, PathBuf)>,
    evt_tx: &Sender<BackendEvent>,
    fetch_enabled: &Arc<AtomicBool>,
) -> Vec<CloudCoverTarget> {
    let unified = unify_discovered_games(raw);

    let idioma = crate::idioma::actual();
    let games: Vec<GameCardModel> = unified.iter().filter_map(game_card_from_entry).collect();
    let mut status = crate::idioma::tablero::BRIDGE_ESCANEO_OK.get(idioma).to_owned();
    let Some((data_dir, cache_dir)) = dirs else {
        let icons = icon_programs(&games, |game| game.preferred_cover.is_some());
        let _ = evt_tx.send(BackendEvent::ScanCompleted { games, status });
        send_game_icons(None, icons, evt_tx);
        return Vec::new();
    };

    let mut local_covers: Vec<(String, PathBuf)> = Vec::new();
    let mut cloud_targets: Vec<CloudCoverTarget> = Vec::new();
    let legacy_covers = legacy_covers(&games);
    let mut foreign_covers = 0;

    for game in &games {
        // Comprobar una portada es decodificarla: con un juego abierto puede esperar.
        pausa::esperar();
        let id = &game.canonical_id;
        let legacy = legacy_covers.get(id).map_or(&[][..], Vec::as_slice);
        let mut permanent = find_permanent_cover(data_dir, id);
        if permanent.is_some() {
            legacy.iter().for_each(|old| finish_cover_adoption(data_dir, old, id));
        } else {
            permanent = legacy.iter().find_map(|old| adopt_permanent_cover(data_dir, old, id));
        }
        if let Some(permanent) = permanent {
            local_covers.push((id.clone(), permanent));
            let target = cloud_target(game);
            if target.manifest_cover_url.is_some() {
                cloud_targets.push(target);
            }
            continue;
        }
        match usable_local_cover(data_dir, game) {
            Some(cover) => local_covers.push((id.clone(), cover)),
            None => {
                let target = cloud_target(game);
                foreign_covers += usize::from(is_foreign_cover(&target));
                cloud_targets.push(target);
            }
        }
    }

    if foreign_covers > 0 {
        status += &crate::idioma::tablero::bridge_portadas_ajenas(idioma, foreign_covers);
    }
    let with_cover: HashSet<&str> = local_covers.iter().map(|(id, _)| id.as_str()).collect();
    let icons = icon_programs(&games, |game| with_cover.contains(game.canonical_id.as_str()));

    if evt_tx
        .send(BackendEvent::ScanCompleted { games, status })
        .is_err()
    {
        return cloud_targets;
    }

    send_game_icons(Some(cache_dir), icons, evt_tx);

    for (game_id, cover_path) in local_covers {
        if evt_tx.is_disconnected() {
            return cloud_targets;
        }
        show_cover((data_dir, cache_dir), &game_id, Some(&cover_path), false, evt_tx);
    }

    if !cloud_targets.is_empty() {
        spawn_cloud_cover_batch(
            data_dir.clone(),
            cache_dir.clone(),
            cloud_targets.clone(),
            Arc::clone(fetch_enabled),
            evt_tx.clone(),
        );
    }

    cloud_targets
}

/// El manifiesto trae una portada, pero en un servidor que no es de su tienda.
fn is_foreign_cover(target: &CloudCoverTarget) -> bool {
    target.steam_app_id.is_none()
        && target
            .manifest_cover_url
            .as_deref()
            .is_some_and(|url| !is_store_cover_url(target.source, url))
}

/// Programas de los juegos sin portada de Battle.net y de las carpetas locales: de su ícono sale el
/// dibujo de la carta.
fn icon_programs(
    games: &[GameCardModel],
    has_cover: impl Fn(&GameCardModel) -> bool,
) -> Vec<(String, PathBuf)> {
    games
        .iter()
        .filter(|game| !has_cover(game))
        .filter_map(|game| {
            let edition = game.editions.iter().find(|e| {
                matches!(e.source, GameSource::BattleNet | GameSource::LocalCustom) && e.exe_path.is_some()
            })?;
            Some((game.canonical_id.clone(), edition.exe_path.clone()?))
        })
        .collect()
}

fn send_game_icons(
    cache_dir: Option<&Path>,
    programs: Vec<(String, PathBuf)>,
    evt_tx: &Sender<BackendEvent>,
) {
    for (game_id, exe) in programs {
        pausa::esperar();
        let key = format!("juego-{game_id}");
        if let Some(icon) = store_icons::cached_icon(cache_dir, &key, &exe, store_icons::extract) {
            let icon = store_icons::render_image(icon);
            let _ = evt_tx.send(BackendEvent::GameIconReady { game_id, icon });
        }
    }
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
                if find_permanent_cover(&data_dir, &target.game_id).is_some() {
                    show_cover((&data_dir, &cache_dir), &target.game_id, None, false, &evt_tx);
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

            let Ok(fetcher) = ReqwestCoverFetcher::with_live(Arc::clone(&fetch_enabled)) else {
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
                        target.request(),
                    )
                })
                .collect();

            let dirs_for_cb = (data_dir.clone(), cache_dir.clone());
            let evt_for_cb = evt_tx.clone();
            let cfg = CoverFetchConfig {
                live: Some(fetch_enabled),
                ..Default::default()
            };

            fetch_covers_batch(
                &data_dir,
                &cache_dir,
                requests,
                cfg,
                fetcher,
                move |game_id, _| {
                    let (data_dir, cache_dir) = &dirs_for_cb;
                    show_cover((data_dir, cache_dir), &game_id, None, false, &evt_for_cb);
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
        installed: match store_paths::destination(&edition.install_dir) {
            Destination::Local(dir) => dir.is_dir(),
            // Una carpeta de red, o un enlace que lleva a ella, no se mira: vale lo que dice la tienda.
            Destination::Network => true,
            Destination::Unknown => false,
        },
        multiplayer: None,
        hours_played: None,
        last_played: None,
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
            let idioma = crate::idioma::actual();
            let app_id = steam_app_id
                .filter(|&id| id > 0)
                .or(parsed_from_id)
                .ok_or_else(|| {
                    crate::idioma::tablero::BRIDGE_STEAM_ID_INSTALAR.get(idioma).to_owned()
                })?;
            Ok(format!("steam://install/{app_id}"))
        }
        GameSource::EpicGames => {
            let clean = store_id.strip_prefix("epic-").unwrap_or(store_id);
            if !is_safe_store_id(clean) {
                return Err(
                    crate::idioma::tablero::BRIDGE_EPIC_ID_INVALIDO
                        .get(crate::idioma::actual())
                        .to_owned(),
                );
            }
            Ok(format!(
                "com.epicgames.launcher://apps/{clean}?action=install"
            ))
        }
        GameSource::GogGalaxy => {
            let clean = store_id.strip_prefix("gog-").unwrap_or(store_id);
            if !is_safe_store_id(clean) {
                return Err(
                    crate::idioma::tablero::BRIDGE_GOG_ID_INVALIDO
                        .get(crate::idioma::actual())
                        .to_owned(),
                );
            }
            Ok(format!("goggalaxy://openGameView/{clean}"))
        }
        GameSource::BattleNet => {
            let clean = store_id.strip_prefix("battlenet-").unwrap_or(store_id);
            if !is_safe_store_id(clean) {
                return Err(
                    crate::idioma::tablero::BRIDGE_BNET_ID_INVALIDO
                        .get(crate::idioma::actual())
                        .to_owned(),
                );
            }
            Ok(format!("battlenet://{clean}"))
        }
        GameSource::LocalCustom => Err(crate::idioma::tablero::BRIDGE_LOCAL_SIN_INSTALADOR
            .get(crate::idioma::actual())
            .to_owned()),
    }
}

fn install_game(
    title: &str,
    source: &GameSource,
    steam_app_id: Option<u32>,
    store_id: &str,
) -> (bool, String) {
    let idioma = crate::idioma::actual();
    match store_install_uri(source, steam_app_id, store_id) {
        Ok(uri) => open_uri(
            &uri,
            &crate::idioma::tablero::bridge_abrio_instalar(idioma, source.label(), title),
        ),
        Err(reason) => (
            false,
            crate::idioma::tablero::bridge_no_pudo_instalar(idioma, title, &reason),
        ),
    }
}

#[cfg(test)]
fn launch_game(
    title: &str,
    source: &GameSource,
    install_dir: Option<&Path>,
    exe_path: Option<&Path>,
    steam_app_id: Option<u32>,
    store_id: &str,
) -> (bool, String) {
    match open_game(title, source, install_dir, exe_path, steam_app_id, store_id, &[], &Vec::new()) {
        Ok((_, message)) => (true, message),
        Err(message) => (false, message),
    }
}

/// Abre el juego. Devuelve su proceso solo si se abrió un programa y no la tienda. `opciones` solo las
/// recibe el programa, cada una entera y sin pasar por una consola; `entorno`, también solo él.
#[allow(clippy::too_many_arguments)]
fn open_game(
    title: &str,
    source: &GameSource,
    install_dir: Option<&Path>,
    exe_path: Option<&Path>,
    steam_app_id: Option<u32>,
    store_id: &str,
    opciones: &[String],
    entorno: &copias::Entorno,
) -> Result<(Option<Child>, String), String> {
    let idioma = crate::idioma::actual();
    if let Some(exe) = exe_path {
        if exe.exists() {
            // La ruta viene de un archivo de la tienda que otro programa pudo cambiar.
            let pinned = if checks_folder(source) {
                match install_dir.map_or(Ok(None), |dir| pin_inside(dir, exe)) {
                    Ok(Some(pinned)) => Some(pinned),
                    Ok(None) => {
                        return Err(crate::idioma::tablero::bridge_fuera_de_carpeta(
                            idioma,
                            title,
                            source.label(),
                        ));
                    }
                    Err(error) => {
                        return Err(crate::idioma::tablero::bridge_no_comprobar_programa(
                            idioma,
                            title,
                            &error.to_string(),
                        ));
                    }
                }
            } else {
                None
            };
            // Se abre la ruta comprobada, no la original. `pinned` sigue vivo hasta después.
            let run = pinned.as_ref().map_or(exe, |pinned| &pinned.path);
            validate_executable(exe).and_then(|()| validate_executable(run))?;
            let parent = run.parent().unwrap_or_else(|| Path::new("."));
            return match Command::new(run).args(opciones).envs(entorno.iter().map(|(name, value)| (name, value))).current_dir(parent).spawn() {
                Ok(child) => Ok((Some(child), crate::idioma::tablero::bridge_lanzo_ok(idioma, title))),
                Err(error) => {
                    Err(crate::idioma::tablero::bridge_no_lanzo(idioma, title, &error.to_string()))
                }
            };
        }
    }

    // El escáner antepone la tienda al identificador.
    let store_id = store_id
        .strip_prefix("gog-")
        .or_else(|| store_id.strip_prefix("epic-"))
        .unwrap_or(store_id);
    let (ok, message) = match source {
        GameSource::Steam => {
            let app_id = match steam_app_id {
                Some(id) if id > 0 => id,
                _ => {
                    return Err(crate::idioma::tablero::bridge_no_lanzo_steam_id(idioma, title));
                }
            };

            open_uri(
                &format!("steam://rungameid/{app_id}"),
                &crate::idioma::tablero::bridge_abrio_steam(idioma, title),
            )
        }
        GameSource::EpicGames => {
            if !is_safe_store_id(store_id) {
                return Err(crate::idioma::tablero::bridge_no_lanzo_epic_id(idioma, title));
            }

            open_uri(
                &format!("com.epicgames.launcher://apps/{store_id}?action=launch&silent=true"),
                &crate::idioma::tablero::bridge_abrio_epic(idioma, title),
            )
        }
        GameSource::GogGalaxy => {
            if !is_safe_store_id(store_id) {
                return Err(crate::idioma::tablero::bridge_no_lanzo_gog_id(idioma, title));
            }

            open_uri(
                &format!("goggalaxy://runGame/{store_id}"),
                &crate::idioma::tablero::bridge_abrio_gog(idioma, title),
            )
        }
        GameSource::BattleNet | GameSource::LocalCustom => {
            return Err(crate::idioma::tablero::bridge_sin_ejecutable(idioma, title));
        }
    };
    if ok { Ok((None, message)) } else { Err(message) }
}

/// Tiendas cuyos programas solo se abren si están dentro de la carpeta donde instalaron el juego.
fn checks_folder(source: &GameSource) -> bool {
    matches!(source, GameSource::GogGalaxy | GameSource::EpicGames | GameSource::BattleNet)
}

/// Si el programa de una tienda se puede abrir sin pasar por ella. No, si está en la red (mirarlo ya
/// podría enviar credenciales) o si Epic tiene su lista de instalados y ese juego no aparece ahí con
/// esa carpeta.
fn opens_directly(
    source: &GameSource,
    install_dir: Option<&Path>,
    exe: &Path,
    title: &str,
    store_id: &str,
    epic_installs: impl FnOnce() -> Option<Vec<EpicInstall>>,
) -> bool {
    if !checks_folder(source) {
        return true;
    }
    if store_paths::is_network_path(exe) || install_dir.is_some_and(store_paths::is_network_path) {
        return false;
    }
    let (GameSource::EpicGames, Some(dir)) = (source, install_dir) else { return true };
    let Some(known) = epic_installs() else { return true };
    let app = store_id.strip_prefix("epic-").unwrap_or(store_id);
    // Sin `AppName` en su manifiesto, el identificador sale del título: solo queda mirar la carpeta.
    let from_title = tessel_core::scanners::legacy_epic_id(title).strip_prefix("epic-") == Some(app);
    dir.canonicalize().is_ok_and(|dir| {
        known
            .iter()
            .filter(|known| from_title || known.app.is_empty() || known.app == app)
            .any(|known| known.dir.canonicalize().is_ok_and(|known| known == dir))
    })
}

/// Si `path` queda dentro de `dir` después de resolver enlaces y `..`.
pub(crate) fn is_inside(dir: &Path, path: &Path) -> bool {
    match (dir.canonicalize(), path.canonicalize()) {
        (Ok(dir), Ok(path)) => path != dir && path.starts_with(dir),
        _ => false,
    }
}

/// Si `exe` sirve para abrir el juego instalado en `dir`, con las mismas reglas que al lanzarlo. El
/// error dice por qué no.
pub(crate) fn check_program(dir: &Path, exe: &Path) -> Result<(), String> {
    if !is_inside(dir, exe) {
        return Err(crate::idioma::tablero::bridge_programa_no_dentro(
            crate::idioma::actual(),
            &dir.display().to_string(),
        ));
    }
    validate_executable(exe)
}

/// Un programa ya comprobado. Mientras existe, Windows no deja cambiar el archivo ni mover las
/// carpetas que lo contienen; en otros sistemas solo garantiza que `path` no pasa por enlaces.
struct PinnedExe {
    path: PathBuf,
    _held: fs::File,
}

/// Sujeta el programa y comprueba que está dentro de `dir`; `None` si queda fuera.
fn pin_inside(dir: &Path, exe: &Path) -> io::Result<Option<PinnedExe>> {
    if !is_inside(dir, exe) {
        return Ok(None);
    }
    let real = exe.canonicalize()?;
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        // Los demás pueden leerlo y ejecutarlo, pero no escribirlo, borrarlo ni renombrarlo.
        const FILE_SHARE_READ: u32 = 0x1;
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, FILE_SHARE_READ);
    }
    let held = options.open(&real)?;
    // Pudo cambiar antes de sujetarlo: lo que vale es lo que se ve ahora.
    if real.canonicalize()? != real || !is_inside(dir, &real) {
        return Ok(None);
    }
    Ok(Some(PinnedExe { path: plain_path(real), _held: held }))
}

/// Quita el prefijo `\\?\` que Windows añade al resolver una ruta, porque muchos juegos no lo
/// entienden. Si sin él la ruta no lleva al mismo sitio, lo deja.
fn plain_path(real: PathBuf) -> PathBuf {
    let plain = real.to_str().and_then(|text| {
        let rest = text.strip_prefix(r"\\?\")?;
        Some(match rest.strip_prefix(r"UNC\") {
            Some(share) => PathBuf::from(format!(r"\\{share}")),
            None => PathBuf::from(rest),
        })
    });
    match plain {
        Some(plain) if plain.canonicalize().is_ok_and(|same| same == real) => plain,
        _ => real,
    }
}

fn validate_executable(path: &Path) -> Result<(), String> {
    let idioma = crate::idioma::actual();
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| crate::idioma::tablero::bridge_exe_no_leer(idioma, &error.to_string()))?;

    if !metadata.file_type().is_file() {
        return Err(crate::idioma::tablero::BRIDGE_EXE_NO_REGULAR.get(idioma).to_owned());
    }

    #[cfg(windows)]
    {
        let is_exe = path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));

        if !is_exe {
            return Err(crate::idioma::tablero::BRIDGE_EXE_EXTENSION.get(idioma).to_owned());
        }
    }

    let parent = path
        .parent()
        .ok_or_else(|| crate::idioma::tablero::BRIDGE_EXE_SIN_CARPETA.get(idioma).to_owned())?;

    if !parent.is_dir() {
        return Err(crate::idioma::tablero::BRIDGE_EXE_CARPETA_NO_EXISTE.get(idioma).to_owned());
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
        Err(error) => (
            false,
            crate::idioma::tablero::bridge_no_abrir_lanzador(
                crate::idioma::actual(),
                &error.to_string(),
            ),
        ),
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
                turno: 1,
                game_id: "a".into(),
                title: "A".into(),
                source: GameSource::LocalCustom,
                install_dir: None,
                exe_path: None,
                steam_app_id: None,
                store_id: String::new(),
                reparto: None,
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
    fn a_failed_launch_says_nothing_about_the_game_and_stops_the_previous_one() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path().join("Juego");
        fs::create_dir_all(&game).unwrap();
        // Existe, pero no es un programa: Windows no lo abre.
        let broken = game.join("juego.exe");
        fs::write(&broken, b"nada").unwrap();
        let (tx, rx) = flume::unbounded();
        let vigente = Arc::new(AtomicU64::new(0));
        for (turno, source, exe_path) in [
            (1, GameSource::GogGalaxy, Some(broken)),
            (2, GameSource::LocalCustom, None),
            (3, GameSource::Steam, None),
        ] {
            let launch = BackendCommand::LaunchGame {
                turno,
                game_id: "a".into(),
                title: "A".into(),
                source,
                install_dir: Some(game.clone()),
                exe_path,
                steam_app_id: None,
                store_id: String::new(),
                // Tampoco en pantalla dividida.
                reparto: (turno == 3).then_some(Reparto { jugadores: 2, carpeta: None }),
            };
            assert!(run_launch_command(launch, &tx, &vigente).is_none());
            // Dice cuál falló: el mismo juego se puede lanzar dos veces.
            assert!(matches!(
                rx.try_recv(),
                Ok(BackendEvent::LaunchResult { ok: false, turno: Some(who), .. }) if who == turno
            ));
            // Quien miraba el anterior ve que ya no es el suyo.
            assert_eq!(vigente.load(Ordering::SeqCst), turno);
        }
        // Instalar no es jugar: no cambia el juego que se mira.
        let install = BackendCommand::InstallGame {
            game_id: "b".into(),
            title: "B".into(),
            source: GameSource::LocalCustom,
            steam_app_id: None,
            store_id: String::new(),
        };
        run_launch_command(install, &tx, &vigente);
        assert_eq!(vigente.load(Ordering::SeqCst), 3);
        assert!(matches!(
            rx.try_recv(),
            Ok(BackendEvent::LaunchResult { ok: false, turno: None, .. })
        ));
        // Nadie sigue a un juego que no abrió: no queda ningún hilo con el canal.
        drop(tx);
        assert!(matches!(rx.recv_timeout(Duration::from_secs(5)), Err(flume::RecvTimeoutError::Disconnected)));
    }

    #[test]
    fn importing_a_cover_replaces_the_thumbnail_or_reports_the_error() {
        crate::idioma::con_idioma_global(crate::idioma::Idioma::Es, || {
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
        let mut next = bridge.evt_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(matches!(next, BackendEvent::CoverImportFinished { error: None, .. }));
        next = import(bad);
        assert!(matches!(
            next,
            BackendEvent::CoverImportFinished { error: Some(why), .. } if why.contains("esa imagen")
        ));
        });
    }

    #[test]
    fn a_saved_cover_without_a_thumbnail_is_not_called_a_bad_image() {
        crate::idioma::con_idioma_global(crate::idioma::Idioma::Es, || {
        let dir = tempfile::tempdir().unwrap();
        let good = picture(dir.path().join("buena.png"), 60, 90);
        // Un archivo donde va la carpeta de miniaturas.
        let dirs = (dir.path().join("datos"), dir.path().join("cache"));
        fs::write(&dirs.1, b"").unwrap();
        let (tx, _rx) = flume::unbounded();
        let error = import_user_cover(Some(&dirs), "a", &good, &tx).unwrap_err();
        assert!(error.contains("se guardó") && error.contains("miniatura"), "{error}");
        assert!(find_permanent_cover(&dirs.0, "a").is_some());

        // Y si lo que falla es guardar, tampoco es culpa de la imagen.
        let dirs = (dirs.1, dir.path().join("cache2"));
        let error = import_user_cover(Some(&dirs), "a", &good, &tx).unwrap_err();
        assert!(error.contains("No se pudo guardar"), "{error}");
        });
    }

    #[test]
    fn turning_covers_off_does_not_wait_for_the_scan() {
        let (release, blocked) = flume::bounded::<()>(0);
        let seen = Arc::new(AtomicBool::new(false));
        let done = Arc::clone(&seen);
        let bridge = BackendBridge::start_with_scanner(None, move || {
            let _ = blocked.recv();
            done.store(true, Ordering::SeqCst);
            Vec::new()
        });
        for on in [true, false] {
            bridge.cmd_tx.send(BackendCommand::ScanLibraries).unwrap();
            bridge.cmd_tx.send(BackendCommand::SetFetchStoreCovers(on)).unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            while bridge.fetch_enabled.load(Ordering::Relaxed) != on {
                assert!(std::time::Instant::now() < deadline, "esperó al escaneo");
                thread::sleep(Duration::from_millis(5));
            }
        }
        assert!(!seen.load(Ordering::SeqCst));
        drop(release);
    }

    #[test]
    fn a_scan_uses_the_local_folders_of_that_moment() {
        let dir = tempfile::tempdir().unwrap();
        for game in ["Uno/uno.exe", "Dos_y_medio/dos.exe"] {
            let exe = dir.path().join(game);
            fs::create_dir(exe.parent().unwrap()).unwrap();
            fs::write(exe, b"exe").unwrap();
        }
        let bridge = BackendBridge::start_scanning(None, |folders| {
            folders.iter().flat_map(|folder| tessel_core::scanners::scan_custom_folder(folder)).collect()
        });
        let mut scan = |folders: Option<Vec<PathBuf>>| {
            if let Some(folders) = folders {
                bridge.cmd_tx.send(BackendCommand::SetLocalFolders(folders)).unwrap();
            }
            bridge.cmd_tx.send(BackendCommand::ScanLibraries).unwrap();
            match bridge.evt_rx.recv_timeout(Duration::from_secs(10)).unwrap() {
                BackendEvent::ScanCompleted { games, .. } => {
                    games.into_iter().map(|game| game.title).collect::<Vec<_>>()
                }
                _ => panic!("falta el resultado del escaneo"),
            }
        };
        assert!(scan(None).is_empty());
        let added = vec![dir.path().to_path_buf(), dir.path().join("no-esta")];
        assert_eq!(scan(Some(added)), ["Dos y medio", "Uno"]);
        // Sigue en los siguientes, hasta que se quita. En el disco no cambia nada.
        assert_eq!(scan(None).len(), 2);
        assert!(scan(Some(Vec::new())).is_empty());
        assert!(dir.path().join("Uno/uno.exe").is_file());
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
                title: None,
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
        assert!(matches!(next(), BackendEvent::CoverImportFinished { error: Some(_), .. }));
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
        assert!(!launch_game("Steam", &GameSource::Steam, None, None, None, "").0);
        assert!(!launch_game("Steam", &GameSource::Steam, None, None, Some(0), "").0);
        assert!(!launch_game("Epic", &GameSource::EpicGames, None, None, None, "../game").0);
        assert!(!launch_game("Epic", &GameSource::EpicGames, None, None, None, "epic-rocket league").0);
        assert!(!launch_game("GOG", &GameSource::GogGalaxy, None, None, None, "").0);
        assert!(!launch_game("Battle.net", &GameSource::BattleNet, None, None, None, "").0);
        assert!(!launch_game("Local", &GameSource::LocalCustom, None, None, None, "").0);
    }

    #[test]
    fn store_programs_outside_their_folder_are_not_opened() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path().join("Juego");
        fs::create_dir_all(game.join("bin")).unwrap();
        fs::create_dir_all(dir.path().join("Juego 2")).unwrap();
        // Ninguno es un programa de verdad: aunque la comprobación fallara, no se abre nada.
        let exe = |path: PathBuf| {
            fs::write(&path, b"nada").unwrap();
            path
        };
        let inside = exe(game.join("bin").join("juego.exe"));
        let outside = exe(dir.path().join("otro.exe"));
        let sibling = exe(dir.path().join("Juego 2").join("juego.exe"));
        assert!(is_inside(&game, &inside));
        assert!(is_inside(&game, &game.join("bin/../bin/juego.exe")));
        assert!(!is_inside(&game, &game));

        let escaped = game.join("..").join("otro.exe");
        crate::idioma::con_idioma_global(crate::idioma::Idioma::Es, || {
        for source in [GameSource::GogGalaxy, GameSource::EpicGames] {
            for bad in [&outside, &sibling, &escaped] {
                assert!(bad.exists() && !is_inside(&game, bad));
                let (ok, why) = launch_game("X", &source, Some(&game), Some(bad), None, "x");
                assert!(!ok && why.contains("fuera de la carpeta"), "{bad:?}: {why}");
            }
            // Sin carpeta conocida tampoco.
            for unknown in [None, Some(Path::new("")), Some(Path::new("no-existe"))] {
                let (ok, why) = launch_game("X", &source, unknown, Some(&inside), None, "x");
                assert!(!ok && why.contains("fuera de la carpeta"), "{why}");
            }
        }
        });

        // Un enlace dentro de la carpeta que lleva a otra parte.
        let link = game.join("enlace");
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.path().join("Juego 2"), &link).unwrap();
        #[cfg(windows)]
        assert!(
            Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .args([&link, &dir.path().join("Juego 2")])
                .output()
                .unwrap()
                .status
                .success()
        );
        let linked = link.join("juego.exe");
        assert!(linked.is_file() && !is_inside(&game, &linked));
        assert!(pin_inside(&game, &linked).unwrap().is_none());

        // Si el enlace no sale de la carpeta, se abre la ruta verdadera y no la del enlace.
        let pinned = pin_inside(&link, &linked).unwrap().unwrap();
        assert_eq!(pinned.path.canonicalize().unwrap(), sibling.canonicalize().unwrap());
        assert!(!pinned.path.to_string_lossy().contains("enlace"), "{:?}", pinned.path);
        assert!(!pinned.path.to_string_lossy().starts_with(r"\\?\"), "{:?}", pinned.path);
    }

    #[test]
    fn unknown_or_network_programs_are_left_to_their_store() {
        let dir = tempfile::tempdir().unwrap();
        let (game, other) = (dir.path().join("Juego"), dir.path().join("Otro"));
        fs::create_dir_all(&game).unwrap();
        fs::create_dir_all(&other).unwrap();
        let exe = game.join("juego.exe");
        let install = |app: &str, dir: PathBuf| EpicInstall {
            app: app.to_owned(),
            dir,
        };
        let opens = |source, folder: &Path, exe: &Path, known: Option<Vec<EpicInstall>>| {
            opens_directly(&source, Some(folder), exe, "Otro Juego", "epic-Quail", || known)
        };
        let epic = |known| opens(GameSource::EpicGames, &game, &exe, known);
        let elsewhere = install("Quail", other);
        assert!(epic(Some(vec![
            elsewhere.clone(),
            install("Quail", game.join("../Juego"))
        ])));
        assert!(!epic(Some(vec![elsewhere.clone()])));
        // Un manifiesto sin `AppName`: el identificador es el título y decide la carpeta.
        let by_title = |known| {
            opens_directly(&GameSource::EpicGames, Some(&game), &exe, "Otro Juego", "epic-otro juego", || known)
        };
        assert!(by_title(Some(vec![install("Quail", game.clone())])));
        assert!(!by_title(Some(vec![elsewhere.clone()])));
        // La carpeta es la misma, pero ahí Epic instaló otro juego.
        assert!(!epic(Some(vec![install("Wren", game.clone())])));
        assert!(epic(Some(vec![install("", game.clone())])));
        // Sin la lista de Epic basta con que esté dentro de su carpeta; una vacía dice que no está.
        assert!(epic(None) && !epic(Some(vec![])));
        assert!(opens(
            GameSource::GogGalaxy,
            &game,
            &exe,
            Some(vec![elsewhere])
        ));
        #[cfg(windows)]
        for source in [GameSource::EpicGames, GameSource::GogGalaxy] {
            let share = Path::new(r"\\servidor.invalid\juegos");
            assert!(!opens(source, share, &share.join("a.exe"), None));
            assert!(!opens(source, &game, &share.join("a.exe"), None));
        }
        // Lo que añadió el usuario puede estar donde quiera.
        assert!(opens(
            GameSource::LocalCustom,
            &game,
            Path::new(r"\\nas\a.exe"),
            None
        ));
    }

    #[test]
    fn a_checked_program_cannot_be_swapped_before_it_opens() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path().join("Juego");
        fs::create_dir_all(game.join("bin")).unwrap();
        let exe = game.join("bin").join("juego.exe");
        // Un programa del sistema que termina solo y no hace nada.
        #[cfg(windows)]
        let harmless = Path::new(&std::env::var_os("SystemRoot").unwrap()).join(r"System32\hostname.exe");
        #[cfg(unix)]
        let harmless = ["/bin/true", "/usr/bin/true"].map(PathBuf::from).into_iter().find(|p| p.exists()).unwrap();
        fs::copy(harmless, &exe).unwrap();

        let pinned = pin_inside(&game, &exe).unwrap().unwrap();
        #[cfg(windows)]
        {
            assert!(fs::write(&exe, b"otro").is_err());
            assert!(fs::remove_file(&exe).is_err());
            assert!(fs::rename(&exe, game.join("bin").join("viejo.exe")).is_err());
            assert!(fs::rename(game.join("bin"), game.join("bin2")).is_err());
            assert!(fs::rename(&game, dir.path().join("Juego 2")).is_err());
        }
        // Y sujeto se puede abrir.
        let parent = pinned.path.parent().unwrap();
        let output = Command::new(&pinned.path).current_dir(parent).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        drop(pinned);
        // Después queda libre para que la tienda lo actualice.
        fs::rename(&game, dir.path().join("Juego 2")).unwrap();
    }

    fn picture(path: PathBuf, width: u32, height: u32) -> PathBuf {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        image::RgbImage::from_pixel(width, height, image::Rgb([200, 30, 30])).save(&path).unwrap();
        path
    }

    fn found(id: &str, title: &str, source: GameSource) -> DiscoveredGame {
        DiscoveredGame {
            id: id.to_owned(),
            title: title.to_owned(),
            source,
            install_dir: PathBuf::new(),
            exe_path: None,
            steam_app_id: None,
            cover_path: None,
            cover_url: None,
        }
    }

    /// Escanea sin red y devuelve lo que se pediría y los juegos con miniatura.
    fn scan(dirs: &(PathBuf, PathBuf), games: Vec<DiscoveredGame>) -> (Vec<CloudCoverTarget>, Vec<String>) {
        let (tx, rx) = flume::unbounded();
        let targets = scan_libraries(games, Some(dirs), &tx, &Arc::new(AtomicBool::new(false)));
        drop(tx);
        let ready = rx
            .iter()
            .filter_map(|event| match event {
                BackendEvent::ThumbnailReady { game_id, thumbnail_path } => {
                    // Una imagen horizontal se recorta: la miniatura siempre mide lo mismo.
                    assert_eq!(image::image_dimensions(thumbnail_path).unwrap(), (300, 450));
                    Some(game_id)
                }
                _ => None,
            })
            .collect();
        (targets, ready)
    }

    #[test]
    fn a_local_cover_wins_over_an_old_miss_marker() {
        use tessel_core::cover_fetch::{miss_marker_path, write_miss_marker};
        let dir = tempfile::tempdir().unwrap();
        let dirs = (dir.path().join("datos"), dir.path().join("cache"));
        let miss = miss_marker_path(&dirs.1, GameSource::Steam, "steam-3640620");
        write_miss_marker(&miss, std::time::SystemTime::now()).unwrap();
        let mut game = found("steam-3640620", "Juego", GameSource::Steam);
        game.steam_app_id = Some(3640620);
        let (targets, ready) = scan(&dirs, vec![game.clone()]);
        assert_eq!((targets.len(), ready.len()), (1, 0));

        // Steam ya guardó la suya; aquí, una horizontal.
        game.cover_path = Some(picture(dir.path().join("steam/library_header.jpg"), 460, 215));
        let (targets, ready) = scan(&dirs, vec![game]);
        assert!(targets.is_empty());
        assert_eq!(ready, ["juego"]);
    }

    #[test]
    fn a_damaged_local_cover_falls_back_to_the_official_one() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = (dir.path().join("datos"), dir.path().join("cache"));
        let bad = dir.path().join("library_capsule.jpg");
        fs::write(&bad, b"no es una imagen").unwrap();
        let mut epic = found("epic-Quail", "Juego", GameSource::EpicGames);
        epic.cover_path = Some(bad);
        let mut steam = found("steam-7", "Juego", GameSource::Steam);
        steam.steam_app_id = Some(7);
        // Epic no conoce ninguna, así que se pide la de Steam.
        let (targets, ready) = scan(&dirs, vec![epic, steam]);
        assert!(ready.is_empty());
        assert_eq!(targets.len(), 1);
        assert_eq!((targets[0].source, targets[0].store_id.as_str()), (GameSource::Steam, "steam-7"));
    }

    #[test]
    fn epic_covers_saved_with_the_old_id_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = (dir.path().join("datos"), dir.path().join("cache"));
        let saved = |id: &str| tessel_core::cover_fetch::permanent_cover_dir(&dirs.0, id);
        // Antes la carpeta no llevaba huella.
        let shared = tessel_core::cover_fetch::legacy_cover_dir(&dirs.0, "id:epic-!!!");
        let old = picture(shared.join("cover.png"), 60, 90);
        fs::write(shared.join("source.meta"), "user").unwrap();
        let first = found("epic-Quail", "!!!", GameSource::EpicGames);
        let second = found("epic-Heron", "???", GameSource::EpicGames);

        // Los dos usaban la misma carpeta: no se adivina de quién es ni se borra.
        assert!(scan(&dirs, vec![first.clone(), second]).1.is_empty());
        assert!(old.is_file());

        assert_eq!(scan(&dirs, vec![first]).1, ["id:epic-Quail"]);
        assert!(old.is_file());
        let kept = saved("id:epic-Quail");
        assert_eq!(fs::read(kept.join("cover.png")).unwrap(), fs::read(&old).unwrap());
        assert_eq!(fs::read_to_string(kept.join("source.meta")).unwrap(), "user");

        // Con letras, la carpeta sale del título y no cambia con el identificador.
        picture(saved("fortnite").join("cover.png"), 60, 90);
        let game = found("epic-Fortnite", "Fortnite", GameSource::EpicGames);
        assert_eq!(scan(&dirs, vec![game]).1, ["fortnite"]);
    }

    #[test]
    fn covers_saved_without_a_fingerprint_are_kept_if_they_have_one_owner() {
        use tessel_core::cover_fetch::{legacy_cover_dir, permanent_cover_dir};
        let dir = tempfile::tempdir().unwrap();
        let dirs = (dir.path().join("datos"), dir.path().join("cache"));
        let old = picture(legacy_cover_dir(&dirs.0, "上海").join("cover.png"), 60, 90);
        assert!(old.ends_with("portadas/game/cover.png"));
        let game = |id: &str, title: &str| found(id, title, GameSource::LocalCustom);
        let shanghai = game("local-1", "上海");

        // Con otro juego que usaba la misma carpeta, o que la usa hoy, no se sabe de quién es.
        assert!(scan(&dirs, vec![shanghai.clone(), game("local-2", "北京")]).1.is_empty());
        assert_eq!(scan(&dirs, vec![shanghai.clone(), game("local-3", "Game")]).1, ["game"]);
        assert!(!permanent_cover_dir(&dirs.0, "上海").exists());

        // Sola, la conserva; y desde entonces es suya aunque aparezca el otro.
        assert_eq!(scan(&dirs, vec![shanghai.clone()]).1, ["上海"]);
        assert!(old.is_file());
        assert_eq!(scan(&dirs, vec![shanghai, game("local-2", "北京")]).1, ["上海"]);
        // Sin procedencia se trata como puesta por el usuario.
        let meta = permanent_cover_dir(&dirs.0, "上海").join("source.meta");
        assert_eq!(fs::read_to_string(meta).unwrap(), "user");
    }

    #[test]
    fn covers_on_foreign_servers_are_counted_in_the_status() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = (dir.path().join("datos"), dir.path().join("cache"));
        let gog = |id: &str, url: &str| DiscoveredGame {
            cover_url: Some(url.to_owned()),
            ..found(id, id, GameSource::GogGalaxy)
        };
        let games = vec![
            gog("gog-1", "https://images.gog.com/a.jpg"),
            gog("gog-2", "https://example.com/a.jpg"),
            gog("gog-3", "https://cdn1.epicgames.com/a.jpg"),
        ];
        let (tx, rx) = flume::unbounded();
        scan_libraries(games, Some(&dirs), &tx, &Arc::new(AtomicBool::new(false)));
        match rx.recv().unwrap() {
            BackendEvent::ScanCompleted { status, .. } => assert!(status.ends_with(": 2"), "{status}"),
            _ => panic!("falta el resultado del escaneo"),
        }
    }

    #[test]
    fn only_battlenet_games_without_a_cover_use_their_icon() {
        let exe = |mut game: DiscoveredGame| {
            game.exe_path = Some(PathBuf::from(format!("{}.exe", game.id)));
            game_card_from_entry(&unify_discovered_games(vec![game])[0]).unwrap()
        };
        let games = [
            exe(found("battlenet-a", "A", GameSource::BattleNet)),
            exe(found("battlenet-b", "B", GameSource::BattleNet)),
            exe(found("steam-1", "C", GameSource::Steam)),
        ];
        let programs = icon_programs(&games, |game| game.canonical_id == "b");
        assert_eq!(programs, [("a".to_owned(), PathBuf::from("battlenet-a.exe"))]);
        // Un programa que ya no está no da ícono ni detiene el escaneo.
        let (tx, rx) = flume::unbounded();
        send_game_icons(None, programs, &tx);
        assert!(rx.try_recv().is_err());
    }

    #[cfg(windows)]
    #[test]
    fn a_game_in_a_network_folder_counts_as_installed_without_looking() {
        let mut game = found("epic-Quail", "Juego", GameSource::EpicGames);
        let mut installed = |dir: &str| {
            game.install_dir = PathBuf::from(dir);
            game_card_from_entry(&unify_discovered_games(vec![game.clone()])[0]).unwrap().installed
        };
        assert!(installed(r"\\servidor.invalid\juegos"));
        assert!(!installed(r"C:\no-existe\juego"));
    }

    #[test]
    fn a_linked_game_folder_is_only_followed_inside_this_computer() {
        let dir = tempfile::tempdir().unwrap();
        let link = |target: &Path, name: &str| {
            let link = dir.path().join(name);
            #[cfg(unix)]
            std::os::unix::fs::symlink(target, &link).unwrap();
            #[cfg(windows)]
            assert!(
                Command::new("cmd")
                    .args(["/C", "mklink", "/J"])
                    .args([&link, target])
                    .output()
                    .unwrap()
                    .status
                    .success()
            );
            link
        };
        let mut game = found("epic-Quail", "Juego", GameSource::EpicGames);
        let mut installed = |dir: &Path| {
            game.install_dir = dir.to_path_buf();
            game_card_from_entry(&unify_discovered_games(vec![game.clone()])[0]).unwrap().installed
        };
        let real = dir.path().join("Real");
        fs::create_dir(&real).unwrap();
        fs::write(dir.path().join("archivo"), b"x").unwrap();
        let local = link(&real, "enlace");
        assert!(installed(&real) && installed(&local));
        assert!(!installed(&dir.path().join("archivo")));
        assert!(!installed(Path::new("")));
        // Cuenta como red por cómo está escrita y no existe: si se mirara, no saldría instalado.
        #[cfg(windows)]
        {
            let gone = format!(r"\\?\GLOBALROOT\GLOBAL??\{}", dir.path().join("no").display());
            let remote = link(Path::new(&gone), "red");
            let second = link(&remote, "segundo");
            assert!(!remote.is_dir() && !second.is_dir());
            assert!(installed(&remote) && installed(&second));
        }
        fs::remove_dir(&real).unwrap();
        assert!(!installed(&local));
    }

    #[test]
    fn battlenet_only_opens_programs_inside_the_installation() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path().join("Juego");
        fs::create_dir_all(&game).unwrap();
        // No es un programa de verdad: aunque la comprobación fallara, no se abre nada.
        let outside = dir.path().join("ajeno.exe");
        fs::write(&outside, b"nada").unwrap();
        let battlenet = GameSource::BattleNet;
        crate::idioma::con_idioma_global(crate::idioma::Idioma::Es, || {
        for folder in [Some(game.as_path()), None] {
            let (ok, why) = launch_game("X", &battlenet, folder, Some(&outside), None, "battlenet-x");
            assert!(!ok && why.contains("fuera de la carpeta"), "{why}");
        }
        });
        assert!(opens_directly(
            &battlenet,
            Some(&game),
            &game.join("x.exe"),
            "",
            "",
            || None
        ));
        #[cfg(windows)]
        assert!(!opens_directly(
            &battlenet,
            Some(&game),
            Path::new(r"\\nas\a.exe"),
            "",
            "",
            || None
        ));
    }

    /// Cabecera válida y píxeles cortados.
    fn broken_picture(path: PathBuf) -> PathBuf {
        let path = picture(path, 60, 90);
        let bytes = fs::read(&path).unwrap();
        fs::write(&path, &bytes[..bytes.len() * 3 / 5]).unwrap();
        assert_eq!(image::image_dimensions(&path).unwrap(), (60, 90));
        assert!(image::open(&path).is_err());
        path
    }

    #[test]
    fn a_cover_with_damaged_pixels_gives_way_to_the_next_one() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("Steam/appcache/librarycache");
        let install = dir.path().join("Juego");
        let mut game = found("steam-7", "Juego", GameSource::Steam);
        game.steam_app_id = Some(7);
        game.install_dir = install.clone();
        game.cover_path = Some(broken_picture(cache.join("7_library_600x900.png")));
        let saved = |name: &str, game: &DiscoveredGame| {
            let dirs = (dir.path().join(name), dir.path().join(format!("{name}-cache")));
            let (targets, ready) = scan(&dirs, vec![game.clone()]);
            assert_eq!(targets.is_empty(), !ready.is_empty());
            find_permanent_cover(&dirs.0, "juego").map(|path| fs::read(path).unwrap())
        };
        assert_eq!(saved("nada", &game), None);
        // De la peor a la mejor. La traducida vertical va antes que la horizontal.
        for (name, path, width) in [
            ("propia", install.join("poster.jpg"), 61),
            ("horizontal", cache.join("7_header.jpg"), 62),
            ("traducida", cache.join("7_library_600x900_spanish.jpg"), 63),
        ] {
            let next = picture(path, width, 90);
            assert_eq!(saved(name, &game), Some(fs::read(next).unwrap()), "{name}");
        }
        // Otra edición también puede tener una buena.
        let mut epic = found("epic-Quail", "Juego", GameSource::EpicGames);
        epic.cover_path = Some(broken_picture(dir.path().join("Epic/cover.png")));
        let dirs = (dir.path().join("dos"), dir.path().join("dos-cache"));
        assert_eq!(scan(&dirs, vec![epic, game]).1, ["juego"]);
    }

    #[test]
    fn an_unreadable_cover_leaves_the_game_free_for_its_icon() {
        let dir = tempfile::tempdir().unwrap();
        let mut game = found("battlenet-a", "A", GameSource::BattleNet);
        // La carpeta de datos es un archivo: no se puede guardar nada en ella.
        let data = dir.path().join("datos");
        fs::write(&data, b"").unwrap();
        let mut cover = |path: PathBuf| {
            game.cover_path = Some(path);
            let card = game_card_from_entry(&unify_discovered_games(vec![game.clone()])[0]).unwrap();
            usable_local_cover(&data, &card)
        };
        assert_eq!(cover(dir.path().join("no.png")), None);
        assert_eq!(cover(dir.path().to_path_buf()), None);
        assert_eq!(cover(broken_picture(dir.path().join("rota.png"))), None);
        // Esta sirve y solo falló al guardarse.
        let good = picture(dir.path().join("buena.png"), 60, 90);
        assert_eq!(cover(good.clone()), Some(good));
    }

    #[test]
    fn an_edition_that_keeps_the_title_id_also_owns_the_old_folder() {
        use tessel_core::cover_fetch::{legacy_cover_dir, permanent_cover_dir};
        let dir = tempfile::tempdir().unwrap();
        let dirs = (dir.path().join("datos"), dir.path().join("cache"));
        // `epic-上海` y `epic-北京` se guardaban en la misma carpeta.
        let old = picture(legacy_cover_dir(&dirs.0, "epic-上海").join("cover.png"), 60, 90);
        assert_eq!(old, legacy_cover_dir(&dirs.0, "epic-北京").join("cover.png"));
        let renamed = found("epic-Quail", "上海", GameSource::EpicGames);
        // Sin nombre interno, este sigue usando el identificador que sale del título.
        let keeps = found("epic-北京", "北京", GameSource::EpicGames);
        assert_eq!(legacy_epic_id(&keeps.title), keeps.id);
        assert!(scan(&dirs, vec![renamed.clone(), keeps]).1.is_empty());
        assert!(!permanent_cover_dir(&dirs.0, "上海").exists());
        // Sin nadie más, se conserva.
        assert_eq!(scan(&dirs, vec![renamed]).1, ["上海"]);
        assert!(old.is_file());
    }

    #[test]
    fn a_local_game_keeps_its_cover_when_its_title_is_cleaned() {
        use tessel_core::cover_fetch::permanent_cover_dir;
        for (id, before, title) in [
            ("local-oceanbase2.v0.2.site.com", "oceanbase2v02sitecom", "OceanBase 2"),
            ("local-上海.v1.0", "上海v10", "上海"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let dirs = (dir.path().join("datos"), dir.path().join("cache"));
            let old = picture(permanent_cover_dir(&dirs.0, before).join("cover.png"), 60, 90);
            let game = found(id, title, GameSource::LocalCustom);
            let key = normalize_title_key(title);
            assert_eq!(scan(&dirs, vec![game.clone()]).1, [key.as_str()]);
            assert!(permanent_cover_dir(&dirs.0, &key).join("cover.png").is_file() && old.is_file());

            // Si esa carpeta hoy es de otro juego, no se toca.
            fs::remove_dir_all(permanent_cover_dir(&dirs.0, &key)).unwrap();
            let other = found("steam-1", before, GameSource::Steam);
            assert_eq!(scan(&dirs, vec![game, other]).1, [before]);
        }
    }

    #[test]
    fn the_next_scan_finishes_an_adoption_cut_in_half() {
        use tessel_core::cover_fetch::{legacy_cover_dir, permanent_cover_dir};
        let dir = tempfile::tempdir().unwrap();
        let dirs = (dir.path().join("datos"), dir.path().join("cache"));
        let old = picture(legacy_cover_dir(&dirs.0, "上海").join("cover.png"), 60, 90);
        fs::write(old.with_file_name("source.meta"), "scanner").unwrap();
        let new = permanent_cover_dir(&dirs.0, "上海");
        fs::create_dir_all(&new).unwrap();
        fs::copy(&old, new.join("cover.png")).unwrap();
        assert_eq!(scan(&dirs, vec![found("local-1", "上海", GameSource::LocalCustom)]).1, ["上海"]);
        assert_eq!(fs::read_to_string(new.join("source.meta")).unwrap(), "scanner");
        assert!(old.is_file());
    }
}
