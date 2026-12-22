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
