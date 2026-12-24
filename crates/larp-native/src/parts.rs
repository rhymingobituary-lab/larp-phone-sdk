//! The parts fitted to a vehicle, as the game lists them.

use crate::image::GameImage;
use crate::native::{EntityHandle, NativeRegistry, NativeSpec, NativeValue, ReturnKind};
use crate::peds::elements_in;
use crate::tick::GameContext;

const GET_MOD_ITEMS_ON_VEHICLE: u64 = 0xA94B_764B_C661_FD57;
const PART_LEN: usize = 4;

/// Name and purpose from OpenRage (MIT); the list holds one 4-byte id for each part.
const SPECS: &[NativeSpec] = &[NativeSpec {
    hash: GET_MOD_ITEMS_ON_VEHICLE,
    name: "VEHICLE::_GET_MOD_ITEMS_ON_VEHICLE",
    rva: 0x04A8_44F0,
    expected_prologue: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x36, 0x48],
    arg_slots: 3, // vehicle (2) + u64 pointer that receives a script array
    return_kind: ReturnKind::Void,
}];

/// Reads the parts of vehicles. Bound by itself, so that nothing else depends on it.
pub struct LiveParts(NativeRegistry);

impl LiveParts {
    pub fn bind(image: &GameImage) -> Option<Self> {
        NativeRegistry::bind_from_image(image, SPECS).ok().map(Self)
    }

    /// The parts on `vehicle`, or `None` if they could not be read.
    pub fn on(&self, ctx: GameContext, vehicle: EntityHandle) -> Option<Vec<u32>> {
        let mut array: usize = 0;
        let args = [NativeValue::Handle(vehicle), NativeValue::U64(&raw mut array as u64)];
        ctx.call(&self.0, GET_MOD_ITEMS_ON_VEHICLE, &args).ok()?;
        // SAFETY: the native wrote `array` through the pointer above.
        let array = unsafe { std::ptr::read_volatile(&raw const array) };
        Some(parse_parts(&elements_in(array, PART_LEN)?))
    }
}

fn parse_parts(raw: &[u8]) -> Vec<u32> {
    raw.as_chunks::<PART_LEN>().0.iter().map(|b| u32::from_le_bytes(*b)).collect()
}

/// What is different about a vehicle's parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartsChange {
    pub fitted: Vec<u32>,
    pub taken_off: Vec<u32>,
}

impl PartsChange {
    pub fn between(before: &[u32], after: &[u32]) -> Self {
        let missing_from = |list: &[u32], of: &[u32]| of.iter().copied().filter(|part| !list.contains(part)).collect();
        Self { fitted: missing_from(before, after), taken_off: missing_from(after, before) }
    }

    pub fn is_none(&self) -> bool {
        self.fitted.is_empty() && self.taken_off.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_fitted_and_taken_off_is_told_apart() {
        let change = PartsChange::between(&[1, 2, 3], &[3, 1, 4]);
        assert_eq!(change, PartsChange { fitted: vec![4], taken_off: vec![2] });
        assert!(!change.is_none());
        assert!(PartsChange::between(&[1, 2], &[2, 1]).is_none(), "the order does not matter");
    }

    #[test]
    fn part_ids_are_read_from_the_bytes_of_a_list() {
        assert_eq!(parse_parts(&[0x5E, 0x62, 0x18, 0xD4, 1, 0, 0, 0]), [0xD418_625E, 1]);
        assert!(parse_parts(&[]).is_empty());
    }
}
