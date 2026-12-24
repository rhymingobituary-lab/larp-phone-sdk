//! Carrying the order by hand between the restaurant, the bike and the customer's door.

use larp_career_garage::carry::{
    in_front_of_till, is_on_level, near_the_door, Cargo, Carry, CarryChange, Seen, Spot, LINGER_MS, LOST_MS, PICK_UP_AGAIN_MS, STEADY_MS,
};

const COUNTER: Spot = Spot { pos: [10.0, 10.0, 5.0], reach: 2.5, height: 3.0 };
const DOOR: Spot = Spot { pos: [500.0, 10.0, 5.0], reach: 2.5, height: 3.0 };

fn on_foot(pos: [f32; 3], now_ms: i32) -> Seen {
    Seen { player: pos, on_foot: true, hit: false, holding: None, now_ms }
}

fn riding(pos: [f32; 3], now_ms: i32) -> Seen {
    Seen { on_foot: false, ..on_foot(pos, now_ms) }
}

fn hit(pos: [f32; 3], now_ms: i32) -> Seen {
    Seen { hit: true, ..on_foot(pos, now_ms) }
}

/// Carrying the order, just picked up at the counter.
fn carrying() -> Carry {
    let mut carry = Carry::default();
    assert_eq!(carry.step(&on_foot(COUNTER.pos, 0), Some(COUNTER)), Some(CarryChange::PickedUp));
    carry
}

#[test]
fn the_order_is_picked_up_only_on_foot_and_within_reach() {
    let mut carry = Carry::default();
    assert_eq!(carry.step(&on_foot(COUNTER.pos, 0), None), None, "nothing to pick up yet");
    assert_eq!(carry.step(&riding(COUNTER.pos, 0), Some(COUNTER)), None);
    assert_eq!(carry.step(&on_foot([13.0, 10.0, 5.0], 0), Some(COUNTER)), None);
    assert_eq!(carry.step(&on_foot([10.0, 10.0, 12.0], 0), Some(COUNTER)), None, "on the roof");
    assert!(!carry.is_with_player());
    assert_eq!(carry.step(&on_foot([12.0, 10.0, 5.5], 0), Some(COUNTER)), Some(CarryChange::PickedUp));
    assert!(carry.is_with_player());
}

#[test]
fn riding_puts_it_away_and_getting_off_takes_it_out() {
    let mut carry = carrying();
    assert_eq!(carry.step(&riding([20.0, 10.0, 5.0], 1), None), Some(CarryChange::PutAway));
    assert!(carry.is_with_player());
    assert_eq!(carry.step(&on_foot([490.0, 10.0, 5.0], 1_000), None), None, "still getting off");
    let steady = on_foot([490.0, 10.0, 5.0], 1_000 + STEADY_MS);
    assert_eq!(carry.step(&steady, None), Some(CarryChange::TakenOut));
    assert_eq!(carry.cargo(), Cargo::Held);
}

#[test]
fn a_crash_that_throws_the_rider_does_not_lose_the_order() {
    let mut carry = carrying();
    let at = [90.0, 10.0, 5.0];
    let _ = carry.step(&riding(at, 0), None);
    assert_eq!(carry.step(&Seen { hit: true, ..riding(at, 10) }, None), None);
    // Off the bike for a moment before the fall registers, then down for a while.
    assert_eq!(carry.step(&on_foot(at, 20), None), None);
    assert_eq!(carry.step(&hit(at, 40), None), None);
    assert_eq!(carry.step(&hit(at, 4_000), None), None);
    assert_eq!(carry.step(&on_foot(at, 4_020), None), None);
    assert_eq!(carry.step(&on_foot(at, 4_020 + STEADY_MS), None), Some(CarryChange::TakenOut));
}

#[test]
fn an_order_dropped_in_a_fall_can_be_picked_up_where_it_ends_up() {
    // Without a visible box it falls along with the player.
    let mut carry = carrying();
    let _ = carry.step(&hit([30.0, 10.0, 40.0], 0), None);
    let _ = carry.step(&hit([34.0, 10.0, 5.0], 900), None);
    let later = 900 + PICK_UP_AGAIN_MS;
    assert_eq!(carry.step(&on_foot([34.0, 10.0, 5.0], later), None), Some(CarryChange::PickedUp));

    // With one, it is where the box lies, even if that is under water.
    let mut carry = carrying();
    let _ = carry.step(&hit([30.0, 10.0, 40.0], 0), None);
    carry.lies_at([36.0, 10.0, -8.0]);
    assert_eq!(carry.step(&on_foot([30.0, 10.0, 0.0], later), None), None);
    assert_eq!(carry.step(&on_foot([36.0, 10.0, 0.0], later), None), Some(CarryChange::PickedUp));
}

#[test]
fn being_attacked_drops_it_where_the_player_stood_until_picked_up_again() {
    let mut carry = carrying();
    let at = [30.0, 10.0, 5.0];
    assert_eq!(carry.step(&hit(at, 1_000), None), Some(CarryChange::Dropped));
    assert_eq!(carry.cargo(), Cargo::Dropped { pos: at, since_ms: 1_000 });
    assert!(!carry.is_with_player());

    let later = 1_000 + PICK_UP_AGAIN_MS;
    assert_eq!(carry.step(&on_foot(at, later - 1), None), None, "still getting up");
    assert_eq!(carry.step(&on_foot([40.0, 10.0, 5.0], later), None), None, "walked off without it");
    assert_eq!(carry.step(&on_foot(at, later), None), Some(CarryChange::PickedUp));
}

#[test]
fn delivery_needs_an_explicit_drop_and_accepts_the_edge_of_the_area() {
    let center = DOOR.pos;
    let edge = [center[0] + 9.0, center[1] + 12.0, center[2]];
    let mut waiting = Carry::default();
    assert!(!waiting.deliver(&on_foot(center, 0), center, true, None, || None));

    let mut carry = carrying();
    assert!(!carry.deliver(&on_foot(center, 0), center, false, None, || None), "walking in does not deliver");
    assert!(!carry.deliver(&on_foot([edge[0] + 0.1, edge[1], edge[2]], 0), center, true, None, || None));
    assert!(!carry.deliver(&on_foot([center[0], center[1], center[2] + 4.0], 0), center, true, None, || None));
    assert!(!carry.deliver(&riding(center, 0), center, true, None, || None));
    assert!(carry.deliver(&on_foot(edge, 1), center, true, None, || None));
    assert_eq!(carry.cargo(), Cargo::Delivered { pos: edge });
    assert!(!carry.deliver(&on_foot(center, 2), center, true, None, || None), "delivered twice");
}

#[test]
fn a_native_put_down_delivers_where_the_bag_lands() {
    let mut carry = carrying();
    let center = DOOR.pos;
    let near = [center[0] - 13.0, center[1], center[2]];
    let walked_away = [center[0] - 16.0, center[1], center[2]];
    assert_eq!(carry.step(&game(near, true, 0), None), None);
    assert_eq!(carry.step(&game(near, false, 100), None), None);
    let seen = game(walked_away, false, 100 + LOST_MS);
    let change = carry.step(&seen, None);
    assert_eq!(change, Some(CarryChange::PutDown));
    assert!(carry.deliver(&seen, center, false, change, || Some(near)));
    assert_eq!(carry.cargo(), Cargo::Delivered { pos: near });
}

#[test]
fn a_bag_dropped_outside_or_knocked_loose_can_still_be_picked_up() {
    let center = DOOR.pos;
    let outside = [center[0] + 16.0, center[1], center[2]];
    let mut carry = carrying();
    carry.step(&game(outside, true, 0), None);
    carry.step(&game(outside, false, 100), None);
    // Walking back into the area does not move the bag or count the delivery.
    let seen = game(center, false, 100 + LOST_MS);
    let change = carry.step(&seen, None);
    assert_eq!(change, Some(CarryChange::PutDown));
    assert!(!carry.deliver(&seen, center, false, change, || None));
    assert!(matches!(carry.cargo(), Cargo::Dropped { pos, .. } if pos == outside));
    let next = seen.now_ms + PICK_UP_AGAIN_MS;
    assert_eq!(carry.step(&on_foot(outside, next), None), Some(CarryChange::PickedUp));

    let struck = hit(center, next + 1);
    let change = carry.step(&struck, None);
    assert_eq!(change, Some(CarryChange::Dropped));
    assert!(!carry.deliver(&struck, center, true, change, || Some(center)));
    assert!(matches!(carry.cargo(), Cargo::Dropped { .. }));
    assert!(!carry.deliver(&on_foot(center, next + 2), center, true, None, || Some(center)));
}

/// On foot, where the game itself has the player carry things.
fn game(pos: [f32; 3], holding: bool, now_ms: i32) -> Seen {
    Seen { holding: Some(holding), ..on_foot(pos, now_ms) }
}

#[test]
fn the_games_own_pickup_counts_at_once_and_standing_by_it_asks_for_one() {
    let mut carry = Carry::default();
    assert_eq!(carry.step(&game(COUNTER.pos, true, 0), Some(COUNTER)), Some(CarryChange::PickedUp));

    let mut carry = Carry::default();
    assert_eq!(carry.step(&game(COUNTER.pos, false, 0), Some(COUNTER)), None, "time to use the prompt");
    assert_eq!(carry.step(&game([90.0, 10.0, 5.0], false, 10), Some(COUNTER)), None);
    assert_eq!(carry.step(&game(COUNTER.pos, false, LINGER_MS), Some(COUNTER)), None, "came back");
    let later = 2 * LINGER_MS;
    assert_eq!(carry.step(&game(COUNTER.pos, false, later), Some(COUNTER)), Some(CarryChange::PickedUp));
    assert!(!carry.deliver(&game(COUNTER.pos, false, later), COUNTER.pos, true, None, || None), "not in hand yet");
    assert!(carry.deliver(&game(COUNTER.pos, true, later + 1), COUNTER.pos, true, None, || None));
}

#[test]
fn putting_it_down_in_the_game_leaves_it_there_but_a_glitch_or_mounting_does_not() {
    let start = || {
        let mut carry = Carry::default();
        let _ = carry.step(&game(COUNTER.pos, true, 0), Some(COUNTER));
        carry
    };
    let at = [30.0, 10.0, 5.0];
    let mut carry = start();
    assert_eq!(carry.step(&game(at, false, 10), None), None);
    assert_eq!(carry.step(&game(at, true, 20), None), None, "only a glitch");
    assert_eq!(carry.step(&game(at, false, 30), None), None);
    assert_eq!(carry.step(&game(at, false, 30 + LOST_MS), None), Some(CarryChange::PutDown));

    // Put down beside the car and driven off with.
    let mut carry = start();
    let _ = carry.step(&game(at, false, 10), None);
    let _ = carry.step(&game(at, false, 10 + LOST_MS), None);
    let on_bike = |x| Seen { on_foot: false, ..game([x, 10.0, 5.0], false, 4_000) };
    assert_eq!(carry.step(&on_bike(60.0), None), None, "too far off to take along");
    assert_eq!(carry.step(&on_bike(32.0), None), Some(CarryChange::PutAway));

    // Taken out again, it is not lost while the game is still picking it up.
    assert_eq!(carry.step(&game(at, false, 5_000), None), None);
    assert_eq!(carry.step(&game(at, false, 5_000 + STEADY_MS), None), Some(CarryChange::TakenOut));
    assert_eq!(carry.step(&game(at, false, 9_000), None), None);
}

#[test]
fn an_attack_is_a_drop_even_before_the_game_has_let_go() {
    let mut carry = Carry::default();
    let _ = carry.step(&game(COUNTER.pos, true, 0), Some(COUNTER));
    let struck = Seen { hit: true, ..game(COUNTER.pos, true, 100) };
    assert_eq!(carry.step(&struck, None), Some(CarryChange::Dropped));
    assert_eq!(carry.step(&game(COUNTER.pos, true, 120), None), None);
    assert!(!carry.is_with_player());
}

#[test]
fn a_spot_on_the_awning_is_not_at_the_restaurant() {
    // Taco Bomb on 23 Dec, and a customer's door that was fine.
    assert!(!is_on_level([-5248.1, 3513.3, 65.2], [-5252.1, 3513.2, 68.5]));
    assert!(is_on_level([-5248.1, 3513.3, 65.2], [-5250.2, 3516.1, 65.5]));
    assert!(is_on_level([-6536.2, 3608.6, 5.8], [-6536.3, 3609.3, 4.5]));
}

#[test]
fn without_a_till_the_box_is_a_step_or_two_from_where_the_player_came_in() {
    let door = [0.0, 0.0, 6.0];
    let spot = near_the_door(door, [10.0, 0.0, 5.0], Some).unwrap();
    assert_eq!(spot, [2.0, 0.0, 6.0], "towards the middle of the place");
    assert_eq!(near_the_door(door, door, Some), Some([0.0, 2.0, 6.0]));
    // The nearest standing room being on the roof, or beyond a wall, will not do.
    assert_eq!(near_the_door(door, [10.0, 0.0, 5.0], |at| Some([at[0], at[1], 9.3])), None);
    assert_eq!(near_the_door(door, [10.0, 0.0, 5.0], |_| Some([6.0, 0.0, 6.0])), None);
}

#[test]
fn the_box_goes_on_the_customers_side_of_the_till() {
    let till = [10.0, 10.0, 6.1];
    let near = |a: [f32; 3], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.01;
    // Everyone can stand on every side: the side the entrance is on wins.
    let anywhere = |at: [f32; 3]| Some(at);
    let spot = in_front_of_till(till, 0.0, [10.0, 2.0, 5.0], anywhere).unwrap();
    assert!(near(spot, [10.0, 8.7]), "{spot:?}");
    // The counter runs left and right of the till, and only its far side is open.
    let far_side = |at: [f32; 3]| (at[1] > 11.0).then_some(at);
    assert!(near(in_front_of_till(till, 0.0, [10.0, 2.0, 5.0], far_side).unwrap(), [10.0, 11.3]));
    // The nearest standing room being elsewhere, or on another floor, is no use.
    assert_eq!(in_front_of_till(till, 0.0, [10.0, 2.0, 5.0], |_| Some([10.0, 4.0, 5.0])), None);
    assert_eq!(in_front_of_till(till, 0.0, [10.0, 2.0, 5.0], |at| Some([at[0], at[1], 9.0])), None);
}
