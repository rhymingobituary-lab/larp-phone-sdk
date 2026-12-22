//! Daily in-game rent payout clock preventing duplicate or backwards-clock payouts.

use crate::catalog::{Catalog, PropertyId};
use crate::ledger::Ledger;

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
    /// - Repeated ticks on the same day or clock moving backwards pay **zero**.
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
        let Some(last_paid) = ledger.last_paid_day() else {
            ledger.set_last_paid_day(current_game_day);
            return Vec::new();
        };

        // Same day or clock moved backwards -> never pay twice.
        if current_game_day <= last_paid {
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
                    amount: entry.daily_rent,
                });
            }
        }
        payments
    }
}
