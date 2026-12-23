use larp_career_garage::park_up::ParkUp;

const DROPOFF: [f32; 3] = [0.0, 0.0, 5.0];
const SPACE: [f32; 3] = [60.0, 0.0, 5.0];

#[test]
fn the_fare_is_paid_once_the_taxi_is_parked_and_not_beside_the_passenger() {
    let mut park = ParkUp::new(DROPOFF, 1_000);
    assert!(!park.may_be_paid(Some(DROPOFF), 2_000), "still looking for a space");
    park.found(SPACE);
    assert!(!park.may_be_paid(Some(DROPOFF), 60_000));
    assert!(!park.may_be_paid(Some([45.0, 0.0, 5.0]), 60_000));
    assert!(park.may_be_paid(Some([54.0, 3.0, 5.0]), 60_000), "near enough");
}

#[test]
fn nobody_goes_unpaid_for_want_of_a_space_or_a_taxi() {
    let park = ParkUp::new(DROPOFF, 1_000);
    assert!(!park.may_use_roadside(5_000) && park.may_use_roadside(7_000));
    assert!(!park.is_anywhere_fine(20_000) && park.is_anywhere_fine(21_000));
    assert!(park.may_be_paid(Some(DROPOFF), 21_000));
    assert!(park.may_be_paid(None, 2_000), "wrecked or gone");
}

#[test]
fn another_place_is_looked_for_when_someone_takes_it() {
    let mut park = ParkUp::new(DROPOFF, 1_000);
    park.found(SPACE);
    park.lost(50_000);
    assert!(park.is_looking() && !park.may_use_roadside(51_000));
    assert!(!park.may_be_paid(Some(SPACE), 51_000));
    park.found([0.0, 80.0, 5.0]);
    assert!(park.is_parked([0.0, 78.0, 5.0]) && !park.is_parked(SPACE));
}
