//! What a taxi passenger does, and when: waits, gets in, rides, gets out. Every wait has an end, so
//! that a passenger who cannot do their part never holds up the job.

/// Game time at the pickup with nobody there before the job goes on without a passenger.
pub const NO_SHOW_MS: i32 = 6_000;
/// How long getting in and out may take.
pub const BOARDING_MS: i32 = 25_000;
pub const LEAVING_MS: i32 = 12_000;
/// How long a passenger may be out of the taxi on the way before they count as gone.
const GONE_MS: i32 = 3_000;
const BOARD_WITHIN_M: f32 = 14.0;
/// Further than this from the taxi, a passenger gives up walking to it.
const TOO_FAR_M: f32 = 25.0;
const STANDING_MPS: f32 = 0.8;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Passenger {
    pub pos: [f32; 3],
    pub in_taxi: bool,
    pub is_dead: bool,
}

/// What the game says this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seen {
    /// `None` while there is none.
    pub passenger: Option<Passenger>,
    /// Where the taxi is, or the player if there is none left.
    pub taxi: [f32; 3],
    pub has_taxi: bool,
    pub speed: f32,
    pub player_drives: bool,
    /// Whether the taxi is where the job wants it next.
    pub is_at_stop: bool,
    /// Whether that is the drop-off already.
    pub to_dropoff: bool,
    pub now_ms: i32,
}

/// What the passenger is told to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Board,
    /// Stand and wait.
    Wait,
    Leave,
    /// Go about their own business.
    WalkOff,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Stage {
    #[default]
    Waiting,
    Boarding { since_ms: i32 },
    Riding,
    Leaving { since_ms: i32 },
    Out,
    /// The job goes on with nobody in the back.
    Without,
    /// Dead or left behind.
    Lost,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Fare {
    stage: Stage,
    /// Since when the taxi has stood at the pickup for nobody.
    alone_since_ms: Option<i32>,
    /// Since when the passenger has been out of the taxi on the way.
    gone_since_ms: Option<i32>,
    has_arrived_without: bool,
}

impl Fare {
    pub const fn is_picked_up(&self) -> bool {
        matches!(self.stage, Stage::Riding | Stage::Leaving { .. } | Stage::Out | Stage::Without)
    }

    pub const fn is_dropped_off(&self) -> bool {
        matches!(self.stage, Stage::Out) || self.has_arrived_without
    }

    pub const fn is_lost(&self) -> bool {
        matches!(self.stage, Stage::Lost)
    }

    pub fn step(&mut self, seen: &Seen) -> Option<Order> {
        let now = seen.now_ms;
        let stands = seen.speed.abs() <= STANDING_MPS;
        let away = seen.passenger.map(|p| (p.pos[0] - seen.taxi[0]).hypot(p.pos[1] - seen.taxi[1]));
        let is_in = seen.passenger.is_some_and(|p| p.in_taxi);
        if seen.passenger.is_some_and(|p| p.is_dead)
            && matches!(self.stage, Stage::Waiting | Stage::Boarding { .. } | Stage::Riding | Stage::Leaving { .. })
        {
            self.stage = Stage::Lost;
            return None;
        }
        match self.stage {
            Stage::Waiting => {
                let nobody_can_board = seen.passenger.is_none() || !seen.has_taxi;
                let is_in_vain = nobody_can_board && seen.is_at_stop && stands;
                self.alone_since_ms = is_in_vain.then(|| self.alone_since_ms.unwrap_or(now));
                if self.alone_since_ms.is_some_and(|since| now.saturating_sub(since) >= NO_SHOW_MS) {
                    self.stage = Stage::Without;
                    return seen.passenger.map(|_| Order::WalkOff);
                }
                let can_board = stands && seen.player_drives && away.is_some_and(|away| away <= BOARD_WITHIN_M);
                can_board.then(|| {
                    self.stage = Stage::Boarding { since_ms: now };
                    Order::Board
                })
            }
            Stage::Boarding { .. } if is_in => {
                self.stage = Stage::Riding;
                None
            }
            Stage::Boarding { .. } if away.is_none_or(|away| away > TOO_FAR_M) => {
                self.stage = Stage::Waiting;
                Some(Order::Wait)
            }
            Stage::Boarding { since_ms } if now.saturating_sub(since_ms) >= BOARDING_MS => {
                self.stage = Stage::Without;
                Some(Order::WalkOff)
            }
            Stage::Riding => {
                self.gone_since_ms = (!is_in).then(|| self.gone_since_ms.unwrap_or(now));
                if self.gone_since_ms.is_some_and(|since| now.saturating_sub(since) >= GONE_MS) {
                    self.stage = Stage::Lost;
                    return None;
                }
                (seen.to_dropoff && seen.is_at_stop && stands && is_in).then(|| {
                    self.stage = Stage::Leaving { since_ms: now };
                    Order::Leave
                })
            }
            Stage::Leaving { .. } if !is_in => {
                self.stage = Stage::Out;
                Some(Order::WalkOff)
            }
            Stage::Leaving { since_ms } if now.saturating_sub(since_ms) >= LEAVING_MS => {
                self.stage = Stage::Out;
                None
            }
            Stage::Without => {
                self.has_arrived_without |= seen.to_dropoff && seen.is_at_stop;
                None
            }
            _ => None,
        }
    }
}
