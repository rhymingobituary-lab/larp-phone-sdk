//! Independent purchased-vehicle garage with 60% resale and non-destructive retrieval.

use larp_native::money::{MoneyError, MoneyJournal, ReconcileDecision, TxKind};
use larp_native::save::{SaveIdentity, SidecarStore, StoreError};
use larp_native::ui::ModNamespace;

use crate::showrooms::{VehicleDomain, VehicleOffer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GarageVehicleId(pub u64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredVehicle {
    pub id: GarageVehicleId,
    pub model_name: String,
    pub model_hash: u64,
    pub display_name: String,
    pub domain: VehicleDomain,
    pub purchase_price: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GarageError {
    NotFound(GarageVehicleId),
    Money(MoneyError),
    Store(StoreError),
    BankRefused,
    NeedsManualReview,
    SpawnFailed,
}

/// Separate garage record owned solely by `ModNamespace::CareerGarage`.
#[derive(Debug, Clone, Default)]
pub struct Garage {
    next_id: u64,
    vehicles: Vec<StoredVehicle>,
}

impl Garage {
    pub const fn new() -> Self {
        Self {
            next_id: 1,
            vehicles: Vec::new(),
        }
    }

    pub fn vehicles(&self) -> &[StoredVehicle] {
        &self.vehicles
    }

    /// Purchases a vehicle from a showroom or water/air menu via `MoneyJournal` and stores it.
    pub fn purchase<FDebit>(
        &mut self,
        journal: &mut MoneyJournal,
        save_id: SaveIdentity,
        offer: VehicleOffer,
        current_balance: u64,
        mission_active: bool,
        execute_debit: FDebit,
    ) -> Result<StoredVehicle, GarageError>
    where
        FDebit: FnOnce(u64) -> Option<u64>,
    {
        let tx = journal
            .begin(
                save_id,
                TxKind::Debit { amount: offer.price },
                current_balance,
                mission_active,
                format!("career:buy:{}", offer.model_name),
            )
            .map_err(GarageError::Money)?;

        let Some(after) = execute_debit(offer.price) else {
            journal.abort(tx.tx_id);
            return Err(GarageError::BankRefused);
        };
        let decision = journal
            .finish(tx.tx_id, save_id, after)
            .map_err(GarageError::Money)?;
        match decision {
            ReconcileDecision::ConfirmedCommitted { .. } => {
                let id = GarageVehicleId(self.next_id);
                self.next_id = self.next_id.saturating_add(1);
                let stored = StoredVehicle {
                    id,
                    model_name: offer.model_name.to_string(),
                    model_hash: offer.model_hash,
                    display_name: offer.display_name.to_string(),
                    domain: offer.domain,
                    purchase_price: offer.price,
                };
                self.vehicles.push(stored.clone());
                Ok(stored)
            }
            ReconcileDecision::ConfirmedAborted { .. } => Err(GarageError::BankRefused),
            ReconcileDecision::NeedsManualReview { .. } => Err(GarageError::NeedsManualReview),
            ReconcileDecision::NoPending => Err(GarageError::BankRefused),
        }
    }

    /// Retrieves (spawns stock) a stored vehicle. If spawning fails, the stored garage record
    /// is ALWAYS preserved intact!
    pub fn retrieve<FSpawn>(
        &self,
        id: GarageVehicleId,
        spawn_vehicle: FSpawn,
    ) -> Result<i32, GarageError>
    where
        FSpawn: FnOnce(u64) -> Option<i32>,
    {
        let veh = self
            .vehicles
            .iter()
            .find(|v| v.id == id)
            .ok_or(GarageError::NotFound(id))?;
        spawn_vehicle(veh.model_hash).ok_or(GarageError::SpawnFailed)
    }

    /// Sells a stored vehicle for 60% of its recorded purchase price via `MoneyJournal`.
    pub fn sell<FCredit>(
        &mut self,
        journal: &mut MoneyJournal,
        save_id: SaveIdentity,
        id: GarageVehicleId,
        current_balance: u64,
        mission_active: bool,
        execute_credit: FCredit,
    ) -> Result<u64, GarageError>
    where
        FCredit: FnOnce(u64) -> Option<u64>,
    {
        let idx = self
            .vehicles
            .iter()
            .position(|v| v.id == id)
            .ok_or(GarageError::NotFound(id))?;
        let refund = ((self.vehicles[idx].purchase_price * 60) / 100).max(1);

        let tx = journal
            .begin(
                save_id,
                TxKind::Credit { amount: refund },
                current_balance,
                mission_active,
                format!("career:sell:{}", id.0),
            )
            .map_err(GarageError::Money)?;

        let Some(after) = execute_credit(refund) else {
            journal.abort(tx.tx_id);
            return Err(GarageError::BankRefused);
        };
        let decision = journal
            .finish(tx.tx_id, save_id, after)
            .map_err(GarageError::Money)?;
        match decision {
            ReconcileDecision::ConfirmedCommitted { .. } => {
                self.vehicles.remove(idx);
                Ok(refund)
            }
            ReconcileDecision::ConfirmedAborted { .. } => Err(GarageError::BankRefused),
            ReconcileDecision::NeedsManualReview { .. } => Err(GarageError::NeedsManualReview),
            ReconcileDecision::NoPending => Err(GarageError::BankRefused),
        }
    }

    pub fn save(
        &self,
        store: &SidecarStore,
        id: SaveIdentity,
        active_id: SaveIdentity,
    ) -> Result<(), GarageError> {
        let mut out = Vec::new();
        out.extend_from_slice(b"GARG0001");
        out.extend_from_slice(&self.next_id.to_le_bytes());
        out.extend_from_slice(&(self.vehicles.len() as u32).to_le_bytes());
        for v in &self.vehicles {
            out.extend_from_slice(&v.id.0.to_le_bytes());
            out.extend_from_slice(&v.model_hash.to_le_bytes());
            out.extend_from_slice(&v.purchase_price.to_le_bytes());
            let dom = match v.domain {
                VehicleDomain::Car => 0u8,
                VehicleDomain::Boat => 1u8,
                VehicleDomain::Helicopter => 2u8,
                VehicleDomain::Plane => 3u8,
            };
            out.push(dom);
            let m = v.model_name.as_bytes();
            out.extend_from_slice(&(m.len() as u16).to_le_bytes());
            out.extend_from_slice(m);
            let d = v.display_name.as_bytes();
            out.extend_from_slice(&(d.len() as u16).to_le_bytes());
            out.extend_from_slice(d);
        }
        store
            .commit_named(id, active_id, ModNamespace::CareerGarage, "garage", &out)
            .map_err(GarageError::Store)
    }

    pub fn load(store: &SidecarStore, id: SaveIdentity) -> Result<Self, GarageError> {
        let Some(raw) = store
            .load_named(id, ModNamespace::CareerGarage, "garage")
            .map_err(GarageError::Store)?
        else {
            return Ok(Self::new());
        };
        if raw.len() < 20 || &raw[0..8] != b"GARG0001" {
            return Err(GarageError::Store(StoreError::CorruptRecord));
        }
        let mut pos = 8usize;
        let read = |p: &mut usize, n: usize| -> Result<&[u8], GarageError> {
            let s = raw
                .get(*p..*p + n)
                .ok_or(GarageError::Store(StoreError::CorruptRecord))?;
            *p += n;
            Ok(s)
        };
        let next_id = u64::from_le_bytes(read(&mut pos, 8)?.try_into().unwrap());
        let count = u32::from_le_bytes(read(&mut pos, 4)?.try_into().unwrap()) as usize;
        let mut vehicles = Vec::with_capacity(count.min(512));
        for _ in 0..count {
            let vid = GarageVehicleId(u64::from_le_bytes(read(&mut pos, 8)?.try_into().unwrap()));
            let model_hash = u64::from_le_bytes(read(&mut pos, 8)?.try_into().unwrap());
            let purchase_price = u64::from_le_bytes(read(&mut pos, 8)?.try_into().unwrap());
            let domain = match read(&mut pos, 1)?[0] {
                0 => VehicleDomain::Car,
                1 => VehicleDomain::Boat,
                2 => VehicleDomain::Helicopter,
                3 => VehicleDomain::Plane,
                _ => return Err(GarageError::Store(StoreError::CorruptRecord)),
            };
            let mlen = u16::from_le_bytes(read(&mut pos, 2)?.try_into().unwrap()) as usize;
            let model_name = std::str::from_utf8(read(&mut pos, mlen)?)
                .map_err(|_| GarageError::Store(StoreError::CorruptRecord))?
                .to_string();
            let dlen = u16::from_le_bytes(read(&mut pos, 2)?.try_into().unwrap()) as usize;
            let display_name = std::str::from_utf8(read(&mut pos, dlen)?)
                .map_err(|_| GarageError::Store(StoreError::CorruptRecord))?
                .to_string();
            vehicles.push(StoredVehicle {
                id: vid,
                model_name,
                model_hash,
                display_name,
                domain,
                purchase_price,
            });
        }
        Ok(Self { next_id, vehicles })
    }
}
