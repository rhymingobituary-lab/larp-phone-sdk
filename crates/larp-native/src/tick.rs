//! Script-interpreter tick registration, validated [`GameContext`], and fail-open watchdog.

use crate::hook::{HookError, OwnedTickHub};
use crate::image::GameImage;
use crate::input::InputSnapshot;
use crate::native::{NativeError, NativeRegistry, NativeValue};
use crate::ui::UiFrame;

/// Callback invoked at most once per game frame, inside a validated `scrThread_interp` visit.
pub type TickFn = fn(GameContext);

/// Evidence gathered at `scrThread_interp` entry before constructing [`GameContext`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptContextProof {
    pub script_thread_addr: usize,
    pub vm_state: u32,
    pub frame_stack_valid: bool,
    pub tls_valid: bool,
}

impl ScriptContextProof {
    /// Returns `true` iff every script-interpreter invariant holds for safe native execution.
    pub const fn is_valid(&self) -> bool {
        self.script_thread_addr != 0
            && self.vm_state == 1
            && self.frame_stack_valid
            && self.tls_valid
    }
}

/// Proof-carrying token constructed **only** inside a validated `scrThread_interp` visit.
///
/// External crates cannot construct `GameContext`, preventing game native calls from
/// worker threads, `DllMain`, or invalid script VM states.
#[derive(Debug, Clone, Copy)]
pub struct GameContext {
    script_thread_addr: usize,
    hub_ptr: *const OwnedTickHub,
    tick_number: u64,
    input_snapshot: InputSnapshot,
}

// SAFETY: `GameContext` is a transient per-tick token carrying an immutable hub pointer.
unsafe impl Send for GameContext {}
unsafe impl Sync for GameContext {}

impl GameContext {
    pub(crate) const fn with_hub(
        script_thread_addr: usize,
        hub_ptr: *const OwnedTickHub,
        tick_number: u64,
    ) -> Self {
        Self {
            script_thread_addr,
            hub_ptr,
            tick_number,
            input_snapshot: InputSnapshot::empty(),
        }
    }

    /// Returns the validated `scrThread*` address for the current script visit.
    pub const fn script_thread_addr(&self) -> usize {
        self.script_thread_addr
    }

    /// Returns `true` iff GTA VI 1.0.2.1's `GetCurrentScriptHandler` (`RVA 0x00A54D90`) returns a
    /// non-null `CScriptHandler*`, which resource-owning natives like `MAP::BLIP_ADD_FOR_COORDS`
    /// dereference unconditionally.
    #[cfg(windows)]
    pub fn has_script_handler(&self) -> bool {
        use std::sync::atomic::Ordering;
        const RVA_GET_SCRIPT_HANDLER: usize = 0x00A5_4D90;
        const EXPECTED: [u8; 8] = [0x56, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x8D, 0x74];

        if self.script_thread_addr == 0 {
            return false;
        }
        let Some(hub) = self.hub() else {
            return false;
        };
        let base = hub.image_base.load(Ordering::Acquire);
        let size = hub.image_size.load(Ordering::Acquire);
        if base == 0 || RVA_GET_SCRIPT_HANDLER + EXPECTED.len() > size {
            return false;
        }
        let addr = base + RVA_GET_SCRIPT_HANDLER;
        // SAFETY: `base..base+size` is the verified GTA VI 1.0.2.1 image; prologue verified.
        let bytes = unsafe { std::slice::from_raw_parts(addr as *const u8, EXPECTED.len()) };
        if bytes != EXPECTED {
            return false;
        }
        let get_handler: unsafe extern "C" fn() -> *mut std::ffi::c_void =
            unsafe { std::mem::transmute(addr) };
        unsafe { !get_handler().is_null() }
    }

    /// Non-Windows stub returning `true` for offline host tests.
    #[cfg(not(windows))]
    pub const fn has_script_handler(&self) -> bool {
        self.script_thread_addr != 0
    }

    /// Returns the monotonic validated tick number on the shared hub.
    pub const fn tick_number(&self) -> u64 {
        self.tick_number
    }

    /// Returns a shared reference to the process-local [`OwnedTickHub`], if available.
    pub fn hub(&self) -> Option<&OwnedTickHub> {
        if self.hub_ptr.is_null() {
            None
        } else {
            // SAFETY: `hub_ptr` outlives the tick callback.
            Some(unsafe { &*self.hub_ptr })
        }
    }

    /// Invokes a verified native from `registry` inside this validated script context.
    pub fn call(
        &self,
        registry: &NativeRegistry,
        hash: u64,
        args: &[NativeValue],
    ) -> Result<NativeValue, NativeError> {
        registry.invoke(self.script_thread_addr != 0, hash, args)
    }

    /// Returns the per-tick keyboard/controller input snapshot.
    pub const fn input(&self) -> InputSnapshot {
        self.input_snapshot
    }

    /// Creates a fresh namespaced [`UiFrame`] builder for this tick.
    pub fn ui(&self) -> UiFrame {
        UiFrame::empty()
    }
}

/// Configuration for [`TickWatchdog`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WatchdogConfig {
    pub stall_timeout_ms: u64,
    pub max_consecutive_faults: u32,
}

impl Default for WatchdogConfig {
    fn default() -> Self {
        Self {
            stall_timeout_ms: 5_000,
            max_consecutive_faults: 3,
        }
    }
}

/// Fail-open watchdog tracking tick liveness and consecutive callback faults.
#[derive(Debug, Clone)]
pub struct TickWatchdog {
    cfg: WatchdogConfig,
    last_tick_ms: Option<u64>,
    consecutive_faults: u32,
    failed_open: bool,
}

impl TickWatchdog {
    pub const fn new(cfg: WatchdogConfig) -> Self {
        Self {
            cfg,
            last_tick_ms: None,
            consecutive_faults: 0,
            failed_open: false,
        }
    }

    /// Records a healthy script tick at `now_ms`, resetting consecutive fault counters unless
    /// the watchdog has already failed open.
    pub fn record_tick(&mut self, now_ms: u64) {
        self.last_tick_ms = Some(now_ms);
        if !self.failed_open {
            self.consecutive_faults = 0;
        }
    }

    /// Checks whether ticks have stalled longer than `stall_timeout_ms` since the last tick.
    /// Trips permanent fail-open when stalled.
    pub fn check_stalled(&mut self, now_ms: u64) -> bool {
        if self.failed_open {
            return true;
        }
        if let Some(last) = self.last_tick_ms {
            if now_ms.saturating_sub(last) > self.cfg.stall_timeout_ms {
                self.failed_open = true;
                return true;
            }
        }
        false
    }

    /// Records a fault inside a tick callback; trips fail-open once `max_consecutive_faults`
    /// is reached.
    pub fn record_fault(&mut self) {
        self.consecutive_faults = self.consecutive_faults.saturating_add(1);
        if self.consecutive_faults >= self.cfg.max_consecutive_faults {
            self.failed_open = true;
        }
    }

    /// Returns `true` when the watchdog has tripped into fail-open bypass mode.
    pub const fn is_failed_open(&self) -> bool {
        self.failed_open
    }
}

/// Active registration of a feature mod's tick callback on the process-local hub.
///
/// Dropping `TickRegistration` unregisters its callback slot without removing the shared
/// hub or disturbing other chained owned DLLs.
#[derive(Debug)]
pub struct TickRegistration {
    hub: *const OwnedTickHub,
    slot: usize,
}

// SAFETY: `OwnedTickHub` uses atomic operations for slot registration and unregistration.
unsafe impl Send for TickRegistration {}
unsafe impl Sync for TickRegistration {}

impl TickRegistration {
    /// Registers `callback` directly on an [`OwnedTickHub`] (used by host tests and chaining).
    pub fn attach_to_hub(hub: &OwnedTickHub, callback: TickFn) -> Result<Self, HookError> {
        let slot = hub.register(callback)?;
        Ok(Self {
            hub: hub as *const OwnedTickHub,
            slot,
        })
    }

    /// Installs or chains a script-interpreter tick callback on the verified GTA VI 1.0.2.1
    /// `scrThread_interp` site (`RVA 0x03DE2550`).
    #[cfg(windows)]
    pub fn install(image: &GameImage, callback: TickFn) -> Result<Self, HookError> {
        let (hub, slot) = crate::hook::win32::install_or_chain_script_tick(image, callback)?;
        Ok(Self { hub, slot })
    }

    /// Installs or chains a script-interpreter tick callback (returns
    /// [`HookError::UnsupportedPlatform`] on non-Windows hosts).
    #[cfg(not(windows))]
    pub fn install(_image: &GameImage, _callback: TickFn) -> Result<Self, HookError> {
        Err(HookError::UnsupportedPlatform)
    }

    /// Returns the hub slot index assigned to this registration.
    pub const fn slot(&self) -> usize {
        self.slot
    }

    /// Returns a shared reference to the underlying process-local [`OwnedTickHub`].
    pub fn hub(&self) -> Option<&OwnedTickHub> {
        if self.hub.is_null() {
            None
        } else {
            // SAFETY: `hub` outlives `TickRegistration`.
            Some(unsafe { &*self.hub })
        }
    }
}

impl Drop for TickRegistration {
    fn drop(&mut self) {
        if !self.hub.is_null() {
            // SAFETY: `hub` outlives `TickRegistration` (either leaked process-local hub on
            // Windows or scoped fixture hub in host tests).
            unsafe {
                (*self.hub).unregister(self.slot);
            }
        }
    }
}
