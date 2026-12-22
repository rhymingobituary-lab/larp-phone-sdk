use larp_native::money::{MoneyJournal, ReconcileDecision};
use larp_native::save::SaveIdentity;
use larp_native::ui::ModNamespace;
use larp_walkin_dealers::catalog::{DealerCatalog, DealerId};
use larp_walkin_dealers::purchase::{BankBalance, BuyError, Purchase};

#[test]
fn purchase_enforces_funds_mission_model_delivery_and_save_generation() {
    let cat = DealerCatalog::default_leonida();
    let dealer = *cat.dealer(DealerId(1)).unwrap();
    let offer = cat.offer_by_hash(0xF061_C096_18DF_81F2).unwrap(); // Pfister Comet S2 ($195,000)
    let save1 = SaveIdentity { slot: 100, generation: 1 };
    let save2 = SaveIdentity { slot: 100, generation: 2 };

    let mut journal = MoneyJournal::new(ModNamespace::WalkInDealers);

    // Insufficient funds -> fails before debit/spawn.
    assert_eq!(
        Purchase::begin(&mut journal, save1, offer, &dealer, BankBalance(50_000), false, true, true),
        Err(BuyError::InsufficientFunds { balance: 50_000, required: offer.price })
    );

    // Mission active -> fails closed.
    assert_eq!(
        Purchase::begin(&mut journal, save1, offer, &dealer, BankBalance(500_000), true, true, true),
        Err(BuyError::MissionActive)
    );

    // Model not loaded -> fails closed.
    assert_eq!(
        Purchase::begin(&mut journal, save1, offer, &dealer, BankBalance(500_000), false, false, true),
        Err(BuyError::ModelUnavailable)
    );

    // Delivery pad occupied -> fails closed.
    assert_eq!(
        Purchase::begin(&mut journal, save1, offer, &dealer, BankBalance(500_000), false, true, false),
        Err(BuyError::DeliveryOccupied)
    );

    // Bank refuses debit (balance unchanged) -> MUST NEVER spawn vehicle.
    let mut spawned = false;
    let p_refused = Purchase::begin(&mut journal, save1, offer, &dealer, BankBalance(500_000), false, true, true).unwrap();
    let err = p_refused.commit(&mut journal, save1, |_| Some(500_000), |_, _, _| {
        spawned = true;
        Some(77)
    }).unwrap_err();
    assert_eq!(err, BuyError::BankRefused);
    assert!(!spawned);

    // Save load mid-purchase -> aborts cleanly without spawning.
    let p_reload = Purchase::begin(&mut journal, save1, offer, &dealer, BankBalance(500_000), false, true, true).unwrap();
    let err_reload = p_reload.commit(&mut journal, save2, |_| Some(500_000 - offer.price), |_, _, _| {
        spawned = true;
        Some(78)
    }).unwrap_err();
    assert_eq!(err_reload, BuyError::SaveGenerationChanged);
    assert!(!spawned);

    // Successful debit -> delivers once, registered to player at named showroom.
    let p_ok = Purchase::begin(&mut journal, save2, offer, &dealer, BankBalance(500_000), false, true, true).unwrap();
    let delivery = p_ok
        .commit(&mut journal, save2, |amt| Some(500_000 - amt), |hash, _, _| {
            assert_eq!(hash, offer.model_hash);
            Some(999)
        })
        .expect("valid purchase should deliver");
    assert_eq!(delivery.vehicle_handle, 999);
    assert_eq!(delivery.dealer_name, dealer.name_en);
    assert!(delivery.registered_to_player);

    // Reconcile after completion is idempotent.
    assert_eq!(journal.reconcile(save2, 500_000 - offer.price), ReconcileDecision::NoPending);

    // Showroom pickup applies the $1,000 discount cleanly.
    let p_showroom = Purchase::begin_with_mode(
        &mut journal,
        save2,
        offer,
        &dealer,
        larp_walkin_dealers::purchase::DeliveryMode::ShowroomPickup,
        BankBalance(500_000),
        false,
        true,
        true,
    )
    .unwrap();
    assert_eq!(p_showroom.paid_price, offer.price - 1_000);
    let d_showroom = p_showroom
        .commit(&mut journal, save2, |amt| Some(500_000 - amt), |_, _, _| Some(1000))
        .expect("showroom pickup should debit discounted amount");
    assert_eq!(d_showroom.paid_price, offer.price - 1_000);
}

#[test]
fn a_refused_payment_does_not_block_the_next_one() {
    let cat = DealerCatalog::default_leonida();
    let dealer = *cat.dealer(DealerId(1)).unwrap();
    let offer = cat.offer_by_hash(0xF061_C096_18DF_81F2).unwrap();
    let save = SaveIdentity { slot: 100, generation: 1 };
    let mut journal = MoneyJournal::new(ModNamespace::WalkInDealers);
    let mut buy = |pay: fn(u64) -> Option<u64>| {
        Purchase::begin(&mut journal, save, offer, &dealer, BankBalance(500_000), false, true, true)
            .and_then(|p| p.commit(&mut journal, save, pay, |_, _, _| Some(77)))
    };
    assert_eq!(buy(|_| None).unwrap_err(), BuyError::BankRefused);
    assert!(buy(|price| Some(500_000 - price)).is_ok());
}
