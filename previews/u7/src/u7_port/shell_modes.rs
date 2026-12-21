//! Modos modal (Sorpresa con dado animado + Votación por turnos) y paleta rápida Ctrl+K.
use super::shell_seats::{AVATAR_COLORS, MAX_SEATS, MIN_SEATS, begin_modal_frame, clear_modal_anim};
use crate::{
    atmosphere::{Ambient, Palette, Theme},
    cards, icons,
    model::{Section, State},
    view,
};
use eframe::egui::{
    self, Align, Align2, Button, Color32, CornerRadius, FontId, Frame, Id, Key, Layout, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ModesTab {
    #[default]
    Surprise,
    Vote,
}

#[derive(Clone, Debug)]
pub struct ModesState {
    pub tab: ModesTab,
    pub player_count: u8,
    pub die_face: u8,
    pub rolling: bool,
    pub roll_start: f64,
    pub roll_duration: f64,
    pub target_face: u8,
    pub target_game: Option<usize>,
    pub revealed_game: Option<usize>,
    pub rng_state: u64,
    pub vote_results: bool,
    pub voter_index: usize,
    pub votes: Vec<usize>,
    pub runoff_games: Option<Vec<usize>>,
    pub tie_winner: Option<usize>,
    /// Jugadores y juegos candidatos con los que se calcularon los resultados.
    pub pool_key: Option<(u8, Vec<usize>)>,
}

impl Default for ModesState {
    fn default() -> Self {
        Self {
            tab: ModesTab::Surprise,
            player_count: 2,
            die_face: 5,
            rolling: false,
            roll_start: 0.0,
            roll_duration: 0.85,
            target_face: 5,
            target_game: None,
            revealed_game: None,
            rng_state: 0x5EED_CAFE_u64,
            vote_results: false,
            voter_index: 0,
            votes: Vec::new(),
            runoff_games: None,
            tie_winner: None,
            pool_key: None,
        }
    }
}

impl ModesState {
    fn next_rand(&mut self) -> u64 {
        // Simple deterministic xorshift64 so offline demo & tests need no rand crate.
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }

    pub fn compatible_games(&self, s: &State) -> Vec<usize> {
        let count = self.player_count.clamp(MIN_SEATS, MAX_SEATS);
        s.games
            .iter()
            .enumerate()
            .filter_map(|(idx, g)| {
                (g.installed_in(s.collection) && g.max_players >= count).then_some(idx)
            })
            .collect()
    }

    /// Prepara el modal para los puestos actuales de la sesión.
    pub fn open_for_seats(&mut self, s: &State, now: f64, reduced_motion: bool) {
        self.player_count = s.seats.clamp(MIN_SEATS, MAX_SEATS);
        self.sync_pool(s, now, reduced_motion);
    }

    pub fn set_player_count(&mut self, count: u8, s: &State, now: f64, reduced_motion: bool) {
        self.player_count = count.clamp(MIN_SEATS, MAX_SEATS);
        self.pool_key = None;
        self.sync_pool(s, now, reduced_motion);
    }

    /// Descarta votos y sorteos si cambian los jugadores o los juegos candidatos.
    pub fn sync_pool(&mut self, s: &State, now: f64, reduced_motion: bool) {
        let key = (self.player_count, self.compatible_games(s));
        if self.pool_key.as_ref() == Some(&key) {
            return;
        }
        self.pool_key = Some(key);
        self.reset_vote();
        if self.tab == ModesTab::Vote && self.player_count < 2 {
            self.tab = ModesTab::Surprise;
        }
        if self.tab == ModesTab::Surprise {
            self.start_roll(s, now, reduced_motion);
        } else {
            self.rolling = false;
            self.target_game = None;
            self.revealed_game = None;
        }
    }

    pub fn start_roll(&mut self, s: &State, now: f64, reduced_motion: bool) {
        let pool = self.compatible_games(s);
        if pool.is_empty() {
            self.rolling = false;
            self.revealed_game = None;
            return;
        }
        let next_face = ((self.next_rand() % 6) as u8) + 1;
        let face = if next_face == self.die_face {
            (next_face % 6) + 1
        } else {
            next_face
        };
        let filtered: Vec<usize> = if pool.len() > 1 {
            pool.iter()
                .copied()
                .filter(|g| Some(*g) != self.revealed_game)
                .collect()
        } else {
            pool.clone()
        };
        let pick_idx = (self.next_rand() as usize) % filtered.len();
        let picked = filtered[pick_idx];

        self.target_face = face;
        self.target_game = Some(picked);
        if reduced_motion {
            self.rolling = false;
            self.die_face = face;
            self.revealed_game = Some(picked);
        } else {
            self.rolling = true;
            self.roll_start = now;
            self.roll_duration = 0.85;
        }
    }

    pub fn tick_roll(&mut self, now: f64) -> bool {
        if !self.rolling {
            return false;
        }
        let elapsed = (now - self.roll_start).max(0.0);
        if elapsed >= self.roll_duration {
            self.rolling = false;
            self.die_face = self.target_face;
            self.revealed_game = self.target_game;
            return false;
        }
        true
    }

    pub fn reset_vote(&mut self) {
        self.vote_results = false;
        self.voter_index = 0;
        self.votes.clear();
        self.runoff_games = None;
        self.tie_winner = None;
    }

    pub fn cast_vote(&mut self, game_idx: usize) {
        let total = usize::from(self.player_count.clamp(2, MAX_SEATS));
        self.votes.push(game_idx);
        self.voter_index += 1;
        if self.voter_index >= total {
            self.vote_results = true;
        }
    }

    pub fn undo_vote(&mut self) {
        if self.voter_index > 0 {
            self.voter_index -= 1;
            self.votes.pop();
            self.vote_results = false;
            self.tie_winner = None;
        }
    }

    pub fn tally(&self) -> Vec<(usize, usize, Vec<usize>)> {
        let mut counts: Vec<(usize, usize, Vec<usize>)> = Vec::new();
        for (voter, &game_idx) in self.votes.iter().enumerate() {
            if let Some(entry) = counts.iter_mut().find(|e| e.0 == game_idx) {
                entry.1 += 1;
                entry.2.push(voter + 1);
            } else {
                counts.push((game_idx, 1, vec![voter + 1]));
            }
        }
        counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        counts
    }
}

fn die_pip_offsets(face: u8) -> &'static [(f32, f32)] {
    match face {
        1 => &[(0.0, 0.0)],
        2 => &[(-0.52, -0.52), (0.52, 0.52)],
        3 => &[(-0.52, -0.52), (0.0, 0.0), (0.52, 0.52)],
        4 => &[
            (-0.52, -0.52),
            (0.52, -0.52),
            (-0.52, 0.52),
            (0.52, 0.52),
        ],
        5 => &[
            (-0.52, -0.52),
            (0.52, -0.52),
            (0.0, 0.0),
            (-0.52, 0.52),
            (0.52, 0.52),
        ],
        _ => &[
            (-0.52, -0.55),
            (0.52, -0.55),
            (-0.52, 0.0),
            (0.52, 0.0),
            (-0.52, 0.55),
            (0.52, 0.55),
        ],
    }
}

fn paint_die(ui: &Ui, center: Pos2, size: f32, face: u8, progress: f32, rolling: bool, pal: &Palette) {
    let painter = ui.painter();
    let bounce = if rolling {
        let p = progress.clamp(0.0, 1.0);
        // Damped bounce envelope.
        let envelope = (1.0 - p).powi(2);
        (p * std::f32::consts::PI * 3.5).sin().abs() * 34.0 * envelope
    } else {
        0.0
    };
    let shadow_scale = 1.0 - (bounce / 90.0).clamp(0.0, 0.5);
    painter.circle_filled(
        center + vec2(0.0, size * 0.56),
        size * 0.36 * shadow_scale,
        Color32::from_rgba_unmultiplied(0, 0, 0, (110.0 * shadow_scale) as u8),
    );

    let die_center = center - vec2(0.0, bounce);
    let angle = if rolling {
        (1.0 - view::ease_out(progress)) * std::f32::consts::TAU * 1.5
    } else {
        0.0
    };
    let half = size * 0.5;
    let rot = |x: f32, y: f32| {
        let (s, c) = angle.sin_cos();
        die_center + vec2(x * c - y * s, x * s + y * c)
    };
    let corners = vec![
        rot(-half, -half),
        rot(half, -half),
        rot(half, half),
        rot(-half, half),
    ];
    let ivory = Color32::from_rgb(245, 239, 224);
    let rim = Color32::from_rgb(196, 184, 158);
    painter.add(egui::Shape::convex_polygon(
        corners,
        ivory,
        Stroke::new(2.0, rim),
    ));

    let pip_spread = half * 0.78;
    let pip_r = (size * if face == 1 { 0.115 } else { 0.088 }).max(3.0);
    let pip_color = if face == 1 {
        pal.accent
    } else {
        Color32::from_rgb(29, 34, 42)
    };
    for &(px, py) in die_pip_offsets(face) {
        painter.circle_filled(rot(px * pip_spread, py * pip_spread), pip_r, pip_color);
    }
}

/// Renders the Modos modal (`¿Qué jugamos?`) with Surprise dice and turn-based Vote.
/// Returns `Some(picked_game_idx)` when the user confirms a game.
pub fn draw_modes_modal(
    ctx: &egui::Context,
    s: &mut State,
    modes: &mut ModesState,
    pal: &Palette,
) -> (bool, Option<usize>) {
    let (clicked_backdrop, _progress, card_rect) =
        begin_modal_frame(ctx, "modes", pal, vec2(740.0, 560.0));
    let mut open = !clicked_backdrop;
    let mut picked: Option<usize> = None;
    let now = ctx.input(|i| i.time);
    let reduced = view::reduced_motion(ctx);

    modes.sync_pool(s, now, reduced);
    if modes.tick_roll(now) {
        ctx.request_repaint_after(Duration::from_millis(16));
    }

    egui::Area::new(Id::unique("u7-modes-area"))
        .order(egui::Order::Foreground)
        .fixed_pos(card_rect.min)
        .show(ctx, |ui| {
            ui.set_width(card_rect.width());
            Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.2, pal.border))
                .corner_radius(12)
                .inner_margin(18)
                .show(ui, |ui| {
                    let inner_w = (card_rect.width() - 36.0).max(200.0);
                    ui.set_width(inner_w);

                    // Header
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                        icons::paint(ui, "modes", r, pal.accent_text);
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("¿Qué jugamos?")
                                    .size(19.0)
                                    .strong()
                                    .color(pal.ink),
                            );
                            ui.label(
                                RichText::new("Elige cuántos juegan y usa Sorpresa o Votación por turnos.")
                                    .size(12.0)
                                    .color(pal.ink_muted),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(Button::new(RichText::new("×").color(pal.ink)).fill(pal.surface_2))
                                .on_hover_text("Cerrar selector de modo")
                                .clicked()
                            {
                                open = false;
                            }
                        });
                    });
                    ui.separator();

                    // Controls strip: players 1..8 + tabs
                    let compat = modes.compatible_games(s);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Jugadores:").size(12.0).color(pal.ink_muted));
                        for n in MIN_SEATS..=MAX_SEATS {
                            let active = modes.player_count == n;
                            let seat_col = AVATAR_COLORS[usize::from(n - 1) % AVATAR_COLORS.len()];
                            if ui
                                .add_sized(
                                    vec2(28.0, 26.0),
                                    Button::new(
                                        RichText::new(n.to_string()).strong().color(if active {
                                            pal.ink
                                        } else {
                                            pal.ink_muted
                                        }),
                                    )
                                    .fill(if active {
                                        seat_col.gamma_multiply(0.35)
                                    } else {
                                        pal.surface_2
                                    })
                                    .stroke(Stroke::new(
                                        1.0,
                                        if active { seat_col } else { pal.border },
                                    )),
                                )
                                .clicked()
                            {
                                modes.set_player_count(n, s, now, reduced);
                            }
                        }
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!("{} compatibles", compat.len()))
                                .size(12.0)
                                .color(if compat.is_empty() {
                                    pal.danger
                                } else {
                                    pal.ok
                                }),
                        );
                    });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let surprise_on = modes.tab == ModesTab::Surprise;
                        if ui
                            .add(
                                Button::new(RichText::new("Sorpresa (dado)").strong().color(
                                    if surprise_on {
                                        pal.accent_ink
                                    } else {
                                        pal.ink
                                    },
                                ))
                                .fill(if surprise_on {
                                    pal.accent
                                } else {
                                    pal.surface_2
                                }),
                            )
                            .clicked()
                        {
                            modes.tab = ModesTab::Surprise;
                            if modes.revealed_game.is_none() {
                                modes.start_roll(s, now, reduced);
                            }
                        }
                        let vote_on = modes.tab == ModesTab::Vote;
                        if ui
                            .add_enabled(
                                modes.player_count >= 2,
                                Button::new(RichText::new("Votación por turnos").strong().color(
                                    if vote_on {
                                        pal.accent_ink
                                    } else {
                                        pal.ink
                                    },
                                ))
                                .fill(if vote_on { pal.accent } else { pal.surface_2 }),
                            )
                            .on_hover_text("Requiere al menos 2 jugadores")
                            .clicked()
                        {
                            modes.tab = ModesTab::Vote;
                            modes.reset_vote();
                        }
                    });
                    ui.separator();

                    if compat.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.add_space(24.0);
                            ui.label(
                                RichText::new(format!(
                                    "No hay juegos instalados para {} jugadores.",
                                    modes.player_count
                                ))
                                .size(15.0)
                                .strong()
                                .color(pal.ink),
                            );
                            ui.add_space(8.0);
                            if modes.player_count > 1
                                && ui
                                    .button(format!(
                                        "Probar con {} jugadores",
                                        modes.player_count - 1
                                    ))
                                    .clicked()
                            {
                                modes.set_player_count(
                                    modes.player_count - 1,
                                    s,
                                    now,
                                    reduced,
                                );
                            }
                        });
                        return;
                    }

                    match modes.tab {
                        ModesTab::Surprise => {
                            let progress = if modes.rolling {
                                ((now - modes.roll_start) / modes.roll_duration).clamp(0.0, 1.0)
                                    as f32
                            } else {
                                1.0
                            };
                            let shown_face = if modes.rolling {
                                ((progress * 11.0).floor() as u8 % 6) + 1
                            } else {
                                modes.die_face
                            };
                            ui.horizontal_top(|ui| {
                                // Left: Die tabletop mat
                                let mat_w = (inner_w * 0.44).clamp(160.0, 290.0);
                                Frame::new()
                                    .fill(pal.mat_bg)
                                    .stroke(Stroke::new(1.0, pal.border))
                                    .corner_radius(10)
                                    .inner_margin(16)
                                    .show(ui, |ui| {
                                        ui.set_min_size(vec2(mat_w - 32.0, 250.0));
                                        ui.vertical_centered(|ui| {
                                            ui.label(
                                                RichText::new("Mesa de sorteo")
                                                    .size(12.0)
                                                    .color(pal.ink_muted),
                                            );
                                            let (die_rect, die_hit) = ui.allocate_exact_size(
                                                vec2(150.0, 160.0),
                                                Sense::click(),
                                            );
                                            paint_die(
                                                ui,
                                                die_rect.center() + vec2(0.0, 6.0),
                                                76.0,
                                                shown_face,
                                                progress,
                                                modes.rolling,
                                                pal,
                                            );
                                            if die_hit
                                                .on_hover_text("Pulsa el dado para lanzar")
                                                .clicked()
                                            {
                                                modes.start_roll(s, now, reduced);
                                            }
                                            ui.label(
                                                RichText::new(if modes.rolling {
                                                    "Lanzando el dado…"
                                                } else {
                                                    "Cara lista · pulsa para volver a tirar"
                                                })
                                                .size(11.5)
                                                .color(pal.ink_muted),
                                            );
                                        });
                                    });

                                ui.add_space(10.0);
                                // Right: Revealed game card
                                ui.vertical(|ui| {
                                    let chosen = if modes.rolling {
                                        None
                                    } else {
                                        modes.revealed_game.and_then(|i| s.games.get(i).map(|g| (i, g)))
                                    };
                                    if let Some((idx, game)) = chosen {
                                        ui.horizontal(|ui| {
                                            let (cr, _) = ui.allocate_exact_size(
                                                vec2(110.0, 146.0),
                                                Sense::hover(),
                                            );
                                            cards::cover(ui, cr, game);
                                            ui.vertical(|ui| {
                                                ui.label(
                                                    RichText::new(game.deck)
                                                        .size(11.0)
                                                        .color(pal.accent_text),
                                                );
                                                ui.label(
                                                    RichText::new(game.title)
                                                        .size(20.0)
                                                        .strong()
                                                        .color(pal.ink),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} · {} h",
                                                        game.max_players_label(),
                                                        game.hours
                                                    ))
                                                    .size(12.0)
                                                    .color(pal.ink_muted),
                                                );
                                                ui.add_space(6.0);
                                                ui.label(
                                                    RichText::new(format!(
                                                        "Compatible con {} jugadores.",
                                                        modes.player_count
                                                    ))
                                                    .size(12.0)
                                                    .color(pal.ok),
                                                );
                                            });
                                        });
                                        ui.add_space(14.0);
                                        ui.horizontal(|ui| {
                                            if ui.button("Volver a lanzar").clicked() {
                                                modes.start_roll(s, now, reduced);
                                            }
                                            if ui
                                                .add(
                                                    Button::new(
                                                        RichText::new("Elegir juego")
                                                            .strong()
                                                            .color(pal.accent_ink),
                                                    )
                                                    .fill(pal.accent),
                                                )
                                                .clicked()
                                            {
                                                picked = Some(idx);
                                                open = false;
                                            }
                                        });
                                    } else {
                                        ui.add_space(28.0);
                                        ui.label(
                                            RichText::new("Girando el dado…")
                                                .size(18.0)
                                                .strong()
                                                .color(pal.ink),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "Eligiendo al azar entre {} opciones compatibles.",
                                                compat.len()
                                            ))
                                            .size(12.0)
                                            .color(pal.ink_muted),
                                        );
                                        ui.add_space(10.0);
                                        if ui.button("Lanzar ahora").clicked() {
                                            modes.start_roll(s, now, reduced);
                                        }
                                    }
                                });
                            });
                        }
                        ModesTab::Vote => {
                            if modes.vote_results {
                                let tally = modes.tally();
                                let max_votes = tally.first().map(|e| e.1).unwrap_or(0);
                                let leaders: Vec<usize> = tally
                                    .iter()
                                    .filter(|e| e.1 == max_votes)
                                    .map(|e| e.0)
                                    .collect();
                                let is_tie = leaders.len() > 1;
                                let winner = if !is_tie {
                                    leaders.first().copied()
                                } else {
                                    modes.tie_winner
                                };

                                ui.label(
                                    RichText::new(if let Some(w) = winner {
                                        format!("Ganador: {}", s.games[w].title)
                                    } else {
                                        format!("Empate entre {} juegos", leaders.len())
                                    })
                                    .size(17.0)
                                    .strong()
                                    .color(if winner.is_some() { pal.ok } else { pal.warn }),
                                );
                                ui.add_space(6.0);

                                egui::ScrollArea::vertical()
                                    .id_salt("u7-vote-results")
                                    .max_height((card_rect.height() - 280.0).max(110.0))
                                    .show(ui, |ui| {
                                        for (game_idx, count, voters) in &tally {
                                            let frac = if modes.player_count > 0 {
                                                *count as f32 / modes.player_count as f32
                                            } else {
                                                0.0
                                            };
                                            let is_lead = leaders.contains(game_idx);
                                            Frame::new()
                                                .fill(pal.mat_bg)
                                                .stroke(Stroke::new(
                                                    1.0,
                                                    if is_lead { pal.accent } else { pal.border },
                                                ))
                                                .corner_radius(8)
                                                .inner_margin(8)
                                                .show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new(s.games[*game_idx].title)
                                                                .strong()
                                                                .color(pal.ink),
                                                        );
                                                        ui.with_layout(
                                                            Layout::right_to_left(Align::Center),
                                                            |ui| {
                                                                let vlist = voters
                                                                    .iter()
                                                                    .map(|v| format!("P{v}"))
                                                                    .collect::<Vec<_>>()
                                                                    .join(", ");
                                                                ui.label(
                                                                    RichText::new(format!(
                                                                        "{count} voto(s) · {vlist}"
                                                                    ))
                                                                    .size(11.5)
                                                                    .color(pal.ink_muted),
                                                                );
                                                            },
                                                        );
                                                    });
                                                    let (bar, _) = ui.allocate_exact_size(
                                                        vec2(ui.available_width(), 6.0),
                                                        Sense::hover(),
                                                    );
                                                    ui.painter().rect_filled(
                                                        bar,
                                                        CornerRadius::same(3),
                                                        pal.surface_2,
                                                    );
                                                    let filled = Rect::from_min_size(
                                                        bar.min,
                                                        vec2(bar.width() * frac, bar.height()),
                                                    );
                                                    ui.painter().rect_filled(
                                                        filled,
                                                        CornerRadius::same(3),
                                                        if is_lead { pal.accent } else { pal.accent_2 },
                                                    );
                                                });
                                            ui.add_space(4.0);
                                        }
                                    });

                                ui.add_space(8.0);
                                ui.horizontal_wrapped(|ui| {
                                    if let Some(w) = winner {
                                        if ui
                                            .add(
                                                Button::new(
                                                    RichText::new("Elegir ganador")
                                                        .strong()
                                                        .color(pal.accent_ink),
                                                )
                                                .fill(pal.accent),
                                            )
                                            .clicked()
                                        {
                                            picked = Some(w);
                                            open = false;
                                        }
                                    } else {
                                        if ui.button("Segunda vuelta").clicked() {
                                            modes.runoff_games = Some(leaders.clone());
                                            modes.vote_results = false;
                                            modes.voter_index = 0;
                                            modes.votes.clear();
                                            modes.tie_winner = None;
                                        }
                                        if ui
                                            .add(
                                                Button::new(
                                                    RichText::new("Desempate con dado")
                                                        .strong()
                                                        .color(pal.accent_ink),
                                                )
                                                .fill(pal.accent),
                                            )
                                            .clicked()
                                        {
                                            let pick_i =
                                                (modes.next_rand() as usize) % leaders.len();
                                            modes.tie_winner = Some(leaders[pick_i]);
                                        }
                                    }
                                    if ui.button("Nueva votación").clicked() {
                                        modes.reset_vote();
                                    }
                                });
                            } else {
                                let total = usize::from(modes.player_count.clamp(2, MAX_SEATS));
                                let seat_num = modes.voter_index + 1;
                                let seat_color =
                                    AVATAR_COLORS[(seat_num - 1) % AVATAR_COLORS.len()];
                                ui.horizontal(|ui| {
                                    Frame::new()
                                        .fill(seat_color.gamma_multiply(0.28))
                                        .stroke(Stroke::new(1.2, seat_color))
                                        .corner_radius(6)
                                        .inner_margin([8_i8, 4_i8])
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(format!("P{seat_num}"))
                                                    .strong()
                                                    .color(seat_color),
                                            );
                                        });
                                    let prefix = if modes.runoff_games.is_some() {
                                        "Segunda vuelta · "
                                    } else {
                                        ""
                                    };
                                    ui.label(
                                        RichText::new(format!(
                                            "{prefix}Turno de P{seat_num} ({seat_num} de {total})"
                                        ))
                                        .size(15.0)
                                        .strong()
                                        .color(pal.ink),
                                    );
                                    if modes.voter_index > 0 {
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if ui.button("Deshacer").clicked() {
                                                    modes.undo_vote();
                                                }
                                            },
                                        );
                                    }
                                });
                                ui.add_space(6.0);

                                let candidates = modes
                                    .runoff_games
                                    .as_deref()
                                    .map(|r| r.to_vec())
                                    .unwrap_or_else(|| compat.clone());

                                egui::ScrollArea::vertical()
                                    .id_salt("u7-vote-grid")
                                    .max_height((card_rect.height() - 250.0).max(120.0))
                                    .show(ui, |ui| {
                                        let cols = if inner_w < 460.0 { 2 } else { 4 };
                                        let gap = 8.0;
                                        let card_w = ((inner_w - gap * (cols - 1) as f32)
                                            / cols as f32)
                                            .max(96.0);
                                        for chunk in candidates.chunks(cols) {
                                            ui.horizontal(|ui| {
                                                for &game_idx in chunk {
                                                    let game = &s.games[game_idx];
                                                    let (rect, resp) = ui.allocate_exact_size(
                                                        vec2(card_w, 126.0),
                                                        Sense::click(),
                                                    );
                                                    ui.painter().rect_filled(
                                                        rect,
                                                        CornerRadius::same(8),
                                                        if resp.hovered() {
                                                            pal.surface_2
                                                        } else {
                                                            pal.mat_bg
                                                        },
                                                    );
                                                    ui.painter().rect_stroke(
                                                        rect,
                                                        CornerRadius::same(8),
                                                        Stroke::new(
                                                            1.0,
                                                            if resp.hovered() {
                                                                seat_color
                                                            } else {
                                                                pal.border
                                                            },
                                                        ),
                                                        StrokeKind::Inside,
                                                    );
                                                    let cov = Rect::from_min_size(
                                                        rect.min + vec2(6.0, 6.0),
                                                        vec2(rect.width() - 12.0, 82.0),
                                                    );
                                                    cards::cover(ui, cov, game);
                                                    ui.painter().text(
                                                        pos2(rect.center().x, rect.bottom() - 20.0),
                                                        Align2::CENTER_CENTER,
                                                        game.title,
                                                        FontId::proportional(11.0),
                                                        pal.ink,
                                                    );
                                                    if resp
                                                        .on_hover_text(format!(
                                                            "Votar por {}",
                                                            game.title
                                                        ))
                                                        .clicked()
                                                    {
                                                        modes.cast_vote(game_idx);
                                                    }
                                                }
                                            });
                                            ui.add_space(6.0);
                                        }
                                    });
                            }
                        }
                    }
                });
        });

    if !open {
        clear_modal_anim(ctx, "modes");
    }
    (open, picked)
}

#[derive(Clone, Debug, Default)]
pub struct PaletteState {
    pub query: String,
    pub selected: usize,
    pub focus_input: bool,
}

#[derive(Clone, Debug)]
pub enum PaletteAction {
    SelectGame(usize),
    Navigate(Section),
    OpenModes,
    OpenSettings,
    OpenSplit,
    OpenProfiles,
    OpenDiff,
    ToggleSofa,
    SetAmbient(Ambient),
    SetTheme(Theme),
}

struct PaletteEntry {
    label: String,
    meta: String,
    action: PaletteAction,
}

fn build_palette_entries(s: &State, query: &str) -> Vec<PaletteEntry> {
    let q = query.trim().to_lowercase();
    let mut entries = Vec::new();

    for (idx, g) in s.games.iter().enumerate() {
        entries.push(PaletteEntry {
            label: g.title.to_owned(),
            meta: format!("Juego · {} · {}", g.deck, g.max_players_label()),
            action: PaletteAction::SelectGame(idx),
        });
    }

    for (label, section) in [
        ("Ir a Biblioteca", Section::Library),
        ("Ir a Colecciones", Section::Collections),
        ("Ir a Sesión local", Section::Couch),
        ("Ir a Dispositivos", Section::Devices),
        ("Ir a Handlers", Section::Handlers),
        ("Ir a Mods", Section::Mods),
        ("Ir a Amigos", Section::Friends),
        ("Ir a Tessel Doctor", Section::Doctor),
    ] {
        entries.push(PaletteEntry {
            label: label.to_owned(),
            meta: "Sección".to_owned(),
            action: PaletteAction::Navigate(section),
        });
    }

    entries.push(PaletteEntry {
        label: "Abrir Modos (Sorpresa / Votación)".to_owned(),
        meta: "Acción".to_owned(),
        action: PaletteAction::OpenModes,
    });
    entries.push(PaletteEntry {
        label: "Vista dividida 16:9".to_owned(),
        meta: "Acción".to_owned(),
        action: PaletteAction::OpenSplit,
    });
    entries.push(PaletteEntry {
        label: "Perfiles de sesión".to_owned(),
        meta: "Acción".to_owned(),
        action: PaletteAction::OpenProfiles,
    });
    entries.push(PaletteEntry {
        label: "¿Qué cambió?".to_owned(),
        meta: "Acción".to_owned(),
        action: PaletteAction::OpenDiff,
    });
    entries.push(PaletteEntry {
        label: "Alternar Modo Sofá".to_owned(),
        meta: "Acción".to_owned(),
        action: PaletteAction::ToggleSofa,
    });
    entries.push(PaletteEntry {
        label: "Abrir Ajustes".to_owned(),
        meta: "Acción".to_owned(),
        action: PaletteAction::OpenSettings,
    });
    entries.push(PaletteEntry {
        label: "Tema Oscuro".to_owned(),
        meta: "Apariencia".to_owned(),
        action: PaletteAction::SetTheme(Theme::Dark),
    });
    entries.push(PaletteEntry {
        label: "Tema Claro".to_owned(),
        meta: "Apariencia".to_owned(),
        action: PaletteAction::SetTheme(Theme::Light),
    });
    for amb in Ambient::ALL {
        entries.push(PaletteEntry {
            label: format!("Ambiente {}", amb.label()),
            meta: "Apariencia".to_owned(),
            action: PaletteAction::SetAmbient(amb),
        });
    }

    if q.is_empty() {
        entries.truncate(12);
        return entries;
    }
    entries
        .into_iter()
        .filter(|e| {
            e.label.to_lowercase().contains(&q) || e.meta.to_lowercase().contains(&q)
        })
        .take(12)
        .collect()
}

/// Renders the Ctrl+K command palette. Returns `(keep_open, Option<PaletteAction>)`.
pub fn draw_command_palette(
    ctx: &egui::Context,
    s: &State,
    palette: &mut PaletteState,
    pal: &Palette,
) -> (bool, Option<PaletteAction>) {
    let (clicked_backdrop, _progress, card_rect) =
        begin_modal_frame(ctx, "palette", pal, vec2(560.0, 420.0));
    let mut open = !clicked_backdrop;
    let mut triggered: Option<PaletteAction> = None;

    let entries = build_palette_entries(s, &palette.query);
    if palette.selected >= entries.len() {
        palette.selected = 0;
    }

    if !entries.is_empty() {
        let (down, up, enter) = ctx.input(|i| {
            (
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::Enter),
            )
        });
        if down {
            palette.selected = (palette.selected + 1) % entries.len();
        } else if up {
            palette.selected = (palette.selected + entries.len() - 1) % entries.len();
        } else if enter {
            triggered = Some(entries[palette.selected].action.clone());
            open = false;
        }
    }

    egui::Area::new(Id::unique("u7-palette-area"))
        .order(egui::Order::Foreground)
        .fixed_pos(card_rect.min)
        .show(ctx, |ui| {
            ui.set_width(card_rect.width());
            Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.2, pal.border))
                .corner_radius(12)
                .inner_margin(14)
                .show(ui, |ui| {
                    let inner_w = (card_rect.width() - 28.0).max(180.0);
                    ui.set_width(inner_w);
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                        icons::paint(ui, "search", r, pal.ink_muted);
                        let resp = ui.add_sized(
                            vec2((inner_w - 72.0).max(100.0), 32.0),
                            egui::TextEdit::singleline(&mut palette.query)
                                .hint_text("Buscar juegos, secciones o acciones…"),
                        );
                        if palette.focus_input {
                            resp.request_focus();
                            palette.focus_input = false;
                        }
                        if resp.changed() {
                            palette.selected = 0;
                        }
                        ui.label(RichText::new("Esc").size(11.0).color(pal.ink_muted));
                    });
                    ui.separator();

                    egui::ScrollArea::vertical()
                        .id_salt("u7-palette-results")
                        .max_height((card_rect.height() - 96.0).max(120.0))
                        .show(ui, |ui| {
                            if entries.is_empty() {
                                ui.label(
                                    RichText::new("Sin coincidencias.")
                                        .size(12.5)
                                        .color(pal.ink_muted),
                                );
                            } else {
                                for (idx, entry) in entries.iter().enumerate() {
                                    let active = idx == palette.selected;
                                    let fill = if active {
                                        pal.accent_soft
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    let border = if active { pal.accent } else { Color32::TRANSPARENT };
                                    let resp = Frame::new()
                                        .fill(fill)
                                        .stroke(Stroke::new(1.0, border))
                                        .corner_radius(6)
                                        .inner_margin([10_i8, 7_i8])
                                        .show(ui, |ui| {
                                            ui.set_width((inner_w - 20.0).max(120.0));
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(&entry.label)
                                                        .size(13.0)
                                                        .color(if active {
                                                            pal.accent_text
                                                        } else {
                                                            pal.ink
                                                        }),
                                                );
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        ui.label(
                                                            RichText::new(&entry.meta)
                                                                .size(11.0)
                                                                .color(pal.ink_muted),
                                                        );
                                                    },
                                                );
                                            });
                                        })
                                        .response
                                        .interact(Sense::click());
                                    if resp.hovered() {
                                        palette.selected = idx;
                                    }
                                    if resp.clicked() {
                                        triggered = Some(entry.action.clone());
                                        open = false;
                                    }
                                }
                            }
                        });
                });
        });

    if !open {
        clear_modal_anim(ctx, "palette");
    }
    (open, triggered)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surprise_roll_picks_compatible_game_and_snaps_with_reduced_motion() {
        let s = State::default();
        let mut m = ModesState::default();
        m.player_count = 8;
        let compat = m.compatible_games(&s);
        assert!(!compat.is_empty());
        assert!(compat.iter().all(|&i| s.games[i].max_players >= 8));

        m.start_roll(&s, 1.0, true);
        assert!(!m.rolling);
        let picked = m.revealed_game.unwrap();
        assert!(compat.contains(&picked));
        assert!((1..=6).contains(&m.die_face));
    }

    #[test]
    fn vote_tracks_turns_undo_and_tallies_tie_or_winner() {
        let mut m = ModesState::default();
        m.player_count = 3;
        m.cast_vote(0);
        m.cast_vote(1);
        m.undo_vote();
        assert_eq!(m.voter_index, 1);
        m.cast_vote(0);
        m.cast_vote(2);
        assert!(m.vote_results);
        let tally = m.tally();
        assert_eq!(tally[0].0, 0);
        assert_eq!(tally[0].1, 2);
        assert_eq!(tally[0].2, vec![1, 2]);
    }

    #[test]
    fn results_are_discarded_when_players_or_candidates_change() {
        let mut s = State::default();
        let mut m = ModesState::default();
        m.tab = ModesTab::Vote;
        m.open_for_seats(&s, 0.0, true);
        for _ in 0..3 {
            m.cast_vote(0);
        }
        m.runoff_games = Some(vec![0]);
        m.revealed_game = Some(0);

        // Reabrir sin cambios conserva la votación.
        m.open_for_seats(&s, 1.0, true);
        assert!(m.vote_results);

        s.seats = 8;
        m.open_for_seats(&s, 2.0, true);
        assert!(!m.vote_results && m.votes.is_empty() && m.runoff_games.is_none());
        assert_eq!(m.revealed_game, None);

        // Con otros candidatos, Sorpresa vuelve a sortear entre los nuevos.
        m.tab = ModesTab::Surprise;
        m.revealed_game = Some(0);
        s.collection = Some("Steam");
        m.open_for_seats(&s, 3.0, true);
        assert!(m.compatible_games(&s).contains(&m.revealed_game.unwrap()));
    }

    #[test]
    fn command_palette_filters_games_sections_and_actions() {
        let s = State::default();
        // Public fixture must never offer local inventory or account operations.
        assert!(build_palette_entries(&s, "escanear").is_empty());

        let val = build_palette_entries(&s, "valheim");
        assert!(val.iter().any(|e| matches!(e.action, PaletteAction::SelectGame(1))));

        let doc = build_palette_entries(&s, "doctor");
        assert!(doc.iter().any(|e| matches!(e.action, PaletteAction::Navigate(Section::Doctor))));
    }
}
