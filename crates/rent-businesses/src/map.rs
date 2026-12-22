//! Map pin management for owned properties and active gang takeovers/hideouts.

use std::collections::BTreeMap;

use crate::catalog::{Catalog, Point, PropertyId};
use crate::ledger::Ledger;

#[derive(Debug, Default)]
pub struct PropertyMapPins {
    owned_pins: BTreeMap<PropertyId, i32>,
    hideout_pin: Option<i32>,
}

impl PropertyMapPins {
    pub fn new() -> Self {
        Self::default()
    }

    /// Synchronizes map blips with the currently owned property set.
    pub fn sync_owned<FCreate, FRemove>(
        &mut self,
        catalog: &Catalog,
        ledger: &Ledger,
        mut create_pin: FCreate,
        mut remove_pin: FRemove,
    ) where
        FCreate: FnMut(Point) -> Option<i32>,
        FRemove: FnMut(i32),
    {
        let owned = ledger.owned_ids();
        let to_remove: Vec<PropertyId> = self
            .owned_pins
            .keys()
            .copied()
            .filter(|id| !owned.contains(id))
            .collect();
        for id in to_remove {
            if let Some(handle) = self.owned_pins.remove(&id) {
                remove_pin(handle);
            }
        }
        for id in owned {
            if let std::collections::btree_map::Entry::Vacant(slot) = self.owned_pins.entry(id) {
                if let Some(entry) = catalog.get(id) {
                    if let Some(handle) = create_pin(entry.position) {
                        slot.insert(handle);
                    }
                }
            }
        }
    }

    pub fn set_hideout_pin(&mut self, handle: Option<i32>) {
        self.hideout_pin = handle;
    }

    pub fn owned_count(&self) -> usize {
        self.owned_pins.len()
    }
}
