//! Tracks one vehicle a mod spawned, from spawn request to ready-to-drive.
//!
//! The create queue reports no entity handle, so the vehicle has to be found by position and
//! model. To avoid adopting a different vehicle of the same model, the search starts only once
//! the request was accepted, ignores vehicles that already stood there, looks only next to the
//! spawn point, and stops at the first hit. Traffic passing that spot mid-search can still match.

use crate::native::EntityHandle;

/// How far from the spawn point the freshly created vehicle may be found.
pub const FIND_RADIUS_M: f32 = 8.0;

/// Game time to leave a new vehicle alone while its parts stream in.
///
/// Game milliseconds rather than ticks: a tick is one script-thread visit, so the number of
/// ticks per frame depends on how many scripts are running.
pub const SETTLE_MS: i32 = 750;

/// Game time to keep looking for a vehicle whose spawn request was accepted.
pub const FIND_TIMEOUT_MS: i32 = 10_000;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum StagedVehicle {
    #[default]
    NotSpawned,
    Searching { since_ms: i32, ignore: Vec<EntityHandle> },
    Settling { vehicle: EntityHandle, since_ms: i32 },
    Ready(EntityHandle),
    /// Failed to spawn, never found, or gone.
    Lost,
}

impl StagedVehicle {
    /// The create queue accepted the spawn request. `already_there` are the vehicles of the
    /// same model that stood at the spawn point beforehand, such as ones spawned earlier.
    pub fn spawned(&mut self, now_ms: i32, already_there: impl IntoIterator<Item = EntityHandle>) {
        if *self == Self::NotSpawned {
            *self = Self::Searching { since_ms: now_ms, ignore: already_there.into_iter().collect() };
        }
    }

    /// The spawn request was dropped before the queue accepted it. Returns true exactly once.
    pub fn spawn_failed(&mut self) -> bool {
        let failed = *self == Self::NotSpawned;
        if failed {
            *self = Self::Lost;
        }
        failed
    }

    /// Whether the usual way of finding the vehicle has had long enough.
    pub fn is_hard_to_find(&self, now_ms: i32) -> bool {
        matches!(self, Self::Searching { since_ms, .. } if now_ms.saturating_sub(*since_ms) >= FIND_TIMEOUT_MS / 2)
    }

    pub fn is_searching(&self) -> bool {
        matches!(self, Self::Searching { .. })
    }

    /// Stops looking after [`FIND_TIMEOUT_MS`], or if the game timer ran backwards (a save was
    /// loaded). Returns true exactly once.
    pub fn gave_up(&mut self, now_ms: i32) -> bool {
        let Self::Searching { since_ms, .. } = *self else {
            return false;
        };
        if (0..FIND_TIMEOUT_MS).contains(&now_ms.saturating_sub(since_ms)) {
            return false;
        }
        *self = Self::Lost;
        true
    }

    /// Adopts `vehicle` if we are still looking for ours. Returns whether it was adopted.
    pub fn found(&mut self, vehicle: EntityHandle, now_ms: i32) -> bool {
        let Self::Searching { ignore, .. } = &*self else {
            return false;
        };
        if !vehicle.is_valid() || ignore.contains(&vehicle) {
            return false;
        }
        *self = Self::Settling { vehicle, since_ms: now_ms };
        true
    }

    /// Returns the vehicle exactly once, when it has settled. Forgets it if it no longer exists.
    pub fn settled(&mut self, now_ms: i32, still_exists: bool) -> Option<EntityHandle> {
        if self.handle().is_some() && !still_exists {
            *self = Self::Lost;
        }
        let Self::Settling { vehicle, since_ms } = *self else {
            return None;
        };
        if (0..SETTLE_MS).contains(&now_ms.saturating_sub(since_ms)) {
            return None;
        }
        *self = Self::Ready(vehicle);
        Some(vehicle)
    }

    pub fn handle(&self) -> Option<EntityHandle> {
        match *self {
            Self::Settling { vehicle, .. } | Self::Ready(vehicle) => Some(vehicle),
            _ => None,
        }
    }

    /// Whether `vehicle`, already known to be the right model, may stand in for the spawned one.
    /// Once ours is lost any matching vehicle will do, so the player is never stuck.
    pub fn can_board(&self, vehicle: EntityHandle) -> bool {
        match *self {
            Self::Ready(ours) => ours == vehicle,
            Self::Lost => true,
            _ => false,
        }
    }
}
