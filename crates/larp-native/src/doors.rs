//! The doors around a place, and which of them are locked.

use crate::image::GameImage;
use crate::native::{hashes, EntityHandle, NativeRegistry, NativeSpec, NativeValue, ReturnKind};
use crate::tick::GameContext;

const CREATE_ITEMSET: u64 = 0xCCDF_F9A5_5E50_E9F7;
const DESTROY_ITEMSET: u64 = 0xEFAB_646D_8ED4_3960;
const GET_ENTITIES_NEAR_POINT: u64 = 0xF9AC_E1E1_A64A_83B4;
const GET_INDEXED_ITEM_IN_ITEMSET: u64 = 0xF054_89ED_D8A5_D1D3;
const GET_OBJECT_FROM_INDEXED_ITEM: u64 = 0xAFE3_1A23_E7FE_CC6D;
const IS_PROP_A_DOOR: u64 = 0xB462_B7D1_CCF5_FD3E;
const GET_DOOR_FROM_ENTITY: u64 = 0x00D3_1BCE_4663_9701;
const IS_LOCKED_DOOR: u64 = 0x3ADE_A79D_DF95_AD81;

/// Addresses, first bytes and arguments as in the game's own code (1.0.2.1).
const SPECS: &[NativeSpec] = &[
    NativeSpec {
        hash: CREATE_ITEMSET,
        name: "ITEMSETS::CREATE_ITEMSET",
        rva: 0x03E8_3890,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x34, 0x48],
        arg_slots: 1, // bool
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: DESTROY_ITEMSET,
        name: "ITEMSETS::DESTROY_ITEMSET",
        rva: 0x03E8_3B00,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x27, 0x48],
        arg_slots: 1, // set
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: GET_ENTITIES_NEAR_POINT,
        name: "ENTITY::_GET_ENTITIES_NEAR_POINT",
        rva: 0x03C0_96B0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x4A, 0x48],
        arg_slots: 5, // Vec3 (2), f32 radius, set, i32 kind; answers how many
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: GET_INDEXED_ITEM_IN_ITEMSET,
        name: "ITEMSETS::GET_INDEXED_ITEM_IN_ITEMSET",
        rva: 0x03E8_5C20,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x33, 0x48],
        arg_slots: 2, // index, set; answers 0 past the end
        return_kind: ReturnKind::Int,
    },
    NativeSpec {
        hash: GET_OBJECT_FROM_INDEXED_ITEM,
        name: "MISC::_GET_OBJECT_FROM_INDEXED_ITEM",
        rva: 0x03E8_6AD0,
        expected_prologue: &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x3C],
        arg_slots: 1, // item
        return_kind: ReturnKind::Handle,
    },
    NativeSpec {
        hash: IS_PROP_A_DOOR,
        name: "OBJECT::_IS_PROP_A_DOOR",
        rva: 0x03CD_4860,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x3C, 0x48],
        arg_slots: 2, // entity of any kind
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: GET_DOOR_FROM_ENTITY,
        name: "OBJECT::_GET_DOOR_FROM_ENTITY",
        rva: 0x03CD_1AA0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x39, 0x48],
        arg_slots: 2, // entity, only ever a door
        return_kind: ReturnKind::U64,
    },
    NativeSpec {
        hash: IS_LOCKED_DOOR,
        name: "OBJECT::_IS_LOCKED_DOOR",
        rva: 0x03CD_44A0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x32, 0x48],
        arg_slots: 1, // door; false for one the game does not know
        return_kind: ReturnKind::Bool,
    },
];

/// Of the kinds the game lists: 1 for people, 2 for vehicles.
const OBJECTS: i32 = 3;
/// A list never gets longer.
const LIST_FULL: i32 = 256;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Door {
    pub pos: [f32; 3],
    pub is_locked: bool,
}

pub struct Doors(NativeRegistry);

impl Doors {
    pub fn bind(image: &GameImage) -> Option<Self> {
        NativeRegistry::bind_from_image(image, SPECS).ok().map(Self)
    }

    /// Every door within `radius` of `place`, or None if one may be missing: the game cannot be
    /// asked about all of them, or there is more around than it lists.
    pub fn near(
        &self,
        ctx: GameContext,
        registry: &NativeRegistry,
        place: [f32; 3],
        radius: f32,
    ) -> Option<Vec<Door>> {
        match self.listed(ctx, registry, place, radius)? {
            Listed::All(doors) => Some(doors),
            Listed::TooMany => {
                let mut all: Vec<Door> = Vec::new();
                for (part, part_radius) in parts_of(place, radius) {
                    let Listed::All(doors) = self.listed(ctx, registry, part, part_radius)? else {
                        return None;
                    };
                    for door in doors {
                        if !all.contains(&door) {
                            all.push(door);
                        }
                    }
                }
                Some(all)
            }
        }
    }

    fn listed(&self, ctx: GameContext, registry: &NativeRegistry, place: [f32; 3], radius: f32) -> Option<Listed> {
        // The game does not check for this itself before making a list.
        if !ctx.has_script_handler() {
            return None;
        }
        let list = match ctx.call(&self.0, CREATE_ITEMSET, &[NativeValue::Bool(true)]) {
            Ok(NativeValue::Int(list)) if list != 0 => list,
            _ => return None,
        };
        let doors = self.doors_in(ctx, registry, list, place, radius);
        let _ = ctx.call(&self.0, DESTROY_ITEMSET, &[NativeValue::Int(list)]);
        doors
    }

    fn doors_in(
        &self,
        ctx: GameContext,
        registry: &NativeRegistry,
        list: i32,
        place: [f32; 3],
        radius: f32,
    ) -> Option<Listed> {
        let around =
            [NativeValue::Vec3(place), NativeValue::Float(radius), NativeValue::Int(list), NativeValue::Int(OBJECTS)];
        let count = match ctx.call(&self.0, GET_ENTITIES_NEAR_POINT, &around) {
            Ok(NativeValue::Int(count)) if count >= LIST_FULL => return Some(Listed::TooMany),
            Ok(NativeValue::Int(count)) if count >= 0 => count,
            _ => return None,
        };
        let mut doors = Vec::new();
        for index in 0..count {
            if let Some(object) = self.door_object(ctx, list, index) {
                doors.push(self.door(ctx, registry, object)?);
            }
        }
        Some(Listed::All(doors))
    }

    /// The object at `index` of `list`, if it is a door.
    fn door_object(&self, ctx: GameContext, list: i32, index: i32) -> Option<EntityHandle> {
        let args = [NativeValue::Int(index), NativeValue::Int(list)];
        let Ok(NativeValue::Int(item)) = ctx.call(&self.0, GET_INDEXED_ITEM_IN_ITEMSET, &args) else {
            return None;
        };
        if item == 0 {
            return None;
        }
        match ctx.call(&self.0, GET_OBJECT_FROM_INDEXED_ITEM, &[NativeValue::Int(item)]) {
            Ok(NativeValue::Handle(object)) if object.is_valid() => {
                let is_door = ctx.call(&self.0, IS_PROP_A_DOOR, &[NativeValue::Handle(object)]);
                (is_door == Ok(NativeValue::Bool(true))).then_some(object)
            }
            _ => None,
        }
    }

    /// Where the door `object` is and whether it is locked, if the game can tell.
    fn door(&self, ctx: GameContext, registry: &NativeRegistry, object: EntityHandle) -> Option<Door> {
        let object = NativeValue::Handle(object);
        let is_locked = match ctx.call(&self.0, GET_DOOR_FROM_ENTITY, &[object]) {
            Ok(NativeValue::U64(door)) if door != 0 => ctx.call(&self.0, IS_LOCKED_DOOR, &[NativeValue::U64(door)]),
            _ => return None,
        };
        match (is_locked, ctx.call(registry, hashes::GET_ENTITY_COORDS, &[object, NativeValue::Bool(true)])) {
            (Ok(NativeValue::Bool(is_locked)), Ok(NativeValue::Vec3(pos))) if pos.iter().all(|v| v.is_finite()) => {
                Some(Door { pos, is_locked })
            }
            _ => None,
        }
    }
}

enum Listed {
    All(Vec<Door>),
    TooMany,
}

/// Four smaller spheres that together cover the ground within `radius` of `place`.
fn parts_of(place: [f32; 3], radius: f32) -> [([f32; 3], f32); 4] {
    let half = radius / 2.0;
    [(-half, -half), (-half, half), (half, -half), (half, half)]
        .map(|(dx, dy)| ([place[0] + dx, place[1] + dy, place[2]], radius * 0.75))
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;
    use crate::native::{Gta6NativeCallCtx, DEALERSHIP_SLICE_NATIVES};
    use std::sync::atomic::{AtomicI32, Ordering};

    static LISTS: AtomicI32 = AtomicI32::new(0);
    /// How many objects there are, within 20 m and within less than that.
    static COUNT: AtomicI32 = AtomicI32::new(0);
    static COUNT_NEARER: AtomicI32 = AtomicI32::new(0);
    static UNKNOWN_DOOR: AtomicI32 = AtomicI32::new(0);

    unsafe fn arg(ctx: *mut Gta6NativeCallCtx, slot: usize) -> u64 {
        unsafe { *(*ctx).args.add(slot) }
    }
    unsafe fn answer(ctx: *mut Gta6NativeCallCtx, value: u64) {
        unsafe { *(*ctx).result = value }
    }
    unsafe extern "C" fn create(ctx: *mut Gta6NativeCallCtx) {
        LISTS.fetch_add(1, Ordering::Relaxed);
        unsafe { answer(ctx, 7) }
    }
    unsafe extern "C" fn destroy(ctx: *mut Gta6NativeCallCtx) {
        assert_eq!(unsafe { arg(ctx, 0) } as i32, 7);
        LISTS.fetch_sub(1, Ordering::Relaxed);
    }
    unsafe extern "C" fn list(ctx: *mut Gta6NativeCallCtx) {
        assert_eq!(unsafe { (arg(ctx, 3) as i32, arg(ctx, 4) as i32) }, (7, 3));
        let count = if f32::from_bits(unsafe { arg(ctx, 2) } as u32) < 20.0 { &COUNT_NEARER } else { &COUNT };
        unsafe { answer(ctx, count.load(Ordering::Relaxed) as u64) }
    }
    unsafe extern "C" fn item(ctx: *mut Gta6NativeCallCtx) {
        assert_eq!(unsafe { arg(ctx, 1) } as i32, 7);
        unsafe { answer(ctx, arg(ctx, 0) + 100) }
    }
    unsafe extern "C" fn object(ctx: *mut Gta6NativeCallCtx) {
        unsafe {
            *(*ctx).result = arg(ctx, 0);
            *(*ctx).result.add(1) = 1;
        }
    }
    /// The first of the objects is a chair.
    unsafe extern "C" fn is_door(ctx: *mut Gta6NativeCallCtx) {
        unsafe { answer(ctx, u64::from(arg(ctx, 0) != 100)) }
    }
    unsafe extern "C" fn door(ctx: *mut Gta6NativeCallCtx) {
        assert_ne!(unsafe { arg(ctx, 0) }, 100, "only doors are asked about");
        let is_unknown = unsafe { arg(ctx, 0) } == UNKNOWN_DOOR.load(Ordering::Relaxed) as u64;
        unsafe { answer(ctx, if is_unknown { 0 } else { arg(ctx, 0) + 0xF_0000_0000 }) }
    }
    unsafe extern "C" fn is_locked(ctx: *mut Gta6NativeCallCtx) {
        unsafe { answer(ctx, u64::from(arg(ctx, 0) == 0xF_0000_0000 + 102)) }
    }
    unsafe extern "C" fn nothing(_: *mut Gta6NativeCallCtx) {}

    #[test]
    fn nothing_is_missed_between_the_parts() {
        let (place, radius) = ([10.0, 20.0, 5.0], 25.0_f32);
        for (step, up) in (0..360).flat_map(|step| [-3.0_f32, 0.0, 3.0].map(|up| (step, up))) {
            let (sin, cos) = (step as f32).to_radians().sin_cos();
            for out in [0.0, 0.5, 0.99] {
                let at = [place[0] + cos * radius * out, place[1] + sin * radius * out];
                let is_in = |(part, reach): &([f32; 3], f32)| {
                    (part[0] - at[0]).hypot(part[1] - at[1]).hypot(up) <= *reach
                };
                assert!(parts_of(place, radius).iter().any(is_in), "{step} {out} {up}");
            }
        }
    }

    #[test]
    fn doors_are_told_from_other_objects_and_the_list_is_always_given_back() {
        let mut natives = NativeRegistry::empty();
        for &spec in SPECS {
            natives.register_handler(spec, match spec.hash {
                CREATE_ITEMSET => create,
                DESTROY_ITEMSET => destroy,
                GET_ENTITIES_NEAR_POINT => list,
                GET_INDEXED_ITEM_IN_ITEMSET => item,
                GET_OBJECT_FROM_INDEXED_ITEM => object,
                IS_PROP_A_DOOR => is_door,
                GET_DOOR_FROM_ENTITY => door,
                _ => is_locked,
            });
        }
        let mut registry = NativeRegistry::empty();
        for &spec in DEALERSHIP_SLICE_NATIVES {
            registry.register_handler(spec, nothing);
        }
        let doors = Doors(natives);
        let near = |thread: usize| {
            let ctx = GameContext::with_hub(thread, std::ptr::null(), 1);
            doors.near(ctx, &registry, [0.0; 3], 20.0).map(|all| all.iter().map(|door| door.is_locked).collect::<Vec<_>>())
        };
        COUNT.store(3, Ordering::Relaxed);
        assert_eq!(near(0x1000), Some(vec![false, true]));
        assert_eq!(near(0), None, "nobody to make a list for");
        UNKNOWN_DOOR.store(101, Ordering::Relaxed);
        assert_eq!(near(0x1000), None, "it may be the one that is open");
        UNKNOWN_DOOR.store(0, Ordering::Relaxed);
        COUNT.store(LIST_FULL, Ordering::Relaxed);
        COUNT_NEARER.store(3, Ordering::Relaxed);
        assert_eq!(near(0x1000), Some(vec![false, true]), "looked for bit by bit, each told once");
        COUNT_NEARER.store(LIST_FULL, Ordering::Relaxed);
        assert_eq!(near(0x1000), None, "a door may be missing");
        assert_eq!(LISTS.load(Ordering::Relaxed), 0);
    }
}
