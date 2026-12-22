//! Map markers for owned homes and garages.

use std::collections::BTreeMap;

use crate::catalog::{Point, PropertyCatalog, PropertyRef};
use crate::ownership::Ownership;

#[derive(Debug, Default)]
pub struct HomeMapPins {
    pins: BTreeMap<PropertyRef, i32>,
}

impl HomeMapPins {
    pub fn sync<FCreate>(&mut self, ownership: &Ownership, mut create_pin: FCreate) -> usize
    where
        FCreate: FnMut(Point) -> Option<i32>,
    {
        let mut added = 0usize;
        for rec in ownership.records() {
            if let std::collections::btree_map::Entry::Vacant(slot) = self.pins.entry(rec.property) {
                let pos = match rec.property {
                    PropertyRef::Home(id) => PropertyCatalog::home(id).map(|h| h.entry),
                    PropertyRef::Garage(id) => PropertyCatalog::garage(id).map(|g| g.entry),
                };
                if let Some(p) = pos {
                    if let Some(handle) = create_pin(p) {
                        slot.insert(handle);
                        added += 1;
                    }
                }
            }
        }
        added
    }

    pub fn count(&self) -> usize {
        self.pins.len()
    }
}
