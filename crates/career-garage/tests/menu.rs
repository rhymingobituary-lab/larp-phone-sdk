use larp_career_garage::jobs::JobKind;
use larp_career_garage::menu::{CareerMenu, MenuAction, MenuSection, PhoneApp};
use larp_career_garage::progress::Progress;
use larp_native::input::{InputArbiter, InputTracker, KeyCode};
use larp_native::ui::ModNamespace;

#[test]
fn end_shift_is_the_first_choice_while_on_a_job_and_absent_otherwise() {
    let mut menu = CareerMenu::new();
    let mut progress = Progress::new();
    let mut arbiter = InputArbiter::new();
    let mut tracker = InputTracker::new();
    let labels = |menu: &CareerMenu, progress: &Progress| -> Vec<String> {
        menu.render(progress).active_panel.unwrap().items.into_iter().map(|i| i.label).collect()
    };
    assert!(menu.open_native(&mut arbiter));
    assert!(!labels(&menu, &progress).contains(&"End Shift".to_string()));

    menu.active_job = Some(JobKind::Taxi);
    assert_eq!(labels(&menu, &progress)[0], "End Shift");
    let mut enter = tracker.sample(KeyCode::Enter.bit());
    let (_, action) = menu.handle(&mut enter, &mut arbiter, &mut progress, false);
    assert_eq!(action, MenuAction::EndShift);

    // The row below is still the first job.
    let _ = tracker.sample(0);
    let mut down = tracker.sample(KeyCode::Down.bit());
    let _ = menu.handle(&mut down, &mut arbiter, &mut progress, false);
    let _ = tracker.sample(0);
    let mut enter = tracker.sample(KeyCode::Enter.bit());
    let (_, action) = menu.handle(&mut enter, &mut arbiter, &mut progress, false);
    assert_eq!(action, MenuAction::StartJob(JobKind::Taxi));
}

#[test]
fn luser_has_taxi_and_food_on_a_tab_each_and_wageslave_the_rest() {
    let mut menu = CareerMenu::new();
    menu.has_luser = true;
    let mut progress = Progress::new();
    let mut arbiter = InputArbiter::new();
    let mut tracker = InputTracker::new();
    let mut press = |menu: &mut CareerMenu, arbiter: &mut InputArbiter, key: KeyCode| {
        let _ = tracker.sample(0);
        menu.handle(&mut tracker.sample(key.bit()), arbiter, &mut progress, false).1
    };
    assert!(menu.open_app(PhoneApp::WageSlave, &mut arbiter));
    assert_eq!(menu.jobs(), [JobKind::Mail, JobKind::Truck, JobKind::CarDelivery]);
    assert_eq!(press(&mut menu, &mut arbiter, KeyCode::Enter), MenuAction::StartJob(JobKind::Mail));
    menu.close_native(&mut arbiter);

    assert!(menu.open_app(PhoneApp::Luser, &mut arbiter));
    assert_eq!(press(&mut menu, &mut arbiter, KeyCode::Enter), MenuAction::StartJob(JobKind::Taxi));
    let _ = press(&mut menu, &mut arbiter, KeyCode::Right);
    assert_eq!(menu.section, MenuSection::Eats);
    assert_eq!(press(&mut menu, &mut arbiter, KeyCode::Enter), MenuAction::StartJob(JobKind::Food));
    let _ = press(&mut menu, &mut arbiter, KeyCode::Right);
    assert_eq!(menu.section, MenuSection::Settings);
    let _ = press(&mut menu, &mut arbiter, KeyCode::Right);
    assert_eq!(menu.section, MenuSection::Rides, "round again");

    // On a food job, it opens on that tab, with End Shift first there and nowhere else.
    menu.close_native(&mut arbiter);
    menu.set_active_job(Some(JobKind::Food));
    assert!(menu.open_app(PhoneApp::Luser, &mut arbiter));
    assert_eq!(menu.section, MenuSection::Eats);
    assert_eq!(press(&mut menu, &mut arbiter, KeyCode::Enter), MenuAction::EndShift);
    let _ = press(&mut menu, &mut arbiter, KeyCode::Left);
    assert_eq!(press(&mut menu, &mut arbiter, KeyCode::Enter), MenuAction::StartJob(JobKind::Taxi));
    // Changing tab and choosing at once acts on the new tab.
    let _ = press(&mut menu, &mut arbiter, KeyCode::Right);
    let _ = tracker.sample(0);
    let mut both = tracker.sample(KeyCode::Left.bit() | KeyCode::Enter.bit());
    let (_, action) = menu.handle(&mut both, &mut arbiter, &mut progress, false);
    assert_eq!(action, MenuAction::StartJob(JobKind::Taxi));
}

#[test]
fn without_the_luser_app_no_job_goes_missing() {
    assert_eq!(CareerMenu::new().jobs(), JobKind::ALL);
}

#[test]
fn the_highlight_stays_on_the_same_job_when_end_shift_appears_and_goes() {
    let mut menu = CareerMenu::new();
    menu.selected = 2;
    menu.set_active_job(Some(JobKind::Mail));
    assert_eq!(menu.selected, 3);
    menu.set_active_job(Some(JobKind::Mail));
    assert_eq!(menu.selected, 3);
    menu.set_active_job(None);
    assert_eq!(menu.selected, 2);
}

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

/// The settings of one app do nothing to the jobs of the other.
#[test]
fn each_app_has_its_own_settings_for_its_own_jobs() {
    let mut menu = CareerMenu::new();
    menu.has_luser = true;
    let mut progress = Progress::new();
    let mut arbiter = InputArbiter::new();
    let mut tracker = InputTracker::new();
    let mut press = |menu: &mut CareerMenu, progress: &mut Progress, arbiter: &mut InputArbiter, key: KeyCode| {
        let _ = tracker.sample(0);
        menu.handle(&mut tracker.sample(key.bit()), arbiter, progress, false).1
    };
    let rows = |menu: &CareerMenu, progress: &Progress| -> Vec<String> {
        let items = menu.render(progress).active_panel.unwrap().items;
        items.into_iter().map(|item| format!("{}: {}", item.label, item.detail)).collect()
    };
    assert!(menu.open_app(PhoneApp::Luser, &mut arbiter));
    let _ = press(&mut menu, &mut progress, &mut arbiter, KeyCode::Left);
    assert_eq!(menu.section, MenuSection::Settings);
    assert_eq!(rows(&menu, &progress), ["Passenger Reactions: On", "Pay Multiplier: x1.0 (0.5–10.0)"]);
    let action = press(&mut menu, &mut progress, &mut arbiter, KeyCode::Enter);
    assert_eq!(action, MenuAction::ToggleReactions(false));
    let _ = press(&mut menu, &mut progress, &mut arbiter, KeyCode::Down);
    assert_eq!(press(&mut menu, &mut progress, &mut arbiter, KeyCode::Enter), MenuAction::SetMultiplier(1.5));
    assert_eq!(rows(&menu, &progress), ["Passenger Reactions: Off", "Pay Multiplier: x1.5 (0.5–10.0)"]);

    let multiplier = |progress: &Progress| JobKind::ALL.map(|job| (job, progress.multiplier_for(job, true)));
    for (job, times) in multiplier(&progress) {
        assert_eq!(times, if matches!(job, JobKind::Taxi | JobKind::Food) { 1.5 } else { 1.0 }, "{job:?}");
    }
    menu.close_native(&mut arbiter);
    menu.section = MenuSection::Settings;
    assert!(menu.open_app(PhoneApp::WageSlave, &mut arbiter));
    assert_eq!(rows(&menu, &progress), ["Job HUD Panel: On", "Pay Multiplier: x1.0 (0.5–10.0)"]);
    progress.set_pay_multiplier(4.0);
    for (job, times) in multiplier(&progress) {
        assert_eq!(times, if matches!(job, JobKind::Taxi | JobKind::Food) { 1.5 } else { 4.0 }, "{job:?}");
    }
    // Without the Lüser app, WageSlave has its jobs, and so its setting is the one that counts.
    assert_eq!(progress.multiplier_for(JobKind::Taxi, false), 4.0);
}
