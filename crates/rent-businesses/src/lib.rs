//! Standalone LarpCity Rent & Businesses mod (`larp_rent_businesses.dll`).

pub mod address;
pub mod catalog;
pub mod ledger;
pub mod map;
pub mod phone;
pub mod rent_clock;
pub mod takeover;

use larp_native::money::MoneyJournal;
use larp_native::ui::ModNamespace;

use crate::catalog::Catalog;
use crate::ledger::Ledger;
use crate::map::PropertyMapPins;
use crate::phone::PhoneApp;
use crate::takeover::TakeoverManager;

pub struct RentMod {
    pub catalog: Catalog,
    pub ledger: Ledger,
    pub journal: MoneyJournal,
    pub takeovers: TakeoverManager,
    pub phone: PhoneApp,
    pub pins: PropertyMapPins,
}

impl Default for RentMod {
    fn default() -> Self {
        Self::new()
    }
}

impl RentMod {
    pub fn new() -> Self {
        Self {
            catalog: Catalog::default_leonida(),
            ledger: Ledger::new(),
            journal: MoneyJournal::new(ModNamespace::RentBusinesses),
            takeovers: TakeoverManager::new(),
            phone: PhoneApp::new(),
            pins: PropertyMapPins::new(),
        }
    }
}

#[cfg(windows)]
mod win_entry {
    use std::sync::{Mutex, OnceLock};

    use super::*;
    use larp_native::bank::LiveBank;
    use larp_native::image::GameImage;
    use larp_native::input::{sample_live_key_mask, InputArbiter, InputTracker, KeyCode};
    use larp_native::log::ModLogger;
    use larp_native::native::{hashes, NativeRegistry, NativeValue, DEALERSHIP_SLICE_NATIVES};
    use larp_native::native_phone::SharedNativePhone;
    use larp_native::notify::LiveNotifier;
    use larp_native::phone_ui::glass_renderer::PhoneGlassRenderer;
    use larp_native::phone_ui::PhoneScreenSnapshot;
    use larp_native::tick::{GameContext, TickRegistration};
    use larp_native::xgamesave_hook::XGameSaveProbe;

    use crate::catalog::Point;

    struct LiveState {
        mod_state: RentMod,
        tracker: InputTracker,
        arbiter: InputArbiter,
        glass: PhoneGlassRenderer,
        last_clock_hour: Option<i32>,
        logged_first_tick: bool,
        store: larp_native::save::SidecarStore,
    }

    struct LiveRuntime {
        registry: NativeRegistry,
        bank: Option<LiveBank>,
        notifier: Option<LiveNotifier>,
        native_phone: Option<&'static SharedNativePhone>,
        logger: ModLogger,
        state: Mutex<LiveState>,
        _tick: TickRegistration,
    }

    unsafe impl Sync for LiveRuntime {}
    unsafe impl Send for LiveRuntime {}

    static LIVE_RUNTIME: OnceLock<LiveRuntime> = OnceLock::new();

    fn on_live_tick(ctx: GameContext) {
        let Some(rt) = LIVE_RUNTIME.get() else {
            return;
        };
        let Ok(mut st) = rt.state.try_lock() else {
            return;
        };

        // Publish Rent Mod's scripted hideout police-exclusion sphere to the shared hub.
        if let Some(hub) = ctx.hub() {
            let zone = st
                .mod_state
                .takeovers
                .police_exclusion()
                .map(|t| ([t.center.x, t.center.y, t.center.z], t.radius_m));
            hub.set_rent_hideout_exclusion(zone);
        }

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
        let in_world = player_pos.x.abs() > 0.01 || player_pos.y.abs() > 0.01 || player_pos.z.abs() > 0.01;

        if !st.logged_first_tick && in_world {
            st.logged_first_tick = true;
            let bank = rt
                .bank
                .and_then(|b| unsafe { b.read_bank_balance() })
                .unwrap_or(0);
            let wallet = rt
                .bank
                .and_then(|b| unsafe { b.read_wallet_balance() })
                .unwrap_or(0);
            rt.logger.info(&format!(
                "first live world tick #{}: properties={} owned={} pos=({:.1},{:.1},{:.1}) bank=${} wallet=${}",
                ctx.tick_number(),
                st.mod_state.catalog.len(),
                st.mod_state.ledger.owned_list().len(),
                player_pos.x,
                player_pos.y,
                player_pos.z,
                bank,
                wallet
            ));
        }

        // Daily passive rent collection on in-game midnight rollover (CLOCK::GET_CLOCK_HOURS).
        if in_world {
            if let Ok(NativeValue::Int(hour)) = ctx.call(&rt.registry, hashes::GET_CLOCK_HOURS, &[]) {
                if let Some(prev_hour) = st.last_clock_hour {
                    if hour < prev_hour && prev_hour >= 22 {
                        let ms = &mut st.mod_state;
                        let suspended = ms.takeovers.suspended_property();
                        let mut payout = 0u64;
                        let owned_ids: Vec<crate::catalog::PropertyId> =
                            ms.ledger.owned_ids().into_iter().collect();
                        for pid in owned_ids {
                            if suspended == Some(pid) {
                                continue;
                            }
                            if let Some(daily_rent) = ms.catalog.get(pid).map(|p| p.daily_rent) {
                                payout = payout.saturating_add(daily_rent);
                                ms.ledger.record_rent_paid(pid, daily_rent);
                            }
                        }
                        if payout > 0 {
                            let credited = rt
                                .bank
                                .and_then(|b| unsafe { b.apply_bank_delta(payout as i64) })
                                .is_some();
                            let msg = format!("Collected ${payout} daily rent");
                            rt.logger.info(&format!("{msg} (credited={credited})"));
                            if let Some(n) = rt.notifier {
                                unsafe { n.post_mobile_card("BuckMe Foreclosures", &msg, 6.0) };
                            }
                        }
                    }
                }
                st.last_clock_hour = Some(hour);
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
            if st.mod_state.phone.open && !np.is_phone_open() {
                let LiveState { mod_state, arbiter, .. } = &mut *st;
                mod_state.phone.close(arbiter);
                np.set_app_open(ModNamespace::RentBusinesses, false);
            } else if np.poll_launch(ModNamespace::RentBusinesses) {
                let LiveState { mod_state, arbiter, glass, .. } = &mut *st;
                if mod_state.phone.open(arbiter) {
                    np.set_app_open(ModNamespace::RentBusinesses, true);
                    glass.begin_splash();
                    just_launched = true;
                } else {
                    np.set_app_open(ModNamespace::RentBusinesses, false);
                }
            }
        }

        let (frame, action) = {
            let LiveState {
                mod_state,
                arbiter,
                ..
            } = &mut *st;
            let suspended = mod_state.takeovers.suspended_property();
            if just_launched {
                let mut empty_in = larp_native::input::InputSnapshot::empty();
                mod_state.phone.tick(
                    &mut empty_in,
                    arbiter,
                    &mod_state.catalog,
                    &mod_state.ledger,
                    player_pos,
                    suspended,
                )
            } else {
                mod_state.phone.tick(
                    &mut input,
                    arbiter,
                    &mod_state.catalog,
                    &mod_state.ledger,
                    player_pos,
                    suspended,
                )
            }
        };
        if let Some(np) = rt.native_phone {
            np.set_app_open(ModNamespace::RentBusinesses, st.mod_state.phone.open);
        }
        if let Some(hub) = ctx.hub() {
            st.arbiter.sync_to_hub(hub, ModNamespace::RentBusinesses);
        }

        let post_note = |msg: &str| {
            rt.logger.info(msg);
            if let Some(n) = rt.notifier {
                unsafe { n.post_mobile_card("BuckMe Foreclosures", msg, 5.0) };
            }
        };
        let save_id = larp_native::save::SaveIdentity { slot: 1, generation: 1 };
        let bank_ref = rt.bank;
        match action {
            crate::phone::PhoneAction::BuyConfirmed(prop_id) => {
                if let Some(prop) = st.mod_state.catalog.get(prop_id).cloned() {
                    let bal = bank_ref
                        .and_then(|b| unsafe { b.read_bank_balance() })
                        .unwrap_or(0);
                    let res = {
                        let ms = &mut st.mod_state;
                        ms.ledger.buy(
                            &ms.catalog,
                            &mut ms.journal,
                            save_id,
                            prop.id,
                            bal,
                            false,
                            |amt| bank_ref.and_then(|b| unsafe { b.apply_bank_delta(-(amt as i64)) }),
                        )
                    };
                    match res {
                        Ok(paid) => {
                            let blob = st.mod_state.ledger.encode();
                            let _ = st.store.commit(save_id, save_id, ModNamespace::RentBusinesses, &blob);
                            post_note(&format!("Bought {} (${paid} | +${}/day)", prop.address, prop.daily_rent));
                        }
                        Err(_) => {
                            post_note(&format!("Need ${} in BuckMe Bank (have ${bal})", prop.price));
                        }
                    }
                }
            }
            crate::phone::PhoneAction::SellConfirmed(prop_id) => {
                if let Some(prop) = st.mod_state.catalog.get(prop_id).cloned() {
                    let bal = bank_ref
                        .and_then(|b| unsafe { b.read_bank_balance() })
                        .unwrap_or(0);
                    let sell_res = {
                        let ms = &mut st.mod_state;
                        ms.ledger.sell(
                            &mut ms.journal,
                            save_id,
                            prop.id,
                            bal,
                            false,
                            |amt| bank_ref.and_then(|b| unsafe { b.apply_bank_delta(amt as i64) }),
                        )
                    };
                    if let Ok(refund) = sell_res {
                        let blob = st.mod_state.ledger.encode();
                        let _ = st.store.commit(save_id, save_id, ModNamespace::RentBusinesses, &blob);
                        post_note(&format!("Sold {} for ${refund}", prop.address));
                    }
                }
            }
            crate::phone::PhoneAction::SetWaypoint { property_id, target } => {
                let ok = larp_native::gps::set_player_waypoint(
                    ctx,
                    &rt.registry,
                    [target.x, target.y, target.z],
                );
                post_note(&format!(
                    "{} waypoint to property #{}",
                    if ok { "Set map" } else { "Queued" },
                    property_id.0
                ));
            }
            crate::phone::PhoneAction::None | crate::phone::PhoneAction::Closed => {}
        }

        if let Some(np) = rt.native_phone {
            if let Some(panel) = &frame.active_panel {
                let clock = PhoneScreenSnapshot::read_clock_hhmm(ctx, &rt.registry);
                let bal = rt
                    .bank
                    .and_then(|b| unsafe { b.read_total_money() })
                    .unwrap_or(0);
                let active_tab = match st.mod_state.phone.page {
                    crate::phone::PhonePage::Mine => 0,
                    crate::phone::PhonePage::Here => 1,
                    crate::phone::PhonePage::ForSale => 2,
                };
                let tabs = vec!["Mine".into(), "Here".into(), "For Sale".into()];
                let snap = PhoneScreenSnapshot::from_ui_panel(panel, clock, bal, tabs, active_tab);
                st.glass.publish(np, ModNamespace::RentBusinesses, Some(snap));
            } else {
                st.glass.publish(np, ModNamespace::RentBusinesses, None);
            }
        }
    }

    pub fn start_dll(image: GameImage) {
        let logger = ModLogger::open(ModNamespace::RentBusinesses);
        logger.info(&format!(
            "matched {} base={:#x} size={:#x}",
            image.module_name(),
            image.base().as_ptr() as usize,
            image.size_of_image()
        ));
        let Ok(registry) = NativeRegistry::bind_from_image(&image, DEALERSHIP_SLICE_NATIVES) else {
            logger.warn("native prologue bind failed; remaining inactive");
            return;
        };
        let bank = LiveBank::bind(&image);
        let notifier = LiveNotifier::bind(&image);
        logger.info(&format!(
            "BuckMe Foreclosures app: bank_ok={} notify_ok={} xgamesave_ok={}",
            bank.is_some(),
            notifier.is_some(),
            XGameSaveProbe::probe(&image).is_some()
        ));
        let Ok(tick) = TickRegistration::install(&image, on_live_tick) else {
            logger.warn("script_tick install/chain refused; remaining inactive");
            return;
        };
        let native_phone = tick.hub().and_then(|hub| {
            let np = SharedNativePhone::get_or_init(
                hub,
                image.base().as_ptr() as usize,
                image.size_of_image(),
            )?;
            let _ = np.register_app(ModNamespace::RentBusinesses);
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
        let store = larp_native::save::SidecarStore::new(store_root);
        let mut mod_state = RentMod::new();
        let save_id = larp_native::save::SaveIdentity { slot: 1, generation: 1 };
        if let Ok(Some(blob)) = store.load(save_id, ModNamespace::RentBusinesses) {
            if let Ok(loaded) = crate::ledger::Ledger::decode(&blob) {
                logger.info(&format!("restored {} owned properties from sidecar", loaded.owned_list().len()));
                mod_state.ledger = loaded;
            }
        }
        let _ = LIVE_RUNTIME.set(LiveRuntime {
            registry,
            bank,
            notifier,
            native_phone,
            logger,
            state: Mutex::new(LiveState {
                mod_state,
                tracker: InputTracker::new(),
                arbiter: InputArbiter::new(),
                glass: PhoneGlassRenderer::new(),
                last_clock_hour: None,
                logged_first_tick: false,
                store,
            }),
            _tick: tick,
        });
    }
}

larp_native::define_dll_entry!(win_entry::start_dll);
