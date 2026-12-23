//! One pedestrian a mod puts in the world. The create call and its script task type come from VISE
//! (MIT), `scarlett_runtime.cpp`; the request goes through the same desk as [`crate::prop`].

use crate::gps::is_hidden;
use crate::native::{hashes, EntityHandle, NativeRegistry, NativeValue};
use crate::prop::{ask_for_ped, is_loaded, outcome, ped_task, serve, set_visible, usable_model, withdraw, PinnedTask};
use crate::script_type::TaskState;
use crate::spawn::{is_live_vehicle as is_live, keep_vehicle as keep};
use crate::tick::GameContext;

/// Close enough for the ground to have loaded.
const CREATE_WITHIN_M: f32 = 95.0;
/// This near, a person only appears where the player cannot see them...
const SEEN_WITHIN_M: f32 = 70.0;
/// ...and nearer than this not at all.
const TOO_NEAR_M: f32 = 12.0;
/// How far off a waiting person can be seen, so that they do not appear as the player pulls up.
const VISIBLE_FROM_M: i32 = 300;
/// They are only set on the ground from afar: near by, they may be walking already.
const GROUND_BEYOND_M: f32 = 25.0;
const GROUND_RETRY_MS: i32 = 500;

/// How long the game may take to make someone.
const MAKE_TIMEOUT_MS: i32 = 20_000;
const NO_SCRIPT_MS: i32 = 6_000;

#[derive(Debug, Clone, PartialEq, Default)]
enum Stage {
    #[default]
    None,
    Asked { since_ms: i32 },
    /// The game is at it. Touched no earlier than when it says it is done.
    Making { task: PinnedTask, since_ms: i32 },
    Here(EntityHandle),
    Failed,
}

/// A pedestrian on the way from being wanted to standing there.
#[derive(Debug, Default)]
pub struct StagedPed {
    stage: Stage,
    model: u64,
    at: [f32; 3],
    /// Whether they stand on the ground yet, and when to try again.
    is_grounded: bool,
    next_try_ms: i32,
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl StagedPed {
    pub fn handle(&self) -> Option<EntityHandle> {
        match self.stage {
            Stage::Here(ped) => Some(ped),
            _ => None,
        }
    }

    /// Nobody more is wanted. Call [`Self::update`] on until there is somebody to send away or
    /// this says that there will not be.
    pub fn is_settled(&self) -> bool {
        !matches!(self.stage, Stage::Making { .. })
    }

    /// Takes back a request that has not been granted yet, and wants nobody any more.
    pub fn cancel(&mut self) {
        match self.stage {
            // It may have been granted since the last look: then somebody is on their way.
            Stage::Asked { since_ms } => {
                let task = outcome().and_then(|granted| granted.then(ped_task)?);
                self.stage = task.map_or(Stage::Failed, |task| Stage::Making { task, since_ms });
                if self.stage == Stage::Failed {
                    withdraw();
                }
            }
            Stage::None => self.stage = Stage::Failed,
            _ => {}
        }
    }

    pub const fn model(&self) -> u64 {
        self.model
    }

    /// Works towards one of `models` standing at `at`. Returns something for the log when there is
    /// news. Tried once: without them, nothing else changes.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        ctx: GameContext,
        registry: &NativeRegistry,
        models: &[u64],
        player_pos: [f32; 3],
        (at, heading_rad): ([f32; 3], f32),
        now_ms: i32,
    ) -> Option<String> {
        if !ctx.has_script_handler() {
            return None;
        }
        let away = distance(at, player_pos);
        match self.stage {
            Stage::None => {
                let Some(model) = usable_model(ctx, registry, models) else {
                    self.stage = Stage::Failed;
                    return Some("no passenger: the game knows none of the models".into());
                };
                if away > CREATE_WITHIN_M || !is_loaded(ctx, registry, model) {
                    return None;
                }
                if away < TOO_NEAR_M || (away <= SEEN_WITHIN_M && !is_hidden(ctx, registry, at, model)) {
                    return None;
                }
                self.model = model;
                self.at = at;
                self.stage = if ask_for_ped(model, at, heading_rad) {
                    Stage::Asked { since_ms: now_ms }
                } else {
                    Stage::Failed
                };
                None
            }
            Stage::Asked { since_ms } => {
                serve(ctx);
                match outcome() {
                    Some(true) => {
                        let _ = ctx.call(
                            registry,
                            hashes::SET_MODEL_AS_NO_LONGER_NEEDED,
                            &[NativeValue::U64(self.model)],
                        );
                        let Some(task) = ped_task() else {
                            self.stage = Stage::Failed;
                            return Some("no passenger: cannot follow how they are made".into());
                        };
                        self.stage = Stage::Making { task, since_ms: now_ms };
                        Some(format!("passenger asked for: model={:#x} at {:.1?}, {away:.0} m away", self.model, self.at))
                    }
                    Some(false) => {
                        self.stage = Stage::Failed;
                        Some("no passenger: the game refused, or its answer cannot be followed".into())
                    }
                    None if now_ms.saturating_sub(since_ms) >= NO_SCRIPT_MS => {
                        withdraw();
                        self.stage = Stage::Failed;
                        Some("no passenger: no running script could make one".into())
                    }
                    None => None,
                }
            }
            Stage::Making { task, since_ms } => match task.state() {
                Some(TaskState::Done(made)) => {
                    let ped = EntityHandle(made);
                    if !is_live(ctx, registry, ped, self.model) {
                        self.stage = Stage::Failed;
                        return Some("no passenger: made, but not there".into());
                    }
                    // New ones are out of sight until told otherwise, and would mind the traffic.
                    keep(ctx, registry, ped);
                    set_visible(ctx, registry, ped, true);
                    let ped_arg = NativeValue::Handle(ped);
                    let yes = NativeValue::Bool(true);
                    let _ = ctx.call(registry, hashes::SET_ENTITY_VISIBLE_REAL, &[ped_arg, yes, yes]);
                    let alpha = [ped_arg, NativeValue::Int(255), NativeValue::Bool(false)];
                    let _ = ctx.call(registry, hashes::SET_ENTITY_ALPHA, &alpha);
                    let calm = [ped_arg, NativeValue::Bool(true)];
                    let _ = ctx.call(registry, hashes::SET_BLOCKING_OF_NON_TEMPORARY_EVENTS, &calm);
                    // Seen from afar, and with ground to stand on there: otherwise they hang in the air
                    // until the player is close, and then drop.
                    let _ = ctx.call(registry, hashes::SET_ENTITY_LOD_DIST, &[ped_arg, NativeValue::Int(VISIBLE_FROM_M)]);
                    let _ = ctx.call(registry, hashes::SET_ENTITY_LOAD_COLLISION_FLAG, &[ped_arg, yes]);
                    stand(ctx, registry, ped);
                    self.stage = Stage::Here(ped);
                    Some(format!("passenger ready, {away:.0} m away"))
                }
                Some(TaskState::Running) if now_ms.saturating_sub(since_ms) < MAKE_TIMEOUT_MS => None,
                state => {
                    self.stage = Stage::Failed;
                    Some(format!("no passenger: {state:?}"))
                }
            },
            Stage::Here(ped) if !is_live(ctx, registry, ped, self.model) => {
                self.stage = Stage::Failed;
                Some("the passenger is gone".into())
            }
            Stage::Here(ped) if !self.is_grounded && away > GROUND_BEYOND_M && now_ms >= self.next_try_ms => {
                self.next_try_ms = now_ms.saturating_add(GROUND_RETRY_MS);
                let args = [NativeValue::Handle(ped), NativeValue::Bool(true)];
                self.is_grounded = ctx.call(registry, hashes::PLACE_ENTITY_ON_GROUND, &args) == Ok(NativeValue::Bool(true));
                self.is_grounded.then(|| format!("passenger stands on the ground, {away:.0} m away"))
            }
            Stage::Here(_) | Stage::Failed => None,
        }
    }
}

pub fn stand(ctx: GameContext, registry: &NativeRegistry, ped: EntityHandle) {
    let _ = ctx.call(registry, hashes::TASK_STAND_STILL, &[NativeValue::Handle(ped), NativeValue::Int(-1)]);
}

/// Sends `ped` off to wander, minding the world again.
pub fn walk_off(ctx: GameContext, registry: &NativeRegistry, ped: EntityHandle) {
    let ped = NativeValue::Handle(ped);
    let _ = ctx.call(registry, hashes::SET_ENTITY_LOAD_COLLISION_FLAG, &[ped, NativeValue::Bool(false)]);
    let _ = ctx.call(registry, hashes::SET_BLOCKING_OF_NON_TEMPORARY_EVENTS, &[ped, NativeValue::Bool(false)]);
    let _ = ctx.call(registry, hashes::TASK_WANDER_STANDARD, &[ped, NativeValue::Float(10.0), NativeValue::Int(10)]);
}

/// Whether `ped` minds what happens around them, such as a crash.
pub fn mind_the_world(ctx: GameContext, registry: &NativeRegistry, ped: EntityHandle, minds: bool) {
    let args = [NativeValue::Handle(ped), NativeValue::Bool(!minds)];
    let _ = ctx.call(registry, hashes::SET_BLOCKING_OF_NON_TEMPORARY_EVENTS, &args);
}

/// The hash of the name of the last line `ped` said, if any.
pub fn last_line(ctx: GameContext, registry: &NativeRegistry, ped: EntityHandle) -> Option<u32> {
    match ctx.call(registry, hashes::GET_LAST_PLAYED_SPEECH_FOR_PED, &[NativeValue::Handle(ped)]) {
        Ok(NativeValue::Uint(line)) if line != 0 => Some(line),
        _ => None,
    }
}

/// Has `ped` walk to `vehicle` and get in the back, on the right.
pub fn board(ctx: GameContext, registry: &NativeRegistry, ped: EntityHandle, vehicle: EntityHandle, timeout_ms: i32) {
    const BACK_RIGHT: i32 = 2;
    let _ = ctx.call(registry, hashes::TASK_ENTER_VEHICLE, &[
        NativeValue::Handle(ped),
        NativeValue::Handle(vehicle),
        NativeValue::Int(timeout_ms.max(1)),
        NativeValue::Int(BACK_RIGHT),
        NativeValue::Float(1.0), // walking
        NativeValue::Int(1),
    ]);
}

pub fn get_out(ctx: GameContext, registry: &NativeRegistry, ped: EntityHandle, vehicle: EntityHandle) {
    let _ = ctx.call(registry, hashes::TASK_LEAVE_VEHICLE, &[
        NativeValue::Handle(ped),
        NativeValue::Handle(vehicle),
        NativeValue::Int(0),
        NativeValue::Handle(EntityHandle::ZERO),
        NativeValue::U64(0),
        NativeValue::Int(0),
    ]);
}

/// Whether `ped` sits in `vehicle`, not counting while getting in.
pub fn is_in(ctx: GameContext, registry: &NativeRegistry, ped: EntityHandle, vehicle: EntityHandle) -> bool {
    let no = NativeValue::Bool(false);
    let args = [NativeValue::Handle(ped), NativeValue::Handle(vehicle), no, no, no];
    ctx.call(registry, hashes::IS_PED_IN_VEHICLE, &args) == Ok(NativeValue::Bool(true))
}
