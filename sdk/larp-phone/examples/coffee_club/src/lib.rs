//! Coffee Club: an example phone app in a DLL of its own, to copy from. It shows a list, charges and
//! pays the player through BuckMe, posts phone cards, saves the count and sets a meetup waypoint.
//!
//! Put `larp_coffee_club.dll` in `Larp/mods/` next to `larp_phone_host.dll`.
//!
//! [`Club`] is what the app does with each button press. [`run`] is the loop that talks to the phone.

use larp_phone_sdk::{
    MoneyStatus, PhoneClient, PhoneListRow, Unreadable, INPUT_BACK, INPUT_DOWN, INPUT_SELECT,
    INPUT_UP, WaypointStatus,
};

const PRICE: u32 = 5;
const REFERRAL: u32 = 2;

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Charge(u32),
    Pay(u32),
    Card(&'static str),
    SetDestination,
    ClearDestination,
    Close,
}

/// The rows of the list. To add one, add it here, to [`MENU`], and to the two matches over it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Item {
    Buy,
    Refer,
    Remind,
    Count,
    Navigate,
    ClearRoute,
}

const MENU: [Item; 6] = [Item::Buy, Item::Refer, Item::Remind, Item::Count, Item::Navigate, Item::ClearRoute];
// Existing game POI, Pizza Pete in Crosstown (see career-garage/src/venues.rs).
const MEETUP: [f32; 3] = [-596.4, 654.2, 3.3];

pub struct Club {
    selected: usize,
    coffees: u32,
    /// Whether the saved number was read, so that writing it loses nothing.
    keeps: bool,
    /// The order whose money is on its way, and its request number.
    order: Option<(Item, Option<u32>)>,
    /// What came of the last order.
    note: &'static str,
    waypoint_available: bool,
    route_note: &'static str,
}

impl Club {
    pub fn new(coffees: u32) -> Self {
        Self {
            selected: 0,
            coffees,
            keeps: true,
            order: None,
            note: "Paid from BuckMe",
            waypoint_available: false,
            route_note: "Pizza Pete, Crosstown",
        }
    }

    /// Starts from the saved record. One that is there but cannot be read is not written over.
    pub fn from_record(record: Result<Option<Vec<u8>>, Unreadable>) -> Self {
        let saved = match record {
            Ok(None) => Some(0),
            Ok(Some(bytes)) => bytes.try_into().ok().map(u32::from_le_bytes),
            Err(Unreadable) => None,
        };
        Self { keeps: saved.is_some(), ..Self::new(saved.unwrap_or(0)) }
    }

    /// What to save, if anything may be.
    pub fn record(&self) -> Option<[u8; 4]> {
        self.keeps.then_some(self.coffees.to_le_bytes())
    }

    pub fn coffees(&self) -> u32 {
        self.coffees
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    /// The request number to ask the bank about.
    pub fn waiting(&self) -> Option<u32> {
        self.order.and_then(|(_, request)| request)
    }

    pub fn press(&mut self, input: u32) -> Option<Action> {
        if input & INPUT_BACK != 0 {
            return Some(Action::Close);
        }
        let rows = self.menu().len();
        if input & INPUT_DOWN != 0 {
            self.selected = (self.selected + 1) % rows;
        } else if input & INPUT_UP != 0 {
            self.selected = (self.selected + rows - 1) % rows;
        } else if input & INPUT_SELECT != 0 {
            return match self.menu()[self.selected] {
                Item::Buy => self.order(Item::Buy, Action::Charge(PRICE)),
                Item::Refer => self.order(Item::Refer, Action::Pay(REFERRAL)),
                Item::Remind => Some(Action::Card("Time for a coffee?")),
                Item::Count => None,
                Item::Navigate => Some(Action::SetDestination),
                Item::ClearRoute => Some(Action::ClearDestination),
            };
        }
        None
    }

    fn order(&mut self, item: Item, action: Action) -> Option<Action> {
        if self.order.is_some() {
            return None;
        }
        self.order = Some((item, None));
        Some(action)
    }

    /// Takes the request number the host gave for the last charge or payment.
    pub fn asked(&mut self, request: Option<u32>) {
        match (self.order, request) {
            (Some((item, _)), Some(_)) => self.order = Some((item, request)),
            _ => {
                self.order = None;
                self.note = "Try again in a moment";
            }
        }
    }

    /// Takes what became of the waiting request. `true` if that was one more coffee.
    pub fn settled(&mut self, status: MoneyStatus) -> bool {
        if status == MoneyStatus::Pending {
            return false;
        }
        let Some((item, _)) = self.order.take() else {
            return false;
        };
        self.note = match status {
            MoneyStatus::Done => "Paid from BuckMe",
            MoneyStatus::NotEnough => "Not enough money",
            MoneyStatus::Blocked => "Not right now",
            MoneyStatus::NoBalance => "Bank is not answering",
            _ => "Bank said no",
        };
        let coffee = item == Item::Buy && status == MoneyStatus::Done;
        if coffee {
            self.coffees += 1;
        }
        coffee
    }

    pub fn enable_waypoint(&mut self, available: bool) {
        self.waypoint_available = available;
        self.selected = self.selected.min(self.menu().len() - 1);
    }

    fn menu(&self) -> &[Item] {
        if self.waypoint_available { &MENU } else { &MENU[..4] }
    }

    fn waypoint_result(&mut self, clearing: bool, status: WaypointStatus) {
        self.route_note = match status {
            WaypointStatus::Done if clearing => "Pizza Pete, Crosstown",
            WaypointStatus::Done => "Waypoint set for Pizza Pete",
            WaypointStatus::Pending => "Updating your waypoint…",
            WaypointStatus::Busy => "Another app has a destination",
            WaypointStatus::Blocked => "Try again in free roam",
            _ => "Waypoint unavailable",
        };
    }

    pub fn rows(&self) -> Vec<PhoneListRow> {
        self.menu().iter().map(|&item| self.row(item)).collect()
    }

    fn row(&self, item: Item) -> PhoneListRow {
        let kept = if self.keeps { "Kept between games" } else { "Old count unreadable" };
        let (title, subtitle, badge) = match item {
            Item::Buy => ("Buy a coffee", self.note, format!("${PRICE}")),
            Item::Refer => ("Refer a friend", "They send you something", format!("+${REFERRAL}")),
            Item::Remind => ("Remind me", "Sends a phone card", String::new()),
            Item::Count => ("Coffees so far", kept, self.coffees.to_string()),
            Item::Navigate => ("Navigate to meetup", self.route_note, String::new()),
            Item::ClearRoute => ("Clear meetup route", "Restore your previous waypoint", String::new()),
        };
        PhoneListRow {
            title: title.to_owned(),
            subtitle: subtitle.to_owned(),
            badge,
            enabled: true,
        }
    }
}

const BROWN: u32 = 0x00B4_5309;
const DARK_BROWN: u32 = 0x0045_1A03;
/// The name of the saved record.
const RECORD: &str = "coffees";

/// Waits for the host and registers the app.
fn join() -> Option<(PhoneClient, u8)> {
    let pause = || std::thread::sleep(std::time::Duration::from_millis(500));
    let phone = loop {
        match PhoneClient::try_connect() {
            Some(phone) if phone.is_ready() => break phone,
            _ => pause(),
        }
    };
    // The phone may still be settling; a minute of refusals means something else is wrong.
    for _ in 0..120 {
        if let Some(app) = phone.register_app("Coffee Club", None, BROWN, DARK_BROWN, 20) {
            return Some((phone, app));
        }
        pause();
    }
    None
}

/// The app's own thread. The host does everything that touches the game on the game's thread.
pub fn run() {
    let Some((phone, app)) = join() else {
        return;
    };
    let mut club = Club::from_record(phone.load_record(app, RECORD));
    club.enable_waypoint(phone.waypoint_available());
    let mut waypoint_request = None;
    let mut open = false;
    let mut splash_left = 0;
    let mut drawn = None;

    loop {
        std::thread::sleep(std::time::Duration::from_millis(16));

        // Money is settled whether or not the app is still open.
        if let Some(request) = club.waiting() {
            if club.settled(phone.money_status(app, request)) {
                if let Some(record) = club.record() {
                    phone.save_record(app, RECORD, &record);
                }
                phone.post_card(app, "Your coffee is on its way");
            }
        }

        if let Some((request, clearing)) = waypoint_request {
            let status = phone.destination_status(app, request);
            if status != WaypointStatus::Pending {
                club.waypoint_result(clearing, status);
                waypoint_request = None;
            }
        }

        if open && (!phone.is_phone_open() || !phone.is_app_open()) {
            open = false;
            phone.set_app_open(app, false);
        }
        if !open && phone.poll_launch(app) {
            open = true;
            splash_left = 45;
            drawn = None;
            phone.set_app_open(app, true);
            phone.render_splash(app, "coffee", "club", "Leonida runs on it", BROWN, DARK_BROWN, false);
        }
        if !open {
            continue;
        }

        let input = phone.poll_input(app);
        if splash_left > 0 {
            // Input is read and thrown away, or the press that opened the app would buy a coffee.
            splash_left -= 1;
            continue;
        }
        match club.press(input) {
            Some(Action::Charge(amount)) => club.asked(phone.charge(app, amount, "One coffee")),
            Some(Action::Pay(amount)) => club.asked(phone.pay(app, amount, "Referral")),
            Some(Action::Card(body)) => {
                phone.post_card(app, body);
            }
            Some(action @ (Action::SetDestination | Action::ClearDestination)) => {
                if waypoint_request.is_none() {
                    let clearing = action == Action::ClearDestination;
                    let request = if clearing {
                        phone.clear_destination(app)
                    } else {
                        phone.set_destination(app, MEETUP)
                    };
                    waypoint_request = request.map(|id| (id, clearing));
                    club.waypoint_result(clearing, if request.is_some() {
                        WaypointStatus::Pending
                    } else {
                        WaypointStatus::Blocked
                    });
                }
            }
            Some(Action::Close) => {
                open = false;
                phone.set_app_open(app, false);
                continue;
            }
            None => {}
        }

        // Only draw what has changed.
        let balance = phone.bank_balance();
        let shown = (club.selected(), club.coffees(), club.note, club.route_note, balance);
        if drawn != Some(shown)
            && phone.render_list(
                app,
                "Coffee Club",
                BROWN,
                DARK_BROWN,
                balance,
                &[],
                0,
                &club.rows(),
                club.selected(),
            )
        {
            drawn = Some(shown);
        }
    }
}

#[cfg(windows)]
#[no_mangle]
pub extern "system" fn DllMain(_: *mut std::ffi::c_void, reason: u32, _: *mut std::ffi::c_void) -> i32 {
    const PROCESS_ATTACH: u32 = 1;
    if reason == PROCESS_ATTACH {
        // Nothing may be waited for here, only started.
        std::thread::spawn(run);
    }
    1
}
