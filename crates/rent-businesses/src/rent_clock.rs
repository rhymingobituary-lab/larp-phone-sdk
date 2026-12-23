//! Daily in-game rent payout clock preventing duplicate or backwards-clock payouts.

use crate::catalog::{Catalog, PropertyId};
use crate::ledger::Ledger;
use crate::settings::RentModifier;

/// Orders in-game calendar dates; only comparisons are meaningful. `month` counts from 0, as the
/// game does.
pub fn day_number(year: i32, month: i32, day_of_month: i32) -> u32 {
    let days = i64::from(year) * 372 + i64::from(month) * 31 + i64::from(day_of_month);
    days.clamp(0, i64::from(u32::MAX - 1)) as u32
}

/// One day's rent payout for a single owned property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RentPayment {
    pub day: u32,
    pub property_id: PropertyId,
    pub amount: u64,
}

/// Pure daily rent payout state machine.
pub struct RentClock;

impl RentClock {
    /// Computes rent payments due for `current_game_day`.
    ///
    /// Rules:
    /// - First observed day initializes the clock without paying retroactively.
    /// - Repeated ticks on the same day pay **zero**.
    /// - A date in the past means an earlier save was loaded. That pays zero, and rent resumes from
    ///   there: the bank balance went back with the save, so those days are due again.
    /// - If multiple days skipped (e.g. sleeping/fast-forward), caps catch-up to 1 day per
    ///   advance policy (or exact missed days up to `max_catchup_days`, default 1) so
    ///   time-skip bugs cannot exploit infinite rent.
    /// - Any property currently under an active gang takeover (`suspended_property`) is skipped.
    pub fn advance(
        current_game_day: u32,
        catalog: &Catalog,
        ledger: &mut Ledger,
        suspended_property: Option<PropertyId>,
    ) -> Vec<RentPayment> {
        Self::advance_with_modifier(
            current_game_day, catalog, ledger, suspended_property, RentModifier::Standard,
        )
    }

    /// Uses the configured multiplier for any freshly due payout.
    pub fn advance_with_modifier(
        current_game_day: u32,
        catalog: &Catalog,
        ledger: &mut Ledger,
        suspended_property: Option<PropertyId>,
        modifier: RentModifier,
    ) -> Vec<RentPayment> {
        let Some(last_paid) = ledger.last_paid_day() else {
            ledger.set_last_paid_day(current_game_day);
            return Vec::new();
        };

        if current_game_day <= last_paid {
            ledger.set_last_paid_day(current_game_day);
            return Vec::new();
        }

        // Single-day payout policy per day transition (prevents save/time-skip rent exploits).
        ledger.set_last_paid_day(current_game_day);
        let mut payments = Vec::new();
        let owned_ids: Vec<PropertyId> = ledger.owned_list().iter().map(|p| p.id).collect();
        for prop_id in owned_ids {
            if suspended_property == Some(prop_id) {
                continue;
            }
            if let Some(entry) = catalog.get(prop_id) {
                payments.push(RentPayment {
                    day: current_game_day,
                    property_id: prop_id,
                    amount: modifier.apply(entry.daily_rent),
                });
            }
        }
        payments
    }
}
