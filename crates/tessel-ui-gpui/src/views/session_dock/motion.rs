//! Animaciones del tablero: interrumpibles y sin cuadros en reposo.

use std::time::Instant;

use super::super::sections::bezier;

/// Ancho del tablero lateral pequeño.
pub const DOCK_RAIL_WIDTH: f32 = 108.0;
pub const DOCK_WIDTH: f32 = 600.0;
pub const DOCK_TRANSITION_MS: f32 = 260.0;
pub const MULTI_TRANSITION_MS: f32 = 240.0;

/// Animación de ancho del tablero de sesión (~260 ms con `--ease-drawer` del prototipo).
#[derive(Clone, Debug)]
pub struct DockWidthMotion {
    pub open: bool,
    pub progress: f32,
    start_progress: f32,
    started_at: Option<Instant>,
}

impl DockWidthMotion {
    pub fn new(open: bool) -> Self {
        let progress = if open { 1.0 } else { 0.0 };
        Self {
            open,
            progress,
            start_progress: progress,
            started_at: None,
        }
    }

    pub fn set_open(&mut self, target: bool, immediate: bool, now: Instant) -> bool {
        // Se llama en cada cuadro: hacia el mismo destino sigue la animación en curso.
        if self.open == target && !(immediate && self.started_at.is_some()) {
            return false;
        }
        if self.started_at.is_some() {
            let _ = self.sample(now, immediate);
        }
        self.open = target;
        if immediate {
            self.progress = if target { 1.0 } else { 0.0 };
            self.start_progress = self.progress;
            self.started_at = None;
        } else {
            self.start_progress = self.progress;
            self.started_at = Some(now);
        }
        true
    }

    /// Devuelve `(progreso 0..=1, sigue_animando)` usando `--ease-drawer` (`cubic-bezier(0.32, 0.72, 0, 1)`).
    pub fn sample(&mut self, now: Instant, immediate: bool) -> (f32, bool) {
        let target = if self.open { 1.0 } else { 0.0 };
        if immediate {
            self.progress = target;
            self.start_progress = target;
            self.started_at = None;
            return (target, false);
        }
        let Some(start) = self.started_at else {
            self.progress = target;
            return (target, false);
        };
        let dist = (target - self.start_progress).abs();
        if dist <= 0.0001 {
            self.progress = target;
            self.started_at = None;
            return (target, false);
        }
        let duration_ms = (DOCK_TRANSITION_MS * dist).max(1.0);
        let elapsed_ms = now.saturating_duration_since(start).as_secs_f32() * 1000.0;
        if elapsed_ms >= duration_ms {
            self.progress = target;
            self.start_progress = target;
            self.started_at = None;
            return (target, false);
        }
        let t = (elapsed_ms / duration_ms).clamp(0.0, 1.0);
        let eased = bezier(t, 0.32, 0.72, 0.0, 1.0);
        self.progress =
            (self.start_progress + (target - self.start_progress) * eased).clamp(0.0, 1.0);
        (self.progress, true)
    }

    pub fn width_px(progress: f32, target_width: f32) -> f32 {
        let p = progress.clamp(0.0, 1.0);
        let target = target_width.max(DOCK_RAIL_WIDTH);
        DOCK_RAIL_WIDTH + (target - DOCK_RAIL_WIDTH) * p
    }
}

/// Animación suave para desplegar/plegar la vista multijugador del tablero (~240 ms, `--ease-out`).
#[derive(Clone, Debug)]
pub struct MultiExpandMotion {
    pub expanded: bool,
    pub progress: f32,
    start_progress: f32,
    started_at: Option<Instant>,
}

impl MultiExpandMotion {
    pub fn new(expanded: bool) -> Self {
        let progress = if expanded { 1.0 } else { 0.0 };
        Self {
            expanded,
            progress,
            start_progress: progress,
            started_at: None,
        }
    }

    pub fn set_expanded(&mut self, target: bool, immediate: bool, now: Instant) -> bool {
        // Se llama en cada cuadro: hacia el mismo destino sigue la animación en curso.
        if self.expanded == target && !(immediate && self.started_at.is_some()) {
            return false;
        }
        if self.started_at.is_some() {
            let _ = self.sample(now, immediate);
        }
        self.expanded = target;
        if immediate {
            self.progress = if target { 1.0 } else { 0.0 };
            self.start_progress = self.progress;
            self.started_at = None;
        } else {
            self.start_progress = self.progress;
            self.started_at = Some(now);
        }
        true
    }

    /// Devuelve `(progreso 0..=1, sigue_animando)` usando `--ease-out` (`cubic-bezier(0.23, 1, 0.32, 1)`).
    pub fn sample(&mut self, now: Instant, immediate: bool) -> (f32, bool) {
        let target = if self.expanded { 1.0 } else { 0.0 };
        if immediate {
            self.progress = target;
            self.start_progress = target;
            self.started_at = None;
            return (target, false);
        }
        let Some(start) = self.started_at else {
            self.progress = target;
            return (target, false);
        };
        let dist = (target - self.start_progress).abs();
        if dist <= 0.0001 {
            self.progress = target;
            self.started_at = None;
            return (target, false);
        }
        let duration_ms = (MULTI_TRANSITION_MS * dist).max(1.0);
        let elapsed_ms = now.saturating_duration_since(start).as_secs_f32() * 1000.0;
        if elapsed_ms >= duration_ms {
            self.progress = target;
            self.start_progress = target;
            self.started_at = None;
            return (target, false);
        }
        let t = (elapsed_ms / duration_ms).clamp(0.0, 1.0);
        let eased = bezier(t, 0.23, 1.0, 0.32, 1.0);
        self.progress =
            (self.start_progress + (target - self.start_progress) * eased).clamp(0.0, 1.0);
        (self.progress, true)
    }
}

/// Lo que tarda en entrar un asiento y lo que espera cada uno al anterior.
pub const SEAT_ENTER_MS: f32 = 150.0;
pub const SEAT_STEP_MS: f32 = 18.0;

/// Entrada escalonada de los asientos. Cada uno conserva su avance si cambia el número de
/// jugadores a mitad de camino.
#[derive(Clone, Debug, Default)]
pub struct SeatsMotion {
    count: usize,
    /// Momento en que empieza a entrar cada asiento y cuánto espera (ms); `None` si ya llegó.
    entering: [Option<(Instant, f32)>; 8],
}

impl SeatsMotion {
    pub fn new(count: usize) -> Self {
        Self {
            count: count.min(8),
            entering: [None; 8],
        }
    }

    /// Los asientos nuevos entran uno tras otro; los que se van desaparecen con su hueco.
    pub fn set_count(&mut self, count: usize, immediate: bool, now: Instant) {
        let count = count.min(8);
        for (order, seat) in (self.count..count).enumerate() {
            self.entering[seat] = (!immediate).then_some((now, order as f32 * SEAT_STEP_MS));
        }
        self.entering[count..].fill(None);
        self.count = count;
    }

    /// Vuelve a hacer entrar a todos, al abrir el tablero completo.
    pub fn restart(&mut self, count: usize, immediate: bool, now: Instant) {
        self.count = 0;
        self.set_count(count, immediate, now);
    }

    /// Avance (0..=1) de cada asiento y si alguno sigue entrando.
    pub fn sample(&mut self, now: Instant, immediate: bool) -> ([f32; 8], bool) {
        let mut progress = [1.0; 8];
        for (seat, value) in self.entering.iter_mut().zip(&mut progress) {
            let Some((start, wait)) = *seat else {
                continue;
            };
            let ms = now.saturating_duration_since(start).as_secs_f32() * 1000.0 - wait;
            if immediate || ms >= SEAT_ENTER_MS {
                *seat = None;
            } else {
                *value = bezier((ms / SEAT_ENTER_MS).max(0.0), 0.23, 1.0, 0.32, 1.0);
            }
        }
        (progress, self.entering.iter().any(Option::is_some))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn seats_enter_one_after_another_in_less_than_300_ms() {
        use std::time::Duration;
        let ms = Duration::from_millis;
        let t0 = Instant::now();
        let mut seats = SeatsMotion::new(1);
        assert!(!seats.sample(t0, false).1);

        seats.set_count(8, false, t0);
        let (mid, moving) = seats.sample(t0 + ms(60), false);
        assert!(moving && mid[0] == 1.0);
        assert!(mid[1] > mid[2] && mid[2] > mid[3] && mid[7] == 0.0);
        let (done, moving) = seats.sample(t0 + ms(299), false);
        assert!(!moving && done == [1.0; 8]);
        // También al entrar los ocho.
        seats.restart(8, false, t0);
        assert!(seats.sample(t0 + ms(100), false).1);
        assert!(!seats.sample(t0 + ms(299), false).1);
    }

    #[::core::prelude::v1::test]
    fn seats_can_be_interrupted_and_snap_with_reduced_motion() {
        use std::time::Duration;
        let ms = Duration::from_millis;
        let t0 = Instant::now();
        let mut seats = SeatsMotion::new(1);
        seats.set_count(4, false, t0);
        let before = seats.sample(t0 + ms(70), false).0;
        assert!(before[1] < 1.0);

        // Sumar gente a medias no reinicia a quien ya venía entrando.
        seats.set_count(6, false, t0 + ms(70));
        let after = seats.sample(t0 + ms(70), false).0;
        assert_eq!(after[..4], before[..4]);
        assert_eq!(after[4..6], [0.0, 0.0]);
        // Quitarla corta la entrada de los que se van.
        seats.set_count(2, false, t0 + ms(80));
        assert!(!seats.sample(t0 + ms(200), false).1);

        seats.set_count(8, true, t0 + ms(300));
        assert_eq!(seats.sample(t0 + ms(300), true), ([1.0; 8], false));
        // Activarlo a mitad de camino también termina al instante.
        seats.restart(8, false, t0 + ms(400));
        assert_eq!(seats.sample(t0 + ms(410), true), ([1.0; 8], false));
    }

    #[::core::prelude::v1::test]
    fn asking_for_the_same_target_every_frame_does_not_restart() {
        use std::time::Duration;
        let t0 = Instant::now();
        let (mut dock, mut multi) = (DockWidthMotion::new(false), MultiExpandMotion::new(false));
        let (mut once_dock, mut once_multi) = (dock.clone(), multi.clone());
        once_dock.set_open(true, false, t0);
        once_multi.set_expanded(true, false, t0);
        for ms in (0..DOCK_TRANSITION_MS as u64).step_by(16) {
            let now = t0 + Duration::from_millis(ms);
            assert_eq!(dock.set_open(true, false, now), ms == 0);
            assert_eq!(multi.set_expanded(true, false, now), ms == 0);
            assert_eq!(dock.sample(now, false), once_dock.sample(now, false));
            assert_eq!(multi.sample(now, false), once_multi.sample(now, false));
        }
        let end = t0 + Duration::from_millis(DOCK_TRANSITION_MS as u64);
        assert_eq!(dock.sample(end, false), (1., false));
        assert_eq!(multi.sample(end, false), (1., false));

        // Pedirlo sin animación sí termina la que estaba en curso.
        dock.set_open(false, false, end);
        assert!(dock.set_open(false, true, end));
        assert_eq!(dock.sample(end, false), (0., false));
    }

    #[::core::prelude::v1::test]
    fn dock_width_motion_animates_smoothly_and_interrupts_cleanly() {
        use std::time::Duration;

        assert_eq!(DOCK_TRANSITION_MS, 260.0);
        let t0 = Instant::now();
        let mut motion = DockWidthMotion::new(false);
        assert_eq!(DockWidthMotion::width_px(motion.progress, DOCK_WIDTH), DOCK_RAIL_WIDTH);

        assert!(motion.set_open(true, false, t0));
        let (mid, anim) = motion.sample(t0 + Duration::from_millis(130), false);
        assert!(anim);
        assert!(mid > 0.65 && mid < 1.0);
        let mid_w = DockWidthMotion::width_px(mid, DOCK_WIDTH);
        assert!(mid_w > DOCK_RAIL_WIDTH && mid_w < DOCK_WIDTH);

        // Interrupt halfway and close smoothly
        let t1 = t0 + Duration::from_millis(130);
        assert!(motion.set_open(false, false, t1));
        let (mid_close, closing) = motion.sample(t1 + Duration::from_millis(60), false);
        assert!(closing);
        assert!(mid_close < mid && mid_close > 0.0);

        let (closed, still_closing) = motion.sample(t1 + Duration::from_millis(300), false);
        assert!(!still_closing);
        assert_eq!(closed, 0.0);
        assert_eq!(DockWidthMotion::width_px(closed, DOCK_WIDTH), DOCK_RAIL_WIDTH);

        // Static / reduced-motion snaps immediately
        let t2 = t1 + Duration::from_millis(350);
        assert!(motion.set_open(true, true, t2));
        let (snap, snap_anim) = motion.sample(t2, true);
        assert!(!snap_anim);
        assert_eq!(snap, 1.0);
    }

    #[::core::prelude::v1::test]
    fn multi_expand_motion_unfolds_folds_and_snaps_when_static() {
        use std::time::Duration;

        assert_eq!(MULTI_TRANSITION_MS, 240.0);
        let t0 = Instant::now();
        let mut motion = MultiExpandMotion::new(false);
        assert_eq!(motion.progress, 0.0);

        assert!(motion.set_expanded(true, false, t0));
        let (mid, anim) = motion.sample(t0 + Duration::from_millis(120), false);
        assert!(anim);
        assert!(mid > 0.65 && mid < 1.0);

        let (done, still) = motion.sample(t0 + Duration::from_millis(260), false);
        assert!(!still);
        assert_eq!(done, 1.0);

        // Collapse halfway and verify interruptibility
        let t1 = t0 + Duration::from_millis(300);
        assert!(motion.set_expanded(false, false, t1));
        let (mid_fold, folding) = motion.sample(t1 + Duration::from_millis(80), false);
        assert!(folding);
        assert!(mid_fold > 0.0 && mid_fold < 1.0);

        // Static mode snaps immediately
        let t2 = t1 + Duration::from_millis(100);
        assert!(motion.set_expanded(true, true, t2));
        let (snap, snap_anim) = motion.sample(t2, true);
        assert!(!snap_anim);
        assert_eq!(snap, 1.0);
    }
}
