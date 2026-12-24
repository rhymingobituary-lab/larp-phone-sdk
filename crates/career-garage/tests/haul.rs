use larp_career_garage::haul::{Haul, Order, Seen, Trailer, Truck};
use larp_career_garage::messages;
use larp_native::notify::fits_on_card;

const FAR_M: f32 = 900.0;

fn seen(now_ms: i32) -> Seen {
    Seen {
        now_ms,
        truck: Truck::Ready,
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

/// With the truck standing in front of the trailer, before anyone gets in.
fn standing(now_ms: i32) -> Seen {
    Seen { in_truck: false, has_stopped: true, is_delivering: false, to_target_m: None, ..seen(now_ms) }
}

/// A trailer that has just been hitched, and the time by then.
fn hitched() -> (Haul, i32) {
    let mut haul = Haul::default();
    assert_eq!(haul.step(&standing(0)), Some(Order::Hitch));
    assert_eq!(haul.step(&Seen { is_hitched: Some(true), ..seen(100) }), None);
    assert_eq!(haul.step(&Seen { is_hitched: Some(true), ..seen(2_100) }), None);
    (haul, 2_100)
}

#[test]
fn the_trailer_is_hitched_once_both_are_there() {
    let mut haul = Haul::default();
    assert_eq!(haul.step(&Seen { trailer: Trailer::Coming, ..standing(0) }), None);
    assert_eq!(haul.step(&Seen { truck: Truck::Coming, ..standing(10) }), None);
    assert_eq!(haul.step(&Seen { has_stopped: false, ..standing(15) }), None, "never while it moves");
    assert_eq!(haul.step(&standing(20)), Some(Order::Hitch));
    assert_eq!(haul.step(&standing(40)), None, "the game gets a moment");
    assert_eq!(haul.step(&standing(1_100)), Some(Order::Hitch), "then it is tried again");
}

#[test]
fn without_a_trailer_the_job_goes_on_as_before() {
    let mut never_came = Haul::default();
    assert_eq!(never_came.step(&Seen { trailer: Trailer::Gone, ..standing(0) }), Some(Order::GoWithout));
    assert_eq!(never_came.step(&standing(5_000)), None);

    let mut never_hitched = Haul::default();
    let orders: Vec<_> = (0..20).filter_map(|i| never_hitched.step(&standing(i * 1_001))).collect();
    assert_eq!(orders.last(), Some(&Order::GoWithout));
    assert_eq!(orders.iter().filter(|&&order| order == Order::Hitch).count(), 5);

    let mut left_behind = Haul::default();
    let driven_off = Seen { from_truck_m: Some(40.0), ..seen(0) };
    assert_eq!(left_behind.step(&driven_off), Some(Order::GoWithout), "not dragged after the truck");
}

#[test]
fn a_hitch_that_does_not_hold_is_not_taken_for_one() {
    let mut haul = Haul::default();
    let mut orders = Vec::new();
    for i in 0..200 {
        // The game says yes at once, and lets go again half a second later.
        let is_hitched = Some(i % 10 != 0 && i % 10 < 5);
        orders.extend(haul.step(&Seen { is_hitched, ..standing(i * 100) }));
    }
    assert_eq!(orders.last(), Some(&Order::GoWithout));
    assert!(!orders.contains(&Order::TellItCameOff));
}

#[test]
fn a_hold_is_counted_from_anew_after_the_hitch_let_go_on_the_move() {
    let mut haul = Haul::default();
    haul.step(&standing(0));
    haul.step(&Seen { is_hitched: Some(true), ..standing(100) });
    haul.step(&Seen { has_stopped: false, ..standing(1_100) });
    haul.step(&Seen { is_hitched: Some(true), ..standing(2_200) });
    // Had it counted as hitched by now, letting go would be told as coming off.
    haul.step(&standing(2_300));
    assert_ne!(haul.step(&standing(3_400)), Some(Order::TellItCameOff));
}

#[test]
fn losing_the_truck_ends_the_job_whatever_the_trailer_does() {
    let (hitched, t) = hitched();
    let (mut came_off, _) = (hitched.clone(), ());
    came_off.step(&seen(t + 100));
    assert_eq!(came_off.step(&seen(t + 1_200)), Some(Order::TellItCameOff));
    for mut haul in [Haul::default(), hitched, came_off] {
        let wrecked = Seen { truck: Truck::Gone, is_hitched: None, in_truck: false, ..seen(t + 2_000) };
        assert_eq!(haul.step(&wrecked), None, "a failed look is not a wreck");
        assert_eq!(haul.step(&Seen { now_ms: t + 4_100, ..wrecked }), Some(Order::TruckLost));
        assert_eq!(haul.step(&Seen { now_ms: t + 9_000, ..wrecked }), None);
    }
}

#[test]
fn a_trailer_that_will_not_stay_on_is_given_up_in_the_end() {
    let (mut haul, t) = hitched();
    let mut orders = Vec::new();
    for i in 0..60 {
        orders.extend(haul.step(&Seen { pressed: true, has_stopped: true, ..seen(t + i * 1_100) }));
    }
    assert_eq!(orders.last(), Some(&Order::GoWithout));
}

#[test]
fn one_that_came_off_can_still_be_delivered_or_lost() {
    let (mut haul, t) = hitched();
    haul.step(&seen(t + 100));
    haul.step(&seen(t + 1_200));
    let mut wrecked = haul.clone();
    assert_eq!(wrecked.step(&Seen { trailer: Trailer::Gone, ..seen(t + 1_300) }), Some(Order::Lost));
    assert_eq!(haul.step(&Seen { pressed: true, has_stopped: true, in_truck: false, ..seen(t + 1_300) }), None);
    assert_eq!(haul.step(&Seen { to_target_m: Some(10.0), ..seen(t + 1_400) }), Some(Order::Delivered));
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
    for text in [messages::UNHITCH, messages::TRAILER_OFF, messages::TRAILER_ON, messages::TRAILER_LOST, messages::TRUCK_LOST, messages::NO_TRAILER] {
        assert!(fits_on_card(text), "{text}");
    }
}

#[test]
fn it_counts_as_hitched_only_while_it_holds() {
    let mut haul = Haul::default();
    haul.step(&standing(0));
    haul.step(&Seen { is_hitched: Some(true), ..standing(100) });
    assert!(!haul.is_hitched(), "the game says yes before it holds");
    haul.step(&Seen { is_hitched: Some(true), ..standing(2_100) });
    assert!(haul.is_hitched());
    haul.step(&seen(2_200));
    haul.step(&seen(3_200));
    assert!(!haul.is_hitched(), "it came off");
}
