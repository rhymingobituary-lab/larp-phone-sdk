//! The parking spaces the game itself fills with cars, its vehicle generators, and where every
//! vehicle is.
//!
//! Only read, never called into: pools of fixed-size records, of which a slot is free or in use.
//! Layout from the game's own loop over them (1.0.2.1, `CODE`) and from where it writes a new one
//! (0x140280040).

use crate::image::GameImage;

/// Clears every generator: loads the pool, then walks it by size, count, slot flags and flag mask.
const CODE: (u32, &[u8]) = (0x0310_4690, &[
    0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x8B, 0x35, 0xDA, 0xCD, 0x7E, 0x06, 0x8B, 0x7E, 0x0C, 0x85, 0xFF,
    0x74, 0x23, 0x48, 0x8B, 0x46, 0x28, 0x8B, 0x4E, 0x30, 0x31, 0xDB, 0x89, 0xDA, 0x81, 0xE2, 0xFF, 0xFF, 0x01, 0x00,
    0x8B, 0x14, 0x90, 0xC4, 0xE2, 0x68, 0xF2, 0xD1, 0x74, 0x4C,
]);
/// The pointer to the pool, as that code loads it.
const POOL_RVA: usize = 0x098F_1478;
const RECORD_LEN: usize = 0x730;
const MAX_RECORDS: usize = 0x2_0000;
/// Position, direction of one side, then the lengths of the other side and of that one.
const PLACE_AT: usize = 0x590;
const PLACE_LEN: usize = 0x28;
/// The game takes and gives back the memory of so large a pool by this much.
const CHUNK_LEN: usize = 0x1_0000;

/// A space, whether or not something is parked there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Space {
    pub pos: [f32; 3],
    /// As `GET_ENTITY_HEADING` has it. It may as well be the other way round.
    pub heading_rad: f32,
    pub length: f32,
    pub width: f32,
}

/// Where the game keeps its spaces.
#[derive(Debug, Clone, Copy)]
pub struct SpaceList {
    pool_ptr: usize,
}

fn space_from(raw: &[u8; PLACE_LEN]) -> Option<Space> {
    let at = |i: usize| f32::from_le_bytes(std::array::from_fn(|b| raw[i * 4 + b]));
    let pos = [at(0), at(1), at(2)];
    let (x, y) = (at(4), at(5));
    let (across, along) = (at(8), at(9));
    let is_plausible = pos.iter().all(|v| v.is_finite() && v.abs() < 50_000.0)
        && pos != [0.0; 3]
        && (0.9..=1.1).contains(&x.hypot(y))
        && [across, along].iter().all(|side| (0.5..=30.0).contains(side));
    // The direction is that of the second side: cars stand along the longer one.
    let (x, y) = if along >= across { (x, y) } else { (-y, x) };
    is_plausible.then(|| Space {
        pos,
        heading_rad: (-x).atan2(y),
        length: along.max(across),
        width: along.min(across),
    })
}

/// Whether a slot with these flags holds a record.
fn is_used(flags: u32, mask: u32) -> bool {
    mask & !flags == 0
}

impl SpaceList {
    pub fn bind(image: &GameImage) -> Option<Self> {
        image.check(CODE.0, CODE.1).ok()?;
        Some(Self { pool_ptr: image.base().as_ptr() as usize + POOL_RVA })
    }

    /// Every space the game has loaded, or why they cannot be told.
    pub fn all(&self) -> Result<Vec<Space>, &'static str> {
        let records = read_pool(self.pool_ptr, RECORD_LEN, (PLACE_AT, PLACE_LEN), CHUNK_LEN)?;
        Ok(records.iter().filter_map(|raw| space_from(raw.as_slice().try_into().ok()?)).collect())
    }
}

/// Turns the address of a vehicle into its slot number, by the pool, its record size and its flags.
const VEHICLE_CODE: (u32, &[u8]) = (0x0017_8100, &[
    0x48, 0x83, 0xEC, 0x48, 0x48, 0x85, 0xC9, 0x74, 0x2B, 0x4C, 0x8B, 0x05, 0xB8, 0x67, 0xA4, 0x0A, 0x31, 0xD2, 0x49,
    0x2B, 0x08, 0x45, 0x8B, 0x48, 0x08, 0x48, 0x89, 0xC8, 0xB9, 0x00, 0x00, 0xFE, 0xFF, 0x49, 0xF7, 0xF1, 0x49, 0x8B,
    0x50, 0x28, 0x25, 0xFF, 0xFF, 0x01, 0x00, 0x23, 0x0C, 0x82,
]);
const VEHICLE_POOL_RVA: usize = 0x0ABB_E8C8;
const VEHICLE_LEN: usize = 0x100;
/// Its axes to the right, ahead and up, then its position within a 32 m sector and which sector (from
/// VISE's notes, MIT, seen exact in game). `GET_ENTITY_HEADING` reads the first two the same way.
const VEHICLE_PLACE: (usize, usize) = (0x40, 0x40);
const PAGE_LEN: usize = 0x1000;

/// Where a vehicle is and which way it faces, as `GET_ENTITY_HEADING` has it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Standing {
    pub pos: [f32; 3],
    pub heading_rad: f32,
}

/// Every vehicle there is, also those too far from the player for the lists scripts get.
#[derive(Debug, Clone, Copy)]
pub struct VehicleList {
    pool_ptr: usize,
}

impl VehicleList {
    pub fn bind(image: &GameImage) -> Option<Self> {
        image.check(VEHICLE_CODE.0, VEHICLE_CODE.1).ok()?;
        Some(Self { pool_ptr: image.base().as_ptr() as usize + VEHICLE_POOL_RVA })
    }

    /// Where they all are. `known` are some of them by the game's own account: `None` unless those
    /// are found in the list, so that a misread list is not taken for an empty street.
    pub fn all(&self, known: &[[f32; 3]]) -> Option<Vec<Standing>> {
        let records = read_pool(self.pool_ptr, VEHICLE_LEN, VEHICLE_PLACE, PAGE_LEN).ok()?;
        let all: Vec<_> = records.iter().filter_map(|raw| vehicle_from(raw)).collect();
        has_all(&all, known).then_some(all)
    }
}

fn vehicle_from(raw: &[u8]) -> Option<Standing> {
    let at = |at: usize| Some(f32::from_le_bytes(raw.get(at..at + 4)?.try_into().ok()?));
    let sector = |at: usize| Some(f32::from(i16::from_le_bytes(raw.get(at..at + 2)?.try_into().ok()?)));
    let (sin, cos) = (at(0x04)?, at(0x14)?);
    let pos = [at(0x30)? + 32.0 * sector(0x3C)?, at(0x34)? + 32.0 * sector(0x3E)?, at(0x38)?];
    (pos.iter().all(|v| v.is_finite()) && sin.is_finite() && cos.is_finite())
        .then(|| Standing { pos, heading_rad: sin.atan2(cos) })
}

/// Whether `all` has every one of `known`, of which there must be some.
fn has_all(all: &[Standing], known: &[[f32; 3]]) -> bool {
    let is_in = |at: &[f32; 3]| all.iter().any(|car| car.pos.iter().zip(at).all(|(a, b)| (a - b).abs() <= 1.5));
    !known.is_empty() && known.iter().all(is_in)
}

fn u32_in(raw: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(std::array::from_fn(|b| raw[at + b]))
}

fn usize_in(raw: &[u8], at: usize) -> usize {
    u64::from_le_bytes(std::array::from_fn(|b| raw[at + b])) as usize
}

/// The bytes at `place` (offset, length) in each used record of the pool that `pool_ptr` points to.
fn read_pool(
    pool_ptr: usize,
    record_len: usize,
    place: (usize, usize),
    chunk_len: usize,
) -> Result<Vec<Vec<u8>>, &'static str> {
    let ptr = read_own(pool_ptr, 8).ok_or("no pool pointer")?;
    let pool = read_own(usize_in(&ptr, 0), 0x38).ok_or("no pool")?;
    let (records, flags_at) = (usize_in(&pool, 0), usize_in(&pool, 0x28));
    let (len, count, mask) = (u32_in(&pool, 8) as usize, u32_in(&pool, 0xC) as usize, u32_in(&pool, 0x30));
    if len != record_len || !(1..=MAX_RECORDS).contains(&count) || mask == 0 || records == 0 {
        return Err("another pool layout");
    }
    let flags = read_own(flags_at, count * 4).ok_or("no slot flags")?;
    let used = (0..count).filter(|i| is_used(u32_in(&flags, i * 4), mask));
    let read_chunk = |chunk: usize| read_own(records + chunk * chunk_len, chunk_len);
    Ok(places_in(used, record_len, place, chunk_len, read_chunk))
}

/// `place` in each of the `used` records. The game gives back the parts of a large pool it has no
/// use for, so `read_chunk` may find one missing.
fn places_in(
    used: impl Iterator<Item = usize>,
    record_len: usize,
    (offset, len): (usize, usize),
    chunk_len: usize,
    mut read_chunk: impl FnMut(usize) -> Option<Vec<u8>>,
) -> Vec<Vec<u8>> {
    let mut chunks = std::collections::HashMap::new();
    let mut place = |i: usize| {
        let mut out = Vec::with_capacity(len);
        // It may run across chunks.
        while out.len() < len {
            let at = i * record_len + offset + out.len();
            let (chunk, from) = (at / chunk_len, at % chunk_len);
            let found = chunks.entry(chunk).or_insert_with(|| read_chunk(chunk)).as_ref()?;
            out.extend_from_slice(found.get(from..chunk_len.min(from + len - out.len()))?);
        }
        Some(out)
    };
    used.filter_map(&mut place).collect()
}

/// Reads this process's own memory by way of the system, which fails instead of crashing if the
/// game gives the memory back meanwhile.
#[cfg(windows)]
fn read_own(at: usize, len: usize) -> Option<Vec<u8>> {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn ReadProcessMemory(
            process: *mut c_void, from: *const c_void, to: *mut c_void, len: usize, read: *mut usize,
        ) -> i32;
    }
    let mut out = vec![0; len];
    let mut read = 0;
    // SAFETY: writes at most `len` bytes to `out`; an address that cannot be read is an error.
    let is_ok = unsafe {
        ReadProcessMemory(GetCurrentProcess(), at as *const c_void, out.as_mut_ptr().cast(), len, &raw mut read)
    };
    (is_ok != 0 && read == len).then_some(out)
}

#[cfg(not(windows))]
fn read_own(_at: usize, _len: usize) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(pos: [f32; 3], direction: [f32; 2], across: f32, along: f32) -> [u8; PLACE_LEN] {
        let values = [pos[0], pos[1], pos[2], 0.0, direction[0], direction[1], 0.0, 0.0, across, along];
        std::array::from_fn(|i| values[i / 4].to_le_bytes()[i % 4])
    }

    #[test]
    fn a_car_stands_along_the_longer_side() {
        // Facing west, a quarter turn anticlockwise from north.
        let west = std::f32::consts::FRAC_PI_2;
        let space = space_from(&record([-5250.0, 3500.0, 65.0], [-1.0, 0.0], 2.4, 5.0)).unwrap();
        assert_eq!((space.length, space.width), (5.0, 2.4));
        assert!((space.heading_rad - west).abs() < 1e-5);
        // The same space told by its short side, which runs north.
        let space = space_from(&record([-5250.0, 3500.0, 65.0], [0.0, 1.0], 5.0, 2.4)).unwrap();
        assert_eq!((space.length, space.width), (5.0, 2.4));
        assert!((space.heading_rad.sin().abs() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn what_is_no_space_is_left_out() {
        assert!(space_from(&[0; PLACE_LEN]).is_none());
        assert!(space_from(&[0xFF; PLACE_LEN]).is_none());
        assert!(space_from(&record([1.0, 2.0, 3.0], [0.2, 0.1], 2.4, 5.0)).is_none());
        assert!(space_from(&record([1.0, 2.0, 3.0], [1.0, 0.0], 2.4, 900.0)).is_none());
    }

    #[test]
    fn a_slot_is_used_when_no_masked_flag_is_missing() {
        assert!(is_used(0xC000_0001, 0xC000_0000));
        assert!(!is_used(0x4000_0001, 0xC000_0000));
    }

    /// As in the 17:00 playtest: with one part of the pool given back, no space was found at all.
    #[test]
    fn spaces_are_read_around_the_parts_of_the_pool_that_are_not_there() {
        let mut pool = vec![0; 3 * CHUNK_LEN];
        // Record 35 has its place across the first two chunks.
        for i in [0, 35, 40, 80] {
            let at = i * RECORD_LEN + PLACE_AT;
            pool[at..at + PLACE_LEN].copy_from_slice(&record([i as f32 + 1.0, 2.0, 3.0], [0.0, 1.0], 2.4, 5.0));
        }
        let read = |missing: usize| {
            let chunk = |i: usize| (i != missing).then(|| pool[i * CHUNK_LEN..(i + 1) * CHUNK_LEN].to_vec());
            places_in([0, 35, 40, 80].into_iter(), RECORD_LEN, (PLACE_AT, PLACE_LEN), CHUNK_LEN, chunk)
                .iter()
                .map(|raw| space_from(raw.as_slice().try_into().unwrap()).unwrap().pos[0])
                .collect::<Vec<_>>()
        };
        assert_eq!(read(9), [1.0, 36.0, 41.0, 81.0]);
        assert_eq!(read(2), [1.0, 36.0, 41.0]);
        assert!(!read(1).contains(&41.0) && read(1).contains(&81.0));
    }

    #[test]
    fn a_vehicle_is_where_its_sector_says() {
        // The taxi left in a wall on 23 Dec, at -6392.2, 3538.7: sectors -200 and 110.
        let mut raw = [0u8; 0x40];
        // Facing west: a quarter turn anticlockwise from north.
        for (at, value) in [(0x04, 1.0f32), (0x14, 0.0), (0x30, 7.8), (0x34, 18.7), (0x38, 6.2)] {
            raw[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        raw[0x3C..0x3E].copy_from_slice(&(-200i16).to_le_bytes());
        raw[0x3E..0x40].copy_from_slice(&110i16.to_le_bytes());
        let car = vehicle_from(&raw).unwrap();
        assert!((car.pos[0] + 6392.2).abs() < 0.01 && (car.pos[1] - 3538.7).abs() < 0.01 && car.pos[2] == 6.2);
        assert_eq!(car.heading_rad, std::f32::consts::FRAC_PI_2);
        assert!(vehicle_from(&raw[..0x3C]).is_none());
    }

    #[test]
    fn a_list_without_the_cars_that_are_known_to_be_there_is_not_believed() {
        let all = [[1.0, 2.0, 3.0], [50.0, 60.0, 3.0]].map(|pos| Standing { pos, heading_rad: 0.0 });
        assert!(has_all(&all, &[[1.2, 2.0, 3.1]]));
        assert!(!has_all(&all, &[[1.2, 2.0, 3.1], [9.0, 9.0, 3.0]]));
        assert!(!has_all(&all, &[]), "nothing to tell by");
    }
}
