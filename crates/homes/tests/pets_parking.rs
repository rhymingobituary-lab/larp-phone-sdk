use larp_homes::catalog::{GarageId, HomeId, SpaceId};
use larp_homes::parking::{ParkedVehicle, Parking, ParkingError};
use larp_homes::pets::{AnimalKind, Farm, PetError, PetKind, Pets};

#[test]
fn parking_preserves_records_on_failed_delivery_and_pets_farm_enforce_rules() {
    let mut parking = Parking::new();
    let car = ParkedVehicle {
        vehicle_id: 1,
        model_hash: 0xF061_C096_18DF_81F2,
        display_name: "Pfister Comet S2".into(),
    };

    // Wrong space for garage is rejected.
    assert_eq!(
        parking.reserve(GarageId(1), SpaceId(22), car.clone()),
        Err(ParkingError::InvalidSpaceForGarage)
    );

    // Valid reservation + failed delivery preserves record.
    parking.reserve(GarageId(1), SpaceId(1), car).unwrap();
    assert_eq!(parking.deliver(SpaceId(1), |_| None), Err(ParkingError::DeliveryFailed));
    assert!(parking.get(SpaceId(1)).is_some());
    assert_eq!(parking.deliver(SpaceId(1), |_| Some(888)), Ok(888));

    // Pets: strictly one at a time, rehome allows adopting another.
    let mut pets = Pets::new();
    pets.adopt(PetKind::Dog, HomeId(2)).unwrap();
    assert_eq!(pets.adopt(PetKind::Cat, HomeId(2)), Err(PetError::AlreadyHavePet));
    pets.rehome().unwrap();
    pets.adopt(PetKind::Cat, HomeId(2)).unwrap();

    // Farm animals: yard eligibility enforced (HomeId(1) has no yard; HomeId(10) has yard).
    let mut farm = Farm::new();
    assert_eq!(farm.place(AnimalKind::Chicken, HomeId(1)), Err(PetError::HomeHasNoYard));
    farm.place(AnimalKind::Cow, HomeId(10)).unwrap();
    assert_eq!(farm.animal_at(HomeId(10)), Some(AnimalKind::Cow));
}
