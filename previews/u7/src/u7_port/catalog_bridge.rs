//! Deterministic test catalog bridge, active-seat compatibility evaluator,
//! pure in-memory Steam `.acf` manifest adapter, and safe per-profile launch
//! preferences (`ProfileLaunchPrefs`).
//!
//! Never reads the user's real Steam library, never accesses user files or
//! native file dialogs, and never injects into or modifies external processes.

use std::collections::HashSet;
use std::fmt;

/// Compatibility status shared identically between library game cards and the
/// session seat dock (`#17` parity).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum CompatStatus {
    Ready,
    Missing,
    #[default]
    Unknown,
}

impl CompatStatus {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ready => "Jugable ahora",
            Self::Missing => "Falta algo",
            Self::Unknown => "Sin verificar",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Ready => "Jugable",
            Self::Missing => "Falta algo",
            Self::Unknown => "Sin verif.",
        }
    }

    pub const fn compact_tag(self) -> &'static str {
        match self {
            Self::Ready => "OK",
            Self::Missing => "!",
            Self::Unknown => "?",
        }
    }

    pub const fn filter_key(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Missing => "missing",
            Self::Unknown => "unknown",
        }
    }
}

/// Deterministic compatibility evaluation result for a game under the current
/// active seat layout.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompatReport {
    pub status: CompatStatus,
    pub reason: String,
}

impl CompatReport {
    pub const fn label(&self) -> &'static str {
        self.status.label()
    }
}

/// Summary of the currently active player seats (`1..=8`) produced from the
/// seat dock state without baking game-specific keyboard restrictions.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActiveSeats {
    pub seat_count: u8,
    pub connected_controllers: u8,
    pub explicit_keyboard_seats: u8,
    pub auto_keyboard_seats: u8,
    pub other_issue_seats: u8,
}

impl Default for ActiveSeats {
    fn default() -> Self {
        Self::default_for_count(3)
    }
}

impl ActiveSeats {
    /// Constructs an active-seat summary matching `SeatState::default()` for
    /// `seat_count` in `1..=8`: P1 Mobile Connected, P2 Gamepad Disconnected,
    /// P3 Keyboard Connected, P4..P8 Auto Disconnected.
    pub fn default_for_count(seat_count: u8) -> Self {
        let count = seat_count.clamp(1, 8);
        let mut connected_controllers = 0u8;
        let mut explicit_keyboard_seats = 0u8;
        let mut other_issue_seats = 0u8;

        for seat in 0..count {
            match seat {
                0 => connected_controllers += 1,
                1 => other_issue_seats += 1,
                2 => explicit_keyboard_seats += 1,
                _ => other_issue_seats += 1,
            }
        }

        Self {
            seat_count: count,
            connected_controllers,
            explicit_keyboard_seats,
            auto_keyboard_seats: 0,
            other_issue_seats,
        }
    }

    pub fn new(
        seat_count: u8,
        connected_controllers: u8,
        explicit_keyboard_seats: u8,
        auto_keyboard_seats: u8,
        other_issue_seats: u8,
    ) -> Self {
        Self {
            seat_count: seat_count.clamp(1, 8),
            connected_controllers,
            explicit_keyboard_seats,
            auto_keyboard_seats,
            other_issue_seats,
        }
    }

    /// Convenience constructor where every active seat is connected and healthy.
    #[allow(dead_code)]
    pub fn all_ready(seat_count: u8, with_keyboard_seat: bool) -> Self {
        let count = seat_count.clamp(1, 8);
        let kbm = u8::from(with_keyboard_seat);
        Self {
            seat_count: count,
            connected_controllers: count.saturating_sub(kbm),
            explicit_keyboard_seats: kbm,
            auto_keyboard_seats: 0,
            other_issue_seats: 0,
        }
    }

    /// Adjusts `seat_count` proportionally when standalone model callers mutate
    /// `state.seats` outside the full shell frame loop.
    pub fn resized(&self, seat_count: u8) -> Self {
        let count = seat_count.clamp(1, 8);
        if self.seat_count == count {
            return self.clone();
        }
        Self::default_for_count(count)
    }
}

/// Game input and installation capabilities required to compute compatibility.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GameCompatSpec {
    pub id: String,
    pub title: String,
    pub installed: bool,
    pub max_players: u8,
    pub supports_kbm: bool,
    pub supports_gamepad: bool,
    pub unverified_multiplayer: bool,
}

impl GameCompatSpec {
    pub fn from_fixture(id: &str, title: &str, installed: bool, max_players: u8) -> Self {
        Self {
            id: id.to_owned(),
            title: title.to_owned(),
            installed,
            max_players: max_players.max(1),
            supports_kbm: id != "circuit-drift",
            supports_gamepad: !matches!(id, "starcraft-ii" | "minecraft-lan"),
            unverified_multiplayer: matches!(id, "deadlock" | "fortnite" | "diablo-iv"),
        }
    }
}

/// Evaluates game compatibility for the given active seats. Both library cards
/// and the session seat dock call this exact function so their visible states
/// always match.
pub fn evaluate_compatibility(spec: &GameCompatSpec, seats: &ActiveSeats) -> CompatReport {
    let count = seats.seat_count.clamp(1, 8);
    if !spec.installed {
        return CompatReport {
            status: CompatStatus::Missing,
            reason: "No instalado".to_owned(),
        };
    }
    if count > spec.max_players {
        return CompatReport {
            status: CompatStatus::Missing,
            reason: format!("Máx. {}P ({count} activos)", spec.max_players),
        };
    }
    if count > 1 && spec.unverified_multiplayer {
        return CompatReport {
            status: CompatStatus::Unknown,
            reason: "Multijugador sin verificar".to_owned(),
        };
    }

    let kbm_available = if spec.supports_kbm {
        (seats.explicit_keyboard_seats + seats.auto_keyboard_seats).min(1)
    } else {
        0
    };
    let required_controllers = count.saturating_sub(kbm_available);
    if required_controllers > 0 && !spec.supports_gamepad {
        return CompatReport {
            status: CompatStatus::Unknown,
            reason: "Solo teclado y ratón".to_owned(),
        };
    }

    let kbm_blocked = if spec.supports_kbm {
        0
    } else {
        seats
            .explicit_keyboard_seats
            .saturating_add(seats.auto_keyboard_seats)
    };
    if kbm_blocked > 0 {
        return CompatReport {
            status: CompatStatus::Missing,
            reason: "Requiere mando (sin teclado)".to_owned(),
        };
    }

    if seats.other_issue_seats > 0 {
        let label = if seats.other_issue_seats == 1 {
            "1 asiento por revisar".to_owned()
        } else {
            format!("{} asientos por revisar", seats.other_issue_seats)
        };
        return CompatReport {
            status: CompatStatus::Missing,
            reason: label,
        };
    }

    if required_controllers > seats.connected_controllers {
        let missing = required_controllers - seats.connected_controllers;
        let label = if missing == 1 {
            "Falta 1 mando".to_owned()
        } else {
            format!("Faltan {missing} mandos")
        };
        return CompatReport {
            status: CompatStatus::Missing,
            reason: label,
        };
    }

    CompatReport {
        status: CompatStatus::Ready,
        reason: format!("Listo para {count}P"),
    }
}

/// Installation state reported by an already-parsed Steam `.acf` manifest.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManifestInstallState {
    Installed,
    Incomplete,
    Unspecified,
}

impl ManifestInstallState {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Installed => "Instalado (según manifiesto)",
            Self::Incomplete => "Incompleto",
            Self::Unspecified => "No indicado",
        }
    }

    pub const fn is_installed(self) -> bool {
        matches!(self, Self::Installed)
    }
}

/// Already-parsed representation of a Steam `.acf` (`AppState`) manifest.
/// Kept completely decoupled from any filesystem reader or native file dialog.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParsedAcfManifest {
    pub app_id: String,
    pub title: String,
    pub state_flags: Option<u32>,
    pub install_dir: Option<String>,
    pub bytes_to_download: Option<u64>,
    pub bytes_staged: Option<u64>,
}

#[allow(dead_code)]
impl ParsedAcfManifest {
    pub fn new(
        app_id: impl Into<String>,
        title: impl Into<String>,
        state_flags: Option<u32>,
    ) -> Self {
        Self {
            app_id: app_id.into(),
            title: title.into(),
            state_flags,
            install_dir: None,
            bytes_to_download: None,
            bytes_staged: None,
        }
    }

    /// Maps Steam `StateFlags` (and pending download bytes when present) to
    /// the deterministic manifest installation state.
    pub fn install_state(&self) -> ManifestInstallState {
        match self.state_flags {
            None | Some(0) => {
                if self.bytes_to_download.is_some_and(|b| b > 0) {
                    ManifestInstallState::Incomplete
                } else {
                    ManifestInstallState::Unspecified
                }
            }
            Some(4) if self.bytes_to_download.unwrap_or(0) == 0 => {
                ManifestInstallState::Installed
            }
            Some(_) => ManifestInstallState::Incomplete,
        }
    }
}

/// Errors produced when validating or parsing an in-memory `.acf` manifest.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AcfError {
    InvalidAppId(String),
    EmptyTitle,
    MissingField(&'static str),
    MalformedKeyValues(&'static str),
    DuplicateAppId(String),
}

impl fmt::Display for AcfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidAppId(id) => write!(f, "app_id inválido: '{id}'"),
            Self::EmptyTitle => write!(f, "El título del manifiesto .acf está vacío"),
            Self::MissingField(field) => write!(f, "Falta el campo '{field}' en el manifiesto .acf"),
            Self::MalformedKeyValues(msg) => write!(f, "Manifiesto .acf mal formado: {msg}"),
            Self::DuplicateAppId(id) => write!(f, "Ya existe un juego con app_id {id}"),
        }
    }
}

impl std::error::Error for AcfError {}

/// Pure, in-memory Valve KeyValues `.acf` parser. Separated from any native
/// file dialog or filesystem access.
#[allow(dead_code)]
pub fn parse_acf_manifest(raw: &str) -> Result<ParsedAcfManifest, AcfError> {
    let tokens = tokenize_kv(raw)?;
    if tokens.is_empty() {
        return Err(AcfError::MalformedKeyValues("contenido vacío"));
    }

    let mut idx = 0usize;
    let mut depth = 0usize;
    let mut in_app_state = false;
    let mut app_id: Option<String> = None;
    let mut title: Option<String> = None;
    let mut state_flags: Option<u32> = None;
    let mut install_dir: Option<String> = None;
    let mut bytes_to_download: Option<u64> = None;
    let mut bytes_staged: Option<u64> = None;

    while idx < tokens.len() {
        match &tokens[idx] {
            KvToken::BraceOpen => {
                // Los objetos con clave consumen su llave junto a la clave.
                return Err(AcfError::MalformedKeyValues("llave de apertura sin clave"));
            }
            KvToken::BraceClose => {
                if depth == 0 {
                    return Err(AcfError::MalformedKeyValues("llave de cierre inesperada"));
                }
                depth -= 1;
                if depth == 0 {
                    in_app_state = false;
                }
                idx += 1;
            }
            KvToken::Str(key) => {
                if depth == 0 && tokens.get(idx + 1) == Some(&KvToken::BraceOpen) {
                    in_app_state = key.eq_ignore_ascii_case("AppState");
                    depth += 1;
                    idx += 2;
                    continue;
                }
                if tokens.get(idx + 1) == Some(&KvToken::BraceOpen) {
                    depth += 1;
                    idx += 2;
                    continue;
                }
                let Some(KvToken::Str(val)) = tokens.get(idx + 1) else {
                    return Err(AcfError::MalformedKeyValues("clave sin valor"));
                };
                if in_app_state && depth == 1 {
                    if key.eq_ignore_ascii_case("appid") {
                        app_id = Some(val.trim().to_owned());
                    } else if key.eq_ignore_ascii_case("name") {
                        title = Some(val.trim().to_owned());
                    } else if key.eq_ignore_ascii_case("StateFlags") {
                        state_flags = val.trim().parse::<u32>().ok();
                    } else if key.eq_ignore_ascii_case("installdir") {
                        let clean = val.trim();
                        if !clean.is_empty() {
                            install_dir = Some(clean.to_owned());
                        }
                    } else if key.eq_ignore_ascii_case("BytesToDownload") {
                        bytes_to_download = val.trim().parse::<u64>().ok();
                    } else if key.eq_ignore_ascii_case("BytesStaged") {
                        bytes_staged = val.trim().parse::<u64>().ok();
                    }
                }
                idx += 2;
            }
        }
    }

    if depth != 0 {
        return Err(AcfError::MalformedKeyValues("llave sin cerrar"));
    }

    let app_id = app_id.ok_or(AcfError::MissingField("appid"))?;
    let title = title.ok_or(AcfError::MissingField("name"))?;
    validate_acf_fields(&app_id, &title)?;

    Ok(ParsedAcfManifest {
        app_id,
        title,
        state_flags,
        install_dir,
        bytes_to_download,
        bytes_staged,
    })
}

fn validate_acf_fields(app_id: &str, title: &str) -> Result<(), AcfError> {
    let clean_id = app_id.trim();
    if clean_id.is_empty() || !clean_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(AcfError::InvalidAppId(app_id.to_owned()));
    }
    if title.trim().is_empty() {
        return Err(AcfError::EmptyTitle);
    }
    Ok(())
}

#[derive(Debug, Eq, PartialEq)]
enum KvToken {
    BraceOpen,
    BraceClose,
    Str(String),
}

fn tokenize_kv(raw: &str) -> Result<Vec<KvToken>, AcfError> {
    let mut out = Vec::new();
    let mut chars = raw.chars().peekable();
    while let Some(&ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
            continue;
        }
        if ch == '/' {
            chars.next();
            if chars.peek() == Some(&'/') {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
                continue;
            }
            return Err(AcfError::MalformedKeyValues("carácter '/' inesperado"));
        }
        if ch == '{' {
            chars.next();
            out.push(KvToken::BraceOpen);
            continue;
        }
        if ch == '}' {
            chars.next();
            out.push(KvToken::BraceClose);
            continue;
        }
        if ch == '"' {
            chars.next();
            let mut buf = String::new();
            let mut closed = false;
            while let Some(c) = chars.next() {
                if c == '\\' {
                    if let Some(esc) = chars.next() {
                        buf.push(esc);
                    } else {
                        return Err(AcfError::MalformedKeyValues("escape sin terminar"));
                    }
                } else if c == '"' {
                    closed = true;
                    break;
                } else {
                    buf.push(c);
                }
            }
            if !closed {
                return Err(AcfError::MalformedKeyValues("comilla sin cerrar"));
            }
            out.push(KvToken::Str(buf));
            continue;
        }
        let mut bare = String::new();
        while let Some(&c) = chars.peek() {
            if c.is_whitespace() || c == '{' || c == '}' || c == '"' {
                break;
            }
            bare.push(c);
            chars.next();
        }
        out.push(KvToken::Str(bare));
    }
    Ok(out)
}

/// Catalog entry managed by `CatalogBridge` (built-in deterministic fixture or
/// synthetic entry imported from an already-parsed `.acf` manifest).
#[allow(dead_code)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CatalogGame {
    pub id: String,
    pub app_id: Option<String>,
    pub title: String,
    pub genre: String,
    pub storefront: String,
    pub install_state: ManifestInstallState,
    pub max_players: u8,
    pub supports_kbm: bool,
    pub supports_gamepad: bool,
    pub unverified_multiplayer: bool,
    pub synthetic_acf: bool,
}

impl CatalogGame {
    pub fn compat_spec(&self) -> GameCompatSpec {
        GameCompatSpec {
            id: self.id.clone(),
            title: self.title.clone(),
            installed: self.install_state.is_installed(),
            max_players: self.max_players,
            supports_kbm: self.supports_kbm,
            supports_gamepad: self.supports_gamepad,
            unverified_multiplayer: self.unverified_multiplayer,
        }
    }

    pub fn evaluate(&self, seats: &ActiveSeats) -> CompatReport {
        evaluate_compatibility(&self.compat_spec(), seats)
    }
}

/// Deterministic test catalog bridging the 12 U7 fixture games and synthetic
/// Steam `.acf` entries.
#[derive(Clone, Debug)]
pub struct CatalogBridge {
    games: Vec<CatalogGame>,
}

impl Default for CatalogBridge {
    fn default() -> Self {
        let fixtures: &[(&str, &str, &str, &str, bool, u8)] = &[
            ("split-horizon", "Split Horizon", "Cooperativo", "Steam", true, 4),
            ("valheim", "Valheim", "Supervivencia", "Steam", true, 8),
            ("deadlock", "Deadlock", "Acción", "Steam", true, 6),
            ("fortnite", "Fortnite", "Acción", "Epic", true, 4),
            ("minecraft-lan", "Minecraft LAN", "Construcción", "Local", true, 8),
            ("deep-rock", "Deep Rock Galactic", "Cooperativo", "Steam", true, 4),
            ("cyberpunk", "Cyberpunk 2077", "Rol", "GOG", true, 1),
            ("overcooked", "Overcooked! 2", "Cooperativo", "Epic", true, 4),
            ("diablo-iv", "Diablo IV", "Rol", "Battle.net", true, 4),
            ("starcraft-ii", "StarCraft II", "Estrategia", "Battle.net", false, 8),
            ("witcher-3", "The Witcher 3", "Rol", "GOG", false, 1),
            ("circuit-drift", "Circuit Drift Local", "Carreras", "Local", true, 6),
        ];
        let games = fixtures
            .iter()
            .map(|&(id, title, genre, storefront, installed, max_players)| {
                let spec = GameCompatSpec::from_fixture(id, title, installed, max_players);
                CatalogGame {
                    id: id.to_owned(),
                    app_id: None,
                    title: title.to_owned(),
                    genre: genre.to_owned(),
                    storefront: storefront.to_owned(),
                    install_state: if installed {
                        ManifestInstallState::Installed
                    } else {
                        ManifestInstallState::Unspecified
                    },
                    max_players: spec.max_players,
                    supports_kbm: spec.supports_kbm,
                    supports_gamepad: spec.supports_gamepad,
                    unverified_multiplayer: spec.unverified_multiplayer,
                    synthetic_acf: false,
                }
            })
            .collect();
        Self { games }
    }
}

#[allow(dead_code)]
impl CatalogBridge {
    pub fn games(&self) -> &[CatalogGame] {
        &self.games
    }

    pub fn synthetic_games(&self) -> impl Iterator<Item = &CatalogGame> {
        self.games.iter().filter(|g| g.synthetic_acf)
    }

    /// Adds a synthetic game from an already-parsed Steam `.acf` manifest
    /// without touching disk or invoking a native dialog.
    pub fn add_from_parsed_acf(
        &mut self,
        manifest: ParsedAcfManifest,
    ) -> Result<&CatalogGame, AcfError> {
        let app_id = manifest.app_id.trim().to_owned();
        let title = manifest.title.trim().to_owned();
        validate_acf_fields(&app_id, &title)?;

        if self
            .games
            .iter()
            .any(|g| g.app_id.as_deref() == Some(app_id.as_str()))
        {
            return Err(AcfError::DuplicateAppId(app_id));
        }

        let install_state = manifest.install_state();
        let entry = CatalogGame {
            id: format!("steam-acf-{app_id}"),
            app_id: Some(app_id),
            title,
            genre: "Manifiesto Steam".to_owned(),
            storefront: "Steam".to_owned(),
            install_state,
            max_players: 4,
            supports_kbm: true,
            supports_gamepad: true,
            unverified_multiplayer: false,
            synthetic_acf: true,
        };
        self.games.push(entry);
        Ok(self.games.last().expect("pushed synthetic acf game"))
    }

    /// Convenience helper combining the pure in-memory parser and
    /// `add_from_parsed_acf`.
    pub fn add_from_acf_str(&mut self, raw: &str) -> Result<&CatalogGame, AcfError> {
        let parsed = parse_acf_manifest(raw)?;
        self.add_from_parsed_acf(parsed)
    }

    pub fn evaluate_for(&self, game_id: &str, seats: &ActiveSeats) -> Option<CompatReport> {
        self.games
            .iter()
            .find(|g| g.id == game_id)
            .map(|g| g.evaluate(seats))
    }

    pub fn check_invariants(&self) -> Result<(), String> {
        let mut ids = HashSet::new();
        for g in &self.games {
            if g.id.is_empty() || g.title.is_empty() {
                return Err("Entrada vacía en catálogo de prueba".to_owned());
            }
            if !ids.insert(g.id.as_str()) {
                return Err(format!("ID duplicado en catálogo: {}", g.id));
            }
        }
        Ok(())
    }
}

/// Preferred display resolution stored per session profile (legitimate launch
/// metadata; zero intervention in external processes).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ResolutionPref {
    #[default]
    Auto,
    Hd720,
    Fhd1080,
    Qhd1440,
    Uhd4k,
}

impl ResolutionPref {
    pub const ALL: [Self; 5] = [
        Self::Auto,
        Self::Hd720,
        Self::Fhd1080,
        Self::Qhd1440,
        Self::Uhd4k,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Automática",
            Self::Hd720 => "1280×720",
            Self::Fhd1080 => "1920×1080",
            Self::Qhd1440 => "2560×1440",
            Self::Uhd4k => "3840×2160",
        }
    }

    #[allow(dead_code)]
    pub const fn dimensions(self) -> Option<(u16, u16)> {
        match self {
            Self::Auto => None,
            Self::Hd720 => Some((1280, 720)),
            Self::Fhd1080 => Some((1920, 1080)),
            Self::Qhd1440 => Some((2560, 1440)),
            Self::Uhd4k => Some((3840, 2160)),
        }
    }
}

/// Target frame rate cap stored per session profile.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FpsCap {
    Fps30,
    #[default]
    Fps60,
    Fps120,
    Fps144,
    Uncapped,
}

impl FpsCap {
    pub const ALL: [Self; 5] = [
        Self::Fps30,
        Self::Fps60,
        Self::Fps120,
        Self::Fps144,
        Self::Uncapped,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Fps30 => "30 FPS",
            Self::Fps60 => "60 FPS",
            Self::Fps120 => "120 FPS",
            Self::Fps144 => "144 FPS",
            Self::Uncapped => "Sin límite",
        }
    }

    #[allow(dead_code)]
    pub const fn fps(self) -> Option<u16> {
        match self {
            Self::Fps30 => Some(30),
            Self::Fps60 => Some(60),
            Self::Fps120 => Some(120),
            Self::Fps144 => Some(144),
            Self::Uncapped => None,
        }
    }
}

/// Preferred controller glyph / button layout stored per profile.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GamepadLayout {
    #[default]
    Auto,
    Xbox,
    PlayStation,
    Nintendo,
    Generic,
}

impl GamepadLayout {
    pub const ALL: [Self; 5] = [
        Self::Auto,
        Self::Xbox,
        Self::PlayStation,
        Self::Nintendo,
        Self::Generic,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Automático",
            Self::Xbox => "Xbox",
            Self::PlayStation => "PlayStation",
            Self::Nintendo => "Nintendo",
            Self::Generic => "Genérico",
        }
    }
}

/// Preferred game/session language stored per profile.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LaunchLanguage {
    #[default]
    System,
    Spanish,
    English,
    Portuguese,
    French,
}

impl LaunchLanguage {
    pub const ALL: [Self; 5] = [
        Self::System,
        Self::Spanish,
        Self::English,
        Self::Portuguese,
        Self::French,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::System => "Sistema",
            Self::Spanish => "Español",
            Self::English => "English",
            Self::Portuguese => "Português",
            Self::French => "Français",
        }
    }

    #[allow(dead_code)]
    pub const fn code(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Spanish => "es",
            Self::English => "en",
            Self::Portuguese => "pt",
            Self::French => "fr",
        }
    }
}

/// Legitimate per-profile launch preferences (`#16` safe delta): preferred
/// resolution, target FPS, controller layout, and language. Stored strictly in
/// memory/profile data with zero intervention in external processes.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ProfileLaunchPrefs {
    pub resolution: ResolutionPref,
    pub target_fps: FpsCap,
    pub gamepad_layout: GamepadLayout,
    pub language: LaunchLanguage,
}

impl ProfileLaunchPrefs {
    pub fn summary(&self) -> String {
        format!(
            "{} · {} · {} · {}",
            self.resolution.label(),
            self.target_fps.label(),
            self.gamepad_layout.label(),
            self.language.label()
        )
    }

    pub fn diff_entries(&self, next: &Self) -> Vec<(&'static str, String, String)> {
        let mut out = Vec::new();
        if self.resolution != next.resolution {
            out.push((
                "Resolución preferida",
                self.resolution.label().to_owned(),
                next.resolution.label().to_owned(),
            ));
        }
        if self.target_fps != next.target_fps {
            out.push((
                "FPS objetivo",
                self.target_fps.label().to_owned(),
                next.target_fps.label().to_owned(),
            ));
        }
        if self.gamepad_layout != next.gamepad_layout {
            out.push((
                "Layout de mando",
                self.gamepad_layout.label().to_owned(),
                next.gamepad_layout.label().to_owned(),
            ));
        }
        if self.language != next.language {
            out.push((
                "Idioma",
                self.language.label().to_owned(),
                next.language.label().to_owned(),
            ));
        }
        out
    }

    #[allow(dead_code)]
    pub const fn touches_external_processes(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_catalog_has_twelve_unique_fixtures() {
        let bridge = CatalogBridge::default();
        bridge.check_invariants().unwrap();
        assert_eq!(bridge.games().len(), 12);
        assert_eq!(bridge.synthetic_games().count(), 0);
        assert_eq!(bridge.games()[0].id, "split-horizon");
        assert_eq!(bridge.games()[0].title, "Split Horizon");
    }

    #[test]
    fn compatibility_matches_across_card_and_dock_for_active_seats() {
        let bridge = CatalogBridge::default();

        // Default 3-seat dock has P2 disconnected -> installed coop games show Missing.
        let default_3p = ActiveSeats::default_for_count(3);
        let split_default = bridge.evaluate_for("split-horizon", &default_3p).unwrap();
        assert_eq!(split_default.status, CompatStatus::Missing);
        assert_eq!(split_default.label(), "Falta algo");
        assert_eq!(split_default.status.short_label(), "Falta algo");
        assert_eq!(split_default.status.compact_tag(), "!");
        assert_eq!(split_default.status.filter_key(), "missing");

        // Resized helper matches default_for_count and preserves healthy counts when unchanged.
        assert_eq!(default_3p.resized(3), default_3p);
        assert_eq!(default_3p.resized(1), ActiveSeats::default_for_count(1));

        // Healthy 3P setup (1 keyboard + 2 controllers): coop is Ready, 1P is Missing,
        // unverified coop is Unknown, KBM-only is Unknown, gamepad-only is Missing.
        let ready_3p = ActiveSeats::all_ready(3, true);
        let split_ready = bridge.evaluate_for("split-horizon", &ready_3p).unwrap();
        assert_eq!(split_ready.status, CompatStatus::Ready);
        assert_eq!(split_ready.label(), "Jugable ahora");
        assert_eq!(split_ready.status.short_label(), "Jugable");
        assert_eq!(split_ready.status.compact_tag(), "OK");
        assert_eq!(split_ready.status.filter_key(), "ready");

        // Evaluating directly via GameCompatSpec produces the exact same CompatReport.
        let spec = GameCompatSpec::from_fixture("split-horizon", "Split Horizon", true, 4);
        assert_eq!(evaluate_compatibility(&spec, &ready_3p), split_ready);

        let cp = bridge.evaluate_for("cyberpunk", &ready_3p).unwrap();
        assert_eq!(cp.status, CompatStatus::Missing);
        assert!(cp.reason.contains("Máx. 1P"));

        let deadlock = bridge.evaluate_for("deadlock", &ready_3p).unwrap();
        assert_eq!(deadlock.status, CompatStatus::Unknown);
        assert_eq!(deadlock.label(), "Sin verificar");
        assert_eq!(deadlock.status.short_label(), "Sin verif.");
        assert_eq!(deadlock.status.compact_tag(), "?");
        assert_eq!(deadlock.status.filter_key(), "unknown");

        let mc = bridge.evaluate_for("minecraft-lan", &ready_3p).unwrap();
        assert_eq!(mc.status, CompatStatus::Unknown);
        assert_eq!(mc.reason, "Solo teclado y ratón");

        let drift_kbm = bridge.evaluate_for("circuit-drift", &ready_3p).unwrap();
        assert_eq!(drift_kbm.status, CompatStatus::Missing);
        assert!(drift_kbm.reason.contains("Requiere mando"));

        // Removing the keyboard seat and supplying 3 controllers makes circuit-drift Ready.
        let ready_3pads = ActiveSeats::all_ready(3, false);
        assert_eq!(
            bridge.evaluate_for("circuit-drift", &ready_3pads).unwrap().status,
            CompatStatus::Ready
        );

        // Missing controllers (e.g. 4P with only 2 controllers + 1 keyboard) reports exact deficit.
        let short_pads = ActiveSeats::new(4, 2, 1, 0, 0);
        let short_rep = bridge.evaluate_for("valheim", &short_pads).unwrap();
        assert_eq!(short_rep.status, CompatStatus::Missing);
        assert_eq!(short_rep.reason, "Falta 1 mando");

        let two_short = ActiveSeats::new(4, 1, 1, 0, 0);
        assert_eq!(
            bridge.evaluate_for("valheim", &two_short).unwrap().reason,
            "Faltan 2 mandos"
        );

        // Uninstalled fixture stays Missing regardless of healthy seats.
        assert_eq!(
            bridge.evaluate_for("witcher-3", &ready_3pads).unwrap().reason,
            "No instalado"
        );
    }

    #[test]
    fn parsed_acf_manifest_adds_synthetic_game_with_install_states() {
        let mut bridge = CatalogBridge::default();

        // 1. Installed (StateFlags = 4, BytesToDownload = 0)
        let raw_installed = r#"
        "AppState"
        {
            "appid"     "892970"
            "name"      "Valheim Test Fixture"
            "StateFlags" "4"
            "installdir" "Valheim"
            "BytesToDownload" "0"
            "UserConfig"
            {
                "name" "NestedNameShouldNotOverwrite"
            }
        }
        "#;
        let added = bridge.add_from_acf_str(raw_installed).unwrap();
        assert_eq!(added.id, "steam-acf-892970");
        assert_eq!(added.app_id.as_deref(), Some("892970"));
        assert_eq!(added.title, "Valheim Test Fixture");
        assert_eq!(
            added.install_state.label(),
            "Instalado (según manifiesto)"
        );
        assert!(added.synthetic_acf);

        // 2. Incomplete (StateFlags = 1026 or pending bytes)
        let incomplete = ParsedAcfManifest {
            app_id: "548430".to_owned(),
            title: "Deep Rock Test".to_owned(),
            state_flags: Some(1026),
            install_dir: Some("DRG".to_owned()),
            bytes_to_download: Some(1_048_576),
            bytes_staged: Some(512_000),
        };
        assert_eq!(incomplete.install_state(), ManifestInstallState::Incomplete);
        assert_eq!(incomplete.install_state().label(), "Incompleto");
        let added_inc = bridge.add_from_parsed_acf(incomplete).unwrap();
        assert_eq!(added_inc.install_state, ManifestInstallState::Incomplete);
        assert_eq!(
            added_inc.evaluate(&ActiveSeats::all_ready(2, true)).status,
            CompatStatus::Missing
        );

        // 3. Unspecified (no StateFlags)
        let unspecified = ParsedAcfManifest::new("440", "Team Fortress Test", None);
        assert_eq!(
            unspecified.install_state(),
            ManifestInstallState::Unspecified
        );
        assert_eq!(unspecified.install_state().label(), "No indicado");
        bridge.add_from_parsed_acf(unspecified).unwrap();

        assert_eq!(bridge.synthetic_games().count(), 3);
        bridge.check_invariants().unwrap();

        // Duplicate app_id and invalid manifests are rejected cleanly.
        assert_eq!(
            bridge.add_from_parsed_acf(ParsedAcfManifest::new("892970", "Dup", Some(4))),
            Err(AcfError::DuplicateAppId("892970".to_owned()))
        );
        assert_eq!(
            bridge.add_from_parsed_acf(ParsedAcfManifest::new("abc", "Bad", Some(4))),
            Err(AcfError::InvalidAppId("abc".to_owned()))
        );
        assert_eq!(
            bridge.add_from_parsed_acf(ParsedAcfManifest::new("100", "   ", Some(4))),
            Err(AcfError::EmptyTitle)
        );
        assert!(matches!(
            parse_acf_manifest(r#""AppState" { "name" "NoId" }"#),
            Err(AcfError::MissingField("appid"))
        ));
        assert!(matches!(
            parse_acf_manifest(r#""AppState" { "appid" "123""#),
            Err(AcfError::MalformedKeyValues(_))
        ));
        for unkeyed in [
            r#""AppState" { "appid" "730" "name" "Demo" {} }"#,
            r#"{ "AppState" { "appid" "730" "name" "Demo" } }"#,
        ] {
            assert_eq!(
                parse_acf_manifest(unkeyed),
                Err(AcfError::MalformedKeyValues("llave de apertura sin clave"))
            );
        }
    }

    #[test]
    fn profile_launch_prefs_cover_safe_delta_and_diffs() {
        let base = ProfileLaunchPrefs::default();
        assert!(!base.touches_external_processes());
        assert_eq!(base.resolution.dimensions(), None);
        assert_eq!(ResolutionPref::Fhd1080.dimensions(), Some((1920, 1080)));
        assert_eq!(base.target_fps.fps(), Some(60));
        assert_eq!(FpsCap::Uncapped.fps(), None);
        assert_eq!(base.language.code(), "system");
        assert_eq!(LaunchLanguage::Spanish.code(), "es");
        assert_eq!(ResolutionPref::ALL.len(), 5);
        assert_eq!(FpsCap::ALL.len(), 5);
        assert_eq!(GamepadLayout::ALL.len(), 5);
        assert_eq!(LaunchLanguage::ALL.len(), 5);

        let mut custom = base.clone();
        custom.resolution = ResolutionPref::Qhd1440;
        custom.target_fps = FpsCap::Fps120;
        custom.gamepad_layout = GamepadLayout::PlayStation;
        custom.language = LaunchLanguage::Spanish;

        assert_eq!(
            custom.summary(),
            "2560×1440 · 120 FPS · PlayStation · Español"
        );
        let diffs = base.diff_entries(&custom);
        assert_eq!(diffs.len(), 4);
        assert_eq!(diffs[0].0, "Resolución preferida");
        assert_eq!(diffs[1].0, "FPS objetivo");
        assert_eq!(diffs[2].0, "Layout de mando");
        assert_eq!(diffs[3].0, "Idioma");
    }
}
