#![forbid(unsafe_code)]

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use flume::Sender;
use gpui_kit::{prelude::FluentBuilder, *};
use serde::{Deserialize, Serialize};

use crate::bridge::{self, BackendCommand};
use crate::idioma::{Idioma, biblioteca as i18n, general};
use crate::state::{AppStores, CatalogStore, GameCardModel, GameSource};
use crate::views::artwork::line_icon;
use crate::views::color_alpha;
use crate::views::sections::bezier;
use crate::views::sofa::{self, SofaTarget};
use crate::views::store_logo::store_image;
use crate::views::theme::{ThemePalette, hint, shape};
use crate::views::u7_data::examples;

pub const FILTERS_OPEN_MS: f32 = 150.0;
pub const FILTERS_CLOSE_MS: f32 = 160.0;
pub const AUTO_COLLECTION_ACCENT: u32 = 0x26865A;
pub const AUTO_COLLECTION_TAG: &str = "AUTO";

const CLOSE_ICON: &str = r#"<path d="M5 5l14 14M5 19L19 5"/>"#;
const SCAN_ICON: &str = r#"<path d="M21 12a9 9 0 1 1-2.64-6.36M21 3v6h-6"/>"#;
const BOOKMARK_ICON: &str = r#"<path d="M5 4h14v17l-7-4-7 4V4z"/>"#;
const TRASH_ICON: &str = r#"<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>"#;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuickOrder {
    #[default]
    Recent,
    MostHours,
    All,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstallFilter {
    #[default]
    Any,
    Installed,
    Available,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StoreFilter {
    #[default]
    All,
    Steam,
    Gog,
    Epic,
    BattleNet,
    Local,
}

impl StoreFilter {
    pub fn to_game_source(self) -> Option<GameSource> {
        match self {
            Self::All => None,
            Self::Steam => Some(GameSource::Steam),
            Self::Gog => Some(GameSource::GogGalaxy),
            Self::Epic => Some(GameSource::EpicGames),
            Self::BattleNet => Some(GameSource::BattleNet),
            Self::Local => Some(GameSource::LocalCustom),
        }
    }

    pub fn from_game_source(source: Option<&GameSource>) -> Self {
        match source {
            None => Self::All,
            Some(GameSource::Steam) => Self::Steam,
            Some(GameSource::GogGalaxy) => Self::Gog,
            Some(GameSource::EpicGames) => Self::Epic,
            Some(GameSource::BattleNet) => Self::BattleNet,
            Some(GameSource::LocalCustom) => Self::Local,
        }
    }

    pub fn label(self, idioma: Idioma) -> &'static str {
        match self {
            Self::All => i18n::TODAS.get(idioma),
            Self::Steam => "Steam",
            Self::Gog => "GOG",
            Self::Epic => "Epic",
            Self::BattleNet => "Battle.net",
            Self::Local => "Local",
        }
    }

    /// Código de su marca; «Todas» no es una tienda.
    fn code(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Steam => Some("STM"),
            Self::Gog => Some("GOG"),
            Self::Epic => Some("EPC"),
            Self::BattleNet => Some("BNET"),
            Self::Local => Some("LOC"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayerFilter {
    #[default]
    Any,
    Solo,
    Min(u8),
}

impl PlayerFilter {
    pub fn label(self, idioma: Idioma) -> &'static str {
        match self {
            Self::Any => i18n::CUALQUIERA.get(idioma),
            Self::Solo => "1P",
            Self::Min(2) => "2P+",
            Self::Min(3) => "3P+",
            Self::Min(4) => "4P+",
            Self::Min(5) => "5P+",
            Self::Min(6) => "6P+",
            Self::Min(7) => "7P+",
            Self::Min(8) => "8P",
            Self::Min(_) => "2P+",
        }
    }

    /// Sin dato verificado, un juego solo entra en «Cualquiera».
    fn matches(self, game: &GameCardModel) -> bool {
        match self {
            Self::Any => true,
            Self::Solo => game.max_players() == Some(1),
            Self::Min(min) => game
                .max_players()
                .map_or(min <= 2 && game.multiplayer == Some(true), |max| max >= min),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceFilter {
    #[default]
    Any,
    KeyboardMouse,
    Gamepad,
}

impl DeviceFilter {
    pub fn label(self, idioma: Idioma) -> &'static str {
        match self {
            Self::Any => i18n::CUALQUIERA.get(idioma),
            Self::KeyboardMouse => i18n::TECLADO_Y_RATON.get(idioma),
            Self::Gamepad => i18n::MANDO.get(idioma),
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Any => Self::KeyboardMouse,
            Self::KeyboardMouse => Self::Gamepad,
            Self::Gamepad => Self::Any,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompatFilter {
    #[default]
    Any,
    Ready,
    Missing,
    Unknown,
}

impl CompatFilter {
    pub fn label(self, idioma: Idioma) -> &'static str {
        match self {
            Self::Any => i18n::CUALQUIERA.get(idioma),
            Self::Ready => i18n::JUGABLE_AHORA.get(idioma),
            Self::Missing => i18n::FALTA_ALGO.get(idioma),
            Self::Unknown => general::SIN_VERIFICAR.get(idioma),
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Any => Self::Ready,
            Self::Ready => Self::Missing,
            Self::Missing => Self::Unknown,
            Self::Unknown => Self::Any,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterCriteria {
    pub order: QuickOrder,
    pub install: InstallFilter,
    pub store: StoreFilter,
    pub players: PlayerFilter,
    pub multiplayer: bool,
    pub with_handler: bool,
    pub with_mods: bool,
    pub offline: bool,
    pub device: DeviceFilter,
    pub compat: CompatFilter,
}

impl FilterCriteria {
    pub fn active_count(&self) -> usize {
        let mut n = 0usize;
        if self.order != QuickOrder::Recent {
            n += 1;
        }
        if self.install != InstallFilter::Any {
            n += 1;
        }
        if self.store != StoreFilter::All {
            n += 1;
        }
        if self.players != PlayerFilter::Any {
            n += 1;
        }
        if self.multiplayer {
            n += 1;
        }
        if self.with_handler {
            n += 1;
        }
        if self.with_mods {
            n += 1;
        }
        if self.offline {
            n += 1;
        }
        if self.device != DeviceFilter::Any {
            n += 1;
        }
        if self.compat != CompatFilter::Any {
            n += 1;
        }
        n
    }

    pub fn suggested_collection_name(&self, existing_count: usize, idioma: Idioma) -> String {
        let mut parts: Vec<&'static str> = Vec::new();
        if self.store != StoreFilter::All {
            parts.push(self.store.label(idioma));
        }
        match self.install {
            InstallFilter::Installed => parts.push(i18n::INSTALADOS.get(idioma)),
            InstallFilter::Available => parts.push(i18n::SIN_INSTALAR.get(idioma)),
            InstallFilter::Any => {}
        }
        if self.players != PlayerFilter::Any {
            parts.push(self.players.label(idioma));
        }
        if self.multiplayer {
            parts.push(general::MULTIJUGADOR.get(idioma));
        }
        if self.with_handler {
            parts.push(i18n::CON_HANDLER.get(idioma));
        }
        if self.with_mods {
            parts.push(i18n::CON_MODS.get(idioma));
        }
        if self.offline {
            parts.push(i18n::SIN_CONEXION.get(idioma));
        }
        if self.order == QuickOrder::MostHours {
            parts.push(i18n::MAS_HORAS.get(idioma));
        }
        if parts.is_empty() {
            i18n::coleccion_auto_defecto(idioma, existing_count + 1)
        } else {
            parts.join(" · ")
        }
    }

    pub(crate) fn for_mode(mut self, demo: bool) -> Self {
        if !demo {
            self.with_handler = false;
            self.with_mods = false;
            self.device = DeviceFilter::Any;
        }
        self
    }

    pub fn apply_to_catalog(&self, catalog: &mut CatalogStore) {
        catalog.criteria = self.clone().for_mode(catalog.show_examples());
        catalog.active_store_filter = self.store.to_game_source();
        catalog.filter_most_hours = self.order == QuickOrder::MostHours;
        catalog.filter_uninstalled = self.install == InstallFilter::Available;
        catalog.filter_multiplayer =
            self.multiplayer || matches!(self.players, PlayerFilter::Min(_));
    }

    pub fn matches_game(&self, game: &GameCardModel, connected_pads: usize, demo: bool) -> bool {
        let matches_store = self
            .store
            .to_game_source()
            .is_none_or(|src| game.source == src);
        if !matches_store {
            return false;
        }

        let matches_install = match self.install {
            InstallFilter::Any => true,
            InstallFilter::Installed => game.installed,
            InstallFilter::Available => !game.installed,
        };
        if !matches_install {
            return false;
        }

        if !self.players.matches(game) {
            return false;
        }

        let multiplayer = game.multiplayer == Some(true);
        if self.multiplayer && !multiplayer {
            return false;
        }

        let sample = game.sample().filter(|_| demo);
        let data = examples(demo);
        let has_handler =
            sample.is_some_and(|g| data.handlers.iter().any(|h| h.games.contains(&g.id)));
        if demo && self.with_handler && !has_handler {
            return false;
        }

        let has_mods = sample.is_some_and(|g| data.mods.iter().any(|m| m.game_id == g.id));
        if demo && self.with_mods && !has_mods {
            return false;
        }

        let is_offline = matches!(game.source, GameSource::LocalCustom | GameSource::GogGalaxy)
            || sample.is_some_and(|g| g.default_launch == "split-screen");
        if self.offline && !is_offline {
            return false;
        }

        let matches_device = match self.device {
            DeviceFilter::Any => true,
            DeviceFilter::KeyboardMouse => true,
            DeviceFilter::Gamepad => multiplayer || has_handler,
        };
        if demo && !matches_device {
            return false;
        }

        let unknown = game.multiplayer.is_none() || (multiplayer && !has_handler);
        let matches_compat = match self.compat {
            CompatFilter::Any => true,
            CompatFilter::Ready => game.installed && !unknown,
            CompatFilter::Missing => !game.installed || (multiplayer && connected_pads == 0),
            CompatFilter::Unknown => unknown,
        };
        matches_compat
    }

    /// Cuántos juegos se verían en la biblioteca con estos criterios y la búsqueda actual.
    pub fn count_matching_games(&self, catalog: &CatalogStore, connected_pads: usize) -> usize {
        let mut catalog = catalog.clone();
        self.apply_to_catalog(&mut catalog);
        catalog.visible_games(connected_pads).len()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartCollection {
    pub id: String,
    pub name: String,
    pub tag: String,
    pub accent: u32,
    pub filters: FilterCriteria,
}

impl SmartCollection {
    pub fn new_auto(name: String, filters: FilterCriteria, seq: usize) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        Self {
            id: format!("smart-{nanos:x}-{seq}"),
            name,
            tag: AUTO_COLLECTION_TAG.to_owned(),
            accent: AUTO_COLLECTION_ACCENT,
            filters,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FiltersEvent {
    Closed,
    Changed,
}

/// Con el foco en un botón del formulario, y no en el nombre, la tecla que pulsa es suya.
fn button_takes(key: &str, name_focused: bool) -> bool {
    !name_focused && matches!(key, "enter" | "space")
}

pub struct FiltersPopoverView {
    stores: AppStores,
    command_tx: Sender<BackendCommand>,
    pub open: bool,
    pub criteria: FilterCriteria,
    pub saved_collections: Vec<SmartCollection>,
    pub active_collection_id: Option<String>,
    saving_collection: bool,
    draft_name: String,
    confirm_delete_id: Option<String>,
    feedback_notice: Option<String>,
    focus_handle: FocusHandle,
    scroll: ScrollHandle,
    visible: bool,
    changed: Option<Instant>,
    scan_anim_start: Option<Instant>,
}

impl EventEmitter<FiltersEvent> for FiltersPopoverView {}

impl FiltersPopoverView {
    pub fn new(
        stores: AppStores,
        command_tx: Sender<BackendCommand>,
        cx: &mut Context<Self>,
    ) -> Self {
        let criteria = stores.catalog.read(cx).criteria.clone();
        let saved_collections = stores.collections.saved.clone();

        cx.observe(&stores.catalog, |this, _, cx| {
            let scanning = this.stores.catalog.read(cx).is_scanning;
            if !scanning {
                this.scan_anim_start = None;
            }
            cx.notify();
        })
        .detach();

        cx.observe(&stores.theme_atmosphere, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&stores.session, |_, _, cx| cx.notify()).detach();

        Self {
            stores,
            command_tx,
            open: false,
            criteria,
            saved_collections,
            active_collection_id: None,
            saving_collection: false,
            draft_name: String::new(),
            confirm_delete_id: None,
            feedback_notice: None,
            focus_handle: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            visible: false,
            changed: None,
            scan_anim_start: None,
        }
    }

    pub fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.open != open {
            self.open = open;
            if !open {
                self.saving_collection = false;
                self.confirm_delete_id = None;
            }
            cx.notify();
        }
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            self.saving_collection = false;
            self.confirm_delete_id = None;
            cx.emit(FiltersEvent::Closed);
            cx.notify();
        }
    }

    pub fn active_filter_count(&self) -> usize {
        self.criteria.active_count()
    }

    pub fn is_animating(&self) -> bool {
        self.changed.is_some()
    }

    fn sync_catalog(&mut self, cx: &mut Context<Self>) {
        let criteria = self.criteria.clone();
        self.stores.catalog.update(cx, |catalog, cx| {
            criteria.apply_to_catalog(catalog);
            cx.notify();
        });
        cx.emit(FiltersEvent::Changed);
        cx.notify();
    }

    fn clear_filters(&mut self, cx: &mut Context<Self>) {
        self.criteria = FilterCriteria::default();
        self.active_collection_id = None;
        self.feedback_notice = None;
        self.sync_catalog(cx);
    }

    fn open_save_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let idioma = self.stores.idioma(cx);
        self.saving_collection = true;
        self.draft_name = self
            .criteria
            .suggested_collection_name(self.saved_collections.len(), idioma);
        self.feedback_notice = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub fn commit_save_collection(&mut self, cx: &mut Context<Self>) -> Option<SmartCollection> {
        let idioma = self.stores.idioma(cx);
        let trimmed = self.draft_name.trim();
        let name = if trimmed.is_empty() {
            self.criteria
                .suggested_collection_name(self.saved_collections.len(), idioma)
        } else {
            trimmed.to_owned()
        };
        let created = SmartCollection::new_auto(
            name.clone(),
            self.criteria.clone(),
            self.saved_collections.len() + 1,
        );
        // Si no se guarda, el formulario sigue abierto con lo escrito.
        let new = created.clone();
        if !self.store_collections(|all| all.push(new), cx) {
            return None;
        }
        self.active_collection_id = Some(created.id.clone());
        self.saving_collection = false;
        self.draft_name.clear();
        self.feedback_notice = Some(i18n::coleccion_guardada(idioma, &name));
        cx.notify();
        Some(created)
    }

    /// Guarda un cambio y solo entonces usa la lista, que trae también lo que guardó otra ventana. Si
    /// falla, lo dice y deja la que había.
    fn store_collections(
        &mut self,
        change: impl FnOnce(&mut Vec<SmartCollection>),
        cx: &mut Context<Self>,
    ) -> bool {
        let idioma = self.stores.idioma(cx);
        cx.notify();
        match self.stores.collections.update(&self.saved_collections, idioma, change) {
            Ok(saved) => self.saved_collections = saved,
            Err(error) => {
                self.feedback_notice = None;
                let notice = i18n::no_se_pudieron_guardar_colecciones(idioma, &error);
                self.stores.session.update(cx, |session, cx| {
                    session.notice = Some(notice);
                    cx.notify();
                });
                return false;
            }
        }
        let active = self.active_collection_id.as_ref();
        if active.is_some_and(|id| self.saved_collections.iter().all(|c| c.id != *id)) {
            self.active_collection_id = None;
        }
        true
    }

    fn apply_saved_collection(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(col) = self.saved_collections.iter().find(|c| c.id == id).cloned() {
            let idioma = self.stores.idioma(cx);
            self.criteria = col.filters.for_mode(self.stores.catalog.read(cx).show_examples());
            self.active_collection_id = Some(col.id);
            self.confirm_delete_id = None;
            self.feedback_notice = Some(i18n::coleccion_aplicada(idioma, &col.name));
            self.sync_catalog(cx);
        }
    }

    fn delete_saved_collection(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.confirm_delete_id.as_deref() != Some(id) {
            self.confirm_delete_id = Some(id.to_owned());
            cx.notify();
            return;
        }
        self.confirm_delete_id = None;
        if !self.store_collections(|all| all.retain(|c| c.id != id), cx) {
            return;
        }
        let idioma = self.stores.idioma(cx);
        self.feedback_notice = Some(i18n::COLECCION_AUTO_ELIMINADA.get(idioma).to_owned());
        cx.notify();
    }

    fn trigger_scan(&mut self, cx: &mut Context<Self>) {
        self.scan_anim_start = Some(Instant::now());
        self.feedback_notice = None;
        bridge::request_scan(&self.stores.catalog, &self.command_tx, cx);
        cx.notify();
    }

    fn palette(&self, cx: &Context<Self>) -> ThemePalette {
        let theme = self.stores.theme_atmosphere.read(cx);
        theme.palette()
    }

    fn chip(
        &self,
        p: ThemePalette,
        id: impl Into<ElementId>,
        label: &'static str,
        active: bool,
    ) -> Stateful<Div> {
        Self::chip_frame(p, id, active).child(label)
    }

    /// Una tienda se reconoce por su logo; el nombre va en la ayuda emergente.
    fn store_chip(
        p: ThemePalette,
        id: &'static str,
        store: StoreFilter,
        active: bool,
        idioma: Idioma,
    ) -> Stateful<Div> {
        let name = store.label(idioma);
        let chip = Self::chip_frame(p, id, active);
        let Some(code) = store.code() else {
            return chip.child(name);
        };
        let color = if active { p.on_accent() } else { p.ink_muted };
        chip.role(accesskit::Role::Button)
            .aria_label(name)
            .tooltip(move |_, cx| hint(name, cx))
            .child(store_image(code, color, 16))
    }

    fn chip_frame(p: ThemePalette, id: impl Into<ElementId>, active: bool) -> Stateful<Div> {
        div()
            .id(id)
            .sofa()
            .h(px(sofa::zona(32.0)))
            .px(px(11.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(p.radio(shape::CHIP)))
            .border_2()
            .border_color(rgb(if active { p.accent } else { p.border }))
            .bg(rgb(if active { p.accent } else { p.surface_2 }))
            .text_color(rgb(if active { p.on_accent() } else { p.ink_muted }))
            .text_size(px(12.0))
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(move |s| {
                if active {
                    s.bg(rgb(p.accent_hover()))
                } else {
                    s.border_color(rgb(p.ink_muted)).text_color(rgb(p.ink))
                }
            })
    }

    fn section_label(p: ThemePalette, title: &'static str) -> Div {
        div()
            .text_size(px(11.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(p.ink_muted))
            .child(title)
    }

    fn render_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let open = self.open;
        let theme = self.stores.theme_atmosphere.read(cx).clone();
        let idioma = theme.idioma;
        let immediate = theme.reduce_motion || cx.reduce_motion();
        let p = self.palette(cx);

        if self.visible != open {
            self.visible = open;
            if open {
                self.confirm_delete_id = None;
            } else {
                self.saving_collection = false;
            }
            self.changed = if immediate {
                None
            } else {
                Some(Instant::now())
            };
        }

        let mut progress = if open { 1.0 } else { 0.0 };
        let mut needs_frame = false;
        if let Some(start) = self.changed {
            let ms = start.elapsed().as_secs_f32() * 1000.0;
            let dur = if open {
                FILTERS_OPEN_MS
            } else {
                FILTERS_CLOSE_MS
            };
            if immediate || ms >= dur {
                self.changed = None;
                progress = if open { 1.0 } else { 0.0 };
            } else {
                let eased = bezier((ms / FILTERS_OPEN_MS).min(1.0), 0.23, 1.0, 0.32, 1.0);
                progress = if open { eased } else { 1.0 - eased };
                needs_frame = true;
            }
        }

        if !open && self.changed.is_none() {
            return div().into_any_element();
        }

        let catalog = self.stores.catalog.read(cx).clone();
        let demo = catalog.show_examples();
        let connected_pads = self.stores.session.read(cx).connected_pads();
        let is_scanning = catalog.is_scanning;
        let scan_phase = if is_scanning && !immediate {
            let start = self.scan_anim_start.get_or_insert_with(Instant::now);
            needs_frame = true;
            (start.elapsed().as_secs_f32() * 1.15).fract()
        } else {
            0.35
        };

        if needs_frame {
            let entity = cx.entity().downgrade();
            window.on_next_frame(move |_, cx| {
                let _ = entity.update(cx, |_, cx| cx.notify());
            });
            window.request_animation_frame();
        }

        let vw = f32::from(window.viewport_size().width);
        let vh = f32::from(window.viewport_size().height);
        let right_offset = if vw <= 700.0 { 12.0 } else { 146.0 };
        let width = (vw - right_offset - 80.0).clamp(300.0, 440.0);
        let max_height = (vh - 98.0).max(260.0);
        let slide_y = -6.0 * (1.0 - progress);
        let match_count = self.criteria.count_matching_games(&catalog, connected_pads);
        let summary = if demo {
            i18n::juegos_y_mandos_detectados(idioma, match_count, connected_pads)
        } else {
            i18n::conteo_juegos(idioma, match_count)
        };

        // --- Orden ---
        let order_group = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(Self::section_label(p, i18n::ORDEN.get(idioma)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .children([
                        (
                            QuickOrder::Recent,
                            "filter-order-recent",
                            if demo {
                                i18n::RECIENTES.get(idioma)
                            } else {
                                i18n::PREDETERMINADO.get(idioma)
                            },
                        ),
                        (QuickOrder::MostHours, "filter-order-hours", i18n::MAS_HORAS.get(idioma)),
                        (QuickOrder::All, "filter-order-all", i18n::NOMBRE.get(idioma)),
                    ]
                    .into_iter()
                    .map(|(ord, id, label)| {
                        self.chip(p, id, label, self.criteria.order == ord)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.criteria.order = ord;
                                this.active_collection_id = None;
                                this.sync_catalog(cx);
                            }))
                    })),
            );

        // --- Instalación ---
        let install_group = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(Self::section_label(p, i18n::INSTALACION.get(idioma)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .children([
                        (InstallFilter::Any, "filter-install-any", i18n::VER_TODOS_FILTRO.get(idioma)),
                        (InstallFilter::Installed, "filter-install-installed", i18n::INSTALADOS.get(idioma)),
                        (InstallFilter::Available, "filter-install-available", i18n::SIN_INSTALAR.get(idioma)),
                    ]
                    .into_iter()
                    .map(|(inst, id, label)| {
                        self.chip(p, id, label, self.criteria.install == inst)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.criteria.install = inst;
                                this.active_collection_id = None;
                                this.sync_catalog(cx);
                            }))
                    })),
            );

        // --- Tienda ---
        let store_group = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(Self::section_label(p, i18n::TIENDA.get(idioma)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .children([
                        (StoreFilter::All, "filter-store-all"),
                        (StoreFilter::Steam, "filter-store-steam"),
                        (StoreFilter::Gog, "filter-store-gog"),
                        (StoreFilter::Epic, "filter-store-epic"),
                        (StoreFilter::BattleNet, "filter-store-bnet"),
                        (StoreFilter::Local, "filter-store-local"),
                    ]
                    .into_iter()
                    .map(|(store, id)| {
                        Self::store_chip(p, id, store, self.criteria.store == store, idioma)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.criteria.store = store;
                                this.active_collection_id = None;
                                this.sync_catalog(cx);
                            }))
                    })),
            );

        // --- Jugadores ---
        let players_group = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(Self::section_label(p, i18n::JUGADORES.get(idioma)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .children([
                        (PlayerFilter::Any, "filter-players-any"),
                        (PlayerFilter::Solo, "filter-players-1p"),
                        (PlayerFilter::Min(2), "filter-players-2p"),
                        (PlayerFilter::Min(3), "filter-players-3p"),
                        (PlayerFilter::Min(4), "filter-players-4p"),
                        (PlayerFilter::Min(5), "filter-players-5p"),
                        (PlayerFilter::Min(6), "filter-players-6p"),
                        (PlayerFilter::Min(7), "filter-players-7p"),
                        (PlayerFilter::Min(8), "filter-players-8p"),
                    ]
                    .into_iter()
                    .map(|(pf, id)| {
                        self.chip(p, id, pf.label(idioma), self.criteria.players == pf)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.criteria.players = pf;
                                this.active_collection_id = None;
                                this.sync_catalog(cx);
                            }))
                    })),
            );

        // --- Modo multijugador y extras ---
        let extras_group = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(Self::section_label(p, i18n::MODO_Y_EXTRAS.get(idioma)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .child(
                        self.chip(
                            p,
                            "filter-extra-multi",
                            general::MULTIJUGADOR.get(idioma),
                            self.criteria.multiplayer,
                        )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.criteria.multiplayer = !this.criteria.multiplayer;
                                this.active_collection_id = None;
                                this.sync_catalog(cx);
                            })),
                    )
                    .when(demo, |el| {
                        el.child(
                            self.chip(
                                p,
                                "filter-extra-handler",
                                i18n::CON_HANDLER.get(idioma),
                                self.criteria.with_handler,
                            )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.criteria.with_handler = !this.criteria.with_handler;
                                    this.active_collection_id = None;
                                    this.sync_catalog(cx);
                                })),
                        )
                        .child(
                            self.chip(
                                p,
                                "filter-extra-mods",
                                i18n::CON_MODS.get(idioma),
                                self.criteria.with_mods,
                            )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.criteria.with_mods = !this.criteria.with_mods;
                                    this.active_collection_id = None;
                                    this.sync_catalog(cx);
                                })),
                        )
                    })
                    .child(
                        self.chip(
                            p,
                            "filter-extra-offline",
                            i18n::SIN_CONEXION.get(idioma),
                            self.criteria.offline,
                        )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.criteria.offline = !this.criteria.offline;
                                this.active_collection_id = None;
                                this.sync_catalog(cx);
                            })),
                    ),
            );

        // --- Dispositivo & Compatibilidad ---
        let select_fields = div()
            .flex()
            .gap(px(10.0))
            .when(demo, |el| el.child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(Self::section_label(p, i18n::DISPOSITIVO.get(idioma)))
                    .child(
                        div()
                            .id("filter-device-select")
                            .sofa()
                            .h(px(34.0))
                            .px(px(10.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .rounded(px(p.radio(shape::CHIP)))
                            .bg(rgb(p.surface_2))
                            .border_2()
                            .border_color(rgb(if self.criteria.device != DeviceFilter::Any {
                                p.accent
                            } else {
                                p.border
                            }))
                            .text_size(px(12.0))
                            .text_color(rgb(p.ink))
                            .cursor_pointer()
                            .hover(move |s| s.border_color(rgb(p.ink_muted)))
                            .child(div().truncate().child(self.criteria.device.label(idioma)))
                            .child(line_icon(r#"<path d="M6 9l6 6 6-6"/>"#, p.ink_muted, 14))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.criteria.device = this.criteria.device.next();
                                this.active_collection_id = None;
                                this.sync_catalog(cx);
                            })),
                    ),
            ))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(Self::section_label(p, i18n::COMPATIBILIDAD.get(idioma)))
                    .child(
                        div()
                            .id("filter-compat-select")
                            .sofa()
                            .h(px(34.0))
                            .px(px(10.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .rounded(px(p.radio(shape::CHIP)))
                            .bg(rgb(p.surface_2))
                            .border_2()
                            .border_color(rgb(if self.criteria.compat != CompatFilter::Any {
                                p.accent
                            } else {
                                p.border
                            }))
                            .text_size(px(12.0))
                            .text_color(rgb(p.ink))
                            .cursor_pointer()
                            .hover(move |s| s.border_color(rgb(p.ink_muted)))
                            .child(div().truncate().child(self.criteria.compat.label(idioma)))
                            .child(line_icon(r#"<path d="M6 9l6 6 6-6"/>"#, p.ink_muted, 14))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.criteria.compat = this.criteria.compat.next();
                                this.active_collection_id = None;
                                this.sync_catalog(cx);
                            })),
                    ),
            );

        // --- Inline Save Smart Collection Form ---
        let save_form = self.saving_collection.then(|| {
            let preview_name = if self.draft_name.is_empty() {
                i18n::NOMBRE_COLECCION_PLACEHOLDER.get(idioma).to_owned()
            } else {
                self.draft_name.clone()
            };
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .p(px(10.0))
                .rounded(px(p.radio(shape::CONTROL)))
                .bg(rgb(p.mat_bg))
                .border_2()
                .border_color(color_alpha(AUTO_COLLECTION_ACCENT, 160))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(p.ink))
                                .child(i18n::NUEVA_COLECCION_AUTO.get(idioma)),
                        )
                        .child(
                            div()
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(color_alpha(AUTO_COLLECTION_ACCENT, 42))
                                .border_1()
                                .border_color(color_alpha(AUTO_COLLECTION_ACCENT, 150))
                                .text_size(px(10.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(p.ok))
                                .child(AUTO_COLLECTION_TAG),
                        ),
                )
                .child(
                    div()
                        .id("smart-collection-input")
                        .h(px(34.0))
                        .px(px(10.0))
                        .flex()
                        .items_center()
                        .rounded(px(p.radio(shape::CHIP)))
                        .bg(rgb(p.surface))
                        .border_2()
                        .border_color(rgb(p.accent))
                        .text_size(px(12.5))
                        .text_color(rgb(if self.draft_name.is_empty() {
                            p.ink_muted
                        } else {
                            p.ink
                        }))
                        .child(div().truncate().child(preview_name)),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(6.0))
                        .child(
                            div()
                                .id("smart-save-cancel")
                                .sofa()
                                .h(px(sofa::zona(32.0)))
                                .px(px(10.0))
                                .flex()
                                .items_center()
                                .rounded(px(p.radio(shape::CHIP)))
                                .bg(rgb(p.surface_2))
                                .border_2()
                                .border_color(rgb(p.border))
                                .text_size(px(12.0))
                                .text_color(rgb(p.ink_muted))
                                .cursor_pointer()
                                .hover(move |s| s.border_color(rgb(p.ink_muted)).text_color(rgb(p.ink)))
                                .child(i18n::CANCELAR.get(idioma))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.saving_collection = false;
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("smart-save-confirm")
                                .sofa()
                                .h(px(sofa::zona(32.0)))
                                .px(px(12.0))
                                .flex()
                                .items_center()
                                .rounded(px(p.radio(shape::CHIP)))
                                .bg(rgb(AUTO_COLLECTION_ACCENT))
                                .text_size(px(12.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(0xFFFFFF))
                                .cursor_pointer()
                                .hover(|s| s.bg(rgb(0x2EAD6B)))
                                .child(i18n::GUARDAR_AUTO.get(idioma))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let _ = this.commit_save_collection(cx);
                                })),
                        ),
                )
        });

        // --- Colecciones automáticas guardadas ---
        let saved_section = (!self.saved_collections.is_empty()).then(|| {
            let rows = self.saved_collections.iter().enumerate().map(|(idx, col)| {
                let col_id = col.id.clone();
                let del_id = col.id.clone();
                let active = self.active_collection_id.as_deref() == Some(col.id.as_str());
                let confirming = self.confirm_delete_id.as_deref() == Some(col.id.as_str());
                let count = col.filters.count_matching_games(&catalog, connected_pads);
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded(px(p.radio(shape::CHIP)))
                    .bg(if active {
                        color_alpha(AUTO_COLLECTION_ACCENT, 42)
                    } else {
                        rgb(p.surface_2)
                    })
                    .border_2()
                    .border_color(if active {
                        rgb(AUTO_COLLECTION_ACCENT)
                    } else {
                        rgb(p.border)
                    })
                    .child(
                        div()
                            .id(("apply-smart-col", idx))
                            .sofa()
                            .flex_1()
                            .min_w(px(0.0))
                            .h(px(sofa::zona(32.0)))
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .cursor_pointer()
                            .child(
                                div()
                                    .px(px(5.0))
                                    .py(px(1.5))
                                    .rounded(px(4.0))
                                    .bg(color_alpha(col.accent, 42))
                                    .border_1()
                                    .border_color(color_alpha(col.accent, 145))
                                    .text_size(px(9.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(p.ok))
                                    .flex_shrink_0()
                                    .child(col.tag.clone()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(p.ink))
                                    .child(col.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgb(p.ink_muted))
                                    .flex_shrink_0()
                                    .child(format!("{count}")),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.apply_saved_collection(&col_id, cx);
                            })),
                    )
                    .child(
                        div()
                            .id(("delete-smart-col", idx))
                            .sofa()
                            .h(px(sofa::zona(32.0)))
                            .min_w(px(sofa::zona(32.0)))
                            .px(px(if confirming { 7.0 } else { 5.0 }))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(p.radio(5.0)))
                            .bg(if confirming {
                                color_alpha(p.danger, 48)
                            } else {
                                rgba(0)
                            })
                            .border_1()
                            .border_color(if confirming {
                                rgb(p.danger)
                            } else {
                                rgba(0)
                            })
                            .text_size(px(10.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(if confirming { p.danger } else { p.ink_muted }))
                            .cursor_pointer()
                            .hover(move |s| s.text_color(rgb(p.danger)))
                            .when(confirming, |e| e.child(i18n::CONFIRMAR.get(idioma)))
                            .when(!confirming, |e| {
                                e.child(line_icon(TRASH_ICON, p.ink_muted, 14))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.delete_saved_collection(&del_id, cx);
                            })),
                    )
            });

            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .pt(px(4.0))
                .border_t_1()
                .border_color(rgb(p.border))
                .child(Self::section_label(p, i18n::COLECCIONES_AUTO_TITULO.get(idioma)))
                .child(div().flex().flex_col().gap(px(5.0)).children(rows))
        });

        // --- Indicador de progreso de escaneo ---
        let scan_progress_bar = is_scanning.then(|| {
            let track_w = (width - 36.0).max(160.0);
            let bar_w = (track_w * 0.34).round();
            let bar_left = ((track_w + bar_w) * scan_phase - bar_w).clamp(0.0, track_w - bar_w);
            div()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .p(px(8.0))
                .rounded(px(p.radio(7.0)))
                .bg(color_alpha(p.accent, 26))
                .border_1()
                .border_color(color_alpha(p.accent, 110))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(p.accent_text))
                        .child(i18n::ESCANEANDO_BIBLIOTECAS_PUNTOS.get(idioma))
                        .child(i18n::EN_CURSO.get(idioma)),
                )
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(4.0))
                        .rounded_full()
                        .overflow_hidden()
                        .bg(rgb(p.surface_2))
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left(px(bar_left))
                                .w(px(bar_w))
                                .rounded_full()
                                .bg(rgb(p.accent)),
                        ),
                )
        });

        let status_summary = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .text_size(px(12.0))
            .text_color(rgb(p.ink_muted))
            .child(summary)
            .when_some(self.feedback_notice.clone(), |el, note| {
                el.child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(p.ok))
                        .truncate()
                        .child(note),
                )
            });

        let body = div()
            .id("filters-popover-body")
            .flex()
            .flex_col()
            .gap(px(12.0))
            .p(px(16.0))
            .max_h(px((max_height - 4.0).max(200.0)))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(p.ink))
                            .child(i18n::FILTROS_DE_BIBLIOTECA.get(idioma)),
                    )
                    .child(
                        div()
                            .id("filters-close-btn")
                            .sofa()
                            .size(px(34.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(p.radio(shape::CHIP)))
                            .border_2()
                            .border_color(rgb(p.border))
                            .bg(rgb(p.surface_2))
                            .cursor_pointer()
                            .hover(move |s| s.border_color(rgb(p.ink_muted)))
                            .child(line_icon(CLOSE_ICON, p.ink_muted, 14))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.close(cx);
                            })),
                    ),
            )
            .child(order_group)
            .child(install_group)
            .child(store_group)
            .child(players_group)
            .child(extras_group)
            .child(select_fields)
            .child(status_summary)
            .when_some(save_form, |el, form| el.child(form))
            .when_some(saved_section, |el, sec| el.child(sec))
            .when_some(scan_progress_bar, |el, bar| el.child(bar))
            .when(!is_scanning && !catalog.status_line.is_empty(), |el| {
                el.child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(p.ink_muted))
                        .truncate()
                        .child(catalog.status_line.clone()),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .pt(px(10.0))
                    .border_t_1()
                    .border_color(rgb(p.border))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id("filters-save-smart")
                                    .sofa()
                                    .h(px(32.0))
                                    .px(px(10.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .rounded(px(p.radio(shape::CHIP)))
                                    .bg(rgb(p.surface_2))
                                    .border_2()
                                    .border_color(rgb(p.border))
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(p.ink))
                                    .cursor_pointer()
                                    .whitespace_nowrap()
                                    .hover(move |s| s.border_color(rgb(p.ink_muted)))
                                    .child(line_icon(BOOKMARK_ICON, p.ok, 14))
                                    .child(i18n::GUARDAR_COMO_COLECCION.get(idioma))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_save_form(window, cx);
                                    })),
                            )
                            .child(
                                div()
                                    .id("filters-clear-btn")
                                    .sofa()
                                    .h(px(32.0))
                                    .px(px(10.0))
                                    .flex()
                                    .items_center()
                                    .rounded(px(p.radio(shape::CHIP)))
                                    .bg(rgb(p.surface_2))
                                    .border_2()
                                    .border_color(rgb(p.border))
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(p.ink_muted))
                                    .cursor_pointer()
                                    .whitespace_nowrap()
                                    .hover(move |s| {
                                        s.border_color(rgb(p.ink_muted)).text_color(rgb(p.ink))
                                    })
                                    .child(i18n::LIMPIAR.get(idioma))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.clear_filters(cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .id("filters-scan-btn")
                            .sofa()
                            .h(px(36.0))
                            .px(px(14.0))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .rounded(px(p.radio(shape::CONTROL)))
                            .bg(rgb(if is_scanning { p.accent_hover() } else { p.accent }))
                            .text_size(px(12.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(p.on_accent()))
                            .cursor_pointer()
                            .whitespace_nowrap()
                            .hover(move |s| s.bg(rgb(p.accent_hover())))
                            .child(line_icon(SCAN_ICON, p.on_accent(), 14))
                            .child(if is_scanning {
                                i18n::ESCANEANDO_PUNTOS.get(idioma)
                            } else {
                                i18n::ESCANEAR_BIBLIOTECAS.get(idioma)
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !this.stores.catalog.read(cx).is_scanning {
                                    this.trigger_scan(cx);
                                }
                            })),
                    ),
            );

        div()
            .id("filters-popover")
            .occlude()
            .track_focus(&self.focus_handle)
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if !this.saving_collection {
                    return;
                }
                let ks = &event.keystroke;
                if button_takes(&ks.key, this.focus_handle.is_focused(window)) {
                    // «Cancelar», «Guardar AUTO» o el que sea hace lo suyo al soltar la tecla.
                    cx.stop_propagation();
                } else if ks.key == "escape" {
                    this.saving_collection = false;
                    cx.notify();
                    cx.stop_propagation();
                } else if ks.key == "enter" {
                    let _ = this.commit_save_collection(cx);
                    cx.stop_propagation();
                } else if ks.key == "backspace" {
                    this.draft_name.pop();
                    cx.notify();
                    cx.stop_propagation();
                } else if !ks.modifiers.control && !ks.modifiers.alt && !ks.modifiers.platform {
                    if let Some(ch) = ks.key_char.as_deref() {
                        if !ch.is_empty() && ch.chars().all(|c| !c.is_control()) {
                            this.draft_name.push_str(ch);
                            cx.notify();
                            cx.stop_propagation();
                        }
                    }
                }
            }))
            .absolute()
            .top(px(52.0 + slide_y))
            .right(px(right_offset))
            .w(px(width))
            .max_h(px(max_height))
            .font_family(crate::fonts::family())
            .rounded(px(p.radio(shape::PANEL)))
            .bg(rgb(p.surface))
            .border_2()
            .border_color(rgb(p.border))
            .shadow(p.drop_shadow(shape::DROP))
            .opacity(progress)
            .overflow_hidden()
            .child(sofa::panel_start(open))
            .child(super::ambiente::panel(p, p.surface, p.radio(shape::PANEL)))
            .child(body)
            .child(sofa::panel_end())
            .into_any_element()
    }
}

impl Render for FiltersPopoverView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_popover(window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn enter_obeys_the_focused_button_and_saves_only_from_the_name() {
        for key in ["enter", "space"] {
            assert!(button_takes(key, false) && !button_takes(key, true), "{key}");
        }
        // Escribir y salir funcionan con el foco en cualquier parte del formulario.
        for key in ["escape", "backspace", "a"] {
            assert!(!button_takes(key, false), "{key}");
        }
    }

    #[::core::prelude::v1::test]
    fn filter_criteria_counts_active_filters_like_prototype() {
        let mut c = FilterCriteria::default();
        assert_eq!(c.active_count(), 0);

        c.order = QuickOrder::MostHours;
        c.install = InstallFilter::Installed;
        c.store = StoreFilter::Steam;
        c.players = PlayerFilter::Min(4);
        c.multiplayer = true;
        c.with_handler = true;
        c.device = DeviceFilter::Gamepad;
        c.compat = CompatFilter::Ready;
        assert_eq!(c.active_count(), 8);
    }

    #[::core::prelude::v1::test]
    fn filter_criteria_applies_to_catalog_and_matches_games() {
        let mut catalog = CatalogStore::demo_seed();
        let mut c = FilterCriteria::default();
        c.store = StoreFilter::Steam;
        c.install = InstallFilter::Installed;
        c.multiplayer = true;
        c.apply_to_catalog(&mut catalog);

        assert_eq!(catalog.active_store_filter, Some(GameSource::Steam));
        assert!(catalog.filter_multiplayer);
        assert!(!catalog.filter_uninstalled);
        assert_eq!(c.count_matching_games(&catalog, 1), 1);

        c.store = StoreFilter::All;
        c.install = InstallFilter::Available;
        c.multiplayer = false;
        c.apply_to_catalog(&mut catalog);
        assert!(catalog.filter_uninstalled);
        assert!(c.count_matching_games(&catalog, 0) >= 2);
    }

    #[::core::prelude::v1::test]
    fn sample_filters_only_apply_to_the_demo() {
        let mut catalog = CatalogStore::with_samples(Idioma::En);
        let filters = FilterCriteria { with_mods: true, with_handler: true, ..Default::default() };
        filters.apply_to_catalog(&mut catalog);
        let count = catalog.visible_games(0).len();
        assert!(count > 0 && count < catalog.games.len());
        for (demo, capture_only) in [(false, false), (true, true)] {
            catalog.demo = demo;
            catalog.capture_only = capture_only;
            filters.apply_to_catalog(&mut catalog);
            assert_eq!(catalog.criteria.active_count(), 0);
            assert_eq!(catalog.visible_games(0).len(), catalog.games.len());
            let ready = FilterCriteria { compat: CompatFilter::Ready, ..Default::default() };
            let game = catalog.games.iter().find(|g| g.canonical_id == "valheim").unwrap();
            assert!(ready.matches_game(game, 1, true));
            assert!(!ready.matches_game(game, 1, catalog.show_examples()));
        }
    }

    #[::core::prelude::v1::test]
    fn counter_matches_the_library_and_unknown_is_not_solo() {
        let mut catalog = CatalogStore::with_samples(Idioma::Es);
        let mut real = GameCardModel::clone(&catalog.games[0]);
        real.canonical_id = "real".into();
        real.title = "Juego real".into();
        real.multiplayer = None;
        real.hours_played = None;
        catalog.games.push(real.clone().into());

        for c in [
            FilterCriteria { store: StoreFilter::Gog, ..Default::default() },
            FilterCriteria { install: InstallFilter::Installed, ..Default::default() },
            FilterCriteria { players: PlayerFilter::Min(4), ..Default::default() },
            FilterCriteria { with_mods: true, ..Default::default() },
            FilterCriteria { compat: CompatFilter::Unknown, ..Default::default() },
        ] {
            let expected = catalog.games.iter().filter(|g| c.matches_game(g, 0, true)).count();
            assert!(expected > 0 && expected < catalog.games.len(), "{c:?}");
            let count = c.count_matching_games(&catalog, 0);
            c.apply_to_catalog(&mut catalog);
            assert_eq!(count, catalog.visible_games(0).len(), "{c:?}");
            assert_eq!(count, expected, "{c:?}");
        }

        for (players, multiplayer) in [(PlayerFilter::Solo, false), (PlayerFilter::Any, true)] {
            let c = FilterCriteria { players, multiplayer, ..Default::default() };
            assert!(!c.matches_game(&real, 0, true));
        }
        let unknown = FilterCriteria { compat: CompatFilter::Unknown, ..Default::default() };
        assert!(unknown.matches_game(&real, 0, true));

        let hours = FilterCriteria { order: QuickOrder::MostHours, ..Default::default() };
        hours.apply_to_catalog(&mut catalog);
        let games = catalog.visible_games(0);
        assert_eq!(games[0].title, "Fortnite");
        assert_eq!(games.last().unwrap().title, "Juego real");
    }

    #[::core::prelude::v1::test]
    fn unknown_compatibility_is_never_ready() {
        let ready = FilterCriteria { compat: CompatFilter::Ready, ..Default::default() };
        let unknown = FilterCriteria { compat: CompatFilter::Unknown, ..Default::default() };
        let mut games = CatalogStore::with_samples(Idioma::Es).games;
        for multiplayer in [None, Some(true), Some(false)] {
            // Un juego real: instalado, pero sin nadie que lo haya comprobado.
            let real = GameCardModel {
                canonical_id: "real".into(),
                installed: true,
                multiplayer,
                ..GameCardModel::clone(&games[0])
            };
            games.push(real.into());
        }
        for pads in [0, 2] {
            for game in &games {
                let both = ready.matches_game(game, pads, true) && unknown.matches_game(game, pads, true);
                assert!(!both, "{} {pads}", game.title);
            }
            assert!(games.iter().any(|game| ready.matches_game(game, pads, true)));
            let [none, multi, solo] = &games[games.len() - 3..] else { unreachable!() };
            assert!(!ready.matches_game(none, pads, true) && !ready.matches_game(multi, pads, true));
            assert!(ready.matches_game(solo, pads, true));
        }
    }

    #[::core::prelude::v1::test]
    fn smart_collection_has_auto_tag_and_prototype_accent() {
        let mut c = FilterCriteria::default();
        c.store = StoreFilter::Steam;
        c.players = PlayerFilter::Min(4);
        let suggested = c.suggested_collection_name(0, Idioma::Es);
        assert!(suggested.contains("Steam"));
        assert!(suggested.contains("4P+"));

        let col = SmartCollection::new_auto(suggested.clone(), c.clone(), 1);
        assert_eq!(col.tag, "AUTO");
        assert_eq!(col.accent, 0x26865A);
        assert!(col.id.starts_with("smart-"));
        assert_eq!(col.name, suggested);
        assert_eq!(col.filters, c);
    }
}
