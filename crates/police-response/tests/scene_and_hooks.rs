use larp_native::hook::HookError;
use larp_police_response::config::Config;
use larp_police_response::controller::{Action, Gate, Point};
use larp_police_response::gangs::{NearbyPed, RelationshipGroup};
use larp_police_response::hooks::{
    apply_four_site_transaction, is_police_dispatch_type, HideoutExclusionZone,
    is_held, INCIDENT_TYPE_WANTED,
};
use larp_police_response::mission::MissionState;
use larp_police_response::scene::{SceneAction, SCENE_RESPONSE_WINDOW_MS};
use larp_police_response::PoliceResponseMod;

#[test]
fn gang_qualification_mission_guard_fire_ems_bypass_and_15min_scene_investigators() {
    let mut m = PoliceResponseMod::new(Config::default());
    let scene = Point::new(400.0, -300.0, 10.0);
    let far_away = Point::new(2500.0, 2500.0, 10.0);

    // Fire (DT=3) and Ambulance (DT=5) are never gated.
    assert!(!is_police_dispatch_type(3));
    assert!(!is_police_dispatch_type(5));
    assert!(is_police_dispatch_type(1));
    assert!(is_police_dispatch_type(8));

    let _ = m.tick(10_000, scene, false);

    // Generic hostile NPCs (not identified gang members) do NOT qualify -> Pass.
    let generic_hostiles = [
        NearbyPed { handle: 1, group: RelationshipGroup::GenericHostile, position: scene },
        NearbyPed { handle: 2, group: RelationshipGroup::GenericHostile, position: scene },
    ];
    assert_eq!(
        m.evaluate_dispatch(1, INCIDENT_TYPE_WANTED, true, 101, scene, MissionState::FreeRoam, &generic_hostiles, false),
        Gate::Pass
    );

    // Two identified gang members in free-roam -> Hold for 360s!
    let two_gang = [
        NearbyPed { handle: 3, group: RelationshipGroup::GangLittleCuba, position: scene },
        NearbyPed { handle: 4, group: RelationshipGroup::GangLittleCuba, position: scene },
    ];
    // First-frame mission crime MUST pass synchronously!
    assert_eq!(
        m.evaluate_dispatch(1, INCIDENT_TYPE_WANTED, true, 102, scene, MissionState::InMission, &two_gang, false),
        Gate::Pass
    );
    // Rent Mod scripted hideout fight is excluded -> Pass!
    m.hideout_exclusion = Some(HideoutExclusionZone { center: scene, radius_m: 60.0 });
    assert_eq!(
        m.evaluate_dispatch(1, INCIDENT_TYPE_WANTED, true, 103, scene, MissionState::FreeRoam, &two_gang, false),
        Gate::Pass
    );
    m.hideout_exclusion = None;

    // Normal free-roam gang report holds incident 200.
    assert_eq!(
        m.evaluate_dispatch(1, INCIDENT_TYPE_WANTED, true, 200, scene, MissionState::FreeRoam, &two_gang, false),
        Gate::Hold
    );

    // Player escapes far away and incident pool entry disappears.
    m.controller.incident_gone(200);
    let (acts, scene_acts) = m.tick(10_000 + 360_000, far_away, false);
    assert_eq!(acts, vec![Action::DispatchScene(scene)]);
    assert!(scene_acts.is_empty(), "far away player must not materialize investigators yet");
    assert_eq!(m.scenes.active().len(), 1);

    // Player returns within 15 game minutes (e.g. +5 minutes) -> investigators materialize ONCE with revive_wanted=false!
    let (_, ret_acts) = m.tick(10_000 + 360_000 + 300_000, Point::new(450.0, -300.0, 10.0), false);
    assert_eq!(
        ret_acts,
        vec![SceneAction::SpawnInvestigators {
            scene_id: 1,
            scene,
            officer_count: 2,
            revive_wanted: false,
        }]
    );

    // Staying at scene does NOT duplicate officers.
    let (_, dup_acts) = m.tick(10_000 + 360_000 + 310_000, scene, false);
    assert!(dup_acts.is_empty());

    // After 15 game minutes from dispatch, scene record expires and cleans up.
    let (_, exp_acts) = m.tick(10_000 + 360_000 + SCENE_RESPONSE_WINDOW_MS as u32 + 1, far_away, false);
    assert_eq!(exp_acts, vec![SceneAction::CleanupExpired { scene_id: 1 }]);
    assert!(m.scenes.active().is_empty());
}

#[test]
fn four_site_police_hook_transaction_rolls_back_atomically_on_partial_failure() {
    let mut s1 = [0x11u8; 16];
    let mut s2 = [0x22u8; 16];
    let mut s3 = [0x33u8; 19];
    let mut s4 = [0x44u8; 16];
    let res = apply_four_site_transaction(&mut [
        (&mut s1[..], &[0x11u8; 16], &[0xAAu8; 16]),
        (&mut s2[..], &[0x22u8; 16], &[0xBBu8; 16]),
        (&mut s3[..], &[0x33u8; 19], &[0xCCu8; 19]),
        (&mut s4[..], &[0x99u8; 16], &[0xDDu8; 16]), // unexpected detour on site 4
    ]);
    assert_eq!(res, Err(HookError::UnknownDetour));
    assert_eq!(s1, [0x11u8; 16]);
    assert_eq!(s2, [0x22u8; 16]);
    assert_eq!(s3, [0x33u8; 19]);
    assert_eq!(s4, [0x44u8; 16]);
}

#[test]
fn only_the_players_own_cases_are_held() {
    let held = [7, 9, 0];
    assert!(is_held(INCIDENT_TYPE_WANTED, 7, held) && is_held(INCIDENT_TYPE_WANTED, 9, held));
    assert!(!is_held(INCIDENT_TYPE_WANTED, 8, held), "someone else's");
    assert!(!is_held(2, 7, held), "a fire or an injury");
    assert!(!is_held(INCIDENT_TYPE_WANTED, 0, held), "an empty place is no case");
}
