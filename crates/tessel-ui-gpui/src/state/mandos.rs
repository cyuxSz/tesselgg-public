//! Quién usa qué dispositivo. Sin mandos ni ventana: todo se puede probar.

use std::collections::HashMap;

use serde::{Deserialize, Deserializer, Serialize};
use tessel_input::{
    controller_profiles::{NormalizedPadState, PhysicalGamepadModel},
    gamepad::{EAST, MAX_PADS, PadEvent, PadNotice, PadReader, RumbleStatus, SOUTH},
};

use super::SessionStore;
use crate::idioma::{self, Idioma};
use crate::segundo_plano::Estado;
use crate::teso::Mando;

/// Lo que se le dice al usuario. `None`: ya se ve en la sección Mandos.
pub fn notice_text(notice: PadNotice, idioma: Idioma) -> Option<&'static str> {
    Some(match notice {
        PadNotice::Unavailable => return None,
        PadNotice::OnlyXbox => idioma::mandos::AVISO_SOLO_XBOX.get(idioma),
        PadNotice::Twins => idioma::mandos::AVISO_GEMELOS.get(idioma),
        PadNotice::TooMany => idioma::mandos::AVISO_DEMASIADOS.get(idioma),
    })
}

/// Tipo de dispositivo detectado. De aquí salen el dibujo y los nombres de los botones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceKind {
    KeyboardMouse,
    Xbox,
    PlayStation,
    Nintendo,
    JoyConPair,
    /// Uno suelto, en horizontal.
    JoyConLeft,
    JoyConRight,
    Handheld,
    Phone,
    Generic,
}

impl From<PhysicalGamepadModel> for DeviceKind {
    fn from(model: PhysicalGamepadModel) -> Self {
        use PhysicalGamepadModel::*;
        match model {
            Xbox360 | XboxOneOrSeries => Self::Xbox,
            PlayStation4DualShock4 | PlayStation5DualSense => Self::PlayStation,
            Switch1ProController | Switch2ProController => Self::Nintendo,
            Switch1JoyConPair | Switch2JoyConPair => Self::JoyConPair,
            JoyConLeft => Self::JoyConLeft,
            JoyConRight => Self::JoyConRight,
            GenericSdlHid => Self::Generic,
        }
    }
}

impl DeviceKind {
    pub fn label(self, idioma: Idioma) -> &'static str {
        match self {
            Self::KeyboardMouse => idioma::mandos::DISP_TECLADO_RATON.get(idioma),
            Self::Xbox => idioma::mandos::DISP_XBOX.get(idioma),
            Self::PlayStation => idioma::mandos::DISP_PLAYSTATION.get(idioma),
            Self::Nintendo => idioma::mandos::DISP_NINTENDO.get(idioma),
            Self::JoyConPair => idioma::mandos::DISP_JOYCON_PAR.get(idioma),
            Self::JoyConLeft => idioma::mandos::DISP_JOYCON_IZQ.get(idioma),
            Self::JoyConRight => idioma::mandos::DISP_JOYCON_DER.get(idioma),
            Self::Handheld => idioma::mandos::DISP_PORTATIL.get(idioma),
            Self::Phone => idioma::mandos::DISP_TELEFONO.get(idioma),
            Self::Generic => idioma::mandos::DISP_GENERICO.get(idioma),
        }
    }

    /// Lo que está impreso en los botones de abajo, derecha, izquierda y arriba. El de abajo
    /// elige y el de la derecha vuelve en todos los mandos.
    pub fn face_labels(self) -> [&'static str; 4] {
        match self {
            Self::PlayStation => ["✕", "○", "□", "△"],
            Self::Nintendo | Self::JoyConPair => ["B", "A", "Y", "X"],
            // De lado, los botones giran con el mando.
            Self::JoyConLeft => ["←", "↓", "↑", "→"],
            Self::JoyConRight => ["A", "X", "B", "Y"],
            Self::Generic => ["1", "2", "3", "4"],
            Self::Xbox | Self::Handheld | Self::Phone | Self::KeyboardMouse => ["A", "B", "X", "Y"],
        }
    }

    /// Lo que sostiene el Teso del asiento.
    pub fn mando(self) -> Mando {
        match self {
            Self::KeyboardMouse => Mando::Teclado,
            Self::Xbox => Mando::Xbox,
            Self::PlayStation => Mando::PlayStation,
            Self::Nintendo | Self::JoyConPair | Self::JoyConLeft | Self::JoyConRight => {
                Mando::Nintendo
            }
            Self::Handheld | Self::Generic => Mando::Generico,
            Self::Phone => Mando::Telefono,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeatDevice {
    pub kind: DeviceKind,
    /// Hueco del mando. `None` en el teclado y en los mandos de muestra.
    pub pad: Option<usize>,
    pub connected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// Tomó este asiento.
    New(usize),
    /// Ya tenía este.
    Already(usize),
    Full,
}

impl SessionStore {
    pub fn device(&self, seat: usize) -> Option<SeatDevice> {
        self.seats.get(seat)?.device
    }

    /// Mandos conectados, tengan asiento o no.
    pub fn connected_pads(&self) -> usize {
        let samples = self
            .seats
            .iter()
            .filter_map(|seat| seat.device)
            .filter(|d| d.connected && d.pad.is_none() && d.kind != DeviceKind::KeyboardMouse);
        self.pads.iter().flatten().count() + samples.count()
    }

    pub fn seat_of_pad(&self, pad: usize) -> Option<usize> {
        self.seats
            .iter()
            .position(|seat| seat.device.is_some_and(|d| d.pad == Some(pad)))
    }

    fn keyboard_seat(&self) -> Option<usize> {
        self.seats.iter().position(|seat| {
            seat.device
                .is_some_and(|d| d.kind == DeviceKind::KeyboardMouse)
        })
    }

    /// Mandos conectados que nadie usa todavía.
    pub fn loose_pads(&self) -> Vec<usize> {
        (0..MAX_PADS)
            .filter(|&pad| self.pads[pad].is_some() && self.seat_of_pad(pad).is_none())
            .collect()
    }

    /// Apareció un mando. Si su hueco ya tenía asiento, lo recupera; si falta confirmar que es el
    /// mismo, todavía no.
    pub fn pad_seen(&mut self, pad: usize, kind: DeviceKind) {
        let Some(slot) = self.pads.get_mut(pad) else {
            return;
        };
        let arrived = slot.replace(kind) != Some(kind);
        let doubtful = std::mem::take(&mut self.doubtful[pad]);
        if self.unsure[pad] {
            return;
        }
        if let Some(seat) = self.seat_of_pad(pad) {
            self.seats[seat].device = Some(SeatDevice {
                kind,
                pad: Some(pad),
                connected: true,
            });
        } else if arrived {
            self.ask_waiting(pad, kind, doubtful);
        }
    }

    /// Puede ser el que otro asiento sigue esperando: uno que rechazó a un mando parecido, del mismo
    /// tipo, y por el que a este no se le ha preguntado. Con `any`, cualquiera que espere uno así, aunque
    /// recuerde otro hueco. Verdadero si ahora falta confirmarlo ahí.
    fn ask_waiting(&mut self, pad: usize, kind: DeviceKind, any: bool) -> bool {
        let found = self.seats.iter().enumerate().position(|(i, seat)| {
            let waits = |device: SeatDevice| {
                device.kind == kind
                    && !device.connected
                    && match device.pad {
                        None => seat.reserved || any,
                        Some(old) => any && self.pads[old].is_none(),
                    }
            };
            !self.has_refused(pad, i) && seat.device.is_some_and(waits)
        });
        let Some(seat) = found.map(|i| &mut self.seats[i]) else { return false };
        seat.reserved = true;
        if let Some(old) = seat.device.as_mut().and_then(|device| device.pad.replace(pad)) {
            self.forget_doubt(old);
        }
        self.unsure[pad] = true;
        true
    }

    /// Ese mando ya dijo que no es el de ese asiento.
    fn has_refused(&self, pad: usize, seat: usize) -> bool {
        1_u32.checked_shl(seat as u32).is_none_or(|bit| self.refused[pad] & bit != 0)
    }

    /// `pad` no es el de `seat`, y a otro mando sin confirmar se le iba a preguntar por un asiento que
    /// podría ser el suyo: cambian de pregunta. Pasa al volver de un juego con dos mandos iguales que el
    /// sistema da en otro orden. Verdadero si cambiaron.
    fn trade_doubts(&mut self, pad: usize, kind: DeviceKind, seat: usize) -> bool {
        let found = self.seats.iter().enumerate().find_map(|(i, other)| {
            let device = other.device.filter(|device| device.kind == kind)?;
            let theirs = device.pad.filter(|&theirs| theirs != pad && self.unsure[theirs])?;
            let fits = i != seat && !self.has_refused(pad, i) && !self.has_refused(theirs, seat);
            fits.then_some((i, theirs))
        });
        let Some((other, theirs)) = found else { return false };
        for (seat, pad) in [(other, pad), (seat, theirs)] {
            // Ya no es el hueco que recordaba: si se van sin contestar, espera a uno así.
            self.seats[seat].reserved = true;
            if let Some(device) = &mut self.seats[seat].device {
                device.pad = Some(pad);
            }
        }
        self.unsure[pad] = true;
        // Lo que se le estaba preguntando era por el otro asiento.
        self.dismiss_question(theirs);
        true
    }

    /// Se fue un mando. El asiento lo espera.
    pub fn pad_gone(&mut self, pad: usize) {
        if let Some(slot) = self.pads.get_mut(pad) {
            *slot = None;
            self.refused[pad] = 0;
            self.doubtful[pad] = false;
        }
        self.dismiss_question(pad);
        for seat in &mut self.seats {
            if let Some(device) = seat
                .device
                .as_mut()
                .filter(|device| device.pad == Some(pad))
            {
                device.connected = false;
                if seat.reserved {
                    // Se fue sin contestar: el asiento puede preguntarle a otro.
                    device.pad = None;
                    self.unsure[pad] = false;
                }
            }
        }
    }

    /// En ese hueco ahora hay otro mando. Quien esperaba al de antes sigue esperando, sin
    /// quedarse con el nuevo.
    pub fn pad_replaced(&mut self, pad: usize) {
        self.pad_gone(pad);
        if let Some(seat) = self.seat_of_pad(pad)
            && let Some(device) = &mut self.seats[seat].device
        {
            device.pad = None;
        }
        self.forget_doubt(pad);
    }

    /// El mando de ese hueco parece el de antes, pero no hay prueba. El asiento lo espera hasta que
    /// alguien lo confirme. Si ese hueco no es de ningún asiento, puede ser el de otro que espera.
    pub fn pad_lookalike(&mut self, pad: usize) {
        self.pad_gone(pad);
        if self.seat_of_pad(pad).is_some() {
            self.unsure[pad] = true;
        } else if let Some(doubtful) = self.doubtful.get_mut(pad) {
            *doubtful = true;
        }
    }

    fn forget_doubt(&mut self, pad: usize) {
        if let Some(unsure) = self.unsure.get_mut(pad) {
            *unsure = false;
        }
        self.dismiss_question(pad);
    }

    fn dismiss_question(&mut self, pad: usize) {
        if self.asking == Some(pad) {
            self.asking = None;
            self.asked = false;
        }
    }

    /// Esa pregunta (`question_id`) ya se dibujó: desde ahora se puede contestar. Si ya se está
    /// haciendo otra, aunque sea sobre el mismo hueco, no cuenta para ella.
    pub fn question_shown(&mut self, question: u64) {
        self.asked |= self.asking.is_some() && self.question_id == question;
    }

    fn has_question(&self) -> bool {
        self.asking
            .is_some_and(|pad| self.seat_of_pad(pad).is_some() && self.pads[pad].is_some())
    }

    /// El aviso que está a la vista: mientras se le pregunta algo a un mando, ninguno.
    pub fn visible_notice(&self) -> Option<&str> {
        self.notice.as_deref().filter(|_| !self.has_question())
    }

    /// Un aviso que no puede esperar su turno. El mando sin confirmar vuelve a preguntar cuando
    /// pulse otro botón.
    pub fn notice_first(&mut self, notice: String) {
        self.asking = None;
        self.asked = false;
        self.notice = Some(notice);
    }

    /// El mando conectado que falta confirmar en ese asiento.
    pub fn unsure_pad(&self, seat: usize) -> Option<usize> {
        let pad = self.device(seat)?.pad?;
        (self.unsure[pad] && self.pads[pad].is_some()).then_some(pad)
    }

    /// Qué le falta a un asiento que espera su mando.
    pub fn waiting_hint(&self, seat: usize, idioma: Idioma) -> &'static str {
        if self.unsure_pad(seat).is_some() {
            idioma::mandos::PISTA_CONFIRMAR.get(idioma)
        } else {
            idioma::mandos::PISTA_RECONECTAR.get(idioma)
        }
    }

    /// La pregunta que se está haciendo, con los símbolos de ese mando.
    pub fn question(&self, idioma: Idioma) -> Option<String> {
        let pad = self.asking?;
        let seat = self.seat_of_pad(pad)?;
        let [same, other] = self.shown_labels(self.pads[pad]?);
        Some(idioma::mandos::pregunta_mismo_mando(idioma, seat + 1, same, other))
    }

    /// Un mando sin confirmar pulsó un botón. La primera vez solo se pregunta; cuando la pregunta
    /// a la vista es la suya, el botón de abajo dice que sí y el de la derecha que es otro.
    pub fn unsure_pressed(&mut self, pad: usize, buttons: u16) -> Option<Link> {
        if self.asking != Some(pad) {
            self.ask(pad);
            return None;
        }
        // Otra pulsación que llegó a la vez: nadie había visto la pregunta.
        if !self.asked {
            return None;
        }
        match (buttons & SOUTH != 0, buttons & EAST != 0) {
            (true, false) => self.settle_pad(pad, true),
            (false, true) => {
                let link = self.settle_pad(pad, false);
                if link.is_none() {
                    self.ask(pad);
                }
                link
            }
            _ => None,
        }
    }

    fn ask(&mut self, pad: usize) {
        self.asking = Some(pad);
        self.asked = false;
        self.question_id += 1;
    }

    /// Alguien dijo si el mando sin confirmar es el de su asiento. Si es otro, puede ser el que espera
    /// otro asiento, y falta confirmarlo ahí (`None`); si no, toma uno libre.
    pub fn settle_pad(&mut self, pad: usize, same: bool) -> Option<Link> {
        if self.unsure[pad]
            && let Some(kind) = self.pads[pad]
            && let Some(seat) = self.seat_of_pad(pad)
        {
            self.forget_doubt(pad);
            self.seats[seat].reserved = !same;
            if same {
                self.pad_seen(pad, kind);
            } else {
                if let Some(device) = &mut self.seats[seat].device {
                    device.pad = None;
                }
                self.refused[pad] |= 1_u32.checked_shl(seat as u32).unwrap_or(0);
                if self.ask_waiting(pad, kind, true) || self.trade_doubts(pad, kind, seat) {
                    return None;
                }
            }
        }
        Some(self.link_pad(pad))
    }

    /// El mando pulsó un botón: toma el primer asiento libre.
    pub fn link_pad(&mut self, pad: usize) -> Link {
        if let Some(seat) = self.seat_of_pad(pad) {
            return Link::Already(seat);
        }
        match self.seats.iter().position(|seat| seat.device.is_none()) {
            Some(seat) if self.link_pad_to(seat, pad) => Link::New(seat),
            _ => Link::Full,
        }
    }

    /// Da un mando conectado y sin dueño a un asiento libre.
    pub fn link_pad_to(&mut self, seat: usize, pad: usize) -> bool {
        let Some(kind) = self.pads.get(pad).copied().flatten() else {
            return false;
        };
        self.seat_of_pad(pad).is_none()
            && self.sit(
                seat,
                SeatDevice {
                    kind,
                    pad: Some(pad),
                    connected: true,
                },
            )
    }

    /// El usuario eligió jugar con teclado y ratón. Solo hay uno: si otro lo usa, no se lo quita.
    pub fn link_keyboard(&mut self, seat: usize, idioma: Idioma) -> Result<(), String> {
        match self.keyboard_seat() {
            Some(owner) if owner == seat => return Ok(()),
            Some(owner) => {
                return Err(idioma::mandos::teclado_en_uso(idioma, owner + 1));
            }
            None => {}
        }
        let device = SeatDevice {
            kind: DeviceKind::KeyboardMouse,
            pad: None,
            connected: true,
        };
        if self.sit(seat, device) {
            Ok(())
        } else {
            Err(idioma::mandos::ASIENTO_OCUPADO.get(idioma).to_owned())
        }
    }

    fn sit(&mut self, seat: usize, device: SeatDevice) -> bool {
        match self.seats.get_mut(seat) {
            Some(slot) if slot.device.is_none() => {
                slot.device = Some(device);
                slot.reserved = false;
            }
            _ => return false,
        }
        // En grupo, quien se suma aparece en la mesa.
        if self.multi_mode && seat >= usize::from(self.player_count) {
            self.set_player_count(seat as u8 + 1);
        }
        true
    }

    pub fn unlink(&mut self, seat: usize) {
        if let Some(slot) = self.seats.get_mut(seat)
            && let Some(pad) = slot.device.take().and_then(|device| device.pad)
        {
            self.forget_doubt(pad);
        }
        // Lo que ese asiento espere después ya es otra pregunta.
        if let Some(bit) = 1_u32.checked_shl(seat as u32) {
            self.refused.iter_mut().for_each(|refused| *refused &= !bit);
        }
    }

    /// Con qué botones se elige y se vuelve, según el último mando usado. Si ya no está, según el
    /// primero de la mesa.
    pub fn sofa_labels(&self) -> [&'static str; 2] {
        let used = self.last_pad.filter(|&pad| self.seat_of_pad(pad).is_some());
        let kind = used
            .and_then(|pad| self.pads.get(pad).copied().flatten())
            .or_else(|| {
                let mut devices = self.seats.iter().filter_map(|seat| seat.device);
                devices
                    .find(|d| d.connected && d.kind != DeviceKind::KeyboardMouse)
                    .map(|d| d.kind)
            })
            .unwrap_or(DeviceKind::Xbox);
        self.shown_labels(kind)
    }

    /// Los dos botones de un mando: el de abajo y el de la derecha.
    fn shown_labels(&self, kind: DeviceKind) -> [&'static str; 2] {
        let shown = match kind {
            DeviceKind::Nintendo | DeviceKind::JoyConPair if !self.swap_abxy => DeviceKind::Xbox,
            kind => kind,
        };
        let [south, east, ..] = shown.face_labels();
        [south, east]
    }

    /// Cuántas tarjetas enseña la portada de Mandos: la mesa, quien tenga dispositivo y uno libre.
    pub fn shown_seats(&self) -> usize {
        let table = if self.multi_mode { self.player_count } else { 1 };
        let last = self.seats.iter().rposition(|seat| seat.device.is_some());
        let used = usize::from(table).max(last.map_or(0, |i| i + 1));
        let has_free = self.seats[..used].iter().any(|seat| seat.device.is_none());
        (used + usize::from(!has_free)).min(self.seats.len())
    }

    /// Dispositivos de muestra; solo con `--demo`.
    pub fn seat_samples(&mut self) {
        for (seat, kind, connected) in [
            (0, DeviceKind::KeyboardMouse, true),
            (1, DeviceKind::Xbox, true),
            (2, DeviceKind::PlayStation, true),
            (3, DeviceKind::Nintendo, false),
        ] {
            self.seats[seat].device = Some(SeatDevice {
                kind,
                pad: None,
                connected,
            });
        }
    }
}

/// Lo que cambia muchas veces por segundo, aparte de la sesión para no redibujarlo todo.
#[derive(Debug, Default)]
pub struct ControllerStore {
    /// El hilo que lee. `None` si este sistema no puede o no arrancó.
    pub reader: Option<PadReader>,
    /// Ya se sabe que en este sistema no hay forma de leer mandos.
    pub unavailable: bool,
    pub live: [Option<NormalizedPadState>; MAX_PADS],
    pub rumble: [Option<RumbleStatus>; MAX_PADS],
    window_active: bool,
    /// El lanzamiento en curso: los mandos son del juego hasta que se vuelva a esta ventana.
    playing: Option<u64>,
    /// El lanzamiento que devolvió los mandos porque se cerró al empezar. Si su juego aparece, los
    /// recupera.
    returned: Option<u64>,
    /// Cambia cada vez que se deja de leer.
    turn: u64,
}

impl ControllerStore {
    pub fn reading(&self) -> bool {
        self.window_active && self.playing.is_none()
    }

    /// El turno de lectura en curso. Lo que se deja para después solo vale si sigue siendo el
    /// mismo: perder el foco o lanzar un juego lo anula, aunque luego se vuelva a leer.
    pub fn turn(&self) -> Option<u64> {
        self.reading().then_some(self.turn)
    }

    fn sync(&mut self) {
        let reading = self.reading();
        if !reading {
            self.turn += 1;
            // Nada queda pulsado en el dibujo.
            for pad in self.live.iter_mut().flatten() {
                *pad = NormalizedPadState::default();
            }
        }
        if let Some(reader) = &self.reader {
            reader.set_turn(self.turn());
        }
    }

    /// No hay de dónde leer: el hilo ya terminó.
    pub fn no_source(&mut self) {
        self.reader = None;
        self.unavailable = true;
    }

    pub fn attach(&mut self, reader: PadReader) {
        self.reader = Some(reader);
        self.sync();
    }

    pub fn set_window_active(&mut self, active: bool) {
        if active && !self.window_active {
            self.playing = None;
            self.returned = None;
        }
        self.window_active = active;
        self.sync();
    }

    pub fn game_launched(&mut self, launch: u64) {
        self.playing = Some(launch);
        self.returned = None;
        self.sync();
    }

    /// Ese lanzamiento falló. Si ya hay otro en curso, los mandos siguen siendo del otro.
    pub fn launch_failed(&mut self, launch: u64) {
        if self.playing == Some(launch) {
            self.back_from_game();
        }
    }

    /// Cambió lo que se sabe del juego de ese lanzamiento. Al terminar, los mandos vuelven, aunque el
    /// juego nunca le haya quitado el foco a esta ventana. También si se cerró al empezar, sin esperar a
    /// darlo por perdido: si aparece después, vuelven a ser suyos.
    pub(crate) fn game_changed(&mut self, launch: u64, estado: Estado) {
        let ours = self.playing == Some(launch);
        match estado {
            Estado::SeCerro if ours => {
                self.back_from_game();
                self.returned = Some(launch);
            }
            Estado::Jugando if self.returned == Some(launch) => self.game_launched(launch),
            _ if estado.es_final() && ours => self.back_from_game(),
            _ => {}
        }
    }

    /// El usuario volvió a usar esta ventana.
    pub fn back_from_game(&mut self) {
        self.returned = None;
        if self.playing.take().is_some() {
            self.sync();
        }
    }

    /// Atiende lo que contó el hilo. Falso si lo que se movió o se pulsó es de un turno que ya
    /// acabó: pudo quedarse en camino durante una pausa.
    pub fn hear(&mut self, turn: u64, event: &PadEvent) -> bool {
        let input = matches!(
            event,
            PadEvent::Seen { .. }
                | PadEvent::State { .. }
                | PadEvent::Pressed { .. }
                | PadEvent::Moved { .. }
        );
        (!input || self.turn() == Some(turn)) && self.apply(event)
    }

    /// Guarda lo leído. Falso si llegó tarde, cuando ya no se debía leer.
    fn apply(&mut self, event: &PadEvent) -> bool {
        match *event {
            PadEvent::Gone { slot } => self.live[slot] = None,
            // Pasaron de verdad, aunque ya no se lea.
            PadEvent::Stranger { .. } | PadEvent::Lookalike { .. } | PadEvent::Notice(_) => {}
            PadEvent::Rumble { slot, status } => {
                if let Some(shown) = self.rumble.get_mut(slot) {
                    *shown = Some(status);
                }
            }
            _ if !self.reading() => return false,
            PadEvent::Seen { slot, state, .. } => {
                self.live[slot] = Some(state);
                self.rumble[slot] = None;
            }
            PadEvent::State { slot, state } => self.live[slot] = Some(state),
            PadEvent::Pressed { .. } | PadEvent::Moved { .. } => {}
        }
        true
    }

    /// Por qué no se puede probar la vibración de un asiento, o `None` si se puede.
    pub fn rumble_blocked(&self, device: Option<SeatDevice>, idioma: Idioma) -> Option<&'static str> {
        match device {
            None => Some(idioma::mandos::VIBRAR_VINCULA.get(idioma)),
            Some(d) if d.kind == DeviceKind::KeyboardMouse => {
                Some(idioma::mandos::VIBRAR_TECLADO.get(idioma))
            }
            Some(d) if !d.connected => Some(idioma::mandos::VIBRAR_DESCONECTADO.get(idioma)),
            Some(d) if d.pad.is_none() => Some(idioma::mandos::VIBRAR_MUESTRA.get(idioma)),
            _ if self.reader.is_none() => Some(idioma::mandos::MANDOS_NO_DISPONIBLES.get(idioma)),
            _ => None,
        }
    }

    pub fn rumble_text(&self, device: Option<SeatDevice>, idioma: Idioma) -> &'static str {
        if let Some(why) = self.rumble_blocked(device, idioma) {
            return why;
        }
        let pad = device.and_then(|d| d.pad);
        match pad.and_then(|pad| self.rumble[pad]) {
            // SDL lo pasa a otro modo para que vibre, y así se queda hasta apagarlo.
            None if device.is_some_and(|d| d.kind == DeviceKind::PlayStation) => {
                idioma::mandos::VIBRAR_LISTO_BT.get(idioma)
            }
            None => idioma::mandos::VIBRAR_LISTO.get(idioma),
            Some(RumbleStatus::Started) => idioma::mandos::VIBRAR_EN_CURSO.get(idioma),
            Some(RumbleStatus::Stopped) => idioma::mandos::VIBRAR_HECHO.get(idioma),
            Some(RumbleStatus::NotConnected) => idioma::mandos::VIBRAR_NO_CONECTADO.get(idioma),
            Some(RumbleStatus::Unsupported) => idioma::mandos::VIBRAR_NO_SOPORTADO.get(idioma),
            Some(RumbleStatus::Failed) => idioma::mandos::VIBRAR_RECHAZADO.get(idioma),
        }
    }
}

pub type Remaps = HashMap<String, String>;

pub fn remap_button(remaps: &mut Remaps, button: impl Into<String>, action: impl Into<String>) {
    let button = button.into();
    let action = action.into();

    remaps.retain(|mapped_button, mapped_action| {
        mapped_button == &button || mapped_action != &action
    });
    remaps.insert(button, action);
}

/// Lo que pidió el jugador con un botón. Se guarda esto y no el mapeo entero, que en pantalla puede
/// estar atrasado: así no se deshace lo que otra ventana cambió en otros botones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CambioBoton {
    Asignar { boton: String, accion: String },
    /// Vuelve a lo de siempre.
    Quitar(String),
}

impl CambioBoton {
    pub fn aplicar(&self, remaps: &mut Remaps) {
        match self {
            Self::Asignar { boton, accion } => remap_button(remaps, boton, accion),
            Self::Quitar(boton) => {
                remaps.remove(boton);
            }
        }
    }
}

/// Lo que cambió un jugador. El teclado va aparte para que un dispositivo no pise al otro.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SeatProfile {
    pub pad: Remaps,
    pub keyboard: Remaps,
}

impl SeatProfile {
    pub fn remaps(&self, keyboard: bool) -> &Remaps {
        if keyboard { &self.keyboard } else { &self.pad }
    }

    pub fn remaps_mut(&mut self, keyboard: bool) -> &mut Remaps {
        if keyboard {
            &mut self.keyboard
        } else {
            &mut self.pad
        }
    }

    pub fn label(&self, idioma: Idioma) -> String {
        idioma::mandos::resumen_perfil_propio(idioma, self.pad.len() + self.keyboard.len())
    }

    pub fn label_without_profile(&self, idioma: Idioma) -> String {
        idioma::mandos::resumen_sin_perfil(idioma, self.pad.len() + self.keyboard.len())
    }
}

/// Rescata lo que se entienda de los perfiles guardados. El segundo valor dice si se perdió algo.
/// Un botón o una acción que esta versión no conoce no es un error, y tampoco un noveno jugador.
pub fn read_profiles(value: &serde_json::Value) -> (Vec<SeatProfile>, bool) {
    use serde_json::Value;
    let mut lost = false;
    let seats = match value {
        Value::Null => return (Vec::new(), false),
        Value::Array(seats) => seats,
        _ => return (Vec::new(), true),
    };
    let mut profiles = Vec::with_capacity(seats.len());
    for seat in seats {
        let mut profile = SeatProfile::default();
        match seat {
            Value::Object(seat) => {
                for (name, map) in seat {
                    let keyboard = match name.as_str() {
                        "pad" => false,
                        "keyboard" => true,
                        _ => {
                            lost = true;
                            continue;
                        }
                    };
                    let Value::Object(map) = map else {
                        lost |= !map.is_null();
                        continue;
                    };
                    for (button, action) in map {
                        match action.as_str() {
                            Some(action) if !action.trim().is_empty() && !button.trim().is_empty() => {
                                profile
                                    .remaps_mut(keyboard)
                                    .insert(button.clone(), action.to_owned());
                            }
                            _ => lost = true,
                        }
                    }
                }
            }
            other => lost |= !other.is_null(),
        }
        // Aunque no se entienda, ocupa su lugar: los demás jugadores no se recorren.
        profiles.push(profile);
    }
    (profiles, lost)
}

pub(super) fn saved_profiles<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<SeatProfile>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(read_profiles(&value).0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        sync::{Arc, Mutex},
        time::{Duration, Instant},
    };
    use tessel_input::gamepad::{PadPoller, PadSource};

    #[test]
    fn remap_button_replaces_duplicate_actions_without_panicking() {
        let mut remaps = HashMap::new();

        remap_button(&mut remaps, "A", "Confirmar");
        remap_button(&mut remaps, "B", "Cancelar");
        remap_button(&mut remaps, "X", "Confirmar");
        remap_button(&mut remaps, "X", "Acción 1");

        assert_eq!(remaps.get("A"), None);
        assert_eq!(remaps.get("B").map(String::as_str), Some("Cancelar"));
        assert_eq!(remaps.get("X").map(String::as_str), Some("Acción 1"));
        assert_eq!(remaps.len(), 2);
    }

    /// Mandos simulados conectados a una sesión, como lo hace la ventana.
    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<[Option<u16>; MAX_PADS]>>);

    impl PadSource for Fake {
        fn read(&mut self, slot: usize) -> Option<NormalizedPadState> {
            self.0.lock().unwrap()[slot]
                .map(|b| NormalizedPadState::from_xinput(b, (0, 0), (0, 0), (0, 0)))
        }
        fn model(&mut self, _: usize) -> PhysicalGamepadModel {
            PhysicalGamepadModel::XboxOneOrSeries
        }
        fn rumble(&mut self, _: usize, _: u16) -> bool {
            true
        }
    }

    struct Table {
        fake: Fake,
        poller: PadPoller<Fake>,
        session: SessionStore,
        links: Vec<Link>,
        now: Instant,
    }

    impl Table {
        fn new() -> Self {
            let fake = Fake::default();
            let mut poller = PadPoller::new(fake.clone());
            poller.set_active(true);
            Self {
                fake,
                poller,
                session: SessionStore::default(),
                links: Vec::new(),
                now: Instant::now(),
            }
        }
        /// Deja los mandos así y espera lo bastante para que se noten.
        fn pads(&mut self, pads: [Option<u16>; MAX_PADS]) {
            *self.fake.0.lock().unwrap() = pads;
            self.now += Duration::from_secs(2);
            let (session, links) = (&mut self.session, &mut self.links);
            self.poller.tick(self.now, &mut |event| match event {
                PadEvent::Seen { slot, model, .. } => session.pad_seen(slot, model.into()),
                PadEvent::Gone { slot } => session.pad_gone(slot),
                PadEvent::Pressed { slot, .. } => links.push(session.link_pad(slot)),
                _ => {}
            });
        }
        /// Igual, con los demás huecos vacíos.
        fn first_pads(&mut self, first: [Option<u16>; 4]) {
            let mut pads = [None; MAX_PADS];
            pads[..4].copy_from_slice(&first);
            self.pads(pads);
        }
        fn seats(&self) -> Vec<Option<usize>> {
            self.session
                .seats
                .iter()
                .map(|s| s.device.and_then(|d| d.pad))
                .collect()
        }
    }

    const IDLE: Option<u16> = Some(0);
    const PRESS: Option<u16> = Some(SOUTH);

    #[test]
    fn without_pads_nobody_is_invented() {
        let mut table = Table::new();
        table.pads([None; MAX_PADS]);
        assert!(table.session.seats.iter().all(|seat| seat.device.is_none()));
        assert_eq!(table.session.connected_pads(), 0);
        assert_eq!(table.session.shown_seats(), 1);
    }

    #[test]
    fn pressing_takes_the_first_free_seat() {
        let mut table = Table::new();
        table.first_pads([None, None, IDLE, None]);
        // Conectado no es vinculado.
        assert_eq!(table.session.connected_pads(), 1);
        assert_eq!(table.session.loose_pads(), [2]);
        assert!(table.links.is_empty());
        table.first_pads([None, None, PRESS, None]);
        assert_eq!(table.links, [Link::New(0)]);
        let device = table.session.device(0).unwrap();
        assert_eq!(
            (device.kind, device.pad, device.connected),
            (DeviceKind::Xbox, Some(2), true)
        );
        table.first_pads([None, None, IDLE, None]);
        table.first_pads([None, None, PRESS, None]);
        assert_eq!(table.links, [Link::New(0), Link::Already(0)]);
    }

    #[test]
    fn two_pads_at_once_get_different_seats() {
        let mut table = Table::new();
        table.session.link_keyboard(0, Idioma::Es).unwrap();
        table.first_pads([IDLE, IDLE, None, None]);
        table.first_pads([PRESS, PRESS, None, None]);
        assert_eq!(table.links, [Link::New(1), Link::New(2)]);
        assert_eq!(table.seats()[..4], [None, Some(0), Some(1), None]);
    }

    #[test]
    fn full_seats_are_never_taken_away() {
        let mut table = Table::new();
        for seat in &mut table.session.seats {
            seat.device = Some(SeatDevice {
                kind: DeviceKind::Generic,
                pad: None,
                connected: false,
            });
        }
        let before = table.session.seats.clone();
        table.first_pads([IDLE, None, None, None]);
        table.first_pads([PRESS, None, None, None]);
        assert_eq!(table.links, [Link::Full]);
        assert_eq!(table.session.seats, before);
        assert_eq!(table.session.shown_seats(), 8);
    }

    #[test]
    fn a_seat_waits_for_its_pad_and_gets_it_back() {
        let mut table = Table::new();
        table.first_pads([IDLE, IDLE, None, None]);
        table.first_pads([PRESS, IDLE, None, None]);
        table.first_pads([IDLE, PRESS, None, None]);
        table.first_pads([None, IDLE, None, None]);
        let lost = table.session.device(0).unwrap();
        assert!(!lost.connected && lost.pad == Some(0));
        assert_eq!(table.session.connected_pads(), 1);

        // Otro mando no se queda con el asiento que espera.
        table.first_pads([None, IDLE, IDLE, None]);
        table.first_pads([None, IDLE, PRESS, None]);
        assert_eq!(table.seats()[..3], [Some(0), Some(1), Some(2)]);

        table.first_pads([IDLE, IDLE, IDLE, None]);
        assert!(table.session.device(0).unwrap().connected);
        assert_eq!(table.links.len(), 3);
    }

    #[test]
    fn eight_pads_fill_the_table() {
        let mut table = Table::new();
        table.pads([IDLE; MAX_PADS]);
        assert_eq!(table.session.loose_pads().len(), 8);
        table.pads([PRESS; MAX_PADS]);
        assert_eq!(table.links, (0..8).map(Link::New).collect::<Vec<_>>());
        assert_eq!((table.session.connected_pads(), table.session.shown_seats()), (8, 8));
        // Se va el del medio: nadie se mueve y su asiento lo espera.
        let mut pads = [IDLE; MAX_PADS];
        pads[4] = None;
        table.pads(pads);
        assert_eq!(table.seats(), (0..8).map(Some).collect::<Vec<_>>());
        assert!(!table.session.device(4).unwrap().connected);
        table.pads([IDLE; MAX_PADS]);
        assert!(table.session.device(4).unwrap().connected);
    }

    #[test]
    fn another_pad_never_inherits_a_waiting_seat() {
        let mut session = SessionStore::default();
        session.pad_seen(0, DeviceKind::Xbox);
        session.link_pad(0);
        session.pad_gone(0);
        session.pad_replaced(0);
        session.pad_seen(0, DeviceKind::PlayStation);
        let waiting = session.device(0).unwrap();
        assert!(!waiting.connected && waiting.pad.is_none() && waiting.kind == DeviceKind::Xbox);
        assert_eq!(session.link_pad(0), Link::New(1));
        // Sin asiento de por medio no pasa nada.
        session.pad_replaced(5);
        session.pad_replaced(99);
    }

    /// Dos mandos sentados; el primero volvió y falta saber si es el mismo.
    fn in_doubt() -> SessionStore {
        let mut session = SessionStore::default();
        for (pad, kind) in [DeviceKind::PlayStation, DeviceKind::Xbox].into_iter().enumerate() {
            session.pad_seen(pad, kind);
            session.link_pad(pad);
        }
        session.pad_lookalike(0);
        assert_eq!(
            (session.unsure_pad(0), session.waiting_hint(0, Idioma::Es)),
            (None, idioma::mandos::PISTA_RECONECTAR.get(Idioma::Es))
        );
        session.pad_seen(0, DeviceKind::PlayStation);
        session
    }

    #[test]
    fn a_lookalike_gets_its_seat_only_when_someone_confirms_it() {
        const NORTH: u16 = 0x8000;
        let mut session = in_doubt();
        // Está conectado y tiene sitio, pero todavía no lo maneja.
        assert_eq!(
            (session.unsure_pad(0), session.waiting_hint(0, Idioma::Es)),
            (Some(0), idioma::mandos::PISTA_CONFIRMAR.get(Idioma::Es))
        );
        assert!(!session.device(0).unwrap().connected && session.device(1).unwrap().connected);
        assert!(session.loose_pads().is_empty() && session.question(Idioma::Es).is_none());
        // La primera pulsación nunca contesta: nadie había visto la pregunta.
        assert_eq!(session.unsure_pressed(0, SOUTH), None);
        assert_eq!(session.unsure_pressed(0, SOUTH), None);
        session.question_shown(session.question_id - 1);
        assert_eq!(session.unsure_pressed(0, SOUTH), None);
        session.question_shown(session.question_id);
        let question = session.question(Idioma::Es).unwrap();
        assert!(question.contains("P1") && question.contains('✕') && question.contains('○'));
        // Ni otro botón ni los dos a la vez son una respuesta.
        for buttons in [NORTH, SOUTH | EAST, 0] {
            assert_eq!(session.unsure_pressed(0, buttons), None);
            assert!(!session.device(0).unwrap().connected && session.asking == Some(0));
        }
        assert_eq!(session.unsure_pressed(0, SOUTH), Some(Link::Already(0)));
        assert!(session.device(0).unwrap().connected);
        assert!(session.question(Idioma::Es).is_none() && session.unsure == [false; MAX_PADS]);
    }

    #[test]
    fn a_lookalike_that_is_another_sits_apart() {
        let mut session = in_doubt();
        session.unsure_pressed(0, EAST);
        session.question_shown(session.question_id);
        assert_eq!(session.unsure_pressed(0, EAST), Some(Link::New(2)));
        // El asiento sigue esperando al suyo, y el nuevo no lo toca.
        let waiting = session.device(0).unwrap();
        assert!(!waiting.connected && waiting.pad.is_none());
        assert_eq!(
            (session.seat_of_pad(0), session.waiting_hint(0, Idioma::Es)),
            (Some(2), idioma::mandos::PISTA_RECONECTAR.get(Idioma::Es))
        );
        assert!(session.device(2).unwrap().connected);
        // Sin asientos libres se queda suelto, y no recupera el dudoso.
        let mut session = in_doubt();
        for seat in &mut session.seats[2..] {
            seat.device = Some(SeatDevice { kind: DeviceKind::Generic, pad: None, connected: false });
        }
        assert_eq!(session.settle_pad(0, false), Some(Link::Full));
        assert_eq!((session.loose_pads(), session.seat_of_pad(0)), (vec![0], None));
    }

    #[test]
    fn a_seat_that_said_no_still_recognizes_its_own_pad() {
        let mut session = in_doubt();
        assert_eq!(session.settle_pad(0, false), Some(Link::New(2)));
        // Uno de otro tipo no puede ser el suyo; uno igual se pregunta, aunque llegue a otro hueco.
        session.pad_seen(4, DeviceKind::Xbox);
        assert_eq!(
            (session.unsure_pad(0), session.loose_pads()),
            (None, vec![4])
        );
        session.pad_seen(5, DeviceKind::PlayStation);
        assert_eq!(session.unsure_pad(0), Some(5));
        assert!(!session.device(0).unwrap().connected);
        // Si se va sin contestar, se le puede preguntar a otro.
        session.pad_gone(5);
        assert_eq!(
            (session.unsure_pad(0), session.unsure),
            (None, [false; MAX_PADS])
        );
        session.pad_seen(6, DeviceKind::PlayStation);
        assert_eq!(session.settle_pad(6, true), Some(Link::Already(0)));
        assert!(session.device(0).unwrap().connected);
        assert_eq!(session.seat_of_pad(0), Some(2));
        // Confirmado, el siguiente igual ya no es de nadie.
        session.pad_seen(7, DeviceKind::PlayStation);
        assert_eq!(session.loose_pads(), [4, 7]);
        // Y si se desvincula, no queda ninguna reserva.
        let mut session = in_doubt();
        session.settle_pad(0, false);
        session.unlink(0);
        session.pad_seen(5, DeviceKind::PlayStation);
        assert_eq!(session.loose_pads(), [5]);
    }

    #[test]
    fn saying_no_asks_about_the_next_seat_that_waits_for_one_like_it() {
        // P1 y P2 rechazaron cada uno a otro mando igual y siguen esperando al suyo.
        let waiting = || {
            let mut session = SessionStore::default();
            for pad in [0, 1] {
                session.pad_seen(pad, DeviceKind::PlayStation);
                session.link_pad(pad);
                session.pad_lookalike(pad);
                session.pad_seen(pad, DeviceKind::PlayStation);
            }
            for pad in [0, 1] {
                while session.settle_pad(pad, false).is_none() {}
                session.unlink(session.seat_of_pad(pad).unwrap());
                session.pad_gone(pad);
            }
            session.pad_seen(5, DeviceKind::PlayStation);
            session
        };
        let mut session = waiting();
        assert_eq!(session.unsure_pad(0), Some(5));
        session.unsure_pressed(5, EAST);
        session.question_shown(session.question_id);
        // «Es otro»: antes de sentarlo aparte se pregunta por P2, y esa pregunta hay que verla.
        assert_eq!(session.unsure_pressed(5, EAST), None);
        assert_eq!((session.unsure_pad(0), session.unsure_pad(1)), (None, Some(5)));
        assert!(session.question(Idioma::Es).unwrap().contains("P2"));
        assert_eq!(session.unsure_pressed(5, SOUTH), None);
        session.question_shown(session.question_id);
        assert_eq!(session.unsure_pressed(5, SOUTH), Some(Link::Already(1)));
        assert!(session.device(1).unwrap().connected && !session.device(0).unwrap().connected);

        // Si tampoco es ese, no se vuelve a preguntar por el primero: se sienta aparte.
        let mut session = waiting();
        assert_eq!(session.settle_pad(5, false), None);
        assert_eq!(session.settle_pad(5, false), Some(Link::New(2)));
        assert!(session.unsure_pad(0).is_none() && session.unsure_pad(1).is_none());
        // Al volver a conectarse, sí.
        session.unlink(2);
        session.pad_gone(5);
        session.pad_seen(5, DeviceKind::PlayStation);
        assert_eq!(session.unsure_pad(0), Some(5));
    }

    /// Dos iguales y sin número, sentados, que se fueron a la vez.
    fn twins_away() -> SessionStore {
        let mut session = SessionStore::default();
        for pad in [0, 1] {
            session.pad_seen(pad, DeviceKind::Xbox);
            session.link_pad(pad);
        }
        for pad in [0, 1] {
            session.pad_gone(pad);
        }
        session.set_player_count(2);
        session
    }

    fn returns(session: &mut SessionStore, pad: usize) {
        session.pad_lookalike(pad);
        session.pad_seen(pad, DeviceKind::Xbox);
    }

    #[test]
    fn twins_that_left_together_are_asked_until_each_has_its_seat() {
        // El segundo en irse vuelve primero, al hueco del otro.
        let mut session = twins_away();
        returns(&mut session, 0);
        assert_eq!(session.unsure_pad(0), Some(0));
        assert_eq!(session.settle_pad(0, false), None);
        // P2 lo esperaba en otro hueco: también se le pregunta.
        assert_eq!((session.unsure_pad(0), session.unsure_pad(1)), (None, Some(0)));
        assert_eq!(session.settle_pad(0, true), Some(Link::Already(1)));
        returns(&mut session, 1);
        assert_eq!(session.unsure_pad(0), Some(1));
        assert_eq!(session.settle_pad(1, true), Some(Link::Already(0)));
        assert_eq!((session.seat_of_pad(0), session.seat_of_pad(1)), (Some(1), Some(0)));
        assert_eq!((session.player_count, session.device(2)), (2, None));

        // Vuelven los dos antes de contestar, cada uno en el hueco del otro: cambian de pregunta.
        let mut session = twins_away();
        returns(&mut session, 0);
        returns(&mut session, 1);
        assert_eq!(session.settle_pad(0, false), None);
        assert_eq!((session.unsure_pad(0), session.unsure_pad(1)), (Some(1), Some(0)));
        assert_eq!(session.settle_pad(0, true), Some(Link::Already(1)));
        assert_eq!(session.settle_pad(1, true), Some(Link::Already(0)));
        assert_eq!((session.player_count, session.device(2)), (2, None));
    }

    #[test]
    fn a_lookalike_that_nobody_confirms_changes_nothing() {
        let mut session = twins_away();
        // Uno que sigue jugando.
        session.pad_seen(2, DeviceKind::PlayStation);
        session.link_pad(2);
        session.set_player_count(3);
        let playing = session.device(2);
        for pad in [0, 1] {
            returns(&mut session, pad);
        }
        assert_eq!((session.device(2), session.player_count, session.device(3)), (playing, 3, None));
        assert!([0, 1].iter().all(|&seat| !session.device(seat).unwrap().connected));
        // Ni ocupa un asiento ni se da por suelto.
        assert!(session.loose_pads().is_empty());
        assert_eq!(session.connected_pads(), 3);
    }

    #[test]
    fn a_lookalike_in_a_slot_of_nobody_is_asked_about_whoever_waits() {
        // El hueco 3 era de uno igual que no estaba sentado.
        let mut session = twins_away();
        returns(&mut session, 3);
        assert_eq!(session.unsure_pad(0), Some(3));
        // Se va sin contestar, y al volver se le pregunta otra vez.
        session.pad_gone(3);
        assert!(session.unsure_pad(0).is_none() && !session.unsure[3]);
        returns(&mut session, 3);
        assert_eq!(session.settle_pad(3, true), Some(Link::Already(0)));
        assert!(session.device(0).unwrap().connected);
        // Uno que sí se sabe que es otro no molesta a quien espera.
        session.pad_seen(4, DeviceKind::Xbox);
        assert_eq!((session.loose_pads(), session.unsure_pad(1)), (vec![4], None));
        // Ni uno de otro tipo.
        session.pad_lookalike(5);
        session.pad_seen(5, DeviceKind::PlayStation);
        assert_eq!(session.loose_pads(), [4, 5]);
    }

    #[test]
    fn a_late_frame_does_not_count_for_the_next_question() {
        let mut session = in_doubt();
        session.unsure_pressed(0, SOUTH);
        let first = session.question_id;
        // Se va y vuelve antes de que llegue el aviso de que la primera se dibujó.
        session.pad_gone(0);
        session.pad_seen(0, DeviceKind::PlayStation);
        session.unsure_pressed(0, SOUTH);
        session.question_shown(first);
        assert_eq!(session.unsure_pressed(0, SOUTH), None);
        session.question_shown(session.question_id);
        assert_eq!(session.unsure_pressed(0, SOUTH), Some(Link::Already(0)));
    }

    #[test]
    fn a_notice_under_a_question_has_not_been_seen() {
        let mut session = in_doubt();
        session.notice = Some("antes".to_owned());
        assert_eq!(session.visible_notice(), Some("antes"));
        session.unsure_pressed(0, SOUTH);
        assert_eq!(session.visible_notice(), None);
        // El de cerrar sin guardar no espera, y el mando sigue sin confirmar.
        session.notice_first("cierre".to_owned());
        assert_eq!(
            (session.visible_notice(), session.question(Idioma::Es)),
            (Some("cierre"), None)
        );
        assert_eq!(session.unsure_pad(0), Some(0));
    }

    #[test]
    fn only_the_pad_that_was_asked_can_answer() {
        let mut session = in_doubt();
        session.pad_lookalike(1);
        session.pad_seen(1, DeviceKind::Xbox);
        assert_eq!(session.unsure_pressed(0, SOUTH), None);
        session.question_shown(session.question_id);
        // El segundo no contesta por el primero: ahora la pregunta es la suya.
        assert_eq!(session.unsure_pressed(1, SOUTH), None);
        assert!(session.question(Idioma::Es).unwrap().contains("P2"));
        assert_eq!(session.unsure_pressed(0, SOUTH), None);
        // Haberla visto antes no vale para la nueva.
        assert_eq!(session.unsure_pressed(0, SOUTH), None);
        session.question_shown(session.question_id);
        assert_eq!(session.unsure_pressed(0, SOUTH), Some(Link::Already(0)));
        assert!(!session.device(1).unwrap().connected);
    }

    #[test]
    fn a_doubt_ends_only_with_an_answer_or_without_a_seat() {
        // Si se va, la pregunta se quita, pero al volver sigue sin confirmar.
        let mut session = in_doubt();
        session.unsure_pressed(0, SOUTH);
        session.pad_gone(0);
        assert!(session.question(Idioma::Es).is_none() && session.unsure_pad(0).is_none());
        assert_eq!(session.waiting_hint(0, Idioma::Es), idioma::mandos::PISTA_RECONECTAR.get(Idioma::Es));
        session.pad_seen(0, DeviceKind::PlayStation);
        assert!(!session.device(0).unwrap().connected && session.unsure_pad(0) == Some(0));
        // Confirmar a uno que ya no está no lo da por conectado.
        session.pad_gone(0);
        session.settle_pad(0, true);
        assert!(!session.device(0).unwrap().connected && session.unsure[0]);
        // Al desvincular, o si resulta ser otro, no queda nada que preguntar.
        let ends: [(fn(&mut SessionStore), usize); 2] =
            [(|session| session.unlink(0), 0), (|session| session.pad_replaced(0), 2)];
        for (end, seat) in ends {
            let mut session = in_doubt();
            session.unsure_pressed(0, SOUTH);
            end(&mut session);
            assert!(session.question(Idioma::Es).is_none() && !session.unsure[0]);
            session.pad_seen(0, DeviceKind::PlayStation);
            assert_eq!(session.link_pad(0), Link::New(seat));
        }
        // De un mando sin asiento no hay nada que confirmar.
        let mut session = SessionStore::default();
        session.pad_seen(3, DeviceKind::Xbox);
        session.pad_lookalike(3);
        session.pad_seen(3, DeviceKind::Xbox);
        session.pad_lookalike(99);
        assert_eq!((session.unsure, session.loose_pads()), ([false; MAX_PADS], vec![3]));
        assert_eq!(session.link_pad(3), Link::New(0));
    }

    #[test]
    fn the_sofa_hints_follow_the_pad_in_use() {
        let mut session = SessionStore::default();
        assert_eq!(session.sofa_labels(), ["A", "B"]);
        session.link_keyboard(0, Idioma::Es).unwrap();
        for (pad, kind) in [DeviceKind::PlayStation, DeviceKind::Nintendo, DeviceKind::JoyConRight]
            .into_iter()
            .enumerate()
        {
            session.pad_seen(pad, kind);
            // Sin asiento todavía no maneja nada.
            session.last_pad = Some(pad);
            if pad == 0 {
                assert_eq!(session.sofa_labels(), ["A", "B"]);
            }
            session.link_pad(pad);
        }
        assert_eq!(session.sofa_labels(), ["A", "X"]);
        session.last_pad = Some(1);
        assert_eq!(session.sofa_labels(), ["B", "A"]);
        // El ajuste solo cambia las letras de Nintendo.
        session.swap_abxy = false;
        assert_eq!(session.sofa_labels(), ["A", "B"]);
        // Se fue el último usado: quedan los del primero de la mesa.
        session.pad_gone(1);
        assert_eq!(session.sofa_labels(), ["✕", "○"]);
        session.last_pad = Some(99);
        assert_eq!(session.sofa_labels(), ["✕", "○"]);
    }

    #[test]
    fn notices_and_strangers_count_even_without_focus() {
        let mut store = ControllerStore::default();
        assert!(store.apply(&PadEvent::Stranger { slot: 0 }));
        assert!(store.apply(&PadEvent::Lookalike { slot: 0 }));
        assert!(store.apply(&PadEvent::Notice(PadNotice::Twins)));
        store.no_source();
        assert!(store.unavailable && store.reader.is_none());
        assert_eq!(notice_text(PadNotice::Unavailable, Idioma::Es), None);
        for notice in [PadNotice::OnlyXbox, PadNotice::Twins, PadNotice::TooMany] {
            assert!(notice_text(notice, Idioma::Es).is_some());
        }
    }

    #[test]
    fn only_unlinking_frees_a_seat() {
        let mut table = Table::new();
        table.first_pads([IDLE, None, None, None]);
        table.first_pads([PRESS, None, None, None]);
        table.pads([None; MAX_PADS]);
        assert!(table.session.device(0).is_some());
        table.session.unlink(0);
        assert!(table.session.device(0).is_none());
        table.session.unlink(99);
        // Al volver no recupera un asiento que ya se soltó.
        table.first_pads([IDLE, None, None, None]);
        assert!(table.session.device(0).is_none());
    }

    #[test]
    fn the_keyboard_sits_only_when_chosen_and_only_once() {
        let mut session = SessionStore::default();
        session.link_keyboard(2, Idioma::Es).unwrap();
        assert_eq!(session.connected_pads(), 0);
        assert!(session.link_keyboard(2, Idioma::Es).is_ok());
        assert!(session.link_keyboard(0, Idioma::Es).unwrap_err().contains("P3"));
        assert!(session.device(0).is_none());
        session.unlink(2);
        session.pad_seen(1, DeviceKind::Xbox);
        assert!(session.link_pad_to(0, 1));
        for pad in [1, 0, 9] {
            assert!(!session.link_pad_to(3, pad), "{pad}");
        }
        assert!(session.link_keyboard(0, Idioma::Es).is_err());
        assert!(session.link_keyboard(99, Idioma::Es).is_err());
    }

    #[test]
    fn joining_a_group_shows_the_new_player() {
        let mut session = SessionStore::default();
        session.pad_seen(0, DeviceKind::Xbox);
        session.pad_seen(1, DeviceKind::Xbox);
        session.link_pad(0);
        session.link_pad(1);
        assert_eq!((session.players(None), session.shown_seats()), (1, 3));
        session.unlink(1);
        session.multi_mode = true;
        session.link_pad(1);
        assert_eq!(session.players(None), 2);
        assert_eq!(session.players(Some(1)), 1);
    }

    #[test]
    fn samples_never_block_a_real_pad() {
        let mut session = SessionStore::default();
        session.seat_samples();
        assert_eq!(session.connected_pads(), 2);
        session.pad_seen(0, DeviceKind::Xbox);
        assert_eq!(session.link_pad(0), Link::New(4));
        assert_eq!(session.connected_pads(), 3);
    }

    #[test]
    fn a_game_keeps_the_pads_until_the_window_comes_back() {
        let mut store = ControllerStore::default();
        assert!(!store.reading());
        store.set_window_active(true);
        let held = NormalizedPadState {
            south: true,
            ..Default::default()
        };
        let model = PhysicalGamepadModel::Xbox360;
        assert!(store.apply(&PadEvent::Seen { slot: 0, model, state: held }));
        store.game_launched(1);
        assert!(!store.reading() && store.live[0] == Some(Default::default()));
        // Lo que ya venía en camino no cuenta, pero una desconexión sí.
        assert!(!store.apply(&PadEvent::Pressed { slot: 0, buttons: SOUTH }));
        assert!(!store.apply(&PadEvent::State { slot: 0, state: held }));
        assert!(store.apply(&PadEvent::Gone { slot: 0 }) && store.live[0].is_none());
        store.set_window_active(true);
        assert!(!store.reading());
        store.set_window_active(false);
        assert!(!store.reading());
        store.set_window_active(true);
        assert!(store.reading());
        store.game_launched(2);
        store.back_from_game();
        assert!(store.reading());
    }

    #[test]
    fn a_delayed_press_dies_when_the_pads_stop_being_ours() {
        let mut store = ControllerStore::default();
        assert_eq!(store.turn(), None);
        store.set_window_active(true);
        let pressed = store.turn();
        assert!(pressed.is_some());
        // Nada cambió: un aviso repetido o usar el teclado no la anulan.
        store.set_window_active(true);
        store.back_from_game();
        assert_eq!(store.turn(), pressed);
        // Sin foco, y tampoco al recuperarlo.
        store.set_window_active(false);
        assert_eq!(store.turn(), None);
        store.set_window_active(true);
        let pressed_again = store.turn();
        assert!(pressed_again.is_some() && pressed_again != pressed);
        // Con un juego lanzado, y tampoco si no arrancó.
        store.game_launched(1);
        assert_eq!(store.turn(), None);
        store.back_from_game();
        assert!(store.turn().is_some() && store.turn() != pressed_again);
    }

    #[test]
    fn an_older_launch_that_fails_does_not_take_the_pads_back() {
        let mut store = ControllerStore::default();
        store.set_window_active(true);
        store.game_launched(1);
        store.game_launched(2);
        store.launch_failed(1);
        assert!(!store.reading());
        store.launch_failed(2);
        assert!(store.reading());
        // Lo que falla cuando ya no hay nada en curso no cambia el turno.
        let turn = store.turn();
        store.launch_failed(2);
        assert_eq!(store.turn(), turn);
    }

    #[test]
    fn a_game_that_ends_or_never_starts_gives_the_pads_back() {
        // Se cerró antes de quitarle el foco a esta ventana: sin esto solo la despierta el ratón.
        for final_ in [Estado::Terminado, Estado::NoEmpezo] {
            let mut store = ControllerStore::default();
            store.set_window_active(true);
            store.game_launched(2);
            for sigue in [Estado::Esperando, Estado::Jugando, Estado::Desconocido] {
                store.game_changed(2, sigue);
                assert!(!store.reading(), "{sigue:?}");
            }
            // El de antes no dice nada del de ahora.
            store.game_changed(1, final_);
            assert!(!store.reading());
            store.game_changed(2, final_);
            assert!(store.reading(), "{final_:?}");
        }
    }

    #[test]
    fn a_game_that_closes_as_it_starts_lends_the_pads_until_it_appears() {
        let lent = || {
            let mut store = ControllerStore::default();
            store.set_window_active(true);
            store.game_launched(2);
            store.game_changed(1, Estado::SeCerro);
            assert!(!store.reading(), "el de antes no dice nada del de ahora");
            store.game_changed(2, Estado::SeCerro);
            assert!(store.reading());
            store
        };
        // Era un lanzador: su juego aparece después.
        let mut store = lent();
        store.game_changed(1, Estado::Jugando);
        assert!(store.reading());
        store.game_changed(2, Estado::Jugando);
        assert!(!store.reading());
        store.game_changed(2, Estado::Terminado);
        assert!(store.reading());
        // No aparece nunca.
        let mut store = lent();
        store.game_changed(2, Estado::NoEmpezo);
        assert!(store.reading());
        // El usuario ya volvió a usar esta ventana: son suyos hasta que pierda el foco.
        let mut store = lent();
        store.back_from_game();
        store.game_changed(2, Estado::Jugando);
        assert!(store.reading());
        let mut store = lent();
        store.set_window_active(false);
        store.set_window_active(true);
        store.game_changed(2, Estado::Jugando);
        assert!(store.reading());
        // Se lanzó otro.
        let mut store = lent();
        store.game_launched(3);
        store.game_changed(2, Estado::SeCerro);
        assert!(!store.reading());
    }

    #[test]
    fn what_was_on_its_way_before_a_pause_does_not_count_after_it() {
        let mut store = ControllerStore::default();
        store.set_window_active(true);
        let before = store.turn().unwrap();
        let model = PhysicalGamepadModel::Xbox360;
        let seen = PadEvent::Seen { slot: 0, model, state: Default::default() };
        let held = NormalizedPadState { south: true, ..Default::default() };
        let input = [
            seen,
            PadEvent::State { slot: 0, state: held },
            PadEvent::Pressed { slot: 0, buttons: SOUTH },
            PadEvent::Moved { slot: 0, direction: tessel_input::gamepad::Direction::Up },
        ];
        assert!(input.iter().all(|event| store.hear(before, event)));
        // Pierde el foco y vuelve antes de atender lo que venía en camino.
        store.set_window_active(false);
        store.set_window_active(true);
        assert!(input.iter().all(|event| !store.hear(before, event)));
        assert_eq!(store.live[0], Some(Default::default()));
        let now = store.turn().unwrap();
        assert!(input.iter().all(|event| store.hear(now, event)));
        // Lo que pasó de verdad cuenta siempre.
        let stopped = PadEvent::Rumble { slot: 0, status: RumbleStatus::Stopped };
        assert!(store.hear(before, &stopped) && store.rumble[0] == Some(RumbleStatus::Stopped));
        assert!(store.hear(before, &PadEvent::Gone { slot: 0 }) && store.live[0].is_none());
    }

    #[test]
    fn rumble_explains_why_it_cannot() {
        let mut store = ControllerStore::default();
        let device = |kind, pad, connected| Some(SeatDevice { kind, pad, connected });
        let real = device(DeviceKind::Xbox, Some(0), true);
        for (device, why) in [
            (None, "Vincula"),
            (device(DeviceKind::KeyboardMouse, None, true), "no vibran"),
            (device(DeviceKind::Xbox, Some(0), false), "desconectado"),
            (device(DeviceKind::Xbox, None, true), "muestra"),
            (real, idioma::mandos::MANDOS_NO_DISPONIBLES.get(Idioma::Es)),
        ] {
            assert!(store.rumble_text(device, Idioma::Es).contains(why), "{why}");
            assert!(store.rumble_blocked(device, Idioma::Es).is_some());
        }
        store.attach(PadReader::start(Fake::default(), |_, _| {}).unwrap());
        assert_eq!(store.rumble_blocked(real, Idioma::Es), None);
        store.apply(&PadEvent::Rumble { slot: 0, status: RumbleStatus::Failed });
        assert!(store.rumble_text(real, Idioma::Es).contains("no aceptó"));
        store.apply(&PadEvent::Rumble { slot: 0, status: RumbleStatus::Unsupported });
        assert!(store.rumble_text(real, Idioma::Es).contains("no tiene vibración"));
        // Un hueco que no existe no rompe nada.
        assert!(store.apply(&PadEvent::Rumble { slot: 99, status: RumbleStatus::NotConnected }));
    }

    #[test]
    fn profiles_keep_everything_that_can_be_understood() {
        let x = Some(("X", "Confirmar"));
        // (caso, guardado, un cambio del primer jugador, perfiles, se perdió algo)
        let cases = [
            ("normal", json!([{"pad": {"X": "Confirmar"}, "keyboard": {}}]), x, 1, false),
            ("vacío", json!([]), None, 0, false),
            ("nulo", json!(null), None, 0, false),
            ("asiento nulo", json!([null, {}]), None, 2, false),
            ("no es lista", json!({"pad": {"X": "Confirmar"}}), None, 0, true),
            ("acción que no es texto", json!([{"pad": {"X": "Confirmar", "Y": 7}}]), x, 1, true),
            ("acción vacía", json!([{"pad": {"X": "Confirmar", "Y": "  "}}]), x, 1, true),
            ("asiento dañado", json!(["roto", {"pad": {}}]), None, 2, true),
            ("de otra versión", json!([{"pad": {"P4": "Bailar"}}]), Some(("P4", "Bailar")), 1, false),
            ("nueve jugadores", json!([{"pad": {"X": "Confirmar"}}, {}, {}, {}, {}, {}, {}, {}, {}]), x, 9, false),
        ];
        for (name, saved, change, count, lost) in cases {
            let (profiles, was_lost) = read_profiles(&saved);
            assert_eq!(profiles.len(), count, "{name}");
            let first = profiles.first().cloned().unwrap_or_default();
            let expected: Remaps = change
                .into_iter()
                .map(|(button, action)| (button.to_owned(), action.to_owned()))
                .collect();
            assert_eq!(first.pad, expected, "{name}");
            assert_eq!(was_lost, lost, "{name}");
        }
    }
}
