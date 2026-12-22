use larp_career_garage::jobs::JobKind;
use larp_career_garage::menu::{CareerMenu, MenuAction};
use larp_career_garage::progress::Progress;
use larp_native::input::{InputArbiter, InputTracker, KeyCode};
use larp_native::ui::ModNamespace;

#[test]
fn f4_menu_coexists_with_walkin_dealers_and_bypasses_on_mission() {
    let mut menu = CareerMenu::new();
    let mut progress = Progress::new();
    let mut arbiter = InputArbiter::new();
    let mut tracker = InputTracker::new();

    // If WalkInDealers already holds focus, F4 cannot steal focus.
    assert!(arbiter.acquire_focus(ModNamespace::WalkInDealers));
    let mut s1 = tracker.sample(KeyCode::F4.bit());
    let (_, act1) = menu.handle(&mut s1, &mut arbiter, &mut progress, false);
    assert_eq!(act1, MenuAction::None);
    assert!(!menu.open);

    // Release WalkInDealers focus -> F4 opens Career menu.
    arbiter.release_focus(ModNamespace::WalkInDealers);
    let _ = tracker.sample(0);
    let mut s2 = tracker.sample(KeyCode::F4.bit());
    let (frame2, act2) = menu.handle(&mut s2, &mut arbiter, &mut progress, false);
    assert_eq!(act2, MenuAction::Opened);
    assert!(menu.open);
    assert_eq!(frame2.active_panel.unwrap().owner, ModNamespace::CareerGarage);

    // Pressing Enter starts Taxi job (item 0).
    let _ = tracker.sample(0);
    let mut s3 = tracker.sample(KeyCode::Enter.bit());
    let (_, act3) = menu.handle(&mut s3, &mut arbiter, &mut progress, false);
    assert_eq!(act3, MenuAction::StartJob(JobKind::Taxi));

    // Mission active immediately closes menu and releases focus.
    let _ = tracker.sample(0);
    let mut s4 = tracker.sample(0);
    let (_, act4) = menu.handle(&mut s4, &mut arbiter, &mut progress, true);
    assert_eq!(act4, MenuAction::Closed);
    assert!(!menu.open);
    assert_eq!(arbiter.focused(), None);
}
