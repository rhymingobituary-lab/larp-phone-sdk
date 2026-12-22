//! Verified GTA VI 1.0.2.1 police dispatch hook RVAs, signatures, dispatch-type filter,
//! and Rent Mod scripted hideout exclusion.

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
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

    use super::*;

    const RVA_RESOLVE_PED_HANDLE: u32 = 0x051A_D2B0;
    const EXPECTED_RESOLVE_PED_HANDLE: [u8; 12] = [
        0x89, 0xCA, 0x81, 0xE2, 0xFF, 0xFF, 0x01, 0x00, 0x81, 0xFA, 0xFF, 0xFF,
    ];
    const RVA_RESOLVE_INCIDENT_HANDLE: u32 = 0x00F3_71E0;
    const EXPECTED_RESOLVE_INCIDENT_HANDLE: [u8; 12] = [
        0x81, 0xF9, 0xFF, 0xFF, 0x01, 0x00, 0x74, 0x3D, 0x48, 0x8B, 0x15, 0xC9,
    ];
    const RVA_GET_WANTED_INCIDENT_SLOT: u32 = 0x00E4_F330;
    const EXPECTED_GET_WANTED_INCIDENT_SLOT: [u8; 12] = [
        0x56, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x44, 0x89, 0xC3, 0x89, 0xD6, 0xE8,
    ];
    const TRIGGER_DISPATCH_BODY_LEN: usize = 53;

    const SERVICE_DISPATCH_TYPE_OFF: usize = 0x08;
    const ORDER_INCIDENT_HANDLE_OFF: usize = 0x88;
    const INCIDENT_SUSPECT_HANDLE_OFF: usize = 0x2A78;
    const INCIDENT_TYPE_OFF: usize = 0x2B58;
    const INCIDENT_ID_OFF: usize = 0x2C2C;
    const PED_ENTITY_ID_OFF: usize = 0x9C;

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
    type FnResolvePedHandle = unsafe extern "C" fn(u32) -> *mut u8;
    type FnResolveIncidentHandle = unsafe extern "C" fn(u32) -> *mut u8;
    type FnGetWantedIncidentSlot = unsafe extern "C" fn(u32, u32, u8) -> *mut u8;

    static ACTIVE: AtomicBool = AtomicBool::new(false);
    /// Incidents police are being held back from; `0` is an empty place.
    static HELD_INCIDENTS: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
    static PLAYER_PED_PTR: AtomicUsize = AtomicUsize::new(0);
    static BLOCKED_TOTAL: AtomicU32 = AtomicU32::new(0);

    static ORIG_CAN_SPAWN_NOW: AtomicUsize = AtomicUsize::new(0);
    static ORIG_SPAWN_NEW_RESOURCES: AtomicUsize = AtomicUsize::new(0);
    static ORIG_DT8_SPAWN_CRUISER: AtomicUsize = AtomicUsize::new(0);
    static ORIG_TRIGGER_DISPATCH: AtomicUsize = AtomicUsize::new(0);

    static HELPER_RESOLVE_PED: AtomicUsize = AtomicUsize::new(0);
    static HELPER_RESOLVE_INCIDENT: AtomicUsize = AtomicUsize::new(0);
    static HELPER_GET_WANTED_SLOT: AtomicUsize = AtomicUsize::new(0);

    /// Holds police back from exactly these incidents.
    pub fn set_held_incidents(incidents: &[u32]) {
        for (i, place) in HELD_INCIDENTS.iter().enumerate() {
            place.store(incidents.get(i).copied().unwrap_or(0), Ordering::Release);
        }
    }

    pub fn blocked_total() -> u32 {
        BLOCKED_TOTAL.load(Ordering::Relaxed)
    }

    /// Resolves the live `CPed*` from a 16-byte entity handle's low 32-bit pool handle and
    /// updates `PLAYER_PED_PTR`. Returns active `CWantedIncident` IDs across slots 0..3.
    ///
    /// # Safety
    /// Call on the game's script thread, with the pool handle of the live player ped.
    pub unsafe fn poll_player_wanted_incidents(ped_pool_handle: u32) -> Vec<u32> {
        let mut out = Vec::new();
        let resolve_addr = HELPER_RESOLVE_PED.load(Ordering::Acquire);
        let slot_addr = HELPER_GET_WANTED_SLOT.load(Ordering::Acquire);
        if resolve_addr == 0 || slot_addr == 0 {
            return out;
        }
        let resolve_ped: FnResolvePedHandle = unsafe { std::mem::transmute(resolve_addr) };
        let ped = unsafe { resolve_ped(ped_pool_handle) };
        PLAYER_PED_PTR.store(ped as usize, Ordering::Release);
        if ped.is_null() {
            return out;
        }
        let entity_id = unsafe { std::ptr::read_unaligned(ped.add(PED_ENTITY_ID_OFF) as *const u32) };
        let get_slot: FnGetWantedIncidentSlot = unsafe { std::mem::transmute(slot_addr) };
        for slot in 0..3u32 {
            let inc = unsafe { get_slot(entity_id, slot, 0) };
            if !inc.is_null() {
                let inc_type = unsafe { std::ptr::read_unaligned(inc.add(INCIDENT_TYPE_OFF) as *const i32) };
                if inc_type == INCIDENT_TYPE_WANTED {
                    let inc_id = unsafe { std::ptr::read_unaligned(inc.add(INCIDENT_ID_OFF) as *const u32) };
                    if inc_id != 0 {
                        out.push(inc_id);
                    }
                }
            }
        }
        out
    }

    unsafe fn is_local_player_wanted_incident(incident: *mut u8) -> bool {
        if incident.is_null() {
            return false;
        }
        let inc_type = unsafe { std::ptr::read_unaligned(incident.add(INCIDENT_TYPE_OFF) as *const i32) };
        if inc_type != INCIDENT_TYPE_WANTED {
            return false;
        }
        let player_ptr = PLAYER_PED_PTR.load(Ordering::Acquire);
        if player_ptr == 0 {
            return false;
        }
        let resolve_addr = HELPER_RESOLVE_PED.load(Ordering::Acquire);
        if resolve_addr == 0 {
            return false;
        }
        let suspect = unsafe { std::ptr::read_unaligned(incident.add(INCIDENT_SUSPECT_HANDLE_OFF) as *const u32) };
        let resolve_ped: FnResolvePedHandle = unsafe { std::mem::transmute(resolve_addr) };
        let ped = unsafe { resolve_ped(suspect) };
        !ped.is_null() && ped as usize == player_ptr
    }

    unsafe fn should_block_incident(incident: *mut u8) -> bool {
        ACTIVE.load(Ordering::Acquire)
            && HELD_INCIDENTS.iter().any(|place| place.load(Ordering::Acquire) != 0)
            && unsafe { is_local_player_wanted_incident(incident) }
            && {
                // SAFETY: the call above only accepts a live incident.
                let id = unsafe { std::ptr::read_unaligned(incident.add(INCIDENT_ID_OFF) as *const u32) };
                id != 0 && HELD_INCIDENTS.iter().any(|place| place.load(Ordering::Acquire) == id)
            }
    }

    unsafe extern "C" fn detour_can_spawn_now(incident: *mut u8) -> u8 {
        if unsafe { should_block_incident(incident) } {
            BLOCKED_TOTAL.fetch_add(1, Ordering::Relaxed);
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
                BLOCKED_TOTAL.fetch_add(1, Ordering::Relaxed);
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
                    BLOCKED_TOTAL.fetch_add(1, Ordering::Relaxed);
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
        if trigger != 0 && unsafe { should_block_incident(incident) } {
            BLOCKED_TOTAL.fetch_add(1, Ordering::Relaxed);
            return;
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

    /// Verifies all 3 helper RVAs and installs all 4 verified police dispatch detours.
    pub fn install_all(image: &GameImage) -> Result<(), HookError> {
        verify_all_police_sites(image)?;
        let p_ped = image
            .check(RVA_RESOLVE_PED_HANDLE, &EXPECTED_RESOLVE_PED_HANDLE)
            .map_err(|_| HookError::SignatureMismatch { rva: RVA_RESOLVE_PED_HANDLE })?;
        let p_inc = image
            .check(RVA_RESOLVE_INCIDENT_HANDLE, &EXPECTED_RESOLVE_INCIDENT_HANDLE)
            .map_err(|_| HookError::SignatureMismatch { rva: RVA_RESOLVE_INCIDENT_HANDLE })?;
        let p_slot = image
            .check(RVA_GET_WANTED_INCIDENT_SLOT, &EXPECTED_GET_WANTED_INCIDENT_SLOT)
            .map_err(|_| HookError::SignatureMismatch { rva: RVA_GET_WANTED_INCIDENT_SLOT })?;

        HELPER_RESOLVE_PED.store(p_ped.as_ptr() as usize, Ordering::Release);
        HELPER_RESOLVE_INCIDENT.store(p_inc.as_ptr() as usize, Ordering::Release);
        HELPER_GET_WANTED_SLOT.store(p_slot.as_ptr() as usize, Ordering::Release);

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
