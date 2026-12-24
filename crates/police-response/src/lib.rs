//! Standalone LarpCity Police Response Delay mod (`larp_police_response.dll`, GPL-3.0-or-later).

pub mod config;
pub mod controller;
pub mod gangs;
pub mod hooks;
pub mod mission;
pub mod scene;

use crate::config::{Category, Config};
use crate::controller::{Action, Controller, Gate, Point};
use crate::gangs::{qualifies_as_gang_incident, NearbyPed};
use crate::hooks::{is_police_dispatch_type, HideoutExclusionZone, INCIDENT_TYPE_WANTED};
use crate::mission::{MissionGuard, MissionState};
use crate::scene::{SceneAction, SceneResponder};

/// Complete standalone police-response coordinator combining per-incident 360s gang delay,
/// synchronous mission guard, Rent hideout exclusion, and 15-minute offscreen scene investigators.
pub struct PoliceResponseMod {
    pub controller: Controller,
    pub mission: MissionGuard,
    pub scenes: SceneResponder,
    pub watchdog_open: bool,
    pub hideout_exclusion: Option<HideoutExclusionZone>,
}

impl PoliceResponseMod {
    pub fn new(config: Config) -> Self {
        Self {
            controller: Controller::with_config(config),
            mission: MissionGuard::new(),
            scenes: SceneResponder::new(),
            watchdog_open: false,
            hideout_exclusion: None,
        }
    }

    /// Synchronous gate evaluated inside dispatch hooks.
    /// Fire/EMS, non-wanted incidents, missions/unknown state, Rent hideouts, major crimes,
    /// and watchdog fail-open ALWAYS pass through synchronously.
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate_dispatch(
        &mut self,
        dispatch_type: i32,
        incident_type: i32,
        is_local_player_suspect: bool,
        handle: u32,
        scene: Point,
        mission_state: MissionState,
        nearby_peds: &[NearbyPed],
        is_major_crime: bool,
    ) -> Gate {
        if self.watchdog_open
            || !is_police_dispatch_type(dispatch_type)
            || incident_type != INCIDENT_TYPE_WANTED
            || !is_local_player_suspect
        {
            return Gate::Pass;
        }

        if self.mission.observe(mission_state) || !mission_state.allows_delay() {
            self.controller.cancel_all();
            let _ = self.scenes.cancel_all();
            self.controller.let_in(handle);
            return Gate::Pass;
        }

        if let Some(zone) = self.hideout_exclusion {
            if zone.contains(scene) {
                self.controller.let_in(handle);
                return Gate::Pass;
            }
        }

        if is_major_crime {
            self.controller.let_in(handle);
            return Gate::Pass;
        }

        if self.controller.gate(handle) == Gate::Hold {
            return Gate::Hold;
        }

        if self.controller.can_classify(handle)
            && qualifies_as_gang_incident(scene, nearby_peds)
            && self
                .controller
                .observe(handle, Category::Gang, scene)
                .is_some()
        {
            return Gate::Hold;
        }

        Gate::Pass
    }

    /// Advances unpaused game clock, routes vanished expired tickets into the 15-minute
    /// offscreen scene responder, and evaluates player return to scene.
    pub fn tick(
        &mut self,
        raw_game_timer_ms: u32,
        player_pos: Point,
        player_dead: bool,
    ) -> (Vec<Action>, Vec<SceneAction>) {
        if player_dead {
            self.controller.cancel_all();
            let cleanup = self.scenes.cancel_all();
            return (Vec::new(), cleanup);
        }

        let actions = self.controller.advance(raw_game_timer_ms);
        let now_ms = self.controller.now_ms();
        for act in &actions {
            if let Action::DispatchScene(scene) = *act {
                self.scenes.register_dispatch(scene, now_ms);
            }
        }
        let scene_actions = self.scenes.tick(now_ms, player_pos);
        (actions, scene_actions)
    }
}

#[cfg(windows)]
mod win_entry {
    use std::collections::BTreeSet;
    use std::sync::{Mutex, OnceLock};

    use super::*;
    use larp_native::image::GameImage;
    use larp_native::log::ModLogger;
    use larp_native::native::{hashes, EntityHandle, NativeRegistry, NativeValue, DEALERSHIP_SLICE_NATIVES};
    use larp_native::peds::nearby_peds;
    use larp_native::story::LiveStory;
    use larp_native::tick::{GameContext, TickRegistration};
    use larp_native::ui::ModNamespace;

    use crate::gangs::RelationshipGroup;
    use crate::hooks::live as police_hooks;

    /// Game time between looks for gang members while an incident can still be classified.
    const GANG_SCAN_MS: u32 = 500;
    /// From this wanted level on, police are never held back.
    const MAJOR_CRIME_WANTED_LEVEL: i32 = 4;
    /// About ten seconds.
    const COUNTS_EVERY_TICKS: u64 = 400;
    /// Any police dispatch type; the detours check the real one.
    const POLICE_DISPATCH: i32 = 1;

    struct LiveState {
        mod_state: PoliceResponseMod,
        logged_first_tick: bool,
        counts_logged: [u32; 5],
        /// The player's incidents at the last tick.
        incidents: Vec<u32>,
        told_of_missing_case: bool,
        last_gang_scan: Option<u32>,
        /// The incidents in progress whose outcome is in the log, and who was near meanwhile: how
        /// many known gang members at most, and the models of the others.
        told: BTreeSet<u32>,
        most_gang_seen: usize,
        others_seen: BTreeSet<u64>,
    }

    struct LiveRuntime {
        registry: NativeRegistry,
        story: Option<LiveStory>,
        logger: ModLogger,
        state: Mutex<LiveState>,
        _tick: TickRegistration,
    }

    unsafe impl Sync for LiveRuntime {}
    unsafe impl Send for LiveRuntime {}

    static LIVE_RUNTIME: OnceLock<LiveRuntime> = OnceLock::new();

    fn load_or_create_config(logger: &ModLogger) -> Config {
        let dir = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("larp");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("police-response.conf");
        if let Ok(text) = std::fs::read_to_string(&path) {
            let cfg = Config::parse_or_vanilla(&text);
            logger.info(&format!(
                "loaded config from {} (gang_spots={:?}, petty={:?}, debug_cue={})",
                "police-response.conf",
                cfg.delay_for(Category::Gang),
                cfg.delay_for(Category::Petty),
                cfg.debug_cue
            ));
            cfg
        } else {
            let default_text = "# LarpCity Police Response Delay config\n\
                                # Values: integer seconds or 'vanilla'\n\
                                gang_spots = 360\n\
                                petty_crime = vanilla\n\
                                common_stores = vanilla\n\
                                jewelry_pawn = vanilla\n\
                                grand_theft_auto = vanilla\n\
                                higher_end_heists = vanilla\n\
                                debug_cue = false\n";
            let _ = std::fs::write(&path, default_text);
            logger.info(&format!(
                "wrote default config to {} (gang_spots=360s, others=vanilla)",
                "police-response.conf"
            ));
            Config::default()
        }
    }

    /// The known gang members around the player. The models of everyone else go into `others`.
    fn nearby_gang(
        ctx: GameContext,
        registry: &NativeRegistry,
        player: EntityHandle,
        others: &mut BTreeSet<u64>,
    ) -> Vec<NearbyPed> {
        nearby_peds(ctx, registry, player)
            .into_iter()
            .filter_map(|ped| {
                let Ok(NativeValue::U64(model)) =
                    ctx.call(registry, hashes::GET_ENTITY_MODEL, &[NativeValue::Handle(ped)])
                else {
                    return None;
                };
                let group = RelationshipGroup::from_ped_model(model);
                if !group.is_identified_gang() {
                    others.insert(model);
                    return None;
                }
                match ctx.call(
                    registry,
                    hashes::GET_ENTITY_COORDS,
                    &[NativeValue::Handle(ped), NativeValue::Bool(true)],
                ) {
                    Ok(NativeValue::Vec3([x, y, z])) => Some(NearbyPed {
                        handle: ped.0[0] as u32,
                        group,
                        position: Point::new(x, y, z),
                    }),
                    _ => None,
                }
            })
            .collect()
    }

    /// The player's incidents that police should be held back from right now.
    fn held_incidents(
        ctx: GameContext,
        rt: &LiveRuntime,
        st: &mut LiveState,
        player: EntityHandle,
        pos: Point,
        timer_ms: u32,
    ) -> Vec<u32> {
        let before = std::mem::take(&mut st.incidents);
        let incidents = larp_native::police::open_cases(ctx, &rt.registry, player);
        st.incidents.clone_from(&incidents);
        st.mod_state.controller.sync_active(&incidents);
        let wanted_level = larp_native::police::stars(ctx, &rt.registry, player, &incidents);
        for id in incidents.iter().filter(|id| !before.contains(id)) {
            rt.logger.info(&format!("incident {id}: begun, wanted level {wanted_level:?}"));
        }
        for id in before.iter().filter(|id| !incidents.contains(id)) {
            rt.logger.info(&format!("incident {id}: over"));
        }
        let is_missing = incidents.is_empty() && wanted_level.is_some_and(|level| level > 0);
        if is_missing && !st.told_of_missing_case {
            rt.logger.warn(&format!("wanted level {wanted_level:?}, but no incident: police cannot be held back"));
        }
        st.told_of_missing_case = is_missing;
        if incidents.is_empty() {
            st.told.clear();
            st.others_seen.clear();
            st.most_gang_seen = 0;
            return Vec::new();
        }

        let mission_state = match rt.story.map(|s| s.mission_active()) {
            Some(false) => MissionState::FreeRoam,
            Some(true) => MissionState::InMission,
            None => MissionState::Unknown,
        };
        let Some(level) = wanted_level else {
            // Police come as they would without this mod, until the game answers.
            return Vec::new();
        };
        let is_major_crime = level >= MAJOR_CRIME_WANTED_LEVEL;

        let scan_due = st.last_gang_scan.is_none_or(|at| timer_ms.wrapping_sub(at) >= GANG_SCAN_MS);
        let undecided = incidents.iter().any(|&id| st.mod_state.controller.can_classify(id));
        let gang = if undecided && scan_due && mission_state.allows_delay() && ctx.has_script_handler() {
            st.last_gang_scan = Some(timer_ms);
            nearby_gang(ctx, &rt.registry, player, &mut st.others_seen)
        } else {
            Vec::new()
        };

        st.told.retain(|id| incidents.contains(id));
        st.most_gang_seen = st.most_gang_seen.max(gang.len());
        let mut held = Vec::new();
        for id in incidents {
            let held_before = st.mod_state.controller.gate(id) == Gate::Hold;
            let gate = st.mod_state.evaluate_dispatch(
                POLICE_DISPATCH,
                INCIDENT_TYPE_WANTED,
                true,
                id,
                pos,
                mission_state,
                &gang,
                is_major_crime,
            );
            if (gate == Gate::Hold) != held_before {
                rt.logger.info(&format!(
                    "incident {id}: {gate:?} (gang members={}, {mission_state:?}, major={is_major_crime})",
                    gang.len()
                ));
            }
            if gate == Gate::Hold {
                st.told.insert(id);
                held.push(id);
            } else if !st.mod_state.controller.can_classify(id) && st.told.insert(id) {
                rt.logger.info(&format!(
                    "incident {id}: not held. At most {} known gang members were near, {} are needed within {} m. {mission_state:?}, major={is_major_crime}, in a hideout={}; other models: {:x?}",
                    st.most_gang_seen,
                    crate::gangs::MIN_IDENTIFIED_GANG_MEMBERS,
                    crate::gangs::GANG_SCENE_RADIUS_M,
                    st.mod_state.hideout_exclusion.is_some_and(|zone| zone.contains(pos)),
                    st.others_seen
                ));
            }
        }
        held
    }

    fn on_live_tick(ctx: GameContext) {
        let Some(rt) = LIVE_RUNTIME.get() else {
            return;
        };
        let mut st = match rt.state.try_lock() {
            Ok(st) => st,
            Err(std::sync::TryLockError::WouldBlock) => return,
            Err(std::sync::TryLockError::Poisoned(_)) => {
                // An earlier tick panicked, so nothing will ever release the police again.
                police_hooks::set_held_incidents(&[]);
                return;
            }
        };

        // Sync cross-DLL Rent Mod scripted hideout police exclusion if active.
        if let Some(hub) = ctx.hub() {
            st.mod_state.hideout_exclusion = hub.rent_hideout_exclusion().map(|([x, y, z], r)| {
                HideoutExclusionZone {
                    center: Point::new(x, y, z),
                    radius_m: r,
                }
            });
        }

        let timer_ms = match ctx.call(&rt.registry, hashes::GET_GAME_TIMER, &[]) {
            Ok(NativeValue::Int(t)) => t as u32,
            _ => {
                police_hooks::set_held_incidents(&[]);
                return;
            }
        };
        let ped = match ctx.call(&rt.registry, hashes::PLAYER_PED_ID, &[]) {
            Ok(NativeValue::Handle(h)) if h.is_valid() => h,
            _ => {
                police_hooks::set_held_incidents(&[]);
                return;
            }
        };
        let pos = match ctx.call(
            &rt.registry,
            hashes::GET_ENTITY_COORDS,
            &[NativeValue::Handle(ped), NativeValue::Bool(true)],
        ) {
            Ok(NativeValue::Vec3([x, y, z])) => Point::new(x, y, z),
            _ => {
                police_hooks::set_held_incidents(&[]);
                return;
            }
        };
        let in_world = pos.x.abs() > 0.01 || pos.y.abs() > 0.01 || pos.z.abs() > 0.01;
        let is_dead = matches!(
            ctx.call(&rt.registry, hashes::IS_PLAYER_DEAD, &[NativeValue::Int(0)]),
            Ok(NativeValue::Bool(true))
        );

        // Tell the 4 native detours which of the player's incidents to hold police back from.
        if in_world {
            let held = held_incidents(ctx, rt, &mut st, ped, pos, timer_ms);
            if is_dead && !held.is_empty() {
                rt.logger.info(&format!("the player died: police are no longer held back from {held:?}"));
            }
            let held = if is_dead { Vec::new() } else { held };
            police_hooks::set_held_incidents(&held);
            // SAFETY: this is a validated script tick.
            let sent = unsafe { police_hooks::send_owed(&held, &st.incidents) };
            if !sent.is_empty() {
                rt.logger.info(&format!("the hold is over: police sent for to incidents {sent:?}"));
            }
        } else {
            police_hooks::set_held_incidents(&[]);
        }

        if !st.logged_first_tick && in_world {
            st.logged_first_tick = true;
            rt.logger.info(&format!(
                "first live world tick #{}: 4 police detours armed, gang_delay={:?}s, scene_window=15m, timer={}ms pos=({:.1},{:.1},{:.1})",
                ctx.tick_number(),
                st.mod_state.controller.config().delay_for(Category::Gang),
                timer_ms,
                pos.x,
                pos.y,
                pos.z
            ));
        }

        let (actions, scene_actions) = st.mod_state.tick(timer_ms, pos, is_dead);
        for act in actions {
            rt.logger.info(&format!("controller action: {act:?}"));
        }
        for sa in scene_actions {
            rt.logger.info(&format!("scene responder action: {sa:?}"));
        }
        let counts = police_hooks::counts();
        if counts != st.counts_logged && ctx.tick_number().is_multiple_of(COUNTS_EVERY_TICKS) {
            st.counts_logged = counts;
            let [officers, resources, cruisers, sent_for, sent_for_later] = counts;
            rt.logger.info(&format!(
                "held back so far: officers={officers} resources={resources} cruisers={cruisers} sent for={sent_for}; sent for after a hold={sent_for_later}"
            ));
        }
    }

    pub fn start_dll(image: GameImage) {
        let logger = ModLogger::open(ModNamespace::PoliceResponse);
        logger.info(&format!(
            "matched {} base={:#x} size={:#x}",
            image.module_name(),
            image.base().as_ptr() as usize,
            image.size_of_image()
        ));
        let cfg = load_or_create_config(&logger);
        if let Err(err) = police_hooks::install_all(&image) {
            logger.warn(&format!("police 4-site detour install failed: {err:?}; remaining inactive"));
            return;
        }
        let Ok(registry) = NativeRegistry::bind_from_image(&image, DEALERSHIP_SLICE_NATIVES) else {
            logger.warn("native prologue bind failed; remaining inactive");
            return;
        };
        let story = LiveStory::bind(&image);
        if story.is_none() {
            logger.warn("mission flag not found; police will never be delayed");
        }
        let Ok(tick) = TickRegistration::install(&image, on_live_tick) else {
            logger.warn("script_tick install/chain refused; remaining inactive");
            return;
        };
        logger.info(&format!(
            "4 police dispatch detours installed; registered on shared tick hub slot {}",
            tick.slot()
        ));
        let _ = LIVE_RUNTIME.set(LiveRuntime {
            registry,
            story,
            logger,
            state: Mutex::new(LiveState {
                mod_state: PoliceResponseMod::new(cfg),
                logged_first_tick: false,
                counts_logged: [0; 5],
                incidents: Vec::new(),
                told_of_missing_case: false,
                last_gang_scan: None,
                told: BTreeSet::new(),
                others_seen: BTreeSet::new(),
                most_gang_seen: 0,
            }),
            _tick: tick,
        });
    }
}

larp_native::define_dll_entry!(win_entry::start_dll);
