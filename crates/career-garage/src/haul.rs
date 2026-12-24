//! The trailer of a truck job: hitched before the player gets there, and let go at the destination.

/// How often, and how far apart, to try to hitch it before the job goes on without.
const HITCH_TRIES: u8 = 5;
const HITCH_AGAIN_MS: i32 = 1_000;
/// Off for this long it is really off.
const LOOSE_MS: i32 = 1_000;
/// How near its destination it may be left. A lorry with a trailer does not get everywhere.
const DROP_WITHIN_M: f32 = 35.0;
/// How far from the truck, middle to middle, one that came off can be hitched again.
const REHITCH_WITHIN_M: f32 = 18.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trailer {
    /// Not made yet, or still settling.
    Coming,
    Ready,
    /// It never came, or is gone or a wreck.
    Gone,
}

/// What there is to know at one tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seen {
    pub now_ms: i32,
    pub is_truck_ready: bool,
    pub trailer: Trailer,
    /// `None` if the game could not be asked.
    pub is_hitched: Option<bool>,
    pub in_truck: bool,
    pub has_stopped: bool,
    pub pressed: bool,
    pub is_delivering: bool,
    /// From the trailer to the destination, and to the truck.
    pub to_target_m: Option<f32>,
    pub from_truck_m: Option<f32>,
}

impl Seen {
    fn is_there(&self) -> bool {
        self.is_delivering && self.to_target_m.is_some_and(|away| away <= DROP_WITHIN_M)
    }

    fn asks_for_it(&self) -> bool {
        self.pressed && self.in_truck && self.has_stopped
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Hitch,
    Unhitch,
    /// The job goes on without a trailer, as nobody is to be stuck for want of one.
    GoWithout,
    TellToUnhitch,
    TellItCameOff,
    TellHitchedAgain,
    Delivered,
    Lost,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum State {
    #[default]
    Fetching,
    Hitching { tries: u8, next_ms: i32 },
    Hitched { loose_since_ms: Option<i32> },
    CameOff,
    Delivered,
    Without,
    Lost,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Haul {
    state: State,
    told_to_unhitch: bool,
}

impl Haul {
    /// Whether the job is about a trailer, which it is unless none could be had.
    pub fn has_trailer(&self) -> bool {
        self.state != State::Without
    }

    pub fn is_delivered(&self) -> bool {
        self.state == State::Delivered
    }

    pub fn step(&mut self, seen: &Seen) -> Option<Order> {
        let (state, order) = self.next(seen);
        self.state = state;
        order
    }

    fn next(&mut self, seen: &Seen) -> (State, Option<Order>) {
        let is_gone = seen.trailer == Trailer::Gone;
        match self.state {
            State::Fetching | State::Hitching { .. } if is_gone => (State::Without, Some(Order::GoWithout)),
            State::Hitched { .. } | State::CameOff if is_gone => (State::Lost, Some(Order::Lost)),
            State::Fetching if seen.is_truck_ready && seen.trailer == Trailer::Ready => {
                (State::Hitching { tries: 1, next_ms: seen.now_ms.saturating_add(HITCH_AGAIN_MS) }, Some(Order::Hitch))
            }
            State::Hitching { .. } if seen.is_hitched == Some(true) => (State::Hitched { loose_since_ms: None }, None),
            State::Hitching { tries, next_ms } if seen.is_truck_ready && seen.now_ms >= next_ms => {
                if tries >= HITCH_TRIES {
                    return (State::Without, Some(Order::GoWithout));
                }
                let next_ms = seen.now_ms.saturating_add(HITCH_AGAIN_MS);
                (State::Hitching { tries: tries + 1, next_ms }, Some(Order::Hitch))
            }
            State::Hitched { loose_since_ms } => self.while_hitched(seen, loose_since_ms),
            State::CameOff if seen.is_hitched == Some(true) => {
                (State::Hitched { loose_since_ms: None }, Some(Order::TellHitchedAgain))
            }
            State::CameOff if seen.is_there() => (State::Delivered, Some(Order::Delivered)),
            State::CameOff => {
                let is_near = seen.from_truck_m.is_some_and(|away| away <= REHITCH_WITHIN_M);
                (State::CameOff, (is_near && seen.asks_for_it()).then_some(Order::Hitch))
            }
            state => (state, None),
        }
    }

    fn while_hitched(&mut self, seen: &Seen, loose_since_ms: Option<i32>) -> (State, Option<Order>) {
        match seen.is_hitched {
            None => (State::Hitched { loose_since_ms }, None),
            Some(false) => {
                let since = loose_since_ms.unwrap_or(seen.now_ms);
                if seen.now_ms.saturating_sub(since) < LOOSE_MS {
                    (State::Hitched { loose_since_ms: Some(since) }, None)
                } else if seen.is_there() {
                    (State::Delivered, Some(Order::Delivered))
                } else {
                    (State::CameOff, Some(Order::TellItCameOff))
                }
            }
            Some(true) => {
                let order = if !seen.is_there() {
                    None
                } else if seen.asks_for_it() {
                    Some(Order::Unhitch)
                } else {
                    (!std::mem::replace(&mut self.told_to_unhitch, true)).then_some(Order::TellToUnhitch)
                };
                (State::Hitched { loose_since_ms: None }, order)
            }
        }
    }
}
