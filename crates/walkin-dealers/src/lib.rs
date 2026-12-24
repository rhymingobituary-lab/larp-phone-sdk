//! Standalone LarpCity walk-in vehicle dealerships mod (`larp_walkin_dealers.dll`).
//!
//! Statically links `larp-native`; requires no VISE, no VIper, and no shared runtime DLL.

pub mod catalog;
pub mod garage;
pub mod looks;
pub mod map;
pub mod purchase;
pub mod seat;
pub mod stands;
pub mod ui;

#[cfg(windows)]
use larp_native::image::GameImage;
use larp_native::input::{InputArbiter, InputSnapshot, KeyCode};
use larp_native::money::MoneyJournal;
#[cfg(windows)]
use larp_native::native::{NativeRegistry, DEALERSHIP_SLICE_NATIVES};
use larp_native::save::SaveIdentity;
#[cfg(windows)]
use larp_native::tick::TickRegistration;
use larp_native::tick::GameContext;
use larp_native::ui::{ModNamespace, UiFrame};

use crate::catalog::{DealerCatalog, DealerId, DealerKind, Point, VehicleClass};
use crate::garage::OwnedFleet;
use crate::map::MapMarkers;
use crate::purchase::{BankBalance, BuyError, Delivery, DeliveryMode, Purchase};
use crate::stands::{ObservedVehicle, StandScan};
use crate::ui::{Language, UiState};

/// World showroom controls are suspended while the phone is up. The dealership's own
/// phone catalog can still use input through its usual focus arbiter.
pub fn showroom_input(
    input: InputSnapshot,
    phone_open: bool,
    opened_from_phone: bool,
) -> InputSnapshot {
    if phone_open && !opened_from_phone {
        InputSnapshot::empty()
    } else {
        input
    }
}

/// Complete state of the standalone walk-in dealerships mod.
pub struct DealersMod {
    pub catalog: DealerCatalog,
    pub fleet: OwnedFleet,
    pub journal: MoneyJournal,
    pub markers: MapMarkers,
    pub language: Language,
    catalog_open_at: Option<DealerId>,
    selected_index: usize,
    filter_class: Option<VehicleClass>,
    last_toast: Option<String>,
}

/// Result of running one tick of [`DealersMod`].
#[derive(Debug, Clone, PartialEq)]
pub struct TickReport {
    pub ui: UiFrame,
    pub delivery: Option<Delivery>,
    pub error: Option<BuyError>,
}

impl DealersMod {
    pub fn new(language: Language) -> Self {
        Self {
            catalog: DealerCatalog::default_leonida(),
            fleet: OwnedFleet::new(),
            journal: MoneyJournal::new(ModNamespace::WalkInDealers),
            markers: MapMarkers::new(),
            language,
            catalog_open_at: None,
            selected_index: 0,
            filter_class: None,
            last_toast: None,
        }
    }

    pub fn is_catalog_open(&self) -> bool {
        self.catalog_open_at.is_some()
    }

    /// Processes one validated script tick, consuming at most one purchase keypress per frame.
    #[allow(clippy::too_many_arguments)]
    pub fn tick<FDebit, FSpawn>(
        &mut self,
        _ctx: GameContext,
        input: &mut InputSnapshot,
        arbiter: &mut InputArbiter,
        save_id: SaveIdentity,
        player_pos: Point,
        observed_vehicles: &[ObservedVehicle],
        balance: BankBalance,
        mission_active: bool,
        model_loaded: bool,
        delivery_clear: bool,
        execute_debit: FDebit,
        spawn_vehicle: FSpawn,
    ) -> TickReport
    where
        FDebit: FnOnce(u64) -> Option<u64>,
        FSpawn: FnOnce(u64, Point, f32) -> Option<i32>,
    {
        arbiter.apply_to(input);

        if mission_active && self.catalog_open_at.is_some() {
            self.catalog_open_at = None;
            arbiter.release_focus(ModNamespace::WalkInDealers);
        }

        // Handle open catalog panel first.
        if let Some(dealer_id) = self.catalog_open_at {
            let Some(dealer) = self.catalog.dealer(dealer_id).copied() else {
                self.catalog_open_at = None;
                arbiter.release_focus(ModNamespace::WalkInDealers);
                return TickReport {
                    ui: UiFrame::empty(),
                    delivery: None,
                    error: None,
                };
            };

            let offers = self.catalog.filter(None, self.filter_class);
            if input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Back)
                || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadCancelB)
            {
                self.catalog_open_at = None;
                arbiter.release_focus(ModNamespace::WalkInDealers);
                return TickReport {
                    ui: UiFrame::empty(),
                    delivery: None,
                    error: None,
                };
            }

            if !offers.is_empty() {
                if input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Down)
                    || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadDown)
                {
                    self.selected_index = (self.selected_index + 1) % offers.len();
                } else if input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Up)
                    || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadUp)
                {
                    self.selected_index = self
                        .selected_index
                        .checked_sub(1)
                        .unwrap_or(offers.len() - 1);
                }

                let confirm = input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Enter)
                    || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Space)
                    || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadConfirmA);
                if confirm {
                    let offer = offers[self.selected_index.min(offers.len() - 1)];
                    return self.execute_purchase(
                        save_id,
                        offer,
                        &dealer,
                        balance,
                        mission_active,
                        model_loaded,
                        delivery_clear,
                        execute_debit,
                        spawn_vehicle,
                    );
                }
            }

            let mut frame =
                UiState::present_catalog(&dealer, &offers, self.selected_index, self.language);
            if let Some(toast) = &self.last_toast {
                frame.set_toast(ModNamespace::WalkInDealers, toast.clone());
            }
            return TickReport {
                ui: frame,
                delivery: None,
                error: None,
            };
        }

        // Not in catalog: check nearby dealerships.
        let nearby = self.catalog.nearby(player_pos, 32.0);
        let Some(&dealer_id) = nearby.first() else {
            return TickReport {
                ui: UiFrame::empty(),
                delivery: None,
                error: None,
            };
        };
        let Some(dealer) = self.catalog.dealer(dealer_id).copied() else {
            return TickReport {
                ui: UiFrame::empty(),
                delivery: None,
                error: None,
            };
        };

        // 1. Walk-in stand scan for stationary display vehicle.
        if matches!(dealer.kind, DealerKind::WalkInStand | DealerKind::Both) {
            if let Some(selected) =
                StandScan::select(&self.catalog, &dealer, player_pos, observed_vehicles)
            {
                let mut frame =
                    UiState::present_stand_prompt(&dealer, &selected.offer, self.language);
                let confirm = input
                    .consume_pressed(ModNamespace::WalkInDealers, KeyCode::InteractE)
                    || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Enter)
                    || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadConfirmA);
                if confirm {
                    return self.execute_purchase(
                        save_id,
                        selected.offer,
                        &dealer,
                        balance,
                        mission_active,
                        model_loaded,
                        delivery_clear,
                        execute_debit,
                        spawn_vehicle,
                    );
                }
                if let Some(toast) = &self.last_toast {
                    frame.set_toast(ModNamespace::WalkInDealers, toast.clone());
                }
                return TickReport {
                    ui: frame,
                    delivery: None,
                    error: None,
                };
            }
        }

        // 2. Catalog desk trigger when standing inside a catalog-enabled dealer.
        if matches!(dealer.kind, DealerKind::CatalogDesk | DealerKind::Both)
            && player_pos.distance_to(dealer.center) <= 6.0
        {
            if (input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::InteractE)
                || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadConfirmA))
                && arbiter.acquire_focus(ModNamespace::WalkInDealers)
            {
                self.catalog_open_at = Some(dealer.id);
                self.selected_index = 0;
                let offers = self.catalog.filter(None, self.filter_class);
                return TickReport {
                    ui: UiState::present_catalog(&dealer, &offers, 0, self.language),
                    delivery: None,
                    error: None,
                };
            }
            let mut frame = UiFrame::empty();
            let prompt = match self.language {
                Language::En => format!("{} — Press E to open vehicle catalog", dealer.name_en),
                Language::De => format!("{} — E druecken fuer Fahrzeugkatalog", dealer.name_de),
            };
            frame.push_prompt(ModNamespace::WalkInDealers, prompt);
            return TickReport {
                ui: frame,
                delivery: None,
                error: None,
            };
        }

        TickReport {
            ui: UiFrame::empty(),
            delivery: None,
            error: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn execute_purchase<FDebit, FSpawn>(
        &mut self,
        save_id: SaveIdentity,
        offer: catalog::ModelOffer,
        dealer: &catalog::DealerLocation,
        balance: BankBalance,
        mission_active: bool,
        model_loaded: bool,
        delivery_clear: bool,
        execute_debit: FDebit,
        spawn_vehicle: FSpawn,
    ) -> TickReport
    where
        FDebit: FnOnce(u64) -> Option<u64>,
        FSpawn: FnOnce(u64, Point, f32) -> Option<i32>,
    {
        self.execute_purchase_with_mode(
            save_id,
            offer,
            dealer,
            DeliveryMode::DeliverLocally,
            balance,
            mission_active,
            model_loaded,
            delivery_clear,
            execute_debit,
            spawn_vehicle,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn execute_purchase_with_mode<FDebit, FSpawn>(
        &mut self,
        save_id: SaveIdentity,
        offer: catalog::ModelOffer,
        dealer: &catalog::DealerLocation,
        delivery_mode: DeliveryMode,
        balance: BankBalance,
        mission_active: bool,
        model_loaded: bool,
        delivery_clear: bool,
        execute_debit: FDebit,
        spawn_vehicle: FSpawn,
    ) -> TickReport
    where
        FDebit: FnOnce(u64) -> Option<u64>,
        FSpawn: FnOnce(u64, Point, f32) -> Option<i32>,
    {
        let pending = match Purchase::begin_with_mode(
            &mut self.journal,
            save_id,
            offer,
            dealer,
            delivery_mode,
            balance,
            mission_active,
            model_loaded,
            delivery_clear,
        ) {
            Ok(p) => p,
            Err(err) => {
                let msg = UiState::error_toast(&err, self.language);
                self.last_toast = Some(msg.clone());
                let mut ui = UiFrame::empty();
                ui.set_toast(ModNamespace::WalkInDealers, msg);
                return TickReport {
                    ui,
                    delivery: None,
                    error: Some(err),
                };
            }
        };

        match pending.commit(&mut self.journal, save_id, execute_debit, spawn_vehicle) {
            Ok(delivery) => {
                self.fleet.record_purchase(offer, delivery.paid_price);
                let msg = UiState::delivery_toast_for_mode(
                    delivery.display_name,
                    delivery.dealer_name,
                    delivery.delivery_mode,
                    self.language,
                );
                self.last_toast = Some(msg.clone());
                let mut ui = UiFrame::empty();
                ui.set_toast(ModNamespace::WalkInDealers, msg);
                TickReport {
                    ui,
                    delivery: Some(delivery),
                    error: None,
                }
            }
            Err(err) => {
                let msg = UiState::error_toast(&err, self.language);
                self.last_toast = Some(msg.clone());
                let mut ui = UiFrame::empty();
                ui.set_toast(ModNamespace::WalkInDealers, msg);
                TickReport {
                    ui,
                    delivery: None,
                    error: Some(err),
                }
            }
        }
    }
}

#[cfg(windows)]
mod win_entry {
    use std::sync::{Mutex, OnceLock};

    use super::*;
    use crate::looks::{Looks, Refit, RefitStep};
    use crate::seat::{Seat, SeatChange};
    use larp_native::bank::LiveBank;
    use larp_native::input::{sample_live_key_mask, InputArbiter, InputTracker};
    use larp_native::log::ModLogger;
    use larp_native::native::{hashes, EntityHandle, NativeValue};
    use larp_native::native_phone::SharedNativePhone;
    use larp_native::notify::LiveNotifier;
    use larp_native::parking::{self, VehiclePlacement};
    use larp_native::parts::{LiveParts, PartsChange};
    use larp_native::phone_ui::glass_renderer::PhoneGlassRenderer;
    use larp_native::phone_ui::PhoneScreenSnapshot;
    use larp_native::save::SidecarStore;
    use larp_native::spawn::{
        is_live_vehicle, register_owned_vehicle, vehicles_near, LiveVehicleSpawner, SpawnSubmitResult,
    };
    use larp_native::staging::StagedVehicle;
    use larp_native::story::LiveStory;
    use larp_native::vehicles::NearbyVehicles;
    use larp_native::xgamesave_hook::XGameSaveProbe;

    /// Boats and aircraft can take the game a good while to load.
    const SPAWN_TIMEOUT_MS: i32 = 45_000;
    const DELIVERY_STAGE_RADIUS_M: f32 = 95.0;
    const PARKING_LOOK_EVERY_MS: i32 = 500;
    /// Time for a new vehicle, or for new parts on it, to load.
    const REDRESS_MS: i32 = 1_500;

    struct PendingVehicleSpawn {
        model_hash: u64,
        placement: VehiclePlacement,
        deadline_ms: i32,
    }

    /// A vehicle of the fleet out in the world.
    #[derive(Clone, Copy)]
    struct Delivered {
        id: u64,
        vehicle: EntityHandle,
        model_hash: u64,
    }

    /// A delivered vehicle that is to get its look back.
    struct Redress {
        car: Delivered,
        at_ms: i32,
        refit: Refit,
    }

    struct DeliveryStage {
        /// Which one of the fleet it is.
        car_id: Option<u64>,
        model_hash: u64,
        display_name: String,
        dealer_name: String,
        pos: [f32; 3],
        heading: f32,
        spawn_queued: bool,
        search: parking::JobSearch,
        next_look_ms: i32,
        vehicle: StagedVehicle,
    }

    /// Ends the current delivery and removes its map marker.
    fn end_delivery(st: &mut LiveState) -> Option<DeliveryStage> {
        st.pending_spawn = None;
        st.pending_delivery_blip = None;
        let blip = st.delivery_blip.take();
        st.pending_remove_blips.extend(blip);
        st.delivery_stage.take()
    }

    /// Makes way for a new delivery, telling the player if the last one never arrived.
    fn replace_delivery(rt: &LiveRuntime, st: &mut LiveState) {
        if end_delivery(st).is_some_and(|ds| ds.vehicle.handle().is_none()) {
            let msg = "Not collected. It is in My Garage".to_string();
            send_notice(rt, st, msg);
        }
    }

    const NO_PARKING: &str = "No free parking. It is in My Garage";
    const NO_WATER: &str = "No open water here. It is in My Garage";
    const NO_ROOM: &str = "No room here. It is in My Garage";

    const TAB_CARS: usize = 0;
    const TAB_CRAFT: usize = 1;
    const TAB_GARAGE: usize = 2;
    const TAB_DEALERS: usize = 3;
    const TABS: [&str; 4] = ["Cars", "Air/Sea", "My Garage", "Dealers"];

    /// Whether the game has this vehicle and it is what it is sold as, or None if it could not be asked.
    fn is_as_sold(ctx: GameContext, rt: &LiveRuntime, offer: &crate::catalog::ModelOffer) -> Option<bool> {
        use crate::catalog::Kind;
        let ask = |native| match ctx.call(&rt.registry, native, &[NativeValue::U64(offer.model_hash)]) {
            Ok(NativeValue::Bool(answer)) => Some(answer),
            _ => None,
        };
        if !(ask(hashes::IS_MODEL_VALID)? && ask(hashes::IS_MODEL_A_VEHICLE)?) {
            return Some(offer.is_as_sold(None));
        }
        let mut kind = Kind::Road;
        for (native, is) in [
            (hashes::IS_THIS_MODEL_A_BOAT, Kind::Craft(parking::Craft::Boat)),
            (hashes::IS_THIS_MODEL_A_HELI, Kind::Craft(parking::Craft::Helicopter)),
            (hashes::IS_THIS_MODEL_A_PLANE, Kind::Craft(parking::Craft::Plane)),
            (hashes::IS_THIS_MODEL_A_TRAIN, Kind::Train),
        ] {
            if ask(native)? {
                kind = is;
            }
        }
        Some(offer.is_as_sold(Some(kind)))
    }

    /// Takes what the game does not have, or has as something else, off sale and logs what that is.
    fn sell_only_in_game(ctx: GameContext, rt: &LiveRuntime, st: &mut LiveState) {
        use crate::catalog::{only_in_game, BOATS_AND_AIRCRAFT, VERIFIED_VEHICLES};
        let fits = |offer: &crate::catalog::ModelOffer| is_as_sold(ctx, rt, offer).unwrap_or(true);
        if !st.mod_state.catalog.keep_only_in_game(fits) {
            rt.logger.warn("the game says it has none of our cars: not believed, all stay for sale");
            return;
        }
        st.craft_offers = only_in_game(BOATS_AND_AIRCRAFT, fits);
        st.craft_selected = 0;
        st.mod_state.selected_index = 0;
        let off_sale: Vec<_> = VERIFIED_VEHICLES
            .iter()
            .chain(BOATS_AND_AIRCRAFT)
            .filter(|offer| !fits(offer))
            .map(|offer| offer.model_name)
            .collect();
        rt.logger.info(&format!(
            "for sale: {} cars, {} boats and aircraft; not in the game or something else, so not for sale: {off_sale:?}",
            st.mod_state.catalog.filter(None, None).len(), st.craft_offers.len()
        ));
    }

    /// Whether an owned vehicle should never have been sold.
    fn was_sold_by_mistake(ctx: GameContext, rt: &LiveRuntime, model_hash: u64) -> bool {
        crate::catalog::offer_of(model_hash).is_none_or(|offer| is_as_sold(ctx, rt, offer) == Some(false))
    }

    /// Takes back a vehicle that was sold by mistake, for what was paid. Off the list first, so that it
    /// can never be paid back twice.
    fn refund(rt: &LiveRuntime, st: &mut LiveState, save_id: SaveIdentity, car_id: u64) {
        let Some((rest, car)) = st.mod_state.fleet.without(car_id) else {
            return;
        };
        let msg = if rest.save(&st.store, save_id, save_id).is_err() {
            "Sold by mistake. Refund failed".to_string()
        } else if rt.bank.and_then(|bank| unsafe { bank.apply_bank_delta(car.paid_price as i64) }).is_some() {
            st.mod_state.fleet = rest;
            st.fleet_selected = 0;
            format!("Sold by mistake. ${} refunded", car.paid_price)
        } else {
            let _ = st.mod_state.fleet.save(&st.store, save_id, save_id);
            "Sold by mistake. Refund failed".to_string()
        };
        rt.logger.info(&format!("handing back {} (${}): {msg}", car.display_name, car.paid_price));
        send_notice(rt, st, msg);
    }

    /// Where to put the player's vehicle near them, or why it stays in the garage.
    fn placement_near(
        ctx: GameContext,
        rt: &LiveRuntime,
        player: [f32; 3],
        heading: f32,
        model_hash: u64,
    ) -> Result<VehiclePlacement, &'static str> {
        let spaces = rt.parking.as_ref();
        match crate::catalog::craft_of(model_hash) {
            None => parking::for_delivery(ctx, &rt.registry, spaces, player, heading, model_hash).ok_or(NO_PARKING),
            Some(craft) => parking::for_craft(ctx, &rt.registry, spaces, player, heading, (model_hash, craft))
                .map_err(|why| {
                    rt.logger.info(&format!("nowhere for {model_hash:#x} around {player:.1?}: {why}"));
                    if craft == parking::Craft::Boat { NO_WATER } else { NO_ROOM }
                }),
        }
    }

    /// Posts one mobile notification card.
    fn send_notice(rt: &LiveRuntime, st: &mut LiveState, msg: String) {
        st.mod_state.last_toast = Some(msg.clone());
        st.last_toast_sent = Some(msg.clone());
        let card_ok = rt
            .notifier
            .is_some_and(|n| unsafe { n.post_mobile_card("Leonida Super Autos", &msg, 6.5) });
        rt.logger.info(&format!("Leonida Super Autos notice: {msg} (card_ok={card_ok})"));
    }

    struct LiveState {
        mod_state: DealersMod,
        tracker: InputTracker,
        arbiter: InputArbiter,
        glass: PhoneGlassRenderer,
        opened_from_phone: bool,
        /// One of [`TABS`].
        phone_tab: usize,
        craft_selected: usize,
        /// The boats and aircraft for sale: those the game has, once it was asked.
        craft_offers: Vec<crate::catalog::ModelOffer>,
        fleet_selected: usize,
        dealer_selected: usize,
        delivery_choice_offer: Option<crate::catalog::ModelOffer>,
        delivery_choice_idx: usize,
        last_toast_sent: Option<String>,
        logged_first_tick: bool,
        blips_placed: bool,
        pending_spawn: Option<PendingVehicleSpawn>,
        delivery_stage: Option<DeliveryStage>,
        delivery_blip: Option<i32>,
        pending_delivery_blip: Option<[f32; 3]>,
        pending_remove_blips: Vec<i32>,
        store: SidecarStore,
        looks: Looks,
        /// The vehicles of the fleet that were brought to the player since the game was loaded.
        delivered: Vec<Delivered>,
        redress: Vec<Redress>,
        seat: Seat,
        /// The parts of the delivered vehicle the player got in, if they could be read.
        parts_before: Option<Vec<u32>>,
    }

    struct LiveRuntime {
        registry: NativeRegistry,
        parking: Option<parking::Parking>,
        parts: Option<LiveParts>,
        bank: Option<LiveBank>,
        notifier: Option<LiveNotifier>,
        spawner: Option<LiveVehicleSpawner>,
        story: Option<LiveStory>,
        native_phone: Option<&'static SharedNativePhone>,
        logger: ModLogger,
        state: Mutex<LiveState>,
        _tick: TickRegistration,
    }

    // SAFETY: Protected by `Mutex` / immutable after `OnceLock` publication.
    unsafe impl Sync for LiveRuntime {}
    unsafe impl Send for LiveRuntime {}

    static LIVE_RUNTIME: OnceLock<LiveRuntime> = OnceLock::new();

    /// Keeps the look of a delivered vehicle when the player gets out of it, and puts the one it was
    /// left with back on a new one.
    fn follow_looks(ctx: GameContext, rt: &LiveRuntime, st: &mut LiveState, ped: EntityHandle, now_ms: i32) {
        let save_id = SaveIdentity { slot: 1, generation: 1 };
        let Some(parts) = rt.parts.as_ref().filter(|_| ctx.has_script_handler()) else {
            return;
        };
        let is_live = |car: &Delivered| is_live_vehicle(ctx, &rt.registry, car.vehicle, car.model_hash);
        let (due, later) = std::mem::take(&mut st.redress).into_iter().partition(|next: &Redress| now_ms >= next.at_ms);
        st.redress = later;
        for mut next in due {
            let car = next.car;
            if !is_live(&car) {
                st.delivered.retain(|other| other.id != car.id);
                continue;
            }
            let now = parts.on(ctx, car.vehicle);
            let step = next.refit.step(st.looks.of(car.id), now.as_deref());
            rt.logger.info(&format!("look of car {}: {step:08x?} ({:?} parts now)", car.id, now.map(|now| now.len())));
            match step {
                RefitStep::Done => continue,
                // No longer followed, so that its kept look stays as it is.
                RefitStep::GiveUp => {
                    st.delivered.retain(|other| other.id != car.id);
                    continue;
                }
                RefitStep::Wait => {}
                RefitStep::Fit(missing) => {
                    for part in missing {
                        let args = [NativeValue::Handle(car.vehicle), NativeValue::Uint(part), NativeValue::Bool(false)];
                        let _ = ctx.call(&rt.registry, hashes::SET_VEHICLE_MOD_ADD, &args);
                    }
                }
            }
            next.at_ms = now_ms.saturating_add(REDRESS_MS);
            st.redress.push(next);
        }

        let args = [NativeValue::Handle(ped), NativeValue::Bool(false)];
        let Ok(NativeValue::Handle(vehicle)) = ctx.call(&rt.registry, hashes::GET_VEHICLE_PED_IS_IN, &args) else {
            return;
        };
        for change in st.seat.step(Some(vehicle).filter(|vehicle| vehicle.is_valid())) {
            let mine = |vehicle| st.delivered.iter().find(|car| car.vehicle == vehicle).copied().filter(is_live);
            match change {
                SeatChange::GotIn(vehicle) => {
                    st.parts_before = mine(vehicle).and_then(|car| parts.on(ctx, car.vehicle));
                }
                SeatChange::GotOut(vehicle) => {
                    let before = st.parts_before.take();
                    let is_plain_yet = |car: &Delivered| st.redress.iter().any(|next| next.car.id == car.id);
                    let Some(car) = mine(vehicle).filter(|car| !is_plain_yet(car)) else {
                        continue;
                    };
                    let Some(now) = parts.on(ctx, vehicle) else {
                        rt.logger.warn(&format!("the parts of car {} could not be read", car.id));
                        continue;
                    };
                    if let Some(change) = before.map(|before| PartsChange::between(&before, &now)) {
                        rt.logger.info(&format!(
                            "got out of car {}: {} parts, fitted {:08x?}, taken off {:08x?}",
                            car.id, now.len(), change.fitted, change.taken_off
                        ));
                    }
                    let fleet = &st.mod_state.fleet;
                    st.looks.forget_all_but(|id| fleet.cars().iter().any(|car| car.id == id));
                    if fleet.cars().iter().any(|owned| owned.id == car.id) && st.looks.keep(car.id, now) {
                        let saved = st.looks.save(&st.store, save_id).is_ok();
                        rt.logger.info(&format!("kept the look of car {}: saved={saved}", car.id));
                    }
                }
            }
        }
    }

    fn on_live_script_tick(ctx: GameContext) {
        let Some(rt) = LIVE_RUNTIME.get() else {
            return;
        };
        let Ok(mut st) = rt.state.try_lock() else {
            return;
        };

        let ped_handle = match ctx.call(&rt.registry, hashes::PLAYER_PED_ID, &[]) {
            Ok(NativeValue::Handle(h)) if h.is_valid() => h,
            _ => return,
        };
        let player_pos = match ctx.call(
            &rt.registry,
            hashes::GET_ENTITY_COORDS,
            &[NativeValue::Handle(ped_handle), NativeValue::Bool(true)],
        ) {
            Ok(NativeValue::Vec3([x, y, z])) => Point::new(x, y, z),
            _ => return,
        };
        let player_heading = match ctx.call(
            &rt.registry,
            hashes::GET_ENTITY_HEADING,
            &[NativeValue::Handle(ped_handle)],
        ) {
            Ok(NativeValue::Float(h)) => h,
            _ => 0.0,
        };
        let player_coords = [player_pos.x, player_pos.y, player_pos.z];
        let in_world = player_pos.x.abs() > 0.01 || player_pos.y.abs() > 0.01 || player_pos.z.abs() > 0.01;
        let is_playing = matches!(
            ctx.call(&rt.registry, hashes::IS_PLAYER_PLAYING, &[NativeValue::Int(0)]),
            Ok(NativeValue::Bool(true))
        );
        let is_dead = matches!(
            ctx.call(&rt.registry, hashes::IS_PLAYER_DEAD, &[NativeValue::Int(0)]),
            Ok(NativeValue::Bool(true))
        );
        let now_ms = match ctx.call(&rt.registry, hashes::GET_GAME_TIMER, &[]) {
            Ok(NativeValue::Int(t)) => t,
            _ => 0,
        };
        let bank_read = rt
            .bank
            .and_then(|b| unsafe { b.read_bank_balance() });
        let bank_balance = bank_read.unwrap_or(0);

        if !st.logged_first_tick && in_world {
            st.logged_first_tick = true;
            let wallet = rt
                .bank
                .and_then(|b| unsafe { b.read_wallet_balance() })
                .unwrap_or(0);
            rt.logger.info(&format!(
                "first live world tick #{}: pos=({:.1},{:.1},{:.1}) playing={} bank=${} wallet=${} spawner_ok={}",
                ctx.tick_number(),
                player_pos.x,
                player_pos.y,
                player_pos.z,
                is_playing,
                bank_balance,
                wallet,
                rt.spawner.is_some()
            ));
        }

        if in_world && is_playing && !is_dead {
            follow_looks(ctx, rt, &mut st, ped_handle, now_ms);
        }

        // Place clean pause-map dealership icons (BLIP_STYLE_SAFEHOUSE + BLIP_CAR sprite)
        // without permanent HUD route/waypoint clutter.
        if in_world && is_playing && now_ms > 5_000 && ctx.has_script_handler() && !st.blips_placed {
            st.blips_placed = true;
            let ms = &mut st.mod_state;
            let added = ms.markers.ensure_all(&ms.catalog, |pos, _sprite| {
                larp_native::gps::add_map_icon_blip(
                    ctx,
                    &rt.registry,
                    [pos.x, pos.y, pos.z],
                    Some(larp_native::gps::BLIP_SPRITE_CAR),
                    None,
                )
            });
            rt.logger.info(&format!("placed {added} clean dealership map icons"));
            sell_only_in_game(ctx, rt, &mut st);
        }

        // Flush any deferred pickup car blip placement/removal once on a script-handler tick.
        if in_world && is_playing && ctx.has_script_handler() {
            for old_id in st.pending_remove_blips.drain(..) {
                larp_native::gps::remove_blip(ctx, &rt.registry, old_id);
            }
            if let Some(bpos) = st.pending_delivery_blip.take() {
                if let Some(old) = st.delivery_blip.take() {
                    larp_native::gps::remove_blip(ctx, &rt.registry, old);
                }
                let blip = larp_native::gps::add_mission_vehicle_blip(
                    ctx,
                    &rt.registry,
                    bpos,
                    larp_native::gps::COLOR_YELLOW,
                );
                st.delivery_blip = blip;
                rt.logger.info(&format!(
                    "placed purchased vehicle pickup blip={blip:?} at ({:.1},{:.1},{:.1})",
                    bpos[0], bpos[1], bpos[2]
                ));
            }
        }

        // Approach-staged vehicle delivery: only submit vehicle_create.submit once the player
        // is within 95m of the showroom lot (avoiding remote unstreamed spawns), then register
        // ownership + map tracker as soon as the vehicle materializes.
        if in_world && is_playing && !is_dead && st.delivery_stage.is_some() {
            let mut spawn_now: Option<PendingVehicleSpawn> = None;
            let mut snap_blip_to: Option<[f32; 3]> = None;
            let mut boarded = false;
            let mut lost = false;
            let mut no_place = false;
            let mut arrived = None;
            if let Some(ref mut ds) = st.delivery_stage {
                let dx = player_pos.x - ds.pos[0];
                let dy = player_pos.y - ds.pos[1];
                let dist2d = (dx * dx + dy * dy).sqrt();

                if !ds.spawn_queued && dist2d <= DELIVERY_STAGE_RADIUS_M && now_ms >= ds.next_look_ms {
                    ds.next_look_ms = now_ms.saturating_add(PARKING_LOOK_EVERY_MS);
                    // Somewhere to park by the showroom, found the way the jobs find theirs.
                    match parking::for_job(
                        ctx, &rt.registry, rt.parking.as_ref(), ds.pos, player_coords, 3.0, &mut ds.search, now_ms,
                    ) {
                        Ok(placement) => {
                            ds.spawn_queued = true;
                            ds.pos = placement.pos;
                            ds.heading = placement.heading_deg;
                            snap_blip_to = Some(placement.pos);
                            spawn_now = Some(PendingVehicleSpawn {
                                model_hash: ds.model_hash,
                                placement,
                                deadline_ms: now_ms.saturating_add(SPAWN_TIMEOUT_MS),
                            });
                            rt.logger.info(&format!(
                                "staging purchased {} at {} ({:.0}m away) at {:.1?} parking_bay={}",
                                ds.display_name, ds.dealer_name, dist2d, placement.pos, placement.is_parking_bay()
                            ));
                        }
                        Err(parking::NoPlace::StillLooking) => {}
                        Err(parking::NoPlace::NothingFree) => no_place = true,
                    }
                }

                if ds.vehicle.is_searching() {
                    let found = vehicles_near(ctx, &rt.registry, ds.pos, ds.model_hash, ds.vehicle.is_hard_to_find(now_ms))
                        .into_iter()
                        .find(|&veh| ds.vehicle.found(veh, now_ms));
                    if let Some(veh) = found {
                        let ok = register_owned_vehicle(ctx, &rt.registry, veh);
                        arrived = ds.car_id.map(|id| Delivered { id, vehicle: veh, model_hash: ds.model_hash });
                        rt.logger.info(&format!(
                            "registered {} at {} (owned+not_stolen+tracked={ok})",
                            ds.display_name, ds.dealer_name
                        ));
                        if let Ok(NativeValue::Vec3(vpos)) = ctx.call(
                            &rt.registry,
                            hashes::GET_ENTITY_COORDS,
                            &[NativeValue::Handle(veh), NativeValue::Bool(true)],
                        ) {
                            snap_blip_to = Some(vpos);
                        }
                    } else {
                        ds.vehicle.gave_up(now_ms);
                    }
                }
                if let Some(veh) = ds.vehicle.handle() {
                    let exists = is_live_vehicle(ctx, &rt.registry, veh, ds.model_hash);
                    ds.vehicle.settled(now_ms, exists);
                    boarded = exists
                        && ctx.call(
                            &rt.registry,
                            hashes::GET_VEHICLE_PED_IS_IN,
                            &[NativeValue::Handle(ped_handle), NativeValue::Bool(false)],
                        ) == Ok(NativeValue::Handle(veh));
                }
                lost = ds.vehicle == StagedVehicle::Lost;
            }
            if let Some(car) = arrived {
                // One that was brought before stays as it is, and is no longer the one to go by.
                st.delivered.retain(|other| other.id != car.id);
                st.delivered.push(car);
                st.redress.retain(|next| next.car.id != car.id);
                st.redress.push(Redress { car, at_ms: now_ms.saturating_add(REDRESS_MS), refit: Refit::default() });
            }
            if no_place && end_delivery(&mut st).is_some() {
                send_notice(rt, &mut st, NO_PARKING.into());
            }
            if let Some(req) = spawn_now {
                st.pending_spawn = Some(req);
            }
            if let Some(vpos) = snap_blip_to {
                st.pending_delivery_blip = Some(vpos);
            }
            if boarded {
                rt.logger.info("player boarded their delivered vehicle");
                end_delivery(&mut st);
            } else if lost && end_delivery(&mut st).is_some() {
                send_notice(rt, &mut st, "Delivery failed. Get it from My Garage".into());
            }
        }

        // Drive any pending async vehicle spawn (REQUEST_MODEL -> HAS_MODEL_LOADED -> submit).
        let mut spawn = rt.spawner.zip(st.pending_spawn.take());
        if let Some((_, req)) = &mut spawn {
            if req.placement.became_unavailable(ctx, &rt.registry, rt.parking.as_ref()) {
                match placement_near(ctx, rt, player_coords, player_heading, req.model_hash) {
                    Ok(placement) => {
                        req.placement = placement;
                        if let Some(ds) = st.delivery_stage.as_mut() {
                            ds.pos = placement.pos;
                        }
                        st.pending_delivery_blip = Some(placement.pos);
                    }
                    Err(why) => {
                        end_delivery(&mut st);
                        send_notice(rt, &mut st, why.into());
                        spawn = None;
                    }
                }
            }
        }
        if let Some((spawner, req)) = spawn {
            let pos = req.placement.pos;
            // Seen before submitting, so it cannot be the vehicle this request creates.
            let already_there = vehicles_near(ctx, &rt.registry, pos, req.model_hash, false);
            match unsafe { spawner.try_spawn(ctx, &rt.registry, req.model_hash, pos, req.placement.heading_deg, None) } {
                SpawnSubmitResult::Queued(id) => {
                    rt.logger.info(&format!(
                        "spawned purchased vehicle model={:#x} queue_id={} at ({:.1},{:.1},{:.1}) parking_bay={}",
                        req.model_hash, id, pos[0], pos[1], pos[2], req.placement.is_parking_bay()
                    ));
                    if let Some(ds) = st.delivery_stage.as_mut() {
                        ds.vehicle.spawned(now_ms, already_there);
                    }
                }
                SpawnSubmitResult::StreamingModel | SpawnSubmitResult::QueueBusy
                    if now_ms < req.deadline_ms =>
                {
                    st.pending_spawn = Some(req);
                }
                other => {
                    let is_known = ctx.call(&rt.registry, hashes::IS_MODEL_VALID, &[NativeValue::U64(req.model_hash)]);
                    rt.logger.warn(&format!(
                        "vehicle spawn ended: {other:?} model={:#x} known to the game: {is_known:?}", req.model_hash
                    ));
                    if let Some(ds) = st.delivery_stage.as_mut() {
                        ds.vehicle.spawn_failed();
                    }
                }
            }
        }

        let mission_active = rt.story.is_some_and(|s| s.mission_active());
        // Never charge for a vehicle that cannot be delivered, or against an unreadable balance.
        let can_deliver = rt.spawner.is_some() && bank_read.is_some();
        // One delivery at a time: two new vehicles of one model could not be told apart.
        let delivery_busy = st.pending_spawn.is_some()
            || st.delivery_stage.as_ref().is_some_and(|ds| ds.vehicle.is_searching());

        // Probe nearest parked vehicle when inside a dealership radius.
        let mut observed_buf = Vec::new();
        if in_world && !st.mod_state.catalog.nearby(player_pos, 32.0).is_empty() {
            if let Some(veh) = NearbyVehicles::find(ctx, &rt.registry).closest(6.0) {
                if veh.is_valid() {
                    let model = match ctx.call(
                        &rt.registry,
                        hashes::GET_ENTITY_MODEL,
                        &[NativeValue::Handle(veh)],
                    ) {
                        Ok(NativeValue::U64(h)) => h,
                        _ => 0,
                    };
                    let vpos = match ctx.call(
                        &rt.registry,
                        hashes::GET_ENTITY_COORDS,
                        &[NativeValue::Handle(veh), NativeValue::Bool(true)],
                    ) {
                        Ok(NativeValue::Vec3([x, y, z])) => Point::new(x, y, z),
                        _ => player_pos,
                    };
                    let speed = match ctx.call(
                        &rt.registry,
                        hashes::GET_ENTITY_SPEED,
                        &[NativeValue::Handle(veh)],
                    ) {
                        Ok(NativeValue::Float(s)) => s,
                        _ => 0.0,
                    };
                    if model != 0 {
                        observed_buf.push(ObservedVehicle {
                            handle: (veh.0[0] & 0x7FFF_FFFF) as i32,
                            model_hash: model,
                            position: vpos,
                            speed_mps: speed,
                            has_driver: false,
                        });
                    }
                }
            }
        }

        if let Some(hub) = ctx.hub() {
            st.arbiter.sync_from_hub(hub);
        }
        let mut input = st.tracker.sample(sample_live_key_mask());
        let up_held = input.edge(KeyCode::Up).down || input.edge(KeyCode::PadUp).down;
        let down_held = input.edge(KeyCode::Down).down || input.edge(KeyCode::PadDown).down;
        if let Some(np) = rt.native_phone {
            np.tick(ctx.tick_number(), up_held, down_held);
        }

        let mut just_launched = false;
        if let Some(np) = rt.native_phone {
            let dealer_tag = larp_native::native_phone::namespace_to_tag(ModNamespace::WalkInDealers);
            if st.opened_from_phone && st.mod_state.is_catalog_open() && !np.focus().owns(dealer_tag) {
                st.mod_state.catalog_open_at = None;
                st.opened_from_phone = false;
                st.arbiter.release_focus(ModNamespace::WalkInDealers);
                np.set_app_open(ModNamespace::WalkInDealers, false);
            } else if np.poll_launch(ModNamespace::WalkInDealers) {
                if mission_active {
                    np.set_app_open(ModNamespace::WalkInDealers, false);
                    let msg = UiState::error_toast(&BuyError::MissionActive, Language::En);
                    send_notice(rt, &mut st, msg);
                } else if st.arbiter.acquire_focus(ModNamespace::WalkInDealers) {
                    let nearest = st
                        .mod_state
                        .catalog
                        .nearest(player_pos)
                        .or_else(|| st.mod_state.catalog.dealers().first())
                        .copied();
                    st.mod_state.catalog_open_at = nearest.map(|d| d.id);
                    st.dealer_selected = nearest
                        .and_then(|n| {
                            st.mod_state
                                .catalog
                                .dealers()
                                .iter()
                                .position(|d| d.id == n.id)
                        })
                        .unwrap_or(0);
                    st.mod_state.selected_index = 0;
                    st.mod_state.last_toast = None;
                    st.last_toast_sent = None;
                    st.delivery_choice_offer = None;
                    st.delivery_choice_idx = 0;
                    st.opened_from_phone = true;
                    st.phone_tab = TAB_CARS;
                    st.glass.begin_splash();
                    np.set_app_open(ModNamespace::WalkInDealers, true);
                    just_launched = true;
                } else {
                    np.set_app_open(ModNamespace::WalkInDealers, false);
                }
            }
        }
        // The same physical press can reach the phone and this independent input tracker.
        // Leave the tracker running so a held confirm cannot turn into a purchase on dismissal.
        input = showroom_input(
            input,
            rt.native_phone.is_some_and(|phone| phone.is_phone_open()),
            st.opened_from_phone,
        );
        let save_id = SaveIdentity { slot: 1, generation: 1 };
        let bank_ref = rt.bank;

        // The tabs, and the choice between delivery and picking up.
        let mut custom_panel: Option<larp_native::ui::UiPanel> = None;
        let mut picker_report: Option<TickReport> = None;
        if st.opened_from_phone && st.mod_state.is_catalog_open() && !just_launched {
            st.arbiter.apply_to(&mut input);

            if let Some(offer) = st.delivery_choice_offer {
                let dealer = st
                    .mod_state
                    .catalog_open_at
                    .and_then(|id| st.mod_state.catalog.dealer(id).copied())
                    .or_else(|| st.mod_state.catalog.dealers().first().copied());

                if input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Back)
                    || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadCancelB)
                {
                    st.delivery_choice_offer = None;
                } else if input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Down)
                    || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadDown)
                    || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Up)
                    || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadUp)
                {
                    st.delivery_choice_idx = 1 - st.delivery_choice_idx;
                } else if input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Enter)
                    || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Space)
                    || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadConfirmA)
                {
                    let mode = if st.delivery_choice_idx == 0 {
                        DeliveryMode::DeliverLocally
                    } else {
                        DeliveryMode::ShowroomPickup
                    };
                    st.delivery_choice_offer = None;
                    if let Some(dealer_loc) = dealer {
                        let rep = st.mod_state.execute_purchase_with_mode(
                            save_id,
                            offer,
                            &dealer_loc,
                            mode,
                            BankBalance(bank_balance),
                            !is_playing || is_dead || mission_active,
                            can_deliver,
                            !delivery_busy,
                            |amount| {
                                let b = bank_ref?;
                                unsafe { b.apply_bank_delta(-(amount as i64)) }
                            },
                            |_hash, _pos, _heading| Some(1),
                        );
                        picker_report = Some(rep);
                    }
                }

                if st.delivery_choice_offer.is_some() {
                    let dealer_name = dealer.map(|d| d.name_en).unwrap_or("Showroom");
                    let local_price = Purchase::price_for_mode(offer.price, DeliveryMode::DeliverLocally);
                    let showroom_price = Purchase::price_for_mode(offer.price, DeliveryMode::ShowroomPickup);
                    custom_panel = Some(larp_native::ui::UiPanel {
                        owner: ModNamespace::WalkInDealers,
                        title: offer.display_name.to_string(),
                        subtitle: "Choose Delivery Option (Saved to My Garage)".into(),
                        selected_index: st.delivery_choice_idx.min(1),
                        items: vec![
                            larp_native::ui::UiItem {
                                id: "deliver_local".into(),
                                label: format!("Deliver Here - ${local_price}"),
                                detail: "Discreet out-of-sight nearby road drop-off".into(),
                                enabled: true,
                            },
                            larp_native::ui::UiItem {
                                id: "deliver_showroom".into(),
                                label: format!("Pick Up at {dealer_name} - ${showroom_price}"),
                                detail: "Save $1,000 - staged at showroom lot".into(),
                                enabled: true,
                            },
                        ],
                        footer_hint: "Space: Buy | Ctrl: Back to Catalog".into(),
                    });
                }
            } else {
                if input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Left)
                    || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadLeft)
                {
                    st.phone_tab = (st.phone_tab + TABS.len() - 1) % TABS.len();
                } else if input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Right)
                    || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadRight)
                {
                    st.phone_tab = (st.phone_tab + 1) % TABS.len();
                }

                if st.phone_tab == TAB_CARS {
                    // Intercept Space/Enter on Catalog tab to open the 2-option Delivery Picker.
                    if input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Enter)
                        || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Space)
                        || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadConfirmA)
                    {
                        let offers = st.mod_state.catalog.filter(None, st.mod_state.filter_class);
                        if let Some(&offer) = offers.get(st.mod_state.selected_index.min(offers.len().saturating_sub(1))) {
                            st.delivery_choice_offer = Some(offer);
                            st.delivery_choice_idx = 0;
                            let dealer_name = st
                                .mod_state
                                .catalog_open_at
                                .and_then(|id| st.mod_state.catalog.dealer(id))
                                .map(|d| d.name_en)
                                .unwrap_or("Showroom");
                            let local_price = Purchase::price_for_mode(offer.price, DeliveryMode::DeliverLocally);
                            let showroom_price = Purchase::price_for_mode(offer.price, DeliveryMode::ShowroomPickup);
                            custom_panel = Some(larp_native::ui::UiPanel {
                                owner: ModNamespace::WalkInDealers,
                                title: offer.display_name.to_string(),
                                subtitle: "Choose Delivery Option (Saved to My Garage)".into(),
                                selected_index: 0,
                                items: vec![
                                    larp_native::ui::UiItem {
                                        id: "deliver_local".into(),
                                        label: format!("Deliver Here - ${local_price}"),
                                        detail: "Discreet out-of-sight nearby road drop-off".into(),
                                        enabled: true,
                                    },
                                    larp_native::ui::UiItem {
                                        id: "deliver_showroom".into(),
                                        label: format!("Pick Up at {dealer_name} - ${showroom_price}"),
                                        detail: "Save $1,000 - staged at showroom lot".into(),
                                        enabled: true,
                                    },
                                ],
                                footer_hint: "Space: Buy | Ctrl: Back to Catalog".into(),
                            });
                        }
                    }
                } else if st.phone_tab == TAB_CRAFT {
                    let offers = st.craft_offers.clone();
                    let count = offers.len().max(1);
                    let pressed = |input: &mut InputSnapshot, keys: &[KeyCode]| {
                        keys.iter().any(|&key| input.consume_pressed(ModNamespace::WalkInDealers, key))
                    };
                    if pressed(&mut input, &[KeyCode::Back, KeyCode::PadCancelB]) {
                        st.mod_state.catalog_open_at = None;
                        st.opened_from_phone = false;
                        st.arbiter.release_focus(ModNamespace::WalkInDealers);
                    } else if pressed(&mut input, &[KeyCode::Down, KeyCode::PadDown]) {
                        st.craft_selected = (st.craft_selected + 1) % count;
                    } else if pressed(&mut input, &[KeyCode::Up, KeyCode::PadUp]) {
                        st.craft_selected = st.craft_selected.checked_sub(1).unwrap_or(count - 1);
                    } else if pressed(&mut input, &[KeyCode::Enter, KeyCode::Space, KeyCode::PadConfirmA]) {
                        let dealer = st.mod_state.catalog_open_at.and_then(|id| st.mod_state.catalog.dealer(id).copied());
                        if let Some((dealer, &offer)) = dealer.zip(offers.get(st.craft_selected)) {
                            picker_report = Some(st.mod_state.execute_purchase_with_mode(
                                save_id,
                                offer,
                                &dealer,
                                DeliveryMode::DeliverLocally,
                                BankBalance(bank_balance),
                                !is_playing || is_dead || mission_active,
                                can_deliver,
                                !delivery_busy,
                                |amount| {
                                    let b = bank_ref?;
                                    unsafe { b.apply_bank_delta(-(amount as i64)) }
                                },
                                |_hash, _pos, _heading| Some(1),
                            ));
                        }
                    }
                    if st.mod_state.is_catalog_open() && picker_report.is_none() {
                        custom_panel = Some(UiState::boats_and_aircraft(&offers, st.craft_selected));
                    }
                } else if st.phone_tab == TAB_GARAGE {
                    // My Garage tab: unlimited saved fleet with free out-of-sight delivery anywhere!
                    let cars = st.mod_state.fleet.cars().to_vec();
                    let clen = cars.len().max(1);
                    if input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Back)
                        || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadCancelB)
                    {
                        st.mod_state.catalog_open_at = None;
                        st.opened_from_phone = false;
                        st.arbiter.release_focus(ModNamespace::WalkInDealers);
                    } else if !cars.is_empty()
                        && (input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Down)
                            || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadDown))
                    {
                        st.fleet_selected = (st.fleet_selected + 1) % clen;
                    } else if !cars.is_empty()
                        && (input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Up)
                            || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadUp))
                    {
                        st.fleet_selected = st.fleet_selected.checked_sub(1).unwrap_or(clen - 1);
                    } else if !cars.is_empty()
                        && (input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Enter)
                            || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Space)
                            || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadConfirmA))
                    {
                        if rt.spawner.is_none() {
                            send_notice(rt, &mut st, "Delivery is not available".into());
                        } else if delivery_busy {
                            send_notice(rt, &mut st, "Your last delivery is still on its way.".into());
                        } else if let Some(car) = cars
                            .get(st.fleet_selected.min(cars.len() - 1))
                            .filter(|car| was_sold_by_mistake(ctx, rt, car.model_hash))
                        {
                            refund(rt, &mut st, save_id, car.id);
                        } else if let Some(car) = cars.get(st.fleet_selected.min(cars.len() - 1)) {
                            let placement = placement_near(ctx, rt, player_coords, player_heading, car.model_hash);
                            if let Ok(placement) = placement {
                                let spot = placement.pos;
                                replace_delivery(rt, &mut st);
                                st.pending_delivery_blip = Some(spot);
                                st.delivery_stage = Some(DeliveryStage {
                                    car_id: Some(car.id),
                                    model_hash: car.model_hash,
                                    display_name: car.display_name.clone(),
                                    dealer_name: "Free Delivery".into(),
                                    pos: spot,
                                    heading: placement.heading_deg,
                                    spawn_queued: true,
                                    search: parking::JobSearch::default(),
                                    next_look_ms: 0,
                                    vehicle: StagedVehicle::default(),
                                });
                                st.pending_spawn = Some(PendingVehicleSpawn {
                                    model_hash: car.model_hash,
                                    placement,
                                    deadline_ms: now_ms.saturating_add(SPAWN_TIMEOUT_MS),
                                });
                                rt.logger.info(&format!(
                                    "My Garage free delivery: {} at ({:.1},{:.1},{:.1}) hdg={:.0}",
                                    car.display_name, spot[0], spot[1], spot[2], placement.heading_deg
                                ));
                                send_notice(
                                    rt,
                                    &mut st,
                                    "On its way, free. See your map".into(),
                                );
                            } else if let Err(why) = placement {
                                send_notice(rt, &mut st, why.into());
                            }
                        }
                    }

                    if st.mod_state.is_catalog_open() && st.phone_tab == TAB_GARAGE {
                        custom_panel = Some(UiState::my_garage(
                            &cars, st.fleet_selected, st.mod_state.last_toast.as_deref(),
                        ));
                    }
                } else if st.phone_tab == TAB_DEALERS {
                    let dealers = st.mod_state.catalog.dealers().to_vec();
                    let dlen = dealers.len().max(1);
                    if input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Back)
                        || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadCancelB)
                    {
                        st.mod_state.catalog_open_at = None;
                        st.opened_from_phone = false;
                        st.arbiter.release_focus(ModNamespace::WalkInDealers);
                    } else if input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Down)
                        || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadDown)
                    {
                        st.dealer_selected = (st.dealer_selected + 1) % dlen;
                    } else if input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Up)
                        || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadUp)
                    {
                        st.dealer_selected = st.dealer_selected.checked_sub(1).unwrap_or(dlen - 1);
                    } else if input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Enter)
                        || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::Space)
                        || input.consume_pressed(ModNamespace::WalkInDealers, KeyCode::PadConfirmA)
                    {
                        if let Some(d) = dealers.get(st.dealer_selected) {
                            st.mod_state.catalog_open_at = Some(d.id);
                            st.phone_tab = TAB_CARS;
                            send_notice(
                                rt,
                                &mut st,
                                format!("Showroom: {} (-$1k)", d.name_en),
                            );
                        }
                    }
                    if st.mod_state.is_catalog_open() && st.phone_tab == TAB_DEALERS {
                        let items = dealers
                            .iter()
                            .map(|d| {
                                let dist = player_pos.distance_to(d.center).round() as i32;
                                larp_native::ui::UiItem {
                                    id: format!("dealer_{}", d.id.0),
                                    label: d.name_en.to_string(),
                                    detail: format!("Showroom Pickup (-$1k) | {dist}m"),
                                    enabled: true,
                                }
                            })
                            .collect();
                        custom_panel = Some(larp_native::ui::UiPanel {
                            owner: ModNamespace::WalkInDealers,
                            title: "Leonida Super Autos".into(),
                            subtitle: "Showroom Pickup Locations (-$1,000)".into(),
                            selected_index: st.dealer_selected.min(dlen - 1),
                            items,
                            footer_hint: "Space: Select Showroom | Ctrl: Back".into(),
                        });
                    }
                }
            }
        }
        let mut report = if let Some(rep) = picker_report {
            rep
        } else if custom_panel.is_some() {
            TickReport {
                ui: UiFrame::empty(),
                delivery: None,
                error: None,
            }
        } else {
            let LiveState {
                mod_state,
                arbiter,
                ..
            } = &mut *st;
            let mut empty_in = larp_native::input::InputSnapshot::empty();
            let active_in = if just_launched { &mut empty_in } else { &mut input };
            mod_state.tick(
                ctx,
                active_in,
                arbiter,
                save_id,
                player_pos,
                &observed_buf,
                BankBalance(bank_balance),
                !is_playing || is_dead || mission_active,
                can_deliver,
                !delivery_busy,
                |amount| {
                    let b = bank_ref?;
                    unsafe { b.apply_bank_delta(-(amount as i64)) }
                },
                |_hash, _pos, _heading| Some(1),
            )
        };
        if !st.mod_state.is_catalog_open() {
            st.opened_from_phone = false;
            st.delivery_choice_offer = None;
        }
        if let Some(np) = rt.native_phone {
            np.set_app_open(
                ModNamespace::WalkInDealers,
                st.opened_from_phone && st.mod_state.is_catalog_open(),
            );
        }
        if let Some(delivery) = report.delivery {
            // Every purchase gets its card, though the text matches the last one.
            st.last_toast_sent = None;
            let _ = st.mod_state.fleet.save(&st.store, save_id, save_id);
            // The purchase put it at the end of the list.
            let bought = st.mod_state.fleet.cars().last().map(|car| car.id);
            replace_delivery(rt, &mut st);
            match delivery.delivery_mode {
                DeliveryMode::DeliverLocally => {
                    let placement = placement_near(ctx, rt, player_coords, player_heading, delivery.model_hash);
                    if let Ok(placement) = placement {
                        let spot = placement.pos;
                        st.pending_delivery_blip = Some(spot);
                        st.delivery_stage = Some(DeliveryStage {
                            car_id: bought,
                            model_hash: delivery.model_hash,
                            display_name: delivery.display_name.to_string(),
                            dealer_name: "Local Delivery".into(),
                            pos: spot,
                            heading: placement.heading_deg,
                            spawn_queued: true,
                            search: parking::JobSearch::default(),
                            next_look_ms: 0,
                            vehicle: StagedVehicle::default(),
                        });
                        st.pending_spawn = Some(PendingVehicleSpawn {
                            model_hash: delivery.model_hash,
                            placement,
                            deadline_ms: now_ms.saturating_add(SPAWN_TIMEOUT_MS),
                        });
                        rt.logger.info(&format!(
                            "local delivery of {} (${}) at ({:.1},{:.1},{:.1}) hdg={:.0}",
                            delivery.display_name,
                            delivery.paid_price,
                            spot[0],
                            spot[1],
                            spot[2],
                            placement.heading_deg
                        ));
                    } else if let Err(why) = placement {
                        // Paid and already in the fleet: it can be collected free later, so
                        // the "on its way" message is dropped.
                        report.ui.toast = None;
                        send_notice(rt, &mut st, why.into());
                    }
                }
                DeliveryMode::ShowroomPickup => {
                    let dpos = [delivery.spawn_pos.x, delivery.spawn_pos.y, delivery.spawn_pos.z];
                    let dx = player_pos.x - dpos[0];
                    let dy = player_pos.y - dpos[1];
                    let dist2d = (dx * dx + dy * dy).sqrt();
                    st.pending_delivery_blip = Some(dpos);
                    st.delivery_stage = Some(DeliveryStage {
                        car_id: bought,
                        model_hash: delivery.model_hash,
                        display_name: delivery.display_name.to_string(),
                        dealer_name: delivery.dealer_name.to_string(),
                        pos: dpos,
                        heading: delivery.spawn_heading,
                        spawn_queued: false,
                        search: parking::JobSearch::default(),
                        next_look_ms: 0,
                        vehicle: StagedVehicle::default(),
                    });
                    if dist2d > DELIVERY_STAGE_RADIUS_M {
                        let wp_ok = larp_native::gps::set_player_waypoint(ctx, &rt.registry, dpos);
                        rt.logger.info(&format!(
                            "deferred showroom pickup of {} (${}, -$1k) at {} ({:.0}m away, waypoint_ok={})",
                            delivery.display_name, delivery.paid_price, delivery.dealer_name, dist2d, wp_ok
                        ));
                    }
                }
            }
        }
        if let Some((_, ref toast)) = report.ui.toast {
            if st.last_toast_sent.as_deref() != Some(toast.as_str()) {
                send_notice(rt, &mut st, toast.clone());
            }
        }
        if let Some(hub) = ctx.hub() {
            st.arbiter.sync_to_hub(hub, ModNamespace::WalkInDealers);
        }
        if let Some(np) = rt.native_phone {
            let mut active_panel = custom_panel.or(report.ui.active_panel);
            if let Some(ref mut panel) = active_panel {
                if st.phone_tab == TAB_CARS && st.delivery_choice_offer.is_none() {
                    if let Some(ref msg) = st.mod_state.last_toast {
                        panel.subtitle = msg.clone();
                    }
                }
                let clock = PhoneScreenSnapshot::read_clock_hhmm(ctx, &rt.registry);
                let bal = rt
                    .bank
                    .and_then(|b| unsafe { b.read_bank_balance() })
                    .unwrap_or(0);
                let tabs = TABS.map(String::from).to_vec();
                let snap = PhoneScreenSnapshot::from_ui_panel(panel, clock, bal, tabs, st.phone_tab);
                st.glass.publish(np, ModNamespace::WalkInDealers, Some(snap));
            } else if !st.mod_state.is_catalog_open() {
                st.glass.publish(np, ModNamespace::WalkInDealers, None);
            }
        }
    }

    pub fn start_dll(image: GameImage) {
        let logger = ModLogger::open(ModNamespace::WalkInDealers);
        logger.info(&format!(
            "matched {} base={:#x} size={:#x} ts={:#x}",
            image.module_name(),
            image.base().as_ptr() as usize,
            image.size_of_image(),
            image.timestamp()
        ));
        let Ok(registry) = NativeRegistry::bind_from_image(&image, DEALERSHIP_SLICE_NATIVES) else {
            logger.warn("native prologue bind failed; remaining inactive");
            return;
        };
        let bank = LiveBank::bind(&image);
        let notifier = LiveNotifier::bind(&image);
        let spawner = LiveVehicleSpawner::bind(&image);
        let parts = LiveParts::bind(&image);
        logger.info(&format!(
            "Leonida Super Autos app: natives={} bank_ok={} notify_ok={} spawner_ok={} xgamesave_ok={}",
            DEALERSHIP_SLICE_NATIVES.len(),
            bank.is_some(),
            notifier.is_some(),
            spawner.is_some(),
            XGameSaveProbe::probe(&image).is_some()
        ));
        let Ok(tick) = TickRegistration::install(&image, on_live_script_tick) else {
            logger.warn("script_tick install/chain refused; remaining inactive");
            return;
        };
        let native_phone = tick.hub().and_then(|hub| {
            let np = SharedNativePhone::get_or_init(
                hub,
                image.base().as_ptr() as usize,
                image.size_of_image(),
            )?;
            let _ = np.register_app(ModNamespace::WalkInDealers);
            Some(np)
        });
        logger.info(&format!(
            "registered on shared tick hub slot {} (native_phone=[{}])",
            tick.slot(),
            native_phone.map(|p| p.status_summary()).unwrap_or_else(|| "none".into())
        ));
        let store_root = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("larp")
            .join("sandbox-saves");
        let store = SidecarStore::new(store_root);
        let mut mod_state = DealersMod::new(Language::En);
        let save_id = SaveIdentity { slot: 1, generation: 1 };
        if let Ok(loaded_fleet) = OwnedFleet::load(&store, save_id) {
            logger.info(&format!("loaded {} saved cars in My Garage fleet", loaded_fleet.cars().len()));
            mod_state.fleet = loaded_fleet;
        }
        let looks = Looks::load(&store, save_id).unwrap_or_else(|err| {
            logger.warn(&format!("the looks of the fleet could not be read: {err:?}"));
            Looks::default()
        });
        logger.info(&format!("vehicle looks can be kept: {}", parts.is_some()));
        let _ = LIVE_RUNTIME.set(LiveRuntime {
            registry,
            parking: parking::bind(&image),
            parts,
            bank,
            notifier,
            spawner,
            story: LiveStory::bind(&image),
            native_phone,
            logger,
            state: Mutex::new(LiveState {
                mod_state,
                tracker: InputTracker::new(),
                arbiter: InputArbiter::new(),
                glass: PhoneGlassRenderer::new(),
                opened_from_phone: false,
                phone_tab: TAB_CARS,
                craft_selected: 0,
                craft_offers: crate::catalog::BOATS_AND_AIRCRAFT.to_vec(),
                fleet_selected: 0,
                dealer_selected: 0,
                delivery_choice_offer: None,
                delivery_choice_idx: 0,
                last_toast_sent: None,
                logged_first_tick: false,
                blips_placed: false,
                pending_spawn: None,
                delivery_stage: None,
                delivery_blip: None,
                pending_delivery_blip: None,
                pending_remove_blips: Vec::new(),
                store,
                looks,
                delivered: Vec::new(),
                redress: Vec::new(),
                seat: Seat::default(),
                parts_before: None,
            }),
            _tick: tick,
        });
    }
}

larp_native::define_dll_entry!(win_entry::start_dll);
