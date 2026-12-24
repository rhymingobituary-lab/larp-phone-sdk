//! Hitching a trailer to a truck.
//!
//! Names from OpenRage (MIT). What the calls take was read from the game's 1.0.2.1 code: the last
//! argument of the hitching one is the angle to hitch at, in radians, and not a radius.

use crate::image::GameImage;
use crate::native::{EntityHandle, NativeRegistry, NativeSpec, NativeValue, ReturnKind};
use crate::tick::GameContext;

const ATTACH_VEHICLE_TO_TRAILER: u64 = 0x7423_906E_9A96_3923;
const DETACH_VEHICLE_FROM_TRAILER: u64 = 0xC2AA_01AE_8644_5C34;
const IS_VEHICLE_ATTACHED_TO_TRAILER: u64 = 0xC427_798F_0A4D_D78D;
const SET_TRAILER_LEGS_RAISED: u64 = 0x2CA2_B25A_A4F2_F072;

const SPECS: &[NativeSpec] = &[
    NativeSpec {
        hash: ATTACH_VEHICLE_TO_TRAILER,
        name: "VEHICLE::ATTACH_VEHICLE_TO_TRAILER",
        rva: 0x04A7_F030,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x48, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x45, 0x48],
        arg_slots: 5, // truck (2) + trailer (2) + f32 angle
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: DETACH_VEHICLE_FROM_TRAILER,
        name: "VEHICLE::DETACH_VEHICLE_FROM_TRAILER",
        rva: 0x04A8_0810,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x32, 0x48],
        arg_slots: 2, // truck
        return_kind: ReturnKind::Void,
    },
    NativeSpec {
        hash: IS_VEHICLE_ATTACHED_TO_TRAILER,
        name: "VEHICLE::IS_VEHICLE_ATTACHED_TO_TRAILER",
        rva: 0x04A8_9DA0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x3C, 0x48],
        arg_slots: 2, // truck
        return_kind: ReturnKind::Bool,
    },
    NativeSpec {
        hash: SET_TRAILER_LEGS_RAISED,
        name: "VEHICLE::SET_TRAILER_LEGS_RAISED",
        rva: 0x04A9_15B0,
        expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x32, 0x48],
        arg_slots: 2, // trailer
        return_kind: ReturnKind::Void,
    },
];

/// Bound by itself, so that nothing else depends on it.
pub struct LiveTrailers(NativeRegistry);

impl LiveTrailers {
    pub fn bind(image: &GameImage) -> Option<Self> {
        NativeRegistry::bind_from_image(image, SPECS).ok().map(Self)
    }

    /// Hitches `trailer` straight behind `truck`, moving it there. The game's own scripts raise its
    /// legs first. Both have to be live vehicles.
    pub fn hitch(&self, ctx: GameContext, truck: EntityHandle, trailer: EntityHandle) {
        const STRAIGHT: f32 = 0.0;
        let _ = ctx.call(&self.0, SET_TRAILER_LEGS_RAISED, &[NativeValue::Handle(trailer)]);
        let args = [NativeValue::Handle(truck), NativeValue::Handle(trailer), NativeValue::Float(STRAIGHT)];
        let _ = ctx.call(&self.0, ATTACH_VEHICLE_TO_TRAILER, &args);
    }

    pub fn unhitch(&self, ctx: GameContext, truck: EntityHandle) {
        let _ = ctx.call(&self.0, DETACH_VEHICLE_FROM_TRAILER, &[NativeValue::Handle(truck)]);
    }

    /// Whether `truck` pulls a trailer, or `None` if the game could not be asked.
    pub fn is_hitched(&self, ctx: GameContext, truck: EntityHandle) -> Option<bool> {
        match ctx.call(&self.0, IS_VEHICLE_ATTACHED_TO_TRAILER, &[NativeValue::Handle(truck)]) {
            Ok(NativeValue::Bool(is_hitched)) => Some(is_hitched),
            _ => None,
        }
    }
}
