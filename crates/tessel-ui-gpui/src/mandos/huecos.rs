//! Qué mando va en cada hueco, y a cuál vuelve al reconectarse. No sabe de dónde salen.

use tessel_input::{controller_profiles::PhysicalGamepadModel, gamepad::MAX_PADS};

/// Lo que distingue a un mando. El número de serie llega ya convertido en una huella que cambia
/// en cada arranque: aquí nunca está en claro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Identity {
    /// Vacío si no tiene número de serie. Un par de Joy-Con tiene dos.
    pub serial: Vec<u64>,
    pub model: PhysicalGamepadModel,
    pub vendor: Option<u16>,
    pub product: Option<u16>,
}

impl Identity {
    fn same_kind(&self, other: &Self) -> bool {
        (self.model, self.vendor, self.product) == (other.model, other.vendor, other.product)
    }

    /// Generación de un Joy-Con, y si es el par.
    fn joy_con(&self) -> Option<(u8, bool)> {
        use PhysicalGamepadModel::*;
        match self.model {
            // Las mitades de Switch 2.
            JoyConLeft | JoyConRight if matches!(self.product, Some(0x2066 | 0x2067)) => {
                Some((2, false))
            }
            JoyConLeft | JoyConRight => Some((1, false)),
            Switch1JoyConPair => Some((1, true)),
            Switch2JoyConPair => Some((2, true)),
            _ => None,
        }
    }

    /// Es ese mando sin duda. El número de serie solo vale entre mandos del mismo fabricante,
    /// producto y modelo: otro puede repetirlo.
    fn is_same_pad(&self, other: &Self) -> bool {
        let within = |a: &Self, b: &Self| {
            !a.serial.is_empty() && a.serial.iter().all(|part| b.serial.contains(part))
        };
        if self.same_kind(other) {
            return within(self, other) && within(other, self);
        }
        // Un Joy-Con suelto y el par del que forma parte.
        match (self.joy_con(), other.joy_con()) {
            (Some((mine, pair)), Some((theirs, other_pair)))
                if mine == theirs && pair != other_pair && self.vendor == other.vendor =>
            {
                if pair { within(other, self) } else { within(self, other) }
            }
            _ => false,
        }
    }
}

#[derive(Debug)]
pub(super) struct Slot<T> {
    pub pad: Option<T>,
    /// El mando que está, o el último que estuvo.
    owner: Option<Identity>,
    /// Orden en que se fue.
    left: u64,
    /// Quien lee todavía no sabe que se fue.
    leaving: bool,
    /// El que está no es, o no se sabe si es, el que se fue. Se queda puesto hasta que se avise.
    pub stranger: bool,
    /// El que está dice ser el que se fue, o es igual y no tiene número de serie. Otro diría lo mismo,
    /// así que falta que alguien lo confirme.
    pub lookalike: bool,
    /// Se pidió vibrar y todavía no se confirma la parada. Sigue puesto si el mando se va.
    pub vibrating: bool,
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self {
            pad: None,
            owner: None,
            left: 0,
            leaving: false,
            stranger: false,
            lookalike: false,
            vibrating: false,
        }
    }
}

/// Dónde quedó un mando que se acaba de conectar.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Seated<T> {
    /// En un hueco nuevo, o en el que dice que es suyo.
    Yes,
    /// Falta uno igual, o varios, y no se puede saber cuál es: no hereda ningún asiento.
    Unsure,
    /// Su hueco se libera en la próxima lectura: hay que insistir.
    Wait(T),
    /// No cabe.
    Full,
}

#[derive(Debug)]
pub(super) struct Slots<T> {
    pub list: [Slot<T>; MAX_PADS],
    departures: u64,
    /// Números de serie que tuvieron dos mandos a la vez: ya no distinguen a nadie.
    repeated: Vec<u64>,
}

impl<T> Default for Slots<T> {
    fn default() -> Self {
        Self {
            list: std::array::from_fn(|_| Slot::default()),
            departures: 0,
            repeated: Vec::new(),
        }
    }
}

impl<T> Slots<T> {
    /// Libera los huecos cuyo mando ya no está. Recuerdan de quién eran.
    pub fn drop_gone(&mut self, mut connected: impl FnMut(&T) -> bool) {
        for slot in &mut self.list {
            if slot.pad.as_ref().is_some_and(|pad| !connected(pad)) {
                self.departures += 1;
                slot.pad = None;
                slot.left = self.departures;
                slot.leaving = true;
            }
        }
    }

    /// El mando del hueco. Preguntar por uno vacío confirma que ya se sabe que se fue.
    pub fn read(&mut self, slot: usize) -> Option<&T> {
        let slot = self.list.get_mut(slot)?;
        if slot.pad.is_none() {
            slot.leaving = false;
        }
        slot.pad.as_ref()
    }

    pub fn seat(&mut self, pad: T, mut who: Identity) -> Seated<T> {
        // Dos mandos conectados con el mismo número: ese número no sirve para distinguirlos.
        for slot in self.list.iter().filter(|slot| slot.pad.is_some()) {
            let serial = slot.owner.iter().flat_map(|owner| &owner.serial);
            self.repeated.extend(serial.filter(|part| who.serial.contains(part)));
        }
        let owners = self.list.iter_mut().filter_map(|slot| slot.owner.as_mut());
        for identity in owners.chain([&mut who]) {
            identity.serial.retain(|part| !self.repeated.contains(part));
        }
        let away: Vec<(usize, &Identity)> = self
            .list
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.pad.is_none())
            .filter_map(|(i, slot)| Some((i, slot.owner.as_ref()?)))
            .collect();
        // Huecos que dejó un mando con este número: el mismo aparato o, si no hay ninguno, un
        // Joy-Con suelto y su par.
        let find = |same_kind: bool| -> Vec<usize> {
            away.iter()
                .filter(|(_, owner)| owner.same_kind(&who) == same_kind && owner.is_same_pad(&who))
                .map(|(i, _)| *i)
                .collect()
        };
        let mut mine = find(true);
        if mine.is_empty() {
            mine = find(false);
        }
        // Con dos huecos posibles no se elige: es un mando que no se sabe de quién es.
        let by_serial = match mine[..] {
            [only] => Some(only),
            _ => None,
        };
        // Iguales que faltan y que podrían ser este.
        let twins: Vec<usize> = away
            .iter()
            .filter(|(_, owner)| owner.same_kind(&who))
            .filter(|(_, owner)| owner.serial.is_empty() || who.serial.is_empty())
            .map(|(i, _)| *i)
            .collect();
        // Ninguno tiene número: toma el hueco del que se fue antes, pero puede ser otro. Quien lo
        // esperaba no lo recibe hasta que alguien lo confirme.
        let unnamed = twins
            .iter()
            .copied()
            .filter(|&i| self.list[i].owner.as_ref() == Some(&who))
            .min_by_key(|&i| self.list[i].left);
        if by_serial.is_none()
            && let Some(i) = unnamed
        {
            // Si uno de los que podría ser se fue vibrando, hay que detenerlo.
            let vibrating = twins.iter().any(|&i| self.list[i].vibrating);
            let slot = &mut self.list[i];
            slot.pad = Some(pad);
            slot.leaving = false;
            slot.lookalike = true;
            slot.vibrating = vibrating;
            return Seated::Unsure;
        }
        if let Some(i) = by_serial {
            let slot = &mut self.list[i];
            if slot.leaving && !slot.owner.as_ref().is_some_and(|owner| owner.same_kind(&who)) {
                return Seated::Wait(pad);
            }
            slot.pad = Some(pad);
            slot.owner = Some(who);
            slot.leaving = false;
            slot.lookalike = true;
            return Seated::Yes;
        }

        // Uno sin estrenar o, si no queda, el que lleva más tiempo esperando a su mando.
        let free = |slot: &Slot<T>| slot.pad.is_none();
        let oldest = (0..MAX_PADS)
            .filter(|&i| free(&self.list[i]))
            .min_by_key(|&i| (self.list[i].owner.is_some(), self.list[i].left));
        let Some(i) = oldest else {
            return Seated::Full;
        };
        if self.list[i].leaving {
            return Seated::Wait(pad);
        }
        // Si uno de los que podría ser se fue vibrando, hay que detenerlo.
        let twin = !twins.is_empty();
        let maybe = [twins, mine].concat();
        let vibrating = maybe.iter().any(|&i| self.list[i].vibrating);
        let used = self.list[i].owner.is_some();
        self.list[i] = Slot {
            pad: Some(pad),
            stranger: used,
            // Este hueco no lo espera nadie, pero puede ser el mando de otro que sí espera.
            lookalike: twin && !used,
            owner: Some(who),
            vibrating,
            ..Slot::default()
        };
        if maybe.is_empty() { Seated::Yes } else { Seated::Unsure }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PhysicalGamepadModel::*;

    fn id(model: PhysicalGamepadModel, serial: &[u64]) -> Identity {
        Identity {
            serial: serial.to_vec(),
            model,
            vendor: None,
            product: None,
        }
    }

    /// Mandos con nombre; `leave` los quita y deja que se note.
    #[derive(Default)]
    struct Desk(Slots<&'static str>);

    impl Desk {
        fn join(&mut self, name: &'static str, who: Identity) -> Seated<&'static str> {
            self.0.seat(name, who)
        }
        fn leave(&mut self, name: &str) {
            self.0.drop_gone(|pad| *pad != name);
            self.names();
        }
        fn names(&mut self) -> Vec<&'static str> {
            (0..MAX_PADS)
                .map(|i| self.0.read(i).copied().unwrap_or("-"))
                .collect()
        }
        fn first(&mut self, n: usize) -> Vec<&'static str> {
            self.names()[..n].to_vec()
        }
    }

    #[test]
    fn leaving_from_the_middle_moves_nobody() {
        let mut desk = Desk::default();
        for (name, serial) in [("a", 1), ("b", 2), ("c", 3)] {
            assert_eq!(desk.join(name, id(PlayStation5DualSense, &[serial])), Seated::Yes);
        }
        desk.leave("b");
        assert_eq!(desk.first(4), ["a", "-", "c", "-"]);
        // Otro distinto no toma el lugar que espera, y el que se fue vuelve al suyo.
        assert_eq!(desk.join("d", id(PlayStation5DualSense, &[4])), Seated::Yes);
        assert_eq!(desk.join("b", id(PlayStation5DualSense, &[2])), Seated::Yes);
        assert_eq!(desk.first(4), ["a", "b", "c", "d"]);
        assert!(desk.0.list.iter().all(|slot| !slot.stranger));
    }

    #[test]
    fn twins_with_serial_return_to_their_own_slot() {
        let mut desk = Desk::default();
        desk.join("a", id(XboxOneOrSeries, &[1]));
        desk.join("b", id(XboxOneOrSeries, &[2]));
        desk.leave("a");
        desk.leave("b");
        assert_eq!(desk.join("b", id(XboxOneOrSeries, &[2])), Seated::Yes);
        assert_eq!(desk.join("a", id(XboxOneOrSeries, &[1])), Seated::Yes);
        assert_eq!(desk.first(2), ["a", "b"]);
    }

    #[test]
    fn twins_without_serial_are_never_guessed() {
        let mut desk = Desk::default();
        let twin = || id(XboxOneOrSeries, &[]);
        desk.join("a", twin());
        desk.join("b", twin());
        let asked = |desk: &mut Desk, i: usize| {
            let slot = &mut desk.0.list[i];
            std::mem::take(&mut slot.lookalike) && !slot.stranger
        };
        // Falta uno solo: usa su hueco, pero puede ser otro igual y hay que preguntar.
        desk.leave("a");
        assert_eq!(desk.join("a", twin()), Seated::Unsure);
        assert_eq!(desk.first(3), ["a", "b", "-"]);
        assert!(asked(&mut desk, 0));
        // Faltan los dos: se pregunta por cada uno, y por muchas vueltas que den no se gastan los huecos.
        for _ in 0..MAX_PADS {
            desk.leave("a");
            desk.leave("b");
            assert_eq!(desk.join("b", twin()), Seated::Unsure);
            assert_eq!(desk.join("a", twin()), Seated::Unsure);
            assert_eq!(desk.first(3), ["b", "a", "-"]);
            assert!(asked(&mut desk, 0) && asked(&mut desk, 1));
            desk.leave("b");
            desk.leave("a");
            assert_eq!(desk.join("a", twin()), Seated::Unsure);
            assert_eq!(desk.join("b", twin()), Seated::Unsure);
            assert_eq!(desk.first(3), ["a", "b", "-"]);
            assert!(asked(&mut desk, 0) && asked(&mut desk, 1));
        }
        // Un modelo distinto no tiene duda.
        assert_eq!(desk.join("c", id(PlayStation4DualShock4, &[])), Seated::Yes);
    }

    #[test]
    fn a_serial_that_repeats_or_comes_and_goes_proves_nothing() {
        // Dos copias con el mismo número, conectadas a la vez.
        let mut desk = Desk::default();
        desk.join("a", id(Switch1ProController, &[7]));
        desk.join("b", id(Switch1ProController, &[7]));
        assert_eq!(desk.first(2), ["a", "b"]);
        desk.leave("a");
        desk.leave("b");
        assert_eq!(desk.join("b", id(Switch1ProController, &[7])), Seated::Unsure);
        // El mismo modelo, antes con número y ahora sin él.
        let mut desk = Desk::default();
        desk.join("a", id(PlayStation4DualShock4, &[1]));
        desk.leave("a");
        assert_eq!(desk.join("x", id(PlayStation4DualShock4, &[])), Seated::Unsure);
        // El hueco sigue siendo del que tiene número, pero se puede preguntar por él.
        assert_eq!(desk.first(2), ["-", "x"]);
        assert!(desk.0.list[1].lookalike && !desk.0.list[1].stranger);
    }

    #[test]
    fn a_serial_only_counts_for_the_same_vendor_product_and_model() {
        let base = || Identity {
            serial: vec![7],
            model: Xbox360,
            vendor: Some(0x045e),
            product: Some(0x028e),
        };
        let others = [
            Identity { model: PlayStation4DualShock4, ..base() },
            Identity { vendor: Some(0x0f0d), ..base() },
            Identity { vendor: None, ..base() },
            Identity { product: Some(0x02ea), ..base() },
            Identity { product: None, ..base() },
        ];
        for other in others {
            let mut desk = Desk::default();
            desk.join("a", base());
            desk.leave("a");
            assert_eq!(desk.join("x", other.clone()), Seated::Yes);
            assert_eq!(desk.first(2), ["-", "x"], "{other:?}");
            // El de verdad sí vuelve a lo suyo cuando el otro ya no está.
            desk.leave("x");
            assert_eq!(desk.join("a", base()), Seated::Yes);
            assert_eq!(desk.first(2), ["a", "-"]);
            assert!(!desk.0.list[0].stranger);
        }
    }

    #[test]
    fn part_of_a_serial_only_counts_between_a_joy_con_and_its_pair() {
        let joy = |model, product, serial: &[u64]| Identity {
            vendor: Some(0x057e),
            product: Some(product),
            ..id(model, serial)
        };
        let left = || joy(JoyConLeft, 0x2006, &[1]);
        let pair = || joy(Switch1JoyConPair, 0x2008, &[1, 2]);
        let left2 = || joy(JoyConLeft, 0x2067, &[1]);
        let pair2 = || joy(Switch2JoyConPair, 0x2068, &[1, 2]);
        let cases = [
            (left(), pair(), true),
            (pair(), joy(JoyConRight, 0x2007, &[2]), true),
            (left2(), pair2(), true),
            (pair(), joy(Switch1JoyConPair, 0x2008, &[2, 1]), true),
            // Otra generación, otra mitad, otro par u otro fabricante.
            (left(), pair2(), false),
            (left2(), pair(), false),
            (left(), joy(JoyConRight, 0x2007, &[1]), false),
            (pair(), joy(Switch1JoyConPair, 0x2008, &[1, 3]), false),
            (joy(JoyConLeft, 0x2006, &[3]), pair(), false),
            (left(), Identity { vendor: Some(1), ..pair() }, false),
            // Lo que no es un Joy-Con nunca coincide a medias.
            (id(Xbox360, &[1]), id(Xbox360, &[1, 2]), false),
            (pair(), joy(Switch1ProController, 0x2009, &[1]), false),
            // Sin número no hay nada que reconocer.
            (joy(JoyConLeft, 0x2006, &[]), joy(Switch1JoyConPair, 0x2008, &[]), false),
        ];
        for (before, after, same) in cases {
            let mut desk = Desk::default();
            desk.join("a", before.clone());
            desk.leave("a");
            assert_eq!(desk.join("b", after.clone()), Seated::Yes);
            let expected = if same { ["b", "-"] } else { ["-", "b"] };
            assert_eq!(desk.first(2), expected, "{before:?} {after:?}");
        }
    }

    #[test]
    fn copies_with_the_same_serial_never_swap_seats() {
        let copy = || id(Switch1ProController, &[7]);
        let mut desk = Desk::default();
        desk.join("a", copy());
        desk.join("b", copy());
        desk.leave("a");
        desk.leave("b");
        // Vuelven por turnos: ninguno se hace pasar por el otro sin que se pregunte.
        assert_eq!(desk.join("b", copy()), Seated::Unsure);
        assert_eq!(desk.first(3), ["b", "-", "-"]);
        assert!(std::mem::take(&mut desk.0.list[0].lookalike));
        desk.leave("b");
        assert_eq!(desk.join("a", copy()), Seated::Unsure);
        assert_eq!(desk.first(3), ["-", "a", "-"]);
        assert!(desk.0.list[1].lookalike);
    }

    #[test]
    fn a_substitute_is_announced_even_if_nobody_saw_the_change() {
        let mut desk = Desk::default();
        desk.join("a", id(GenericSdlHid, &[]));
        desk.0.list[0].vibrating = true;
        // En pausa nadie lee los huecos.
        desk.0.drop_gone(|_| false);
        assert_eq!(desk.join("x", id(GenericSdlHid, &[])), Seated::Unsure);
        assert_eq!(desk.first(2), ["x", "-"]);
        assert!(desk.0.list[0].lookalike && desk.0.list[0].vibrating);
        // El aviso no se pierde si se va antes de darlo.
        desk.leave("x");
        assert_eq!(desk.join("a", id(GenericSdlHid, &[])), Seated::Unsure);
        assert!(desk.0.list[0].lookalike && !desk.0.list[0].stranger);
    }

    #[test]
    fn eight_fit_and_the_ninth_takes_nobodys_place() {
        const NAMES: [&str; 8] = ["1", "2", "3", "4", "5", "6", "7", "8"];
        let mut desk = Desk::default();
        for (i, name) in NAMES.into_iter().enumerate() {
            assert_eq!(desk.join(name, id(Xbox360, &[i as u64])), Seated::Yes);
        }
        assert_eq!(desk.join("9", id(Xbox360, &[99])), Seated::Full);
        assert_eq!(desk.names(), NAMES);
        // Sin huecos por estrenar se usa el que más lleva vacío, y se dice que es otro mando.
        desk.leave("5");
        desk.leave("2");
        assert_eq!(desk.join("9", id(Xbox360, &[99])), Seated::Yes);
        assert_eq!(desk.names(), ["1", "-", "3", "4", "9", "6", "7", "8"]);
        assert!(desk.0.list[4].stranger && !desk.0.list[1].stranger);
        assert_eq!(desk.join("2", id(Xbox360, &[1])), Seated::Yes);
        assert_eq!(desk.names()[1], "2");
    }

    #[test]
    fn a_pair_of_joy_con_keeps_the_seat_of_a_half() {
        let mut desk = Desk::default();
        desk.join("l", id(JoyConLeft, &[1]));
        desk.join("x", id(Xbox360, &[]));
        desk.leave("l");
        assert_eq!(desk.join("par", id(Switch1JoyConPair, &[1, 2])), Seated::Yes);
        assert_eq!(desk.first(3), ["par", "x", "-"]);
        desk.leave("par");
        assert_eq!(desk.join("r", id(JoyConRight, &[2])), Seated::Yes);
        assert_eq!(desk.first(3), ["r", "x", "-"]);
    }

    #[test]
    fn whoever_says_to_be_the_one_who_left_has_to_be_confirmed() {
        let cases = [
            // El mismo número, uno detrás de otro: puede ser el mismo mando o una copia.
            (id(Switch1ProController, &[7]), id(Switch1ProController, &[7])),
            (id(JoyConLeft, &[1]), id(Switch1JoyConPair, &[1, 2])),
            (id(Switch1JoyConPair, &[1, 2]), id(JoyConRight, &[2])),
            (id(Switch1JoyConPair, &[1, 2]), id(Switch1JoyConPair, &[2, 1])),
        ];
        for (before, after) in cases {
            // La ida se vio, o pasó todo en una pausa.
            for seen in [true, false] {
                let mut desk = Desk::default();
                desk.join("a", before.clone());
                assert!(!desk.0.list[0].lookalike);
                desk.0.drop_gone(|_| false);
                if seen || !before.same_kind(&after) {
                    desk.names();
                }
                assert_eq!(desk.join("x", after.clone()), Seated::Yes);
                assert_eq!(desk.first(2), ["x", "-"]);
                let slot = &desk.0.list[0];
                assert!(slot.lookalike && !slot.stranger, "{before:?} {after:?}");
            }
        }
    }

    #[test]
    fn a_pair_whose_halves_had_two_seats_takes_none() {
        for (left, right, pair) in [
            (JoyConLeft, JoyConRight, Switch1JoyConPair),
            (JoyConRight, JoyConLeft, Switch1JoyConPair),
        ] {
            let mut desk = Desk::default();
            desk.join("l", id(left, &[1]));
            desk.join("r", id(right, &[2]));
            desk.0.list[1].vibrating = true;
            desk.leave("l");
            desk.leave("r");
            assert_eq!(desk.join("par", id(pair, &[1, 2])), Seated::Unsure);
            assert_eq!(desk.first(4), ["-", "-", "par", "-"]);
            assert!(desk.0.list.iter().all(|slot| !slot.lookalike));
            // Podría ser la mitad que se fue vibrando.
            assert!(desk.0.list[2].vibrating);
            // Al separarse, cada mitad vuelve a proponer solo su hueco.
            desk.leave("par");
            assert_eq!(desk.join("r", id(right, &[2])), Seated::Yes);
            assert_eq!(desk.join("l", id(left, &[1])), Seated::Yes);
            assert_eq!(desk.first(4), ["l", "r", "-", "-"]);
            assert!(desk.0.list[0].lookalike && desk.0.list[1].lookalike);
        }
    }

    #[test]
    fn a_half_that_was_in_two_pairs_takes_neither_seat() {
        let mut desk = Desk::default();
        desk.join("ab", id(Switch1JoyConPair, &[1, 2]));
        desk.join("cd", id(Switch1JoyConPair, &[3, 4]));
        desk.leave("ab");
        desk.leave("cd");
        // Se mezclaron: este par lleva una mitad de cada uno, y no es ninguno de los dos.
        assert_eq!(desk.join("ad", id(Switch1JoyConPair, &[1, 4])), Seated::Yes);
        assert_eq!(desk.first(3), ["-", "-", "ad"]);
        desk.leave("ad");
        assert_eq!(desk.join("a", id(JoyConLeft, &[1])), Seated::Unsure);
        assert_eq!(desk.first(4), ["-", "-", "-", "a"]);
    }

    #[test]
    fn with_every_slot_used_an_ambiguous_pair_is_still_a_stranger() {
        let mut desk = Desk::default();
        desk.join("l", id(JoyConLeft, &[1]));
        desk.join("r", id(JoyConRight, &[2]));
        for (i, name) in ["3", "4", "5", "6", "7", "8"].into_iter().enumerate() {
            desk.join(name, id(Xbox360, &[10 + i as u64]));
        }
        desk.leave("l");
        desk.leave("r");
        // El único sitio libre es el de una mitad: lo usa, pero no como si fuera suyo.
        assert_eq!(desk.join("par", id(Switch1JoyConPair, &[1, 2])), Seated::Unsure);
        assert_eq!(desk.first(3), ["par", "-", "3"]);
        assert!(desk.0.list[0].stranger && !desk.0.list[0].lookalike);
    }

    #[test]
    fn a_change_waits_until_the_departure_is_known() {
        let mut desk = Desk::default();
        desk.join("l", id(JoyConLeft, &[1]));
        desk.0.drop_gone(|_| false);
        let pair = || id(Switch1JoyConPair, &[1, 2]);
        assert_eq!(desk.join("par", pair()), Seated::Wait("par"));
        desk.names();
        assert_eq!(desk.join("par", pair()), Seated::Yes);
        assert_eq!(desk.first(1), ["par"]);
    }

    #[test]
    fn a_pending_stop_follows_whoever_may_be_vibrating() {
        let mut desk = Desk::default();
        let twin = || id(Xbox360, &[]);
        desk.join("a", twin());
        desk.join("b", twin());
        desk.0.list[1].vibrating = true;
        desk.leave("a");
        desk.leave("b");
        assert_eq!(desk.join("?", twin()), Seated::Unsure);
        assert_eq!(desk.first(2), ["?", "-"]);
        assert!(desk.0.list[0].vibrating);
    }
}
