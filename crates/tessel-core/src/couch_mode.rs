#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CouchFocusTarget {
    QuickResume,
    LibraryGrid { index: usize },
    SeatJoin { seat: u8 },
    Modes,
    Settings,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CouchNavAction {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Back,
    QuickResumeButton,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickResumeSnapshot {
    pub game_id: String,
    pub title: String,
    pub players: u8,
    pub last_played_unix: i64,
    pub preferred_mode: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CouchSessionEvent {
    FocusChanged(CouchFocusTarget),
    SeatJoined { seat: u8 },
    QuickResume(QuickResumeSnapshot),
    Back,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CouchSessionState {
    pub focus: CouchFocusTarget,
    pub quick_resume: Option<QuickResumeSnapshot>,
    pub library_len: usize,
    pub occupied_seats: BTreeSet<u8>,
    pub joined_seat: Option<u8>,
}

impl CouchSessionState {
    pub const JOIN_PROMPT: &'static str = "Pulsa A/Confirmar para unirte";

    pub fn new(quick_resume: Option<QuickResumeSnapshot>, library_len: usize) -> Self {
        Self {
            focus: CouchFocusTarget::QuickResume,
            quick_resume,
            library_len,
            occupied_seats: BTreeSet::new(),
            joined_seat: None,
        }
    }

    pub fn join_prompt(&self) -> &'static str {
        Self::JOIN_PROMPT
    }

    pub fn focus_seat_join(&mut self, seat: u8) -> Result<()> {
        validate_seat(seat)?;
        self.focus = CouchFocusTarget::SeatJoin { seat };
        Ok(())
    }

    pub fn set_occupied_seats<I>(&mut self, seats: I) -> Result<()>
    where
        I: IntoIterator<Item = u8>,
    {
        let mut validated = BTreeSet::new();

        for seat in seats {
            validate_seat(seat)?;
            validated.insert(seat);
        }

        self.occupied_seats = validated;
        Ok(())
    }

    pub fn occupy_seat(&mut self, seat: u8) -> Result<()> {
        validate_seat(seat)?;
        self.occupied_seats.insert(seat);
        Ok(())
    }

    pub fn seat_is_occupied(&self, seat: u8) -> bool {
        self.occupied_seats.contains(&seat)
    }

    pub fn handle_action(&mut self, action: CouchNavAction) -> Result<Option<CouchSessionEvent>> {
        match action {
            CouchNavAction::QuickResumeButton => self.launch_quick_resume(),
            CouchNavAction::Confirm => match self.focus.clone() {
                CouchFocusTarget::QuickResume => self.launch_quick_resume(),
                CouchFocusTarget::SeatJoin { seat } => {
                    let assigned = self.assign_free_seat(seat)?;
                    Ok(Some(CouchSessionEvent::SeatJoined { seat: assigned }))
                }
                _ => Ok(None),
            },
            CouchNavAction::Back => {
                self.focus = CouchFocusTarget::QuickResume;
                Ok(Some(CouchSessionEvent::Back))
            }
            CouchNavAction::Up => Ok(Some(self.move_vertical(true))),
            CouchNavAction::Down => Ok(Some(self.move_vertical(false))),
            CouchNavAction::Left => Ok(Some(self.move_horizontal(true))),
            CouchNavAction::Right => Ok(Some(self.move_horizontal(false))),
        }
    }

    fn launch_quick_resume(&self) -> Result<Option<CouchSessionEvent>> {
        Ok(self
            .quick_resume
            .clone()
            .map(CouchSessionEvent::QuickResume))
    }

    fn assign_free_seat(&mut self, preferred: u8) -> Result<u8> {
        let selected = if is_valid_seat(preferred) && !self.seat_is_occupied(preferred) {
            Some(preferred)
        } else {
            (1..=8).find(|seat| !self.seat_is_occupied(*seat))
        };

        let seat = selected.ok_or_else(|| anyhow!("no hay asientos libres"))?;
        self.occupied_seats.insert(seat);
        self.joined_seat = Some(seat);
        Ok(seat)
    }

    fn move_vertical(&mut self, up: bool) -> CouchSessionEvent {
        let next = match (&self.focus, up) {
            (CouchFocusTarget::QuickResume, true) => CouchFocusTarget::QuickResume,
            (CouchFocusTarget::QuickResume, false) => {
                CouchFocusTarget::LibraryGrid { index: 0 }
            }
            (CouchFocusTarget::LibraryGrid { .. }, true) => CouchFocusTarget::QuickResume,
            (CouchFocusTarget::LibraryGrid { .. }, false) => CouchFocusTarget::Modes,
            (CouchFocusTarget::SeatJoin { .. }, _) => CouchFocusTarget::LibraryGrid { index: 0 },
            (CouchFocusTarget::Modes, true) => CouchFocusTarget::LibraryGrid { index: 0 },
            (CouchFocusTarget::Modes, false) => CouchFocusTarget::Settings,
            (CouchFocusTarget::Settings, true) => CouchFocusTarget::Modes,
            (CouchFocusTarget::Settings, false) => CouchFocusTarget::Settings,
        };

        self.focus = next.clone();
        CouchSessionEvent::FocusChanged(next)
    }

    fn move_horizontal(&mut self, left: bool) -> CouchSessionEvent {
        let next = match &self.focus {
            CouchFocusTarget::LibraryGrid { index } => {
                let last = self.library_len.saturating_sub(1);
                let next_index = if left {
                    index.saturating_sub(1)
                } else {
                    (*index + 1).min(last)
                };
                CouchFocusTarget::LibraryGrid { index: next_index }
            }
            CouchFocusTarget::SeatJoin { seat } => {
                let next_seat = if left {
                    seat.saturating_sub(1).max(1)
                } else {
                    (*seat + 1).min(8)
                };
                CouchFocusTarget::SeatJoin { seat: next_seat }
            }
            _ => self.focus.clone(),
        };

        self.focus = next.clone();
        CouchSessionEvent::FocusChanged(next)
    }
}

fn is_valid_seat(seat: u8) -> bool {
    (1..=8).contains(&seat)
}

fn validate_seat(seat: u8) -> Result<()> {
    if is_valid_seat(seat) {
        Ok(())
    } else {
        Err(anyhow!("el asiento debe estar entre P1 y P8"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> QuickResumeSnapshot {
        QuickResumeSnapshot {
            game_id: "game-1".to_owned(),
            title: "Demo".to_owned(),
            players: 2,
            last_played_unix: 1_700_000_000,
            preferred_mode: "coop".to_owned(),
        }
    }

    #[test]
    fn quick_resume_button_dispatches_snapshot() {
        let mut state = CouchSessionState::new(Some(snapshot()), 4);

        let event = state
            .handle_action(CouchNavAction::QuickResumeButton)
            .unwrap();

        assert_eq!(event, Some(CouchSessionEvent::QuickResume(snapshot())));
    }

    #[test]
    fn occupied_seat_is_never_overwritten() {
        let mut state = CouchSessionState::new(None, 4);
        state.set_occupied_seats([1, 2]).unwrap();
        state.focus_seat_join(1).unwrap();

        let event = state.handle_action(CouchNavAction::Confirm).unwrap();

        assert_eq!(event, Some(CouchSessionEvent::SeatJoined { seat: 3 }));
        assert!(state.seat_is_occupied(1));
        assert_eq!(state.joined_seat, Some(3));
    }

    #[test]
    fn dpad_navigation_is_deterministic() {
        let mut state = CouchSessionState::new(None, 3);

        state.handle_action(CouchNavAction::Down).unwrap();
        assert_eq!(
            state.focus,
            CouchFocusTarget::LibraryGrid { index: 0 }
        );

        state.handle_action(CouchNavAction::Right).unwrap();
        assert_eq!(
            state.focus,
            CouchFocusTarget::LibraryGrid { index: 1 }
        );

        state.handle_action(CouchNavAction::Down).unwrap();
        assert_eq!(state.focus, CouchFocusTarget::Modes);
    }

    #[test]
    fn an_empty_library_stays_empty() {
        let mut state = CouchSessionState::new(None, 0);
        assert_eq!(state.library_len, 0);
        state.handle_action(CouchNavAction::Down).unwrap();
        state.handle_action(CouchNavAction::Right).unwrap();
        assert_eq!(state.focus, CouchFocusTarget::LibraryGrid { index: 0 });
        assert_eq!(state.handle_action(CouchNavAction::Confirm).unwrap(), None);
    }

    #[test]
    fn joining_when_all_seats_are_taken_fails() {
        let mut state = CouchSessionState::new(None, 1);
        state.set_occupied_seats(1..=8).unwrap();
        state.focus_seat_join(1).unwrap();

        assert!(state.handle_action(CouchNavAction::Confirm).is_err());
    }
}
