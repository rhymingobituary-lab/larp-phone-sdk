//! Lends the player's map waypoint to a job: the game shows the distance on the compass only for
//! that waypoint and for its own missions. The player's own one comes back afterwards.

use crate::gps::set_player_waypoint;
use crate::image::GameImage;
use crate::native::{hashes, NativeError, NativeRegistry, NativeSpec, NativeValue, ReturnKind, DEALERSHIP_SLICE_NATIVES};
use crate::tick::GameContext;

const IS_WAYPOINT_ACTIVE: u64 = 0x3954_A11B_DFD4_E440;
const GET_ACTIVE_WAYPOINT_COORDS: u64 = 0x3C08_78C4_D64C_F2F8;
const SET_WAYPOINT_OFF: u64 = 0xFDF2_CBC6_0573_BE17;

const SPECS: &[NativeSpec] = &[
    NativeSpec {
        hash: IS_WAYPOINT_ACTIVE,
        name: "MAP::IS_WAYPOINT_ACTIVE",
        rva: 0x044C_0DE0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x2C, 0x48],
        arg_slots: 0,
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: GET_ACTIVE_WAYPOINT_COORDS,
        name: "MAP::_GET_ACTIVE_WAYPOINT_COORDS",
        rva: 0x044B_E440,
        expected_prologue: &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x37],
        arg_slots: 0,
        return_kind: ReturnKind::Vec3,
    },
    NativeSpec {
        hash: SET_WAYPOINT_OFF,
        name: "MAP::SET_WAYPOINT_OFF",
        rva: 0x044C_4050,
        expected_prologue: &[0x56, 0x48, 0x83, 0xEC, 0x20, 0x83, 0x79, 0x10, 0x00, 0x78, 0x21, 0x48, 0x8D, 0x35, 0x7E, 0x04],
        arg_slots: 0,
        return_kind: ReturnKind::Void,
    },
];

/// The game may move a waypoint a little, such as onto a road.
const SAME_PLACE_M: f32 = 8.0;

pub fn waypoint_matches(a: [f32; 3], b: [f32; 3]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) <= SAME_PLACE_M
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Set([f32; 3]),
    Clear,
}

/// Whose waypoint is on the map while a job may want it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LentWaypoint {
    is_lent: bool,
    /// The player's own waypoint, to go back to.
    players: Option<[f32; 3]>,
    /// Where the job last put it, and whether it has been seen there.
    jobs: Option<[f32; 3]>,
    is_there: bool,
    /// For how many ticks it has been missing, and how often it was put back.
    gone_ticks: u16,
    times_put_back: u8,
}

impl LentWaypoint {
    /// Whether the map shows the job's waypoint, with the game's own route to it.
    pub fn is_showing(&self) -> bool {
        self.jobs.is_some() && self.is_there
    }

    /// The player's waypoint is not to come back, as after loading a save.
    pub fn forget_players(&mut self) {
        self.players = None;
    }

    /// What to do this tick. `wanted` is where the job's marker is, and `on_map` the waypoint
    /// that is there now.
    pub fn step(&mut self, on_job: bool, wanted: Option<[f32; 3]>, on_map: Option<[f32; 3]>) -> Option<Step> {
        if !on_job && !self.is_lent {
            return None;
        }
        if !self.is_lent {
            self.is_lent = true;
            self.players = on_map;
        }
        if let (Some(jobs), Some(at)) = (self.jobs, on_map) {
            if waypoint_matches(jobs, at) {
                self.is_there = true;
            } else if self.is_there {
                // The player has set one of their own since: it stays until the next marker.
                self.players = Some(at);
                self.is_there = false;
            }
        }
        let is_jobs = on_map.is_some_and(|at| self.jobs.is_some_and(|jobs| waypoint_matches(jobs, at)));
        if !on_job {
            let players = self.players;
            *self = Self::default();
            return match players {
                Some(own) if is_jobs || on_map.is_none() => Some(Step::Set(own)),
                None if is_jobs => Some(Step::Clear),
                _ => None,
            };
        }
        if wanted == self.jobs {
            return None;
        }
        self.jobs = wanted;
        self.is_there = false;
        self.gone_ticks = 0;
        self.times_put_back = 0;
        match wanted {
            Some(at) => Some(Step::Set(at)),
            None => is_jobs.then_some(Step::Clear),
        }
    }
}

impl LentWaypoint {
    /// Puts the job's waypoint back when it is gone from the map with the player still far away. The
    /// game takes a waypoint off on arrival, and the next one with it if that is set just then.
    pub fn put_back(&mut self, player: [f32; 3], on_map: Option<[f32; 3]>) -> Option<Step> {
        const GONE_TICKS: u16 = 30;
        const MOST_TIMES: u8 = 5;
        const FAR_M: f32 = 60.0;
        let jobs = self.jobs?;
        let is_far = (jobs[0] - player[0]).hypot(jobs[1] - player[1]) > FAR_M;
        if on_map.is_some() || !is_far {
            self.gone_ticks = 0;
            return None;
        }
        self.gone_ticks += 1;
        if self.gone_ticks < GONE_TICKS || self.times_put_back >= MOST_TIMES {
            self.gone_ticks = self.gone_ticks.min(GONE_TICKS);
            return None;
        }
        self.gone_ticks = 0;
        self.times_put_back += 1;
        self.is_there = false;
        Some(Step::Set(jobs))
    }
}

/// Verified natives for reading and clearing the waypoint.
pub struct LiveWaypoint(NativeRegistry);

impl LiveWaypoint {
    pub fn bind(image: &GameImage) -> Option<Self> {
        NativeRegistry::bind_from_image(image, SPECS).ok().map(Self)
    }

    /// Verify both the read/clear natives and the setter for callers that do not bind the full catalog.
    pub fn bind_navigation(image: &GameImage) -> Option<Self> {
        let setter = DEALERSHIP_SLICE_NATIVES.iter().find(|spec| spec.hash == hashes::SET_NEW_WAYPOINT_AT_COORD)?;
        let mut specs = SPECS.to_vec();
        specs.push(*setter);
        NativeRegistry::bind_from_image(image, &specs).ok().map(Self)
    }

    /// A missing marker is different from a failed read, particularly when replacing a marker.
    pub fn read(&self, ctx: GameContext) -> Result<Option<[f32; 3]>, NativeError> {
        match ctx.call(&self.0, IS_WAYPOINT_ACTIVE, &[])? {
            NativeValue::Bool(false) => return Ok(None),
            NativeValue::Bool(true) => {}
            _ => return Err(NativeError::HandlerFaulted),
        }
        match ctx.call(&self.0, GET_ACTIVE_WAYPOINT_COORDS, &[])? {
            NativeValue::Vec3(at) if at != [0.0; 3] && at.iter().all(|v| v.is_finite()) => Ok(Some(at)),
            _ => Err(NativeError::HandlerFaulted),
        }
    }

    pub fn on_map(&self, ctx: GameContext) -> Option<[f32; 3]> {
        self.read(ctx).ok().flatten()
    }

    pub fn apply_navigation(&self, ctx: GameContext, step: Step) -> bool {
        match step {
            Step::Set(at) => set_player_waypoint(ctx, &self.0, at),
            Step::Clear => ctx.call(&self.0, SET_WAYPOINT_OFF, &[]).is_ok(),
        }
    }

    pub fn apply(&self, ctx: GameContext, registry: &NativeRegistry, step: Step) {
        match step {
            Step::Set(at) => {
                let _ = set_player_waypoint(ctx, registry, at);
            }
            Step::Clear => {
                let _ = ctx.call(&self.0, SET_WAYPOINT_OFF, &[]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: [f32; 3] = [1.0, 2.0, 3.0];
    const PICKUP: [f32; 3] = [100.0, 0.0, 0.0];
    const DOOR: [f32; 3] = [900.0, 0.0, 0.0];

    #[test]
    fn the_job_borrows_it_for_each_marker_and_gives_it_back() {
        let mut lent = LentWaypoint::default();
        assert_eq!(lent.step(false, None, Some(HOME)), None, "no job, not touched");
        assert_eq!(lent.step(true, Some(PICKUP), Some(HOME)), Some(Step::Set(PICKUP)));
        assert_eq!(lent.step(true, Some(PICKUP), Some(HOME)), None, "the game has yet to move it");
        assert!(!lent.is_showing());
        assert_eq!(lent.step(true, Some(PICKUP), Some([102.0, 1.0, 0.0])), None);
        assert!(lent.is_showing());
        // The game takes it off on arrival; the next marker sets it again.
        assert_eq!(lent.step(true, Some(PICKUP), None), None);
        assert_eq!(lent.step(true, Some(DOOR), None), Some(Step::Set(DOOR)));
        assert_eq!(lent.step(true, None, Some(DOOR)), Some(Step::Clear), "parking up has no marker");
        assert_eq!(lent.step(false, None, None), Some(Step::Set(HOME)));
        assert_eq!(lent.step(false, None, Some(HOME)), None);
    }

    #[test]
    fn without_one_before_the_job_there_is_none_after() {
        let mut lent = LentWaypoint::default();
        let _ = lent.step(true, Some(PICKUP), None);
        assert_eq!(lent.step(false, None, Some(PICKUP)), Some(Step::Clear));
        assert_eq!(lent.step(false, None, None), None);
    }

    #[test]
    fn one_the_player_sets_during_the_job_is_theirs() {
        let own = [500.0, 500.0, 0.0];
        let mut lent = LentWaypoint::default();
        let _ = lent.step(true, Some(PICKUP), Some(HOME));
        let _ = lent.step(true, Some(PICKUP), Some(PICKUP));
        assert_eq!(lent.step(true, Some(PICKUP), Some(own)), None, "left alone until the next marker");
        assert_eq!(lent.step(true, Some(DOOR), Some(own)), Some(Step::Set(DOOR)));
        let mut ended_now = lent;
        assert_eq!(ended_now.step(false, None, Some(DOOR)), Some(Step::Set(own)));
        lent.forget_players();
        assert_eq!(lent.step(false, None, Some(DOOR)), Some(Step::Clear), "a loaded save");
    }

    #[test]
    fn one_the_game_took_off_too_early_is_put_back() {
        // 23 Dec: set while sitting on the last one, it went with it, and there was no route.
        let taxi = [0.0, 0.0, 0.0];
        let mut lent = LentWaypoint::default();
        let _ = lent.step(true, Some(PICKUP), None);
        let _ = lent.step(true, Some(PICKUP), Some(PICKUP));
        let mut after = |ticks: usize, player: [f32; 3], on_map: Option<[f32; 3]>| {
            (0..ticks).filter_map(|_| lent.put_back(player, on_map)).collect::<Vec<_>>()
        };
        assert_eq!(after(500, taxi, Some(PICKUP)), []);
        assert_eq!(after(10, taxi, None), [], "it may only just have been set");
        assert_eq!(after(20, taxi, None), [Step::Set(PICKUP)]);
        assert_eq!(after(500, [90.0, 0.0, 0.0], None), [], "taken off on arrival");
        assert_eq!(after(5_000, taxi, None).len(), 4, "not for ever: the player may not want it");
        assert!(!lent.is_showing(), "until it is seen there again");
        let _ = lent.step(true, Some(DOOR), None);
        assert_eq!((0..60).filter_map(|_| lent.put_back(taxi, None)).count(), 2, "a new marker starts afresh");
        assert_eq!(LentWaypoint::default().put_back(taxi, None), None);
    }
}
