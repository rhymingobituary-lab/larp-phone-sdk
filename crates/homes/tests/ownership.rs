use std::fs;

use larp_homes::catalog::{HomeId, PropertyCatalog, PropertyRef};
use larp_homes::ownership::{Ownership, OwnershipError};
use larp_homes::payment::{Payment, RecoveryDecision};
use larp_native::money::{MoneyJournal, TxKind};
use larp_native::save::{SaveIdentity, SidecarStore, StoreError};
use larp_native::ui::ModNamespace;

#[test]
fn ownership_and_payment_recovery_prevent_double_charge_and_free_homes() {
    let home = PropertyRef::Home(HomeId(2));
    let price = PropertyCatalog::price(home).unwrap();
    let save = SaveIdentity { slot: 77, generation: 1 };
    let mut journal = MoneyJournal::new(ModNamespace::Homes);
    let mut own = Ownership::new();

    // Changed price is rejected.
    assert_eq!(
        own.buy(home, 1, price + 1, save, &mut journal, 500_000, false, |a| Some(500_000 - a)),
        Err(OwnershipError::PriceChanged { expected: price + 1, actual: price })
    );

    // Valid purchase + duplicate rejection.
    assert_eq!(
        own.buy(home, 1, price, save, &mut journal, 500_000, false, |a| Some(500_000 - a)),
        Ok(price)
    );
    assert_eq!(
        own.buy(home, 1, price, save, &mut journal, 500_000, false, |a| Some(500_000 - a)),
        Err(OwnershipError::AlreadyOwned)
    );

    // Atomic sidecar save/load and corruption detection.
    let dir = std::env::temp_dir().join(format!("larp_homes_own_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let store = SidecarStore::new(&dir);
    own.save(&store, save, save).unwrap();
    let loaded = Ownership::load(&store, save).unwrap();
    assert_eq!(loaded, own);

    let path = store.record_path(ModNamespace::Homes, save.slot, "ownership");
    fs::write(&path, b"corrupted").unwrap();
    assert_eq!(
        Ownership::load(&store, save),
        Err(OwnershipError::Store(StoreError::CorruptRecord))
    );
    let _ = fs::remove_dir_all(&dir);

    // Payment recovery in both directions + ambiguous manual review.
    let mut j = MoneyJournal::new(ModNamespace::Homes);
    let tx1 = j.begin(save, TxKind::Debit { amount: 100_000 }, 300_000, false, "home:1").unwrap();
    assert_eq!(
        Payment::reconcile(&mut j, save, 200_000),
        RecoveryDecision::GrantOwned { tx_id: tx1.tx_id, item_ref: "home:1".into() }
    );

    let tx2 = j.begin(save, TxKind::Debit { amount: 100_000 }, 200_000, false, "home:3").unwrap();
    assert_eq!(
        Payment::reconcile(&mut j, save, 200_000),
        RecoveryDecision::CancelUncharged { tx_id: tx2.tx_id, item_ref: "home:3".into() }
    );

    let tx3 = j.begin(save, TxKind::Debit { amount: 100_000 }, 200_000, false, "home:4").unwrap();
    assert_eq!(
        Payment::reconcile(&mut j, save, 155_000),
        RecoveryDecision::RequireManualReview {
            tx_id: tx3.tx_id,
            expected_after: 100_000,
            observed: 155_000,
        }
    );
}

#[test]
fn a_refused_payment_does_not_block_the_next_one() {
    let home = PropertyRef::Home(HomeId(2));
    let price = PropertyCatalog::price(home).unwrap();
    let save = SaveIdentity { slot: 77, generation: 1 };
    let mut journal = MoneyJournal::new(ModNamespace::Homes);
    let mut own = Ownership::new();

    let refused = own.buy(home, 0, price, save, &mut journal, 500_000, false, |_| None);
    assert_eq!(refused, Err(OwnershipError::BankRefused));
    assert!(!own.is_owned(home));
    assert_eq!(own.buy(home, 0, price, save, &mut journal, 500_000, false, |a| Some(500_000 - a)), Ok(price));

    assert_eq!(own.sell(home, save, &mut journal, 0, false, |_| None), Err(OwnershipError::BankRefused));
    assert!(own.is_owned(home));
    assert!(own.sell(home, save, &mut journal, 0, false, Some).is_ok());
}
