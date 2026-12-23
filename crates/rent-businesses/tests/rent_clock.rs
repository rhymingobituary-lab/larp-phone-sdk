use larp_native::money::MoneyJournal;
use larp_native::save::SaveIdentity;
use larp_native::ui::ModNamespace;
use larp_rent_businesses::catalog::{Catalog, PropertyId};
use larp_rent_businesses::ledger::Ledger;
use larp_rent_businesses::rent_clock::RentClock;

mod common;

#[test]
fn daily_rent_pays_once_per_day_handles_backwards_clock_and_skips_suspended_business() {
    let cat = common::test_catalog(2);
    let p1 = PropertyId(1);
    let p2 = PropertyId(2);
    let save = SaveIdentity { slot: 1, generation: 1 };
    let mut journal = MoneyJournal::new(ModNamespace::RentBusinesses);
    let mut ledger = Ledger::new();

    ledger.buy(&cat, &mut journal, save, p1, 1_000_000, false, |a| Some(1_000_000 - a)).unwrap();
    ledger.buy(&cat, &mut journal, save, p2, 1_000_000, false, |a| Some(1_000_000 - a)).unwrap();

    // First day initializes clock without retroactive payout.
    assert!(RentClock::advance(10, &cat, &mut ledger, None).is_empty());

    // Day 11 -> pays both p1 and p2 once.
    let day11 = RentClock::advance(11, &cat, &mut ledger, None);
    assert_eq!(day11.len(), 2);

    // Repeated midnight tick on Day 11 -> zero payout.
    assert!(RentClock::advance(11, &cat, &mut ledger, None).is_empty());

    // Clock moved backwards to Day 10 -> zero payout.
    assert!(RentClock::advance(10, &cat, &mut ledger, None).is_empty());

    // Day 12 with p1 under gang takeover -> only p2 pays rent.
    let day12 = RentClock::advance(12, &cat, &mut ledger, Some(p1));
    assert_eq!(day12.len(), 1);
    assert_eq!(day12[0].property_id, p2);
}

fn ledger_with_one_property(cat: &Catalog) -> Ledger {
    let save = SaveIdentity { slot: 1, generation: 1 };
    let mut journal = MoneyJournal::new(ModNamespace::RentBusinesses);
    let mut ledger = Ledger::new();
    ledger.buy(cat, &mut journal, save, PropertyId(1), 1_000_000, false, |a| Some(1_000_000 - a)).unwrap();
    ledger
}

#[test]
fn loading_an_earlier_save_pays_nothing_at_once_but_rent_resumes_the_next_day() {
    let cat = common::test_catalog(1);
    let mut ledger = ledger_with_one_property(&cat);
    RentClock::advance(20, &cat, &mut ledger, None);
    assert_eq!(RentClock::advance(21, &cat, &mut ledger, None).len(), 1);

    assert!(RentClock::advance(5, &cat, &mut ledger, None).is_empty());
    assert!(RentClock::advance(5, &cat, &mut ledger, None).is_empty());
    assert_eq!(RentClock::advance(6, &cat, &mut ledger, None).len(), 1);
}

#[test]
fn sleeping_through_midnight_changes_the_day_number() {
    use larp_rent_businesses::rent_clock::day_number;
    // The game counts months from 0.
    assert!(day_number(2026, 0, 31) < day_number(2026, 1, 1));
    assert!(day_number(2026, 11, 31) < day_number(2027, 0, 1));
    assert_eq!(day_number(2026, 3, 9), day_number(2026, 3, 9));
}
