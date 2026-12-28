mod pads;
mod regreso;

pub(crate) use regreso::{EstadoVentana, Lugar, LugarVentana};

use std::rc::Rc;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

use flume::Sender;
use gpui_kit::{prelude::FluentBuilder, *};

use super::ambiente;
use super::theme::{ease, ease_out, mix, shape, Transition};
use crate::ambientes::{AmbienteId, Fondo};
use crate::bridge::BackendCommand;
use crate::state::{
    AppStores, CardWidth, CollectionStyle, ControllerStore, DockState, DockStyle, NavSection,
};
use crate::views::controller_lab::{BackToBoard, ControllerLabView};
use crate::views::filters::{FiltersEvent, FiltersPopoverView};
use crate::views::library::{CardChosen, DraggedGame, LibraryView};
use crate::views::modes_modal::ModesModalView;
use crate::views::overlays::{SettingsPopoverLayer, notice_place};
use crate::views::sections::{bezier, handlers::Handlers, mods::Mods, sala::Sala, Section, SectionsView};
use crate::views::session_dock::{
    cover_spot, dock_space, drop_panel, topbar_seats, GoToFriends, LaunchMode, SessionDockView,
};
use crate::views::sofa::{self, SofaTarget};
use crate::views::split_editor::{self, SplitEditorView};
use crate::views::teso::{asiento, TesoView};
use crate::views::theme::ThemePalette;
use crate::StartupView;

/// Minimizar, maximizar y cerrar: 46 px cada uno.
const WINDOW_CONTROLS_WIDTH: f32 = 138.0;

pub const SEARCH_COLLAPSED_WIDTH: f32 = 40.0;
pub const SEARCH_COLLAPSED_HEIGHT: f32 = 40.0;
pub const SEARCH_EXPANDED_WIDTH: f32 = 415.0;
pub const SEARCH_TRANSITION_MS: f32 = 220.0;

#[derive(Clone, Debug)]
pub struct SearchBarMotion {
    pub expanded: bool,
    pub progress: f32,
    start_progress: f32,
    started_at: Option<Instant>,
}

impl Default for SearchBarMotion {
    fn default() -> Self {
        Self::new(false)
    }
}

impl SearchBarMotion {
    pub fn new(expanded: bool) -> Self {
        let progress = if expanded { 1.0 } else { 0.0 };
        Self {
            expanded,
            progress,
            start_progress: progress,
            started_at: None,
        }
    }

    pub fn set_expanded(&mut self, target: bool, immediate: bool, now: Instant) -> bool {
        // Se llama en cada cuadro: hacia el mismo destino sigue la animación en curso.
        if self.expanded == target && !(immediate && self.started_at.is_some()) {
            return false;
        }
        if self.started_at.is_some() {
            let _ = self.sample(now, immediate);
        }
        self.expanded = target;
        if immediate {
            self.progress = if target { 1.0 } else { 0.0 };
            self.start_progress = self.progress;
            self.started_at = None;
        } else {
            self.start_progress = self.progress;
            self.started_at = Some(now);
        }
        true
    }

    /// Devuelve `(progreso 0..1, sigue_animando)` usando `--ease-out` de `MOTION_U7.md` (`cubic-bezier(0.23, 1, 0.32, 1)`).
    pub fn sample(&mut self, now: Instant, immediate: bool) -> (f32, bool) {
        let target = if self.expanded { 1.0 } else { 0.0 };
        if immediate {
            self.progress = target;
            self.start_progress = target;
            self.started_at = None;
            return (target, false);
        }
        let Some(start) = self.started_at else {
            self.progress = target;
            return (target, false);
        };
        let dist = (target - self.start_progress).abs();
        if dist <= 0.0001 {
            self.progress = target;
            self.started_at = None;
            return (target, false);
        }
        let duration_ms = (SEARCH_TRANSITION_MS * dist).max(1.0);
        let elapsed_ms = now.saturating_duration_since(start).as_secs_f32() * 1000.0;
        if elapsed_ms >= duration_ms {
            self.progress = target;
            self.start_progress = target;
            self.started_at = None;
            return (target, false);
        }
        let t = (elapsed_ms / duration_ms).clamp(0.0, 1.0);
        let eased = bezier(t, 0.23, 1.0, 0.32, 1.0);
        self.progress =
            (self.start_progress + (target - self.start_progress) * eased).clamp(0.0, 1.0);
        (self.progress, true)
    }

    pub fn width_px(progress: f32) -> f32 {
        let p = progress.clamp(0.0, 1.0);
        SEARCH_COLLAPSED_WIDTH + (SEARCH_EXPANDED_WIDTH - SEARCH_COLLAPSED_WIDTH) * p
    }

    /// En reposo la lupa (16 px) va centrada en 40 px (left=12) y al abrir se desliza suavemente a la izquierda (left=10).
    pub fn icon_left_px(progress: f32) -> f32 {
        let p = progress.clamp(0.0, 1.0);
        12.0 - 2.0 * p
    }

    pub fn content_opacity(progress: f32) -> f32 {
        ((progress - 0.16) / 0.84).clamp(0.0, 1.0)
    }
}

/// Lo que tarda una carta elegida en llegar al tablero.
const FLIGHT_MS: f32 = 260.;

/// Avance del vuelo, o `None` si ya terminó o no se quiere movimiento.
fn flight_progress(elapsed_ms: f32, immediate: bool) -> Option<f32> {
    (!immediate && elapsed_ms < FLIGHT_MS).then(|| ease_out(elapsed_ms / FLIGHT_MS))
}

/// La partida solo se resume en la barra cuando el tablero no está a la vista.
fn shows_board_pill(dock: DockState) -> bool {
    !dock.is_open()
}

/// Atajo que abre la búsqueda.
fn opens_search(keystroke: &Keystroke) -> bool {
    keystroke.modifiers.control && keystroke.key.eq_ignore_ascii_case("k")
}

pub struct MainWindow {
    stores: AppStores,
    command_tx: Sender<BackendCommand>,
    focus_handle: FocusHandle,
    library_view: Entity<LibraryView>,
    sections: Entity<SectionsView>,
    modes_modal: Entity<ModesModalView>,
    /// Lo que ya tiene el dado, y en qué idioma: rehacerlo con cada letra buscada costaría de más.
    dice_games: Option<(crate::idioma::Idioma, Vec<Rc<crate::state::GameCardModel>>)>,
    session_dock: Entity<SessionDockView>,
    filters_popover: Entity<FiltersPopoverView>,
    settings_popover: SettingsPopoverLayer,
    controller_lab: Entity<ControllerLabView>,
    teso: Entity<TesoView>,
    split_editor: Entity<SplitEditorView>,
    section: NavSection,
    palette: ThemePalette,
    last_idioma: crate::idioma::Idioma,
    sofa: Transition,
    intensity: Transition,
    dragging_card: bool,
    dropped: Option<(Instant, String)>,
    /// La carta que va volando al tablero. Elegir otra la reemplaza.
    flight: Option<(Instant, CardChosen)>,
    query: String,
    search_motion: SearchBarMotion,
    filters_open: bool,
    settings_open: bool,
    first_frame_scheduled: bool,
    window_revealed: Arc<AtomicBool>,
    applied_chrome: Option<(bool, u32, u32)>,
}

actions!(tessel, [NextControl, PreviousControl]);

const KEY_CONTEXT: &str = "Tessel";

/// Tab y Mayús+Tab, en toda la ventana.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", NextControl, Some(KEY_CONTEXT)),
        KeyBinding::new("shift-tab", PreviousControl, Some(KEY_CONTEXT)),
    ]);
}

impl MainWindow {
    /// Pasa al control siguiente o al anterior.
    fn tab(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        if sofa::start_tabbing() {
            self.tab_now(back, window, cx);
        } else {
            // Todavía no se apuntó qué hay en pantalla.
            pads::after_draw(window, cx, move |this, window, cx| this.tab_now(back, window, cx));
        }
    }

    fn tab_now(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = sofa::tab(back, &self.focus_handle, window, cx) {
            self.library_view.update(cx, |view, cx| view.sofa_focus(&id, cx));
        }
    }

    pub fn new(
        stores: AppStores,
        command_tx: Sender<BackendCommand>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new_with_startup(stores, command_tx, StartupView::Biblioteca, cx)
    }

    pub fn new_with_startup(
        stores: AppStores,
        command_tx: Sender<BackendCommand>,
        startup: StartupView,
        cx: &mut Context<Self>,
    ) -> Self {
        let demo = stores.catalog.read(cx).demo;
        if let StartupView::Perfiles(i) = startup {
            let dialogo = super::teso::DIALOGOS[usize::from(i)];
            stores.perfiles.update(cx, |perfiles, _| perfiles.abrir_muestra(dialogo));
        }
        if matches!(startup, StartupView::DockVacio | StartupView::Audio) {
            stores.session.update(cx, |session, _| {
                session.dock = DockState::Completo;
            });
        } else if matches!(
            startup,
            StartupView::DockLleno | StartupView::DockPerfiles | StartupView::SofaTablero
        ) {
            stores.catalog.update(cx, |catalog, _| {
                catalog.selected_game_id = demo.then(|| "minecraft-local".into());
            });
            stores.session.update(cx, |session, _| {
                session.dock = DockState::Completo;
                session.multi_mode = true;
                session.set_player_count(4);
            });
        }
        if let StartupView::Tablero {
            style,
            dock,
            players,
        } = startup
        {
            stores
                .theme_atmosphere
                .update(cx, |theme, _| theme.dock_style = style);
            stores.catalog.update(cx, |catalog, _| {
                catalog.selected_game_id = Some("minecraft-local".into());
            });
            stores.session.update(cx, |session, _| {
                session.dock = dock;
                session.multi_mode = players > 1;
                session.set_player_count(players);
            });
        }
        if let StartupView::Dividida(i) = startup {
            let (_, players) = split_editor::SAMPLES[usize::from(i)];
            stores.catalog.update(cx, |catalog, _| {
                catalog.selected_game_id = Some("minecraft-local".into());
            });
            stores.session.update(cx, |session, _| {
                session.dock = DockState::Completo;
                session.multi_mode = true;
                session.set_player_count(players);
            });
        }
        if matches!(startup, StartupView::Sofa | StartupView::SofaTablero) {
            stores.theme_atmosphere.update(cx, |theme, _| {
                theme.couch_mode = true;
            });
        }
        if matches!(
            startup,
            StartupView::ColeccionSteamTarjeta | StartupView::ColeccionSteamTarjetaDetalles
        ) {
            stores.theme_atmosphere.update(cx, |theme, _| {
                theme.collection_style = CollectionStyle::Tarjeta;
            });
        }
        if startup == StartupView::ColeccionSteamDelgado {
            stores.theme_atmosphere.update(cx, |theme, _| {
                theme.card_width = CardWidth::Delgado;
            });
        }
        if startup == StartupView::ColeccionSteamDock {
            stores.catalog.update(cx, |catalog, _| {
                catalog.selected_game_id = demo.then(|| "valheim".into());
            });
            stores.session.update(cx, |session, _| {
                session.dock = DockState::Completo;
            });
        }
        match startup {
            StartupView::AmbienteAurora => {
                stores.theme_atmosphere.update(cx, |theme, _| {
                    theme.atmosphere = AmbienteId::AURORA_BOREAL;
                    theme.intensity_pct = 90;
                });
            }
            StartupView::AmbienteRetro => {
                stores.theme_atmosphere.update(cx, |theme, _| {
                    theme.atmosphere = AmbienteId::RETRO_TV;
                });
            }
            StartupView::AmbienteVaporwave => {
                stores.theme_atmosphere.update(cx, |theme, _| {
                    theme.atmosphere = AmbienteId::VAPORWAVE;
                    theme.intensity_pct = 90;
                });
            }
            _ => {}
        }

        let library_view = cx.new(|_| {
            let view = LibraryView::new(stores.clone(), command_tx.clone());
            match startup {
                StartupView::ColeccionSteam | StartupView::ColeccionSteamTarjeta => {
                    view.with_open_collection("steam")
                }
                StartupView::ColeccionSteamTodos
                | StartupView::ColeccionSteamDelgado
                | StartupView::ColeccionSteamDock => {
                    view.with_open_collection("steam").with_view_all(true)
                }
                StartupView::ColeccionSteamTarjetaDetalles => view
                    .with_open_collection("steam")
                    .with_view_all(true)
                    .with_details_mode(true),
                _ => view,
            }
        });
        let session_dock =
            cx.new(|cx| SessionDockView::new(stores.clone(), command_tx.clone(), cx));
        cx.subscribe(&session_dock, |this, _, _: &GoToFriends, cx| {
            this.section = NavSection::Amigos;
            cx.notify();
        })
        .detach();
        let split_editor = cx.new(|cx| SplitEditorView::new(stores.clone(), startup, cx));
        session_dock.update(cx, |dock, cx| {
            dock.set_split_editor(split_editor.clone(), cx);
            if matches!(startup, StartupView::Dividida(_)) {
                dock.launch_mode = LaunchMode::SplitScreen;
            }
            dock.audio_expanded = startup == StartupView::Audio;
            dock.show_profiles = startup == StartupView::DockPerfiles;
        });
        let filters_popover =
            cx.new(|cx| FiltersPopoverView::new(stores.clone(), command_tx.clone(), cx));
        if startup == StartupView::Filtros {
            filters_popover.update(cx, |fp, cx| fp.set_open(true, cx));
        }
        cx.subscribe(&filters_popover, |this, _, event: &FiltersEvent, cx| {
            if matches!(event, FiltersEvent::Closed) {
                this.filters_open = false;
            }
            cx.notify();
        })
        .detach();
        cx.subscribe(&library_view, |this, _, card: &CardChosen, cx| {
            let still = this.stores.theme_atmosphere.read(cx).reduce_motion || cx.reduce_motion();
            this.flight = (!still).then(|| (Instant::now(), card.clone()));
            cx.notify();
        })
        .detach();
        let settings_popover = SettingsPopoverLayer::default();
        settings_popover.show_atmospheres(startup == StartupView::AjustesAmbientes);
        if startup == StartupView::AjustesAviso {
            settings_popover.show_atmospheres(true);
            let idioma = stores.idioma(cx);
            stores.session.update(cx, |session, _| {
                session.notice = Some(crate::idioma::ajustes::ambiente_copia_creada(
                    idioma,
                    "RetroTv-copia",
                    true,
                ));
            });
        }
        if startup == StartupView::AjustesLocales {
            settings_popover.aviso_local.abrir();
        }

        let teso = cx.new(|cx| TesoView::new(stores.clone(), startup, cx));

        let theme = stores.theme_atmosphere.read(cx);
        let initial_idioma = theme.idioma;
        let static_mode = theme.reduce_motion || cx.reduce_motion();
        let dark_mode = theme.dark_mode;
        super::artwork::set_static_mode_hint(static_mode);
        super::artwork::set_dark_mode_hint(dark_mode);
        let palette = theme.palette();
        let controller_lab = cx.new(|cx| ControllerLabView::new(stores.clone(), palette, cx));
        cx.subscribe(&controller_lab, |this, _, _: &BackToBoard, cx| {
            this.section = NavSection::Bibliotecas;
            this.stores.session.update(cx, |session, cx| {
                session.show_dock();
                cx.notify();
            });
            cx.notify();
        })
        .detach();

        if demo && startup == StartupView::BibliotecaCargando {
            for sample in super::u7_data::recent_games().into_iter().take(3) {
                super::artwork::set_cover_loading(sample.id, true);
            }
        }

        let section = Self::secondary_section(stores.nav_section).unwrap_or_default();
        let sections = cx.new(|cx| {
            let mut view = SectionsView::new(section, palette);
            view.idioma = initial_idioma;
            view.teso = stores.mi_teso(cx);
            view.static_mode = static_mode;
            if stores.catalog.read(cx).show_examples() {
                view.enable_demo();
            } else {
                view.connect_doctor(&stores);
            }
            view.handlers = Handlers::new(stores.split_dir.as_deref(), stores.catalog.clone());
            cx.observe(&stores.catalog, |view: &mut SectionsView, _, cx| view.biblioteca_cambio(cx)).detach();
            view.mods = Mods::new(stores.catalog.clone());
            view.sala = Sala::new(stores.perfiles.clone(), stores.split_dir.as_deref(), cx);
            view.amigos_al_abrir(cx);
            view.track_code_field(demo && startup == StartupView::AmigosAgregar, cx);
            view.friends_loading = startup == StartupView::AmigosCargando;
            view
        });
        let modes_modal = cx.new(|_| {
            let mut modal = ModesModalView::new(palette).with_stores(
                stores.catalog.clone(),
                stores.session.clone(),
                |catalog, id| {
                    catalog.selected_game_id = Some(id.to_owned());
                },
                |session, players| {
                    session.set_player_count(players);
                    session.multi_mode = players > 1;
                    session.show_dock();
                },
            );
            modal.idioma = initial_idioma;
            modal.static_mode = static_mode;
            modal.use_verified_games();
            if !demo {
                modal.set_games(Vec::new());
            }
            modal.open = matches!(
                startup,
                StartupView::ModosSorpresa | StartupView::ModosVotacion
            );
            if startup == StartupView::ModosVotacion {
                modal.mode = crate::views::modes_modal::DecisionMode::Vote;
            }
            modal
        });

        let theme_store = stores.theme_atmosphere.clone();
        cx.observe(&theme_store, |this, _, cx| {
            let theme = this.stores.theme_atmosphere.read(cx);
            let idioma = theme.idioma;
            let static_mode = theme.reduce_motion || cx.reduce_motion();
            let dark_mode = theme.dark_mode;
            let palette = theme.palette();
            let teso = this.stores.mi_teso(cx);
            if this.last_idioma != idioma {
                let prev = this.last_idioma;
                this.last_idioma = idioma;
                crate::idioma::fijar_actual(idioma);
                let _ = crate::ambientes::carga::recargar(idioma);
                this.stores.catalog.update(cx, |catalog, cx| {
                    catalog.refresh_idioma(prev, idioma);
                    cx.notify();
                });
                this.stores.perfiles.update(cx, |perfiles, cx| {
                    perfiles.set_idioma(idioma);
                    cx.notify();
                });
            }
            super::artwork::set_static_mode_hint(static_mode);
            super::artwork::set_dark_mode_hint(dark_mode);
            this.palette = palette;
            this.session_dock.update(cx, |_, cx| cx.notify());
            this.filters_popover.update(cx, |_, cx| cx.notify());
            this.teso.update(cx, |_, cx| cx.notify());
            this.split_editor.update(cx, |_, cx| cx.notify());
            this.sections.update(cx, |view, cx| {
                view.idioma = idioma;
                view.teso = teso;
                view.static_mode = static_mode;
                view.set_palette(palette, cx);
            });
            this.modes_modal.update(cx, |view, cx| {
                view.idioma = idioma;
                view.static_mode = static_mode;
                view.set_palette(palette, cx);
            });
            this.controller_lab
                .update(cx, |view, cx| view.set_palette(palette, cx));
            this.library_view.update(cx, |_, cx| cx.notify());
            cx.notify();
        })
        .detach();

        cx.observe(&stores.perfiles, |this, _, cx| {
            let teso = this.stores.mi_teso(cx);
            this.session_dock.update(cx, |_, cx| cx.notify());
            this.sections.update(cx, |view, cx| {
                view.teso = teso;
                cx.notify();
            });
            cx.notify();
        })
        .detach();

        let session_store = stores.session.clone();
        cx.observe(&session_store, |this, _, cx| {
            let _ = this.stores.session.read(cx);
            this.library_view.update(cx, |_, cx| cx.notify());
            cx.notify();
        })
        .detach();

        let catalog_store = stores.catalog.clone();
        cx.observe(&catalog_store, |this, _, cx| {
            let catalog = this.stores.catalog.read(cx);
            let idioma = crate::idioma::actual();
            let known = this.dice_games.as_ref().is_some_and(|(before, games)| {
                *before == idioma
                    && games.len() == catalog.games.len()
                    && games.iter().zip(&catalog.games).all(|(a, b)| Rc::ptr_eq(a, b))
            });
            if !catalog.demo && !known {
                let games: Vec<_> = catalog.games.iter().map(|game| (&**game).into()).collect();
                this.dice_games = Some((idioma, catalog.games.clone()));
                this.modes_modal.update(cx, |modal, cx| {
                    modal.set_games(games);
                    cx.notify();
                });
            }
            this.library_view.update(cx, |_, cx| cx.notify());
            this.session_dock.update(cx, |_, cx| cx.notify());
            if this.section != NavSection::Bibliotecas {
                this.sections.update(cx, |_, cx| cx.notify());
                this.controller_lab.update(cx, |_, cx| cx.notify());
            }
            cx.notify();
        })
        .detach();

        let focus_handle = cx.focus_handle();
        session_dock.update(cx, |dock, _| dock.set_home_focus(focus_handle.clone()));

        Self {
            section: stores.nav_section,
            stores,
            command_tx,
            focus_handle,
            library_view,
            sections,
            modes_modal,
            dice_games: None,
            session_dock,
            filters_popover,
            settings_popover,
            controller_lab,
            teso,
            split_editor,
            palette,
            last_idioma: initial_idioma,
            sofa: Transition::default(),
            intensity: Transition::default(),
            dragging_card: false,
            dropped: None,
            flight: None,
            query: String::new(),
            search_motion: SearchBarMotion::new(startup == StartupView::BibliotecaBusqueda),
            filters_open: startup == StartupView::Filtros,
            settings_open: matches!(
                startup,
                StartupView::Ajustes
                    | StartupView::AjustesAmbientes
                    | StartupView::AjustesLocales
                    | StartupView::AjustesAviso
            ),
            first_frame_scheduled: false,
            window_revealed: Arc::new(AtomicBool::new(false)),
            applied_chrome: None,
        }
    }

    fn sync_search_query(&mut self, cx: &mut Context<Self>) {
        self.library_view.update(cx, |library, _| library.to_top());
        let query = self.query.clone();
        self.stores.catalog.update(cx, |catalog, cx| {
            catalog.search_query = query;
            cx.notify();
        });
    }

    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let immediate = self.stores.theme_atmosphere.read(cx).reduce_motion || cx.reduce_motion();
        self.search_motion
            .set_expanded(true, immediate, Instant::now());
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn collapse_search(&mut self, cx: &mut Context<Self>) {
        let immediate = self.stores.theme_atmosphere.read(cx).reduce_motion || cx.reduce_motion();
        if self
            .search_motion
            .set_expanded(false, immediate, Instant::now())
        {
            cx.notify();
        }
    }

    /// Olvida lo buscado y cierra la barra.
    fn leave_search(&mut self, cx: &mut Context<Self>) {
        if !self.query.is_empty() {
            self.query.clear();
            self.sync_search_query(cx);
        }
        self.collapse_search(cx);
    }

    fn section_button(
        &self,
        id: &'static str,
        label: &'static str,
        section: NavSection,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let active = self.section == section;
        let palette = self.palette;

        let element = div()
            .id(SharedString::from(format!("navrail-{id}")))
            .sofa()
            .w(px(48.0))
            .h(px(48.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .rounded(px(palette.radio(14.0)))
            .cursor_pointer()
            .role(Role::Button)
            .aria_label(label)
            .tooltip(move |_, cx| super::theme::hint(label, cx))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                let vuelve = this.section != section;
                this.section = section;
                if let Some(page) = Self::secondary_section(section) {
                    this.sections.update(cx, |view, cx| {
                        view.set_section(page, cx);
                        if vuelve {
                            view.releer_handlers(cx);
                        }
                    });
                }
                if section == NavSection::Mandos {
                    // El icono siempre lleva a la portada.
                    this.controller_lab.update(cx, |lab, cx| lab.close_seat(cx));
                }
                cx.notify();
            }))
            .child(Self::section_icon(
                section,
                if active {
                    palette.on_accent()
                } else {
                    palette.ink_muted
                },
            ));
        super::theme::buttons::Button {
            element,
            id,
            selected: active,
            instant: self.stores.theme_atmosphere.read(cx).reduce_motion || cx.reduce_motion(),
            height: 48.,
            colors: (
                palette.surface,
                palette.surface_2,
                palette.accent,
            ),
            border: false,
        }
    }
    fn section_icon(section: NavSection, color: u32) -> Div {
        super::artwork::render_nav_icon(section, color)
    }

    fn nav_items(&self, cx: &App) -> Vec<(&'static str, &'static str, NavSection)> {
        let idioma = self.stores.idioma(cx);
        let demo = self.stores.catalog.read(cx).show_examples();
        [
            ("Bibliotecas", crate::idioma::general::NAV_BIBLIOTECAS.get(idioma), NavSection::Bibliotecas),
            ("Handlers", crate::idioma::general::NAV_HANDLERS.get(idioma), NavSection::Handlers),
            ("Mods", crate::idioma::general::NAV_MODS.get(idioma), NavSection::Mods),
            ("Amigos", crate::idioma::general::NAV_AMIGOS.get(idioma), NavSection::Amigos),
            ("Doctor", crate::idioma::general::NAV_DOCTOR.get(idioma), NavSection::Doctor),
            ("Mandos", crate::idioma::general::NAV_MANDOS.get(idioma), NavSection::Mandos),
        ]
        .into_iter()
        .filter(|(_, _, section)| section.available(demo))
        .collect()
    }

    fn render_navrail(&self, cx: &mut Context<Self>) -> Div {
        let idioma = self.stores.idioma(cx);
        let demo = self.stores.catalog.read(cx).show_examples();
        let palette = self.palette;
        let settings_label = crate::idioma::general::AJUSTES.get(idioma);
        let sections: Vec<_> = self
            .nav_items(cx)
            .into_iter()
            .map(|(id, label, section)| self.section_button(id, label, section, cx))
            .collect();

        div()
            .w(px(64.0))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .bg(palette.surface_color())
            .border_color(palette.border_color())
            .border_r_2()
            .child(ambiente::barra(palette, palette.surface, false))
            .child(
                div()
                    .w(px(64.0))
                    .h(px(60.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .window_control_area(WindowControlArea::Drag)
                    .child(super::artwork::app_logo(40)),
            )
            .children(sections)
            .child(div().flex_1())
            .child(TesoView::boton(&self.teso, palette, cx))
            .when(demo, |el| el.child(
                div()
                    .id("navrail-lan")
                    .w(px(52.0))
                    .h(px(38.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(3.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .text_size(px(10.0))
                    .text_color(palette.muted_color())
                    .hover(|style| style.bg(palette.surface_2_color()))
                    .child(
                        div()
                            .w(px(8.0))
                            .h(px(8.0))
                            .rounded(px(8.0))
                            .bg(rgb(0x43B581)),
                    ).child("LAN"),
            ))
            .child(
                div()
                    .id("navrail-settings")
                    .sofa()
                    .w(px(52.0))
                    .h(px(42.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(3.0))
                    .rounded(px(palette.radio(14.0)))
                    .cursor_pointer()
                    .role(Role::Button)
                    .aria_label(settings_label)
                    .tooltip(move |_, cx| super::theme::hint(settings_label, cx))
                    .bg(if self.settings_open {
                        palette.accent_color()
                    } else {
                        palette.surface_color()
                    })
                    .when(!self.settings_open, |el| {
                        el.hover(|style| style.bg(palette.surface_2_color()))
                    })
                    .on_click(cx.listener(|this, _event, _window, cx| {
                        this.settings_open = !this.settings_open;
                        this.filters_open = false;
                        this.filters_popover.update(cx, |fp, cx| fp.set_open(false, cx));
                        cx.notify();
                    }))
                    .child(super::artwork::line_icon(r#"<circle cx="12" cy="12" r="4"/><path d="M9 4l1-2h4l1 2 3 1 2 3-1 3 2 3-2 4-3 1-2 3h-4l-2-3-3-1-2-4 2-3-1-3 2-3z"/>"#,if self.settings_open {palette.on_accent()} else {palette.ink_muted},22))
                    ,
            )
            .child(
                div()
                    .h(px(28.0))
                    .flex()
                    .items_center()
                    .text_size(px(10.0))
                    .text_color(palette.muted_color())
                    .child(concat!("v", env!("CARGO_PKG_VERSION"))),
            )
    }

    fn render_topbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let idioma = self.stores.idioma(cx);
        let palette = self.palette;
        let sofa_mode = self.stores.theme_atmosphere.read(cx).couch_mode;
        let immediate = self.stores.theme_atmosphere.read(cx).reduce_motion || cx.reduce_motion();
        let (progress, animating) = self.search_motion.sample(Instant::now(), immediate);
        if animating {
            window.request_animation_frame();
        }

        let is_expanded_or_opening = progress > 0.001;
        let vw = f32::from(window.viewport_size().width);
        let bar_w = vw - 64. - WINDOW_CONTROLS_WIDTH;
        let compact = bar_w < 580.;
        // Sin mandos no hay botones que explicar.
        let hints =
            sofa_mode && bar_w > 960. && self.stores.session.read(cx).connected_pads() > 0;
        let can_go_back = self.can_go_back(cx);
        let (pill, pill_w) = match self.board_pill(bar_w, cx) {
            Some((pill, width)) => (Some(pill), width),
            None => (None, 0.),
        };
        let search_room = (bar_w
            - if compact {
                245.
            } else if hints {
                520.
            } else {
                380.
            }
            - pill_w)
            .max(SEARCH_COLLAPSED_WIDTH);
        let cur_w = SearchBarMotion::width_px(progress).min(search_room);
        // Con poco sitio, el atajo cortaría lo que se escribe.
        let shows_shortcut = search_room >= 210.;
        let sofa = self
            .sofa
            .sample(sofa_mode as u8 as f32, 140., ease, immediate, window);
        let sofa_icon = r#"<path d="M5 12V7q0-3 3-3h8q3 0 3 3v5M5 18v2m14-2v2M2 12a2 2 0 0 1 4 0v2h12v-2a2 2 0 0 1 4 0v4q0 2-2 2H4q-2 0-2-2Z"/>"#;
        let sofa_color = mix(palette.border, 0x39c87c, sofa);
        let sofa_size = 38. + 2. * sofa;
        let store = self.stores.theme_atmosphere.clone();
        let icon_left = SearchBarMotion::icon_left_px(progress);
        let content_alpha = SearchBarMotion::content_opacity(progress);
        let box_alpha = (progress * 255.0).round() as u8;
        let query_empty = self.query.is_empty();
        let query_text = if query_empty {
            let text = if search_room < 160. {
                crate::idioma::general::BUSCAR_CORTO
            } else {
                crate::idioma::general::BUSCAR_JUEGOS_PLACEHOLDER
            };
            SharedString::from(text.get(idioma))
        } else {
            SharedString::from(self.query.clone())
        };
        let border_col = if self.search_motion.expanded {
            palette.accent
        } else {
            palette.border
        };

        let mut search_box = div()
            .id("topbar-search")
            // Con el mando no se escribe: aquí solo se llega con Tab.
            .sofa_tab()
            .focus_visible(move |s| s.bg(super::color_alpha(palette.warn, 90)))
            .relative()
            .w(px(cur_w))
            .h(px(SEARCH_COLLAPSED_HEIGHT))
            .rounded(px(palette.radio(shape::CONTROL)))
            .overflow_hidden()
            .cursor_pointer()
            .role(Role::SearchInput)
            .aria_label(crate::idioma::general::BUSCAR_JUEGOS.get(idioma))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event, window, cx| {
                    cx.stop_propagation();
                    if !this.search_motion.expanded {
                        this.open_search(window, cx);
                    } else {
                        this.focus_handle.focus(window, cx);
                    }
                }),
            )
            .on_click(cx.listener(|this, _event, window, cx| {
                cx.stop_propagation();
                if !this.search_motion.expanded {
                    this.open_search(window, cx);
                } else {
                    this.focus_handle.focus(window, cx);
                }
            }));

        if is_expanded_or_opening {
            search_box = search_box
                .bg(super::color_alpha(palette.surface, box_alpha))
                .border_2()
                .border_color(super::color_alpha(border_col, box_alpha));
        } else {
            let hover_bg = super::color_alpha(palette.surface_2, 165);
            search_box = search_box.hover(move |s| s.bg(hover_bg));
        }

        search_box = search_box.child(
            div()
                .absolute()
                .left(px(icon_left))
                .top(px((SEARCH_COLLAPSED_HEIGHT - 16.0) * 0.5))
                .child(super::artwork::line_icon(
                    r#"<circle cx="10" cy="10" r="7"/><path d="M15 15l6 6"/>"#,
                    if self.search_motion.expanded {
                        palette.ink
                    } else {
                        palette.ink_muted
                    },
                    16,
                )),
        );

        if content_alpha > 0.01 {
            let caret: AnyElement = if immediate {
                div()
                    .w(px(1.5))
                    .h(px(15.0))
                    .rounded_full()
                    .bg(palette.accent_text_color())
                    .into_any_element()
            } else {
                div()
                    .w(px(1.5))
                    .h(px(15.0))
                    .rounded_full()
                    .bg(palette.accent_text_color())
                    .with_animation(
                        "search-caret-blink",
                        Animation::new(Duration::from_millis(1050)).repeat(),
                        |el, t| {
                            let v = 0.5 - 0.5 * (std::f32::consts::TAU * t).cos();
                            el.opacity(0.2 + 0.8 * v)
                        },
                    )
                    .into_any_element()
            };

            let mut text_row = div()
                .absolute()
                .left(px(34.0))
                .right(px(if shows_shortcut { 62. } else { 10. }))
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .gap(px(2.0))
                .overflow_hidden()
                .opacity(content_alpha)
                .text_size(px(13.5))
                .text_color(if query_empty {
                    palette.muted_color()
                } else {
                    palette.ink_color()
                });

            if query_empty {
                if self.search_motion.expanded {
                    text_row = text_row.child(caret);
                }
                text_row = text_row.child(div().truncate().child(query_text));
            } else {
                text_row = text_row.child(div().truncate().child(query_text));
                if self.search_motion.expanded {
                    text_row = text_row.child(caret);
                }
            }

            search_box = search_box.child(text_row).when(shows_shortcut, |el| el.child(
                div()
                    .absolute()
                    .right(px(8.0))
                    .top(px((SEARCH_COLLAPSED_HEIGHT - 20.0) * 0.5))
                    .h(px(20.0))
                    .px(px(6.0))
                    .flex()
                    .items_center()
                    .rounded(px(4.0))
                    .bg(palette.surface_2_color())
                    .opacity(content_alpha)
                    .text_size(px(10.0))
                    .text_color(palette.muted_color())
                    .child("Ctrl+K"),
            ));
        }

        div()
            .h(px(56.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .px(px(18.0))
            .bg(
                if palette.estilo.fondo == Fondo::Liso {
                    palette.bg_color()
                } else {
                    super::color_alpha(palette.bg, 214)
                },
            )
            .border_color(palette.border_color())
            .border_b_2()
            .child(ambiente::barra(palette, palette.bg, true))
            .child(
                div()
                    .w(px(cur_w))
                    .h(px(SEARCH_COLLAPSED_HEIGHT))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_start()
                    .child(search_box),
            )
            .child(
                div()
                    .size(px(40.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .child({
                        let sofa_label = crate::idioma::general::MODO_SOFA.get(idioma);
                        div()
                            .id("sofa-toggle")
                            .sofa()
                            .size(px(sofa_size))
                            .rounded(px(palette.radio(shape::CONTROL)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .role(Role::Button)
                            .aria_label(sofa_label)
                            .bg(rgb(mix(palette.surface, 0x39c87c, 0.2 * sofa)))
                            .border_2()
                            .border_color(rgb(sofa_color))
                            .tooltip(move |_, cx| super::theme::hint(sofa_label, cx))
                            .on_click(move |_, _, cx| {
                                store.update(cx, |theme, cx| {
                                    theme.couch_mode = !theme.couch_mode;
                                    cx.notify();
                                })
                            })
                            .child(
                                super::artwork::line_icon(sofa_icon, palette.ink_muted, 20)
                                    .absolute()
                                    .opacity(1. - sofa),
                            )
                            .child(
                                super::artwork::line_icon(sofa_icon, 0x39c87c, 20).opacity(sofa),
                            )
                    }),
            )
            .when(hints, |el| {
                let [choose, back] = self.stores.session.read(cx).sofa_labels();
                let key = |button: &'static str, color: u32, action: &'static str| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .size(px(24.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(rgb(color))
                                .text_size(px(12.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(0x17132a))
                                .child(button),
                        )
                        .child(action)
                };
                el.child(
                    div()
                        .flex()
                        .gap(px(14.))
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.muted_color())
                        .child(key(choose, 0x39c87c, crate::idioma::general::SOFA_ELEGIR.get(idioma)))
                        .child(
                            key(back, 0xff7c97, crate::idioma::general::SOFA_VOLVER.get(idioma))
                                .when(!can_go_back, |el| el.opacity(0.35)),
                        ),
                )
            })
            // Solo el hueco libre arrastra la ventana, para no robar clics a los botones.
            .child(div().flex_1().h_full().window_control_area(WindowControlArea::Drag))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .mr(px(WINDOW_CONTROLS_WIDTH - 8.))
                    .children(pill)
                    .child(self.topbar_button(
                        compact,
                        immediate,
                        "Modos",
                        crate::idioma::general::MODOS.get(idioma),
                        false,
                        0,
                        cx.listener(|this, _, _, cx| {
                            this.filters_open = false;
                            this.filters_popover
                                .update(cx, |fp, cx| fp.set_open(false, cx));
                            this.settings_open = false;
                            this.modes_modal.update(cx, |modal, cx| modal.show(cx));
                            cx.notify();
                        }),
                    ))
                    .child(self.topbar_button(
                        compact,
                        immediate,
                        "Filtros",
                        crate::idioma::general::FILTROS.get(idioma),
                        self.filters_open,
                        self.filters_popover.read(cx).active_filter_count(),
                        cx.listener(|this, _event, _window, cx| {
                            this.filters_open = !this.filters_open;
                            this.settings_open = false;
                            let open = this.filters_open;
                            this.filters_popover
                                .update(cx, |fp, cx| fp.set_open(open, cx));
                            cx.notify();
                        }),
                    )),
            )
    }

    /// Quién está en la mesa y con qué juego; abre el tablero. Con el tablero abierto sobra:
    /// ahí ya se ve lo mismo. Devuelve también su ancho.
    fn board_pill(&self, bar_w: f32, cx: &mut Context<Self>) -> Option<(Stateful<Div>, f32)> {
        let idioma = self.stores.idioma(cx);
        let p = self.palette;
        if !shows_board_pill(self.stores.session.read(cx).dock) {
            return None;
        }
        let (shown, extra) = topbar_seats(self.stores.players(cx).into());
        let tesos = self.stores.tesos(cx);
        let title = self.stores.selected_game(cx).map_or_else(
            || crate::idioma::general::SIN_JUEGO.get(idioma).to_owned(),
            |game| game.title.clone(),
        );
        let show_board_label = crate::idioma::general::MOSTRAR_TABLERO.get(idioma);
        let with_title = bar_w >= 760.;
        let size = if with_title { 22. } else { 18. };
        let width = 34.
            + shown as f32 * (size + 3.)
            + if extra > 0 { 22. } else { 0. }
            + if with_title { 98. } else { 0. };
        let pill = div()
            .id("topbar-board")
            .sofa()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .w(px(width))
            .h(px(40.))
            .gap(px(3.))
            .rounded(px(p.radio(shape::CONTROL)))
            .border_2()
            .border_color(rgb(p.border))
            .bg(rgb(p.surface))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .tab_index(0)
            .hover(move |s| s.border_color(rgb(p.ink_muted)))
            .focus_visible(move |s| s.border_color(rgb(p.warn)))
            .role(Role::Button)
            .aria_label(show_board_label)
            .tooltip(move |_, cx| super::theme::hint(show_board_label, cx))
            .children((0..shown).map(|seat| asiento(seat, size, &tesos[seat], None)))
            .when(extra > 0, |el| el.child(format!("+{extra}")))
            .when(with_title, |el| {
                el.child(div().ml(px(4.)).w(px(80.)).truncate().child(title))
            })
            .child(super::artwork::line_icon(
                r#"<path d="M5 15l7-7 7 7"/>"#,
                p.ink_muted,
                14,
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.stores.session.update(cx, |session, cx| {
                    session.show_dock();
                    cx.notify();
                });
            }));
        Some((pill, width))
    }

    fn topbar_button<F>(
        &self,
        compact: bool,
        instant: bool,
        id: &'static str,
        label: &'static str,
        active: bool,
        badge_count: usize,
        on_click: F,
    ) -> impl IntoElement + use<F>
    where
        F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    {
        let palette = self.palette;

        let element=div()
            .id(SharedString::from(format!("topbar-button-{id}")))
            .sofa()
            .h(px(32.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .rounded(px(palette.radio(shape::CONTROL)))
            .cursor_pointer()
            .text_size(px(13.0))
            .text_color(if active {
                palette.ink_color()
            } else {
                palette.muted_color()
            })
            .bg(if active {
                palette.surface_2_color()
            } else {
                palette.surface_color()
            })
            .border_color(if active {
                palette.accent_color()
            } else {
                palette.border_color()
            })
            .border_2()
            .on_click(on_click)
            .gap(px(8.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(super::artwork::line_icon(
                if id == "Modos" {
                    r#"<g transform="rotate(-15 12 12)"><rect x="3" y="3" width="18" height="18" rx="4"/><path d="M7 7h1M12 12h1M16 17h1"/></g>"#
                } else {
                    r#"<path d="M3 6h18M6 12h12M10 18h4"/>"#
                },
                palette.ink_muted,
                18,
            ))
            .justify_center().tooltip(move|_,cx|super::theme::hint(label,cx)).when(!compact,|el|el.child(label))
            .when(badge_count > 0 && !compact, |el| {
                el.child(
                    div()
                        .min_w(px(18.0))
                        .h(px(18.0))
                        .px(px(5.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(palette.accent_color())
                        .text_size(px(10.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(palette.on_accent()))
                        .child(badge_count.to_string()),
                )
            })
    ;
        super::theme::buttons::Button {
            element,
            id,
            selected: active,
            instant,
            height: 40.,
            colors: (
                palette.border,
                if id == "Filtros" {
                    palette.accent
                } else {
                    palette.ink_muted
                },
                palette.accent,
            ),
            border: true,
        }
    }

    fn secondary_section(section: NavSection) -> Option<Section> {
        match section {
            NavSection::Handlers => Some(Section::Handlers),
            NavSection::Mods => Some(Section::Mods),
            NavSection::Amigos => Some(Section::Friends),
            NavSection::Doctor => Some(Section::Doctor),
            NavSection::Bibliotecas | NavSection::Mandos => None,
        }
    }

    /// Botones de la ventana dentro de la barra de la app, en lugar de la barra de Windows.
    fn render_window_controls(&self, window: &Window) -> Div {
        let p = self.palette;
        let max = if window.is_maximized() {
            r#"<path d="M9 7V5h10v10h-2M5 9h10v10H5Z"/>"#
        } else {
            r#"<path d="M6 6h12v12H6Z"/>"#
        };
        let button = |id, area, icon: &'static str, hover: Rgba| {
            div()
                .id(id)
                .w(px(46.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .occlude()
                .window_control_area(area)
                .hover(move |s| s.bg(hover))
                .child(super::artwork::line_icon(icon, p.ink, 16))
        };
        let soft = rgb(p.surface_2);
        div()
            .absolute()
            .top_0()
            .right_0()
            .w(px(WINDOW_CONTROLS_WIDTH))
            .h(px(36.))
            .flex()
            .child(button("window-min", WindowControlArea::Min, r#"<path d="M6 12h12"/>"#, soft))
            .child(button("window-max", WindowControlArea::Max, max, soft))
            .child(button(
                "window-close",
                WindowControlArea::Close,
                r#"<path d="M6 6l12 12M18 6L6 18"/>"#,
                rgb(p.accent),
            ))
    }

    /// `bottom` es el alto que tapa el tablero. La biblioteca lo deja al final de su propio
    /// desplazamiento; las demás secciones terminan antes.
    fn render_content(&self, bottom: f32, clip: f32) -> Div {
        let content = div().flex_1().min_w(px(0.0)).h_full().overflow_hidden();
        match self.section {
            NavSection::Bibliotecas => content.pb(px(clip)).child(self.library_view.clone()),
            NavSection::Mandos => content
                .p(px(24.0))
                .pb(px(24.0 + bottom))
                .child(self.controller_lab.clone()),
            _ => content.pb(px(bottom)).child(self.sections.clone()),
        }
    }

    /// Zona donde soltar una carta. Con el tablero cerrado enseña dónde va a aparecer.
    fn render_drop_target(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let accent = p.accent;
        let instant = self.stores.theme_atmosphere.read(cx).reduce_motion || cx.reduce_motion();
        let closed = !self.stores.session.read(cx).dock.is_open();
        let style = self.stores.theme_atmosphere.read(cx).dock_style;
        let panel = drop_panel(&self.stores, window.viewport_size(), cx);
        let tint = move |closed_mix: f32, alpha: u8| {
            if closed {
                rgb(mix(p.surface, accent, closed_mix))
            } else {
                super::color_alpha(accent, alpha)
            }
        };
        let target = div()
            .id("board-card-target")
            .absolute()
            .left(px(panel.x))
            .top(px(panel.y))
            .w(px(panel.w))
            .h(px(panel.h))
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .map(|el| match style {
                DockStyle::Mesa => el.rounded_t(px(44.)),
                DockStyle::Lateral => el,
                DockStyle::Bandeja | DockStyle::Libro => el.rounded(px(p.radio(shape::PANEL))),
            })
            .border_2()
            .border_color(rgb(accent))
            .bg(tint(0.18, 46))
            .drag_over::<DraggedGame>(move |style, _, _, _| style.bg(tint(0.36, 78)))
            .when(closed, |el| {
                el.border_dashed()
                    .p(px(10.))
                    .text_center()
                    .text_size(px(14.))
                    .font_weight(FontWeight::BOLD)
                    .child(crate::idioma::general::SUELTA_AQUI_PARA_JUGAR.get(self.stores.idioma(cx)))
            })
            .on_drop(cx.listener(|this, card: &DraggedGame, _, cx| {
                this.stores.choose_game(card.canonical_id.clone(), cx);
                this.dropped = Some((Instant::now(), card.title.clone()));
                cx.spawn(async move |weak, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(2400))
                        .await;
                    let _ = weak.update(cx, |_, cx| cx.notify());
                })
                .detach();
                this.dragging_card = false;
                cx.notify();
            }));
        if instant {
            target.into_any_element()
        } else {
            target
                .with_animation(
                    "board-pulse",
                    Animation::new(Duration::from_millis(960)).repeat(),
                    |el, t| el.opacity(0.85 - 0.15 * (std::f32::consts::TAU * t).cos()),
                )
                .into_any_element()
        }
    }

    /// La carta elegida vuela desde donde se hizo clic hasta la carátula del tablero.
    fn render_flight(
        &mut self,
        immediate: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let (start, card) = self.flight.as_ref()?;
        let elapsed = start.elapsed().as_secs_f32() * 1000.;
        let Some(t) = flight_progress(elapsed, immediate) else {
            self.flight = None;
            return None;
        };
        window.request_animation_frame();
        let style = self.stores.theme_atmosphere.read(cx).dock_style;
        let full = self.stores.session.read(cx).dock == DockState::Completo;
        let panel = drop_panel(&self.stores, window.viewport_size(), cx);
        let players = self.stores.players(cx).into();
        let (x, y, to_w) = cover_spot(style, full, panel, players);
        let lerp = |a: f32, b: f32| a + (b - a) * t;
        let w = lerp(130., to_w);
        let h = w * 1.25;
        let x = lerp(card.from.x.into(), x + 64.);
        // Un arco leve: sube un poco antes de caer en el tablero.
        let y = lerp(card.from.y.into(), y + 56.) - 36. * (std::f32::consts::PI * t).sin();
        let game = &card.game;
        Some(
            div()
                .absolute()
                .left(px(x - w / 2.))
                .top(px(y - h / 2.))
                .w(px(w))
                .h(px(h))
                .rounded(px(12.))
                .overflow_hidden()
                .border_3()
                .border_color(rgb(0xF2B632))
                .opacity(1. - ((t - 0.85) / 0.15).clamp(0., 1.))
                .child(super::artwork::cover_for_spec(
                    super::artwork::CoverSpec {
                        game_id: &game.canonical_id,
                        reference: super::u7_data::art_for(&game.canonical_id),
                        title: (!game.sample).then_some(&game.title),
                        thumbnail_path: game.cover_path.as_deref(),
                        installed: true,
                        radius: 8.,
                        static_mode: true,
                        show_cloud_chip: false,
                        hover_group: None,
                    },
                    160.,
                    200.,
                ).size_full()),
        )
    }

    /// La flecha abajo pasa del abanico a «Todos» si no hay nada encima.
    fn fan_to_all(&mut self, cx: &mut Context<Self>) -> bool {
        self.section == NavSection::Bibliotecas
            && !self.settings_open
            && !self.filters_open
            && !self.modes_modal.read(cx).open
            && self.library_view.update(cx, |view, cx| view.show_all(cx))
    }

    /// Escape cierra lo que esté encima y, si no hay nada, baja un nivel el tablero.
    fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.settings_open {
            if !self.settings_popover.aviso_local.cerrar() && !self.settings_popover.close_atmospheres() {
                self.settings_open = false;
            }
        } else if self.filters_open {
            self.filters_open = false;
            self.filters_popover
                .update(cx, |fp, cx| fp.set_open(false, cx));
        } else if !self.modes_modal.read(cx).open && self.stores.session.read(cx).dock.is_open() {
            self.session_dock.update(cx, |dock, cx| dock.step_back(window, cx));
        } else {
            return false;
        }
        cx.notify();
        true
    }
}
impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome_key = (self.palette.is_dark(), self.palette.bg, self.palette.ink);
        if self.applied_chrome != Some(chrome_key) {
            if let Some(hwnd) = crate::window_hwnd(window) {
                tessel_win32_ffi::window_ops::apply_window_theme(
                    hwnd,
                    chrome_key.0,
                    chrome_key.1,
                    chrome_key.2,
                );
            }
            self.applied_chrome = Some(chrome_key);
        }

        if !self.first_frame_scheduled {
            self.first_frame_scheduled = true;
            // Sin foco inicial no llegan Ctrl+K ni el texto de la búsqueda.
            self.focus_handle.focus(window, cx);
            self.start_pads(window, cx);
            let revealed = Arc::clone(&self.window_revealed);
            let fallback_revealed = Arc::clone(&self.window_revealed);
            let fallback_hwnd = crate::window_hwnd(window);

            window.on_next_frame(move |window, _cx| {
                if revealed
                    .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
                {
                    if let Some(hwnd) = crate::window_hwnd(window) {
                        tessel_win32_ffi::window_ops::set_window_cloaked(hwnd, false);
                    }
                    crate::perf::mark_first_frame();
                    crate::perf::mark_window_visible();
                }
            });

            cx.spawn(async move |_this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                if fallback_revealed
                    .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
                {
                    if let Some(hwnd) = fallback_hwnd {
                        tessel_win32_ffi::window_ops::set_window_cloaked(hwnd, false);
                    }
                    crate::perf::mark_first_frame();
                    crate::perf::mark_window_visible();
                }
            })
            .detach();
        }

        super::artwork::begin_covers();
        let theme = self.stores.theme_atmosphere.read(cx).clone();
        sofa::begin_frame(theme.couch_mode, cx);
        let immediate = theme.reduce_motion || cx.reduce_motion();
        let still_background = theme.still_background(cx.reduce_motion());
        let intensity =
            self.intensity
                .sample(theme.background_pct() as f32, 140., ease, immediate, window);
        if !cx.has_active_drag() {
            self.dragging_card = false;
        }
        if self.dragging_card {
            window.request_animation_frame();
        }
        if self
            .dropped
            .as_ref()
            .is_some_and(|(start, _)| start.elapsed() >= Duration::from_millis(2640))
        {
            self.dropped = None;
        }

        let close_settings = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.settings_open = false;
            cx.notify();
        });

        let topbar = self.render_topbar(window, cx);
        let space = dock_space(&self.stores, window.viewport_size(), cx);
        let covered = space.bottom;
        // Lo que se le pregunta a un mando va antes que un aviso, que espera su turno.
        let idioma = theme.idioma;
        let session = self.stores.session.read(cx);
        let question = session.question(idioma);
        let asking = question.is_some();
        let notice = question.or_else(|| session.notice.clone());
        let flight = self.render_flight(immediate, window, cx);
        let drop_target = self
            .dragging_card
            .then(|| self.render_drop_target(window, cx));

        div()
            .relative()
            .flex()
            .flex_1()
            .size_full()
            .bg(self.palette.bg_color())
            .font_family(crate::fonts::family())
            .text_color(self.palette.ink_color())
            .track_focus(&self.focus_handle)
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(|this, _: &NextControl, window, cx| this.tab(false, window, cx)))
            .on_action(cx.listener(|this, _: &PreviousControl, window, cx| this.tab(true, window, cx)))
            .child(sofa::only_from_here())
            // Quien usa el ratón o el teclado aquí ya volvió del juego.
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                if sofa::rest() {
                    cx.notify();
                }
                this.controller(cx, ControllerStore::back_from_game);
            }))
            .capture_key_down(cx.listener(|this, _, _, cx| {
                this.controller(cx, ControllerStore::back_from_game);
            }))
            .on_drag_move::<DraggedGame>(cx.listener(|this, _, _, cx| {
                if !this.dragging_card {
                    this.dragging_card = true;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev, _window, cx| {
                    if this.search_motion.expanded && this.query.is_empty() {
                        this.collapse_search(cx);
                    }
                }),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let ks = &event.keystroke;
                // El foco puede estar en un aviso, encima del editor: lo de abajo sigue sin enterarse.
                if this.split_editor.read(cx).is_open() {
                    if ks.key == "escape" {
                        this.split_editor.update(cx, |editor, cx| editor.back(window, cx));
                    }
                    cx.stop_propagation();
                    return;
                }
                if opens_search(ks) {
                    // Con Modos o el aviso de juegos locales abierto, el teclado es suyo.
                    let aviso = this.settings_open && this.settings_popover.aviso_local.abierto();
                    if !aviso && !this.modes_modal.read(cx).open {
                        this.open_search(window, cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                if let Some(direction) = split_editor::arrow(&ks.key).filter(|_| !ks.modifiers.modified()) {
                    this.arrow(direction, window, cx);
                    cx.stop_propagation();
                    return;
                }
                if !this.search_motion.expanded {
                    if ks.key == "escape" && this.step_back(window, cx) {
                        cx.stop_propagation();
                    }
                    return;
                }
                if ks.key == "escape" {
                    this.leave_search(cx);
                    cx.stop_propagation();
                } else if ks.key == "backspace" {
                    if this.query.pop().is_some() {
                        this.sync_search_query(cx);
                        cx.notify();
                    }
                    cx.stop_propagation();
                } else if !ks.modifiers.control && !ks.modifiers.alt && !ks.modifiers.platform {
                    if let Some(ch) = ks.key_char.as_deref() {
                        if !ch.is_empty() && ch.chars().all(|c| !c.is_control()) {
                            this.query.push_str(ch);
                            this.sync_search_query(cx);
                            cx.notify();
                            cx.stop_propagation();
                        }
                    }
                }
            }))
            .on_key_up(cx.listener(|this, _: &KeyUpEvent, window, cx| this.after_choosing(window, cx)))
            .child(ambiente::fondo(self.palette, intensity.round() as u8, still_background))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .h_full()
                    .overflow_hidden()
                    .child(self.render_navrail(cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .h_full()
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            .child(topbar)
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_h(px(0.0))
                                    .flex()
                                    .child(self.render_content(covered, space.clip))
                                    .child(self.session_dock.clone())
                                    .children(drop_target),
                            ),
                    ),
            )
            .children(flight)
            .when_some(self.dropped.as_ref(), |el, (start, title)| {
                let ms = start.elapsed().as_secs_f32() * 1000.;
                let v = if immediate {
                    1.
                } else {
                    ease_out((ms.min(2620. - ms)) / 220.)
                };
                if ms < 220. || ms >= 2400. {
                    window.request_animation_frame();
                }
                el.child(
                    div()
                        .absolute()
                        .left(px(84.))
                        .bottom(px(8. + 10. * v + covered))
                        .opacity(v)
                        .rounded(px(self.palette.radio(shape::CONTROL)))
                        .shadow(self.palette.drop_shadow((5., 6.)))
                        .bg(self.palette.surface_2_color())
                        .border_2()
                        .border_color(self.palette.ok_color())
                        .px(px(14.))
                        .py(px(10.))
                        .max_w(px(320.))
                        .truncate()
                        .text_size(px(13.))
                        .child(crate::idioma::general::juego_en_tablero(idioma, title)),
                )
            })
            .child(self.filters_popover.clone())
            .child(self.settings_popover.layer(
                self.settings_open,
                &self.stores,
                &self.command_tx,
                window,
                cx,
                close_settings,
            ))
            .child(self.modes_modal.clone())
            .child(self.teso.clone())
            .child(self.split_editor.clone())
            // Encima de los paneles: dice qué pasó con lo que se acaba de pulsar en ellos.
            .when_some(notice, |el, notice| {
                let session = self.stores.session.clone();
                let warn = self.palette.warn;
                let place = self.settings_open.then(|| {
                    let width = f32::from(window.viewport_size().width);
                    notice_place(width, self.settings_popover.picking())
                });
                el.child(
                    div()
                        .absolute()
                        .map(|el| match place {
                            // Debajo de los botones de la ventana.
                            Some((left, width, true)) => el.left(px(left)).top(px(44.)).max_w(px(width)),
                            Some((left, width, false)) => {
                                el.left(px(left)).bottom(px(18. + covered)).max_w(px(width))
                            }
                            None => el.left(px(84.)).bottom(px(18. + covered)).max_w(px(460.)),
                        })
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .px(px(14.))
                        .py(px(10.))
                        .rounded(px(self.palette.radio(shape::CONTROL)))
                        .shadow(self.palette.drop_shadow((5., 6.)))
                        .occlude()
                        .bg(self.palette.surface_2_color())
                        .border_2()
                        .border_color(rgb(self.palette.warn))
                        .text_size(px(13.))
                        .child(div().flex_1().min_w(px(0.)).child(notice))
                        .child(
                            div()
                                .id("app-notice-close")
                                .sofa()
                                .flex_shrink_0()
                                .py(px(sofa::margen(20.)))
                                .my(px(-sofa::margen(20.)))
                                .tab_index(0)
                                .focus_visible(move |s| s.text_color(rgb(warn)))
                                .cursor_pointer()
                                .font_weight(FontWeight::BOLD)
                                .child(if asking {
                                    crate::idioma::general::AHORA_NO.get(idioma)
                                } else {
                                    crate::idioma::general::ENTENDIDO.get(idioma)
                                })
                                .on_click(move |_, _, cx| {
                                    session.update(cx, |session, cx| {
                                        if session.asking.take().is_none() {
                                            session.notice = None;
                                        }
                                        cx.notify();
                                    })
                                }),
                        ),
                )
            })
            // Al final: se puede cerrar la ventana aunque haya un panel abierto.
            .child(self.render_window_controls(window))
            .child(sofa::ring(self.palette.warn))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // La prueba con ventana usa `#[test]` por dentro: que sea el normal y no el de la biblioteca.
    use ::core::prelude::v1::test;

    #[::core::prelude::v1::test]
    fn the_search_bar_does_not_restart_towards_the_same_target() {
        let t0 = Instant::now();
        let mut motion = SearchBarMotion::new(false);
        motion.set_expanded(true, false, t0);
        for ms in (0..SEARCH_TRANSITION_MS as u64).step_by(16) {
            let now = t0 + Duration::from_millis(ms);
            assert!(!motion.set_expanded(true, false, now));
            assert!(motion.sample(now, false).1);
        }
        let end = t0 + Duration::from_millis(SEARCH_TRANSITION_MS as u64);
        assert_eq!(motion.sample(end, false), (1., false));
    }

    #[::core::prelude::v1::test]
    fn search_opens_with_a_click_or_ctrl_k_and_grows_from_the_icon() {
        for (keys, opens) in [("ctrl-k", true), ("k", false), ("ctrl-j", false)] {
            assert_eq!(opens_search(&Keystroke::parse(keys).unwrap()), opens, "{keys}");
        }
        // El clic y el atajo llaman a lo mismo: de solo la lupa a la barra entera.
        let t0 = Instant::now();
        let mut motion = SearchBarMotion::default();
        assert_eq!(SearchBarMotion::width_px(motion.progress), SEARCH_COLLAPSED_WIDTH);
        assert_eq!(SearchBarMotion::content_opacity(motion.progress), 0.);
        assert!(motion.set_expanded(true, false, t0));
        let (mid, moving) = motion.sample(t0 + Duration::from_millis(40), false);
        assert!(moving && mid > 0. && mid < 1.);
        // Se puede cerrar a medias y sigue desde ahí.
        assert!(motion.set_expanded(false, false, t0 + Duration::from_millis(40)));
        let (back, _) = motion.sample(t0 + Duration::from_millis(41), false);
        assert!(back > 0. && back <= mid);
    }

    #[::core::prelude::v1::test]
    fn the_session_pill_only_shows_with_the_board_closed() {
        assert!(shows_board_pill(DockState::Cerrado));
        assert!(!shows_board_pill(DockState::Pequeno) && !shows_board_pill(DockState::Completo));
    }

    #[::core::prelude::v1::test]
    fn the_flight_ends_and_is_skipped_with_reduced_motion() {
        assert_eq!(flight_progress(0., false), Some(0.));
        let mid = flight_progress(FLIGHT_MS / 2., false).unwrap();
        assert!(mid > 0.5 && mid < 1.);
        assert_eq!(flight_progress(FLIGHT_MS, false), None);
        assert_eq!(flight_progress(0., true), None);
    }

    #[::core::prelude::v1::test]
    fn search_bar_motion_expands_and_collapses_with_u7_ease_out_and_instant_static() {
        assert!(SEARCH_COLLAPSED_WIDTH >= 36.0);
        assert!(SEARCH_COLLAPSED_HEIGHT >= 36.0);
        assert_eq!(SEARCH_TRANSITION_MS, 220.0);

        let t0 = Instant::now();
        let mut motion = SearchBarMotion::default();
        assert!(!motion.expanded);
        assert_eq!(motion.progress, 0.0);

        // Expandir en modo animado
        assert!(motion.set_expanded(true, false, t0));
        let (mid, animating) = motion.sample(t0 + Duration::from_millis(110), false);
        assert!(animating);
        // --ease-out (0.23, 1, 0.32, 1) supera 0.5 a mitad de duración
        assert!(mid > 0.7 && mid < 1.0);
        assert!(SearchBarMotion::width_px(mid) > SEARCH_COLLAPSED_WIDTH);
        assert!(SearchBarMotion::icon_left_px(mid) < SearchBarMotion::icon_left_px(0.0));

        let (done, animating_done) = motion.sample(t0 + Duration::from_millis(230), false);
        assert!(!animating_done);
        assert_eq!(done, 1.0);
        assert_eq!(SearchBarMotion::width_px(done), SEARCH_EXPANDED_WIDTH);

        // Colapso inverso
        let t1 = t0 + Duration::from_millis(300);
        assert!(motion.set_expanded(false, false, t1));
        let (mid_close, closing) = motion.sample(t1 + Duration::from_millis(110), false);
        assert!(closing);
        assert!(mid_close > 0.0 && mid_close < 0.3);
        let (closed, still_closing) = motion.sample(t1 + Duration::from_millis(230), false);
        assert!(!still_closing);
        assert_eq!(closed, 0.0);

        // Modo estático: cambio inmediato sin frames de animación
        let t2 = t1 + Duration::from_millis(300);
        assert!(motion.set_expanded(true, true, t2));
        let (instant_open, anim_open) = motion.sample(t2, true);
        assert!(!anim_open);
        assert_eq!(instant_open, 1.0);
        assert!(motion.set_expanded(false, true, t2));
        let (instant_close, anim_close) = motion.sample(t2, true);
        assert!(!anim_close);
        assert_eq!(instant_close, 0.0);
    }

    /// La ventana con la Biblioteca de muestra.
    fn library_window(cx: &mut TestAppContext) -> (Entity<MainWindow>, AnyWindowHandle) {
        use crate::{idioma::Idioma, perfiles::PerfilesStore, state::*, teso::Teso};
        use gpui_kit::base::Root;

        cx.update(|cx| {
            gpui_kit::base::init(cx);
            bind_keys(cx);
        });
        let theme = cx.new(|_| ThemeAtmosphereStore::default());
        let stores = AppStores {
            catalog: cx.new(|_| CatalogStore::with_samples(Idioma::En)),
            session: cx.new(|_| SessionStore::default()),
            audio_privacy: cx.new(|_| AudioPrivacyStore::with_defaults()),
            controller: cx.new(|_| ControllerStore::default()),
            theme_atmosphere: theme.clone(),
            perfiles: cx.new(|_| PerfilesStore::de_muestra(&Teso::default(), Idioma::En)),
            collections: std::rc::Rc::new(crate::collections::open(None, None, Idioma::En)),
            split_dir: None,
            nav_section: NavSection::Bibliotecas,
        };
        theme.update(cx, |theme, _| theme.reduce_motion = true);
        let (tx, _rx) = flume::unbounded();
        let mut shell = None;
        let handle = cx.open_window(size(px(1280.), px(800.)), |window, cx| {
            let view = cx.new(|cx| {
                MainWindow::new_with_startup(stores, tx, StartupView::Biblioteca, cx)
            });
            shell = Some(view.clone());
            Root::new(view, window, cx)
        });
        (shell.unwrap(), handle.into())
    }

    /// Con las flechas se va de una carta a la de al lado, e Intro la elige y deja listo «Jugar».
    #[gpui_kit::test]
    fn arrows_walk_the_cards_and_enter_leads_to_play(cx: &mut TestAppContext) {
        use gpui_kit::test::TestWindowExt;

        let (shell, handle) = library_window(cx);
        cx.update_window(handle, |_, window, cx| {
            shell.read(cx).focus_handle.clone().focus(window, cx);
            let chosen = |window: &Window| sofa::chosen(window).map(|id| id.to_string()).unwrap_or_default();
            let to_a_card = |window: &mut Window, cx: &mut App| {
                let found = (0..200).any(|_| {
                    window.press("tab", cx);
                    chosen(window).starts_with("recent-")
                });
                assert!(found);
            };
            to_a_card(window, cx);
            let first = chosen(window);
            window.press("right", cx);
            let second = chosen(window);
            assert!(second.starts_with("recent-") && second != first, "{first} {second}");
            window.press("left", cx);
            assert_eq!(chosen(window), first);
            // Con el ratón se deja de recorrer, y una flecha vuelve a empezar.
            sofa::rest();
            assert!((0..4).any(|_| {
                window.press("right", cx);
                sofa::in_use() && !chosen(window).is_empty()
            }));
            to_a_card(window, cx);
            window.press("enter", cx);
            assert!(shell.read(cx).stores.session.read(cx).dock.is_open());
            assert_eq!(chosen(window), "dock-play");
        })
        .unwrap();
    }

    /// El botón del tablero lleva a donde se abre la sala o se entra en la de otro.
    #[gpui_kit::test]
    fn the_board_leads_to_friends(cx: &mut TestAppContext) {
        let (shell, _) = library_window(cx);
        let dock = shell.read_with(cx, |shell, _| shell.session_dock.clone());
        dock.update(cx, |_, cx| cx.emit(GoToFriends));
        cx.run_until_parked();
        shell.read_with(cx, |shell, _| assert_eq!(shell.section, NavSection::Amigos));
    }

    #[gpui_kit::test]
    fn tab_reaches_every_card_and_stays_inside_an_open_panel(cx: &mut TestAppContext) {
        use gpui_kit::test::TestWindowExt;

        let (shell, handle) = library_window(cx);
        cx.update_window(handle, |_, window, cx| {
            shell.read(cx).focus_handle.clone().focus(window, cx);
            // Con el primero se empieza a apuntar lo que se dibuja.
            window.press("tab", cx);
            let walk = |key: &str, window: &mut Window, cx: &mut App| {
                let mut seen: Vec<String> = Vec::new();
                for _ in 0..200 {
                    window.press(key, cx);
                    let Some(id) = sofa::chosen(window) else { continue };
                    let id = id.to_string();
                    if seen.first() == Some(&id) {
                        break;
                    }
                    seen.push(id);
                }
                seen
            };
            let forward = walk("tab", window, cx);
            let cards = forward.iter().filter(|id| id.starts_with("recent-")).count();
            assert!(cards >= 5, "{forward:?}");
            assert!(forward.iter().any(|id| id.starts_with("navrail-")), "{forward:?}");
            let mut unique = forward.clone();
            unique.sort();
            unique.dedup();
            assert_eq!(unique.len(), forward.len(), "{forward:?}");
            let backward = walk("shift-tab", window, cx);
            assert_eq!(backward.len(), forward.len(), "{backward:?}");

            // En una colección, las cartas del abanico también se enciman.
            while sofa::chosen(window).is_none_or(|id| id.to_string() != "pack-HUB") {
                window.press("tab", cx);
            }
            window.press("enter", cx);
            assert!(shell.read(cx).library_view.read(cx).collection_open());
            window.press("tab", cx);
            let games = shell.read(cx).stores.catalog.read(cx).games.len().min(7);
            for key in ["tab", "shift-tab"] {
                let fan = walk(key, window, cx);
                let place = |id: &String| id.starts_with("fan-") && !id.ends_with("-btn");
                assert_eq!(fan.iter().filter(|id| place(id)).count(), games, "{fan:?}");
            }

            // Con Ajustes abierto, lo de abajo queda fuera.
            shell.update(cx, |shell, cx| {
                shell.settings_open = true;
                cx.notify();
            });
            let inside = walk("tab", window, cx);
            assert!(!inside.is_empty());
            assert!(
                !inside.iter().any(|id| id.starts_with("fan-") || id.starts_with("navrail-")),
                "{inside:?}"
            );
            // La página de versiones solo se abre si se pulsa.
            assert!(inside.iter().any(|id| id == "ver-versiones"), "{inside:?}");
            while sofa::chosen(window).is_none_or(|id| id.to_string() != "ver-versiones") {
                window.press("tab", cx);
            }
        })
        .unwrap();
        assert_eq!(cx.opened_url(), None);
        cx.update_window(handle, |_, window, cx| {
            window.press("enter", cx);
            // Con el ratón todo vuelve a como estaba.
            assert!(sofa::rest() && !sofa::in_use());
        })
        .unwrap();
        assert_eq!(cx.opened_url().as_deref(), Some("https://github.com/cyuxSz/tesselgg-public/releases"));
    }

    /// Lo encontrado se enseña desde el principio, aunque la portada estuviera desplazada.
    #[gpui_kit::test]
    fn a_search_starts_at_the_top(cx: &mut TestAppContext) {
        let (shell, handle) = library_window(cx);
        let top = |shell: &MainWindow, cx: &App| {
            serde_json::to_value(shell.library_view.read(cx).lugar()).unwrap()["desplazados"][0][1].as_f64().unwrap()
        };
        cx.update_window(handle, |_, _, cx| {
            shell.update(cx, |shell, cx| {
                shell.library_view.update(cx, |library, _| {
                    let mut place = serde_json::to_value(library.lugar()).unwrap();
                    place["desplazados"][0] = serde_json::json!([0., -240.]);
                    library.volver_a(serde_json::from_value(place).unwrap());
                });
                assert_eq!(top(shell, cx), -240.);
                shell.query = "w".to_owned();
                shell.sync_search_query(cx);
                assert_eq!(top(shell, cx), 0.);
            });
        })
        .unwrap();
    }

    /// Los botones del tablero tienen que estar en lo que lee un lector de pantalla, con nombre y pulsables.
    #[gpui_kit::test]
    fn a_screen_reader_finds_every_button_of_the_board(cx: &mut TestAppContext) {
        use crate::{
            idioma::{Idioma, tablero},
            perfiles::PerfilesStore,
            state::*,
            teso::Teso,
        };
        use gpui_kit::base::Root;
        use serde_json::Value;

        cx.update(|cx| {
            gpui_kit::base::init(cx);
            bind_keys(cx);
        });
        let play = tablero::JUGAR.get(Idioma::En);
        let full = [play, tablero::REDUCIR.get(Idioma::En), tablero::CERRAR.get(Idioma::En), tablero::UN_JUGADOR_MAS.get(Idioma::En)];
        let small = [play, tablero::TODAS_LAS_OPCIONES.get(Idioma::En), tablero::CERRAR_TABLERO.get(Idioma::En)];
        for style in [DockStyle::Mesa, DockStyle::Bandeja, DockStyle::Lateral, DockStyle::Libro] {
            for (dock, players, expected) in [(DockState::Completo, 3, &full[..]), (DockState::Pequeno, 1, &small[..])] {
                let theme = cx.new(|_| ThemeAtmosphereStore::default());
                theme.update(cx, |theme, _| theme.reduce_motion = true);
                let stores = AppStores {
                    catalog: cx.new(|_| CatalogStore::with_samples(Idioma::En)),
                    session: cx.new(|_| SessionStore::default()),
                    audio_privacy: cx.new(|_| AudioPrivacyStore::with_defaults()),
                    controller: cx.new(|_| ControllerStore::default()),
                    theme_atmosphere: theme,
                    perfiles: cx.new(|_| PerfilesStore::de_muestra(&Teso::default(), Idioma::En)),
                    collections: std::rc::Rc::new(crate::collections::open(None, None, Idioma::En)),
                    split_dir: None,
                    nav_section: NavSection::Bibliotecas,
                };
                let (tx, _rx) = flume::unbounded();
                let handle = cx.open_window(size(px(1280.), px(800.)), |window, cx| {
                    let startup = StartupView::Tablero { style, dock, players };
                    let view = cx.new(|cx| MainWindow::new_with_startup(stores, tx, startup, cx));
                    Root::new(view, window, cx)
                });
                // El árbol solo se arma si alguien lo lee.
                VisualTestContext::from_window(handle.into(), cx).simulate_accessibility_activation();
                cx.run_until_parked();
                let tree = cx
                    .update_window(handle.into(), |_, window, cx| {
                        window.draw(cx).clear(cx);
                        window.debug_a11y_tree_json().unwrap()
                    })
                    .unwrap();
                let tree: Value = serde_json::from_str(&tree).unwrap();
                // Cada elemento lleva lo suyo en un grupo aparte, el que tiene el rol.
                fn groups<'a>(value: &'a Value, found: &mut Vec<&'a Value>) {
                    let inside: Vec<&Value> = match value {
                        Value::Object(map) => map.values().collect(),
                        Value::Array(list) => list.iter().collect(),
                        _ => return,
                    };
                    if value.get("role").is_some_and(Value::is_string) {
                        found.push(value);
                    }
                    inside.into_iter().for_each(|value| groups(value, found));
                }
                let mut nodes = Vec::new();
                groups(&tree, &mut nodes);
                let buttons: Vec<_> = nodes.into_iter().filter(|node| node["role"] == "Button").collect();
                for name in expected {
                    let button = buttons.iter().find(|button| button["label"] == *name);
                    let button = button.unwrap_or_else(|| panic!("falta «{name}» en {style:?}: {buttons:#?}"));
                    let actions = button["on_action"].as_array().unwrap();
                    assert!(actions.iter().any(|action| action == "Click"), "{style:?} {button}");
                }
            }
        }
    }

    #[::core::prelude::v1::test]
    fn changing_language_updates_already_drawn_views_live() {
        use crate::idioma::{self, Idioma};
        use crate::perfiles::PerfilesStore;
        use crate::state::{
            AudioPrivacyStore, CatalogStore, SessionStore, ThemeAtmosphereStore,
        };
        use crate::teso::Teso;

        idioma::con_idioma_global(Idioma::En, || {
            gpui_kit::platform::headless().run(|cx| {
                let theme_atmosphere = cx.new(|_| ThemeAtmosphereStore::default());
                let catalog = cx.new(|_| CatalogStore::with_samples(Idioma::En));
                let session = cx.new(|_| SessionStore::default());
                let audio_privacy = cx.new(|_| AudioPrivacyStore::with_defaults());
                let controller = cx.new(|_| ControllerStore::default());
                let perfiles = cx.new(|_| PerfilesStore::de_muestra(&Teso::default(), Idioma::En));
                let collections = std::rc::Rc::new(crate::collections::open(None, None, Idioma::En));
                let stores = AppStores {
                    catalog: catalog.clone(),
                    session,
                    audio_privacy,
                    controller,
                    theme_atmosphere: theme_atmosphere.clone(),
                    perfiles,
                    collections,
                    split_dir: None,
                    nav_section: NavSection::Bibliotecas,
                };
                let (tx, _rx) = flume::unbounded();
                let shell = cx.new(|cx| {
                    MainWindow::new_with_startup(stores.clone(), tx, StartupView::Biblioteca, cx)
                });

                // Vista ya construida y dibujada en inglés por defecto.
                shell.update(cx, |view, cx| {
                    let _ = view.render_navrail(cx);
                    let labels: Vec<_> = view.nav_items(cx).into_iter().map(|(_, l, _)| l).collect();
                    assert!(labels.contains(&"Libraries"));
                    assert!(labels.contains(&"Controllers"));
                });
                assert_eq!(shell.read(cx).sections.read(cx).idioma, Idioma::En);
                assert_eq!(shell.read(cx).modes_modal.read(cx).idioma, Idioma::En);
                assert_eq!(catalog.read(cx).status_line, idioma::general::BIBLIOTECA_DEMO.en);
                assert_eq!(idioma::actual(), Idioma::En);

                // Cambiar de idioma en vivo sin reiniciar.
                theme_atmosphere.update(cx, |theme, cx| {
                    theme.idioma = Idioma::Es;
                    cx.notify();
                });
                shell.update(cx, |view, cx| {
                    let _ = view.render_navrail(cx);
                    let labels: Vec<_> = view.nav_items(cx).into_iter().map(|(_, l, _)| l).collect();
                    assert!(labels.contains(&"Bibliotecas"));
                    assert!(labels.contains(&"Mandos"));
                });
                assert_eq!(shell.read(cx).last_idioma, Idioma::Es);
                assert_eq!(shell.read(cx).sections.read(cx).idioma, Idioma::Es);
                assert_eq!(shell.read(cx).modes_modal.read(cx).idioma, Idioma::Es);
                assert_eq!(catalog.read(cx).status_line, idioma::general::BIBLIOTECA_DEMO.es);
                assert_eq!(idioma::actual(), Idioma::Es);

                // Volver a inglés en vivo.
                theme_atmosphere.update(cx, |theme, cx| {
                    theme.idioma = Idioma::En;
                    cx.notify();
                });
                shell.update(cx, |view, cx| {
                    let labels: Vec<_> = view.nav_items(cx).into_iter().map(|(_, l, _)| l).collect();
                    assert!(labels.contains(&"Libraries"));
                    assert!(labels.contains(&"Controllers"));
                });
                assert_eq!(shell.read(cx).sections.read(cx).idioma, Idioma::En);
                assert_eq!(catalog.read(cx).status_line, idioma::general::BIBLIOTECA_DEMO.en);
                assert_eq!(idioma::actual(), Idioma::En);
                cx.quit();
            });
        });
    }
}
