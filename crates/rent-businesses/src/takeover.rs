//! Gang takeover state machine (5% daily chance, max 1 active, businesses only)
//! with an inspectable hideout police-exclusion tag for the standalone police mod.

use std::time::Duration;

use crate::catalog::{Catalog, Point, PropertyId};
use crate::settings::RaidSettings;

/// Daily probability of a gang takeover when no takeover is active (5%).
pub const DAILY_TAKEOVER_CHANCE: f64 = 0.05;

/// Verified Leonida gang hideout zone where scripted boss fights suppress police response.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GangHideout {
    pub id: u32,
    pub gang_name: &'static str,
    pub center: Point,
    pub radius_m: f32,
}

pub const GANG_HIDEOUTS: &[GangHideout] = &[
    GangHideout { id: 1, gang_name: "Vice Docks Crew", center: Point::new(820.0, -1480.0, 7.2), radius_m: 65.0 },
    GangHideout { id: 2, gang_name: "Little Cuba Cartel", center: Point::new(-540.0, -760.0, 9.8), radius_m: 60.0 },
    GangHideout { id: 3, gang_name: "Gellhorn Bikers", center: Point::new(-1980.0, 1020.0, 19.0), radius_m: 70.0 },
    GangHideout { id: 4, gang_name: "Grassrivers Outlaws", center: Point::new(-1790.0, -610.0, 6.4), radius_m: 75.0 },
    GangHideout { id: 5, gang_name: "Ambrosia Syndicate", center: Point::new(-740.0, 2120.0, 24.5), radius_m: 65.0 },
];

/// Tag published while a scripted hideout boss fight is active so the separate police
/// response mod excludes hideout combat while leaving normal police at business properties.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoliceExclusionTag {
    pub hideout_id: u32,
    pub center: Point,
    pub radius_m: f32,
    pub active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakeoverPhase {
    /// Armed gang guards hold the business (normal police applies here).
    PropertyGuarded { guards_remaining: u8 },
    /// Guards defeated; player must loot a guard body to locate the gang hideout.
    AwaitingBodyLoot,
    /// Hideout marked; boss + gang waiting (scripted hideout fight suppresses police).
    HideoutBossActive,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActiveTakeover {
    pub id: u64,
    pub property_id: PropertyId,
    pub hideout: GangHideout,
    pub phase: TakeoverPhase,
    pub started_day: u32,
    pub response_window: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakeoverEvent {
    GuardNeutralized,
    GuardBodyLooted,
    BossNeutralized,
    MissionEntered,
    PlayerDied,
    SaveReloaded,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TakeoverAction {
    SpawnPropertyGuards { property_id: PropertyId, count: u8 },
    PromptLootGuardBody { property_id: PropertyId },
    MarkHideoutAndSpawnBoss { hideout: GangHideout },
    ClearHideoutEntities { hideout_id: u32 },
    RestoreRent { property_id: PropertyId },
    SuspendDuringMission,
}

/// Manages at most one active gang takeover per story save.
#[derive(Debug, Clone, Default)]
pub struct TakeoverManager {
    settings: RaidSettings,
    next_id: u64,
    active: Option<ActiveTakeover>,
    suspended_for_mission: bool,
}

impl TakeoverManager {
    pub const fn new() -> Self {
        Self {
            settings: RaidSettings::DEFAULT,
            next_id: 1,
            active: None,
            suspended_for_mission: false,
        }
    }

    /// Applies settings to future raids. Each active raid keeps the values it started with.
    pub fn set_settings(&mut self, settings: RaidSettings) {
        self.settings = settings;
    }

    pub fn active(&self) -> Option<&ActiveTakeover> {
        self.active.as_ref()
    }

    /// Returns the business whose rent is currently suspended (`PAST DUE`), if any.
    pub fn suspended_property(&self) -> Option<PropertyId> {
        self.active.as_ref().map(|t| t.property_id)
    }

    /// Returns an active police-exclusion zone ONLY during the hideout boss phase (never at
    /// the business property itself, where police behave normally).
    pub fn police_exclusion(&self) -> Option<PoliceExclusionTag> {
        let t = self.active.as_ref()?;
        if !self.suspended_for_mission && t.phase == TakeoverPhase::HideoutBossActive {
            Some(PoliceExclusionTag {
                hideout_id: t.hideout.id,
                center: t.hideout.center,
                radius_m: t.hideout.radius_m,
                active: true,
            })
        } else {
            None
        }
    }

    /// Rolls for a new daily takeover using caller-supplied `roll_unit` in `[0.0, 1.0)`.
    /// Houses and already-active states are excluded.
    pub fn roll(
        &mut self,
        game_day: u32,
        catalog: &Catalog,
        owned_ids: &[PropertyId],
        roll_unit: f64,
        pick_index: usize,
    ) -> Option<(ActiveTakeover, Vec<TakeoverAction>)> {
        if self.active.is_some() || roll_unit >= DAILY_TAKEOVER_CHANCE {
            return None;
        }
        let response_window = self.settings.timer.response_window()?;
        let guard_count = self.settings.difficulty.raiders();
        let eligible: Vec<PropertyId> = owned_ids
            .iter()
            .copied()
            .filter(|&id| catalog.get(id).is_some_and(|e| e.kind.is_takeover_eligible()))
            .collect();
        if eligible.is_empty() {
            return None;
        }
        let property_id = eligible[pick_index % eligible.len()];
        let hideout = GANG_HIDEOUTS[pick_index % GANG_HIDEOUTS.len()];
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        let takeover = ActiveTakeover {
            id,
            property_id,
            hideout,
            phase: TakeoverPhase::PropertyGuarded { guards_remaining: guard_count },
            started_day: game_day,
            response_window,
        };
        self.active = Some(takeover.clone());
        self.suspended_for_mission = false;
        Some((
            takeover,
            vec![TakeoverAction::SpawnPropertyGuards {
                property_id,
                count: guard_count,
            }],
        ))
    }

    /// Advances the active takeover state machine in response to world/lifecycle events.
    pub fn handle_event(&mut self, event: TakeoverEvent) -> Vec<TakeoverAction> {
        let Some(active) = self.active.as_mut() else {
            return Vec::new();
        };

        match event {
            TakeoverEvent::GuardNeutralized => {
                if let TakeoverPhase::PropertyGuarded { guards_remaining } = &mut active.phase {
                    *guards_remaining = guards_remaining.saturating_sub(1);
                    if *guards_remaining == 0 {
                        active.phase = TakeoverPhase::AwaitingBodyLoot;
                        return vec![TakeoverAction::PromptLootGuardBody {
                            property_id: active.property_id,
                        }];
                    }
                }
                Vec::new()
            }
            TakeoverEvent::GuardBodyLooted => {
                if active.phase == TakeoverPhase::AwaitingBodyLoot {
                    active.phase = TakeoverPhase::HideoutBossActive;
                    return vec![TakeoverAction::MarkHideoutAndSpawnBoss {
                        hideout: active.hideout,
                    }];
                }
                Vec::new()
            }
            TakeoverEvent::BossNeutralized => {
                if active.phase == TakeoverPhase::HideoutBossActive {
                    let prop = active.property_id;
                    let hideout_id = active.hideout.id;
                    self.active = None;
                    self.suspended_for_mission = false;
                    return vec![
                        TakeoverAction::ClearHideoutEntities { hideout_id },
                        TakeoverAction::RestoreRent { property_id: prop },
                    ];
                }
                Vec::new()
            }
            TakeoverEvent::MissionEntered => {
                self.suspended_for_mission = true;
                vec![TakeoverAction::SuspendDuringMission]
            }
            TakeoverEvent::PlayerDied => {
                // Keep the takeover active so the player can retry after respawning,
                // clearing spawned hideout entities cleanly.
                vec![TakeoverAction::ClearHideoutEntities {
                    hideout_id: active.hideout.id,
                }]
            }
            TakeoverEvent::SaveReloaded => {
                let hideout_id = active.hideout.id;
                self.active = None;
                self.suspended_for_mission = false;
                vec![TakeoverAction::ClearHideoutEntities { hideout_id }]
            }
        }
    }
}
