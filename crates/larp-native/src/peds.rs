//! Finding the pedestrians around a ped.

use crate::native::{hashes, EntityHandle, NativeRegistry, NativeValue};
use crate::tick::GameContext;

/// Layout of the script array of entities that natives such as `GET_PED_NEARBY_PEDS` return: a
/// count, the element size, then 16-byte handles. Documented by VISE (MIT) in
/// `docs/re-deep/entity-lifecycle-1.0.2.1.md`.
const COUNT_AT: usize = 0x08;
const ELEMENT_SIZE_AT: usize = 0x10;
const HANDLES_AT: usize = 0x28;
const HANDLE_LEN: usize = 16;
/// More than the game lists; anything above is not such an array.
const MOST: usize = 256;

/// How many handles follow a script array's header, or `None` if it does not look like one.
fn handle_count(header: &[u8]) -> Option<usize> {
    let u32_at = |at: usize| Some(u32::from_le_bytes(header.get(at..at + 4)?.try_into().ok()?) as usize);
    (u32_at(ELEMENT_SIZE_AT)? == HANDLE_LEN).then_some(u32_at(COUNT_AT)?).filter(|&count| count <= MOST)
}

fn parse_handles(raw: &[u8]) -> Vec<EntityHandle> {
    let u64_of = |b: &[u8]| u64::from_le_bytes(b.try_into().unwrap_or_default());
    raw.as_chunks::<HANDLE_LEN>()
        .0
        .iter()
        .map(|b| EntityHandle([u64_of(&b[..8]), u64_of(&b[8..])]))
        .filter(|handle| handle.is_valid())
        .collect()
}

/// The pedestrians the game lists as near `ped`.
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
    if called.is_err() {
        return Vec::new();
    }
    handles_in(array).unwrap_or_default()
}

/// The entities in the script array at `array`, or `None` if there is none to read. The game
/// reclaims such an array when the script next waits, so this must follow the native that made it.
pub(crate) fn handles_in(array: usize) -> Option<Vec<EntityHandle>> {
    if array == 0 {
        return None;
    }
    let count = handle_count(&read_bytes(array, HANDLES_AT)?)?;
    if count == 0 {
        return Some(Vec::new());
    }
    Some(parse_handles(&read_bytes(array + HANDLES_AT, count * HANDLE_LEN)?))
}

#[cfg(windows)]
fn read_bytes(at: usize, len: usize) -> Option<Vec<u8>> {
    let readable: usize = crate::hook::win32::readable_regions(at, len).iter().map(|r| r.1).sum();
    let mut bytes = vec![0u8; len];
    (readable == len).then(|| {
        // SAFETY: the whole range was just found to be readable, and `bytes` is as long.
        unsafe { std::ptr::copy_nonoverlapping(at as *const u8, bytes.as_mut_ptr(), len) };
        bytes
    })
}

#[cfg(not(windows))]
fn read_bytes(_at: usize, _len: usize) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(count: u32, element_size: u32) -> [u8; HANDLES_AT] {
        let mut raw = [0u8; HANDLES_AT];
        raw[0x08..0x0C].copy_from_slice(&count.to_le_bytes());
        raw[0x10..0x14].copy_from_slice(&element_size.to_le_bytes());
        raw
    }

    #[test]
    fn handles_are_read_and_empty_ones_skipped() {
        let mut raw = [0u8; 48];
        raw[0] = 7;
        raw[8] = 9;
        raw[32] = 5; // third handle; the second is empty
        assert_eq!(parse_handles(&raw), [EntityHandle([7, 9]), EntityHandle([5, 0])]);
    }

    #[test]
    fn a_long_list_is_read_and_anything_else_is_not_taken_for_one() {
        assert_eq!(handle_count(&header(0, 16)), Some(0));
        assert_eq!(handle_count(&header(33, 16)), Some(33));
        assert_eq!(handle_count(&header(257, 16)), None);
        assert_eq!(handle_count(&header(2, 8)), None);
        assert_eq!(handle_count(&[0; 4]), None);
    }
}
