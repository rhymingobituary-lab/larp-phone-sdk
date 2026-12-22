//! Interrupted-payment reconciliation between Homes sidecar records and game bank balance.

use larp_native::money::{JournalEntry, MoneyJournal, ReconcileDecision};
use larp_native::save::SaveIdentity;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryDecision {
    Clean,
    GrantOwned { tx_id: u64, item_ref: String },
    CancelUncharged { tx_id: u64, item_ref: String },
    RequireManualReview { tx_id: u64, expected_after: u64, observed: u64 },
}

pub struct Payment;

impl Payment {
    /// Reconciles any pending payment journal entry against the observed game bank balance.
    pub fn reconcile(
        journal: &mut MoneyJournal,
        save_id: SaveIdentity,
        observed_balance: u64,
    ) -> RecoveryDecision {
        let pending_item = journal
            .pending_for_slot(save_id.slot)
            .map(|e| e.item_ref.clone());
        match journal.reconcile(save_id, observed_balance) {
            ReconcileDecision::NoPending => RecoveryDecision::Clean,
            ReconcileDecision::ConfirmedCommitted { tx_id } => RecoveryDecision::GrantOwned {
                tx_id,
                item_ref: pending_item.unwrap_or_default(),
            },
            ReconcileDecision::ConfirmedAborted { tx_id } => RecoveryDecision::CancelUncharged {
                tx_id,
                item_ref: pending_item.unwrap_or_default(),
            },
            ReconcileDecision::NeedsManualReview {
                tx_id,
                expected_after,
                observed,
                ..
            } => RecoveryDecision::RequireManualReview {
                tx_id,
                expected_after,
                observed,
            },
        }
    }

    /// Classifies a single persisted [`JournalEntry`] directly against an observed balance.
    pub fn classify_entry(observed_balance: u64, entry: &JournalEntry) -> RecoveryDecision {
        if observed_balance == entry.expected_after_balance {
            RecoveryDecision::GrantOwned {
                tx_id: entry.tx_id,
                item_ref: entry.item_ref.clone(),
            }
        } else if observed_balance == entry.before_balance {
            RecoveryDecision::CancelUncharged {
                tx_id: entry.tx_id,
                item_ref: entry.item_ref.clone(),
            }
        } else {
            RecoveryDecision::RequireManualReview {
                tx_id: entry.tx_id,
                expected_after: entry.expected_after_balance,
                observed: observed_balance,
            }
        }
    }
}
