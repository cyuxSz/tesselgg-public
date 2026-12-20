use std::time::Duration;

use egui::{
    Color32, CornerRadius, Key, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};

pub const ZIP_ANIMATION_SECONDS: f64 = 0.440;
pub const SNAP_BACK_SECONDS: f64 = 0.220;

#[derive(Clone, Copy)]
pub struct ZipStyle {
    pub accent: Color32,
    pub foil: Color32,
    pub ink: Color32,
    pub surface: Color32,
    pub border: Color32,
    pub cover_colors: [Color32; 3],
}

impl Default for ZipStyle {
    fn default() -> Self {
        Self {
            accent: Color32::from_rgb(231, 157, 71),
            foil: Color32::from_rgb(77, 87, 103),
            ink: Color32::from_rgb(238, 244, 248),
            surface: Color32::from_rgb(29, 35, 44),
            border: Color32::from_rgb(112, 124, 140),
            cover_colors: [
                Color32::from_rgb(67, 104, 145),
                Color32::from_rgb(126, 76, 121),
                Color32::from_rgb(79, 127, 104),
            ],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZipOutcome {
    pub opened: bool,
    pub from_gesture: bool,
    pub dragging: bool,
    pub tearing: bool,
    pub progress: f32,
}

#[derive(Clone, Default)]
pub struct ZipPack {
    gesture: ZipGesture,
    tear_started: Option<f64>,
    tear_direction: f32,
    snap_started: Option<f64>,
    snap_from_progress: f32,
    snap_direction: f32,
    opened_from_gesture: bool,
    open_requested: bool,
}

impl ZipPack {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        pack_id: &str,
        card_rect: Rect,
        zip_rect: Rect,
        style: ZipStyle,
        reduced_motion: bool,
        card_clicked: bool,
    ) -> ZipOutcome {
        let now = ui.input(|input| input.time);
        let reduced_motion = reduced_motion || crate::view::reduced_motion(ui.ctx());
        let id = ui.scope_id().with(("u7-pack-zip", pack_id));
        let response = ui.interact(zip_rect, id, Sense::click_and_drag());

        if self.tear_started.is_some() {
            if now - self.tear_started.unwrap_or(now) >= ZIP_ANIMATION_SECONDS {
                self.tear_started = None;
                self.open_requested = true;
            } else {
                ui.ctx()
                    .request_repaint_after(Duration::from_millis(16));
            }
        }

        if let Some(started) = self.snap_started {
            if reduced_motion || (now - started) >= SNAP_BACK_SECONDS {
                self.snap_started = None;
                self.snap_from_progress = 0.0;
            } else {
                ui.ctx()
                    .request_repaint_after(Duration::from_millis(16));
            }
        }

        if self.tear_started.is_none() && !self.open_requested {
            let escape = ui.input(|input| input.key_pressed(Key::Escape));

            if escape && self.gesture.dragging {
                self.begin_snap_back(now, reduced_motion);
            } else if escape && self.snap_started.is_some() {
                self.cancel();
            } else if response.drag_started() {
                self.snap_started = None;
                self.snap_from_progress = 0.0;
                self.gesture.begin(now);
            }

            if self.gesture.dragging && response.dragged() {
                let dx = response.drag_delta().x;
                self.gesture.update(dx, zip_rect.width());
            }

            if self.gesture.dragging && response.drag_stopped() {
                let dx = self.gesture.last_dx;
                let elapsed_ms = ((now - self.gesture.start_time) * 1000.0).max(1.0);
                let decision =
                    decide_gesture(dx, elapsed_ms as f32, zip_rect.width(), true);

                match decision {
                    GestureDecision::Open { direction } => {
                        self.gesture.cancel();
                        self.snap_started = None;
                        self.snap_from_progress = 0.0;
                        self.begin_open(now, direction as f32, true, reduced_motion);
                    }
                    GestureDecision::Cancel => {
                        self.begin_snap_back(now, reduced_motion);
                    }
                }
            } else if self.gesture.dragging
                && !ui.input(|input| input.pointer.primary_down())
            {
                self.begin_snap_back(now, reduced_motion);
            }

            if !self.gesture.dragging && (response.clicked() || card_clicked) {
                self.snap_started = None;
                self.snap_from_progress = 0.0;
                self.begin_open(now, 1.0, false, reduced_motion);
            }

            let keyboard_open = response.has_focus()
                && ui.input(|input| {
                    input.key_pressed(Key::Enter) || input.key_pressed(Key::Space)
                });

            if keyboard_open {
                self.snap_started = None;
                self.snap_from_progress = 0.0;
                self.begin_open(now, 1.0, false, reduced_motion);
            }
        }

        let tearing = self.tear_started.is_some();
        let snapping = self.snap_started.is_some() && !self.gesture.dragging && !tearing;
        let progress = if let Some(started) = self.tear_started {
            ((now - started) / ZIP_ANIMATION_SECONDS).clamp(0.0, 1.0) as f32
        } else if self.gesture.dragging {
            self.gesture.progress
        } else if let Some(started) = self.snap_started {
            snap_back_progress(self.snap_from_progress, now - started, reduced_motion)
        } else {
            0.0
        };

        if self.gesture.dragging || tearing || snapping {
            let direction = if tearing {
                self.tear_direction
            } else if snapping {
                self.snap_direction
            } else {
                self.gesture.direction
            };

            paint_zip_feedback(
                ui,
                card_rect,
                zip_rect,
                style,
                progress,
                direction,
                tearing,
            );
        }

        let opened = std::mem::take(&mut self.open_requested);
        let from_gesture = if opened {
            std::mem::take(&mut self.opened_from_gesture)
        } else {
            false
        };

        ZipOutcome {
            opened,
            from_gesture,
            dragging: self.gesture.dragging,
            tearing,
            progress,
        }
    }

    pub fn cancel(&mut self) {
        self.gesture.cancel();
        self.tear_started = None;
        self.snap_started = None;
        self.snap_from_progress = 0.0;
    }

    fn begin_snap_back(&mut self, now: f64, reduced_motion: bool) {
        let from = self.gesture.progress;
        let dir = self.gesture.direction;
        self.gesture.cancel();
        if !reduced_motion && from > 0.001 {
            self.snap_started = Some(now);
            self.snap_from_progress = from;
            self.snap_direction = dir;
        } else {
            self.snap_started = None;
            self.snap_from_progress = 0.0;
        }
    }

    fn begin_open(
        &mut self,
        now: f64,
        direction: f32,
        from_gesture: bool,
        reduced_motion: bool,
    ) {
        if self.tear_started.is_some() || self.open_requested {
            return;
        }

        self.tear_direction = if direction < 0.0 { -1.0 } else { 1.0 };
        self.opened_from_gesture = from_gesture;

        if reduced_motion {
            self.open_requested = true;
        } else {
            self.tear_started = Some(now);
        }
    }
}

#[derive(Clone, Default)]
struct ZipGesture {
    dragging: bool,
    start_time: f64,
    last_dx: f32,
    progress: f32,
    direction: f32,
}

impl ZipGesture {
    fn begin(&mut self, now: f64) {
        self.dragging = true;
        self.start_time = now;
        self.last_dx = 0.0;
        self.progress = 0.0;
        self.direction = 1.0;
    }

    fn update(&mut self, dx: f32, strip_width: f32) {
        let next = (self.last_dx + dx).clamp(-150.0, 150.0);
        self.last_dx = next;
        self.progress = zip_progress(next, strip_width);
        self.direction = if next >= 0.0 { 1.0 } else { -1.0 };
    }

    fn cancel(&mut self) {
        self.dragging = false;
        self.last_dx = 0.0;
        self.progress = 0.0;
        self.direction = 1.0;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GestureDecision {
    Open { direction: i8 },
    Cancel,
}

pub fn snap_back_progress(from: f32, elapsed: f64, reduced_motion: bool) -> f32 {
    if reduced_motion || from <= 0.0 || elapsed >= SNAP_BACK_SECONDS {
        return 0.0;
    }
    let t = (elapsed.max(0.0) / SNAP_BACK_SECONDS) as f32;
    let eased = crate::view::ease_out(t);
    (from * (1.0 - eased)).max(0.0)
}

pub fn zip_progress(dx: f32, strip_width: f32) -> f32 {
    let threshold = (strip_width * 0.5 - 50.0).max(36.0);
    (dx.abs() / threshold).clamp(0.0, 1.0)
}

pub fn decide_gesture(
    dx: f32,
    elapsed_ms: f32,
    strip_width: f32,
    pointer_up: bool,
) -> GestureDecision {
    if !pointer_up {
        return GestureDecision::Cancel;
    }

    let progress = zip_progress(dx, strip_width);
    let velocity = dx.abs() / elapsed_ms.max(1.0);

    if dx.abs() < 4.0 || progress > 0.55 || velocity > 0.45 {
        GestureDecision::Open {
            direction: if dx >= 0.0 { 1 } else { -1 },
        }
    } else {
        GestureDecision::Cancel
    }
}

fn paint_zip_feedback(
    ui: &Ui,
    card_rect: Rect,
    zip_rect: Rect,
    style: ZipStyle,
    progress: f32,
    direction: f32,
    tearing: bool,
) {
    let clip = ui.clip_rect().intersect(card_rect);
    let painter = ui.painter().with_clip_rect(clip);

    if tearing {
        paint_peek_cards(&painter, card_rect, style, progress);
        paint_tear_line(&painter, card_rect, style, progress);
    } else {
        paint_zip_line(&painter, zip_rect, style, progress, direction);
    }
}

fn paint_zip_line(
    painter: &egui::Painter,
    zip_rect: Rect,
    style: ZipStyle,
    progress: f32,
    direction: f32,
) {
    let y = zip_rect.center().y;
    let left = zip_rect.left() + 8.0;
    let right = zip_rect.right() - 8.0;

    let track = Rect::from_min_max(
        Pos2::new(left - 2.0, y - 4.0),
        Pos2::new(right + 2.0, y + 4.0),
    );
    painter.rect_filled(track, CornerRadius::same(4), with_alpha(style.surface, 0.72));
    painter.rect_stroke(
        track,
        CornerRadius::same(4),
        Stroke::new(1.0, with_alpha(style.foil, 0.85)),
        StrokeKind::Inside,
    );

    painter.line_segment(
        [Pos2::new(left, y), Pos2::new(right, y)],
        Stroke::new(2.0, style.accent),
    );

    let pull_x = zip_rect.center().x
        + direction * (zip_rect.width() * 0.5 - 18.0).max(0.0) * progress;

    painter.circle_filled(Pos2::new(pull_x, y), 6.0, style.accent);
    painter.circle_stroke(
        Pos2::new(pull_x, y),
        7.5,
        Stroke::new(1.0, style.ink),
    );

    for index in 0..8 {
        let x = left + (right - left) * index as f32 / 7.0;
        painter.circle_filled(
            Pos2::new(x, y),
            1.5,
            style.ink.linear_multiply(0.7),
        );
    }
}

fn paint_tear_line(
    painter: &egui::Painter,
    card_rect: Rect,
    style: ZipStyle,
    progress: f32,
) {
    let y = card_rect.top() + 20.0;
    let start = card_rect.left();
    let end = card_rect.right();
    let segments = 14;
    let eased = crate::view::ease_out(progress);
    let body_top = Rect::from_min_max(Pos2::new(start, y), card_rect.max);
    let half_w = card_rect.width() * 0.5;
    let shift = half_w * 0.42 * eased;
    painter.rect_filled(body_top, CornerRadius::same(8), with_alpha(style.surface, 0.45 * (1.0 - eased)));
    let left_foil = Rect::from_min_max(
        Pos2::new(start - shift, y),
        Pos2::new(card_rect.center().x - shift * 0.35, card_rect.bottom()),
    );
    let right_foil = Rect::from_min_max(
        Pos2::new(card_rect.center().x + shift * 0.35, y),
        Pos2::new(end + shift, card_rect.bottom()),
    );
    let foil_col = with_alpha(style.foil, 0.55 * (1.0 - eased));
    painter.rect_filled(left_foil, CornerRadius::same(4), foil_col);
    painter.rect_filled(right_foil, CornerRadius::same(4), foil_col);

    for index in 0..segments {
        let x0 = start + (end - start) * index as f32 / segments as f32;
        let x1 = start + (end - start) * (index as f32 + 0.55) / segments as f32;
        let dy = if index % 2 == 0 { -1.5 } else { 1.5 };

        painter.line_segment(
            [Pos2::new(x0, y + dy), Pos2::new(x1, y - dy)],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 190)),
        );
    }

    painter.line_segment(
        [
            Pos2::new(start, y),
            Pos2::new(start + (end - start) * progress, y),
        ],
        Stroke::new(3.0, style.accent),
    );
}

fn paint_peek_cards(
    painter: &egui::Painter,
    card_rect: Rect,
    style: ZipStyle,
    progress: f32,
) {
    let opacity = ((progress - 0.12) / 0.18).clamp(0.0, 1.0);
    let translate_y = 22.0 - 34.0 * progress;
    let width = (card_rect.width() * 0.54).min(card_rect.height() * 0.72);
    let height = width * 1.25;

    let positions = [
        Pos2::new(
            card_rect.center().x - width * 0.5,
            card_rect.top() + translate_y,
        ),
        Pos2::new(
            card_rect.left() + card_rect.width() * 0.03,
            card_rect.top() + 14.0 + translate_y,
        ),
        Pos2::new(
            card_rect.right() - card_rect.width() * 0.03 - width,
            card_rect.top() + 14.0 + translate_y,
        ),
    ];

    for (index, position) in positions.into_iter().enumerate() {
        let rect = Rect::from_min_size(position, Vec2::new(width, height));
        let fill = with_alpha(style.cover_colors[index], opacity);
        let border = with_alpha(style.border, opacity);

        painter.rect_filled(rect, CornerRadius::same(8), fill);
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(2.0, border),
            StrokeKind::Inside,
        );

        let inset = rect.shrink(width * 0.12);
        painter.add(Shape::line(
            vec![
                Pos2::new(inset.left(), inset.bottom()),
                Pos2::new(inset.center().x, inset.top()),
                Pos2::new(inset.right(), inset.bottom()),
            ],
            Stroke::new(1.0, with_alpha(style.ink, opacity * 0.75)),
        ));
    }
}

fn with_alpha(color: Color32, opacity: f32) -> Color32 {
    let alpha = (color.a() as f32 * opacity.clamp(0.0, 1.0)) as u8;
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

#[cfg(test)]
mod tests {
    use super::{decide_gesture, zip_progress, GestureDecision};

    #[test]
    fn click_opens_without_horizontal_motion() {
        assert_eq!(
            decide_gesture(0.0, 120.0, 180.0, true),
            GestureDecision::Open { direction: 1 }
        );
    }

    #[test]
    fn threshold_opens_in_drag_direction() {
        assert_eq!(
            decide_gesture(-55.0, 300.0, 180.0, true),
            GestureDecision::Open { direction: -1 }
        );
    }

    #[test]
    fn fast_release_opens() {
        assert_eq!(
            decide_gesture(12.0, 20.0, 180.0, true),
            GestureDecision::Open { direction: 1 }
        );
    }

    #[test]
    fn slow_short_drag_cancels() {
        assert_eq!(
            decide_gesture(20.0, 200.0, 180.0, true),
            GestureDecision::Cancel
        );
    }

    #[test]
    fn pointer_cancel_cancels() {
        assert_eq!(
            decide_gesture(120.0, 20.0, 180.0, false),
            GestureDecision::Cancel
        );
    }

    #[test]
    fn progress_uses_minimum_threshold() {
        assert_eq!(zip_progress(18.0, 40.0), 0.5);
        assert_eq!(zip_progress(90.0, 200.0), 1.0);
    }

    #[test]
    fn snap_back_eases_over_220ms_and_respects_reduced_motion() {
        let start = super::snap_back_progress(0.5, 0.0, false);
        let mid = super::snap_back_progress(0.5, 0.110, false);
        let end = super::snap_back_progress(0.5, super::SNAP_BACK_SECONDS, false);
        let reduced = super::snap_back_progress(0.5, 0.050, true);
        assert!((start - 0.5).abs() < 1e-5);
        assert!(mid > 0.0 && mid < 0.25);
        assert_eq!(end, 0.0);
        assert_eq!(reduced, 0.0);
    }

    #[test]
    fn cancel_clears_active_snap_and_tear() {
        let mut pack = super::ZipPack::default();
        pack.begin_snap_back(0.0, false);
        pack.gesture.begin(0.0);
        pack.gesture.update(20.0, 180.0);
        pack.begin_snap_back(1.0, false);
        assert!(pack.snap_started.is_some());
        pack.cancel();
        assert!(pack.snap_started.is_none());
        assert!(pack.tear_started.is_none());
        assert_eq!(pack.snap_from_progress, 0.0);
    }
}
