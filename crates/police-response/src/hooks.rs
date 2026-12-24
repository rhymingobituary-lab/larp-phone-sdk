//! Verified GTA VI 1.0.2.1 police dispatch hook RVAs, signatures, dispatch-type filter,
//! and Rent Mod scripted hideout exclusion.

use std::sync::atomic::{AtomicU32, Ordering};

use larp_native::hook::{HookError, PatchTransaction};
use larp_native::image::GameImage;

use crate::controller::Point;

/// `CWantedIncident::CanSpawnNow` (`RVA 0x006CD7F0`).
pub const RVA_CAN_SPAWN_NOW: u32 = 0x006C_D7F0;
pub const EXPECTED_CAN_SPAWN_NOW: [u8; 16] = [
    0x56, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x83, 0xB9, 0xA8, 0x2A, 0x00, 0x00, 0x00, 0x48, 0x89, 0xCE,
];

/// `CDispatchService::SpawnNewResourcesForIncident` (`RVA 0x006CD920`).
pub const RVA_SPAWN_NEW_RESOURCES: u32 = 0x006C_D920;
pub const EXPECTED_SPAWN_NEW_RESOURCES: [u8; 16] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x58,
];

/// `DT8_SpawnCruiserForExistingOrder` (`RVA 0x02F32CB0`).
pub const RVA_DT8_SPAWN_CRUISER: u32 = 0x02F3_2CB0;
pub const EXPECTED_DT8_SPAWN_CRUISER: [u8; 19] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x38,
    0x01, 0x00, 0x00,
];

/// `Incident_TriggerDispatch` (`RVA 0x0595D420`).
pub const RVA_INCIDENT_TRIGGER_DISPATCH: u32 = 0x0595_D420;
pub const EXPECTED_TRIGGER_DISPATCH_ENTRY: [u8; 16] = [
    0x48, 0x8B, 0x81, 0x40, 0xB2, 0x00, 0x00, 0x84, 0xD2, 0x74, 0x26, 0x48, 0x0F, 0xBA, 0xE0, 0x20,
];

/// `CIncident::m_IncidentType == 1` (`CWantedIncident`, excludes Fire/Injury).
pub const INCIDENT_TYPE_WANTED: i32 = 1;

/// Exact bitmask for all 11 police dispatch types (excludes Fire=3 and Ambulance=5).
pub const POLICE_DISPATCH_TYPE_MASK: u32 = 0x3FD6;
pub const MAX_DISPATCH_TYPE: i32 = 13;

/// Returns `true` iff `dispatch_type` is one of GTA VI's 11 police services (never Fire=3 / EMS=5).
pub const fn is_police_dispatch_type(dispatch_type: i32) -> bool {
    if dispatch_type < 0 || dispatch_type > MAX_DISPATCH_TYPE {
        return false;
    }
    ((POLICE_DISPATCH_TYPE_MASK >> (dispatch_type as u32)) & 1) != 0
}

/// An empty place among incidents. Their numbers begin at 0, which is the first after loading.
pub const NO_INCIDENT: u32 = u32::MAX;

/// Whether police are being held back from this incident.
pub fn is_held(incident_type: i32, id: u32, held: [u32; 3]) -> bool {
    incident_type == INCIDENT_TYPE_WANTED && id != NO_INCIDENT && held.contains(&id)
}

/// Where to put `wanted` among the incidents held. One that is held already keeps its place, so that a
/// detour on another thread never misses it between two writes.
pub fn places_for(current: [u32; 3], wanted: &[u32]) -> [u32; 3] {
    let mut places = current.map(|id| if wanted.contains(&id) { id } else { NO_INCIDENT });
    for &id in wanted {
        if !places.contains(&id) {
            if let Some(empty) = places.iter_mut().find(|place| **place == NO_INCIDENT) {
                *empty = id;
            }
        }
    }
    places
}

/// The incidents that police were sent for during the hold. The game mostly does that once, by a
/// switch on the incident, and police might never come if it stayed off after the hold.
#[derive(Debug)]
pub struct Owed([AtomicU32; 8]);

impl Default for Owed {
    fn default() -> Self {
        Self::new()
    }
}

impl Owed {
    pub const fn new() -> Self {
        Self([const { AtomicU32::new(NO_INCIDENT) }; 8])
    }

    pub fn note(&self, id: u32) {
        if id == NO_INCIDENT || self.0.iter().any(|place| place.load(Ordering::Acquire) == id) {
            return;
        }
        for place in &self.0 {
            if place.compare_exchange(NO_INCIDENT, id, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                return;
            }
        }
        // Full of incidents long over: the first makes way.
        self.0[0].store(id, Ordering::Release);
    }

    pub fn call_off(&self, id: u32) {
        for place in &self.0 {
            let _ = place.compare_exchange(id, NO_INCIDENT, Ordering::AcqRel, Ordering::Acquire);
        }
    }

    /// The incidents to send police to now that they are no longer held. Those that are over are owed
    /// nothing, as the game may use their number again.
    pub fn take_due(&self, held: &[u32], in_progress: &[u32]) -> Vec<u32> {
        let mut due = Vec::new();
        for place in &self.0 {
            let id = place.load(Ordering::Acquire);
            if id == NO_INCIDENT || held.contains(&id) {
                continue;
            }
            let is_taken = place.compare_exchange(id, NO_INCIDENT, Ordering::AcqRel, Ordering::Acquire).is_ok();
            if is_taken && in_progress.contains(&id) && !due.contains(&id) {
                due.push(id);
            }
        }
        due
    }
}

/// Optional Rent Mod scripted gang hideout zone excluded from police-delay handling.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HideoutExclusionZone {
    pub center: Point,
    pub radius_m: f32,
}

impl HideoutExclusionZone {
    pub fn contains(&self, point: Point) -> bool {
        point.distance_to(self.center) <= self.radius_m
    }
}

/// Verifies all four GTA VI 1.0.2.1 police dispatch hook sites before any patching occurs.
pub fn verify_all_police_sites(image: &GameImage) -> Result<(), HookError> {
    let sites: [(u32, &[u8]); 4] = [
        (RVA_CAN_SPAWN_NOW, &EXPECTED_CAN_SPAWN_NOW),
        (RVA_SPAWN_NEW_RESOURCES, &EXPECTED_SPAWN_NEW_RESOURCES),
        (RVA_DT8_SPAWN_CRUISER, &EXPECTED_DT8_SPAWN_CRUISER),
        (RVA_INCIDENT_TRIGGER_DISPATCH, &EXPECTED_TRIGGER_DISPATCH_ENTRY),
    ];
    for (rva, expected) in sites {
        image
            .check(rva, expected)
            .map_err(|_| HookError::SignatureMismatch { rva })?;
    }
    Ok(())
}

/// Applies four mocked/live police dispatch patches transactionally with full rollback on failure.
pub fn apply_four_site_transaction(
    sites: &mut [(&mut [u8], &[u8], &[u8]); 4],
) -> Result<(), HookError> {
    let mut tx = PatchTransaction::new();
    tx.apply_all(sites)
}

#[cfg(windows)]
pub mod live {
    //! Live Windows x64 4-site police dispatch detours (GPL-3.0-or-later, derived from
    //! Police Response Time's `src/native_hooks.rs` for GTA VI 1.0.2.1).

    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicUsize};

    use super::*;

    const RVA_RESOLVE_INCIDENT_HANDLE: u32 = 0x00F3_71E0;
    const EXPECTED_RESOLVE_INCIDENT_HANDLE: [u8; 12] = [
        0x81, 0xF9, 0xFF, 0xFF, 0x01, 0x00, 0x74, 0x3D, 0x48, 0x8B, 0x15, 0xC9,
    ];
    /// The incident of a number, and the lock that the game's script functions take around it.
    const RVA_FIND_INCIDENT: u32 = 0x0139_7390;
    const EXPECTED_FIND_INCIDENT: [u8; 16] = [
        0x56, 0x57, 0x48, 0x8B, 0x15, 0x1F, 0x5B, 0xC9, 0x08, 0x44, 0x8B, 0x42, 0x0C, 0x45, 0x85, 0xC0,
    ];
    const RVA_LOCK: u32 = 0x0000_4B40;
    const EXPECTED_LOCK: [u8; 16] = [
        0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x8B, 0x69, 0x1C, 0x48,
    ];
    const RVA_UNLOCK: u32 = 0x04D9_DAB0;
    const EXPECTED_UNLOCK: [u8; 16] = [
        0x48, 0x8B, 0x01, 0xFF, 0x49, 0x10, 0x75, 0x2A, 0x49, 0xB8, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF,
    ];
    const RVA_LOCK_OBJECT: usize = 0x0AAD_44E0;
    const TRIGGER_DISPATCH_BODY_LEN: usize = 53;

    const SERVICE_DISPATCH_TYPE_OFF: usize = 0x08;
    const ORDER_INCIDENT_HANDLE_OFF: usize = 0x88;
    const INCIDENT_TYPE_OFF: usize = 0x2B58;
    const INCIDENT_ID_OFF: usize = 0x2C2C;

    #[link(name = "kernel32")]
    extern "system" {
        fn VirtualAlloc(addr: *mut c_void, size: usize, alloc_type: u32, protect: u32) -> *mut c_void;
        fn VirtualProtect(addr: *mut c_void, size: usize, new_protect: u32, old_protect: *mut u32) -> i32;
        fn FlushInstructionCache(process: *mut c_void, base: *const c_void, size: usize) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
    }

    const MEM_COMMIT_RESERVE: u32 = 0x3000;
    const PAGE_EXECUTE_READWRITE: u32 = 0x40;

    type FnCanSpawnNow = unsafe extern "C" fn(*mut u8) -> u8;
    type FnSpawnNewResources = unsafe extern "C" fn(*mut u8, *mut u8, *mut u8);
    type FnDt8SpawnCruiser = unsafe extern "C" fn(*mut u8, *mut u8, i32, i32, *mut u8) -> u8;
    type FnTriggerDispatch = unsafe extern "C" fn(*mut u8, u8);
    type FnFindIncident = unsafe extern "C" fn(u32) -> *mut u8;
    type FnLock = unsafe extern "C" fn(*mut c_void);
    type FnResolveIncidentHandle = unsafe extern "C" fn(u32) -> *mut u8;

    static ACTIVE: AtomicBool = AtomicBool::new(false);
    /// Incidents police are being held back from.
    static HELD_INCIDENTS: [AtomicU32; 3] = [const { AtomicU32::new(NO_INCIDENT) }; 3];
    static OWED: Owed = Owed::new();
    /// How often each detour held something back: officers, resources, cruisers, being sent for. The
    /// last one is how often police were sent for after a hold.
    static COUNTS: [AtomicU32; 5] = [const { AtomicU32::new(0) }; 5];
    const OFFICERS: usize = 0;
    const RESOURCES: usize = 1;
    const CRUISERS: usize = 2;
    const SENT_FOR: usize = 3;
    const SENT_FOR_LATER: usize = 4;

    static ORIG_CAN_SPAWN_NOW: AtomicUsize = AtomicUsize::new(0);
    static ORIG_SPAWN_NEW_RESOURCES: AtomicUsize = AtomicUsize::new(0);
    static ORIG_DT8_SPAWN_CRUISER: AtomicUsize = AtomicUsize::new(0);
    static ORIG_TRIGGER_DISPATCH: AtomicUsize = AtomicUsize::new(0);

    static HELPER_RESOLVE_INCIDENT: AtomicUsize = AtomicUsize::new(0);
    static HELPER_FIND_INCIDENT: AtomicUsize = AtomicUsize::new(0);
    static HELPER_LOCK: AtomicUsize = AtomicUsize::new(0);
    static HELPER_UNLOCK: AtomicUsize = AtomicUsize::new(0);
    static LOCK_OBJECT: AtomicUsize = AtomicUsize::new(0);

    /// Holds police back from exactly these incidents.
    pub fn set_held_incidents(incidents: &[u32]) {
        let places = places_for(HELD_INCIDENTS.each_ref().map(|place| place.load(Ordering::Acquire)), incidents);
        for (place, id) in HELD_INCIDENTS.iter().zip(places) {
            place.store(id, Ordering::Release);
        }
    }

    pub fn counts() -> [u32; 5] {
        COUNTS.each_ref().map(|count| count.load(Ordering::Relaxed))
    }

    fn count(what: usize) {
        COUNTS[what].fetch_add(1, Ordering::Relaxed);
    }

    /// Has police sent for after all to the incidents where the game did so during a hold that is over.
    /// Tells which.
    ///
    /// # Safety
    /// Only from a validated script tick, where the game's own script functions run.
    pub unsafe fn send_owed(held: &[u32], in_progress: &[u32]) -> Vec<u32> {
        let [find, lock, unlock, trigger] =
            [&HELPER_FIND_INCIDENT, &HELPER_LOCK, &HELPER_UNLOCK, &ORIG_TRIGGER_DISPATCH].map(|at| at.load(Ordering::Acquire));
        if [find, lock, unlock, trigger].contains(&0) {
            return Vec::new();
        }
        let find: FnFindIncident = unsafe { std::mem::transmute(find) };
        let [lock, unlock]: [FnLock; 2] = unsafe { [std::mem::transmute(lock), std::mem::transmute(unlock)] };
        let trigger: FnTriggerDispatch = unsafe { std::mem::transmute(trigger) };
        let object = LOCK_OBJECT.load(Ordering::Acquire) as *mut c_void;
        let mut due = OWED.take_due(held, in_progress);
        due.retain(|&id| {
            // SAFETY: as the game's script functions do it: the lock, the incident by number, its type.
            unsafe {
                lock(object);
                let incident = find(id);
                let is_wanted = !incident.is_null()
                    && std::ptr::read_unaligned(incident.add(INCIDENT_TYPE_OFF) as *const i32) == INCIDENT_TYPE_WANTED;
                if is_wanted {
                    trigger(incident, 1);
                }
                unlock(object);
                is_wanted
            }
        });
        COUNTS[SENT_FOR_LATER].fetch_add(due.len() as u32, Ordering::Relaxed);
        due
    }

    unsafe fn should_block_incident(incident: *mut u8) -> bool {
        let held = HELD_INCIDENTS.each_ref().map(|place| place.load(Ordering::Acquire));
        if incident.is_null() || !ACTIVE.load(Ordering::Acquire) || held == [NO_INCIDENT; 3] {
            return false;
        }
        // SAFETY: the game passes a live incident here, or none.
        let (incident_type, id) = unsafe {
            (
                std::ptr::read_unaligned(incident.add(INCIDENT_TYPE_OFF) as *const i32),
                std::ptr::read_unaligned(incident.add(INCIDENT_ID_OFF) as *const u32),
            )
        };
        is_held(incident_type, id, held)
    }

    unsafe extern "C" fn detour_can_spawn_now(incident: *mut u8) -> u8 {
        if unsafe { should_block_incident(incident) } {
            count(OFFICERS);
            return 0;
        }
        let orig = ORIG_CAN_SPAWN_NOW.load(Ordering::Acquire);
        if orig != 0 {
            let f: FnCanSpawnNow = unsafe { std::mem::transmute(orig) };
            unsafe { f(incident) }
        } else {
            1
        }
    }

    unsafe extern "C" fn detour_spawn_new_resources(
        service: *mut u8,
        incident: *mut u8,
        orders: *mut u8,
    ) {
        if !service.is_null() {
            let dt = unsafe { std::ptr::read_unaligned(service.add(SERVICE_DISPATCH_TYPE_OFF) as *const i32) };
            if is_police_dispatch_type(dt) && unsafe { should_block_incident(incident) } {
                count(RESOURCES);
                return;
            }
        }
        let orig = ORIG_SPAWN_NEW_RESOURCES.load(Ordering::Acquire);
        if orig != 0 {
            let f: FnSpawnNewResources = unsafe { std::mem::transmute(orig) };
            unsafe { f(service, incident, orders) };
        }
    }

    unsafe extern "C" fn detour_dt8_spawn_cruiser(
        service: *mut u8,
        veh: *mut u8,
        seat: i32,
        slot: i32,
        order: *mut u8,
    ) -> u8 {
        if !service.is_null() && !order.is_null() {
            let dt = unsafe { std::ptr::read_unaligned(service.add(SERVICE_DISPATCH_TYPE_OFF) as *const i32) };
            let resolve_inc_addr = HELPER_RESOLVE_INCIDENT.load(Ordering::Acquire);
            if is_police_dispatch_type(dt) && resolve_inc_addr != 0 {
                let inc_handle = unsafe { std::ptr::read_unaligned(order.add(ORDER_INCIDENT_HANDLE_OFF) as *const u32) };
                let resolve_inc: FnResolveIncidentHandle = unsafe { std::mem::transmute(resolve_inc_addr) };
                let inc = unsafe { resolve_inc(inc_handle) };
                if unsafe { should_block_incident(inc) } {
                    count(CRUISERS);
                    return 0;
                }
            }
        }
        let orig = ORIG_DT8_SPAWN_CRUISER.load(Ordering::Acquire);
        if orig != 0 {
            let f: FnDt8SpawnCruiser = unsafe { std::mem::transmute(orig) };
            unsafe { f(service, veh, seat, slot, order) }
        } else {
            1
        }
    }

    unsafe extern "C" fn detour_trigger_dispatch(incident: *mut u8, trigger: u8) {
        if unsafe { should_block_incident(incident) } {
            // SAFETY: only a live incident is held.
            let id = unsafe { std::ptr::read_unaligned(incident.add(INCIDENT_ID_OFF) as *const u32) };
            if trigger != 0 {
                OWED.note(id);
                count(SENT_FOR);
                return;
            }
            // Called off again.
            OWED.call_off(id);
        }
        let orig = ORIG_TRIGGER_DISPATCH.load(Ordering::Acquire);
        if orig != 0 {
            let f: FnTriggerDispatch = unsafe { std::mem::transmute(orig) };
            unsafe { f(incident, trigger) };
        }
    }

    fn write_abs_jump(dst: &mut [u8], target: usize) {
        dst[0] = 0xFF;
        dst[1] = 0x25;
        dst[2..6].copy_from_slice(&0u32.to_le_bytes());
        dst[6..14].copy_from_slice(&(target as u64).to_le_bytes());
    }

    unsafe fn patch_site(
        target: *mut u8,
        copy_len: usize,
        is_full_leaf: bool,
        detour: usize,
        tramp_buf: *mut u8,
    ) -> Result<usize, HookError> {
        let tramp = unsafe { std::slice::from_raw_parts_mut(tramp_buf, copy_len + 16) };
        let src = unsafe { std::slice::from_raw_parts(target, copy_len) };
        tramp[..copy_len].copy_from_slice(src);
        if !is_full_leaf {
            write_abs_jump(&mut tramp[copy_len..copy_len + 14], target as usize + copy_len);
        }

        let mut old_prot: u32 = 0;
        if unsafe { VirtualProtect(target as *mut c_void, 16, PAGE_EXECUTE_READWRITE, &mut old_prot) } == 0 {
            return Err(HookError::ProtectionFailed);
        }
        let dst = unsafe { std::slice::from_raw_parts_mut(target, 16) };
        write_abs_jump(&mut dst[..14], detour);
        let mut dummy: u32 = 0;
        let _ = unsafe { VirtualProtect(target as *mut c_void, 16, old_prot, &mut dummy) };
        let _ = unsafe { FlushInstructionCache(GetCurrentProcess(), target as *const c_void, 16) };
        Ok(tramp_buf as usize)
    }

    /// Verifies the helper RVAs and installs all 4 verified police dispatch detours.
    pub fn install_all(image: &GameImage) -> Result<(), HookError> {
        verify_all_police_sites(image)?;
        let p_inc = image
            .check(RVA_RESOLVE_INCIDENT_HANDLE, &EXPECTED_RESOLVE_INCIDENT_HANDLE)
            .map_err(|_| HookError::SignatureMismatch { rva: RVA_RESOLVE_INCIDENT_HANDLE })?;
        let helpers: [(&AtomicUsize, u32, &[u8]); 3] = [
            (&HELPER_FIND_INCIDENT, RVA_FIND_INCIDENT, &EXPECTED_FIND_INCIDENT),
            (&HELPER_LOCK, RVA_LOCK, &EXPECTED_LOCK),
            (&HELPER_UNLOCK, RVA_UNLOCK, &EXPECTED_UNLOCK),
        ];
        for (helper, rva, expected) in helpers {
            let at = image.check(rva, expected).map_err(|_| HookError::SignatureMismatch { rva })?;
            helper.store(at.as_ptr() as usize, Ordering::Release);
        }
        LOCK_OBJECT.store(image.base().as_ptr() as usize + RVA_LOCK_OBJECT, Ordering::Release);
        HELPER_RESOLVE_INCIDENT.store(p_inc.as_ptr() as usize, Ordering::Release);

        let page = unsafe { VirtualAlloc(std::ptr::null_mut(), 4096, MEM_COMMIT_RESERVE, PAGE_EXECUTE_READWRITE) } as *mut u8;
        if page.is_null() {
            return Err(HookError::AllocationFailed);
        }

        let base = image.base().as_ptr() as usize;
        unsafe {
            let t0 = patch_site(
                (base + RVA_CAN_SPAWN_NOW as usize) as *mut u8,
                16,
                false,
                detour_can_spawn_now as *const () as usize,
                page,
            )?;
            ORIG_CAN_SPAWN_NOW.store(t0, Ordering::Release);

            let t1 = patch_site(
                (base + RVA_SPAWN_NEW_RESOURCES as usize) as *mut u8,
                16,
                false,
                detour_spawn_new_resources as *const () as usize,
                page.add(64),
            )?;
            ORIG_SPAWN_NEW_RESOURCES.store(t1, Ordering::Release);

            let t2 = patch_site(
                (base + RVA_DT8_SPAWN_CRUISER as usize) as *mut u8,
                19,
                false,
                detour_dt8_spawn_cruiser as *const () as usize,
                page.add(128),
            )?;
            ORIG_DT8_SPAWN_CRUISER.store(t2, Ordering::Release);

            let t3 = patch_site(
                (base + RVA_INCIDENT_TRIGGER_DISPATCH as usize) as *mut u8,
                TRIGGER_DISPATCH_BODY_LEN,
                true,
                detour_trigger_dispatch as *const () as usize,
                page.add(256),
            )?;
            ORIG_TRIGGER_DISPATCH.store(t3, Ordering::Release);
        }

        ACTIVE.store(true, Ordering::Release);
        Ok(())
    }
}
