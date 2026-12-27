//! Cuándo mover la ventana de un jugador a su zona y cuándo dejar de intentarlo. Es lógica pura: el
//! reloj y las ventanas llegan de fuera.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::{Monitor, Rect};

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
    /// `framed`: todavía tiene barra de título o bordes que se le pueden quitar.
    Window { id: isize, rect: Rect, framed: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    /// La pantalla de su zona ya no está o cambió de tamaño: se queda donde está.
    NoScreen,
}

impl Status {
    pub fn is_problem(self) -> bool {
        !matches!(self, Self::Waiting | Self::Placed)
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Current {
    id: isize,
    tries: u8,
    /// Veces que se le quitó el marco estando ya en su sitio.
    unframed: u8,
    /// Desde cuándo está en su sitio.
    fits_since: Option<Duration>,
}

/// La ventana de un jugador.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Placement {
    zone: Rect,
    status: Status,
    current: Option<Current>,
    total: u8,
    /// Desde cuándo tiene una ventana a la vista.
    seen_since: Option<Duration>,
    /// La tuvo un rato seguido.
    played: bool,
    gone_since: Option<Duration>,
    ended: bool,
    /// Su zona sigue dentro de una pantalla.
    on_screen: bool,
}

impl Placement {
    pub fn new(zone: Rect) -> Self {
        Self {
            zone,
            status: Status::Waiting,
            current: None,
            total: 0,
            seen_since: None,
            played: false,
            gone_since: None,
            ended: false,
            on_screen: true,
        }
    }

    pub fn zone(&self) -> Rect {
        self.zone
    }

    pub fn status(&self) -> Status {
        self.status
    }

    /// Si la zona sigue dentro de una pantalla. Hay que decirlo antes de cada mirada.
    pub fn set_screen(&mut self, here: bool) {
        self.on_screen = here;
    }

    /// La copia ya no existe: no hay nada más que mirar.
    pub fn ended(&self) -> bool {
        self.ended
    }

    /// Dejó de verse su ventana. El tiempo sin ninguna no cuenta como jugado.
    fn out_of_sight(&mut self, at: Duration) {
        self.played |= self.seen_since.take().is_some_and(|since| at.saturating_sub(since) >= SETTLED);
    }

    /// Apunta lo visto a esa hora, contada desde que se abrió el juego. Verdadero si hay que mover
    /// ahora la ventana a su zona o quitarle el marco.
    pub fn look(&mut self, seen: Seen, at: Duration) -> bool {
        if self.ended {
            return false;
        }
        let (id, rect, framed) = match seen {
            Seen::Window { id, rect, framed } => (id, rect, framed),
            Seen::NoWindow => {
                self.out_of_sight(at);
                self.gone_since = None;
                if at >= LIMIT && self.status == Status::Waiting {
                    self.status = Status::Missing;
                }
                return false;
            }
            Seen::Gone => {
                self.out_of_sight(at);
                let gone = *self.gone_since.get_or_insert(at);
                // Después de `LIMIT` ya no se vuelve a mirar: o se dice ahora o no se dice.
                if at.saturating_sub(gone) >= GONE || at >= LIMIT {
                    self.ended = true;
                    // Con la ventana un rato a la vista, la cerró quien jugaba.
                    if !self.played || self.status == Status::Waiting {
                        self.status = Status::Closed;
                    }
                }
                return false;
            }
        };
        self.gone_since = None;
        self.seen_since.get_or_insert(at);
        if self.current.is_none_or(|current| current.id != id) {
            self.current = Some(Current { id, tries: 0, unframed: 0, fits_since: None });
            self.status = Status::Waiting;
        }
        let Some(current) = &mut self.current else { return false };
        if fits(rect, self.zone) {
            // La que se dejó donde estaba también puede volver sola.
            current.fits_since.get_or_insert(at);
            self.status = Status::Placed;
            // El juego puede volver a ponerse el marco: no se le insiste para siempre.
            let ask = framed && self.on_screen && current.unframed < TRIES;
            current.unframed += u8::from(ask);
            return ask;
        }
        if self.status == Status::Moved || self.status == Status::Refused {
            return false;
        }
        let fits_since = current.fits_since.take();
        if !self.on_screen {
            // Ahí no se vería, y si estaba en su sitio la movió Windows. No gasta intentos: la pantalla
            // puede volver.
            self.status = Status::NoScreen;
            return false;
        }
        if fits_since.is_some_and(|since| at.saturating_sub(since) >= SETTLED) {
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

/// Si esa zona, en píxeles del escritorio, cabe entera en una de esas pantallas.
pub fn on_a_screen(zone: Rect, screens: &[Monitor]) -> bool {
    let within = |start: i32, len: i32, from: i32, size: i32| {
        start >= from && i64::from(start) + i64::from(len) <= i64::from(from) + i64::from(size)
    };
    screens.iter().any(|m| within(zone.x, zone.w, m.x, m.w) && within(zone.y, zone.h, m.y, m.h))
}

fn fits(rect: Rect, zone: Rect) -> bool {
    let near = |a: i32, b: i32| (i64::from(a) - i64::from(b)).abs() <= i64::from(SLACK);
    near(rect.x, zone.x) && near(rect.y, zone.y) && near(rect.w, zone.w) && near(rect.h, zone.h)
}

/// Los jugadores con un problema, agrupados por lo que pasó: vacío si todo salió bien. `None` mientras
/// falte alguna ventana por saber. El primer jugador es el 0.
pub fn problems(statuses: &[Status]) -> Option<Vec<(Status, Vec<usize>)>> {
    if statuses.contains(&Status::Waiting) {
        return None;
    }
    let of = |wanted: Status| {
        let players: Vec<_> = (0..).zip(statuses).filter(|(_, own)| **own == wanted).map(|(at, _)| at).collect();
        (!players.is_empty()).then_some((wanted, players))
    };
    let order = [Status::Missing, Status::Closed, Status::NoScreen, Status::Refused, Status::Moved];
    Some(order.into_iter().filter_map(of).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZONE: Rect = Rect { x: 960, y: 0, w: 960, h: 1080 };
    const ELSEWHERE: Rect = Rect { x: 100, y: 100, w: 800, h: 600 };

    fn window(id: isize, rect: Rect) -> Seen {
        Seen::Window { id, rect, framed: false }
    }

    #[test]
    fn a_window_in_place_loses_its_frame_without_insisting() {
        let framed = |_| Seen::Window { id: 1, rect: ZONE, framed: true };
        let mut placement = Placement::new(ZONE);
        assert_eq!(watch(&mut placement, 0..60, framed), usize::from(TRIES));
        assert_eq!(placement.status(), Status::Placed);
        // Una ventana nueva empieza de cero, y sin marco no hay nada que hacer.
        assert_eq!(watch(&mut placement, 60..70, |_| window(2, ZONE)), 0);
        assert!(placement.look(Seen::Window { id: 3, rect: ZONE, framed: true }, Duration::from_secs(70)));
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
    fn a_window_is_not_sent_to_a_screen_that_is_gone() {
        let screen = |x, w, h| Monitor { id: "a".to_owned(), x, y: 0, w, h, primary: x == 0 };
        assert!(on_a_screen(ZONE, &[screen(-1920, 1920, 1080), screen(0, 1920, 1080)]));
        // Se desconectó, o el juego cambió su tamaño.
        assert!(!on_a_screen(ZONE, &[]) && !on_a_screen(ZONE, &[screen(0, 1280, 720)]));
        // Entre dos pantallas no cabe entera en ninguna.
        assert!(!on_a_screen(ZONE, &[screen(0, 1000, 1080), screen(1000, 1000, 1080)]));

        let mut one = Placement::new(ZONE);
        one.set_screen(false);
        assert_eq!(watch(&mut one, 0..30, |_| window(1, ELSEWHERE)), 0);
        assert_eq!(one.status(), Status::NoScreen);
        // Esperar a la pantalla no gasta intentos: al volver, se acomoda.
        one.set_screen(true);
        assert!(one.look(window(1, ELSEWHERE), Duration::from_secs(30)));
        assert!(!one.look(window(1, ZONE), Duration::from_secs(31)));
        assert_eq!(one.status(), Status::Placed);
    }

    #[test]
    fn quitting_the_game_is_not_a_copy_that_was_not_allowed() {
        // Se jugó un rato y se cerró antes de que se dejara de mirar.
        let mut played = Placement::new(ZONE);
        watch(&mut played, 0..60, |_| window(1, ZONE));
        watch(&mut played, 60..70, |_| Seen::Gone);
        assert_eq!((played.status(), played.ended()), (Status::Placed, true));
        // Una que se cierra nada más abrir sí se dice.
        let mut refused = Placement::new(ZONE);
        watch(&mut refused, 0..5, |_| window(1, ZONE));
        watch(&mut refused, 5..15, |_| Seen::Gone);
        assert_eq!((refused.status(), refused.ended()), (Status::Closed, true));
    }

    #[test]
    fn time_without_a_window_is_not_time_played() {
        // El lanzador se ve un momento, no hay nada durante un minuto y el juego se cierra al abrirse.
        let mut one = Placement::new(ZONE);
        watch(&mut one, 0..1, |_| window(1, ELSEWHERE));
        watch(&mut one, 1..60, |_| Seen::NoWindow);
        watch(&mut one, 60..61, |_| window(2, ZONE));
        watch(&mut one, 61..70, |_| Seen::Gone);
        assert_eq!((one.status(), one.ended()), (Status::Closed, true));
        // Minimizarlo después de jugar un rato no borra lo jugado.
        let mut played = Placement::new(ZONE);
        watch(&mut played, 0..60, |_| window(1, ZONE));
        watch(&mut played, 60..62, |_| Seen::NoWindow);
        watch(&mut played, 62..70, |_| Seen::Gone);
        assert_eq!((played.status(), played.ended()), (Status::Placed, true));
    }

    #[test]
    fn a_window_moved_because_its_screen_left_comes_back_with_it() {
        let mut one = Placement::new(ZONE);
        watch(&mut one, 0..60, |_| window(1, ZONE));
        one.set_screen(false);
        assert_eq!(watch(&mut one, 60..70, |_| window(1, ELSEWHERE)), 0);
        assert_eq!(one.status(), Status::NoScreen);
        one.set_screen(true);
        assert!(one.look(window(1, ELSEWHERE), Duration::from_secs(70)));
        assert!(!one.look(window(1, ZONE), Duration::from_secs(71)));
        assert_eq!(one.status(), Status::Placed);
    }

    #[test]
    fn a_copy_that_closes_at_the_last_moment_is_told() {
        let mut late = Placement::new(ZONE);
        watch(&mut late, 0..118, |_| Seen::NoWindow);
        // Después de LIMIT ya no se vuelve a mirar.
        watch(&mut late, 118..121, |_| Seen::Gone);
        assert_eq!(late.status(), Status::Closed);
    }

    #[test]
    fn players_are_grouped_by_their_problem() {
        use Status::{Closed, Missing, Placed, Waiting};
        assert_eq!(problems(&[Placed, Waiting]), None);
        assert_eq!(problems(&[Placed, Placed]), Some(Vec::new()));
        let found = problems(&[Placed, Closed, Missing, Missing]);
        assert_eq!(found, Some(vec![(Missing, vec![2, 3]), (Closed, vec![1])]));
    }
}
