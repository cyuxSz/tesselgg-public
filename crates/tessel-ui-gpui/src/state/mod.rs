mod mandos;
mod recientes;

use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::{App, Entity};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
pub use tessel_core::scanners::{DiscoveredGame, GameSource, UnifiedGameEntry};

pub use mandos::*;

use crate::ambientes::AmbienteId;
use crate::idioma::{self, Idioma};
use crate::perfiles::{self, Cambio, PerfilesStore};
use crate::teso::{Teso, de_asiento};
use crate::views::{
    filters::FilterCriteria,
    theme::ThemePalette,
    u7_data::{self, Game},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GameCardModel {
    pub canonical_id: String,
    pub title: String,
    pub source: GameSource,
    pub editions: Vec<DiscoveredGame>,
    pub preferred_cover: Option<PathBuf>,
    pub thumbnail_path: Option<PathBuf>,
    /// `None` si no hay registro de horas.
    pub hours_played: Option<f32>,
    /// La última partida abierta desde aquí, en segundos desde 1970.
    pub last_played: Option<u64>,
    pub installed: bool,
    /// `None` si nadie lo ha verificado.
    pub multiplayer: Option<bool>,
}

impl GameCardModel {
    /// Datos de muestra. Un juego real siempre tiene ediciones, así que nunca los hereda
    /// aunque se llame igual que uno de muestra.
    pub fn sample(&self) -> Option<&'static Game> {
        self.editions
            .is_empty()
            .then(|| u7_data::game_by_id(&self.canonical_id))
            .flatten()
    }

    /// Máximo de jugadores, solo si se conoce.
    pub fn max_players(&self) -> Option<u8> {
        self.sample()
            .map(|game| game.max_players)
            .or_else(|| (self.multiplayer == Some(false)).then_some(1))
    }

    pub fn players_label(&self, idioma: Idioma) -> &'static str {
        match (self.sample(), self.multiplayer) {
            (Some(game), _) => game.max_players_label,
            (None, Some(true)) => idioma::general::MULTIJUGADOR.get(idioma),
            (None, Some(false)) => "1P",
            (None, None) => idioma::general::SIN_VERIFICAR.get(idioma),
        }
    }

    pub fn last_played_label(&self, idioma: Idioma) -> String {
        if let Some(last) = self.last_played {
            return recientes::hace(idioma, last);
        }
        let label = match self.sample().map(|game| game.last_played_order) {
            None => idioma::general::SIN_REGISTRO.get(idioma),
            Some(1 | 2) => idioma::general::HACE_5_DIAS.get(idioma),
            Some(3 | 4) => idioma::general::HACE_1_SEM.get(idioma),
            Some(5 | 6) => idioma::general::HACE_2_SEM.get(idioma),
            Some(7) => idioma::general::HACE_3_SEM.get(idioma),
            Some(8) => idioma::general::HACE_4_SEM.get(idioma),
            Some(_) => idioma::general::HACE_1_MES.get(idioma),
        };
        label.to_owned()
    }

    pub fn hours_label(&self, idioma: Idioma) -> String {
        self.hours_played.map_or_else(
            || idioma::general::SIN_REGISTRO.get(idioma).to_owned(),
            tiempo_jugado,
        )
    }
}

pub(crate) fn tiempo_jugado(horas: f32) -> String {
    if horas < 1. / 60. {
        "<1 min".to_owned()
    } else if horas < 1. {
        let minutos = (horas * 60.).round().clamp(1., 59.);
        format!("{minutos:.0} min")
    } else {
        format!("{horas:.0} h")
    }
}

/// Minúsculas y sin acentos, para comparar textos al buscar.
pub fn fold_text(text: &str) -> String {
    // Casi todos los títulos, y se hace con toda la biblioteca en cada dibujado.
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    icu_normalizer::DecomposingNormalizerBorrowed::new_nfd()
        .normalize(text)
        .chars()
        .filter(|c| !matches!(c, '\u{300}'..='\u{36f}'))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Si el título contiene lo buscado, que ya pasó por [`fold_text`].
fn folded_contains(title: &str, query: &str) -> bool {
    if !title.is_ascii() {
        return fold_text(title).contains(query);
    }
    // Sin crear otro texto por cada juego.
    let query = query.as_bytes();
    query.is_empty() || title.as_bytes().windows(query.len()).any(|part| part.eq_ignore_ascii_case(query))
}

impl From<UnifiedGameEntry> for GameCardModel {
    fn from(entry: UnifiedGameEntry) -> Self {
        let installed = !entry.editions.is_empty();

        Self {
            canonical_id: entry.canonical_id,
            title: entry.title,
            source: entry
                .editions
                .first()
                .map(|edition| edition.source.clone())
                .unwrap_or(GameSource::LocalCustom),
            editions: entry.editions,
            preferred_cover: entry.preferred_cover.clone(),
            thumbnail_path: entry.preferred_cover,
            hours_played: None,
            last_played: None,
            installed,
            multiplayer: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CatalogStore {
    /// Cada dibujado reparte esta lista: compartir el juego evita copiarlo.
    pub games: Vec<Rc<GameCardModel>>,
    pub(crate) historial: crate::historial::Historial,
    pub active_store_filter: Option<GameSource>,
    pub search_query: String,
    pub filter_most_hours: bool,
    pub filter_uninstalled: bool,
    pub filter_multiplayer: bool,
    pub selected_game_id: Option<String>,
    pub is_scanning: bool,
    /// Escaneos pedidos detrás del que está en curso.
    pub scans_queued: u32,
    pub status_line: String,
    pub criteria: FilterCriteria,
    /// Modo `--demo`: permite juegos de muestra y secciones sin datos reales.
    pub demo: bool,
    /// Algunas capturas necesitan juegos de muestra sin activar las demás secciones.
    pub(crate) capture_only: bool,
}

impl Default for CatalogStore {
    fn default() -> Self {
        Self {
            games: Vec::new(),
            historial: Default::default(),
            active_store_filter: None,
            search_query: String::new(),
            filter_most_hours: false,
            filter_uninstalled: false,
            filter_multiplayer: false,
            selected_game_id: None,
            is_scanning: false,
            scans_queued: 0,
            status_line: idioma::general::LISTO_PARA_ESCANEAR.get(Idioma::En).to_owned(),
            criteria: FilterCriteria::default(),
            demo: false,
            capture_only: false,
        }
    }
}

impl CatalogStore {
    pub fn show_examples(&self) -> bool {
        self.demo && !self.capture_only
    }

    pub fn filtered_games(&self) -> Vec<&Rc<GameCardModel>> {
        let query = fold_text(self.search_query.trim());

        let mut games: Vec<&Rc<GameCardModel>> = self
            .games
            .iter()
            .filter(|game| {
                let matches_source = self
                    .active_store_filter
                    .as_ref()
                    .is_none_or(|source| &game.source == source);
                let matches_query =
                    query.is_empty() || folded_contains(&game.title, &query);
                let matches_installed = !self.filter_uninstalled || !game.installed;
                let matches_multiplayer = !self.filter_multiplayer || game.multiplayer == Some(true);

                matches_source && matches_query && matches_installed && matches_multiplayer
            })
            .collect();

        if self.filter_most_hours {
            games.sort_by(|left, right| {
                right
                    .hours_played
                    .partial_cmp(&left.hours_played)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }

        games
    }

    /// Lo que se ve en la biblioteca: búsqueda más todos los filtros.
    pub fn visible_games(&self, connected_pads: usize) -> Vec<&Rc<GameCardModel>> {
        let mut games = self.filtered_games();
        games.retain(|game| self.criteria.matches_game(game, connected_pads, self.show_examples()));
        if self.criteria.order == crate::views::filters::QuickOrder::All {
            games.sort_by_cached_key(|game| fold_text(&game.title));
        }
        games
    }

    pub fn begin_scan(&mut self, idioma: Idioma) {
        self.is_scanning = true;
        self.status_line = idioma::general::ESCANEANDO_BIBLIOTECAS.get(idioma).to_owned();
    }

    /// Actualiza `status_line` si muestra uno de los estados fijos del catálogo.
    pub fn refresh_idioma(&mut self, prev: Idioma, next: Idioma) {
        for par in [
            idioma::general::LISTO_PARA_ESCANEAR,
            idioma::general::ESCANEANDO_BIBLIOTECAS,
            idioma::general::BIBLIOTECA_DEMO,
            idioma::tablero::BRIDGE_ESCANEO_OK,
        ] {
            if self.status_line == par.get(prev) {
                self.status_line = par.get(next).to_owned();
                break;
            }
        }
    }

    pub fn finish_scan(&mut self, games: Vec<GameCardModel>, status: String) {
        let games = games.into_iter().map(Rc::new);
        if self.demo {
            self.games.retain(|game| game.sample().is_some());
            self.games.extend(games);
        } else {
            self.games = games.collect();
            self.aplicar_historial();
        }
        // Sigue en marcha mientras falten los que se pidieron detrás.
        if self.scans_queued > 0 {
            self.scans_queued -= 1;
        } else {
            self.is_scanning = false;
            self.status_line = status;
        }
    }

    /// Catálogo del modo `--demo`, con los más recientes primero.
    pub fn with_samples(idioma: Idioma) -> Self {
        let games = u7_data::recent_games()
            .into_iter()
            .map(|game| GameCardModel {
                canonical_id: game.id.to_owned(),
                title: game.title.to_owned(),
                source: u7_data::game_source_for_store(game.store),
                editions: Vec::new(),
                preferred_cover: None,
                thumbnail_path: None,
                hours_played: Some(game.hours as f32),
                last_played: None,
                installed: game.installed,
                multiplayer: Some(game.max_players > 1),
            })
            .map(Rc::new)
            .collect();
        Self {
            games,
            demo: true,
            status_line: idioma::general::BIBLIOTECA_DEMO.get(idioma).to_owned(),
            ..Self::default()
        }
    }

    pub fn count_by_source(&self) -> Vec<(GameSource, usize)> {
        [
            GameSource::Steam,
            GameSource::GogGalaxy,
            GameSource::EpicGames,
            GameSource::BattleNet,
            GameSource::LocalCustom,
        ]
        .into_iter()
        .map(|source| {
            let count = self
                .games
                .iter()
                .filter(|game| game.source == source)
                .count();
            (source, count)
        })
        .collect()
    }

    pub fn recent_games(&self, limit: usize) -> Vec<&GameCardModel> {
        self.games.iter().rev().take(limit).map(|game| &**game).collect()
    }

    pub fn demo_seed() -> Self {
        let demo_games = [
            ("demo-steam", "Neon Circuit", GameSource::Steam, true, true),
            (
                "demo-epic",
                "Starbound Tactics",
                GameSource::EpicGames,
                true,
                false,
            ),
            (
                "demo-local",
                "Café de Medianoche",
                GameSource::LocalCustom,
                false,
                true,
            ),
            (
                "starcraft-2",
                "StarCraft II",
                GameSource::BattleNet,
                false,
                true,
            ),
            (
                "witcher-3",
                "The Witcher 3",
                GameSource::GogGalaxy,
                false,
                false,
            ),
        ];

        let games = demo_games
            .into_iter()
            .map(|(canonical_id, title, source, installed, multiplayer)| GameCardModel {
                canonical_id: canonical_id.to_owned(),
                title: title.to_owned(),
                source,
                editions: Vec::new(),
                preferred_cover: None,
                thumbnail_path: None,
                hours_played: None,
                last_played: None,
                installed,
                multiplayer: Some(multiplayer),
            })
            .map(Rc::new)
            .collect();

        Self {
            games,
            status_line: idioma::general::BIBLIOTECA_DEMO.get(Idioma::En).to_owned(),
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeatSlot {
    pub slot: u8,
    pub label: String,
    /// `None`: asiento libre.
    pub device: Option<SeatDevice>,
    /// Alguien dijo que el mando que volvió era otro: el suyo todavía puede llegar.
    pub reserved: bool,
}

impl SeatSlot {
    fn new(slot: u8) -> Self {
        Self {
            slot,
            label: format!("P{slot}"),
            device: None,
            reserved: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LaunchState {
    /// Se avisó de algo antes de abrirlo: solo se abre si se vuelve a pedir.
    Warned,
    Pending,
    Done,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchStatus {
    pub game_id: String,
    pub message: String,
    pub state: LaunchState,
    /// Si «Reintentar» tiene sentido para este fallo.
    pub retry: bool,
}

/// Tamaño del tablero de sesión.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DockState {
    #[default]
    Cerrado,
    Pequeno,
    Completo,
}

impl DockState {
    pub fn is_open(self) -> bool {
        self != Self::Cerrado
    }

    /// Un nivel más grande.
    pub fn raise(self) -> Self {
        match self {
            Self::Cerrado => Self::Pequeno,
            _ => Self::Completo,
        }
    }

    /// Un nivel más chico; así baja Escape.
    pub fn lower(self) -> Self {
        match self {
            Self::Completo => Self::Pequeno,
            _ => Self::Cerrado,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SessionStore {
    pub dock: DockState,
    pub multi_mode: bool,
    pub player_count: u8,
    pub is_host: bool,
    pub seats: Vec<SeatSlot>,
    /// Mandos conectados, por hueco.
    pub pads: [Option<DeviceKind>; tessel_input::gamepad::MAX_PADS],
    /// Mandos que parecen los de su asiento y que nadie ha confirmado: aún no lo manejan.
    pub unsure: [bool; tessel_input::gamepad::MAX_PADS],
    /// Mandos iguales a uno que se fue, en un hueco que no espera ningún asiento: pueden ser el de
    /// cualquiera que espere uno así. Solo dura hasta que se ve de qué tipo son.
    pub doubtful: [bool; tessel_input::gamepad::MAX_PADS],
    /// Los asientos que cada mando ya dijo que no son el suyo, un bit por asiento.
    pub refused: [u32; tessel_input::gamepad::MAX_PADS],
    /// El mando sin confirmar al que se le está preguntando.
    pub asking: Option<usize>,
    /// Esa pregunta ya se vio en pantalla.
    pub asked: bool,
    /// Cambia con cada pregunta.
    pub question_id: u64,
    /// El último mando sentado que se usó: las indicaciones llevan sus símbolos.
    pub last_pad: Option<usize>,
    /// En un mando de Nintendo, enseñar las letras que trae impresas y no las de uno de Xbox.
    pub swap_abxy: bool,
    pub lan_enabled: bool,
    pub last_launch: Option<LaunchStatus>,
    /// Juego y motivo por el que no se pudo poner su carátula. No tiene que ver con abrirlo.
    pub cover_error: Option<(String, String)>,
    /// Aviso general de la app, por ejemplo un archivo de ajustes dañado.
    pub notice: Option<String>,
}

impl Default for SessionStore {
    fn default() -> Self {
        Self {
            dock: DockState::Cerrado,
            multi_mode: false,
            player_count: 1,
            is_host: true,
            seats: (1..=8).map(SeatSlot::new).collect(),
            pads: Default::default(),
            unsure: Default::default(),
            doubtful: Default::default(),
            refused: Default::default(),
            asking: None,
            asked: false,
            question_id: 0,
            last_pad: None,
            swap_abxy: true,
            lan_enabled: false,
            last_launch: None,
            cover_error: None,
            notice: None,
        }
    }
}

impl SessionStore {
    pub fn set_player_count(&mut self, player_count: u8) {
        self.player_count = player_count.clamp(1, 8);
    }

    /// Abre el tablero en pequeño si estaba cerrado; si no, respeta su tamaño.
    /// Con una sola persona vuelve al modo simple; con más, siguen las opciones de grupo.
    pub fn show_dock(&mut self) {
        if !self.dock.is_open() {
            self.dock = DockState::Pequeno;
            self.multi_mode &= self.player_count > 1;
        }
    }

    /// Si se juega en grupo. Un juego que se sabe de un jugador nunca lo permite.
    pub fn group(&self, max_players: Option<u8>) -> bool {
        self.multi_mode && max_players != Some(1)
    }

    /// Jugadores en la mesa, sin pasar del máximo del juego si se conoce.
    pub fn players(&self, max_players: Option<u8>) -> u8 {
        if self.group(max_players) {
            self.player_count.clamp(1, max_players.unwrap_or(8).clamp(1, 8))
        } else {
            1
        }
    }

    /// Los primeros asientos, uno por jugador, que no tienen con qué jugar: ni un mando conectado ni el
    /// teclado.
    pub fn seats_without_device(&self, players: u8) -> Vec<usize> {
        let ready = |seat| self.device(seat).is_some_and(|device| device.connected);
        (0..self.seats.len().min(players.into())).filter(|&seat| !ready(seat)).collect()
    }

    pub fn set_launch(&mut self, game_id: &str, state: LaunchState, message: String, retry: bool) {
        self.last_launch = Some(LaunchStatus {
            game_id: game_id.to_owned(),
            message,
            state,
            retry: retry && state == LaunchState::Failed,
        });
    }

    /// Aplica la respuesta del lanzador solo si ese juego sigue en el tablero.
    pub fn finish_launch(
        &mut self,
        selected: Option<&str>,
        game_id: &str,
        ok: bool,
        message: String,
    ) {
        if selected == Some(game_id) {
            let state = if ok {
                LaunchState::Done
            } else {
                LaunchState::Failed
            };
            self.set_launch(game_id, state, message, true);
        }
    }

    /// Cómo quedaron las ventanas. El juego ya está abierto: reintentar abriría más copias. Una pregunta es de un
    /// lanzamiento más nuevo: si se tapara, «Jugar» parecería no hacer nada.
    pub fn finish_arranging(
        &mut self,
        selected: Option<&str>,
        game_id: &str,
        ok: bool,
        message: String,
    ) {
        let asking = self.last_launch.as_ref().is_some_and(|launch| launch.state == LaunchState::Warned);
        if selected == Some(game_id) && !asking {
            let state = if ok { LaunchState::Done } else { LaunchState::Failed };
            self.set_launch(game_id, state, message, false);
        }
    }

    /// El juego se cerró: que sus ventanas estén en su lugar ya no dice nada. Un problema sí se queda.
    pub fn game_ended(&mut self) {
        self.last_launch.take_if(|launch| launch.state == LaunchState::Done);
    }

    /// Una carátula buena borra el error de la anterior del mismo juego.
    pub fn finish_cover(&mut self, game_id: String, error: Option<String>) {
        match error {
            Some(error) => self.cover_error = Some((game_id, error)),
            None => {
                self.cover_error.take_if(|(failed, _)| *failed == game_id);
            }
        }
    }

    /// Suma un aviso sin tapar el que ya hubiera.
    pub fn add_notice(&mut self, text: &str) {
        self.notice = Some(match self.notice.take() {
            Some(shown) => format!("{shown}\n{text}"),
            None => text.to_owned(),
        });
    }

    /// Vuelve a la mesa del último lanzamiento.
    pub fn restore_table(&mut self, player_count: u8, multi_mode: bool) {
        self.set_player_count(player_count);
        self.multi_mode = multi_mode;
    }

    /// Olvida el resultado de otro juego.
    pub fn clear_launch_unless(&mut self, selected: Option<&str>) {
        self.cover_error.take_if(|(failed, _)| Some(failed.as_str()) != selected);
        if self.last_launch.as_ref().map(|status| status.game_id.as_str()) != selected {
            self.last_launch = None;
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct AudioPrivacyStore {
    pub game_only_no_discord_echo: bool,
    pub privacy_curtain_alt_tab: bool,
    pub selected_output_device: Option<String>,
    pub available_outputs: Vec<String>,
    pub volume_pct: u8,
}

impl AudioPrivacyStore {
    pub fn with_defaults() -> Self {
        Self {
            game_only_no_discord_echo: true,
            privacy_curtain_alt_tab: true,
            selected_output_device: None,
            available_outputs: Vec::new(),
            volume_pct: 100,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum GlyphScheme {
    #[default]
    Xbox,
    PlayStation,
    Nintendo,
    Generic,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CollectionStyle {
    #[default]
    Original,
    Tarjeta,
}

/// Forma del tablero de sesión.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DockStyle {
    #[default]
    Mesa,
    Bandeja,
    Lateral,
    Libro,
}

impl DockStyle {
    pub const ALL: [Self; 4] = [Self::Mesa, Self::Bandeja, Self::Lateral, Self::Libro];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Mesa => "mesa",
            Self::Bandeja => "bandeja",
            Self::Lateral => "lateral",
            Self::Libro => "libro",
        }
    }

    pub fn label(self, idioma: Idioma) -> &'static str {
        match self {
            Self::Mesa => idioma::general::TABLERO_MESA.get(idioma),
            Self::Bandeja => idioma::general::TABLERO_BANDEJA.get(idioma),
            Self::Lateral => idioma::general::TABLERO_LATERAL.get(idioma),
            Self::Libro => idioma::general::TABLERO_LIBRO.get(idioma),
        }
    }
}

/// Ancho de las tarjetas en «Todos» y en los resultados de una búsqueda.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardWidth {
    Delgado,
    Normal,
    #[default]
    Ancho,
}

impl CardWidth {
    pub const ALL: [Self; 3] = [Self::Delgado, Self::Normal, Self::Ancho];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Delgado => "delgado",
            Self::Normal => "normal",
            Self::Ancho => "ancho",
        }
    }

    pub fn label(self, idioma: Idioma) -> &'static str {
        match self {
            Self::Delgado => idioma::general::ANCHO_DELGADO.get(idioma),
            Self::Normal => idioma::general::ANCHO_NORMAL.get(idioma),
            Self::Ancho => idioma::general::ANCHO_ANCHO.get(idioma),
        }
    }
}

/// Qué hace la ventana cuando el juego lanzado ya está abierto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OnLaunch {
    #[default]
    Hide,
    Minimize,
    Keep,
}

impl OnLaunch {
    pub const ALL: [Self; 3] = [Self::Hide, Self::Minimize, Self::Keep];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Hide => "hide",
            Self::Minimize => "minimize",
            Self::Keep => "keep",
        }
    }

    pub fn label(self, idioma: Idioma) -> &'static str {
        match self {
            Self::Hide => idioma::general::AL_ABRIR_ESCONDER.get(idioma),
            Self::Minimize => idioma::general::AL_ABRIR_MINIMIZAR.get(idioma),
            Self::Keep => idioma::general::AL_ABRIR_DEJAR.get(idioma),
        }
    }
}

/// Fuerza (%) de cada nivel de las líneas de Retro TV.
pub const RETRO_LEVELS: [u8; 5] = [0, 10, 15, 20, 36];
const RETRO_DEFAULT: u8 = 15;

pub fn retro_level_label(level: u8, idioma: Idioma) -> &'static str {
    match level {
        0 => idioma::general::RETRO_APAGADO.get(idioma),
        10 => idioma::general::RETRO_SUAVE.get(idioma),
        15 => idioma::general::RETRO_INTERMEDIO.get(idioma),
        20 => idioma::general::RETRO_MARCADO.get(idioma),
        36 => idioma::general::RETRO_FUERTE.get(idioma),
        _ => "",
    }
}

/// Un valor que esta versión no conoce vuelve al de fábrica sin perder los demás ajustes.
fn known_or_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

fn retro_level<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?.as_u64();
    Ok(RETRO_LEVELS
        .into_iter()
        .find(|level| value == Some(u64::from(*level)))
        .unwrap_or(RETRO_DEFAULT))
}

fn local_folders<'de, D: Deserializer<'de>>(json: D) -> Result<Vec<String>, D::Error> {
    Ok(crate::locales::leer(&serde_json::Value::deserialize(json)?).0)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeAtmosphereStore {
    #[serde(deserialize_with = "known_or_default")]
    pub idioma: Idioma,
    pub dark_mode: bool,
    pub couch_mode: bool,
    pub deck_view: bool,
    #[serde(deserialize_with = "known_or_default")]
    pub collection_style: CollectionStyle,
    #[serde(deserialize_with = "known_or_default")]
    pub dock_style: DockStyle,
    #[serde(deserialize_with = "known_or_default")]
    pub card_width: CardWidth,
    /// «Al abrir un juego».
    #[serde(deserialize_with = "known_or_default")]
    pub on_launch: OnLaunch,
    #[serde(deserialize_with = "known_or_default")]
    pub atmosphere: AmbienteId,
    pub intensity_pct: u8,
    /// Fuerza de las líneas de Retro TV; siempre uno de `RETRO_LEVELS`.
    #[serde(deserialize_with = "retro_level")]
    pub retro_lines_pct: u8,
    /// «Fondo animado»: deja que el ambiente se mueva. No toca las demás animaciones.
    pub animated_background: bool,
    /// «Reducir movimiento»: apaga todas las animaciones. Antes se guardaba como `static_mode`.
    #[serde(alias = "static_mode")]
    pub reduce_motion: bool,
    pub fetch_store_covers: bool,
    /// Ya se leyó el aviso de los juegos locales: ver `locales::RESPONSABILIDAD`.
    pub local_notice_accepted: bool,
    /// Carpetas de juegos locales. Lo dañado se descarta y lo demás se conserva.
    #[serde(deserialize_with = "local_folders")]
    pub local_folders: Vec<String>,
    /// La mascota de quien juega sin perfil; se guarda como su código para compartir. Con un perfil
    /// elegido manda la del perfil: ver `AppStores::mi_teso`.
    #[serde(deserialize_with = "known_or_default")]
    pub teso: Teso,
    /// Mapeo de cada asiento sin perfil. Con un perfil manda el suyo: ver `AppStores::mapeo`.
    #[serde(deserialize_with = "saved_profiles")]
    pub seat_profiles: Vec<SeatProfile>,
}

impl Default for ThemeAtmosphereStore {
    fn default() -> Self {
        Self {
            idioma: Idioma::default(),
            dark_mode: true,
            couch_mode: false,
            deck_view: true,
            collection_style: CollectionStyle::Original,
            dock_style: DockStyle::Mesa,
            card_width: CardWidth::Ancho,
            on_launch: OnLaunch::Hide,
            atmosphere: AmbienteId::RETRO_TV,
            intensity_pct: 50,
            retro_lines_pct: RETRO_DEFAULT,
            animated_background: false,
            reduce_motion: false,
            fetch_store_covers: true,
            local_notice_accepted: false,
            local_folders: Vec::new(),
            teso: Teso::default(),
            seat_profiles: Vec::new(),
        }
    }
}

impl ThemeAtmosphereStore {
    pub fn seat_profile(&self, seat: usize) -> SeatProfile {
        self.seat_profiles.get(seat).cloned().unwrap_or_default()
    }

    pub fn seat_profile_mut(&mut self, seat: usize) -> &mut SeatProfile {
        if self.seat_profiles.len() <= seat {
            self.seat_profiles.resize_with(seat + 1, Default::default);
        }
        &mut self.seat_profiles[seat]
    }

    pub fn set_intensity(&mut self, intensity_pct: u8) {
        self.intensity_pct = intensity_pct.min(100);
    }

    /// Colores y estilo del ambiente elegido o, si falta, de Estándar.
    pub fn palette(&self) -> ThemePalette {
        let mut palette = ThemePalette::for_preset(&self.atmosphere, self.dark_mode);
        if self.atmosphere == AmbienteId::RETRO_TV {
            // Su nivel más fuerte es la textura entera.
            let strongest = RETRO_LEVELS[RETRO_LEVELS.len() - 1];
            let level = u32::from(self.retro_lines_pct) * 100 / u32::from(strongest);
            palette.estilo.textura_pct = level.min(100) as u8;
        }
        palette
    }

    /// Fuerza del fondo. Retro TV se regula con sus líneas, no con la intensidad.
    pub fn background_pct(&self) -> u8 {
        if self.atmosphere == AmbienteId::RETRO_TV { 100 } else { self.intensity_pct }
    }

    /// Si el ambiente se queda quieto; `system` es la preferencia del sistema operativo.
    pub fn still_background(&self, system: bool) -> bool {
        system || self.reduce_motion || !self.animated_background
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NavSection {
    Bibliotecas,
    Handlers,
    Mods,
    Amigos,
    Doctor,
    Mandos,
}

impl NavSection {
    pub fn available(self, demo: bool) -> bool {
        demo || matches!(self, Self::Bibliotecas | Self::Handlers | Self::Mods | Self::Amigos | Self::Doctor | Self::Mandos)
    }
}

impl Default for NavSection {
    fn default() -> Self {
        Self::Bibliotecas
    }
}

#[derive(Clone)]
pub struct AppStores {
    pub catalog: Entity<CatalogStore>,
    pub session: Entity<SessionStore>,
    pub audio_privacy: Entity<AudioPrivacyStore>,
    pub controller: Entity<ControllerStore>,
    pub theme_atmosphere: Entity<ThemeAtmosphereStore>,
    pub perfiles: Entity<PerfilesStore>,
    /// Colecciones guardadas al abrir la app y dónde se guardan.
    pub collections: std::rc::Rc<crate::collections::Collections>,
    /// Carpeta de los acomodos de Vista dividida. `None` si no se guardan: sesión temporal o muestra.
    pub split_dir: Option<std::path::PathBuf>,
    pub nav_section: NavSection,
}

impl AppStores {
    pub fn idioma(&self, cx: &App) -> Idioma {
        self.theme_atmosphere.read(cx).idioma
    }

    /// Pone un juego en el tablero. Quien ya estaba en la sesión sigue en ella.
    pub fn choose_game(&self, canonical_id: String, cx: &mut App) {
        self.catalog.update(cx, |catalog, cx| {
            catalog.selected_game_id = Some(canonical_id);
            cx.notify();
        });
        self.session.update(cx, |session, cx| {
            session.show_dock();
            cx.notify();
        });
    }

    /// Sienta al teclado y ratón, porque el usuario lo eligió. Si no se puede, lo explica.
    pub fn choose_keyboard(&self, seat: usize, cx: &mut App) {
        let idioma = self.idioma(cx);
        self.session.update(cx, |session, cx| {
            if let Err(why) = session.link_keyboard(seat, idioma) {
                session.notice = Some(why);
            }
            cx.notify();
        });
    }

    /// Contesta por el usuario si el mando que volvió es el de su asiento.
    pub fn settle_pad(&self, pad: usize, same: bool, cx: &mut App) {
        let idioma = self.idioma(cx);
        self.session.update(cx, |session, cx| {
            if session.settle_pad(pad, same) == Some(Link::Full) {
                session.notice = Some(idioma::mandos::ASIENTOS_LLENOS.get(idioma).to_owned());
            }
            cx.notify();
        });
    }

    /// El Teso del usuario: el de su perfil o, si no tiene, el de los ajustes.
    pub fn mi_teso(&self, cx: &App) -> Teso {
        let suyo = self.perfiles.read(cx).activo().and_then(perfiles::teso_de);
        suyo.unwrap_or_else(|| self.theme_atmosphere.read(cx).teso.clone())
    }

    /// El Teso de cada asiento. Uno sin perfil conserva el de siempre.
    pub fn tesos(&self, cx: &App) -> [Teso; perfiles::ASIENTOS] {
        let store = self.perfiles.read(cx);
        let suyo = |asiento| store.en_asiento(asiento).and_then(perfiles::teso_de);
        let primero = suyo(0).unwrap_or_else(|| self.theme_atmosphere.read(cx).teso.clone());
        std::array::from_fn(|i| suyo(i).unwrap_or_else(|| de_asiento(i, &primero).clone()))
    }

    /// Guarda el Teso en el perfil `id` o, sin él, en el del usuario. Si no hay perfiles porque la
    /// sesión no los usa, queda en los ajustes. Si falla, no se guardó en ningún lado. Un número es
    /// el pedido que todavía se está escribiendo: ver `PerfilesStore::como_quedo`.
    pub fn guardar_teso(
        &self,
        id: Option<&str>,
        teso: Teso,
        cx: &mut App,
    ) -> Result<Option<u64>, String> {
        let idioma = self.idioma(cx);
        let store = self.perfiles.read(cx);
        if let Some(motivo) = store.impedimento(idioma) {
            return Err(motivo.to_owned());
        }
        let Some(id) = id.map(str::to_owned).or_else(|| store.activo().map(|p| p.id.clone())) else {
            self.theme_atmosphere.update(cx, |tema, cx| {
                if tema.teso != teso {
                    tema.teso = teso;
                    cx.notify();
                }
            });
            return Ok(None);
        };
        if store.confirmado()
            && store.perfil(&id).and_then(perfiles::teso_de).as_ref() == Some(&teso)
        {
            return Ok(None);
        }
        self.perfiles.update(cx, |store, cx| {
            cx.notify();
            if store.cambiar(Cambio::Teso(id, teso)) {
                return Ok(store.pendiente());
            }
            Err(store.mensaje.as_ref().map_or_else(
                || idioma::general::NO_SE_GUARDO.get(idioma).to_owned(),
                |(texto, _)| texto.clone(),
            ))
        })
    }

    /// Botones cambiados de un asiento: los de su perfil o, sin perfil, los del asiento.
    pub fn mapeo(&self, asiento: usize, cx: &App) -> SeatProfile {
        self.perfiles.read(cx).en_asiento(asiento).map_or_else(
            || self.theme_atmosphere.read(cx).seat_profile(asiento),
            perfiles::mapeo_de,
        )
    }

    pub fn cambiar_mapeo(
        &self,
        asiento: usize,
        teclado: bool,
        cambio: CambioBoton,
        cx: &mut App,
    ) {
        let idioma = self.idioma(cx);
        let store = self.perfiles.read(cx);
        // Lo que se cambiara ahora en el primer asiento quedaría tapado por su perfil.
        if store.carga == perfiles::Carga::Cargando {
            let aviso = store.impedimento(idioma).unwrap_or_default().to_owned();
            return self.session.update(cx, |session, cx| {
                session.notice = Some(aviso);
                cx.notify();
            });
        }
        let Some(id) = store.en_asiento(asiento).map(|p| p.id.clone()) else {
            return self.theme_atmosphere.update(cx, |theme, cx| {
                cambio.aplicar(theme.seat_profile_mut(asiento).remaps_mut(teclado));
                cx.notify();
            });
        };
        let error = self.perfiles.update(cx, |store, cx| {
            cx.notify();
            if store.cambiar(Cambio::Mapeo { id, teclado, cambio }) {
                None
            } else {
                store.mensaje.clone()
            }
        });
        if let Some((error, _)) = error {
            self.session.update(cx, |session, cx| {
                session.notice = Some(error);
                cx.notify();
            });
        }
    }

    pub fn unlink_seat(&self, seat: usize, cx: &mut App) {
        self.session.update(cx, |session, cx| {
            session.unlink(seat);
            cx.notify();
        });
    }

    pub fn selected_game<'a>(&self, cx: &'a App) -> Option<&'a GameCardModel> {
        let catalog = self.catalog.read(cx);
        let id = catalog.selected_game_id.as_deref()?;
        catalog.games.iter().find(|game| game.canonical_id == id).map(|game| &**game)
    }

    /// Jugadores que se muestran en el tablero y en la barra superior.
    pub fn players(&self, cx: &App) -> u8 {
        let max = self.selected_game(cx).and_then(GameCardModel::max_players);
        self.session.read(cx).players(max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_filters_by_query_and_source() {
        let mut catalog = CatalogStore::demo_seed();

        catalog.search_query = String::from("neon");
        assert_eq!(catalog.filtered_games().len(), 1);

        catalog.search_query.clear();
        catalog.active_store_filter = Some(GameSource::EpicGames);
        assert_eq!(catalog.filtered_games().len(), 1);
        assert_eq!(catalog.filtered_games()[0].title, "Starbound Tactics");
    }

    #[test]
    fn catalog_counts_sources_and_recent_games() {
        let catalog = CatalogStore::demo_seed();
        let counts = catalog.count_by_source();

        assert_eq!(
            counts
                .iter()
                .find(|(source, _)| *source == GameSource::Steam)
                .map(|(_, count)| *count),
            Some(1)
        );
        assert_eq!(catalog.recent_games(2).len(), 2);
    }

    #[test]
    fn session_defaults_are_compact_and_lan_disabled() {
        let mut session = SessionStore::default();

        assert!(!session.multi_mode);
        assert!(!session.lan_enabled);
        assert_eq!(session.player_count, 1);
        assert_eq!(session.seats.len(), 8);

        session.set_player_count(99);
        assert_eq!(session.player_count, 8);
    }

    #[test]
    fn the_board_moves_one_level_at_a_time() {
        use DockState::*;
        assert_eq!([Cerrado, Pequeno, Completo].map(DockState::raise), [Pequeno, Completo, Completo]);
        assert_eq!([Cerrado, Pequeno, Completo].map(DockState::lower), [Cerrado, Cerrado, Pequeno]);

        let mut session = SessionStore::default();
        session.show_dock();
        assert_eq!(session.dock, Pequeno);
        session.dock = Completo;
        session.show_dock();
        assert_eq!(session.dock, Completo);
    }

    #[test]
    fn players_start_alone_and_never_exceed_the_game() {
        let mut session = SessionStore::default();
        session.set_player_count(8);
        assert_eq!(session.players(None), 1);
        session.multi_mode = true;
        for (max, expected) in [(None, 8), (Some(4), 4), (Some(2), 2), (Some(1), 1), (Some(12), 8)] {
            assert_eq!(session.players(max), expected, "{max:?}");
        }
        assert!(session.group(None) && session.group(Some(2)) && !session.group(Some(1)));
    }

    #[test]
    fn the_board_opens_simple_alone_and_with_group_options_when_there_are_more() {
        let mut session = SessionStore::default();
        session.show_dock();
        assert!(!session.multi_mode && session.players(None) == 1);

        // Ya hay cuatro en la mesa: al abrir siguen las opciones de grupo.
        session.dock = DockState::Cerrado;
        session.multi_mode = true;
        session.set_player_count(4);
        session.show_dock();
        assert!(session.group(None) && session.players(None) == 4);
        assert!(!session.group(Some(1)));

        // Se fueron todos: vuelve a abrir en simple.
        session.dock = DockState::Cerrado;
        session.set_player_count(1);
        session.show_dock();
        assert!(!session.multi_mode);
    }

    #[test]
    fn card_widths_are_saved_and_wide_is_the_default() {
        let mut theme = ThemeAtmosphereStore::default();
        assert_eq!(theme.card_width, CardWidth::Ancho);
        for width in CardWidth::ALL {
            theme.card_width = width;
            let json = serde_json::to_string(&theme).unwrap();
            let read: ThemeAtmosphereStore = serde_json::from_str(&json).unwrap();
            assert_eq!(read.card_width, width);
        }
        let odd: ThemeAtmosphereStore =
            serde_json::from_str(r#"{"card_width":"Enorme","intensity_pct":7}"#).unwrap();
        assert_eq!((odd.card_width, odd.intensity_pct), (CardWidth::Ancho, 7));
    }

    #[test]
    fn audio_privacy_defaults_are_safe() {
        let audio = AudioPrivacyStore::with_defaults();

        assert!(audio.game_only_no_discord_echo);
        assert!(audio.privacy_curtain_alt_tab);
        assert_eq!(audio.volume_pct, 100);
        assert!(audio.available_outputs.is_empty());
    }

    #[test]
    fn theme_defaults_to_dark_mode_with_a_quiet_background() {
        let mut theme = ThemeAtmosphereStore::default();

        assert_eq!(theme.idioma, Idioma::En);
        assert!(theme.dark_mode);
        assert!(!theme.reduce_motion);
        assert!(!theme.animated_background);
        assert!(theme.fetch_store_covers);
        assert_eq!(theme.collection_style, CollectionStyle::Original);
        assert_eq!(theme.intensity_pct, 50);
        assert_eq!(theme.atmosphere, AmbienteId::RETRO_TV);
        assert_eq!(theme.dock_style, DockStyle::Mesa);
        assert_eq!(retro_level_label(theme.retro_lines_pct, Idioma::Es), "Intermedio");

        theme.set_intensity(255);
        assert_eq!(theme.intensity_pct, 100);
    }

    #[test]
    fn retro_tv_is_adjusted_only_by_its_lines() {
        let mut theme = ThemeAtmosphereStore {
            intensity_pct: 0,
            ..Default::default()
        };
        assert_eq!(theme.background_pct(), 100);
        let strengths = RETRO_LEVELS.map(|level| {
            theme.retro_lines_pct = level;
            theme.palette().estilo.textura_pct
        });
        assert_eq!((strengths[0], strengths[4]), (0, 100));
        assert!(strengths.is_sorted_by(|a, b| a < b));

        theme.atmosphere = AmbienteId::AURORA_BOREAL;
        assert_eq!(theme.background_pct(), 0);
        let plain = ThemePalette::for_preset(&theme.atmosphere, theme.dark_mode);
        assert_eq!(theme.palette(), plain);
    }

    #[test]
    fn the_background_and_the_interface_move_separately() {
        let mut theme = ThemeAtmosphereStore::default();
        // De fábrica el fondo está quieto y la interfaz se anima.
        assert!(theme.still_background(false) && !theme.reduce_motion);
        theme.animated_background = true;
        assert!(!theme.still_background(false));
        assert!(theme.still_background(true));
        theme.reduce_motion = true;
        assert!(theme.still_background(false));
    }

    #[test]
    fn demo_seed_includes_uninstalled_cloud_games() {
        let catalog = CatalogStore::demo_seed();
        let uninstalled = catalog.games.iter().filter(|g| !g.installed).count();
        assert!(uninstalled >= 2);
    }

    fn real_game(title: &str, source: GameSource) -> GameCardModel {
        let entry = tessel_core::scanners::unify_discovered_games(vec![DiscoveredGame {
            id: "steam-1".into(),
            title: title.into(),
            source,
            install_dir: "juegos/uno".into(),
            exe_path: None,
            steam_app_id: Some(1),
            cover_path: None,
            cover_url: None,
        }]);
        entry.into_iter().next().unwrap().into()
    }

    #[test]
    fn partidas_cortas_en_minutos() {
        let mut juego = real_game("Uno", GameSource::LocalCustom);
        for (segundos, texto) in [(5, "<1 min"), (900, "15 min"), (3599, "59 min"), (3600, "1 h")] {
            juego.hours_played = Some(segundos as f32 / 3600.);
            for idioma in Idioma::ALL {
                assert_eq!(juego.hours_label(idioma), texto);
            }
        }
    }

    #[test]
    fn real_games_never_inherit_sample_data() {
        let game = real_game("Valheim", GameSource::Steam);
        assert_eq!(game.canonical_id, "valheim");
        assert!(game.sample().is_none());
        assert_eq!(game.hours_label(Idioma::Es), "Sin registro");
        assert_eq!(game.last_played_label(Idioma::Es), "Sin registro");
        assert_eq!(game.players_label(Idioma::Es), "Sin verificar");
        assert_eq!(game.max_players(), None);
    }

    #[test]
    fn samples_only_live_in_the_demo_catalog() {
        assert!(CatalogStore::default().games.is_empty());
        let mut demo = CatalogStore::with_samples(Idioma::Es);
        assert_eq!(demo.games.len(), 14);
        assert_eq!(demo.games[0].hours_label(Idioma::Es), "64 h");

        let real = real_game("Celeste", GameSource::Steam);
        demo.finish_scan(vec![real.clone()], "Listo".into());
        demo.finish_scan(vec![real.clone()], "Listo".into());
        assert_eq!(demo.games.len(), 15);

        let mut catalog = CatalogStore::default();
        catalog.begin_scan(Idioma::Es);
        assert!(catalog.is_scanning && catalog.status_line.contains("Escaneando"));
        catalog.finish_scan(vec![real], "Listo".into());
        assert!(!catalog.is_scanning);
        assert_eq!(catalog.games.len(), 1);

        // Con otros dos detrás, solo el último lo da por terminado.
        catalog.begin_scan(Idioma::Es);
        catalog.scans_queued = 2;
        catalog.finish_scan(Vec::new(), "Listo".into());
        catalog.finish_scan(Vec::new(), "Listo".into());
        assert!(catalog.is_scanning && catalog.status_line.contains("Escaneando"));
        catalog.finish_scan(Vec::new(), "Listo".into());
        assert!(!catalog.is_scanning && catalog.status_line == "Listo");
    }

    #[test]
    fn search_ignores_case_and_accents() {
        let mut catalog = CatalogStore::default();
        catalog.games = vec![
            real_game("Pokémon Édition", GameSource::Steam).into(),
            real_game("Ōkami HD", GameSource::GogGalaxy).into(),
        ];
        for (query, found) in [("POKEMON", 1), ("  édi ", 1), ("okami", 1), ("I h", 1), ("HD", 1), ("hdx", 0), ("ñ", 1), ("zelda", 0), ("", 2)] {
            catalog.search_query = query.into();
            assert_eq!(catalog.visible_games(0).len(), found, "{query}");
        }
    }

    #[test]
    fn cover_errors_are_separate_from_launching() {
        let mut session = SessionStore::default();
        session.set_launch("a", LaunchState::Done, "Se lanzó".into(), false);
        let launched = session.last_launch.clone();
        session.finish_cover("a".into(), Some("no sirve".into()));
        assert_eq!(session.last_launch, launched);
        // La de otro juego no lo borra; la buena del mismo, sí.
        session.finish_cover("b".into(), None);
        assert!(session.cover_error.is_some());
        session.finish_cover("a".into(), None);
        assert!(session.cover_error.is_none() && session.last_launch == launched);

        session.finish_cover("a".into(), Some("no sirve".into()));
        session.clear_launch_unless(Some("a"));
        assert!(session.cover_error.is_some());
        session.clear_launch_unless(Some("b"));
        assert!(session.cover_error.is_none());
    }

    #[test]
    fn repeating_the_last_table_restores_its_mode() {
        let mut session = SessionStore::default();
        session.restore_table(4, true);
        assert_eq!((session.player_count, session.players(None)), (4, 4));
        // La última fue de una persona: el modo grupo de ahora no se queda.
        session.restore_table(1, false);
        assert!(!session.multi_mode && session.players(None) == 1);
    }

    #[test]
    fn a_late_word_about_the_windows_does_not_hide_a_question() {
        let mut session = SessionStore::default();
        session.set_launch("a", LaunchState::Warned, "¿Abrir?".into(), false);
        for ok in [false, true] {
            session.finish_arranging(Some("a"), "a", ok, "tarde".into());
            session.game_ended();
            assert_eq!(session.last_launch.as_ref().map(|launch| launch.message.as_str()), Some("¿Abrir?"));
        }
        // Al decir que sí ya es otro lanzamiento, y sus ventanas sí cuentan.
        session.set_launch("a", LaunchState::Pending, "Abriendo".into(), false);
        session.finish_arranging(Some("a"), "a", true, "listo".into());
        assert_eq!(session.last_launch.unwrap().state, LaunchState::Done);
    }

    #[test]
    fn launch_errors_belong_to_one_game() {
        let mut session = SessionStore::default();
        session.finish_launch(Some("a"), "a", false, "falló".into());
        let status = session.last_launch.clone().unwrap();
        assert_eq!(status.state, LaunchState::Failed);
        assert!(status.retry);

        session.clear_launch_unless(Some("a"));
        assert!(session.last_launch.is_some());
        session.clear_launch_unless(Some("b"));
        assert!(session.last_launch.is_none());

        session.finish_launch(Some("b"), "a", false, "tarde".into());
        assert!(session.last_launch.is_none());
    }
}
