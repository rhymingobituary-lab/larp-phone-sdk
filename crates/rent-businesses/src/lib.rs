//! Standalone LarpCity Rent & Businesses mod (`larp_rent_businesses.dll`).

pub mod address;
#[cfg(any(windows, test))]
mod arrival;
pub mod catalog;
pub mod ledger;
pub mod map;
pub mod phone;
pub mod rent_clock;
pub mod settings;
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
    use std::time::{Duration, Instant};

    use super::*;
    use larp_native::bank::LiveBank;
    use larp_native::image::GameImage;
    use larp_native::input::{sample_live_key_mask, InputArbiter, InputTracker, KeyCode};
    use larp_native::log::ModLogger;
    use larp_native::money::refusal_message;
    use larp_native::native::{hashes, NativeRegistry, NativeValue, DEALERSHIP_SLICE_NATIVES};
    use larp_native::native_phone::SharedNativePhone;
    use larp_native::notify::LiveNotifier;
    use larp_native::phone_ui::glass_renderer::PhoneGlassRenderer;
    use larp_native::phone_ui::PhoneScreenSnapshot;
    use larp_native::save::SaveIdentity;
    use larp_native::story::LiveStory;
    use larp_native::tick::{GameContext, TickRegistration};
    use larp_native::xgamesave_hook::XGameSaveProbe;

    use crate::arrival::{SaleArrival, NOTICE_DURATION};
    use crate::catalog::Point;
    use crate::ledger::LedgerError;
    use crate::phone::PhonePage;
    use crate::settings::{AppSettings, RECORD_NAME as SETTINGS_RECORD};
    use crate::rent_clock::{day_number, RentClock};

    /// How long the in-game date must stay the same before it counts. The date can briefly be wrong
    /// while a save loads.
    const DATE_SETTLE: Duration = Duration::from_secs(5);
    const RENT_RETRY: Duration = Duration::from_secs(10);

    struct LiveState {
        mod_state: RentMod,
        tracker: InputTracker,
        arbiter: InputArbiter,
        glass: PhoneGlassRenderer,
        sale_arrival: SaleArrival,
        /// In-game day last seen, and since when.
        today: Option<(u32, Instant)>,
        rent_retry_at: Option<Instant>,
        save_name: Option<String>,
        logged_first_tick: bool,
        store: larp_native::save::SidecarStore,
    }

    struct LiveRuntime {
        registry: NativeRegistry,
        bank: Option<LiveBank>,
        story: Option<LiveStory>,
        notifier: Option<LiveNotifier>,
        native_phone: Option<&'static SharedNativePhone>,
        logger: ModLogger,
        state: Mutex<LiveState>,
        _tick: TickRegistration,
    }

    unsafe impl Sync for LiveRuntime {}
    unsafe impl Send for LiveRuntime {}

    static LIVE_RUNTIME: OnceLock<LiveRuntime> = OnceLock::new();

    fn game_day(ctx: GameContext, registry: &NativeRegistry) -> Option<u32> {
        let read = |hash| match ctx.call(registry, hash, &[]) {
            Ok(NativeValue::Int(v)) => Some(v),
            _ => None,
        };
        Some(day_number(
            read(hashes::GET_CLOCK_YEAR)?,
            read(hashes::GET_CLOCK_MONTH)?,
            read(hashes::GET_CLOCK_DAY_OF_MONTH)?,
        ))
    }

    /// Pays the day's rent once the in-game date has moved on. The day only counts as paid when the
    /// bank took the money.
    fn collect_rent(rt: &LiveRuntime, st: &mut LiveState, today: u32, save_id: SaveIdentity) {
        let now = Instant::now();
        let since = match st.today {
            Some((day, since)) if day == today => since,
            _ => {
                st.today = Some((today, now));
                return;
            }
        };
        if now.duration_since(since) < DATE_SETTLE
            || st.mod_state.ledger.last_paid_day() == Some(today)
            || st.rent_retry_at.is_some_and(|at| now < at)
        {
            return;
        }

        let suspended = st.mod_state.takeovers.suspended_property();
        let mut ledger = st.mod_state.ledger.clone();
        let payments = RentClock::advance_with_modifier(
            today,
            &st.mod_state.catalog,
            &mut ledger,
            suspended,
            st.mod_state.phone.settings.rent_modifier,
        );
        let total: u64 = payments.iter().map(|p| p.amount).sum();
        if total > 0 {
            if rt.bank.and_then(|b| unsafe { b.apply_bank_delta(total as i64) }).is_none() {
                st.rent_retry_at = Some(now + RENT_RETRY);
                rt.logger.warn(&format!("bank refused ${total} rent; retrying"));
                return;
            }
            for payment in &payments {
                ledger.record_rent_paid(payment.property_id, payment.amount);
            }
        }
        st.rent_retry_at = None;
        st.mod_state.ledger = ledger;
        if !st.mod_state.ledger.owned_ids().is_empty() {
            let blob = st.mod_state.ledger.encode();
            let _ = st.store.commit(save_id, save_id, ModNamespace::RentBusinesses, &blob);
        }
        if total > 0 {
            let msg = format!("Collected ${total} daily rent");
            rt.logger.info(&msg);
            if let Some(n) = rt.notifier {
                unsafe { n.post_mobile_card("BuckMe Foreclosures", &msg, 6.0) };
            }
        }
    }

    fn payment_error(err: &LedgerError) -> String {
        refusal_message(match err {
            LedgerError::Money(money) => Some(money),
            _ => None,
        })
    }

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
            _ => {
                st.sale_arrival = SaleArrival::default();
                return;
            }
        };
        let player_pos = match ctx.call(
            &rt.registry,
            hashes::GET_ENTITY_COORDS,
            &[NativeValue::Handle(ped_handle), NativeValue::Bool(true)],
        ) {
            Ok(NativeValue::Vec3([x, y, z])) => Point::new(x, y, z),
            _ => {
                st.sale_arrival = SaleArrival::default();
                return;
            }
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

        let save_id = SaveIdentity { slot: 1, generation: 1 };
        let is_playing = matches!(
            ctx.call(&rt.registry, hashes::IS_PLAYER_PLAYING, &[NativeValue::Int(0)]),
            Ok(NativeValue::Bool(true))
        );
        if in_world && is_playing {
            if let Some(today) = game_day(ctx, &rt.registry) {
                collect_rent(rt, &mut st, today, save_id);
            }
            // Ownership is still shared by all saves. This records how the game names the save in
            // use, which has to be known before it can be kept per save.
            let save_name = rt.story.and_then(|s| s.active_save_name());
            if save_name != st.save_name {
                rt.logger.info(&format!("active save: {save_name:?}"));
                st.save_name = save_name;
            }
        }
        let mission_active = rt.story.is_some_and(|s| s.mission_active());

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
            let now = Instant::now();
            let phone_open = np.is_phone_open();
            let app_open = np.is_app_open();
            let on_foot = in_world && is_playing && !mission_active && matches!(
                ctx.call(
                    &rt.registry,
                    hashes::GET_VEHICLE_PED_IS_IN,
                    &[NativeValue::Handle(ped_handle), NativeValue::Bool(false)],
                ),
                Ok(NativeValue::Handle(handle)) if !handle.is_valid()
            );
            let LiveState { mod_state, sale_arrival, arbiter, glass, .. } = &mut *st;
            let can_use_shortcut = on_foot && !app_open && arbiter.focused().is_none();
            if !can_use_shortcut {
                sale_arrival.cancel_shortcut();
            }
            if let Some(id) = sale_arrival.observe(
                &mod_state.catalog,
                &mod_state.ledger,
                player_pos,
                can_use_shortcut && !phone_open && rt.notifier.is_some(),
            ) {
                if let (Some(n), Some(entry)) = (rt.notifier, mod_state.catalog.get_listing(id)) {
                    // Put the venue name in the title so the instruction can fit the stock card.
                    let posted = unsafe {
                        n.post_mobile_card(
                            &entry.name,
                            "For sale! Press Up Arrow for details.",
                            NOTICE_DURATION.as_secs_f32(),
                        )
                    };
                    if posted {
                        sale_arrival.notice_posted(now);
                        rt.logger.info(&format!("arrived at sale listing #{} ({})", id.0, entry.name));
                    }
                }
            }
            // Up retains its stock phone-open action. Wait for the handset before taking focus.
            if can_use_shortcut && input.edge(KeyCode::Up).just_pressed {
                sale_arrival.accept_notice(now);
            }

            if mod_state.phone.open && !phone_open {
                mod_state.phone.close(arbiter);
                np.set_app_open(ModNamespace::RentBusinesses, false);
            } else if np.poll_launch(ModNamespace::RentBusinesses) {
                sale_arrival.cancel_shortcut();
                if mod_state.phone.open(arbiter) {
                    np.set_app_open(ModNamespace::RentBusinesses, true);
                    glass.begin_splash();
                    just_launched = true;
                } else {
                    np.set_app_open(ModNamespace::RentBusinesses, false);
                }
            } else if phone_open && can_use_shortcut {
                if let Some(id) = sale_arrival.pending_listing(now) {
                    sale_arrival.cancel_shortcut();
                    if mod_state.phone.open_nearby(
                        arbiter, &mod_state.catalog, &mod_state.ledger, player_pos, id,
                    ) {
                        np.set_app_open(ModNamespace::RentBusinesses, true);
                        just_launched = true;
                        rt.logger.info(&format!("opened Nearby from arrival notice for #{}", id.0));
                    }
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
        let bank_ref = rt.bank;
        match action {
            crate::phone::PhoneAction::BuyConfirmed(prop_id) => {
                if let Some(prop) = st.mod_state.catalog.get(prop_id).cloned() {
                    let bal = bank_ref
                        .and_then(|b| unsafe { b.read_bank_balance() });
                    let res = {
                        let ms = &mut st.mod_state;
                        ms.ledger.buy(
                            &ms.catalog,
                            &mut ms.journal,
                            save_id,
                            prop.id,
                            bal.unwrap_or(0),
                            mission_active,
                            |amt| bank_ref.and_then(|b| unsafe { b.apply_bank_delta(-(amt as i64)) }),
                        )
                    };
                    match res {
                        Ok(paid) => {
                            let blob = st.mod_state.ledger.encode();
                            let _ = st.store.commit(save_id, save_id, ModNamespace::RentBusinesses, &blob);
                            let rent = st.mod_state.phone.settings.rent_modifier.apply(prop.daily_rent);
                            post_note(&format!("Bought {} (${paid} | +${rent}/day)", prop.name));
                        }
                        Err(_) if bal.is_none() => post_note(&refusal_message(None)),
                        Err(err) => post_note(&payment_error(&err)),
                    }
                }
            }
            crate::phone::PhoneAction::SellConfirmed(prop_id) => {
                if let Some(prop) = st.mod_state.catalog.get(prop_id).cloned() {
                    let bal = bank_ref
                        .and_then(|b| unsafe { b.read_bank_balance() });
                    let sell_res = {
                        let ms = &mut st.mod_state;
                        ms.ledger.sell(
                            &mut ms.journal,
                            save_id,
                            prop.id,
                            bal.unwrap_or(0),
                            mission_active,
                            |amt| bank_ref.and_then(|b| unsafe { b.apply_bank_delta(amt as i64) }),
                        )
                    };
                    match sell_res {
                        Ok(refund) => {
                            let blob = st.mod_state.ledger.encode();
                            let _ = st.store.commit(save_id, save_id, ModNamespace::RentBusinesses, &blob);
                            post_note(&format!("Sold {} for ${refund}", prop.name));
                        }
                        Err(_) if bal.is_none() => post_note(&refusal_message(None)),
                        Err(err) => post_note(&payment_error(&err)),
                    }
                }
            }
            crate::phone::PhoneAction::SetWaypoint { property_id, target } => {
                let ok = larp_native::gps::set_player_waypoint(
                    ctx,
                    &rt.registry,
                    [target.x, target.y, target.z],
                );
                if let Some(entry) = st.mod_state.catalog.get_listing(property_id) {
                    let status = if ok { "Waypoint set" } else { "Waypoint queued" };
                    post_note(&format!("{status} for {}", entry.name));
                }
            }
            crate::phone::PhoneAction::SettingsChanged { previous } => {
                let settings = st.mod_state.phone.settings;
                match st.store.commit_named(
                    save_id,
                    save_id,
                    ModNamespace::RentBusinesses,
                    SETTINGS_RECORD,
                    &settings.encode(),
                ) {
                    Ok(()) => {
                        st.mod_state.takeovers.set_settings(settings.raids);
                        rt.logger.info(&format!("saved BuckMe settings: {settings:?}"));
                    }
                    Err(err) => {
                        st.mod_state.phone.settings = previous;
                        rt.logger.warn(&format!("BuckMe settings write failed: {err:?}"));
                        post_note("Could not save settings.");
                    }
                }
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
                let active_tab = st.mod_state.phone.page.index();
                let tabs = PhonePage::ALL.iter().map(|page| page.caption().to_string()).collect();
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
        let mut mod_state = RentMod::new();
        if mod_state.catalog.is_empty() {
            logger.warn("no business listings embedded; rebuild with LARP_RENT_CATALOG_SOURCE");
            return;
        }
        let Ok(registry) = NativeRegistry::bind_from_image(&image, DEALERSHIP_SLICE_NATIVES) else {
            logger.warn("native prologue bind failed; remaining inactive");
            return;
        };
        let bank = LiveBank::bind(&image);
        let story = LiveStory::bind(&image);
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
        let save_id = SaveIdentity { slot: 1, generation: 1 };
        if let Ok(Some(blob)) = store.load(save_id, ModNamespace::RentBusinesses) {
            if let Ok(loaded) = crate::ledger::Ledger::decode(&blob) {
                logger.info(&format!("restored {} owned properties from sidecar", loaded.owned_list().len()));
                mod_state.catalog.restore_legacy_owned(&loaded.owned_ids());
                mod_state.ledger = loaded;
            }
        }
        match store.load_named(save_id, ModNamespace::RentBusinesses, SETTINGS_RECORD) {
            Ok(Some(bytes)) => match AppSettings::decode(&bytes) {
                Some(settings) => {
                    mod_state.phone.settings = settings;
                    mod_state.takeovers.set_settings(settings.raids);
                }
                None => logger.warn("invalid BuckMe settings record; using defaults"),
            },
            Ok(None) => {}
            Err(err) => logger.warn(&format!("BuckMe settings read failed: {err:?}")),
        }
        let _ = LIVE_RUNTIME.set(LiveRuntime {
            registry,
            bank,
            story,
            notifier,
            native_phone,
            logger,
            state: Mutex::new(LiveState {
                mod_state,
                tracker: InputTracker::new(),
                arbiter: InputArbiter::new(),
                glass: PhoneGlassRenderer::new(),
                sale_arrival: SaleArrival::default(),
                today: None,
                rent_retry_at: None,
                save_name: None,
                logged_first_tick: false,
                store,
            }),
            _tick: tick,
        });
    }
}

larp_native::define_dll_entry!(win_entry::start_dll);
