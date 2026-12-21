use eframe::egui::{self, Color32, Context, Id, Pos2, Rect, Response, Stroke, Ui};

const STATE_ID: &str = "u7-card-drag-state";
const BOARD_RECT_ID: &str = "u7-board-drop-rect";
const BOARD_PASS_ID: &str = "u7-board-drop-pass";
const BOARD_IDS_ID: &str = "u7-board-dropped-game-ids";
const FEEDBACK_LAYER_ID: &str = "u7-card-drag-feedback";

#[derive(Clone, Debug, PartialEq)]
struct DragState {
    game_id: String,
    pointer: Pos2,
    valid_target: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DragUpdate {
    pub(crate) suppress_click: bool,
    pub(crate) dropped: bool,
}

fn state_id() -> Id {
    Id::unique(STATE_ID)
}

fn board_rect(context: &Context) -> Option<Rect> {
    context.data(|data| data.get_temp::<Rect>(Id::unique(BOARD_RECT_ID)))
}

/// Registra el tablero dibujado en esta pasada como destino para soltar.
pub(crate) fn set_board_rect(context: &Context, rect: Rect) {
    let pass = context.cumulative_pass_nr();
    context.data_mut(|data| {
        data.insert_temp(Id::unique(BOARD_RECT_ID), rect);
        data.insert_temp(Id::unique(BOARD_PASS_ID), pass);
    });
}

/// Cierra el fotograma: olvida un tablero que ya no se dibuja y cancela un
/// arrastre cuya tarjeta no estaba presente para recibir la suelta.
pub(crate) fn end_frame(context: &Context) {
    let pass = context.cumulative_pass_nr();
    context.data_mut(|data| {
        if data.get_temp::<u64>(Id::unique(BOARD_PASS_ID)) != Some(pass) {
            data.remove::<Rect>(Id::unique(BOARD_RECT_ID));
        }
    });
    if !context.input(|input| input.pointer.any_down()) {
        clear_drag(context);
    }
}

fn valid_drop(rect: Option<Rect>, pointer: Option<Pos2>) -> bool {
    rect.zip(pointer)
        .is_some_and(|(rect, pointer)| rect.contains(pointer))
}

fn insert_unique(ids: &mut Vec<String>, id: &str) {
    if !ids.iter().any(|existing| existing == id) {
        ids.push(id.to_owned());
    }
}

fn clear_drag(context: &Context) {
    context.data_mut(|data| {
        data.remove::<DragState>(state_id());
    });
}

pub(crate) fn begin_frame(context: &Context) {
    if context.input(|input| input.key_pressed(egui::Key::Escape)) {
        clear_drag(context);
        return;
    }

    let pointer = context.input(|input| input.pointer.interact_pos());
    let rect = board_rect(context);

    context.data_mut(|data| {
        if let Some(mut state) = data.get_temp::<DragState>(state_id()) {
            if let Some(pointer) = pointer {
                state.pointer = pointer;
                state.valid_target = valid_drop(rect, Some(pointer));
                data.insert_temp(state_id(), state);
            }
        }
    });
}

pub(crate) fn update(ui: &Ui, response: &Response, game_id: &str) -> DragUpdate {
    let context = ui.ctx();

    if context.input(|input| input.key_pressed(egui::Key::Escape)) {
        clear_drag(context);
        return DragUpdate {
            suppress_click: true,
            dropped: false,
        };
    }

    let pointer = response
        .interact_pointer_pos()
        .or_else(|| context.input(|input| input.pointer.interact_pos()));

    if response.drag_started() {
        let target = board_rect(context);
        if let Some(pointer) = pointer {
            context.data_mut(|data| {
                data.insert_temp(
                    state_id(),
                    DragState {
                        game_id: game_id.to_owned(),
                        pointer,
                        valid_target: valid_drop(target, Some(pointer)),
                    },
                );
            });
        }
        return DragUpdate {
            suppress_click: true,
            dropped: false,
        };
    }

    let active = context.data(|data| data.get_temp::<DragState>(state_id()));

    if let Some(mut state) = active {
        if state.game_id == game_id && response.dragged() {
            if let Some(pointer) = pointer {
                state.pointer = pointer;
                state.valid_target = valid_drop(board_rect(context), Some(pointer));
                context.data_mut(|data| data.insert_temp(state_id(), state));
            }
            return DragUpdate {
                suppress_click: true,
                dropped: false,
            };
        }

        if state.game_id == game_id && response.drag_stopped() {
            let valid = valid_drop(board_rect(context), pointer);
            if valid {
                context.data_mut(|data| {
                    let mut ids = data
                        .get_temp::<Vec<String>>(Id::unique(BOARD_IDS_ID))
                        .unwrap_or_default();
                    insert_unique(&mut ids, game_id);
                    data.insert_temp(Id::unique(BOARD_IDS_ID), ids);
                });
            }
            clear_drag(context);
            return DragUpdate {
                suppress_click: true,
                dropped: valid,
            };
        }
    }

    DragUpdate::default()
}

pub(crate) fn dragging_game(context: &Context, game_id: &str) -> bool {
    context
        .data(|data| data.get_temp::<DragState>(state_id()))
        .is_some_and(|state| state.game_id == game_id)
}

pub(crate) fn paint_feedback(ui: &Ui) {
    let Some(state) = ui.ctx().data(|data| data.get_temp::<DragState>(state_id())) else {
        return;
    };

    let Some(pointer) = ui.ctx().input(|input| input.pointer.interact_pos()).or(Some(state.pointer))
    else {
        return;
    };

    let painter = ui.ctx().layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        Id::unique(FEEDBACK_LAYER_ID),
    ));

    if let Some(rect) = board_rect(ui.ctx()) {
        let valid = rect.contains(pointer);
        painter.rect_filled(
            rect,
            10.,
            if valid {
                Color32::from_rgba_unmultiplied(255, 124, 65, 24)
            } else {
                Color32::from_rgba_unmultiplied(151, 166, 183, 14)
            },
        );
        painter.rect_stroke(
            rect,
            10.,
            Stroke::new(
                if valid { 2.5 } else { 1.5 },
                if valid {
                    Color32::from_rgb(255, 124, 65)
                } else {
                    Color32::from_rgb(151, 166, 183)
                },
            ),
            egui::StrokeKind::Inside,
        );
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            if valid {
                "Soltar para añadir"
            } else {
                "Destino no válido"
            },
            egui::FontId::proportional(12.),
            if valid {
                Color32::from_rgb(255, 124, 65)
            } else {
                Color32::from_rgb(151, 166, 183)
            },
        );
    }

    let ghost = Rect::from_center_size(pointer + egui::Vec2::new(12., 12.), egui::Vec2::new(112., 28.));
    painter.rect_filled(ghost, 6., Color32::from_black_alpha(190));
    painter.rect_stroke(
        ghost,
        6.,
        Stroke::new(
            if state.valid_target { 1.5 } else { 1. },
            if state.valid_target {
                Color32::from_rgb(255, 124, 65)
            } else {
                Color32::from_rgb(84, 104, 125)
            },
        ),
        egui::StrokeKind::Inside,
    );
    painter.text(
        ghost.center(),
        egui::Align2::CENTER_CENTER,
        &state.game_id,
        egui::FontId::proportional(11.),
        Color32::from_rgb(233, 237, 242),
    );
    ui.ctx().request_repaint();
}

pub(crate) fn board_game_ids(context: &Context) -> Vec<String> {
    context
        .data(|data| data.get_temp::<Vec<String>>(Id::unique(BOARD_IDS_ID)))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destination_requires_a_board_and_pointer_inside_it() {
        let rect = Rect::from_min_max(Pos2::new(10., 10.), Pos2::new(100., 100.));
        assert!(!valid_drop(None, Some(Pos2::new(50., 50.))));
        assert!(!valid_drop(Some(rect), None));
        assert!(valid_drop(Some(rect), Some(Pos2::new(50., 50.))));
        assert!(!valid_drop(Some(rect), Some(Pos2::new(120., 50.))));
    }

    #[test]
    fn board_ids_are_unique_and_memory_only() {
        let mut ids = Vec::new();
        insert_unique(&mut ids, "split-horizon");
        insert_unique(&mut ids, "split-horizon");
        insert_unique(&mut ids, "valheim");
        assert_eq!(ids, ["split-horizon", "valheim"]);
    }

    #[test]
    fn canceled_or_outside_drop_does_not_add_an_id() {
        let rect = Rect::from_min_max(Pos2::new(0., 0.), Pos2::new(40., 40.));
        let mut ids = Vec::new();

        if valid_drop(Some(rect), Some(Pos2::new(80., 80.))) {
            insert_unique(&mut ids, "valheim");
        }
        assert!(ids.is_empty());
    }

    #[test]
    fn closed_compact_board_is_no_longer_a_drop_target() {
        let mut d = crate::ui_driver::Driver::new(375., 812.);
        d.click("Sesión");
        let board = board_rect(&d.ctx).expect("tablero visible");
        d.click("×");
        let card = d.find("Valheim").expect("tarjeta visible");
        d.press(card);
        d.move_to(card + egui::vec2(20., 20.));
        assert!(dragging_game(&d.ctx, "valheim"));
        d.move_to(board.center());
        d.release(board.center());
        assert!(board_game_ids(&d.ctx).is_empty());
        assert_eq!(board_rect(&d.ctx), None);
    }

    #[test]
    fn drag_is_cancelled_when_its_card_misses_the_release() {
        let mut d = crate::ui_driver::Driver::new(1280., 800.);
        d.click("Tablero");
        let card = d.find("Valheim").expect("tarjeta visible");
        d.press(card);
        d.move_to(card + egui::vec2(20., 20.));
        assert!(dragging_game(&d.ctx, "valheim"));
        d.size = egui::vec2(375., 812.);
        d.frame(vec![]);
        assert!(dragging_game(&d.ctx, "valheim"), "sigue pulsado");
        d.release(card);
        assert!(!dragging_game(&d.ctx, "valheim"));
    }
}
