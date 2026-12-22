use larp_native::staging::{StagedVehicle, FIND_TIMEOUT_MS, SETTLE_MS};
use larp_native::native::EntityHandle;

const TAXI: EntityHandle = EntityHandle([0x10, 0x1]);
const OTHER_TAXI: EntityHandle = EntityHandle([0x20, 0x2]);

fn ready_taxi() -> StagedVehicle {
    let mut staged = StagedVehicle::default();
    staged.spawned(0, None);
    assert!(staged.found(TAXI, 0));
    assert_eq!(staged.settled(SETTLE_MS, true), Some(TAXI));
    staged
}

#[test]
fn the_first_vehicle_found_is_kept_when_another_comes_closer() {
    let mut staged = StagedVehicle::default();
    assert!(!staged.found(OTHER_TAXI, 0), "nothing has been spawned yet");

    staged.spawned(0, None);
    assert!(!staged.found(EntityHandle::ZERO, 0));
    assert!(staged.found(TAXI, 0));
    assert!(!staged.found(OTHER_TAXI, 1));
    assert_eq!(staged.handle(), Some(TAXI));
}

#[test]
fn a_vehicle_left_at_the_stand_by_an_earlier_shift_is_not_adopted() {
    let mut staged = StagedVehicle::default();
    staged.spawned(0, Some(OTHER_TAXI));
    assert!(!staged.found(OTHER_TAXI, 0));
    assert!(staged.found(TAXI, 1));
    assert_eq!(staged.handle(), Some(TAXI));
}

#[test]
fn finishing_touches_happen_once_and_only_after_the_vehicle_settles() {
    let mut staged = StagedVehicle::default();
    staged.spawned(0, None);
    staged.found(TAXI, 1_000);

    // Many script visits in the same instant must not count as settling time.
    for _ in 0..500 {
        assert_eq!(staged.settled(1_000, true), None);
    }
    assert_eq!(staged.settled(1_000 + SETTLE_MS - 1, true), None);
    assert_eq!(staged.settled(1_000 + SETTLE_MS, true), Some(TAXI));
    assert_eq!(staged.settled(1_000 + SETTLE_MS + 1, true), None);
}

#[test]
fn only_the_settled_staged_vehicle_can_be_boarded() {
    let mut staged = StagedVehicle::default();
    assert!(!staged.can_board(OTHER_TAXI), "not spawned yet");
    staged.spawned(0, None);
    assert!(!staged.can_board(OTHER_TAXI), "still looking for ours");
    staged.found(TAXI, 0);
    assert!(!staged.can_board(TAXI), "still settling");
    staged.settled(SETTLE_MS, true);
    assert!(staged.can_board(TAXI));
    assert!(!staged.can_board(OTHER_TAXI));
}

#[test]
fn a_vehicle_that_disappears_is_never_touched_again_and_any_match_can_be_boarded() {
    let mut settling = StagedVehicle::default();
    settling.spawned(0, None);
    settling.found(TAXI, 0);
    for mut staged in [settling, ready_taxi()] {
        assert_eq!(staged.settled(SETTLE_MS, false), None);
        assert_eq!(staged.handle(), None);
        assert_eq!(staged.settled(SETTLE_MS + 1, true), None);
        assert!(!staged.is_searching());
        assert!(staged.can_board(OTHER_TAXI));
    }
}

#[test]
fn a_vehicle_that_never_appears_is_reported_once_and_does_not_block_the_shift() {
    let mut staged = StagedVehicle::default();
    assert!(!staged.gave_up(FIND_TIMEOUT_MS * 2), "nothing was spawned yet");

    staged.spawned(1_000, None);
    assert!(!staged.gave_up(1_000 + FIND_TIMEOUT_MS - 1));
    assert!(staged.gave_up(1_000 + FIND_TIMEOUT_MS));
    assert!(!staged.gave_up(1_000 + FIND_TIMEOUT_MS + 1));
    assert!(!staged.found(TAXI, 1_000 + FIND_TIMEOUT_MS + 2));
    assert!(staged.can_board(TAXI));
}

#[test]
fn a_failed_spawn_is_reported_once_and_does_not_block_the_shift() {
    let mut staged = StagedVehicle::default();
    assert!(staged.spawn_failed());
    assert!(!staged.spawn_failed());
    assert!(staged.can_board(TAXI));
    assert!(!ready_taxi().spawn_failed(), "a vehicle we already have did not fail");
}

#[test]
fn reloading_a_save_abandons_the_search_instead_of_adopting_a_later_vehicle() {
    let mut staged = StagedVehicle::default();
    staged.spawned(900_000, None);
    // The game timer restarts from a lower value on reload.
    assert!(staged.gave_up(5_000));
    assert!(!staged.found(OTHER_TAXI, 5_001));
}

#[test]
fn every_vehicle_that_already_stood_there_is_ignored() {
    let new_taxi = EntityHandle([77, 1]);
    let mut staged = StagedVehicle::default();
    staged.spawned(0, vec![TAXI, OTHER_TAXI]);
    assert!(!staged.found(TAXI, 1));
    assert!(!staged.found(OTHER_TAXI, 1));
    assert!(staged.found(new_taxi, 1));
    assert_eq!(staged.handle(), Some(new_taxi));
}
