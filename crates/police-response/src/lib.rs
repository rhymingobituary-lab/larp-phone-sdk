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
            return Gate::Pass;
        }

        if let Some(zone) = self.hideout_exclusion {
            if zone.contains(scene) {
                return Gate::Pass;
            }
        }

        if is_major_crime {
            let _ = self.controller.escalate(handle);
            return Gate::Pass;
        }

        if self.controller.gate(handle) == Gate::Hold {
            return Gate::Hold;
        }

        if qualifies_as_gang_incident(scene, nearby_peds)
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
    use std::sync::{Mutex, OnceLock};

    use super::*;
    use larp_native::image::GameImage;
    use larp_native::log::ModLogger;
    use larp_native::native::{hashes, NativeRegistry, NativeValue, DEALERSHIP_SLICE_NATIVES};
    use larp_native::tick::{GameContext, TickRegistration};
    use larp_native::ui::ModNamespace;

    use crate::hooks::live as police_hooks;

    struct LiveState {
        mod_state: PoliceResponseMod,
        logged_first_tick: bool,
        last_blocked_logged: u32,
    }

    struct LiveRuntime {
        registry: NativeRegistry,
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
                path.display(),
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
                path.display()
            ));
            Config::default()
        }
    }

    fn on_live_tick(ctx: GameContext) {
        let Some(rt) = LIVE_RUNTIME.get() else {
            return;
        };
        let Ok(mut st) = rt.state.try_lock() else {
            return;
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
            _ => return,
        };
        let ped = match ctx.call(&rt.registry, hashes::PLAYER_PED_ID, &[]) {
            Ok(NativeValue::Handle(h)) if h.is_valid() => h,
            _ => return,
        };
        let pos = match ctx.call(
            &rt.registry,
            hashes::GET_ENTITY_COORDS,
            &[NativeValue::Handle(ped), NativeValue::Bool(true)],
        ) {
            Ok(NativeValue::Vec3([x, y, z])) => Point::new(x, y, z),
            _ => return,
        };
        let in_world = pos.x.abs() > 0.01 || pos.y.abs() > 0.01 || pos.z.abs() > 0.01;
        let is_dead = matches!(
            ctx.call(&rt.registry, hashes::IS_PLAYER_DEAD, &[NativeValue::Int(0)]),
            Ok(NativeValue::Bool(true))
        );

        // Poll live CWantedIncident slots and update PLAYER_PED_PTR for the 4 native detours.
        if in_world {
            let active_incidents = unsafe { police_hooks::poll_player_wanted_incidents(ped.0[0] as u32) };
            let mut should_hold = false;
            for inc_id in active_incidents {
                if st.mod_state.controller.gate(inc_id) == Gate::Hold {
                    should_hold = true;
                }
            }
            police_hooks::set_holding(should_hold && !is_dead);
        } else {
            police_hooks::set_holding(false);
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
        let blocked = police_hooks::blocked_total();
        if blocked != st.last_blocked_logged {
            st.last_blocked_logged = blocked;
            rt.logger.info(&format!("police dispatch detours held count={blocked}"));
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
            logger,
            state: Mutex::new(LiveState {
                mod_state: PoliceResponseMod::new(cfg),
                logged_first_tick: false,
                last_blocked_logged: 0,
            }),
            _tick: tick,
        });
    }
}

larp_native::define_dll_entry!(win_entry::start_dll);
