use larp_police_response::config::{Category, Config};
use larp_police_response::controller::{Action, Controller, Gate, Point};

#[test]
fn independent_incidents_escalation_wrap_and_reload_cancel_work() {
    let mut c = Controller::with_config(Config::default());
    let s1 = Point::new(100.0, 200.0, 10.0);
    let s2 = Point::new(900.0, -400.0, 12.0);

    c.advance(1_000);
    assert_eq!(c.observe(10, Category::Gang, s1), Some(Action::Hold(10)));
    assert_eq!(c.gate(10), Gate::Hold);

    // Subsequent crime on same incident never resets deadline.
    c.advance(101_000);
    assert_eq!(c.observe(10, Category::Gang, s1), None);
    assert_eq!(c.observe(20, Category::Gang, s2), Some(Action::Hold(20)));

    // Escalating incident 20 releases only 20, leaving 10 held.
    assert_eq!(
        c.escalate(20),
        Some(Action::ReleaseLive { handle: 20, scene: s2 })
    );
    assert_eq!(c.gate(20), Gate::Pass);
    assert_eq!(c.gate(10), Gate::Hold);

    // At 360s from initial report (1_000 + 360_000 = 361_000), incident 10 expires.
    let acts = c.advance(361_000);
    assert_eq!(acts, vec![Action::ReleaseLive { handle: 10, scene: s1 }]);

    // Backward timer jump cancels pending tickets (save reload).
    assert_eq!(c.observe(30, Category::Gang, s1), Some(Action::Hold(30)));
    assert!(c.advance(500).is_empty());
    assert_eq!(c.gate(30), Gate::Pass);
}

#[test]
fn an_incident_is_held_only_once() {
    let mut c = Controller::with_config(Config::default());
    let scene = Point::new(1.0, 2.0, 3.0);
    c.advance(0);
    assert!(c.observe(7, Category::Gang, scene).is_some());
    c.advance(360_000);
    assert_eq!(c.gate(7), Gate::Pass);
    assert!(c.observe(7, Category::Gang, scene).is_none(), "the delay must not start over");

    assert!(c.observe(8, Category::Gang, scene).is_some());
    c.escalate(8);
    assert!(c.observe(8, Category::Gang, scene).is_none(), "nor after a major crime ended it");

    // The game may use the number again for a new incident.
    c.incident_gone(7);
    assert!(c.observe(7, Category::Gang, scene).is_some());
}

#[test]
fn a_chase_that_began_elsewhere_is_not_held_for_passing_a_gang() {
    use larp_police_response::gangs::{NearbyPed, RelationshipGroup};
    use larp_police_response::hooks::INCIDENT_TYPE_WANTED;
    use larp_police_response::mission::MissionState;
    use larp_police_response::PoliceResponseMod;

    let scene = Point::new(1.0, 2.0, 3.0);
    let gang: Vec<NearbyPed> = (1..=2)
        .map(|handle| NearbyPed { handle, group: RelationshipGroup::GangByModel, position: scene })
        .collect();
    let mut m = PoliceResponseMod::new(Config::default());
    let dispatch = |m: &mut PoliceResponseMod, incident, peds: &[NearbyPed]| {
        m.evaluate_dispatch(1, INCIDENT_TYPE_WANTED, true, incident, scene, MissionState::FreeRoam, peds, false)
    };

    m.tick(0, scene, false);
    m.controller.sync_active(&[7]);
    assert_eq!(dispatch(&mut m, 7, &[]), Gate::Pass);
    m.tick(30_000, scene, false);
    m.controller.sync_active(&[7]);
    assert_eq!(dispatch(&mut m, 7, &gang), Gate::Pass);

    // One that starts among gang members is held, and stays held as the player leaves.
    m.controller.sync_active(&[8]);
    assert_eq!(dispatch(&mut m, 8, &gang), Gate::Hold);
    m.tick(60_000, scene, false);
    m.controller.sync_active(&[8]);
    assert_eq!(dispatch(&mut m, 8, &[]), Gate::Hold);

    // Once it is over, its number may be used again.
    m.controller.sync_active(&[]);
    m.controller.sync_active(&[8]);
    assert_eq!(dispatch(&mut m, 8, &gang), Gate::Hold);
}
