use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use larp_native::money::{MoneyError, MoneyJournal, ReconcileDecision, TxKind, TxState};
use larp_native::save::{SaveIdentity, SidecarStore};
use larp_native::ui::ModNamespace;

static MONEY_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_store_dir(tag: &str) -> PathBuf {
    let n = MONEY_TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "larp_native_money_test_{tag}_{}_{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn debit_and_credit_enforce_balance_mission_guard_and_save_generation() {
    let save1 = SaveIdentity {
        slot: 0xAA01,
        generation: 1,
    };
    let save2 = SaveIdentity {
        slot: 0xAA01,
        generation: 2,
    };

    let mut journal = MoneyJournal::new(ModNamespace::WalkInDealers);

    // Mission active -> refused
    assert_eq!(
        journal.begin(save1, TxKind::Debit { amount: 5_000 }, 20_000, true, "car:cheetah"),
        Err(MoneyError::MissionActive)
    );

    // Insufficient funds -> refused
    assert_eq!(
        journal.begin(save1, TxKind::Debit { amount: 25_000 }, 20_000, false, "car:cheetah"),
        Err(MoneyError::InsufficientFunds {
            balance: 20_000,
            required: 25_000,
        })
    );

    // Normal debit -> finishes cleanly when observed balance matches expected_after
    let tx = journal
        .begin(save1, TxKind::Debit { amount: 5_000 }, 20_000, false, "car:cheetah")
        .unwrap();
    // Second concurrent pending tx on same slot is blocked until first finishes/reconciles
    assert_eq!(
        journal.begin(save1, TxKind::Debit { amount: 1_000 }, 20_000, false, "car:other"),
        Err(MoneyError::PendingTransactionExists(tx.tx_id))
    );

    assert_eq!(
        journal.finish(tx.tx_id, save1, 15_000),
        Ok(ReconcileDecision::ConfirmedCommitted { tx_id: tx.tx_id })
    );

    // Save load during a pending credit aborts without writing into new generation
    let tx2 = journal
        .begin(save1, TxKind::Credit { amount: 2_500 }, 15_000, false, "rent:day12")
        .unwrap();
    assert_eq!(
        journal.finish(tx2.tx_id, save2, 17_500),
        Err(MoneyError::SaveGenerationChanged {
            started: save1,
            current: save2,
        })
    );
    assert_eq!(journal.entries().last().unwrap().state, TxState::Aborted);
}

#[test]
fn interrupted_debit_and_credit_reconcile_idempotently_across_restarts() {
    let root = temp_store_dir("reconcile");
    let store = SidecarStore::new(&root);
    let save = SaveIdentity {
        slot: 0xBB02,
        generation: 3,
    };

    // Simulate crash right after writing pending debit to disk (bank DID debit: 100k -> 70k).
    let mut j = MoneyJournal::new(ModNamespace::Homes);
    let pending = j
        .begin(save, TxKind::Debit { amount: 30_000 }, 100_000, false, "home:starfish")
        .unwrap();
    j.save_to_store(&store, save, save).unwrap();

    // Reload from disk and reconcile against observed balance 70_000.
    let mut reloaded = MoneyJournal::load_from_store(&store, save, ModNamespace::Homes).unwrap();
    assert_eq!(
        reloaded.reconcile(save, 70_000),
        ReconcileDecision::ConfirmedCommitted {
            tx_id: pending.tx_id
        }
    );
    // Repeated reconciliation is idempotent and returns NoPending.
    assert_eq!(reloaded.reconcile(save, 70_000), ReconcileDecision::NoPending);

    // Simulate crash where bank DID NOT apply debit (balance still 70k).
    let pending2 = reloaded
        .begin(save, TxKind::Debit { amount: 10_000 }, 70_000, false, "garage:dock")
        .unwrap();
    assert_eq!(
        reloaded.reconcile(save, 70_000),
        ReconcileDecision::ConfirmedAborted {
            tx_id: pending2.tx_id
        }
    );
    assert_eq!(reloaded.reconcile(save, 70_000), ReconcileDecision::NoPending);

    // Simulate ambiguous balance change (neither 70k nor 60k -> e.g. 64_500) -> NeedsManualReview.
    let pending3 = reloaded
        .begin(save, TxKind::Debit { amount: 10_000 }, 70_000, false, "home:vice")
        .unwrap();
    assert_eq!(
        reloaded.reconcile(save, 64_500),
        ReconcileDecision::NeedsManualReview {
            tx_id: pending3.tx_id,
            before: 70_000,
            expected_after: 60_000,
            observed: 64_500,
        }
    );
    // Does not reopen as pending on repeat.
    assert_eq!(reloaded.reconcile(save, 64_500), ReconcileDecision::NoPending);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn refusal_messages_name_the_real_reason() {
    use larp_native::money::refusal_message;
    let short = MoneyError::InsufficientFunds { balance: 10, required: 500 };
    assert_eq!(refusal_message(Some(&short)), "Need $500 in BuckMe Bank (have $10)");
    assert_eq!(refusal_message(Some(&MoneyError::MissionActive)), "Not available during a mission");
    for other in [None, Some(&MoneyError::PendingTransactionExists(3))] {
        assert_eq!(refusal_message(other), "BuckMe could not complete the payment");
    }
}
