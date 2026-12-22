//! Garage parking slots (22 total spaces) with non-destructive failed delivery.

use std::collections::BTreeMap;

use crate::catalog::{GarageId, PropertyCatalog, SpaceId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParkedVehicle {
    pub vehicle_id: u64,
    pub model_hash: u64,
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParkingError {
    UnknownGarage,
    InvalidSpaceForGarage,
    SpaceOccupied(SpaceId),
    SpaceEmpty(SpaceId),
    DeliveryFailed,
}

#[derive(Debug, Clone, Default)]
pub struct Parking {
    spaces: BTreeMap<SpaceId, ParkedVehicle>,
}

impl Parking {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reserve(
        &mut self,
        garage_id: GarageId,
        space: SpaceId,
        vehicle: ParkedVehicle,
    ) -> Result<(), ParkingError> {
        let g = PropertyCatalog::garage(garage_id).ok_or(ParkingError::UnknownGarage)?;
        if !g.space_ids().contains(&space) {
            return Err(ParkingError::InvalidSpaceForGarage);
        }
        if self.spaces.contains_key(&space) {
            return Err(ParkingError::SpaceOccupied(space));
        }
        self.spaces.insert(space, vehicle);
        Ok(())
    }

    /// Delivers a parked vehicle to the player. If spawning fails or the garage is unloaded,
    /// the stored vehicle record is NEVER deleted!
    pub fn deliver<FSpawn>(
        &self,
        space: SpaceId,
        spawn_vehicle: FSpawn,
    ) -> Result<i32, ParkingError>
    where
        FSpawn: FnOnce(&ParkedVehicle) -> Option<i32>,
    {
        let veh = self.spaces.get(&space).ok_or(ParkingError::SpaceEmpty(space))?;
        spawn_vehicle(veh).ok_or(ParkingError::DeliveryFailed)
    }

    pub fn get(&self, space: SpaceId) -> Option<&ParkedVehicle> {
        self.spaces.get(&space)
    }

    pub fn count(&self) -> usize {
        self.spaces.len()
    }
}
