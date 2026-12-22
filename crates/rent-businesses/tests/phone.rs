use larp_native::input::{InputArbiter, InputTracker, KeyCode};
use larp_rent_businesses::catalog::Catalog;
use larp_rent_businesses::ledger::Ledger;
use larp_rent_businesses::phone::{PhoneAction, PhoneApp, PhonePage};

#[test]
fn phone_app_navigates_three_pages_and_requires_two_step_buy_confirmation() {
    let cat = Catalog::default_leonida();
    let ledger = Ledger::new();
    let first = &cat.all()[0];

    let mut arbiter = InputArbiter::new();
    let mut tracker = InputTracker::new();
    let mut phone = PhoneApp::new();
    assert!(phone.open(&mut arbiter));
    assert_eq!(phone.page, PhonePage::Mine);

    // Switch right to Here page while standing at first property.
    let mut s1 = tracker.sample(KeyCode::Right.bit());
    let (frame1, act1) = phone.tick(&mut s1, &mut arbiter, &cat, &ledger, first.position, None);
    assert_eq!(phone.page, PhonePage::Here);
    assert_eq!(act1, PhoneAction::None);
    assert!(!frame1.active_panel.unwrap().items.is_empty());

    // First Enter arms confirmation (does not buy immediately).
    let _ = tracker.sample(0);
    let mut s2 = tracker.sample(KeyCode::Enter.bit());
    let (_, act2) = phone.tick(&mut s2, &mut arbiter, &cat, &ledger, first.position, None);
    assert_eq!(act2, PhoneAction::None);

    // Second Enter confirms purchase.
    let _ = tracker.sample(0);
    let mut s3 = tracker.sample(KeyCode::Enter.bit());
    let (_, act3) = phone.tick(&mut s3, &mut arbiter, &cat, &ledger, first.position, None);
    assert_eq!(act3, PhoneAction::BuyConfirmed(first.id));

    // Switch right to ForSale page -> lists 40 nearest properties.
    let _ = tracker.sample(0);
    let mut s4 = tracker.sample(KeyCode::Right.bit());
    let (frame4, _) = phone.tick(&mut s4, &mut arbiter, &cat, &ledger, first.position, None);
    assert_eq!(phone.page, PhonePage::ForSale);
    assert_eq!(frame4.active_panel.unwrap().items.len(), 40);
}
