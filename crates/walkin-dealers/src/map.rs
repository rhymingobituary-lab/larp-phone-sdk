//! Map marker lifecycle for walk-in dealership blips.

use std::collections::BTreeMap;

use crate::catalog::{DealerCatalog, DealerId, Point};

/// Tracks created dealership blip handles so each site is marked once and cleaned up cleanly.
#[derive(Debug, Default)]
pub struct MapMarkers {
    handles: BTreeMap<DealerId, i32>,
}

impl MapMarkers {
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates blips for any dealership not yet marked on the map.
    pub fn ensure_all<FCreate>(&mut self, catalog: &DealerCatalog, mut create_blip: FCreate) -> usize
    where
        FCreate: FnMut(Point, u32) -> Option<i32>,
    {
        let mut added = 0usize;
        for dealer in catalog.dealers() {
            if self.handles.contains_key(&dealer.id) {
                continue;
            }
            if let Some(handle) = create_blip(dealer.center, dealer.blip_sprite) {
                self.handles.insert(dealer.id, handle);
                added += 1;
            }
        }
        added
    }

    /// Removes all created blips (e.g., on shutdown or save reload).
    pub fn clear<FRemove>(&mut self, mut remove_blip: FRemove) -> usize
    where
        FRemove: FnMut(i32),
    {
        let count = self.handles.len();
        for (_, handle) in std::mem::take(&mut self.handles) {
            remove_blip(handle);
        }
        count
    }

    pub fn count(&self) -> usize {
        self.handles.len()
    }
}
