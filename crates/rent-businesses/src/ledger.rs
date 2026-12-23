//! Per-story-save property ownership ledger with half-price sales and compact blob encoding.

use std::collections::{BTreeMap, HashSet};

use larp_native::money::{MoneyError, MoneyJournal, ReconcileDecision, TxKind};
use larp_native::save::{SaveIdentity, StoreError, StoryBlobLedger};

use crate::catalog::{Catalog, PropertyId};

/// Custom story-save blob name inside `SARC*` containers (never overwrites `Save Game Data`).
pub const STORY_BLOB_NAME: &str = "larp_rent_businesses_v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedProperty {
    pub id: PropertyId,
    pub purchase_price: u64,
    pub total_rent_collected: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerError {
    UnknownProperty(PropertyId),
    AlreadyOwned(PropertyId),
    NotOwned(PropertyId),
    Money(MoneyError),
    Store(StoreError),
    BankRefused,
    NeedsManualReview,
    CorruptPayload,
}

/// Story-save-bound ownership ledger.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ledger {
    owned: BTreeMap<PropertyId, OwnedProperty>,
    last_paid_day: Option<u32>,
}

impl Ledger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_owned(&self, id: PropertyId) -> bool {
        self.owned.contains_key(&id)
    }

    pub fn owned_ids(&self) -> HashSet<PropertyId> {
        self.owned.keys().copied().collect()
    }

    pub fn owned_list(&self) -> Vec<&OwnedProperty> {
        self.owned.values().collect()
    }

    pub fn last_paid_day(&self) -> Option<u32> {
        self.last_paid_day
    }

    pub fn set_last_paid_day(&mut self, day: u32) {
        self.last_paid_day = Some(day);
    }

    pub fn record_rent_paid(&mut self, id: PropertyId, amount: u64) {
        if let Some(prop) = self.owned.get_mut(&id) {
            prop.total_rent_collected = prop.total_rent_collected.saturating_add(amount);
        }
    }

    /// Purchases a property transactionally via `MoneyJournal`.
    #[allow(clippy::too_many_arguments)]
    pub fn buy<FDebit>(
        &mut self,
        catalog: &Catalog,
        journal: &mut MoneyJournal,
        save_id: SaveIdentity,
        id: PropertyId,
        current_balance: u64,
        mission_active: bool,
        execute_debit: FDebit,
    ) -> Result<u64, LedgerError>
    where
        FDebit: FnOnce(u64) -> Option<u64>,
    {
        if self.owned.contains_key(&id) {
            return Err(LedgerError::AlreadyOwned(id));
        }
        let prop = catalog.get_listing(id).ok_or(LedgerError::UnknownProperty(id))?;
        let tx = journal
            .begin(
                save_id,
                TxKind::Debit { amount: prop.price },
                current_balance,
                mission_active,
                format!("rent:buy:{}", id.0),
            )
            .map_err(LedgerError::Money)?;

        let Some(after) = execute_debit(prop.price) else {
            journal.abort(tx.tx_id);
            return Err(LedgerError::BankRefused);
        };
        let decision = journal
            .finish(tx.tx_id, save_id, after)
            .map_err(LedgerError::Money)?;
        match decision {
            ReconcileDecision::ConfirmedCommitted { .. } => {
                self.owned.insert(
                    id,
                    OwnedProperty {
                        id,
                        purchase_price: prop.price,
                        total_rent_collected: 0,
                    },
                );
                Ok(prop.price)
            }
            ReconcileDecision::ConfirmedAborted { .. } => Err(LedgerError::BankRefused),
            ReconcileDecision::NeedsManualReview { .. } => Err(LedgerError::NeedsManualReview),
            ReconcileDecision::NoPending => Err(LedgerError::BankRefused),
        }
    }

    /// Sells an owned property for 50% of its recorded purchase price via `MoneyJournal`.
    pub fn sell<FCredit>(
        &mut self,
        journal: &mut MoneyJournal,
        save_id: SaveIdentity,
        id: PropertyId,
        current_balance: u64,
        mission_active: bool,
        execute_credit: FCredit,
    ) -> Result<u64, LedgerError>
    where
        FCredit: FnOnce(u64) -> Option<u64>,
    {
        let existing = self.owned.get(&id).ok_or(LedgerError::NotOwned(id))?.clone();
        let refund = (existing.purchase_price / 2).max(1);

        let tx = journal
            .begin(
                save_id,
                TxKind::Credit { amount: refund },
                current_balance,
                mission_active,
                format!("rent:sell:{}", id.0),
            )
            .map_err(LedgerError::Money)?;

        let Some(after) = execute_credit(refund) else {
            journal.abort(tx.tx_id);
            return Err(LedgerError::BankRefused);
        };
        let decision = journal
            .finish(tx.tx_id, save_id, after)
            .map_err(LedgerError::Money)?;
        match decision {
            ReconcileDecision::ConfirmedCommitted { .. } => {
                self.owned.remove(&id);
                Ok(refund)
            }
            ReconcileDecision::ConfirmedAborted { .. } => Err(LedgerError::BankRefused),
            ReconcileDecision::NeedsManualReview { .. } => Err(LedgerError::NeedsManualReview),
            ReconcileDecision::NoPending => Err(LedgerError::BankRefused),
        }
    }

    /// Encodes compact binary payload for `StoryBlobLedger` attachment.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(16 + self.owned.len() * 20);
        out.extend_from_slice(b"RENT0001");
        let day_tag: u32 = self.last_paid_day.unwrap_or(u32::MAX);
        out.extend_from_slice(&day_tag.to_le_bytes());
        out.extend_from_slice(&(self.owned.len() as u32).to_le_bytes());
        for p in self.owned.values() {
            out.extend_from_slice(&p.id.0.to_le_bytes());
            out.extend_from_slice(&p.purchase_price.to_le_bytes());
            out.extend_from_slice(&p.total_rent_collected.to_le_bytes());
        }
        out
    }

    /// Decodes a compact story-save payload.
    pub fn decode(raw: &[u8]) -> Result<Self, LedgerError> {
        if raw.len() < 16 || &raw[0..8] != b"RENT0001" {
            return Err(LedgerError::CorruptPayload);
        }
        let day_tag = u32::from_le_bytes(raw[8..12].try_into().unwrap());
        let last_paid_day = (day_tag != u32::MAX).then_some(day_tag);
        let count = u32::from_le_bytes(raw[12..16].try_into().unwrap()) as usize;
        if raw.len() != 16 + count * 20 {
            return Err(LedgerError::CorruptPayload);
        }
        let mut owned = BTreeMap::new();
        for i in 0..count {
            let off = 16 + i * 20;
            let id = PropertyId(u32::from_le_bytes(raw[off..off + 4].try_into().unwrap()));
            let purchase_price = u64::from_le_bytes(raw[off + 4..off + 12].try_into().unwrap());
            let total_rent_collected =
                u64::from_le_bytes(raw[off + 12..off + 20].try_into().unwrap());
            owned.insert(
                id,
                OwnedProperty {
                    id,
                    purchase_price,
                    total_rent_collected,
                },
            );
        }
        Ok(Self {
            owned,
            last_paid_day,
        })
    }

    /// Loads ownership from the currently active story save in `story_blobs`.
    pub fn load_from_story_save(story_blobs: &StoryBlobLedger) -> Result<Self, LedgerError> {
        match story_blobs
            .get(STORY_BLOB_NAME)
            .map_err(LedgerError::Store)?
        {
            None => Ok(Self::new()),
            Some(bytes) => Self::decode(bytes),
        }
    }

    /// Stages ownership strictly for `expected_id` inside `story_blobs`.
    pub fn save_to_story_save(
        &self,
        story_blobs: &mut StoryBlobLedger,
        expected_id: SaveIdentity,
    ) -> Result<(), LedgerError> {
        story_blobs
            .set(expected_id, STORY_BLOB_NAME, self.encode())
            .map_err(LedgerError::Store)
    }
}
