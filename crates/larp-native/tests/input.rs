use larp_native::input::{InputArbiter, InputTracker, KeyCode};
use larp_native::ui::{ModNamespace, UiFrame, UiItem, UiPanel};

#[test]
fn keyboard_and_controller_edges_fire_once_across_held_frames() {
    let mut tracker = InputTracker::new();

    // Frame 1: Enter pressed
    let f1 = tracker.sample(KeyCode::Enter.bit());
    assert!(f1.edge(KeyCode::Enter).down);
    assert!(f1.edge(KeyCode::Enter).just_pressed);
    assert!(!f1.edge(KeyCode::Enter).just_released);

    // Frame 2: Enter still held -> no second rising edge
    let f2 = tracker.sample(KeyCode::Enter.bit() | KeyCode::PadConfirmA.bit());
    assert!(f2.edge(KeyCode::Enter).down);
    assert!(!f2.edge(KeyCode::Enter).just_pressed);
    assert!(f2.edge(KeyCode::PadConfirmA).just_pressed);

    // Frame 3: Enter released
    let f3 = tracker.sample(KeyCode::PadConfirmA.bit());
    assert!(!f3.edge(KeyCode::Enter).down);
    assert!(f3.edge(KeyCode::Enter).just_released);
    assert!(!f3.edge(KeyCode::PadConfirmA).just_pressed);
}

#[test]
fn two_mods_on_same_frame_cannot_both_consume_purchase_key() {
    let mut tracker = InputTracker::new();
    let mut snap = tracker.sample(KeyCode::InteractE.bit());

    // First mod (WalkInDealers) consumes InteractE on this frame.
    assert!(snap.consume_pressed(ModNamespace::WalkInDealers, KeyCode::InteractE));
    assert!(snap.is_consumed(KeyCode::InteractE));

    // Second mod (CareerGarage) sees the same key already consumed -> cannot double-charge.
    assert!(!snap.consume_pressed(ModNamespace::CareerGarage, KeyCode::InteractE));
}

#[test]
fn modal_focus_arbiter_prevents_competing_menus_from_stealing_input_or_panel() {
    let mut arbiter = InputArbiter::new();
    let mut tracker = InputTracker::new();

    // CareerGarage opens its F4 menu and claims exclusive focus.
    assert!(arbiter.acquire_focus(ModNamespace::CareerGarage));
    assert!(!arbiter.acquire_focus(ModNamespace::WalkInDealers));

    let mut snap = tracker.sample(KeyCode::Enter.bit());
    arbiter.apply_to(&mut snap);

    // WalkInDealers cannot consume Enter while CareerGarage holds focus.
    assert!(!snap.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Enter));
    assert!(snap.consume_pressed(ModNamespace::CareerGarage, KeyCode::Enter));

    // Panel ownership also rejects competing active panels on the same frame.
    let mut frame = UiFrame::empty();
    let career_panel = UiPanel {
        owner: ModNamespace::CareerGarage,
        title: "Career & Garage".into(),
        subtitle: "Jobs".into(),
        selected_index: 0,
        items: vec![UiItem {
            id: "taxi".into(),
            label: "Start Taxi Shift".into(),
            detail: "Level 1".into(),
            enabled: true,
        }],
        footer_hint: "Enter: Select | Back: Close".into(),
    };
    let dealer_panel = UiPanel {
        owner: ModNamespace::WalkInDealers,
        title: "Vice Showroom".into(),
        subtitle: "Catalog".into(),
        selected_index: 0,
        items: vec![],
        footer_hint: "Enter: Buy".into(),
    };
    assert!(frame.set_panel(career_panel));
    assert!(!frame.set_panel(dealer_panel));

    // Releasing focus allows WalkInDealers to acquire it next.
    arbiter.release_focus(ModNamespace::CareerGarage);
    assert!(arbiter.acquire_focus(ModNamespace::WalkInDealers));
}
