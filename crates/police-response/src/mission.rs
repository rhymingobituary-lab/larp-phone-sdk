//! Synchronous mission guard and transition detector (uncertain state fails open to vanilla).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissionState {
    FreeRoam,
    InMission,
    Unknown,
}

impl MissionState {
    /// Only confirmed `FreeRoam` permits holding ordinary police dispatch.
    /// Missions and uncertain state MUST pass through synchronously.
    pub const fn allows_delay(self) -> bool {
        matches!(self, Self::FreeRoam)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct MissionGuard {
    last_state: MissionState,
}

impl Default for MissionGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl MissionGuard {
    pub const fn new() -> Self {
        Self {
            last_state: MissionState::Unknown,
        }
    }

    /// Observes the current mission state synchronously; returns `true` if tickets should be
    /// cancelled due to entering a mission or losing mission-state certainty.
    pub fn observe(&mut self, state: MissionState) -> bool {
        let should_cancel = !state.allows_delay() && self.last_state.allows_delay();
        self.last_state = state;
        should_cancel
    }

    pub const fn current(&self) -> MissionState {
        self.last_state
    }
}
