//! Coffee Club: an example phone app in a DLL of its own, to copy from. It shows a list, charges and
//! pays the player through BuckMe, posts phone cards and remembers a number between games.
//!
//! Put `larp_coffee_club.dll` in `Larp/mods/` next to `larp_phone_host.dll`.
//!
//! [`Club`] is what the app does with each button press. [`run`] is the loop that talks to the phone.

use larp_phone_sdk::{
    MoneyStatus, PhoneClient, PhoneListRow, INPUT_BACK, INPUT_DOWN, INPUT_SELECT, INPUT_UP,
};

const PRICE: u32 = 5;
const REFERRAL: u32 = 2;
const ROWS: usize = 4;

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Charge(u32),
    Pay(u32),
    Card(&'static str),
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Order {
    Coffee,
    Referral,
}

pub struct Club {
    selected: usize,
    coffees: u32,
    /// The order whose money is on its way, and its request number.
    order: Option<(Order, Option<u32>)>,
    /// What came of the last order.
    note: &'static str,
}

impl Club {
    pub fn new(coffees: u32) -> Self {
        Self { selected: 0, coffees, order: None, note: "Paid from BuckMe" }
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
        if input & INPUT_DOWN != 0 {
            self.selected = (self.selected + 1) % ROWS;
        } else if input & INPUT_UP != 0 {
            self.selected = (self.selected + ROWS - 1) % ROWS;
        } else if input & INPUT_SELECT != 0 {
            return match self.selected {
                0 => self.order(Order::Coffee, Action::Charge(PRICE)),
                1 => self.order(Order::Referral, Action::Pay(REFERRAL)),
                2 => Some(Action::Card("Time for a coffee?")),
                _ => None,
            };
        }
        None
    }

    fn order(&mut self, order: Order, action: Action) -> Option<Action> {
        if self.order.is_some() {
            return None;
        }
        self.order = Some((order, None));
        Some(action)
    }

    /// Takes the request number the host gave for the last charge or payment.
    pub fn asked(&mut self, request: Option<u32>) {
        match (self.order, request) {
            (Some((order, _)), Some(_)) => self.order = Some((order, request)),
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
        let Some((order, _)) = self.order.take() else {
            return false;
        };
        self.note = match status {
            MoneyStatus::Done => "Paid from BuckMe",
            MoneyStatus::NotEnough => "Not enough money",
            MoneyStatus::Blocked => "Not right now",
            MoneyStatus::NoBalance => "Bank is not answering",
            _ => "Bank said no",
        };
        let coffee = order == Order::Coffee && status == MoneyStatus::Done;
        if coffee {
            self.coffees += 1;
        }
        coffee
    }

    pub fn rows(&self) -> Vec<PhoneListRow> {
        let row = |title: &str, subtitle: &str, badge: String| PhoneListRow {
            title: title.to_owned(),
            subtitle: subtitle.to_owned(),
            badge,
            enabled: true,
        };
        vec![
            row("Buy a coffee", self.note, format!("${PRICE}")),
            row("Refer a friend", "They send you something", format!("+${REFERRAL}")),
            row("Remind me", "Sends a phone card", String::new()),
            row("Coffees so far", "Kept between games", self.coffees.to_string()),
        ]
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
    let saved = phone.load_record(app, RECORD).ok().flatten();
    let saved = saved.and_then(|bytes| bytes.try_into().ok()).map_or(0, u32::from_le_bytes);
    let mut club = Club::new(saved);
    let mut open = false;
    let mut splash_left = 0;
    let mut drawn = None;

    loop {
        std::thread::sleep(std::time::Duration::from_millis(16));

        // Money is settled whether or not the app is still open.
        if let Some(request) = club.waiting() {
            if club.settled(phone.money_status(app, request)) {
                phone.save_record(app, RECORD, &club.coffees().to_le_bytes());
                phone.post_card(app, "Your coffee is on its way");
            }
        }

        if open && !phone.is_phone_open() {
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
            Some(Action::Close) => {
                open = false;
                phone.set_app_open(app, false);
                continue;
            }
            None => {}
        }

        // Only draw what has changed.
        let now = (club.selected(), club.coffees(), club.note, phone.bank_balance());
        if drawn != Some(now)
            && phone.render_list(app, "Coffee Club", BROWN, DARK_BROWN, now.3, &[], 0, &club.rows(), now.0)
        {
            drawn = Some(now);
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
