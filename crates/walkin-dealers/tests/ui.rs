use larp_native::hook::OwnedTickHub;
use larp_native::input::{InputArbiter, InputTracker, KeyCode};
use larp_native::notify::fits_on_card;
use larp_walkin_dealers::purchase::{BuyError, DeliveryMode};
use larp_native::profile;
use larp_native::save::SaveIdentity;
use larp_native::tick::{GameContext, ScriptContextProof, TickRegistration};
use larp_native::ui::ModNamespace;
use larp_walkin_dealers::catalog::{DealerCatalog, DealerId, Point};
use larp_walkin_dealers::map::MapMarkers;
use larp_walkin_dealers::purchase::BankBalance;
use larp_walkin_dealers::stands::ObservedVehicle;
use larp_walkin_dealers::ui::{Language, UiState};
use larp_walkin_dealers::{showroom_input, DealersMod};

#[test]
fn every_dealer_message_fits_on_the_phone_card() {
    let too_poor = BuyError::InsufficientFunds { balance: 0, required: 9_999_999 };
    for lang in [Language::En, Language::De] {
        let mut texts: Vec<String> = [&too_poor, &BuyError::DeliveryOccupied, &BuyError::MissionActive]
            .map(|e| UiState::error_toast(e, lang))
            .into();
        for dealer in DealerCatalog::default_leonida().dealers() {
            let name = if lang == Language::En { dealer.name_en } else { dealer.name_de };
            texts.push(UiState::delivery_toast("'19 Bravado Buffalo", name, lang));
            texts.push(UiState::delivery_toast_for_mode("x", name, DeliveryMode::DeliverLocally, lang));
        }
        for text in texts {
            assert!(fits_on_card(&text), "cut off: {text}");
        }
    }
}

#[test]
fn supports_english_german_ui_and_map_marker_lifecycle() {
    let cat = DealerCatalog::default_leonida();
    let dealer = *cat.dealer(DealerId(1)).unwrap();
    let offer = cat.offer_by_hash(0x4892_BE1F_9E76_DE37).unwrap(); // Bravado Banshee

    let en = UiState::present_stand_prompt(&dealer, &offer, Language::En);
    let de = UiState::present_stand_prompt(&dealer, &offer, Language::De);
    assert!(en.prompts[0].text.contains("seats"));
    assert!(de.prompts[0].text.contains("Sitze"));

    let en_toast = UiState::delivery_toast(offer.display_name, dealer.name_en, Language::En);
    let de_toast = UiState::delivery_toast(offer.display_name, dealer.name_de, Language::De);
    assert!(en_toast.contains(dealer.name_en));
    assert!(en_toast.contains("My Garage"));
    assert!(!en_toast.contains("Pay 'n' Spray"));
    assert!(de_toast.contains("Meine Garage"));

    let mut markers = MapMarkers::new();
    let mut next_handle = 100i32;
    let added = markers.ensure_all(&cat, |_, _| {
        next_handle += 1;
        Some(next_handle)
    });
    assert_eq!(added, cat.dealers().len());
    // Calling ensure_all again creates zero duplicates.
    assert_eq!(markers.ensure_all(&cat, |_, _| Some(999)), 0);

    let mut removed = Vec::new();
    let cleared = markers.clear(|h| removed.push(h));
    assert_eq!(cleared, cat.dealers().len());
    assert_eq!(markers.count(), 0);
}

#[test]
fn held_confirm_key_charges_once_and_respects_other_mod_focus() {
    static CAPTURED_CTX: std::sync::Mutex<Option<GameContext>> = std::sync::Mutex::new(None);
    fn capture(ctx: GameContext) {
        *CAPTURED_CTX.lock().unwrap() = Some(ctx);
    }

    let hub = OwnedTickHub::new(profile::RVA_SCRIPT_TICK);
    let _reg = TickRegistration::attach_to_hub(&hub, capture).unwrap();
    hub.dispatch_visit(
        ScriptContextProof {
            script_thread_addr: 0x3000,
            vm_state: 1,
            frame_stack_valid: true,
            tls_valid: true,
        },
        1_000,
        |_| {},
    );
    let ctx = CAPTURED_CTX.lock().unwrap().take().unwrap();

    let mut dealers = DealersMod::new(Language::En);
    let mut tracker = InputTracker::new();
    let mut arbiter = InputArbiter::new();
    let save = SaveIdentity { slot: 7, generation: 1 };
    let player_pos = Point::new(-6406.0, 2615.1, 17.1);
    let observed = [ObservedVehicle {
        handle: 55,
        model_hash: 0x4892_BE1F_9E76_DE37, // Banshee ($115,000)
        position: Point::new(-6405.0, 2615.1, 17.1),
        speed_mps: 0.0,
        has_driver: false,
    }];

    // Frame 1: CareerGarage holds modal focus -> WalkInDealers MUST NOT consume E or buy.
    assert!(arbiter.acquire_focus(ModNamespace::CareerGarage));
    let mut snap1 = tracker.sample(KeyCode::InteractE.bit());
    let mut debit_calls = 0u32;
    let r1 = dealers.tick(
        ctx,
        &mut snap1,
        &mut arbiter,
        save,
        player_pos,
        &observed,
        BankBalance(300_000),
        false,
        true,
        true,
        |amt| {
            debit_calls += 1;
            Some(300_000 - amt)
        },
        |_, _, _| Some(1),
    );
    assert!(r1.delivery.is_none());
    assert_eq!(debit_calls, 0);

    // Frame 2: Release focus, release key.
    arbiter.release_focus(ModNamespace::CareerGarage);
    let _ = tracker.sample(0);

    // Exercise the game tick's input gate with no focus tag, as when the standalone phone app
    // owns the glass. The tracker still sees each held key when the phone is put away.
    for key in [KeyCode::Enter, KeyCode::Space, KeyCode::PadConfirmA, KeyCode::InteractE] {
        for phone_open in [true, false] {
            let mut input = showroom_input(tracker.sample(key.bit()), phone_open, false);
            let report = dealers.tick(
                ctx, &mut input, &mut arbiter, save, player_pos, &observed, BankBalance(300_000),
                false, true, true,
                |_| panic!("showroom debited on {key:?} while the phone owned the press"),
                |_, _, _| panic!("showroom spawned a car from the phone press"),
            );
            assert!(report.delivery.is_none(), "{key:?}");
        }
        let _ = tracker.sample(0);
    }

    let mut phone_catalog = showroom_input(tracker.sample(KeyCode::PadConfirmA.bit()), true, true);
    assert!(phone_catalog.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadConfirmA));
    let _ = tracker.sample(0);

    // Frame 3: Press E -> buys ONCE.
    let mut snap3 = tracker.sample(KeyCode::InteractE.bit());
    let r3 = dealers.tick(
        ctx,
        &mut snap3,
        &mut arbiter,
        save,
        player_pos,
        &observed,
        BankBalance(300_000),
        false,
        true,
        true,
        |amt| {
            debit_calls += 1;
            Some(300_000 - amt)
        },
        |_, _, _| Some(2),
    );
    assert!(r3.delivery.is_some());
    assert_eq!(debit_calls, 1);

    // Frame 4: E still held -> MUST NOT charge a second time.
    let mut snap4 = tracker.sample(KeyCode::InteractE.bit());
    let r4 = dealers.tick(
        ctx,
        &mut snap4,
        &mut arbiter,
        save,
        player_pos,
        &observed,
        BankBalance(185_000),
        false,
        true,
        true,
        |amt| {
            debit_calls += 1;
            Some(185_000 - amt)
        },
        |_, _, _| Some(3),
    );
    assert!(r4.delivery.is_none());
    assert_eq!(debit_calls, 1);
}

#[test]
fn boats_and_aircraft_are_on_sale_with_what_they_need_to_be_delivered() {
    use larp_native::parking::Craft;
    use larp_walkin_dealers::catalog::{craft_of, BOATS_AND_AIRCRAFT, VERIFIED_VEHICLES};
    let panel = UiState::boats_and_aircraft(BOATS_AND_AIRCRAFT, 99);
    assert_eq!(panel.items.len(), BOATS_AND_AIRCRAFT.len());
    assert_eq!(panel.selected_index, BOATS_AND_AIRCRAFT.len() - 1);
    let none = UiState::boats_and_aircraft(&[], 3);
    assert!(none.items.len() == 1 && !none.items[0].enabled, "says so when the game has none");
    assert!(panel.items.iter().all(|item| !item.detail.contains("seats") && !item.detail.contains("mph")));
    assert!(BOATS_AND_AIRCRAFT.iter().all(|offer| craft_of(offer.model_hash).is_some() && offer.price > 0));
    let of = |name: &str| craft_of(BOATS_AND_AIRCRAFT.iter().find(|o| o.model_name == name).unwrap().model_hash);
    assert_eq!([of("fortune"), of("buzzard"), of("dodo")], [Craft::Boat, Craft::Helicopter, Craft::Plane].map(Some));
    // Cars go to a parking space.
    assert!(VERIFIED_VEHICLES.iter().all(|offer| craft_of(offer.model_hash).is_none()));
}
