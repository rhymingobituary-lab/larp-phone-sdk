//! What an app is promised by the host, checked against a stand-in for the game.

use std::cell::{Cell, RefCell};

use larp_native::native::NativeError;
use larp_native::native_phone::PhoneFocus;
use larp_native::waypoint::Step;
use larp_phone_host::service::{Game, HostService, MoneyStatus, Screen, WaypointStatus, MAX_MONEY};

#[derive(Default)]
struct FakeGame {
    /// What the host did to the game, in order.
    did: RefCell<Vec<String>>,
    log: RefCell<Vec<String>>,
    /// The bank balance, or `None` if it cannot be read.
    bank: Cell<Option<u64>>,
    mission: Cell<bool>,
    bank_refuses: Cell<bool>,
    phone_away: Cell<bool>,
    screen_refused: Cell<bool>,
    cards_refused: Cell<bool>,
    /// Whether the host holds the buttons, so that no other mod acts on them.
    focus: Cell<bool>,
    phone_owner: Cell<Option<u8>>,
    on_map: Cell<Option<[f32; 3]>>,
    map_unreadable: Cell<bool>,
    /// The map shows a new marker only once [`FakeGame::map_catches_up`] is called.
    map_is_slow: Cell<bool>,
    not_shown_yet: Cell<Option<Step>>,
}

impl FakeGame {
    fn take(&self) -> Vec<String> {
        self.did.take()
    }

    fn map_catches_up(&self) {
        if let Some(step) = self.not_shown_yet.take() {
            self.show_on_map(step);
        }
    }

    fn show_on_map(&self, step: Step) {
        self.on_map.set(match step {
            Step::Set(at) => Some(at),
            Step::Clear => None,
        });
    }

    fn launch(&self, host: &HostService, handle: u8) {
        self.phone_owner.set(Some(handle));
        host.set_app_open(handle, true);
    }
}

impl Game for FakeGame {
    fn set_app_open(&self, handle: u8, open: bool) {
        self.did.borrow_mut().push(format!("open {handle} {open}"));
        if open && !self.phone_away.get() {
            self.phone_owner.set(Some(handle));
        } else if self.phone_owner.get() == Some(handle) {
            self.phone_owner.set(None);
        }
    }

    fn show(&self, handle: u8, screen: &Screen) -> bool {
        let what = match screen {
            Screen::List(list) => format!("list {}", list.title()),
            Screen::Splash(splash) => format!("splash {}", splash.first_word()),
            Screen::Pixels { width, height, .. } => format!("pixels {width}x{height}"),
        };
        if self.screen_refused.get() {
            return false;
        }
        self.did.borrow_mut().push(format!("show {handle} {what}"));
        true
    }

    fn post_card(&self, title: &str, body: &str) -> bool {
        if self.cards_refused.get() {
            return false;
        }
        self.did.borrow_mut().push(format!("card {title}: {body}"));
        true
    }

    fn is_phone_open(&self) -> bool {
        !self.phone_away.get()
    }

    fn phone_focus(&self) -> PhoneFocus {
        if self.phone_away.get() {
            PhoneFocus::Home
        } else {
            self.phone_owner.get().map_or(PhoneFocus::Home, PhoneFocus::App)
        }
    }

    fn waypoint_blocked(&self) -> bool {
        self.mission.get()
    }

    fn read_waypoint(&self) -> Result<Option<[f32; 3]>, NativeError> {
        if self.map_unreadable.get() {
            Err(NativeError::HandlerFaulted)
        } else {
            Ok(self.on_map.get())
        }
    }

    fn write_waypoint(&self, step: Step) -> bool {
        if self.map_is_slow.get() {
            self.not_shown_yet.set(Some(step));
        } else {
            self.show_on_map(step);
        }
        true
    }

    fn hold_buttons(&self, hold: bool) {
        self.focus.set(hold);
    }

    fn money_blocked(&self) -> bool {
        self.mission.get()
    }

    fn bank_balance(&self) -> Option<u64> {
        self.bank.get()
    }

    fn move_money(&self, delta: i64) -> Option<u64> {
        if self.bank_refuses.get() {
            return None;
        }
        let after = self.bank.get()?.checked_add_signed(delta)?;
        self.bank.set(Some(after));
        self.did.borrow_mut().push(format!("bank {delta:+}"));
        Some(after)
    }

    fn log(&self, line: &str) {
        self.log.borrow_mut().push(line.to_owned());
    }
}

fn host_with_app() -> (HostService, u8) {
    let host = HostService::new();
    let handle = host.register("Coffee Club", || 6);
    assert_eq!(handle, 6);
    (host, handle)
}

fn pixels() -> Screen {
    Screen::Pixels { rgba: vec![0; 2 * 2 * 4], width: 2, height: 2 }
}

#[test]
fn nothing_an_app_draws_reaches_the_game_until_the_hosts_own_tick() {
    let game = FakeGame::default();
    let (host, app) = host_with_app();

    game.launch(&host, app);
    assert!(host.show(app, pixels()));
    assert_eq!(game.take(), Vec::<String>::new());

    host.tick(&game, 0);
    assert_eq!(game.take(), ["open 6 true", "show 6 pixels 2x2"]);

    host.tick(&game, 16);
    assert_eq!(game.take(), Vec::<String>::new(), "each screen is drawn once");
}

#[test]
fn only_an_open_app_of_the_hosts_own_may_draw() {
    let game = FakeGame::default();
    let (host, app) = host_with_app();

    assert!(!host.show(app, pixels()), "not open yet");
    host.set_app_open(1, true);
    assert!(!host.show(1, pixels()), "handle 1 is not an SDK app");
    host.tick(&game, 0);
    assert_eq!(game.take(), Vec::<String>::new());
}

#[test]
fn closing_drops_a_screen_that_was_still_waiting() {
    let game = FakeGame::default();
    let (host, app) = host_with_app();
    game.launch(&host, app);
    host.tick(&game, 0);
    game.take();

    assert!(host.show(app, pixels()));
    host.set_app_open(app, false);
    host.tick(&game, 16);
    assert_eq!(game.take(), ["open 6 false"]);
}

#[test]
fn two_apps_cannot_share_a_name_and_so_a_saved_folder() {
    let host = HostService::new();
    assert_eq!(host.register("Coffee Club", || 6), 6);
    assert_eq!(host.register("  Coffee Club ", || panic!("must not reach the phone")), 0);
    assert_eq!(host.register("", || panic!("must not reach the phone")), 0);
    assert_eq!(host.register("Coffee Clubs", || 7), 7);
}

#[test]
fn a_card_goes_out_under_the_apps_own_name_even_when_it_is_closed() {
    let game = FakeGame::default();
    let (host, app) = host_with_app();

    assert!(host.post_card(app, "Your coffee is on its way"));
    assert_eq!(game.take(), Vec::<String>::new(), "only the tick posts");
    host.tick(&game, 1_000);
    assert_eq!(game.take(), ["card Coffee Club: Your coffee is on its way"]);
    assert!(game.log.take().iter().any(|line| line.contains("on its way")));
}

#[test]
fn cards_from_one_app_are_spaced_out_and_cannot_pile_up() {
    let game = FakeGame::default();
    let (host, app) = host_with_app();
    let accepted = (1..=10).filter(|n| host.post_card(app, &format!("card {n}"))).count();
    assert_eq!(accepted, 4);

    host.tick(&game, 1_000);
    host.tick(&game, 2_999);
    assert_eq!(game.take(), ["card Coffee Club: card 1"]);
    host.tick(&game, 3_000);
    assert_eq!(game.take(), ["card Coffee Club: card 2"]);
}

#[test]
fn a_card_needs_a_body_and_an_app() {
    let (host, app) = host_with_app();
    assert!(!host.post_card(app, "   "));
    assert!(!host.post_card(99, "hello"));
}

fn with_bank(balance: u64) -> FakeGame {
    let game = FakeGame::default();
    game.bank.set(Some(balance));
    game
}

/// Asks, lets the host tick, and says what came of it.
fn ask(host: &HostService, game: &FakeGame, app: u8, amount: i64, now_ms: u64) -> MoneyStatus {
    host.tick(game, now_ms);
    let id = if amount < 0 {
        host.request_charge(app, amount.unsigned_abs() as u32, "Coffee")
    } else {
        host.request_payment(app, amount as u32, "Refund")
    };
    assert_ne!(id, 0);
    host.tick(game, now_ms + 16);
    host.money_status(app, id)
}

#[test]
fn a_charge_takes_the_money_and_says_so_on_a_card_naming_the_app() {
    let game = with_bank(100);
    let (host, app) = host_with_app();

    let id = host.request_charge(app, 25, "Coffee");
    assert_eq!(host.money_status(app, id), MoneyStatus::Pending);
    assert_eq!(game.take(), Vec::<String>::new(), "only the tick touches the bank");

    host.tick(&game, 1_000);
    assert_eq!(game.take(), ["bank -25", "card Coffee Club: Charged $25. Coffee"]);
    assert_eq!(host.money_status(app, id), MoneyStatus::Done);
    assert_eq!(host.bank_balance(), Some(75));
    assert!(game.log.take().iter().any(|line| line.contains("Coffee Club") && line.contains("-25")));
}

#[test]
fn a_payment_adds_the_money_and_says_so() {
    let game = with_bank(0);
    let (host, app) = host_with_app();
    assert_eq!(ask(&host, &game, app, 3, 0), MoneyStatus::Done);
    assert_eq!(game.take(), ["bank +3", "card Coffee Club: Paid you $3. Refund"]);
}

#[test]
fn nothing_moves_when_it_should_not() {
    let (host, app) = host_with_app();

    let game = with_bank(10);
    assert_eq!(ask(&host, &game, app, -11, 0), MoneyStatus::NotEnough);

    game.bank.set(None);
    assert_eq!(ask(&host, &game, app, -1, 5_000), MoneyStatus::NoBalance);
    assert_eq!(host.bank_balance(), None);

    game.bank.set(Some(10));
    game.mission.set(true);
    assert_eq!(ask(&host, &game, app, -1, 10_000), MoneyStatus::Blocked);
    assert_eq!(ask(&host, &game, app, 1, 15_000), MoneyStatus::Blocked);

    game.mission.set(false);
    game.bank_refuses.set(true);
    assert_eq!(ask(&host, &game, app, -1, 20_000), MoneyStatus::Refused);

    game.bank_refuses.set(false);
    game.bank.set(Some(i32::MAX as u64));
    assert_eq!(ask(&host, &game, app, 1, 25_000), MoneyStatus::Refused, "the bank holds no more");

    assert_eq!(game.take(), Vec::<String>::new(), "no money moved and no card was posted");
    assert_eq!(game.log.take().len(), 6, "every refusal is logged");
}

#[test]
fn a_runaway_app_gets_one_movement_at_a_time_and_at_most_one_a_second() {
    let game = with_bank(100);
    let (host, app) = host_with_app();

    let first = host.request_charge(app, 1, "");
    assert_eq!(host.request_charge(app, 1, ""), 0, "one is still waiting");
    host.tick(&game, 1_000);
    assert_eq!(host.money_status(app, first), MoneyStatus::Done);

    let second = host.request_charge(app, 1, "");
    host.tick(&game, 1_999);
    assert_eq!(host.money_status(app, second), MoneyStatus::Pending);
    host.tick(&game, 2_000);
    assert_eq!(host.money_status(app, second), MoneyStatus::Done);
}

#[test]
fn a_request_that_cannot_be_right_is_turned_away_at_once() {
    let (host, app) = host_with_app();
    assert_eq!(host.request_charge(app, 0, ""), 0);
    assert_eq!(host.request_payment(app, MAX_MONEY + 1, ""), 0);
    assert_eq!(host.request_charge(99, 5, ""), 0);
    assert_eq!(host.money_status(app, 12345), MoneyStatus::Unknown);
}

#[test]
fn an_app_can_read_the_balance_before_it_has_spent_anything() {
    let game = with_bank(512);
    let (host, _) = host_with_app();
    assert_eq!(host.bank_balance(), None);
    host.tick(&game, 0);
    assert_eq!(host.bank_balance(), Some(512));
}

#[test]
fn no_other_mod_gets_the_buttons_while_an_app_is_on_the_phone() {
    let game = FakeGame::default();
    let (host, app) = host_with_app();

    game.launch(&host, app);
    host.tick(&game, 0);
    assert!(game.focus.get());
    host.set_app_open(app, false);
    host.tick(&game, 16);
    assert!(!game.focus.get());

    game.launch(&host, app);
    host.tick(&game, 32);
    assert!(host.show(app, pixels()));
    game.phone_away.set(true);
    game.phone_owner.set(None);
    host.tick(&game, 48);
    assert!(!game.focus.get(), "the phone was put away without the app saying so");
    assert!(!host.show(app, pixels()), "no queued draws from the previous session");
    game.phone_away.set(false);
    host.tick(&game, 64);
    assert!(!game.focus.get(), "opening the home grid does not restore old focus");

    // A phone rebuild can happen after the worker confirms launch but before the host tick.
    game.launch(&host, app);
    assert!(host.show(app, pixels()));
    game.phone_owner.set(None);
    host.tick(&game, 72);
    assert!(!game.focus.get());
    assert!(!host.show(app, pixels()));

    game.phone_owner.set(Some(7)); // A bundled app takes over.
    host.set_app_open(app, true);
    host.tick(&game, 80);
    assert_eq!(game.phone_owner.get(), Some(7));
    assert!(!game.focus.get());
}

const ORIGINAL: [f32; 3] = [80.0, 120.0, 2.0];
const MEETUP: [f32; 3] = [200.0, 140.0, 2.0];
const OTHER: [f32; 3] = [400.0, 180.0, 2.0];

#[test]
fn destination_waits_for_tick_and_restores_only_its_own_marker() {
    let (host, app) = host_with_app();
    let game = FakeGame::default();
    game.on_map.set(Some(ORIGINAL));
    assert_eq!(host.request_waypoint(app, Some(MEETUP)), 0);
    game.launch(&host, app);
    host.tick(&game, 1);
    let set = host.request_waypoint(app, Some(MEETUP));
    assert_ne!(set, 0);
    assert_eq!(host.waypoint_status(app, set), WaypointStatus::Pending);
    assert_eq!(host.request_waypoint(app, None), 0);
    assert_eq!(game.on_map.get(), Some(ORIGINAL));
    host.tick(&game, 16);
    assert_eq!(host.waypoint_status(app, set), WaypointStatus::Done);
    assert_eq!(game.on_map.get(), Some(MEETUP));

    host.set_app_open(app, false);
    host.tick(&game, 32);
    assert_eq!(game.on_map.get(), Some(MEETUP), "keep guiding after closing the app");
    game.launch(&host, app);
    host.tick(&game, 48);
    let clear = host.request_waypoint(app, None);
    host.tick(&game, 64);
    assert_eq!(host.waypoint_status(app, clear), WaypointStatus::Done);
    assert_eq!(game.on_map.get(), Some(ORIGINAL));

    host.request_waypoint(app, Some(MEETUP));
    host.tick(&game, 80);
    game.on_map.set(Some(OTHER)); // The player put down a different marker.
    host.request_waypoint(app, None);
    host.tick(&game, 96);
    assert_eq!(game.on_map.get(), Some(OTHER));
}

#[test]
fn a_marker_the_map_shows_late_still_belongs_to_the_app() {
    const MINE: [f32; 3] = [500.0, 500.0, 5.0];
    for players_own in [Some(MINE), None] {
        let (host, app) = host_with_app();
        let game = FakeGame::default();
        game.on_map.set(players_own);
        game.map_is_slow.set(true);
        game.launch(&host, app);
        host.tick(&game, 0);
        host.request_waypoint(app, Some(MEETUP));
        host.tick(&game, 16);
        host.tick(&game, 32);
        game.map_catches_up();
        host.tick(&game, 48);
        assert_eq!(game.on_map.get(), Some(MEETUP));

        game.map_is_slow.set(false);
        host.request_waypoint(app, None);
        host.tick(&game, 64);
        assert_eq!(game.on_map.get(), players_own, "back to how the player had it");
    }
}

#[test]
fn a_marker_that_never_shows_does_not_keep_other_apps_waiting() {
    let (host, app) = host_with_app();
    let other = host.register("Pizza Club", || 7);
    let game = FakeGame::default();
    game.map_is_slow.set(true);
    game.launch(&host, app);
    host.tick(&game, 0);
    host.request_waypoint(app, Some(MEETUP));
    for i in 1..200 {
        host.tick(&game, i * 16);
    }
    game.map_is_slow.set(false);
    host.set_app_open(app, false);
    host.tick(&game, 3_300);
    game.launch(&host, other);
    host.tick(&game, 3_316);
    let set = host.request_waypoint(other, Some(MEETUP));
    host.tick(&game, 3_332);
    assert_eq!(host.waypoint_status(other, set), WaypointStatus::Done);
}

#[test]
fn an_app_that_never_opens_gives_the_phone_back() {
    let (host, app) = host_with_app();
    let game = FakeGame::default();
    // Select was pressed on its tile, but the app never heard of it.
    game.phone_owner.set(Some(app));
    host.tick(&game, 0);
    host.tick(&game, 1_000);
    assert_eq!(game.phone_focus(), PhoneFocus::App(app), "it gets some time to answer");
    host.tick(&game, 1_900);
    host.tick(&game, 2_100);
    assert_eq!(game.phone_focus(), PhoneFocus::Home);
    host.tick(&game, 2_116);
    assert!(!game.focus.get(), "the buttons are free again");
}

#[test]
fn a_marker_set_while_the_apps_is_not_shown_yet_is_the_players() {
    const NEW: [f32; 3] = [-700.0, 90.0, 5.0];
    let (host, app) = host_with_app();
    let game = FakeGame::default();
    game.map_is_slow.set(true);
    game.launch(&host, app);
    host.tick(&game, 0);
    host.request_waypoint(app, Some(MEETUP));
    host.tick(&game, 16);
    game.on_map.set(Some(NEW));
    host.tick(&game, 32);
    game.map_is_slow.set(false);
    host.request_waypoint(app, None);
    host.tick(&game, 48);
    assert_eq!(game.on_map.get(), Some(NEW));
}

#[test]
fn navigation_respects_owners_and_refuses_unreliable_game_state() {
    let (host, app) = host_with_app();
    let second = host.register("Second Club", || 7);
    let game = FakeGame::default();
    game.launch(&host, app);
    host.tick(&game, 1);
    assert_eq!(host.request_waypoint(app, Some([f32::NAN, 0.0, 0.0])), 0);
    host.request_waypoint(app, Some(MEETUP));
    host.tick(&game, 16);
    host.set_app_open(app, false);
    host.tick(&game, 32);
    game.launch(&host, second);
    host.tick(&game, 48);

    let clear = host.request_waypoint(second, None);
    host.tick(&game, 64);
    assert_eq!(host.waypoint_status(second, clear), WaypointStatus::Busy);
    assert_eq!(host.waypoint_status(app, clear), WaypointStatus::Unknown);
    assert_eq!(game.on_map.get(), Some(MEETUP));

    game.mission.set(true);
    let set = host.request_waypoint(second, Some(OTHER));
    host.tick(&game, 80);
    assert_eq!(host.waypoint_status(second, set), WaypointStatus::Blocked);
    game.mission.set(false);
    game.map_unreadable.set(true);
    let set = host.request_waypoint(second, Some(OTHER));
    host.tick(&game, 96);
    assert_eq!(host.waypoint_status(second, set), WaypointStatus::Refused);

    let set = host.request_waypoint(second, Some(OTHER));
    host.suspend(&game);
    assert_eq!(host.waypoint_status(second, set), WaypointStatus::Blocked);
    assert_eq!(game.on_map.get(), Some(MEETUP));
}

#[test]
fn a_game_that_stands_still_takes_no_presses() {
    let game = FakeGame::default();
    let (host, _) = host_with_app();
    assert!(!host.game_is_running(0), "not started");
    host.tick(&game, 5_000);
    assert!(host.game_is_running(5_100));
    assert!(!host.game_is_running(6_000), "paused or loading");
}

#[test]
fn money_left_waiting_while_the_game_stood_still_does_not_move() {
    let game = with_bank(100);
    let (host, app) = host_with_app();
    host.tick(&game, 0);
    let id = host.request_charge(app, 25, "");
    // Paused, and perhaps another save loaded.
    host.tick(&game, 60_000);
    assert_eq!(host.money_status(app, id), MoneyStatus::Blocked);
    assert_eq!(game.take(), Vec::<String>::new());
}

#[test]
fn a_money_card_the_game_would_not_take_is_tried_until_it_is() {
    let game = with_bank(100);
    let (host, app) = host_with_app();
    game.cards_refused.set(true);
    assert_eq!(ask(&host, &game, app, -25, 0), MoneyStatus::Done);
    game.cards_refused.set(false);
    host.tick(&game, 32);
    host.tick(&game, 48);
    assert_eq!(game.take(), ["bank -25", "card Coffee Club: Charged $25. Coffee"]);
}

#[test]
fn a_screen_the_phone_cannot_take_yet_is_not_given_up() {
    let game = FakeGame::default();
    let (host, app) = host_with_app();
    game.launch(&host, app);
    assert!(host.show(app, pixels()));
    game.screen_refused.set(true);
    for n in 0..300 {
        host.tick(&game, n * 16);
    }
    game.screen_refused.set(false);
    game.take();
    host.tick(&game, 300 * 16 + 500);
    assert_eq!(game.take(), ["show 6 pixels 2x2"]);
}

#[test]
fn a_name_that_a_card_could_not_show_is_refused() {
    let host = HostService::new();
    for name in ["\u{2615}", "- -", "\u{43a}\u{43e}\u{444}\u{435}"] {
        assert_eq!(host.register(name, || panic!("must not reach the phone")), 0, "{name}");
    }
}
