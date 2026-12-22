//! Unloaded scene dispatch and 15-game-minute on-return investigator response.
//!
//! When a 360-second gang incident expires after the player escaped and the original incident
//! pool entry has vanished, dispatch is registered at the **original scene coordinates**
//! (never the player's current position, and never calling `LAW::_CREATE_LAW_DISPATCH_RESPONSE_FOR_COORDS`
//! with the player ped). If the player returns within 15 minutes of unpaused game time,
//! investigating officers materialize at that scene without reviving wanted stars or pursuit.

use crate::controller::Point;

/// 15 minutes of unpaused game time (900,000 ms).
pub const SCENE_RESPONSE_WINDOW_MS: u64 = 15 * 60 * 1_000;

/// Distance (meters) within which a returning player streams in investigating officers.
pub const SCENE_RETURN_STREAM_RADIUS_M: f32 = 140.0;

#[derive(Debug, Clone, PartialEq)]
pub struct SceneDispatchRecord {
    pub id: u64,
    pub scene: Point,
    pub dispatched_at_ms: u64,
    pub expires_at_ms: u64,
    pub materialized: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SceneAction {
    /// Materializes investigating officers at the original crime scene without reviving
    /// wanted level or player pursuit.
    SpawnInvestigators {
        scene_id: u64,
        scene: Point,
        officer_count: u8,
        revive_wanted: bool,
    },
    /// Cleans up an expired scene response once the 15-minute window elapses.
    CleanupExpired { scene_id: u64 },
}

#[derive(Debug, Default)]
pub struct SceneResponder {
    next_id: u64,
    active: Vec<SceneDispatchRecord>,
}

impl SceneResponder {
    pub const fn new() -> Self {
        Self {
            next_id: 1,
            active: Vec::new(),
        }
    }

    pub fn active(&self) -> &[SceneDispatchRecord] {
        &self.active
    }

    /// Registers an offscreen dispatch at `scene` when an escaped incident expires at 360s.
    pub fn register_dispatch(&mut self, scene: Point, now_ms: u64) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.active.push(SceneDispatchRecord {
            id,
            scene,
            dispatched_at_ms: now_ms,
            expires_at_ms: now_ms.saturating_add(SCENE_RESPONSE_WINDOW_MS),
            materialized: false,
        });
        id
    }

    /// Evaluates active offscreen scene responses against `now_ms` and `player_pos`.
    /// - Expired records (`>= 15 game minutes`) emit `CleanupExpired` and are removed.
    /// - Unmaterialized records where the player returns within [`SCENE_RETURN_STREAM_RADIUS_M`]
    ///   emit `SpawnInvestigators` ONCE (`revive_wanted: false`) and never duplicate officers.
    pub fn tick(&mut self, now_ms: u64, player_pos: Point) -> Vec<SceneAction> {
        let mut actions = Vec::new();
        let mut retained = Vec::with_capacity(self.active.len());

        for mut rec in std::mem::take(&mut self.active) {
            if now_ms >= rec.expires_at_ms {
                actions.push(SceneAction::CleanupExpired { scene_id: rec.id });
                continue;
            }
            if !rec.materialized
                && player_pos.distance_to(rec.scene) <= SCENE_RETURN_STREAM_RADIUS_M
            {
                rec.materialized = true;
                actions.push(SceneAction::SpawnInvestigators {
                    scene_id: rec.id,
                    scene: rec.scene,
                    officer_count: 2,
                    revive_wanted: false,
                });
            }
            retained.push(rec);
        }

        self.active = retained;
        actions
    }

    /// Cancels all pending scene dispatches (called on death, mission entry, or save reload).
    pub fn cancel_all(&mut self) -> Vec<SceneAction> {
        std::mem::take(&mut self.active)
            .into_iter()
            .map(|r| SceneAction::CleanupExpired { scene_id: r.id })
            .collect()
    }
}
