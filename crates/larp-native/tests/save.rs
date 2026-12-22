use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use larp_native::save::{
    validate_blob_name, xgamesave, SaveIdentity, SaveIdentityTracker, SidecarStore, StoreError,
    StoryBlobLedger,
};
use larp_native::ui::ModNamespace;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_store_dir(tag: &str) -> PathBuf {
    let n = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "larp_native_save_test_{tag}_{}_{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn sidecar_store_isolates_slots_namespaces_and_rejects_corruption_or_stale_generation() {
    let root = temp_store_dir("slots");
    let store = SidecarStore::new(&root);

    let slot_a = SaveIdentity {
        slot: SaveIdentity::slot_from_container("SARC0001").unwrap(),
        generation: 1,
    };
    let slot_b = SaveIdentity {
        slot: SaveIdentity::slot_from_container("SARC0002").unwrap(),
        generation: 2,
    };
    assert_ne!(slot_a.slot, slot_b.slot);

    // Commit to Slot A for Homes and WalkInDealers independently.
    store
        .commit(slot_a, slot_a, ModNamespace::Homes, b"home-owned-1")
        .unwrap();
    store
        .commit(slot_a, slot_a, ModNamespace::WalkInDealers, b"car-1")
        .unwrap();

    // Slot B must not see Slot A's ownership.
    assert_eq!(store.load(slot_b, ModNamespace::Homes).unwrap(), None);
    assert_eq!(
        store.load(slot_a, ModNamespace::Homes).unwrap().as_deref(),
        Some(&b"home-owned-1"[..])
    );
    assert_eq!(
        store
            .load(slot_a, ModNamespace::WalkInDealers)
            .unwrap()
            .as_deref(),
        Some(&b"car-1"[..])
    );

    // Stale generation write is refused.
    let stale_a = SaveIdentity {
        slot: slot_a.slot,
        generation: 1,
    };
    let newer_a = SaveIdentity {
        slot: slot_a.slot,
        generation: 2,
    };
    assert_eq!(
        store.commit(stale_a, newer_a, ModNamespace::Homes, b"stale"),
        Err(StoreError::StaleGeneration {
            expected: stale_a,
            actual: newer_a,
        })
    );

    // Atomic replacement updates cleanly.
    store
        .commit(newer_a, newer_a, ModNamespace::Homes, b"home-owned-2")
        .unwrap();
    assert_eq!(
        store.load(newer_a, ModNamespace::Homes).unwrap().as_deref(),
        Some(&b"home-owned-2"[..])
    );

    // Flipping a byte in the sidecar file triggers CorruptRecord.
    let file_path = store.record_path(ModNamespace::Homes, slot_a.slot, "state");
    let mut raw = fs::read(&file_path).unwrap();
    let last = raw.len() - 1;
    raw[last] ^= 0xFF;
    fs::write(&file_path, &raw).unwrap();
    assert_eq!(
        store.load(newer_a, ModNamespace::Homes),
        Err(StoreError::CorruptRecord)
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn save_tracker_and_story_blob_ledger_handle_generation_bumps_and_reserved_names() {
    assert!(!validate_blob_name(xgamesave::PRIMARY_DATA_BLOB));
    assert!(!validate_blob_name(xgamesave::PRIMARY_HEADER_BLOB));
    assert!(!validate_blob_name(""));
    assert!(validate_blob_name("larp_rent_businesses_v1"));

    let mut tracker = SaveIdentityTracker::new();
    // Before any load -> uncertain
    assert_eq!(tracker.current(), Err(StoreError::UncertainSaveState));

    // Non-story container (e.g. profile/settings) is ignored
    assert_eq!(tracker.finish_read("PROFILE_SETTINGS", 1_000), None);
    assert_eq!(tracker.current(), Err(StoreError::UncertainSaveState));

    // First load of SARC0001 -> generation 1
    let g1 = tracker.finish_read("SARC0001", 10_000).unwrap();
    assert_eq!(g1.generation, 1);

    // Title re-reads same untouched container 15s later -> same generation
    let g1_again = tracker.finish_read("SARC0001", 25_000).unwrap();
    assert_eq!(g1_again, g1);

    // While a read is in progress -> uncertain (fail closed)
    tracker.begin_read();
    assert_eq!(tracker.current(), Err(StoreError::UncertainSaveState));

    // After marking dirty, reloading SARC0001 bumps generation to 2
    let _ = tracker.finish_read("SARC0001", 26_000).unwrap();
    tracker.mark_dirty();
    let g2 = tracker.finish_read("SARC0001", 27_000).unwrap();
    assert_eq!(g2.generation, 2);

    // StoryBlobLedger separates slot payloads and blocks stale writes
    let mut ledger = StoryBlobLedger::new();
    let id1 = ledger
        .on_story_loaded("SARC0001", 1_000, BTreeMap::new())
        .unwrap();
    ledger
        .set(id1, "larp_rent_v1", b"biz_1,biz_2".to_vec())
        .unwrap();
    assert_eq!(
        ledger.get("larp_rent_v1").unwrap(),
        Some(&b"biz_1,biz_2"[..])
    );

    // Loading Slot 2 drops Slot 1's staged blobs and rejects stale writes for Slot 1.
    let id2 = ledger
        .on_story_loaded("SARC0002", 2_000, BTreeMap::new())
        .unwrap();
    assert_eq!(ledger.get("larp_rent_v1").unwrap(), None);
    assert_eq!(
        ledger.set(id1, "larp_rent_v1", b"stale".to_vec()),
        Err(StoreError::StaleGeneration {
            expected: id1,
            actual: id2,
        })
    );
}
