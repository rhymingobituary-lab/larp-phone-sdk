//! What SDK apps ask of the host. An app may call from any thread, but the game may only be touched
//! from the host's script tick, so requests are kept here and carried out by [`HostService::tick`].

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, MutexGuard};

use larp_native::bank::MAX_BALANCE;
use larp_native::native::NativeError;
use larp_native::native_phone::PhoneFocus;
use larp_native::waypoint::Step;

use crate::navigation::{WaypointLease, WaypointRequest};
pub use crate::navigation::WaypointStatus;

use crate::records::{app_folder, Records};
pub use crate::records::{Unreadable, MAX_RECORDS, MAX_RECORD_BYTES};
pub use crate::screen::{ListScreen, Screen, SplashScreen};

/// The longest app name accepted, in bytes.
const MAX_NAME: usize = 48;
/// How long to wait before trying a screen the phone would not take.
const DRAW_AGAIN_MS: u64 = 250;
/// A game without a tick for this long takes no presses: it is paused or loading.
const STILL_MS: u64 = 250;
/// Money asked for before a standstill this long is not moved after it: another save may be loaded.
const STALLED_MS: u64 = 1_000;
/// How long an app may take to open after its tile was selected, before the phone is taken back.
const ANSWER_MS: u64 = 2_000;
/// How many money cards the game has not taken are kept to be tried again.
const MAX_UNSAID: usize = 16;
/// How many cards one app may have waiting.
const MAX_WAITING_CARDS: usize = 4;
/// The least time between two cards from one app.
const CARD_EVERY_MS: u64 = 2_000;
/// The most one request may move.
pub const MAX_MONEY: u32 = 1_000_000_000;
/// The least time between two movements of money by one app, so that its cards can be read.
const MONEY_EVERY_MS: u64 = 1_000;
/// How much of an app's reason goes on the card.
const MAX_REASON: usize = 40;

/// What became of a charge or payment. The numbers are part of the C interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum MoneyStatus {
    /// No such request of this app's.
    Unknown = 0,
    /// Not carried out yet.
    Pending = 1,
    Done = 2,
    NotEnough = 3,
    /// A story mission is running, or the player is not in control.
    Blocked = 4,
    /// The balance could not be read.
    NoBalance = 5,
    /// The bank would not move the money.
    Refused = 6,
}

struct Money {
    id: u32,
    delta: i64,
    reason: String,
    status: MoneyStatus,
}

/// The game, as far as the host's tick needs it.
pub trait Game {
    fn set_app_open(&self, handle: u8, open: bool);
    /// Draws on the phone; `false` if the phone could not take it yet.
    fn show(&self, handle: u8, screen: &Screen) -> bool;
    fn is_phone_open(&self) -> bool;
    fn phone_focus(&self) -> PhoneFocus;
    /// While `true`, no other mod may act on the keys and pad buttons.
    fn hold_buttons(&self, hold: bool);
    /// Posts a phone notification card; `false` if the game would not.
    fn post_card(&self, title: &str, body: &str) -> bool;
    /// Whether money must stay where it is: a story mission, or the player is not in control.
    fn money_blocked(&self) -> bool;
    /// The BuckMe balance, if it can be read.
    fn bank_balance(&self) -> Option<u64>;
    /// Adds `delta` to the BuckMe balance, giving the new one, or `None` if nothing moved.
    fn move_money(&self, delta: i64) -> Option<u64>;
    fn log(&self, line: &str);
    fn waypoint_blocked(&self) -> bool {
        true
    }
    fn read_waypoint(&self) -> Result<Option<[f32; 3]>, NativeError> {
        Err(NativeError::ImageUnbound)
    }
    fn write_waypoint(&self, _step: Step) -> bool {
        false
    }
}

struct App {
    name: String,
    open: bool,
    /// Asked for and not yet done.
    open_change: Option<bool>,
    /// The newest screen not yet drawn.
    screen: Option<Screen>,
    next_draw_ms: u64,
    /// Money cards still to be posted.
    unsaid: VecDeque<String>,
    cards: VecDeque<String>,
    next_card_ms: u64,
    /// The last charge or payment asked for.
    money: Option<Money>,
    next_money_ms: u64,
    waypoint: Option<WaypointRequest>,
}

impl App {
    /// Whether the app is open, or will be at the next tick.
    fn wants_open(&self) -> bool {
        self.open_change.unwrap_or(self.open)
    }

    fn drop_waiting_money(&mut self, game: &impl Game) {
        if let Some(money) = self.money.as_mut().filter(|m| m.status == MoneyStatus::Pending) {
            money.status = MoneyStatus::Blocked;
            game.log(&format!(
                "money '{}': {:+} ({}) not done: the game stood still",
                self.name, money.delta, money.reason
            ));
        }
    }

    /// Carries out the waiting charge or payment, if it is time.
    fn settle_money(&mut self, game: &impl Game, now_ms: u64, balance: &mut Option<u64>) {
        if now_ms < self.next_money_ms {
            return;
        }
        let Some(money) = self.money.as_mut().filter(|m| m.status == MoneyStatus::Pending) else {
            return;
        };
        self.next_money_ms = now_ms + MONEY_EVERY_MS;
        let (status, after) = move_checked(game, money.delta);
        money.status = status;
        if let Some(after) = after {
            *balance = Some(after);
            let amount = money.delta.unsigned_abs();
            let what = if money.delta < 0 { "Charged" } else { "Paid you" };
            let body = format!("{what} ${amount}. {}", money.reason);
            if self.unsaid.len() == MAX_UNSAID {
                self.unsaid.pop_front();
            }
            self.unsaid.push_back(body.trim_end().to_owned());
            game.log(&format!(
                "money '{}': {:+} ({}) done, balance ${after}",
                self.name, money.delta, money.reason
            ));
        } else {
            game.log(&format!(
                "money '{}': {:+} ({}) not done: {status:?}",
                self.name, money.delta, money.reason
            ));
        }
    }
}

/// Moves the money if it may be moved: what came of it, and the new balance if it did.
fn move_checked(game: &impl Game, delta: i64) -> (MoneyStatus, Option<u64>) {
    if game.money_blocked() {
        return (MoneyStatus::Blocked, None);
    }
    let Some(balance) = game.bank_balance() else {
        return (MoneyStatus::NoBalance, None);
    };
    let Some(wanted) = balance.checked_add_signed(delta) else {
        return (MoneyStatus::NotEnough, None);
    };
    if wanted > MAX_BALANCE as u64 {
        return (MoneyStatus::Refused, None);
    }
    match game.move_money(delta) {
        Some(after) => (MoneyStatus::Done, Some(after)),
        None => (MoneyStatus::Refused, None),
    }
}

#[derive(Default)]
struct State {
    apps: BTreeMap<u8, App>,
    /// As of the last tick.
    balance: Option<u64>,
    last_request: u32,
    last_tick_ms: Option<u64>,
    waypoint: Option<WaypointLease>,
    /// The app that has the phone without having opened, and since when.
    unanswered: Option<(u8, u64)>,
}

#[derive(Default)]
pub struct HostService {
    state: Mutex<State>,
    /// Apart from `state`, so that writing a file never holds up the game's tick.
    records: Mutex<Option<Records>>,
}

impl HostService {
    pub const fn new() -> Self {
        Self {
            state: Mutex::new(State {
                apps: BTreeMap::new(),
                balance: None,
                last_request: 0,
                last_tick_ms: None,
                waypoint: None,
                unanswered: None,
            }),
            records: Mutex::new(None),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // A panic elsewhere must not take the host down with it.
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Takes a new app, giving it the handle `add_to_phone` returns. `0` if the name will not do, is
    /// taken, or the phone has no room.
    pub fn register(&self, name: &str, add_to_phone: impl FnOnce() -> u8) -> u8 {
        let name = name.trim();
        let mut state = self.state();
        // Cards are titled with the name, and only Latin letters and digits are sure to show.
        let showable = name.chars().any(|c| c.is_ascii_alphanumeric());
        if !showable || name.len() > MAX_NAME || state.apps.values().any(|a| a.name == name) {
            return 0;
        }
        let handle = add_to_phone();
        if handle != 0 {
            let app = App {
                name: name.to_owned(),
                open: false,
                open_change: None,
                screen: None,
                next_draw_ms: 0,
                unsaid: VecDeque::new(),
                cards: VecDeque::new(),
                next_card_ms: 0,
                money: None,
                next_money_ms: 0,
                waypoint: None,
            };
            state.apps.insert(handle, app);
        }
        handle
    }

    pub fn set_app_open(&self, handle: u8, open: bool) {
        if let Some(app) = self.state().apps.get_mut(&handle) {
            app.open_change = Some(open);
            if !open {
                app.screen = None;
            }
        }
    }

    /// Keeps `screen` to be drawn at the next tick. `false` unless the app is open.
    pub fn show(&self, handle: u8, screen: Screen) -> bool {
        match self.state().apps.get_mut(&handle) {
            Some(app) if app.wants_open() => {
                app.screen = Some(screen);
                app.next_draw_ms = 0;
                true
            }
            _ => false,
        }
    }

    /// Queues a card, titled with the app's name. `false` if there is nothing to say or too many wait.
    pub fn post_card(&self, handle: u8, body: &str) -> bool {
        let body = body.trim();
        match self.state().apps.get_mut(&handle) {
            Some(app) if !body.is_empty() && app.cards.len() < MAX_WAITING_CARDS => {
                app.cards.push_back(body.to_owned());
                true
            }
            _ => false,
        }
    }

    /// Asks to take `amount` from the player. Gives a request number, or `0` if the request will not
    /// do or the app's last one is still waiting.
    pub fn request_charge(&self, handle: u8, amount: u32, reason: &str) -> u32 {
        self.request_money(handle, -i64::from(amount), reason)
    }

    /// Like [`Self::request_charge`], but pays the player.
    pub fn request_payment(&self, handle: u8, amount: u32, reason: &str) -> u32 {
        self.request_money(handle, i64::from(amount), reason)
    }

    fn request_money(&self, handle: u8, delta: i64, reason: &str) -> u32 {
        let mut state = self.state();
        let State { apps, last_request, .. } = &mut *state;
        let Some(app) = apps.get_mut(&handle) else {
            return 0;
        };
        let waiting = app.money.as_ref().is_some_and(|m| m.status == MoneyStatus::Pending);
        if delta == 0 || delta.unsigned_abs() > u64::from(MAX_MONEY) || waiting {
            return 0;
        }
        *last_request = last_request.checked_add(1).unwrap_or(1);
        let reason = reason.trim().chars().take(MAX_REASON).collect();
        app.money = Some(Money { id: *last_request, delta, reason, status: MoneyStatus::Pending });
        *last_request
    }

    pub fn money_status(&self, handle: u8, request: u32) -> MoneyStatus {
        self.state()
            .apps
            .get(&handle)
            .and_then(|app| app.money.as_ref())
            .filter(|money| money.id == request)
            .map_or(MoneyStatus::Unknown, |money| money.status)
    }

    /// Queues one waypoint command per foreground app for the game thread.
    pub fn request_waypoint(&self, handle: u8, destination: Option<[f32; 3]>) -> u32 {
        if destination.is_some_and(|point| point == [0.0; 3] || !point.iter().all(|v| v.is_finite())) {
            return 0;
        }
        let mut state = self.state();
        let State { apps, last_request, .. } = &mut *state;
        let Some(app) = apps.get_mut(&handle) else {
            return 0;
        };
        let pending = app.waypoint.as_ref().is_some_and(|r| r.status == WaypointStatus::Pending);
        if !app.wants_open() || pending {
            return 0;
        }
        *last_request = last_request.checked_add(1).unwrap_or(1);
        app.waypoint = Some(WaypointRequest {
            id: *last_request,
            destination,
            status: WaypointStatus::Pending,
        });
        *last_request
    }

    pub fn waypoint_status(&self, handle: u8, request: u32) -> WaypointStatus {
        self.state()
            .apps
            .get(&handle)
            .and_then(|app| app.waypoint.as_ref())
            .filter(|waypoint| waypoint.id == request)
            .map_or(WaypointStatus::Unknown, |waypoint| waypoint.status)
    }

    /// The game reported that there is no player. Discard UI and forget waypoint ownership.
    pub fn suspend(&self, game: &impl Game) {
        let mut state = self.state();
        state.waypoint = None;
        state.balance = None;
        state.last_tick_ms = None;
        let focus = game.phone_focus();
        for (&handle, app) in &mut state.apps {
            if focus == PhoneFocus::App(handle) || (app.open && focus == PhoneFocus::LegacyApp) {
                game.set_app_open(handle, false);
            }
            app.open = false;
            app.open_change = None;
            app.screen = None;
            app.drop_waiting_money(game);
            if let Some(request) = app.waypoint.as_mut().filter(|r| r.status == WaypointStatus::Pending) {
                request.status = WaypointStatus::Blocked;
            }
        }
        game.hold_buttons(false);
    }

    /// Whether the game has ticked just now, so that a press is meant for the app and not for a
    /// pause menu or a loading screen.
    pub fn game_is_running(&self, now_ms: u64) -> bool {
        self.state().last_tick_ms.is_some_and(|last| now_ms.saturating_sub(last) < STILL_MS)
    }

    /// The BuckMe balance as of the last tick, if it could be read.
    pub fn bank_balance(&self) -> Option<u64> {
        self.state().balance
    }

    /// Where apps' records are kept. Without this nothing can be saved.
    pub fn keep_records_in(&self, root: impl Into<std::path::PathBuf>) {
        *self.records.lock().unwrap_or_else(|p| p.into_inner()) = Some(Records::new(root));
    }

    /// Writes a record of this app's. File work is done on the caller's thread.
    pub fn save_record(&self, handle: u8, record: &str, data: &[u8]) -> bool {
        self.with_records(handle, |records, folder| records.save(folder, record, data))
            .unwrap_or(false)
    }

    /// `Ok(None)` if the app has no such record yet.
    pub fn load_record(&self, handle: u8, record: &str) -> Result<Option<Vec<u8>>, Unreadable> {
        self.with_records(handle, |records, folder| records.load(folder, record))
            .unwrap_or(Err(Unreadable))
    }

    fn with_records<R>(&self, handle: u8, use_them: impl FnOnce(&Records, &str) -> R) -> Option<R> {
        let folder = app_folder(&self.state().apps.get(&handle)?.name);
        let records = self.records.lock().unwrap_or_else(|p| p.into_inner());
        records.as_ref().map(|records| use_them(records, &folder))
    }

    /// Carries out what apps have asked for. Call from a validated script tick only.
    pub fn tick(&self, game: &impl Game, now_ms: u64) {
        let mut state = self.state();
        let State { apps, balance, last_tick_ms, waypoint, unanswered, .. } = &mut *state;
        let stalled = last_tick_ms.replace(now_ms).is_some_and(|last| now_ms.saturating_sub(last) > STALLED_MS);
        if apps.is_empty() {
            return;
        }
        *balance = game.bank_balance();
        if waypoint.is_some() {
            if let Ok(on_map) = game.read_waypoint() {
                WaypointLease::notice_replacement(waypoint, on_map);
            }
        }
        let phone_open = game.is_phone_open();
        let mut focus = game.phone_focus();
        for (&handle, app) in apps.iter_mut() {
            if stalled {
                app.drop_waiting_money(game);
            }
            if let Some(open) = app.open_change.take() {
                // The bridge claims the phone as soon as Select launches a tile. If the home
                // grid was rebuilt in the meantime, a queued open must not claim it again.
                if !open || (phone_open && focus.owns(handle)) {
                    game.set_app_open(handle, open);
                    focus = game.phone_focus();
                }
                app.open = open && focus.owns(handle);
            } else if !focus.owns(handle) {
                app.open = false;
            }
            if !app.open {
                app.screen = None;
            }
            if let Some(request) = app.waypoint.as_mut().filter(|r| r.status == WaypointStatus::Pending) {
                request.status = if !app.open || stalled || game.waypoint_blocked() {
                    WaypointStatus::Blocked
                } else {
                    WaypointLease::settle(waypoint, game, handle, request.destination)
                };
            }
            if now_ms >= app.next_draw_ms {
                if let Some(screen) = app.screen.take() {
                    if !game.show(handle, &screen) {
                        app.screen = Some(screen);
                        app.next_draw_ms = now_ms + DRAW_AGAIN_MS;
                    }
                }
            }
            if now_ms >= app.next_card_ms {
                if let Some(body) = app.cards.pop_front() {
                    app.next_card_ms = now_ms + CARD_EVERY_MS;
                    let posted = game.post_card(&app.name, &body);
                    game.log(&format!("card from '{}': {body} (posted={posted})", app.name));
                }
            }
            app.settle_money(game, now_ms, balance);
            if app.unsaid.front().is_some_and(|body| game.post_card(&app.name, body)) {
                app.unsaid.pop_front();
            }
        }
        // Otherwise the phone would answer to no button for as long as it is up.
        let silent = match focus {
            PhoneFocus::App(handle) if !stalled && apps.get(&handle).is_some_and(|app| !app.wants_open()) => Some(handle),
            _ => None,
        };
        *unanswered = silent.map(|handle| match *unanswered {
            Some((before, since)) if before == handle => (handle, since),
            _ => (handle, now_ms),
        });
        if let Some((handle, _)) = unanswered.take_if(|(_, since)| now_ms.saturating_sub(*since) >= ANSWER_MS) {
            game.log(&format!("app {handle} was selected but did not open: back to the home screen"));
            game.set_app_open(handle, false);
            focus = game.phone_focus();
        }
        let sdk_focused = match focus {
            PhoneFocus::Home => false,
            PhoneFocus::App(handle) => apps.contains_key(&handle),
            PhoneFocus::LegacyApp => apps.values().any(|app| app.open),
        };
        game.hold_buttons(phone_open && sdk_focused);
    }
}
