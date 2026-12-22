use larp_career_garage::jobs::JobKind;
use larp_career_garage::jobs::taxi::TAXI_ORDERS;
use larp_career_garage::shift::{JobAction, JobEvent, SavedCharacterAppearance, Shift, ShiftStage};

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

    // Drop-off on time pays and advances to next pickup.
    let a_done = taxi.event(JobEvent::CompletedStopOrDropoff { game_time_secs: 200 });
    assert!(matches!(
        a_done[0],
        JobAction::PayStop { job: JobKind::Taxi, on_time: true, completes_round: true, .. }
    ));

    // Ending shift restores saved outfit and stops all further payouts.
    let restore = taxi.end();
    assert_eq!(restore.saved_appearance, saved);
    assert_eq!(taxi.stage, ShiftStage::Ended);
    assert!(taxi.event(JobEvent::CompletedStopOrDropoff { game_time_secs: 250 }).is_empty());

    // 2. Mail: four stops paid individually; 4th stop completes the round.
    let (mut mail, _) = Shift::start(JobKind::Mail, saved.clone(), 0, false).unwrap();
    for stop in 0..4 {
        let evs = mail.event(JobEvent::CompletedStopOrDropoff { game_time_secs: 20 + stop * 20 });
        let expected_complete = stop == 3;
        assert!(matches!(
            evs[0],
            JobAction::PayStop { job: JobKind::Mail, completes_round, .. } if completes_round == expected_complete
        ));
    }

    // 3. Pizza, Truck, CarDelivery: start, change destination, pickup, late delivery.
    for job in [JobKind::Pizza, JobKind::Truck, JobKind::CarDelivery] {
        let (mut s, _) = Shift::start(job, saved.clone(), 0, false).unwrap();
        let before = s.active_target;
        let _ = s.event(JobEvent::ChangeDestination);
        assert_ne!(s.active_target, before);
        let _ = s.event(JobEvent::ArrivedPickup { game_time_secs: 30 });
        let late = s.event(JobEvent::CompletedStopOrDropoff { game_time_secs: 9_999 });
        assert!(matches!(late[0], JobAction::PayStop { on_time: false, .. }));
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
    let stand = [-5308.8, 3534.7, 65.1];
    let (shift, _) = Shift::start_near(JobKind::Taxi, saved, 0, false, stand).unwrap();
    let ride_to_pickup = (shift.active_target.x - stand[0]).hypot(shift.active_target.y - stand[1]);
    assert!((100.0..1_000.0).contains(&ride_to_pickup), "pickup is {ride_to_pickup:.0}m away");
}
