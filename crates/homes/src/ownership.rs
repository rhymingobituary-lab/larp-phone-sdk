//! Per-character home & garage ownership with atomic sidecar persistence and payment safety.

use std::collections::BTreeMap;

use larp_native::money::{MoneyError, MoneyJournal, ReconcileDecision, TxKind};
use larp_native::save::{SaveIdentity, SidecarStore, StoreError};
use larp_native::ui::ModNamespace;

use crate::catalog::{GarageId, HomeId, PropertyCatalog, PropertyRef};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnershipError {
    UnknownProperty,
    AlreadyOwned,
    NotOwned,
    PriceChanged { expected: u64, actual: u64 },
    Money(MoneyError),
    Store(StoreError),
    BankRefused,
    NeedsManualReview,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedRecord {
    pub property: PropertyRef,
    pub character_id: u32,
    pub paid_price: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ownership {
    records: BTreeMap<PropertyRef, OwnedRecord>,
}

impl Ownership {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_owned(&self, prop: PropertyRef) -> bool {
        self.records.contains_key(&prop)
    }

    pub fn records(&self) -> impl Iterator<Item = &OwnedRecord> {
        self.records.values()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn buy<FDebit>(
        &mut self,
        prop: PropertyRef,
        character_id: u32,
        expected_price: u64,
        save_id: SaveIdentity,
        journal: &mut MoneyJournal,
        character_balance: u64,
        mission_active: bool,
        execute_debit: FDebit,
    ) -> Result<u64, OwnershipError>
    where
        FDebit: FnOnce(u64) -> Option<u64>,
    {
        if self.records.contains_key(&prop) {
            return Err(OwnershipError::AlreadyOwned);
        }
        let actual_price = PropertyCatalog::price(prop).ok_or(OwnershipError::UnknownProperty)?;
        if actual_price != expected_price {
            return Err(OwnershipError::PriceChanged {
                expected: expected_price,
                actual: actual_price,
            });
        }

        let tag = match prop {
            PropertyRef::Home(HomeId(id)) => format!("home:{id}"),
            PropertyRef::Garage(GarageId(id)) => format!("garage:{id}"),
        };
        let tx = journal
            .begin(
                save_id,
                TxKind::Debit { amount: actual_price },
                character_balance,
                mission_active,
                tag,
            )
            .map_err(OwnershipError::Money)?;

        let Some(after) = execute_debit(actual_price) else {
            journal.abort(tx.tx_id);
            return Err(OwnershipError::BankRefused);
        };
        let decision = journal
            .finish(tx.tx_id, save_id, after)
            .map_err(OwnershipError::Money)?;
        match decision {
            ReconcileDecision::ConfirmedCommitted { .. } => {
                self.records.insert(
                    prop,
                    OwnedRecord {
                        property: prop,
                        character_id,
                        paid_price: actual_price,
                    },
                );
                Ok(actual_price)
            }
            ReconcileDecision::ConfirmedAborted { .. } => Err(OwnershipError::BankRefused),
            ReconcileDecision::NeedsManualReview { .. } => Err(OwnershipError::NeedsManualReview),
            ReconcileDecision::NoPending => Err(OwnershipError::BankRefused),
        }
    }

    pub fn sell<FCredit>(
        &mut self,
        prop: PropertyRef,
        save_id: SaveIdentity,
        journal: &mut MoneyJournal,
        character_balance: u64,
        mission_active: bool,
        execute_credit: FCredit,
    ) -> Result<u64, OwnershipError>
    where
        FCredit: FnOnce(u64) -> Option<u64>,
    {
        let rec = self.records.get(&prop).ok_or(OwnershipError::NotOwned)?.clone();
        let refund = (rec.paid_price * 70 / 100).max(1);
        let tx = journal
            .begin(
                save_id,
                TxKind::Credit { amount: refund },
                character_balance,
                mission_active,
                "home:sell",
            )
            .map_err(OwnershipError::Money)?;
        let Some(after) = execute_credit(refund) else {
            journal.abort(tx.tx_id);
            return Err(OwnershipError::BankRefused);
        };
        let decision = journal
            .finish(tx.tx_id, save_id, after)
            .map_err(OwnershipError::Money)?;
        match decision {
            ReconcileDecision::ConfirmedCommitted { .. } => {
                self.records.remove(&prop);
                Ok(refund)
            }
            ReconcileDecision::ConfirmedAborted { .. } => Err(OwnershipError::BankRefused),
            ReconcileDecision::NeedsManualReview { .. } => Err(OwnershipError::NeedsManualReview),
            ReconcileDecision::NoPending => Err(OwnershipError::BankRefused),
        }
    }

    pub fn save(
        &self,
        store: &SidecarStore,
        id: SaveIdentity,
        active_id: SaveIdentity,
    ) -> Result<(), OwnershipError> {
        let mut out = Vec::with_capacity(12 + self.records.len() * 15);
        out.extend_from_slice(b"HOME0001");
        out.extend_from_slice(&(self.records.len() as u32).to_le_bytes());
        for rec in self.records.values() {
            let (kind, raw_id) = match rec.property {
                PropertyRef::Home(HomeId(n)) => (0u8, n),
                PropertyRef::Garage(GarageId(n)) => (1u8, n),
            };
            out.push(kind);
            out.extend_from_slice(&raw_id.to_le_bytes());
            out.extend_from_slice(&rec.character_id.to_le_bytes());
            out.extend_from_slice(&rec.paid_price.to_le_bytes());
        }
        store
            .commit_named(id, active_id, ModNamespace::Homes, "ownership", &out)
            .map_err(OwnershipError::Store)
    }

    pub fn load(store: &SidecarStore, id: SaveIdentity) -> Result<Self, OwnershipError> {
        let Some(raw) = store
            .load_named(id, ModNamespace::Homes, "ownership")
            .map_err(OwnershipError::Store)?
        else {
            return Ok(Self::new());
        };
        if raw.len() < 12 || &raw[0..8] != b"HOME0001" {
            return Err(OwnershipError::Store(StoreError::CorruptRecord));
        }
        let count = u32::from_le_bytes(raw[8..12].try_into().unwrap()) as usize;
        if raw.len() != 12 + count * 15 {
            return Err(OwnershipError::Store(StoreError::CorruptRecord));
        }
        let mut records = BTreeMap::new();
        for i in 0..count {
            let o = 12 + i * 15;
            let raw_id = u16::from_le_bytes(raw[o + 1..o + 3].try_into().unwrap());
            let property = match raw[o] {
                0 => PropertyRef::Home(HomeId(raw_id)),
                1 => PropertyRef::Garage(GarageId(raw_id)),
                _ => return Err(OwnershipError::Store(StoreError::CorruptRecord)),
            };
            let character_id = u32::from_le_bytes(raw[o + 3..o + 7].try_into().unwrap());
            let paid_price = u64::from_le_bytes(raw[o + 7..o + 15].try_into().unwrap());
            records.insert(
                property,
                OwnedRecord {
                    property,
                    character_id,
                    paid_price,
                },
            );
        }
        Ok(Self { records })
    }
}
