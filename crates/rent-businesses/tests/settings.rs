mod common;

use std::time::Duration;

use larp_native::input::{InputArbiter, InputTracker, KeyCode};
use larp_native::money::MoneyJournal;
use larp_native::save::SaveIdentity;
use larp_native::ui::ModNamespace;
use larp_rent_businesses::ledger::Ledger;
use larp_rent_businesses::phone::{PhoneAction, PhoneApp, PhonePage};
use larp_rent_businesses::rent_clock::RentClock;
use larp_rent_businesses::settings::{
    AppSettings, RaidDifficulty, RaidSettings, RaidTimer, RentModifier,
};
use larp_rent_businesses::takeover::{TakeoverAction, TakeoverManager};

#[test]
fn settings_tab_cycles_all_values_and_keeps_the_purchase_quote_in_sync() {
    let catalog = common::test_catalog(2);
    let ledger = Ledger::new();
    let listing = &catalog.all()[0];
    let mut arbiter = InputArbiter::new();
    let mut tracker = InputTracker::new();
    let mut phone = PhoneApp::new();
    assert!(phone.open(&mut arbiter));

    let mut press = |key: KeyCode| {
        tracker.sample(0);
        let mut input = tracker.sample(key.bit());
        phone.tick(
            &mut input,
            &mut arbiter,
            &catalog,
            &ledger,
            listing.position,
            None,
        )
    };

    let (frame, _) = press(KeyCode::Left);
    assert_eq!(
        frame.active_panel.unwrap().title,
        PhonePage::Settings.title()
    );
    for label in [
        "20 min", "30 min", "40 min", "50 min", "60 min", "Off", "10 min",
    ] {
        let (frame, action) = press(KeyCode::Space);
        assert!(matches!(action, PhoneAction::SettingsChanged { .. }));
        assert_eq!(
            frame.active_panel.unwrap().items[0].detail,
            format!("Time to defend | {label}")
        );
    }
    press(KeyCode::Down);
    for (count, level) in [(4, "Medium"), (6, "Hard"), (8, "Very Hard"), (2, "Base")] {
        let (frame, _) = press(KeyCode::Space);
        assert_eq!(
            frame.active_panel.unwrap().items[1].detail,
            format!("{count} raiders | {level}")
        );
    }
    press(KeyCode::Down);
    for label in ["1.25×", "1.5×", "0.5×", "0.75×"] {
        let (frame, _) = press(KeyCode::Space);
        assert_eq!(
            frame.active_panel.unwrap().items[2].detail,
            format!("Daily rent | {label}")
        );
    }

    let (frame, _) = press(KeyCode::Left);
    let panel = frame.active_panel.unwrap();
    assert_eq!(panel.title, PhonePage::ForSale.title());
    assert_eq!(
        panel.items[0].detail,
        "$100000 · $3000/day · 34d payback | Route"
    );
}

#[test]
fn saved_options_round_trip_and_off_blocks_new_raids() {
    let catalog = common::test_catalog(2);
    let business = catalog.all()[1].id;
    let mut raids = TakeoverManager::new();
    let mut settings = AppSettings {
        raids: RaidSettings {
            timer: RaidTimer::Off,
            difficulty: RaidDifficulty::VeryHard,
        },
        rent_modifier: RentModifier::ThreeQuarters,
    };

    assert_eq!(AppSettings::decode(&settings.encode()), Some(settings));
    assert_eq!(AppSettings::decode(&[1, 9, 2, 2]), None);
    raids.set_settings(settings.raids);
    assert!(raids.roll(1, &catalog, &[business], 0.0, 0).is_none());

    settings.raids.timer = RaidTimer::Sixty;
    raids.set_settings(settings.raids);
    let (raid, actions) = raids.roll(2, &catalog, &[business], 0.0, 0).unwrap();
    assert_eq!(raid.response_window, Duration::from_secs(3600));
    assert_eq!(
        actions,
        vec![TakeoverAction::SpawnPropertyGuards {
            property_id: business,
            count: 8
        }]
    );
}

#[test]
fn rent_modifier_changes_only_future_daily_payouts() {
    let catalog = common::test_catalog(1);
    let listing = &catalog.all()[0];
    let mut journal = MoneyJournal::new(ModNamespace::RentBusinesses);
    let mut ledger = Ledger::new();
    let id = SaveIdentity {
        slot: 1,
        generation: 1,
    };
    let purchase = ledger
        .buy(
            &catalog,
            &mut journal,
            id,
            listing.id,
            200_000,
            false,
            |cost| Some(200_000 - cost),
        )
        .unwrap();
    assert_eq!(purchase, 100_000);

    ledger.set_last_paid_day(4);
    ledger.record_rent_paid(listing.id, 4_000);
    let payments =
        RentClock::advance_with_modifier(5, &catalog, &mut ledger, None, RentModifier::OneAndHalf);
    assert_eq!(payments[0].amount, 6_000);
    assert_eq!(ledger.owned_list()[0].total_rent_collected, 4_000);
    assert!(
        RentClock::advance_with_modifier(5, &catalog, &mut ledger, None, RentModifier::Half,)
            .is_empty()
    );
}
