//! One sale notice per visit, with a short handoff to the native phone.

use std::time::{Duration, Instant};

use crate::catalog::{Catalog, Point, PropertyId};
use crate::ledger::Ledger;

/// Catalog pins identify entrances. Keep the notice closer than the purchase tab's search radius.
const ARRIVAL_RADIUS_M: f32 = 12.0;
const DEPARTURE_RADIUS_M: f32 = 16.0;
pub const NOTICE_DURATION: Duration = Duration::from_secs(8);
const PHONE_OPEN_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct SaleArrival {
    visit: Option<PropertyId>,
    notice_until: Option<Instant>,
    open_until: Option<Instant>,
}

impl SaleArrival {
    /// Returns the listing to announce on arrival. Moving a few steps by the entrance
    /// does not announce the same listing again.
    pub fn observe(
        &mut self,
        catalog: &Catalog,
        ledger: &Ledger,
        player: Point,
        can_announce: bool,
    ) -> Option<PropertyId> {
        if self.visit.is_some_and(|id| {
            !ledger.is_owned(id)
                && catalog
                    .get_listing(id)
                    .is_some_and(|entry| player.distance_to(entry.position) <= DEPARTURE_RADIUS_M)
        }) {
            return None;
        }
        *self = Self::default();
        if !can_announce {
            return None;
        }
        let id = catalog
            .near(player, ARRIVAL_RADIUS_M)
            .into_iter()
            .find(|&id| !ledger.is_owned(id))?;
        self.visit = Some(id);
        Some(id)
    }

    pub fn notice_posted(&mut self, now: Instant) {
        self.notice_until = Some(now + NOTICE_DURATION);
    }

    /// Consume a live notice. Give the player's stock phone-open input time to
    /// raise the handset before the app takes the phone's focus.
    pub fn accept_notice(&mut self, now: Instant) {
        if self.notice_until.take().is_some_and(|until| now < until) {
            self.open_until = Some(now + PHONE_OPEN_TIMEOUT);
        }
    }

    pub fn pending_listing(&self, now: Instant) -> Option<PropertyId> {
        self.open_until.filter(|&until| now < until)?;
        self.visit
    }

    pub fn cancel_shortcut(&mut self) {
        self.notice_until = None;
        self.open_until = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{PriceTier, PropertyEntry, PropertyKind};

    #[test]
    fn a_notice_opens_once_and_expires_at_the_end_of_each_window() {
        let id = PropertyId(1);
        let entrance = Point::new(4.0, 1.0, 0.0);
        let catalogue = Catalog::filter_eligible(vec![PropertyEntry {
            id,
            name: "Test Cantina".into(),
            neighborhood: "Ambrosia",
            tier: PriceTier::Town,
            kind: PropertyKind::Restaurant,
            position: entrance,
            price: 180_000,
            daily_rent: 720,
            address: String::new(),
        }]);
        let ledger = Ledger::new();
        let mut arrival = SaleArrival::default();
        let now = Instant::now();
        let just_outside = Point::new(17.0, 1.0, 0.0);
        let departed = Point::new(24.0, 1.0, 0.0);

        assert_eq!(arrival.observe(&catalogue, &ledger, entrance, false), None);
        assert_eq!(
            arrival.observe(&catalogue, &ledger, entrance, true),
            Some(id)
        );
        arrival.accept_notice(now);
        assert_eq!(arrival.pending_listing(now), None);
        arrival.notice_posted(now);
        arrival.accept_notice(now);
        assert_eq!(arrival.pending_listing(now), Some(id));
        assert_eq!(arrival.pending_listing(now + PHONE_OPEN_TIMEOUT), None);
        arrival.cancel_shortcut();
        assert_eq!(arrival.pending_listing(now), None);

        assert_eq!(
            arrival.observe(&catalogue, &ledger, just_outside, true),
            None
        );
        assert_eq!(arrival.observe(&catalogue, &ledger, entrance, true), None);
        assert_eq!(arrival.observe(&catalogue, &ledger, departed, true), None);
        assert_eq!(
            arrival.observe(&catalogue, &ledger, entrance, true),
            Some(id)
        );
        arrival.notice_posted(now);
        arrival.accept_notice(now + NOTICE_DURATION);
        assert_eq!(arrival.pending_listing(now + NOTICE_DURATION), None);
    }
}
