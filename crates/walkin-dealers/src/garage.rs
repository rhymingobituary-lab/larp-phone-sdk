//! Unlimited per-save persistent owned vehicle fleet (`My Garage` on the phone) for `Leonida Super Autos`.
//!
//! Backed by `larp-native`'s atomic [`SidecarStore`] so purchased vehicles are never lost on
//! save reload and never constrained by GTA VI's 3-slot vanilla shop storage cap.

use larp_native::save::{SaveIdentity, SidecarStore, StoreError};
use larp_native::ui::ModNamespace;

use crate::catalog::ModelOffer;

/// One permanently owned vehicle bought through `Leonida Super Autos`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedCar {
    pub id: u64,
    pub model_name: String,
    pub model_hash: u64,
    pub display_name: String,
    pub brand: String,
    pub paid_price: u64,
}

/// Unlimited per-save fleet of vehicles purchased from `Leonida Super Autos`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnedFleet {
    next_id: u64,
    cars: Vec<OwnedCar>,
}

impl OwnedFleet {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            cars: Vec::new(),
        }
    }

    pub fn cars(&self) -> &[OwnedCar] {
        &self.cars
    }

    pub fn is_empty(&self) -> bool {
        self.cars.is_empty()
    }

    pub fn record_purchase(&mut self, offer: ModelOffer, paid_price: u64) -> OwnedCar {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        let car = OwnedCar {
            id,
            model_name: offer.model_name.to_string(),
            model_hash: offer.model_hash,
            display_name: offer.display_name.to_string(),
            brand: offer.brand.to_string(),
            paid_price,
        };
        self.cars.push(car.clone());
        car
    }

    /// The fleet without the vehicle of this id, and that vehicle.
    pub fn without(&self, id: u64) -> Option<(Self, OwnedCar)> {
        let mut rest = self.clone();
        let at = rest.cars.iter().position(|car| car.id == id)?;
        let car = rest.cars.remove(at);
        Some((rest, car))
    }

    pub fn save(
        &self,
        store: &SidecarStore,
        save_id: SaveIdentity,
        current_save_id: SaveIdentity,
    ) -> Result<(), StoreError> {
        let payload = self.encode();
        store.commit_named(
            save_id,
            current_save_id,
            ModNamespace::WalkInDealers,
            "my_cars",
            payload.as_bytes(),
        )
    }

    pub fn load(store: &SidecarStore, save_id: SaveIdentity) -> Result<Self, StoreError> {
        let Some(bytes) = store.load_named(save_id, ModNamespace::WalkInDealers, "my_cars")? else {
            return Ok(Self::new());
        };
        let raw = std::str::from_utf8(&bytes).map_err(|_| StoreError::CorruptRecord)?;
        Self::decode(raw)
    }

    fn encode(&self) -> String {
        let mut out = format!("LSAFLEET1\nnext_id={}\n", self.next_id);
        for c in &self.cars {
            out.push_str(&format!(
                "car={}|{}|{:016x}|{}|{}|{}\n",
                c.id,
                c.model_name.replace('|', "_"),
                c.model_hash,
                c.display_name.replace('|', "_"),
                c.brand.replace('|', "_"),
                c.paid_price,
            ));
        }
        out
    }

    fn decode(raw: &str) -> Result<Self, StoreError> {
        let mut lines = raw.lines();
        if lines.next() != Some("LSAFLEET1") {
            return Err(StoreError::CorruptRecord);
        }
        let mut fleet = Self::new();
        for line in lines {
            if let Some(rest) = line.strip_prefix("next_id=") {
                fleet.next_id = rest
                    .trim()
                    .parse::<u64>()
                    .map_err(|_| StoreError::CorruptRecord)?
                    .max(1);
            } else if let Some(rest) = line.strip_prefix("car=") {
                let parts: Vec<&str> = rest.split('|').collect();
                if parts.len() != 6 {
                    return Err(StoreError::CorruptRecord);
                }
                let id = parts[0]
                    .parse::<u64>()
                    .map_err(|_| StoreError::CorruptRecord)?;
                let model_hash = u64::from_str_radix(parts[2], 16)
                    .map_err(|_| StoreError::CorruptRecord)?;
                let paid_price = parts[5]
                    .parse::<u64>()
                    .map_err(|_| StoreError::CorruptRecord)?;
                fleet.cars.push(OwnedCar {
                    id,
                    model_name: parts[1].to_string(),
                    model_hash,
                    display_name: parts[3].to_string(),
                    brand: parts[4].to_string(),
                    paid_price,
                });
                fleet.next_id = fleet.next_id.max(id.saturating_add(1));
            }
        }
        Ok(fleet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::VERIFIED_VEHICLES;

    #[test]
    fn a_vehicle_handed_back_leaves_the_others_alone() {
        let mut fleet = OwnedFleet::new();
        let ids: Vec<u64> = VERIFIED_VEHICLES.iter().take(3).map(|&o| fleet.record_purchase(o, o.price).id).collect();
        let (rest, car) = fleet.without(ids[1]).unwrap();
        assert_eq!((car.id, car.paid_price), (ids[1], VERIFIED_VEHICLES[1].price));
        assert_eq!(rest.cars().iter().map(|car| car.id).collect::<Vec<_>>(), [ids[0], ids[2]]);
        assert!(rest.without(ids[1]).is_none(), "only once");
    }

    #[test]
    fn my_garage_shows_catalog_types_for_existing_saves() {
        use crate::catalog::{VehicleClass, BOATS_AND_AIRCRAFT};
        use crate::ui::UiState;
        use larp_native::phone_ui::PhoneScreenSnapshot;

        let mut fleet = OwnedFleet::new();
        let classes = [
            (VehicleClass::Sports, "Sports"),
            (VehicleClass::Motorcycle, "Motorcycle"),
            (VehicleClass::Boat, "Boat"),
            (VehicleClass::Helicopter, "Helicopter"),
            (VehicleClass::Plane, "Plane"),
        ];
        for (class, _) in classes {
            let &offer = VERIFIED_VEHICLES.iter()
                .chain(BOATS_AND_AIRCRAFT)
                .find(|offer| offer.class == class)
                .unwrap();
            fleet.record_purchase(offer, offer.price);
        }
        let mut previous_save = fleet.encode();
        previous_save.push_str("car=400|old|deadbeef|Old model|Former Brand|100
");
        let reloaded = OwnedFleet::decode(&previous_save).unwrap();
        let panel = UiState::my_garage(reloaded.cars(), 0, None);
        let screen = PhoneScreenSnapshot::from_ui_panel(&panel, "12:00".into(), 0, vec![], 0);
        let types: Vec<_> = screen.rows.iter().map(|row| row.subtitle.as_str()).collect();
        assert_eq!(types, ["Sports", "Motorcycle", "Boat", "Helicopter", "Plane", "Unknown type"]);
        assert!(screen.rows.iter().all(|row| row.badge == "Free Delivery"));
    }

    #[test]
    fn owned_fleet_persists_unlimited_cars_across_reloads() {
        let dir = std::env::temp_dir().join(format!(
            "larp_walkin_dealers_fleet_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let store = SidecarStore::new(dir.clone());
        let save = SaveIdentity { slot: 3, generation: 1 };

        let mut fleet = OwnedFleet::new();
        for &offer in VERIFIED_VEHICLES.iter().take(5) {
            fleet.record_purchase(offer, offer.price);
        }
        assert_eq!(fleet.cars().len(), 5);
        fleet.save(&store, save, save).unwrap();

        let reloaded = OwnedFleet::load(&store, save).unwrap();
        assert_eq!(reloaded, fleet);
        assert_eq!(reloaded.cars().len(), 5);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
