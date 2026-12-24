//! Leaving the work vehicle in a parking space after a ride or food delivery.

/// How near its place the work vehicle is good enough: nobody has to line it up.
const REACH_M: f32 = 10.0;
/// Looking for a space before the side of a road will do, and before anywhere will.
const ROADSIDE_AFTER_MS: i32 = 6_000;
const ANYWHERE_AFTER_MS: i32 = 20_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParkUp {
    /// Where the ride or delivery ended.
    pub dropoff: [f32; 3],
    /// Where to leave the work vehicle, once found.
    place: Option<[f32; 3]>,
    looking_since_ms: i32,
}

fn away(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl ParkUp {
    pub fn new(dropoff: [f32; 3], now_ms: i32) -> Self {
        Self { dropoff, place: None, looking_since_ms: now_ms }
    }

    pub fn is_looking(&self) -> bool {
        self.place.is_none()
    }

    pub fn may_use_roadside(&self, now_ms: i32) -> bool {
        now_ms.saturating_sub(self.looking_since_ms) >= ROADSIDE_AFTER_MS
    }

    /// There is nowhere near by: then the player parks where they like, as with the other jobs.
    pub fn is_anywhere_fine(&self, now_ms: i32) -> bool {
        self.is_looking() && now_ms.saturating_sub(self.looking_since_ms) >= ANYWHERE_AFTER_MS
    }

    pub fn found(&mut self, place: [f32; 3]) {
        self.place = Some(place);
    }

    /// Someone else has parked there. Not to be asked when the work vehicle itself is there.
    pub fn lost(&mut self, now_ms: i32) {
        self.place = None;
        self.looking_since_ms = now_ms;
    }

    pub fn is_parked(&self, vehicle: [f32; 3]) -> bool {
        self.place.is_some_and(|place| away(place, vehicle) <= REACH_M)
    }

    /// Whether getting out now ends the job. `vehicle` is where it is, or `None` if there is none any
    /// more: the ride or delivery was completed all the same.
    pub fn may_be_paid(&self, vehicle: Option<[f32; 3]>, now_ms: i32) -> bool {
        vehicle.is_none_or(|vehicle| self.is_parked(vehicle)) || self.is_anywhere_fine(now_ms)
    }
}
