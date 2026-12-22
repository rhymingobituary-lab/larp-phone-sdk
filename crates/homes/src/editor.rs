//! Indoor/outdoor furniture editor with budget limits, duplicate prevention,
//! idempotent interior re-entry, and mission/cutscene/ped cleanup.

use std::collections::{BTreeMap, HashSet};

use crate::catalog::furniture::FurnitureCatalog;
use crate::catalog::{HomeId, Point, PropertyCatalog};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjectId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub pos: Point,
    pub yaw_deg: f32,
    pub outdoor: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlacedObject {
    pub id: ObjectId,
    pub home_id: HomeId,
    pub model_hash: u64,
    pub transform: Transform,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerState {
    pub in_mission: bool,
    pub in_cutscene: bool,
    pub is_protagonist: bool,
}

impl PlayerState {
    pub const fn can_edit(self) -> bool {
        !self.in_mission && !self.in_cutscene && self.is_protagonist
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditorError {
    NotAllowedInCurrentState,
    UnknownHome,
    UnknownFurnitureModel,
    DuplicateObjectId(ObjectId),
    ObjectNotFound(ObjectId),
    BudgetExceeded { max: u16 },
    PlacementDisallowedForZone,
    OutOfBounds,
}

#[derive(Debug, Clone, Default)]
pub struct Editor {
    active_session: bool,
    preview_prop_active: bool,
    placed: BTreeMap<ObjectId, PlacedObject>,
    spawned_handles: BTreeMap<ObjectId, i32>,
}

impl Editor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open_session(&mut self, state: PlayerState) -> Result<(), EditorError> {
        if !state.can_edit() {
            return Err(EditorError::NotAllowedInCurrentState);
        }
        self.active_session = true;
        self.preview_prop_active = true;
        Ok(())
    }

    /// Stops the editor and signals cleanup of temporary preview props whenever the player
    /// enters a mission, cutscene, or switches to a non-protagonist ped.
    pub fn enforce_player_state(&mut self, state: PlayerState) -> bool {
        if !state.can_edit() && (self.active_session || self.preview_prop_active) {
            self.active_session = false;
            self.preview_prop_active = false;
            return true; // caller should delete temporary preview prop
        }
        false
    }

    pub fn is_session_active(&self) -> bool {
        self.active_session
    }

    pub fn place(
        &mut self,
        catalog: &FurnitureCatalog,
        home_id: HomeId,
        id: ObjectId,
        model_hash: u64,
        transform: Transform,
        state: PlayerState,
    ) -> Result<(), EditorError> {
        if !state.can_edit() {
            return Err(EditorError::NotAllowedInCurrentState);
        }
        if self.placed.contains_key(&id) {
            return Err(EditorError::DuplicateObjectId(id));
        }
        let home = PropertyCatalog::home(home_id).ok_or(EditorError::UnknownHome)?;
        let item = catalog
            .by_hash(model_hash)
            .ok_or(EditorError::UnknownFurnitureModel)?;

        let current_for_home = self.placed.values().filter(|o| o.home_id == home_id).count();
        if current_for_home >= usize::from(home.furniture_budget) {
            return Err(EditorError::BudgetExceeded {
                max: home.furniture_budget,
            });
        }

        validate_zone(home, item.indoor_allowed, item.outdoor_allowed, transform)?;
        self.placed.insert(
            id,
            PlacedObject {
                id,
                home_id,
                model_hash,
                transform,
            },
        );
        Ok(())
    }

    pub fn move_and_rotate(
        &mut self,
        catalog: &FurnitureCatalog,
        id: ObjectId,
        transform: Transform,
        state: PlayerState,
    ) -> Result<(), EditorError> {
        if !state.can_edit() {
            return Err(EditorError::NotAllowedInCurrentState);
        }
        let obj = self
            .placed
            .get_mut(&id)
            .ok_or(EditorError::ObjectNotFound(id))?;
        let home = PropertyCatalog::home(obj.home_id).ok_or(EditorError::UnknownHome)?;
        let item = catalog
            .by_hash(obj.model_hash)
            .ok_or(EditorError::UnknownFurnitureModel)?;
        validate_zone(home, item.indoor_allowed, item.outdoor_allowed, transform)?;
        obj.transform = transform;
        Ok(())
    }

    pub fn remove(&mut self, id: ObjectId, state: PlayerState) -> Result<PlacedObject, EditorError> {
        if !state.can_edit() {
            return Err(EditorError::NotAllowedInCurrentState);
        }
        self.spawned_handles.remove(&id);
        self.placed
            .remove(&id)
            .ok_or(EditorError::ObjectNotFound(id))
    }

    /// Reconciles world prop spawning on interior re-entry so saved furniture is NEVER
    /// duplicated across repeated visits.
    pub fn sync_interior_props<FSpawn>(
        &mut self,
        home_id: HomeId,
        mut spawn_prop: FSpawn,
    ) -> usize
    where
        FSpawn: FnMut(&PlacedObject) -> Option<i32>,
    {
        let mut newly_spawned = 0usize;
        let ids: Vec<ObjectId> = self
            .placed
            .values()
            .filter(|o| o.home_id == home_id)
            .map(|o| o.id)
            .collect();
        for id in ids {
            if self.spawned_handles.contains_key(&id) {
                continue;
            }
            if let Some(obj) = self.placed.get(&id) {
                if let Some(handle) = spawn_prop(obj) {
                    self.spawned_handles.insert(id, handle);
                    newly_spawned += 1;
                }
            }
        }
        newly_spawned
    }

    pub fn despawn_interior_props<FDelete>(&mut self, home_id: HomeId, mut delete_prop: FDelete)
    where
        FDelete: FnMut(i32),
    {
        let ids: HashSet<ObjectId> = self
            .placed
            .values()
            .filter(|o| o.home_id == home_id)
            .map(|o| o.id)
            .collect();
        for id in ids {
            if let Some(handle) = self.spawned_handles.remove(&id) {
                delete_prop(handle);
            }
        }
    }

    pub fn placed_count(&self, home_id: HomeId) -> usize {
        self.placed.values().filter(|o| o.home_id == home_id).count()
    }
}

fn validate_zone(
    home: &crate::catalog::homes::HomeSpec,
    indoor_allowed: bool,
    outdoor_allowed: bool,
    transform: Transform,
) -> Result<(), EditorError> {
    let dist = transform.pos.distance_to(home.entry);
    if transform.outdoor {
        if !home.has_yard || !outdoor_allowed {
            return Err(EditorError::PlacementDisallowedForZone);
        }
        if dist > home.yard_radius_m {
            return Err(EditorError::OutOfBounds);
        }
    } else {
        if !indoor_allowed {
            return Err(EditorError::PlacementDisallowedForZone);
        }
        if dist > home.interior_radius_m {
            return Err(EditorError::OutOfBounds);
        }
    }
    Ok(())
}
