use std::collections::HashSet;

use larp_native::money::MoneyJournal;
use larp_native::save::SaveIdentity;
use larp_native::ui::ModNamespace;
use larp_rent_businesses::catalog::{Catalog, Point, PropertyId, PropertyKind};
use larp_rent_businesses::ledger::{Ledger, LedgerError};
use larp_rent_businesses::rent_clock::RentClock;

mod common;

#[test]
fn imported_map_pin_is_purchasable_and_pays_its_catalog_rent() {
    if option_env!("LARP_RENT_CATALOG_SOURCE").is_none() {
        return;
    }
    let catalog = Catalog::default_leonida();
    let pin = Point::new(-6959.8, 467.8, 7.4);
    let id = PropertyId(10_001);
    let entry = catalog.get(id).unwrap();
    assert!(catalog.len() > 500);
    assert_eq!(entry.position, pin);
    assert_eq!(entry.location_label(), "Capri");
    assert_eq!(entry.kind, PropertyKind::Restaurant);
    assert_eq!((entry.price, entry.daily_rent), (180_000, 720));
    assert_eq!(catalog.near(pin, 25.0).first(), Some(&id));
    let sale = catalog.nearest_for_sale(pin, &HashSet::new(), 40);
    assert_eq!(sale.len(), 40);
    assert_eq!(sale[0], (id, 0.0));
    assert!(sale.windows(2).all(|pair| pair[0].1 <= pair[1].1));
    assert_eq!(
        catalog
            .all()
            .iter()
            .map(|entry| entry.id)
            .collect::<HashSet<_>>()
            .len(),
        catalog.len()
    );

    let save = SaveIdentity {
        slot: 1,
        generation: 1,
    };
    let mut journal = MoneyJournal::new(ModNamespace::RentBusinesses);
    let mut ledger = Ledger::new();
    let paid = ledger
        .buy(&catalog, &mut journal, save, id, 200_000, false, |amount| {
            Some(200_000 - amount)
        })
        .unwrap();
    assert_eq!(paid, 180_000);
    RentClock::advance(1, &catalog, &mut ledger, None);
    let rent = RentClock::advance(2, &catalog, &mut ledger, None);
    assert_eq!(rent.len(), 1);
    assert_eq!(rent[0].amount, 720);
}

#[test]
fn legacy_purchase_still_pays_and_can_be_sold_without_relisting_it() {
    let id = PropertyId(1);
    let save = SaveIdentity {
        slot: 1,
        generation: 1,
    };
    let mut journal = MoneyJournal::new(ModNamespace::RentBusinesses);
    let mut ledger = Ledger::new();
    ledger
        .buy(
            &common::test_catalog(1),
            &mut journal,
            save,
            id,
            200_000,
            false,
            |amount| Some(200_000 - amount),
        )
        .unwrap();

    let mut catalog = Catalog::default_leonida();
    catalog.restore_legacy_owned(&ledger.owned_ids());
    let legacy = catalog.get(id).unwrap();
    assert!(catalog.get(PropertyId(2)).is_none());
    assert!(!catalog.near(legacy.position, 25.0).contains(&id));
    RentClock::advance(1, &catalog, &mut ledger, None);
    assert_eq!(
        RentClock::advance(2, &catalog, &mut ledger, None)[0].amount,
        484
    );

    assert_eq!(
        ledger.sell(&mut journal, save, id, 0, false, Some).unwrap(),
        50_000
    );
    assert_eq!(
        ledger.buy(
            &catalog,
            &mut journal,
            save,
            id,
            200_000,
            false,
            |_| panic!("legacy debit")
        ),
        Err(LedgerError::UnknownProperty(id))
    );
}

#[test]
fn banks_are_excluded_from_sale() {
    let fixture = common::test_catalog(2);
    let mut entries = fixture.all().to_vec();
    entries[0].kind = PropertyKind::Bank;
    let catalog = Catalog::filter_eligible(entries);
    assert_eq!(catalog.len(), 1);
    assert!(catalog.get(PropertyId(1)).is_none());
}
