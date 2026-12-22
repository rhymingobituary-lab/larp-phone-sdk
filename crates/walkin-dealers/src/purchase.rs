//! Transactional walk-in & catalog vehicle purchase flow backed by `MoneyJournal`.

use larp_native::money::{MoneyError, MoneyJournal, ReconcileDecision, TxKind};
use larp_native::save::SaveIdentity;

use crate::catalog::{DealerLocation, ModelOffer, Point};

/// Discount applied when picking up a purchased vehicle at the dealership showroom.
pub const SHOWROOM_PICKUP_DISCOUNT: u64 = 1_000;

/// How a purchased vehicle is delivered to the buyer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryMode {
    /// Full price: delivered discreetly out of sight on a nearby road.
    DeliverLocally,
    /// Discounted by `$1,000`: staged for pickup at the selected dealership showroom.
    ShowroomPickup,
}

/// Snapshot of the player's BuckMe bank balance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BankBalance(pub u64);

/// Errors preventing a vehicle purchase from debiting or spawning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuyError {
    InsufficientFunds { balance: u64, required: u64 },
    MissionActive,
    ModelUnavailable,
    DeliveryOccupied,
    SaveGenerationChanged,
    DuplicatePending(u64),
    BankRefused,
    NeedsManualReview,
    SpawnFailed,
    UncertainState,
}

/// Reserved, journaled purchase awaiting bank debit confirmation and vehicle delivery.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingPurchase {
    pub tx_id: u64,
    pub save_id: SaveIdentity,
    pub offer: ModelOffer,
    pub paid_price: u64,
    pub delivery_mode: DeliveryMode,
    pub dealer_name: &'static str,
    pub delivery_pos: Point,
    pub delivery_heading: f32,
}

/// Completed local vehicle delivery (registered to the player and tracked on the map).
#[derive(Debug, Clone, PartialEq)]
pub struct Delivery {
    pub tx_id: u64,
    pub vehicle_handle: i32,
    pub model_hash: u64,
    pub display_name: &'static str,
    pub dealer_name: &'static str,
    pub paid_price: u64,
    pub delivery_mode: DeliveryMode,
    pub spawn_pos: Point,
    pub spawn_heading: f32,
    pub registered_to_player: bool,
}

pub struct Purchase;

impl Purchase {
    /// Computes the final BuckMe bank charge for `base_price` under `mode`.
    pub const fn price_for_mode(base_price: u64, mode: DeliveryMode) -> u64 {
        match mode {
            DeliveryMode::DeliverLocally => base_price,
            DeliveryMode::ShowroomPickup => {
                let d = base_price.saturating_sub(SHOWROOM_PICKUP_DISCOUNT);
                if d == 0 { 1 } else { d }
            }
        }
    }

    /// Reserves a vehicle purchase in `journal` after validating funds, mission state,
    /// model readiness, and delivery pad clearance. Never debits or spawns on error.
    #[allow(clippy::too_many_arguments)]
    pub fn begin(
        journal: &mut MoneyJournal,
        save_id: SaveIdentity,
        offer: ModelOffer,
        dealer: &DealerLocation,
        balance: BankBalance,
        mission_active: bool,
        model_loaded: bool,
        delivery_clear: bool,
    ) -> Result<PendingPurchase, BuyError> {
        Self::begin_with_mode(
            journal,
            save_id,
            offer,
            dealer,
            DeliveryMode::DeliverLocally,
            balance,
            mission_active,
            model_loaded,
            delivery_clear,
        )
    }

    /// Reserves a vehicle purchase with an explicit [`DeliveryMode`] (full price for local
    /// out-of-sight delivery, or `$1,000` off for showroom pickup).
    #[allow(clippy::too_many_arguments)]
    pub fn begin_with_mode(
        journal: &mut MoneyJournal,
        save_id: SaveIdentity,
        offer: ModelOffer,
        dealer: &DealerLocation,
        delivery_mode: DeliveryMode,
        balance: BankBalance,
        mission_active: bool,
        model_loaded: bool,
        delivery_clear: bool,
    ) -> Result<PendingPurchase, BuyError> {
        if mission_active {
            return Err(BuyError::MissionActive);
        }
        if !model_loaded {
            return Err(BuyError::ModelUnavailable);
        }
        if !delivery_clear {
            return Err(BuyError::DeliveryOccupied);
        }

        let paid_price = Self::price_for_mode(offer.price, delivery_mode);
        let item_ref = format!("dealer:{}:{}", dealer.code, offer.model_name);
        let entry = journal
            .begin(
                save_id,
                TxKind::Debit { amount: paid_price },
                balance.0,
                mission_active,
                item_ref,
            )
            .map_err(|e| match e {
                MoneyError::InsufficientFunds { balance, required } => {
                    BuyError::InsufficientFunds { balance, required }
                }
                MoneyError::MissionActive => BuyError::MissionActive,
                MoneyError::PendingTransactionExists(id) => BuyError::DuplicatePending(id),
                _ => BuyError::UncertainState,
            })?;

        Ok(PendingPurchase {
            tx_id: entry.tx_id,
            save_id,
            offer,
            paid_price,
            delivery_mode,
            dealer_name: dealer.name_en,
            delivery_pos: dealer.delivery_pos,
            delivery_heading: dealer.delivery_heading,
        })
    }
}

impl PendingPurchase {
    /// Executes the bank debit and delivers the vehicle ONLY if the bank debit confirms
    /// and the story save generation has not changed.
    ///
    /// - `execute_debit`: invokes BuckMe bank debit and returns the observed post-call balance.
    /// - `spawn_vehicle`: spawns the vehicle at `(model_hash, pos, heading)` and returns its handle.
    pub fn commit<FDebit, FSpawn>(
        self,
        journal: &mut MoneyJournal,
        current_save_id: SaveIdentity,
        execute_debit: FDebit,
        spawn_vehicle: FSpawn,
    ) -> Result<Delivery, BuyError>
    where
        FDebit: FnOnce(u64) -> Option<u64>,
        FSpawn: FnOnce(u64, Point, f32) -> Option<i32>,
    {
        if current_save_id != self.save_id {
            let _ = journal.finish(self.tx_id, current_save_id, 0);
            return Err(BuyError::SaveGenerationChanged);
        }

        let Some(observed_after) = execute_debit(self.paid_price) else {
            journal.abort(self.tx_id);
            return Err(BuyError::BankRefused);
        };

        let decision = journal
            .finish(self.tx_id, current_save_id, observed_after)
            .map_err(|e| match e {
                MoneyError::SaveGenerationChanged { .. } => BuyError::SaveGenerationChanged,
                _ => BuyError::UncertainState,
            })?;

        match decision {
            ReconcileDecision::ConfirmedCommitted { tx_id } => {
                let handle = spawn_vehicle(
                    self.offer.model_hash,
                    self.delivery_pos,
                    self.delivery_heading,
                )
                .ok_or(BuyError::SpawnFailed)?;
                Ok(Delivery {
                    tx_id,
                    vehicle_handle: handle,
                    model_hash: self.offer.model_hash,
                    display_name: self.offer.display_name,
                    dealer_name: self.dealer_name,
                    paid_price: self.paid_price,
                    delivery_mode: self.delivery_mode,
                    spawn_pos: self.delivery_pos,
                    spawn_heading: self.delivery_heading,
                    registered_to_player: true,
                })
            }
            ReconcileDecision::ConfirmedAborted { .. } => Err(BuyError::BankRefused),
            ReconcileDecision::NeedsManualReview { .. } => Err(BuyError::NeedsManualReview),
            ReconcileDecision::NoPending => Err(BuyError::UncertainState),
        }
    }
}
