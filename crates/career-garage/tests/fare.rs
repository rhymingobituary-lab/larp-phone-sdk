//! A taxi passenger from the pavement to the back seat and out again.

use larp_career_garage::fare::{Fare, Order, Passenger, Seen, BOARDING_MS, LEAVING_MS, NO_SHOW_MS};

const PICKUP: [f32; 3] = [100.0, 0.0, 5.0];

fn waiting() -> Option<Passenger> {
    Some(Passenger { pos: PICKUP, in_taxi: false, is_dead: false })
}

fn aboard() -> Option<Passenger> {
    Some(Passenger { in_taxi: true, ..waiting().unwrap() })
}

/// The taxi with the player in it, standing at `x`.
fn parked(x: f32, passenger: Option<Passenger>, now_ms: i32) -> Seen {
    Seen {
        passenger,
        taxi: [x, 3.0, 5.0],
        has_taxi: true,
        speed: 0.0,
        player_drives: true,
        is_at_stop: true,
        to_dropoff: x > 400.0,
        now_ms,
    }
}

fn driving(x: f32, passenger: Option<Passenger>, now_ms: i32) -> Seen {
    Seen { speed: 15.0, is_at_stop: false, ..parked(x, passenger, now_ms) }
}

/// A fare with the passenger just in.
fn riding() -> Fare {
    let mut fare = Fare::default();
    assert_eq!(fare.step(&parked(95.0, waiting(), 0)), Some(Order::Board));
    assert_eq!(fare.step(&parked(95.0, aboard(), 3_000)), None);
    assert!(fare.is_picked_up());
    fare
}

#[test]
fn they_get_in_once_the_taxi_has_stopped_by_them_with_the_player_in_it() {
    let mut fare = Fare::default();
    assert_eq!(fare.step(&driving(95.0, waiting(), 0)), None, "driving past");
    assert_eq!(fare.step(&parked(40.0, waiting(), 1)), None, "too far away");
    assert_eq!(fare.step(&Seen { player_drives: false, ..parked(95.0, waiting(), 2) }), None);
    assert!(!fare.is_picked_up());
    assert_eq!(fare.step(&parked(95.0, waiting(), 3)), Some(Order::Board));
    assert_eq!(fare.step(&parked(95.0, waiting(), 4)), None, "told once");
    assert_eq!(fare.step(&parked(95.0, aboard(), 5)), None);
    assert!(fare.is_picked_up());
}

#[test]
fn driving_off_while_they_get_in_makes_them_wait_for_another_try() {
    let mut fare = Fare::default();
    let _ = fare.step(&parked(95.0, waiting(), 0));
    assert_eq!(fare.step(&driving(140.0, waiting(), 1_000)), Some(Order::Wait));
    assert_eq!(fare.step(&parked(96.0, waiting(), 9_000)), Some(Order::Board));
}

#[test]
fn they_get_out_where_the_taxi_stops_and_only_then_is_the_ride_over() {
    let mut fare = riding();
    assert_eq!(fare.step(&driving(500.0, aboard(), 10_000)), None);
    assert_eq!(fare.step(&Seen { is_at_stop: false, ..parked(500.0, aboard(), 11_000) }), None, "a red light");
    assert_eq!(fare.step(&parked(900.0, aboard(), 20_000)), Some(Order::Leave));
    assert!(!fare.is_dropped_off());
    assert_eq!(fare.step(&parked(900.0, waiting(), 22_000)), Some(Order::WalkOff));
    assert!(fare.is_dropped_off() && !fare.is_lost());
}

#[test]
fn nobody_can_hold_up_the_job_for_good() {
    // Nobody there at all.
    let mut fare = Fare::default();
    let _ = fare.step(&parked(100.0, None, 0));
    assert!(!fare.is_picked_up());
    let _ = fare.step(&parked(100.0, None, NO_SHOW_MS));
    assert!(fare.is_picked_up() && !fare.is_lost());
    let _ = fare.step(&parked(900.0, None, 60_000));
    assert!(fare.is_dropped_off(), "the job goes on as it did without passengers");

    // They cannot get in.
    let mut fare = Fare::default();
    let _ = fare.step(&parked(95.0, waiting(), 0));
    assert_eq!(fare.step(&parked(95.0, waiting(), BOARDING_MS)), Some(Order::WalkOff));
    assert!(fare.is_picked_up() && !fare.is_lost());

    // They cannot get out.
    let mut fare = riding();
    let _ = fare.step(&parked(900.0, aboard(), 20_000));
    let _ = fare.step(&parked(900.0, aboard(), 20_000 + LEAVING_MS));
    assert!(fare.is_dropped_off());
}

#[test]
fn nothing_is_over_before_the_drop_off_leg_has_begun() {
    // Aboard, but the job has not moved on yet: still at the pickup.
    let mut fare = riding();
    assert_eq!(fare.step(&parked(95.0, aboard(), 4_000)), None);
    assert!(fare.is_picked_up() && !fare.is_dropped_off());

    let mut fare = Fare::default();
    let _ = fare.step(&parked(100.0, None, 0));
    let _ = fare.step(&parked(100.0, None, NO_SHOW_MS));
    let _ = fare.step(&parked(100.0, None, NO_SHOW_MS + 20));
    assert!(fare.is_picked_up() && !fare.is_dropped_off());
}

#[test]
fn a_wrecked_taxi_does_not_leave_the_player_waiting_with_the_passenger() {
    let mut fare = Fare::default();
    let no_taxi = |now_ms| Seen { has_taxi: false, player_drives: false, ..parked(98.0, waiting(), now_ms) };
    assert_eq!(fare.step(&no_taxi(0)), None);
    assert_eq!(fare.step(&no_taxi(NO_SHOW_MS)), Some(Order::WalkOff));
    assert!(fare.is_picked_up() && !fare.is_lost());
}

#[test]
fn a_dead_or_abandoned_passenger_ends_the_fare() {
    let dead = |mut p: Passenger| {
        p.is_dead = true;
        Some(p)
    };
    let mut fare = Fare::default();
    let _ = fare.step(&driving(60.0, dead(waiting().unwrap()), 0));
    assert!(fare.is_lost());

    let mut fare = riding();
    let _ = fare.step(&driving(500.0, dead(aboard().unwrap()), 10_000));
    assert!(fare.is_lost() && !fare.is_dropped_off());

    // Out on the way: a moment may be a glitch, longer is not.
    let mut fare = riding();
    let _ = fare.step(&driving(500.0, waiting(), 10_000));
    assert!(!fare.is_lost());
    let _ = fare.step(&driving(500.0, aboard(), 10_100));
    let _ = fare.step(&driving(500.0, waiting(), 11_000));
    let _ = fare.step(&driving(700.0, waiting(), 15_000));
    assert!(fare.is_lost());
}
