//! What lies on the trailer of a truck job: one of the loads the game has for that trailer.

/// How long the game may take to fetch a load, and then to show it.
const FETCH_MS: i32 = 10_000;
const SHOW_MS: i32 = 5_000;
/// After this many of one kind were fetched or put on in vain, the rest of it is not tried.
const MOST_IN_VAIN: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Flatbed,
    Container,
}

impl Kind {
    const fn count(self) -> u32 {
        match self {
            Self::Flatbed => 25,
            Self::Container => 30,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cargo {
    pub kind: Kind,
    /// From 1 on, as in its name.
    pub number: u32,
}

impl Cargo {
    fn pick(kind: Kind, seed: u32) -> Self {
        Self { kind, number: seed % kind.count() + 1 }
    }

    /// What the game calls it.
    pub fn name(self) -> String {
        let kind = match self.kind {
            Kind::Flatbed => "",
            Kind::Container => "container_",
        };
        format!("veh_ps_trailers_{kind}amb_ext_cargo{:02}", self.number)
    }
}

/// What there is to know at one tick about the load that is wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    pub now_ms: i32,
    pub is_known: bool,
    pub is_ready: bool,
    /// How many sets of props the trailer shows, counting its own.
    pub sets_on: usize,
    /// Whether this is the time and place to put one on.
    pub can_load: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Put(Cargo),
    On(Cargo),
    LeaveEmpty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Fetching { since_ms: Option<i32> },
    Showing { since_ms: i32 },
    Over,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Load {
    cargo: Cargo,
    state: State,
    /// How many of this kind have been tried, and how many of those the game knew.
    tried: u32,
    in_vain: u8,
    /// How many sets of props the trailer showed before the first was put on. The next one takes
    /// its place, so the count goes up only once.
    sets_before: Option<usize>,
}

impl Load {
    /// The first job has a loaded flatbed, and once that is delivered the next has a container,
    /// and so on in turn.
    pub fn for_job(jobs_before: u32, seed: u32) -> Self {
        let kind = if jobs_before.is_multiple_of(2) { Kind::Flatbed } else { Kind::Container };
        Self::of(Cargo::pick(kind, seed))
    }

    const fn of(cargo: Cargo) -> Self {
        Self { cargo, state: State::Fetching { since_ms: None }, tried: 0, in_vain: 0, sets_before: None }
    }

    /// The load to ask the game for, or `None` once there is nothing left to do.
    pub fn wanted(&self) -> Option<Cargo> {
        (self.state != State::Over).then_some(self.cargo)
    }

    pub fn step(&mut self, seen: &Seen) -> Option<Order> {
        match self.state {
            State::Over => None,
            State::Fetching { .. } if !seen.is_known => self.give_up_on_it(false),
            State::Fetching { .. } if seen.is_ready && seen.can_load => {
                self.sets_before.get_or_insert(seen.sets_on);
                self.state = State::Showing { since_ms: seen.now_ms };
                Some(Order::Put(self.cargo))
            }
            State::Fetching { since_ms } => {
                // One that is ready only waits for its moment.
                let since = since_ms.filter(|_| !seen.is_ready).unwrap_or(seen.now_ms);
                self.state = State::Fetching { since_ms: Some(since) };
                if seen.now_ms.saturating_sub(since) >= FETCH_MS { self.give_up_on_it(true) } else { None }
            }
            State::Showing { .. } if self.sets_before.is_some_and(|before| seen.sets_on > before) => {
                self.state = State::Over;
                Some(Order::On(self.cargo))
            }
            State::Showing { since_ms } if seen.now_ms.saturating_sub(since_ms) >= SHOW_MS => self.give_up_on_it(true),
            State::Showing { .. } => None,
        }
    }

    fn give_up_on_it(&mut self, was_known: bool) -> Option<Order> {
        self.tried += 1;
        self.in_vain += u8::from(was_known);
        self.state = State::Fetching { since_ms: None };
        if self.tried < self.cargo.kind.count() && self.in_vain < MOST_IN_VAIN {
            self.cargo = Cargo::pick(self.cargo.kind, self.cargo.number);
            None
        } else if self.cargo.kind == Kind::Container {
            *self = Self { sets_before: self.sets_before, ..Self::of(Cargo::pick(Kind::Flatbed, self.cargo.number)) };
            None
        } else {
            self.state = State::Over;
            Some(Order::LeaveEmpty)
        }
    }
}
