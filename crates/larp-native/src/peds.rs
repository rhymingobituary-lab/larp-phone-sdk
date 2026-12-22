//! Finding the pedestrians around a ped.

use crate::native::{hashes, EntityHandle, NativeRegistry, NativeValue};
use crate::tick::GameContext;

/// Layout of the script array `GET_PED_NEARBY_PEDS` returns: a count, the element size, then
/// 16-byte handles. Documented by VISE (MIT) in `docs/re-deep/entity-lifecycle-1.0.2.1.md`.
const COUNT_AT: usize = 0x08;
const ELEMENT_SIZE_AT: usize = 0x10;
const HANDLES_AT: usize = 0x28;
const HANDLE_LEN: usize = 16;
const CAPACITY: usize = 32;
const ARRAY_LEN: usize = HANDLES_AT + CAPACITY * HANDLE_LEN;

/// Reads the handles out of a script array, or none if it does not look like one.
fn parse_ped_array(raw: &[u8; ARRAY_LEN]) -> Vec<EntityHandle> {
    let u32_at = |at: usize| u32::from_le_bytes(raw[at..at + 4].try_into().unwrap_or_default());
    let u64_at = |at: usize| u64::from_le_bytes(raw[at..at + 8].try_into().unwrap_or_default());
    let count = u32_at(COUNT_AT) as usize;
    if count > CAPACITY || u32_at(ELEMENT_SIZE_AT) as usize != HANDLE_LEN {
        return Vec::new();
    }
    (0..count)
        .map(|i| HANDLES_AT + i * HANDLE_LEN)
        .map(|at| EntityHandle([u64_at(at), u64_at(at + 8)]))
        .filter(|handle| handle.is_valid())
        .collect()
}

/// Up to 32 pedestrians the game lists as near `ped`.
pub fn nearby_peds(ctx: GameContext, registry: &NativeRegistry, ped: EntityHandle) -> Vec<EntityHandle> {
    let mut array: usize = 0;
    let called = ctx.call(
        registry,
        hashes::GET_PED_NEARBY_PEDS,
        &[
            NativeValue::Handle(ped),
            NativeValue::U64(&raw mut array as u64),
            NativeValue::Int(-1),
        ],
    );
    // SAFETY: the native wrote `array` through the pointer above.
    let array = unsafe { std::ptr::read_volatile(&raw const array) };
    if called.is_err() || array == 0 {
        return Vec::new();
    }
    read_array(array).map(|raw| parse_ped_array(&raw)).unwrap_or_default()
}

#[cfg(windows)]
fn read_array(at: usize) -> Option<[u8; ARRAY_LEN]> {
    let readable: usize = crate::hook::win32::readable_regions(at, ARRAY_LEN).iter().map(|r| r.1).sum();
    // SAFETY: the whole range was just found to be readable, and a byte array needs no alignment.
    (readable == ARRAY_LEN).then(|| unsafe { std::ptr::read_volatile(at as *const [u8; ARRAY_LEN]) })
}

#[cfg(not(windows))]
fn read_array(_at: usize) -> Option<[u8; ARRAY_LEN]> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn array(count: u32, element_size: u32) -> [u8; ARRAY_LEN] {
        let mut raw = [0u8; ARRAY_LEN];
        raw[0x08..0x0C].copy_from_slice(&count.to_le_bytes());
        raw[0x10..0x14].copy_from_slice(&element_size.to_le_bytes());
        raw[0x28] = 7;
        raw[0x30] = 9;
        raw[0x48] = 5; // third handle; the second is empty
        raw
    }

    #[test]
    fn handles_are_read_up_to_the_count_and_empty_ones_skipped() {
        assert_eq!(parse_ped_array(&array(1, 16)), [EntityHandle([7, 9])]);
        assert_eq!(parse_ped_array(&array(3, 16)), [EntityHandle([7, 9]), EntityHandle([5, 0])]);
    }

    #[test]
    fn anything_else_is_not_read_as_handles() {
        assert!(parse_ped_array(&array(33, 16)).is_empty());
        assert!(parse_ped_array(&array(2, 8)).is_empty());
    }
}
