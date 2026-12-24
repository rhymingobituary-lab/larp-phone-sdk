//! One shared map waypoint, temporarily owned by the app that placed it.

use larp_native::waypoint::{waypoint_matches, Step};

use crate::service::Game;

/// The result of an asynchronous destination request. Numbers are part of the C extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum WaypointStatus {
    Unknown = 0,
    Pending = 1,
    Done = 2,
    Blocked = 3,
    Busy = 4,
    Refused = 5,
}

pub(crate) struct WaypointRequest {
    pub id: u32,
    pub destination: Option<[f32; 3]>,
    pub status: WaypointStatus,
}

#[derive(Clone, Copy)]
pub(crate) struct WaypointLease {
    handle: u8,
    marked: [f32; 3],
    previous: Option<[f32; 3]>,
}

impl WaypointLease {
    fn matches(self, on_map: Option<[f32; 3]>) -> bool {
        on_map.is_some_and(|at| waypoint_matches(at, self.marked))
    }

    pub fn notice_replacement(lease: &mut Option<Self>, on_map: Option<[f32; 3]>) {
        if lease.is_some_and(|lease| !lease.matches(on_map)) {
            *lease = None;
        }
    }

    pub fn settle(
        lease: &mut Option<Self>,
        game: &impl Game,
        handle: u8,
        destination: Option<[f32; 3]>,
    ) -> WaypointStatus {
        let Ok(on_map) = game.read_waypoint() else {
            return WaypointStatus::Refused;
        };
        Self::notice_replacement(lease, on_map);
        if lease.is_some_and(|lease| lease.handle != handle) {
            return WaypointStatus::Busy;
        }
        if let Some(marked) = destination {
            let previous = lease.map_or(on_map, |lease| lease.previous);
            // Selecting the existing player marker is already done. Leave its ownership alone.
            if lease.is_none() && on_map.is_some_and(|at| waypoint_matches(at, marked)) {
                return WaypointStatus::Done;
            }
            if !game.write_waypoint(Step::Set(marked)) {
                return WaypointStatus::Refused;
            }
            *lease = Some(Self { handle, marked, previous });
        } else if let Some(current) = lease {
            let step = current.previous.map_or(Step::Clear, Step::Set);
            if !game.write_waypoint(step) {
                return WaypointStatus::Refused;
            }
            *lease = None;
        }
        WaypointStatus::Done
    }
}
