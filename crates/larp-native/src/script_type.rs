//! Finds a type in the running script program's type table.
//!
//! The game's create calls want the index their task type has in the calling program's own table.
//! A wrong index corrupts the script heap, so a caller must refuse when none is found. The
//! layout comes from VISE (MIT), `script_task_tokens.hpp` and `core_dll.cpp`, for 1.0.2.1.

/// Type hash of the task that `OBJECT::CREATE_OBJECT_NO_OFFSET` returns.
pub const OBJECT_TASK_TYPE: u64 = 0x5A67_CA80_1EB4_3EC7;
/// The same for `PED::CREATE_PED_OUTFIT_VARIANT`.
pub const PED_TASK_TYPE: u64 = 0x50C4_00F3_3D4A_0D55;

/// Offsets in the program: how many ranges it has, and where they are.
const RANGE_COUNT_AT: usize = 0x144;
const RANGES_AT: usize = 0x148;
const MAX_RANGES: u32 = 64;
const RANGE_LEN: usize = 24;
const MAX_TYPES_IN_RANGE: u32 = 200_000;
/// Offset in a range's module of the pointer to its type records.
const RECORDS_AT: usize = 0x30;
const RECORD_LEN: usize = 136;
const HASH_AT: usize = 0x10;
/// Records read at a time, to keep the memory checks behind `read` few.
const CHUNK: usize = 256;

/// Tokens `first..end`, whose type records start at `records`.
struct TypeRange {
    records: usize,
    first: u32,
    end: u32,
}

fn read_u32(read: &impl Fn(usize, &mut [u8]) -> bool, at: usize) -> Option<u32> {
    let mut raw = [0; 4];
    read(at, &mut raw).then(|| u32::from_le_bytes(raw))
}

fn read_ptr(read: &impl Fn(usize, &mut [u8]) -> bool, at: usize) -> Option<usize> {
    let mut raw = [0; 8];
    read(at, &mut raw).then(|| u64::from_le_bytes(raw) as usize).filter(|&ptr| ptr >= 0x1_0000)
}

fn ranges(read: &impl Fn(usize, &mut [u8]) -> bool, program: usize) -> Vec<TypeRange> {
    let count = read_u32(read, program + RANGE_COUNT_AT).filter(|&n| n <= MAX_RANGES).unwrap_or(0);
    let Some(table) = read_ptr(read, program + RANGES_AT) else {
        return Vec::new();
    };
    (0..count as usize)
        .filter_map(|i| {
            let entry = table + i * RANGE_LEN;
            let module = read_ptr(read, entry)?;
            let first = read_u32(read, entry + 16)?;
            let end = read_u32(read, entry + 20)?;
            (end > first && end - first <= MAX_TYPES_IN_RANGE).then_some(())?;
            Some(TypeRange { records: read_ptr(read, module + RECORDS_AT)?, first, end })
        })
        .collect()
}

/// The token `program` knows `type_hash` by. `read` copies memory, or returns false if it cannot.
pub fn find(read: &impl Fn(usize, &mut [u8]) -> bool, program: usize, type_hash: u64) -> Option<u32> {
    let mut chunk = vec![0; CHUNK * RECORD_LEN];
    ranges(read, program).into_iter().find_map(|range| {
        let total = (range.end - range.first) as usize;
        (0..total).step_by(CHUNK).find_map(|start| {
            let records = &mut chunk[..CHUNK.min(total - start) * RECORD_LEN];
            read(range.records + start * RECORD_LEN, records).then_some(())?;
            let hit = records
                .as_chunks::<RECORD_LEN>()
                .0
                .iter()
                .position(|record| record[HASH_AT..HASH_AT + 8] == type_hash.to_le_bytes())?;
            Some(range.first + (start + hit) as u32).filter(|&token| token != 0)
        })
    })
}

/// Whether `token` still means `type_hash` in `program`.
pub fn names(
    read: &impl Fn(usize, &mut [u8]) -> bool,
    program: usize,
    token: u32,
    type_hash: u64,
) -> bool {
    ranges(read, program).iter().any(|range| {
        let mut raw = [0; 8];
        (range.first..range.end).contains(&token)
            && read(range.records + (token - range.first) as usize * RECORD_LEN + HASH_AT, &mut raw)
            && raw == type_hash.to_le_bytes()
    })
}

/// Offset in a script thread's block of the script heap, and in that of its table of handles.
const HEAP_AT: usize = 0x1470;
const HANDLES_AT: usize = 0x1610;
const HANDLE_LEN_AT: usize = 0x161C;

/// The object a pinned `handle` stands for. The collector moves objects, so ask every time.
pub fn pinned(read: &impl Fn(usize, &mut [u8]) -> bool, block: usize, handle: u32) -> Option<usize> {
    let heap = read_ptr(read, block + HEAP_AT)?;
    let table = read_ptr(read, heap + HANDLES_AT)?;
    let len = read_u32(read, heap + HANDLE_LEN_AT).filter(|len| (8..=0x1000).contains(len))?;
    let mut raw = [0; 8];
    read(table + ((handle >> 4) & 0xFF_FFFF) as usize * len as usize, &mut raw).then_some(())?;
    // The top byte is a count.
    Some((u64::from_le_bytes(raw) & 0x00FF_FFFF_FFFF_FFFF) as usize).filter(|&at| at >= 0x1_0000)
}

/// How far a script task that makes something has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Running,
    /// The handle of what it made.
    Done([u64; 2]),
    Failed,
}

/// Reads the state of the task at `task`.
pub fn task_state(read: &impl Fn(usize, &mut [u8]) -> bool, task: usize) -> Option<TaskState> {
    let mut raw = [0; 0x38];
    read(task, &mut raw).then_some(())?;
    let word = |at: usize| u64::from_le_bytes(raw[at..at + 8].try_into().unwrap_or_default());
    let made = [word(0x28), word(0x30)];
    Some(match raw[0x12] {
        0..5 => TaskState::Running,
        5 if word(0x20) == 0 && made[0] != 0 => TaskState::Done(made),
        _ => TaskState::Failed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROGRAM: usize = 0x10_0000;
    const TABLE: usize = 0x20_0000;
    const MODULE: usize = 0x30_0000;
    const RECORDS: usize = 0x40_0000;

    /// Sparse memory: everything not written is unreadable.
    #[derive(Default)]
    struct Memory(Vec<(usize, Vec<u8>)>);

    impl Memory {
        fn put(&mut self, at: usize, bytes: &[u8]) {
            self.0.push((at, bytes.to_vec()));
        }

        fn read(&self, at: usize, out: &mut [u8]) -> bool {
            let Some((start, bytes)) =
                self.0.iter().rev().find(|(s, b)| *s <= at && at + out.len() <= s + b.len())
            else {
                return false;
            };
            out.copy_from_slice(&bytes[at - start..][..out.len()]);
            true
        }
    }

    /// A program with one unreadable range and one of `types` starting at token `base`.
    fn program(base: u32, types: &[u64]) -> Memory {
        let mut memory = Memory::default();
        let mut head = 2u32.to_le_bytes().to_vec();
        head.extend((TABLE as u64).to_le_bytes());
        memory.put(PROGRAM + 0x144, &head);

        let mut table = Vec::new();
        for (module, from, to) in [(0x99_0000u64, 1, 9), (MODULE as u64, base, base + types.len() as u32)] {
            table.extend(module.to_le_bytes());
            table.extend(0u64.to_le_bytes());
            table.extend(from.to_le_bytes());
            table.extend(u32::to_le_bytes(to));
        }
        memory.put(TABLE, &table);
        memory.put(MODULE + 0x30, &(RECORDS as u64).to_le_bytes());
        let mut records = vec![0u8; types.len() * 136];
        for (i, hash) in types.iter().enumerate() {
            records[i * 136 + 0x10..][..8].copy_from_slice(&hash.to_le_bytes());
        }
        memory.put(RECORDS, &records);
        memory
    }

    #[test]
    fn the_token_counts_from_the_start_of_the_range_holding_the_type() {
        let mut types = vec![7u64; 1_500];
        types[1_234] = OBJECT_TASK_TYPE;
        let memory = program(5_000, &types);
        let found = find(&|at, out| memory.read(at, out), PROGRAM, OBJECT_TASK_TYPE);
        assert_eq!(found, Some(6_234));
    }

    #[test]
    fn a_program_without_the_type_or_with_an_odd_table_gives_nothing() {
        let memory = program(5_000, &[1, 2, 3]);
        assert_eq!(find(&|at, out| memory.read(at, out), PROGRAM, OBJECT_TASK_TYPE), None);
        assert_eq!(find(&|_, _| false, PROGRAM, OBJECT_TASK_TYPE), None);
        // Token 0 means "none" to the game.
        let memory = program(0, &[OBJECT_TASK_TYPE]);
        assert_eq!(find(&|at, out| memory.read(at, out), PROGRAM, OBJECT_TASK_TYPE), None);
        let mut memory = program(5_000, &[OBJECT_TASK_TYPE]);
        let mut head = 65u32.to_le_bytes().to_vec();
        head.extend((TABLE as u64).to_le_bytes());
        memory.put(PROGRAM + 0x144, &head);
        assert_eq!(find(&|at, out| memory.read(at, out), PROGRAM, OBJECT_TASK_TYPE), None);
    }

    #[test]
    fn a_remembered_token_is_only_trusted_while_it_still_names_the_type() {
        let memory = program(5_000, &[1, OBJECT_TASK_TYPE]);
        let read = |at: usize, out: &mut [u8]| memory.read(at, out);
        assert!(names(&read, PROGRAM, 5_001, OBJECT_TASK_TYPE));
        assert!(!names(&read, PROGRAM, 5_000, OBJECT_TASK_TYPE));
        assert!(!names(&read, PROGRAM, 5_002, OBJECT_TASK_TYPE));
    }

    #[test]
    fn a_pinned_task_is_found_wherever_it_has_moved_and_read() {
        const BLOCK: usize = 0x50_0000;
        const HEAP: usize = 0x60_0000;
        const HANDLES: usize = 0x70_0000;
        const TASK: usize = 0x80_0000;
        let handle = 0x8000_0002 | (3 << 4);
        let mut memory = Memory::default();
        memory.put(BLOCK + 0x1470, &HEAP.to_le_bytes());
        memory.put(HEAP + 0x1610, &HANDLES.to_le_bytes());
        memory.put(HEAP + 0x161C, &16u32.to_le_bytes());
        memory.put(HANDLES + 3 * 16, &(TASK as u64 | 1 << 56).to_le_bytes());
        assert_eq!(pinned(&|at, out: &mut [u8]| memory.read(at, out), BLOCK, handle), Some(TASK));

        let state = |status: u8, error: u64, made: u64| {
            let mut raw = [0u8; 0x38];
            raw[0x12] = status;
            raw[0x20..0x28].copy_from_slice(&error.to_le_bytes());
            raw[0x28..0x30].copy_from_slice(&made.to_le_bytes());
            let mut memory = Memory::default();
            memory.put(TASK, &raw);
            task_state(&|at, out: &mut [u8]| memory.read(at, out), TASK)
        };
        assert_eq!(state(2, 0, 0), Some(TaskState::Running));
        assert_eq!(state(5, 0, 7), Some(TaskState::Done([7, 0])));
        assert_eq!(state(5, 1, 7), Some(TaskState::Failed));
        assert_eq!(state(5, 0, 0), Some(TaskState::Failed));
        assert_eq!(state(6, 0, 7), Some(TaskState::Failed));
        assert_eq!(task_state(&|_, _: &mut [u8]| false, TASK), None);
    }
}
