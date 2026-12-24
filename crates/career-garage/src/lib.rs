//! Standalone LarpCity jobs mod: WageSlave and Lüser (`larp_career_garage.dll`).

pub mod carry;
pub mod fare;
pub mod jobs;
pub mod menu;
pub mod messages;
pub mod park_up;
pub mod places;
pub mod pay;
pub mod progress;
pub mod reactions;
pub mod shift;
pub mod haul;
pub mod load;
pub mod inside;
pub mod venues;


use crate::jobs::JobKind;
use crate::menu::CareerMenu;
use crate::progress::Progress;
use crate::shift::{JobAction, SavedCharacterAppearance, Shift, ShiftError, ShiftStage};

pub struct CareerMod {
    pub menu: CareerMenu,
    pub progress: Progress,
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
            active_shift: None,
        }
    }

    /// Starts the only shift: another job must wait until this one is paid or ended.
    pub fn start_shift(
        &mut self,
        job: JobKind,
        now_secs: u32,
        mission_active: bool,
        player_pos: [f32; 3],
    ) -> Result<Vec<JobAction>, ShiftError> {
        self.sync_shift();
        if let Some(shift) = &self.active_shift {
            return Err(ShiftError::AlreadyOnShift(shift.job));
        }
        let appearance = SavedCharacterAppearance {
            character_id: 0,
            outfit_snapshot: "free_roam".into(),
        };
        let (shift, actions) =
            Shift::start_near(job, appearance, now_secs, mission_active, player_pos, self.progress.rounds(job))?;
        self.active_shift = Some(shift);
        self.sync_shift();
        Ok(actions)
    }

    /// Drops a shift that has ended and tells the menu which job, if any, is under way.
    pub fn sync_shift(&mut self) {
        self.active_shift.take_if(|s| s.stage == ShiftStage::Ended);
        self.menu.set_active_job(self.active_shift.as_ref().map(|s| s.job));
    }
}

#[cfg(windows)]
mod win_entry {
    use std::collections::VecDeque;
    use std::sync::{Mutex, OnceLock};

    use super::*;
    use crate::fare;
    use crate::inside::{WayIn, OUTDOORS};
    use crate::carry::{in_dropoff_area, in_front_of_till, is_on_level, near_the_door, Cargo, Carry, CarryChange, Seen, Spot};
    use larp_native::bank::LiveBank;
    use larp_native::ui::ModNamespace;
    use larp_native::gps;
    use larp_native::image::GameImage;
    use larp_native::input::{sample_live_key_mask, InputArbiter, InputTracker, KeyCode};
    use larp_native::luser_ui;
    use larp_native::log::{ModLogger, SeenOnce};
    use larp_native::money::{refusal_message, MoneyError};
    use larp_native::native::{hashes, EntityHandle, NativeRegistry, NativeValue, DEALERSHIP_SLICE_NATIVES};
    use larp_native::native_phone::SharedNativePhone;
    use larp_native::notify::LiveNotifier;
    use larp_native::doors::Doors;
    use larp_native::parking::{self, VehiclePlacement};
    use larp_native::ped::{self, StagedPed};
    use larp_native::peds::nearby_peds;
    use larp_native::phone_ui::glass_renderer::PhoneGlassRenderer;
    use larp_native::phone_ui::PhoneScreenSnapshot;
    use larp_native::plate::LivePlates;
    use larp_native::prop::{CarriedProp, LiveProps, Place};
    use larp_native::save::{SaveIdentity, SidecarStore};
    use larp_native::spawn::{is_live_vehicle, keep_vehicle, LiveVehicleSpawner, release_vehicle, set_theirs_to_use, SpawnSubmitResult, vehicles_near};
    use larp_native::staging::StagedVehicle;
    use larp_native::story::LiveStory;
    use larp_native::tick::{GameContext, TickRegistration};
    use larp_native::prop_set::{name_hash, LivePropSets};
    use larp_native::trailer::LiveTrailers;
    use larp_native::waypoint::{LentWaypoint, LiveWaypoint};

    const ARRIVAL_RADIUS_M: f32 = 18.0;
    const VENUE_SPAWN_RADIUS_M: f32 = 95.0;
    const TRUCK_HALF_LENGTH_M: f32 = 4.5;
    /// Half the length of a truck with its trailer, and how far the truck is in front of the middle.
    const RIG_HALF_LENGTH_M: f32 = 12.0;
    /// For a trailer whose size the game does not tell, and the room left between it and the truck.
    const TRAILER_HALF_LENGTH_M: f32 = 7.0;
    const HITCH_GAP_M: f32 = 0.5;
    const TRUCK_FORWARD_M: f32 = 7.5;
    /// How far from its destination a trailer still gets its load.
    const LOAD_BEFORE_M: f32 = 300.0;
    /// How long to look for that much room before the truck comes by itself.
    const RIG_ROOM_MS: i32 = 30_000;
    /// The models `trailers` and `freighttrailer`: the first that the game has is used.
    const TRAILERS: [u64; 2] = [0xFE29_572E_616C_25AD, 0x1D8B_67FC_5923_E749];
    const VENUE_PROMPT_RADIUS_M: f32 = 28.0;
    const VENUE_BOARD_RADIUS_M: f32 = 45.0;
    const BUCKME_POPUP_DELAY_MS: i32 = 2_500;
    const SPAWN_TIMEOUT_MS: i32 = 12_000;
    const PLACEMENT_RETRY_MS: i32 = 1_000;
    const SPAWN_RETRIES: u8 = 2;
    /// How long the game may take over the extra parts.
    const DRESS_UP_MS: i32 = 1_000;

    /// What food is carried in: the grocery bag made for the player to carry
    /// (`prop_am_con_bag_player_grocery_01a`). The game cannot have its fast food bags carried.
    const FOOD_BAGS: [u64; 1] = [0x827A_3498_06C1_9EF8];
    /// `prop_am_till_01a`, `_03a`, `_04a` and `prop_am_till_scanner_01a`.
    const TILLS: [u64; 4] =
        [0x6A54_FCE6_354A_2F0D, 0x2F2F_FA11_161E_D137, 0x4306_C639_8CC9_A8B8, 0xAA5B_3F68_09D4_080B];
    const TILL_LOOK_WITHIN_M: f32 = 45.0;
    const TILL_RADIUS_M: f32 = 25.0;
    /// How long to look for one inside before settling for another place.
    const TILL_WAIT_MS: i32 = 2_000;
    const TILL_RETRY_MS: i32 = 250;
    /// This near for this long without getting in, there is no way in.
    const AT_DOOR_M: f32 = 9.0;
    const NO_WAY_IN_MS: i32 = 6_000;
    const REACH_FOOD_M: f32 = 20.0;
    const OUT_OF_REACH_MS: i32 = 60_000;
    /// Two everyday locals and two in office clothes: `a_m_y_aa_genpop_casual_mixed_mid_00`,
    /// `a_f_y_aa_genpop_casual_mixed_mid_00`, `a_f_m_aa_corporate_formal_mixed_high_00` and
    /// `a_m_m_aa_corporate_formal_mixed_high_00`.
    const PASSENGERS: [u64; 4] =
        [0x13BB_5F76_1689_9F6D, 0x9A3A_5AAA_EE35_D3E4, 0x05FE_32FB_3876_D61D, 0x37E4_6824_DE00_01A9];
    const SPOT_SEARCH_RADIUS_M: f32 = 150.0;
    const SPOT_RETRY_MS: i32 = 500;
    /// How long, and from how close, to look for a proper place to stand before settling for
    /// anywhere near.
    const SPOT_SEARCH_MS: i32 = 8_000;
    const ROUGH_SPOT_WITHIN_M: f32 = 40.0;
    const SPOT_REACH_M: f32 = 2.5;
    const SPOT_HEIGHT_M: f32 = 3.0;
    /// How far a dropped bag may move before its marker follows.
    const MARKER_DRIFT_M: f32 = 3.0;
    const ROUGH_SPOT_REACH_M: f32 = 10.0;

    const ROAD_LOOK_MS: i32 = 1_000;
    /// From here on, all roads around a stop are sure to be loaded.
    const ROADS_KNOWN_WITHIN_M: f32 = 120.0;

    /// A marker that was moved from `origin` to a road.
    #[derive(Clone, Copy)]
    struct RoadMarker {
        origin: [f32; 3],
        at: [f32; 3],
        /// Settled from near by: from afar, a closer road may not have been loaded yet.
        is_final: bool,
    }


    struct PendingVehicleSpawn {
        model_hash: u64,
        placement: VehiclePlacement,
        label: String,
        deadline_ms: i32,
        preset_hash: Option<u32>,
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

    /// A new work vehicle on its way to looking the part.
    struct DressUp {
        vehicle: EntityHandle,
        spec: crate::venues::JobVehicleSpec,
        fitted_ms: Option<i32>,
        /// Not a customer's car.
        is_ours: bool,
    }

    struct VenuePickupStage {
        venue: crate::venues::JobVenue,
        spec: crate::venues::JobVehicleSpec,
        parking_half_length: f32,
        staged_pos: [f32; 3],
        spawn_queued: bool,
        spawn_retries: u8,
        missing_told: bool,
        vehicle: StagedVehicle,
        arrived_prompt_sent: bool,
        /// When to look again for somewhere to park, after finding nowhere.
        retry_at_ms: i32,
        no_parking_sent: bool,
        parking_search: parking::JobSearch,
        pending_route: Option<(crate::jobs::Point, String)>,
        /// Whether to find room for a trailer too, and since when that has been tried.
        has_trailer: bool,
        room_since_ms: Option<i32>,
    }

    /// The trailer of a truck job.
    #[derive(Default)]
    struct HaulRun {
        rules: crate::haul::Haul,
        vehicle: StagedVehicle,
        model: u64,
        /// Where it is made, and until when to try.
        at: [f32; 3],
        deadline_ms: Option<i32>,
        /// The truck it was made for.
        truck: Option<EntityHandle>,
        /// What goes on it.
        load: Option<crate::load::Load>,
    }

    impl HaulRun {
        /// To hand the trailer back to the game.
        fn release(&self) -> Option<(EntityHandle, u64, bool)> {
            self.vehicle.handle().map(|trailer| (trailer, self.model, false))
        }
    }

    /// The food carried by hand on a Food Delivery shift.
    #[derive(Default)]
    struct FoodRun {
        carry: Carry,
        /// Where the food waits at the restaurant.
        collect: Option<Spot>,
        next_look_ms: i32,
        looking_since_ms: Option<i32>,
        /// The player's ped and its health at the last tick; switching character changes both.
        last_health: Option<(EntityHandle, i32)>,
        marked_drop: Option<[f32; 3]>,
        drop_prompt_sent: bool,
        order_first_told: bool,
        /// Since when the player has been inside the restaurant, or at its door.
        inside_since_ms: Option<i32>,
        outside_since_ms: Option<i32>,
        /// Since when the player has been near the food without getting to it, and whether to do
        /// without a till because of that.
        near_food_since_ms: Option<i32>,
        skip_till: bool,
        inside: crate::inside::InsideWatch,
        shut: crate::inside::ShutWatch,
        next_inside_look_ms: i32,
        /// The ways in at the last look, or that the game could not tell.
        ways_logged: Option<Option<Vec<WayIn>>>,
        prop: CarriedProp,
    }

    impl FoodRun {
        /// Whether the player has been about for so long that the food must be behind a wall or a
        /// locked door. Only for food before a till, which may be that of another shop.
        fn is_out_of_reach(&mut self, seen: &Seen) -> bool {
            let is_near = !self.skip_till
                && self.collect.is_some_and(|spot| {
                    (seen.player[0] - spot.pos[0]).hypot(seen.player[1] - spot.pos[1]) <= REACH_FOOD_M
                });
            self.near_food_since_ms = is_near.then(|| self.near_food_since_ms.unwrap_or(seen.now_ms));
            self.near_food_since_ms.is_some_and(|since| seen.now_ms.saturating_sub(since) >= OUT_OF_REACH_MS)
        }
    }

    /// The passenger of a taxi shift.
    #[derive(Default)]
    struct TaxiRide {
        rules: fare::Fare,
        ped: StagedPed,
        /// Where they wait, and which way they face.
        spot: Option<([f32; 3], f32)>,
        next_look_ms: i32,
        /// The last taxi of the shift, kept for getting out of it when the shift has let it go.
        taxi: Option<(EntityHandle, u64)>,
        /// Once seated, whether they mind the world again, and what they last said.
        is_minding: bool,
        last_line: Option<u32>,
        crashes: crate::reactions::CrashWatch,
    }

    struct PendingBuckMePopup {
        deliver_at_ms: i32,
        body: String,
        /// Shown after it: who it is from, and its cards.
        fee: Option<(&'static str, [String; 2])>,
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
        venue_stage: Option<VenuePickupStage>,
        food: Option<FoodRun>,
        haul: Option<HaulRun>,
        /// How many trailers were delivered, which decides what the next one carries.
        trailers_delivered: u32,
        /// The marker once it was moved to a road, and when to look for one next.
        roadside_marker: Option<RoadMarker>,
        next_road_look_ms: i32,
        ride: Option<TaxiRide>,
        park_up: Option<crate::park_up::ParkUp>,
        /// The ground of its place, to see whether that stays free.
        park_place: Option<VehiclePlacement>,
        next_park_look_ms: i32,
        past_rides: Vec<TaxiRide>,
        /// What the game last had the player carry, and when to look again.
        carried_by_game: Option<String>,
        next_carried_look_ms: i32,
        next_peds_look_ms: i32,
        /// The Lüser app on the phone, 0 while it is not there.
        luser_handle: u8,
        luser_tries: u8,
        dress_up: Option<DressUp>,
        /// What pedestrians have been seen holding.
        held_by_peds: SeenOnce,
        /// The lines people near by were heard to say.
        lines_heard: SeenOnce,
        /// The boarded work vehicle and its model, kept from despawning until the shift ends.
        work_vehicle: Option<(EntityHandle, u64)>,
        /// Work vehicles and props to hand back to the game on the next visit with a script handler, and
        /// whether taking each again is theft, which it is once the shift has been paid.
        pending_releases: Vec<(EntityHandle, u64, bool)>,
        /// The game timer at the last tick; it runs backwards when a save is loaded.
        last_now_ms: i32,
        mission_active: bool,
        active_venue_name: String,
        active_mission_blip: Option<i32>,
        pending_mission_blip: Option<PendingMissionBlip>,
        /// Where the shift's marker is, which is also where the map waypoint goes.
        marker: Option<[f32; 3]>,
        waypoint: LentWaypoint,
        pending_remove_blips: Vec<i32>,
        active_objective_label: String,
        pending_buckme_popup: Option<PendingBuckMePopup>,
        was_dead: bool,
        store: SidecarStore,
    }

    struct LiveRuntime {
        registry: NativeRegistry,
        parking: Option<parking::Parking>,
        doors: Option<Doors>,
        waypoint: Option<LiveWaypoint>,
        plates: Option<LivePlates>,
        trailers: Option<LiveTrailers>,
        prop_sets: Option<LivePropSets>,
        bank: Option<LiveBank>,
        notifier: Option<LiveNotifier>,
        spawner: Option<LiveVehicleSpawner>,
        story: Option<LiveStory>,
        props: Option<LiveProps>,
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
            crate::jobs::JobKind::Food => "Pizza Pete".into(),
            crate::jobs::JobKind::Mail => "U.S. National Mail".into(),
            crate::jobs::JobKind::Truck => "Frank's Freight".into(),
            crate::jobs::JobKind::CarDelivery => "Rideout Customs".into(),
        }
    }

    /// Gives a new work vehicle its extra parts, such as the taxi's sign, then its lights and
    /// plates. The body stays the one it came with.
    fn dress_up(ctx: GameContext, rt: &LiveRuntime, st: &mut LiveState, now_ms: i32) {
        let Some(mut dress) = st.dress_up.take_if(|_| ctx.has_script_handler()) else {
            return;
        };
        let veh = NativeValue::Handle(dress.vehicle);
        if !is_live_vehicle(ctx, &rt.registry, dress.vehicle, dress.spec.model_hash) {
            return;
        }
        let Some(fitted_ms) = dress.fitted_ms else {
            for &part in dress.spec.extra_parts {
                let args = [veh, NativeValue::Uint(part), NativeValue::Bool(false)];
                let _ = ctx.call(&rt.registry, hashes::SET_VEHICLE_MOD_ADD, &args);
            }
            dress.fitted_ms = Some(now_ms);
            st.dress_up = Some(dress);
            return;
        };
        if now_ms.saturating_sub(fitted_ms) < DRESS_UP_MS {
            st.dress_up = Some(dress);
            return;
        }
        if dress.spec.taxi_lights {
            let _ = ctx.call(&rt.registry, hashes::SET_TAXI_LIGHTS, &[veh, NativeValue::Bool(true)]);
        }
        let plate = crate::venues::work_plate(now_ms.unsigned_abs());
        let has_plate = dress.is_ours && rt.plates.is_some_and(|plates| plates.set(ctx, dress.vehicle, &plate));
        rt.logger.info(&format!(
            "{} dressed up: extra parts={:x?} plate={plate} ({has_plate}) {}",
            dress.spec.display_name,
            dress.spec.extra_parts,
            describe_body_parts(ctx, &rt.registry, dress.vehicle)
        ));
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

    fn clear_mission_nav(
        ctx: GameContext,
        registry: &NativeRegistry,
        st: &mut LiveState,
    ) {
        let _ = gps::stop_gps_route(ctx, registry, gps::WAGESLAVE_GPS_SLOT);
        st.pending_mission_blip = None;
        st.marker = None;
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
        for (vehicle, model_hash, stolen) in std::mem::take(&mut st.pending_releases) {
            if is_live_vehicle(ctx, &rt.registry, vehicle, model_hash) {
                if stolen {
                    let marked = set_theirs_to_use(ctx, &rt.registry, vehicle, false);
                    rt.logger.info(&format!("work vehicle marked stolen: {marked}"));
                }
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
        st.marker = Some(pos);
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
            unsafe { n.post_mobile_card(card_title, label, 5.5) };
        }
    }

    /// Drops the shift's work vehicle: cancels its spawn, or hands it back to the game.
    fn retire_work_vehicle(st: &mut LiveState, stolen: bool) {
        st.pending_spawns.clear();
        if let Some(vs) = st.venue_stage.take() {
            let staged = vs.vehicle.handle().map(|veh| (veh, vs.spec.model_hash));
            st.pending_releases.extend(staged.map(|(veh, model)| (veh, model, stolen)));
        }
        let boarded = st.work_vehicle.take();
        st.pending_releases.extend(boarded.map(|(veh, model)| (veh, model, stolen)));
        st.pending_releases.extend(st.haul.take().and_then(|haul| haul.release()));
    }

    fn work_vehicle_placement(
        ctx: GameContext,
        rt: &LiveRuntime,
        stage: &mut VenuePickupStage,
        player: [f32; 3],
        now_ms: i32,
    ) -> Result<VehiclePlacement, parking::NoPlace> {
        let venue = stage.venue.pos;
        let looking_since = *stage.room_since_ms.get_or_insert(now_ms);
        if stage.has_trailer && now_ms.saturating_sub(looking_since) >= RIG_ROOM_MS {
            rt.logger.info(&format!("no room for a trailer at {}: the truck comes by itself", stage.venue.name));
            stage.has_trailer = false;
            stage.parking_half_length = TRUCK_HALF_LENGTH_M;
            stage.parking_search = parking::JobSearch::default();
        }
        let found = parking::for_job(
            ctx, &rt.registry, rt.parking.as_ref(), [venue.x, venue.y, venue.z],
            player, stage.parking_half_length, &mut stage.parking_search, now_ms,
        );
        if stage.has_trailer { found.map(|place| place.moved_forward(TRUCK_FORWARD_M)) } else { found }
    }

    /// Has the trailer made behind the truck, and keeps hold of it.
    fn fetch_trailer(ctx: GameContext, rt: &LiveRuntime, haul: &mut HaulRun, truck: EntityHandle, now_ms: i32) {
        let registry = &rt.registry;
        if haul.vehicle == StagedVehicle::NotSpawned {
            let is = |native, model| ctx.call(registry, native, &[NativeValue::U64(model)]) == Ok(NativeValue::Bool(true));
            let model = TRAILERS.into_iter().find(|&m| is(hashes::IS_MODEL_VALID, m) && is(hashes::IS_MODEL_A_VEHICLE, m));
            let ask = |native, args: &[NativeValue]| ctx.call(registry, native, args).ok();
            let at = ask(hashes::GET_ENTITY_COORDS, &[NativeValue::Handle(truck), NativeValue::Bool(true)]);
            let heading = ask(hashes::GET_ENTITY_HEADING, &[NativeValue::Handle(truck)]);
            let (Some(model), Some(spawner), Some(NativeValue::Vec3(at)), Some(NativeValue::Float(heading))) =
                (model, rt.spawner, at, heading)
            else {
                rt.logger.warn(&format!("no trailer can be made: model={model:x?}"));
                haul.vehicle.spawn_failed();
                return;
            };
            let deadline_ms = *haul.deadline_ms.get_or_insert(now_ms.saturating_add(SPAWN_TIMEOUT_MS));
            let half_length = parking::trailer_half_length(ctx, registry, model);
            let behind = TRUCK_HALF_LENGTH_M + half_length.unwrap_or(TRAILER_HALF_LENGTH_M) + HITCH_GAP_M;
            let place = VehiclePlacement::fixed(at, heading).moved_forward(-behind);
            (haul.model, haul.at) = (model, place.pos);
            let already_there = vehicles_near(ctx, registry, place.pos, model, false);
            // SAFETY: only called from a validated script tick.
            match unsafe { spawner.try_spawn(ctx, registry, model, place.pos, heading, None) } {
                SpawnSubmitResult::Queued(id) => {
                    rt.logger.info(&format!(
                        "trailer {model:#x} made at {:.1?}, {behind:.1}m behind the truck, half length {half_length:?}, queue_id={id}",
                        place.pos
                    ));
                    haul.vehicle.spawned(now_ms, already_there);
                }
                SpawnSubmitResult::StreamingModel | SpawnSubmitResult::QueueBusy if now_ms < deadline_ms => {}
                other => {
                    rt.logger.warn(&format!("trailer could not be made: {other:?}"));
                    haul.vehicle.spawn_failed();
                }
            }
        }
        if haul.vehicle.is_searching() {
            let found = vehicles_near(ctx, registry, haul.at, haul.model, haul.vehicle.is_hard_to_find(now_ms))
                .into_iter()
                .find(|&veh| haul.vehicle.found(veh, now_ms));
            if let Some(trailer) = found {
                keep_vehicle(ctx, registry, trailer);
                set_theirs_to_use(ctx, registry, trailer, true);
            } else if haul.vehicle.gave_up(now_ms) {
                rt.logger.warn("the trailer was made but not found");
            }
        }
    }

    /// Puts something on the hitched trailer. The job goes on the same if that cannot be done.
    fn load_trailer(
        ctx: GameContext,
        rt: &LiveRuntime,
        haul: &mut HaulRun,
        trailers_delivered: u32,
        trailer: EntityHandle,
        can_load: bool,
        now_ms: i32,
    ) {
        use crate::load::{Load, Order, Seen};
        let Some(sets) = rt.prop_sets.as_ref() else {
            return;
        };
        let load = haul.load.get_or_insert_with(|| Load::for_job(trailers_delivered, now_ms.unsigned_abs()));
        let Some(set) = load.wanted().map(|cargo| name_hash(&cargo.name())) else {
            return;
        };
        let is_known = sets.request(ctx, set);
        let sets_on = sets.count_on(ctx, trailer);
        let seen = Seen {
            now_ms,
            is_known,
            is_ready: is_known && sets.is_loaded(ctx, set),
            sets_on,
            can_load,
        };
        match load.step(&seen) {
            Some(Order::Put(cargo)) => {
                rt.logger.info(&format!("trailer load: putting on {} ({set:#010x}), {sets_on} sets before", cargo.name()));
                sets.put_on(ctx, trailer, set);
            }
            Some(Order::On(cargo)) => {
                rt.logger.info(&format!("trailer load: {} is on, {sets_on} sets now", cargo.name()));
            }
            Some(Order::LeaveEmpty) => rt.logger.warn("trailer load: none could be put on, so it stays empty"),
            None => {
                if load.wanted().is_some_and(|next| name_hash(&next.name()) != set) {
                    rt.logger.info(&format!("trailer load: {set:#010x} did not work out: {seen:?}"));
                }
            }
        }
    }

    /// Follows the trailer of a truck job for one tick.
    fn drive_haul(
        ctx: GameContext,
        rt: &LiveRuntime,
        st: &mut LiveState,
        ped: EntityHandle,
        pressed: bool,
        now_ms: i32,
    ) {
        use crate::haul::{Order, Seen, Trailer, Truck};
        let Some(trailers) = rt.trailers.as_ref().filter(|_| ctx.has_script_handler()) else {
            return;
        };
        if st.venue_stage.as_ref().is_some_and(|vs| !vs.has_trailer) {
            st.pending_releases.extend(st.haul.take().and_then(|haul| haul.release()));
        }
        let Some(mut haul) = st.haul.take() else {
            return;
        };
        let registry = &rt.registry;
        let waiting = st.venue_stage.as_ref().and_then(|vs| match vs.vehicle {
            StagedVehicle::Ready(truck) => Some((truck, vs.spec.model_hash)),
            _ => None,
        });
        let truck = st.work_vehicle.or(waiting).filter(|&(truck, model)| {
            is_live_vehicle(ctx, registry, truck, model) && !rt.props.is_some_and(|props| props.is_dead(ctx, truck))
        });
        let has_stopped = truck.is_some_and(|(truck, _)| {
            matches!(
                ctx.call(registry, hashes::GET_ENTITY_SPEED, &[NativeValue::Handle(truck)]),
                Ok(NativeValue::Float(speed)) if speed < 1.0
            )
        });
        if let Some((truck, _)) = truck {
            if st.work_vehicle.is_none() && haul.truck.is_some_and(|made_for| made_for != truck) {
                // The first truck was lost before anyone got in, and this one stands elsewhere.
                st.pending_releases.extend(haul.release());
                haul = HaulRun::default();
            }
            haul.truck = Some(truck);
            if has_stopped || haul.vehicle != StagedVehicle::NotSpawned {
                fetch_trailer(ctx, rt, &mut haul, truck, now_ms);
            } else if st.work_vehicle.is_some() {
                rt.logger.info("the player drove off before there was a trailer");
                haul.vehicle.spawn_failed();
            }
        }
        if let Some(trailer) = haul.vehicle.handle() {
            haul.vehicle.settled(now_ms, is_live_vehicle(ctx, registry, trailer, haul.model));
        }
        let where_is = |vehicle: EntityHandle| {
            match ctx.call(registry, hashes::GET_ENTITY_COORDS, &[NativeValue::Handle(vehicle), NativeValue::Bool(true)]) {
                Ok(NativeValue::Vec3(at)) => Some(at),
                _ => None,
            }
        };
        let trailer = match haul.vehicle {
            StagedVehicle::Ready(trailer) => Some(trailer),
            _ => None,
        };
        let is_wreck = trailer.is_some_and(|trailer| rt.props.is_some_and(|props| props.is_dead(ctx, trailer)));
        let trailer_at = trailer.and_then(where_is);
        let truck_at = truck.and_then(|(truck, _)| where_is(truck));
        let away = |a: Option<[f32; 3]>, b: Option<[f32; 3]>| a.zip(b).map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]));
        let target = st.mod_state.active_shift.as_ref()
            .filter(|s| st.venue_stage.is_none() && matches!(s.stage, ShiftStage::ToDropoff { .. }))
            .map(|s| [s.active_target.x, s.active_target.y, s.active_target.z]);
        let seen = Seen {
            now_ms,
            truck: match (truck, st.work_vehicle) {
                (Some(_), _) => Truck::Ready,
                (None, Some(_)) => Truck::Gone,
                (None, None) => Truck::Coming,
            },
            trailer: match (haul.vehicle == StagedVehicle::Lost || is_wreck, trailer) {
                (true, _) => Trailer::Gone,
                (false, Some(_)) => Trailer::Ready,
                (false, None) => Trailer::Coming,
            },
            is_hitched: truck.and_then(|(truck, _)| trailers.is_hitched(ctx, truck)),
            in_truck: truck.is_some_and(|(truck, _)| {
                ctx.call(registry, hashes::GET_VEHICLE_PED_IS_IN, &[NativeValue::Handle(ped), NativeValue::Bool(false)])
                    == Ok(NativeValue::Handle(truck))
            }),
            has_stopped,
            pressed,
            is_delivering: target.is_some(),
            to_target_m: away(trailer_at, target),
            from_truck_m: away(trailer_at, truck_at),
        };
        let order = haul.rules.step(&seen);
        if let Some(order) = order {
            rt.logger.info(&format!(
                "trailer: {order:?} (hitched={:?}, {:?} m to go, {:?} m from the truck)",
                seen.is_hitched, seen.to_target_m, seen.from_truck_m
            ));
        }
        let title = venue_title(st);
        match order {
            Some(Order::Hitch) => {
                if let Some(((truck, _), trailer)) = truck.zip(trailer) {
                    trailers.hitch(ctx, truck, trailer);
                }
            }
            Some(Order::Unhitch) => {
                if let Some((truck, _)) = truck {
                    trailers.unhitch(ctx, truck);
                }
            }
            Some(Order::TellToUnhitch) => {
                st.active_objective_label = messages::UNHITCH.into();
                post_note_from(rt, &title, messages::UNHITCH);
            }
            Some(Order::TellItCameOff) => {
                if let Some(at) = trailer_at {
                    set_marker(ctx, rt, st, at, true);
                }
                post_note_from(rt, &title, messages::TRAILER_OFF);
            }
            Some(Order::TellHitchedAgain) => {
                if let Some(target) = target {
                    set_marker(ctx, rt, st, target, false);
                }
                post_note_from(rt, &title, messages::TRAILER_ON);
            }
            Some(Order::Delivered) => st.trailers_delivered += 1,
            None => {}
            Some(Order::GoWithout) => {
                st.pending_releases.extend(haul.release());
                // On the way already: the job is now to get there.
                if let Some(target) = target {
                    set_marker(ctx, rt, st, target, false);
                    if haul.vehicle.handle().is_some() {
                        post_note_from(rt, &title, messages::NO_TRAILER);
                    }
                }
                return;
            }
            Some(why @ (Order::Lost | Order::TruckLost)) => {
                st.haul = Some(haul);
                let why = if why == Order::Lost { messages::TRAILER_LOST } else { messages::TRUCK_LOST };
                end_shift_unpaid(ctx, rt, st, why);
                return;
            }
        }
        if let Some(trailer) = trailer.filter(|_| haul.rules.is_hitched()) {
            // Nothing is to appear on it right where it is delivered.
            let can_load = has_stopped && seen.to_target_m.is_none_or(|away| away > LOAD_BEFORE_M);
            load_trailer(ctx, rt, &mut haul, st.trailers_delivered, trailer, can_load, now_ms);
        }
        st.haul = Some(haul);
    }

    fn set_marker(ctx: GameContext, rt: &LiveRuntime, st: &mut LiveState, pos: [f32; 3], is_vehicle: bool) {
        let _ = gps::start_mission_gps_route(
            ctx, &rt.registry, gps::WAGESLAVE_GPS_SLOT, gps::COLOR_OBJECTIVE, pos,
        );
        st.marker = Some(pos);
        st.pending_mission_blip = Some(PendingMissionBlip {
            pos,
            is_vehicle,
            color: gps::COLOR_OBJECTIVE,
        });
        flush_pending_script_work(ctx, rt, st);
    }

    /// Moves the marker of a place to drive to out to the nearest road: many are given as the middle
    /// of a building. Deliveries on foot have their own way to the door.
    fn keep_marker_on_road(ctx: GameContext, rt: &LiveRuntime, st: &mut LiveState, player: [f32; 3], now_ms: i32) {
        let Some(marker) = st.marker.filter(|_| now_ms >= st.next_road_look_ms) else {
            return;
        };
        let moved = st.roadside_marker.filter(|moved| moved.at == marker);
        let origin = moved.map_or(marker, |moved| moved.origin);
        let is_close = (origin[0] - player[0]).hypot(origin[1] - player[1]) <= ROADS_KNOWN_WITHIN_M;
        if moved.is_some_and(|moved| moved.is_final || !is_close) {
            return;
        }
        let is = |at: [f32; 3], place: crate::jobs::Point| at == [place.x, place.y, place.z];
        let is_start = match (&st.venue_stage, &st.mod_state.active_shift) {
            (Some(vs), _) if awaited_food(st).is_none() && !vs.spawn_queued && is(origin, vs.venue.pos) => true,
            (None, Some(shift)) if !shift.job.is_hand_delivered() && is(marker, shift.active_target) => false,
            _ => return,
        };
        st.next_road_look_ms = now_ms.saturating_add(ROAD_LOOK_MS);
        let Some(road) = gps::roadside_by(ctx, &rt.registry, origin) else {
            return;
        };
        st.roadside_marker = Some(RoadMarker { origin, at: road, is_final: is_close });
        if road == marker {
            return;
        }
        rt.logger.info(&format!("marker for {origin:.1?} on the road at {road:.1?}, sure: {is_close}"));
        // The stop itself goes along, as arriving is measured from it.
        if let (false, Some(shift)) = (is_start, st.mod_state.active_shift.as_mut()) {
            shift.active_target = crate::jobs::Point::new(road[0], road[1], road[2]);
        }
        set_marker(ctx, rt, st, road, is_start);
    }

    /// Keeps the map waypoint on the shift's marker, so that the compass shows how far it is.
    fn drive_waypoint(ctx: GameContext, rt: &LiveRuntime, st: &mut LiveState, player: [f32; 3]) {
        let Some(live) = &rt.waypoint else {
            return;
        };
        let was_showing = st.waypoint.is_showing();
        let on_job = st.mod_state.active_shift.is_some();
        let on_map = live.on_map(ctx);
        let step = st.waypoint.step(on_job, st.marker, on_map);
        let gone = if on_job && step.is_none() { st.waypoint.put_back(player, on_map) } else { None };
        if let Some(step) = step.or(gone) {
            let again = if gone.is_some() { " again, as it was gone" } else { "" };
            rt.logger.info(&format!("map waypoint: {step:.1?}{again}"));
            live.apply(ctx, &rt.registry, step);
        }
        if st.waypoint.is_showing() && !was_showing {
            // The game draws its own route to the waypoint.
            let _ = gps::stop_gps_route(ctx, &rt.registry, gps::WAGESLAVE_GPS_SLOT);
        }
    }

    /// Where food the player does not have is: at the restaurant, or dropped.
    fn awaited_food(st: &LiveState) -> Option<[f32; 3]> {
        let food = st.food.as_ref()?;
        match food.carry.cargo() {
            // Until it is known where exactly, the restaurant is where to go.
            Cargo::Waiting => food.collect.map(|spot| spot.pos).or_else(|| {
                let venue = st.venue_stage.as_ref()?.venue.pos;
                Some([venue.x, venue.y, venue.z])
            }),
            Cargo::Dropped { pos, .. } => Some(pos),
            _ => None,
        }
    }

    /// Looks for somewhere to stand near `target`, and after a while settles for its surroundings.
    fn find_spot(
        ctx: GameContext,
        rt: &LiveRuntime,
        food: &mut FoodRun,
        target: [f32; 3],
        seen: &Seen,
    ) -> Option<Spot> {
        let away = (seen.player[0] - target[0]).hypot(seen.player[1] - target[1]);
        if away > ROUGH_SPOT_WITHIN_M {
            food.looking_since_ms = None;
        }
        if away > SPOT_SEARCH_RADIUS_M || seen.now_ms < food.next_look_ms {
            return None;
        }
        food.next_look_ms = seen.now_ms.saturating_add(SPOT_RETRY_MS);
        let since = *food.looking_since_ms.get_or_insert(seen.now_ms);
        let spot = gps::standing_point(ctx, &rt.registry, target)
            .filter(|&at| is_on_level(target, at))
            .map(|pos| Spot { pos, reach: SPOT_REACH_M, height: SPOT_HEIGHT_M })
            .or_else(|| {
                (away <= ROUGH_SPOT_WITHIN_M && seen.now_ms.saturating_sub(since) >= SPOT_SEARCH_MS)
                    .then_some(Spot { pos: target, reach: ROUGH_SPOT_REACH_M, height: f32::INFINITY })
            })?;
        food.looking_since_ms = None;
        rt.logger.info(&format!("food spot near {target:.1?}: {spot:.1?}"));
        Some(spot)
    }

    /// The inside at `at`, or None if the game cannot be asked.
    fn inside_at(ctx: GameContext, rt: &LiveRuntime, at: [f32; 3]) -> Option<i32> {
        match ctx.call(&rt.registry, hashes::GET_INTERIOR_AT_COORDS, &[NativeValue::Vec3(at)]) {
            Ok(NativeValue::Int(inside)) => Some(inside),
            _ => None,
        }
    }

    /// The inside nearest to `place`, or None if the game cannot be asked.
    fn inside_of(ctx: GameContext, rt: &LiveRuntime, place: [f32; 3]) -> Option<i32> {
        for at in crate::inside::points_around(place) {
            match inside_at(ctx, rt, at)? {
                OUTDOORS => {}
                inside => return Some(inside),
            }
        }
        Some(OUTDOORS)
    }

    /// The doors from outdoors into `inside`, that of `place`, or None if the game cannot tell all.
    fn ways_into(ctx: GameContext, rt: &LiveRuntime, place: [f32; 3], inside: i32) -> Option<Vec<WayIn>> {
        // Its doors may be on the far side of it.
        const DOORS_WITHIN_M: f32 = crate::inside::LOOK_WITHIN_M + 5.0;
        let doors = rt.doors.as_ref()?.near(ctx, &rt.registry, place, DOORS_WITHIN_M)?;
        let mut ways = Vec::new();
        for door in doors {
            let mut sides = Vec::new();
            for at in crate::inside::points_beside(door.pos) {
                sides.push((at, inside_at(ctx, rt, at)?));
            }
            ways.extend(WayIn::from_sides(door.pos, door.is_locked, &sides, inside));
        }
        Some(ways)
    }

    /// Where food waits outside a locked door, `at` being before it.
    fn spot_before(ctx: GameContext, rt: &LiveRuntime, at: [f32; 3]) -> Spot {
        // The nearest place to stand may be behind the door. Asked above the floor, as elsewhere.
        let is_outside = |pos: [f32; 3]| inside_at(ctx, rt, [pos[0], pos[1], pos[2] + 1.0]) == Some(OUTDOORS);
        let pos = gps::standing_point(ctx, &rt.registry, at)
            .filter(|&pos| is_on_level(at, pos) && is_outside(pos))
            .unwrap_or(at);
        Spot { pos, reach: SPOT_REACH_M, height: SPOT_HEIGHT_M }
    }

    /// Where the food waits. Settled when the player walks in, as only then is the inside sure to
    /// be there: before the nearest till, on the side they came from, or else a few steps on. For a
    /// place nobody can go into, somewhere outside it.
    fn find_pickup(
        ctx: GameContext,
        rt: &LiveRuntime,
        food: &mut FoodRun,
        venue: [f32; 3],
        (ped, seen): (EntityHandle, &Seen),
    ) -> Option<Spot> {
        let away = (seen.player[0] - venue[0]).hypot(seen.player[1] - venue[1]);
        if away > TILL_LOOK_WITHIN_M {
            food.outside_since_ms = None;
            return None;
        }
        // Nobody is kept waiting where there is no inside.
        if !food.skip_till && seen.now_ms >= food.next_inside_look_ms {
            food.next_inside_look_ms = seen.now_ms.saturating_add(crate::inside::LOOK_EVERY_MS);
            let found = inside_of(ctx, rt, venue);
            if food.inside.is_outdoors(found.map(|inside| inside != OUTDOORS), away, seen.now_ms) {
                rt.logger.info(&format!("no inside around {venue:.1?}: food outside"));
                food.skip_till = true;
            }
            // Whoever is in already has no use for food outside.
            let is_worth_a_look = away <= crate::inside::SURE_WITHIN_M && food.inside_since_ms.is_none();
            if let Some(inside) = found.filter(|&inside| inside != OUTDOORS && is_worth_a_look) {
                let ways = ways_into(ctx, rt, venue, inside);
                if food.ways_logged.as_ref() != Some(&ways) {
                    rt.logger.info(&format!("ways into {inside:#x} at {venue:.1?}: {ways:.1?}"));
                    food.ways_logged = Some(ways.clone());
                }
                if let Some(at) = food.shut.before_door(ways.as_deref(), venue, seen.now_ms) {
                    let spot = spot_before(ctx, rt, at);
                    rt.logger.info(&format!("the place at {venue:.1?} is locked: food before the door, {spot:.1?}"));
                    return Some(spot);
                }
            }
        }
        if food.skip_till {
            return find_spot(ctx, rt, food, venue, seen);
        }
        let interior = match ctx.call(&rt.registry, hashes::GET_INTERIOR_FROM_ENTITY, &[NativeValue::Handle(ped)]) {
            // Not another shop a few doors on.
            Ok(NativeValue::Int(interior)) if seen.on_foot && away <= REACH_FOOD_M => interior,
            _ => 0,
        };
        if interior == 0 {
            food.inside_since_ms = None;
            let is_at_door = away <= AT_DOOR_M && seen.on_foot;
            food.outside_since_ms = is_at_door.then(|| food.outside_since_ms.unwrap_or(seen.now_ms));
            let is_shut = food.outside_since_ms.is_some_and(|since| seen.now_ms.saturating_sub(since) >= NO_WAY_IN_MS);
            if is_shut {
                rt.logger.info(&format!("no way into the place at {venue:.1?}: food outside"));
                food.skip_till = true;
            }
            return None;
        }
        let is_first_look = food.inside_since_ms.is_none();
        let since = *food.inside_since_ms.get_or_insert(seen.now_ms);
        if seen.now_ms < food.next_look_ms {
            return None;
        }
        food.next_look_ms = seen.now_ms.saturating_add(TILL_RETRY_MS);
        let props = rt.props?;
        if is_first_look {
            let tills = TILLS.map(|till| props.nearest(ctx, &rt.registry, &[till], seen.player, TILL_RADIUS_M));
            rt.logger.info(&format!(
                "walked in at {:.1?} (interior {interior:#x}, {away:.0} m from its spot {venue:.1?}); tills: {tills:.1?}",
                seen.player
            ));
        }
        let stands = |at| gps::standing_point(ctx, &rt.registry, at);
        let till = props.nearest(ctx, &rt.registry, &TILLS, seen.player, TILL_RADIUS_M);
        let before_till = till.and_then(|(till, heading)| in_front_of_till(till, heading, seen.player, stands));
        let pos = match before_till {
            Some(pos) => pos,
            None if seen.now_ms.saturating_sub(since) < TILL_WAIT_MS => return None,
            None => near_the_door(seen.player, venue, stands).unwrap_or(seen.player),
        };
        rt.logger.info(&format!("food spot: {pos:.1?}, before a till: {}", before_till.is_some()));
        Some(Spot { pos, reach: SPOT_REACH_M, height: SPOT_HEIGHT_M })
    }

    /// Follows the food for one tick: where it is, and what the player is told about it.
    fn drive_food(
        ctx: GameContext,
        rt: &LiveRuntime,
        st: &mut LiveState,
        (ped, player): (EntityHandle, [f32; 3]),
        is_dead: bool,
        drop_pressed: bool,
        now_ms: i32,
    ) {
        let on_foot = match ctx.call(
            &rt.registry,
            hashes::GET_VEHICLE_PED_IS_IN,
            &[NativeValue::Handle(ped), NativeValue::Bool(false)],
        ) {
            Ok(NativeValue::Handle(vehicle)) => !vehicle.is_valid(),
            _ => return,
        };
        let Some(mut food) = st.food.take() else {
            return;
        };
        let health = rt.props.and_then(|props| props.health(ctx, ped));
        let hurt = health.zip(food.last_health).is_some_and(|(now, (of, before))| of == ped && now < before);
        food.last_health = health.map(|health| (ped, health));
        let hit = is_dead || hurt || rt.props.is_some_and(|props| props.is_knocked_down(ctx, ped));
        let holding = rt.props.and_then(|props| food.prop.holding(ctx, props, ped));
        let seen = Seen { player, on_foot, hit, holding, now_ms };

        let delivering_to = st
            .mod_state
            .active_shift
            .as_ref()
            .filter(|s| st.venue_stage.is_none() && matches!(s.stage, ShiftStage::ToDropoff { .. }))
            .map(|s| [s.active_target.x, s.active_target.y, s.active_target.z]);
        let mut news = None;
        let mut food_seen_at = None;
        if food.carry.cargo() == Cargo::Waiting && food.is_out_of_reach(&seen) {
            rt.logger.info("the food before the till was not collected: trying another spot");
            let left = rt.props.and_then(|props| food.prop.leave(ctx, &rt.registry, props, ped));
            st.pending_releases.extend(left.map(|(object, model)| (object, model, false)));
            food.collect = None;
            food.skip_till = true;
        }
        if food.carry.cargo() == Cargo::Waiting && food.collect.is_none() {
            if let Some(venue) = st.venue_stage.as_ref().map(|vs| vs.venue.pos) {
                food.collect = find_pickup(ctx, rt, &mut food, [venue.x, venue.y, venue.z], (ped, &seen));
                food_seen_at = food.collect.map(|spot| spot.pos);
            }
        }

        let was_dropped = matches!(food.carry.cargo(), Cargo::Dropped { .. });
        let change = food.carry.step(&seen, food.collect);
        let delivered = delivering_to.is_some_and(|center| {
            food.carry.deliver(&seen, center, drop_pressed, change, || {
                rt.props.and_then(|props| food.prop.position(ctx, &rt.registry, props))
            })
        });
        if change == Some(CarryChange::PutAway) {
            let vanished = rt.props.and_then(|props| food.prop.vanish(ctx, &rt.registry, props));
            st.pending_releases.extend(vanished.map(|(object, model)| (object, model, false)));
        }
        match change {
            Some(CarryChange::Dropped | CarryChange::PutDown) if !delivered => {
                if let Cargo::Dropped { pos, .. } = food.carry.cargo() {
                    food.marked_drop = Some(pos);
                    news = Some((pos, false, messages::ORDER_DROPPED));
                }
            }
            // Put down beside the car, it comes along when the player gets in.
            Some(CarryChange::PutAway) if !was_dropped => {}
            Some(CarryChange::PickedUp | CarryChange::PutAway) => {
                news = match (&st.venue_stage, delivering_to) {
                    (Some(vs), _) => Some((vs.staged_pos, true, messages::TAKE_TO_CAR)),
                    (None, Some(target)) => Some((target, false, messages::DELIVER_FOOD)),
                    (None, None) => None,
                };
            }
            _ => {}
        }
        if let Some(center) = delivering_to {
            let can_drop_here = seen.on_foot && !seen.hit && seen.holding != Some(false)
                && food.carry.cargo() == Cargo::Held && in_dropoff_area(center, player);
            if can_drop_here {
                if !food.drop_prompt_sent {
                    post_note_from(rt, &venue_title(st), messages::DROP_FOOD);
                    food.drop_prompt_sent = true;
                }
                if st.active_objective_label != messages::DROP_FOOD {
                    st.active_objective_label = messages::DROP_FOOD.into();
                }
            } else if st.active_objective_label == messages::DROP_FOOD {
                st.active_objective_label = messages::DELIVER_FOOD.into();
            }
        }

        if let (true, Cargo::Delivered { pos }) = (delivered, food.carry.cargo()) {
            rt.logger.info(&format!("food delivered at {pos:.1?}"));
        }
        let place = match food.carry.cargo() {
            Cargo::Waiting => food.collect.map(|spot| Place::Ground(spot.pos)),
            Cargo::Held => Some(Place::Held),
            Cargo::PutAway => Some(Place::Hidden),
            Cargo::Dropped { pos, .. } => Some(Place::Ground(pos)),
            Cargo::Delivered { pos } => Some(Place::Ground(pos)),
        };
        if let Some((props, place)) = rt.props.zip(place) {
            let news = food.prop.update(ctx, &rt.registry, props, &FOOD_BAGS, (ped, player), place, now_ms);
            if let Some(news) = news {
                rt.logger.info(&news);
            }
        } else if rt.props.is_some() {
            food.prop.preload(ctx, &rt.registry, &FOOD_BAGS);
        }
        let discarded = food.prop.take_discarded();
        st.pending_releases.extend(discarded.into_iter().map(|(object, model)| (object, model, false)));
        if let Some(at) = rt.props.and_then(|props| food.prop.position(ctx, &rt.registry, props)) {
            food.carry.lies_at(at);
        }
        let mut moved_to = None;
        if let (Cargo::Dropped { pos, .. }, Some(marked), false) = (food.carry.cargo(), food.marked_drop, hit) {
            if (marked[0] - pos[0]).hypot(marked[1] - pos[1]) > MARKER_DRIFT_M {
                food.marked_drop = Some(pos);
                moved_to = Some(pos);
            }
        }
        st.food = Some(food);
        if let Some(pos) = moved_to {
            set_marker(ctx, rt, st, pos, false);
        }
        if let (Some(pos), None) = (food_seen_at, &news) {
            // No card: the first one said so, and with the food at hand it would show too late.
            set_marker(ctx, rt, st, pos, false);
            st.active_objective_label = messages::COLLECT_ORDER.into();
        }
        if let Some((pos, is_vehicle, text)) = news {
            set_marker(ctx, rt, st, pos, is_vehicle);
            st.active_objective_label = text.into();
            post_note_from(rt, &venue_title(st), text);
        }
    }

    fn end_shift_unpaid(ctx: GameContext, rt: &LiveRuntime, st: &mut LiveState, why: &str) {
        clear_mission_nav(ctx, &rt.registry, st);
        st.mod_state.active_shift = None;
        st.mod_state.sync_shift();
        retire_work_vehicle(st, false);
        leave_food(ctx, rt, st);
        st.active_venue_name.clear();
        st.active_objective_label.clear();
        post_note(rt, why);
    }

    /// Sends away the passengers of rides that are over, however they ended. Also during missions.
    fn send_off_passengers(ctx: GameContext, rt: &LiveRuntime, st: &mut LiveState, player: [f32; 3], now_ms: i32) {
        let has_ride = st.mod_state.active_shift.as_ref().is_some_and(|s| {
            s.job == crate::jobs::JobKind::Taxi && matches!(s.stage, ShiftStage::ToPickup | ShiftStage::ToDropoff { .. })
        });
        if !has_ride {
            st.past_rides.extend(st.ride.take());
        }
        if !ctx.has_script_handler() {
            return;
        }
        for mut ride in std::mem::take(&mut st.past_rides) {
            ride.ped.cancel();
            if !ride.ped.is_settled() {
                // Still being made: they can only be sent away once they are there.
                if let Some(news) = ride.ped.update(ctx, &rt.registry, &[], player, ([0.0; 3], 0.0), now_ms) {
                    rt.logger.info(&news);
                }
            }
            let Some(passenger) = ride.ped.handle() else {
                if !ride.ped.is_settled() {
                    st.past_rides.push(ride);
                }
                continue;
            };
            if !is_live_vehicle(ctx, &rt.registry, passenger, ride.ped.model()) {
                continue;
            }
            let taxi = ride.taxi.filter(|&(taxi, model)| is_live_vehicle(ctx, &rt.registry, taxi, model));
            match taxi.filter(|&(taxi, _)| ped::is_in(ctx, &rt.registry, passenger, taxi)) {
                Some((taxi, _)) => ped::get_out(ctx, &rt.registry, passenger, taxi),
                None => ped::walk_off(ctx, &rt.registry, passenger),
            }
            st.pending_releases.push((passenger, ride.ped.model(), false));
        }
    }

    /// Follows the taxi's passenger for one tick, from being made near the pickup to walking off.
    fn drive_ride(
        ctx: GameContext,
        rt: &LiveRuntime,
        st: &mut LiveState,
        player: (EntityHandle, [f32; 3]),
        now_ms: i32,
    ) {
        let shift = st.mod_state.active_shift.as_ref().filter(|s| s.job == crate::jobs::JobKind::Taxi);
        let on_the_way = shift
            .filter(|_| st.venue_stage.is_none())
            .filter(|s| matches!(s.stage, ShiftStage::ToPickup | ShiftStage::ToDropoff { .. }))
            .map(|s| ([s.active_target.x, s.active_target.y, s.active_target.z], s.stage == ShiftStage::ToPickup));
        let Some((target, to_pickup)) = on_the_way else {
            return;
        };
        // A wreck is no taxi any more.
        let runs = |taxi| !rt.props.is_some_and(|props| props.is_dead(ctx, taxi));
        let taxi = st
            .work_vehicle
            .filter(|&(taxi, model)| is_live_vehicle(ctx, &rt.registry, taxi, model) && runs(taxi));
        let Some(props) = rt.props else {
            return;
        };
        let mut ride = st.ride.take().unwrap_or_default();
        ride.taxi = taxi.or(ride.taxi);
        let away = |a: [f32; 3], b: [f32; 3]| (a[0] - b[0]).hypot(a[1] - b[1]);

        let mut waits_at = None;
        if to_pickup && ride.spot.is_none() && now_ms >= ride.next_look_ms && away(player.1, target) <= SPOT_SEARCH_RADIUS_M {
            ride.next_look_ms = now_ms.saturating_add(SPOT_RETRY_MS);
            ride.spot = gps::waiting_spot(ctx, &rt.registry, target).or_else(|| {
                let at = gps::standing_point(ctx, &rt.registry, target).filter(|&at| is_on_level(target, at))?;
                (away(player.1, target) <= ROUGH_SPOT_WITHIN_M).then_some((at, 0.0))
            });
            waits_at = ride.spot.map(|(at, _)| at);
        }
        if let (true, Some(spot)) = (to_pickup, ride.spot) {
            // Someone else each time, but the same one while their model loads.
            let first = (spot.0[0].abs() as usize + st.mod_state.progress.rounds(crate::jobs::JobKind::Taxi) as usize) % PASSENGERS.len();
            let mut models = PASSENGERS;
            models.rotate_left(first);
            if let Some(news) = ride.ped.update(ctx, &rt.registry, &models, player.1, spot, now_ms) {
                rt.logger.info(&news);
            }
        }

        let handle = ride.ped.handle();
        let taxi_pos = taxi.and_then(|(taxi, _)| props.position(ctx, &rt.registry, taxi));
        let speed = taxi.and_then(|(taxi, _)| {
            match ctx.call(&rt.registry, hashes::GET_ENTITY_SPEED, &[NativeValue::Handle(taxi)]) {
                Ok(NativeValue::Float(speed)) => Some(speed),
                _ => None,
            }
        });
        let stop = if to_pickup { ride.spot.map_or(target, |(at, _)| at) } else { target };
        let seen = fare::Seen {
            passenger: handle.and_then(|passenger| {
                Some(fare::Passenger {
                    pos: props.position(ctx, &rt.registry, passenger)?,
                    in_taxi: taxi.is_some_and(|(taxi, _)| ped::is_in(ctx, &rt.registry, passenger, taxi)),
                    is_dead: props.is_dead(ctx, passenger),
                })
            }),
            taxi: taxi_pos.unwrap_or(player.1),
            has_taxi: taxi.is_some(),
            // Without a taxi, the job goes by where the player is.
            speed: speed.unwrap_or(if taxi.is_some() { f32::MAX } else { 0.0 }),
            player_drives: taxi.is_some_and(|(taxi, _)| ped::is_in(ctx, &rt.registry, player.0, taxi)),
            is_at_stop: away(taxi_pos.unwrap_or(player.1), stop) <= ARRIVAL_RADIUS_M,
            to_dropoff: !to_pickup,
            now_ms,
        };
        if let Some(passenger) = handle.filter(|_| !to_pickup && seen.passenger.as_ref().is_some_and(|p| p.in_taxi)) {
            // Also when it is switched during a ride.
            let wanted = st.mod_state.progress.luser.passengers_react;
            if ride.is_minding != wanted && ctx.has_script_handler() {
                ride.is_minding = wanted;
                ped::mind_the_world(ctx, &rt.registry, passenger, wanted);
                rt.logger.info(&format!("passenger reactions: {wanted}"));
            }
            if let Some((before, after)) = speed.and_then(|speed| ride.crashes.step(speed, now_ms)) {
                rt.logger.info(&format!("crash with a passenger: {before:.0} to {after:.0} m/s"));
            }
            let line = ped::last_line(ctx, &rt.registry, passenger);
            if line != ride.last_line {
                ride.last_line = line;
                if let Some(line) = line.filter(|_| DEV_LOG) {
                    let name = crate::reactions::line_name(line).unwrap_or("not known");
                    rt.logger.info(&format!("passenger says {line:#010x} ({name})"));
                }
            }
        }
        // An order needs a script to be given in, so the rules wait for one too.
        let order = if ctx.has_script_handler() { ride.rules.step(&seen) } else { None };
        if let Some(order) = order {
            rt.logger.info(&format!("passenger: {order:?}"));
        }
        if let (Some(order), Some(passenger)) = (order, handle) {
            match (order, taxi) {
                (fare::Order::Board, Some((taxi, _))) => {
                    ped::board(ctx, &rt.registry, passenger, taxi, fare::BOARDING_MS);
                    post_note(rt, messages::GETTING_IN);
                }
                (fare::Order::Leave, Some((taxi, _))) => ped::get_out(ctx, &rt.registry, passenger, taxi),
                (fare::Order::Wait, _) => ped::stand(ctx, &rt.registry, passenger),
                (fare::Order::WalkOff, _) => ped::walk_off(ctx, &rt.registry, passenger),
                (_, None) => {}
            }
        }
        let is_lost = ride.rules.is_lost();
        st.ride = Some(ride);
        if is_lost {
            end_shift_unpaid(ctx, rt, st, messages::PASSENGER_LOST);
        } else if let Some(at) = waits_at {
            rt.logger.info(&format!("passenger waits at {at:.1?}"));
            set_marker(ctx, rt, st, at, false);
        }
    }

    /// Where the shift's work vehicle is, unless it is gone or a wreck.
    fn work_vehicle_position(ctx: GameContext, rt: &LiveRuntime, st: &LiveState) -> Option<[f32; 3]> {
        let (vehicle, model) = st.work_vehicle?;
        if !is_live_vehicle(ctx, &rt.registry, vehicle, model) || rt.props.is_some_and(|props| props.is_dead(ctx, vehicle)) {
            return None;
        }
        let args = [NativeValue::Handle(vehicle), NativeValue::Bool(true)];
        match ctx.call(&rt.registry, hashes::GET_ENTITY_COORDS, &args) {
            Ok(NativeValue::Vec3(at)) => Some(at),
            _ => None,
        }
    }

    fn work_is_scooter(st: &LiveState) -> bool {
        st.work_vehicle.is_some_and(|(_, model)| model == crate::venues::vehicle_spec_for(crate::jobs::JobKind::Food).model_hash)
    }

    fn parking_message(st: &LiveState) -> &'static str {
        match st.mod_state.active_shift.as_ref().map(|shift| shift.job) {
            Some(crate::jobs::JobKind::Food) if work_is_scooter(st) => messages::PARK_THE_SCOOTER,
            Some(crate::jobs::JobKind::Food) => messages::PARK_THE_DELIVERY_CAR,
            _ => messages::PARK_THE_TAXI,
        }
    }

    /// After a ride or delivery, finds somewhere to leave the work vehicle.
    fn drive_park_up(ctx: GameContext, rt: &LiveRuntime, st: &mut LiveState, now_ms: i32) {
        let is_returning = st.mod_state.active_shift.as_ref().is_some_and(|s| s.stage == ShiftStage::Returning);
        let Some(mut park) = st.park_up.filter(|_| is_returning) else {
            st.park_up = None;
            st.park_place = None;
            return;
        };
        if now_ms < st.next_park_look_ms || !ctx.has_script_handler() {
            return;
        }
        let Some((vehicle, (_, model))) = work_vehicle_position(ctx, rt, st).zip(st.work_vehicle) else {
            return;
        };
        st.next_park_look_ms = now_ms.saturating_add(PLACEMENT_RETRY_MS);
        if let Some(place) = st.park_place {
            let is_vehicle_near = (place.pos[0] - vehicle[0]).hypot(place.pos[1] - vehicle[1]) <= 15.0;
            if is_vehicle_near || !place.became_unavailable(ctx, &rt.registry, rt.parking.as_ref()) {
                return;
            }
            rt.logger.info("the work vehicle's place was taken: looking for another");
            park.lost(now_ms);
            st.park_place = None;
        }
        let was_anywhere_fine = park.is_anywhere_fine(now_ms.saturating_sub(PLACEMENT_RETRY_MS));
        if was_anywhere_fine {
            return;
        }
        let scooter = work_is_scooter(st);
        let half_length = if scooter { 1.2 } else { 3.0 };
        let found = parking::after_dropoff(
            ctx, &rt.registry, rt.parking.as_ref(), park.dropoff,
            (model, half_length), park.may_use_roadside(now_ms),
        );
        if let Some(place) = found {
            rt.logger.info(&format!("leave the work vehicle at {:.1?}, parking_bay={}", place.pos, place.is_parking_bay()));
            park.found(place.pos);
            st.park_place = Some(place);
            set_marker(ctx, rt, st, place.pos, false);
            post_note_from(rt, &venue_title(st), parking_message(st));
        } else if park.is_anywhere_fine(now_ms) {
            rt.logger.info("nowhere to leave the work vehicle: anywhere will do");
            clear_mission_nav(ctx, &rt.registry, st);
            let text = if scooter { messages::PARK_AND_GET_OFF } else { messages::PARK_AND_GET_OUT };
            st.active_objective_label = text.into();
            post_note_from(rt, &venue_title(st), text);
        }
        st.park_up = Some(park);
    }

    /// Puts the food down for good and hands its bag back to the game.
    fn leave_food(ctx: GameContext, rt: &LiveRuntime, st: &mut LiveState) {
        let Some((mut food, props)) = st.food.take().zip(rt.props) else {
            return;
        };
        let Ok(NativeValue::Handle(ped)) = ctx.call(&rt.registry, hashes::PLAYER_PED_ID, &[]) else {
            return;
        };
        let left = food.prop.leave(ctx, &rt.registry, props, ped);
        st.pending_releases.extend(left.map(|(object, model)| (object, model, false)));
    }

    /// Whether to log what is only of use for finding out more about the game.
    const DEV_LOG: bool = cfg!(feature = "dev-log");

    /// Logs each change in what the game has the player carry, such as a cooler on a dock, and
    /// each new thing a pedestrian holds.
    fn log_carried_by_game(
        ctx: GameContext,
        rt: &LiveRuntime,
        st: &mut LiveState,
        (ped, pos): (EntityHandle, [f32; 3]),
        now_ms: i32,
    ) {
        let Some(props) = rt.props.filter(|_| DEV_LOG && now_ms >= st.next_carried_look_ms) else {
            return;
        };
        st.next_carried_look_ms = now_ms.saturating_add(1_000);
        let carried = props.describe_carried(ctx, &rt.registry, ped);
        if carried != st.carried_by_game {
            rt.logger.info(&format!("player carries: {}", carried.as_deref().unwrap_or("nothing")));
            st.carried_by_game = carried;
        }
        let others = nearby_peds(ctx, &rt.registry, ped);
        // To learn which lines this game has: each is logged once.
        for &other in &others {
            let Some(line) = ped::last_line(ctx, &rt.registry, other) else {
                continue;
            };
            if st.lines_heard.is_new(&format!("{line:#010x}")) {
                let away = props
                    .position(ctx, &rt.registry, other)
                    .map_or("?".into(), |at| format!("{:.0}", (at[0] - pos[0]).hypot(at[1] - pos[1])));
                let name = crate::reactions::line_name(line).unwrap_or("not known");
                rt.logger.info(&format!("someone {away} m away says {line:#010x} ({name})"));
            }
        }
        if now_ms < st.next_peds_look_ms {
            return;
        }
        st.next_peds_look_ms = now_ms.saturating_add(5_000);
        for other in others {
            for held in props.describe_held(ctx, &rt.registry, other) {
                if st.held_by_peds.is_new(&held) {
                    let away = props
                        .position(ctx, &rt.registry, other)
                        .map_or("?".into(), |at| format!("{:.0}", (at[0] - pos[0]).hypot(at[1] - pos[1])));
                    rt.logger.info(&format!("pedestrian {away} m away: {held}"));
                    if st.held_by_peds.is_full() {
                        rt.logger.info("that was the last new thing logged for pedestrians this session");
                    }
                }
            }
        }
    }

    fn post_note_from(rt: &LiveRuntime, title: &str, msg: &str) {
        rt.logger.info(&format!("{title}: {msg}"));
        if let Some(n) = rt.notifier {
            unsafe { n.post_mobile_card(title, msg, 6.0) };
        }
    }

    /// The name on messages that are not from a place: that of the app of the job, or of the open one.
    static SENDER: Mutex<&'static str> = Mutex::new("WageSlave");

    fn post_note(rt: &LiveRuntime, msg: &str) {
        rt.logger.info(msg);
        let sender = SENDER.lock().map_or("WageSlave", |name| *name);
        if let Some(n) = rt.notifier {
            unsafe { n.post_mobile_card(sender, msg, 5.0) };
        }
    }

    /// Takes the next spawn request, leaving those whose model is still being looked for: two new
    /// vehicles of one model could not be told apart.
    fn next_spawn(st: &mut LiveState) -> Option<PendingVehicleSpawn> {
        let staged = st.venue_stage.as_ref().filter(|vs| vs.vehicle.is_searching());
        let next = st.pending_spawns.iter().position(|req| {
            staged.is_none_or(|vs| vs.spec.model_hash != req.model_hash)
        })?;
        st.pending_spawns.remove(next)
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
        let paid = actions.iter().any(|a| matches!(a, crate::shift::JobAction::PayShift { .. }));
        for act in actions {
            match act {
                crate::shift::JobAction::SetRoute { target, label } => {
                    let title = venue_title(st);
                    apply_mission_route(ctx, rt, st, target, false, &title, &label);
                }
                crate::shift::JobAction::ParkAndGetOut => {
                    clear_mission_nav(ctx, &rt.registry, st);
                    use crate::jobs::JobKind;
                    let park_after = st.mod_state.active_shift.as_ref()
                        .filter(|s| matches!(s.job, JobKind::Taxi | JobKind::Food));
                    if let Some(shift) = park_after {
                        let target = shift.active_target;
                        let dropoff = match st.food.as_ref().map(|food| food.carry.cargo()) {
                            Some(Cargo::Delivered { pos }) => pos,
                            _ => [target.x, target.y, target.z],
                        };
                        // Finish handling the order before the parking route takes over.
                        leave_food(ctx, rt, st);
                        st.park_up = Some(crate::park_up::ParkUp::new(dropoff, now_ms));
                        st.park_place = None;
                        st.next_park_look_ms = 0;
                        st.active_objective_label = parking_message(st).into();
                    } else {
                        st.active_objective_label = messages::PARK_AND_GET_OUT.into();
                        post_note_from(rt, &venue_title(st), messages::PARK_AND_GET_OUT);
                    }
                }
                crate::shift::JobAction::PayShift { job, on_time_stops, late_stops } => {
                    let level = st.mod_state.progress.level(job);
                    let multiplier = st.mod_state.progress.multiplier_for(job, st.mod_state.menu.has_luser);
                    let pay = |base| crate::pay::Pay::for_shift(base, level, on_time_stops, late_stops, multiplier);
                    let (earned, payout) = (pay(job.listed_pay()), pay(job.base_pay()));
                    let change = st.mod_state.progress.complete(job);
                    let _ = st.mod_state.progress.save(&st.store, save_id, save_id);
                    let credited = rt
                        .bank
                        .and_then(|b| unsafe { b.apply_bank_delta(payout as i64) })
                        .is_some();
                    let popup_body = messages::paid(
                        &messages::payer(job, &buckme_sender_for(job, &st.active_venue_name)),
                        payout,
                        change.leveled_up().then_some(change.new_level),
                        credited,
                    );
                    rt.logger.info(&format!(
                        "job payout: job={job:?} earned=${earned} amount=${payout} on_time={on_time_stops} late={late_stops} credited={credited} msg='{popup_body}'"
                    ));
                    st.pending_buckme_popup = Some(PendingBuckMePopup {
                        deliver_at_ms: now_ms.saturating_add(BUCKME_POPUP_DELAY_MS),
                        body: popup_body,
                        fee: credited.then(|| (messages::employer(job), messages::rental_fee(job, earned, payout))),
                    });
                }
                crate::shift::JobAction::CleanupShiftEntities => {
                    clear_mission_nav(ctx, &rt.registry, st);
                    st.active_objective_label.clear();
                    retire_work_vehicle(st, paid);
                    leave_food(ctx, rt, st);
                }
                _ => {}
            }
        }
        st.mod_state.sync_shift();
        if st.mod_state.active_shift.is_none() {
            st.active_venue_name.clear();
        }
    }

    fn venue_title(st: &LiveState) -> String {
        let job = st.mod_state.active_shift.as_ref().map(|s| s.job);
        if let Some(brand) = job.and_then(messages::luser_brand) {
            brand.into()
        } else if st.active_venue_name.is_empty() {
            "WageSlave Dispatch".into()
        } else {
            st.active_venue_name.clone()
        }
    }

    /// Puts the Lüser app on the phone next to WageSlave.
    fn add_luser_app(rt: &LiveRuntime, st: &mut LiveState) {
        const TRIES: u8 = 20;
        let Some(np) = rt.native_phone.filter(|_| st.luser_handle == 0 && st.luser_tries < TRIES) else {
            return;
        };
        st.luser_tries += 1;
        let icon = luser_ui::icon_rgba(128);
        // SAFETY: a C string, and 128 by 128 pixels of RGBA.
        st.luser_handle = unsafe { np.register_custom_app(c"Lüser".as_ptr(), icon.as_ptr(), 0, 0, 0) };
        st.mod_state.menu.has_luser = st.luser_handle != 0;
        if st.luser_handle != 0 || st.luser_tries == TRIES {
            rt.logger.info(&format!("Lüser app: handle={} after {} tries", st.luser_handle, st.luser_tries));
        }
    }

    /// Tells the phone whether the menu's app is open.
    fn show_app(np: &SharedNativePhone, app: menu::PhoneApp, luser_handle: u8, open: bool) {
        match app {
            menu::PhoneApp::WageSlave => np.set_app_open(ModNamespace::CareerGarage, open),
            menu::PhoneApp::Luser => np.set_app_open_handle(luser_handle, open),
        }
    }

    /// Where the player is being sent on this shift, if anywhere.
    fn destination(st: &LiveState) -> Option<[f32; 3]> {
        if let Some(pos) = awaited_food(st) {
            return Some(pos);
        }
        if let Some(vs) = &st.venue_stage {
            return Some(vs.staged_pos);
        }
        let shift = st.mod_state.active_shift.as_ref()?;
        if shift.stage == ShiftStage::Returning {
            return st.park_place.map(|place| place.pos);
        }
        matches!(shift.stage, ShiftStage::ToPickup | ShiftStage::ToDropoff { .. })
            .then(|| [shift.active_target.x, shift.active_target.y, shift.active_target.z])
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
        let now_ms = match ctx.call(&rt.registry, hashes::GET_GAME_TIMER, &[]) {
            Ok(NativeValue::Int(t)) => t,
            _ => 0,
        };
        let now_secs = (now_ms.max(0) / 1000) as u32;
        // A loaded save knows nothing of the shift: drop it unpaid rather than pay into it.
        if now_ms > 0 && now_ms < st.last_now_ms {
            st.pending_buckme_popup = None;
            st.venue_stage = None;
            st.haul = None;
            leave_food(ctx, rt, &mut st);
            st.next_carried_look_ms = 0;
            st.next_peds_look_ms = 0;
            st.next_road_look_ms = 0;
            st.roadside_marker = None;
            st.park_up = None;
            st.park_place = None;
            st.dress_up = None;
            let ride = st.ride.take();
            st.past_rides.extend(ride);
            st.waypoint.forget_players();
            st.work_vehicle = None;
            st.pending_releases.clear();
            st.pending_spawns.clear();
            if st.mod_state.active_shift.take().is_some() {
                clear_mission_nav(ctx, &rt.registry, &mut st);
                st.mod_state.sync_shift();
                st.active_venue_name.clear();
                st.active_objective_label.clear();
                rt.logger.info("game timer went back (save loaded): shift dropped");
            }
        }
        if now_ms > 0 {
            st.last_now_ms = now_ms;
        }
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
                let mut cards = vec![("BuckMe", popup.body.clone())];
                if let Some((from, fee)) = popup.fee.clone() {
                    cards.extend(fee.map(|text| (from, text)));
                }
                st.pending_buckme_popup = None;
                if let Some(n) = rt.notifier {
                    // The game shows them one after the other.
                    for (from, body) in cards {
                        unsafe { n.post_mobile_card(from, &body, 6.0) };
                    }
                }
            }
        }

        // Mask out F4 in live gameplay so WageSlave opens natively from Jason/Lucia's 3D phone.
        let raw_mask = sample_live_key_mask() & !KeyCode::F4.bit();
        let mut input = st.tracker.sample(raw_mask);
        if in_world {
            log_carried_by_game(ctx, rt, &mut st, (ped_handle, player_pos), now_ms);
            dress_up(ctx, rt, &mut st, now_ms);
            send_off_passengers(ctx, rt, &mut st, player_pos, now_ms);
            if !mission_active {
                let set_down = (st.food.is_some() || st.haul.is_some())
                    && is_playing
                    && !st.mod_state.menu.open
                    && !rt.native_phone.is_some_and(|phone| phone.is_phone_open())
                    && ctx.hub().is_none_or(|hub| hub.shared_focus_tag() == 0)
                    && (input.edge(KeyCode::InteractE).just_pressed || input.edge(KeyCode::DpadRight).just_pressed)
                    && ctx.call(&rt.registry, hashes::IS_PLAYER_CONTROL_ON, &[NativeValue::Int(0)])
                        == Ok(NativeValue::Bool(true));
                drive_food(ctx, rt, &mut st, (ped_handle, player_pos), is_dead, set_down, now_ms);
                drive_haul(ctx, rt, &mut st, ped_handle, set_down, now_ms);
                drive_ride(ctx, rt, &mut st, (ped_handle, player_pos), now_ms);
                drive_park_up(ctx, rt, &mut st, now_ms);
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
            } else if mission_active {
                let acts = st
                    .mod_state
                    .active_shift
                    .as_mut()
                    .map(|s| s.event(crate::shift::JobEvent::MissionEntered))
                    .unwrap_or_default();
                dispatch_shift_actions(ctx, rt, &mut st, acts, now_ms, save_id);
                post_note(rt, messages::MISSION_ENDED);
            } else if is_playing && !is_dead {
                if st.venue_stage.is_some() {
                    let mut boarded_stage: Option<(VenuePickupStage, EntityHandle)> = None;
                    let mut queue_venue_spawn: Option<PendingVehicleSpawn> = None;
                    let mut arrived_card: Option<String> = None;
                    let mut snapped_veh_pos: Option<[f32; 3]> = None;
                    let has_food = st.food.as_ref().is_none_or(|food| food.carry.is_with_player());
                    let mut order_first = false;
                    let mut new_dress_up = None;
                    let stage_spawn_pending = !st.pending_spawns.is_empty();
                    let job = st.mod_state.active_shift.as_ref().map(|s| s.job);
                    if let Some(ref mut vs) = st.venue_stage {
                        let dx = player_pos[0] - vs.staged_pos[0];
                        let dy = player_pos[1] - vs.staged_pos[1];
                        let dist2d = (dx * dx + dy * dy).sqrt();

                        let placement = (!vs.spawn_queued
                            && dist2d <= VENUE_SPAWN_RADIUS_M
                            && ctx.has_script_handler()
                            && now_ms >= vs.retry_at_ms)
                            .then(|| {
                                let found = work_vehicle_placement(ctx, rt, vs, player_pos, now_ms);
                                if let Err(why) = found {
                                    let search = &vs.parking_search;
                                    if search.looks % 5 == 1 {
                                        rt.logger.info(&format!(
                                            "no space at {} yet, {dist2d:.0}m away: {why:?} {search:.1?}",
                                            vs.venue.name
                                        ));
                                    }
                                    if why == parking::NoPlace::NothingFree && !vs.no_parking_sent {
                                        vs.no_parking_sent = true;
                                        post_note(rt, messages::NO_PARKING_YET);
                                    }
                                    vs.retry_at_ms = now_ms.saturating_add(PLACEMENT_RETRY_MS);
                                }
                                found.ok()
                            })
                            .flatten();
                        if let Some(placement) = placement {
                            vs.spawn_queued = true;
                            vs.staged_pos = placement.pos;
                            snapped_veh_pos = Some(placement.pos);
                            queue_venue_spawn = Some(PendingVehicleSpawn {
                                model_hash: vs.spec.model_hash,
                                placement,
                                label: vs.spec.display_name.to_string(),
                                deadline_ms: now_ms.saturating_add(SPAWN_TIMEOUT_MS),
                                preset_hash: None,
                            });
                            rt.logger.info(&format!(
                                "staging {} at {} pos={:.1?} hdg={:.0} parking_bay={} ({:.0}m away; {:?}; spaces loaded {:?}, {} in reach, nearest {:.1?}; gaps {}, raised {:?}, vehicles {:?}, roadside beside a pavement {:?})",
                                vs.spec.display_name, vs.venue.name, placement.pos, placement.heading_deg,
                                placement.is_parking_bay(), dist2d, vs.parking_search.rejected,
                                vs.parking_search.loaded, vs.parking_search.own_spaces, vs.parking_search.nearest, vs.parking_search.gaps, vs.parking_search.raised, vs.parking_search.vehicles,
                                vs.parking_search.beside_pavement,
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
                        }

                        if vs.vehicle.is_searching() && ctx.has_script_handler() {
                            let found = vehicles_near(ctx, &rt.registry, vs.staged_pos, vs.spec.model_hash, vs.vehicle.is_hard_to_find(now_ms))
                                .into_iter()
                                .find(|&veh| vs.vehicle.found(veh, now_ms));
                            if let Some(veh) = found {
                                keep_vehicle(ctx, &rt.registry, veh);
                                let is_theirs = set_theirs_to_use(ctx, &rt.registry, veh, true);
                                rt.logger.info(&format!("work vehicle is the player's to use: {is_theirs}"));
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
                                new_dress_up = Some(DressUp {
                                    vehicle: veh,
                                    spec: vs.spec,
                                    fitted_ms: None,
                                    is_ours: job != Some(crate::jobs::JobKind::CarDelivery),
                                });
                            } else if vs.vehicle == StagedVehicle::Lost {
                                rt.logger.warn(&format!(
                                    "{} at {} disappeared before it was boarded",
                                    vs.spec.display_name, vs.venue.name
                                ));
                            }
                        }

                        if vs.vehicle == StagedVehicle::Lost && vs.spawn_retries < SPAWN_RETRIES {
                            vs.spawn_retries += 1;
                            if let Some(spare) = job.and_then(crate::venues::spare_vehicle_for) {
                                vs.spec = spare;
                            }
                            rt.logger.info(&format!("trying again with a {}", vs.spec.display_name));
                            vs.vehicle = StagedVehicle::default();
                            vs.spawn_queued = false;
                            vs.room_since_ms = None;
                            vs.arrived_prompt_sent = false;
                            vs.retry_at_ms = now_ms.saturating_add(PLACEMENT_RETRY_MS);
                        } else if vs.vehicle == StagedVehicle::Lost && !vs.missing_told {
                            vs.missing_told = true;
                            post_note(rt, &messages::vehicle_missing(vs.spec.display_name));
                        }

                        // Only count as boarded when sitting inside the actual work vehicle model
                        // (not the personal car the player drove over in!).
                        let mut in_work_vehicle = false;
                        let mut can_board: Option<EntityHandle> = None;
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
                                        can_board = vs.vehicle.can_board(cur_veh).then_some(cur_veh);
                                    }
                                }
                            }
                        }

                        order_first = in_work_vehicle && !has_food;
                        if !in_work_vehicle
                            && has_food
                            && vs.vehicle.handle().is_some()
                            && dist2d <= VENUE_PROMPT_RADIUS_M
                            && !vs.arrived_prompt_sent
                        {
                            vs.arrived_prompt_sent = true;
                            arrived_card =
                                Some(messages::get_in(vs.spec.display_name, vs.spec.is_bike()));
                        }

                        if let Some(veh) = can_board.filter(|_| has_food && dist2d <= VENUE_BOARD_RADIUS_M) {
                            boarded_stage = st.venue_stage.take().map(|vs| (vs, veh));
                        }
                    }

                    st.dress_up = new_dress_up.or(st.dress_up.take());
                    if let Some(food) = st.food.as_mut().filter(|food| order_first && !food.order_first_told) {
                        food.order_first_told = true;
                        post_note(rt, messages::ORDER_FIRST);
                    }
                    if let Some(req) = queue_venue_spawn {
                        st.pending_spawns.push_back(req);
                    }
                    if let Some(vpos) = snapped_veh_pos {
                        if awaited_food(&st).is_none() {
                            set_marker(ctx, rt, &mut st, vpos, true);
                        }
                    }
                    if let Some(text) = arrived_card {
                        post_note_from(rt, &venue_title(&st), &text);
                    }
                    if let Some((vs, boarded)) = boarded_stage {
                        // The vehicle actually boarded, which may replace a lost one.
                        st.work_vehicle = Some((boarded, vs.spec.model_hash));
                        let job_kind = st.mod_state.active_shift.as_ref().map(|s| s.job);
                        // For venue-originated pickup jobs (Food/Truck/CarDelivery), boarding at
                        // the restaurant/depot/workshop starts the delivery leg directly.
                        let auto_advance = matches!(
                            job_kind,
                            Some(
                                crate::jobs::JobKind::Food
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
                            let title = venue_title(&st);
                            apply_mission_route(ctx, rt, &mut st, target, false, &title, &label);
                        }
                    }
                } else {
                    let arrival_event = st.mod_state.active_shift.as_ref().and_then(|s| {
                        let dx = player_pos[0] - s.active_target.x;
                        let dy = player_pos[1] - s.active_target.y;
                        let dist2d = (dx * dx + dy * dy).sqrt();
                        let arrived = match (&st.food, &st.ride) {
                            (Some(food), _) => matches!(food.carry.cargo(), Cargo::Delivered { .. }),
                            (None, Some(ride)) if s.stage == ShiftStage::ToPickup => ride.rules.is_picked_up(),
                            (None, Some(ride)) => ride.rules.is_dropped_off(),
                            (None, None) => st.haul.as_ref().map_or(dist2d <= ARRIVAL_RADIUS_M, |haul| haul.rules.is_delivered()),
                        };
                        if arrived {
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
                                crate::shift::ShiftStage::Returning
                                | crate::shift::ShiftStage::Ended => None,
                            }
                        } else {
                            None
                        }
                    });
                    // Paid only once out of the work vehicle; a failed query waits.
                    let returning = st
                        .mod_state
                        .active_shift
                        .as_ref()
                        .is_some_and(|s| s.stage == ShiftStage::Returning);
                    let is_parked = st.park_up.is_none_or(|park| park.may_be_paid(work_vehicle_position(ctx, rt, &st), now_ms));
                    // An unreadable bank waits too, so that the pay is not lost.
                    let left_event = (returning
                        && is_parked
                        && rt.bank.and_then(|b| unsafe { b.read_bank_balance() }).is_some()
                        && matches!(
                            ctx.call(
                                &rt.registry,
                                hashes::GET_VEHICLE_PED_IS_IN,
                                &[NativeValue::Handle(ped_handle), NativeValue::Bool(false)],
                            ),
                            Ok(NativeValue::Handle(current))
                                if st.work_vehicle.is_none_or(|(work, _)| work != current)
                        ))
                    .then_some(crate::shift::JobEvent::LeftWorkVehicle);
                    if let Some(ev) = arrival_event.or(left_event) {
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
        let mut spawn = rt.spawner.zip(next_spawn(&mut st));
        if let Some((_, req)) = &mut spawn {
            if req.placement.became_unavailable(ctx, &rt.registry, rt.parking.as_ref()) {
                let placement = st
                    .venue_stage
                    .as_mut()
                    .and_then(|vs| work_vehicle_placement(ctx, rt, vs, player_pos, now_ms).ok());
                match placement {
                    Some(placement) => {
                        req.placement = placement;
                        if let Some(vs) = st.venue_stage.as_mut() {
                            vs.staged_pos = placement.pos;
                        }
                        if awaited_food(&st).is_none() {
                            set_marker(ctx, rt, &mut st, placement.pos, true);
                        }
                    }
                    None => {
                        if let Some(vs) = st.venue_stage.as_mut() {
                            // Look again at once, with the marker back on the venue.
                            vs.spawn_queued = false;
                            vs.retry_at_ms = now_ms;
                            let venue = vs.venue.pos;
                            vs.staged_pos = [venue.x, venue.y, venue.z];
                            let marker = vs.staged_pos;
                            if awaited_food(&st).is_none() {
                                set_marker(ctx, rt, &mut st, marker, true);
                            }
                        }
                        spawn = None;
                    }
                }
            }
        }
        if let Some((spawner, req)) = spawn {
            let pos = req.placement.pos;
            // Seen before submitting, so it cannot be the vehicle this request creates.
            let already_there = vehicles_near(ctx, &rt.registry, pos, req.model_hash, false);
            match unsafe {
                spawner.try_spawn(ctx, &rt.registry, req.model_hash, pos, req.placement.heading_deg, req.preset_hash)
            } {
                SpawnSubmitResult::Queued(id) => {
                    rt.logger.info(&format!(
                        "spawned {} at ({:.1},{:.1},{:.1}) queue_id={} parking_bay={} preset={:#x}",
                        req.label, pos[0], pos[1], pos[2], id,
                        req.placement.is_parking_bay(), req.preset_hash.unwrap_or(0)
                    ));
                    if let Some(vs) = st.venue_stage.as_mut() {
                        vs.vehicle.spawned(now_ms, already_there);
                    }
                }
                SpawnSubmitResult::StreamingModel | SpawnSubmitResult::QueueBusy
                    if now_ms < req.deadline_ms =>
                {
                    st.pending_spawns.push_back(req);
                }
                other => {
                    rt.logger.warn(&format!("spawn {} failed: {other:?}", req.label));
                }
            }
        }

        if in_world {
            keep_marker_on_road(ctx, rt, &mut st, player_pos, now_ms);
            drive_waypoint(ctx, rt, &mut st, player_pos);
        }

        st.mod_state.sync_shift();

        if let Some(hub) = ctx.hub() {
            st.arbiter.sync_from_hub(hub);
        }
        let up_held = input.edge(KeyCode::Up).down || input.edge(KeyCode::PadUp).down;
        let down_held = input.edge(KeyCode::Down).down || input.edge(KeyCode::PadDown).down;
        if let Some(np) = rt.native_phone {
            np.tick(ctx.tick_number(), up_held, down_held);
        }

        add_luser_app(rt, &mut st);
        let sender = st.mod_state.active_shift.as_ref().and_then(|s| messages::luser_brand(s.job));
        if let Ok(mut name) = SENDER.lock() {
            let luser_is_open = st.mod_state.menu.open && st.mod_state.menu.app == menu::PhoneApp::Luser;
            *name = sender.unwrap_or(if luser_is_open { "Lüser" } else { "WageSlave" });
        }
        let mut just_launched = false;
        if let Some(np) = rt.native_phone {
            let luser = st.luser_handle;
            let launched = if np.poll_launch(ModNamespace::CareerGarage) {
                Some(menu::PhoneApp::WageSlave)
            } else if np.poll_launch_handle(luser) {
                Some(menu::PhoneApp::Luser)
            } else {
                None
            };
            if st.mod_state.menu.open && !np.is_phone_open() {
                let LiveState { mod_state, arbiter, .. } = &mut *st;
                mod_state.menu.close_native(arbiter);
                show_app(np, mod_state.menu.app, luser, false);
            } else if let Some(app) = launched {
                let LiveState { mod_state, arbiter, glass, .. } = &mut *st;
                if mission_active {
                    show_app(np, app, luser, false);
                    post_note(rt, &refusal_message(Some(&MoneyError::MissionActive)));
                } else if mod_state.menu.open_app(app, arbiter) {
                    show_app(np, app, luser, true);
                    glass.begin_splash();
                    just_launched = true;
                } else {
                    show_app(np, app, luser, false);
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
            show_app(np, st.mod_state.menu.app, st.luser_handle, st.mod_state.menu.open);
        }
        if let Some(hub) = ctx.hub() {
            st.arbiter.sync_to_hub(hub, ModNamespace::CareerGarage);
        }

        match action {
            menu::MenuAction::StartJob(job) => {
                match st.mod_state.start_shift(job, now_secs, mission_active, player_pos) {
                    Ok(actions) => {
                        clear_mission_nav(ctx, &rt.registry, &mut st);
                        retire_work_vehicle(&mut st, false);
                        leave_food(ctx, rt, &mut st);
                        st.food = job.is_hand_delivered().then(FoodRun::default);
                        let has_trailer = job == crate::jobs::JobKind::Truck && rt.trailers.is_some();
                        st.haul = has_trailer.then(HaulRun::default);
                        let venue = crate::venues::nearest_venue(job, player_pos);
                        let spec = crate::venues::vehicle_spec_for(job);
                        let first_route = actions.into_iter().find_map(|a| match a {
                            crate::shift::JobAction::SetRoute { target, label } => Some((target, label)),
                            _ => None,
                        });
                        st.active_venue_name = venue.name.to_string();
                        st.venue_stage = Some(VenuePickupStage {
                            venue,
                            spec,
                            parking_half_length: match job {
                                crate::jobs::JobKind::Truck if has_trailer => RIG_HALF_LENGTH_M,
                                crate::jobs::JobKind::Truck => TRUCK_HALF_LENGTH_M,
                                crate::jobs::JobKind::Mail => 3.7,
                                crate::jobs::JobKind::Food => 1.2,
                                _ => 3.0,
                            },
                            staged_pos: [venue.pos.x, venue.pos.y, venue.pos.z],
                            spawn_queued: false,
                            spawn_retries: 0,
                            missing_told: false,
                            vehicle: StagedVehicle::default(),
                            arrived_prompt_sent: false,
                            retry_at_ms: 0,
                            no_parking_sent: false,
                            parking_search: parking::JobSearch::default(),
                            pending_route: first_route,
                            has_trailer,
                            room_since_ms: None,
                        });
                        let label = messages::start(job, spec.display_name, crate::places::name_of(venue.pos).unwrap_or(venue.name));
                        let title = venue_title(&st);
                        apply_mission_route(ctx, rt, &mut st, venue.pos, !job.is_hand_delivered(), &title, &label);
                    }
                    Err(crate::shift::ShiftError::AlreadyOnShift(_)) => {
                        post_note(rt, messages::END_SHIFT_FIRST);
                    }
                    Err(crate::shift::ShiftError::MissionActive) => {
                        post_note(rt, &refusal_message(Some(&MoneyError::MissionActive)));
                    }
                }
            }
            menu::MenuAction::EndShift => end_shift_unpaid(ctx, rt, &mut st, messages::ENDED_EARLY),
            menu::MenuAction::ToggleJobPanel(_)
            | menu::MenuAction::ToggleReactions(_)
            | menu::MenuAction::SetMultiplier(_) => {
                let _ = st.mod_state.progress.save(&st.store, save_id, save_id);
            }
            menu::MenuAction::None => {}
            other => {
                rt.logger.info(&format!("menu action: {other:?}"));
            }
        }

        if let Some(np) = rt.native_phone {
            if let Some(mut panel) = frame.active_panel {
                let mut status = None;
                if !st.mod_state.menu.jobs().is_empty() {
                    if let Some(ref vs) = st.venue_stage {
                        let to = destination(&st).unwrap_or(vs.staged_pos);
                        let dist = (player_pos[0] - to[0]).hypot(player_pos[1] - to[1]).round() as i32;
                        panel.subtitle = format!("{} -> {} ({dist}m)", vs.venue.name, vs.spec.display_name);
                        status = Some(format!("{}, {} m", vs.venue.name, dist / 10 * 10));
                    } else if let Some(ref shift) = st.mod_state.active_shift {
                        let target = [shift.active_target.x, shift.active_target.y, shift.active_target.z];
                        let to = destination(&st).or_else(|| (shift.stage != ShiftStage::Returning).then_some(target));
                        let dist = to.map(|to| (player_pos[0] - to[0]).hypot(player_pos[1] - to[1]).round() as i32);
                        let obj = if st.active_objective_label.is_empty() {
                            shift.job.title().to_string()
                        } else {
                            st.active_objective_label.clone()
                        };
                        panel.subtitle = dist.map_or_else(|| obj.clone(), |dist| format!("{obj} ({dist}m)"));
                        status = Some(dist.map_or_else(|| obj.clone(), |dist| format!("{obj}, {} m", dist / 10 * 10)));
                    }
                }
                let clock = PhoneScreenSnapshot::read_clock_hhmm(ctx, &rt.registry);
                let bal = rt
                    .bank
                    .and_then(|b| unsafe { b.read_bank_balance() })
                    .unwrap_or(0);
                let active_tab = st.mod_state.menu.active_tab();
                let is_luser = st.mod_state.menu.app == menu::PhoneApp::Luser;
                let tabs: &[&str] =
                    if is_luser { &["Lüser", "Lüser Eats", "Settings"] } else { &["Jobs", "Settings"] };
                let tabs = tabs.iter().map(|&tab| tab.into()).collect();
                let mut snap = PhoneScreenSnapshot::from_ui_panel(&panel, clock, bal, tabs, active_tab);
                if is_luser {
                    snap.banner = status.map(|status| (status, String::new()));
                    let handle = st.luser_handle;
                    st.glass.publish_luser(np, handle, snap);
                } else {
                    st.glass.publish(np, ModNamespace::CareerGarage, Some(snap));
                }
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
        let props = tick.hub().and_then(|hub| LiveProps::bind(&image, hub));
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
            "WageSlave app registered on shared tick hub slot {} (bank_ok={} notify_ok={} spawner_ok={} story_ok={} props_ok={} native_phone=[{}])",
            tick.slot(),
            bank.is_some(),
            notifier.is_some(),
            spawner.is_some(),
            story.is_some(),
            props.is_some(),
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
        if let Ok(loaded_progress) = Progress::load(&store, save_id) {
            mod_state.progress = loaded_progress;
        }
        let _ = LIVE_RUNTIME.set(LiveRuntime {
            registry,
            parking: parking::bind(&image),
            doors: Doors::bind(&image),
            waypoint: LiveWaypoint::bind(&image),
            plates: LivePlates::bind(&image),
            trailers: LiveTrailers::bind(&image),
            prop_sets: LivePropSets::bind(&image),
            bank,
            notifier,
            spawner,
            story,
            props,
            native_phone,
            logger,
            state: Mutex::new(LiveState {
                mod_state,
                tracker: InputTracker::new(),
                arbiter: InputArbiter::new(),
                glass: PhoneGlassRenderer::new(),
                logged_first_tick: false,
                pending_spawns: VecDeque::new(),
                venue_stage: None,
                food: None,
                haul: None,
                trailers_delivered: 0,
                roadside_marker: None,
                next_road_look_ms: 0,
                ride: None,
                park_up: None,
                park_place: None,
                next_park_look_ms: 0,
                past_rides: Vec::new(),
                carried_by_game: None,
                next_carried_look_ms: 0,
                next_peds_look_ms: 0,
                luser_handle: 0,
                luser_tries: 0,
                dress_up: None,
                held_by_peds: SeenOnce::default(),
                lines_heard: SeenOnce::default(),
                work_vehicle: None,
                pending_releases: Vec::new(),
                last_now_ms: 0,
                mission_active: false,
                active_venue_name: String::new(),
                active_mission_blip: None,
                pending_mission_blip: None,
                marker: None,
                waypoint: LentWaypoint::default(),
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
