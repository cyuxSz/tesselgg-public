//! Per-seat configuration, reconnection simulation, split-screen preview,
//! named session profiles, and diff view for the U7 shell.
use crate::{
    atmosphere::Palette,
    icons,
    model::{
        State,
        catalog_bridge::{
            ActiveSeats, CompatReport, CompatStatus, FpsCap, GamepadLayout, LaunchLanguage,
            ProfileLaunchPrefs, ResolutionPref,
        },
    },
    view,
};
use eframe::egui::{
    self, Align, Align2, Button, Color32, CornerRadius, FontId, Frame, Id, Layout, Pos2, Rect,
    RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::time::Duration;

pub const MIN_SEATS: u8 = 1;
pub const MAX_SEATS: u8 = 8;
pub const MODES: [&str; 3] = [
    "Pantalla dividida",
    "Multi-instancia aislada",
    "Un jugador",
];

pub const AVATAR_LABELS: [&str; 8] = [
    "Perfil",
    "Robot",
    "Gato",
    "Rayo",
    "Fantasma",
    "Estrella",
    "Montaña",
    "Luna",
];

pub const AVATAR_COLORS: [Color32; 8] = [
    Color32::from_rgb(234, 117, 79),
    Color32::from_rgb(110, 171, 237),
    Color32::from_rgb(76, 201, 164),
    Color32::from_rgb(214, 166, 84),
    Color32::from_rgb(176, 151, 227),
    Color32::from_rgb(228, 137, 167),
    Color32::from_rgb(129, 184, 97),
    Color32::from_rgb(115, 201, 214),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SeatDevice {
    #[default]
    Auto,
    Keyboard,
    Gamepad,
    Mobile,
    JoyCon,
}

impl SeatDevice {
    pub const ALL: [Self; 5] = [
        Self::Auto,
        Self::Keyboard,
        Self::Gamepad,
        Self::Mobile,
        Self::JoyCon,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Automático",
            Self::Keyboard => "Teclado y ratón",
            Self::Gamepad => "Mando",
            Self::Mobile => "Teléfono",
            Self::JoyCon => "Joy-Con",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Keyboard => "Teclado",
            Self::Gamepad => "Mando",
            Self::Mobile => "Teléfono",
            Self::JoyCon => "Joy-Con",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ConnectionState {
    #[default]
    Connected,
    Disconnected,
    Reconnecting,
}

impl ConnectionState {
    pub const ALL: [Self; 3] = [Self::Connected, Self::Disconnected, Self::Reconnecting];

    pub fn label(self) -> &'static str {
        match self {
            Self::Connected => "Conectado",
            Self::Disconnected => "Desconectado",
            Self::Reconnecting => "Reconectando",
        }
    }

    pub fn color(self, pal: &Palette) -> Color32 {
        match self {
            Self::Connected => pal.ok,
            Self::Disconnected => pal.danger,
            Self::Reconnecting => pal.warn,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PadBinding {
    pub index: u8,
    pub name: String,
}

impl PadBinding {
    pub fn short_label(&self) -> String {
        format!("M{}", self.index + 1)
    }

    pub fn display_label(&self) -> String {
        format!("Mando {} ({})", self.index + 1, self.name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeatConfig {
    pub name: String,
    pub avatar: usize,
    pub device: SeatDevice,
    pub binding: Option<PadBinding>,
    pub connection: ConnectionState,
}

impl SeatConfig {
    pub fn default_for(seat: usize) -> Self {
        let (device, connection) = match seat {
            0 => (SeatDevice::Mobile, ConnectionState::Connected),
            1 => (SeatDevice::Gamepad, ConnectionState::Disconnected),
            2 => (SeatDevice::Keyboard, ConnectionState::Connected),
            _ => (SeatDevice::Auto, ConnectionState::Disconnected),
        };
        Self {
            name: AVATAR_LABELS[seat % AVATAR_LABELS.len()].to_owned(),
            avatar: seat % AVATAR_LABELS.len(),
            device,
            binding: None,
            connection,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectiveSeat {
    pub seat: usize,
    pub effective_device: SeatDevice,
    pub pad_index: Option<u8>,
    pub connection: ConnectionState,
    pub problem: Option<&'static str>,
}

impl EffectiveSeat {
    pub fn badge_text(&self, config: &SeatConfig) -> String {
        if let Some(problem) = self.problem {
            let _ = problem;
            if self.connection == ConnectionState::Reconnecting {
                return "Reconect.".to_owned();
            }
            return "Revisar".to_owned();
        }
        if let Some(idx) = self.pad_index {
            return format!("M{}", idx + 1);
        }
        match self.effective_device {
            SeatDevice::Keyboard => "Teclado".to_owned(),
            SeatDevice::Mobile => config.device.short().to_owned(),
            other => other.short().to_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionSnapshot {
    pub game_id: String,
    pub game_title: String,
    pub seats: u8,
    pub host: bool,
    pub ram: u8,
    pub cpu: u8,
    pub mode: usize,
    pub launch_prefs: ProfileLaunchPrefs,
    pub configs: Vec<SeatConfig>,
    pub effective: Vec<EffectiveSeat>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionProfile {
    pub id: u64,
    pub name: String,
    pub seats: u8,
    pub host: bool,
    pub ram: u8,
    pub cpu: u8,
    pub mode: usize,
    pub launch_prefs: ProfileLaunchPrefs,
    pub configs: Vec<SeatConfig>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffEntry {
    pub label: String,
    pub before: String,
    pub after: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionDiff {
    pub players: Vec<DiffEntry>,
    pub devices: Vec<DiffEntry>,
    pub options: Vec<DiffEntry>,
}

impl SessionDiff {
    pub fn total(&self) -> usize {
        self.players.len() + self.devices.len() + self.options.len()
    }
}

#[derive(Clone, Debug)]
pub struct SeatEditorState {
    pub seat: usize,
    pub sequential: bool,
    pub draft_name: String,
    pub draft_avatar: usize,
    pub draft_device: SeatDevice,
    pub draft_binding: Option<PadBinding>,
    pub draft_connection: ConnectionState,
    pub listening: bool,
    pub error: String,
}

#[derive(Clone, Debug)]
pub struct SeatState {
    pub configs: Vec<SeatConfig>,
    pub connected_pads: Vec<PadBinding>,
    pub profiles: Vec<SessionProfile>,
    pub next_profile_id: u64,
    pub profile_name_input: String,
    pub profiles_feedback: String,
    pub confirm_delete_id: Option<u64>,
    pub last_snapshot: Option<SessionSnapshot>,
    pub editor: Option<SeatEditorState>,
    pub pad_highlight_until: [f64; 8],
    pub split_selected_seat: Option<usize>,
    pub split_live_msg: String,
    pub sofa_mode: bool,
    pub launch_prefs: ProfileLaunchPrefs,
    /// Último `State::device_linked` atendido, para reaccionar solo a sus cambios.
    pub legacy_linked: bool,
}

impl Default for SeatState {
    fn default() -> Self {
        Self {
            configs: (0..usize::from(MAX_SEATS))
                .map(SeatConfig::default_for)
                .collect(),
            connected_pads: Vec::new(),
            profiles: Vec::new(),
            next_profile_id: 1,
            profile_name_input: String::new(),
            profiles_feedback: String::new(),
            confirm_delete_id: None,
            last_snapshot: None,
            editor: None,
            pad_highlight_until: [0.0; 8],
            split_selected_seat: Some(0),
            split_live_msg: String::new(),
            sofa_mode: false,
            launch_prefs: ProfileLaunchPrefs::default(),
            legacy_linked: false,
        }
    }
}

impl SeatState {
    /// Syncs seat 2 (P2) when `state.device_linked` is toggled externally.
    pub fn sync_legacy_link(&mut self, device_linked: bool) {
        let changed = device_linked != self.legacy_linked;
        self.legacy_linked = device_linked;
        if let Some(p2) = self
            .configs
            .get_mut(1)
            .filter(|p2| p2.device == SeatDevice::Gamepad)
        {
            let connected = p2.connection == ConnectionState::Connected;
            if device_linked && p2.binding.is_none() && (changed || connected) {
                let pad = PadBinding {
                    index: 0,
                    name: "Mando demo".to_owned(),
                };
                if !self.connected_pads.iter().any(|p| p.index == pad.index) {
                    self.connected_pads.push(pad.clone());
                }
                p2.binding = Some(pad);
                p2.connection = ConnectionState::Connected;
            } else if changed && !device_linked && connected {
                self.set_seat_connection(1, ConnectionState::Disconnected);
            }
        }
    }

    pub fn active_pad_count(&self, seat_count: u8) -> usize {
        self.resolve(seat_count, false)
            .iter()
            .filter(|e| e.pad_index.is_some() && e.connection == ConnectionState::Connected)
            .count()
    }

    pub fn resolve(&self, seat_count: u8, requires_gamepad: bool) -> Vec<EffectiveSeat> {
        resolve_assignments(seat_count, &self.configs, &self.connected_pads, requires_gamepad)
    }

    pub fn needs_attention(&self, seat_count: u8, requires_gamepad: bool) -> bool {
        self.resolve(seat_count, requires_gamepad)
            .iter()
            .any(|e| e.problem.is_some() || e.connection != ConnectionState::Connected)
    }

    pub fn to_active_seats(&self, seat_count: u8) -> ActiveSeats {
        let count = seat_count.clamp(MIN_SEATS, MAX_SEATS);
        let resolved = self.resolve(count, false);
        let mut connected_controllers = 0u8;
        let mut explicit_keyboard_seats = 0u8;
        let mut auto_keyboard_seats = 0u8;
        let mut other_issue_seats = 0u8;

        for (idx, eff) in resolved.iter().enumerate() {
            let cfg = &self.configs[idx];
            if eff.problem.is_some() || eff.connection != ConnectionState::Connected {
                other_issue_seats = other_issue_seats.saturating_add(1);
            } else if eff.effective_device == SeatDevice::Keyboard {
                if cfg.device == SeatDevice::Keyboard {
                    explicit_keyboard_seats = explicit_keyboard_seats.saturating_add(1);
                } else {
                    auto_keyboard_seats = auto_keyboard_seats.saturating_add(1);
                }
            } else {
                connected_controllers = connected_controllers.saturating_add(1);
            }
        }

        ActiveSeats::new(
            count,
            connected_controllers,
            explicit_keyboard_seats,
            auto_keyboard_seats,
            other_issue_seats,
        )
    }

    pub fn compat_for_selected(&self, s: &State) -> Option<CompatReport> {
        let active = self.to_active_seats(s.seats);
        s.games
            .get(s.selected)
            .map(|g| g.compat_report(&active, s.collection))
    }

    pub fn snapshot(&self, s: &State, host: bool, ram: u8, cpu: u8, mode: usize) -> SessionSnapshot {
        let game = s.games.get(s.selected);
        let requires_gamepad = game.is_some_and(|g| !g.compat_spec(s.collection).supports_kbm);
        let count = s.seats.clamp(MIN_SEATS, MAX_SEATS);
        SessionSnapshot {
            game_id: game.map(|g| g.id.to_owned()).unwrap_or_default(),
            game_title: game.map(|g| g.title.to_owned()).unwrap_or_default(),
            seats: count,
            host,
            ram,
            cpu,
            mode,
            launch_prefs: self.launch_prefs.clone(),
            configs: self.configs.iter().take(usize::from(count)).cloned().collect(),
            effective: self.resolve(count, requires_gamepad),
        }
    }

    pub fn open_editor(&mut self, seat: usize, sequential: bool) {
        let idx = seat.min(self.configs.len().saturating_sub(1));
        let cfg = &self.configs[idx];
        self.editor = Some(SeatEditorState {
            seat: idx,
            sequential,
            draft_name: cfg.name.clone(),
            draft_avatar: cfg.avatar,
            draft_device: cfg.device,
            draft_binding: cfg.binding.clone(),
            draft_connection: cfg.connection,
            listening: false,
            error: String::new(),
        });
    }

    /// Propone el siguiente mando virtual libre; se registra al guardar el asiento.
    pub fn link_simulated_pad(&self, seat: usize) -> PadBinding {
        let mut next_index = 0u8;
        while self
            .configs
            .iter()
            .enumerate()
            .any(|(i, c)| i != seat && c.binding.as_ref().is_some_and(|b| b.index == next_index))
        {
            next_index = next_index.saturating_add(1);
        }
        PadBinding {
            index: next_index,
            name: format!("Mando virtual {}", next_index + 1),
        }
    }

    /// Ajusta la conexión de los asientos restaurados a los mandos presentes ahora.
    fn reconcile_restored_seats(&mut self) {
        for cfg in &mut self.configs {
            let Some(binding) = &cfg.binding else {
                continue;
            };
            if self.connected_pads.iter().any(|p| p.index == binding.index) {
                cfg.connection = ConnectionState::Connected;
            } else if cfg.connection == ConnectionState::Connected {
                cfg.connection = ConnectionState::Disconnected;
            }
        }
        self.legacy_linked = self
            .configs
            .get(1)
            .is_some_and(|p2| p2.connection == ConnectionState::Connected);
    }

    pub fn set_seat_connection(&mut self, seat: usize, state: ConnectionState) {
        if let Some(cfg) = self.configs.get_mut(seat) {
            cfg.connection = state;
            if let Some(binding) = &cfg.binding {
                match state {
                    ConnectionState::Connected => {
                        if !self.connected_pads.iter().any(|p| p.index == binding.index) {
                            self.connected_pads.push(binding.clone());
                            self.connected_pads.sort_by_key(|p| p.index);
                        }
                    }
                    ConnectionState::Disconnected | ConnectionState::Reconnecting => {
                        self.connected_pads.retain(|p| p.index != binding.index);
                    }
                }
            }
        }
    }

    /// Hook ready for real gamepad polling (XInput/gilrs/etc.).
    /// Each tuple contains a detected pad and whether a button/axis signal is active.
    #[allow(dead_code)]
    pub fn apply_pad_poll(&mut self, now: f64, polled: Vec<(PadBinding, bool)>) {
        let previous = std::mem::take(&mut self.connected_pads);
        for (pad, active) in polled {
            self.connected_pads.push(pad.clone());
            if let Some(seat_idx) = self
                .configs
                .iter()
                .position(|c| c.binding.as_ref().is_some_and(|b| b.index == pad.index))
            {
                let was_present = previous.iter().any(|p| p.index == pad.index);
                self.configs[seat_idx].connection = ConnectionState::Connected;
                if active || !was_present {
                    self.trigger_signal(seat_idx, now);
                }
            }
        }
        for (seat_idx, cfg) in self.configs.iter_mut().enumerate() {
            if cfg.device == SeatDevice::Gamepad {
                if let Some(binding) = &cfg.binding {
                    let still_connected = self.connected_pads.iter().any(|p| p.index == binding.index);
                    if !still_connected && cfg.connection == ConnectionState::Connected {
                        cfg.connection = ConnectionState::Reconnecting;
                        self.split_live_msg = format!(
                            "P{} · Mando {} desconectado. Reconectando…",
                            seat_idx + 1,
                            binding.index + 1
                        );
                    }
                }
            }
        }
    }

    pub fn trigger_signal(&mut self, seat: usize, now: f64) {
        if seat < self.pad_highlight_until.len() {
            self.pad_highlight_until[seat] = now + 1.4;
            self.split_selected_seat = Some(seat);
            let cfg = &self.configs[seat];
            let dev_note = match &cfg.binding {
                Some(b) => b.display_label(),
                None => cfg.device.label().to_owned(),
            };
            self.split_live_msg = format!(
                "Señal activa en P{} · {} · {} ({})",
                seat + 1,
                cfg.name,
                dev_note,
                cfg.connection.label()
            );
        }
    }

    pub fn save_profile(&mut self, name: &str, seats: u8, host: bool, ram: u8, cpu: u8, mode: usize) -> Result<String, String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Escribe un nombre para guardar el perfil.".to_owned());
        }
        if let Some(existing) = self
            .profiles
            .iter_mut()
            .find(|p| p.name.eq_ignore_ascii_case(trimmed))
        {
            existing.name = trimmed.to_owned();
            existing.seats = seats;
            existing.host = host;
            existing.ram = ram;
            existing.cpu = cpu;
            existing.mode = mode;
            existing.launch_prefs = self.launch_prefs.clone();
            existing.configs = self.configs.clone();
            return Ok(format!("Perfil \"{trimmed}\" actualizado."));
        }
        let id = self.next_profile_id;
        self.next_profile_id += 1;
        self.profiles.insert(
            0,
            SessionProfile {
                id,
                name: trimmed.to_owned(),
                seats,
                host,
                ram,
                cpu,
                mode,
                launch_prefs: self.launch_prefs.clone(),
                configs: self.configs.clone(),
            },
        );
        self.profiles.truncate(20);
        Ok(format!("Perfil \"{trimmed}\" guardado."))
    }

    pub fn apply_profile(&mut self, id: u64) -> Option<(u8, bool, u8, u8, usize, String)> {
        let profile = self.profiles.iter().find(|p| p.id == id)?.clone();
        self.configs = profile.configs;
        self.launch_prefs = profile.launch_prefs;
        self.reconcile_restored_seats();
        Some((
            profile.seats.clamp(MIN_SEATS, MAX_SEATS),
            profile.host,
            profile.ram,
            profile.cpu,
            profile.mode,
            profile.name,
        ))
    }

    pub fn delete_profile(&mut self, id: u64) -> Option<String> {
        let pos = self.profiles.iter().position(|p| p.id == id)?;
        let removed = self.profiles.remove(pos);
        self.confirm_delete_id = None;
        Some(removed.name)
    }

    pub fn apply_snapshot(&mut self, snap: &SessionSnapshot) -> (u8, bool, u8, u8, usize) {
        for (i, cfg) in snap.configs.iter().enumerate() {
            if let Some(slot) = self.configs.get_mut(i) {
                *slot = cfg.clone();
            }
        }
        self.launch_prefs = snap.launch_prefs.clone();
        self.reconcile_restored_seats();
        (snap.seats, snap.host, snap.ram, snap.cpu, snap.mode)
    }
}

/// Resolves effective device assignments for `1..=seat_count`, guaranteeing
/// at most one active seat uses Keyboard & Mouse.
pub fn resolve_assignments(
    seat_count: u8,
    configs: &[SeatConfig],
    connected_pads: &[PadBinding],
    requires_gamepad: bool,
) -> Vec<EffectiveSeat> {
    let count = usize::from(seat_count.clamp(MIN_SEATS, MAX_SEATS)).min(configs.len());
    let mut available: Vec<&PadBinding> = connected_pads.iter().collect();
    let mut kb_owner: Option<usize> = None;

    let mut out: Vec<EffectiveSeat> = (0..count)
        .map(|seat| EffectiveSeat {
            seat,
            effective_device: configs[seat].device,
            pad_index: None,
            connection: configs[seat].connection,
            problem: None,
        })
        .collect();

    // 1. Reserve explicit keyboard owners first (uniqueness enforced).
    for (seat, cfg) in configs.iter().take(count).enumerate() {
        if cfg.device == SeatDevice::Keyboard {
            if requires_gamepad {
                out[seat].problem = Some("Este juego requiere mando");
            } else if kb_owner.is_none() {
                kb_owner = Some(seat);
                out[seat].effective_device = SeatDevice::Keyboard;
            } else {
                out[seat].problem = Some("Teclado ya asignado");
            }
        }
    }

    // 2. Reserve explicitly bound gamepads.
    for (seat, cfg) in configs.iter().take(count).enumerate() {
        if cfg.device == SeatDevice::Gamepad {
            if let Some(binding) = &cfg.binding {
                if let Some(pos) = available.iter().position(|p| p.index == binding.index) {
                    let pad = available.remove(pos);
                    out[seat].pad_index = Some(pad.index);
                    if out[seat].connection == ConnectionState::Disconnected {
                        out[seat].problem = Some("Mando desconectado");
                    }
                } else {
                    out[seat].problem = Some(if cfg.connection == ConnectionState::Reconnecting {
                        "Reconectando mando"
                    } else {
                        "Mando desconectado"
                    });
                }
            }
        }
    }

    // 3. Assign free gamepads to unbound Gamepad seats, then Auto seats.
    for kind in [SeatDevice::Gamepad, SeatDevice::Auto] {
        for (seat, cfg) in configs.iter().take(count).enumerate() {
            if cfg.device != kind || out[seat].pad_index.is_some() || cfg.binding.is_some() {
                continue;
            }
            if !available.is_empty() {
                let pad = available.remove(0);
                out[seat].effective_device = SeatDevice::Gamepad;
                out[seat].pad_index = Some(pad.index);
                if out[seat].connection == ConnectionState::Disconnected {
                    out[seat].problem = Some("Mando desconectado");
                }
            } else if kind == SeatDevice::Auto && kb_owner.is_none() && !requires_gamepad {
                kb_owner = Some(seat);
                out[seat].effective_device = SeatDevice::Keyboard;
            } else {
                out[seat].effective_device = SeatDevice::Gamepad;
                if cfg.connection != ConnectionState::Connected {
                    out[seat].problem = Some(if cfg.connection == ConnectionState::Reconnecting {
                        "Reconectando mando"
                    } else {
                        "Conecta un mando o cambia de dispositivo"
                    });
                } else if cfg.device == SeatDevice::Gamepad || kind == SeatDevice::Auto {
                    out[seat].problem = Some("Sin mando disponible");
                }
            }
        }
    }

    // 4. External devices (Mobile, Joy-Con).
    for (seat, cfg) in configs.iter().take(count).enumerate() {
        if matches!(cfg.device, SeatDevice::Mobile | SeatDevice::JoyCon) {
            out[seat].effective_device = cfg.device;
            if cfg.connection == ConnectionState::Disconnected {
                out[seat].problem = Some("Dispositivo desconectado");
            } else if cfg.connection == ConnectionState::Reconnecting {
                out[seat].problem = Some("Reconectando dispositivo");
            }
        }
    }

    out
}

pub fn validate_seat_draft(
    draft: &SeatEditorState,
    count: u8,
    configs: &[SeatConfig],
) -> Result<(), String> {
    let active = usize::from(count.clamp(MIN_SEATS, MAX_SEATS)).min(configs.len());
    if draft.draft_name.trim().is_empty() {
        return Err("Escribe un nombre para este jugador.".to_owned());
    }
    if draft.draft_device == SeatDevice::Keyboard {
        if let Some(other) = configs
            .iter()
            .take(active)
            .enumerate()
            .position(|(i, c)| i != draft.seat && c.device == SeatDevice::Keyboard)
        {
            return Err(format!(
                "Otro jugador (P{}) ya usa el teclado y el ratón. Elige otro dispositivo.",
                other + 1
            ));
        }
    }
    if let Some(binding) = &draft.draft_binding {
        if let Some(other) = configs.iter().take(active).enumerate().position(|(i, c)| {
            i != draft.seat
                && c.binding
                    .as_ref()
                    .is_some_and(|b| b.index == binding.index)
        }) {
            return Err(format!(
                "El {} ya está asignado a P{}.",
                binding.display_label(),
                other + 1
            ));
        }
    }
    Ok(())
}

pub fn compute_diff(prev: &SessionSnapshot, curr: &SessionSnapshot) -> SessionDiff {
    let mut diff = SessionDiff::default();
    if prev.seats != curr.seats {
        diff.players.push(DiffEntry {
            label: "Número de jugadores".to_owned(),
            before: format!("{}P", prev.seats),
            after: format!("{}P", curr.seats),
        });
    }
    let max_len = prev.configs.len().max(curr.configs.len());
    for i in 0..max_len {
        match (prev.configs.get(i), curr.configs.get(i)) {
            (None, Some(c)) => {
                diff.players.push(DiffEntry {
                    label: format!("P{}", i + 1),
                    before: "Sin plaza".to_owned(),
                    after: c.name.clone(),
                });
                diff.devices.push(DiffEntry {
                    label: format!("Dispositivo P{}", i + 1),
                    before: "Sin plaza".to_owned(),
                    after: format!("{} ({})", c.device.label(), c.connection.label()),
                });
            }
            (Some(p), None) => {
                diff.players.push(DiffEntry {
                    label: format!("P{}", i + 1),
                    before: p.name.clone(),
                    after: "Quitado".to_owned(),
                });
                diff.devices.push(DiffEntry {
                    label: format!("Dispositivo P{}", i + 1),
                    before: format!("{} ({})", p.device.label(), p.connection.label()),
                    after: "Quitado".to_owned(),
                });
            }
            (Some(p), Some(c)) => {
                if p.name != c.name || p.avatar != c.avatar {
                    diff.players.push(DiffEntry {
                        label: format!("Perfil P{}", i + 1),
                        before: format!(
                            "{} ({})",
                            p.name,
                            AVATAR_LABELS[p.avatar % AVATAR_LABELS.len()]
                        ),
                        after: format!(
                            "{} ({})",
                            c.name,
                            AVATAR_LABELS[c.avatar % AVATAR_LABELS.len()]
                        ),
                    });
                }
                if p.device != c.device || p.binding != c.binding || p.connection != c.connection {
                    let fmt_dev = |cfg: &SeatConfig| match &cfg.binding {
                        Some(b) => format!("{} · {}", b.short_label(), cfg.connection.label()),
                        None => format!("{} · {}", cfg.device.short(), cfg.connection.label()),
                    };
                    diff.devices.push(DiffEntry {
                        label: format!("Asiento P{}", i + 1),
                        before: fmt_dev(p),
                        after: fmt_dev(c),
                    });
                }
            }
            (None, None) => {}
        }
    }

    if prev.host != curr.host {
        diff.options.push(DiffEntry {
            label: "Rol de sesión".to_owned(),
            before: if prev.host { "Host" } else { "Guest" }.to_owned(),
            after: if curr.host { "Host" } else { "Guest" }.to_owned(),
        });
    }
    if prev.mode != curr.mode {
        diff.options.push(DiffEntry {
            label: "Tipo de lanzamiento".to_owned(),
            before: MODES.get(prev.mode).copied().unwrap_or("—").to_owned(),
            after: MODES.get(curr.mode).copied().unwrap_or("—").to_owned(),
        });
    }
    if prev.ram != curr.ram {
        diff.options.push(DiffEntry {
            label: "Límite RAM".to_owned(),
            before: format!("{} GB", prev.ram),
            after: format!("{} GB", curr.ram),
        });
    }
    if prev.cpu != curr.cpu {
        diff.options.push(DiffEntry {
            label: "Hilos CPU".to_owned(),
            before: format!("{} hilos", prev.cpu),
            after: format!("{} hilos", curr.cpu),
        });
    }
    for (label, before, after) in prev.launch_prefs.diff_entries(&curr.launch_prefs) {
        diff.options.push(DiffEntry {
            label: label.to_owned(),
            before,
            after,
        });
    }
    diff
}

/// Paints one of the 8 distinct vector avatar icons matching `ui-proto/session.js`.
pub fn draw_avatar_badge(
    ui: &Ui,
    center: Pos2,
    radius: f32,
    avatar: usize,
    color: Color32,
    ring_color: Color32,
    ring_width: f32,
) {
    let paint = ui.painter();
    let bg = Color32::from_rgb(
        color.r() / 5 + 16,
        color.g() / 5 + 16,
        color.b() / 5 + 16,
    );
    paint.circle_filled(center, radius, bg);
    paint.circle_stroke(center, radius, Stroke::new(ring_width, ring_color));

    let s = radius / 18.0;
    let at = |x: f32, y: f32| center + vec2(x * s, y * s);
    let pen = Stroke::new((1.65 * s).max(1.1), color);
    let line = |a: Pos2, b: Pos2| {
        paint.line_segment([a, b], pen);
    };

    match avatar % 8 {
        0 => {
            // Perfil
            paint.circle_stroke(at(0.0, -4.0), 4.0 * s, pen);
            line(at(-7.0, 7.0), at(-4.0, 3.0));
            line(at(-4.0, 3.0), at(4.0, 3.0));
            line(at(4.0, 3.0), at(7.0, 7.0));
        }
        1 => {
            // Robot
            paint.rect_stroke(
                Rect::from_center_size(at(0.0, 1.5), vec2(15.0 * s, 11.0 * s)),
                CornerRadius::same((2.0 * s).max(1.0) as u8),
                pen,
                StrokeKind::Inside,
            );
            line(at(0.0, -4.0), at(0.0, -8.5));
            line(at(-2.5, -8.5), at(2.5, -8.5));
            paint.circle_filled(at(-3.0, 1.5), 1.5 * s, color);
            paint.circle_filled(at(3.0, 1.5), 1.5 * s, color);
        }
        2 => {
            // Gato
            let pts = [
                (-8.0, -6.5),
                (-3.0, -3.0),
                (3.0, -3.0),
                (8.0, -6.5),
                (8.0, 2.5),
                (4.0, 7.0),
                (-4.0, 7.0),
                (-8.0, 2.5),
                (-8.0, -6.5),
            ];
            for pair in pts.windows(2) {
                line(at(pair[0].0, pair[0].1), at(pair[1].0, pair[1].1));
            }
            paint.circle_filled(at(-3.0, 0.5), 1.2 * s, color);
            paint.circle_filled(at(3.0, 0.5), 1.2 * s, color);
            line(at(-2.0, 4.0), at(2.0, 4.0));
        }
        3 => {
            // Rayo
            let pts = [(2.0, -8.5), (-5.5, 1.0), (0.0, 1.0), (-2.0, 8.5), (5.5, -1.0), (0.0, -1.0), (2.0, -8.5)];
            for pair in pts.windows(2) {
                line(at(pair[0].0, pair[0].1), at(pair[1].0, pair[1].1));
            }
        }
        4 => {
            // Fantasma
            let pts = [
                (-6.0, 6.5),
                (-6.0, -2.0),
                (-3.5, -7.0),
                (3.5, -7.0),
                (6.0, -2.0),
                (6.0, 6.5),
                (3.0, 4.0),
                (0.0, 6.5),
                (-3.0, 4.0),
                (-6.0, 6.5),
            ];
            for pair in pts.windows(2) {
                line(at(pair[0].0, pair[0].1), at(pair[1].0, pair[1].1));
            }
            paint.circle_filled(at(-2.4, -1.2), 1.3 * s, color);
            paint.circle_filled(at(2.4, -1.2), 1.3 * s, color);
        }
        5 => {
            // Estrella
            let mut pts = Vec::with_capacity(11);
            for i in 0..=10 {
                let angle = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                let r = if i % 2 == 0 { 8.0 * s } else { 3.6 * s };
                pts.push(center + vec2(angle.cos() * r, angle.sin() * r));
            }
            paint.add(Shape::line(pts, pen));
        }
        6 => {
            // Montaña
            let pts = [(-8.5, 6.0), (-2.5, -5.5), (1.5, 2.0), (4.5, -2.5), (8.5, 6.0), (-8.5, 6.0)];
            for pair in pts.windows(2) {
                line(at(pair[0].0, pair[0].1), at(pair[1].0, pair[1].1));
            }
        }
        _ => {
            // Luna
            paint.circle_stroke(at(0.0, 0.0), 6.5 * s, pen);
            paint.circle_filled(at(3.5, -2.5), 4.6 * s, bg);
        }
    }
}

/// Interactive seat grid shown in the Session Board and Devices view.
pub fn draw_seat_dock(
    ui: &mut Ui,
    s: &mut State,
    seats: &mut SeatState,
    pal: &Palette,
    on_open_editor: &mut Option<(usize, bool)>,
) -> Rect {
    let count = usize::from(s.seats.clamp(MIN_SEATS, MAX_SEATS));
    s.active_seats = seats.to_active_seats(s.seats);
    let compat = s
        .games
        .get(s.selected)
        .map(|g| g.compat_report(&s.active_seats, s.collection));
    let requires_gamepad = s
        .games
        .get(s.selected)
        .is_some_and(|g| !g.compat_spec(s.collection).supports_kbm);
    let resolved = seats.resolve(s.seats, requires_gamepad);
    let cols = count.min(if ui.available_width() < 260.0 { 2 } else { 4 });
    let stride = ui.spacing().item_spacing.x;
    let w = ((ui.available_width() - stride * (cols - 1) as f32) / cols as f32).max(56.0);
    let mut bounds = Rect::NOTHING;

    if let Some(report) = &compat {
        let (badge_col, badge_tag) = match report.status {
            CompatStatus::Ready => (pal.ok, "OK"),
            CompatStatus::Missing => (pal.danger, "!"),
            CompatStatus::Unknown => (pal.warn, "?"),
        };
        let game_title = s
            .games
            .get(s.selected)
            .map(|g| g.title)
            .unwrap_or("Sesión");
        let banner_resp = Frame::new()
            .fill(badge_col.gamma_multiply(0.14))
            .stroke(Stroke::new(1.0, badge_col.gamma_multiply(0.55)))
            .corner_radius(6)
            .inner_margin([8_i8, 5_i8])
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("[{badge_tag}] {}", report.label()))
                            .size(11.5)
                            .strong()
                            .color(badge_col),
                    );
                    ui.label(
                        RichText::new(format!("{game_title} · {}P · {}", count, report.reason))
                            .size(11.0)
                            .color(pal.ink_muted),
                    );
                });
            });
        bounds = banner_resp.response.rect;
        ui.add_space(4.0);
    }

    for first in (0..count).step_by(cols) {
        let row_resp = ui.horizontal(|ui| {
            for seat in first..(first + cols).min(count) {
                let cfg = &seats.configs[seat];
                let eff = &resolved[seat];
                let color = AVATAR_COLORS[cfg.avatar % AVATAR_COLORS.len()];
                let (rect, hit) = ui.allocate_exact_size(vec2(w, 76.0), Sense::click());
                let fill = if hit.hovered() {
                    pal.surface_2
                } else {
                    pal.mat_bg
                };
                let border = if eff.problem.is_some() {
                    pal.danger
                } else if eff.connection == ConnectionState::Reconnecting {
                    pal.warn
                } else if hit.hovered() || hit.has_focus() {
                    color
                } else {
                    pal.border
                };
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(8), fill);
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(8),
                    Stroke::new(if hit.has_focus() || eff.problem.is_some() { 1.6 } else { 1.0 }, border),
                    StrokeKind::Inside,
                );

                // Connection status dot
                let dot_color = eff.connection.color(pal);
                ui.painter()
                    .circle_filled(pos2(rect.right() - 10.0, rect.top() + 10.0), 3.6, dot_color);

                let center = pos2(rect.center().x, rect.top() + 26.0);
                draw_avatar_badge(
                    ui,
                    center,
                    16.5,
                    cfg.avatar,
                    color,
                    if hit.hovered() { color } else { border },
                    if hit.hovered() { 1.8 } else { 1.2 },
                );

                let badge = eff.badge_text(cfg);
                let label_color = if eff.problem.is_some() {
                    pal.accent_text
                } else {
                    pal.ink
                };
                ui.painter().text(
                    pos2(rect.center().x, rect.top() + 52.0),
                    Align2::CENTER_CENTER,
                    format!("P{} · {}", seat + 1, badge),
                    FontId::proportional(10.5),
                    label_color,
                );
                ui.painter().text(
                    pos2(rect.center().x, rect.top() + 65.0),
                    Align2::CENTER_CENTER,
                    cfg.connection.label(),
                    FontId::proportional(9.5),
                    dot_color,
                );

                let tip = format!(
                    "P{} · {} · {} ({}){}. Pulsa para editar.",
                    seat + 1,
                    cfg.name,
                    cfg.device.label(),
                    cfg.connection.label(),
                    eff.problem
                        .map(|p| format!(" — {p}"))
                        .unwrap_or_default()
                );
                let hit = hit
                    .on_hover_text(tip.clone())
                    .accessible_name(tip);
                if hit.clicked() {
                    *on_open_editor = Some((seat, false));
                }
            }
        });
        bounds = if bounds == Rect::NOTHING {
            row_resp.response.rect
        } else {
            bounds.union(row_resp.response.rect)
        };
    }

    bounds
}

/// Centered modal backdrop helper with eased entrance respecting reduced motion.
pub fn begin_modal_frame(
    ctx: &egui::Context,
    id_salt: &str,
    pal: &Palette,
    size: Vec2,
) -> (bool, f32, Rect) {
    let now = ctx.input(|i| i.time);
    let anim_id = Id::unique(("u7-modal-open-ts", id_salt));
    let started = ctx.data(|d| d.get_temp::<f64>(anim_id)).unwrap_or_else(|| {
        ctx.data_mut(|d| d.insert_temp(anim_id, now));
        now
    });
    let progress = view::motion_progress(ctx, (now - started) as f32, 0.22, view::EASE_OUT);
    if !view::reduced_motion(ctx) && progress < 1.0 {
        ctx.request_repaint_after(Duration::from_millis(16));
    }

    let screen = ctx.content_rect();
    let mut clicked_backdrop = false;
    egui::Area::new(Id::unique(("u7-backdrop", id_salt)))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            let alpha = (140.0 * progress).round() as u8;
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(6, 8, 12, alpha));
            if resp.clicked() {
                clicked_backdrop = true;
            }
        });

    let clamped = vec2(
        size.x.min((screen.width() - 28.0).max(240.0)),
        size.y.min((screen.height() - 36.0).max(220.0)),
    );
    let lift = (1.0 - progress) * 14.0;
    let card_rect = Rect::from_center_size(
        screen.center() + vec2(0.0, lift),
        clamped,
    );
    let _ = pal;
    (clicked_backdrop, progress, card_rect)
}

pub fn clear_modal_anim(ctx: &egui::Context, id_salt: &str) {
    ctx.data_mut(|d| d.remove::<f64>(Id::unique(("u7-modal-open-ts", id_salt))));
}

/// Modal `#seat-editor` for editing a single player seat (P1..P8) with optional sequential
/// "Guardar y seguir" flow, avatar picker, keyboard uniqueness, and connection controls.
pub fn draw_seat_editor_modal(
    ctx: &egui::Context,
    s: &mut State,
    seats: &mut SeatState,
    pal: &Palette,
) -> bool {
    let Some(mut draft) = seats.editor.clone() else {
        clear_modal_anim(ctx, "seat-editor");
        return false;
    };
    let (clicked_backdrop, _progress, card_rect) =
        begin_modal_frame(ctx, "seat-editor", pal, vec2(460.0, 470.0));
    let mut keep_open = !clicked_backdrop;
    let mut save_and_next = false;
    let mut save_done = false;
    let count = s.seats.clamp(MIN_SEATS, MAX_SEATS);

    egui::Area::new(Id::unique("u7-seat-editor-area"))
        .order(egui::Order::Foreground)
        .fixed_pos(card_rect.min)
        .show(ctx, |ui| {
            ui.set_width(card_rect.width());
            Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.2, pal.border))
                .corner_radius(12)
                .inner_margin(18)
                .show(ui, |ui| {
                    ui.set_width((card_rect.width() - 36.0).max(180.0));
                    ui.horizontal(|ui| {
                        let (icon_r, _) =
                            ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                        icons::paint(ui, "devices", icon_r, pal.accent_text);
                        ui.label(
                            RichText::new(format!("Jugador P{}", draft.seat + 1))
                                .size(19.0)
                                .strong()
                                .color(pal.ink),
                        );
                        if draft.sequential {
                            ui.label(
                                RichText::new(format!("({} / {})", draft.seat + 1, count))
                                    .size(12.0)
                                    .color(pal.ink_muted),
                            );
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(Button::new(RichText::new("×").color(pal.ink)).fill(pal.surface_2))
                                .on_hover_text("Cerrar editor de asiento")
                                .clicked()
                            {
                                keep_open = false;
                            }
                        });
                    });
                    ui.separator();

                    ui.label(RichText::new("Nombre de perfil").size(12.0).color(pal.ink_muted));
                    ui.add_sized(
                        vec2(ui.available_width(), 30.0),
                        egui::TextEdit::singleline(&mut draft.draft_name).hint_text("Ej. Ana, P1…"),
                    );

                    ui.add_space(6.0);
                    ui.label(RichText::new("Icono de perfil").size(12.0).color(pal.ink_muted));
                    ui.horizontal_wrapped(|ui| {
                        for idx in 0..8 {
                            let color = AVATAR_COLORS[idx];
                            let selected = draft.draft_avatar == idx;
                            let (r, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
                            draw_avatar_badge(
                                ui,
                                r.center(),
                                16.0,
                                idx,
                                color,
                                if selected { pal.ink } else { pal.border },
                                if selected { 2.4 } else { 1.0 },
                            );
                            if resp.on_hover_text(AVATAR_LABELS[idx]).clicked() {
                                draft.draft_avatar = idx;
                            }
                        }
                    });

                    ui.add_space(6.0);
                    ui.label(RichText::new("Dispositivo").size(12.0).color(pal.ink_muted));
                    let prev_dev = draft.draft_device;
                    egui::ComboBox::from_id_salt("u7-seat-device-select")
                        .width(ui.available_width())
                        .selected_text(draft.draft_device.label())
                        .show_ui(ui, |ui| {
                            for dev in SeatDevice::ALL {
                                ui.selectable_value(&mut draft.draft_device, dev, dev.label());
                            }
                        });
                    if draft.draft_device != prev_dev {
                        draft.listening = false;
                        draft.error.clear();
                        if draft.draft_device != SeatDevice::Gamepad {
                            draft.draft_binding = None;
                        }
                    }

                    ui.add_space(6.0);
                    ui.label(RichText::new("Estado de conexión").size(12.0).color(pal.ink_muted));
                    ui.horizontal_wrapped(|ui| {
                        for conn in ConnectionState::ALL {
                            let on = draft.draft_connection == conn;
                            let c = conn.color(pal);
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(conn.label())
                                            .size(12.0)
                                            .color(if on { pal.ink } else { pal.ink_muted }),
                                    )
                                    .fill(if on { c.gamma_multiply(0.32) } else { pal.surface_2 })
                                    .stroke(Stroke::new(1.0, if on { c } else { pal.border })),
                                )
                                .clicked()
                            {
                                draft.draft_connection = conn;
                            }
                        }
                    });

                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        let link_label = if draft.listening {
                            "Cancelar vinculación"
                        } else if draft.draft_binding.is_some() {
                            "Cambiar mando vinculado"
                        } else {
                            "Vincular mando virtual"
                        };
                        if ui.button(link_label).clicked() {
                            if draft.draft_device == SeatDevice::Keyboard {
                                draft.error = "El teclado no requiere vincular mando.".to_owned();
                            } else {
                                let pad = seats.link_simulated_pad(draft.seat);
                                draft.draft_device = SeatDevice::Gamepad;
                                draft.draft_binding = Some(pad.clone());
                                draft.draft_connection = ConnectionState::Connected;
                                draft.listening = false;
                                draft.error.clear();
                                s.notice = format!(
                                    "P{} se vinculará a {} al guardar.",
                                    draft.seat + 1,
                                    pad.display_label()
                                );
                            }
                        }
                        if draft.draft_binding.is_some() && ui.button("Desvincular").clicked() {
                            draft.draft_binding = None;
                            draft.draft_connection = ConnectionState::Disconnected;
                        }
                    });

                    if let Some(binding) = &draft.draft_binding {
                        ui.label(
                            RichText::new(format!(
                                "Vinculado: {} · {}",
                                binding.display_label(),
                                draft.draft_connection.label()
                            ))
                            .size(12.0)
                            .color(pal.ok),
                        );
                    }

                    if !draft.error.is_empty() {
                        ui.add_space(4.0);
                        ui.label(RichText::new(&draft.error).size(12.0).color(pal.danger));
                    }

                    ui.add_space(12.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Cancelar").clicked() {
                            keep_open = false;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let has_next = draft.sequential && draft.seat + 1 < usize::from(count);
                            let label = if has_next {
                                "Guardar y seguir"
                            } else {
                                "Guardar"
                            };
                            if ui
                                .add(
                                    Button::new(RichText::new(label).strong().color(pal.accent_ink))
                                        .fill(pal.accent)
                                        .corner_radius(6),
                                )
                                .clicked()
                            {
                                match validate_seat_draft(&draft, count, &seats.configs) {
                                    Ok(()) => {
                                        if has_next {
                                            save_and_next = true;
                                        } else {
                                            save_done = true;
                                        }
                                    }
                                    Err(msg) => {
                                        draft.error = msg;
                                    }
                                }
                            }
                        });
                    });
                });
        });

    if !keep_open {
        seats.editor = None;
        clear_modal_anim(ctx, "seat-editor");
        return false;
    }

    if save_done || save_and_next {
        let idx = draft.seat;
        let conn = draft.draft_connection;
        seats.configs[idx] = SeatConfig {
            name: draft.draft_name.trim().to_owned(),
            avatar: draft.draft_avatar,
            device: draft.draft_device,
            binding: draft.draft_binding,
            connection: conn,
        };
        seats.set_seat_connection(idx, conn);
        if idx == 1 {
            s.device_linked = seats.configs[1].connection == ConnectionState::Connected;
        }
        s.notice = format!("Asiento P{} guardado.", idx + 1);
        if save_and_next {
            seats.open_editor(idx + 1, true);
        } else {
            seats.editor = None;
            clear_modal_anim(ctx, "seat-editor");
            return false;
        }
    } else {
        seats.editor = Some(draft);
    }

    true
}

/// Computes the 16:9 split-screen zone rectangles for `1..=8` players.
pub fn split_zone_rects(monitor: Rect, count: usize) -> Vec<Rect> {
    let n = count.clamp(1, 8);
    let rows: Vec<usize> = match n {
        1 => vec![1],
        2 => vec![2],
        3 => vec![2, 1],
        4 => vec![2, 2],
        5 => vec![3, 2],
        6 => vec![3, 3],
        7 => vec![4, 3],
        _ => vec![4, 4],
    };
    let gap = 6.0;
    let total_rows = rows.len() as f32;
    let row_h = ((monitor.height() - gap * (total_rows - 1.0)) / total_rows).max(16.0);
    let mut rects = Vec::with_capacity(n);
    for (r_idx, &cols) in rows.iter().enumerate() {
        let y = monitor.top() + r_idx as f32 * (row_h + gap);
        let col_w = ((monitor.width() - gap * (cols as f32 - 1.0)) / cols as f32).max(20.0);
        for c_idx in 0..cols {
            let x = monitor.left() + c_idx as f32 * (col_w + gap);
            rects.push(Rect::from_min_size(pos2(x, y), vec2(col_w, row_h)));
        }
    }
    rects
}

/// Interactive 16:9 Split-Screen preview dialog with live seat highlighting.
pub fn draw_split_screen_modal(
    ctx: &egui::Context,
    s: &State,
    seats: &mut SeatState,
    mode: usize,
    pal: &Palette,
) -> bool {
    let (clicked_backdrop, _progress, card_rect) =
        begin_modal_frame(ctx, "split-screen", pal, vec2(740.0, 520.0));
    let mut open = !clicked_backdrop;
    let now = ctx.input(|i| i.time);
    let count = usize::from(s.seats.clamp(MIN_SEATS, MAX_SEATS));
    let requires_gamepad = s
        .games
        .get(s.selected)
        .is_some_and(|g| !g.compat_spec(s.collection).supports_kbm);
    let resolved = seats.resolve(s.seats, requires_gamepad);
    let title = s
        .games
        .get(s.selected)
        .map(|g| g.title)
        .unwrap_or("Sesión");

    let any_active = (0..count).any(|i| seats.pad_highlight_until[i] > now);
    if any_active && !view::reduced_motion(ctx) {
        ctx.request_repaint_after(Duration::from_millis(33));
    }

    egui::Area::new(Id::unique("u7-split-screen-area"))
        .order(egui::Order::Foreground)
        .fixed_pos(card_rect.min)
        .show(ctx, |ui| {
            ui.set_width(card_rect.width());
            Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.2, pal.border))
                .corner_radius(12)
                .inner_margin(18)
                .show(ui, |ui| {
                    let inner_w = (card_rect.width() - 36.0).max(200.0);
                    ui.set_width(inner_w);
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                        icons::paint(ui, "split", r, pal.accent_text);
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(format!("Pantalla dividida · {title}"))
                                    .size(18.0)
                                    .strong()
                                    .color(pal.ink),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{count} zonas 16:9 · {}",
                                    MODES.get(mode).copied().unwrap_or("Pantalla dividida")
                                ))
                                .size(12.0)
                                .color(pal.ink_muted),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(Button::new(RichText::new("×").color(pal.ink)).fill(pal.surface_2))
                                .on_hover_text("Cerrar vista dividida")
                                .clicked()
                            {
                                open = false;
                            }
                        });
                    });
                    ui.separator();

                    let status_text = if seats.split_live_msg.is_empty() {
                        "Pulsa una zona o un disparador Pn para comprobar su resaltado en vivo."
                    } else {
                        seats.split_live_msg.as_str()
                    };
                    ui.label(RichText::new(status_text).size(12.0).color(pal.accent_text));
                    ui.add_space(6.0);

                    // 16:9 Monitor frame
                    let mon_w = inner_w.min(640.0);
                    let mon_h = (mon_w * 9.0 / 16.0).min((card_rect.height() - 190.0).max(140.0));
                    let (frame_rect, _) = ui.allocate_exact_size(vec2(inner_w, mon_h + 16.0), Sense::hover());
                    let monitor = Rect::from_center_size(frame_rect.center(), vec2(mon_w, mon_h));
                    ui.painter()
                        .rect_filled(monitor.expand(6.0), CornerRadius::same(10), pal.mat_bg);
                    ui.painter().rect_stroke(
                        monitor.expand(6.0),
                        CornerRadius::same(10),
                        Stroke::new(2.0, pal.border),
                        StrokeKind::Inside,
                    );

                    let zones = split_zone_rects(monitor, count);
                    for (i, zrect) in zones.into_iter().enumerate() {
                        let cfg = &seats.configs[i];
                        let eff = &resolved[i];
                        let color = AVATAR_COLORS[cfg.avatar % AVATAR_COLORS.len()];
                        let active = seats.pad_highlight_until[i] > now;
                        let selected = seats.split_selected_seat == Some(i);
                        let resp = ui.interact(
                            zrect,
                            Id::unique(("u7-split-zone", i)),
                            Sense::click(),
                        );
                        let fill = if active {
                            color.gamma_multiply(0.28)
                        } else if selected || resp.hovered() {
                            pal.surface_2
                        } else {
                            pal.bg
                        };
                        let stroke_color = if active || selected {
                            color
                        } else if eff.problem.is_some() {
                            pal.danger
                        } else {
                            pal.border
                        };
                        ui.painter().rect_filled(zrect, CornerRadius::same(8), fill);
                        ui.painter().rect_stroke(
                            zrect,
                            CornerRadius::same(8),
                            Stroke::new(if active { 2.8 } else if selected { 1.8 } else { 1.0 }, stroke_color),
                            StrokeKind::Inside,
                        );

                        // Top tag
                        ui.painter().text(
                            pos2(zrect.left() + 8.0, zrect.top() + 10.0),
                            Align2::LEFT_CENTER,
                            format!("P{}", i + 1),
                            FontId::proportional(11.0),
                            color,
                        );
                        ui.painter().circle_filled(
                            pos2(zrect.right() - 10.0, zrect.top() + 10.0),
                            3.6,
                            eff.connection.color(pal),
                        );

                        // Center avatar + name
                        let avatar_r = (zrect.height() * 0.22).clamp(11.0, 22.0);
                        draw_avatar_badge(
                            ui,
                            pos2(zrect.center().x, zrect.center().y - 4.0),
                            avatar_r,
                            cfg.avatar,
                            color,
                            if active { pal.ink } else { color },
                            if active { 2.0 } else { 1.2 },
                        );
                        ui.painter().text(
                            pos2(zrect.center().x, zrect.bottom() - 12.0),
                            Align2::CENTER_CENTER,
                            format!("{} · {}", cfg.name, eff.badge_text(cfg)),
                            FontId::proportional(10.5),
                            if active { pal.ink } else { pal.ink_muted },
                        );

                        if resp
                            .on_hover_text(format!("Activar señal en P{}", i + 1))
                            .clicked()
                        {
                            seats.trigger_signal(i, now);
                        }
                    }

                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("Probar actividad por asiento:")
                            .size(11.5)
                            .color(pal.ink_muted),
                    );
                    ui.horizontal_wrapped(|ui| {
                        for i in 0..count {
                            let color = AVATAR_COLORS[seats.configs[i].avatar % AVATAR_COLORS.len()];
                            let lit = seats.pad_highlight_until[i] > now;
                            let text = format!(
                                "P{} · {}",
                                i + 1,
                                if lit { "Activo" } else { "Pulsar" }
                            );
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(text)
                                            .size(11.5)
                                            .color(if lit { pal.ink } else { color }),
                                    )
                                    .fill(if lit {
                                        color.gamma_multiply(0.35)
                                    } else {
                                        pal.surface_2
                                    })
                                    .stroke(Stroke::new(1.0, color)),
                                )
                                .clicked()
                            {
                                seats.trigger_signal(i, now);
                            }
                        }
                    });

                    ui.add_space(8.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                Button::new(RichText::new("Cerrar").strong().color(pal.accent_ink))
                                    .fill(pal.accent),
                            )
                            .clicked()
                        {
                            open = false;
                        }
                    });
                });
        });

    if !open {
        clear_modal_anim(ctx, "split-screen");
    }
    open
}

/// Modal dialog for named session profiles (save / load / confirm delete).
pub fn draw_profiles_modal(
    ctx: &egui::Context,
    s: &mut State,
    seats: &mut SeatState,
    host: &mut bool,
    ram: &mut u8,
    cpu: &mut u8,
    mode: &mut usize,
    pal: &Palette,
) -> bool {
    let (clicked_backdrop, _progress, card_rect) =
        begin_modal_frame(ctx, "profiles", pal, vec2(500.0, 500.0));
    let mut open = !clicked_backdrop;
    let mut loaded_msg: Option<String> = None;

    egui::Area::new(Id::unique("u7-profiles-area"))
        .order(egui::Order::Foreground)
        .fixed_pos(card_rect.min)
        .show(ctx, |ui| {
            ui.set_width(card_rect.width());
            Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.2, pal.border))
                .corner_radius(12)
                .inner_margin(18)
                .show(ui, |ui| {
                    ui.set_width((card_rect.width() - 36.0).max(180.0));
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                        icons::paint(ui, "profiles", r, pal.accent_text);
                        ui.label(
                            RichText::new("Perfiles de sesión")
                                .size(18.0)
                                .strong()
                                .color(pal.ink),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(Button::new(RichText::new("×").color(pal.ink)).fill(pal.surface_2))
                                .clicked()
                            {
                                open = false;
                            }
                        });
                    });
                    ui.label(
                        RichText::new("Guarda combinaciones de jugadores, dispositivos y recursos.")
                            .size(12.0)
                            .color(pal.ink_muted),
                    );
                    ui.separator();

                    ui.horizontal(|ui| {
                        let input_w = (ui.available_width() - 92.0).max(120.0);
                        ui.add_sized(
                            vec2(input_w, 30.0),
                            egui::TextEdit::singleline(&mut seats.profile_name_input)
                                .hint_text("Ej. Sofá 4P viernes"),
                        );
                        if ui
                            .add(
                                Button::new(RichText::new("Guardar").strong().color(pal.accent_ink))
                                    .fill(pal.accent),
                            )
                            .clicked()
                        {
                            let name = seats.profile_name_input.clone();
                            match seats.save_profile(&name, s.seats, *host, *ram, *cpu, *mode) {
                                Ok(msg) => {
                                    seats.profile_name_input.clear();
                                    seats.profiles_feedback = msg;
                                }
                                Err(err) => {
                                    seats.profiles_feedback = err;
                                }
                            }
                        }
                    });
                    if !seats.profiles_feedback.is_empty() {
                        ui.label(
                            RichText::new(&seats.profiles_feedback)
                                .size(12.0)
                                .color(pal.accent_text),
                        );
                    }
                    ui.add_space(6.0);

                    Frame::new()
                        .fill(pal.mat_bg)
                        .stroke(Stroke::new(1.0, pal.border))
                        .corner_radius(8)
                        .inner_margin(8)
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Preferencias de perfil (sin modificar procesos)")
                                    .size(11.5)
                                    .strong()
                                    .color(pal.ink),
                            );
                            ui.horizontal_wrapped(|ui| {
                                egui::ComboBox::from_id_salt("u7-pref-res")
                                    .selected_text(seats.launch_prefs.resolution.label())
                                    .width(105.0)
                                    .show_ui(ui, |ui| {
                                        for opt in ResolutionPref::ALL {
                                            ui.selectable_value(
                                                &mut seats.launch_prefs.resolution,
                                                opt,
                                                opt.label(),
                                            );
                                        }
                                    });
                                egui::ComboBox::from_id_salt("u7-pref-fps")
                                    .selected_text(seats.launch_prefs.target_fps.label())
                                    .width(92.0)
                                    .show_ui(ui, |ui| {
                                        for opt in FpsCap::ALL {
                                            ui.selectable_value(
                                                &mut seats.launch_prefs.target_fps,
                                                opt,
                                                opt.label(),
                                            );
                                        }
                                    });
                                egui::ComboBox::from_id_salt("u7-pref-pad")
                                    .selected_text(seats.launch_prefs.gamepad_layout.label())
                                    .width(102.0)
                                    .show_ui(ui, |ui| {
                                        for opt in GamepadLayout::ALL {
                                            ui.selectable_value(
                                                &mut seats.launch_prefs.gamepad_layout,
                                                opt,
                                                opt.label(),
                                            );
                                        }
                                    });
                                egui::ComboBox::from_id_salt("u7-pref-lang")
                                    .selected_text(seats.launch_prefs.language.label())
                                    .width(95.0)
                                    .show_ui(ui, |ui| {
                                        for opt in LaunchLanguage::ALL {
                                            ui.selectable_value(
                                                &mut seats.launch_prefs.language,
                                                opt,
                                                opt.label(),
                                            );
                                        }
                                    });
                            });
                        });
                    ui.add_space(6.0);

                    egui::ScrollArea::vertical()
                        .id_salt("u7-profiles-list")
                        .max_height((card_rect.height() - 255.0).max(70.0))
                        .show(ui, |ui| {
                            if seats.profiles.is_empty() {
                                ui.label(
                                    RichText::new("Todavía no hay perfiles guardados.")
                                        .size(12.0)
                                        .color(pal.ink_muted),
                                );
                            } else {
                                let ids: Vec<_> = seats
                                    .profiles
                                    .iter()
                                    .map(|p| {
                                        (
                                            p.id,
                                            p.name.clone(),
                                            format!(
                                                "{}P · {} · {} GB · {}",
                                                p.seats,
                                                if p.host { "Host" } else { "Guest" },
                                                p.ram,
                                                MODES.get(p.mode).copied().unwrap_or("—")
                                            ),
                                            p.launch_prefs.summary(),
                                        )
                                    })
                                    .collect();
                                for (id, name, summary, prefs_summary) in ids {
                                    Frame::new()
                                        .fill(pal.mat_bg)
                                        .stroke(Stroke::new(1.0, pal.border))
                                        .corner_radius(8)
                                        .inner_margin(10)
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.vertical(|ui| {
                                                    ui.label(
                                                        RichText::new(&name).strong().color(pal.ink),
                                                    );
                                                    ui.label(
                                                        RichText::new(summary)
                                                            .size(11.5)
                                                            .color(pal.ink_muted),
                                                    );
                                                    ui.label(
                                                        RichText::new(prefs_summary)
                                                            .size(10.5)
                                                            .color(pal.accent_text),
                                                    );
                                                });
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        let confirming =
                                                            seats.confirm_delete_id == Some(id);
                                                        let del_text = if confirming {
                                                            "Confirmar"
                                                        } else {
                                                            "Borrar"
                                                        };
                                                        if ui
                                                            .add(
                                                                Button::new(
                                                                    RichText::new(del_text).color(
                                                                        if confirming {
                                                                            pal.danger
                                                                        } else {
                                                                            pal.ink_muted
                                                                        },
                                                                    ),
                                                                )
                                                                .fill(pal.surface_2),
                                                            )
                                                            .clicked()
                                                        {
                                                            if confirming {
                                                                if let Some(removed) =
                                                                    seats.delete_profile(id)
                                                                {
                                                                    seats.profiles_feedback = format!(
                                                                        "Perfil \"{removed}\" borrado."
                                                                    );
                                                                }
                                                            } else {
                                                                seats.confirm_delete_id = Some(id);
                                                            }
                                                        }
                                                        if ui.button("Cargar").clicked() {
                                                            if let Some((n, h, r, c, m, pname)) =
                                                                seats.apply_profile(id)
                                                            {
                                                                s.seats = n;
                                                                s.device_linked =
                                                                    seats.legacy_linked;
                                                                *host = h;
                                                                *ram = r;
                                                                *cpu = c;
                                                                *mode = m;
                                                                loaded_msg = Some(format!(
                                                                    "Perfil \"{pname}\" cargado."
                                                                ));
                                                                open = false;
                                                            }
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                    ui.add_space(4.0);
                                }
                            }
                        });
                });
        });

    if let Some(msg) = loaded_msg {
        s.notice = msg;
    }
    if !open {
        clear_modal_anim(ctx, "profiles");
    }
    open
}

/// Modal dialog showing "¿Qué cambió?" compared against the last confirmed launch.
pub fn draw_diff_modal(
    ctx: &egui::Context,
    s: &mut State,
    seats: &mut SeatState,
    host: &mut bool,
    ram: &mut u8,
    cpu: &mut u8,
    mode: &mut usize,
    pal: &Palette,
) -> bool {
    let (clicked_backdrop, _progress, card_rect) =
        begin_modal_frame(ctx, "diff", pal, vec2(500.0, 440.0));
    let mut open = !clicked_backdrop;
    let mut restore = false;
    let current = seats.snapshot(s, *host, *ram, *cpu, *mode);

    egui::Area::new(Id::unique("u7-diff-area"))
        .order(egui::Order::Foreground)
        .fixed_pos(card_rect.min)
        .show(ctx, |ui| {
            ui.set_width(card_rect.width());
            Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.2, pal.border))
                .corner_radius(12)
                .inner_margin(18)
                .show(ui, |ui| {
                    ui.set_width((card_rect.width() - 36.0).max(180.0));
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                        icons::paint(ui, "diff", r, pal.accent_text);
                        ui.label(
                            RichText::new("¿Qué cambió?")
                                .size(18.0)
                                .strong()
                                .color(pal.ink),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(Button::new(RichText::new("×").color(pal.ink)).fill(pal.surface_2))
                                .clicked()
                            {
                                open = false;
                            }
                        });
                    });
                    ui.separator();

                    let has_diff = if let Some(prev) = &seats.last_snapshot {
                        let diff = compute_diff(prev, &current);
                        ui.label(
                            RichText::new(format!(
                                "Comparando con la última sesión ({}).",
                                prev.game_title
                            ))
                            .size(12.0)
                            .color(pal.ink_muted),
                        );
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical()
                            .id_salt("u7-diff-scroll")
                            .max_height((card_rect.height() - 165.0).max(100.0))
                            .show(ui, |ui| {
                                if diff.total() == 0 {
                                    ui.label(
                                        RichText::new(
                                            "Todo coincide con la última sesión confirmada.",
                                        )
                                        .color(pal.ok),
                                    );
                                } else {
                                    for (heading, entries) in [
                                        ("Jugadores", &diff.players),
                                        ("Dispositivos", &diff.devices),
                                        ("Opciones", &diff.options),
                                    ] {
                                        if entries.is_empty() {
                                            continue;
                                        }
                                        ui.label(
                                            RichText::new(heading)
                                                .size(13.0)
                                                .strong()
                                                .color(pal.ink),
                                        );
                                        for entry in entries {
                                            Frame::new()
                                                .fill(pal.mat_bg)
                                                .corner_radius(6)
                                                .inner_margin(8)
                                                .show(ui, |ui| {
                                                    ui.horizontal_wrapped(|ui| {
                                                        ui.label(
                                                            RichText::new(&entry.label)
                                                                .strong()
                                                                .size(12.0)
                                                                .color(pal.ink),
                                                        );
                                                        ui.label(
                                                            RichText::new(&entry.before)
                                                                .size(12.0)
                                                                .color(pal.ink_muted),
                                                        );
                                                        ui.label(
                                                            RichText::new("→")
                                                                .size(12.0)
                                                                .color(pal.accent_text),
                                                        );
                                                        ui.label(
                                                            RichText::new(&entry.after)
                                                                .size(12.0)
                                                                .color(pal.ok),
                                                        );
                                                    });
                                                });
                                            ui.add_space(3.0);
                                        }
                                        ui.add_space(6.0);
                                    }
                                }
                            });
                        diff.total() > 0
                    } else {
                        ui.label(
                            RichText::new(
                                "Aún no hay una sesión confirmada con «Jugar» para comparar.",
                            )
                            .color(pal.ink_muted),
                        );
                        false
                    };

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(has_diff, Button::new("Restaurar última sesión"))
                            .clicked()
                        {
                            restore = true;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    Button::new(RichText::new("Cerrar").strong().color(pal.accent_ink))
                                        .fill(pal.accent),
                                )
                                .clicked()
                            {
                                open = false;
                            }
                        });
                    });
                });
        });

    if restore {
        if let Some(prev) = seats.last_snapshot.clone() {
            let (n, h, r, c, m) = seats.apply_snapshot(&prev);
            s.seats = n;
            s.device_linked = seats.legacy_linked;
            *host = h;
            *ram = r;
            *cpu = c;
            *mode = m;
            s.notice = "Última sesión restaurada.".to_owned();
            open = false;
        }
    }
    if !open {
        clear_modal_anim(ctx, "diff");
    }
    open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_uniqueness_is_enforced_in_resolution_and_validation() {
        let mut configs: Vec<SeatConfig> = (0..4).map(SeatConfig::default_for).collect();
        configs[0].device = SeatDevice::Keyboard;
        configs[1].device = SeatDevice::Keyboard;
        let resolved = resolve_assignments(4, &configs, &[], false);
        assert!(resolved[0].problem.is_none());
        assert_eq!(resolved[1].problem, Some("Teclado ya asignado"));

        let draft = SeatEditorState {
            seat: 1,
            sequential: false,
            draft_name: "P2".to_owned(),
            draft_avatar: 1,
            draft_device: SeatDevice::Keyboard,
            draft_binding: None,
            draft_connection: ConnectionState::Connected,
            listening: false,
            error: String::new(),
        };
        assert!(validate_seat_draft(&draft, 4, &configs).is_err());
    }

    #[test]
    fn profiles_save_load_delete_and_diff_work() {
        let mut s = State::default();
        let mut seats = SeatState::default();
        let snap1 = seats.snapshot(&s, true, 8, 6, 0);
        seats.last_snapshot = Some(snap1);

        let msg = seats
            .save_profile("Sofá 4P", 4, false, 16, 8, 1)
            .unwrap();
        assert!(msg.contains("guardado"));
        let id = seats.profiles[0].id;
        assert_eq!(seats.apply_profile(id).unwrap().0, 4);

        s.seats = 4;
        seats.configs[0].name = "Ana".to_owned();
        seats.set_seat_connection(0, ConnectionState::Reconnecting);
        seats.launch_prefs.resolution = ResolutionPref::Qhd1440;
        let snap2 = seats.snapshot(&s, false, 16, 8, 1);
        let diff = compute_diff(seats.last_snapshot.as_ref().unwrap(), &snap2);
        assert!(diff.players.len() >= 2);
        assert!(!diff.devices.is_empty());
        assert!(diff.options.len() >= 4);

        let dock_compat = seats.compat_for_selected(&s).unwrap();
        let card_compat = s.games[s.selected].compat_report(&seats.to_active_seats(s.seats), s.collection);
        assert_eq!(dock_compat, card_compat);

        assert!(seats.delete_profile(id).is_some());
        assert!(seats.profiles.is_empty());
    }

    #[test]
    fn restored_seats_follow_the_current_pad_inventory() {
        let s = State::default();
        let mut seats = SeatState::default();
        let pad = seats.link_simulated_pad(0);
        seats.configs[0].device = SeatDevice::Gamepad;
        seats.configs[0].binding = Some(pad);
        seats.set_seat_connection(0, ConnectionState::Connected);
        seats.save_profile("Mando", 3, true, 8, 6, 0).unwrap();
        let id = seats.profiles[0].id;
        let snap = seats.snapshot(&s, true, 8, 6, 0);

        for connected in [false, true] {
            for from_profile in [true, false] {
                let expected = if connected {
                    ConnectionState::Connected
                } else {
                    ConnectionState::Disconnected
                };
                seats.set_seat_connection(0, expected);
                if from_profile {
                    seats.apply_profile(id).unwrap();
                } else {
                    seats.apply_snapshot(&snap);
                }
                assert_eq!(seats.configs[0].connection, expected);
                assert_eq!(seats.resolve(1, false)[0].problem.is_none(), connected);
            }
        }
    }

    #[test]
    fn legacy_link_only_reacts_to_changes() {
        let mut seats = SeatState::default();
        seats.set_seat_connection(1, ConnectionState::Reconnecting);
        seats.save_profile("P2", 2, true, 8, 6, 0).unwrap();
        let id = seats.profiles[0].id;
        seats.sync_legacy_link(false);
        assert_eq!(seats.configs[1].connection, ConnectionState::Reconnecting);

        seats.sync_legacy_link(true);
        assert_eq!(seats.configs[1].connection, ConnectionState::Connected);
        assert!(seats.configs[1].binding.is_some());

        // El estado restaurado de P2 no lo pisa el enlace anterior.
        seats.apply_profile(id).unwrap();
        seats.sync_legacy_link(seats.legacy_linked);
        assert_eq!(seats.configs[1].connection, ConnectionState::Reconnecting);

        seats.sync_legacy_link(true);
        seats.sync_legacy_link(false);
        assert_eq!(seats.configs[1].connection, ConnectionState::Disconnected);
        assert!(seats.connected_pads.is_empty());
    }

    #[test]
    fn split_zones_cover_one_through_eight_players_within_monitor() {
        let monitor = Rect::from_min_size(Pos2::ZERO, vec2(640.0, 360.0));
        for count in 1..=8 {
            let rects = split_zone_rects(monitor, count);
            assert_eq!(rects.len(), count);
            for r in rects {
                assert!(r.width() > 0.0 && r.height() > 0.0);
                assert!(r.left() >= monitor.left() - 0.1 && r.right() <= monitor.right() + 0.1);
                assert!(r.top() >= monitor.top() - 0.1 && r.bottom() <= monitor.bottom() + 0.1);
            }
        }
    }

    #[test]
    fn pad_poll_updates_reconnection_and_live_highlight() {
        let mut seats = SeatState::default();
        let pad = seats.link_simulated_pad(1);
        seats.configs[1].device = SeatDevice::Gamepad;
        seats.configs[1].binding = Some(pad.clone());
        seats.configs[1].connection = ConnectionState::Connected;

        // Disappear in next poll -> transitions to Reconnecting.
        seats.apply_pad_poll(1.0, vec![]);
        assert_eq!(seats.configs[1].connection, ConnectionState::Reconnecting);

        // Return with button activity -> Connected + highlighted.
        seats.apply_pad_poll(2.0, vec![(pad, true)]);
        assert_eq!(seats.configs[1].connection, ConnectionState::Connected);
        assert!(seats.pad_highlight_until[1] > 2.0);
    }
}
