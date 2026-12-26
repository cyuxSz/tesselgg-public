//! The same egui scene is used by the native example and by offscreen validation.
use eframe::egui;

/// CSS `--ease-out: cubic-bezier(0.23, 1, 0.32, 1)` from `ui-proto/styles.css`.
#[allow(dead_code)]
pub const EASE_OUT: [f32; 4] = [0.23, 1.0, 0.32, 1.0];
/// CSS `--ease-drawer: cubic-bezier(0.32, 0.72, 0, 1)` from `ui-proto/styles.css`.
#[allow(dead_code)]
pub const EASE_DRAWER: [f32; 4] = [0.32, 0.72, 0.0, 1.0];

/// Evaluates a CSS `cubic-bezier(p1x, p1y, p2x, p2y)` timing curve at normalized time `x`.
#[allow(dead_code)]
pub fn cubic_bezier(p1x: f32, p1y: f32, p2x: f32, p2y: f32, x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let bez = |t: f32, a: f32, b: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..20 {
        let mid = (lo + hi) * 0.5;
        if bez(mid, p1x, p2x) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bez((lo + hi) * 0.5, p1y, p2y).clamp(0.0, 1.0)
}

/// Evaluates `--ease-out` at normalized time `t` in `[0, 1]`.
#[allow(dead_code)]
pub fn ease_out(t: f32) -> f32 {
    cubic_bezier(EASE_OUT[0], EASE_OUT[1], EASE_OUT[2], EASE_OUT[3], t)
}

/// Evaluates `--ease-drawer` at normalized time `t` in `[0, 1]`.
#[allow(dead_code)]
pub fn ease_drawer(t: f32) -> f32 {
    cubic_bezier(
        EASE_DRAWER[0],
        EASE_DRAWER[1],
        EASE_DRAWER[2],
        EASE_DRAWER[3],
        t,
    )
}

/// Reads the shared reduced-motion preference stored in `egui::Context`.
#[allow(dead_code)]
pub fn reduced_motion(ctx: &egui::Context) -> bool {
    super::atmosphere::is_reduced_motion(ctx)
}

/// Updates the shared reduced-motion preference in `egui::Context`.
#[allow(dead_code)]
pub fn set_reduced_motion(ctx: &egui::Context, enabled: bool) {
    ctx.data_mut(|data| {
        data.insert_temp(egui::Id::unique("u7-reduced-motion"), enabled);
    });
}

/// Returns eased progress in `[0, 1]`, snapping to `1.0` when reduced motion is enabled.
#[allow(dead_code)]
pub fn motion_progress(ctx: &egui::Context, elapsed: f32, duration: f32, curve: [f32; 4]) -> f32 {
    if reduced_motion(ctx) || duration <= 0.0 {
        return 1.0;
    }
    cubic_bezier(
        curve[0],
        curve[1],
        curve[2],
        curve[3],
        (elapsed / duration).clamp(0.0, 1.0),
    )
}

pub fn draw(ui: &mut egui::Ui, state: &mut super::model::State) {
    let ctx = ui.ctx().clone();
    // A single opaque background matching the active atmosphere and Dark/Light theme.
    let palette = super::atmosphere::current_palette(&ctx);
    let bounds = ui.max_rect();
    ui.painter().rect_filled(bounds, 0, palette.bg);
    super::atmosphere::paint(ui);
    super::shell::dashboard(&ctx, ui, state);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_curves_match_endpoints_and_are_monotonic() {
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        assert_eq!(ease_drawer(0.0), 0.0);
        assert_eq!(ease_drawer(1.0), 1.0);

        let mut prev_out = 0.0;
        let mut prev_drawer = 0.0;
        for step in 1..=20 {
            let t = step as f32 / 20.0;
            let v_out = ease_out(t);
            let v_drawer = ease_drawer(t);
            assert!(v_out >= prev_out && v_out <= 1.0);
            assert!(v_drawer >= prev_drawer && v_drawer <= 1.0);
            prev_out = v_out;
            prev_drawer = v_drawer;
        }
        // Both curves accelerate quickly past linear midpoint.
        assert!(ease_out(0.25) > 0.5);
        assert!(ease_drawer(0.25) > 0.5);
    }

    #[test]
    fn motion_progress_snaps_when_reduced_motion_enabled() {
        let ctx = egui::Context::default();
        assert!(!reduced_motion(&ctx));
        let mid = motion_progress(&ctx, 0.1, 0.4, EASE_OUT);
        assert!((mid - ease_out(0.25)).abs() < 1e-5);

        set_reduced_motion(&ctx, true);
        assert!(reduced_motion(&ctx));
        assert_eq!(motion_progress(&ctx, 0.0, 0.4, EASE_OUT), 1.0);
        assert_eq!(motion_progress(&ctx, 0.1, 0.4, EASE_DRAWER), 1.0);
    }
}
