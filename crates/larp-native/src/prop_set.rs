//! Sets of props on a vehicle, such as the load of a trailer.
//!
//! Names from OpenRage (MIT). What the calls do was read from the game's 1.0.2.1 code: a vehicle has
//! one set given to it by scripts, and another one takes its place.

use crate::image::GameImage;
use crate::native::{EntityHandle, NativeRegistry, NativeSpec, NativeValue, ReturnKind};
use crate::tick::GameContext;

const ADD_PROP_SET_FOR_VEHICLE: u64 = 0x65D1_A915_27F0_506E;
const REQUEST_PROP_SET: u64 = 0xA70C_5354_18D0_A6E6;
const HAS_PROP_SET_LOADED: u64 = 0xB295_8269_2F6F_5410;
const GET_VEHICLE_PROP_SET: u64 = 0x9FD7_FC1A_31D5_3290;
/// How many sets a vehicle can show, counting its own.
const SLOTS: i32 = 8;

const SPECS: &[NativeSpec] = &[
    NativeSpec {
        hash: ADD_PROP_SET_FOR_VEHICLE,
        name: "PROPSET::_ADD_PROP_SET_FOR_VEHICLE",
        rva: 0x044F_C020,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x35, 0x48],
        arg_slots: 3, // vehicle (2) + set
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: REQUEST_PROP_SET,
        name: "PROPSET::_REQUEST_PROP_SET_2",
        rva: 0x0450_59B0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x31, 0x48],
        arg_slots: 1, // set
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: HAS_PROP_SET_LOADED,
        name: "PROPSET::_HAS_PROP_SET_LOADED_2",
        rva: 0x0450_2790,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x31, 0x48],
        arg_slots: 1, // set
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: GET_VEHICLE_PROP_SET,
        name: "PROPSET::_GET_VEHICLE_PROP_SET",
        rva: 0x0450_23C0,
        expected_prologue: &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x4B],
        arg_slots: 3, // vehicle (2) + i32 slot
        return_kind: ReturnKind::Handle,
    },
];

/// The 32-bit hash the game knows a name by, whatever its case.
pub fn name_hash(name: &str) -> u32 {
    let mixed = name.bytes().fold(0u32, |hash, byte| {
        let hash = hash.wrapping_add(u32::from(byte.to_ascii_lowercase()));
        let hash = hash.wrapping_add(hash << 10);
        hash ^ (hash >> 6)
    });
    let mixed = mixed.wrapping_add(mixed << 3);
    let mixed = mixed ^ (mixed >> 11);
    mixed.wrapping_add(mixed << 15)
}

/// Bound by itself, so that nothing else depends on it.
pub struct LivePropSets(NativeRegistry);

impl LivePropSets {
    pub fn bind(image: &GameImage) -> Option<Self> {
        NativeRegistry::bind_from_image(image, SPECS).ok().map(Self)
    }

    /// Has the game fetch `set`. `false` means that it knows none by that name.
    pub fn request(&self, ctx: GameContext, set: u32) -> bool {
        self.says_yes(ctx, REQUEST_PROP_SET, set)
    }

    pub fn is_loaded(&self, ctx: GameContext, set: u32) -> bool {
        self.says_yes(ctx, HAS_PROP_SET_LOADED, set)
    }

    fn says_yes(&self, ctx: GameContext, native: u64, set: u32) -> bool {
        ctx.call(&self.0, native, &[NativeValue::Hash(set)]) == Ok(NativeValue::Bool(true))
    }

    /// Puts a loaded `set` on a live vehicle. The game places its props in its own time.
    pub fn put_on(&self, ctx: GameContext, vehicle: EntityHandle, set: u32) {
        let _ = ctx.call(&self.0, ADD_PROP_SET_FOR_VEHICLE, &[NativeValue::Handle(vehicle), NativeValue::Hash(set)]);
    }

    /// How many sets a live vehicle shows.
    pub fn count_on(&self, ctx: GameContext, vehicle: EntityHandle) -> usize {
        let is_used = |slot: &i32| {
            let args = [NativeValue::Handle(vehicle), NativeValue::Int(*slot)];
            matches!(ctx.call(&self.0, GET_VEHICLE_PROP_SET, &args), Ok(NativeValue::Handle(set)) if set.is_valid())
        };
        (0..SLOTS).filter(is_used).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_hashed_as_the_game_does() {
        // Known from the game's own scripts.
        assert_eq!(name_hash("Mammatus_mis_bank_heist_weapons_explosives_preset2"), 0x3B7F_2B61);
    }
}
