//! Carrying an order by hand: picked up, put away in the car, dropped when attacked, handed over.

/// Game time after a drop before the order can be picked up again, so that it is not back in the
/// player's hands while they are still getting up.
pub const PICK_UP_AGAIN_MS: i32 = 3_000;
const DROPPED_REACH_M: f32 = 2.5;
/// Game time on foot and unhurt before the order comes out again, so that a crash that throws the
/// rider does not cost them the food.
pub const STEADY_MS: i32 = 500;

/// Game time beside the order after which the player is made to pick it up, for want of using the
/// game's own prompt.
pub const LINGER_MS: i32 = 1_500;
/// Game time out of the player's hands before the order counts as put down.
pub const LOST_MS: i32 = 1_500;
/// How long the game may take to let go of an order that was knocked out of the player's hands.
const LET_GO_MS: i32 = 1_000;
/// An order put down this close to the vehicle the player gets on comes along.
const TAKE_ALONG_M: f32 = 4.0;
const DROPOFF_RADIUS_M: f32 = 15.0;
/// Accept the doorstep and curb at different heights, while ruling out another floor.
const DROPOFF_HEIGHT_M: f32 = 3.0;

pub fn in_dropoff_area(center: [f32; 3], at: [f32; 3]) -> bool {
    (at[0] - center[0]).hypot(at[1] - center[1]) <= DROPOFF_RADIUS_M
        && (at[2] - center[2]).abs() <= DROPOFF_HEIGHT_M
}

/// Somewhere to walk to, and how close counts as there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub pos: [f32; 3],
    pub reach: f32,
    /// How far above or below still counts; infinite where the height is not to be trusted.
    pub height: f32,
}

impl Spot {
    fn is_reached_by(&self, seen: &Seen) -> bool {
        let [x, y, z] = self.pos;
        let p = seen.player;
        seen.on_foot && (p[0] - x).hypot(p[1] - y) <= self.reach && (p[2] - z).abs() <= self.height
    }
}

/// What the game says about the player this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seen {
    pub player: [f32; 3],
    pub on_foot: bool,
    /// Hurt or knocked down since the last tick.
    pub hit: bool,
    /// Whether the order is in the player's hands, where the game itself sees to the carrying.
    pub holding: Option<bool>,
    pub now_ms: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Cargo {
    #[default]
    Waiting,
    Held,
    /// Out of sight while the player rides.
    PutAway,
    Dropped { pos: [f32; 3], since_ms: i32 },
    Delivered { pos: [f32; 3] },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarryChange {
    PickedUp,
    PutAway,
    TakenOut,
    Dropped,
    PutDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Carry {
    cargo: Cargo,
    /// Since when the player has been on foot and unhurt.
    steady_since_ms: Option<i32>,
    /// Since when the player has stood where the order is.
    beside_since_ms: Option<i32>,
    /// The game has had the order in the player's hands since it was last picked up.
    was_in_hands: bool,
    /// When and where it first left the player's hands.
    put_down_since: Option<(i32, [f32; 3])>,
}

impl Carry {
    pub const fn cargo(&self) -> Cargo {
        self.cargo
    }

    pub const fn is_with_player(&self) -> bool {
        matches!(self.cargo, Cargo::Held | Cargo::PutAway)
    }

    /// Corrects where a dropped order is, which may have rolled or fallen.
    pub fn lies_at(&mut self, at: [f32; 3]) {
        if let Cargo::Dropped { pos, .. } = &mut self.cargo {
            *pos = at;
        }
    }

    /// Follows the player for one tick. `collect` is where the order waits, once known.
    pub fn step(&mut self, seen: &Seen, collect: Option<Spot>) -> Option<CarryChange> {
        self.steady_since_ms = (seen.on_foot && !seen.hit)
            .then(|| self.steady_since_ms.unwrap_or(seen.now_ms));
        let is_steady = self
            .steady_since_ms
            .is_some_and(|since| seen.now_ms.saturating_sub(since) >= STEADY_MS);
        let is_picked_up = self.is_picked_up(seen, collect);
        let put_down_at = self.put_down_at(seen);
        let (cargo, change) = match (self.cargo, put_down_at) {
            (Cargo::Dropped { .. }, _) if is_picked_up && !seen.on_foot => (Cargo::PutAway, CarryChange::PutAway),
            (Cargo::Waiting | Cargo::Dropped { .. }, _) if is_picked_up => (Cargo::Held, CarryChange::PickedUp),
            (Cargo::Held, _) if !seen.on_foot => (Cargo::PutAway, CarryChange::PutAway),
            (Cargo::Held, _) if seen.hit => {
                (Cargo::Dropped { pos: seen.player, since_ms: seen.now_ms }, CarryChange::Dropped)
            }
            (Cargo::Held, Some(pos)) => {
                (Cargo::Dropped { pos, since_ms: seen.now_ms }, CarryChange::PutDown)
            }
            (Cargo::PutAway, _) if is_steady => (Cargo::Held, CarryChange::TakenOut),
            // Knocked off something, it falls along with the player.
            (Cargo::Dropped { .. }, _) if seen.hit => {
                self.cargo = Cargo::Dropped { pos: seen.player, since_ms: seen.now_ms };
                return None;
            }
            _ => return None,
        };
        self.cargo = cargo;
        self.beside_since_ms = None;
        self.was_in_hands = change == CarryChange::PickedUp && seen.holding == Some(true);
        self.put_down_since = None;
        Some(change)
    }

    /// Whether an order that is not with the player gets picked up now.
    fn is_picked_up(&mut self, seen: &Seen, collect: Option<Spot>) -> bool {
        let (spot, dropped_for) = match self.cargo {
            Cargo::Waiting => (collect, i32::MAX),
            Cargo::Dropped { pos, since_ms } => (
                Some(Spot { pos, reach: DROPPED_REACH_M, height: f32::INFINITY }),
                seen.now_ms.saturating_sub(since_ms),
            ),
            _ => return false,
        };
        if seen.hit {
            return false;
        }
        if seen.holding == Some(true) && dropped_for >= LET_GO_MS {
            return true;
        }
        if let (Cargo::Dropped { pos: [x, y, _], .. }, false, Some(_)) = (self.cargo, seen.on_foot, seen.holding) {
            return (seen.player[0] - x).hypot(seen.player[1] - y) <= TAKE_ALONG_M;
        }
        let is_beside = spot.is_some_and(|spot| spot.is_reached_by(seen)) && dropped_for >= PICK_UP_AGAIN_MS;
        self.beside_since_ms = is_beside.then(|| self.beside_since_ms.unwrap_or(seen.now_ms));
        // Where the game sees to the carrying, its prompt comes first.
        let wait = if seen.holding.is_some() { LINGER_MS } else { 0 };
        self.beside_since_ms.is_some_and(|since| seen.now_ms.saturating_sub(since) >= wait)
    }

    /// Where the player put the order down in the game's own way, once it has stayed down.
    fn put_down_at(&mut self, seen: &Seen) -> Option<[f32; 3]> {
        self.was_in_hands |= seen.holding == Some(true);
        if self.was_in_hands && seen.holding == Some(false) {
            let (since, at) = *self.put_down_since.get_or_insert((seen.now_ms, seen.player));
            (seen.now_ms.saturating_sub(since) >= LOST_MS).then_some(at)
        } else {
            self.put_down_since = None;
            None
        }
    }

    /// Checks delivery after sampling the carry state. A native put-down uses the bag's ground
    /// position. The mod's contextual input can also set down a bag held by the fallback.
    pub fn deliver(
        &mut self,
        seen: &Seen,
        center: [f32; 3],
        drop_pressed: bool,
        change: Option<CarryChange>,
        bag_position: impl FnOnce() -> Option<[f32; 3]>,
    ) -> bool {
        if !seen.on_foot || seen.hit {
            return false;
        }
        let pos = match (change, self.cargo) {
            (Some(CarryChange::PutDown), Cargo::Dropped { pos, .. }) => bag_position().unwrap_or(pos),
            (None, Cargo::Held) if drop_pressed && seen.holding != Some(false) => seen.player,
            _ => return false,
        };
        if !in_dropoff_area(center, pos) {
            return false;
        }
        self.cargo = Cargo::Delivered { pos };
        true
    }

}

/// Whether `at` is on the same floor as `target`, which is measured at the floor or at a person's
/// middle. The nearest place to stand may be a roof.
pub fn is_on_level(target: [f32; 3], at: [f32; 3]) -> bool {
    (at[2] - target[2]).abs() <= 1.8
}

/// Room for the box a couple of steps from `player`, who has just come in, towards `middle`.
pub fn near_the_door(
    player: [f32; 3],
    middle: [f32; 3],
    standing_point: impl Fn([f32; 3]) -> Option<[f32; 3]>,
) -> Option<[f32; 3]> {
    const STEPS_M: f32 = 2.0;
    let (dx, dy) = (middle[0] - player[0], middle[1] - player[1]);
    let away = dx.hypot(dy);
    let (dx, dy) = if away > 0.1 { (dx / away, dy / away) } else { (0.0, 1.0) };
    [(dx, dy), (-dy, dx), (dy, -dx), (-dx, -dy)].into_iter().find_map(|(x, y)| {
        let at = [player[0] + x * STEPS_M, player[1] + y * STEPS_M, player[2]];
        standing_point(at).filter(|&spot| is_on_level(at, spot) && (spot[0] - at[0]).hypot(spot[1] - at[1]) <= 1.0)
    })
}

/// How far from the middle of the till the box goes, past the edge of the counter.
const TILL_TO_BOX_M: f32 = 1.3;
/// About how high a till stands above the floor.
const TILL_HEIGHT_M: f32 = 1.1;

/// The floor in front of a till, on the customers' side: of the sides where someone can stand, the
/// one nearest `entrance`. `standing_point` gives the nearest place to stand, if any.
pub fn in_front_of_till(
    till: [f32; 3],
    heading_rad: f32,
    entrance: [f32; 3],
    standing_point: impl Fn([f32; 3]) -> Option<[f32; 3]>,
) -> Option<[f32; 3]> {
    let away = |a: [f32; 3], b: [f32; 3]| (a[0] - b[0]).hypot(a[1] - b[1]);
    (0..4u8)
        .filter_map(|quarter| {
            let (sin, cos) = (heading_rad + f32::from(quarter) * std::f32::consts::FRAC_PI_2).sin_cos();
            let floor = [till[0] - sin * TILL_TO_BOX_M, till[1] + cos * TILL_TO_BOX_M, till[2] - TILL_HEIGHT_M];
            standing_point(floor).filter(|&at| away(at, floor) <= 0.6 && (at[2] - floor[2]).abs() <= 1.3)
        })
        .min_by(|&a, &b| away(a, entrance).total_cmp(&away(b, entrance)))
}
