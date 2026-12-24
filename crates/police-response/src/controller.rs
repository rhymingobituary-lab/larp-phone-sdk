//! Pure per-incident police response delay controller (GPL-3.0-or-later).

use std::collections::{BTreeMap, BTreeSet};

use crate::config::{Category, Config};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn distance_to(self, other: Self) -> f32 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        let dz = self.z - other.z;
        (dx * dx + dy * dy + dz * dz).sqrt()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Gate {
    Pass,
    Hold,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Hold(u32),
    ReleaseLive { handle: u32, scene: Point },
    DispatchScene(Point),
}

#[derive(Clone, Copy, Debug)]
struct Ticket {
    handle: Option<u32>,
    scene: Point,
    deadline_ms: u64,
}

#[derive(Debug, Default)]
pub struct Controller {
    config: Config,
    last_raw: Option<u32>,
    now_ms: u64,
    next_id: u64,
    tickets: BTreeMap<u64, Ticket>,
    /// Incidents already held once. Their delay never starts over while they last.
    served: BTreeSet<u32>,
    /// When each incident now in progress was first seen.
    first_seen: BTreeMap<u32, u64>,
}

/// How long after an incident starts it can still be recognised as a gang one. Later, the player
/// may simply be driving past a gang with the police already on the way.
const CLASSIFY_WINDOW_MS: u64 = 5_000;

impl Controller {
    pub fn with_config(config: Config) -> Self {
        Self {
            config,
            ..Self::default()
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn now_ms(&self) -> u64 {
        self.now_ms
    }

    /// Feeds the game's unpaused 32-bit timer. A backward jump indicates save/session reload
    /// and cancels all pending tickets.
    pub fn advance(&mut self, raw: u32) -> Vec<Action> {
        if let Some(last) = self.last_raw {
            let delta = raw.wrapping_sub(last);
            if delta > i32::MAX as u32 {
                self.cancel_all();
                self.served.clear();
                self.first_seen.clear();
                self.last_raw = Some(raw);
                return Vec::new();
            }
            self.now_ms = self.now_ms.saturating_add(delta as u64);
        }
        self.last_raw = Some(raw);
        let expired: Vec<u64> = self
            .tickets
            .iter()
            .filter_map(|(&id, t)| (self.now_ms >= t.deadline_ms).then_some(id))
            .collect();
        expired
            .into_iter()
            .filter_map(|id| {
                self.tickets.remove(&id).map(|ticket| match ticket.handle {
                    Some(handle) => Action::ReleaseLive {
                        handle,
                        scene: ticket.scene,
                    },
                    None => Action::DispatchScene(ticket.scene),
                })
            })
            .collect()
    }

    /// Observes a qualified free-roam incident. Subsequent activity in the same incident
    /// never restarts its deadline.
    pub fn observe(&mut self, handle: u32, category: Category, scene: Point) -> Option<Action> {
        if self.last_raw.is_none()
            || !scene.x.is_finite()
            || !scene.y.is_finite()
            || !scene.z.is_finite()
        {
            return None;
        }
        let seconds = self.config.delay_for(category)?;
        if seconds == 0 {
            return None;
        }
        if !self.served.insert(handle) {
            return None;
        }
        self.next_id = self.next_id.saturating_add(1);
        self.tickets.insert(
            self.next_id,
            Ticket {
                handle: Some(handle),
                scene,
                deadline_ms: self.now_ms.saturating_add(seconds as u64 * 1000),
            },
        );
        Some(Action::Hold(handle))
    }

    pub fn gate(&self, handle: u32) -> Gate {
        if self
            .tickets
            .values()
            .any(|ticket| ticket.handle == Some(handle) && self.now_ms < ticket.deadline_ms)
        {
            Gate::Hold
        } else {
            Gate::Pass
        }
    }

    /// A vanished pool entry drops its stale handle while preserving original scene + deadline.
    pub fn incident_gone(&mut self, handle: u32) {
        self.served.remove(&handle);
        for ticket in self.tickets.values_mut() {
            if ticket.handle == Some(handle) {
                ticket.handle = None;
            }
        }
    }

    /// Takes the incidents now in progress. Those that are over give up their handles.
    pub fn sync_active(&mut self, active: &[u32]) {
        let gone: Vec<u32> =
            self.first_seen.keys().copied().filter(|handle| !active.contains(handle)).collect();
        for handle in gone {
            self.first_seen.remove(&handle);
            self.incident_gone(handle);
        }
        for &handle in active {
            self.first_seen.entry(handle).or_insert(self.now_ms);
        }
    }

    /// Whether `handle` started recently enough to be recognised as a gang incident.
    pub fn can_classify(&self, handle: u32) -> bool {
        !self.served.contains(&handle)
            && self
                .first_seen
                .get(&handle)
                .is_none_or(|&since| self.now_ms.saturating_sub(since) <= CLASSIFY_WINDOW_MS)
    }

    /// Lets police into this incident for good: it is not held any more, nor recognised as a gang one
    /// later on, or police on their way would be held up again.
    pub fn let_in(&mut self, handle: u32) {
        let _ = self.escalate(handle);
        self.served.insert(handle);
    }

    /// Major-crime escalation immediately opens dispatch for this incident alone.
    pub fn escalate(&mut self, handle: u32) -> Option<Action> {
        let id = self
            .tickets
            .iter()
            .find_map(|(&id, t)| (t.handle == Some(handle)).then_some(id))?;
        let ticket = self.tickets.remove(&id)?;
        Some(Action::ReleaseLive {
            handle,
            scene: ticket.scene,
        })
    }

    pub fn cancel_all(&mut self) {
        self.tickets.clear();
    }
}
