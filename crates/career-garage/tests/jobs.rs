use larp_career_garage::jobs::JobKind;
use larp_career_garage::jobs::car_delivery::CAR_DELIVERY_ORDERS;
use larp_career_garage::jobs::mail::MAIL_ROUNDS;
use larp_career_garage::jobs::food::FOOD_ORDERS;
use larp_career_garage::jobs::taxi::TAXI_ORDERS;
use larp_career_garage::jobs::truck::TRUCK_HAULS;
use larp_native::notify::fits_on_card;
use larp_career_garage::messages;
use larp_career_garage::pay::Pay;
use larp_career_garage::venues::{
    vehicle_spec_for, CAR_DELIVERY_VENUES, MAIL_VENUES, FOOD_VENUES, TAXI_VENUES, TRUCK_VENUES,
};
use larp_career_garage::CareerMod;
use larp_career_garage::shift::{
    JobAction, JobEvent, SavedCharacterAppearance, Shift, ShiftError, ShiftStage,
};

#[test]
fn all_five_jobs_run_complete_cycles_preserve_death_order_and_restore_outfit() {
    let saved = SavedCharacterAppearance {
        character_id: 1,
        outfit_snapshot: "casual_vice_01".into(),
    };

    // 1. Taxi: pickup -> death keeps same order -> drop-off pays -> end shift restores outfit & stops payouts.
    let (mut taxi, init) = Shift::start(JobKind::Taxi, saved.clone(), 100, false).unwrap();
    assert!(init.iter().any(|a| matches!(a, JobAction::EquipOutfit("outfit_taxi_driver"))));
    assert!(init.iter().any(|a| matches!(a, JobAction::SpawnCompanyVehicle(_))));

    let a_pick = taxi.event(JobEvent::ArrivedPickup { game_time_secs: 120 });
    assert!(matches!(a_pick[0], JobAction::SetRoute { .. }));
    let target_before_death = taxi.active_target;

    // Death keeps exact same order/destination without paying or duplicating customer.
    let a_dead = taxi.event(JobEvent::PlayerDied);
    assert_eq!(
        a_dead,
        vec![JobAction::PreserveActiveOrderAfterDeath { target: target_before_death }]
    );
    assert_eq!(taxi.active_target, target_before_death);

    // Drop-off, then getting out of the taxi, pays and ends the job.
    let a_drop = taxi.event(JobEvent::CompletedStopOrDropoff { game_time_secs: 200 });
    assert_eq!(a_drop, vec![JobAction::ParkAndGetOut]);
    let a_done = taxi.event(JobEvent::LeftWorkVehicle);
    assert_eq!(a_done[0], JobAction::PayShift { job: JobKind::Taxi, on_time_stops: 1, late_stops: 0 });

    assert!(a_done.contains(&JobAction::CleanupShiftEntities));
    assert_eq!(taxi.stage, ShiftStage::Ended);

    // Ending shift restores saved outfit and stops all further payouts.
    let restore = taxi.end();
    assert_eq!(restore.saved_appearance, saved);
    assert_eq!(taxi.stage, ShiftStage::Ended);
    assert!(taxi.event(JobEvent::CompletedStopOrDropoff { game_time_secs: 250 }).is_empty());

    // 2. Mail: nothing is paid at the stops; all four are paid together at the end.
    let (mut mail, _) = Shift::start(JobKind::Mail, saved.clone(), 0, false).unwrap();
    for (stop, at) in [20, 40, 9_000, 9_001].into_iter().enumerate() {
        let evs = mail.event(JobEvent::CompletedStopOrDropoff { game_time_secs: at });
        assert!(!evs.iter().any(|a| matches!(a, JobAction::PayShift { .. })), "paid at stop {stop}");
    }
    let done = mail.event(JobEvent::LeftWorkVehicle);
    assert_eq!(done[0], JobAction::PayShift { job: JobKind::Mail, on_time_stops: 2, late_stops: 2 });

    // 3. Food, Truck, CarDelivery: start, change destination, pickup, late delivery.
    for job in [JobKind::Food, JobKind::Truck, JobKind::CarDelivery] {
        let (mut s, _) = Shift::start(job, saved.clone(), 0, false).unwrap();
        let before = s.active_target;
        let _ = s.event(JobEvent::ChangeDestination);
        // Another order of the same restaurant, for food: the customer is the one that changes.
        if job != JobKind::Food {
            assert_ne!(s.active_target, before);
        }
        let _ = s.event(JobEvent::ArrivedPickup { game_time_secs: 30 });
        let parked_next = s.event(JobEvent::CompletedStopOrDropoff { game_time_secs: 9_999 });
        assert_eq!(parked_next, [JobAction::ParkAndGetOut], "{job:?}");
        assert_eq!(s.stage, ShiftStage::Returning);
        let late = s.event(JobEvent::LeftWorkVehicle);
        assert_eq!(late[0], JobAction::PayShift { job, on_time_stops: 0, late_stops: 1 });
    }
}

#[test]
fn finishing_a_job_never_hands_out_another() {
    let saved = SavedCharacterAppearance { character_id: 1, outfit_snapshot: "casual_vice_01".into() };
    for job in JobKind::ALL {
        let (mut shift, _) = Shift::start(job, saved.clone(), 0, false).unwrap();
        let _ = shift.event(JobEvent::ArrivedPickup { game_time_secs: 10 });
        let stops = if job == JobKind::Mail { 4 } else { 1 };
        let mut last = Vec::new();
        for _ in 0..stops {
            // Getting out before the last stop pays nothing.
            assert!(shift.event(JobEvent::LeftWorkVehicle).is_empty(), "{job:?} paid early");
            last = shift.event(JobEvent::CompletedStopOrDropoff { game_time_secs: 20 });
        }
        assert_eq!(shift.stage, ShiftStage::Returning, "{job:?}");
        assert!(!last.iter().any(|a| matches!(a, JobAction::SetRoute { .. })), "{job:?} set a new route");
        // Arriving again, or dying, while still to get out neither pays nor ends the job.
        assert!(shift.event(JobEvent::CompletedStopOrDropoff { game_time_secs: 21 }).is_empty());
        let died = shift.event(JobEvent::PlayerDied);
        assert!(matches!(died[..], [JobAction::PreserveActiveOrderAfterDeath { .. }]));
        assert_eq!(shift.stage, ShiftStage::Returning, "{job:?}");
        last = shift.event(JobEvent::LeftWorkVehicle);
        assert_eq!(shift.stage, ShiftStage::Ended, "{job:?}");
        assert!(matches!(last[0], JobAction::PayShift { .. }));
        assert!(last.contains(&JobAction::CleanupShiftEntities));
        assert!(shift.event(JobEvent::LeftWorkVehicle).is_empty(), "{job:?} paid twice");
        assert!(last.contains(&JobAction::RestoreOutfit(saved.clone())));
    }
}

#[test]
fn a_mission_or_ending_early_while_returning_pays_nothing() {
    let saved = SavedCharacterAppearance { character_id: 1, outfit_snapshot: "casual_vice_01".into() };
    let (mut shift, _) = Shift::start(JobKind::Taxi, saved, 0, false).unwrap();
    let _ = shift.event(JobEvent::ArrivedPickup { game_time_secs: 1 });
    let _ = shift.event(JobEvent::CompletedStopOrDropoff { game_time_secs: 2 });
    let ended = shift.event(JobEvent::MissionEntered);
    assert!(!ended.iter().any(|a| matches!(a, JobAction::PayShift { .. })));
    assert!(shift.event(JobEvent::LeftWorkVehicle).is_empty());
}

#[test]
fn pay_for_a_shift_is_the_sum_of_its_stops() {
    let one = |on_time| Pay::for_completion(320, 3, on_time, 1.5);
    assert_eq!(Pay::for_shift(320, 3, 3, 1, 1.5), 3 * one(true) + one(false));
}

#[test]
fn only_one_job_at_a_time_and_a_finished_shift_is_dropped() {
    let mut career = CareerMod::new();
    let at = [0.0, 0.0, 0.0];
    assert!(career.start_shift(JobKind::Food, 0, false, at).is_ok());
    assert_eq!(career.menu.active_job, Some(JobKind::Food));
    assert_eq!(
        career.start_shift(JobKind::Taxi, 1, false, at),
        Err(ShiftError::AlreadyOnShift(JobKind::Food))
    );

    let shift = career.active_shift.as_mut().unwrap();
    let _ = shift.event(JobEvent::ArrivedPickup { game_time_secs: 1 });
    let _ = shift.event(JobEvent::CompletedStopOrDropoff { game_time_secs: 2 });
    career.sync_shift();
    assert_eq!(career.menu.active_job, Some(JobKind::Food), "still on the job until paid");

    let _ = career.active_shift.as_mut().unwrap().event(JobEvent::LeftWorkVehicle);
    career.sync_shift();
    assert!(career.active_shift.is_none());
    assert_eq!(career.menu.active_job, None);
}

#[test]
fn job_messages_fit_on_the_phone_card() {
    let saved = SavedCharacterAppearance { character_id: 1, outfit_snapshot: "casual_vice_01".into() };
    // Start next to each stop in turn, so that every order comes up.
    let stops = TAXI_ORDERS.iter().map(|o| o.pickup)
        .chain(FOOD_ORDERS.iter().map(|o| o.restaurant_pos))
        .chain(MAIL_ROUNDS.iter().map(|r| r.stops[0]))
        .chain(TRUCK_HAULS.iter().map(|h| h.pickup))
        .chain(CAR_DELIVERY_ORDERS.iter().map(|o| o.pickup));
    for at in stops {
        for job in JobKind::ALL {
            let (mut shift, mut actions) = Shift::start_near(job, saved.clone(), 0, false, [at.x, at.y, at.z], 0).unwrap();
            actions.extend(shift.event(JobEvent::ArrivedPickup { game_time_secs: 1 }));
            while shift.stage != ShiftStage::Ended {
                actions.extend(shift.event(JobEvent::CompletedStopOrDropoff { game_time_secs: 2 }));
                actions.extend(shift.event(JobEvent::LeftWorkVehicle));
            }
            for action in actions {
                if let JobAction::SetRoute { label, .. } = action {
                    assert!(fits_on_card(&label), "cut off: {label}");
                }
            }
        }
    }
}

#[test]
fn the_start_message_says_what_to_get_where_and_every_task_message_fits() {
    assert_eq!(messages::start(JobKind::Taxi, "Stanier G2 Taxi", "Delights Cabaret"), "Get your Stanier G2 Taxi at Delights Cabaret");
    // The food comes before the bike, as the marker has it.
    assert_eq!(messages::start(JobKind::Food, "Nagasaki Nimbe", "Taco Bomb"), "Pick up the food at Taco Bomb");
    let long = "Somewhere With a Name Much Too Long for a Card";
    assert_eq!(messages::start(JobKind::Mail, "Brute Boxville", long), "Get your Brute Boxville");
    assert_eq!(messages::payer(JobKind::Food, "Taco Bomb Gellhorn"), "Lüser Eats");
    assert_eq!(messages::payer(JobKind::Taxi, "Delights Cabaret"), "Lüser");
    assert_eq!(messages::payer(JobKind::Mail, "U.S. National Mail"), "U.S. National Mail");
    let venues = [TAXI_VENUES, FOOD_VENUES, MAIL_VENUES, TRUCK_VENUES, CAR_DELIVERY_VENUES];
    let mut texts = vec![
        messages::PARK_AND_GET_OUT.to_string(),
        messages::ENDED_EARLY.to_string(),
        messages::MISSION_ENDED.to_string(),
        messages::END_SHIFT_FIRST.to_string(),
        messages::NO_PARKING_YET.to_string(),
    ];
    for job in JobKind::ALL {
        let vehicle = vehicle_spec_for(job).display_name;
        texts.push(messages::start(job, vehicle, "Delights Cabaret"));
        texts.push(messages::get_in(vehicle, false));
        texts.push(messages::vehicle_missing(vehicle));
    }
    for venue in venues.into_iter().flatten() {
        texts.push(messages::paid(venue.name, 100_000, Some(10), true));
        texts.push(messages::paid(venue.name, 100_000, Some(10), false));
    }
    for text in texts {
        assert!(fits_on_card(&text), "cut off: {text}");
    }
}

#[test]
fn no_taxi_stop_drives_the_player_into_the_port_gellhorn_story_mission() {
    // Player position in the 2026-12-22 15:28 crash log, taken while story mission
    // 0xb9d3c789 was running after driving toward the old Dicken Buns pickup.
    let mission = (-5672.1_f32, 4205.8_f32);
    for order in TAXI_ORDERS {
        for stop in [order.pickup, order.dropoff] {
            let dist = (stop.x - mission.0).hypot(stop.y - mission.1);
            assert!(dist > 250.0, "{} stops {dist:.0}m from the mission", order.label);
        }
    }
}

#[test]
fn a_taxi_shift_from_the_port_gellhorn_stand_gets_a_local_fare() {
    let saved = SavedCharacterAppearance {
        character_id: 1,
        outfit_snapshot: "casual_vice_01".into(),
    };
    // From wherever the taxi is for a player at the motel.
    let stand = larp_career_garage::venues::nearest_venue(JobKind::Taxi, [-5362.0, 3483.0, 67.0]).pos;
    let stand = [stand.x, stand.y, stand.z];
    let (shift, _) = Shift::start_near(JobKind::Taxi, saved, 0, false, stand, 0).unwrap();
    let ride_to_pickup = (shift.active_target.x - stand[0]).hypot(shift.active_target.y - stand[1]);
    assert!((100.0..1_000.0).contains(&ride_to_pickup), "pickup is {ride_to_pickup:.0}m away");
}

#[test]
fn the_order_is_from_the_place_the_player_is_sent_to() {
    use larp_career_garage::venues::{nearest_venue, venues_for};
    for venue in venues_for(JobKind::Food) {
        let from_there = FOOD_ORDERS.iter().any(|order| order.restaurant_pos == venue.pos);
        assert!(from_there, "nothing to deliver from {}", venue.name);
    }
    for at in venues_for(JobKind::Taxi) {
        let at = [at.pos.x, at.pos.y, at.pos.z];
        let saved = SavedCharacterAppearance { character_id: 1, outfit_snapshot: "casual_vice_01".into() };
        let (shift, _) = Shift::start_near(JobKind::Taxi, saved, 0, false, at, 0).unwrap();
        let ride = (shift.active_target.x - at[0]).hypot(shift.active_target.y - at[1]);
        assert!(ride >= 100.0, "the fare waits right at {}", nearest_venue(JobKind::Taxi, at).name);
    }
}

#[test]
fn handing_over_food_starts_the_scooter_parking_leg_before_payout() {
    let saved = SavedCharacterAppearance { character_id: 1, outfit_snapshot: "casual_vice_01".into() };
    let (mut shift, _) = Shift::start(JobKind::Food, saved, 0, false).unwrap();
    let _ = shift.event(JobEvent::ArrivedPickup { game_time_secs: 1 });
    assert!(shift.event(JobEvent::LeftWorkVehicle).is_empty(), "getting off to carry the food is not the end");
    let actions = shift.event(JobEvent::CompletedStopOrDropoff { game_time_secs: 2 });
    assert_eq!(actions, [JobAction::ParkAndGetOut]);
    assert_eq!(shift.stage, ShiftStage::Returning);

    let mut park = larp_career_garage::park_up::ParkUp::new([0.0; 3], 100);
    park.found([50.0, 0.0, 0.0]);
    assert!(!park.may_be_paid(Some([0.0; 3]), 101));
    assert!(park.may_be_paid(Some([50.0, 0.0, 0.0]), 102));
    let done = shift.event(JobEvent::LeftWorkVehicle);
    assert!(matches!(done[0], JobAction::PayShift { job: JobKind::Food, .. }));
    assert!(shift.event(JobEvent::LeftWorkVehicle).is_empty(), "pay once");
}

#[test]
fn carrying_messages_fit_a_card() {
    for text in [
        messages::COLLECT_ORDER, messages::TAKE_TO_CAR, messages::ORDER_FIRST,
        messages::ORDER_DROPPED, messages::WALK_TO_DOOR, messages::CARRY_TO_DOOR,
        messages::DELIVER_FOOD, messages::GETTING_IN, messages::PASSENGER_LOST,
        messages::PARK_THE_TAXI,
        messages::PARK_THE_SCOOTER,
        messages::PARK_THE_DELIVERY_CAR,
        messages::PARK_AND_GET_OFF,
    ] {
        assert!(larp_native::notify::fits_on_card(text), "{text}");
    }
}

#[test]
fn every_stop_is_called_by_its_name() {
    use larp_career_garage::places::name_of;
    let saved = SavedCharacterAppearance { character_id: 1, outfit_snapshot: "casual_vice_01".into() };
    let mut seen = std::collections::BTreeSet::new();
    for job in JobKind::ALL {
        for order in 0..24 {
            let (mut shift, mut actions) = Shift::start_at_index(job, saved.clone(), 0, false, order).unwrap();
            actions.extend(shift.event(JobEvent::ArrivedPickup { game_time_secs: 1 }));
            while shift.stage != ShiftStage::Returning {
                actions.extend(shift.event(JobEvent::CompletedStopOrDropoff { game_time_secs: 2 }));
            }
            for action in actions {
                if let JobAction::SetRoute { target, label } = action {
                    let name = name_of(target).unwrap_or_else(|| panic!("{job:?} goes to a nameless place: {target:?}"));
                    assert!(label.contains(name) && fits_on_card(&label), "{job:?}: {label}");
                    seen.insert((job.title(), label));
                }
            }
        }
    }
    // Two for each of the nine fares, so not the same one over and over.
    assert!(seen.iter().filter(|(job, _)| *job == JobKind::Taxi.title()).count() >= 14, "{seen:#?}");
    println!("{seen:#?}");
}

/// The balance of the jobs: food goes to people near by, a taxi goes further and pays a little more.
#[test]
fn food_stays_close_and_a_taxi_goes_further_for_a_little_more() {
    use larp_career_garage::jobs::food::FOOD_ORDERS;
    use larp_career_garage::jobs::taxi::TAXI_ORDERS;
    use larp_career_garage::jobs::Point;
    let away = |a: Point, b: Point| (a.x - b.x).hypot(a.y - b.y);
    for order in FOOD_ORDERS {
        let trip = away(order.restaurant_pos, order.customer_pos);
        assert!((100.0..450.0).contains(&trip), "{}: {trip:.0} m", order.restaurant_name);
    }
    for fare in TAXI_ORDERS {
        let trip = away(fare.pickup, fare.dropoff);
        assert!(trip >= 900.0, "{}: {trip:.0} m", fare.label);
    }
    let pay = |job: JobKind| Pay::for_completion(job.base_pay(), 1, true, 1.0);
    assert_eq!([JobKind::Food, JobKind::Taxi].map(pay), [28, 50]);
    // The longer jobs are worth doing: mail for its four stops together.
    assert!(pay(JobKind::Taxi) < 4 * pay(JobKind::Mail) && pay(JobKind::Taxi) < pay(JobKind::CarDelivery));
    assert!(pay(JobKind::CarDelivery) < pay(JobKind::Truck));
}

#[test]
fn a_restaurant_has_another_customer_each_time() {
    let saved = SavedCharacterAppearance { character_id: 1, outfit_snapshot: "casual_vice_01".into() };
    for venue in larp_career_garage::venues::venues_for(JobKind::Food) {
        let at = [venue.pos.x, venue.pos.y, venue.pos.z];
        let customer = |turn: u32| {
            let (mut shift, _) = Shift::start_near(JobKind::Food, saved.clone(), 0, false, at, turn).unwrap();
            let restaurant = shift.active_target;
            assert!((restaurant.x - at[0]).hypot(restaurant.y - at[1]) < 1.0, "not from {}", venue.name);
            let _ = shift.event(JobEvent::ArrivedPickup { game_time_secs: 1 });
            shift.active_target
        };
        assert_ne!(customer(0), customer(1), "{}", venue.name);
        let _ = customer(u32::MAX);
    }
}

#[test]
fn changing_a_food_order_changes_who_it_is_for() {
    let saved = SavedCharacterAppearance { character_id: 1, outfit_snapshot: "casual_vice_01".into() };
    let customer = |change: bool| {
        let (mut shift, _) = Shift::start(JobKind::Food, saved.clone(), 0, false).unwrap();
        if change {
            let _ = shift.event(JobEvent::ChangeDestination);
        }
        let restaurant = shift.active_target;
        let _ = shift.event(JobEvent::ArrivedPickup { game_time_secs: 1 });
        (restaurant, shift.active_target)
    };
    let (before, after) = (customer(false), customer(true));
    assert_eq!(before.0, after.0, "still the same restaurant");
    assert_ne!(before.1, after.1);
}

/// The joke: the pay sounds good, and nearly all of it goes on a fee.
#[test]
fn the_listed_pay_is_eaten_by_a_vehicle_rental_fee() {
    for job in JobKind::ALL {
        for (level, on_time, multiplier) in [(1, true, 1.0), (10, false, 0.5), (10, true, 10.0)] {
            let pay = |base| Pay::for_completion(base, level, on_time, multiplier);
            let (earned, kept) = (pay(job.listed_pay()), pay(job.base_pay()));
            assert!(kept * 4 < earned, "{job:?}: {kept} of {earned}");
            assert!(messages::rental_fee(job, earned, kept).iter().all(|card| fits_on_card(card)));
        }
    }
    let fee = |job| messages::rental_fee(job, 535, 53).join(" ");
    assert_eq!(
        fee(JobKind::Taxi),
        "As part of your contract we have deducted $482 for your vehicle rental! Thanks, Lüser!"
    );
    assert!(fee(JobKind::Food).ends_with("Thanks, Lüser!") && fee(JobKind::Mail).ends_with("Thanks, WageSlave!"));
}
