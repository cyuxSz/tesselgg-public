//! Synthetic fixtures only. No game, storefront, controller, or driver is contacted.
use tessel_core::playability::*;
use tessel_core::profiles::PlayerProfile;

use Input::{Gamepad as Pad, Keyboard};
use Readiness::{Missing, Ready, Unverified};

const MIXED: Layout = Layout {
    keyboard_seat: Some(2),
    gamepads: 2,
};
const PADS: Layout = Layout {
    keyboard_seat: None,
    gamepads: 3,
};
const SOLO: Layout = Layout {
    keyboard_seat: Some(1),
    gamepads: 0,
};
const INPUTS: &[Input] = &[Pad(20), Keyboard, Pad(31)];

fn edition() -> EditionEvidence<'static> {
    EditionEvidence {
        installed: Some(true),
        ..Default::default()
    }
}

fn guest(input: Input) -> Seat<'static> {
    Seat {
        player: Player::Guest,
        binding: Some(input),
    }
}

#[test]
fn three_players_two_pads_and_keyboard_require_evidence_of_mixed_support() {
    let party = [guest(Pad(20)), guest(Keyboard), guest(Pad(31))];
    let check = |e| assess(&e, &party, Some(INPUTS));
    assert_eq!(check(edition()), Unverified(Unknown::Compatibility));
    assert_eq!(
        check(EditionEvidence {
            supported: &[PADS],
            ..edition()
        }),
        Unverified(Unknown::Compatibility)
    );
    assert_eq!(
        check(EditionEvidence {
            supported: &[PADS],
            unsupported: &[MIXED],
            ..edition()
        }),
        Missing(Need::ChangeLayout {
            alternative: Some(PADS)
        })
    );
    assert_eq!(
        check(EditionEvidence {
            supported: &[MIXED],
            ..edition()
        }),
        Ready
    );
}

#[test]
fn reconnects_only_the_original_device_without_stealing_a_spare_or_profile() {
    let p = PlayerProfile::new("Synthetic 3", 3);
    let third = Seat {
        player: Player::Profile(&p),
        binding: Some(Pad(31)),
    };
    let party = [guest(Pad(20)), guest(Keyboard), third];
    let e = EditionEvidence {
        supported: &[MIXED],
        ..edition()
    };
    assert_eq!(
        assess(&e, &party, Some(&[Keyboard, Pad(20), Pad(99)])),
        Missing(Need::ReconnectInput { seat: 3 })
    );
    assert_eq!(
        assess(&e, &party, Some(&[])),
        Missing(Need::ReconnectInput { seat: 1 })
    );
    assert_eq!(assess(&e, &party, Some(INPUTS)), Ready);
}

#[test]
fn solo_guest_needs_no_second_controller_or_named_profile() {
    let solo = [guest(Keyboard)];
    let e = EditionEvidence {
        supported: &[SOLO],
        max_players: std::num::NonZeroU8::new(1),
        ..edition()
    };
    assert_eq!(assess(&e, &solo, Some(&[Keyboard])), Ready);
    assert_eq!(
        assess(&e, &[guest(Keyboard), guest(Pad(20))], Some(INPUTS)),
        Missing(Need::TooManyPlayers { max: 1 })
    );
    assert_eq!(
        assess(
            &EditionEvidence {
                supported: &[MIXED],
                ..edition()
            },
            &solo,
            Some(INPUTS)
        ),
        Unverified(Unknown::Compatibility)
    );
}

#[test]
fn unknown_installation_inventory_or_conflicting_evidence_is_not_ready() {
    let party = [guest(Keyboard)];
    let e = EditionEvidence {
        supported: &[SOLO],
        ..edition()
    };
    assert_eq!(
        assess(&e, &party, None),
        Unverified(Unknown::ConnectedInputs)
    );
    assert_eq!(
        assess(
            &EditionEvidence {
                installed: None,
                ..e
            },
            &party,
            Some(INPUTS)
        ),
        Unverified(Unknown::Installation)
    );
    assert_eq!(
        assess(
            &EditionEvidence {
                installed: Some(false),
                ..e
            },
            &party,
            Some(INPUTS)
        ),
        Missing(Need::InstallEdition)
    );
    assert_eq!(
        assess(
            &EditionEvidence {
                unsupported: &[SOLO],
                ..e
            },
            &party,
            Some(INPUTS)
        ),
        Unverified(Unknown::Compatibility)
    );
}

#[test]
fn one_keyboard_or_one_physical_pad_cannot_fill_two_seats() {
    for input in [Keyboard, Pad(20)] {
        let party = [guest(input), guest(input)];
        assert_eq!(
            assess(&edition(), &party, Some(INPUTS)),
            Missing(Need::AssignDistinctInput { seat: 2 })
        );
    }
}

#[test]
fn missing_or_duplicate_profile_and_empty_binding_point_to_the_correct_seat() {
    let p = PlayerProfile::new("Synthetic", 1);
    let first = Seat {
        player: Player::Profile(&p),
        binding: Some(Keyboard),
    };
    let check = |second| assess(&edition(), &[first, second], Some(INPUTS));
    assert_eq!(
        check(Seat {
            player: Player::Unassigned,
            binding: Some(Pad(20))
        }),
        Missing(Need::SelectPlayer { seat: 2 })
    );
    assert_eq!(
        check(Seat {
            player: Player::Guest,
            binding: None
        }),
        Missing(Need::SelectInput { seat: 2 })
    );
    assert_eq!(
        check(Seat {
            player: Player::Profile(&p),
            binding: Some(Pad(20))
        }),
        Missing(Need::AssignDistinctProfile { seat: 2 })
    );
    assert_eq!(
        assess(&edition(), &[], Some(INPUTS)),
        Missing(Need::SelectPlayers)
    );
}

#[test]
fn support_for_keyboard_at_p2_does_not_imply_support_at_p1() {
    let party = [guest(Keyboard), guest(Pad(31)), guest(Pad(20))];
    let e = EditionEvidence {
        supported: &[MIXED],
        ..edition()
    };
    assert_eq!(
        assess(&e, &party, Some(INPUTS)),
        Unverified(Unknown::Compatibility)
    );
}
