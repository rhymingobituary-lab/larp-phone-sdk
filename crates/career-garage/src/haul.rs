//! The trailer of a truck job: hitched before the player gets there, and let go at the destination.

/// How often, and how far apart, to try to hitch it before the job goes on without.
const HITCH_TRIES: u8 = 5;
const HITCH_AGAIN_MS: i32 = 1_000;
/// The game says yes as soon as it is told to hitch. Only one that holds this long is hitched.
const HOLDS_MS: i32 = 2_000;
/// Off for this long it is really off, and a truck that is not found for this long is lost.
const LOOSE_MS: i32 = 1_000;
const TRUCK_LOST_MS: i32 = 2_000;
/// How near its destination it may be left. A lorry with a trailer does not get everywhere.
const DROP_WITHIN_M: f32 = 35.0;
/// How far from the truck, middle to middle, it can be hitched.
const HITCH_WITHIN_M: f32 = 18.0;
/// How often one that came off may do so, or be hitched in vain, before it is given up.
const MOST_SETBACKS: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trailer {
    /// Not made yet, or still settling.
    Coming,
    Ready,
    /// It never came, or is gone or a wreck.
    Gone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Truck {
    /// Not there yet, before the player has had it.
    Coming,
    Ready,
    /// The player had it, and it is gone or a wreck.
    Gone,
}

/// What there is to know at one tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seen {
    pub now_ms: i32,
    pub truck: Truck,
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

    fn is_near(&self) -> bool {
        self.from_truck_m.is_some_and(|away| away <= HITCH_WITHIN_M)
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
    TruckLost,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum State {
    #[default]
    Fetching,
    Hitching { tries: u8, next_ms: i32, held_since_ms: Option<i32> },
    Hitched { loose_since_ms: Option<i32> },
    CameOff,
    /// Delivered, lost, or gone on without: there is nothing left to do.
    Over { is_delivered: bool },
}

const NO_LONGER: State = State::Over { is_delivered: false };
const DELIVERED: State = State::Over { is_delivered: true };

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Haul {
    state: State,
    told_to_unhitch: bool,
    truck_missing_since_ms: Option<i32>,
    setbacks: u8,
}

impl Haul {
    pub fn is_hitched(&self) -> bool {
        matches!(self.state, State::Hitched { .. })
    }

    pub fn is_delivered(&self) -> bool {
        self.state == DELIVERED
    }

    pub fn step(&mut self, seen: &Seen) -> Option<Order> {
        let (state, order) = self.next(seen);
        self.state = state;
        order
    }

    fn next(&mut self, seen: &Seen) -> (State, Option<Order>) {
        if matches!(self.state, State::Over { .. }) {
            return (self.state, None);
        }
        if seen.truck == Truck::Gone {
            let since = *self.truck_missing_since_ms.get_or_insert(seen.now_ms);
            let is_lost = seen.now_ms.saturating_sub(since) >= TRUCK_LOST_MS;
            return if is_lost { (NO_LONGER, Some(Order::TruckLost)) } else { (self.state, None) };
        }
        self.truck_missing_since_ms = None;

        let is_gone = seen.trailer == Trailer::Gone;
        match self.state {
            State::Fetching | State::Hitching { .. } if is_gone => (NO_LONGER, Some(Order::GoWithout)),
            State::Hitched { .. } | State::CameOff if is_gone => (NO_LONGER, Some(Order::Lost)),
            State::Fetching if seen.truck == Truck::Ready && seen.trailer == Trailer::Ready => self.try_to_hitch(seen, 0),
            State::Hitching { tries, next_ms, held_since_ms } => {
                if seen.is_hitched == Some(true) {
                    let since = held_since_ms.unwrap_or(seen.now_ms);
                    return if seen.now_ms.saturating_sub(since) >= HOLDS_MS {
                        (State::Hitched { loose_since_ms: None }, None)
                    } else {
                        (State::Hitching { tries, next_ms, held_since_ms: Some(since) }, None)
                    };
                }
                if seen.now_ms < next_ms || seen.is_hitched.is_none() {
                    return (State::Hitching { tries, next_ms, held_since_ms: None }, None);
                }
                self.try_to_hitch(seen, tries)
            }
            State::Hitched { loose_since_ms } => self.while_hitched(seen, loose_since_ms),
            State::CameOff if seen.is_hitched == Some(true) => {
                (State::Hitched { loose_since_ms: None }, Some(Order::TellHitchedAgain))
            }
            State::CameOff if seen.is_there() => (DELIVERED, Some(Order::Delivered)),
            State::CameOff if seen.is_near() && seen.asks_for_it() => self.set_back(Order::Hitch),
            state => (state, None),
        }
    }

    /// Hitches a standing truck to the trailer behind it, unless it has left that behind.
    fn try_to_hitch(&mut self, seen: &Seen, tries: u8) -> (State, Option<Order>) {
        let is_left_behind = seen.from_truck_m.is_some() && !seen.is_near();
        if is_left_behind || tries >= HITCH_TRIES {
            return (NO_LONGER, Some(Order::GoWithout));
        }
        if !seen.has_stopped || !seen.is_near() {
            let waiting = match self.state {
                State::Hitching { tries, next_ms, .. } => State::Hitching { tries, next_ms, held_since_ms: None },
                state => state,
            };
            return (waiting, None);
        }
        let next_ms = seen.now_ms.saturating_add(HITCH_AGAIN_MS);
        (State::Hitching { tries: tries + 1, next_ms, held_since_ms: None }, Some(Order::Hitch))
    }

    /// The trailer is off. After too many times the job goes on without it instead of `order`.
    fn set_back(&mut self, order: Order) -> (State, Option<Order>) {
        self.setbacks = self.setbacks.saturating_add(1);
        if self.setbacks > MOST_SETBACKS {
            (NO_LONGER, Some(Order::GoWithout))
        } else {
            (State::CameOff, Some(order))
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
                    (DELIVERED, Some(Order::Delivered))
                } else {
                    self.set_back(Order::TellItCameOff)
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
