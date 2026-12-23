//! One object a mod puts in the world and in the player's hands.
//!
//! The create call returns a task and wants that task's type from the calling script program (see
//! [`crate::script_type`]). Few programs know the type, and the mods' own tick always runs in the
//! first script of a frame, so while a request waits every script visit is offered it.
//! The approach comes from VISE (MIT), `object_spawn.cpp`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::gps::is_hidden;
use crate::hook::OwnedTickHub;
use crate::image::GameImage;
use crate::native::{
    hashes, EntityHandle, NativeRegistry, NativeSpec, NativeValue, ReturnKind, DEALERSHIP_SLICE_NATIVES,
};
use crate::peds::handles_in;
use crate::script_type::{self, TaskState, OBJECT_TASK_TYPE, PED_TASK_TYPE};
use crate::spawn::{is_live_vehicle as is_live, keep_vehicle as keep};
use crate::staging::StagedVehicle;
use crate::tick::GameContext;

const CREATE_OBJECT_NO_OFFSET: u64 = 0xB5D9_3148_0F97_5EE7;
const GET_CLOSEST_OBJECT_OF_TYPE: u64 = 0xB6C9_BC96_1EBC_05DD;
const ATTACH_ENTITY_TO_ENTITY: u64 = 0x54F8_6920_9464_42C7;
const PLACE_OBJECT_ON_GROUND: u64 = 0x11DF_055C_A757_AF15;
const DETACH_ENTITY: u64 = 0x4071_352C_9B32_1629;
const SET_ENTITY_COLLISION: u64 = 0xF6BA_C473_0990_7DF6;
const GET_ENTITY_HEALTH: u64 = 0x158C_3F08_7DC9_7878;
const IS_PED_RAGDOLL: u64 = 0xA7E3_A4AA_B81B_1688;
const GET_FIRST_ENTITY_PED_IS_CARRYING: u64 = 0xB0D3_D669_27F9_32D5;
const GET_CARRY_TYPE: u64 = 0xB40D_F581_2D83_D419;
const GET_CARRIABLE_STATE: u64 = 0x3C91_0224_9E6E_BDF6;

const GET_ENTITY_ATTACHED_TO: u64 = 0x75A9_9B7E_A928_EC77;
const DETACH_CARRIABLE_ENTITY: u64 = 0x7E30_8D87_12FF_28D0;
const TASK_CARRIABLE: u64 = 0x0CA3_380A_0F4B_08A6;
const MAKE_OBJECT_NOT_CARRIABLE: u64 = 0xD6F6_7CB2_9840_312D;
const REQUEST_CARRY_SETUP: u64 = 0xB91E_61D3_008B_A4FC;
const HAS_CARRY_SETUP_LOADED: u64 = 0x7B58_33A6_470A_D5C0;

const SPECS: &[NativeSpec] = &[
    NativeSpec {
        hash: CREATE_OBJECT_NO_OFFSET,
        name: "OBJECT::CREATE_OBJECT_NO_OFFSET",
        rva: 0x04C1_29C0,
        expected_prologue: &[0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x60, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89],
        arg_slots: 11, // see `create`; returns a script task
        return_kind: ReturnKind::U64,
    },
    NativeSpec {
        hash: GET_CLOSEST_OBJECT_OF_TYPE,
        name: "OBJECT::GET_CLOSEST_OBJECT_OF_TYPE",
        rva: 0x04C1_32F0,
        expected_prologue: &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x50, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x5A],
        arg_slots: 6, // Vec3 (2) + f32 radius + u64 model + unread + bool script objects only
        return_kind: ReturnKind::Handle,
    },
    NativeSpec {
        hash: ATTACH_ENTITY_TO_ENTITY,
        name: "ENTITY::ATTACH_ENTITY_TO_ENTITY",
        rva: 0x03C0_5B90,
        expected_prologue: &[0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x90, 0x00, 0x00, 0x00, 0x83, 0x79, 0x10],
        arg_slots: 14, // entity (2) + to (2) + i32 bone + Vec3 offset (2) + Vec3 radians (2) + 4 bools + i32 order
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: PLACE_OBJECT_ON_GROUND,
        name: "OBJECT::PLACE_OBJECT_ON_GROUND_PROPERLY",
        rva: 0x04C1_6080,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x4B, 0x48],
        arg_slots: 4, // object (2) + two bools
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: DETACH_ENTITY,
        name: "ENTITY::DETACH_ENTITY",
        rva: 0x03C0_71E0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x41, 0x48],
        arg_slots: 4, // entity (2) + bool dynamic + bool collision
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: SET_ENTITY_COLLISION,
        name: "ENTITY::SET_ENTITY_COLLISION",
        rva: 0x03C1_34D0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x49, 0x48],
        arg_slots: 5, // entity (2) + bool on + bool keep physics + bool
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: GET_ENTITY_HEALTH,
        name: "ENTITY::GET_ENTITY_HEALTH",
        rva: 0x03C0_9F50,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x3B, 0x48],
        arg_slots: 2,
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: IS_PED_RAGDOLL,
        name: "PED::IS_PED_RAGDOLL",
        rva: 0x04BD_1410,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x3C, 0x48],
        arg_slots: 2,
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: GET_FIRST_ENTITY_PED_IS_CARRYING,
        name: "PED::_GET_FIRST_ENTITY_PED_IS_CARRYING",
        rva: 0x04BC_AD20,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x61, 0x48],
        arg_slots: 2,
        return_kind: ReturnKind::Handle,
    },
    NativeSpec {
        hash: GET_CARRY_TYPE,
        name: "ENTITY::_GET_CARRIABLE_ENTITY_CARRY_TYPE",
        rva: 0x03C0_8DF0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x3B, 0x48],
        arg_slots: 2,
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: GET_CARRIABLE_STATE,
        name: "ENTITY::GET_CARRIABLE_ENTITY_STATE",
        rva: 0x03C0_8EC0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x3B, 0x48],
        arg_slots: 2,
        return_kind: ReturnKind::Uint,
    },
];

/// For the game's own way of carrying. Argument layouts read from the 1.0.2.1 code.
const CARRY_SPECS: &[NativeSpec] = &[
    NativeSpec {
        hash: TASK_CARRIABLE,
        name: "TASK::TASK_CARRIABLE",
        rva: 0x044C_45B0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x58, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x51, 0x48],
        arg_slots: 7, // object (2) + u32 setup + carrier or none (2) + i32 + i32 flags
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: MAKE_OBJECT_NOT_CARRIABLE,
        name: "TASK::MAKE_OBJECT_NOT_CARRIABLE",
        rva: 0x044C_11C0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x32, 0x48],
        arg_slots: 2,
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: REQUEST_CARRY_SETUP,
        name: "TASK::_REQUEST_CARRIABLE_CONFIG",
        rva: 0x044C_22E0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x35, 0x48],
        arg_slots: 3, // u32 setup + object (2); needs a script handler
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: HAS_CARRY_SETUP_LOADED,
        name: "TASK::_HAS_REQUESTED_CARRIABLE_CONFIG_LOADED",
        rva: 0x044B_F900,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x3F, 0x48],
        arg_slots: 3,
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: GET_ENTITY_ATTACHED_TO,
        name: "ENTITY::GET_ENTITY_ATTACHED_TO",
        rva: 0x03C0_9A90,
        expected_prologue: &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x47],
        arg_slots: 2,
        return_kind: ReturnKind::Handle,
    },
    NativeSpec {
        hash: DETACH_CARRIABLE_ENTITY,
        name: "PED::DETACH_CARRIABLE_ENTITY",
        rva: 0x04BC_9330,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x39, 0x48],
        arg_slots: 4, // object (2) + unread + bool
        return_kind: ReturnKind::Void,
    },
];

const IS_ENTITY_DEAD: u64 = 0x18AF_B445_82A4_E077;
const IS_DEAD_SPEC: NativeSpec = NativeSpec {
    hash: IS_ENTITY_DEAD,
    name: "ENTITY::IS_ENTITY_DEAD",
    rva: 0x03C0_DDB0,
    expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x3C],
    arg_slots: 2,
    return_kind: ReturnKind::Bool,
};

/// Only for the log, so a build without it still gets everything else.
const GET_ALL_ATTACHED_ENTITIES: u64 = 0x2FAA_28C1_6C83_0F1C;
const ATTACHMENT_SPECS: &[NativeSpec] = &[NativeSpec {
    hash: GET_ALL_ATTACHED_ENTITIES,
    name: "ENTITY::_GET_ALL_ATTACHED_ENTITIES",
    rva: 0x03C0_8AB0,
    expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x39, 0x48],
    arg_slots: 2,
    return_kind: ReturnKind::U64, // a new script array of handles, or null
}];

/// `(EntityHandle*) -> entity`, null for a stale handle.
const RVA_FIND_ENTITY: u32 = 0x007B_A630;
const FIND_ENTITY_PROLOGUE: [u8; 16] = [
    0x56, 0x48, 0x83, 0xEC, 0x20, 0xE8, 0x96, 0xCC, 0xC7, 0xFF, 0x48, 0x85, 0xC0, 0x74, 0x1E, 0x48,
];
/// `(setups, u32* out, entity)`: the carry setup `TASK_CARRIABLE` picks for an entity by itself,
/// or 0. Asked for beforehand, because the task goes on without one.
const RVA_DEFAULT_SETUP: u32 = 0x0131_41A0;
const DEFAULT_SETUP_PROLOGUE: [u8; 16] = [
    0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x41, 0x80, 0x78, 0x30, 0x03, 0x4C, 0x89, 0xC7,
];
/// Holds a pointer to all carry setups.
const RVA_SETUPS: usize = 0x0AB7_F988;

const RVA_PIN_TASK: u32 = 0x0381_A110;
const PIN_TASK_PROLOGUE: [u8; 16] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x38, 0x48, 0x89, 0xD7,
];
/// Every created object keeps its finished task pinned, because letting go of one safely needs the
/// collector's own state. The cap keeps that waste small.
const MAX_CREATED: usize = 256;

struct Creator {
    natives: NativeRegistry,
    pin_task: usize,
    image: std::ops::Range<usize>,
    /// Missing if this build does not carry the way [`CARRY_SPECS`] expects.
    carry_setups: Option<CarrySetups>,
    /// [`ATTACHMENT_SPECS`], if this build has them.
    attachments: Option<NativeRegistry>,
    /// For making and watching pedestrians.
    peds: Option<NativeRegistry>,
}

#[derive(Clone, Copy)]
struct CarrySetups {
    find_entity: usize,
    default_setup: usize,
    all: usize,
}

static CREATOR: OnceLock<Creator> = OnceLock::new();
/// Lets a script visit see at a glance that nothing waits.
static WAITING: AtomicBool = AtomicBool::new(false);
static DESK: Mutex<Option<Desk>> = Mutex::new(None);

#[derive(Debug, Clone, Copy, PartialEq)]
struct Request {
    model: u64,
    pos: [f32; 3],
    /// Which way a pedestrian faces, in radians; `None` for an object.
    ped_heading: Option<f32>,
}

impl Request {
    const fn task_type(&self) -> u64 {
        if self.ped_heading.is_some() { PED_TASK_TYPE } else { OBJECT_TASK_TYPE }
    }
}

/// A script task kept from the collector, and in which block of the thread its heap is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PinnedTask {
    slot: usize,
    handle: u32,
}

impl PinnedTask {
    /// Finds the block by looking for the one whose heap has `task` under `handle`, just pinned.
    fn new(handle: u32, task: usize) -> Option<Self> {
        (0..MAX_THREAD_BLOCKS)
            .find(|&slot| thread_block(slot).and_then(|block| script_type::pinned(&read_memory, block, handle)) == Some(task))
            .map(|slot| Self { slot, handle })
    }

    /// Only on the game's script thread.
    pub(crate) fn state(self) -> Option<TaskState> {
        let task = script_type::pinned(&read_memory, thread_block(self.slot)?, self.handle)?;
        script_type::task_state(&read_memory, task)
    }
}

const MAX_THREAD_BLOCKS: usize = 64;

/// The `slot`th block of thread-local memory of this thread.
#[cfg(windows)]
fn thread_block(slot: usize) -> Option<usize> {
    let blocks: usize;
    // SAFETY: reads the pointer every Windows thread has at this place.
    unsafe { std::arch::asm!("mov {}, gs:[0x58]", out(reg) blocks, options(nostack, readonly, preserves_flags)) };
    let mut raw = [0; 8];
    read_memory(blocks.checked_add(slot * 8)?, &mut raw)
        .then(|| u64::from_le_bytes(raw) as usize)
        .filter(|&block| block >= 0x1_0000)
}

#[cfg(not(windows))]
fn thread_block(_slot: usize) -> Option<usize> {
    None
}

#[derive(Default)]
struct Desk {
    request: Option<Request>,
    outcome: Option<bool>,
    /// Token per script program; `None` for programs without the type.
    tokens: HashMap<(usize, u64), Option<u32>>,
    last_search: Option<Instant>,
    /// The task making the pedestrian last asked for.
    ped_task: Option<PinnedTask>,
    created: usize,
}

/// Verified natives for props. Bind once per DLL.
#[derive(Clone, Copy)]
pub struct LiveProps(&'static Creator);

/// The hub whose script visits this DLL listens in on, and what it ran before.
static HUB: AtomicPtr<OwnedTickHub> = AtomicPtr::new(std::ptr::null_mut());
static NEXT_IN_CHAIN: AtomicUsize = AtomicUsize::new(0);

/// Sees every script visit of `hub`, whichever DLL owns it, by standing in for the original
/// function the hub goes on to. This neither patches the game nor changes the hub's layout, so
/// it also works with a hub made by an older DLL.
fn listen_in(hub: &OwnedTickHub) -> bool {
    if !HUB.load(Ordering::Acquire).is_null() {
        return true;
    }
    HUB.store(std::ptr::from_ref(hub).cast_mut(), Ordering::Release);
    let ours: unsafe extern "C" fn(usize) = on_script_visit;
    // Tried again if another DLL steps in at the same moment.
    let chained = hub.original_trampoline.try_update(Ordering::AcqRel, Ordering::Acquire, |next| {
        NEXT_IN_CHAIN.store(next, Ordering::Release);
        (next != 0).then_some(ours as usize)
    });
    if chained.is_err() {
        HUB.store(std::ptr::null_mut(), Ordering::Release);
    }
    chained.is_ok()
}

/// # Safety
/// Called by the hub in place of the game's script function, with the same thread argument.
unsafe extern "C" fn on_script_visit(thread: usize) {
    if WAITING.load(Ordering::Acquire) && is_running(thread) {
        let hub = HUB.load(Ordering::Acquire);
        // A panic must not cross into the game; it only costs the prop.
        if std::panic::catch_unwind(|| serve(GameContext::with_hub(thread, hub, 0))).is_err() {
            WAITING.store(false, Ordering::Release);
        }
    }
    // SAFETY: the function the hub ran before, stored before this one could be called.
    unsafe {
        let next: unsafe extern "C" fn(usize) = std::mem::transmute(NEXT_IN_CHAIN.load(Ordering::Acquire));
        next(thread);
    }
}

/// Whether `thread` is a live script about to run, by the same checks as the script hook.
fn is_running(thread: usize) -> bool {
    let mut raw = [0; 0x50];
    if !read_memory(thread, &mut raw) {
        return false;
    }
    let word = |at: usize| u64::from_le_bytes(raw[at..at + 8].try_into().unwrap_or_default());
    raw[0x10] == 1 && word(0x40) != 0 && word(0x48) >= word(0x40)
}

impl LiveProps {
    /// `hub` is where this DLL's tick is registered.
    pub fn bind(image: &GameImage, hub: &OwnedTickHub) -> Option<Self> {
        let pin_task = image.check(RVA_PIN_TASK, &PIN_TASK_PROLOGUE).ok()?.as_ptr() as usize;
        let every: Vec<NativeSpec> = SPECS.iter().chain(CARRY_SPECS).copied().collect();
        let with_carry = NativeRegistry::bind_from_image(image, &every).ok();
        let address = |rva, prologue| Some(image.check(rva, prologue).ok()?.as_ptr() as usize);
        let carry_setups = with_carry.is_some().then_some(()).and_then(|()| {
            Some(CarrySetups {
                find_entity: address(RVA_FIND_ENTITY, &FIND_ENTITY_PROLOGUE)?,
                default_setup: address(RVA_DEFAULT_SETUP, &DEFAULT_SETUP_PROLOGUE)?,
                all: image.base().as_ptr() as usize + RVA_SETUPS,
            })
        });
        let natives = with_carry.or_else(|| NativeRegistry::bind_from_image(image, SPECS).ok())?;
        let attachments = NativeRegistry::bind_from_image(image, ATTACHMENT_SPECS).ok();
        let make_ped = DEALERSHIP_SLICE_NATIVES.iter().find(|spec| spec.hash == hashes::CREATE_PED_OUTFIT_VARIANT);
        let ped_specs: Vec<NativeSpec> = make_ped.into_iter().chain([&IS_DEAD_SPEC]).copied().collect();
        let peds = NativeRegistry::bind_from_image(image, &ped_specs).ok().filter(|_| make_ped.is_some());
        let base = image.base().as_ptr() as usize;
        let image = base..base + image.size_of_image();
        let creator = CREATOR.get_or_init(|| Creator { natives, pin_task, image, carry_setups, attachments, peds });
        listen_in(hub).then_some(Self(creator))
    }

    fn call(&self, ctx: GameContext, hash: u64, args: &[NativeValue]) -> Option<NativeValue> {
        ctx.call(&self.0.natives, hash, args).ok()
    }

    pub fn health(&self, ctx: GameContext, ped: EntityHandle) -> Option<i32> {
        match self.call(ctx, GET_ENTITY_HEALTH, &[NativeValue::Handle(ped)]) {
            Some(NativeValue::Int(health)) => Some(health),
            _ => None,
        }
    }

    pub fn is_dead(&self, ctx: GameContext, ped: EntityHandle) -> bool {
        let answer = self.0.peds.as_ref().and_then(|peds| ctx.call(peds, IS_ENTITY_DEAD, &[NativeValue::Handle(ped)]).ok());
        answer == Some(NativeValue::Bool(true))
    }

    pub fn is_knocked_down(&self, ctx: GameContext, ped: EntityHandle) -> bool {
        self.call(ctx, IS_PED_RAGDOLL, &[NativeValue::Handle(ped)]) == Some(NativeValue::Bool(true))
    }

    /// The first thing the game itself has `ped` carry, for finding out how its own carrying is
    /// set up. Things in the hand count, such as a phone.
    pub fn describe_carried(
        &self,
        ctx: GameContext,
        registry: &NativeRegistry,
        ped: EntityHandle,
    ) -> Option<String> {
        Some(self.describe(ctx, registry, self.first_carried(ctx, ped)?))
    }

    /// Everything on `ped`: the first thing the game has it carry, then whatever else is attached.
    pub fn describe_held(&self, ctx: GameContext, registry: &NativeRegistry, ped: EntityHandle) -> Vec<String> {
        held(self.first_carried(ctx, ped), self.attached_to(ctx, ped))
            .into_iter()
            .map(|(how, object)| format!("{how} {}", self.describe(ctx, registry, object)))
            .collect()
    }

    fn first_carried(&self, ctx: GameContext, ped: EntityHandle) -> Option<EntityHandle> {
        match self.call(ctx, GET_FIRST_ENTITY_PED_IS_CARRYING, &[NativeValue::Handle(ped)]) {
            Some(NativeValue::Handle(entity)) if entity.is_valid() => Some(entity),
            _ => None,
        }
    }

    fn attached_to(&self, ctx: GameContext, ped: EntityHandle) -> Vec<EntityHandle> {
        let Some(natives) = &self.0.attachments else {
            return Vec::new();
        };
        match ctx.call(natives, GET_ALL_ATTACHED_ENTITIES, &[NativeValue::Handle(ped)]) {
            Ok(NativeValue::U64(array)) => handles_in(array as usize).unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    fn describe(&self, ctx: GameContext, registry: &NativeRegistry, object: EntityHandle) -> String {
        let of = [NativeValue::Handle(object)];
        let model = match ctx.call(registry, hashes::GET_ENTITY_MODEL, &of) {
            Ok(NativeValue::U64(model)) => format!("0x{model:016X}"),
            _ => "unknown".into(),
        };
        let number = |native| match self.call(ctx, native, &of) {
            Some(NativeValue::Int(n)) => n.to_string(),
            Some(NativeValue::Uint(n)) => n.to_string(),
            _ => "unknown".into(),
        };
        let setup = self.own_carry_setup(object).map_or("none".into(), |setup| format!("0x{setup:08X}"));
        format!(
            "model={model} carry_type={} state={} setup={setup}",
            number(GET_CARRY_TYPE),
            number(GET_CARRIABLE_STATE),
        )
    }

    /// The carry setup the game has for `object`, if any.
    fn own_carry_setup(&self, object: EntityHandle) -> Option<u32> {
        let CarrySetups { find_entity, default_setup, all } = self.0.carry_setups?;
        let mut raw = [0; 8];
        let setups = read_memory(all, &mut raw).then(|| u64::from_le_bytes(raw) as usize)?;
        if setups < 0x1_0000 {
            return None;
        }
        #[repr(align(16))]
        struct Handle(#[allow(dead_code)] [u64; 2]);
        let handle = Handle(object.0);
        let mut setup = 0u32;
        // SAFETY: both functions matched their code, are called on the game's script thread, and
        // only read the entity, which is checked for null in between.
        unsafe {
            let find: unsafe extern "C" fn(*const Handle) -> usize = std::mem::transmute(find_entity);
            let entity = find(&handle);
            if entity == 0 {
                return None;
            }
            let default: unsafe extern "C" fn(usize, *mut u32, usize) = std::mem::transmute(default_setup);
            default(setups, &mut setup, entity);
        }
        (setup != 0).then_some(setup)
    }

    fn closest(&self, ctx: GameContext, model: u64, pos: [f32; 3], radius: f32) -> Option<EntityHandle> {
        [true, false].into_iter().find_map(|script_objects_only| {
            let args = [
                NativeValue::Vec3(pos),
                NativeValue::Float(radius),
                NativeValue::U64(model),
                NativeValue::U64(0),
                NativeValue::Bool(script_objects_only),
            ];
            match self.call(ctx, GET_CLOSEST_OBJECT_OF_TYPE, &args) {
                Some(NativeValue::Handle(object)) if object.is_valid() => Some(object),
                _ => None,
            }
        })
    }

    pub fn position(&self, ctx: GameContext, registry: &NativeRegistry, object: EntityHandle) -> Option<[f32; 3]> {
        let args = [NativeValue::Handle(object), NativeValue::Bool(true)];
        match ctx.call(registry, hashes::GET_ENTITY_COORDS, &args) {
            Ok(NativeValue::Vec3(pos)) => Some(pos),
            _ => None,
        }
    }

    fn attach_in_front(&self, ctx: GameContext, object: EntityHandle, ped: EntityHandle) {
        self.set_collision(ctx, object, false);
        let _ = self.call(ctx, ATTACH_ENTITY_TO_ENTITY, &[
            NativeValue::Handle(object),
            NativeValue::Handle(ped),
            NativeValue::Int(0),
            NativeValue::Vec3(HELD_OFFSET),
            NativeValue::Vec3([0.0; 3]),
            NativeValue::Bool(false),
            NativeValue::Bool(false),
            NativeValue::Bool(false),
            NativeValue::Bool(false),
            NativeValue::Int(2),
        ]);
    }

    /// Lets go of `object`; `solid` makes it fall and lie there like any other.
    fn detach(&self, ctx: GameContext, object: EntityHandle, solid: bool) {
        let _ = self.call(ctx, DETACH_ENTITY, &[
            NativeValue::Handle(object),
            NativeValue::Bool(solid),
            NativeValue::Bool(solid),
        ]);
        self.set_collision(ctx, object, solid);
    }

    /// Puts `object` up for carrying by `setup` (0 for the one it has), by `carrier` or by anyone.
    fn task_carriable(&self, ctx: GameContext, object: EntityHandle, setup: u32, carrier: EntityHandle) {
        let _ = self.call(ctx, TASK_CARRIABLE, &[
            NativeValue::Handle(object),
            NativeValue::Uint(setup),
            NativeValue::Handle(carrier),
            NativeValue::Int(0),
            NativeValue::Int(0),
        ]);
    }

    fn is_in_hands(&self, ctx: GameContext, object: EntityHandle, ped: EntityHandle) -> bool {
        self.call(ctx, GET_ENTITY_ATTACHED_TO, &[NativeValue::Handle(object)]) == Some(NativeValue::Handle(ped))
            || self.first_carried(ctx, ped) == Some(object)
    }

    /// Has whoever carries `object` in the game's own way drop it. It stays up for carrying.
    fn let_go(&self, ctx: GameContext, object: EntityHandle) {
        let _ = self.call(ctx, DETACH_CARRIABLE_ENTITY, &[
            NativeValue::Handle(object),
            NativeValue::Bool(false),
            NativeValue::Bool(false),
        ]);
    }

    /// The nearest object of any of `models` within `radius` of `pos`: where it is and its heading
    /// in radians.
    pub fn nearest(
        &self,
        ctx: GameContext,
        registry: &NativeRegistry,
        models: &[u64],
        pos: [f32; 3],
        radius: f32,
    ) -> Option<([f32; 3], f32)> {
        models
            .iter()
            .filter_map(|&model| self.closest(ctx, model, pos, radius))
            .filter_map(|object| {
                let at = self.position(ctx, registry, object)?;
                match ctx.call(registry, hashes::GET_ENTITY_HEADING, &[NativeValue::Handle(object)]) {
                    Ok(NativeValue::Float(heading)) => Some((at, heading)),
                    _ => None,
                }
            })
            .min_by(|(a, _), (b, _)| {
                let away = |at: &[f32; 3]| (at[0] - pos[0]).hypot(at[1] - pos[1]);
                away(a).total_cmp(&away(b))
            })
    }

    fn set_collision(&self, ctx: GameContext, object: EntityHandle, on: bool) {
        let _ = self.call(ctx, SET_ENTITY_COLLISION, &[
            NativeValue::Handle(object),
            NativeValue::Bool(on),
            NativeValue::Bool(true),
            NativeValue::Bool(false),
        ]);
    }
}

/// Joins what a ped carries with all that is attached to it, naming each once.
fn held(carried: Option<EntityHandle>, attached: Vec<EntityHandle>) -> Vec<(&'static str, EntityHandle)> {
    let others = attached.into_iter().filter(|&object| Some(object) != carried);
    carried.map(|object| ("carried", object)).into_iter().chain(others.map(|object| ("attached", object))).collect()
}

fn with_desk<T>(work: impl FnOnce(&mut Desk) -> T) -> Option<T> {
    let mut desk = DESK.try_lock().ok()?;
    Some(work(desk.get_or_insert_default()))
}

fn ask_for(model: u64, pos: [f32; 3]) -> bool {
    ask(Request { model, pos, ped_heading: None })
}

/// The same for a pedestrian. One request at a time, of either kind.
pub(crate) fn ask_for_ped(model: u64, pos: [f32; 3], heading_rad: f32) -> bool {
    !WAITING.load(Ordering::Acquire) && ask(Request { model, pos, ped_heading: Some(heading_rad) })
}

/// The task of the pedestrian last granted.
pub(crate) fn ped_task() -> Option<PinnedTask> {
    with_desk(|desk| desk.ped_task.take()).flatten()
}

/// Whether the last request was granted, once that is known.
pub(crate) fn outcome() -> Option<bool> {
    with_desk(|desk| desk.outcome.take()).flatten()
}

fn ask(request: Request) -> bool {
    let asked = with_desk(|desk| {
        if desk.created >= MAX_CREATED {
            return false;
        }
        // A program may have learned the type since it was last searched.
        desk.tokens.retain(|_, token| token.is_some());
        desk.request = Some(request);
        desk.outcome = None;
        true
    }) == Some(true);
    if asked {
        WAITING.store(true, Ordering::Release);
    }
    asked
}

pub(crate) fn withdraw() {
    WAITING.store(false, Ordering::Release);
    let _ = with_desk(|desk| desk.request = None);
}

/// Creates the waiting object if the script being visited can.
pub(crate) fn serve(ctx: GameContext) {
    let Some(creator) = CREATOR.get().filter(|_| WAITING.load(Ordering::Acquire)) else {
        return;
    };
    if !ctx.has_script_handler() {
        return;
    }
    let _ = with_desk(|desk| {
        let Some(request) = desk.request else {
            return;
        };
        let Some(token) = running_program(creator, ctx)
            .and_then(|program| token_for(desk, program, request.task_type()))
        else {
            return;
        };
        desk.request = None;
        desk.created += 1;
        let task = create(creator, ctx, request, token);
        desk.outcome = Some(match (request.ped_heading, task) {
            (None, task) => task.is_some(),
            // Without a way to follow the task, nobody would know when the ped is finished.
            (Some(_), task) => {
                desk.ped_task = task.and_then(|(handle, task)| PinnedTask::new(handle, task));
                desk.ped_task.is_some()
            }
        });
        WAITING.store(false, Ordering::Release);
    });
}

/// Searches at most one unknown program per few milliseconds, as a table can be large.
fn token_for(desk: &mut Desk, program: usize, task_type: u64) -> Option<u32> {
    if let Some(&known) = desk.tokens.get(&(program, task_type)) {
        let token = known?;
        if script_type::names(&read_memory, program, token, task_type) {
            return Some(token);
        }
    }
    if desk.last_search.is_some_and(|at| at.elapsed() < Duration::from_millis(12)) {
        return None;
    }
    let token = script_type::find(&read_memory, program, task_type);
    desk.last_search = Some(Instant::now());
    desk.tokens.insert((program, task_type), token);
    token
}

/// The arguments of `CREATE_PED_OUTFIT_VARIANT`, as VISE passes them.
fn create_ped_args(model: u64, pos: [f32; 3], heading_rad: f32, token: u32) -> [NativeValue; 13] {
    let word = NativeValue::U64;
    [
        word(model),
        NativeValue::Vec3(pos),
        NativeValue::Float(heading_rad),
        word(1),
        word(0),
        word(1),
        word(0),
        word(0),
        NativeValue::Uint((-15_793_149_i32).cast_unsigned()),
        word(1),
        word(0),
        word(0),
        NativeValue::Uint(token),
    ]
}

/// The handle and address of the script task that makes what `request` asks for.
fn create(creator: &Creator, ctx: GameContext, request: Request, token: u32) -> Option<(u32, usize)> {
    let Request { model, pos, ped_heading } = request;
    if let Some(heading) = ped_heading {
        let args = create_ped_args(model, pos, heading, token);
        return pin(creator, ctx.call(creator.peds.as_ref()?, hashes::CREATE_PED_OUTFIT_VARIANT, &args).ok()?);
    }
    let task = ctx.call(&creator.natives, CREATE_OBJECT_NO_OFFSET, &[
        NativeValue::U64(model),
        NativeValue::Vec3(pos),
        NativeValue::Bool(false), // networked
        NativeValue::Bool(true),  // owned by the script
        NativeValue::U64(0),      // unread
        NativeValue::Bool(true),  // dynamic
        NativeValue::Bool(false),
        NativeValue::U64(0),
        NativeValue::U64(0),
        NativeValue::Uint(token),
    ]);
    pin(creator, task.ok()?)
}

/// Keeps the script task a create call returned, if it did.
fn pin(creator: &Creator, task: NativeValue) -> Option<(u32, usize)> {
    let NativeValue::U64(task) = task else {
        return None;
    };
    if task < 0x1_0000 {
        return None;
    }
    // Pinned at once, before the collector can run, and for good (see `MAX_CREATED`).
    #[repr(align(16))]
    struct Holder([u32; 4]);
    let holder: *mut Holder = Box::leak(Box::new(Holder([0; 4])));
    // SAFETY: the address matched the game's pin function, which writes a handle to `task` into
    // the 16-byte holder.
    unsafe {
        let pin: unsafe extern "C" fn(*mut Holder, usize) = std::mem::transmute(creator.pin_task);
        pin(holder, task as usize);
        Some(((*holder).0[0], task as usize))
    }
}

/// The program of the script being visited, asked for through its thread's virtual getter.
fn running_program(creator: &Creator, ctx: GameContext) -> Option<usize> {
    let read_ptr = |at: usize| {
        let mut raw = [0; 8];
        read_memory(at, &mut raw).then(|| u64::from_le_bytes(raw) as usize)
    };
    let thread = ctx.script_thread_addr();
    let vtable = read_ptr(thread).filter(|at| creator.image.contains(at))?;
    let getter = read_ptr(vtable + 0x20).filter(|at| creator.image.contains(at))?;
    // SAFETY: a method in the game's image, from the vtable of the thread being visited.
    let program = unsafe {
        let get: unsafe extern "C" fn(usize) -> usize = std::mem::transmute(getter);
        get(thread)
    };
    (program >= 0x1_0000).then_some(program)
}

#[cfg(windows)]
pub(crate) fn read_memory(at: usize, out: &mut [u8]) -> bool {
    let readable: usize = crate::hook::win32::readable_regions(at, out.len()).iter().map(|r| r.1).sum();
    if at == 0 || readable != out.len() {
        return false;
    }
    // SAFETY: the whole range was just found to be readable.
    unsafe { std::ptr::copy_nonoverlapping(at as *const u8, out.as_mut_ptr(), out.len()) };
    true
}

#[cfg(not(windows))]
pub(crate) fn read_memory(_at: usize, _out: &mut [u8]) -> bool {
    false
}

/// In front of the belly, in metres right, ahead and up of the ped's middle.
const HELD_OFFSET: [f32; 3] = [0.0, 0.42, 0.02];
const FIND_RADIUS_M: f32 = 3.0;
const MADE_AHEAD_M: f32 = 0.9;
/// Close enough for the ground to have loaded.
const CREATE_WITHIN_M: f32 = 95.0;
/// This near, an object is only put on the ground while the player cannot see the spot...
const SEEN_WITHIN_M: f32 = 50.0;
/// ...unless they have kept it in view this long.
const HIDE_WAIT_MS: i32 = 1_500;
const MODEL_WAIT_MS: i32 = 20_000;
const MAX_TRIES: u8 = 4;
const RETRY_MS: i32 = 5_000;
const NO_SCRIPT_MS: i32 = 6_000;

/// Where a [`CarriedProp`] should be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    Ground([f32; 3]),
    Held,
    Hidden,
}

/// The game's own carrying, with its prompt and its animations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum GameCarry {
    /// Not asked for yet.
    #[default]
    Off,
    Loading { setup: u32, since_ms: i32, asked_ms: i32 },
    /// Anyone may pick the object up. `handed_ms` is since when the player has been told to.
    Offered { handed_ms: Option<i32>, was_in_hands: bool },
    /// The game will not, so the object is held in place.
    Refused,
}

const SETUP_WAIT_MS: i32 = 5_000;
/// The request belongs to the script being visited, which can change, so it is repeated.
const SETUP_ASK_AGAIN_MS: i32 = 500;
/// How long the player may take to pick the object up once told to.
const HAND_WAIT_MS: i32 = 5_000;
/// How long the game may take to let go once its carrying is stopped; it would undo an earlier
/// attachment.
const LET_GO_MS: i32 = 300;

/// An object that is made when needed and follows a [`Place`]. When it cannot be made, nothing
/// else depends on it.
#[derive(Debug, Default)]
pub struct CarriedProp {
    model: u64,
    object: StagedVehicle,
    made_at: [f32; 3],
    asked_ms: Option<i32>,
    already_there: Option<EntityHandle>,
    tries: u8,
    retry_at_ms: i32,
    loading_since_ms: Option<i32>,
    in_view_since_ms: Option<i32>,
    has_given_up: bool,
    attached_to: Option<EntityHandle>,
    hidden: bool,
    game_carry: GameCarry,
    /// How many of the models the player could not be made to carry.
    unfit_models: usize,
    /// Objects of those, to be handed back to the game.
    discarded: Vec<(EntityHandle, u64)>,
    /// When the object may be attached again.
    attach_from_ms: i32,
}

impl CarriedProp {
    /// Where the object is, once there is one.
    pub fn position(&self, ctx: GameContext, registry: &NativeRegistry, props: LiveProps) -> Option<[f32; 3]> {
        match self.object {
            StagedVehicle::Ready(object) => props.position(ctx, registry, object),
            _ => None,
        }
    }

    /// Whether the object is in the hands of `ped`, which it is not while it is still being made, or
    /// `None` if the game will not see to the carrying.
    pub fn holding(&self, ctx: GameContext, props: LiveProps, ped: EntityHandle) -> Option<bool> {
        match (self.game_carry, &self.object) {
            (GameCarry::Offered { .. }, StagedVehicle::Ready(object)) => Some(props.is_in_hands(ctx, *object, ped)),
            (GameCarry::Refused, _) => None,
            _ => (!self.has_given_up).then_some(false),
        }
    }

    /// Takes the object out of the game's carrying for good, if it is there.
    fn refuse_game_carry(&mut self, ctx: GameContext, props: LiveProps, now_ms: i32) {
        if let (GameCarry::Offered { .. }, Some(object)) = (self.game_carry, self.object.handle()) {
            self.attach_from_ms = now_ms.saturating_add(LET_GO_MS);
            let _ = props.call(ctx, MAKE_OBJECT_NOT_CARRIABLE, &[NativeValue::Handle(object)]);
        }
        self.game_carry = GameCarry::Refused;
    }

    /// Has the game offer the object for carrying, and carry it when `place` says so. Returns
    /// something for the log when there is news.
    #[allow(clippy::too_many_arguments)]
    fn drive_game_carry(
        &mut self,
        ctx: GameContext,
        registry: &NativeRegistry,
        props: LiveProps,
        models: &[u64],
        (object, ped): (EntityHandle, EntityHandle),
        place: Place,
        now_ms: i32,
    ) -> Option<String> {
        if place == Place::Hidden || !ctx.has_script_handler() {
            return None;
        }
        match self.game_carry {
            GameCarry::Refused => None,
            GameCarry::Off => {
                let Some(setup) = props.own_carry_setup(object) else {
                    if self.try_next_model(ctx, registry, props, (object, models)) {
                        return Some("the game has no way of carrying the prop: trying another".into());
                    }
                    self.game_carry = GameCarry::Refused;
                    return Some("the game has no way of carrying the prop".into());
                };
                let _ = props.call(ctx, REQUEST_CARRY_SETUP, &[NativeValue::Uint(setup), NativeValue::Handle(object)]);
                self.game_carry = GameCarry::Loading { setup, since_ms: now_ms, asked_ms: now_ms };
                None
            }
            GameCarry::Loading { setup, since_ms, asked_ms } => {
                let of = [NativeValue::Uint(setup), NativeValue::Handle(object)];
                if props.call(ctx, HAS_CARRY_SETUP_LOADED, &of) == Some(NativeValue::Bool(true)) {
                    props.task_carriable(ctx, object, setup, EntityHandle::ZERO);
                    self.game_carry = GameCarry::Offered { handed_ms: None, was_in_hands: false };
                    return Some(format!("the game offers the prop for carrying by setup {setup:#x}"));
                }
                if now_ms.saturating_sub(since_ms) >= SETUP_WAIT_MS {
                    self.game_carry = GameCarry::Refused;
                    return Some(format!("carry setup {setup:#x} is not loading"));
                }
                if now_ms.saturating_sub(asked_ms) >= SETUP_ASK_AGAIN_MS {
                    let _ = props.call(ctx, REQUEST_CARRY_SETUP, &of);
                    self.game_carry = GameCarry::Loading { setup, since_ms, asked_ms: now_ms };
                }
                None
            }
            GameCarry::Offered { handed_ms, was_in_hands } => {
                let in_hands = props.is_in_hands(ctx, object, ped);
                if place != Place::Held {
                    if in_hands && was_in_hands {
                        props.let_go(ctx, object);
                    }
                    self.game_carry = GameCarry::Offered { handed_ms: None, was_in_hands: false };
                    return None;
                }
                if in_hands && !was_in_hands {
                    self.game_carry = GameCarry::Offered { handed_ms, was_in_hands: true };
                    let how = if handed_ms.is_some() { "when told to" } else { "by themselves" };
                    return Some(format!("the player has the prop in their hands, {how}"));
                }
                match handed_ms {
                    _ if was_in_hands => None,
                    None => {
                        // Setup 0 keeps the carrying already set up and only adds who is to do it.
                        props.task_carriable(ctx, object, 0, ped);
                        self.game_carry = GameCarry::Offered { handed_ms: Some(now_ms), was_in_hands };
                        Some("the player is told to pick up the prop".into())
                    }
                    Some(since) if now_ms.saturating_sub(since) >= HAND_WAIT_MS => {
                        if self.try_next_model(ctx, registry, props, (object, models)) {
                            return Some("the player did not pick up the prop: trying another".into());
                        }
                        self.refuse_game_carry(ctx, props, now_ms);
                        Some("the player did not pick up the prop: holding it in place".into())
                    }
                    Some(_) => None,
                }
            }
        }
    }

    /// Objects this has no more use for, with their models, for the caller to hand back to the game.
    pub fn take_discarded(&mut self) -> Vec<(EntityHandle, u64)> {
        std::mem::take(&mut self.discarded)
    }

    /// Goes on to the next model, if there is one, because the player will not carry this object.
    fn try_next_model(
        &mut self,
        ctx: GameContext,
        registry: &NativeRegistry,
        props: LiveProps,
        (object, models): (EntityHandle, &[u64]),
    ) -> bool {
        if self.unfit_models + 1 >= models.len() {
            return false;
        }
        self.refuse_game_carry(ctx, props, 0);
        set_visible(ctx, registry, object, false);
        props.set_collision(ctx, object, false);
        self.discarded.push((object, self.model));
        *self = Self {
            unfit_models: self.unfit_models + 1,
            discarded: std::mem::take(&mut self.discarded),
            ..Self::default()
        };
        true
    }

    /// Hides an object the game sees to the carrying of, and gives it up: once out of that
    /// carrying it does not go back in properly, so the next one is made anew. The caller hands
    /// the returned object and model back to the game.
    pub fn vanish(
        &mut self,
        ctx: GameContext,
        registry: &NativeRegistry,
        props: LiveProps,
    ) -> Option<(EntityHandle, u64)> {
        let (GameCarry::Offered { .. }, &StagedVehicle::Ready(object)) = (self.game_carry, &self.object) else {
            return None;
        };
        props.let_go(ctx, object);
        self.refuse_game_carry(ctx, props, 0);
        set_visible(ctx, registry, object, false);
        // It must not turn solid under a rider.
        props.set_collision(ctx, object, false);
        let model = self.model;
        *self = Self {
            unfit_models: self.unfit_models,
            discarded: std::mem::take(&mut self.discarded),
            ..Self::default()
        };
        Some((object, model))
    }

    /// Starts loading the object's model before there is anywhere to put it.
    pub fn preload(&self, ctx: GameContext, registry: &NativeRegistry, models: &[u64]) {
        if let Some(model) = usable_model(ctx, registry, models) {
            let _ = is_loaded(ctx, registry, model);
        }
    }

    /// Moves the object to `place`, making it first if there is none. `models` are in order of
    /// preference. Returns something for the log when there is news.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        ctx: GameContext,
        registry: &NativeRegistry,
        props: LiveProps,
        models: &[u64],
        player: (EntityHandle, [f32; 3]),
        place: Place,
        now_ms: i32,
    ) -> Option<String> {
        let mut news = None;
        if let Some(object) = self.object.handle() {
            let live = is_live(ctx, registry, object, self.model);
            if self.object.settled(now_ms, live).is_some() {
                let args = [NativeValue::Handle(object), NativeValue::Bool(false), NativeValue::Bool(false)];
                let grounded = props.call(ctx, PLACE_OBJECT_ON_GROUND, &args) == Some(NativeValue::Bool(true));
                let at = props.position(ctx, registry, object).unwrap_or(self.made_at);
                news = Some(format!("prop ready: model={:#x} at {at:.1?}, on the ground: {grounded}", self.model));
            }
        }
        if self.object.is_searching() && ctx.has_script_handler() {
            if let Some(object) = self.newly_made(ctx, props) {
                if self.object.found(object, now_ms) {
                    keep(ctx, registry, object);
                }
            }
        }
        if self.object.gave_up(now_ms) || self.object == StagedVehicle::Lost {
            news = Some(format!("prop missing after try {}", self.tries));
            self.start_over(now_ms);
        }
        if self.object == StagedVehicle::NotSpawned {
            if let Some(failure) = self.make(ctx, registry, props, models, player, place, now_ms) {
                news = Some(failure);
            }
        }
        if let StagedVehicle::Ready(object) = self.object {
            let before = self.unfit_models;
            news = self.drive_game_carry(ctx, registry, props, models, (object, player.0), place, now_ms).or(news);
            if self.unfit_models == before {
                self.put(ctx, registry, props, object, player.0, place, now_ms);
            }
        }
        news
    }

    fn start_over(&mut self, now_ms: i32) {
        self.object = StagedVehicle::NotSpawned;
        self.asked_ms = None;
        self.loading_since_ms = None;
        self.in_view_since_ms = None;
        self.attached_to = None;
        self.hidden = false;
        self.game_carry = GameCarry::Off;
        self.attach_from_ms = 0;
        self.retry_at_ms = now_ms.saturating_add(RETRY_MS);
    }

    /// The object the last request made, if it is there yet.
    fn newly_made(&self, ctx: GameContext, props: LiveProps) -> Option<EntityHandle> {
        props.closest(ctx, self.model, self.made_at, FIND_RADIUS_M).filter(|&object| Some(object) != self.already_there)
    }

    /// Stops trying for good, and says why for the log.
    fn give_up(&mut self, why: &str) -> Option<String> {
        self.has_given_up = true;
        Some(format!("no prop on this job: {why}"))
    }

    #[allow(clippy::too_many_arguments)]
    fn make(
        &mut self,
        ctx: GameContext,
        registry: &NativeRegistry,
        props: LiveProps,
        models: &[u64],
        player: (EntityHandle, [f32; 3]),
        place: Place,
        now_ms: i32,
    ) -> Option<String> {
        if let Some(asked_ms) = self.asked_ms {
            serve(ctx);
            match outcome() {
                Some(true) => {
                    self.object.spawned(now_ms, self.already_there);
                    let model = [NativeValue::U64(self.model)];
                    let _ = ctx.call(registry, hashes::SET_MODEL_AS_NO_LONGER_NEEDED, &model);
                }
                Some(false) => {
                    self.start_over(now_ms);
                    return Some("the game refused to make the prop".into());
                }
                None if now_ms.saturating_sub(asked_ms) >= NO_SCRIPT_MS => {
                    withdraw();
                    self.start_over(now_ms);
                    return Some("no running script could make the prop".into());
                }
                None => {}
            }
            return None;
        }
        let at = match place {
            Place::Ground(at) => at,
            Place::Held => before(ctx, registry, player),
            Place::Hidden => return None,
        };
        let away = (at[0] - player.1[0]).hypot(at[1] - player.1[1]);
        if self.has_given_up || now_ms < self.retry_at_ms || away > CREATE_WITHIN_M {
            return None;
        }
        if self.tries >= MAX_TRIES {
            return self.give_up("too many tries");
        }
        let Some(model) = usable_model(ctx, registry, models.get(self.unfit_models..).unwrap_or_default()) else {
            return self.give_up("the game knows none of its models");
        };
        if !is_loaded(ctx, registry, model) {
            let since = *self.loading_since_ms.get_or_insert(now_ms);
            if now_ms.saturating_sub(since) < MODEL_WAIT_MS {
                return None;
            }
            self.tries += 1;
            self.start_over(now_ms);
            return Some(format!("prop model {model:#x} is not loading"));
        }
        if matches!(place, Place::Ground(_)) && away <= SEEN_WITHIN_M && !is_hidden(ctx, registry, at, model) {
            let since = *self.in_view_since_ms.get_or_insert(now_ms);
            if now_ms.saturating_sub(since) < HIDE_WAIT_MS {
                return None;
            }
        }
        self.model = model;
        self.made_at = at;
        self.already_there = props.closest(ctx, model, at, FIND_RADIUS_M);
        if !ask_for(model, at) {
            return self.give_up("too many made this session");
        }
        self.tries += 1;
        self.asked_ms = Some(now_ms);
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn put(
        &mut self,
        ctx: GameContext,
        registry: &NativeRegistry,
        props: LiveProps,
        object: EntityHandle,
        ped: EntityHandle,
        place: Place,
        now_ms: i32,
    ) {
        if place != Place::Hidden && self.game_carry != GameCarry::Refused {
            return;
        }
        if place == Place::Hidden {
            self.refuse_game_carry(ctx, props, now_ms);
        }
        let attach_to = (!matches!(place, Place::Ground(_))).then_some(ped);
        if attach_to.is_some() && now_ms < self.attach_from_ms {
            // Hidden below all the same.
        } else if attach_to != self.attached_to {
            self.attached_to = attach_to;
            match attach_to {
                Some(ped) => props.attach_in_front(ctx, object, ped),
                None => props.detach(ctx, object, true),
            }
        }
        let hide = place == Place::Hidden;
        if hide != self.hidden {
            self.hidden = hide;
            set_visible(ctx, registry, object, !hide);
        }
    }

    /// Puts the object down where it is and gives it up. The caller hands the returned object and
    /// model back to the game.
    pub fn leave(
        &mut self,
        ctx: GameContext,
        registry: &NativeRegistry,
        props: LiveProps,
        ped: EntityHandle,
    ) -> Option<(EntityHandle, u64)> {
        if self.asked_ms.is_some() && self.object == StagedVehicle::NotSpawned {
            withdraw();
        }
        // One may have been made without having been found yet.
        let object = self
            .object
            .handle()
            .or_else(|| self.asked_ms.and_then(|_| self.newly_made(ctx, props)))
            .filter(|&object| is_live(ctx, registry, object, self.model));
        if let Some(object) = object {
            if matches!(self.game_carry, GameCarry::Offered { .. }) {
                props.let_go(ctx, object);
                self.refuse_game_carry(ctx, props, 0);
            } else if self.hidden {
                // Out of sight under a rider: it must not turn solid there.
                props.detach(ctx, object, false);
            } else {
                self.game_carry = GameCarry::Refused;
                self.put(ctx, registry, props, object, ped, Place::Ground(self.made_at), 0);
            }
        }
        let model = self.model;
        *self = Self::default();
        object.map(|object| (object, model))
    }
}

/// Just above the ground before a ped's feet, clear of its body.
fn before(ctx: GameContext, registry: &NativeRegistry, (ped, pos): (EntityHandle, [f32; 3])) -> [f32; 3] {
    let heading = match ctx.call(registry, hashes::GET_ENTITY_HEADING, &[NativeValue::Handle(ped)]) {
        Ok(NativeValue::Float(radians)) => radians,
        _ => 0.0,
    };
    let (sin, cos) = heading.sin_cos();
    [pos[0] - sin * MADE_AHEAD_M, pos[1] + cos * MADE_AHEAD_M, pos[2] - 0.5]
}

pub(crate) fn set_visible(ctx: GameContext, registry: &NativeRegistry, object: EntityHandle, on: bool) {
    let _ = ctx.call(registry, hashes::SET_ENTITY_VISIBLE, &[NativeValue::Handle(object), NativeValue::Bool(on)]);
}

fn answers_yes(ctx: GameContext, registry: &NativeRegistry, question: u64, model: u64) -> bool {
    ctx.call(registry, question, &[NativeValue::U64(model)]) == Ok(NativeValue::Bool(true))
}

pub(crate) fn usable_model(ctx: GameContext, registry: &NativeRegistry, models: &[u64]) -> Option<u64> {
    models.iter().copied().find(|&model| answers_yes(ctx, registry, hashes::IS_MODEL_VALID, model))
}

/// Whether `model` is in memory, asking for it if not.
pub(crate) fn is_loaded(ctx: GameContext, registry: &NativeRegistry, model: u64) -> bool {
    let loaded = answers_yes(ctx, registry, hashes::HAS_MODEL_LOADED, model);
    if !loaded {
        let _ = ctx.call(registry, hashes::REQUEST_MODEL, &[NativeValue::U64(model)]);
    }
    loaded
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;
    use crate::native::{Gta6NativeCallCtx, NativeHandlerFn};

    unsafe extern "C" fn yes(call: *mut Gta6NativeCallCtx) {
        // SAFETY: the registry passes a valid result buffer.
        unsafe { *(*call).result = 1 };
    }

    unsafe extern "C" fn nothing(_: *mut Gta6NativeCallCtx) {}

    static OFFERED: AtomicUsize = AtomicUsize::new(0);
    static HANDED: AtomicUsize = AtomicUsize::new(0);
    static UNTASKED: AtomicUsize = AtomicUsize::new(0);
    static ATTACHED: AtomicUsize = AtomicUsize::new(0);
    static LET_GO: AtomicUsize = AtomicUsize::new(0);
    static IN_HANDS: AtomicBool = AtomicBool::new(false);

    unsafe extern "C" fn count_task(call: *mut Gta6NativeCallCtx) {
        // SAFETY: the registry passes as many arguments as the spec says.
        let args = unsafe { std::slice::from_raw_parts((*call).args, 7) };
        match args {
            [5, 5, 99, 0, 0, 0, 0] => OFFERED.fetch_add(1, Ordering::Relaxed),
            [5, 5, 0, 1, 1, 0, 0] => HANDED.fetch_add(1, Ordering::Relaxed),
            _ => panic!("neither offered to all nor handed to the player: {args:?}"),
        };
    }

    unsafe extern "C" fn count_untask(_: *mut Gta6NativeCallCtx) {
        UNTASKED.fetch_add(1, Ordering::Relaxed);
    }

    unsafe extern "C" fn count_let_go(_: *mut Gta6NativeCallCtx) {
        LET_GO.fetch_add(1, Ordering::Relaxed);
    }

    unsafe extern "C" fn count_attach(_: *mut Gta6NativeCallCtx) {
        ATTACHED.fetch_add(1, Ordering::Relaxed);
    }

    unsafe extern "C" fn player_if_in_hands(call: *mut Gta6NativeCallCtx) {
        // SAFETY: the registry passes a result buffer big enough for a handle.
        unsafe { std::slice::from_raw_parts_mut((*call).result, 2).fill(IN_HANDS.load(Ordering::Relaxed).into()) };
    }

    #[test]
    fn the_game_carries_it_and_only_if_it_will_not_is_it_held_in_place() {
        let counts = || [&OFFERED, &HANDED, &LET_GO, &UNTASKED, &ATTACHED].map(|n| n.load(Ordering::Relaxed));
        let mut registry = NativeRegistry::empty();
        for &spec in DEALERSHIP_SLICE_NATIVES {
            // The model of the object below is 1, which is what `yes` answers.
            registry.register_handler(spec, if spec.hash == hashes::GET_ENTITY_MODEL { yes } else { nothing });
        }
        let mut natives = NativeRegistry::empty();
        for &spec in SPECS.iter().chain(CARRY_SPECS) {
            let handler: NativeHandlerFn = match spec.hash {
                TASK_CARRIABLE => count_task,
                MAKE_OBJECT_NOT_CARRIABLE => count_untask,
                DETACH_CARRIABLE_ENTITY => count_let_go,
                ATTACH_ENTITY_TO_ENTITY => count_attach,
                GET_ENTITY_ATTACHED_TO => player_if_in_hands,
                HAS_CARRY_SETUP_LOADED => yes,
                _ => nothing,
            };
            natives.register_handler(spec, handler);
        }
        let creator = Creator { natives, pin_task: 0, image: 0..0, carry_setups: None, attachments: None, peds: None };
        let props = LiveProps(Box::leak(Box::new(creator)));
        let ctx = GameContext::with_hub(0x1000, std::ptr::null(), 1);
        let player = (EntityHandle([1, 1]), [0.0; 3]);
        let ready = || CarriedProp {
            model: 1,
            object: StagedVehicle::Ready(EntityHandle([5, 5])),
            game_carry: GameCarry::Loading { setup: 99, since_ms: 0, asked_ms: 0 },
            ..Default::default()
        };
        let go = |prop: &mut CarriedProp, place, now_ms| {
            let _ = prop.update(ctx, &registry, props, &[1], player, place, now_ms);
        };
        let ground = Place::Ground([0.0; 3]);

        let mut prop = ready();
        assert_eq!(prop.holding(ctx, props, player.0), Some(false), "still being set up");
        go(&mut prop, ground, 0);
        go(&mut prop, ground, 10);
        assert_eq!(counts(), [1, 0, 0, 0, 0], "offered once");
        assert_eq!(prop.holding(ctx, props, player.0), Some(false));

        // Nobody used the prompt: handed over, once.
        go(&mut prop, Place::Held, 100);
        go(&mut prop, Place::Held, 200);
        assert_eq!(counts(), [1, 1, 0, 0, 0]);
        IN_HANDS.store(true, Ordering::Relaxed);
        go(&mut prop, Place::Held, 300);
        assert_eq!(prop.holding(ctx, props, player.0), Some(true));
        // Put down in the game's own way: not forced back into the hands.
        IN_HANDS.store(false, Ordering::Relaxed);
        go(&mut prop, Place::Held, 60_000);
        assert_eq!(counts(), [1, 1, 0, 0, 0]);

        // Knocked out of the hands, it stays on offer.
        IN_HANDS.store(true, Ordering::Relaxed);
        go(&mut prop, Place::Held, 60_100);
        go(&mut prop, ground, 60_200);
        go(&mut prop, ground, 60_300);
        assert_eq!(counts(), [1, 1, 1, 0, 0]);

        // Out of sight for the ride, it is given up, so that a new one can be taken out.
        let given_up = prop.vanish(ctx, &registry, props);
        assert_eq!(given_up, Some((EntityHandle([5, 5]), 1)));
        assert_eq!(prop.holding(ctx, props, player.0), Some(false), "the next one is yet to be made");
        assert_eq!(counts(), [1, 1, 2, 1, 0]);

        // The game never takes it: held in place instead, after it has been given time to let go.
        IN_HANDS.store(false, Ordering::Relaxed);
        let mut prop = ready();
        go(&mut prop, Place::Held, 0);
        go(&mut prop, Place::Held, 10);
        assert_eq!(counts(), [2, 2, 2, 1, 0]);
        go(&mut prop, Place::Held, 10 + HAND_WAIT_MS);
        assert_eq!(prop.holding(ctx, props, player.0), None);
        assert_eq!(counts(), [2, 2, 2, 2, 0], "the game may still be letting go");
        go(&mut prop, Place::Held, 10 + HAND_WAIT_MS + LET_GO_MS);
        assert_eq!(counts(), [2, 2, 2, 2, 1]);
        go(&mut prop, Place::Hidden, 20_000);
        assert_eq!(prop.vanish(ctx, &registry, props), None, "stays with the player as before");

        // With another model to try, that comes first, and the first object is handed back.
        let mut prop = ready();
        let try_two = |prop: &mut CarriedProp, now_ms| {
            let _ = prop.update(ctx, &registry, props, &[1, 2], player, Place::Held, now_ms);
        };
        try_two(&mut prop, 0);
        try_two(&mut prop, 10);
        try_two(&mut prop, 10 + HAND_WAIT_MS);
        assert_eq!(prop.take_discarded(), [(EntityHandle([5, 5]), 1)]);
        assert_eq!((prop.unfit_models, prop.holding(ctx, props, player.0)), (1, Some(false)));
        assert_eq!(counts(), [3, 3, 2, 3, 1], "not held in place");
    }

    #[test]
    fn a_pedestrian_is_asked_for_in_as_many_words_as_the_call_reads() {
        let args = create_ped_args(7, [1.0, 2.0, 3.0], 0.5, 42);
        let slots: usize = args.iter().map(|arg| if matches!(arg, NativeValue::Vec3(_)) { 2 } else { 1 }).sum();
        let spec = DEALERSHIP_SLICE_NATIVES.iter().find(|s| s.hash == hashes::CREATE_PED_OUTFIT_VARIANT).unwrap();
        assert_eq!(slots, spec.arg_slots);
        assert_eq!(args.last(), Some(&NativeValue::Uint(42)), "the type token");
        assert_ne!(PED_TASK_TYPE, OBJECT_TASK_TYPE);
    }

    /// Answers with the handle `[5, 5]`.
    unsafe extern "C" fn five(call: *mut Gta6NativeCallCtx) {
        // SAFETY: the registry passes a result buffer big enough for a handle.
        unsafe { std::slice::from_raw_parts_mut((*call).result, 2).fill(5) };
    }

    #[test]
    fn what_a_ped_holds_is_described_with_everything_needed_to_copy_it() {
        let mut registry = NativeRegistry::empty();
        DEALERSHIP_SLICE_NATIVES.iter().for_each(|&spec| registry.register_handler(spec, yes));
        let mut natives = NativeRegistry::empty();
        for &spec in SPECS {
            natives.register_handler(spec, if spec.hash == GET_FIRST_ENTITY_PED_IS_CARRYING { five } else { yes });
        }
        let creator = Creator { natives, pin_task: 0, image: 0..0, carry_setups: None, attachments: None, peds: None };
        let props = LiveProps(Box::leak(Box::new(creator)));
        let ctx = GameContext::with_hub(0x1000, std::ptr::null(), 1);
        let ped = EntityHandle([1, 1]);

        let line = "model=0x0000000000000001 carry_type=1 state=1 setup=none";
        assert_eq!(props.describe_carried(ctx, &registry, ped).as_deref(), Some(line));
        assert_eq!(props.describe_held(ctx, &registry, ped), [format!("carried {line}")]);
    }

    #[test]
    fn a_carried_object_is_told_apart_from_one_that_is_only_attached() {
        let [phone, bag] = [EntityHandle([5, 5]), EntityHandle([6, 6])];
        assert_eq!(held(Some(phone), vec![bag, phone]), [("carried", phone), ("attached", bag)]);
        assert_eq!(held(Some(phone), Vec::new()), [("carried", phone)]);
        assert_eq!(held(None, vec![bag]), [("attached", bag)]);
        assert!(held(None, Vec::new()).is_empty());
    }

    #[test]
    fn a_prop_no_script_can_make_is_given_up_on_and_leaves_no_request() {
        let mut registry = NativeRegistry::empty();
        for &spec in DEALERSHIP_SLICE_NATIVES {
            let handler: NativeHandlerFn = match spec.hash {
                hashes::IS_MODEL_VALID | hashes::HAS_MODEL_LOADED => yes,
                _ => nothing,
            };
            registry.register_handler(spec, handler);
        }
        let mut natives = NativeRegistry::empty();
        SPECS.iter().for_each(|&spec| natives.register_handler(spec, nothing));
        let props = LiveProps(Box::leak(Box::new(Creator { natives, pin_task: 0, image: 0..0, carry_setups: None, attachments: None, peds: None })));
        let ctx = GameContext::with_hub(0x1000, std::ptr::null(), 1);
        let player = (EntityHandle([1, 1]), [0.0; 3]);

        let mut prop = CarriedProp::default();
        let mut news = Vec::new();
        for now_ms in (0..200_000).step_by(100) {
            let place = Place::Ground([80.0, 0.0, 0.0]);
            news.extend(prop.update(ctx, &registry, props, &[7], player, place, now_ms));
        }
        let failed = news.iter().filter(|n| n.contains("no running script")).count();
        assert_eq!(failed, usize::from(MAX_TRIES), "{news:?}");
        assert_eq!(news.len(), failed + 1, "{news:?}");
        assert!(news.last().unwrap().contains("too many tries"));

        // Ending the job while a request waits takes the request back.
        let mut prop = CarriedProp::default();
        let _ = prop.update(ctx, &registry, props, &[7], player, Place::Held, 0);
        assert!(WAITING.load(Ordering::Acquire));
        assert_eq!(prop.leave(ctx, &registry, props, player.0), None);
        assert!(!WAITING.load(Ordering::Acquire));
        assert_eq!(with_desk(|desk| desk.request), Some(None));
    }
}
