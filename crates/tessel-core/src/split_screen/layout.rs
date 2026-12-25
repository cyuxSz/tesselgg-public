//! El acomodo completo: los monitores y qué jugadores hay en cada uno.

use serde::{Deserialize, Serialize};

use super::{
    FULL, MAX_PLAYERS, Monitor,
    area::{Area, Axis, Rect, Side},
};

/// Los jugadores van de 0 a `players() - 1`, y cada uno tiene siempre una sola zona. Todo cambio que
/// no se pueda hacer devuelve falso y deja el acomodo como estaba.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Stored")]
pub struct Layout {
    screens: Vec<Screen>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Screen {
    monitor: Monitor,
    /// Sin jugadores no se usa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    area: Option<Area>,
}

/// Lo que se leyó del disco, sin comprobar.
#[derive(Deserialize)]
struct Stored {
    screens: Vec<Screen>,
}

impl TryFrom<Stored> for Layout {
    type Error = &'static str;

    fn try_from(stored: Stored) -> Result<Self, Self::Error> {
        let layout = Self { screens: stored.screens };
        if layout.is_sound() { Ok(layout) } else { Err("el acomodo no cuadra") }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zone {
    pub player: u8,
    /// Su lugar en [`Layout::monitors`].
    pub monitor: usize,
    /// En partes de [`FULL`] de ese monitor.
    pub rect: Rect,
}

/// Un borde entre zonas. Vale mientras no cambien los jugadores de su monitor: mover bordes no lo toca.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BorderId {
    pub monitor: usize,
    path: Vec<usize>,
    index: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Border {
    pub id: BorderId,
    /// En qué dirección se mueve.
    pub axis: Axis,
    /// La línea, sin grosor, en partes de [`FULL`] de su monitor.
    pub line: Rect,
}

impl Border {
    pub fn place(&self) -> i32 {
        self.line.span(self.axis).0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Template {
    /// Cuadrícula de zonas de la misma superficie. Es la de inicio.
    Grid,
    Columns,
    Rows,
    /// El primer jugador ocupa dos tercios.
    OneBig,
    /// Un monitor por jugador. Si no alcanzan, se reparten por igual.
    PerMonitor,
}

impl Template {
    pub const ALL: [Self; 5] =
        [Self::Grid, Self::Columns, Self::Rows, Self::OneBig, Self::PerMonitor];
}

impl Layout {
    /// Partes iguales en el monitor principal. `None` sin monitores o con un número de jugadores que
    /// no va de 1 a [`MAX_PLAYERS`].
    pub fn equal(monitors: &[Monitor], players: u8) -> Option<Self> {
        if !(1..=MAX_PLAYERS).contains(&players) {
            return None;
        }
        let usable = monitors.iter().filter(|monitor| monitor.is_usable()).cloned();
        let screens: Vec<_> = usable.map(|monitor| Screen { monitor, area: None }).collect();
        let main = screens.iter().position(|screen| screen.monitor.primary).unwrap_or(0);
        let players: Vec<u8> = (0..players).collect();
        let mut layout = Self { screens };
        layout.screens.get_mut(main)?.fill_equally(&players);
        Some(layout)
    }

    pub fn monitors(&self) -> impl ExactSizeIterator<Item = &Monitor> {
        self.screens.iter().map(|screen| &screen.monitor)
    }

    pub fn players(&self) -> u8 {
        self.screens.iter().map(|screen| screen.players().len() as u8).sum()
    }

    pub fn zones(&self) -> Vec<Zone> {
        let of = |(monitor, screen): (usize, &Screen)| {
            let zones = screen.area.iter().flat_map(|area| area.zones(Rect::FULL));
            zones.map(|(player, rect)| Zone { player, monitor, rect }).collect::<Vec<_>>()
        };
        self.screens.iter().enumerate().flat_map(of).collect()
    }

    /// La zona de cada jugador en píxeles del escritorio, sin huecos ni encimes.
    pub fn desktop_zones(&self) -> Vec<(u8, Rect)> {
        self.screens.iter().flat_map(Screen::desktop_zones).collect()
    }

    pub fn monitor_of(&self, player: u8) -> Option<usize> {
        self.screens.iter().position(|screen| screen.players().contains(&player))
    }

    pub fn borders(&self) -> Vec<Border> {
        let of = |(monitor, screen): (usize, &Screen)| {
            let borders = screen.area.iter().flat_map(|area| area.borders(Rect::FULL));
            borders
                .map(|(path, index, axis, line)| {
                    Border { id: BorderId { monitor, path, index }, axis, line }
                })
                .collect::<Vec<_>>()
        };
        self.screens.iter().enumerate().flat_map(of).collect()
    }

    pub fn border(&self, id: &BorderId) -> Option<Border> {
        self.borders().into_iter().find(|border| border.id == *id)
    }

    /// Entre qué puntos se puede mover sin que ninguna zona baje de [`super::MIN_ZONE`].
    pub fn border_limits(&self, id: &BorderId) -> Option<(i32, i32)> {
        let area = self.screens.get(id.monitor)?.area.as_ref()?;
        area.border_limits(&id.path, id.index, Rect::FULL)
    }

    /// Dónde se puede pegar ese borde: mitades, tercios y cuartos del monitor y los demás bordes que
    /// van en su dirección. De menor a mayor y solo los que están a su alcance.
    pub fn guides(&self, id: &BorderId) -> Vec<i32> {
        let (Some(border), Some((low, high))) = (self.border(id), self.border_limits(id)) else {
            return Vec::new();
        };
        let fixed = [FULL / 4, FULL / 3, FULL / 2, FULL / 3 * 2, FULL / 4 * 3];
        let others = self.borders().into_iter().filter(|other| {
            other.id != *id && other.id.monitor == id.monitor && other.axis == border.axis
        });
        let mut guides: Vec<_> = others.map(|other| other.place()).chain(fixed).collect();
        guides.retain(|guide| (low..=high).contains(guide));
        guides.sort_unstable();
        guides.dedup();
        guides
    }

    /// Lleva el borde lo más cerca posible de `place`, en partes de [`FULL`]. Verdadero si se movió.
    pub fn move_border(&mut self, id: &BorderId, place: i32) -> bool {
        let (Some(border), Some((low, high))) = (self.border(id), self.border_limits(id)) else {
            return false;
        };
        let place = place.clamp(low, high);
        if place == border.place() {
            return false;
        }
        if let Some(area) = &mut self.screens[id.monitor].area {
            area.set_border(&id.path, id.index, place, Rect::FULL);
        }
        true
    }

    /// Cambia de sitio a dos jugadores, estén en el monitor que estén.
    pub fn swap(&mut self, a: u8, b: u8) -> bool {
        if a == b || self.monitor_of(a).is_none() || self.monitor_of(b).is_none() {
            return false;
        }
        self.screens.iter_mut().filter_map(|screen| screen.area.as_mut()).for_each(|area| area.swap(a, b));
        true
    }

    /// Pasa a un jugador a otro monitor. Si está vacío lo ocupa entero; si no, comparte la zona más
    /// grande. Si ahí ya no cabe otro corte, ese monitor pasa a partes iguales.
    pub fn move_to_monitor(&mut self, player: u8, monitor: usize) -> bool {
        let Some(from) = self.monitor_of(player) else { return false };
        if from == monitor || monitor >= self.screens.len() {
            return false;
        }
        self.screens[from].take(player);
        self.screens[monitor].add(player);
        true
    }

    /// Pone a un jugador al lado de otro, que le deja la mitad de su zona. Falso si no cabe.
    pub fn place_beside(&mut self, player: u8, neighbor: u8, side: Side) -> bool {
        let (Some(from), Some(to)) = (self.monitor_of(player), self.monitor_of(neighbor)) else {
            return false;
        };
        if player == neighbor {
            return false;
        }
        let mut next = self.clone();
        next.screens[from].take(player);
        let Some(area) = next.screens[to].area.take() else { return false };
        let area = area.insert(player, neighbor, side).tidy();
        if !area.is_sound() {
            return false;
        }
        next.screens[to].area = Some(area);
        let moved = next.zones() != self.zones();
        if moved {
            *self = next;
        }
        moved
    }

    /// Si esa plantilla sirve de algo: repartir pide otro monitor, y las demás, otro jugador.
    pub fn offers(&self, template: Template) -> bool {
        self.players() > 1 && (template != Template::PerMonitor || self.screens.len() > 1)
    }

    /// Aplica una plantilla. Todas menos [`Template::PerMonitor`] llevan a todos a `monitor`.
    pub fn apply(&mut self, template: Template, monitor: usize) -> bool {
        if monitor >= self.screens.len() || !self.offers(template) {
            return false;
        }
        let players: Vec<u8> = (0..self.players()).collect();
        self.screens.iter_mut().for_each(|screen| screen.area = None);
        if template == Template::PerMonitor {
            self.spread(&players);
            return true;
        }
        let screen = &mut self.screens[monitor];
        let long = if screen.monitor.is_portrait() { Axis::Y } else { Axis::X };
        match template {
            Template::Columns => screen.area = Some(Area::strips(Axis::X, &players)),
            Template::Rows => screen.area = Some(Area::strips(Axis::Y, &players)),
            Template::OneBig => screen.area = Some(Area::one_big(&players, long)),
            Template::Grid | Template::PerMonitor => screen.fill_equally(&players),
        }
        true
    }

    /// Reparte a todos entre los monitores, empezando por el principal y luego de izquierda a derecha.
    fn spread(&mut self, players: &[u8]) {
        let mut order: Vec<usize> = (0..self.screens.len()).collect();
        order.sort_by_key(|&i| {
            let monitor = &self.screens[i].monitor;
            (!monitor.primary, monitor.x, monitor.y)
        });
        let (each, extra) = (players.len() / order.len(), players.len() % order.len());
        let mut left = players;
        for (turn, i) in order.into_iter().enumerate() {
            let (own, rest) = left.split_at(each + usize::from(turn < extra));
            left = rest;
            self.screens[i].fill_equally(own);
        }
    }

    /// Son los mismos monitores, aunque el sistema los dé en otro orden o estén en otro sitio.
    pub fn is_for(&self, monitors: &[Monitor]) -> bool {
        let mut left: Vec<&Monitor> = monitors.iter().filter(|monitor| monitor.is_usable()).collect();
        self.monitors().all(|own| {
            let found = left.iter().position(|other| own.same_screen(other));
            found.map(|i| left.swap_remove(i)).is_some()
        }) && left.is_empty()
    }

    /// El mismo acomodo en los monitores de ahora, y si algún jugador tuvo que cambiar de sitio o de
    /// forma. Quien estaba en uno que ya no está pasa al que tenga menos jugadores.
    pub fn adapted_to(&self, monitors: &[Monitor]) -> Option<(Self, bool)> {
        let mut layout = Self::equal(monitors, self.players())?;
        layout.screens.iter_mut().for_each(|screen| screen.area = None);
        let mut taken = vec![false; layout.screens.len()];
        let mut home = vec![None; self.screens.len()];
        // Primero los que son sin duda el mismo; después, los que se le parecen.
        type Alike = fn(&Monitor, &Monitor) -> bool;
        let alike: [Alike; 3] =
            [Monitor::same_screen, |a, b| a.id == b.id, |a, b| a.same_size(b)];
        for alike in alike {
            for (screen, home) in self.screens.iter().zip(&mut home) {
                if home.is_none() {
                    *home = layout
                        .screens
                        .iter()
                        .zip(&taken)
                        .position(|(new, taken)| !taken && alike(&screen.monitor, &new.monitor));
                    home.iter().for_each(|&i| taken[i] = true);
                }
            }
        }
        let mut changed = false;
        let mut homeless = Vec::new();
        for (screen, home) in self.screens.iter().zip(home) {
            let Some(area) = &screen.area else { continue };
            let Some(home) = home else {
                homeless.extend(screen.players());
                continue;
            };
            let new = &mut layout.screens[home];
            changed |= !new.monitor.same_size(&screen.monitor);
            let turned = new.monitor.is_portrait() != screen.monitor.is_portrait();
            new.area = Some(if turned { area.clone().turned() } else { area.clone() });
        }
        homeless.sort_unstable();
        for player in homeless {
            changed = true;
            // Con los mismos jugadores, el principal.
            let emptiest = layout
                .screens
                .iter_mut()
                .min_by_key(|screen| (screen.players().len(), !screen.monitor.primary));
            emptiest?.add(player);
        }
        Some((layout, changed))
    }

    fn is_sound(&self) -> bool {
        // Sin mirar antes los cortes no se puede preguntar por las zonas.
        let areas = self.screens.iter().filter_map(|screen| screen.area.as_ref());
        if !areas.clone().all(Area::is_sound) || !self.monitors().all(Monitor::is_usable) {
            return false;
        }
        let mut players: Vec<u8> = self.zones().iter().map(|zone| zone.player).collect();
        players.sort_unstable();
        (1..=usize::from(MAX_PLAYERS)).contains(&players.len())
            && players.iter().copied().eq(0..players.len() as u8)
    }
}

impl Screen {
    fn players(&self) -> Vec<u8> {
        self.area.iter().flat_map(|area| area.zones(Rect::FULL)).map(|(player, _)| player).collect()
    }

    fn desktop_zones(&self) -> Vec<(u8, Rect)> {
        let Monitor { x, y, w, h, .. } = self.monitor;
        self.area.iter().flat_map(|area| area.zones(Rect { x, y, w, h })).collect()
    }

    fn fill_equally(&mut self, players: &[u8]) {
        let Monitor { w, h, .. } = self.monitor;
        self.area = (!players.is_empty()).then(|| Area::grid(players, w, h));
    }

    fn take(&mut self, player: u8) {
        self.area = self.area.take().and_then(|area| area.without(player)).map(Area::tidy);
    }

    fn add(&mut self, player: u8) {
        let zones = self.desktop_zones();
        // De dos iguales, la primera.
        let Some((neighbor, zone)) = zones.iter().rev().max_by_key(|(_, zone)| zone.area()).copied() else {
            self.fill_equally(&[player]);
            return;
        };
        let side = if zone.w >= zone.h { Side::Right } else { Side::Bottom };
        self.area = self.area.take().map(|area| area.insert(player, neighbor, side).tidy());
        if !self.area.as_ref().is_some_and(Area::is_sound) {
            let players: Vec<u8> = zones.iter().map(|(own, _)| *own).chain([player]).collect();
            self.fill_equally(&players);
        }
    }
}
