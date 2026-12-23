//! Story-save identity tracking, verified XGameSave bindings, and atomic namespaced sidecar storage.
//!
//! Ensures every mod persists records strictly per story save slot and fails closed whenever
//! save identity, load generation, or record integrity is uncertain.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::ui::ModNamespace;

const RECORD_MAGIC: [u8; 8] = *b"LARPREC1";
const RECORD_VERSION: u32 = 1;
const RECORD_HEADER_LEN: usize = 8 + 4 + 8 + 8 + 4 + 8; // 40 bytes

/// Duration (ms) within which repeated title reads of the same untouched story container
/// count as the same load (matching GTA VI 1.0.2.1's triple-read startup sequence).
pub const SAME_LOAD_DEDUP_MS: u64 = 60_000;

/// Maximum length of a custom XGameSave blob name.
pub const SAVE_BLOB_MAX_NAME: usize = 64;

/// Maximum payload size for a single story-save blob (1 MiB).
pub const SAVE_BLOB_MAX_BYTES: usize = 1024 * 1024;

/// Verified GTA VI 1.0.2.1 / LarpCity `XGameSave` GUID and naming constants.
pub mod xgamesave {
    #[repr(C)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Guid {
        pub data1: u32,
        pub data2: u16,
        pub data3: u16,
        pub data4: [u8; 8],
    }

    /// `XGameSave` provider GUID (`704c3f58-e629-4cc2-b197-30511b996fe2`).
    pub const PROVIDER_GUID: Guid = Guid {
        data1: 0x704C_3F58,
        data2: 0xE629,
        data3: 0x4CC2,
        data4: [0xB1, 0x97, 0x30, 0x51, 0x1B, 0x99, 0x6F, 0xE2],
    };

    /// GTA VI 1.0.2.1 `XGameSave` interface GUID (`1bfff3af-f14a-40a3-8e35-9ada906593f9`).
    pub const IID_2026: Guid = Guid {
        data1: 0x1BFF_F3AF,
        data2: 0xF14A,
        data3: 0x40A3,
        data4: [0x8E, 0x35, 0x9A, 0xDA, 0x90, 0x65, 0x93, 0xF9],
    };

    /// Story save container prefix in GTA VI 1.0.2.1.
    pub const STORY_CONTAINER_PREFIX: &str = "SARC";

    /// Primary story save payload blob name (mods must never overwrite this).
    pub const PRIMARY_DATA_BLOB: &str = "Save Game Data";

    /// Primary story save header blob name (mods must never overwrite this).
    pub const PRIMARY_HEADER_BLOB: &str = "Save Game Header";
}

/// Deterministic 64-bit FNV-1a hash matching LarpCity's `xgamesave.rs` container hashing.
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01B3);
    }
    hash
}

/// Validates a custom story-save blob name, rejecting reserved game blobs and unsafe characters.
pub fn validate_blob_name(name: &str) -> bool {
    if name.is_empty()
        || name.len() > SAVE_BLOB_MAX_NAME
        || name == xgamesave::PRIMARY_DATA_BLOB
        || name == xgamesave::PRIMARY_HEADER_BLOB
    {
        return false;
    }
    name.bytes().all(|b| (0x20..=0x7E).contains(&b))
}

/// Identifies a specific story save slot and monotonic load generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SaveIdentity {
    /// Stable 64-bit hash of the story container name (e.g. `SARC0001`).
    pub slot: u64,
    /// Monotonically increasing load generation within the current game session.
    pub generation: u64,
}

impl SaveIdentity {
    /// Derives a slot ID from a story container name (e.g. `"SARC0001"`).
    pub fn slot_from_container(container_name: &str) -> Option<u64> {
        if !container_name.starts_with(xgamesave::STORY_CONTAINER_PREFIX) {
            return None;
        }
        Some(fnv1a64(container_name.as_bytes()))
    }
}

/// Errors returned by storage and save-identity operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    UncertainSaveState,
    StaleGeneration {
        expected: SaveIdentity,
        actual: SaveIdentity,
    },
    CorruptRecord,
    BadBlobName,
    PayloadTooLarge,
    Io(String),
}

/// Tracks the currently loaded GTA VI story save container and monotonic generation.
///
/// Fails closed (`UncertainSaveState`) while a save read is in progress or before any
/// verified `SARC*` story container has loaded.
#[derive(Debug, Default)]
pub struct SaveIdentityTracker {
    current: Option<SaveIdentity>,
    generation: u64,
    last_container: Option<String>,
    last_load_ms: u64,
    dirty_since_load: bool,
    reading: bool,
}

impl SaveIdentityTracker {
    pub const fn new() -> Self {
        Self {
            current: None,
            generation: 0,
            last_container: None,
            last_load_ms: 0,
            dirty_since_load: false,
            reading: false,
        }
    }

    /// Marks the start of a story-save read; concurrent writes are refused until completion.
    pub fn begin_read(&mut self) {
        self.reading = true;
    }

    /// Records completion of a container read. Non-story containers (not starting with
    /// `"SARC"`) are ignored and do not alter story save identity.
    pub fn finish_read(&mut self, container_name: &str, now_ms: u64) -> Option<SaveIdentity> {
        self.reading = false;
        let slot = SaveIdentity::slot_from_container(container_name)?;

        let same_load = self.current.is_some()
            && !self.dirty_since_load
            && self.last_container.as_deref() == Some(container_name)
            && now_ms.saturating_sub(self.last_load_ms) < SAME_LOAD_DEDUP_MS;

        self.last_container = Some(container_name.to_string());
        self.last_load_ms = now_ms;

        if same_load {
            return self.current;
        }

        self.generation = self.generation.saturating_add(1);
        self.dirty_since_load = false;
        let id = SaveIdentity {
            slot,
            generation: self.generation,
        };
        self.current = Some(id);
        Some(id)
    }

    /// Records that mod state changed since the last load, forcing any subsequent load of
    /// the same container to bump the generation (preventing stale state carryover on reload).
    pub fn mark_dirty(&mut self) {
        self.dirty_since_load = true;
    }

    /// Returns the verified active [`SaveIdentity`], or [`StoreError::UncertainSaveState`]
    /// if a save load is in progress or no story container has been identified yet.
    pub fn current(&self) -> Result<SaveIdentity, StoreError> {
        if self.reading {
            return Err(StoreError::UncertainSaveState);
        }
        self.current.ok_or(StoreError::UncertainSaveState)
    }
}

/// Generation-checked in-memory story-save blob staging (used by Rent Mod to attach
/// compact ownership records directly to the loaded `SARC*` story save container).
#[derive(Debug, Default)]
pub struct StoryBlobLedger {
    tracker: SaveIdentityTracker,
    blobs: BTreeMap<String, Vec<u8>>,
}

impl StoryBlobLedger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin_load(&mut self) {
        self.tracker.begin_read();
    }

    /// Replaces staged blobs with those read from the loaded story container.
    pub fn on_story_loaded(
        &mut self,
        container_name: &str,
        now_ms: u64,
        loaded_blobs: BTreeMap<String, Vec<u8>>,
    ) -> Option<SaveIdentity> {
        let prev = self.tracker.current;
        let next = self.tracker.finish_read(container_name, now_ms)?;
        if prev != Some(next) {
            self.blobs = loaded_blobs;
        }
        Some(next)
    }

    pub fn current_identity(&self) -> Result<SaveIdentity, StoreError> {
        self.tracker.current()
    }

    /// Reads a staged blob for the active story save.
    pub fn get(&self, blob_name: &str) -> Result<Option<&[u8]>, StoreError> {
        if !validate_blob_name(blob_name) {
            return Err(StoreError::BadBlobName);
        }
        let _ = self.tracker.current()?;
        Ok(self.blobs.get(blob_name).map(Vec::as_slice))
    }

    /// Stages a blob write strictly against `expected_id`, rejecting stale generations.
    pub fn set(
        &mut self,
        expected_id: SaveIdentity,
        blob_name: &str,
        payload: Vec<u8>,
    ) -> Result<(), StoreError> {
        if !validate_blob_name(blob_name) {
            return Err(StoreError::BadBlobName);
        }
        if payload.len() > SAVE_BLOB_MAX_BYTES {
            return Err(StoreError::PayloadTooLarge);
        }
        let actual = self.tracker.current()?;
        if actual != expected_id {
            return Err(StoreError::StaleGeneration {
                expected: expected_id,
                actual,
            });
        }
        self.blobs.insert(blob_name.to_string(), payload);
        self.tracker.mark_dirty();
        Ok(())
    }

    /// Returns a snapshot of all custom blobs to write when the title commits the story save.
    pub fn snapshot_for_save(&self) -> Result<&BTreeMap<String, Vec<u8>>, StoreError> {
        let _ = self.tracker.current()?;
        Ok(&self.blobs)
    }
}

/// Atomic, checksummed, per-namespace & per-slot sidecar store on disk.
#[derive(Debug, Clone)]
pub struct SidecarStore {
    root: PathBuf,
}

impl SidecarStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Computes the isolated path for one `(namespace, slot, record_name)` sidecar file.
    pub fn record_path(&self, namespace: ModNamespace, slot: u64, record_name: &str) -> PathBuf {
        self.folder_path(namespace.as_str(), slot, record_name)
    }

    /// The same for an app that is none of our mods. `folder` and `record_name` must already be safe
    /// as file names; the file's name is prefixed so that Windows' reserved names cannot occur.
    pub fn app_record_path(&self, folder: &str, slot: u64, record_name: &str) -> PathBuf {
        self.folder_path(folder, slot, &format!("r-{record_name}"))
    }

    fn folder_path(&self, folder: &str, slot: u64, file_stem: &str) -> PathBuf {
        self.root
            .join(folder)
            .join(format!("slot-{slot:016x}"))
            .join(format!("{file_stem}.bin"))
    }

    /// Loads and verifies a checksummed sidecar record for `(id, namespace)`.
    /// Returns `Ok(None)` if the record does not yet exist; returns
    /// `Err(StoreError::CorruptRecord)` on any truncation, magic, slot, or checksum failure.
    pub fn load(
        &self,
        id: SaveIdentity,
        namespace: ModNamespace,
    ) -> Result<Option<Vec<u8>>, StoreError> {
        self.load_named(id, namespace, "state")
    }

    /// Loads a named checksummed sidecar record for `(id, namespace, record_name)`.
    pub fn load_named(
        &self,
        id: SaveIdentity,
        namespace: ModNamespace,
        record_name: &str,
    ) -> Result<Option<Vec<u8>>, StoreError> {
        read_record(&self.record_path(namespace, id.slot, record_name), id.slot)
    }

    /// Loads the record of an app that is none of our mods.
    pub fn load_app(
        &self,
        id: SaveIdentity,
        folder: &str,
        record_name: &str,
    ) -> Result<Option<Vec<u8>>, StoreError> {
        read_record(&self.app_record_path(folder, id.slot, record_name), id.slot)
    }

    /// Atomically writes the record of an app that is none of our mods.
    pub fn commit_app(
        &self,
        id: SaveIdentity,
        folder: &str,
        record_name: &str,
        payload: &[u8],
    ) -> Result<(), StoreError> {
        write_record(&self.app_record_path(folder, id.slot, record_name), id, payload)
    }

    /// Atomically writes and fsyncs a checksummed sidecar record for `(id, namespace)`.
    /// Refuses the write if `id != active_id`.
    pub fn commit(
        &self,
        id: SaveIdentity,
        active_id: SaveIdentity,
        namespace: ModNamespace,
        payload: &[u8],
    ) -> Result<(), StoreError> {
        self.commit_named(id, active_id, namespace, "state", payload)
    }

    /// Atomically writes a named checksummed sidecar record for `(id, namespace, record_name)`.
    pub fn commit_named(
        &self,
        id: SaveIdentity,
        active_id: SaveIdentity,
        namespace: ModNamespace,
        record_name: &str,
        payload: &[u8],
    ) -> Result<(), StoreError> {
        if id != active_id {
            return Err(StoreError::StaleGeneration {
                expected: id,
                actual: active_id,
            });
        }
        write_record(&self.record_path(namespace, id.slot, record_name), id, payload)
    }
}

fn read_record(path: &Path, slot: u64) -> Result<Option<Vec<u8>>, StoreError> {
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read(path).map_err(|e| StoreError::Io(e.to_string()))?;
    decode_envelope(&raw, slot).map(Some)
}

/// Writes a checksummed record to a temporary file, syncs it and renames it into place.
fn write_record(path: &Path, id: SaveIdentity, payload: &[u8]) -> Result<(), StoreError> {
    if payload.len() > SAVE_BLOB_MAX_BYTES {
        return Err(StoreError::PayloadTooLarge);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| StoreError::Io(e.to_string()))?;
    }

    let encoded = encode_envelope(id, payload);
    let tmp_path = path.with_extension(format!("bin.tmp.{}", std::process::id()));
    {
        let mut file = File::create(&tmp_path).map_err(|e| StoreError::Io(e.to_string()))?;
        file.write_all(&encoded)
            .map_err(|e| StoreError::Io(e.to_string()))?;
        file.sync_all()
            .map_err(|e| StoreError::Io(e.to_string()))?;
    }
    fs::rename(&tmp_path, path).map_err(|e| StoreError::Io(e.to_string()))
}

fn encode_envelope(id: SaveIdentity, payload: &[u8]) -> Vec<u8> {
    let checksum = fnv1a64(payload);
    let mut out = Vec::with_capacity(RECORD_HEADER_LEN + payload.len());
    out.extend_from_slice(&RECORD_MAGIC);
    out.extend_from_slice(&RECORD_VERSION.to_le_bytes());
    out.extend_from_slice(&id.slot.to_le_bytes());
    out.extend_from_slice(&id.generation.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&checksum.to_le_bytes());
    out.extend_from_slice(payload);
    out
}

fn decode_envelope(raw: &[u8], expected_slot: u64) -> Result<Vec<u8>, StoreError> {
    if raw.len() < RECORD_HEADER_LEN {
        return Err(StoreError::CorruptRecord);
    }
    if raw[0..8] != RECORD_MAGIC {
        return Err(StoreError::CorruptRecord);
    }
    let version = u32::from_le_bytes(raw[8..12].try_into().unwrap());
    if version != RECORD_VERSION {
        return Err(StoreError::CorruptRecord);
    }
    let slot = u64::from_le_bytes(raw[12..20].try_into().unwrap());
    if slot != expected_slot {
        return Err(StoreError::CorruptRecord);
    }
    let len = u32::from_le_bytes(raw[28..32].try_into().unwrap()) as usize;
    let stored_checksum = u64::from_le_bytes(raw[32..40].try_into().unwrap());
    let payload = raw.get(RECORD_HEADER_LEN..).ok_or(StoreError::CorruptRecord)?;
    if payload.len() != len {
        return Err(StoreError::CorruptRecord);
    }
    if fnv1a64(payload) != stored_checksum {
        return Err(StoreError::CorruptRecord);
    }
    Ok(payload.to_vec())
}
