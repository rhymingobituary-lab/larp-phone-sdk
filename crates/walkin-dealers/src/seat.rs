//! Noticing when the player gets in and out of a vehicle.

use larp_native::native::EntityHandle;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatChange {
    GotIn(EntityHandle),
    GotOut(EntityHandle),
}

/// The vehicle the player was last seen in, if any.
#[derive(Debug, Default)]
pub struct Seat(Option<EntityHandle>);

impl Seat {
    /// Takes in the vehicle the player is in now, and returns what changed.
    pub fn step(&mut self, now_in: Option<EntityHandle>) -> Vec<SeatChange> {
        let was_in = std::mem::replace(&mut self.0, now_in);
        if was_in == now_in {
            return Vec::new();
        }
        was_in.map(SeatChange::GotOut).into_iter().chain(now_in.map(SeatChange::GotIn)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAR: EntityHandle = EntityHandle([7, 1]);
    const OTHER: EntityHandle = EntityHandle([8, 1]);

    #[test]
    fn getting_in_and_out_is_told_once_each() {
        let mut seat = Seat::default();
        assert_eq!(seat.step(None), []);
        assert_eq!(seat.step(Some(CAR)), [SeatChange::GotIn(CAR)]);
        assert_eq!(seat.step(Some(CAR)), []);
        assert_eq!(seat.step(None), [SeatChange::GotOut(CAR)]);
        assert_eq!(seat.step(None), []);
    }

    #[test]
    fn going_straight_from_one_to_another_leaves_the_first() {
        let mut seat = Seat::default();
        seat.step(Some(CAR));
        assert_eq!(seat.step(Some(OTHER)), [SeatChange::GotOut(CAR), SeatChange::GotIn(OTHER)]);
    }
}
