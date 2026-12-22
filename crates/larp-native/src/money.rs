//! Idempotent before/after bank transaction journal and interrupted-payment recovery.
//!
//! Prevents duplicate debits, duplicate rent credits, free items on crash, or stale writes
//! across save-load generation boundaries.

use crate::save::{SaveIdentity, SidecarStore, StoreError};
use crate::ui::ModNamespace;

/// Direction and non-zero amount of a bank/cash transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TxKind {
    Debit { amount: u64 },
    Credit { amount: u64 },
}

impl TxKind {
    pub const fn amount(self) -> u64 {
        match self {
            Self::Debit { amount } | Self::Credit { amount } => amount,
        }
    }
}

/// Lifecycle state of a journaled money transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TxState {
    Pending = 0,
    Committed = 1,
    Aborted = 2,
    NeedsReview = 3,
}

impl TxState {
    fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Pending),
            1 => Some(Self::Committed),
            2 => Some(Self::Aborted),
            3 => Some(Self::NeedsReview),
            _ => None,
        }
    }
}

/// One persisted transaction record in [`MoneyJournal`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalEntry {
    pub tx_id: u64,
    pub namespace: ModNamespace,
    pub save_id: SaveIdentity,
    pub kind: TxKind,
    pub before_balance: u64,
    pub expected_after_balance: u64,
    pub state: TxState,
    pub item_ref: String,
}

/// Errors returned when beginning, finishing, or persisting a bank transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoneyError {
    ZeroAmount,
    InsufficientFunds { balance: u64, required: u64 },
    Overflow,
    MissionActive,
    UncertainBankState,
    SaveGenerationChanged {
        started: SaveIdentity,
        current: SaveIdentity,
    },
    PendingTransactionExists(u64),
    UnknownTransaction(u64),
    Store(StoreError),
}

/// What to tell the player when a payment did not go through. `None` means the reason is not a
/// [`MoneyError`], such as the game's bank refusing the transfer.
pub fn refusal_message(reason: Option<&MoneyError>) -> String {
    match reason {
        Some(MoneyError::InsufficientFunds { balance, required }) => {
            format!("Need ${required} in BuckMe Bank (have ${balance})")
        }
        Some(MoneyError::MissionActive) => "Not available during a mission".to_string(),
        _ => "BuckMe could not complete the payment".to_string(),
    }
}

/// Outcome of finishing or reconciling an interrupted bank transaction against observed
/// game bank state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReconcileDecision {
    /// No pending transaction exists for this namespace and save slot.
    NoPending,
    /// Observed game balance matches `expected_after_balance`; transaction is settled as committed.
    ConfirmedCommitted { tx_id: u64 },
    /// Observed game balance still equals `before_balance`; transaction did not debit/credit.
    ConfirmedAborted { tx_id: u64 },
    /// Observed game balance matches neither before nor expected after; fail closed for review.
    NeedsManualReview {
        tx_id: u64,
        before: u64,
        expected_after: u64,
        observed: u64,
    },
}

/// Per-namespace idempotent money journal supporting `begin`, `finish`, and `reconcile`.
#[derive(Debug, Clone)]
pub struct MoneyJournal {
    namespace: ModNamespace,
    next_tx_id: u64,
    entries: Vec<JournalEntry>,
}

impl MoneyJournal {
    pub const fn new(namespace: ModNamespace) -> Self {
        Self {
            namespace,
            next_tx_id: 1,
            entries: Vec::new(),
        }
    }

    pub fn entries(&self) -> &[JournalEntry] {
        &self.entries
    }

    /// Returns the active pending entry for `slot`, if any.
    pub fn pending_for_slot(&self, slot: u64) -> Option<&JournalEntry> {
        self.entries
            .iter()
            .find(|e| e.save_id.slot == slot && e.state == TxState::Pending)
    }

    /// Begins a new journaled transaction before invoking the game's bank API.
    ///
    /// Fails closed if `mission_active` is true, if `amount == 0`, if funds are insufficient,
    /// or if a prior transaction on this slot is still `Pending` (requiring [`reconcile`] first).
    pub fn begin(
        &mut self,
        save_id: SaveIdentity,
        kind: TxKind,
        before_balance: u64,
        mission_active: bool,
        item_ref: impl Into<String>,
    ) -> Result<JournalEntry, MoneyError> {
        if mission_active {
            return Err(MoneyError::MissionActive);
        }
        if let Some(existing) = self.pending_for_slot(save_id.slot) {
            return Err(MoneyError::PendingTransactionExists(existing.tx_id));
        }

        let amount = kind.amount();
        if amount == 0 {
            return Err(MoneyError::ZeroAmount);
        }

        let expected_after_balance = match kind {
            TxKind::Debit { amount } => {
                if before_balance < amount {
                    return Err(MoneyError::InsufficientFunds {
                        balance: before_balance,
                        required: amount,
                    });
                }
                before_balance - amount
            }
            TxKind::Credit { amount } => before_balance
                .checked_add(amount)
                .ok_or(MoneyError::Overflow)?,
        };

        let tx_id = self.next_tx_id;
        self.next_tx_id = self.next_tx_id.saturating_add(1);
        let entry = JournalEntry {
            tx_id,
            namespace: self.namespace,
            save_id,
            kind,
            before_balance,
            expected_after_balance,
            state: TxState::Pending,
            item_ref: item_ref.into(),
        };
        self.entries.push(entry.clone());
        Ok(entry)
    }

    /// Completes a previously started transaction after observing the game's post-call balance.
    ///
    /// Refuses completion if `current_save_id != entry.save_id` (a save reload occurred
    /// mid-transaction), marking the old entry `Aborted` so it never writes into the new slot.
    pub fn finish(
        &mut self,
        tx_id: u64,
        current_save_id: SaveIdentity,
        observed_after_balance: u64,
    ) -> Result<ReconcileDecision, MoneyError> {
        let entry = self
            .entries
            .iter_mut()
            .find(|e| e.tx_id == tx_id)
            .ok_or(MoneyError::UnknownTransaction(tx_id))?;

        if entry.save_id != current_save_id {
            entry.state = TxState::Aborted;
            return Err(MoneyError::SaveGenerationChanged {
                started: entry.save_id,
                current: current_save_id,
            });
        }

        Ok(settle_entry(entry, observed_after_balance))
    }

    /// Abandons a pending transaction after the bank refused it without moving money, so that it
    /// does not block the next one.
    pub fn abort(&mut self, tx_id: u64) {
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|e| e.tx_id == tx_id && e.state == TxState::Pending)
        {
            entry.state = TxState::Aborted;
        }
    }

    /// Idempotently reconciles any pending transaction on `current_save_id.slot` against
    /// `observed_balance` (for example after a crash or restart).
    ///
    /// Calling `reconcile` repeatedly once settled returns [`ReconcileDecision::NoPending`]
    /// and never double-commits or reopens a settled transaction.
    pub fn reconcile(
        &mut self,
        current_save_id: SaveIdentity,
        observed_balance: u64,
    ) -> ReconcileDecision {
        let Some(entry) = self
            .entries
            .iter_mut()
            .find(|e| e.save_id.slot == current_save_id.slot && e.state == TxState::Pending)
        else {
            return ReconcileDecision::NoPending;
        };
        settle_entry(entry, observed_balance)
    }

    /// Saves this journal atomically into a namespaced sidecar file (`journal.bin`).
    pub fn save_to_store(
        &self,
        store: &SidecarStore,
        id: SaveIdentity,
        active_id: SaveIdentity,
    ) -> Result<(), MoneyError> {
        let bytes = self.encode_bytes();
        store
            .commit_named(id, active_id, self.namespace, "journal", &bytes)
            .map_err(MoneyError::Store)
    }

    /// Loads this journal from a namespaced sidecar file (`journal.bin`), returning an empty
    /// journal if no file exists yet.
    pub fn load_from_store(
        store: &SidecarStore,
        id: SaveIdentity,
        namespace: ModNamespace,
    ) -> Result<Self, MoneyError> {
        match store
            .load_named(id, namespace, "journal")
            .map_err(MoneyError::Store)?
        {
            None => Ok(Self::new(namespace)),
            Some(bytes) => Self::decode_bytes(namespace, &bytes),
        }
    }

    fn encode_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&self.next_tx_id.to_le_bytes());
        out.extend_from_slice(&(self.entries.len() as u32).to_le_bytes());
        for e in &self.entries {
            out.extend_from_slice(&e.tx_id.to_le_bytes());
            out.extend_from_slice(&e.save_id.slot.to_le_bytes());
            out.extend_from_slice(&e.save_id.generation.to_le_bytes());
            let (kind_tag, amount) = match e.kind {
                TxKind::Debit { amount } => (0u8, amount),
                TxKind::Credit { amount } => (1u8, amount),
            };
            out.push(kind_tag);
            out.push(e.state as u8);
            out.extend_from_slice(&amount.to_le_bytes());
            out.extend_from_slice(&e.before_balance.to_le_bytes());
            out.extend_from_slice(&e.expected_after_balance.to_le_bytes());
            let item_bytes = e.item_ref.as_bytes();
            out.extend_from_slice(&(item_bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(item_bytes);
        }
        out
    }

    fn decode_bytes(namespace: ModNamespace, raw: &[u8]) -> Result<Self, MoneyError> {
        let mut pos = 0usize;
        let read_exact = |p: &mut usize, n: usize| -> Result<&[u8], MoneyError> {
            let slice = raw
                .get(*p..*p + n)
                .ok_or(MoneyError::Store(StoreError::CorruptRecord))?;
            *p += n;
            Ok(slice)
        };

        let next_tx_id = u64::from_le_bytes(read_exact(&mut pos, 8)?.try_into().unwrap());
        let count = u32::from_le_bytes(read_exact(&mut pos, 4)?.try_into().unwrap()) as usize;
        let mut entries = Vec::with_capacity(count.min(4096));

        for _ in 0..count {
            let tx_id = u64::from_le_bytes(read_exact(&mut pos, 8)?.try_into().unwrap());
            let slot = u64::from_le_bytes(read_exact(&mut pos, 8)?.try_into().unwrap());
            let generation = u64::from_le_bytes(read_exact(&mut pos, 8)?.try_into().unwrap());
            let tags = read_exact(&mut pos, 2)?;
            let amount = u64::from_le_bytes(read_exact(&mut pos, 8)?.try_into().unwrap());
            let before_balance = u64::from_le_bytes(read_exact(&mut pos, 8)?.try_into().unwrap());
            let expected_after_balance =
                u64::from_le_bytes(read_exact(&mut pos, 8)?.try_into().unwrap());
            let item_len =
                u16::from_le_bytes(read_exact(&mut pos, 2)?.try_into().unwrap()) as usize;
            let item_bytes = read_exact(&mut pos, item_len)?;
            let item_ref = std::str::from_utf8(item_bytes)
                .map_err(|_| MoneyError::Store(StoreError::CorruptRecord))?
                .to_string();

            let kind = match tags[0] {
                0 => TxKind::Debit { amount },
                1 => TxKind::Credit { amount },
                _ => return Err(MoneyError::Store(StoreError::CorruptRecord)),
            };
            let state = TxState::from_u8(tags[1])
                .ok_or(MoneyError::Store(StoreError::CorruptRecord))?;

            entries.push(JournalEntry {
                tx_id,
                namespace,
                save_id: SaveIdentity { slot, generation },
                kind,
                before_balance,
                expected_after_balance,
                state,
                item_ref,
            });
        }

        if pos != raw.len() {
            return Err(MoneyError::Store(StoreError::CorruptRecord));
        }

        Ok(Self {
            namespace,
            next_tx_id,
            entries,
        })
    }
}

fn settle_entry(entry: &mut JournalEntry, observed_balance: u64) -> ReconcileDecision {
    match entry.state {
        TxState::Committed => ReconcileDecision::ConfirmedCommitted { tx_id: entry.tx_id },
        TxState::Aborted => ReconcileDecision::ConfirmedAborted { tx_id: entry.tx_id },
        TxState::NeedsReview => ReconcileDecision::NeedsManualReview {
            tx_id: entry.tx_id,
            before: entry.before_balance,
            expected_after: entry.expected_after_balance,
            observed: observed_balance,
        },
        TxState::Pending => {
            if observed_balance == entry.expected_after_balance {
                entry.state = TxState::Committed;
                ReconcileDecision::ConfirmedCommitted { tx_id: entry.tx_id }
            } else if observed_balance == entry.before_balance {
                entry.state = TxState::Aborted;
                ReconcileDecision::ConfirmedAborted { tx_id: entry.tx_id }
            } else {
                entry.state = TxState::NeedsReview;
                ReconcileDecision::NeedsManualReview {
                    tx_id: entry.tx_id,
                    before: entry.before_balance,
                    expected_after: entry.expected_after_balance,
                    observed: observed_balance,
                }
            }
        }
    }
}
