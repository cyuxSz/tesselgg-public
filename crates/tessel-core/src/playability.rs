//! Local "playable now" assessment for a single edition and play mode. No probes or launches.
use crate::profiles::PlayerProfile;

/// A gamepad ID identifies one physical connection, not its model or display name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Keyboard,
    Gamepad(u32),
}

#[derive(Debug, Clone, Copy)]
pub enum Player<'a> {
    Guest,
    Profile(&'a PlayerProfile),
    Unassigned,
}

/// One row per requested player, in seat order, including disconnected or empty seats.
#[derive(Debug, Clone, Copy)]
pub struct Seat<'a> {
    pub player: Player<'a>,
    pub binding: Option<Input>,
}

/// Exact local setup: one physical keyboard at most. No support is inferred for smaller groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// One-based seat holding the keyboard, if any. Some titles only accept it at P1.
    pub keyboard_seat: Option<usize>,
    pub gamepads: usize,
}

/// Evidence must concern the selected edition/version and mode. Only verified native support
/// or a verified compatible handler belongs in `supported`; a catalog match is not evidence.
/// An unlisted layout is unknown, not unsupported.
#[derive(Debug, Default)]
pub struct EditionEvidence<'a> {
    pub installed: Option<bool>,
    pub max_players: Option<std::num::NonZeroU8>,
    pub supported: &'a [Layout],
    pub unsupported: &'a [Layout],
}

#[derive(Debug, PartialEq, Eq)]
pub enum Readiness {
    Ready,
    Missing(Need),
    Unverified(Unknown),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Need {
    InstallEdition,
    SelectPlayers,
    TooManyPlayers { max: u8 },
    SelectPlayer { seat: usize },
    SelectInput { seat: usize },
    AssignDistinctProfile { seat: usize },
    AssignDistinctInput { seat: usize },
    ReconnectInput { seat: usize },
    ChangeLayout { alternative: Option<Layout> },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Unknown {
    Installation,
    ConnectedInputs,
    Compatibility,
}

/// Seat numbers in reasons are one-based. The caller supplies the currently connected inputs;
/// `None` means not observed, while `Some(&[])` means checked and none present.
/// This is a read-only assessment: a disconnect never rebinds another player's device.
pub fn assess(
    edition: &EditionEvidence<'_>,
    seats: &[Seat<'_>],
    connected: Option<&[Input]>,
) -> Readiness {
    use Readiness::{Missing, Ready, Unverified};
    if edition.installed == Some(false) {
        return Missing(Need::InstallEdition);
    }
    if seats.is_empty() {
        return Missing(Need::SelectPlayers);
    }
    if let Some(max) = edition.max_players {
        if seats.len() > usize::from(max.get()) {
            return Missing(Need::TooManyPlayers { max: max.get() });
        }
    }
    let mut layout = Layout {
        keyboard_seat: None,
        gamepads: 0,
    };
    for (i, row) in seats.iter().enumerate() {
        let seat = i + 1;
        match row.player {
            Player::Guest => {}
            Player::Profile(p) if !p.id.trim().is_empty() => {
                if seats[..i]
                    .iter()
                    .any(|s| matches!(s.player, Player::Profile(prev) if prev.id == p.id))
                {
                    return Missing(Need::AssignDistinctProfile { seat });
                }
            }
            _ => return Missing(Need::SelectPlayer { seat }),
        }
        let Some(input) = row.binding else {
            return Missing(Need::SelectInput { seat });
        };
        if seats[..i].iter().any(|s| s.binding == Some(input)) {
            return Missing(Need::AssignDistinctInput { seat });
        }
        if connected.is_some_and(|available| !available.contains(&input)) {
            return Missing(Need::ReconnectInput { seat });
        }
        match input {
            Input::Keyboard => layout.keyboard_seat = Some(seat),
            Input::Gamepad(_) => layout.gamepads += 1,
        }
    }
    match (
        edition.supported.contains(&layout),
        edition.unsupported.contains(&layout),
    ) {
        (false, true) => {
            let alternative = edition.supported.iter().copied().find(|candidate| {
                candidate
                    .keyboard_seat
                    .is_none_or(|seat| (1..=seats.len()).contains(&seat))
                    && candidate.gamepads
                        == seats.len() - usize::from(candidate.keyboard_seat.is_some())
                    && !edition.unsupported.contains(candidate)
            });
            Missing(Need::ChangeLayout { alternative })
        }
        _ if edition.installed.is_none() => Unverified(Unknown::Installation),
        _ if connected.is_none() => Unverified(Unknown::ConnectedInputs),
        (true, false) => Ready,
        _ => Unverified(Unknown::Compatibility), // absent or contradictory evidence
    }
}
