//! Cómo se reparte un monitor. Cada corte divide un rectángulo en franjas, así que por construcción no
//! quedan huecos ni encimes.

use serde::{Deserialize, Serialize};

use super::{FULL, MIN_ZONE};

/// Lo que suman las franjas de un corte. Mucho más fino que `FULL`: un borde queda justo donde se dejó.
const WHOLE: i64 = FULL as i64 * 1000;

/// En qué dirección se suceden las franjas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    /// De izquierda a derecha: los bordes son verticales.
    X,
    /// De arriba abajo: los bordes son horizontales.
    Y,
}

impl Axis {
    pub fn other(self) -> Self {
        match self {
            Self::X => Self::Y,
            Self::Y => Self::X,
        }
    }
}

/// Un lado de una zona.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    fn axis(self) -> Axis {
        match self {
            Self::Left | Self::Right => Axis::X,
            Self::Top | Self::Bottom => Axis::Y,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    /// Un monitor entero.
    pub const FULL: Self = Self { x: 0, y: 0, w: FULL, h: FULL };

    pub fn area(self) -> i64 {
        i64::from(self.w) * i64::from(self.h)
    }

    /// De partes de `FULL` a un dibujo de `w` por `h`. Los bordes vecinos siguen coincidiendo.
    pub fn scaled(self, w: f32, h: f32) -> [f32; 4] {
        let full = FULL as f32;
        let [left, right] = [self.x, self.x + self.w].map(|x| x as f32 / full * w);
        let [top, bottom] = [self.y, self.y + self.h].map(|y| y as f32 / full * h);
        [left, top, right - left, bottom - top]
    }

    /// Dónde empieza y cuánto mide en esa dirección.
    pub(super) fn span(self, axis: Axis) -> (i32, i32) {
        match axis {
            Axis::X => (self.x, self.w),
            Axis::Y => (self.y, self.h),
        }
    }

    fn with_span(self, axis: Axis, start: i32, len: i32) -> Self {
        match axis {
            Axis::X => Self { x: start, w: len, ..self },
            Axis::Y => Self { y: start, h: len, ..self },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Area {
    Zone(u8),
    Split { axis: Axis, parts: Vec<Part> },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Part {
    size: i64,
    area: Area,
}

fn divide(value: i64, by: i64) -> i64 {
    (value * 2 + by).div_euclid(by * 2)
}

/// Reparte `WHOLE` según esos pesos, sin que sobre ni falte nada.
fn shares(weights: &[i64]) -> Vec<i64> {
    let total: i64 = weights.iter().sum();
    let mut done = 0;
    let mut before = 0;
    weights
        .iter()
        .map(|weight| {
            done += weight;
            let end = divide(done * WHOLE, total);
            end - std::mem::replace(&mut before, end)
        })
        .collect()
}

/// Dónde empieza y cuánto mide cada franja dentro de un rectángulo de ese largo.
fn spans(parts: &[Part], start: i32, len: i32) -> impl Iterator<Item = (i32, i32)> + '_ {
    let mut done = 0;
    let mut before = 0;
    parts.iter().map(move |part| {
        done += part.size;
        let end = divide(done * i64::from(len), WHOLE) as i32;
        let from = std::mem::replace(&mut before, end);
        (start + from, end - from)
    })
}

impl Area {
    /// Franjas en esa dirección. Con una sola no hay nada que cortar.
    fn split(axis: Axis, weighted: Vec<(i64, Area)>) -> Self {
        let weights: Vec<_> = weighted.iter().map(|(weight, _)| *weight).collect();
        let mut parts: Vec<_> = shares(&weights)
            .into_iter()
            .zip(weighted)
            .map(|(size, (_, area))| Part { size, area })
            .collect();
        if parts.len() == 1 { parts.remove(0).area } else { Self::Split { axis, parts } }
    }

    pub fn strips(axis: Axis, players: &[u8]) -> Self {
        Self::split(axis, players.iter().map(|&player| (1, Self::Zone(player))).collect())
    }

    /// Zonas de la misma superficie, en el número de filas que las deja más parecidas a 16:9.
    pub fn grid(players: &[u8], w: i32, h: i32) -> Self {
        let count = players.len();
        let rows = |rows: usize| (0..rows).map(move |i| count / rows + usize::from(i < count % rows));
        let distortion = |number: usize| {
            rows(number)
                .map(|across| {
                    let shape = f64::from(w) / f64::from(h) * count as f64 / (across * across) as f64;
                    (shape * 9. / 16.).ln().abs()
                })
                .fold(0., f64::max)
        };
        let mut best = (1, distortion(1));
        for number in 2..=count {
            let bend = distortion(number);
            // Si dan igual, menos filas: dos jugadores van lado a lado.
            if bend < best.1 - 1e-6 {
                best = (number, bend);
            }
        }
        let mut left = players;
        let rows = rows(best.0).map(|across| {
            let (row, rest) = left.split_at(across);
            left = rest;
            (across as i64, Self::strips(Axis::X, row))
        });
        Self::split(Axis::Y, rows.collect())
    }

    /// El primero ocupa dos tercios y los demás se reparten el resto.
    pub fn one_big(players: &[u8], long: Axis) -> Self {
        match players {
            [big, rest @ ..] if !rest.is_empty() => Self::split(
                long,
                vec![(2, Self::Zone(*big)), (1, Self::strips(long.other(), rest))],
            ),
            _ => Self::strips(long, players),
        }
    }

    /// Cada zona con su rectángulo, repartiendo `rect`.
    pub fn zones(&self, rect: Rect) -> Vec<(u8, Rect)> {
        let mut found = Vec::new();
        self.collect(rect, &mut found);
        found
    }

    fn collect(&self, rect: Rect, found: &mut Vec<(u8, Rect)>) {
        match self {
            Self::Zone(player) => found.push((*player, rect)),
            Self::Split { axis, parts } => {
                let (start, len) = rect.span(*axis);
                for (part, (start, len)) in parts.iter().zip(spans(parts, start, len)) {
                    part.area.collect(rect.with_span(*axis, start, len), found);
                }
            }
        }
    }

    /// Los bordes que se pueden mover: el camino hasta su corte, cuál de sus bordes es, la dirección en
    /// que se mueve y la línea que ocupa.
    pub fn borders(&self, rect: Rect) -> Vec<(Vec<usize>, usize, Axis, Rect)> {
        let mut found = Vec::new();
        self.collect_borders(rect, &mut Vec::new(), &mut found);
        found
    }

    fn collect_borders(
        &self,
        rect: Rect,
        path: &mut Vec<usize>,
        found: &mut Vec<(Vec<usize>, usize, Axis, Rect)>,
    ) {
        let Self::Split { axis, parts } = self else { return };
        let (start, len) = rect.span(*axis);
        for (i, (part, (start, len))) in parts.iter().zip(spans(parts, start, len)).enumerate() {
            if i > 0 {
                found.push((path.clone(), i - 1, *axis, rect.with_span(*axis, start, 0)));
            }
            path.push(i);
            part.area.collect_borders(rect.with_span(*axis, start, len), path, found);
            path.pop();
        }
    }

    /// Lo menos que puede medir en esa dirección para que quepan sus zonas con sus proporciones.
    fn min_len(&self, axis: Axis) -> i64 {
        match self {
            Self::Zone(_) => i64::from(MIN_ZONE),
            Self::Split { axis: own, parts } => parts
                .iter()
                .map(|part| {
                    let min = part.area.min_len(axis);
                    if *own == axis { (min * WHOLE + part.size - 1) / part.size } else { min }
                })
                .max()
                .unwrap_or(0),
        }
    }

    /// Hasta dónde puede ir un borde, en medidas del monitor.
    pub fn border_limits(&self, path: &[usize], index: usize, rect: Rect) -> Option<(i32, i32)> {
        let Self::Split { axis, parts } = self else { return None };
        let (start, len) = rect.span(*axis);
        let mut spans = spans(parts, start, len);
        if let [first, rest @ ..] = path {
            let (start, len) = spans.nth(*first)?;
            return parts[*first].area.border_limits(rest, index, rect.with_span(*axis, start, len));
        }
        let ((from, before), (_, after)) = (spans.nth(index)?, spans.next()?);
        let low = from + parts[index].area.min_len(*axis) as i32;
        let high = from + before + after - parts[index + 1].area.min_len(*axis) as i32;
        (low <= high).then_some((low, high))
    }

    /// Lleva un borde a `place`, que ya está entre sus límites. Las dos franjas vecinas se ajustan.
    pub fn set_border(&mut self, path: &[usize], index: usize, place: i32, rect: Rect) {
        let Self::Split { axis, parts } = self else { return };
        let (start, len) = rect.span(*axis);
        if let [first, rest @ ..] = path {
            let inner = spans(parts, start, len).nth(*first);
            if let Some((start, len)) = inner {
                let rect = rect.with_span(*axis, start, len);
                parts[*first].area.set_border(rest, index, place, rect);
            }
            return;
        }
        let before: i64 = parts[..index].iter().map(|part| part.size).sum();
        let both = parts[index].size + parts[index + 1].size;
        let size = divide(i64::from(place - start) * WHOLE, i64::from(len)) - before;
        parts[index].size = size;
        parts[index + 1].size = both - size;
    }

    pub fn swap(&mut self, a: u8, b: u8) {
        match self {
            Self::Zone(player) if *player == a => *player = b,
            Self::Zone(player) if *player == b => *player = a,
            Self::Zone(_) => {}
            Self::Split { parts, .. } => parts.iter_mut().for_each(|part| part.area.swap(a, b)),
        }
    }

    /// Lo que queda al quitar a ese jugador: sus vecinos de franja se reparten el sitio.
    pub fn without(self, player: u8) -> Option<Self> {
        match self {
            Self::Zone(own) => (own != player).then_some(self),
            Self::Split { axis, parts } => {
                let left: Vec<_> = parts
                    .into_iter()
                    .filter_map(|part| Some((part.size, part.area.without(player)?)))
                    .collect();
                (!left.is_empty()).then(|| Self::split(axis, left))
            }
        }
    }

    /// Parte en dos la zona de `neighbor` y pone a `player` de ese lado.
    pub fn insert(self, player: u8, neighbor: u8, side: Side) -> Self {
        match self {
            Self::Zone(own) if own == neighbor => {
                let first = matches!(side, Side::Left | Side::Top);
                let pair = if first { [player, own] } else { [own, player] };
                Self::strips(side.axis(), &pair)
            }
            Self::Zone(_) => self,
            Self::Split { axis, parts } => {
                let put = |part: Part| Part { area: part.area.insert(player, neighbor, side), ..part };
                Self::Split { axis, parts: parts.into_iter().map(put).collect() }
            }
        }
    }

    /// Deja los cortes seguidos en la misma dirección en uno solo, para que sus bordes se muevan por
    /// igual, salvo que el redondeo deje una zona justo por debajo del mínimo.
    pub fn tidy(self) -> Self {
        let flat = self.clone().flat();
        if flat.is_sound() { flat } else { self }
    }

    fn flat(self) -> Self {
        let Self::Split { axis, parts } = self else { return self };
        let mut all = Vec::new();
        for part in parts {
            match part.area.flat() {
                Self::Split { axis: own, parts } if own == axis => {
                    let ends = parts.iter().scan(0, |done, inner| {
                        *done += inner.size;
                        Some(divide(*done * part.size, WHOLE))
                    });
                    let mut before = 0;
                    let sizes: Vec<_> =
                        ends.map(|end| end - std::mem::replace(&mut before, end)).collect();
                    all.extend(sizes.into_iter().zip(parts).map(|(size, p)| Part { size, ..p }));
                }
                area => all.push(Part { area, ..part }),
            }
        }
        Self::Split { axis, parts: all }
    }

    /// El mismo reparto para un monitor girado: lo que iba a lo ancho va a lo alto.
    pub fn turned(self) -> Self {
        match self {
            Self::Zone(_) => self,
            Self::Split { axis, parts } => {
                let turn = |part: Part| Part { area: part.area.turned(), ..part };
                Self::Split { axis: axis.other(), parts: parts.into_iter().map(turn).collect() }
            }
        }
    }

    /// Los cortes cuadran y ninguna zona es menor que el mínimo. Lo leído del disco puede ser cualquier
    /// cosa, así que se mira antes de hacer cuentas con ello.
    pub fn is_sound(&self) -> bool {
        self.cuts_add_up()
            && self.zones(Rect::FULL).iter().all(|(_, zone)| zone.w >= MIN_ZONE && zone.h >= MIN_ZONE)
    }

    fn cuts_add_up(&self) -> bool {
        match self {
            Self::Zone(_) => true,
            Self::Split { parts, .. } => {
                parts.len() >= 2
                    && parts.iter().all(|part| (1..WHOLE).contains(&part.size) && part.area.cuts_add_up())
                    && parts.iter().map(|part| i128::from(part.size)).sum::<i128>() == i128::from(WHOLE)
            }
        }
    }
}
