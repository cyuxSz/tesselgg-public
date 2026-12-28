#![forbid(unsafe_code)]

//! Tablero de sesión: un mismo contenido en cuatro contenedores (Mesa, Bandeja, Lateral y Libro).

mod content;
mod layout;
mod motion;
mod widgets;

use std::{path::{Path, PathBuf}, rc::Rc, time::{Duration, Instant}};

use gpui_kit::{prelude::FluentBuilder, *};
use serde::{Deserialize, Serialize};

use crate::{
    bridge::{BackendCommand, Reparto},
    idioma::{Idioma, tablero as i18n},
    state::{AppStores, DockState, DockStyle, GameCardModel, LaunchState},
    views::theme::ThemePalette,
};

use tessel_core::{
    hardware::{self, Memory},
    scanners::GameSource,
    split_screen::{Layout, Monitor, SplitLayouts},
};

use super::{
    color_alpha,
    split_editor::SplitEditorView,
    u7_data::{steam_app_id_for_u7, store_id_for_u7},
};
pub use layout::{DockSpace, Panel, topbar_seats};
pub use motion::{
    DOCK_RAIL_WIDTH, DOCK_TRANSITION_MS, DOCK_WIDTH, DockWidthMotion, MULTI_TRANSITION_MS,
    MultiExpandMotion, SeatsMotion,
};
pub(super) use layout::cover_spot;
pub(super) use widgets::{KB as ICON_KEYBOARD, PAD as ICON_PAD, column, control, row};
#[cfg(test)]
pub(super) use widgets::PLAY as ICON_PLAY;
use widgets::table_shape;

/// Decide si las utilidades (Perfiles, Repetir última) van una por fila para no recortar textos.
pub fn dock_actions_need_compact(right_col_width: f32, multi: bool) -> bool {
    let needed = if multi { 336.0 } else { 224.0 };
    right_col_width < needed
}

impl LaunchMode {
    /// Al compartir se abre una sola copia, y los demás la juegan desde su equipo.
    fn for_several(self) -> bool {
        matches!(self, Self::SplitScreen | Self::CoopStream)
    }

    fn label(self, idioma: Idioma) -> &'static str {
        match self {
            Self::MultiInstance => i18n::MODO_MULTI_INSTANCIA.get(idioma),
            Self::SplitScreen => i18n::MODO_PANTALLA_DIVIDIDA.get(idioma),
            Self::CoopStream => i18n::MODO_STREAMING_P2P.get(idioma),
            Self::SoloLocal => i18n::MODO_INDIVIDUAL.get(idioma),
        }
    }
}

/// La tienda de la edición que se abre. La del juego puede ser otra, y de ella dependen las
/// comprobaciones del programa.
fn edition_source(game: &GameCardModel) -> GameSource {
    game.editions.first().map_or(game.source, |edition| edition.source)
}

/// `turno` distingue los avisos de este lanzamiento de los de uno anterior.
fn launch_command(game: &GameCardModel, turno: u64, reparto: Option<Reparto>) -> BackendCommand {
    let edition = game.editions.first();
    BackendCommand::LaunchGame {
        turno,
        game_id: game.canonical_id.clone(),
        title: game.title.clone(),
        source: edition_source(game),
        install_dir: edition.map(|edition| edition.install_dir.clone()),
        exe_path: edition.and_then(|edition| edition.exe_path.clone()),
        steam_app_id: edition.and_then(|edition| edition.steam_app_id),
        store_id: edition
            .map(|edition| edition.id.clone())
            .unwrap_or_else(|| game.canonical_id.clone()),
        reparto,
    }
}

/// Carpeta del juego de Battle.net del que no se sabe qué programa abrir: hay que preguntarlo.
fn needs_program(game: &GameCardModel) -> Option<PathBuf> {
    let edition = game.editions.first()?;
    (edition.source == GameSource::BattleNet && edition.exe_path.is_none())
        .then(|| edition.install_dir.clone())
}

/// Apunta el programa elegido solo si se puede abrir: uno no válido haría que «Reintentar» lo
/// repitiera sin volver a preguntar.
fn remember_program(game: &mut GameCardModel, install_dir: &Path, exe: PathBuf) -> Result<(), String> {
    crate::bridge::check_program(install_dir, &exe)?;
    if let Some(edition) = game.editions.first_mut() {
        edition.exe_path = Some(exe);
    }
    Ok(())
}

fn install_command(game: &GameCardModel) -> BackendCommand {
    let edition = game.editions.first();
    BackendCommand::InstallGame {
        game_id: game.canonical_id.clone(),
        title: game.title.clone(),
        source: edition_source(game),
        steam_app_id: edition
            .and_then(|e| e.steam_app_id)
            .or_else(|| steam_app_id_for_u7(&game.canonical_id)),
        store_id: edition.map(|e| e.id.clone()).unwrap_or_else(|| {
            if game.sample().is_some() {
                store_id_for_u7(&game.canonical_id).to_owned()
            } else {
                game.canonical_id.clone()
            }
        }),
    }
}

/// Dos pulsaciones más seguidas que esto son un doble clic.
const DOUBLE_PRESS: Duration = Duration::from_secs(1);

/// Si ese juego se acaba de pedir. Cada orden abre otra copia, o una más por jugador.
fn just_pressed(last: Option<&(String, Instant)>, game: &str, now: Instant) -> bool {
    last.is_some_and(|(id, at)| id == game && now.saturating_duration_since(*at) < DOUBLE_PRESS)
}

/// Sin estimar el consumo de cada juego. De la gráfica solo se conoce la capacidad.
fn memory_warning(memory: Memory, copies: u8, idioma: Idioma) -> Option<String> {
    if copies < 2 {
        return None;
    }
    let ram = memory.ram.map(|(_, free)| free).filter(|&free| free < 4 << 30);
    let vram = memory.dedicated_vram.filter(|&total| total < 2 << 30);
    i18n::aviso_memoria(idioma, copies, ram, vram)
}

/// Qué hace el botón principal del tablero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlayAction {
    Install,
    Play,
    /// Aquí no se abre: el tipo de lanzamiento no sirve en este sistema o el juego es de otro.
    Unavailable,
}

/// Para qué juego y para qué sirve ahora el botón principal del tablero.
pub(super) type PlaySubject = (String, PlayAction);

/// `split`: el tipo de lanzamiento elegido es «Pantalla dividida».
/// `ready`: ese tipo de lanzamiento sirve para varios.
fn play_action(installed: bool, multi: bool, ready: bool) -> PlayAction {
    // Mover ventanas de otro programa, y compartirlas, solo se puede en Windows.
    match (installed, multi && !(ready && cfg!(windows))) {
        (false, _) => PlayAction::Install,
        (true, true) => PlayAction::Unavailable,
        (true, false) => PlayAction::Play,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResourceBudget {
    pub ram_mb: u32,
    pub cpu_percent: u32,
}

pub fn resource_budget_for_players(player_count: u8) -> ResourceBudget {
    let players = player_count.clamp(1, 8) as u32;

    ResourceBudget {
        ram_mb: 1024 + players.saturating_sub(1) * 512,
        cpu_percent: 18 + players.saturating_sub(1) * 10,
    }
}

pub fn ram_estimate_mb(player_count: u8) -> u32 {
    resource_budget_for_players(player_count).ram_mb
}

pub fn cpu_per_instance_percent(player_count: u8) -> u32 {
    resource_budget_for_players(player_count).cpu_percent
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionRole {
    Host,
    Guest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LaunchMode {
    MultiInstance,
    SplitScreen,
    SoloLocal,
    CoopStream,
}

/// Cómo quedan el menú de tipo de lanzamiento y el tablero al volver: se cierra solo lo de encima.
fn back_from(menu: bool, dock: DockState) -> (bool, DockState) {
    (false, if menu { dock } else { dock.lower() })
}

/// Pide la pantalla de Amigos: ahí se abre la sala o se entra en la de otro.
pub(super) struct GoToFriends;

impl EventEmitter<GoToFriends> for SessionDockView {}

fn area_of(viewport: Size<Pixels>) -> (f32, f32) {
    layout::content_area(viewport.width.into(), viewport.height.into())
}

/// Lo que el tablero ocupa ahora mismo.
pub(super) fn dock_space(stores: &AppStores, viewport: Size<Pixels>, cx: &App) -> DockSpace {
    DockSpace::new(
        stores.theme_atmosphere.read(cx).dock_style,
        stores.session.read(cx).dock,
        area_of(viewport),
        stores.players(cx).into(),
    )
}

/// Dónde se suelta una carta: sobre el tablero, o donde aparecerá si está cerrado.
pub(super) fn drop_panel(stores: &AppStores, viewport: Size<Pixels>, cx: &App) -> Panel {
    layout::panel(
        stores.theme_atmosphere.read(cx).dock_style,
        stores.session.read(cx).dock == DockState::Completo,
        area_of(viewport),
        stores.players(cx).into(),
    )
}

/// RAM, hilos, modo de lanzamiento, jugadores, si estaba en grupo y si era el anfitrión.
type LastSession = (u8, u8, LaunchMode, u8, bool, bool);

/// Lo que hay que recordar del tablero para volver a él.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct LugarTablero {
    rol: SessionRole,
    lanzamiento: LaunchMode,
    ram_gb: u8,
    hilos: u8,
    /// Para «Repetir última».
    anterior: Option<LastSession>,
    perfiles: bool,
    audio: bool,
    desplazado: (f32, f32),
}

/// La miniatura del acomodo.
#[derive(Clone, Debug)]
struct Preview {
    /// Ancho entre alto de todas las pantallas juntas.
    shape: f32,
    /// Jugador y su zona: izquierda, arriba, ancho y alto, de 0 a 1.
    zones: Vec<(u8, [f32; 4])>,
}

impl Preview {
    fn of(layout: &Layout) -> Option<Self> {
        let left = layout.monitors().map(|m| m.x).min()?;
        let top = layout.monitors().map(|m| m.y).min()?;
        let w = (layout.monitors().map(|m| m.x + m.w).max()? - left).max(1) as f32;
        let h = (layout.monitors().map(|m| m.y + m.h).max()? - top).max(1) as f32;
        let zones = layout.desktop_zones().into_iter().map(|(player, zone)| {
            let (x, y) = ((zone.x - left) as f32, (zone.y - top) as f32);
            (player, [x / w, y / h, zone.w as f32 / w, zone.h as f32 / h])
        });
        Some(Self { shape: w / h, zones: zones.collect() })
    }

    /// El que se usará al jugar. Donde no se ven las pantallas, uno de muestra.
    fn read(dir: Option<&Path>, game: &str, players: u8) -> Option<Self> {
        let screens = super::split_editor::connected_screens().unwrap_or_else(|| {
            vec![Monitor { id: "muestra".into(), x: 0, y: 0, w: 1920, h: 1080, primary: true }]
        });
        let (saved, _) = SplitLayouts::open_typed(dir);
        Self::of(&saved.layout_for(game, players, &screens)?.layout)
    }
}

pub struct SessionDockView {
    stores: AppStores,
    command_tx: flume::Sender<BackendCommand>,
    pub(super) show_profiles: bool,
    /// El asiento al que se le está eligiendo perfil.
    choosing_seat: Option<usize>,
    show_changes: bool,
    scroll: ScrollHandle,
    pub(super) audio_expanded: bool,
    menu: bool,
    /// Cómo quedará la pantalla de ese juego con esos jugadores. Sin `Preview`, se está leyendo.
    preview: Option<((String, u8), Option<Preview>)>,
    preview_task: Option<Task<()>>,
    /// De cerrado a abierto.
    motion: DockWidthMotion,
    /// De pequeño a completo.
    size_motion: DockWidthMotion,
    multi_motion: MultiExpandMotion,
    seats_motion: SeatsMotion,
    /// Avance de cada asiento en este dibujado.
    seats_in: [f32; 8],
    last_selected_game_id: Option<String>,
    last_view: (DockState, DockStyle),
    /// Tamaño que se dibuja; al cerrar conserva el último.
    shown_full: bool,
    grip_from: Option<Point<Pixels>>,
    /// El asa tiene el foco del teclado.
    grip_shows_focus: bool,
    focus: FocusHandle,
    grip_focus: FocusHandle,
    play_focus: FocusHandle,
    menu_focus: FocusHandle,
    /// El botón «Acomodar pantallas»: a él vuelve el foco al cerrar el editor.
    split_focus: FocusHandle,
    split_editor: Option<Entity<SplitEditorView>>,
    /// Adonde vuelve el teclado al cerrar el tablero.
    home_focus: Option<FocusHandle>,
    previous: Option<LastSession>,
    /// El último juego que se pidió abrir o instalar, y cuándo.
    pressed: Option<(String, Instant)>,
    /// Los asientos sin mando de los que ya se avisó.
    warned: Vec<usize>,
    memory: Memory,
    memory_request: Option<(String, u8, u64)>,
    memory_task: Option<Task<()>>,
    pub role: SessionRole,
    pub launch_mode: LaunchMode,
    pub ram_gb: u8,
    pub cpu_threads: u8,
}

impl SessionDockView {
    pub(super) fn lugar(&self) -> LugarTablero {
        let desplazado = self.scroll.offset();
        LugarTablero {
            rol: self.role,
            lanzamiento: self.launch_mode,
            ram_gb: self.ram_gb,
            hilos: self.cpu_threads,
            anterior: self.previous,
            perfiles: self.show_profiles,
            audio: self.audio_expanded,
            desplazado: (desplazado.x.into(), desplazado.y.into()),
        }
    }

    /// Lo deja como estaba, ya abierto o cerrado, sin animarlo.
    pub(super) fn volver_a(&mut self, lugar: LugarTablero, cx: &App) {
        self.role = lugar.rol;
        self.launch_mode = lugar.lanzamiento;
        self.ram_gb = lugar.ram_gb;
        self.cpu_threads = lugar.hilos;
        self.previous = lugar.anterior;
        self.show_profiles = lugar.perfiles;
        self.audio_expanded = lugar.audio;
        self.scroll.set_offset(point(px(lugar.desplazado.0), px(lugar.desplazado.1)));
        let (dock, multi) = {
            let session = self.stores.session.read(cx);
            (session.dock, session.multi_mode)
        };
        let full = dock == DockState::Completo;
        self.motion = DockWidthMotion::new(dock.is_open());
        self.size_motion = DockWidthMotion::new(full);
        self.multi_motion = MultiExpandMotion::new(multi);
        self.seats_motion = SeatsMotion::new(self.stores.players(cx).into());
        self.last_view = (dock, self.stores.theme_atmosphere.read(cx).dock_style);
        self.shown_full = full;
        self.last_selected_game_id = self.stores.catalog.read(cx).selected_game_id.clone();
    }

    pub fn new(
        stores: AppStores,
        command_tx: flume::Sender<BackendCommand>,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = stores.session.read(cx).dock;
        let style = stores.theme_atmosphere.read(cx).dock_style;
        let initially_multi = stores.session.read(cx).multi_mode;
        let initial_players = stores.players(cx);
        let initial_game_id = stores.catalog.read(cx).selected_game_id.clone();
        let full = state == DockState::Completo;

        cx.observe(&stores.catalog, |this, _, cx| this.game_changed(cx))
            .detach();
        cx.observe(&stores.session, |_, _, cx| cx.notify()).detach();
        cx.observe(&stores.theme_atmosphere, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&stores.audio_privacy, |_, _, cx| cx.notify())
            .detach();
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_index(0).tab_stop(true);
        Self {
            stores,
            command_tx,
            show_profiles: false,
            choosing_seat: None,
            show_changes: false,
            scroll: ScrollHandle::new(),
            audio_expanded: false,
            menu: false,
            motion: DockWidthMotion::new(state.is_open()),
            size_motion: DockWidthMotion::new(full),
            multi_motion: MultiExpandMotion::new(initially_multi),
            seats_motion: SeatsMotion::new(initial_players.into()),
            seats_in: [1.; 8],
            last_selected_game_id: initial_game_id,
            last_view: (state, style),
            shown_full: full,
            grip_from: None,
            grip_shows_focus: false,
            focus: cx.focus_handle(),
            grip_focus: stop(cx),
            play_focus: stop(cx),
            menu_focus: stop(cx),
            split_focus: stop(cx),
            split_editor: None,
            home_focus: None,
            previous: None,
            pressed: None,
            warned: Vec::new(),
            memory: Memory::default(),
            memory_request: None,
            memory_task: None,
            role: SessionRole::Host,
            launch_mode: LaunchMode::SplitScreen,
            preview: None,
            preview_task: None,
            ram_gb: 8,
            cpu_threads: 6,
        }
    }

    pub(super) fn set_home_focus(&mut self, focus: FocusHandle) {
        self.home_focus = Some(focus);
    }

    /// Lee el acomodo en otro hilo cuando cambia el juego o los jugadores.
    fn check_preview(&mut self, cx: &mut Context<Self>) {
        let players = self.stores.players(cx);
        let game = self.stores.selected_game(cx).map(|game| game.canonical_id.clone()).unwrap_or_default();
        if players < 2 || self.preview.as_ref().is_some_and(|((g, p), _)| *g == game && *p == players) {
            return;
        }
        let dir = self.stores.split_dir.clone();
        let key = (game.clone(), players);
        // Mientras, sigue la anterior.
        let before = self.preview.take().and_then(|(_, preview)| preview);
        self.preview = Some((key, before));
        let read = cx.background_executor().spawn(async move { Preview::read(dir.as_deref(), &game, players) });
        self.preview_task = Some(cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                if let Some((_, preview)) = &mut this.preview {
                    *preview = read;
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn set_split_editor(&mut self, editor: Entity<SplitEditorView>, cx: &mut Context<Self>) {
        // Al cerrarse pudo guardar otro acomodo.
        cx.observe(&editor, |this, editor, cx| {
            if !editor.read(cx).is_open()
                && let Some((key, _)) = &mut this.preview
            {
                key.1 = 0;
                cx.notify();
            }
        })
        .detach();
        self.split_editor = Some(editor);
    }

    fn arrange_screens(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = &self.split_editor {
            let back = self.split_focus.clone();
            editor.update(cx, |editor, cx| editor.open(back, window, cx));
        }
    }

    /// Tras elegir una carta con el mando o el teclado, lo siguiente es jugar.
    pub(super) fn focus_play(&self, window: &mut Window, cx: &mut App) {
        self.play_focus.focus(window, cx);
    }

    fn palette(&self, cx: &Context<Self>) -> ThemePalette {
        let theme = self.stores.theme_atmosphere.read(cx);

        theme.palette()
    }

    /// Al cambiar de juego se olvida lo que era del anterior.
    fn game_changed(&mut self, cx: &mut Context<Self>) {
        let current = self.stores.catalog.read(cx).selected_game_id.clone();
        if current != self.last_selected_game_id {
            self.stores.session.update(cx, |session, cx| {
                session.clear_launch_unless(current.as_deref());
                cx.notify();
            });
            self.last_selected_game_id = current;
            self.menu = false;
            self.show_profiles = false;
            self.choosing_seat = None;
            self.show_changes = false;
        }
        cx.notify();
    }

    /// «Volver» y Escape: cierra el menú abierto o, sin él, baja un nivel el tablero.
    pub(super) fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (menu, state) = back_from(self.menu, self.stores.session.read(cx).dock);
        if self.menu && !menu {
            // La opción que tenía el foco desaparece con el menú.
            self.menu_focus.focus(window, cx);
        }
        self.menu = menu;
        self.set_state(state, cx);
        cx.notify();
    }

    fn set_state(&mut self, state: DockState, cx: &mut Context<Self>) {
        self.stores.session.update(cx, |session, cx| {
            session.dock = state;
            cx.notify();
        });
    }

    fn release_grip(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(from) = self.grip_from.take() else {
            return;
        };
        let moved = at - from;
        let (state, style) = self.last_view;
        let next = layout::grip_target(state, style, moved.x.into(), moved.y.into());
        self.set_state(next, cx);
    }

    fn toggle_multi(&mut self, cx: &mut Context<Self>) {
        let max = self
            .stores
            .selected_game(cx)
            .and_then(GameCardModel::max_players);
        if max == Some(1) {
            return;
        }
        self.stores.session.update(cx, |session, cx| {
            session.multi_mode = !session.multi_mode;
            if session.multi_mode && session.player_count == 1 {
                session.set_player_count(2);
            }
            cx.notify();
        });
    }

    pub(super) fn play_subject(&self, cx: &App) -> Option<PlaySubject> {
        let game = self.stores.selected_game(cx)?;
        let session = self.stores.session.read(cx);
        let action = self.action_for(game, session.group(game.max_players()), session.is_host);
        Some((game.canonical_id.clone(), action))
    }

    /// Al jugar por streaming, el invitado ve el juego que abre otro. En la misma PC no hay invitados.
    fn is_guest(&self, is_host: bool) -> bool {
        self.launch_mode == LaunchMode::CoopStream && !is_host
    }

    fn action_for(&self, game: &GameCardModel, multi: bool, is_host: bool) -> PlayAction {
        if multi && self.is_guest(is_host) {
            return PlayAction::Unavailable;
        }
        play_action(game.installed, multi, self.is_for_several())
    }

    /// Por qué no se puede abrir aquí.
    fn why_not(&self, is_host: bool, idioma: Idioma) -> &'static str {
        let why = if self.is_guest(is_host) { i18n::INVITADO_NO_ABRE } else { i18n::MULTIJUGADOR_NO_DISPONIBLE };
        why.get(idioma)
    }

    fn is_split(&self) -> bool {
        self.launch_mode == LaunchMode::SplitScreen
    }

    fn is_for_several(&self) -> bool {
        self.launch_mode.for_several()
    }

    /// Una copia por jugador, si se juega en grupo en pantalla dividida.
    fn split_for(&self, game: &GameCardModel, cx: &App) -> Option<Reparto> {
        let jugadores = self.stores.session.read(cx).players(game.max_players());
        (jugadores > 1 && self.is_split())
            .then(|| Reparto { jugadores, carpeta: self.stores.split_dir.clone() })
    }

    fn copies_to_open(&self, cx: &App) -> Option<u8> {
        let game = self.stores.selected_game(cx)?;
        let copies = self.stores.session.read(cx).players(game.max_players());
        (copies > 1 && game.sample().is_none()
            && play_action(game.installed, true, self.is_split()) == PlayAction::Play)
            .then_some(copies)
    }

    /// Una lectura por preparación. Al perder el foco o lanzar se anula el turno.
    fn check_memory(&mut self, cx: &mut Context<Self>, read: fn() -> Memory) {
        let request = self.copies_to_open(cx).and_then(|copies| {
            let turn = self.stores.controller.read(cx).turn()?;
            let game = self.stores.selected_game(cx)?;
            self.stores.session.read(cx).dock.is_open()
                .then(|| (game.canonical_id.clone(), copies, turn))
        });
        if self.memory_request == request {
            return;
        }
        self.memory_request = request;
        self.memory = Memory::default();
        self.memory_task = None;
        if self.memory_request.is_some() {
            let read = cx.background_executor().spawn(async move { read() });
            self.memory_task = Some(cx.spawn(async move |this, cx| {
                let memory = read.await;
                let _ = this.update(cx, |this, cx| {
                    this.memory = memory;
                    cx.notify();
                });
            }));
        }
    }

    /// «Abrir igual» o «Reintentar». El aviso acaba de salir al pulsar «Jugar»: sin esto, pasaría por un
    /// doble clic.
    fn confirm_play(&mut self, game: &GameCardModel, cx: &mut Context<Self>) {
        let launch = self.stores.session.read(cx).last_launch.as_ref();
        if launch.is_some_and(|launch| launch.state == LaunchState::Warned && launch.game_id == game.canonical_id) {
            self.pressed = None;
        }
        self.run_play_action(game, cx);
    }

    /// Instala o lanza el juego; también lo usa «Reintentar».
    fn run_play_action(&mut self, game: &GameCardModel, cx: &mut Context<Self>) {
        let now = Instant::now();
        let launch = self.stores.session.read(cx).last_launch.as_ref();
        // Uno que falló se puede reintentar enseguida.
        let failed = launch.is_some_and(|launch| launch.state == LaunchState::Failed);
        if !failed && just_pressed(self.pressed.as_ref(), &game.canonical_id, now) {
            return;
        }
        self.pressed = Some((game.canonical_id.clone(), now));
        let session = self.stores.session.read(cx);
        match self.action_for(game, session.group(game.max_players()), session.is_host) {
            PlayAction::Install => self.install_game(game, cx),
            PlayAction::Play if self.warn_of_missing_pads(game, cx) => {}
            PlayAction::Play => self.launch_game(game, cx),
            PlayAction::Unavailable => {}
        }
    }

    /// Se abre una copia por jugador, y a alguno le falta con qué jugar: se avisa y no se abre. Si se
    /// vuelve a pedir y faltan los mismos, sigue: alguien puede usar el teclado sin haberlo vinculado.
    /// Verdadero si se acaba de avisar.
    fn warn_of_missing_pads(&mut self, game: &GameCardModel, cx: &mut Context<Self>) -> bool {
        let Some(reparto) = self.split_for(game, cx).filter(|_| game.sample().is_none()) else {
            return false;
        };
        let session = self.stores.session.read(cx);
        let missing = session.seats_without_device(reparto.jugadores);
        let told = session.last_launch.as_ref().is_some_and(|launch| {
            launch.state == LaunchState::Warned && launch.game_id == game.canonical_id
        });
        if missing.is_empty() || (told && missing == self.warned) {
            return false;
        }
        let message = i18n::jugadores_sin_mando(self.stores.idioma(cx), &missing);
        self.warned = missing;
        self.set_launch(&game.canonical_id, LaunchState::Warned, message, false, cx);
        true
    }

    fn set_launch(
        &self,
        game_id: &str,
        state: LaunchState,
        message: String,
        retry: bool,
        cx: &mut Context<Self>,
    ) {
        self.stores.session.update(cx, |session, cx| {
            session.set_launch(game_id, state, message, retry);
            cx.notify();
        });
    }

    fn launch_game(&mut self, game: &GameCardModel, cx: &mut Context<Self>) {
        let idioma = self.stores.idioma(cx);
        if game.sample().is_some() {
            let message = i18n::JUEGO_MUESTRA_NO_LANZA.get(idioma).to_owned();
            self.set_launch(&game.canonical_id, LaunchState::Failed, message, false, cx);
            return;
        }
        if let Some(install_dir) = needs_program(game) {
            self.pick_program(game.clone(), install_dir, cx);
            return;
        }
        let turno = crate::segundo_plano::nuevo_turno(cx);
        let result = self.command_tx.try_send(launch_command(game, turno, self.split_for(game, cx)));

        if result.is_ok() {
            // Desde aquí los mandos son del juego.
            self.stores
                .controller
                .update(cx, |controller, _| controller.game_launched(turno));
            self.check_memory(cx, hardware::memory);
            let s = self.stores.session.read(cx);
            self.previous = Some((
                self.ram_gb,
                self.cpu_threads,
                self.launch_mode,
                s.player_count,
                s.multi_mode,
                s.is_host,
            ));
        }
        let (state, message) = match result {
            Ok(()) => (LaunchState::Pending, i18n::LANZANDO.get(idioma).to_owned()),
            Err(error) => (
                LaunchState::Failed,
                i18n::no_se_pudo_lanzar(idioma, &error.to_string()),
            ),
        };
        self.set_launch(&game.canonical_id, state, message, true, cx);
    }

    fn install_game(&mut self, game: &GameCardModel, cx: &mut Context<Self>) {
        let idioma = self.stores.idioma(cx);
        let result = self.command_tx.try_send(install_command(game));

        let (state, message) = match result {
            Ok(()) => (
                LaunchState::Pending,
                i18n::abriendo_tienda_instalar(idioma, edition_source(game).label()),
            ),
            Err(error) => (
                LaunchState::Failed,
                i18n::no_se_pudo_abrir_tienda(idioma, &error.to_string()),
            ),
        };
        self.set_launch(&game.canonical_id, state, message, true, cx);
    }

    /// Pregunta qué programa abre el juego y lo lanza. Solo vale uno de su carpeta.
    fn pick_program(&mut self, mut game: GameCardModel, install_dir: PathBuf, cx: &mut Context<Self>) {
        let idioma = self.stores.idioma(cx);
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(i18n::ELEGIR_PROGRAMA.get(idioma).into()),
        });
        let id = game.canonical_id.clone();
        let message = i18n::elige_programa_de_juego(
            idioma,
            &game.title,
            &install_dir.display().to_string(),
        );
        self.set_launch(&id, LaunchState::Pending, message, false, cx);
        cx.spawn(async move |this, cx| {
            let result = picked.await;
            let _ = this.update(cx, |this, cx| {
                let idioma = this.stores.idioma(cx);
                let problem = match result {
                    Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                        Some(exe) => match remember_program(&mut game, &install_dir, exe) {
                            Ok(()) => {
                                // Se recuerda hasta el próximo escaneo.
                                this.stores.catalog.update(cx, |catalog, _| {
                                    let known = catalog.games.iter_mut().find(|known| known.canonical_id == id);
                                    if let Some(known) = known {
                                        Rc::make_mut(known).editions.clone_from(&game.editions);
                                    }
                                });
                                this.launch_game(&game, cx);
                                return;
                            }
                            Err(why) => why,
                        },
                        None => i18n::SIN_PROGRAMA_ELEGIDO.get(idioma).to_owned(),
                    },
                    Ok(Err(error)) => i18n::selector_archivos_error(idioma, &error.to_string()),
                    _ => i18n::SIN_PROGRAMA_ELEGIDO.get(idioma).to_owned(),
                };
                this.set_launch(&id, LaunchState::Failed, problem, true, cx);
            });
        })
        .detach();
    }

    /// Elige una imagen y la usa como carátula del juego.
    fn pick_cover(&mut self, game_id: String, cx: &mut Context<Self>) {
        let idioma = self.stores.idioma(cx);
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(i18n::ELEGIR_CARATULA.get(idioma).into()),
        });
        cx.spawn(async move |this, cx| {
            let result = picked.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(Ok(Some(paths))) => {
                    if let Some(source_path) = paths.into_iter().next() {
                        let _ = this.command_tx.send(BackendCommand::ImportUserCover {
                            game_id,
                            source_path,
                        });
                    }
                }
                Ok(Err(error)) => {
                    let idioma = this.stores.idioma(cx);
                    let message = i18n::selector_archivos_error(idioma, &error.to_string());
                    this.stores.session.update(cx, |session, cx| {
                        session.finish_cover(game_id, Some(message));
                        cx.notify();
                    });
                }
                _ => {}
            });
        })
        .detach();
    }

    fn change_player_count(&mut self, delta: i8, cx: &mut Context<Self>) {
        let max = self
            .stores
            .selected_game(cx)
            .and_then(GameCardModel::max_players);
        self.stores.session.update(cx, |session, cx| {
            let count = i16::from(session.players(max)) + i16::from(delta);
            session.set_player_count(count.clamp(1, max.unwrap_or(8).into()) as u8);
            cx.notify();
        });
    }

    fn toggle_host(&mut self, host: bool, cx: &mut Context<Self>) {
        self.role = if host {
            SessionRole::Host
        } else {
            SessionRole::Guest
        };
        self.stores.session.update(cx, |session, cx| {
            session.is_host = host;
            cx.notify();
        });
    }

    fn repeat_last(&mut self, cx: &mut Context<Self>) {
        let Some((ram, cpu, mode, count, multi, host)) = self.previous else {
            return;
        };
        self.ram_gb = ram;
        self.cpu_threads = cpu;
        self.launch_mode = mode;
        self.toggle_host(host, cx);
        self.stores.session.update(cx, |session, cx| {
            session.restore_table(count, multi);
            cx.notify();
        });
    }

    /// Lleva el foco a un control que sigue a la vista cuando el tablero cambia de forma.
    fn keep_focus(&mut self, view: (DockState, DockStyle), window: &mut Window, cx: &mut App) {
        if self.focus.contains_focused(window, cx) {
            if !view.0.is_open() {
                if let Some(home) = &self.home_focus {
                    home.focus(window, cx);
                }
            } else if view != self.last_view {
                self.grip_focus.focus(window, cx);
            }
        }
        if view != self.last_view {
            self.menu = false;
            self.grip_from = None;
            self.scroll.set_offset(Default::default());
            self.last_view = view;
        }
    }
}

impl Render for SessionDockView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette(cx);
        let style = self.stores.theme_atmosphere.read(cx).dock_style;
        self.check_memory(cx, hardware::memory);
        self.check_preview(cx);
        let state = self.stores.session.read(cx).dock;
        let players = usize::from(self.stores.players(cx));
        let max = self
            .stores
            .selected_game(cx)
            .and_then(GameCardModel::max_players);
        let multi = self.stores.session.read(cx).group(max);
        let opened_full = state == DockState::Completo && self.last_view.0 != state;
        self.keep_focus((state, style), window, cx);
        // Solo existe en grupo: si no se ve, «Volver» no lo cierra.
        self.menu &= multi;
        self.grip_shows_focus =
            self.grip_focus.is_focused(window) && window.last_input_was_keyboard();

        let immediate = self.stores.theme_atmosphere.read(cx).reduce_motion || cx.reduce_motion();
        let now = Instant::now();
        if state.is_open() {
            self.shown_full = state == DockState::Completo;
        }
        // Si viene de cerrado, nace ya con su tamaño.
        let snap = immediate || self.motion.progress <= 0.001;
        self.size_motion.set_open(self.shown_full, snap, now);
        self.motion.set_open(state.is_open(), immediate, now);
        self.multi_motion.set_expanded(multi, immediate, now);
        let (open, opening) = self.motion.sample(now, immediate);
        let (size, sizing) = self.size_motion.sample(now, immediate);
        let (multi_p, multi_moving) = self.multi_motion.sample(now, immediate);
        if opened_full {
            self.seats_motion.restart(players, immediate, now);
        } else {
            self.seats_motion.set_count(players, immediate, now);
        }
        let (seats_in, seating) = self.seats_motion.sample(now, immediate);
        self.seats_in = seats_in;
        if opening || sizing || multi_moving || (seating && self.shown_full) {
            window.request_animation_frame();
        }
        if open <= 0.001 && !opening {
            return div().absolute().into_any_element();
        }

        let area = area_of(window.viewport_size());
        let full = self.shown_full;
        let small_panel = layout::panel(style, false, area, players);
        let full_panel = layout::panel(style, true, area, players);
        let now_panel = small_panel.lerp(full_panel, size);
        let target = if full { full_panel } else { small_panel };
        // Bandeja y Libro dibujan su contenido por dentro del borde.
        let frame = match style {
            DockStyle::Mesa | DockStyle::Lateral => 0.,
            DockStyle::Bandeja | DockStyle::Libro => 4.,
        };
        let settled = if full { size } else { 1. - size };
        let content = div()
            .absolute()
            .top_0()
            .left(px(if style == DockStyle::Lateral {
                0.
            } else {
                (now_panel.w - target.w) / 2.
            }))
            .w(px(target.w - frame))
            .h(px(target.h - frame))
            .flex()
            .flex_col()
            .opacity(((settled - 0.3) / 0.7).clamp(0., 1.))
            .child(super::sofa::leaving(!state.is_open()))
            .child(if full {
                self.render_full(style, target, multi, multi_p, p, cx)
            } else {
                self.render_small(style, target, multi, p, cx)
            })
            .child(super::sofa::leaving(false));

        let shell = div()
            .id("session-dock")
            .track_focus(&self.focus)
            .occlude()
            .overflow_hidden()
            .text_color(rgb(p.ink))
            .text_size(px(13.))
            .h(px(now_panel.h));
        if style == DockStyle::Lateral {
            return shell
                .relative()
                .flex_shrink_0()
                .w(px(now_panel.w * open))
                .border_l_1()
                .border_color(rgb(p.border))
                .bg(rgb(p.surface))
                .child(super::ambiente::panel(p, p.surface, 0.))
                .child(content)
                .into_any_element();
        }

        let shell = shell
            .absolute()
            .left(px(now_panel.x))
            .top(px(now_panel.y + (1. - open) * (area.1 - now_panel.y)))
            .w(px(now_panel.w));
        let shell = if style == DockStyle::Mesa {
            let curve = |small: f32, full: f32| small + (full - small) * size;
            shell.child(table_shape(
                curve(150., now_panel.w / 2.),
                curve(84., layout::TABLE_CURVE),
                p,
            ))
        } else {
            shell
                .rounded(px(p.radio(super::theme::shape::PANEL)))
                .border_2()
                .border_color(rgb(p.border))
                .bg(rgb(p.surface))
                .child(super::ambiente::panel(p, p.surface, p.radio(super::theme::shape::PANEL)))
        };
        div()
            .absolute()
            .inset_0()
            .when(style == DockStyle::Libro && size > 0.001, |el| {
                el.child(
                    div()
                        .id("dock-backdrop")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .child(super::sofa::only_from_here())
                        .bg(color_alpha(0x0A0716, (140. * size * open) as u8))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.set_state(DockState::Pequeno, cx);
                        })),
                )
            })
            .child(shell.child(content))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    #[::core::prelude::v1::test]
    fn going_back_closes_the_menu_before_lowering_the_board() {
        use DockState::*;
        assert_eq!(back_from(true, Completo), (false, Completo));
        assert_eq!(back_from(false, Completo), (false, Pequeno));
        assert_eq!(back_from(false, Pequeno), (false, Cerrado));
    }

    #[::core::prelude::v1::test]
    fn the_store_sent_is_the_one_of_the_edition_that_opens() {
        use std::path::PathBuf;
        use tessel_core::scanners::DiscoveredGame;
        let mut game = GameCardModel {
            canonical_id: "juego".to_owned(),
            title: "Juego".to_owned(),
            source: GameSource::Steam,
            editions: vec![DiscoveredGame {
                id: "gog-1".to_owned(),
                title: "Juego".to_owned(),
                source: GameSource::GogGalaxy,
                install_dir: PathBuf::from("gog"),
                exe_path: Some(PathBuf::from("otra/juego.exe")),
                steam_app_id: None,
                cover_path: None,
                cover_url: None,
            }],
            preferred_cover: None,
            thumbnail_path: None,
            installed: true,
            multiplayer: None,
            hours_played: None,
            last_played: None,
        };
        let sources = |game: &GameCardModel| match (launch_command(game, 1, None), install_command(game)) {
            (
                BackendCommand::LaunchGame { source: launch, .. },
                BackendCommand::InstallGame { source: install, .. },
            ) => [launch, install],
            _ => panic!("órdenes cambiadas"),
        };
        assert_eq!(sources(&game), [GameSource::GogGalaxy; 2]);
        // Sin ediciones solo queda la del juego.
        game.editions.clear();
        assert_eq!(sources(&game), [GameSource::Steam; 2]);
    }

    #[::core::prelude::v1::test]
    fn only_a_quick_second_press_is_ignored() {
        let now = Instant::now();
        let last = ("uno".to_owned(), now);
        assert!(just_pressed(Some(&last), "uno", now + Duration::from_millis(300)));
        assert!(!just_pressed(Some(&last), "dos", now) && !just_pressed(None, "uno", now));
        // Volver a jugar después, aunque siga abierto, lo decide quien pulsa.
        assert!(!just_pressed(Some(&last), "uno", now + DOUBLE_PRESS));
    }

    fn local_game(id: &str) -> GameCardModel {
        use tessel_core::scanners::DiscoveredGame;
        GameCardModel {
            canonical_id: id.to_owned(),
            title: id.to_owned(),
            source: GameSource::LocalCustom,
            editions: vec![DiscoveredGame {
                id: id.to_owned(),
                title: id.to_owned(),
                source: GameSource::LocalCustom,
                install_dir: PathBuf::from(id),
                exe_path: Some(PathBuf::from(id).join("juego.exe")),
                steam_app_id: None,
                cover_path: None,
                cover_url: None,
            }],
            preferred_cover: None,
            thumbnail_path: None,
            installed: true,
            multiplayer: None,
            hours_played: None,
            last_played: None,
        }
    }

    type Bench = (Entity<SessionDockView>, Entity<crate::state::SessionStore>, flume::Receiver<BackendCommand>);

    fn bench(cx: &mut TestAppContext) -> Bench {
        use crate::{perfiles::PerfilesStore, state::*};
        let session = cx.new(|_| SessionStore::default());
        let stores = AppStores {
            catalog: cx.new(|_| CatalogStore::default()),
            session: session.clone(),
            audio_privacy: cx.new(|_| AudioPrivacyStore::with_defaults()),
            controller: cx.new(|_| ControllerStore::default()),
            theme_atmosphere: cx.new(|_| ThemeAtmosphereStore::default()),
            perfiles: cx.new(|_| PerfilesStore::sin_carpeta()),
            collections: std::rc::Rc::new(crate::collections::open(None, None, Idioma::En)),
            split_dir: None,
            nav_section: NavSection::Bibliotecas,
        };
        let (tx, rx) = flume::unbounded();
        (cx.new(|cx| SessionDockView::new(stores, tx, cx)), session, rx)
    }

    #[test]
    fn previous_board_still_reads_the_saved_limits() {
        let saved = r#"{
            "rol":"Host","lanzamiento":"SplitScreen","ram_gb":12,"hilos":5,
            "anterior":[8,6,"MultiInstance",2,true,false],
            "perfiles":false,"audio":true,"desplazado":[0,0]
        }"#;
        let board: LugarTablero = serde_json::from_str(saved).unwrap();
        assert_eq!((board.ram_gb, board.hilos), (12, 5));
        assert_eq!(board.anterior, Some((8, 6, LaunchMode::MultiInstance, 2, true, false)));
    }

    #[test]
    fn memory_thresholds_only_apply_to_multiple_copies() {
        let warning = |ram: Option<u64>, vram, copies| {
            memory_warning(Memory { ram: ram.map(|free| (16 << 30, free)), dedicated_vram: vram }, copies, Idioma::Es)
        };
        assert_eq!(warning(None, None, 3), None);
        assert_eq!(warning(Some(0), Some(1 << 30), 1), None);
        assert_eq!(warning(Some(4 << 30), Some(2 << 30), 3), None);
        assert_eq!(warning(Some(2 << 30), None, 3).unwrap(), "Quedan 2.0 GB de RAM libres y vas a abrir 3 copias.");
        let video = warning(None, Some(1 << 30), 2).unwrap();
        assert!(video.contains("1.0 GB de VRAM") && !video.contains("libres"));
        assert!(warning(Some(0), None, 2).unwrap().contains("0.0 GB"));
    }

    #[cfg(windows)]
    #[gpui_kit::test]
    async fn low_memory_still_sends_all_copies_on_first_press(cx: &mut TestAppContext) {
        use crate::state::DeviceKind;
        let (dock, session, rx) = bench(cx);
        session.update(cx, |session, _| {
            session.dock = DockState::Completo;
            session.multi_mode = true;
            session.set_player_count(3);
            for pad in 0..3 {
                session.pad_seen(pad, DeviceKind::Xbox);
                session.link_pad(pad);
            }
        });
        dock.update(cx, |dock, cx| {
            dock.launch_mode = LaunchMode::SplitScreen;
            dock.stores.controller.update(cx, |controller, _| controller.set_window_active(true));
            dock.stores.catalog.update(cx, |catalog, _| {
                catalog.games = vec![local_game("uno").into()];
                catalog.selected_game_id = Some("uno".into());
            });
            dock.check_memory(cx, || Memory { ram: Some((8 << 30, 1 << 30)), dedicated_vram: None });
            dock.check_memory(cx, || panic!("lectura repetida"));
        });
        cx.run_until_parked();
        dock.update(cx, |dock, cx| {
            assert!(dock.shown_memory(cx).is_some());
            dock.run_play_action(&local_game("uno"), cx);
            assert!(dock.memory_task.is_none() && dock.shown_memory(cx).is_none());
            dock.check_memory(cx, || panic!("lectura durante la partida"));
        });
        assert!(matches!(rx.try_recv(), Ok(BackendCommand::LaunchGame {
            reparto: Some(Reparto { jugadores: 3, .. }), ..
        })));
        assert!(rx.is_empty());
    }

    /// Pulsa «Jugar» y dice cuántas órdenes de abrir salieron.
    fn press_play(cx: &mut TestAppContext, (dock, _, rx): &Bench, id: &str) -> usize {
        dock.update(cx, |dock, cx| dock.run_play_action(&local_game(id), cx));
        rx.try_iter().filter(|order| matches!(order, BackendCommand::LaunchGame { .. })).count()
    }

    #[cfg(windows)]
    #[gpui_kit::test]
    fn a_player_without_a_pad_is_warned_before_the_copies_open(cx: &mut TestAppContext) {
        use crate::state::DeviceKind;
        let bench = bench(cx);
        let (dock, session, _) = &bench;
        dock.update(cx, |dock, _| dock.launch_mode = LaunchMode::SplitScreen);
        session.update(cx, |session, _| {
            session.multi_mode = true;
            session.set_player_count(3);
            session.link_keyboard(0, Idioma::Es).unwrap();
            for pad in [0, 1] {
                session.pad_seen(pad, DeviceKind::Xbox);
                session.link_pad(pad);
            }
            session.pad_gone(1);
        });
        let status = |cx: &mut TestAppContext| {
            session.read_with(cx, |session, _| {
                let launch = session.last_launch.clone().unwrap();
                (launch.state, launch.message)
            })
        };
        // Deja pasar lo que dura un doble clic.
        let later = |cx: &mut TestAppContext| dock.update(cx, |dock, _| dock.pressed = None);
        // P3 está sentado, pero su mando se fue. El teclado cuenta como uno.
        assert_eq!(press_play(cx, &bench, "uno"), 0);
        let (state, message) = status(cx);
        assert!(state == LaunchState::Warned && message.contains("P3") && !message.contains("P2"), "{message}");
        // Un doble clic no se salta el aviso.
        assert_eq!(press_play(cx, &bench, "uno"), 0);
        // Mientras, a P2 también se le va: es otro aviso.
        session.update(cx, |session, _| session.pad_gone(0));
        later(cx);
        assert_eq!(press_play(cx, &bench, "uno"), 0);
        assert!(status(cx).1.contains("P2") && status(cx).1.contains("P3"));
        // Lo pide otra vez: se abre.
        later(cx);
        assert_eq!(press_play(cx, &bench, "uno"), 1);
        assert_eq!(status(cx).0, LaunchState::Pending);
        // En la próxima partida se avisa de nuevo, y el aviso de un juego no vale para otro.
        later(cx);
        assert_eq!(press_play(cx, &bench, "uno"), 0);
        assert_eq!(press_play(cx, &bench, "dos"), 0);
        // Con todos los mandos no hay nada que avisar, ni jugando solo.
        session.update(cx, |session, _| {
            for pad in [0, 1] {
                session.pad_seen(pad, DeviceKind::Xbox);
            }
        });
        later(cx);
        assert_eq!(press_play(cx, &bench, "dos"), 1);
        session.update(cx, |session, _| {
            session.pad_gone(1);
            session.multi_mode = false;
        });
        assert_eq!(press_play(cx, &bench, "uno"), 1);
    }

    #[cfg(windows)]
    #[gpui_kit::test]
    fn the_warning_about_pads_goes_away_when_it_is_no_longer_true(cx: &mut TestAppContext) {
        use crate::state::DeviceKind;
        let bench = bench(cx);
        let (dock, session, _) = &bench;
        dock.update(cx, |dock, cx| {
            dock.launch_mode = LaunchMode::SplitScreen;
            dock.stores.catalog.update(cx, |catalog, _| {
                catalog.games = vec![local_game("uno").into()];
                catalog.selected_game_id = Some("uno".to_owned());
            });
        });
        session.update(cx, |session, _| {
            session.multi_mode = true;
            session.set_player_count(2);
            for pad in [0, 1] {
                session.pad_seen(pad, DeviceKind::Xbox);
                session.link_pad(pad);
            }
            session.pad_gone(1);
        });
        let shown = |cx: &mut TestAppContext| dock.update(cx, |dock, cx| dock.shown_launch(cx));
        assert_eq!(press_play(cx, &bench, "uno"), 0);
        assert_eq!(shown(cx), Some(LaunchState::Warned));
        // Vuelve el de P2 y se va el de P1: el aviso hablaba de P2.
        session.update(cx, |session, _| {
            session.pad_seen(1, DeviceKind::Xbox);
            session.pad_gone(0);
        });
        assert_eq!(shown(cx), None);
        session.update(cx, |session, _| {
            session.pad_seen(0, DeviceKind::Xbox);
            session.pad_gone(1);
        });
        assert_eq!(shown(cx), Some(LaunchState::Warned));
        // Sin pantalla dividida se abre una sola copia: no hay nada que avisar.
        dock.update(cx, |dock, _| dock.launch_mode = LaunchMode::MultiInstance);
        assert_eq!(shown(cx), None);
    }

    /// Quien entra a la sala de otro no abre su propia copia. En la misma PC, ese papel no cuenta.
    #[gpui_kit::test]
    fn a_guest_does_not_open_the_game_here(cx: &mut TestAppContext) {
        let bench = bench(cx);
        let (dock, session, _) = &bench;
        session.update(cx, |session, _| {
            session.multi_mode = true;
            session.set_player_count(2);
        });
        dock.update(cx, |dock, cx| {
            dock.launch_mode = LaunchMode::CoopStream;
            dock.toggle_host(false, cx);
            // Tampoco le hace falta tenerlo instalado.
            let missing = GameCardModel { installed: false, ..local_game("uno") };
            for (game, multi, action) in [
                (&missing, true, PlayAction::Unavailable),
                (&missing, false, PlayAction::Install),
                (&local_game("uno"), true, PlayAction::Unavailable),
                (&local_game("uno"), false, PlayAction::Play),
            ] {
                assert_eq!(dock.action_for(game, multi, false), action);
            }
            assert_eq!(dock.why_not(false, Idioma::Es), i18n::INVITADO_NO_ABRE.get(Idioma::Es));
        });
        assert_eq!(press_play(cx, &bench, "uno"), 0);
        dock.update(cx, |dock, cx| dock.toggle_host(true, cx));
        assert_eq!(press_play(cx, &bench, "dos"), usize::from(cfg!(windows)));
        dock.update(cx, |dock, cx| {
            dock.toggle_host(false, cx);
            dock.launch_mode = LaunchMode::SplitScreen;
            assert_eq!(dock.action_for(&local_game("tres"), true, false), play_action(true, true, true));
        });
    }

    #[gpui_kit::test]
    fn pressing_play_twice_in_a_row_opens_the_game_once(cx: &mut TestAppContext) {
        let bench = bench(cx);
        let session = bench.1.clone();
        let opened = |cx: &mut TestAppContext, id: &str| press_play(cx, &bench, id);
        // Un doble clic: ya se abrió, y otra orden abriría otra copia por jugador.
        assert_eq!([opened(cx, "uno"), opened(cx, "uno")], [1, 0]);
        session.update(cx, |session, _| {
            session.finish_launch(Some("uno"), "uno", true, "abierto".to_owned());
        });
        assert_eq!(opened(cx, "uno"), 0);
        // Otro juego no espera, y uno que falló se puede reintentar enseguida.
        assert_eq!([opened(cx, "dos"), opened(cx, "uno")], [1, 1]);
        session.update(cx, |session, _| {
            session.finish_launch(Some("uno"), "uno", false, "no se abrió".to_owned());
        });
        assert_eq!(opened(cx, "uno"), 1);
    }

    #[::core::prelude::v1::test]
    fn only_battlenet_games_without_a_program_ask_for_it() {
        use tessel_core::scanners::DiscoveredGame;
        let game = |source, exe: Option<&str>| GameCardModel {
            canonical_id: "juego".to_owned(),
            title: "Juego".to_owned(),
            source,
            editions: vec![DiscoveredGame {
                id: "x".to_owned(),
                title: "Juego".to_owned(),
                source,
                install_dir: PathBuf::from("carpeta"),
                exe_path: exe.map(PathBuf::from),
                steam_app_id: None,
                cover_path: None,
                cover_url: None,
            }],
            preferred_cover: None,
            thumbnail_path: None,
            installed: true,
            multiplayer: None,
            hours_played: None,
            last_played: None,
        };
        assert_eq!(needs_program(&game(GameSource::BattleNet, None)), Some(PathBuf::from("carpeta")));
        assert_eq!(needs_program(&game(GameSource::BattleNet, Some("carpeta/a.exe"))), None);
        // Las demás tiendas abren el juego ellas mismas.
        assert_eq!(needs_program(&game(GameSource::EpicGames, None)), None);

        // Uno que no se puede abrir no se recuerda: al reintentar se vuelve a preguntar.
        let dir = tempfile::tempdir().unwrap();
        let (install, outside) = (dir.path().join("Juego"), dir.path().join("otro.exe"));
        std::fs::create_dir_all(install.join("carpeta.exe")).unwrap();
        let (exe, text) = (install.join("juego.exe"), install.join("LEEME.txt"));
        for file in [&exe, &text, &outside] {
            std::fs::write(file, b"").unwrap();
        }
        let mut chosen = game(GameSource::BattleNet, None);
        for bad in [outside, install.join("no.exe"), install.join("carpeta.exe")] {
            assert!(remember_program(&mut chosen, &install, bad).is_err());
            assert!(needs_program(&chosen).is_some());
        }
        assert_eq!(remember_program(&mut chosen, &install, text).is_err(), cfg!(windows));
        assert_eq!(needs_program(&chosen).is_some(), cfg!(windows));
        remember_program(&mut chosen, &install, exe).unwrap();
        assert_eq!(needs_program(&chosen), None);
    }

    #[::core::prelude::v1::test]
    fn multiplayer_never_pretends_to_launch() {
        for (mode, several, copies) in [
            (LaunchMode::MultiInstance, false, false),
            (LaunchMode::SplitScreen, true, true),
            (LaunchMode::CoopStream, true, false),
        ] {
            assert_eq!((mode.for_several(), mode == LaunchMode::SplitScreen), (several, copies));
        }
        for split in [false, true] {
            assert_eq!(play_action(true, false, split), PlayAction::Play);
            assert_eq!(play_action(false, false, split), PlayAction::Install);
            assert_eq!(play_action(false, true, split), PlayAction::Install);
        }
        assert_eq!(play_action(true, true, false), PlayAction::Unavailable);
        // La pantalla dividida abre una copia por jugador, solo donde se pueden mover sus ventanas.
        let split = if cfg!(windows) { PlayAction::Play } else { PlayAction::Unavailable };
        assert_eq!(play_action(true, true, true), split);
    }

    #[::core::prelude::v1::test]
    fn budget_for_one_player() {
        assert_eq!(
            resource_budget_for_players(1),
            ResourceBudget {
                ram_mb: 1024,
                cpu_percent: 18,
            }
        );
    }

    #[::core::prelude::v1::test]
    fn budget_for_two_players() {
        assert_eq!(
            resource_budget_for_players(2),
            ResourceBudget {
                ram_mb: 1536,
                cpu_percent: 28,
            }
        );
    }

    #[::core::prelude::v1::test]
    fn budget_for_four_players() {
        assert_eq!(
            resource_budget_for_players(4),
            ResourceBudget {
                ram_mb: 2560,
                cpu_percent: 48,
            }
        );
    }

    #[::core::prelude::v1::test]
    fn budget_for_eight_players() {
        assert_eq!(
            resource_budget_for_players(8),
            ResourceBudget {
                ram_mb: 4608,
                cpu_percent: 88,
            }
        );
    }

    #[::core::prelude::v1::test]
    fn the_preview_shows_the_real_layout() {
        let screen = |id: &str, x, w, h| Monitor { id: id.into(), x, y: 0, w, h, primary: x == 0 };
        // En una pantalla de 16:10, dos jugadores van uno sobre otro.
        let one = [screen("a", 0, 2560, 1600)];
        let layout = Layout::equal(&one, 2).unwrap();
        let preview = Preview::of(&layout).unwrap();
        assert_eq!(preview.shape, 1.6);
        assert_eq!(preview.zones, [(0, [0., 0., 1., 0.5]), (1, [0., 0.5, 1., 0.5])]);
        // Con dos pantallas, las dos se ven y los jugadores van en la principal, a la derecha.
        let two = [screen("a", 0, 1000, 1000), screen("b", -1000, 1000, 1000)];
        for players in 2..=8 {
            let preview = Preview::of(&Layout::equal(&two, players).unwrap()).unwrap();
            assert_eq!((preview.shape, preview.zones.len()), (2., usize::from(players)));
            let area: f32 = preview.zones.iter().map(|(_, [_, _, w, h])| w * h).sum();
            assert!((area - 0.5).abs() < 0.01, "{players}: {area}");
            assert!(preview.zones.iter().all(|(_, [x, ..])| *x >= 0.5), "{players}");
        }
    }

    #[::core::prelude::v1::test]
    fn dock_actions_switch_to_compact_when_narrow() {
        assert!(dock_actions_need_compact(270.0, true));
        assert!(!dock_actions_need_compact(360.0, true));
        assert!(!dock_actions_need_compact(250.0, false));
        assert!(dock_actions_need_compact(200.0, false));
    }
}
