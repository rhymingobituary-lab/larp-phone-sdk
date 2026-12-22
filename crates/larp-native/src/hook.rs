//! Atomic inline hook patching and owned-module chaining protocol.
//!
//! All five standalone DLLs compile this crate statically with no shared runtime DLL.
//! When the first owned DLL patches `scrThread_interp` (`RVA 0x03DE2550`), it places an
//! [`OwnedDetourHeader`] directly before its detour entry stub and exposes a versioned
//! process-local [`OwnedTickHub`]. Subsequent owned DLLs recognize the header and register
//! their callbacks in the hub without re-patching the game site, guaranteeing the original
//! interpreter runs exactly once per entry. Any unrelated patch is rejected as
//! [`HookError::UnknownDetour`].

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};

use crate::tick::{GameContext, ScriptContextProof, TickFn};

/// Magic bytes stored in [`OwnedDetourHeader::magic`] to identify our owned detour stubs.
pub const DETOUR_MAGIC: [u8; 8] = *b"LARPMOD1";

/// Magic bytes stored in [`OwnedTickHub::magic`] to verify the process-local callback table.
pub const HUB_MAGIC: [u8; 8] = *b"LARPHUB1";

/// Wire version shared by all five standalone DLLs built from this crate.
pub const DETOUR_PROTOCOL_VERSION: u32 = 1;

/// Fixed offset (in bytes) from the start of an allocated detour page to `detour_entry`.
/// [`OwnedDetourHeader`] resides at `detour_entry - DETOUR_ENTRY_OFFSET`.
pub const DETOUR_ENTRY_OFFSET: usize = 64;

const SLOT_EMPTY: u8 = 0;
const SLOT_CLAIMING: u8 = 1;
const SLOT_ACTIVE: u8 = 2;
const SLOT_REMOVING: u8 = 3;

const ABS_JMP_PREFIX: [u8; 6] = [0xFF, 0x25, 0x00, 0x00, 0x00, 0x00];
const ABS_JMP_LEN: usize = 14;

/// Errors returned while classifying, installing, or chaining a hook site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HookError {
    UnknownDetour,
    PatchTooShort,
    PatchLengthMismatch,
    ChainFull,
    SignatureMismatch { rva: u32 },
    AllocationFailed,
    ProtectionFailed,
    MutexFailed,
    UnsupportedPlatform,
}

/// Classification of a hook site's current machine bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteState {
    /// Bytes match the expected stock game prologue verbatim.
    Stock,
    /// Site is owned by one of our standalone DLLs with a verified [`OwnedDetourHeader`].
    Owned(*mut OwnedTickHub),
    /// Site contains unexpected bytes or an unrecognized third-party detour.
    UnknownDetour,
}

/// Header placed immediately before an owned detour entry stub (`detour_entry - 64`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnedDetourHeader {
    pub magic: [u8; 8],
    pub protocol_version: u32,
    pub header_size: u32,
    pub site_rva: u32,
    pub reserved: u32,
    pub hub_ptr: *mut OwnedTickHub,
}

impl OwnedDetourHeader {
    /// Constructs a validated header for `site_rva` pointing at `hub_ptr`.
    pub fn new(site_rva: u32, hub_ptr: *mut OwnedTickHub) -> Self {
        Self {
            magic: DETOUR_MAGIC,
            protocol_version: DETOUR_PROTOCOL_VERSION,
            header_size: std::mem::size_of::<Self>() as u32,
            site_rva,
            reserved: 0,
            hub_ptr,
        }
    }

    /// Returns `true` iff every protocol invariant matches `expected_site_rva`.
    pub fn is_valid_for(&self, expected_site_rva: u32) -> bool {
        self.magic == DETOUR_MAGIC
            && self.protocol_version == DETOUR_PROTOCOL_VERSION
            && self.header_size == std::mem::size_of::<Self>() as u32
            && self.site_rva == expected_site_rva
            && !self.hub_ptr.is_null()
    }
}

#[repr(C)]
struct OwnedCallbackSlot {
    state: AtomicU8,
    _pad: [u8; 7],
    callback: AtomicUsize,
}

impl OwnedCallbackSlot {
    const fn empty() -> Self {
        Self {
            state: AtomicU8::new(SLOT_EMPTY),
            _pad: [0; 7],
            callback: AtomicUsize::new(0),
        }
    }
}

/// Process-local callback table shared across statically linked owned DLLs via
/// [`OwnedDetourHeader::hub_ptr`].
#[repr(C)]
pub struct OwnedTickHub {
    pub magic: [u8; 8],
    pub version: u32,
    pub site_rva: u32,
    pub failed_open: AtomicBool,
    pub consecutive_faults: AtomicU32,
    pub max_consecutive_faults: u32,
    pub last_tick_ms: AtomicU64,
    pub active_count: AtomicUsize,
    pub original_trampoline: AtomicUsize,
    pub image_base: AtomicUsize,
    pub image_size: AtomicUsize,
    /// Shared cross-DLL modal focus (`0` = none, `1..=5` = `ModNamespace` ordinal + 1).
    pub shared_focus_owner: AtomicU8,
    /// Shared cross-DLL Rent Mod scripted hideout police-exclusion active flag.
    pub rent_hideout_active: AtomicBool,
    pub _pad_shared: [u8; 2],
    /// Shared cross-DLL Rent Mod hideout sphere `(x, y, z, radius)` stored as `f32::to_bits()`.
    pub rent_hideout_x_bits: AtomicU32,
    pub rent_hideout_y_bits: AtomicU32,
    pub rent_hideout_z_bits: AtomicU32,
    pub rent_hideout_r_bits: AtomicU32,
    /// Ticks passed on to the mods: one per frame, or one per script visit if the game's frame
    /// counter could not be verified.
    pub total_ticks: AtomicU64,
    /// Shared process-local Leonida smartphone overlay host pointer (`SharedPhoneHost*`).
    pub phone_host_ptr: AtomicUsize,
    /// Shared process-local native 3D GTA VI smartphone grid bridge (`SharedNativePhone*`).
    pub native_phone_ptr: AtomicUsize,
    slots: [OwnedCallbackSlot; Self::MAX_SLOTS],
    // Only the DLL that created the hub uses the fields below. They stay last so that DLLs built
    // before they existed still find everything above at the same offsets.
    frame_gate: FrameGate,
    /// Address of the game's frame-count function, or `0` when it could not be verified.
    frame_count_fn: AtomicUsize,
}

/// Lets mod callbacks run once per game frame.
///
/// `scrThread_interp` is visited once per running script, so an ungated callback repeats all its
/// work many times per frame.
#[repr(C)]
#[derive(Debug)]
pub struct FrameGate {
    /// Last frame served, or [`Self::NONE`].
    last_frame: AtomicU64,
}

impl Default for FrameGate {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameGate {
    const NONE: u64 = u64::MAX;

    pub const fn new() -> Self {
        Self { last_frame: AtomicU64::new(Self::NONE) }
    }

    /// Whether `frame` was already served.
    pub fn is_served(&self, frame: u32) -> bool {
        self.last_frame.load(Ordering::Acquire) == u64::from(frame)
    }

    /// Whether this visit should run the callbacks for `frame`. Admits at most one visit per frame.
    ///
    /// Placing blips needs a visit with a script handler, so a visit without one is passed over
    /// unless the previous frame went by without finding any.
    pub fn admits(&self, frame: u32, has_script_handler: impl FnOnce() -> bool) -> bool {
        if self.is_served(frame) {
            return false;
        }
        let last = self.last_frame.load(Ordering::Acquire);
        let overdue = last == Self::NONE || frame.wrapping_sub(last as u32) >= 2;
        if !overdue && !has_script_handler() {
            return false;
        }
        self.last_frame.store(u64::from(frame), Ordering::Release);
        true
    }
}

thread_local! {
    static IN_TICK_DISPATCH: Cell<bool> = const { Cell::new(false) };
}

struct ReentrancyGuard;

impl Drop for ReentrancyGuard {
    fn drop(&mut self) {
        IN_TICK_DISPATCH.with(|flag| flag.set(false));
    }
}

impl OwnedTickHub {
    /// Maximum number of simultaneously chained owned DLLs per hook site.
    pub const MAX_SLOTS: usize = 16;

    /// Creates a new process-local tick hub for `site_rva`.
    pub fn new(site_rva: u32) -> Self {
        Self {
            magic: HUB_MAGIC,
            version: DETOUR_PROTOCOL_VERSION,
            site_rva,
            failed_open: AtomicBool::new(false),
            consecutive_faults: AtomicU32::new(0),
            max_consecutive_faults: 3,
            last_tick_ms: AtomicU64::new(0),
            active_count: AtomicUsize::new(0),
            original_trampoline: AtomicUsize::new(0),
            image_base: AtomicUsize::new(0),
            image_size: AtomicUsize::new(0),
            shared_focus_owner: AtomicU8::new(0),
            rent_hideout_active: AtomicBool::new(false),
            _pad_shared: [0; 2],
            rent_hideout_x_bits: AtomicU32::new(0),
            rent_hideout_y_bits: AtomicU32::new(0),
            rent_hideout_z_bits: AtomicU32::new(0),
            rent_hideout_r_bits: AtomicU32::new(0),
            total_ticks: AtomicU64::new(0),
            phone_host_ptr: AtomicUsize::new(0),
            native_phone_ptr: AtomicUsize::new(0),
            slots: [const { OwnedCallbackSlot::empty() }; Self::MAX_SLOTS],
            frame_gate: FrameGate::new(),
            frame_count_fn: AtomicUsize::new(0),
        }
    }

    /// Verifies that this hub header matches the current protocol version and site RVA.
    pub fn is_valid_for(&self, expected_site_rva: u32) -> bool {
        self.magic == HUB_MAGIC
            && self.version == DETOUR_PROTOCOL_VERSION
            && self.site_rva == expected_site_rva
    }

    /// Attempts to claim cross-DLL exclusive modal UI focus (`1..=5` = `ModNamespace` ordinal + 1).
    pub fn acquire_shared_focus(&self, namespace_tag: u8) -> bool {
        if namespace_tag == 0 {
            return false;
        }
        let cur = self.shared_focus_owner.load(Ordering::Acquire);
        if cur == namespace_tag {
            return true;
        }
        self.shared_focus_owner
            .compare_exchange(0, namespace_tag, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    /// Releases cross-DLL modal UI focus if currently owned by `namespace_tag`.
    pub fn release_shared_focus(&self, namespace_tag: u8) {
        let _ = self.shared_focus_owner.compare_exchange(
            namespace_tag,
            0,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }

    /// Returns the current cross-DLL modal UI focus tag (`0` if unfocused).
    pub fn shared_focus_tag(&self) -> u8 {
        self.shared_focus_owner.load(Ordering::Acquire)
    }

    /// Publishes or clears the Rent Mod scripted hideout police-exclusion sphere for
    /// cross-DLL inspection by `larp_police_response.dll` (zero shared runtime DLL).
    pub fn set_rent_hideout_exclusion(&self, zone: Option<([f32; 3], f32)>) {
        match zone {
            Some(([x, y, z], r)) => {
                self.rent_hideout_x_bits.store(x.to_bits(), Ordering::Release);
                self.rent_hideout_y_bits.store(y.to_bits(), Ordering::Release);
                self.rent_hideout_z_bits.store(z.to_bits(), Ordering::Release);
                self.rent_hideout_r_bits.store(r.to_bits(), Ordering::Release);
                self.rent_hideout_active.store(true, Ordering::Release);
            }
            None => {
                self.rent_hideout_active.store(false, Ordering::Release);
            }
        }
    }

    /// Reads the currently active Rent Mod scripted hideout police-exclusion sphere, if any.
    pub fn rent_hideout_exclusion(&self) -> Option<([f32; 3], f32)> {
        if !self.rent_hideout_active.load(Ordering::Acquire) {
            return None;
        }
        let x = f32::from_bits(self.rent_hideout_x_bits.load(Ordering::Acquire));
        let y = f32::from_bits(self.rent_hideout_y_bits.load(Ordering::Acquire));
        let z = f32::from_bits(self.rent_hideout_z_bits.load(Ordering::Acquire));
        let r = f32::from_bits(self.rent_hideout_r_bits.load(Ordering::Acquire));
        Some(([x, y, z], r))
    }

    /// Forces the hub into permanent fail-open mode (all future visits bypass mod callbacks).
    pub fn trip_fail_open(&self) {
        self.failed_open.store(true, Ordering::Release);
    }

    /// Dispatches one validated `scrThread_interp` visit to all active registered callbacks
    /// before invoking `original` exactly once.
    ///
    /// Invalid script contexts, recursive re-entries, or fail-open state skip all mod
    /// callbacks and pass straight through to `original`.
    pub fn dispatch_visit<FOrig>(&self, proof: ScriptContextProof, now_ms: u64, original: FOrig)
    where
        FOrig: FnOnce(usize),
    {
        self.dispatch_visit_in_frame(proof, now_ms, None, original);
    }

    /// [`Self::dispatch_visit`], running the callbacks at most once per game `frame`. Without a
    /// frame number every visit runs them.
    pub fn dispatch_visit_in_frame<FOrig>(
        &self,
        proof: ScriptContextProof,
        now_ms: u64,
        frame: Option<u32>,
        original: FOrig,
    ) where
        FOrig: FnOnce(usize),
    {
        let already_in_dispatch = IN_TICK_DISPATCH.with(|flag| flag.get());
        let has_script_handler =
            || GameContext::with_hub(proof.script_thread_addr, self, 0).has_script_handler();
        if !already_in_dispatch
            && !self.failed_open.load(Ordering::Acquire)
            && proof.is_valid()
            && frame.is_none_or(|f| self.frame_gate.admits(f, has_script_handler))
        {
            IN_TICK_DISPATCH.with(|flag| flag.set(true));
            let _guard = ReentrancyGuard;
            self.last_tick_ms.store(now_ms, Ordering::Release);
            let tick_num = self.total_ticks.fetch_add(1, Ordering::AcqRel) + 1;

            let ctx = GameContext::with_hub(proof.script_thread_addr, self as *const OwnedTickHub, tick_num);
            for slot in &self.slots {
                if slot.state.load(Ordering::Acquire) != SLOT_ACTIVE {
                    continue;
                }
                let raw_fn = slot.callback.load(Ordering::Acquire);
                if raw_fn == 0 {
                    continue;
                }
                // SAFETY: `raw_fn` was stored from a valid `TickFn` before transitioning the
                // slot to `SLOT_ACTIVE`.
                let cb: TickFn = unsafe { std::mem::transmute(raw_fn) };
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cb(ctx)));
                match result {
                    Ok(()) => {
                        self.consecutive_faults.store(0, Ordering::Release);
                    }
                    Err(_) => {
                        let faults = self.consecutive_faults.fetch_add(1, Ordering::AcqRel) + 1;
                        if faults >= self.max_consecutive_faults {
                            self.failed_open.store(true, Ordering::Release);
                            break;
                        }
                    }
                }
            }
        }

        original(proof.script_thread_addr);
    }

    pub(crate) fn register(&self, cb: TickFn) -> Result<usize, HookError> {
        let raw = cb as usize;
        for (idx, slot) in self.slots.iter().enumerate() {
            if slot
                .state
                .compare_exchange(
                    SLOT_EMPTY,
                    SLOT_CLAIMING,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_ok()
            {
                slot.callback.store(raw, Ordering::Release);
                slot.state.store(SLOT_ACTIVE, Ordering::Release);
                self.active_count.fetch_add(1, Ordering::AcqRel);
                return Ok(idx);
            }
        }
        Err(HookError::ChainFull)
    }

    pub(crate) fn unregister(&self, slot_idx: usize) {
        if let Some(slot) = self.slots.get(slot_idx) {
            if slot
                .state
                .compare_exchange(
                    SLOT_ACTIVE,
                    SLOT_REMOVING,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_ok()
            {
                slot.callback.store(0, Ordering::Release);
                slot.state.store(SLOT_EMPTY, Ordering::Release);
                self.active_count.fetch_sub(1, Ordering::AcqRel);
            }
        }
    }
}

/// Encodes a 14-byte x86_64 absolute indirect jump (`FF 25 00 00 00 00 <u64 target>`)
/// padded with `0x90` NOPs to `patch_len` bytes.
pub fn encode_abs_jmp_patch(target_addr: u64, patch_len: usize) -> Result<Vec<u8>, HookError> {
    if patch_len < ABS_JMP_LEN {
        return Err(HookError::PatchTooShort);
    }
    let mut out = Vec::with_capacity(patch_len);
    out.extend_from_slice(&ABS_JMP_PREFIX);
    out.extend_from_slice(&target_addr.to_le_bytes());
    out.resize(patch_len, 0x90);
    Ok(out)
}

/// Classifies the current bytes at a hook site as stock, a verified owned detour, or an
/// unknown third-party patch.
pub fn classify_site<FRead>(
    current_bytes: &[u8],
    expected_stock: &[u8],
    site_rva: u32,
    read_header_at_entry: FRead,
) -> SiteState
where
    FRead: FnOnce(u64) -> Option<OwnedDetourHeader>,
{
    if current_bytes == expected_stock {
        return SiteState::Stock;
    }

    if current_bytes.len() == expected_stock.len()
        && current_bytes.len() >= ABS_JMP_LEN
        && current_bytes[..6] == ABS_JMP_PREFIX
        && current_bytes[ABS_JMP_LEN..].iter().all(|&b| b == 0x90)
    {
        let mut target_bytes = [0u8; 8];
        target_bytes.copy_from_slice(&current_bytes[6..14]);
        let detour_entry = u64::from_le_bytes(target_bytes);
        if detour_entry != 0 {
            if let Some(header) = read_header_at_entry(detour_entry) {
                if header.is_valid_for(site_rva) {
                    return SiteState::Owned(header.hub_ptr);
                }
            }
        }
    }

    SiteState::UnknownDetour
}

/// Applies a batch of byte patches transactionally, rolling back every already-written site
/// to its original bytes if any subsequent site fails verification.
pub struct PatchTransaction {
    applied: Vec<(usize, Vec<u8>)>,
}

impl PatchTransaction {
    pub fn new() -> Self {
        Self {
            applied: Vec::new(),
        }
    }

    /// Verifies each `(site, expected, replacement)` tuple and writes `replacement` in order.
    /// If any site fails expected-byte or length verification, all prior writes in the batch
    /// are restored in reverse order and an error is returned.
    pub fn apply_all(&mut self, sites: &mut [(&mut [u8], &[u8], &[u8])]) -> Result<(), HookError> {
        self.applied.clear();
        for idx in 0..sites.len() {
            let (site_len, expected_len, patch_len) = {
                let (ref site, expected, patch) = sites[idx];
                (site.len(), expected.len(), patch.len())
            };
            if site_len != expected_len || site_len != patch_len {
                self.rollback(sites);
                return Err(HookError::PatchLengthMismatch);
            }
            let matches = {
                let (ref site, expected, _) = sites[idx];
                *site == expected
            };
            if !matches {
                self.rollback(sites);
                return Err(HookError::UnknownDetour);
            }
            let backup = sites[idx].0.to_vec();
            let patch_copy = sites[idx].2.to_vec();
            sites[idx].0.copy_from_slice(&patch_copy);
            self.applied.push((idx, backup));
        }
        Ok(())
    }

    fn rollback(&mut self, sites: &mut [(&mut [u8], &[u8], &[u8])]) {
        while let Some((idx, original)) = self.applied.pop() {
            sites[idx].0.copy_from_slice(&original);
        }
    }
}

impl Default for PatchTransaction {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
#[allow(unsafe_op_in_unsafe_fn)]
pub(crate) mod win32 {
    use super::*;
    use crate::image::GameImage;
    use crate::profile;
    use std::ffi::c_void;

    const MEM_COMMIT: u32 = 0x1000;
    const MEM_RESERVE: u32 = 0x2000;
    const PAGE_READWRITE: u32 = 0x04;
    const PAGE_EXECUTE_READ: u32 = 0x20;
    const PAGE_EXECUTE_READWRITE: u32 = 0x40;
    /// `mov eax, [frame_count]; ret`, the function behind `MISC::GET_FRAME_COUNT`. The count stands
    /// still in the Esc menu, so mods pause there too.
    const RVA_FRAME_COUNT: u32 = 0x03EB_1EF0;
    const FRAME_COUNT_CODE: [u8; 7] = [0x8B, 0x05, 0x4E, 0xD0, 0xD0, 0x06, 0xC3];
    const WAIT_OBJECT_0: u32 = 0x0000_0000;
    const WAIT_ABANDONED: u32 = 0x0000_0080;

    #[repr(C)]
    struct MemoryBasicInformation {
        base_address: *mut c_void,
        allocation_base: *mut c_void,
        allocation_protect: u32,
        partition_id: u16,
        _pad: u16,
        region_size: usize,
        state: u32,
        protect: u32,
        type_: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn VirtualAlloc(
            address: *mut c_void,
            size: usize,
            alloc_type: u32,
            protect: u32,
        ) -> *mut c_void;
        fn VirtualProtect(
            address: *mut c_void,
            size: usize,
            new_protect: u32,
            old_protect: *mut u32,
        ) -> i32;
        fn VirtualQuery(
            address: *const c_void,
            buffer: *mut MemoryBasicInformation,
            length: usize,
        ) -> usize;
        fn FlushInstructionCache(
            process: *mut c_void,
            base_address: *const c_void,
            size: usize,
        ) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
        fn GetTickCount64() -> u64;
        fn CreateMutexW(
            attrs: *mut c_void,
            initial_owner: i32,
            name: *const u16,
        ) -> *mut c_void;
        fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
        fn ReleaseMutex(handle: *mut c_void) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    pub(crate) struct NamedMutexGuard(*mut c_void);

    impl Drop for NamedMutexGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = ReleaseMutex(self.0);
                let _ = CloseHandle(self.0);
            }
        }
    }

    pub(crate) fn acquire_install_mutex() -> Result<NamedMutexGuard, HookError> {
        let name: Vec<u16> = "Local\\LarpSandboxHookInstall_v1\0".encode_utf16().collect();
        let handle = unsafe { CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr()) };
        if handle.is_null() {
            return Err(HookError::MutexFailed);
        }
        let wait = unsafe { WaitForSingleObject(handle, 10_000) };
        if wait != WAIT_OBJECT_0 && wait != WAIT_ABANDONED {
            unsafe {
                let _ = CloseHandle(handle);
            }
            return Err(HookError::MutexFailed);
        }
        Ok(NamedMutexGuard(handle))
    }

    pub(crate) fn is_readable(addr: usize, len: usize) -> bool {
        if addr == 0 || len == 0 {
            return false;
        }
        let mut info = MemoryBasicInformation {
            base_address: std::ptr::null_mut(),
            allocation_base: std::ptr::null_mut(),
            allocation_protect: 0,
            partition_id: 0,
            _pad: 0,
            region_size: 0,
            state: 0,
            protect: 0,
            type_: 0,
        };
        let n = unsafe {
            VirtualQuery(
                addr as *const c_void,
                &mut info,
                std::mem::size_of::<MemoryBasicInformation>(),
            )
        };
        if n != std::mem::size_of::<MemoryBasicInformation>() {
            return false;
        }
        if info.state != MEM_COMMIT || (info.protect & 0x101) != 0 {
            return false;
        }
        let region_end = (info.base_address as usize).saturating_add(info.region_size);
        addr.saturating_add(len) <= region_end
    }

    /// Splits `start..start + len` into its readable `(address, length)` regions, with one
    /// `VirtualQuery` per region.
    pub(crate) fn readable_regions(start: usize, len: usize) -> Vec<(usize, usize)> {
        let end = start.saturating_add(len);
        let mut regions = Vec::new();
        let mut at = start;
        while at < end {
            // SAFETY: an all-zero `MemoryBasicInformation` is valid plain data.
            let mut info: MemoryBasicInformation = unsafe { std::mem::zeroed() };
            let size = std::mem::size_of::<MemoryBasicInformation>();
            if unsafe { VirtualQuery(at as *const c_void, &mut info, size) } != size {
                break;
            }
            let region_end = (info.base_address as usize).saturating_add(info.region_size).min(end);
            if region_end <= at {
                break;
            }
            if info.state == MEM_COMMIT && (info.protect & 0x101) == 0 {
                regions.push((at, region_end - at));
            }
            at = region_end;
        }
        regions
    }

    /// Allocates a 4 KB read-write page within +/- 1.8 GiB of `target` so a 5-byte `E9 rel32`
    /// jump can reach it directly.
    fn alloc_near_page(target: usize) -> *mut c_void {
        const STEP: usize = 0x10000; // 64 KiB allocation granularity
        const MAX_DIST: usize = 0x7000_0000; // 1.75 GiB
        let aligned = target & !(STEP - 1);
        let mut delta = STEP;
        while delta <= MAX_DIST {
            for candidate in [aligned.wrapping_add(delta), aligned.wrapping_sub(delta)] {
                if candidate < 0x10000 {
                    continue;
                }
                let disp = (candidate as isize).wrapping_sub((target + 5) as isize);
                if disp < (i32::MIN as isize) || disp > (i32::MAX as isize) {
                    continue;
                }
                let page = unsafe {
                    VirtualAlloc(
                        candidate as *mut c_void,
                        4096,
                        MEM_COMMIT | MEM_RESERVE,
                        PAGE_READWRITE,
                    )
                };
                if !page.is_null() {
                    let actual_disp = (page as isize).wrapping_sub((target + 5) as isize);
                    if actual_disp >= (i32::MIN as isize) && actual_disp <= (i32::MAX as isize) {
                        return page;
                    }
                }
            }
            delta += STEP;
        }
        std::ptr::null_mut()
    }

    /// Installs a byte-verified 5-byte near detour (`E9 rel32` + NOPs) at `target`.
    ///
    /// `expected_prologue` is checked verbatim before patching; `move_len` whole non-PC-relative
    /// instructions (`5 <= move_len <= expected_prologue.len()`) are copied into the trampoline.
    /// Stores the executable trampoline pointer in `out_trampoline` before making the patch live.
    pub(crate) unsafe fn install_near_hook(
        target: usize,
        detour: usize,
        expected_prologue: &[u8],
        move_len: usize,
        out_trampoline: &AtomicUsize,
    ) -> Result<(), HookError> {
        if move_len < 5 || move_len > expected_prologue.len() || move_len > 32 {
            return Err(HookError::PatchTooShort);
        }
        if !is_readable(target, expected_prologue.len()) {
            return Err(HookError::SignatureMismatch { rva: 0 });
        }
        let current = std::slice::from_raw_parts(target as *const u8, expected_prologue.len());
        if current != expected_prologue {
            return Err(HookError::SignatureMismatch { rva: 0 });
        }

        let page = alloc_near_page(target);
        if page.is_null() {
            return Err(HookError::AllocationFailed);
        }

        let relay = page as usize;
        let trampoline = relay + 32;

        // Emit 14-byte indirect absolute jump at `relay`: FF 25 00 00 00 00 <detour>.
        let relay_jmp = encode_abs_jmp_patch(detour as u64, ABS_JMP_LEN)?;
        std::ptr::copy_nonoverlapping(relay_jmp.as_ptr(), relay as *mut u8, relay_jmp.len());

        // Emit trampoline: moved original bytes + absolute jump back to `target + move_len`.
        std::ptr::copy_nonoverlapping(
            expected_prologue.as_ptr(),
            trampoline as *mut u8,
            move_len,
        );
        let back_jmp = encode_abs_jmp_patch((target + move_len) as u64, ABS_JMP_LEN)?;
        std::ptr::copy_nonoverlapping(
            back_jmp.as_ptr(),
            (trampoline + move_len) as *mut u8,
            back_jmp.len(),
        );

        let mut old_page_prot = 0u32;
        if VirtualProtect(page, 4096, PAGE_EXECUTE_READ, &mut old_page_prot) == 0 {
            return Err(HookError::ProtectionFailed);
        }
        let _ = FlushInstructionCache(GetCurrentProcess(), page, 4096);

        out_trampoline.store(trampoline, Ordering::Release);

        let rel = ((relay as isize) - ((target + 5) as isize)) as i32;
        let mut patch = vec![0x90u8; move_len];
        patch[0] = 0xE9;
        patch[1..5].copy_from_slice(&rel.to_le_bytes());

        let mut old_prot = 0u32;
        if VirtualProtect(
            target as *mut c_void,
            move_len,
            PAGE_EXECUTE_READWRITE,
            &mut old_prot,
        ) == 0
        {
            return Err(HookError::ProtectionFailed);
        }
        std::ptr::copy_nonoverlapping(patch.as_ptr(), target as *mut u8, move_len);
        let mut ignored = 0u32;
        let _ = VirtualProtect(target as *mut c_void, move_len, old_prot, &mut ignored);
        let _ = FlushInstructionCache(GetCurrentProcess(), target as *const c_void, move_len);
        Ok(())
    }

    /// Installs a byte-verified 14-byte absolute indirect jump detour at `target`.
    pub(crate) unsafe fn install_abs_hook(
        target: usize,
        detour: usize,
        expected_prologue: &[u8],
        out_trampoline: &AtomicUsize,
    ) -> Result<(), HookError> {
        let move_len = expected_prologue.len();
        if !(ABS_JMP_LEN..=32).contains(&move_len) {
            return Err(HookError::PatchTooShort);
        }
        if !is_readable(target, move_len) {
            return Err(HookError::SignatureMismatch { rva: 0 });
        }
        let current = std::slice::from_raw_parts(target as *const u8, move_len);
        if current != expected_prologue {
            return Err(HookError::SignatureMismatch { rva: 0 });
        }

        let page = VirtualAlloc(
            std::ptr::null_mut(),
            4096,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        );
        if page.is_null() {
            return Err(HookError::AllocationFailed);
        }

        let trampoline = page as usize;
        std::ptr::copy_nonoverlapping(
            expected_prologue.as_ptr(),
            trampoline as *mut u8,
            move_len,
        );
        let back_jmp = encode_abs_jmp_patch((target + move_len) as u64, ABS_JMP_LEN)?;
        std::ptr::copy_nonoverlapping(
            back_jmp.as_ptr(),
            (trampoline + move_len) as *mut u8,
            back_jmp.len(),
        );

        let mut old_page_prot = 0u32;
        if VirtualProtect(page, 4096, PAGE_EXECUTE_READ, &mut old_page_prot) == 0 {
            return Err(HookError::ProtectionFailed);
        }
        let _ = FlushInstructionCache(GetCurrentProcess(), page, 4096);

        out_trampoline.store(trampoline, Ordering::Release);

        let patch = encode_abs_jmp_patch(detour as u64, move_len)?;
        let mut old_prot = 0u32;
        if VirtualProtect(
            target as *mut c_void,
            move_len,
            PAGE_EXECUTE_READWRITE,
            &mut old_prot,
        ) == 0
        {
            return Err(HookError::ProtectionFailed);
        }
        std::ptr::copy_nonoverlapping(patch.as_ptr(), target as *mut u8, move_len);
        let mut ignored = 0u32;
        let _ = VirtualProtect(target as *mut c_void, move_len, old_prot, &mut ignored);
        let _ = FlushInstructionCache(GetCurrentProcess(), target as *const c_void, move_len);
        Ok(())
    }

    unsafe extern "C" fn windows_script_tick_detour(
        script_thread: *mut c_void,
        hub: *const OwnedTickHub,
    ) {
        let hub_ref = unsafe { &*hub };
        let thread_addr = script_thread as usize;

        let tramp = hub_ref.original_trampoline.load(Ordering::Acquire);
        let run_original = |t: usize| {
            if tramp != 0 {
                // SAFETY: `tramp` points to the executable relocated prologue + jump back.
                let orig: unsafe extern "C" fn(*mut c_void) = unsafe { std::mem::transmute(tramp) };
                unsafe { orig(t as *mut c_void) };
            }
        };

        let frame_count_fn = hub_ref.frame_count_fn.load(Ordering::Acquire);
        let frame = (frame_count_fn != 0).then(|| {
            // SAFETY: the address was stored only after its code matched `FRAME_COUNT_CODE`.
            let get: unsafe extern "C" fn() -> u32 = unsafe { std::mem::transmute(frame_count_fn) };
            unsafe { get() }
        });
        // Most visits end here, before the comparatively slow memory check below.
        if frame.is_some_and(|f| hub_ref.frame_gate.is_served(f)) {
            run_original(thread_addr);
            return;
        }

        // Validate live 1.0.2.1 scrThread invariants before constructing GameContext:
        // m_vmState (+0x10) == 1 and m_pCurrentFrame (+0x48) >= m_pFrameStackBase (+0x40).
        let (vm_state, frame_stack_valid) = if is_readable(thread_addr, 0x50) {
            let state = unsafe { *((thread_addr + 0x10) as *const u8) as u32 };
            let stack_base = unsafe { *((thread_addr + 0x40) as *const usize) };
            let cur_frame = unsafe { *((thread_addr + 0x48) as *const usize) };
            (state, stack_base != 0 && cur_frame >= stack_base)
        } else {
            (0, false)
        };

        let proof = ScriptContextProof {
            script_thread_addr: thread_addr,
            vm_state,
            frame_stack_valid,
            tls_valid: true,
        };

        let now_ms = unsafe { GetTickCount64() };
        hub_ref.dispatch_visit_in_frame(proof, now_ms, frame, run_original);
    }

    /// Reads and validates an [`OwnedDetourHeader`] and its [`OwnedTickHub`] at `entry - 64`.
    pub(crate) fn read_verified_detour_header(
        entry: u64,
        site_rva: u32,
    ) -> Option<OwnedDetourHeader> {
        let hdr_addr = (entry as usize).checked_sub(DETOUR_ENTRY_OFFSET)?;
        if !is_readable(hdr_addr, std::mem::size_of::<OwnedDetourHeader>()) {
            return None;
        }
        let hdr = unsafe { std::ptr::read(hdr_addr as *const OwnedDetourHeader) };
        if hdr.hub_ptr.is_null()
            || !is_readable(hdr.hub_ptr as usize, std::mem::size_of::<OwnedTickHub>())
        {
            return None;
        }
        let hub = unsafe { &*hdr.hub_ptr };
        if !hub.is_valid_for(site_rva) {
            return None;
        }
        Some(hdr)
    }

    pub(crate) fn install_or_chain_script_tick(
        image: &GameImage,
        callback: TickFn,
    ) -> Result<(*const OwnedTickHub, usize), HookError> {
        let _lock = acquire_install_mutex()?;
        let site_rva = profile::RVA_SCRIPT_TICK;
        let stock = &profile::EXPECTED_SCRIPT_TICK_PROLOGUE;
        let site_addr = (image.base().as_ptr() as usize)
            .checked_add(site_rva as usize)
            .ok_or(HookError::SignatureMismatch { rva: site_rva })?;
        if (site_rva as usize) + stock.len() > image.size_of_image() {
            return Err(HookError::SignatureMismatch { rva: site_rva });
        }

        let current = unsafe { std::slice::from_raw_parts(site_addr as *const u8, stock.len()) };
        let state = classify_site(current, stock, site_rva, |entry| {
            read_verified_detour_header(entry, site_rva)
        });

        match state {
            SiteState::Owned(hub_ptr) => {
                let hub = unsafe { &*hub_ptr };
                let slot = hub.register(callback)?;
                Ok((hub_ptr as *const OwnedTickHub, slot))
            }
            SiteState::UnknownDetour => Err(HookError::UnknownDetour),
            SiteState::Stock => {
                let page = unsafe {
                    VirtualAlloc(
                        std::ptr::null_mut(),
                        4096,
                        MEM_COMMIT | MEM_RESERVE,
                        PAGE_READWRITE,
                    )
                };
                if page.is_null() {
                    return Err(HookError::AllocationFailed);
                }

                // Allocate hub on process heap (intentionally leaked for process lifetime so
                // chained DLLs never observe a dangling hub pointer).
                let hub_box = Box::new(OwnedTickHub::new(site_rva));
                let hub_ptr = Box::into_raw(hub_box);
                let detour_entry = (page as usize) + DETOUR_ENTRY_OFFSET;
                let trampoline = (page as usize) + 128;

                unsafe {
                    (*hub_ptr)
                        .original_trampoline
                        .store(trampoline, Ordering::Release);
                    (*hub_ptr)
                        .image_base
                        .store(image.base().as_ptr() as usize, Ordering::Release);
                    (*hub_ptr)
                        .image_size
                        .store(image.size_of_image(), Ordering::Release);

                    if let Ok(frame_count) = image.check(RVA_FRAME_COUNT, &FRAME_COUNT_CODE) {
                        (*hub_ptr)
                            .frame_count_fn
                            .store(frame_count.as_ptr() as usize, Ordering::Release);
                    }

                    // 1. Write OwnedDetourHeader at page + 0 (detour_entry - 64).
                    std::ptr::write(
                        page.cast::<OwnedDetourHeader>(),
                        OwnedDetourHeader::new(site_rva, hub_ptr),
                    );

                    // 2. Emit detour entry stub at page + 64:
                    //    mov rdx, hub_ptr  (48 BA <u64>)
                    //    mov rax, detour   (48 B8 <u64>)
                    //    jmp rax           (FF E0)
                    let mut stub = [0u8; 22];
                    stub[0..2].copy_from_slice(&[0x48, 0xBA]);
                    stub[2..10].copy_from_slice(&(hub_ptr as u64).to_le_bytes());
                    stub[10..12].copy_from_slice(&[0x48, 0xB8]);
                    stub[12..20].copy_from_slice(
                        &(windows_script_tick_detour as *const () as u64).to_le_bytes(),
                    );
                    stub[20..22].copy_from_slice(&[0xFF, 0xE0]);
                    std::ptr::copy_nonoverlapping(stub.as_ptr(), detour_entry as *mut u8, stub.len());

                    // 3. Emit relocated 19-byte stock prologue + jump to site + 19 at page + 128.
                    std::ptr::copy_nonoverlapping(stock.as_ptr(), trampoline as *mut u8, stock.len());
                    let return_addr = (site_addr + stock.len()) as u64;
                    let back_jmp = encode_abs_jmp_patch(return_addr, ABS_JMP_LEN)?;
                    std::ptr::copy_nonoverlapping(
                        back_jmp.as_ptr(),
                        (trampoline + stock.len()) as *mut u8,
                        back_jmp.len(),
                    );

                    let mut old_page_prot = 0u32;
                    if VirtualProtect(page, 4096, PAGE_EXECUTE_READ, &mut old_page_prot) == 0 {
                        return Err(HookError::ProtectionFailed);
                    }
                    let _ = FlushInstructionCache(GetCurrentProcess(), page, 4096);
                }

                // Register our callback BEFORE exposing the detour at `site_addr`.
                let slot = unsafe { (&*hub_ptr).register(callback)? };

                // 4. Patch `site_addr` atomically.
                let site_patch = encode_abs_jmp_patch(detour_entry as u64, stock.len())?;
                unsafe {
                    let mut old_prot = 0u32;
                    if VirtualProtect(
                        site_addr as *mut c_void,
                        stock.len(),
                        PAGE_EXECUTE_READWRITE,
                        &mut old_prot,
                    ) == 0
                    {
                        (&*hub_ptr).unregister(slot);
                        return Err(HookError::ProtectionFailed);
                    }
                    std::ptr::copy_nonoverlapping(
                        site_patch.as_ptr(),
                        site_addr as *mut u8,
                        site_patch.len(),
                    );
                    let mut ignored = 0u32;
                    let _ = VirtualProtect(site_addr as *mut c_void, stock.len(), old_prot, &mut ignored);
                    let _ = FlushInstructionCache(
                        GetCurrentProcess(),
                        site_addr as *const c_void,
                        stock.len(),
                    );
                }

                Ok((hub_ptr as *const OwnedTickHub, slot))
            }
        }
    }
}
