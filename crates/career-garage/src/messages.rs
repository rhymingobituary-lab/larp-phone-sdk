//! WageSlave's task messages, each short enough for one native phone card.

use crate::jobs::JobKind;
use larp_native::notify::fits_on_card;

pub const PARK_AND_GET_OUT: &str = "All done. Park and get out to get paid";
pub const PARK_THE_TAXI: &str = "Park the taxi to get paid";
pub const PARK_THE_SCOOTER: &str = "Park the scooter to get paid";
pub const PARK_THE_DELIVERY_CAR: &str = "Park the delivery car to get paid";
pub const PARK_AND_GET_OFF: &str = "All done. Park and get off to get paid";
pub const ENDED_EARLY: &str = "Shift ended. No pay.";
pub const MISSION_ENDED: &str = "Mission on: shift ended, no pay";
pub const END_SHIFT_FIRST: &str = "End your shift first";
pub const COLLECT_ORDER: &str = "Pick up the food";
pub const TAKE_TO_CAR: &str = "Take the food to your bike";
pub const ORDER_FIRST: &str = "Collect the food first";
pub const ORDER_DROPPED: &str = "You dropped the food. Pick it up";
pub const DROP_FOOD: &str = "Set down: E / D-pad Right";
pub const DELIVER_FOOD: &str = "Deliver the food";
pub const GETTING_IN: &str = "Wait for your passenger to get in";
pub const PASSENGER_LOST: &str = "Passenger lost. Ride over, no pay";
pub const UNHITCH: &str = "Stop and unhitch: E / D-pad Right";
pub const TRAILER_OFF: &str = "Trailer came off. Back up, press E";
pub const TRAILER_ON: &str = "Trailer hitched. Carry on";
pub const TRUCK_LOST: &str = "Truck lost. Job over, no pay";
pub const NO_TRAILER: &str = "Leave the trailer. Drive on";
pub const TRAILER_LOST: &str = "Trailer lost. Job over, no pay";
pub const NO_PARKING_YET: &str = "No free parking yet. Please wait";

/// Which side of the Lüser app a job is on, or `None` for WageSlave's own.
pub const fn luser_brand(job: JobKind) -> Option<&'static str> {
    match job {
        JobKind::Taxi => Some("Lüser"),
        JobKind::Food => Some("Lüser Eats"),
        _ => None,
    }
}

/// Sent when a shift starts: what to get first, and where.
pub fn start(job: JobKind, vehicle: &str, venue: &str) -> String {
    let what = if job.is_hand_delivered() { COLLECT_ORDER.into() } else { format!("Get your {vehicle}") };
    let with_venue = format!("{what} at {venue}");
    if fits_on_card(&with_venue) { with_venue } else { what }
}

/// Who a shift's pay comes from: Lüser for its own jobs, else the business.
pub fn payer(job: JobKind, venue: &str) -> String {
    luser_brand(job).unwrap_or(venue).into()
}

pub fn get_in(vehicle: &str, is_bike: bool) -> String {
    format!("Get {} your {vehicle} to start", if is_bike { "on" } else { "in" })
}

pub fn vehicle_missing(vehicle: &str) -> String {
    format!("{vehicle} is missing. Use another one")
}

/// The BuckMe card for a shift's pay; `new_level` is set when the shift raised it.
pub fn paid(sender: &str, amount: u64, new_level: Option<u8>, credited: bool) -> String {
    if !credited {
        return format!("Payment of ${} failed", dollars(amount));
    }
    let text = format!("${} from {sender}", dollars(amount));
    // A long venue name leaves no room for the level, which the Jobs list also shows.
    new_level
        .map(|level| format!("{text} (Lv.{level})"))
        .filter(|with_level| fits_on_card(with_level))
        .unwrap_or(text)
}

/// Whose name is on the fee: an app that is also what it calls the player.
pub fn employer(job: JobKind) -> &'static str {
    if luser_brand(job).is_some() { "Lüser" } else { "WageSlave" }
}

/// Follows [`paid`]: why so little is left of the listed pay. One message, on two
/// cards as it is too long for one.
pub fn rental_fee(job: JobKind, earned: u64, kept: u64) -> [String; 2] {
    let fee = dollars(earned.saturating_sub(kept));
    [
        format!("As part of your contract we have deducted ${fee}"),
        format!("for your vehicle rental! Thanks, {}!", employer(job)),
    ]
}

fn dollars(amount: u64) -> String {
    let s = amount.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}
