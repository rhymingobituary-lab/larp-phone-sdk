use std::collections::BTreeMap;

use larp_native::money::MoneyJournal;
use larp_native::save::StoryBlobLedger;
use larp_native::ui::ModNamespace;
use larp_rent_businesses::catalog::{Catalog, PropertyId};
use larp_rent_businesses::ledger::{Ledger, LedgerError};

#[test]
fn buy_sell_and_per_story_slot_rollback_work_transactionally() {
    let cat = Catalog::default_leonida();
    let prop_id = PropertyId(1);
    let price = cat.price(prop_id).unwrap();

    let mut story_blobs = StoryBlobLedger::new();
    let slot1 = story_blobs
        .on_story_loaded("SARC0001", 1_000, BTreeMap::new())
        .unwrap();

    let mut journal = MoneyJournal::new(ModNamespace::RentBusinesses);
    let mut ledger = Ledger::load_from_story_save(&story_blobs).unwrap();

    // Interrupted/refused debit must not grant free property.
    let err = ledger
        .buy(&cat, &mut journal, slot1, prop_id, 500_000, false, |_| Some(500_000))
        .unwrap_err();
    assert_eq!(err, LedgerError::BankRefused);
    assert!(!ledger.is_owned(prop_id));

    // Valid purchase records ownership and saves into SARC0001 story blob.
    let paid = ledger
        .buy(&cat, &mut journal, slot1, prop_id, 500_000, false, |amt| Some(500_000 - amt))
        .unwrap();
    assert_eq!(paid, price);
    assert!(ledger.is_owned(prop_id));
    ledger.save_to_story_save(&mut story_blobs, slot1).unwrap();

    // Loading older/other slot SARC0002 restores empty ownership (does not leak Slot 1).
    let slot2 = story_blobs
        .on_story_loaded("SARC0002", 2_000, BTreeMap::new())
        .unwrap();
    let ledger2 = Ledger::load_from_story_save(&story_blobs).unwrap();
    assert!(!ledger2.is_owned(prop_id));
    assert_ne!(slot1, slot2);

    // Half-price sale credits exact 50% and removes ownership.
    let mut slot1_ledger = Ledger::decode(&ledger.encode()).unwrap();
    let mut j2 = MoneyJournal::new(ModNamespace::RentBusinesses);
    let refund = slot1_ledger
        .sell(&mut j2, slot1, prop_id, 100_000, false, |amt| Some(100_000 + amt))
        .unwrap();
    assert_eq!(refund, price / 2);
    assert!(!slot1_ledger.is_owned(prop_id));
}

#[test]
fn a_refused_payment_does_not_block_the_next_one() {
    let cat = Catalog::default_leonida();
    let id = PropertyId(1);
    let save = larp_native::save::SaveIdentity { slot: 1, generation: 1 };
    let mut journal = MoneyJournal::new(ModNamespace::RentBusinesses);
    let mut ledger = Ledger::new();

    let refused = ledger.buy(&cat, &mut journal, save, id, 500_000, false, |_| None);
    assert_eq!(refused, Err(LedgerError::BankRefused));
    assert!(!ledger.is_owned(id));
    assert!(ledger.buy(&cat, &mut journal, save, id, 500_000, false, |a| Some(500_000 - a)).is_ok());

    assert_eq!(ledger.sell(&mut journal, save, id, 0, false, |_| None), Err(LedgerError::BankRefused));
    assert!(ledger.is_owned(id));
    assert!(ledger.sell(&mut journal, save, id, 0, false, Some).is_ok());
}
