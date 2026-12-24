use larp_career_garage::haul::{Haul, Order, Seen, Trailer};
use larp_career_garage::messages;
use larp_native::notify::fits_on_card;

const FAR_M: f32 = 900.0;

fn seen(now_ms: i32) -> Seen {
    Seen {
        now_ms,
        is_truck_ready: true,
        trailer: Trailer::Ready,
        is_hitched: Some(false),
        in_truck: true,
        has_stopped: false,
        pressed: false,
        is_delivering: true,
        to_target_m: Some(FAR_M),
        from_truck_m: Some(8.0),
    }
}

/// A trailer that has just been hitched, and the time by then.
fn hitched() -> (Haul, i32) {
    let mut haul = Haul::default();
    assert_eq!(haul.step(&seen(0)), Some(Order::Hitch));
    assert_eq!(haul.step(&Seen { is_hitched: Some(true), ..seen(100) }), None);
    (haul, 100)
}

#[test]
fn the_trailer_is_hitched_once_both_are_there() {
    let mut haul = Haul::default();
    assert_eq!(haul.step(&Seen { trailer: Trailer::Coming, ..seen(0) }), None);
    assert_eq!(haul.step(&Seen { is_truck_ready: false, ..seen(10) }), None);
    assert_eq!(haul.step(&seen(20)), Some(Order::Hitch));
    assert_eq!(haul.step(&seen(40)), None, "the game gets a moment");
    assert_eq!(haul.step(&seen(1_100)), Some(Order::Hitch), "then it is tried again");
    haul.step(&Seen { is_hitched: Some(true), ..seen(1_200) });
    assert!(haul.has_trailer());
}

#[test]
fn without_a_trailer_the_job_goes_on_as_before() {
    let mut never_came = Haul::default();
    assert_eq!(never_came.step(&Seen { trailer: Trailer::Gone, ..seen(0) }), Some(Order::GoWithout));
    assert!(!never_came.has_trailer());
    assert_eq!(never_came.step(&seen(5_000)), None);

    let mut never_hitched = Haul::default();
    let orders: Vec<_> = (0..20).filter_map(|i| never_hitched.step(&seen(i * 1_001))).collect();
    assert_eq!(orders.last(), Some(&Order::GoWithout));
    assert_eq!(orders.iter().filter(|&&order| order == Order::Hitch).count(), 5);
    assert!(!never_hitched.has_trailer());
}

#[test]
fn it_is_delivered_by_unhitching_it_at_the_destination() {
    let (mut haul, t) = hitched();
    let there = Seen { is_hitched: Some(true), to_target_m: Some(20.0), ..seen(t) };
    assert_eq!(haul.step(&there), Some(Order::TellToUnhitch));
    assert_eq!(haul.step(&there), None, "said once");
    assert_eq!(haul.step(&Seen { pressed: true, ..there }), None, "not while driving");
    assert_eq!(haul.step(&Seen { pressed: true, has_stopped: true, ..there }), Some(Order::Unhitch));
    let loose = Seen { is_hitched: Some(false), ..there };
    assert_eq!(haul.step(&Seen { now_ms: t + 100, ..loose }), None);
    assert!(!haul.is_delivered());
    assert_eq!(haul.step(&Seen { now_ms: t + 1_200, ..loose }), Some(Order::Delivered));
    assert!(haul.is_delivered());
    assert_eq!(haul.step(&Seen { now_ms: t + 1_300, trailer: Trailer::Gone, ..loose }), None, "it is theirs now");
}

#[test]
fn unhitching_the_games_own_way_counts_too() {
    let (mut haul, t) = hitched();
    let there = Seen { to_target_m: Some(20.0), in_truck: false, ..seen(t) };
    haul.step(&there);
    assert_eq!(haul.step(&Seen { now_ms: t + 1_100, ..there }), Some(Order::Delivered));
}

#[test]
fn elsewhere_it_cannot_be_let_go_by_the_key_and_one_that_came_off_can_be_hitched_again() {
    let (mut haul, t) = hitched();
    let press = Seen { is_hitched: Some(true), pressed: true, has_stopped: true, ..seen(t) };
    assert_eq!(haul.step(&press), None);
    haul.step(&seen(t + 100));
    assert_eq!(haul.step(&seen(t + 1_200)), Some(Order::TellItCameOff));
    assert!(!haul.is_delivered());
    let press = Seen { is_hitched: Some(false), pressed: true, has_stopped: true, ..seen(t + 2_000) };
    assert_eq!(haul.step(&Seen { from_truck_m: Some(60.0), ..press }), None, "too far off");
    assert_eq!(haul.step(&press), Some(Order::Hitch));
    assert_eq!(haul.step(&Seen { is_hitched: Some(true), ..seen(t + 2_100) }), Some(Order::TellHitchedAgain));
}

#[test]
fn a_bump_that_reads_as_loose_for_a_moment_is_nothing() {
    let (mut haul, t) = hitched();
    assert_eq!(haul.step(&seen(t + 100)), None);
    assert_eq!(haul.step(&Seen { is_hitched: Some(true), ..seen(t + 300) }), None);
    assert_eq!(haul.step(&seen(t + 1_400)), None, "counted from anew");
    assert_eq!(haul.step(&Seen { is_hitched: None, ..seen(t + 9_000) }), None, "the game could not be asked");
}

#[test]
fn a_wrecked_trailer_ends_the_job() {
    let (mut haul, t) = hitched();
    assert_eq!(haul.step(&Seen { trailer: Trailer::Gone, ..seen(t) }), Some(Order::Lost));
    assert_eq!(haul.step(&Seen { trailer: Trailer::Gone, ..seen(t + 10) }), None);
}

#[test]
fn what_is_said_about_the_trailer_fits_on_a_card() {
    for text in [messages::UNHITCH, messages::TRAILER_OFF, messages::TRAILER_ON, messages::TRAILER_LOST] {
        assert!(fits_on_card(text), "{text}");
    }
}
