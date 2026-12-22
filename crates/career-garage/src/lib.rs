//! Standalone LarpCity Jobs, Showrooms & Garage mod (`larp_career_garage.dll`).

pub mod garage;
pub mod jobs;
pub mod menu;
pub mod pay;
pub mod progress;
pub mod shift;
pub mod showrooms;
pub mod venues;

use larp_native::money::MoneyJournal;
use larp_native::ui::ModNamespace;

use crate::garage::Garage;
use crate::menu::CareerMenu;
use crate::progress::Progress;
use crate::shift::Shift;

pub struct CareerMod {
    pub menu: CareerMenu,
    pub progress: Progress,
    pub garage: Garage,
    pub journal: MoneyJournal,
    pub active_shift: Option<Shift>,
}

impl Default for CareerMod {
    fn default() -> Self {
        Self::new()
    }
}

impl CareerMod {
    pub fn new() -> Self {
        Self {
            menu: CareerMenu::new(),
            progress: Progress::new(),
            garage: Garage::new(),
            journal: MoneyJournal::new(ModNamespace::CareerGarage),
            active_shift: None,
        }
    }
}

#[cfg(windows)]
mod win_entry {
    use std::collections::VecDeque;
    use std::sync::{Mutex, OnceLock};

    use super::*;
    use larp_native::bank::LiveBank;
    use larp_native::gps;
    use larp_native::image::GameImage;
    use larp_native::input::{sample_live_key_mask, InputArbiter, InputTracker, KeyCode};
    use larp_native::log::ModLogger;
    use larp_native::money::{refusal_message, MoneyError};
    use larp_native::native::{hashes, EntityHandle, NativeRegistry, NativeValue, DEALERSHIP_SLICE_NATIVES};
    use larp_native::native_phone::SharedNativePhone;
    use larp_native::notify::LiveNotifier;
    use larp_native::phone_ui::glass_renderer::PhoneGlassRenderer;
    use larp_native::phone_ui::PhoneScreenSnapshot;
    use larp_native::save::{SaveIdentity, SidecarStore};
    use larp_native::spawn::{
        is_live_vehicle, keep_vehicle, register_owned_vehicle, release_vehicle, vehicles_near,
        LiveVehicleSpawner, SpawnSubmitResult,
    };
    use larp_native::staging::StagedVehicle;
    use larp_native::story::LiveStory;
    use larp_native::tick::{GameContext, TickRegistration};

    const ARRIVAL_RADIUS_M: f32 = 18.0;
    const VENUE_SPAWN_RADIUS_M: f32 = 95.0;
    const VENUE_PROMPT_RADIUS_M: f32 = 28.0;
    const VENUE_BOARD_RADIUS_M: f32 = 45.0;
    const BUCKME_POPUP_DELAY_MS: i32 = 2_500;
    const SPAWN_TIMEOUT_MS: i32 = 12_000;

    struct PendingVehicleSpawn {
        model_hash: u64,
        pos: [f32; 3],
        heading: f32,
        label: String,
        deadline_ms: i32,
        /// Spawns the current [`VenuePickupStage`]'s work vehicle, which is announced on arrival
        /// rather than on delivery.
        for_stage: bool,
        preset_hash: Option<u32>,
    }

    const NO_DELIVERY: &str = "Vehicle delivery is not available on this game build";

    /// A vehicle the player owns, spawned but not yet found and registered to them.
    struct OwnedDelivery {
        model_hash: u64,
        pos: [f32; 3],
        label: String,
        vehicle: StagedVehicle,
    }

    /// Part slots logged once a work vehicle settles; all empty would mean it has no body.
    /// The `slot_` entries hold body parts, but their names have not been recovered.
    const BODY_SLOTS: [(&str, u32); 5] = [
        ("chassis", 0xD418_625E),
        ("doors", 0x87C4_912B),
        ("roof", 0xBC96_A7E5),
        ("slot_a657751c", 0xA657_751C),
        ("slot_63e56ddf", 0x63E5_6DDF),
    ];

    struct VenuePickupStage {
        venue: crate::venues::JobVenue,
        spec: crate::venues::JobVehicleSpec,
        staged_pos: [f32; 3],
        spawn_queued: bool,
        vehicle: StagedVehicle,
        arrived_prompt_sent: bool,
        pending_route: Option<(crate::jobs::Point, String)>,
    }

    struct PendingBuckMePopup {
        deliver_at_ms: i32,
        body: String,
    }

    struct PendingMissionBlip {
        pos: [f32; 3],
        is_vehicle: bool,
        color: u32,
    }

    struct LiveState {
        mod_state: CareerMod,
        tracker: InputTracker,
        arbiter: InputArbiter,
        glass: PhoneGlassRenderer,
        logged_first_tick: bool,
        pending_spawns: VecDeque<PendingVehicleSpawn>,
        owned_deliveries: Vec<OwnedDelivery>,
        venue_stage: Option<VenuePickupStage>,
        /// The boarded work vehicle and its model, kept from despawning until the shift ends.
        work_vehicle: Option<(EntityHandle, u64)>,
        /// Work vehicles to hand back to the game on the next visit with a script handler.
        pending_releases: Vec<(EntityHandle, u64)>,
        mission_active: bool,
        active_venue_name: String,
        active_mission_blip: Option<i32>,
        pending_mission_blip: Option<PendingMissionBlip>,
        pending_remove_blips: Vec<i32>,
        active_objective_label: String,
        pending_buckme_popup: Option<PendingBuckMePopup>,
        was_dead: bool,
        store: SidecarStore,
    }

    struct LiveRuntime {
        registry: NativeRegistry,
        bank: Option<LiveBank>,
        notifier: Option<LiveNotifier>,
        spawner: Option<LiveVehicleSpawner>,
        story: Option<LiveStory>,
        native_phone: Option<&'static SharedNativePhone>,
        logger: ModLogger,
        state: Mutex<LiveState>,
        _tick: TickRegistration,
    }

    unsafe impl Sync for LiveRuntime {}
    unsafe impl Send for LiveRuntime {}

    static LIVE_RUNTIME: OnceLock<LiveRuntime> = OnceLock::new();

    fn buckme_sender_for(job: crate::jobs::JobKind, venue_name: &str) -> String {
        if !venue_name.is_empty() {
            return venue_name.to_string();
        }
        match job {
            crate::jobs::JobKind::Taxi => "Paradise Taxi".into(),
            crate::jobs::JobKind::Pizza => "Pizza Pete".into(),
            crate::jobs::JobKind::Mail => "U.S. National Mail".into(),
            crate::jobs::JobKind::Truck => "Frank's Freight".into(),
            crate::jobs::JobKind::CarDelivery => "Rideout Customs".into(),
        }
    }

    /// Lists the part fitted in each of [`BODY_SLOTS`], for diagnosing body-less vehicles.
    fn describe_body_parts(ctx: GameContext, registry: &NativeRegistry, vehicle: EntityHandle) -> String {
        BODY_SLOTS
            .map(|(name, slot)| {
                let part = ctx.call(
                    registry,
                    hashes::GET_CURRENT_MOD_ITEM_IN_SLOT_ON_VEHICLE,
                    &[NativeValue::Handle(vehicle), NativeValue::Hash(slot)],
                );
                match part {
                    Ok(NativeValue::Uint(0)) => format!("{name}=empty"),
                    Ok(NativeValue::Uint(u32::MAX)) => format!("{name}=no-vehicle"),
                    Ok(NativeValue::Uint(hash)) => format!("{name}={hash:#010x}"),
                    other => format!("{name}={other:?}"),
                }
            })
            .join(" ")
    }

    fn format_dollars(amount: u64) -> String {
        let s = amount.to_string();
        let mut out = String::with_capacity(s.len() + s.len() / 3);
        for (i, ch) in s.chars().enumerate() {
            let rem = s.len() - i;
            if i > 0 && rem.is_multiple_of(3) {
                out.push(',');
            }
            out.push(ch);
        }
        out
    }

    fn clear_mission_nav(
        ctx: GameContext,
        registry: &NativeRegistry,
        st: &mut LiveState,
    ) {
        let _ = gps::stop_gps_route(ctx, registry, gps::WAGESLAVE_GPS_SLOT);
        st.pending_mission_blip = None;
        if let Some(bid) = st.active_mission_blip.take() {
            if !ctx.has_script_handler() || !gps::remove_blip(ctx, registry, bid) {
                st.pending_remove_blips.push(bid);
            }
        }
    }

    fn flush_pending_script_work(ctx: GameContext, rt: &LiveRuntime, st: &mut LiveState) {
        if !ctx.has_script_handler() {
            return;
        }
        for (vehicle, model_hash) in std::mem::take(&mut st.pending_releases) {
            if is_live_vehicle(ctx, &rt.registry, vehicle, model_hash) {
                release_vehicle(ctx, &rt.registry, vehicle);
            }
        }
        if !st.pending_remove_blips.is_empty() {
            let to_remove = std::mem::take(&mut st.pending_remove_blips);
            for bid in to_remove {
                let _ = gps::remove_blip(ctx, &rt.registry, bid);
            }
        }
        if let Some(req) = st.pending_mission_blip.take() {
            if let Some(old_bid) = st.active_mission_blip.take() {
                let _ = gps::remove_blip(ctx, &rt.registry, old_bid);
            }
            let placed = if req.is_vehicle {
                gps::add_mission_vehicle_blip(ctx, &rt.registry, req.pos, req.color)
            } else {
                gps::add_mission_leg_blip(ctx, &rt.registry, req.pos, req.color)
            };
            if placed.is_some() {
                st.active_mission_blip = placed;
                rt.logger.info(&format!(
                    "placed mission blip {:?} (vehicle={}) at ({:.1},{:.1},{:.1})",
                    placed, req.is_vehicle, req.pos[0], req.pos[1], req.pos[2]
                ));
            } else {
                st.pending_mission_blip = Some(req);
            }
        }
    }

    fn apply_mission_route(
        ctx: GameContext,
        rt: &LiveRuntime,
        st: &mut LiveState,
        target: crate::jobs::Point,
        is_vehicle_icon: bool,
        card_title: &str,
        label: &str,
    ) {
        clear_mission_nav(ctx, &rt.registry, st);
        let pos = [target.x, target.y, target.z];
        let gps_ok = gps::start_mission_gps_route(
            ctx,
            &rt.registry,
            gps::WAGESLAVE_GPS_SLOT,
            gps::COLOR_OBJECTIVE,
            pos,
        );
        st.pending_mission_blip = Some(PendingMissionBlip {
            pos,
            is_vehicle: is_vehicle_icon,
            color: gps::COLOR_OBJECTIVE,
        });
        flush_pending_script_work(ctx, rt, st);
        st.active_objective_label = label.to_string();
        rt.logger.info(&format!(
            "mission route set: [{card_title}] '{label}' -> ({:.1},{:.1},{:.1}) gps_ok={} blip={:?} deferred={}",
            target.x,
            target.y,
            target.z,
            gps_ok,
            st.active_mission_blip,
            st.pending_mission_blip.is_some()
        ));
        if let Some(n) = rt.notifier {
            let toast_line = format!("{card_title}: {label}");
            unsafe {
                n.post_toast(&toast_line, 6.5);
                n.post_mobile_card(card_title, label, 5.5);
            }
        }
    }

    /// Drops the shift's work vehicle: cancels its spawn, or hands it back to the game.
    fn retire_work_vehicle(st: &mut LiveState) {
        st.pending_spawns.retain(|req| !req.for_stage);
        if let Some(vs) = st.venue_stage.take() {
            let staged = vs.vehicle.handle().map(|veh| (veh, vs.spec.model_hash));
            st.pending_releases.extend(staged);
        }
        let boarded = st.work_vehicle.take();
        st.pending_releases.extend(boarded);
    }

    fn post_note(rt: &LiveRuntime, msg: &str) {
        rt.logger.info(msg);
        if let Some(n) = rt.notifier {
            unsafe { n.post_mobile_card("WageSlave", msg, 5.0) };
        }
    }

    /// Buys `offer` into the garage and has it delivered to `pos`.
    #[allow(clippy::too_many_arguments)]
    fn buy_vehicle(
        rt: &LiveRuntime,
        st: &mut LiveState,
        offer: crate::showrooms::VehicleOffer,
        mission_active: bool,
        save_id: SaveIdentity,
        pos: [f32; 3],
        heading: f32,
        now_ms: i32,
    ) {
        if rt.spawner.is_none() {
            post_note(rt, NO_DELIVERY);
            return;
        }
        let Some(balance) = rt.bank.and_then(|b| unsafe { b.read_bank_balance() }) else {
            post_note(rt, &refusal_message(None));
            return;
        };
        let ms = &mut st.mod_state;
        let bought = ms.garage.purchase(
            &mut ms.journal,
            save_id,
            offer,
            balance,
            mission_active,
            |price| rt.bank.and_then(|b| unsafe { b.apply_bank_delta(-(price as i64)) }),
        );
        match bought {
            Ok(stored) => {
                let _ = ms.garage.save(&st.store, save_id, save_id);
                post_note(rt, &format!("Bought {} for ${}", stored.display_name, offer.price));
                queue_owned_delivery(st, &stored, pos, heading, now_ms);
            }
            Err(err) => {
                let reason = match &err {
                    crate::garage::GarageError::Money(money) => Some(money),
                    _ => None,
                };
                post_note(rt, &refusal_message(reason));
            }
        }
    }

    fn queue_owned_delivery(
        st: &mut LiveState,
        stored: &crate::garage::StoredVehicle,
        pos: [f32; 3],
        heading: f32,
        now_ms: i32,
    ) {
        st.pending_spawns.push_back(PendingVehicleSpawn {
            model_hash: stored.model_hash,
            pos,
            heading,
            label: stored.display_name.clone(),
            deadline_ms: now_ms.saturating_add(SPAWN_TIMEOUT_MS),
            for_stage: false,
            preset_hash: None,
        });
    }

    /// Takes the next spawn request, leaving those whose model is still being looked for: two new
    /// vehicles of one model could not be told apart.
    fn next_spawn(st: &mut LiveState) -> Option<PendingVehicleSpawn> {
        let staged = st.venue_stage.as_ref().filter(|vs| vs.vehicle.is_searching());
        let next = st.pending_spawns.iter().position(|req| {
            staged.is_none_or(|vs| vs.spec.model_hash != req.model_hash)
                && st.owned_deliveries.iter().all(|d| d.model_hash != req.model_hash)
        })?;
        st.pending_spawns.remove(next)
    }

    /// Finds delivered vehicles and registers them to the player.
    fn register_owned_deliveries(ctx: GameContext, rt: &LiveRuntime, st: &mut LiveState, now_ms: i32) {
        st.owned_deliveries.retain_mut(|delivery| {
            if delivery.vehicle.gave_up(now_ms) {
                post_note(rt, &format!("{} went missing. It is still in your garage", delivery.label));
                return false;
            }
            let found = vehicles_near(ctx, &rt.registry, delivery.pos, delivery.model_hash)
                .into_iter()
                .find(|&veh| delivery.vehicle.found(veh, now_ms));
            let Some(veh) = found else {
                return true;
            };
            let ok = register_owned_vehicle(ctx, &rt.registry, veh);
            rt.logger.info(&format!("registered {} (owned+not_stolen+tracked={ok})", delivery.label));
            post_note(rt, &format!("{} delivered nearby", delivery.label));
            false
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch_shift_actions(
        ctx: GameContext,
        rt: &LiveRuntime,
        st: &mut LiveState,
        actions: Vec<crate::shift::JobAction>,
        now_ms: i32,
        save_id: SaveIdentity,
    ) {
        for act in actions {
            match act {
                crate::shift::JobAction::SetRoute { target, label } => {
                    let title = if st.active_venue_name.is_empty() {
                        "WageSlave Dispatch".to_string()
                    } else {
                        st.active_venue_name.clone()
                    };
                    apply_mission_route(ctx, rt, st, target, false, &title, &label);
                }
                crate::shift::JobAction::PayStop {
                    job,
                    base_pay,
                    on_time,
                    completes_round,
                } => {
                    let level = st.mod_state.progress.level(job);
                    let mult = st.mod_state.progress.pay_multiplier;
                    let payout = crate::pay::Pay::for_completion(base_pay, level, on_time, mult);
                    let level_note = if completes_round {
                        let ch = st.mod_state.progress.complete(job);
                        let _ = st.mod_state.progress.save(&st.store, save_id, save_id);
                        if ch.leveled_up() {
                            format!(" (Lv.{})", ch.new_level)
                        } else {
                            String::new()
                        }
                    } else {
                        String::new()
                    };
                    let credited = rt
                        .bank
                        .and_then(|b| unsafe { b.apply_bank_delta(payout as i64) })
                        .is_some();
                    let sender = buckme_sender_for(job, &st.active_venue_name);
                    let popup_body = if credited {
                        format!("{sender} sent you ${} via BuckMe{level_note}", format_dollars(payout))
                    } else {
                        format!("{sender} could not send your ${} via BuckMe{level_note}", format_dollars(payout))
                    };
                    rt.logger.info(&format!(
                        "job payout: job={job:?} amount=${payout} on_time={on_time} credited={credited} msg='{popup_body}'"
                    ));
                    st.pending_buckme_popup = Some(PendingBuckMePopup {
                        deliver_at_ms: now_ms.saturating_add(BUCKME_POPUP_DELAY_MS),
                        body: popup_body,
                    });
                }
                crate::shift::JobAction::CleanupShiftEntities => {
                    clear_mission_nav(ctx, &rt.registry, st);
                    st.active_objective_label.clear();
                    retire_work_vehicle(st);
                }
                _ => {}
            }
        }
    }

    fn on_live_tick(ctx: GameContext) {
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
            Ok(NativeValue::Vec3(p)) => p,
            _ => return,
        };
        let in_world = player_pos[0].abs() > 0.01 || player_pos[1].abs() > 0.01 || player_pos[2].abs() > 0.01;
        let is_playing = matches!(
            ctx.call(&rt.registry, hashes::IS_PLAYER_PLAYING, &[NativeValue::Int(0)]),
            Ok(NativeValue::Bool(true))
        );
        let is_dead = matches!(
            ctx.call(&rt.registry, hashes::IS_PLAYER_DEAD, &[NativeValue::Int(0)]),
            Ok(NativeValue::Bool(true))
        );
        let heading = match ctx.call(
            &rt.registry,
            hashes::GET_ENTITY_HEADING,
            &[NativeValue::Handle(ped_handle)],
        ) {
            Ok(NativeValue::Float(h)) => h,
            _ => 0.0,
        };
        let now_ms = match ctx.call(&rt.registry, hashes::GET_GAME_TIMER, &[]) {
            Ok(NativeValue::Int(t)) => t,
            _ => 0,
        };
        let now_secs = (now_ms.max(0) / 1000) as u32;
        let mission_active = rt.story.is_some_and(|s| s.mission_active());
        if mission_active != st.mission_active {
            st.mission_active = mission_active;
            rt.logger.info(&format!("mission flag is now {mission_active}"));
        }

        if !st.logged_first_tick && in_world {
            st.logged_first_tick = true;
            let bank = rt
                .bank
                .and_then(|b| unsafe { b.read_bank_balance() })
                .unwrap_or(0);
            rt.logger.info(&format!(
                "first live world tick #{}: WageSlave native phone app ready (playing={} dead={} pos=({:.1},{:.1},{:.1}) bank=${} spawner_ok={} phone=[{}])",
                ctx.tick_number(),
                is_playing,
                is_dead,
                player_pos[0],
                player_pos[1],
                player_pos[2],
                bank,
                rt.spawner.is_some(),
                rt.native_phone.map(|p| p.status_summary()).unwrap_or_else(|| "none".into())
            ));
        }

        // Flush any deferred mission blip placement/removal on the first script-handler tick.
        if in_world && is_playing {
            flush_pending_script_work(ctx, rt, &mut st);
        }

        // Deliver delayed BuckMe payout popup (replicates GTA VI's post-dropoff text notification).
        if let Some(ref popup) = st.pending_buckme_popup {
            if now_ms >= popup.deliver_at_ms {
                let body = popup.body.clone();
                st.pending_buckme_popup = None;
                if let Some(n) = rt.notifier {
                    unsafe { n.post_mobile_card("BuckMe", &body, 6.0) };
                }
            }
        }

        // Drive active WageSlave shift progression:
        // Phase A: Head to nearest Leonida venue -> stage work vehicle at <=95m -> let it settle ->
        //          when player boards the vehicle, fire venue-correlated mission GPS & objective text.
        // Phase B: Active delivery/fare legs (18m arrival -> GPS swap -> 2.5s delayed BuckMe card).
        let save_id = SaveIdentity { slot: 1, generation: 1 };
        if in_world && st.mod_state.active_shift.is_some() {
            if is_dead && !st.was_dead {
                let acts = st
                    .mod_state
                    .active_shift
                    .as_mut()
                    .map(|s| s.event(crate::shift::JobEvent::PlayerDied))
                    .unwrap_or_default();
                dispatch_shift_actions(ctx, rt, &mut st, acts, now_ms, save_id);
            } else if mission_active
                && st.mod_state.active_shift.as_ref().is_some_and(|s| s.stage != crate::shift::ShiftStage::Ended)
            {
                let acts = st
                    .mod_state
                    .active_shift
                    .as_mut()
                    .map(|s| s.event(crate::shift::JobEvent::MissionEntered))
                    .unwrap_or_default();
                dispatch_shift_actions(ctx, rt, &mut st, acts, now_ms, save_id);
                post_note(rt, "Shift ended: a mission started");
            } else if is_playing && !is_dead {
                if st.venue_stage.is_some() {
                    let mut boarded_stage: Option<VenuePickupStage> = None;
                    let mut queue_venue_spawn: Option<PendingVehicleSpawn> = None;
                    let mut arrived_toast: Option<String> = None;
                    let mut snapped_veh_pos: Option<[f32; 3]> = None;
                    let stage_spawn_pending = st.pending_spawns.iter().any(|r| r.for_stage);
                    if let Some(ref mut vs) = st.venue_stage {
                        let dx = player_pos[0] - vs.staged_pos[0];
                        let dy = player_pos[1] - vs.staged_pos[1];
                        let dist2d = (dx * dx + dy * dy).sqrt();

                        if !vs.spawn_queued && dist2d <= VENUE_SPAWN_RADIUS_M {
                            vs.spawn_queued = true;
                            let snapped = gps::find_closest_road_spot(
                                ctx,
                                &rt.registry,
                                [vs.venue.pos.x, vs.venue.pos.y, vs.venue.pos.z],
                            );
                            let road_snapped = snapped.is_some();
                            let (road_pos, road_hdg) = snapped
                                .map(|(p, h)| ([p[0], p[1], p[2] + 0.5], h))
                                .unwrap_or_else(|| {
                                    // Never dump a work vehicle inside a building POI center if
                                    // no road node was found near the venue; fall back to a road
                                    // spot behind the player instead.
                                    gps::find_out_of_sight_delivery_spot(
                                        ctx,
                                        &rt.registry,
                                        player_pos,
                                        heading,
                                    )
                                });
                            vs.staged_pos = road_pos;
                            snapped_veh_pos = Some(road_pos);
                            queue_venue_spawn = Some(PendingVehicleSpawn {
                                model_hash: vs.spec.model_hash,
                                pos: road_pos,
                                heading: road_hdg,
                                label: vs.spec.display_name.to_string(),
                                deadline_ms: now_ms.saturating_add(SPAWN_TIMEOUT_MS),
                                for_stage: true,
                                preset_hash: vs.spec.preset_hash,
                            });
                            rt.logger.info(&format!(
                                "staging {} at {} road=({:.1},{:.1},{:.1}) hdg={:.0} snapped={} ({:.0}m away)",
                                vs.spec.display_name,
                                vs.venue.name,
                                road_pos[0],
                                road_pos[1],
                                road_pos[2],
                                road_hdg,
                                road_snapped,
                                dist2d
                            ));
                        }

                        if vs.spawn_queued
                            && !stage_spawn_pending
                            && queue_venue_spawn.is_none()
                            && vs.vehicle.spawn_failed()
                        {
                            rt.logger.warn(&format!(
                                "{} at {} was never spawned",
                                vs.spec.display_name, vs.venue.name
                            ));
                            post_note(rt, &format!("Your {0} is missing. Any other {0} will do", vs.spec.display_name));
                        }
                        if vs.vehicle.gave_up(now_ms) {
                            rt.logger.warn(&format!(
                                "{} was queued at {} but was not found within {:.0}m of ({:.1},{:.1},{:.1})",
                                vs.spec.display_name,
                                vs.venue.name,
                                larp_native::staging::FIND_RADIUS_M,
                                vs.staged_pos[0],
                                vs.staged_pos[1],
                                vs.staged_pos[2]
                            ));
                            post_note(rt, &format!("Your {0} is missing. Any other {0} will do", vs.spec.display_name));
                        }

                        if vs.vehicle.is_searching() && ctx.has_script_handler() {
                            let found = vehicles_near(ctx, &rt.registry, vs.staged_pos, vs.spec.model_hash)
                                .into_iter()
                                .find(|&veh| vs.vehicle.found(veh, now_ms));
                            if let Some(veh) = found {
                                keep_vehicle(ctx, &rt.registry, veh);
                                if let Ok(NativeValue::Vec3(vpos)) = ctx.call(
                                    &rt.registry,
                                    hashes::GET_ENTITY_COORDS,
                                    &[NativeValue::Handle(veh), NativeValue::Bool(true)],
                                ) {
                                    vs.staged_pos = vpos;
                                    snapped_veh_pos = Some(vpos);
                                }
                            }
                        }

                        if let Some(veh) = vs.vehicle.handle() {
                            let live = is_live_vehicle(ctx, &rt.registry, veh, vs.spec.model_hash);
                            if let Some(veh) = vs.vehicle.settled(now_ms, live) {
                                rt.logger.info(&format!(
                                    "{} settled at {}: handle={:x?} pos={:.1?} {}",
                                    vs.spec.display_name,
                                    vs.venue.name,
                                    veh.0,
                                    vs.staged_pos,
                                    describe_body_parts(ctx, &rt.registry, veh)
                                ));
                                if vs.spec.taxi_lights {
                                    let _ = ctx.call(
                                        &rt.registry,
                                        hashes::SET_TAXI_LIGHTS,
                                        &[NativeValue::Handle(veh), NativeValue::Bool(true)],
                                    );
                                }
                            } else if vs.vehicle == StagedVehicle::Lost {
                                rt.logger.warn(&format!(
                                    "{} at {} disappeared before it was boarded",
                                    vs.spec.display_name, vs.venue.name
                                ));
                                post_note(rt, &format!("Your {0} is missing. Any other {0} will do", vs.spec.display_name));
                            }
                        }

                        // Only count as boarded when sitting inside the actual work vehicle model
                        // (not the personal car the player drove over in!).
                        let mut in_work_vehicle = false;
                        let mut can_board = false;
                        if let Ok(NativeValue::Handle(cur_veh)) = ctx.call(
                            &rt.registry,
                            hashes::GET_VEHICLE_PED_IS_IN,
                            &[NativeValue::Handle(ped_handle), NativeValue::Bool(false)],
                        ) {
                            if cur_veh.is_valid() {
                                if let Ok(NativeValue::U64(cur_model)) = ctx.call(
                                    &rt.registry,
                                    hashes::GET_ENTITY_MODEL,
                                    &[NativeValue::Handle(cur_veh)],
                                ) {
                                    if cur_model == vs.spec.model_hash {
                                        in_work_vehicle = true;
                                        can_board = vs.vehicle.can_board(cur_veh);
                                    }
                                }
                            }
                        }

                        if !in_work_vehicle && dist2d <= VENUE_PROMPT_RADIUS_M && !vs.arrived_prompt_sent {
                            vs.arrived_prompt_sent = true;
                            arrived_toast = Some(format!(
                                "{}: Get in your {} to start dispatch",
                                vs.venue.name, vs.spec.display_name
                            ));
                        }

                        if can_board && dist2d <= VENUE_BOARD_RADIUS_M {
                            boarded_stage = st.venue_stage.take();
                        }
                    }

                    if let Some(req) = queue_venue_spawn {
                        st.pending_spawns.push_back(req);
                    }
                    if let Some(vpos) = snapped_veh_pos {
                        let _ = gps::start_mission_gps_route(
                            ctx,
                            &rt.registry,
                            gps::WAGESLAVE_GPS_SLOT,
                            gps::COLOR_OBJECTIVE,
                            vpos,
                        );
                        st.pending_mission_blip = Some(PendingMissionBlip {
                            pos: vpos,
                            is_vehicle: true,
                            color: gps::COLOR_OBJECTIVE,
                        });
                        flush_pending_script_work(ctx, rt, &mut st);
                    }
                    if let Some(toast) = arrived_toast {
                        if let Some(n) = rt.notifier {
                            unsafe { n.post_toast(&toast, 6.0) };
                        }
                    }
                    if let Some(vs) = boarded_stage {
                        st.work_vehicle = vs.vehicle.handle().map(|veh| (veh, vs.spec.model_hash));
                        let job_kind = st.mod_state.active_shift.as_ref().map(|s| s.job);
                        // For venue-originated pickup jobs (Pizza/Truck/CarDelivery), boarding at
                        // the restaurant/depot/workshop starts the delivery leg directly.
                        let auto_advance = matches!(
                            job_kind,
                            Some(
                                crate::jobs::JobKind::Pizza
                                    | crate::jobs::JobKind::Truck
                                    | crate::jobs::JobKind::CarDelivery
                            )
                        );
                        if auto_advance {
                            let acts = st
                                .mod_state
                                .active_shift
                                .as_mut()
                                .map(|s| {
                                    s.event(crate::shift::JobEvent::ArrivedPickup {
                                        game_time_secs: now_secs,
                                    })
                                })
                                .unwrap_or_default();
                            dispatch_shift_actions(ctx, rt, &mut st, acts, now_ms, save_id);
                        } else if let Some((target, label)) = vs.pending_route {
                            apply_mission_route(ctx, rt, &mut st, target, false, vs.venue.name, &label);
                        }
                    }
                } else {
                    let arrival_event = st.mod_state.active_shift.as_ref().and_then(|s| {
                        let dx = player_pos[0] - s.active_target.x;
                        let dy = player_pos[1] - s.active_target.y;
                        let dist2d = (dx * dx + dy * dy).sqrt();
                        if dist2d <= ARRIVAL_RADIUS_M {
                            match s.stage {
                                crate::shift::ShiftStage::ToPickup => {
                                    Some(crate::shift::JobEvent::ArrivedPickup {
                                        game_time_secs: now_secs,
                                    })
                                }
                                crate::shift::ShiftStage::ToDropoff { .. } => {
                                    Some(crate::shift::JobEvent::CompletedStopOrDropoff {
                                        game_time_secs: now_secs,
                                    })
                                }
                                crate::shift::ShiftStage::Ended => None,
                            }
                        } else {
                            None
                        }
                    });
                    if let Some(ev) = arrival_event {
                        let acts = st
                            .mod_state
                            .active_shift
                            .as_mut()
                            .map(|s| s.event(ev))
                            .unwrap_or_default();
                        dispatch_shift_actions(ctx, rt, &mut st, acts, now_ms, save_id);
                    }
                }
            }
        }
        st.was_dead = is_dead;

        // Drive pending vehicle spawns via GTA VI's verified vehicle_create queue.
        if let (Some(spawner), Some(req)) = (rt.spawner, next_spawn(&mut st)) {
            // Seen before submitting, so it cannot be the vehicle this request creates.
            let already_there = vehicles_near(ctx, &rt.registry, req.pos, req.model_hash);
            match unsafe { spawner.try_spawn(ctx, &rt.registry, req.model_hash, req.pos, req.heading, req.preset_hash) } {
                SpawnSubmitResult::Queued(id) => {
                    rt.logger.info(&format!(
                        "spawned {} at ({:.1},{:.1},{:.1}) queue_id={} for_stage={} preset={:#x}",
                        req.label, req.pos[0], req.pos[1], req.pos[2], id, req.for_stage,
                        req.preset_hash.unwrap_or(0)
                    ));
                    if req.for_stage {
                        if let Some(vs) = st.venue_stage.as_mut() {
                            vs.vehicle.spawned(now_ms, already_there);
                        }
                    } else {
                        let mut vehicle = StagedVehicle::default();
                        vehicle.spawned(now_ms, already_there);
                        st.owned_deliveries.push(OwnedDelivery {
                            model_hash: req.model_hash,
                            pos: req.pos,
                            label: req.label,
                            vehicle,
                        });
                    }
                }
                SpawnSubmitResult::StreamingModel | SpawnSubmitResult::QueueBusy
                    if now_ms < req.deadline_ms =>
                {
                    st.pending_spawns.push_back(req);
                }
                other => {
                    rt.logger.warn(&format!("spawn {} failed: {other:?}", req.label));
                    if !req.for_stage {
                        post_note(rt, &format!("{} could not be delivered. It is still in your garage", req.label));
                    }
                }
            }
        }

        if in_world && is_playing {
            register_owned_deliveries(ctx, rt, &mut st, now_ms);
        }

        if let Some(hub) = ctx.hub() {
            st.arbiter.sync_from_hub(hub);
        }
        // Mask out F4 in live gameplay so WageSlave opens natively from Jason/Lucia's 3D phone.
        let raw_mask = sample_live_key_mask() & !KeyCode::F4.bit();
        let mut input = st.tracker.sample(raw_mask);
        let up_held = input.edge(KeyCode::Up).down || input.edge(KeyCode::PadUp).down;
        let down_held = input.edge(KeyCode::Down).down || input.edge(KeyCode::PadDown).down;
        if let Some(np) = rt.native_phone {
            np.tick(ctx.tick_number(), up_held, down_held);
        }

        let mut just_launched = false;
        if let Some(np) = rt.native_phone {
            if st.mod_state.menu.open && !np.is_phone_open() {
                let LiveState { mod_state, arbiter, .. } = &mut *st;
                mod_state.menu.close_native(arbiter);
                np.set_app_open(ModNamespace::CareerGarage, false);
            } else if np.poll_launch(ModNamespace::CareerGarage) {
                let LiveState { mod_state, arbiter, glass, .. } = &mut *st;
                if mission_active {
                    np.set_app_open(ModNamespace::CareerGarage, false);
                    post_note(rt, &refusal_message(Some(&MoneyError::MissionActive)));
                } else if mod_state.menu.open_native(arbiter) {
                    np.set_app_open(ModNamespace::CareerGarage, true);
                    glass.begin_splash();
                    just_launched = true;
                } else {
                    np.set_app_open(ModNamespace::CareerGarage, false);
                }
            }
        }

        let (frame, action) = if just_launched {
            let p = &st.mod_state.progress;
            (st.mod_state.menu.render(p), menu::MenuAction::Opened)
        } else {
            let LiveState {
                mod_state,
                arbiter,
                ..
            } = &mut *st;
            mod_state
                .menu
                .handle(&mut input, arbiter, &mut mod_state.progress, !is_playing || is_dead || mission_active)
        };
        if let Some(np) = rt.native_phone {
            np.set_app_open(ModNamespace::CareerGarage, st.mod_state.menu.open);
        }
        if let Some(hub) = ctx.hub() {
            st.arbiter.sync_to_hub(hub, ModNamespace::CareerGarage);
        }

        let spawn_pos = [
            player_pos[0] + 5.0 * heading.to_radians().sin(),
            player_pos[1] + 5.0 * heading.to_radians().cos(),
            player_pos[2] + 0.5,
        ];
        match action {
            menu::MenuAction::StartJob(job) => {
                clear_mission_nav(ctx, &rt.registry, &mut st);
                st.pending_buckme_popup = None;
                retire_work_vehicle(&mut st);
                let venue = crate::venues::nearest_venue(job, player_pos);
                let spec = crate::venues::vehicle_spec_for(job);
                let saved_appearance = crate::shift::SavedCharacterAppearance {
                    character_id: 0,
                    outfit_snapshot: "free_roam".into(),
                };
                match crate::shift::Shift::start_near(job, saved_appearance, now_secs, mission_active, player_pos) {
                    Ok((shift, actions)) => {
                        let first_route = actions.into_iter().find_map(|a| match a {
                            crate::shift::JobAction::SetRoute { target, label } => Some((target, label)),
                            _ => None,
                        });
                        st.mod_state.active_shift = Some(shift);
                        st.active_venue_name = venue.name.to_string();
                        st.venue_stage = Some(VenuePickupStage {
                            venue,
                            spec,
                            staged_pos: [venue.pos.x, venue.pos.y, venue.pos.z],
                            spawn_queued: false,
                            vehicle: StagedVehicle::default(),
                            arrived_prompt_sent: false,
                            pending_route: first_route,
                        });
                        let label = format!(
                            "Head to {} ({}) to pick up your {}",
                            venue.name, venue.district, spec.display_name
                        );
                        apply_mission_route(ctx, rt, &mut st, venue.pos, true, venue.name, &label);
                    }
                    Err(err) => {
                        post_note(rt, &format!("Could not start {} shift: {err:?}", job.title()));
                    }
                }
            }
            menu::MenuAction::EndShift => {
                clear_mission_nav(ctx, &rt.registry, &mut st);
                st.mod_state.active_shift = None;
                retire_work_vehicle(&mut st);
                st.active_venue_name.clear();
                st.active_objective_label.clear();
                st.pending_buckme_popup = None;
                post_note(rt, "Shift ended; route cleared");
            }
            menu::MenuAction::BuyShowroomCar(idx) => {
                let stock = crate::showrooms::Showroom::stock(
                    crate::showrooms::ShowroomId::ViceCityCasinoLot,
                    crate::showrooms::RealDate::today(),
                );
                if let Some(&offer) = stock.get(idx) {
                    buy_vehicle(rt, &mut st, offer, mission_active, save_id, spawn_pos, heading, now_ms);
                }
            }
            menu::MenuAction::BuyWaterOrAir(idx) => {
                if let Some(&offer) = crate::showrooms::WATER_AND_AIR_CATALOG.get(idx) {
                    buy_vehicle(rt, &mut st, offer, mission_active, save_id, spawn_pos, heading, now_ms);
                }
            }
            menu::MenuAction::RetrieveGarageVehicle(idx) => {
                let vehicles = st.mod_state.garage.vehicles();
                if rt.spawner.is_none() {
                    post_note(rt, NO_DELIVERY);
                } else if let Some(v) = vehicles.get(idx % vehicles.len().max(1)).cloned() {
                    queue_owned_delivery(&mut st, &v, spawn_pos, heading, now_ms);
                    post_note(rt, &format!("Retrieving {} from garage...", v.display_name));
                } else {
                    post_note(rt, "Garage is empty - buy a vehicle first");
                }
            }
            menu::MenuAction::ToggleJobPanel(_) | menu::MenuAction::SetMultiplier(_) => {
                let _ = st.mod_state.progress.save(&st.store, save_id, save_id);
            }
            menu::MenuAction::None => {}
            other => {
                rt.logger.info(&format!("menu action: {other:?}"));
            }
        }

        if let Some(np) = rt.native_phone {
            if let Some(mut panel) = frame.active_panel {
                if st.mod_state.menu.section == menu::MenuSection::Jobs {
                    if let Some(ref vs) = st.venue_stage {
                        let dx = player_pos[0] - vs.staged_pos[0];
                        let dy = player_pos[1] - vs.staged_pos[1];
                        let dist = (dx * dx + dy * dy).sqrt().round() as i32;
                        panel.subtitle = format!("{} -> {} ({dist}m)", vs.venue.name, vs.spec.display_name);
                    } else if let Some(ref shift) = st.mod_state.active_shift {
                        let dx = player_pos[0] - shift.active_target.x;
                        let dy = player_pos[1] - shift.active_target.y;
                        let dist = (dx * dx + dy * dy).sqrt().round() as i32;
                        let obj = if st.active_objective_label.is_empty() {
                            shift.job.title().to_string()
                        } else {
                            st.active_objective_label.clone()
                        };
                        panel.subtitle = format!("{obj} ({dist}m)");
                    }
                }
                let clock = PhoneScreenSnapshot::read_clock_hhmm(ctx, &rt.registry);
                let bal = rt
                    .bank
                    .and_then(|b| unsafe { b.read_bank_balance() })
                    .unwrap_or(0);
                let active_tab = match st.mod_state.menu.section {
                    menu::MenuSection::Jobs => 0,
                    menu::MenuSection::Showrooms => 1,
                    menu::MenuSection::WaterAndAir => 2,
                    menu::MenuSection::MyGarage => 3,
                    menu::MenuSection::Settings => 4,
                };
                let tabs = vec![
                    "Jobs".into(),
                    "Cars".into(),
                    "Air/Sea".into(),
                    "Garage".into(),
                    "Cfg".into(),
                ];
                let snap = PhoneScreenSnapshot::from_ui_panel(&panel, clock, bal, tabs, active_tab);
                st.glass.publish(np, ModNamespace::CareerGarage, Some(snap));
            } else {
                st.glass.publish(np, ModNamespace::CareerGarage, None);
            }
        }
    }

    pub fn start_dll(image: GameImage) {
        let logger = ModLogger::open(ModNamespace::CareerGarage);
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
        let spawner = LiveVehicleSpawner::bind(&image);
        let story = LiveStory::bind(&image);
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
            let _ = np.register_app(ModNamespace::CareerGarage);
            Some(np)
        });
        logger.info(&format!(
            "WageSlave app registered on shared tick hub slot {} (bank_ok={} notify_ok={} spawner_ok={} story_ok={} native_phone=[{}])",
            tick.slot(),
            bank.is_some(),
            notifier.is_some(),
            spawner.is_some(),
            story.is_some(),
            native_phone.map(|p| p.status_summary()).unwrap_or_else(|| "none".into())
        ));
        let store_root = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("larp")
            .join("sandbox-saves");
        let store = SidecarStore::new(store_root);
        let mut mod_state = CareerMod::new();
        let save_id = SaveIdentity { slot: 1, generation: 1 };
        if let Ok(loaded_garage) = Garage::load(&store, save_id) {
            mod_state.garage = loaded_garage;
        }
        if let Ok(loaded_progress) = Progress::load(&store, save_id) {
            mod_state.progress = loaded_progress;
        }
        let _ = LIVE_RUNTIME.set(LiveRuntime {
            registry,
            bank,
            notifier,
            spawner,
            story,
            native_phone,
            logger,
            state: Mutex::new(LiveState {
                mod_state,
                tracker: InputTracker::new(),
                arbiter: InputArbiter::new(),
                glass: PhoneGlassRenderer::new(),
                logged_first_tick: false,
                pending_spawns: VecDeque::new(),
                owned_deliveries: Vec::new(),
                venue_stage: None,
                work_vehicle: None,
                pending_releases: Vec::new(),
                mission_active: false,
                active_venue_name: String::new(),
                active_mission_blip: None,
                pending_mission_blip: None,
                pending_remove_blips: Vec::new(),
                active_objective_label: String::new(),
                pending_buckme_popup: None,
                was_dead: false,
                store,
            }),
            _tick: tick,
        });
    }
}

larp_native::define_dll_entry!(win_entry::start_dll);
