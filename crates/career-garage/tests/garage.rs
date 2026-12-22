use larp_career_garage::garage::{Garage, GarageError};
use larp_career_garage::showrooms::WATER_AND_AIR_CATALOG;
use larp_native::money::MoneyJournal;
use larp_native::save::SaveIdentity;
use larp_native::ui::ModNamespace;

#[test]
fn garage_buy_non_destructive_failed_retrieve_and_60_percent_resale() {
    let mut garage = Garage::new();
    let mut journal = MoneyJournal::new(ModNamespace::CareerGarage);
    let save = SaveIdentity { slot: 9, generation: 1 };
    let boat = WATER_AND_AIR_CATALOG[0]; // Airgator ($64,000)

    let stored = garage
        .purchase(&mut journal, save, boat, 200_000, false, |a| Some(200_000 - a))
        .unwrap();
    assert_eq!(garage.vehicles().len(), 1);

    // Failed spawn during retrieve MUST preserve the stored garage record!
    assert_eq!(garage.retrieve(stored.id, |_| None), Err(GarageError::SpawnFailed));
    assert_eq!(garage.vehicles().len(), 1);

    // Successful retrieve returns vehicle handle.
    assert_eq!(garage.retrieve(stored.id, |_| Some(333)), Ok(333));

    // Selling pays 60% of purchase price and removes from garage.
    let refund = garage
        .sell(&mut journal, save, stored.id, 136_000, false, |a| Some(136_000 + a))
        .unwrap();
    assert_eq!(refund, (boat.price * 60) / 100);
    assert!(garage.vehicles().is_empty());
}

#[test]
fn a_refused_payment_does_not_block_the_next_one() {
    let mut garage = Garage::new();
    let mut journal = MoneyJournal::new(ModNamespace::CareerGarage);
    let save = SaveIdentity { slot: 9, generation: 1 };
    let boat = WATER_AND_AIR_CATALOG[0];

    let refused = garage.purchase(&mut journal, save, boat, 200_000, false, |_| None);
    assert_eq!(refused, Err(GarageError::BankRefused));
    assert!(garage.vehicles().is_empty());
    let stored = garage
        .purchase(&mut journal, save, boat, 200_000, false, |a| Some(200_000 - a))
        .unwrap();

    assert_eq!(garage.sell(&mut journal, save, stored.id, 0, false, |_| None), Err(GarageError::BankRefused));
    assert_eq!(garage.vehicles().len(), 1);
    assert!(garage.sell(&mut journal, save, stored.id, 0, false, Some).is_ok());
}
