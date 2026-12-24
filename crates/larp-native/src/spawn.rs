//! Live GTA VI 1.0.2.1 vehicle spawning via the game's verified `vehicle_create.submit` queue.
//!
//! Uses only the binary-verified 1.0.2.1 RVA (`0x04ABE250`, 12-byte prologue) and `0xC0`-byte
//! `VehicleCreateRequest` layout (studied from MIT-licensed `letilav0/VISE` `vehicle_create.hpp`).
//! Never creates an unpinned script task; submits directly to the game's vehicle create queue
//! with null callbacks inside a validated `scrThread_interp` script tick.

use crate::image::GameImage;
use crate::native::{hashes, EntityHandle, NativeRegistry, NativeValue};
use crate::staging::FIND_RADIUS_M;
use crate::tick::GameContext;
use crate::vehicles::NearbyVehicles;

/// Binary-verified RVA of GTA VI 1.0.2.1 `vehicle_create.submit`.
pub const RVA_VEHICLE_CREATE_SUBMIT: u32 = 0x04AB_E250;

/// Verified 12-byte prologue at [`RVA_VEHICLE_CREATE_SUBMIT`].
pub const VEHICLE_CREATE_PROLOGUE: &[u8] = &[
    0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0x68, 0x08, 0x00, 0x00,
];

pub const VEHICLE_CREATE_STATUS_TAKEN: i32 = 5;
pub const VEHICLE_CREATE_STATUS_BUSY: i32 = 1;
pub const VEHICLE_CREATE_NO_REQUEST: u32 = 0xFFFF_FFFF;

#[repr(C, align(16))]
#[derive(Clone, Copy, Default)]
pub struct VehicleCreatePosition {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub pad: f32,
}

/// Exact `0xC0`-byte vehicle create queue request expected by GTA VI 1.0.2.1 `submit`.
#[repr(C, align(16))]
pub struct VehicleCreateRequest {
    pub model: u64,                     // +0x00
    pub random_type: u32,               // +0x08
    pub reserved0: u32,                 // +0x0C
    pub variation: *mut u8,             // +0x10
    pub variation_hash: u32,            // +0x18 (factory preset hash; 0 = model default)
    pub region: i32,                    // +0x1C (-1 = default)
    pub position: VehicleCreatePosition,// +0x20
    pub heading: f32,                   // +0x30 (radians)
    pub ground_offset: f32,             // +0x34
    pub flags: [u8; 0x18],              // +0x38 (+0x3A and +0x45 set to 1)
    pub tuning: f32,                    // +0x50
    pub placement_radius: f32,          // +0x54 (3.0m)
    pub reserved1: u64,                 // +0x58
    pub mod_capacity: u32,              // +0x60 (9)
    pub mod_count: u32,                 // +0x64 (0)
    pub mods: *mut u32,                 // +0x68 (&mut inline_mods[0])
    pub inline_mods: [u32; 9],          // +0x70
    pub reserved2: [u32; 3],            // +0x94
    pub rotation: VehicleCreatePosition,// +0xA0
    pub script_hash: u32,               // +0xB0
    pub source_index: i32,              // +0xB4 (-1)
    pub extra_tuning: f32,              // +0xB8
    pub reserved3: u32,                 // +0xBC
}

const _: () = {
    assert!(std::mem::size_of::<VehicleCreatePosition>() == 16);
    assert!(std::mem::size_of::<VehicleCreateRequest>() == 0xC0);
};

impl VehicleCreateRequest {
    /// Builds a request for `model` at `pos` facing `heading_deg`, optionally as a factory
    /// preset (police, taxi, ...).
    ///
    /// The preset belongs here rather than in a later `_APPLY_VEHICLE_PRESET_BY_HASH` call:
    /// the game builds the vehicle from the preset's own part list, and falls back to the
    /// model default if the preset is unknown or for another model. Applying a preset
    /// afterwards instead strips and re-streams parts on a live vehicle.
    ///
    /// `mods` is left null; the caller points it at `inline_mods` once the request is pinned.
    pub fn new(model: u64, pos: [f32; 3], heading_deg: f32, preset_hash: Option<u32>) -> Self {
        let mut flags = [0u8; 0x18];
        flags[0x3A - 0x38] = 1;
        flags[0x45 - 0x38] = 1;
        Self {
            model,
            random_type: 0,
            reserved0: 0,
            variation: std::ptr::null_mut(),
            variation_hash: preset_hash.unwrap_or(0),
            region: -1,
            position: VehicleCreatePosition {
                x: pos[0],
                y: pos[1],
                z: pos[2],
                pad: 0.0,
            },
            heading: heading_deg.to_radians(),
            ground_offset: 0.0,
            flags,
            tuning: 0.0,
            placement_radius: crate::hideouts::VEHICLE_PLACEMENT_RADIUS_M,
            reserved1: 0,
            mod_capacity: 9,
            mod_count: 0,
            mods: std::ptr::null_mut(),
            inline_mods: [0u32; 9],
            reserved2: [0u32; 3],
            rotation: VehicleCreatePosition::default(),
            script_hash: 0,
            source_index: -1,
            extra_tuning: 0.0,
            reserved3: 0,
        }
    }
}

/// Result of submitting a vehicle creation request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnSubmitResult {
    /// Game accepted the vehicle spawn request (`id`).
    Queued(u32),
    /// Model is still streaming in; caller should keep retrying on subsequent ticks.
    StreamingModel,
    /// Vehicle create queue was temporarily busy; retry next tick.
    QueueBusy,
    /// Invalid model/coords or game refused the request.
    Refused,
}

/// Verified runtime handle to GTA VI 1.0.2.1's vehicle creation queue.
#[derive(Clone, Copy)]
pub struct LiveVehicleSpawner {
    base: usize,
}

impl LiveVehicleSpawner {
    /// Verifies the 12-byte prologue at [`RVA_VEHICLE_CREATE_SUBMIT`] before enabling spawning.
    pub fn bind(image: &GameImage) -> Option<Self> {
        image
            .check(RVA_VEHICLE_CREATE_SUBMIT, VEHICLE_CREATE_PROLOGUE)
            .ok()?;
        Some(Self {
            base: image.base().as_ptr() as usize,
        })
    }

    /// Requests streaming for `model_hash` if needed, and once loaded submits the vehicle to
    /// GTA VI's create queue at `(x, y, z)` with `heading_deg` (converted to radians),
    /// built as factory preset `preset_hash` when given.
    ///
    /// # Safety
    /// Must be called only inside a validated `scrThread_interp` script context on 1.0.2.1.
    #[cfg(windows)]
    pub unsafe fn try_spawn(
        &self,
        ctx: GameContext,
        registry: &NativeRegistry,
        model_hash: u64,
        pos: [f32; 3],
        heading_deg: f32,
        preset_hash: Option<u32>,
    ) -> SpawnSubmitResult {
        if model_hash == 0
            || !pos[0].is_finite()
            || !pos[1].is_finite()
            || !pos[2].is_finite()
            || pos[0].abs() >= 32_768.0
            || pos[1].abs() >= 32_768.0
            || crate::hideouts::blocks_vehicle_placement(ctx, pos)
        {
            return SpawnSubmitResult::Refused;
        }

        let loaded = matches!(
            ctx.call(registry, hashes::HAS_MODEL_LOADED, &[NativeValue::U64(model_hash)]),
            Ok(NativeValue::Bool(true))
        );
        if !loaded {
            let _ = ctx.call(registry, hashes::REQUEST_MODEL, &[NativeValue::U64(model_hash)]);
            return SpawnSubmitResult::StreamingModel;
        }

        let mut req = VehicleCreateRequest::new(model_hash, pos, heading_deg, preset_hash);
        req.mods = req.inline_mods.as_mut_ptr();

        #[repr(C, align(16))]
        struct NullCallbacks([usize; 12]);
        let callbacks = NullCallbacks([0usize; 12]);
        let mut status: i32 = 0;

        let submit_fn: unsafe extern "C" fn(
            *mut VehicleCreateRequest,
            *const std::ffi::c_void,
            *mut i32,
        ) -> u32 = unsafe { std::mem::transmute(self.base + RVA_VEHICLE_CREATE_SUBMIT as usize) };

        let id = unsafe {
            submit_fn(
                &mut req as *mut VehicleCreateRequest,
                &callbacks as *const NullCallbacks as *const std::ffi::c_void,
                &mut status as *mut i32,
            )
        };
        if status == VEHICLE_CREATE_STATUS_TAKEN && id != VEHICLE_CREATE_NO_REQUEST {
            let _ = ctx.call(
                registry,
                hashes::SET_MODEL_AS_NO_LONGER_NEEDED,
                &[NativeValue::U64(model_hash)],
            );
            SpawnSubmitResult::Queued(id)
        } else if status == VEHICLE_CREATE_STATUS_BUSY && id == VEHICLE_CREATE_NO_REQUEST {
            SpawnSubmitResult::QueueBusy
        } else {
            SpawnSubmitResult::Refused
        }
    }

    /// Non-Windows stub.
    ///
    /// # Safety
    /// No-op on non-Windows hosts.
    #[cfg(not(windows))]
    pub unsafe fn try_spawn(
        &self,
        _ctx: GameContext,
        _registry: &NativeRegistry,
        _model_hash: u64,
        _pos: [f32; 3],
        _heading_deg: f32,
        _preset_hash: Option<u32>,
    ) -> SpawnSubmitResult {
        let _ = self.base;
        SpawnSubmitResult::Refused
    }
}

/// The vehicle of `model_hash` closest to `pos`, if one is within `radius_m`.
pub(crate) fn closest_vehicle(
    ctx: GameContext,
    registry: &NativeRegistry,
    pos: [f32; 3],
    radius_m: f32,
    model_hash: u64,
) -> Option<EntityHandle> {
    query_closest_vehicle(ctx, registry, pos, radius_m, model_hash).filter(|veh| veh.is_valid())
}

/// Returns the engine's handle (possibly empty), or None when the query failed.
pub(crate) fn query_closest_vehicle(
    ctx: GameContext,
    registry: &NativeRegistry,
    pos: [f32; 3],
    radius_m: f32,
    model_hash: u64,
) -> Option<EntityHandle> {
    match ctx.call(
        registry,
        hashes::GET_CLOSEST_VEHICLE,
        &[
            NativeValue::Vec3(pos),
            NativeValue::Float(radius_m),
            NativeValue::U64(model_hash),
            NativeValue::Int(70),
        ],
    ) {
        Ok(NativeValue::Handle(veh)) => Some(veh),
        _ => None,
    }
}

/// The vehicles of `model_hash` around a spawn point.
///
/// From the list of vehicles around the player, or by asking the game where that does not reach or
/// `ask_game` says that the list has not helped. Asking can crash the game over who sits in a
/// vehicle of this model (see [`crate::vehicles`]). It only answers with the closest one, so a
/// vehicle standing nearer would hide the one just spawned: several points around `pos` find both.
pub fn vehicles_near(
    ctx: GameContext,
    registry: &NativeRegistry,
    pos: [f32; 3],
    model_hash: u64,
    ask_game: bool,
) -> Vec<EntityHandle> {
    let nearby = NearbyVehicles::find(ctx, registry);
    if let Some(listed) = nearby.within(pos, FIND_RADIUS_M) {
        let listed: Vec<_> = listed.filter(|&veh| is_live_vehicle(ctx, registry, veh, model_hash)).collect();
        if !ask_game || !listed.is_empty() {
            return listed;
        }
    }
    const HALF: f32 = FIND_RADIUS_M / 2.0;
    let mut vehicles: Vec<EntityHandle> =
        closest_vehicle(ctx, registry, pos, FIND_RADIUS_M, model_hash).into_iter().collect();
    if vehicles.is_empty() {
        return vehicles;
    }
    for (dx, dy) in [
        (0.0, 0.0), (HALF, 0.0), (-HALF, 0.0), (0.0, HALF), (0.0, -HALF),
        (HALF, HALF), (HALF, -HALF), (-HALF, HALF), (-HALF, -HALF),
    ] {
        let from = [pos[0] + dx, pos[1] + dy, pos[2]];
        if let Some(veh) = closest_vehicle(ctx, registry, from, HALF, model_hash) {
            if !vehicles.contains(&veh) {
                vehicles.push(veh);
            }
        }
    }
    vehicles
}

/// Whether `vehicle` still resolves to a live entity of `model_hash`. `GET_ENTITY_MODEL`
/// answers 0 for a stale handle, unlike `SET_TAXI_LIGHTS`, which dereferences it unchecked.
pub fn is_live_vehicle(
    ctx: GameContext,
    registry: &NativeRegistry,
    vehicle: EntityHandle,
    model_hash: u64,
) -> bool {
    ctx.call(registry, hashes::GET_ENTITY_MODEL, &[NativeValue::Handle(vehicle)])
        == Ok(NativeValue::U64(model_hash))
}

/// Keeps the game from removing `vehicle`, on behalf of the script being visited.
pub fn keep_vehicle(ctx: GameContext, registry: &NativeRegistry, vehicle: EntityHandle) {
    let _ = ctx.call(
        registry,
        hashes::SET_ENTITY_AS_MISSION_ENTITY,
        &[
            NativeValue::Handle(vehicle),
            NativeValue::Bool(true),
            NativeValue::Bool(true),
        ],
    );
}

/// Hands a kept vehicle back to the game, which removes it once nobody is near.
///
/// The visited script may differ from the one [`keep_vehicle`] ran in, so this first takes the
/// vehicle over. Needs a script handler.
pub fn release_vehicle(ctx: GameContext, registry: &NativeRegistry, vehicle: EntityHandle) {
    keep_vehicle(ctx, registry, vehicle);
    let mut handle = vehicle;
    let _ = ctx.call(
        registry,
        hashes::SET_ENTITY_AS_NO_LONGER_NEEDED,
        &[NativeValue::U64(&raw mut handle as u64)],
    );
}

/// Whether taking `vehicle` is a theft. One that was only spawned is a stranger's to the game: whoever
/// sees the player get on it calls the police.
pub fn set_theirs_to_use(ctx: GameContext, registry: &NativeRegistry, vehicle: EntityHandle, is_theirs: bool) -> bool {
    let set = |native: u64, value: bool| {
        ctx.call(registry, native, &[NativeValue::Handle(vehicle), NativeValue::Bool(value)]).is_ok()
    };
    let owned = set(hashes::SET_VEHICLE_HAS_BEEN_OWNED_BY_PLAYER, is_theirs);
    let stolen = set(hashes::SET_VEHICLE_IS_STOLEN, !is_theirs);
    // Taking it back makes it stolen, not hunted for already.
    owned && stolen && (!is_theirs || set(hashes::SET_VEHICLE_IS_WANTED, false))
}

/// All police by the name the game's own scripts use, `law`; and those the player has to do with where
/// they are. Each keeps its own record of the player.
const LAW: u32 = 0x11CA_4541;
const LOCAL_POLICE: u32 = 0;

/// Asks whether these police would know the player. There are two records to look in, what the ones on
/// the case know and what is remembered beyond it. With neither switched on the game always says no.
fn knows_player_args(player: EntityHandle, police: u32) -> [NativeValue; 6] {
    let (on_the_case, remembered, only_from_here) = (true, true, false);
    [
        NativeValue::Handle(player),
        NativeValue::Hash(police),
        NativeValue::Bool(on_the_case),
        NativeValue::Int(0), // not used by the game
        NativeValue::Bool(remembered),
        NativeValue::Bool(only_from_here),
    ]
}

fn most_known(answers: [Option<i32>; 2]) -> Option<i32> {
    answers.into_iter().flatten().max()
}

/// What the police have on the player, beside the stars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoliceFile {
    pub score: Option<i32>,
    /// The cases they are on, for the local police and for all, and those kept though they have ended.
    pub incidents: [Option<i32>; 2],
    pub ended_incidents: [Option<i32>; 2],
    pub pursuers: Option<i32>,
    pub evasion: Option<i32>,
    /// Whether they would know the player by their looks, their face or their vehicle: the red stars.
    pub looks: Option<i32>,
    pub face: Option<i32>,
    pub vehicle: Option<i32>,
}

impl PoliceFile {
    /// What the game answers when they would know the player.
    const KNOWN: i32 = 3;

    pub fn read(ctx: GameContext, registry: &NativeRegistry, player: EntityHandle) -> Self {
        let ped = NativeValue::Handle(player);
        let ask = |native, args: &[NativeValue]| match ctx.call(registry, native, args) {
            Ok(NativeValue::Int(answer)) => Some(answer),
            _ => None,
        };
        let (zero, yes) = (NativeValue::Int(0), NativeValue::Bool(true));
        let case = |has_ended: bool| {
            [LOCAL_POLICE, LAW].map(|police| {
                ask(hashes::GET_WANTED_INCIDENT_FOR_PED, &[ped, NativeValue::Hash(police), NativeValue::Bool(has_ended)])
            })
        };
        let known = |by| most_known([LOCAL_POLICE, LAW].map(|police| ask(by, &knows_player_args(player, police))));
        Self {
            score: ask(hashes::GET_WANTED_SCORE, &[ped]),
            incidents: case(false),
            ended_incidents: case(true),
            pursuers: ask(hashes::GET_NUM_LAW_PURSUERS, &[ped]),
            evasion: ask(hashes::GET_EVASION_STATE_FOR_PED, &[ped, zero, yes]),
            looks: known(hashes::GET_RECOGNITION_STATE_FOR_PED_APPEARANCE),
            face: known(hashes::GET_RECOGNITION_STATE_FOR_PED_IDENTITY),
            vehicle: known(hashes::GET_RECOGNITION_STATE_FOR_PED_VEHICLE),
        }
    }

    /// Whether they still look for the player, or would know them on sight.
    pub fn is_open(self) -> bool {
        self.incidents.into_iter().flatten().any(|id| id != -1)
            || self.pursuers.is_some_and(|count| count > 0)
            || [self.looks, self.face, self.vehicle].contains(&Some(Self::KNOWN))
    }
}

/// The police cases the player has been in, by number. One can stay open where it is, with its red
/// stars, after the game no longer has it down as the player's.
#[derive(Debug, Default)]
pub struct PoliceCases(Vec<i32>);

impl PoliceCases {
    const MOST: usize = 16;

    pub fn note(&mut self, file: PoliceFile) {
        for case in file.incidents.into_iter().chain(file.ended_incidents).flatten() {
            if case != -1 && !self.0.contains(&case) {
                if self.0.len() == Self::MOST {
                    self.0.remove(0);
                }
                self.0.push(case);
            }
        }
    }

    /// Closes those that are still open, and tells which. Only for a player who should have none.
    pub fn close_open(&mut self, ctx: GameContext, registry: &NativeRegistry) -> Vec<i32> {
        let mut closed = std::mem::take(&mut self.0);
        closed.retain(|&case| {
            let args = [NativeValue::Int(case), NativeValue::Bool(false)];
            ctx.call(registry, hashes::IS_INCIDENT_VALID, &args) == Ok(NativeValue::Bool(true))
        });
        for &case in &closed {
            let _ = ctx.call(registry, hashes::DELETE_INCIDENT, &[NativeValue::Int(case)]);
        }
        closed
    }
}

/// Makes all police forget what the player, and the vehicle they were seen in, look like. In the order
/// of the game's own scripts: witnesses first, then the case, then what is remembered beyond it.
fn forget_description(ctx: GameContext, registry: &NativeRegistry, player: EntityHandle) {
    let (ped, all_police) = (NativeValue::Handle(player), NativeValue::Hash(LAW));
    let of_anyone = NativeValue::Handle(EntityHandle::ZERO);
    let _ = ctx.call(registry, hashes::ABSOLVE_PED_FROM_WITNESSES, &[ped, all_police, NativeValue::Bool(true)]);
    for police in [all_police, NativeValue::Hash(LOCAL_POLICE)] {
        let _ = ctx.call(registry, hashes::CLEAR_PED_LAW_JURISDICTION, &[ped, police]);
    }
    let _ = ctx.call(registry, hashes::ABSOLVE_PED_WITNESS_RECORDS, &[ped, all_police, of_anyone]);
    let _ = ctx.call(registry, hashes::RESET_ENTITY_LAW_RECORDS_FOR_FACTION, &[ped, all_police]);
}

/// Makes the police forget the player's crimes and the vehicle they are in, or were last.
pub fn forget_crimes(ctx: GameContext, registry: &NativeRegistry, player: EntityHandle) {
    let ped = NativeValue::Handle(player);
    // The game's own way back to no stars comes first, while all it goes by is still there. Beside the
    // player it stops the officers around, their vehicles and whoever is with the player. Clearing
    // the level alone leaves out any case that has someone else down as the suspect.
    let _ = ctx.call(registry, hashes::SET_PLAYER_WANTED_LEVEL, &[ped, NativeValue::Int(0)]);
    // Stars that have turned red are not in the wanted level: the police know what the player looks
    // like. That goes first, while the case it belongs to is still open, or it would outlive it.
    forget_description(ctx, registry, player);
    for record in [false, true] {
        let _ = ctx.call(registry, hashes::CLEAR_CRIME_RECORD_FOR_PED, &[ped, NativeValue::Bool(record)]);
    }
    for forget in
        [hashes::DISCARD_CRIMES_OF_PED, hashes::END_LAW_RESPONSE_FOR_PED, hashes::CLEAR_PLAYER_WANTED_LEVEL]
    {
        let _ = ctx.call(registry, forget, &[ped]);
    }
    // And again as the game's scripts do it, once the level is cleared.
    forget_description(ctx, registry, player);
    let last_too = NativeValue::Bool(true);
    if let Ok(NativeValue::Handle(vehicle)) = ctx.call(registry, hashes::GET_VEHICLE_PED_IS_IN, &[ped, last_too]) {
        if vehicle.is_valid() {
            for mark in [hashes::SET_VEHICLE_IS_STOLEN, hashes::SET_VEHICLE_IS_WANTED] {
                let _ = ctx.call(registry, mark, &[NativeValue::Handle(vehicle), NativeValue::Bool(false)]);
            }
        }
    }
}

/// Registers a purchased/owned vehicle directly with GTA VI `1.0.2.1` so it is owned by the
/// player, marked not stolen, and tracked on the map/radar without a manual Pay 'n' Spray trip.
pub fn register_owned_vehicle(
    ctx: GameContext,
    registry: &NativeRegistry,
    vehicle: EntityHandle,
) -> bool {
    if !vehicle.is_valid() {
        return false;
    }
    let owned = ctx
        .call(
            registry,
            hashes::SET_VEHICLE_HAS_BEEN_OWNED_BY_PLAYER,
            &[NativeValue::Handle(vehicle), NativeValue::Bool(true)],
        )
        .is_ok();
    let not_stolen = ctx
        .call(
            registry,
            hashes::SET_VEHICLE_IS_STOLEN,
            &[NativeValue::Handle(vehicle), NativeValue::Bool(false)],
        )
        .is_ok();
    let tracked = ctx
        .call(
            registry,
            hashes::SET_VEHICLE_TRACKED_FOR_PLAYER,
            &[NativeValue::Handle(vehicle), NativeValue::Bool(true)],
        )
        .is_ok();
    owned && not_stolen && tracked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn police_cases_are_noted_once_and_the_oldest_forgotten_first() {
        let file = |now: i32, ended: i32| PoliceFile {
            score: None,
            incidents: [Some(now), Some(-1)],
            ended_incidents: [Some(ended), None],
            pursuers: None,
            evasion: None,
            looks: None,
            face: None,
            vehicle: None,
        };
        let mut cases = PoliceCases::default();
        cases.note(file(4, 4));
        cases.note(file(5, 4));
        cases.note(file(-1, -1));
        assert_eq!(cases.0, [4, 5]);
        (6..40).for_each(|case| cases.note(file(case, -1)));
        assert!(cases.0.len() == PoliceCases::MOST && cases.0.last() == Some(&39) && !cases.0.contains(&4));
    }

    #[test]
    fn the_police_file_is_open_while_they_search_or_would_know_the_player() {
        let clean = PoliceFile {
            score: Some(0),
            incidents: [Some(-1); 2],
            ended_incidents: [Some(7), Some(-1)],
            pursuers: Some(0),
            evasion: Some(0),
            looks: Some(1),
            face: Some(1),
            vehicle: Some(1),
        };
        assert!(!clean.is_open(), "an ended case is no search");
        assert!(PoliceFile { incidents: [Some(-1), Some(7)], ..clean }.is_open(), "any kind of police");
        assert!(PoliceFile { pursuers: Some(2), ..clean }.is_open(), "still being chased");
        assert!(PoliceFile { looks: Some(3), ..clean }.is_open(), "red stars");
        assert!(PoliceFile { face: Some(3), ..clean }.is_open(), "red stars");
        assert!(PoliceFile { vehicle: Some(3), ..clean }.is_open(), "they look for the car");
    }

    #[test]
    fn being_known_to_any_police_counts() {
        assert_eq!(most_known([Some(1), Some(3)]), Some(3));
        assert_eq!(most_known([Some(3), Some(1)]), Some(3));
        assert_eq!(most_known([None, Some(1)]), Some(1));
        assert_eq!(most_known([None, None]), None);
    }

    #[test]
    fn what_the_police_know_is_asked_of_both_their_records() {
        // The game looks in a record only where its switch is on, and otherwise says "not known".
        let on = NativeValue::Bool(true);
        let args = knows_player_args(EntityHandle([1, 2]), LAW);
        assert_eq!(args[1], NativeValue::Hash(crate::prop_set::name_hash("law")), "all police, by name");
        assert_eq!((args[2], args[4]), (on, on));
        assert_eq!(args[5], NativeValue::Bool(false), "wherever the player is");
    }

    #[test]
    fn vehicle_create_request_matches_gta6_1021_layout() {
        assert_eq!(std::mem::size_of::<VehicleCreateRequest>(), 0xC0);
        assert_eq!(std::mem::offset_of!(VehicleCreateRequest, position), 0x20);
        assert_eq!(std::mem::offset_of!(VehicleCreateRequest, heading), 0x30);
        assert_eq!(std::mem::offset_of!(VehicleCreateRequest, flags), 0x38);
        assert_eq!(std::mem::offset_of!(VehicleCreateRequest, placement_radius), 0x54);
        assert_eq!(std::mem::offset_of!(VehicleCreateRequest, mod_capacity), 0x60);
        assert_eq!(std::mem::offset_of!(VehicleCreateRequest, mods), 0x68);
        assert_eq!(std::mem::offset_of!(VehicleCreateRequest, inline_mods), 0x70);
        assert_eq!(std::mem::offset_of!(VehicleCreateRequest, rotation), 0xA0);
        assert_eq!(std::mem::offset_of!(VehicleCreateRequest, source_index), 0xB4);
    }

    /// Reads the raw `u32` the game's `submit` would load from `request + offset`.
    fn game_reads_u32(req: &VehicleCreateRequest, offset: usize) -> u32 {
        assert!(offset + 4 <= std::mem::size_of::<VehicleCreateRequest>());
        // SAFETY: `offset..offset + 4` lies inside the initialized, padding-free request.
        unsafe { std::ptr::read_unaligned((req as *const VehicleCreateRequest).cast::<u8>().add(offset).cast()) }
    }

    #[test]
    fn a_factory_preset_travels_in_the_field_the_game_builds_the_vehicle_from() {
        // `0x144AB8D9F` loads `[request + 0x18]`; `0x56C55834` is "Stanier G2 Taxi 1".
        let taxi = VehicleCreateRequest::new(0xBF0A_70C5_2349_C98F, [1.0, 2.0, 3.0], 90.0, Some(0x56C5_5834));
        assert_eq!(game_reads_u32(&taxi, 0x18), 0x56C5_5834);

        // No preset must stay 0, which is how the game picks the model's default parts.
        let plain = VehicleCreateRequest::new(0xBF0A_70C5_2349_C98F, [1.0, 2.0, 3.0], 90.0, None);
        assert_eq!(game_reads_u32(&plain, 0x18), 0);
    }
}
