//! Cuándo mover la ventana de un jugador a su zona y cuándo dejar de intentarlo. Es lógica pura: el
//! reloj y las ventanas llegan de fuera.

use std::time::Duration;

use super::Rect;

/// Hasta cuándo se atienden las ventanas, desde que se abrió el juego.
pub const LIMIT: Duration = Duration::from_secs(120);
/// Con tanto tiempo en su sitio, si cambia es porque alguien quiso: se deja donde está.
pub const SETTLED: Duration = Duration::from_secs(10);
/// Lo que puede tardar en aparecer lo que abre un lanzador que ya se cerró.
const GONE: Duration = Duration::from_secs(5);
/// Intentos con una misma ventana.
const TRIES: u8 = 3;
/// Intentos con todas las que vaya abriendo el juego.
const TOTAL_TRIES: u8 = 9;
/// Diferencia que no se nota, en píxeles.
const SLACK: i32 = 4;

/// Lo que se ve al mirar una vez.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// Ya no queda ningún proceso de esa copia.
    Gone,
    /// Sigue abierta, sin ventana o con ella minimizada.
    NoWindow,
    Window { id: isize, rect: Rect },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Waiting,
    Placed,
    /// No apareció ninguna ventana.
    Missing,
    /// La ventana no acepta ese sitio o ese tamaño.
    Refused,
    /// Estuvo en su sitio y después cambió: se queda como está.
    Moved,
    /// La copia se cerró antes de acomodarla.
    Closed,
}

impl Status {
    pub fn is_problem(self) -> bool {
        !matches!(self, Self::Waiting | Self::Placed)
    }
}

#[derive(Clone, Copy, Debug)]
struct Current {
    id: isize,
    tries: u8,
    /// Desde cuándo está en su sitio.
    fits_since: Option<Duration>,
}

/// La ventana de un jugador.
#[derive(Clone, Debug)]
pub struct Placement {
    zone: Rect,
    status: Status,
    current: Option<Current>,
    total: u8,
    gone_since: Option<Duration>,
}

impl Placement {
    pub fn new(zone: Rect) -> Self {
        Self { zone, status: Status::Waiting, current: None, total: 0, gone_since: None }
    }

    pub fn zone(&self) -> Rect {
        self.zone
    }

    pub fn status(&self) -> Status {
        self.status
    }

    /// Apunta lo visto a esa hora, contada desde que se abrió el juego. Verdadero si hay que mover
    /// ahora la ventana a su zona.
    pub fn look(&mut self, seen: Seen, at: Duration) -> bool {
        if self.status == Status::Closed {
            return false;
        }
        let (id, rect) = match seen {
            Seen::Window { id, rect } => (id, rect),
            Seen::NoWindow => {
                self.gone_since = None;
                if at >= LIMIT && self.status == Status::Waiting {
                    self.status = Status::Missing;
                }
                return false;
            }
            Seen::Gone => {
                if at.saturating_sub(*self.gone_since.get_or_insert(at)) >= GONE {
                    self.status = Status::Closed;
                }
                return false;
            }
        };
        self.gone_since = None;
        if self.current.is_none_or(|current| current.id != id) {
            self.current = Some(Current { id, tries: 0, fits_since: None });
            self.status = Status::Waiting;
        }
        let Some(current) = &mut self.current else { return false };
        if fits(rect, self.zone) {
            // La que se dejó donde estaba también puede volver sola.
            current.fits_since.get_or_insert(at);
            self.status = Status::Placed;
            return false;
        }
        if self.status == Status::Moved || self.status == Status::Refused {
            return false;
        }
        if current.fits_since.take().is_some_and(|since| at.saturating_sub(since) >= SETTLED) {
            self.status = Status::Moved;
            return false;
        }
        if at >= LIMIT || current.tries >= TRIES || self.total >= TOTAL_TRIES {
            self.status = Status::Refused;
            return false;
        }
        self.status = Status::Waiting;
        current.tries += 1;
        self.total += 1;
        true
    }
}

fn fits(rect: Rect, zone: Rect) -> bool {
    let near = |a: i32, b: i32| (i64::from(a) - i64::from(b)).abs() <= i64::from(SLACK);
    near(rect.x, zone.x) && near(rect.y, zone.y) && near(rect.w, zone.w) && near(rect.h, zone.h)
}

/// Lo que hay que decir de las ventanas, y si todo salió bien. `None` mientras falte alguna por saber.
/// El primer jugador es el 0.
pub fn summary(statuses: &[Status]) -> Option<(bool, String)> {
    if statuses.contains(&Status::Waiting) {
        return None;
    }
    let of = |wanted: Status| {
        let players: Vec<_> = (1..).zip(statuses).filter(|(_, own)| **own == wanted).collect();
        let names: Vec<_> = players.iter().map(|(player, _)| player.to_string()).collect();
        match names.split_last() {
            None => None,
            Some((only, [])) => Some(format!("Jugador {only}")),
            Some((last, others)) => Some(format!("Jugadores {} y {last}", others.join(", "))),
        }
    };
    let problems: Vec<_> = [
        (Status::Missing, "no apareció su ventana"),
        (Status::Closed, "el juego se cerró; puede que no deje abrir varias copias"),
        (Status::Refused, "el juego no dejó acomodar su ventana; prueba a ponerlo en modo ventana"),
        (Status::Moved, "su ventana cambió de sitio y se dejó así"),
    ]
    .into_iter()
    .filter_map(|(status, what)| Some(format!("{}: {what}.", of(status)?)))
    .collect();
    Some(if problems.is_empty() {
        (true, "Cada ventana está en su lugar".to_owned())
    } else {
        (false, problems.join(" "))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZONE: Rect = Rect { x: 960, y: 0, w: 960, h: 1080 };
    const ELSEWHERE: Rect = Rect { x: 100, y: 100, w: 800, h: 600 };

    fn window(id: isize, rect: Rect) -> Seen {
        Seen::Window { id, rect }
    }

    /// Mira cada segundo y cuenta cuántas veces se pidió moverla.
    fn watch(placement: &mut Placement, seconds: std::ops::Range<u64>, seen: impl Fn(u64) -> Seen) -> usize {
        seconds.filter(|&s| placement.look(seen(s), Duration::from_secs(s))).count()
    }

    #[test]
    fn a_window_is_moved_once_and_then_left_alone() {
        let mut one = Placement::new(ZONE);
        assert_eq!(watch(&mut one, 0..5, |_| Seen::NoWindow), 0);
        assert!(one.look(window(1, ELSEWHERE), Duration::from_secs(5)));
        assert_eq!(one.status(), Status::Waiting);
        let close = Rect { x: ZONE.x + SLACK, ..ZONE };
        assert_eq!(watch(&mut one, 6..60, |_| window(1, close)), 0);
        assert_eq!(one.status(), Status::Placed);
        // Alguien la movió después: no se le lleva la contra.
        assert_eq!(watch(&mut one, 60..200, |_| window(1, ELSEWHERE)), 0);
        assert_eq!(one.status(), Status::Moved);
        assert_eq!(watch(&mut one, 200..201, |_| window(1, ZONE)), 0);
        assert_eq!(one.status(), Status::Placed);
    }

    #[test]
    fn a_window_that_refuses_is_not_tried_forever() {
        let mut one = Placement::new(ZONE);
        assert_eq!(watch(&mut one, 0..300, |_| window(1, ELSEWHERE)), usize::from(TRIES));
        assert_eq!(one.status(), Status::Refused);
        // Una que cambia todo el tiempo tampoco.
        let mut many = Placement::new(ZONE);
        let changing = |s: u64| window(s as isize, ELSEWHERE);
        assert_eq!(watch(&mut many, 0..300, changing), usize::from(TOTAL_TRIES));
        assert_eq!(many.status(), Status::Refused);
        // Ni la que vuelve a moverse nada más colocarla.
        let mut fighting = Placement::new(ZONE);
        let turns = |s: u64| window(1, if s.is_multiple_of(2) { ELSEWHERE } else { ZONE });
        assert_eq!(watch(&mut fighting, 0..300, turns), usize::from(TRIES));
    }

    #[test]
    fn the_game_window_follows_the_one_of_its_launcher() {
        let mut one = Placement::new(ZONE);
        watch(&mut one, 0..10, |_| window(1, ELSEWHERE));
        assert_eq!(one.status(), Status::Refused);
        assert!(one.look(window(2, ELSEWHERE), Duration::from_secs(10)));
        assert!(!one.look(window(2, ZONE), Duration::from_secs(11)));
        assert_eq!(one.status(), Status::Placed);
    }

    #[test]
    fn missing_and_closed_are_told_apart() {
        let mut missing = Placement::new(ZONE);
        watch(&mut missing, 0..120, |_| Seen::NoWindow);
        assert_eq!(missing.status(), Status::Waiting);
        watch(&mut missing, 120..121, |_| Seen::NoWindow);
        assert_eq!(missing.status(), Status::Missing);
        // El lanzador se cierra un momento antes de que aparezca el juego.
        let mut brief = Placement::new(ZONE);
        watch(&mut brief, 0..4, |_| Seen::Gone);
        assert!(brief.look(window(1, ELSEWHERE), Duration::from_secs(4)));
        let mut closed = Placement::new(ZONE);
        watch(&mut closed, 0..6, |_| Seen::Gone);
        assert_eq!(closed.status(), Status::Closed);
        assert!(!closed.look(window(1, ELSEWHERE), Duration::from_secs(7)));
    }

    #[test]
    fn the_summary_names_the_players_with_a_problem() {
        use Status::{Closed, Missing, Placed, Refused, Waiting};
        assert_eq!(summary(&[Placed, Waiting]), None);
        assert_eq!(summary(&[Placed, Placed]).map(|(ok, _)| ok), Some(true));
        let (ok, text) = summary(&[Placed, Missing, Missing, Closed]).unwrap();
        assert!(!ok);
        assert!(text.starts_with("Jugadores 2 y 3: no apareció su ventana. Jugador 4: el juego se cerró"));
        let (_, text) = summary(&[Refused; 3]).unwrap();
        assert!(text.starts_with("Jugadores 1, 2 y 3: "));
    }
}
