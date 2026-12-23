//! SDK apps' saved records: a folder for each app, under a root of their own so that they can never
//! meet our own mods' saves. Like those, they are shared by all story saves.

use std::fs;
use std::path::PathBuf;

use larp_native::save::{fnv1a64, SaveIdentity, SidecarStore};

/// The largest record.
pub const MAX_RECORD_BYTES: usize = 64 * 1024;
/// The most records one app may keep.
pub const MAX_RECORDS: usize = 32;
const MAX_RECORD_NAME: usize = 32;

const EVERY_SAVE: SaveIdentity = SaveIdentity { slot: 1, generation: 1 };

/// The folder of the app called `name`. The readable part is cut down to safe characters; the hash of
/// the whole name keeps names apart that would be cut down alike.
pub fn app_folder(name: &str) -> String {
    let readable: String = name
        .chars()
        .take(24)
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    format!("app-{readable}-{:016x}", fnv1a64(name.as_bytes()))
}

fn is_record_name(name: &str) -> bool {
    (1..=MAX_RECORD_NAME).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// The record is there but cannot be read, or was never one that could exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreadable;

pub struct Records {
    store: SidecarStore,
}

impl Records {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { store: SidecarStore::new(root) }
    }

    pub fn save(&self, folder: &str, record: &str, data: &[u8]) -> bool {
        if !is_record_name(record) || data.len() > MAX_RECORD_BYTES {
            return false;
        }
        let path = self.store.app_record_path(folder, EVERY_SAVE.slot, record);
        if !path.exists() && self.count(folder) >= MAX_RECORDS {
            return false;
        }
        self.store.commit_app(EVERY_SAVE, folder, record, data).is_ok()
    }

    /// `Ok(None)` if there is no such record yet.
    pub fn load(&self, folder: &str, record: &str) -> Result<Option<Vec<u8>>, Unreadable> {
        if !is_record_name(record) {
            return Err(Unreadable);
        }
        self.store.load_app(EVERY_SAVE, folder, record).map_err(|_| Unreadable)
    }

    fn count(&self, folder: &str) -> usize {
        let any = self.store.app_record_path(folder, EVERY_SAVE.slot, "any");
        let Some(Ok(entries)) = any.parent().map(fs::read_dir) else {
            return 0;
        };
        entries.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "bin")).count()
    }
}
