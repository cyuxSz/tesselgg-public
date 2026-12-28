#![forbid(unsafe_code)]

pub mod ambientes;
pub mod bridge;
pub mod collections;
pub mod fonts;
pub mod fallos;
mod handlers;
mod historial;
pub mod idioma;
pub mod locales;
mod mandos;
pub mod perf;
pub mod perfiles;
mod segundo_plano;
pub mod settings;
pub mod state;
pub mod teso;
pub mod views;

use std::{
    io,
    path::{Path, PathBuf},
};

use gpui_kit::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use segundo_plano::relevo::Motivo;
use state::{
    AppStores, AudioPrivacyStore, CatalogStore, ControllerStore, DockState, DockStyle, GameSource,
    SessionStore,
};
use views::{EstadoVentana, Lugar, LugarVentana};

pub(crate) fn window_hwnd(window: &Window) -> Option<isize> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupView {
    Biblioteca,
    BibliotecaBusqueda,
    BibliotecaCargando,
    ColeccionSteam,
    ColeccionSteamTarjeta,
    ColeccionSteamTodos,
    /// «Todos» con las tarjetas delgadas.
    ColeccionSteamDelgado,
    ColeccionSteamDock,
    ColeccionSteamTarjetaDetalles,
    AmbienteAurora,
    AmbienteRetro,
    AmbienteVaporwave,
    Handlers,
    Mods,
    Amigos,
    AmigosCargando,
    AmigosAgregar,
    Doctor,
    Mandos,
    ModosSorpresa,
    ModosVotacion,
    DockVacio,
    DockLleno,
    Audio,
    Ajustes,
    /// Ajustes con el selector de ambientes abierto.
    AjustesAmbientes,
    /// Ajustes con el aviso de la primera carpeta de juegos.
    AjustesLocales,
    /// El selector de ambientes con el resultado de una acción encima.
    AjustesAviso,
    Filtros,
    Sofa,
    /// El modo sofá con el tablero completo.
    SofaTablero,
    /// Editor de «Tu Teso» en una de sus pestañas: `teso` o `teso-<pestaña>`.
    Teso(u8),
    /// Todos los animales, mandos y tamaños.
    TesoHoja,
    /// Los perfiles, con uno de sus diálogos: `perfiles` o `perfiles-<diálogo>`. Los diálogos solo
    /// tienen datos de muestra.
    Perfiles(u8),
    /// Tablero completo con los perfiles de cada asiento a la vista.
    DockPerfiles,
    /// Editor de Vista dividida: `dividida-<caso>`, siempre con pantallas de muestra.
    Dividida(u8),
    /// `tablero-<estilo>-<tamaño>-<jugadores>`, siempre con juegos de muestra.
    Tablero {
        style: DockStyle,
        dock: DockState,
        players: u8,
    },
}

impl StartupView {
    fn from_name(name: &str) -> Self {
        match name {
            "biblioteca-busqueda" => Self::BibliotecaBusqueda,
            "biblioteca-cargando" => Self::BibliotecaCargando,
            "coleccion-steam" => Self::ColeccionSteam,
            "coleccion-steam-tarjeta" => Self::ColeccionSteamTarjeta,
            "coleccion-steam-todos" => Self::ColeccionSteamTodos,
            "coleccion-steam-delgado" => Self::ColeccionSteamDelgado,
            "coleccion-steam-dock" => Self::ColeccionSteamDock,
            "coleccion-steam-tarjeta-detalles" => Self::ColeccionSteamTarjetaDetalles,
            "ambiente-aurora" => Self::AmbienteAurora,
            "ambiente-retro" => Self::AmbienteRetro,
            "ambiente-vaporwave" => Self::AmbienteVaporwave,
            "handlers" => Self::Handlers,
            "mods" => Self::Mods,
            "amigos" => Self::Amigos,
            "amigos-cargando" => Self::AmigosCargando,
            "amigos-agregar" => Self::AmigosAgregar,
            "doctor" => Self::Doctor,
            "mandos" => Self::Mandos,
            "modos-sorpresa" => Self::ModosSorpresa,
            "modos-votacion" => Self::ModosVotacion,
            "dock-vacio" => Self::DockVacio,
            "dock-lleno" => Self::DockLleno,
            "audio" => Self::Audio,
            "ajustes" => Self::Ajustes,
            "ajustes-ambientes" => Self::AjustesAmbientes,
            "ajustes-locales" => Self::AjustesLocales,
            "ajustes-aviso" => Self::AjustesAviso,
            "filtros" => Self::Filtros,
            "sofa" => Self::Sofa,
            "sofa-tablero" => Self::SofaTablero,
            "teso" => Self::Teso(0),
            "teso-hoja" => Self::TesoHoja,
            "dock-perfiles" => Self::DockPerfiles,
            _ => Self::teso_from_name(name)
                .or_else(|| Self::perfiles_from_name(name))
                .or_else(|| Self::dividida_from_name(name))
                .or_else(|| Self::board_from_name(name))
                .unwrap_or(Self::Biblioteca),
        }
    }

    fn teso_from_name(name: &str) -> Option<Self> {
        let pestana = name.strip_prefix("teso-")?;
        let i = views::teso::PESTANAS.iter().position(|p| *p == pestana)?;
        Some(Self::Teso(i as u8))
    }

    fn perfiles_from_name(name: &str) -> Option<Self> {
        let dialogo = match name.strip_prefix("perfiles")? {
            "" => "",
            resto => resto.strip_prefix('-').filter(|dialogo| !dialogo.is_empty())?,
        };
        let i = views::teso::DIALOGOS.iter().position(|d| *d == dialogo)?;
        Some(Self::Perfiles(i as u8))
    }

    fn dividida_from_name(name: &str) -> Option<Self> {
        let sample = name.strip_prefix("dividida-")?;
        let i = views::split_editor::SAMPLES.iter().position(|(name, _)| *name == sample)?;
        Some(Self::Dividida(i as u8))
    }

    fn board_from_name(name: &str) -> Option<Self> {
        let mut parts = name.strip_prefix("tablero-")?.split('-');
        let style = match parts.next()? {
            "mesa" => DockStyle::Mesa,
            "bandeja" => DockStyle::Bandeja,
            "lateral" => DockStyle::Lateral,
            "libro" => DockStyle::Libro,
            _ => return None,
        };
        let dock = match parts.next()? {
            "pequeno" => DockState::Pequeno,
            "completo" => DockState::Completo,
            _ => return None,
        };
        let players = match parts.next()? {
            "1" => 1,
            "4" => 4,
            "8" => 8,
            _ => return None,
        };
        parts.next().is_none().then_some(Self::Tablero {
            style,
            dock,
            players,
        })
    }

    /// Las vistas del tablero y de Vista dividida traen su juego de muestra aunque falte `--demo`.
    fn needs_samples(self) -> bool {
        matches!(self, Self::Tablero { .. } | Self::Dividida(_))
    }

    /// Vistas de captura que fuerzan un tema o sirven para probar: no deben pisar los ajustes guardados.
    fn overrides_theme(self) -> bool {
        matches!(
            self,
            Self::ColeccionSteamTarjeta
                | Self::ColeccionSteamTarjetaDetalles
                | Self::ColeccionSteamDelgado
                | Self::AmbienteAurora
                | Self::AmbienteRetro
                | Self::AmbienteVaporwave
                | Self::Sofa
                | Self::SofaTablero
                | Self::Teso(_)
                | Self::TesoHoja
                | Self::Dividida(_)
                | Self::Tablero { .. }
        )
    }

    fn nav_section(self, demo: bool) -> state::NavSection {
        let section = match self {
            Self::Handlers => state::NavSection::Handlers,
            Self::Mods => state::NavSection::Mods,
            Self::Amigos | Self::AmigosCargando | Self::AmigosAgregar => state::NavSection::Amigos,
            Self::Doctor => state::NavSection::Doctor,
            Self::Mandos => state::NavSection::Mandos,
            _ => state::NavSection::Bibliotecas,
        };
        if section.available(demo) {
            section
        } else {
            state::NavSection::Bibliotecas
        }
    }
}

/// Carpetas de datos, portadas y rásteres.
type StorageDirs = (PathBuf, PathBuf, PathBuf);

const TEMP_DIR_ATTEMPTS: usize = 16;

pub(crate) const PORTABLE: &str = "--portable";

/// Pide la carpeta de datos junto al programa sin tener que poner la marca.
pub(crate) fn pidio_portable() -> bool {
    std::env::args_os().skip(1).any(|arg| arg == PORTABLE)
}

fn resolve_user_storage_dirs() -> Option<StorageDirs> {
    let exe = std::env::current_exe().ok();
    storage_dirs(
        exe.as_deref().and_then(Path::parent),
        pidio_portable(),
        tessel_platform::user_dirs(),
    )
}

/// Abre las carpetas estables y sus ajustes. Si no hay, la sesión es temporal: avisa y no guarda
/// ajustes. Sin carpetas (`None`) no se lee ni escribe nada en disco.
fn open_storage(
    stable: Option<StorageDirs>,
    temp_base: &Path,
) -> (Option<StorageDirs>, settings::Loaded) {
    if let Some(dirs) = stable {
        let loaded = settings::load(&dirs.0);
        return (Some(dirs), loaded);
    }
    let idioma = idioma::Idioma::default();
    let random_name = || format!("tesselgg-{:032x}", rand::random::<u128>());
    let (dirs, notice) = match create_private_dir(temp_base, random_name) {
        Ok(temp) => (
            Some(with_cache(temp.join("data"), temp.join("cache"))),
            idioma::general::SESION_TEMPORAL.get(idioma).to_owned(),
        ),
        Err(error) => (
            None,
            idioma::general::sesion_temporal_sin_carpeta(idioma, &error.to_string()),
        ),
    };
    let loaded = settings::Loaded {
        theme: Default::default(),
        notice: Some(notice),
        writable: false,
    };
    (dirs, loaded)
}

/// Crea una carpeta nueva solo para este usuario. Nunca acepta una que ya exista (ni un enlace):
/// en la carpeta temporal compartida la podría haber preparado otra persona.
fn create_private_dir(base: &Path, mut name: impl FnMut() -> String) -> io::Result<PathBuf> {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    for _ in 0..TEMP_DIR_ATTEMPTS {
        let dir = base.join(name());
        match builder.create(&dir) {
            Ok(()) => return Ok(dir),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

fn with_cache(data: PathBuf, cache: PathBuf) -> StorageDirs {
    (data, cache.join("cover-cache"), cache.join("raster"))
}

/// La carpeta portable si se pidió o existe su marca; si no, la del usuario. `None` si no hay ninguna.
fn storage_dirs(
    exe_dir: Option<&Path>,
    portable: bool,
    user: Option<tessel_platform::UserDirs>,
) -> Option<StorageDirs> {
    use tessel_core::portable_mode::{StoragePaths, PORTABLE_MARKER_FILE};

    match exe_dir.filter(|dir| portable || dir.join(PORTABLE_MARKER_FILE).is_file()) {
        Some(dir) => {
            let portable = StoragePaths::resolve(dir, true, None).ok()?;
            Some(with_cache(portable.root_dir, portable.cache_dir))
        }
        None => user.map(|dirs| with_cache(dirs.data, dirs.cache)),
    }
}

fn startup_view_from_process() -> (StartupView, (f32, f32)) {
    let name = std::env::args()
        .find_map(|arg| arg.strip_prefix("--vista=").map(str::to_owned))
        .or_else(|| std::env::var("TESSEL_VISTA").ok())
        .unwrap_or_else(|| "biblioteca".to_owned());
    let (name, size) = split_window_size(&name);
    (StartupView::from_name(name), size)
}

const WINDOW_SIZE: (f32, f32) = (1280., 800.);

/// `--vista=<nombre>+<ancho>x<alto>` abre la ventana con ese tamaño, para las capturas. Un tamaño
/// que no se entiende o no cabe en ninguna pantalla no cuenta.
fn split_window_size(name: &str) -> (&str, (f32, f32)) {
    let Some((view, size)) = name.split_once('+') else {
        return (name, WINDOW_SIZE);
    };
    let size = size.split_once('x').and_then(|(w, h)| {
        let side = |text: &str| text.parse::<u16>().ok().filter(|v| (400..=8000).contains(v));
        Some((side(w)?.into(), side(h)?.into()))
    });
    (view, size.unwrap_or(WINDOW_SIZE))
}

/// `--ambiente=<id>`, `--ambiente=<id>:claro` u `:oscuro`: para capturas y para probar un archivo.
/// No se guarda.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ForcedAtmosphere {
    id: ambientes::AmbienteId,
    dark: Option<bool>,
}

impl ForcedAtmosphere {
    fn from_arg(value: &str) -> Option<Self> {
        let (id, dark) = match value.split_once(':') {
            None => (value, None),
            Some((id, "claro")) => (id, Some(false)),
            Some((id, "oscuro")) => (id, Some(true)),
            Some(_) => return None,
        };
        let id = ambientes::AmbienteId::new(id).ok()?;
        Some(Self { id, dark })
    }

    fn apply(&self, theme: &mut state::ThemeAtmosphereStore) {
        theme.atmosphere = self.id.clone();
        theme.dark_mode = self.dark.unwrap_or(theme.dark_mode);
    }
}

/// Los juegos de muestra solo existen con `--demo`; sin él se anuncia el primer escaneo.
fn catalog_for_startup(demo: bool, idioma: idioma::Idioma) -> CatalogStore {
    if demo {
        return CatalogStore::with_samples(idioma);
    }
    let mut catalog = CatalogStore::default();
    catalog.begin_scan(idioma);
    catalog
}

/// Los mandos y jugadores de muestra solo existen con `--demo`. Una `--vista` puede traer
/// juegos de muestra, pero nunca mandos que no están conectados.
fn session_for_startup(explicit_demo: bool) -> SessionStore {
    let mut session = SessionStore::default();
    if explicit_demo {
        session.seat_samples();
    }
    session
}

/// La app que vuelve después de un juego.
struct Vuelta {
    motivo: Motivo,
    /// Puede ponerse delante sin quitarle el foco a otro programa.
    activar: bool,
    lugar: Option<Lugar>,
    /// El juego, si sigue abierto.
    partida: Option<segundo_plano::relevo::Partidas>,
    /// Cómo quedaron las ventanas de sus copias.
    ventanas: Option<segundo_plano::acomodo::Cedido>,
}

impl Vuelta {
    fn recibir(motivo: Motivo) -> Self {
        let lugar = segundo_plano::relevo::recibir();
        let activar = match motivo {
            Motivo::Pedida => true,
            Motivo::Termino => tessel_win32_ffi::background_window::focus_is_free(),
            Motivo::SinIcono => false,
        };
        // Van en las líneas siguientes: se leen después de `lugar` y en este orden.
        let partida = segundo_plano::relevo::recibir();
        Self { motivo, activar, lugar, partida, ventanas: segundo_plano::relevo::recibir() }
    }

    fn ventana(&self) -> Option<LugarVentana> {
        self.lugar.as_ref()?.ventana
    }

    /// Enseña la ventana sin ponerla delante.
    fn mostrar_detras(motivo: Motivo, ventana: Option<LugarVentana>, hwnd: isize) {
        use tessel_win32_ffi::background_window::{self, Place};
        let place = ventana
            .and_then(|ventana| ventana.pixeles)
            .map(|[left, top, right, bottom]| Place { left, top, right, bottom });
        let maximizada = ventana.is_some_and(|ventana| ventana.estado != EstadoVentana::Normal);
        if motivo == Motivo::SinIcono {
            background_window::show_minimized(hwnd);
            // Minimizada no se dibuja, y es el primer dibujo el que la descubre.
            tessel_win32_ffi::window_ops::set_window_cloaked(hwnd, false);
        } else if maximizada {
            background_window::show_maximized(hwnd, place);
        } else {
            background_window::show(hwnd, place, false, false);
        }
    }
}

/// Prepara la app para irse mientras se juega: guarda todo y apunta dónde estaba el usuario. `None` si
/// ahora se perdería algo.
fn preparar_relevo(
    view: &Entity<views::MainWindow>,
    writer: &settings::SettingsWriter,
    stores: &AppStores,
    ventana: AnyWindowHandle,
    place: Option<tessel_win32_ffi::background_window::Place>,
    cx: &mut App,
) -> Option<segundo_plano::relevo::Regreso> {
    let mut lugar = view.read(cx).lugar(cx)?;
    let bounds = ventana.update(cx, |_, window, _| window.window_bounds()).ok()?;
    let pixeles = place.map(|place| [place.left, place.top, place.right, place.bottom]);
    lugar.ventana = Some(LugarVentana::de(bounds, pixeles));
    writer.flush(stores.theme_atmosphere.read(cx).clone()).ok()?;
    stores.perfiles.read(cx).terminar().ok()?;
    Some(segundo_plano::relevo::Regreso {
        lugar: serde_json::to_string(&lugar).ok()?,
        historial: stores.catalog.read(cx).historial.clave(),
    })
}

/// Abierta sin pedir nada especial. Una vista de captura o de prueba siempre abre su propia ventana.
fn is_plain_start(args: impl IntoIterator<Item = String>, forced_view: bool) -> bool {
    !forced_view
        && !args.into_iter().any(|arg| {
            arg == "--demo" || arg.starts_with("--vista=") || arg.starts_with("--ambiente=")
        })
}

pub fn run_app() {
    if segundo_plano::relevo::vigilar_si_toca(|| resolve_user_storage_dirs().map(|(data_dir, ..)| data_dir)) {
        return;
    }
    perf::init_process_start();
    let vuelta = Motivo::de_argumentos(std::env::args().skip(1)).map(Vuelta::recibir);
    let stable = resolve_user_storage_dirs();
    if let Some((data_dir, ..)) = &stable {
        fallos::vigilar(data_dir, fallos::Parte::App);
    }
    // Escondida junto al reloj con estos mismos datos: se muestra esa y no se abre otra.
    if let Some((data_dir, ..)) = &stable
        && vuelta.is_none()
        && is_plain_start(std::env::args().skip(1), std::env::var_os("TESSEL_VISTA").is_some())
        && (segundo_plano::mostrar_la_escondida(data_dir) || segundo_plano::traer_la_abierta(data_dir))
    {
        return;
    }
    let (startup_view, window_size) = startup_view_from_process();
    let explicit_demo = std::env::args().any(|arg| arg == "--demo");
    let demo = startup_view.needs_samples() || explicit_demo;
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::base::init(cx);
            views::bind_keys(cx);
            fonts::register(cx);

            // En una sesión temporal no se confirma un guardado que se perdería al cerrar.
            let collections_dir = stable.as_ref().map(|(data_dir, ..)| data_dir.clone());
            let (storage, mut settings) = open_storage(stable, &std::env::temp_dir());
            let initial_idioma = settings.theme.idioma;
            idioma::fijar_actual(initial_idioma);

            if let Some((data_dir, ..)) = &storage {
                ambientes::carga::usar_carpeta(ambientes::carga::carpeta(data_dir));
            }
            let forced = std::env::args()
                .find_map(|arg| ForcedAtmosphere::from_arg(arg.strip_prefix("--ambiente=")?));
            if let Some(forced) = &forced {
                forced.apply(&mut settings.theme);
            }
            let atmospheres = ambientes::carga::recargar(initial_idioma);
            settings.notice = [
                settings.notice,
                atmospheres.aviso_si_falta(&settings.theme.atmosphere, initial_idioma),
            ]
            .into_iter()
            .flatten()
            .reduce(|all, notice| format!("{all}\n{notice}"));
            if !demo && let Some(file) = collections_dir.as_deref().and_then(fallos::ultimo) {
                let notice = idioma::fallos::se_cerro(initial_idioma, &file.display().to_string());
                settings.notice = Some(settings.notice.map_or(notice.clone(), |all| format!("{all}\n{notice}")));
            }

            let catalog = cx.new(|_| {
                let mut catalog = catalog_for_startup(demo, initial_idioma);
                catalog.historial = historial::Historial::abrir(collections_dir.as_deref(), demo);
                catalog.capture_only = startup_view.needs_samples() && !explicit_demo;
                catalog
            });
            let session = cx.new(|_| {
                let mut session = session_for_startup(explicit_demo);
                session.notice = settings.notice;
                session
            });
            let audio_privacy = cx.new(|_| AudioPrivacyStore::with_defaults());
            let controller = cx.new(|_| ControllerStore::default());
            let adopcion = settings.writable.then(|| perfiles::Adopcion {
                teso: settings.theme.teso.clone(),
                mapeo: settings.theme.seat_profile(0),
            });
            let perfiles = open_profiles(
                explicit_demo,
                collections_dir.as_deref().filter(|_| !startup_view.overrides_theme()),
                adopcion,
                &settings.theme.teso,
                initial_idioma,
                &session,
                cx,
            );
            let theme_atmosphere = cx.new(|_| settings.theme);
            let theme_for_games = theme_atmosphere.clone();
            let own_data = collections_dir.clone();
            let split_dir = split_dir(collections_dir.as_deref(), demo, startup_view);
            let mut settings_writer = None;
            if let Some((data_dir, ..)) = &storage
                && settings.writable
                && !startup_view.overrides_theme()
                && forced.is_none()
            {
                let writer = keep_settings(&theme_atmosphere, &session, data_dir.clone(), cx);
                settings_writer = Some(writer);
            }
            let collections = collections::open(
                collections_dir.as_deref(),
                collections::previous_file().as_deref(),
                initial_idioma,
            );
            if let Some(notice) = &collections.notice {
                session.update(cx, |session, _| session.add_notice(notice));
            }
            let (bridge_dirs, raster_dir) = match storage {
                Some((data, covers, raster)) => (Some((data, covers)), Some(raster)),
                None => (None, None),
            };

            // Al cerrar se espera al hilo de los mandos, que detiene toda vibración.
            let closing = controller.clone();
            cx.on_app_quit(move |cx| {
                closing.update(cx, |controller, _| controller.reader = None);
                async {}
            })
            .detach();

            let stores = AppStores {
                catalog: catalog.clone(),
                session: session.clone(),
                audio_privacy: audio_privacy.clone(),
                controller: controller.clone(),
                theme_atmosphere,
                perfiles,
                collections: std::rc::Rc::new(collections),
                split_dir,
                nav_section: startup_view.nav_section(explicit_demo),
            };

            perf::watch_memory(cx);
            teso::imagenes::arrancar(cx);
            ambientes::imagenes::arrancar(cx);
            let (raster_dispatcher, raster_rx) = bridge::raster_cache::start_raster_workers(raster_dir);
            views::artwork::attach_raster_dispatcher(raster_dispatcher);

            let initial_theme = stores.theme_atmosphere.read(cx).clone();
            views::artwork::set_static_mode_hint(initial_theme.reduce_motion);
            views::artwork::set_dark_mode_hint(initial_theme.dark_mode);
            let initial_palette = initial_theme.palette();

            let bridge = bridge::BackendBridge::start(bridge_dirs);
            let command_tx = bridge.cmd_tx.clone();
            let event_rx = bridge.evt_rx.clone();

            views::artwork::attach_cover_bridge(command_tx.clone());

            let catalog_for_rasters = catalog.clone();
            cx.spawn(async move |cx| {
                while let Ok(first) = raster_rx.recv_async().await {
                    let mut batch = vec![first];
                    while let Ok(more) = raster_rx.try_recv() {
                        batch.push(more);
                    }
                    let _ = cx.update(|app| {
                        for res in batch {
                            views::artwork::insert_raster_result(res);
                        }
                        catalog_for_rasters.update(app, |_, cx| {
                            cx.notify();
                        });
                    });
                }
            })
            .detach();

            let startup_tx = command_tx.clone();
            let initial_fetch_covers = stores.theme_atmosphere.read(cx).fetch_store_covers;
            let initial_folders = locales::rutas(stores.theme_atmosphere.read(cx));
            let demo_cloud_targets: Vec<bridge::CloudCoverTarget> = views::u7_data::GAMES
                .iter()
                .filter(|g| demo && !g.installed && g.store == "steam")
                .filter_map(|g| {
                    let app_id = views::u7_data::steam_app_id_for_u7(g.id)?;
                    Some(bridge::CloudCoverTarget {
                        game_id: g.id.to_owned(),
                        source: GameSource::Steam,
                        store_id: app_id.to_string(),
                        steam_app_id: Some(app_id),
                        manifest_cover_url: None,
                        title: None,
                    })
                })
                .collect();

            cx.spawn(async move |cx| {
                while let Ok(event) = event_rx.recv_async().await {
                    cx.update(|app| match event {
                        bridge::BackendEvent::ScanCompleted { games, status } => {
                            perf::mark_catalog_ready(games.len());
                            catalog.update(app, |catalog, cx| {
                                catalog.finish_scan(games, status);
                                cx.notify();
                            });
                        }
                        bridge::BackendEvent::ThumbnailReady {
                            game_id,
                            thumbnail_path,
                        } => {
                            views::artwork::register_game_thumbnail(
                                &game_id,
                                thumbnail_path.clone(),
                            );
                            catalog.update(app, |catalog, cx| {
                                if let Some(game) = catalog
                                    .games
                                    .iter_mut()
                                    .find(|game| game.canonical_id == game_id)
                                {
                                    std::rc::Rc::make_mut(game).thumbnail_path = Some(thumbnail_path);
                                }
                                cx.notify();
                            });
                        }
                        bridge::BackendEvent::CoverDecoded {
                            cache_key,
                            game_id: _,
                            image,
                        } => {
                            views::artwork::insert_decoded_cover(cache_key, image);
                            catalog.update(app, |_, cx| {
                                cx.notify();
                            });
                        }
                        bridge::BackendEvent::StoreLogoReady { source, images } => {
                            views::store_logo::insert_store_logo(source, images);
                            catalog.update(app, |_, cx| cx.notify());
                        }
                        bridge::BackendEvent::GameIconReady { game_id, icon } => {
                            views::artwork::insert_game_icon(game_id, icon);
                            catalog.update(app, |_, cx| cx.notify());
                        }
                        bridge::BackendEvent::CoverLoading { game_id, loading } => {
                            views::artwork::set_cover_loading(&game_id, loading);
                            catalog.update(app, |_, cx| {
                                cx.notify();
                            });
                        }
                        bridge::BackendEvent::AudioDevicesUpdated { devices } => {
                            audio_privacy.update(app, |audio, cx| {
                                audio.available_outputs = devices;
                                cx.notify();
                            });
                        }
                        bridge::BackendEvent::LaunchResult {
                            turno,
                            game_id,
                            ok,
                            message,
                        } => {
                            if let Some(turno) = turno.filter(|_| !ok) {
                                controller
                                    .update(app, |controller, _| controller.launch_failed(turno));
                            }
                            let selected = catalog.read(app).selected_game_id.clone();
                            session.update(app, |session, cx| {
                                session.finish_launch(selected.as_deref(), &game_id, ok, message);
                                cx.notify();
                            });
                        }
                        bridge::BackendEvent::AcomodoPendiente(pendiente) => {
                            pendiente.en_fondo(app.background_executor());
                        }
                        // El de un lanzamiento anterior ya no dice nada del juego de ahora.
                        bridge::BackendEvent::Acomodo { turno, .. }
                            if turno != segundo_plano::turno(app) => {}
                        bridge::BackendEvent::Acomodo { game_id, bien, mensaje, .. } => {
                            if !bien {
                                segundo_plano::avisar(&mensaje, app);
                            }
                            let selected = catalog.read(app).selected_game_id.clone();
                            session.update(app, |session, cx| {
                                session.finish_arranging(selected.as_deref(), &game_id, bien, mensaje);
                                cx.notify();
                            });
                        }
                        bridge::BackendEvent::Partida { turno, game_id, estado, fecha, rastro } => {
                            if turno == segundo_plano::turno(app) {
                                catalog.update(app, |catalog, cx| {
                                    if catalog.historial.aviso(turno, &game_id, estado, fecha) {
                                        catalog.aplicar_historial();
                                        cx.notify();
                                    }
                                });
                            }
                            controller.update(app, |controller, cx| {
                                controller.game_changed(turno, estado);
                                cx.notify();
                            });
                            let on_launch = theme_for_games.read(app).on_launch;
                            let termino = segundo_plano::aviso(turno, estado, rastro, on_launch, app);
                            session.update(app, |session, cx| {
                                if termino {
                                    session.game_ended();
                                }
                                cx.notify();
                            });
                        }
                        bridge::BackendEvent::CoverImportFinished { game_id, error } => {
                            session.update(app, |session, cx| {
                                session.finish_cover(game_id, error);
                                cx.notify();
                            });
                        }
                    });
                }
            })
            .detach();

            let options = WindowOptions {
                window_bounds: Some(
                    vuelta.as_ref().and_then(|vuelta| vuelta.ventana()?.bounds()).unwrap_or_else(|| {
                        let tamano = size(px(window_size.0), px(window_size.1));
                        WindowBounds::Windowed(Bounds::centered(None, tamano, cx))
                    }),
                ),
                titlebar: Some(TitlebarOptions {
                    title: Some("TesselGG".into()),
                    // La app dibuja su propia barra; ver `render_window_controls`.
                    appears_transparent: true,
                    ..Default::default()
                }),
                window_background: WindowBackgroundAppearance::Opaque,
                // Más chica ya no cabe la barra de secciones entera.
                window_min_size: Some(size(px(640.), px(480.))),
                show: false,
                ..Default::default()
            };

            let relevo_permitido = own_data.is_some()
                && is_plain_start(std::env::args().skip(1), std::env::var_os("TESSEL_VISTA").is_some());
            let detras = vuelta
                .as_ref()
                .filter(|vuelta| !vuelta.activar)
                .map(|vuelta| (vuelta.motivo, vuelta.ventana()));
            let vuelve = vuelta.is_some();
            let termino = vuelta.as_ref().is_some_and(|vuelta| vuelta.motivo == segundo_plano::relevo::Motivo::Termino);
            let (lugar, partida, ventanas) =
                vuelta.map_or((None, None, None), |vuelta| (vuelta.lugar, vuelta.partida, vuelta.ventanas));
            let open_task = gpui_kit::open_window(options, cx, move |window, cx| {
                warn_before_closing(settings_writer.clone(), &stores, window, cx);
                segundo_plano::conectar(own_data.as_deref(), window, cx);
                if relevo_permitido {
                    segundo_plano::dejarse_encontrar(cx);
                }
                let jugando = partida.is_some();
                if let Some(partida) = partida {
                    let catalog = stores.catalog.clone();
                    segundo_plano::retomar(partida, move |clave, fin, app| {
                        catalog.update(app, |catalog, cx| {
                            if catalog.historial.terminar_relevo(clave, fin) {
                                catalog.aplicar_historial();
                                cx.notify();
                            }
                        });
                    }, cx);
                }
                window.set_background_appearance(WindowBackgroundAppearance::Opaque);
                if let Some(hwnd) = window_hwnd(window) {
                    tessel_win32_ffi::window_ops::apply_window_theme(
                        hwnd,
                        initial_palette.is_dark(),
                        initial_palette.bg,
                        initial_palette.ink,
                    );
                    tessel_win32_ffi::window_ops::set_window_cloaked(hwnd, true);
                }

                let view = cx.new(|cx| {
                    views::MainWindow::new_with_startup(
                        stores.clone(),
                        command_tx.clone(),
                        startup_view,
                        cx,
                    )
                });
                if let Some(lugar) = lugar {
                    view.update(cx, |view, cx| view.volver_a(lugar, cx));
                }
                // Después de `volver_a`, que repone lo que decía el tablero.
                if termino {
                    stores.session.update(cx, |session, _| session.game_ended());
                }
                if let Some(ventanas) = ventanas {
                    let (session, catalog) = (stores.session.clone(), stores.catalog.clone());
                    let decir = move |juego: &str, bien, texto, cx: &mut App| {
                        let selected = catalog.read(cx).selected_game_id.clone();
                        session.update(cx, |session, cx| {
                            session.finish_arranging(selected.as_deref(), juego, bien, texto);
                            cx.notify();
                        });
                    };
                    segundo_plano::retomar_ventanas(ventanas, jugando, decir, cx);
                }
                if let Some(writer) = settings_writer.filter(|_| relevo_permitido) {
                    let (view, ventana) = (view.clone(), Window::window_handle(window));
                    segundo_plano::permitir_relevo(
                        move |place, cx| preparar_relevo(&view, &writer, &stores, ventana, place, cx),
                        cx,
                    );
                }
                if let Some((motivo, sitio)) = detras
                    && let Some(hwnd) = window_hwnd(window)
                {
                    // Fuera de esta actualización: Windows avisa a la ventana antes de volver.
                    cx.spawn(async move |_| Vuelta::mostrar_detras(motivo, sitio, hwnd)).detach();
                    return view;
                }
                // Activa la ventana mientras está oculta por DWMWA_CLOAK para que GPUI dibuje y
                // presente el primer frame opaco antes de mostrarla al usuario.
                window.activate_window();
                view
            });

            // Arranca el precalentamiento de portadas visibles y el escaneo de bibliotecas justo
            // tras abrir la ventana para no competir con la inicialización D3D11 ni el primer frame.
            cx.spawn(async move |cx| {
                let abierta = open_task.await.is_ok();
                if vuelve && abierta {
                    segundo_plano::relevo::ya_volvi();
                }
                let _ = cx.update(|_| {
                    views::artwork::preheat_visible_startup_rasters(
                        &initial_palette,
                        demo,
                    );
                });
                let _ = startup_tx
                    .send_async(bridge::BackendCommand::SetFetchStoreCovers(
                        initial_fetch_covers,
                    ))
                    .await;
                // Antes del escaneo, para que las incluya.
                let _ = startup_tx
                    .send_async(bridge::BackendCommand::SetLocalFolders(initial_folders))
                    .await;
                // El modo de muestra es el de las capturas de referencia: nunca lleva logos ajenos.
                if !demo {
                    let _ = startup_tx
                        .send_async(bridge::BackendCommand::LoadStoreLogos)
                        .await;
                    let _ = startup_tx
                        .send_async(bridge::BackendCommand::ScanLibraries)
                        .await;
                }
                let _ = startup_tx
                    .send_async(bridge::BackendCommand::RefreshAudioDevices)
                    .await;
                if !demo_cloud_targets.is_empty() {
                    let _ = startup_tx
                        .send_async(bridge::BackendCommand::FetchCloudCovers(demo_cloud_targets))
                        .await;
                }
            })
            .detach();
        });
}

/// Dónde se guardan los acomodos de Vista dividida. Las muestras no leen ni escriben los del usuario.
fn split_dir(data_dir: Option<&Path>, demo: bool, view: StartupView) -> Option<PathBuf> {
    data_dir.filter(|_| !demo && !view.overrides_theme()).map(Path::to_owned)
}

/// Abre los perfiles en otro hilo. Sin una carpeta estable no hay perfiles, y los de muestra solo
/// existen con `--demo`.
fn open_profiles(
    demo: bool,
    data_dir: Option<&Path>,
    adopcion: Option<perfiles::Adopcion>,
    teso: &teso::Teso,
    idioma: idioma::Idioma,
    session: &Entity<SessionStore>,
    cx: &mut App,
) -> Entity<perfiles::PerfilesStore> {
    let (store, respuestas) = match data_dir {
        _ if demo => (perfiles::PerfilesStore::de_muestra(teso, idioma), None),
        None => (perfiles::PerfilesStore::sin_carpeta(), None),
        Some(dir) => perfiles::PerfilesStore::abrir(profile_dirs(dir, adopcion), idioma),
    };
    let store = cx.new(|_| store);
    let Some(respuestas) = respuestas else {
        return store;
    };
    let (perfiles, session) = (store.clone(), session.clone());
    cx.spawn(async move |cx| {
        while let Ok(respuesta) = respuestas.recv_async().await {
            cx.update(|app| {
                let aviso = perfiles.update(app, |perfiles, cx| {
                    cx.notify();
                    perfiles.recibir(respuesta)
                });
                if let Some(aviso) = aviso {
                    session.update(app, |session, cx| {
                        session.add_notice(&aviso);
                        cx.notify();
                    });
                }
            });
        }
    })
    .detach();
    let closing = store.clone();
    cx.on_app_quit(move |cx| {
        // La ventana ya avisó al cerrarse; esto cubre las demás formas de salir.
        if let Err(error) = closing.read(cx).terminar() {
            eprintln!("{error}");
        }
        async {}
    })
    .detach();
    store
}

/// La misma carpeta y la misma migración que el lanzador anterior.
fn profile_dirs(data_dir: &Path, adopcion: Option<perfiles::Adopcion>) -> perfiles::Carpetas {
    perfiles::Carpetas {
        perfiles: data_dir.join("profiles"),
        anterior: Some(tessel_core::profile_migration::legacy_profiles_dir()),
        adopcion,
    }
}

/// Guarda el tema al cambiar y al cerrar, y avisa si no se pudo.
fn keep_settings(
    theme: &Entity<state::ThemeAtmosphereStore>,
    session: &Entity<SessionStore>,
    dir: PathBuf,
    cx: &mut App,
) -> settings::SettingsWriter {
    let (writer, errors) = settings::SettingsWriter::start(dir);
    let on_change = writer.clone();
    cx.observe(theme, move |theme, cx| on_change.save(theme.read(cx).clone()))
        .detach();
    let theme = theme.clone();
    let on_quit = writer.clone();
    cx.on_app_quit(move |cx| {
        // La ventana ya avisó al cerrarse; esto cubre las demás formas de salir.
        if let Err(error) = on_quit.flush(theme.read(cx).clone()) {
            eprintln!("{error}");
        }
        async {}
    })
    .detach();
    let session = session.clone();
    cx.spawn(async move |cx| {
        while let Ok(error) = errors.recv_async().await {
            cx.update(|app| {
                session.update(app, |session, cx| {
                    session.notice = Some(error);
                    cx.notify();
                })
            });
        }
    })
    .detach();
    writer
}

/// Guarda antes de cerrar la ventana. Si no se puede, la deja abierta una vez para avisar.
fn warn_before_closing(
    writer: Option<settings::SettingsWriter>,
    stores: &AppStores,
    window: &Window,
    cx: &App,
) {
    let theme = stores.theme_atmosphere.clone();
    let perfiles = stores.perfiles.clone();
    let session = stores.session.clone();
    window.on_window_should_close(cx, move |_, cx| {
        let current = theme.read(cx).clone();
        let idioma = current.idioma;
        let settings = writer.as_ref().map_or(Ok(()), |writer| writer.flush(current));
        let flushed = settings.and(perfiles.read(cx).terminar());
        let shown = session.read(cx).visible_notice();
        let Some(notice) = settings::closing_notice(flushed, shown, idioma) else {
            return true;
        };
        session.update(cx, |session, cx| {
            session.notice_first(notice);
            cx.notify();
        });
        // «Salir» desde el ícono: el aviso no se vería con la ventana escondida.
        segundo_plano::mostrar_si_oculta(cx);
        false
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use state::NavSection;

    #[::core::prelude::v1::test]
    fn samples_need_the_demo_flag() {
        let real = catalog_for_startup(false, idioma::Idioma::En);
        assert!(real.games.is_empty() && real.is_scanning && !real.demo);
        let demo = catalog_for_startup(true, idioma::Idioma::En);
        assert_eq!(demo.games.len(), 14);
        assert!(!demo.is_scanning && demo.demo);
    }

    #[::core::prelude::v1::test]
    fn only_a_plain_start_wakes_the_hidden_window() {
        let plain = |args: &[&str], forced| is_plain_start(args.iter().map(|arg| (*arg).to_owned()), forced);
        assert!(plain(&[], false) && plain(&["--otra-cosa"], false));
        for arg in ["--demo", "--vista=ajustes", "--ambiente=Anime"] {
            assert!(!plain(&[arg], false), "{arg}");
        }
        assert!(!plain(&[], true));
    }

    #[::core::prelude::v1::test]
    fn a_view_without_demo_never_invents_controllers() {
        assert!(StartupView::from_name("tablero-mesa-completo-4").needs_samples());
        let seated = |demo| {
            let session = session_for_startup(demo);
            session.seats.iter().filter(|seat| seat.device.is_some()).count()
        };
        assert_eq!(seated(false), 0);
        assert!(seated(true) > 0);
    }

    #[::core::prelude::v1::test]
    fn startup_views_work_with_and_without_demo() {
        let mods = StartupView::from_name("mods");
        assert_eq!(mods.nav_section(true), NavSection::Mods);
        assert_eq!(mods.nav_section(false), NavSection::Mods);
        for demo in [false, true] {
            assert_eq!(StartupView::from_name("doctor").nav_section(demo), NavSection::Doctor);
            assert_eq!(StartupView::from_name("amigos").nav_section(demo), NavSection::Amigos);
        }
        let handlers = StartupView::from_name("handlers");
        assert_eq!(handlers.nav_section(false), NavSection::Handlers);
        assert_eq!(handlers.nav_section(true), NavSection::Handlers);
        let pads = StartupView::from_name("mandos");
        assert_eq!(pads.nav_section(false), NavSection::Mandos);
        let add = StartupView::from_name("amigos-agregar");
        assert_eq!(add, StartupView::AmigosAgregar);
        assert_eq!(add.nav_section(true), NavSection::Amigos);
        assert_eq!(add.nav_section(false), NavSection::Amigos);
        let picker = StartupView::from_name("ajustes-ambientes");
        assert_eq!(picker, StartupView::AjustesAmbientes);
        assert!(!picker.overrides_theme());
        for (name, expected) in [
            ("ajustes", ("ajustes", WINDOW_SIZE)),
            ("ajustes+800x600", ("ajustes", (800., 600.))),
            ("ajustes+1900x1000", ("ajustes", (1900., 1000.))),
            ("ajustes+", ("ajustes", WINDOW_SIZE)),
            ("ajustes+800", ("ajustes", WINDOW_SIZE)),
            ("ajustes+0x600", ("ajustes", WINDOW_SIZE)),
            ("ajustes+-800x600", ("ajustes", WINDOW_SIZE)),
            ("", ("", WINDOW_SIZE)),
        ] {
            assert_eq!(split_window_size(name), expected, "{name}");
        }
        // Fuerza un ancho de tarjetas: no puede guardarse encima del elegido.
        let slim = StartupView::from_name("coleccion-steam-delgado");
        assert_eq!(slim, StartupView::ColeccionSteamDelgado);
        assert!(slim.overrides_theme());
    }

    #[::core::prelude::v1::test]
    fn an_atmosphere_can_be_forced_for_one_session() {
        let read = |value| ForcedAtmosphere::from_arg(value).map(|f| (f.id.as_str().to_owned(), f.dark));
        assert_eq!(read("Anime"), Some(("Anime".to_owned(), None)));
        assert_eq!(read("Celuloide:claro"), Some(("Celuloide".to_owned(), Some(false))));
        assert_eq!(read("mio:oscuro"), Some(("mio".to_owned(), Some(true))));
        for bad in ["", ":claro", "../x", "Anime:gris", "Anime:claro:oscuro"] {
            assert_eq!(read(bad), None, "{bad}");
        }
        let mut theme = state::ThemeAtmosphereStore::default();
        ForcedAtmosphere::from_arg("Anime").unwrap().apply(&mut theme);
        assert!(theme.dark_mode && theme.atmosphere.as_str() == "Anime");
    }

    #[::core::prelude::v1::test]
    fn board_views_cover_every_combination_without_saving() {
        for (style_name, style) in [
            ("mesa", DockStyle::Mesa),
            ("bandeja", DockStyle::Bandeja),
            ("lateral", DockStyle::Lateral),
            ("libro", DockStyle::Libro),
        ] {
            for (size, dock) in [("pequeno", DockState::Pequeno), ("completo", DockState::Completo)] {
                for players in [1, 4, 8] {
                    let view = StartupView::from_name(&format!("tablero-{style_name}-{size}-{players}"));
                    assert_eq!(view, StartupView::Tablero { style, dock, players });
                    assert!(view.overrides_theme() && view.needs_samples());
                }
            }
        }
        for name in ["tablero-mesa", "tablero-mesa-pequeno-3", "tablero-otro-pequeno-1", "tablero-mesa-completo-8-x"] {
            assert_eq!(StartupView::from_name(name), StartupView::Biblioteca, "{name}");
        }
        assert_eq!(StartupView::from_name("dock-lleno"), StartupView::DockLleno);
        assert!(!StartupView::DockLleno.needs_samples());
    }

    #[::core::prelude::v1::test]
    fn teso_views_work_without_demo_and_never_save() {
        let pestanas = views::teso::PESTANAS;
        let vistas = [("teso".to_owned(), StartupView::Teso(0)), ("teso-hoja".to_owned(), StartupView::TesoHoja)]
            .into_iter()
            .chain((0..pestanas.len()).map(|i| (format!("teso-{}", pestanas[i]), StartupView::Teso(i as u8))));
        for (name, view) in vistas {
            assert_eq!(StartupView::from_name(&name), view);
            assert!(view.overrides_theme() && !view.needs_samples());
            assert_eq!(view.nav_section(false), NavSection::Bibliotecas);
        }
        assert_eq!(StartupView::from_name("teso-otro"), StartupView::Biblioteca);
    }

    #[::core::prelude::v1::test]
    fn split_views_bring_their_samples_and_never_touch_the_saved_layouts() {
        let names = ["1p2", "2p4", "3p8", "tomado", "borde", "adaptada", "sin-monitores"];
        assert_eq!(views::split_editor::SAMPLES.map(|(name, _)| name), names);
        let data = Path::new("datos");
        for (i, name) in names.iter().enumerate() {
            let view = StartupView::from_name(&format!("dividida-{name}"));
            assert_eq!(view, StartupView::Dividida(i as u8));
            assert!(view.overrides_theme() && view.needs_samples());
            assert_eq!(split_dir(Some(data), false, view), None);
        }
        for bad in ["dividida", "dividida-", "dividida-4p9"] {
            assert_eq!(StartupView::from_name(bad), StartupView::Biblioteca, "{bad}");
        }
        let normal = StartupView::Biblioteca;
        assert_eq!(split_dir(Some(data), false, normal), Some(data.to_owned()));
        assert_eq!(split_dir(Some(data), true, normal), None);
        assert_eq!(split_dir(None, false, normal), None);
    }

    #[::core::prelude::v1::test]
    fn profile_views_open_each_dialog() {
        for (i, dialogo) in views::teso::DIALOGOS.iter().enumerate() {
            let name = if dialogo.is_empty() { "perfiles".to_owned() } else { format!("perfiles-{dialogo}") };
            assert_eq!(StartupView::from_name(&name), StartupView::Perfiles(i as u8));
        }
        assert!(!StartupView::Perfiles(0).needs_samples() && !StartupView::Perfiles(0).overrides_theme());
        for bad in ["perfiles-", "perfiles-otro", "perfilesquitar"] {
            assert_eq!(StartupView::from_name(bad), StartupView::Biblioteca, "{bad}");
        }
    }

    #[::core::prelude::v1::test]
    fn profiles_live_in_the_same_folder_as_the_older_launcher() {
        let exe = tempfile::tempdir().unwrap();
        let marker = tessel_core::portable_mode::PORTABLE_MARKER_FILE;
        std::fs::write(exe.path().join(marker), b"").unwrap();
        let (data, ..) = storage_dirs(Some(exe.path()), false, None).unwrap();
        let older = tessel_core::portable_mode::StoragePaths::resolve(exe.path(), false, None).unwrap();
        assert_eq!(profile_dirs(&data, None).perfiles, older.profiles_dir);
    }

    #[::core::prelude::v1::test]
    fn storage_prefers_the_portable_folder() {
        let dir = tempfile::tempdir().unwrap();
        let user = tessel_platform::UserDirs {
            data: dir.path().join("usuario"),
            cache: dir.path().join("cache"),
        };
        let (data, covers, _) = storage_dirs(Some(dir.path()), false, Some(user.clone())).unwrap();
        assert_eq!(data, user.data);
        assert_eq!(covers, user.cache.join("cover-cache"));

        let asked = storage_dirs(Some(dir.path()), true, Some(user.clone())).unwrap();
        let marker = tessel_core::portable_mode::PORTABLE_MARKER_FILE;
        std::fs::write(dir.path().join(marker), b"").unwrap();
        let found = storage_dirs(Some(dir.path()), false, Some(user)).unwrap();
        assert_eq!(asked, found);
        let (data, covers, _) = found;
        assert_eq!(data, dir.path().join("TesselGG_Data"));
        assert!(covers.starts_with(&data));
    }

    #[::core::prelude::v1::test]
    fn without_a_stable_folder_the_session_is_temporary() {
        let base = tempfile::tempdir().unwrap();
        assert!(storage_dirs(Some(base.path()), false, None).is_none());

        let (first, settings) = open_storage(None, base.path());
        assert!(!settings.writable);
        let temporary = idioma::general::SESION_TEMPORAL.get(idioma::Idioma::default());
        assert_eq!(settings.notice.unwrap(), temporary);
        let (second, _) = open_storage(None, base.path());
        let (first, second) = (first.unwrap(), second.unwrap());
        assert!(first.0.starts_with(base.path()) && first.0.parent().unwrap().is_dir());
        assert_ne!(first.0, second.0);
    }

    #[::core::prelude::v1::test]
    fn without_a_temporary_folder_nothing_touches_the_disk() {
        let base = tempfile::tempdir().unwrap();
        let blocked = base.path().join("archivo");
        std::fs::write(&blocked, b"").unwrap();
        let (dirs, settings) = open_storage(None, &blocked);
        assert!(dirs.is_none() && !settings.writable);
        let notice = settings.notice.unwrap();
        let temporary = idioma::general::SESION_TEMPORAL.get(idioma::Idioma::default());
        assert!(notice.starts_with(temporary) && notice.len() > temporary.len());
        assert_eq!(std::fs::read_dir(base.path()).unwrap().count(), 1);
    }

    #[::core::prelude::v1::test]
    fn a_taken_name_is_never_reused() {
        let base = tempfile::tempdir().unwrap();
        std::fs::create_dir(base.path().join("ajena")).unwrap();
        std::fs::write(base.path().join("archivo"), b"").unwrap();
        let mut names = ["ajena", "archivo", "libre"].into_iter().map(str::to_owned);
        let dir = create_private_dir(base.path(), || names.next().unwrap()).unwrap();
        assert_eq!(dir, base.path().join("libre"));

        let mut attempts = 0;
        let error = create_private_dir(base.path(), || {
            attempts += 1;
            "ajena".to_owned()
        })
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(attempts, TEMP_DIR_ATTEMPTS);
    }

    #[cfg(unix)]
    #[::core::prelude::v1::test]
    fn the_temporary_folder_is_private_and_ignores_links() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let base = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        symlink(target.path(), base.path().join("enlace")).unwrap();
        symlink("no-existe", base.path().join("roto")).unwrap();
        let mut names = ["enlace", "roto", "libre"].into_iter().map(str::to_owned);
        let dir = create_private_dir(base.path(), || names.next().unwrap()).unwrap();
        assert_eq!(dir, base.path().join("libre"));
        let mode = std::fs::metadata(dir).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
}
