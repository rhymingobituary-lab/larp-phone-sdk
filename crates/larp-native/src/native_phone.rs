//! Native GTA VI 1.0.2.1 3D smartphone home-grid bridge (`UiHomeScreenApp`).
//!
//! Injects custom branded app tiles (`WageSlave`, `BuckMe Foreclosures`, `Sinkhole Realty`,
//! `Leonida Super Autos`) directly into Jason/Lucia's real in-game 3D smartphone home grid,
//! complete with:
//! - Custom circular RGBA8 icons uploaded into GTA VI's native texture store
//! - Native hover pill text via GTA VI's text lookup hook
//! - Automatic 2-page grid pagination (Page 1 fills free slots next to Settings; scrolling Down
//!   on the bottom row opens Page 2 for the remaining apps and Up returns cleanly to Page 1)
//! - Clean launch interception + `_enableInputs` isolation so opening a mod app from the phone
//!   has zero control overlap with the underlying stock smartphone UI.
//!
//! Shared across all standalone DLLs via [`OwnedTickHub::native_phone_ptr`] using a pure
//! `#[repr(C)]` C-ABI vtable (zero shared runtime DLL, zero cross-DLL allocator sharing).

use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicU8, Ordering};

use crate::hook::OwnedTickHub;
use crate::ui::ModNamespace;

const NATIVE_PHONE_MAGIC: [u8; 8] = *b"LARPPHN3";

/// Maximum simultaneous apps (built-in + third-party SDK) hosted on Jason/Lucia's 3D phone.
pub const MAX_PHONE_APPS: usize = 32;

/// Input bitmask flags returned by [`SharedNativePhone::poll_input_handle`].
pub const LARP_PHONE_INPUT_UP: u32 = 1 << 0;
pub const LARP_PHONE_INPUT_DOWN: u32 = 1 << 1;
pub const LARP_PHONE_INPUT_LEFT: u32 = 1 << 2;
pub const LARP_PHONE_INPUT_RIGHT: u32 = 1 << 3;
pub const LARP_PHONE_INPUT_SELECT: u32 = 1 << 4;
pub const LARP_PHONE_INPUT_BACK: u32 = 1 << 5;
pub const LARP_PHONE_INPUT_TAB_PREV: u32 = 1 << 6;
pub const LARP_PHONE_INPUT_TAB_NEXT: u32 = 1 << 7;

/// C-ABI row descriptor for native GTA VI OLED dark-mode list rendering.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct LarpPhoneRowC {
    pub title: *const c_char,
    pub subtitle: *const c_char,
    pub badge: *const c_char,
    pub enabled: u8,
}

/// C-ABI list screen descriptor rendered directly onto GTA VI's 3D phone glass (`512x1024`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct LarpPhoneListC {
    pub title: *const c_char,
    pub accent_top_rgb: u32,
    pub accent_bottom_rgb: u32,
    pub bank_balance: u64,
    pub show_bank: u8,
    pub tabs: *const *const c_char,
    pub tab_count: u32,
    pub active_tab: u32,
    pub rows: *const LarpPhoneRowC,
    pub row_count: u32,
    pub selected_index: u32,
}

/// C-ABI launch splash screen descriptor (`rydeme` / `scooter bros` aesthetic).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct LarpPhoneSplashC {
    pub word_a: *const c_char,
    pub word_b: *const c_char,
    pub tagline: *const c_char,
    pub accent_top_rgb: u32,
    pub accent_bottom_rgb: u32,
    pub bright_splash: u8,
}

pub const fn app_id_for_handle(handle: u8) -> u32 {
    0x5641_0000 + handle as u32
}

/// Takes the next free custom app handle, or `None` once all [`MAX_PHONE_APPS`] are used. `next`
/// must stop counting there: if it wrapped, new apps would take over the handles of older ones.
#[cfg_attr(not(windows), allow(dead_code))]
fn allocate_custom_handle(next: &AtomicU8) -> Option<u8> {
    next.try_update(Ordering::AcqRel, Ordering::Acquire, |handle| {
        (usize::from(handle) <= MAX_PHONE_APPS).then(|| handle + 1)
    })
    .ok()
}

pub const fn label_hash_for_handle(handle: u8) -> u32 {
    0x4C41_5250 + handle as u32
}

pub const fn icon_key_for_handle(handle: u8) -> u64 {
    0x4C41_5250_4943_0000 + handle as u64
}

/// Stable per-mod synthetic app IDs placed into GTA VI's `UiHomeScreenApp` grid items.
pub const fn app_id_for_namespace(ns: ModNamespace) -> u32 {
    match ns {
        ModNamespace::CareerGarage => 0x5641_0001,
        ModNamespace::RentBusinesses => 0x5641_0002,
        ModNamespace::Homes => 0x5641_0003,
        ModNamespace::WalkInDealers => 0x5641_0004,
        ModNamespace::PoliceResponse => 0x5641_0005,
    }
}

/// Deterministic display order on the smartphone home grid.
pub const fn app_order_for_namespace(ns: ModNamespace) -> u32 {
    match ns {
        ModNamespace::CareerGarage => 1,
        ModNamespace::RentBusinesses => 2,
        ModNamespace::Homes => 3,
        ModNamespace::WalkInDealers => 4,
        ModNamespace::PoliceResponse => 5,
    }
}

/// Reserved text label hash for each mod's smartphone hover pill (`"LARP" + 1..5`).
pub const fn label_hash_for_namespace(ns: ModNamespace) -> u32 {
    match ns {
        ModNamespace::CareerGarage => 0x4C41_5251,
        ModNamespace::RentBusinesses => 0x4C41_5252,
        ModNamespace::Homes => 0x4C41_5253,
        ModNamespace::WalkInDealers => 0x4C41_5254,
        ModNamespace::PoliceResponse => 0x4C41_5255,
    }
}

/// Stable 64-bit picture keys for our 4 procedural circular app icons.
pub const fn icon_key_for_namespace(ns: ModNamespace) -> u64 {
    match ns {
        ModNamespace::CareerGarage => 0x4C41_5250_4943_0001,
        ModNamespace::RentBusinesses => 0x4C41_5250_4943_0002,
        ModNamespace::Homes => 0x4C41_5250_4943_0003,
        ModNamespace::WalkInDealers => 0x4C41_5250_4943_0004,
        ModNamespace::PoliceResponse => 0x4C41_5250_4943_0005,
    }
}

pub const fn namespace_to_tag(ns: ModNamespace) -> u8 {
    match ns {
        ModNamespace::CareerGarage => 1,
        ModNamespace::RentBusinesses => 2,
        ModNamespace::Homes => 3,
        ModNamespace::WalkInDealers => 4,
        ModNamespace::PoliceResponse => 5,
    }
}

pub const fn tag_to_namespace(tag: u8) -> Option<ModNamespace> {
    match tag {
        1 => Some(ModNamespace::CareerGarage),
        2 => Some(ModNamespace::RentBusinesses),
        3 => Some(ModNamespace::Homes),
        4 => Some(ModNamespace::WalkInDealers),
        5 => Some(ModNamespace::PoliceResponse),
        _ => None,
    }
}

/// Current shared phone owner. Older bridge DLLs reported only whether an app was open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhoneFocus {
    Home,
    LegacyApp,
    App(u8),
}

impl PhoneFocus {
    fn from_wire(value: u8) -> Self {
        match value {
            0 => Self::Home,
            0x81..=0xA0 => Self::App(value & 0x7f),
            _ => Self::LegacyApp,
        }
    }

    pub fn owns(self, handle: u8) -> bool {
        self == Self::App(handle) || self == Self::LegacyApp
    }
}

#[cfg(any(windows, test))]
fn claim_phone_owner(owner: &AtomicU8, handle: u8) -> bool {
    if handle == 0 {
        return false;
    }
    match owner.compare_exchange(0, handle, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => true,
        Err(current) => current == handle,
    }
}

/// The app that Select opens when no tile is known to be selected, as may be after a page turn: ours
/// if it was pressed on one of our tiles.
#[cfg(any(windows, test))]
fn app_on_tile(tile: Option<u32>, showing: &[u32]) -> Option<u32> {
    tile.filter(|id| showing.contains(id))
}

/// Process-local C-ABI handle stored in [`OwnedTickHub::native_phone_ptr`].
#[repr(C)]
pub struct SharedNativePhone {
    magic: [u8; 8],
    register_app_fn: unsafe extern "C" fn(*const SharedNativePhone, u8) -> u8,
    poll_launch_fn: unsafe extern "C" fn(*const SharedNativePhone, u8) -> u8,
    set_app_open_fn: unsafe extern "C" fn(*const SharedNativePhone, u8, u8),
    is_phone_open_fn: unsafe extern "C" fn(*const SharedNativePhone) -> u8,
    is_app_open_fn: unsafe extern "C" fn(*const SharedNativePhone) -> u8,
    tick_fn: unsafe extern "C" fn(*const SharedNativePhone, u64, u8, u8),
    status_summary_fn: unsafe extern "C" fn(*const SharedNativePhone, *mut u8, usize) -> usize,
    upload_app_screen_fn:
        unsafe extern "C" fn(*const SharedNativePhone, u8, *const u8, u32, u32) -> u8,
    register_custom_app_fn: unsafe extern "C" fn(
        *const SharedNativePhone,
        *const c_char,
        *const u8,
        u32,
        u32,
        u32,
    ) -> u8,
    render_list_screen_fn:
        unsafe extern "C" fn(*const SharedNativePhone, u8, *const LarpPhoneListC) -> u8,
    render_splash_screen_fn:
        unsafe extern "C" fn(*const SharedNativePhone, u8, *const LarpPhoneSplashC) -> u8,
    poll_input_fn: unsafe extern "C" fn(*const SharedNativePhone, u8) -> u32,
    state_ptr: *mut c_void,
}

// SAFETY: All interior state lives behind synchronization primitives inside the owning DLL.
unsafe impl Send for SharedNativePhone {}
unsafe impl Sync for SharedNativePhone {}

impl SharedNativePhone {
    /// Returns the process-local shared native 3D phone bridge, initializing and installing
    /// the GTA VI 1.0.2.1 hooks once on the first calling DLL (serialized across DLLs so
    /// `native_phone_ptr` is only published after all hooks finish installing).
    pub fn get_or_init(
        hub: &OwnedTickHub,
        image_base: usize,
        image_size: usize,
    ) -> Option<&'static Self> {
        let existing = hub.native_phone_ptr.load(Ordering::Acquire);
        if existing != 0 {
            let candidate = unsafe { &*(existing as *const Self) };
            return (candidate.magic == NATIVE_PHONE_MAGIC).then_some(candidate);
        }

        let _init_guard = platform::acquire_init_mutex();
        let existing = hub.native_phone_ptr.load(Ordering::Acquire);
        if existing != 0 {
            let candidate = unsafe { &*(existing as *const Self) };
            return (candidate.magic == NATIVE_PHONE_MAGIC).then_some(candidate);
        }

        let created = Box::into_raw(Box::new(platform::create_bridge(image_base, image_size)));
        platform::activate_owner(created);
        hub.native_phone_ptr.store(created as usize, Ordering::Release);
        Some(unsafe { &*created })
    }

    /// Registers `ns` as a branded tile on Jason/Lucia's real 3D smartphone home grid.
    pub fn register_app(&self, ns: ModNamespace) -> bool {
        if self.magic != NATIVE_PHONE_MAGIC {
            return false;
        }
        unsafe { (self.register_app_fn)(self, namespace_to_tag(ns)) != 0 }
    }

    /// Consumes a pending launch request triggered when the player pressed Select (`Space`/`A`)
    /// on `ns`'s icon inside the real 3D smartphone.
    pub fn poll_launch(&self, ns: ModNamespace) -> bool {
        if self.magic != NATIVE_PHONE_MAGIC {
            return false;
        }
        unsafe { (self.poll_launch_fn)(self, namespace_to_tag(ns)) != 0 }
    }

    /// Notifies the bridge whether `ns`'s interactive app screen is currently open over the
    /// phone glass. While open, stock home-grid events are suppressed and `_enableInputs` is
    /// held at `0` so there is zero control overlap; closing immediately restores `_enableInputs`.
    pub fn set_app_open(&self, ns: ModNamespace, open: bool) {
        if self.magic != NATIVE_PHONE_MAGIC {
            return;
        }
        unsafe { (self.set_app_open_fn)(self, namespace_to_tag(ns), u8::from(open)) };
    }

    /// Returns `true` while Jason/Lucia's real 3D smartphone home object is registered (open).
    pub fn is_phone_open(&self) -> bool {
        if self.magic != NATIVE_PHONE_MAGIC {
            return false;
        }
        unsafe { (self.is_phone_open_fn)(self) != 0 }
    }

    /// Returns `true` while any mod's interactive app screen is open over the phone glass.
    pub fn is_app_open(&self) -> bool {
        self.focus() != PhoneFocus::Home
    }

    pub fn focus(&self) -> PhoneFocus {
        if self.magic != NATIVE_PHONE_MAGIC || !self.is_phone_open() {
            return PhoneFocus::Home;
        }
        PhoneFocus::from_wire(unsafe { (self.is_app_open_fn)(self) })
    }

    /// Check the existing bridge's hook report once during host startup. The bridge can be
    /// owned by an older standalone DLL, so the shared function table must keep its layout.
    pub fn hooks_ready(&self) -> bool {
        let summary = self.status_summary();
        ["text=true", "pic=true", "phone=true", "peek=true"]
            .into_iter()
            .all(|expected| summary.split_whitespace().any(|field| field == expected))
    }

    /// Drives safe script-thread maintenance (deduplicated per `tick_number`): one-time custom
    /// icon texture upload into GTA VI's picture store, and seamless 2-page grid turning.
    pub fn tick(&self, tick_number: u64, up_held: bool, down_held: bool) {
        if self.magic != NATIVE_PHONE_MAGIC {
            return;
        }
        unsafe { (self.tick_fn)(self, tick_number, u8::from(up_held), u8::from(down_held)) };
    }

    /// Uploads or hot-swaps the active app's full-bleed RGBA8 screen texture into GTA VI's
    /// `TxdStore` so it renders directly onto the 3D phone glass (`_renderTargetId`).
    pub fn upload_app_screen(
        &self,
        ns: ModNamespace,
        rgba: &[u8],
        width: u32,
        height: u32,
    ) -> bool {
        if self.magic != NATIVE_PHONE_MAGIC
            || width == 0
            || height == 0
            || rgba.len() != (width as usize) * (height as usize) * 4
        {
            return false;
        }
        unsafe {
            (self.upload_app_screen_fn)(self, namespace_to_tag(ns), rgba.as_ptr(), width, height)
                != 0
        }
    }

    /// Formats a compact diagnostic status string for mod startup logs.
    pub fn status_summary(&self) -> String {
        if self.magic != NATIVE_PHONE_MAGIC {
            return "invalid".to_string();
        }
        let mut buf = [0u8; 256];
        let n = unsafe { (self.status_summary_fn)(self, buf.as_mut_ptr(), buf.len()) };
        String::from_utf8_lossy(&buf[..n.min(buf.len())]).into_owned()
    }

    /// Registers a dynamic third-party app on Jason/Lucia's 3D smartphone home grid.
    /// Returns a non-zero `handle` (`6..=32`) on success, or `0` on failure.
    ///
    /// # Safety
    /// `name_utf8` must be a valid NUL-terminated UTF-8 string; `icon_rgba_128x128` must either
    /// be null (auto-generates a branded circular badge) or point to `128 * 128 * 4` RGBA8 bytes.
    pub unsafe fn register_custom_app(
        &self,
        name_utf8: *const c_char,
        icon_rgba_128x128: *const u8,
        accent_top_rgb: u32,
        accent_bottom_rgb: u32,
        order: u32,
    ) -> u8 {
        if self.magic != NATIVE_PHONE_MAGIC {
            return 0;
        }
        unsafe {
            (self.register_custom_app_fn)(
                self,
                name_utf8,
                icon_rgba_128x128,
                accent_top_rgb,
                accent_bottom_rgb,
                order,
            )
        }
    }

    /// Consumes a pending launch request for any app `handle` (`1..=32`).
    pub fn poll_launch_handle(&self, handle: u8) -> bool {
        if self.magic != NATIVE_PHONE_MAGIC || handle == 0 {
            return false;
        }
        unsafe { (self.poll_launch_fn)(self, handle) != 0 }
    }

    /// Marks app `handle` (`1..=32`) open or closed on the 3D phone glass.
    pub fn set_app_open_handle(&self, handle: u8, open: bool) {
        if self.magic != NATIVE_PHONE_MAGIC || handle == 0 {
            return;
        }
        unsafe { (self.set_app_open_fn)(self, handle, u8::from(open)) };
    }

    /// Uploads a raw RGBA8 framebuffer (`512x1024` recommended) for app `handle` (`1..=32`).
    ///
    /// # Safety
    /// `rgba_ptr` must point to `width * height * 4` readable bytes.
    pub unsafe fn upload_app_screen_handle(
        &self,
        handle: u8,
        rgba_ptr: *const u8,
        width: u32,
        height: u32,
    ) -> bool {
        if self.magic != NATIVE_PHONE_MAGIC || handle == 0 {
            return false;
        }
        unsafe { (self.upload_app_screen_fn)(self, handle, rgba_ptr, width, height) != 0 }
    }

    /// Renders a native GTA VI OLED dark-mode list screen directly onto the 3D phone glass.
    ///
    /// # Safety
    /// `desc` and all nested string/slice pointers must be valid for the duration of the call.
    pub unsafe fn render_list_screen_handle(&self, handle: u8, desc: *const LarpPhoneListC) -> bool {
        if self.magic != NATIVE_PHONE_MAGIC || handle == 0 || desc.is_null() {
            return false;
        }
        unsafe { (self.render_list_screen_fn)(self, handle, desc) != 0 }
    }

    /// Renders a native GTA VI full-bleed launch splash screen onto the 3D phone glass.
    ///
    /// # Safety
    /// `desc` and all nested string pointers must be valid for the duration of the call.
    pub unsafe fn render_splash_screen_handle(
        &self,
        handle: u8,
        desc: *const LarpPhoneSplashC,
    ) -> bool {
        if self.magic != NATIVE_PHONE_MAGIC || handle == 0 || desc.is_null() {
            return false;
        }
        unsafe { (self.render_splash_screen_fn)(self, handle, desc) != 0 }
    }

    /// Polls edge-triggered integrated phone controls (`LARP_PHONE_INPUT_*` bitmask) while
    /// `handle` currently owns the open phone screen.
    pub fn poll_input_handle(&self, handle: u8) -> u32 {
        if self.magic != NATIVE_PHONE_MAGIC || handle == 0 {
            return 0;
        }
        unsafe { (self.poll_input_fn)(self, handle) }
    }
}

/// Computes the 2-page grid slice plan for `registered_count` custom apps given `stock_count`
/// stock tiles in a grid of capacity `grid_room` (typically 14 stock tiles in room 16).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PagePlan {
    pub page_index: u32,
    pub page_count: u32,
    pub first_slot: u32,
    pub visible_slots: u32,
    pub alloc_slots: u32,
    pub start_app_index: usize,
}

pub fn compute_page_plan(
    registered_count: usize,
    stock_count: u32,
    grid_room: u32,
    faded_stock: u32,
    requested_page: u32,
) -> PagePlan {
    let clamped_room = grid_room.min(64);
    let free_slots = clamped_room.saturating_sub(stock_count);
    if clamped_room == 0 || registered_count == 0 {
        return PagePlan {
            page_index: 0,
            page_count: 1,
            first_slot: stock_count,
            visible_slots: 0,
            alloc_slots: 0,
            start_app_index: 0,
        };
    }

    let first = registered_count.min(free_slots as usize);
    let rest = registered_count - first;
    let full = clamped_room.saturating_sub(faded_stock.min(clamped_room.saturating_sub(1))).max(1);
    let page_count = if rest == 0 {
        1
    } else {
        1 + rest.div_ceil(full as usize) as u32
    };
    let page_index = requested_page.min(page_count - 1);
    let alloc_slots = if page_count > 1 {
        free_slots
    } else {
        first as u32
    };

    if page_index == 0 {
        PagePlan {
            page_index,
            page_count,
            first_slot: stock_count,
            visible_slots: first as u32,
            alloc_slots,
            start_app_index: 0,
        }
    } else {
        let from = first + ((page_index - 1) as usize) * (full as usize);
        let shown = (registered_count.saturating_sub(from)).min(full as usize);
        PagePlan {
            page_index,
            page_count,
            first_slot: 0,
            visible_slots: shown as u32,
            alloc_slots,
            start_app_index: from,
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_op_in_unsafe_fn)]
mod platform {
    use super::*;
    use crate::hook::win32::{install_abs_hook, install_near_hook, is_readable};
    use crate::input::{sample_live_key_mask, InputTracker, KeyCode};
    use crate::phone_ui::glass_renderer::OffscreenSurface;
    use crate::phone_ui::{
        render_brand_icon_circle_rgba, render_custom_icon_circle_rgba, AppBrand, CustomAppStyle,
        PhoneRow, PHONE_H, PHONE_W,
    };
    use std::ffi::CStr;
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, AtomicUsize};
    use std::sync::{Mutex, OnceLock};

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attrs: *mut c_void, initial_owner: i32, name: *const u16) -> *mut c_void;
        fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
        fn ReleaseMutex(handle: *mut c_void) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    pub(super) struct InitMutexGuard(*mut c_void);

    impl Drop for InitMutexGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = ReleaseMutex(self.0);
                    let _ = CloseHandle(self.0);
                }
            }
        }
    }

    pub(super) fn acquire_init_mutex() -> InitMutexGuard {
        let name: Vec<u16> = "Local\\LarpSandboxNativePhoneInit_v1\0".encode_utf16().collect();
        let h = unsafe { CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr()) };
        if !h.is_null() {
            unsafe {
                let _ = WaitForSingleObject(h, 10_000);
            }
        }
        InitMutexGuard(h)
    }

    /// Seconds since the first line of this log, to tell quick presses from ones long after another.
    fn uptime() -> f32 {
        static START: OnceLock<std::time::Instant> = OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed().as_secs_f32()
    }

    /// Lightweight one-line-per-event diagnostic log written to `sandbox-logs/native_phone.log`.
    fn trace_log(msg: &str) {
        static LOG_LOCK: Mutex<()> = Mutex::new(());
        let Ok(_g) = LOG_LOCK.lock() else { return };
        let base = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("larp")
            .join("sandbox-logs");
        let _ = std::fs::create_dir_all(&base);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(base.join("native_phone.log"))
        {
            let _ = writeln!(f, "[native_phone] {:.2} {msg}", uptime());
        }
    }

    /// The id of the tile in slot `index` of the page that is showing.
    unsafe fn tile_at(state: &BridgeState, home: u64, index: u32) -> Option<u32> {
        let grid = read_grid_bounds(state, home)?;
        (index < grid.count).then(|| read_tile_fields(&grid, index)).flatten().map(|tile| tile.id)
    }

    /// Logs a press the phone did nothing with: which tile it was on, and which one was thought
    /// to be selected.
    unsafe fn trace_ignored(state: &BridgeState, home: u64, why: &str, event: [u32; 3]) {
        let [kind, index, param] = event;
        let tile = tile_at(state, home, index);
        let selected = state.focus.lock().map(|focus| (focus.app_id, focus.slot)).ok();
        let page = state.pages.lock().map(|pages| pages.page_index + 1).ok();
        let line = format!(
            "ignored ({why}): event={kind:#010x} slot={index} param={param:#010x} tile={tile:x?} selected={selected:x?} page={page:?}"
        );
        // An event that stays in the queue is seen every frame.
        static LAST: Mutex<(String, f32)> = Mutex::new((String::new(), 0.0));
        const SAME_AGAIN_S: f32 = 1.0;
        let Ok(mut last) = LAST.lock() else { return };
        if last.0 != line || uptime() - last.1 >= SAME_AGAIN_S {
            trace_log(&line);
            *last = (line, uptime());
        }
    }

    // -----------------------------------------------------------------------
    // Verified GTA VI 1.0.2.1 (`game_scarlett_master.exe`) RVAs & prologues
    // -----------------------------------------------------------------------

    // Text lookup hook
    const RVA_TEXT_LOOKUP: usize = 0x0375_80D0;
    const PROLOGUE_TEXT_LOOKUP: [u8; 16] = [
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC,
        0x78,
    ];
    const TEXT_ANY_TABLE: u64 = 0xFFFF_FFFE_A5B6_7FD4;

    // Picture store & custom texture upload
    const RVA_HUD_LOCK: usize = 0x0000_4B40;
    const RVA_HUD_UNLOCK: usize = 0x04D9_DAB0;
    const RVA_HUD_LOCK_OBJECT: usize = 0x0AAD_44E0;
    const RVA_HUD_ALLOCATE: usize = 0x04F9_7130;
    const RVA_PICTURE_STORE: usize = 0x0AB4_2E88;
    const RVA_PICTURE_STORE_VTABLE: usize = 0x061C_F7C0;
    const RVA_CREATE_TEXTURE: usize = 0x0034_BEB0;
    const RVA_MAKE_DICTIONARY: usize = 0x01D5_A370;
    const RVA_ADD_TEXTURE: usize = 0x05C0_61F0;
    const RVA_REGISTER_DICTIONARY: usize = 0x01D5_A3E0;
    const RVA_KEY_EXISTS: usize = 0x01D5_A310;
    const RVA_RELEASE_TEXTURE: usize = 0x04FB_0380;
    const RVA_STORE_PICTURE: usize = 0x01A2_FED0;

    // Picture override hooks
    const RVA_ASSET_OVERRIDE: usize = 0x0403_7A10;
    const PROLOGUE_ASSET_OVERRIDE: [u8; 15] = [
        0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x58, 0x48, 0x89, 0xCF, 0x4C, 0x89, 0xC1,
    ];
    const RVA_PICTURE_READY: usize = 0x013B_8A20;
    const PROLOGUE_PICTURE_READY: [u8; 19] = [
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30,
        0x4C, 0x8B, 0x79, 0x08,
    ];
    const RVA_PICTURE_SIZE: usize = 0x015B_E960;
    const PROLOGUE_PICTURE_SIZE: [u8; 15] = [
        0x56, 0x48, 0x83, 0xEC, 0x20, 0x48, 0xC7, 0x01, 0x00, 0x00, 0x00, 0x00, 0x48, 0x85, 0xD2,
    ];

    // Phone VM binding & fill window hooks
    const RVA_REGISTER_OBJECT: usize = 0x044C_CEE0;
    const PROLOGUE_REGISTER_OBJECT: [u8; 18] = [
        0x56, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x0F, 0x88, 0x89,
        0x00, 0x00, 0x00,
    ];
    const RVA_UNREGISTER_OBJECT: usize = 0x044C_E460;
    const PROLOGUE_UNREGISTER_OBJECT: [u8; 14] = [
        0x56, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x7F,
    ];
    const RVA_NOTIFY_FIELD: usize = 0x044C_C9A0;
    const PROLOGUE_NOTIFY_FIELD: [u8; 15] = [
        0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x28,
    ];
    const RVA_NOTIFY_CLEARED: usize = 0x044C_C860;
    const PROLOGUE_NOTIFY_CLEARED: [u8; 15] = [
        0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x28,
    ];
    const RVA_CREATE_TEXT: usize = 0x0375_89B0;
    const PROLOGUE_CREATE_TEXT: [u8; 16] = [
        0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78,
        0x44,
    ];
    const RVA_PHONE_PEEK: usize = 0x044C_CBA0;
    const PROLOGUE_PHONE_PEEK: [u8; 15] = [
        0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x35,
    ];
    const RVA_GET_FRAME_COUNT_IMPL: usize = 0x03EB_1EF0;

    // Phone VM allocator, GC card-table globals (verified in 0x143dfdc18..0x143dfdc65),
    // and list notification implementations.
    const RVA_PHONE_NEW: usize = 0x007C_D470;
    const RVA_PHONE_ARRAY_STORE: usize = 0x03DF_DBB0;
    const RVA_PHONE_YOUNG_BASE: usize = 0x0ABC_E178;
    const RVA_PHONE_OLD_BASE: usize = 0x0ABC_E1E8;
    const RVA_PHONE_CARDS: usize = 0x0ABC_E1F8;
    const RVA_PHONE_FIELD_IMPL: usize = 0x0151_7F10;
    const RVA_PHONE_CLEARED_IMPL: usize = 0x05A7_4BB0;
    const RVA_PHONE_APPENDED_IMPL: usize = 0x044D_1310;

    // Phone VM class / field constants
    const PHONE_NAME_HOME: u32 = 0x5AF9_E133;
    const PHONE_CLASS_HOME: u32 = 0x910D_6A0F;
    const PHONE_CLASS_WRAPPER: u32 = 0x3300_F2B0;
    const PHONE_CLASS_GRID_ITEM: u32 = 0x5E56_4F80;

    /// Double-buffered `TxdStore` dictionary keys for our live `512x1024` app screen textures
    /// rendered directly inside Noesis `MV_Phone`'s `IMG_Wallpaper` (`home + 0x50`) pass.
    const APP_SCREEN_DICT_KEYS: [u64; 2] = [0x4C41_5250_5343_5230, 0x4C41_5250_5343_5231];
    /// Monotonic synthetic wallpaper key space written to `home + 0x50` on each UI update so
    /// Noesis's `UIImage` binding re-resolves `detour_asset_override` immediately without caching.
    const APP_WALLPAPER_KEY_BASE: u64 = 0x4C41_5250_5741_0000;
    const APP_WALLPAPER_KEY_MAX: u64 = APP_WALLPAPER_KEY_BASE + 0xFFFF_FFFF;

    const PHONE_FIELD_GRID: u64 = 0x28;
    const PHONE_FIELD_GRID_ALT: u64 = 0x30;
    const PHONE_FIELD_ENABLE_INPUTS: u64 = 0x40;
    const PHONE_FIELD_FOCUSED_LABEL: u64 = 0x44;
    const PHONE_FIELD_NARRATION_LABEL: u64 = 0x48;
    const PHONE_FIELD_WALLPAPER: u64 = 0x50;
    const PHONE_FIELD_SHOW_APP_NAME: u64 = 0x90;
    const PHONE_FIELD_APP_ENABLED: u64 = 0x98;

    const PHONE_LIST_STORAGE: u64 = 0x08;
    const PHONE_LIST_COUNT: u64 = 0x10;
    const PHONE_LIST_CHANGES: u64 = 0x14;
    const PHONE_ARRAY_LENGTH: u64 = 0x08;
    const PHONE_ARRAY_ROOM: u64 = 0x0C;
    const PHONE_ARRAY_ELEMENTS: u64 = 0x28;
    const PHONE_WRAPPER_ITEM: u64 = 0x08;
    const PHONE_WRAPPER_WORD: u64 = 0x10;

    const PHONE_ITEM_ID: u64 = 0x00;
    const PHONE_ITEM_LABEL: u64 = 0x04;
    const PHONE_ITEM_ICON: u64 = 0x08;
    const PHONE_ITEM_DOT: u64 = 0x10;
    const PHONE_ITEM_ENABLED: u64 = 0x11;
    const PHONE_ITEM_PULSE: u64 = 0x12;
    const PHONE_ITEM_FIELDS_LEN: usize = 0x20;

    const PHONE_TEXT_CARD_COUNTS: [u32; 3] = [0xCC80_8DDD, 0xB779_D600, 0xA785_3678];
    const PHONE_EVENT_CHANNEL: u32 = 0xC44A_10D7;
    const PHONE_EVENT_FOCUS: u32 = 0x9847_50E7;
    const PHONE_EVENT_FOCUS_LOST: u32 = 0xDA4D_50F6;
    const PHONE_EVENT_SELECT: u32 = 0xB841_988C;
    const PHONE_EVENT_LAUNCH: u32 = 0xE15D_E0A1;
    const PHONE_EVENT_EXIT: u32 = 0xDE4D_21CB;
    const STOCK_SETTINGS_ICON_KEY: u64 = 0x6FC7_906F_07CE_87BA;
    const ICON_SIZE: u32 = 128;
    const PHONE_GRID_MAX_ITEMS: u32 = 64;
    const PHONE_GRID_COLUMNS: u32 = 4;

    // -----------------------------------------------------------------------
    // Custom TextEntry vtable (served to GTA VI's text lookup)
    // -----------------------------------------------------------------------

    #[repr(C)]
    struct TextVtable([*const c_void; 6]);
    unsafe impl Sync for TextVtable {}

    #[repr(C)]
    struct TextEntry {
        vtable: *const TextVtable,
        text: AtomicPtr<u8>,
    }

    unsafe impl Sync for TextEntry {}

    unsafe extern "C" fn text_entry_get(self_ptr: *mut c_void, _unk: i32, record: *mut c_void) -> u8 {
        if self_ptr.is_null() || record.is_null() {
            return 0;
        }
        let entry = &*(self_ptr as *const TextEntry);
        let text = entry.text.load(Ordering::Acquire);
        if text.is_null() {
            return 0;
        }
        std::ptr::write_unaligned((record as *mut u8).add(0x18) as *mut *mut u8, text);
        1
    }

    unsafe extern "C" fn text_entry_other(_self: *mut c_void, _unk: i32, _record: *mut c_void) -> u8 {
        0
    }

    static TEXT_ENTRY_VTABLE: TextVtable = TextVtable([
        text_entry_other as *const c_void,
        text_entry_get as *const c_void,
        text_entry_other as *const c_void,
        text_entry_other as *const c_void,
        text_entry_other as *const c_void,
        text_entry_other as *const c_void,
    ]);

    const LABEL_NAMES: [&[u8]; 5] = [
        b"WageSlave\0",
        b"BuckMe Foreclosures\0",
        b"Sinkhole Realty\0",
        b"Leonida Super Autos\0",
        b"911 Scan\0",
    ];

    macro_rules! empty_text_entry {
        () => {
            TextEntry {
                vtable: &TEXT_ENTRY_VTABLE,
                text: AtomicPtr::new(std::ptr::null_mut()),
            }
        };
    }

    static TEXT_ENTRIES: [TextEntry; MAX_PHONE_APPS] = [
        TextEntry {
            vtable: &TEXT_ENTRY_VTABLE,
            text: AtomicPtr::new(LABEL_NAMES[0].as_ptr() as *mut u8),
        },
        TextEntry {
            vtable: &TEXT_ENTRY_VTABLE,
            text: AtomicPtr::new(LABEL_NAMES[1].as_ptr() as *mut u8),
        },
        TextEntry {
            vtable: &TEXT_ENTRY_VTABLE,
            text: AtomicPtr::new(LABEL_NAMES[2].as_ptr() as *mut u8),
        },
        TextEntry {
            vtable: &TEXT_ENTRY_VTABLE,
            text: AtomicPtr::new(LABEL_NAMES[3].as_ptr() as *mut u8),
        },
        TextEntry {
            vtable: &TEXT_ENTRY_VTABLE,
            text: AtomicPtr::new(LABEL_NAMES[4].as_ptr() as *mut u8),
        },
        empty_text_entry!(), empty_text_entry!(), empty_text_entry!(), empty_text_entry!(),
        empty_text_entry!(), empty_text_entry!(), empty_text_entry!(), empty_text_entry!(),
        empty_text_entry!(), empty_text_entry!(), empty_text_entry!(), empty_text_entry!(),
        empty_text_entry!(), empty_text_entry!(), empty_text_entry!(), empty_text_entry!(),
        empty_text_entry!(), empty_text_entry!(), empty_text_entry!(), empty_text_entry!(),
        empty_text_entry!(), empty_text_entry!(), empty_text_entry!(), empty_text_entry!(),
        empty_text_entry!(), empty_text_entry!(), empty_text_entry!(),
    ];

    fn lookup_custom_text_entry(hash: u32) -> *mut c_void {
        let base = 0x4C41_5251u32;
        if hash >= base && (hash - base) < MAX_PHONE_APPS as u32 {
            let idx = (hash - base) as usize;
            if !TEXT_ENTRIES[idx].text.load(Ordering::Acquire).is_null() {
                return &TEXT_ENTRIES[idx] as *const TextEntry as *mut c_void;
            }
        }
        std::ptr::null_mut()
    }

    // -----------------------------------------------------------------------
    // Picture store structs
    // -----------------------------------------------------------------------

    #[repr(C)]
    struct TextureDescBytes {
        width: u16,
        height: u16,
        mips: u16,
        unk6: u8,
        format: u8,
        unk8: u8,
        unk9: u8,
        unk10: u8,
        unk11: u8,
        flags12: u8,
        flags13: u8,
        reserved14: [u8; 2],
    }

    #[repr(C)]
    struct TextureSourceBytes {
        pixels: *const u8,
        size: u64,
        reserved: [u64; 3],
    }

    #[derive(Clone, Copy, Default)]
    struct UploadedIcon {
        key: u64,
        texture_hash: u32,
        width: u32,
        height: u32,
        uploaded: bool,
    }

    #[derive(Clone, Copy)]
    struct RegisteredApp {
        handle: u8,
        app_id: u32,
        order: u32,
        label_hash: u32,
        icon_key: u64,
        added: bool,
        pending_launches: u32,
    }

    struct PendingCustomIcon {
        slot_idx: usize,
        key: u64,
        tex_hash: u32,
        pixels: Vec<u8>,
    }

    #[derive(Clone, Copy, Default)]
    struct FocusState {
        app_id: u32,
        ns_tag: u8,
        slot: u32,
        label_hash: u32,
        prev_label: u32,
        prev_narration: u32,
        prev_visible: u8,
        prev_open: u8,
    }

    #[derive(Clone, Copy, Default)]
    struct SavedTile {
        id: u32,
        label: u32,
        icon: u64,
        dot: u8,
        enabled: u8,
        pulse: u8,
        written: bool,
        written_dot: u8,
    }

    #[derive(Clone)]
    struct PaginationState {
        grid_filled: bool,
        stock_count: u32,
        allocated_slots: u32,
        page_index: u32,
        page_count: u32,
        order_saved: bool,
        stock_saved: [SavedTile; 64],
        fill_slot_at: [u32; 64],
    }

    impl Default for PaginationState {
        fn default() -> Self {
            Self {
                grid_filled: false,
                stock_count: 0,
                allocated_slots: 0,
                page_index: 0,
                page_count: 1,
                order_saved: false,
                stock_saved: [SavedTile::default(); 64],
                fill_slot_at: [0u32; 64],
            }
        }
    }

    #[derive(Default)]
    struct PhoneNavState {
        prev_up: bool,
        prev_down: bool,
        armed_dir: i8, // +1 down, -1 up
        armed_slot: u32,
        release_countdown: u8,
    }

    struct PhoneGrid {
        list: u64,
        storage: u64,
        count: u32,
        changes: u32,
        length: u32,
        room: u32,
        wrapper_class: u64,
        item_class: u64,
        template_item: u64,
        template_word: u64,
    }

    // -----------------------------------------------------------------------
    // Global owner state & trampolines (only active inside the owning DLL)
    // -----------------------------------------------------------------------

    static ACTIVE_STATE: AtomicPtr<BridgeState> = AtomicPtr::new(std::ptr::null_mut());

    static TRAMP_TEXT_LOOKUP: AtomicUsize = AtomicUsize::new(0);
    static TRAMP_ASSET_OVERRIDE: AtomicUsize = AtomicUsize::new(0);
    static TRAMP_PICTURE_READY: AtomicUsize = AtomicUsize::new(0);
    static TRAMP_PICTURE_SIZE: AtomicUsize = AtomicUsize::new(0);
    static TRAMP_REGISTER_OBJECT: AtomicUsize = AtomicUsize::new(0);
    static TRAMP_UNREGISTER_OBJECT: AtomicUsize = AtomicUsize::new(0);
    static TRAMP_NOTIFY_FIELD: AtomicUsize = AtomicUsize::new(0);
    static TRAMP_NOTIFY_CLEARED: AtomicUsize = AtomicUsize::new(0);
    static TRAMP_CREATE_TEXT: AtomicUsize = AtomicUsize::new(0);
    static TRAMP_PHONE_PEEK: AtomicUsize = AtomicUsize::new(0);

    #[repr(C, align(16))]
    struct AlignedRect([f32; 4]);

    #[derive(Clone, Copy, Default)]
    struct AppScreenSlot {
        dict_ptr: usize,
        tex_ptr: usize,
        tex_hash: u32,
        width: u32,
        height: u32,
        uploaded: bool,
    }

    struct BridgeState {
        image_base: usize,
        image_size: usize,
        text_hook_ok: AtomicBool,
        picture_hooks_ok: AtomicBool,
        phone_hooks_ok: AtomicBool,
        peek_hook_ok: AtomicBool,
        icons_uploaded: AtomicBool,
        home: AtomicU64,
        app_wallpaper_rev: AtomicU64,
        desired_wallpaper_key: AtomicU64,
        applied_wallpaper_key: AtomicU64,
        orig_wallpaper_key: AtomicU64,
        home_hidden_for_app: AtomicBool,
        saved_grid_count: AtomicU32,
        logged_wallpaper_apply: AtomicBool,
        logged_wallpaper_override: AtomicBool,
        logged_home_dump: AtomicBool,
        exit_suppress_until_frame: AtomicU32,
        re_enable_inputs_at_frame: AtomicU32,
        grid_offset: AtomicU64,
        fill_active: AtomicBool,
        app_screen_open: AtomicBool,
        open_app_tag: AtomicU8,
        /// Deferred `_enableInputs` sync drained exclusively on the `cellphone` script thread:
        /// `0` = none, `1` = set `_enableInputs = 0`, `2` = set `_enableInputs = 1`.
        pending_inputs_sync: AtomicU8,
        /// Deferred page turn drained exclusively on the `cellphone` script thread:
        /// `0` = none, `n > 0` = turn to page `n - 1`.
        pending_page_turn: AtomicU32,
        last_tick_number: AtomicU64,
        last_focused_slot: AtomicU32,
        accept_record: AtomicU64,
        accept_index: AtomicU32,
        accept_app_id: AtomicU32,
        next_custom_handle: AtomicU8,
        uploaded_icons: Mutex<[UploadedIcon; MAX_PHONE_APPS]>,
        pending_custom_icons: Mutex<Vec<PendingCustomIcon>>,
        app_screen_slots: Mutex<[AppScreenSlot; 2]>,
        retired_textures: Mutex<Vec<(usize, u32)>>,
        sdk_surface: Mutex<Option<OffscreenSurface>>,
        sdk_input: Mutex<InputTracker>,
        apps: Mutex<Vec<RegisteredApp>>,
        focus: Mutex<FocusState>,
        pages: Mutex<PaginationState>,
        nav: Mutex<PhoneNavState>,
    }

    impl BridgeState {
        fn new(image_base: usize, image_size: usize) -> Self {
            Self {
                image_base,
                image_size,
                text_hook_ok: AtomicBool::new(false),
                picture_hooks_ok: AtomicBool::new(false),
                phone_hooks_ok: AtomicBool::new(false),
                peek_hook_ok: AtomicBool::new(false),
                icons_uploaded: AtomicBool::new(false),
                home: AtomicU64::new(0),
                app_wallpaper_rev: AtomicU64::new(0),
                desired_wallpaper_key: AtomicU64::new(0),
                applied_wallpaper_key: AtomicU64::new(0),
                orig_wallpaper_key: AtomicU64::new(0),
                home_hidden_for_app: AtomicBool::new(false),
                saved_grid_count: AtomicU32::new(0),
                logged_wallpaper_apply: AtomicBool::new(false),
                logged_wallpaper_override: AtomicBool::new(false),
                logged_home_dump: AtomicBool::new(false),
                exit_suppress_until_frame: AtomicU32::new(0),
                re_enable_inputs_at_frame: AtomicU32::new(0),
                grid_offset: AtomicU64::new(PHONE_FIELD_GRID),
                fill_active: AtomicBool::new(false),
                app_screen_open: AtomicBool::new(false),
                open_app_tag: AtomicU8::new(0),
                pending_inputs_sync: AtomicU8::new(0),
                pending_page_turn: AtomicU32::new(0),
                last_tick_number: AtomicU64::new(0),
                last_focused_slot: AtomicU32::new(0),
                accept_record: AtomicU64::new(0),
                accept_index: AtomicU32::new(0),
                accept_app_id: AtomicU32::new(0),
                next_custom_handle: AtomicU8::new(6),
                uploaded_icons: Mutex::new([UploadedIcon::default(); MAX_PHONE_APPS]),
                pending_custom_icons: Mutex::new(Vec::new()),
                app_screen_slots: Mutex::new([AppScreenSlot::default(); 2]),
                retired_textures: Mutex::new(Vec::new()),
                sdk_surface: Mutex::new(None),
                sdk_input: Mutex::new(InputTracker::new()),
                apps: Mutex::new(Vec::new()),
                focus: Mutex::new(FocusState::default()),
                pages: Mutex::new(PaginationState::default()),
                nav: Mutex::new(PhoneNavState::default()),
            }
        }

        unsafe fn get_frame_count(&self) -> u32 {
            let Some(fn_addr) = self.fn_addr(RVA_GET_FRAME_COUNT_IMPL) else {
                return 0;
            };
            let f: unsafe extern "C" fn() -> u32 = std::mem::transmute(fn_addr);
            f()
        }

        /// Releases replaced app-screen textures only after >= 20 game frames (~330 ms) so
        /// GTA VI's double-buffered sprite queue and GPU render thread are guaranteed done with them.
        unsafe fn drain_retired_textures(&self) {
            let Some(release_tex_addr) = self.fn_addr(RVA_RELEASE_TEXTURE) else {
                return;
            };
            let cur_frame = self.get_frame_count();
            let mut ready: Vec<usize> = Vec::new();
            if let Ok(mut queue) = self.retired_textures.lock() {
                let mut idx = 0;
                while idx < queue.len() {
                    let (ptr, retired_at) = queue[idx];
                    if cur_frame.wrapping_sub(retired_at) >= 20 {
                        ready.push(ptr);
                        queue.swap_remove(idx);
                    } else {
                        idx += 1;
                    }
                }
            }
            if ready.is_empty() {
                return;
            }
            let release_texture: unsafe extern "C" fn(*mut c_void) =
                std::mem::transmute(release_tex_addr);
            if !self.take_ui_lock(true) {
                return;
            }
            for ptr in ready {
                if ptr != 0 {
                    release_texture(ptr as *mut c_void);
                }
            }
            self.take_ui_lock(false);
        }

        /// Uploads or hot-swaps our `512x1024` RGBA8 app screen texture into the next ping-pong
        /// `TxdStore` dictionary (`APP_SCREEN_DICT_KEYS[rev & 1]`) and bumps `desired_wallpaper_key`
        /// so Noesis `MV_Phone`'s `IMG_Wallpaper` (`home + 0x50`) immediately repaints the 3D phone glass.
        unsafe fn upload_app_screen_rgba(&self, pixels: &[u8], width: u32, height: u32) -> bool {
            if pixels.len() != (width as usize) * (height as usize) * 4 {
                return false;
            }
            let Some(store_addr) = self.fn_addr(RVA_PICTURE_STORE) else { return false; };
            let Some(expected_vtable) = self.fn_addr(RVA_PICTURE_STORE_VTABLE) else { return false; };
            if !is_readable(store_addr, 8)
                || std::ptr::read_unaligned(store_addr as *const usize) != expected_vtable
            {
                return false;
            }
            let Some(create_tex_addr) = self.fn_addr(RVA_CREATE_TEXTURE) else { return false; };
            let Some(alloc_addr) = self.fn_addr(RVA_HUD_ALLOCATE) else { return false; };
            let Some(make_dict_addr) = self.fn_addr(RVA_MAKE_DICTIONARY) else { return false; };
            let Some(add_tex_addr) = self.fn_addr(RVA_ADD_TEXTURE) else { return false; };
            let Some(reg_dict_addr) = self.fn_addr(RVA_REGISTER_DICTIONARY) else { return false; };
            let Some(key_exists_addr) = self.fn_addr(RVA_KEY_EXISTS) else { return false; };
            let Some(release_tex_addr) = self.fn_addr(RVA_RELEASE_TEXTURE) else { return false; };

            let create_texture: unsafe extern "C" fn(
                u64,
                *const TextureDescBytes,
                u32,
                u32,
                *const TextureSourceBytes,
                u32,
                u8,
                *mut u8,
                u64,
                *mut c_void,
            ) -> *mut c_void = std::mem::transmute(create_tex_addr);
            let allocate: unsafe extern "C" fn(u64) -> *mut c_void = std::mem::transmute(alloc_addr);
            let make_dictionary: unsafe extern "C" fn(*mut c_void) -> *mut c_void =
                std::mem::transmute(make_dict_addr);
            let add_texture: unsafe extern "C" fn(*mut c_void, u32, *mut c_void) -> bool =
                std::mem::transmute(add_tex_addr);
            let register_dictionary: unsafe extern "C" fn(*mut *mut c_void, *mut u32, u64, *mut c_void) =
                std::mem::transmute(reg_dict_addr);
            let key_exists: unsafe extern "C" fn(*mut c_void, u64) -> bool =
                std::mem::transmute(key_exists_addr);
            let release_texture: unsafe extern "C" fn(*mut c_void) =
                std::mem::transmute(release_tex_addr);

            let Ok(mut slots) = self.app_screen_slots.lock() else {
                return false;
            };
            let next_rev = self.app_wallpaper_rev.load(Ordering::Acquire).wrapping_add(1).max(1);
            let buf_idx = (next_rev & 1) as usize;
            let dict_key = APP_SCREEN_DICT_KEYS[buf_idx];
            let tex_hash = if buf_idx == 0 {
                joaat_lower("larp_phone_screen_0")
            } else {
                joaat_lower("larp_phone_screen_1")
            };
            let store = store_addr as *mut c_void;

            if !self.take_ui_lock(true) {
                return false;
            }
            let ok = (|| -> bool {
                let desc = TextureDescBytes {
                    width: width as u16,
                    height: height as u16,
                    mips: 1,
                    unk6: 1,
                    format: 0x1C, // DXGI_FORMAT_R8G8B8A8_UNORM
                    unk8: 0xFF,
                    unk9: 0,
                    unk10: 1,
                    unk11: 0,
                    flags12: 0,
                    flags13: 0,
                    reserved14: [0, 0],
                };
                let source = TextureSourceBytes {
                    pixels: pixels.as_ptr(),
                    size: pixels.len() as u64,
                    reserved: [0; 3],
                };
                let mut extra = [0u8; 0x30];
                let new_tex = create_texture(
                    0,
                    &desc,
                    0,
                    2,
                    &source,
                    8,
                    0,
                    extra.as_mut_ptr(),
                    0,
                    std::ptr::null_mut(),
                );
                if new_tex.is_null() {
                    return false;
                }

                let slot_state = &mut slots[buf_idx];
                if slot_state.uploaded && slot_state.dict_ptr != 0 && slot_state.tex_ptr != 0 {
                    // Hot-swap texture pointer inside existing 1-entry TxdStore dictionary
                    let dict = slot_state.dict_ptr as u64;
                    let hashes_ptr = safe_read::<u64>(dict + 0x20).unwrap_or(0);
                    let hash_count = safe_read::<u16>(dict + 0x28).unwrap_or(0);
                    let textures_ptr = safe_read::<u64>(dict + 0x30).unwrap_or(0);
                    let tex_count = safe_read::<u16>(dict + 0x38).unwrap_or(0);
                    if hash_count == 1
                        && tex_count == 1
                        && hashes_ptr != 0
                        && textures_ptr != 0
                        && safe_read::<u32>(hashes_ptr) == Some(slot_state.tex_hash)
                        && safe_read::<u64>(textures_ptr) == Some(slot_state.tex_ptr as u64)
                    {
                        let old_tex = slot_state.tex_ptr;
                        let _ = safe_write(textures_ptr, new_tex as u64);
                        slot_state.tex_ptr = new_tex as usize;
                        slot_state.width = width;
                        slot_state.height = height;
                        // Defer releasing `old_tex` until the render thread has finished with
                        // any queued frame (>= 20 frames) so `[companion + 0x18]` is never zeroed in flight.
                        let cur_frame = self.get_frame_count();
                        if let Ok(mut q) = self.retired_textures.lock() {
                            q.push((old_tex, cur_frame));
                        }
                        return true;
                    }
                    release_texture(new_tex);
                    return false;
                }

                if key_exists(store, dict_key) {
                    release_texture(new_tex);
                    return false;
                }

                let dict = allocate(0x40);
                if dict.is_null() {
                    release_texture(new_tex);
                    return false;
                }
                make_dictionary(dict);
                if !add_texture(dict, tex_hash, new_tex) {
                    release_texture(new_tex);
                    return false;
                }
                let mut store_slot = store;
                let mut slot: u32 = 0x3F_FFFF;
                register_dictionary(&mut store_slot, &mut slot, dict_key, dict);
                if slot == 0x3F_FFFF {
                    return false;
                }
                *slot_state = AppScreenSlot {
                    dict_ptr: dict as usize,
                    tex_ptr: new_tex as usize,
                    tex_hash,
                    width,
                    height,
                    uploaded: true,
                };
                let comp = safe_read::<u64>(new_tex as u64 + 0x28).unwrap_or(0);
                let srv = if comp != 0 {
                    safe_read::<u64>(comp + 0x18).unwrap_or(0)
                } else {
                    0
                };
                trace_log(&format!(
                    "app wallpaper slot[{buf_idx}] registered: {width}x{height} slot={slot} comp={comp:#x} srv={srv:#x}"
                ));
                true
            })();
            self.take_ui_lock(false);
            if ok {
                self.app_wallpaper_rev.store(next_rev, Ordering::Release);
                let wp_key = APP_WALLPAPER_KEY_BASE + (next_rev & 0xFFFF_FFFF);
                self.desired_wallpaper_key.store(wp_key, Ordering::Release);
            }
            ok
        }

        fn fn_addr(&self, rva: usize) -> Option<usize> {
            if self.image_base == 0 || rva >= self.image_size {
                None
            } else {
                Some(self.image_base + rva)
            }
        }

        unsafe fn take_ui_lock(&self, lock: bool) -> bool {
            let Some(lock_obj) = self.fn_addr(RVA_HUD_LOCK_OBJECT) else {
                return false;
            };
            let Some(fn_addr) = self.fn_addr(if lock { RVA_HUD_LOCK } else { RVA_HUD_UNLOCK }) else {
                return false;
            };
            let f: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(fn_addr);
            f(lock_obj as *mut c_void);
            true
        }

        unsafe fn notify_field_locked(&self, field: u64) -> bool {
            let Some(fn_addr) = self.fn_addr(RVA_PHONE_FIELD_IMPL) else {
                return false;
            };
            if !self.take_ui_lock(true) {
                return false;
            }
            let f: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(fn_addr);
            f(field as *mut c_void);
            self.take_ui_lock(false);
            true
        }

        unsafe fn notify_field_direct(&self, field: u64) -> bool {
            let Some(fn_addr) = self.fn_addr(RVA_PHONE_FIELD_IMPL) else {
                return false;
            };
            let f: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(fn_addr);
            f(field as *mut c_void);
            true
        }

        unsafe fn notify_appended_locked(&self, field: u64) -> bool {
            let Some(fn_addr) = self.fn_addr(RVA_PHONE_APPENDED_IMPL) else {
                return false;
            };
            if !self.take_ui_lock(true) {
                return false;
            }
            let f: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(fn_addr);
            f(field as *mut c_void);
            self.take_ui_lock(false);
            true
        }

        unsafe fn install_all_hooks(&self) {
            if self.image_base == 0 || self.image_size < 0x0600_0000 {
                return;
            }

            // 1. Text lookup hook (for native bottom pill labels)
            if install_abs_hook(
                self.image_base + RVA_TEXT_LOOKUP,
                detour_text_lookup as *const () as usize,
                &PROLOGUE_TEXT_LOOKUP,
                &TRAMP_TEXT_LOOKUP,
            )
            .is_ok()
            {
                self.text_hook_ok.store(true, Ordering::Release);
            }

            // 2. Picture override & readiness hooks (for custom circular 3D phone icons)
            let asset_ok = install_abs_hook(
                self.image_base + RVA_ASSET_OVERRIDE,
                detour_asset_override as *const () as usize,
                &PROLOGUE_ASSET_OVERRIDE,
                &TRAMP_ASSET_OVERRIDE,
            )
            .is_ok();
            let ready_ok = asset_ok
                && install_abs_hook(
                    self.image_base + RVA_PICTURE_READY,
                    detour_picture_ready as *const () as usize,
                    &PROLOGUE_PICTURE_READY,
                    &TRAMP_PICTURE_READY,
                )
                .is_ok();
            let size_ok = ready_ok
                && install_abs_hook(
                    self.image_base + RVA_PICTURE_SIZE,
                    detour_picture_size as *const () as usize,
                    &PROLOGUE_PICTURE_SIZE,
                    &TRAMP_PICTURE_SIZE,
                )
                .is_ok();
            self.picture_hooks_ok.store(size_ok, Ordering::Release);

            // 3. Phone home & fill-window hooks (5-byte near hooks)
            let reg_ok = install_near_hook(
                self.image_base + RVA_REGISTER_OBJECT,
                detour_register_object as *const () as usize,
                &PROLOGUE_REGISTER_OBJECT,
                5,
                &TRAMP_REGISTER_OBJECT,
            )
            .is_ok();
            let unreg_ok = reg_ok
                && install_near_hook(
                    self.image_base + RVA_UNREGISTER_OBJECT,
                    detour_unregister_object as *const () as usize,
                    &PROLOGUE_UNREGISTER_OBJECT,
                    5,
                    &TRAMP_UNREGISTER_OBJECT,
                )
                .is_ok();
            let field_ok = unreg_ok
                && install_near_hook(
                    self.image_base + RVA_NOTIFY_FIELD,
                    detour_notify_field as *const () as usize,
                    &PROLOGUE_NOTIFY_FIELD,
                    6,
                    &TRAMP_NOTIFY_FIELD,
                )
                .is_ok();
            let clear_ok = field_ok
                && install_near_hook(
                    self.image_base + RVA_NOTIFY_CLEARED,
                    detour_notify_cleared as *const () as usize,
                    &PROLOGUE_NOTIFY_CLEARED,
                    6,
                    &TRAMP_NOTIFY_CLEARED,
                )
                .is_ok();
            let text_ok = clear_ok
                && install_near_hook(
                    self.image_base + RVA_CREATE_TEXT,
                    detour_create_text as *const () as usize,
                    &PROLOGUE_CREATE_TEXT,
                    7,
                    &TRAMP_CREATE_TEXT,
                )
                .is_ok();
            self.phone_hooks_ok.store(text_ok, Ordering::Release);

            // 4. Phone event queue peek hook (for hover pills, launches, and input isolation)
            if text_ok
                && self.text_hook_ok.load(Ordering::Acquire)
                && install_near_hook(
                    self.image_base + RVA_PHONE_PEEK,
                    detour_phone_peek as *const () as usize,
                    &PROLOGUE_PHONE_PEEK,
                    6,
                    &TRAMP_PHONE_PEEK,
                )
                .is_ok()
            {
                self.peek_hook_ok.store(true, Ordering::Release);
            }
        }

        /// Uploads our 4 procedural circular app icons into GTA VI's native picture store once
        /// the store is constructed (verified by its vtable). Runs on the game script thread.
        unsafe fn ensure_icons_uploaded(&self) {
            if self.icons_uploaded.load(Ordering::Acquire)
                || !self.picture_hooks_ok.load(Ordering::Acquire)
            {
                return;
            }
            let Some(store_addr) = self.fn_addr(RVA_PICTURE_STORE) else {
                return;
            };
            let Some(expected_vtable) = self.fn_addr(RVA_PICTURE_STORE_VTABLE) else {
                return;
            };
            if !is_readable(store_addr, 8) {
                return;
            }
            let current_vtable = std::ptr::read_unaligned(store_addr as *const usize);
            if current_vtable != expected_vtable {
                return;
            }

            let Some(create_tex_addr) = self.fn_addr(RVA_CREATE_TEXTURE) else { return; };
            let Some(alloc_addr) = self.fn_addr(RVA_HUD_ALLOCATE) else { return; };
            let Some(make_dict_addr) = self.fn_addr(RVA_MAKE_DICTIONARY) else { return; };
            let Some(add_tex_addr) = self.fn_addr(RVA_ADD_TEXTURE) else { return; };
            let Some(reg_dict_addr) = self.fn_addr(RVA_REGISTER_DICTIONARY) else { return; };
            let Some(key_exists_addr) = self.fn_addr(RVA_KEY_EXISTS) else { return; };
            let Some(release_tex_addr) = self.fn_addr(RVA_RELEASE_TEXTURE) else { return; };

            let create_texture: unsafe extern "C" fn(
                u64,
                *const TextureDescBytes,
                u32,
                u32,
                *const TextureSourceBytes,
                u32,
                u8,
                *mut u8,
                u64,
                *mut c_void,
            ) -> *mut c_void = std::mem::transmute(create_tex_addr);
            let allocate: unsafe extern "C" fn(u64) -> *mut c_void = std::mem::transmute(alloc_addr);
            let make_dictionary: unsafe extern "C" fn(*mut c_void) -> *mut c_void =
                std::mem::transmute(make_dict_addr);
            let add_texture: unsafe extern "C" fn(*mut c_void, u32, *mut c_void) -> bool =
                std::mem::transmute(add_tex_addr);
            let register_dictionary: unsafe extern "C" fn(*mut *mut c_void, *mut u32, u64, *mut c_void) =
                std::mem::transmute(reg_dict_addr);
            let key_exists: unsafe extern "C" fn(*mut c_void, u64) -> bool =
                std::mem::transmute(key_exists_addr);
            let release_texture: unsafe extern "C" fn(*mut c_void) =
                std::mem::transmute(release_tex_addr);

            let namespaces = [
                ModNamespace::CareerGarage,
                ModNamespace::RentBusinesses,
                ModNamespace::Homes,
                ModNamespace::WalkInDealers,
            ];

            if !self.take_ui_lock(true) {
                return;
            }

            let mut uploaded = [UploadedIcon::default(); 5];
            for ns in namespaces {
                let brand = AppBrand::for_namespace(ns);
                let pixels = render_brand_icon_circle_rgba(brand, ICON_SIZE as usize);
                let key = icon_key_for_namespace(ns);
                let tex_hash = joaat_lower(brand.app_name);
                let store = store_addr as *mut c_void;

                if key_exists(store, key) {
                    continue;
                }

                let desc = TextureDescBytes {
                    width: ICON_SIZE as u16,
                    height: ICON_SIZE as u16,
                    mips: 1,
                    unk6: 1,
                    format: 0x1C, // DXGI_FORMAT_R8G8B8A8_UNORM
                    unk8: 0xFF,
                    unk9: 0,
                    unk10: 1,
                    unk11: 0,
                    flags12: 0,
                    flags13: 0,
                    reserved14: [0, 0],
                };
                let source = TextureSourceBytes {
                    pixels: pixels.as_ptr(),
                    size: pixels.len() as u64,
                    reserved: [0; 3],
                };
                let mut extra = [0u8; 0x30];
                let tex = create_texture(
                    0,
                    &desc,
                    0,
                    2,
                    &source,
                    8,
                    0,
                    extra.as_mut_ptr(),
                    0,
                    std::ptr::null_mut(),
                );
                if tex.is_null() {
                    continue;
                }
                let dict = allocate(0x40);
                if dict.is_null() {
                    release_texture(tex);
                    continue;
                }
                make_dictionary(dict);
                if !add_texture(dict, tex_hash, tex) {
                    release_texture(tex);
                    continue;
                }
                let mut store_slot = store;
                let mut slot: u32 = 0x3F_FFFF;
                register_dictionary(&mut store_slot, &mut slot, key, dict);
                if slot == 0x3F_FFFF {
                    continue;
                }
                let idx = (namespace_to_tag(ns) - 1) as usize;
                uploaded[idx] = UploadedIcon {
                    key,
                    texture_hash: tex_hash,
                    width: ICON_SIZE,
                    height: ICON_SIZE,
                    uploaded: true,
                };
            }

            self.take_ui_lock(false);

            if let Ok(mut guard) = self.uploaded_icons.lock() {
                for (i, icon) in uploaded.into_iter().enumerate() {
                    if icon.uploaded {
                        guard[i] = icon;
                    }
                }
            }
            // Update registered apps' icon keys if they were already registered before upload.
            if let Ok(mut apps) = self.apps.lock() {
                for app in apps.iter_mut() {
                    let idx = (app.handle.saturating_sub(1)) as usize;
                    if idx < uploaded.len() && uploaded[idx].uploaded {
                        app.icon_key = uploaded[idx].key;
                    }
                }
            }
            self.icons_uploaded.store(true, Ordering::Release);
            let ok_count = uploaded.iter().filter(|i| i.uploaded).count();
            trace_log(&format!("icons uploaded: {ok_count}/4"));
        }

        /// Drains any pending third-party SDK `128x128` RGBA8 icons into GTA VI's `TxdStore`
        /// once the picture store is initialized. Runs on the game script thread.
        unsafe fn drain_pending_custom_icons(&self) {
            if !self.picture_hooks_ok.load(Ordering::Acquire) {
                return;
            }
            let pending: Vec<PendingCustomIcon> = {
                let Ok(mut q) = self.pending_custom_icons.lock() else {
                    return;
                };
                if q.is_empty() {
                    return;
                }
                std::mem::take(&mut *q)
            };
            let Some(store_addr) = self.fn_addr(RVA_PICTURE_STORE) else { return; };
            let Some(expected_vtable) = self.fn_addr(RVA_PICTURE_STORE_VTABLE) else { return; };
            if !is_readable(store_addr, 8)
                || std::ptr::read_unaligned(store_addr as *const usize) != expected_vtable
            {
                if let Ok(mut q) = self.pending_custom_icons.lock() {
                    q.extend(pending);
                }
                return;
            }
            let Some(create_tex_addr) = self.fn_addr(RVA_CREATE_TEXTURE) else { return; };
            let Some(alloc_addr) = self.fn_addr(RVA_HUD_ALLOCATE) else { return; };
            let Some(make_dict_addr) = self.fn_addr(RVA_MAKE_DICTIONARY) else { return; };
            let Some(add_tex_addr) = self.fn_addr(RVA_ADD_TEXTURE) else { return; };
            let Some(reg_dict_addr) = self.fn_addr(RVA_REGISTER_DICTIONARY) else { return; };
            let Some(key_exists_addr) = self.fn_addr(RVA_KEY_EXISTS) else { return; };
            let Some(release_tex_addr) = self.fn_addr(RVA_RELEASE_TEXTURE) else { return; };

            let create_texture: unsafe extern "C" fn(
                u64, *const TextureDescBytes, u32, u32, *const TextureSourceBytes, u32, u8, *mut u8, u64, *mut c_void,
            ) -> *mut c_void = std::mem::transmute(create_tex_addr);
            let allocate: unsafe extern "C" fn(u64) -> *mut c_void = std::mem::transmute(alloc_addr);
            let make_dictionary: unsafe extern "C" fn(*mut c_void) -> *mut c_void = std::mem::transmute(make_dict_addr);
            let add_texture: unsafe extern "C" fn(*mut c_void, u32, *mut c_void) -> bool = std::mem::transmute(add_tex_addr);
            let register_dictionary: unsafe extern "C" fn(*mut *mut c_void, *mut u32, u64, *mut c_void) = std::mem::transmute(reg_dict_addr);
            let key_exists: unsafe extern "C" fn(*mut c_void, u64) -> bool = std::mem::transmute(key_exists_addr);
            let release_texture: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(release_tex_addr);

            if !self.take_ui_lock(true) {
                if let Ok(mut q) = self.pending_custom_icons.lock() {
                    q.extend(pending);
                }
                return;
            }
            let store = store_addr as *mut c_void;
            let mut completed = Vec::new();
            for item in pending {
                if item.slot_idx >= MAX_PHONE_APPS
                    || item.pixels.len() != (ICON_SIZE as usize) * (ICON_SIZE as usize) * 4
                    || key_exists(store, item.key)
                {
                    continue;
                }
                let desc = TextureDescBytes {
                    width: ICON_SIZE as u16,
                    height: ICON_SIZE as u16,
                    mips: 1,
                    unk6: 1,
                    format: 0x1C,
                    unk8: 0xFF,
                    unk9: 0,
                    unk10: 1,
                    unk11: 0,
                    flags12: 0,
                    flags13: 0,
                    reserved14: [0, 0],
                };
                let source = TextureSourceBytes {
                    pixels: item.pixels.as_ptr(),
                    size: item.pixels.len() as u64,
                    reserved: [0; 3],
                };
                let mut extra = [0u8; 0x30];
                let tex = create_texture(0, &desc, 0, 2, &source, 8, 0, extra.as_mut_ptr(), 0, std::ptr::null_mut());
                if tex.is_null() {
                    continue;
                }
                let dict = allocate(0x40);
                if dict.is_null() {
                    release_texture(tex);
                    continue;
                }
                make_dictionary(dict);
                if !add_texture(dict, item.tex_hash, tex) {
                    release_texture(tex);
                    continue;
                }
                let mut store_slot = store;
                let mut slot: u32 = 0x3F_FFFF;
                register_dictionary(&mut store_slot, &mut slot, item.key, dict);
                if slot == 0x3F_FFFF {
                    continue;
                }
                completed.push((
                    item.slot_idx,
                    UploadedIcon {
                        key: item.key,
                        texture_hash: item.tex_hash,
                        width: ICON_SIZE,
                        height: ICON_SIZE,
                        uploaded: true,
                    },
                ));
            }
            self.take_ui_lock(false);

            if !completed.is_empty() {
                if let Ok(mut guard) = self.uploaded_icons.lock() {
                    for (idx, icon) in &completed {
                        guard[*idx] = *icon;
                    }
                }
                trace_log(&format!("uploaded {} custom SDK app icon(s)", completed.len()));
            }
        }

        fn find_uploaded_icon(&self, key: u64) -> Option<UploadedIcon> {
            if key == 0 || !self.picture_hooks_ok.load(Ordering::Acquire) {
                return None;
            }
            let guard = self.uploaded_icons.lock().ok()?;
            guard.iter().copied().find(|i| i.uploaded && i.key == key)
        }

        /// Resolves either one of our 4 circular app icons OR any monotonic synthetic app
        /// wallpaper key (`APP_WALLPAPER_KEY_BASE + rev`) to its live `TxdStore` dictionary.
        fn find_override_picture(&self, key: u64) -> Option<(UploadedIcon, bool)> {
            if key == 0 || !self.picture_hooks_ok.load(Ordering::Acquire) {
                return None;
            }
            if (APP_WALLPAPER_KEY_BASE + 1..=APP_WALLPAPER_KEY_MAX).contains(&key) {
                let slots = self.app_screen_slots.lock().ok()?;
                let primary = ((key - APP_WALLPAPER_KEY_BASE) & 1) as usize;
                let pick = if slots[primary].uploaded {
                    primary
                } else if slots[1 - primary].uploaded {
                    1 - primary
                } else {
                    return None;
                };
                let s = slots[pick];
                return Some((
                    UploadedIcon {
                        key: APP_SCREEN_DICT_KEYS[pick],
                        texture_hash: s.tex_hash,
                        width: s.width,
                        height: s.height,
                        uploaded: true,
                    },
                    true,
                ));
            }
            self.find_uploaded_icon(key).map(|icon| (icon, false))
        }
    }

    fn joaat_lower(s: &str) -> u32 {
        let mut h: u32 = 0;
        for b in s.bytes() {
            h = h.wrapping_add(b.to_ascii_lowercase() as u32);
            h = h.wrapping_add(h << 10);
            h ^= h >> 6;
        }
        h = h.wrapping_add(h << 3);
        h ^= h >> 11;
        h = h.wrapping_add(h << 15);
        h
    }

    #[inline]
    unsafe fn safe_read<T: Copy>(addr: u64) -> Option<T> {
        let ptr = addr as usize;
        if ptr < 0x10000 || !is_readable(ptr, std::mem::size_of::<T>()) {
            return None;
        }
        Some(std::ptr::read_unaligned(ptr as *const T))
    }

    #[inline]
    unsafe fn safe_write<T: Copy>(addr: u64, val: T) -> bool {
        let ptr = addr as usize;
        if ptr < 0x10000 || !is_readable(ptr, std::mem::size_of::<T>()) {
            return false;
        }
        std::ptr::write_unaligned(ptr as *mut T, val);
        true
    }

    unsafe fn read_cell_args(cell: *mut c_void, out: &mut [u64]) -> bool {
        if cell.is_null() {
            return false;
        }
        let Some(arr_ptr) = safe_read::<u64>(cell as u64) else {
            return false;
        };
        if arr_ptr < 0x10000 {
            return false;
        }
        for (i, slot) in out.iter_mut().enumerate() {
            let Some(v) = safe_read::<u64>(arr_ptr + (i as u64) * 8) else {
                return false;
            };
            *slot = v;
        }
        true
    }

    unsafe fn read_grid_bounds_inner(state: &BridgeState, home: u64, allow_empty: bool) -> Option<PhoneGrid> {
        let grid_field = home + state.grid_offset.load(Ordering::Acquire);
        let list = safe_read::<u64>(grid_field)?;
        if list == 0 {
            return None;
        }
        let storage = safe_read::<u64>(list + PHONE_LIST_STORAGE)?;
        if storage == 0 {
            return None;
        }
        let length = safe_read::<u32>(storage + PHONE_ARRAY_LENGTH)?;
        let room = safe_read::<u32>(storage + PHONE_ARRAY_ROOM)?;
        let count = safe_read::<u32>(list + PHONE_LIST_COUNT)?;
        let changes = safe_read::<u32>(list + PHONE_LIST_CHANGES)?;
        if (!allow_empty && count == 0)
            || count > room
            || room > PHONE_GRID_MAX_ITEMS
            || length < count
            || length > PHONE_GRID_MAX_ITEMS
        {
            return None;
        }
        Some(PhoneGrid {
            list,
            storage,
            count,
            changes,
            length,
            room,
            wrapper_class: 0,
            item_class: 0,
            template_item: 0,
            template_word: 0,
        })
    }

    unsafe fn read_grid_bounds(state: &BridgeState, home: u64) -> Option<PhoneGrid> {
        read_grid_bounds_inner(state, home, false)
    }

    /// Temporarily empties `home`'s visible app-icon list (`list.count = 0` + `RVA_PHONE_CLEARED_IMPL`)
    /// without disturbing the underlying GC array elements so our app screen renders on clean glass.
    unsafe fn hide_grid_for_app(state: &BridgeState, home: u64) -> bool {
        let Some(cleared_fn_addr) = state.fn_addr(RVA_PHONE_CLEARED_IMPL) else {
            return false;
        };
        let notify_cleared: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(cleared_fn_addr);
        if !state.take_ui_lock(true) {
            return false;
        }
        let ok = (|| -> bool {
            let Some(grid) = read_grid_bounds(state, home) else {
                return false;
            };
            state.saved_grid_count.store(grid.count, Ordering::Release);
            let grid_field = home + state.grid_offset.load(Ordering::Acquire);
            if !safe_write(grid.list + PHONE_LIST_COUNT, 0u32)
                || !safe_write(grid.list + PHONE_LIST_CHANGES, grid.changes.wrapping_add(1))
            {
                return false;
            }
            notify_cleared(grid_field as *mut c_void);
            true
        })();
        state.take_ui_lock(false);
        ok
    }

    /// Restores the app-icon grid saved by [`hide_grid_for_app`] when our app closes (`BACK [Ctrl]`).
    unsafe fn restore_grid_after_app(state: &BridgeState, home: u64) -> bool {
        let target_count = state.saved_grid_count.swap(0, Ordering::AcqRel);
        if target_count == 0 {
            return false;
        }
        let Some(appended_fn_addr) = state.fn_addr(RVA_PHONE_APPENDED_IMPL) else {
            return false;
        };
        let notify_appended: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(appended_fn_addr);
        if !state.take_ui_lock(true) {
            return false;
        }
        let ok = (|| -> bool {
            let Some(grid) = read_grid_bounds_inner(state, home, true) else {
                return false;
            };
            if grid.count != 0 || target_count > grid.length || target_count > grid.room {
                return false;
            }
            let grid_field = home + state.grid_offset.load(Ordering::Acquire);
            let mut changes = grid.changes;
            for c in 1..=target_count {
                changes = changes.wrapping_add(1);
                if !safe_write(grid.list + PHONE_LIST_COUNT, c)
                    || !safe_write(grid.list + PHONE_LIST_CHANGES, changes)
                {
                    return false;
                }
                notify_appended(grid_field as *mut c_void);
            }
            true
        })();
        state.take_ui_lock(false);
        ok
    }

    unsafe fn read_grid_with_template(state: &BridgeState, home: u64) -> Option<PhoneGrid> {
        let mut grid = read_grid_bounds(state, home)?;
        let mut have = false;
        for idx in (0..grid.count).rev() {
            let Some(wrapper) = safe_read::<u64>(grid.storage + PHONE_ARRAY_ELEMENTS + (idx as u64) * 8) else {
                continue;
            };
            if wrapper == 0 {
                continue;
            }
            let Some(w_class) = safe_read::<u64>(wrapper) else { continue; };
            let Some(w_type) = safe_read::<u32>(w_class + 0x18) else { continue; };
            if w_type != PHONE_CLASS_WRAPPER {
                continue;
            }
            let Some(w_flags) = safe_read::<u32>(w_class + 0x6C) else { continue; };
            if (w_flags & 0x405C) != 0 {
                continue;
            }
            let Some(item) = safe_read::<u64>(wrapper + PHONE_WRAPPER_ITEM) else { continue; };
            if item == 0 {
                continue;
            }
            let Some(i_class) = safe_read::<u64>(item) else { continue; };
            let Some(i_type) = safe_read::<u32>(i_class + 0x18) else { continue; };
            if i_type != PHONE_CLASS_GRID_ITEM {
                continue;
            }
            let Some(word) = safe_read::<u64>(wrapper + PHONE_WRAPPER_WORD) else { continue; };
            let Some(icon) = safe_read::<u64>(item + 8 + PHONE_ITEM_ICON) else { continue; };
            if !have || icon != 0 {
                have = true;
                grid.wrapper_class = w_class;
                grid.item_class = i_class;
                grid.template_item = item;
                grid.template_word = word;
                if icon != 0 {
                    return Some(grid);
                }
            }
        }
        if have { Some(grid) } else { None }
    }

    unsafe fn read_tile_fields(grid: &PhoneGrid, index: u32) -> Option<SavedTile> {
        if index >= grid.room || index >= grid.length {
            return None;
        }
        let wrapper = safe_read::<u64>(grid.storage + PHONE_ARRAY_ELEMENTS + (index as u64) * 8)?;
        if wrapper == 0 {
            return None;
        }
        let w_class = safe_read::<u64>(wrapper)?;
        if safe_read::<u32>(w_class + 0x18)? != PHONE_CLASS_WRAPPER {
            return None;
        }
        let item = safe_read::<u64>(wrapper + PHONE_WRAPPER_ITEM)?;
        if item == 0 {
            return None;
        }
        let i_class = safe_read::<u64>(item)?;
        if safe_read::<u32>(i_class + 0x18)? != PHONE_CLASS_GRID_ITEM {
            return None;
        }
        let f = item + 8;
        Some(SavedTile {
            id: safe_read::<u32>(f + PHONE_ITEM_ID)?,
            label: safe_read::<u32>(f + PHONE_ITEM_LABEL)?,
            icon: safe_read::<u64>(f + PHONE_ITEM_ICON)?,
            dot: safe_read::<u8>(f + PHONE_ITEM_DOT)?,
            enabled: safe_read::<u8>(f + PHONE_ITEM_ENABLED)?,
            pulse: safe_read::<u8>(f + PHONE_ITEM_PULSE)?,
            written: false,
            written_dot: 0,
        })
    }

    unsafe fn write_tile_fields(
        state: &BridgeState,
        grid: &PhoneGrid,
        index: u32,
        tile: &SavedTile,
        notify_direct: bool,
    ) -> bool {
        if index >= grid.room || index >= grid.length {
            return false;
        }
        let Some(wrapper) = safe_read::<u64>(grid.storage + PHONE_ARRAY_ELEMENTS + (index as u64) * 8) else {
            return false;
        };
        if wrapper == 0 {
            return false;
        }
        let Some(w_class) = safe_read::<u64>(wrapper) else { return false; };
        if safe_read::<u32>(w_class + 0x18) != Some(PHONE_CLASS_WRAPPER) {
            return false;
        }
        let Some(item) = safe_read::<u64>(wrapper + PHONE_WRAPPER_ITEM) else { return false; };
        if item == 0 {
            return false;
        }
        let Some(i_class) = safe_read::<u64>(item) else { return false; };
        if safe_read::<u32>(i_class + 0x18) != Some(PHONE_CLASS_GRID_ITEM) {
            return false;
        }
        let f = item + 8;
        if !safe_write(f + PHONE_ITEM_ID, tile.id)
            || !safe_write(f + PHONE_ITEM_LABEL, tile.label)
            || !safe_write(f + PHONE_ITEM_ICON, tile.icon)
            || !safe_write(f + PHONE_ITEM_DOT, tile.dot)
            || !safe_write(f + PHONE_ITEM_ENABLED, tile.enabled)
            || !safe_write(f + PHONE_ITEM_PULSE, tile.pulse)
        {
            return false;
        }
        for off in [
            PHONE_ITEM_ID,
            PHONE_ITEM_ICON,
            PHONE_ITEM_DOT,
            PHONE_ITEM_LABEL,
            PHONE_ITEM_ENABLED,
        ] {
            let ok = if notify_direct {
                state.notify_field_direct(f + off)
            } else {
                state.notify_field_locked(f + off)
            };
            if !ok {
                return false;
            }
        }
        true
    }

    unsafe fn vm_new_object(state: &BridgeState, klass: u64) -> Option<*mut c_void> {
        let fn_addr = state.fn_addr(RVA_PHONE_NEW)?;
        let f: unsafe extern "C" fn(*mut *mut c_void, *mut c_void) = std::mem::transmute(fn_addr);
        let mut out: *mut c_void = std::ptr::null_mut();
        f(&mut out, klass as *mut c_void);
        if out.is_null() { None } else { Some(out) }
    }

    unsafe fn vm_array_store(state: &BridgeState, array: u64, index: u32, value: *mut c_void) -> bool {
        let Some(fn_addr) = state.fn_addr(RVA_PHONE_ARRAY_STORE) else {
            return false;
        };
        let f: unsafe extern "C" fn(*mut c_void, u32, *mut c_void) = std::mem::transmute(fn_addr);
        f(array as *mut c_void, index, value);
        true
    }

    /// Writes a managed VM object reference to `field` and marks GTA VI's generational GC
    /// old-to-young card table (`0x0ABCE178` / `0x0ABCE1E8` / `0x0ABCE1F8`, verified at
    /// `0x143dfdc18..0x143dfdc65`) so minor GC cycles never leave dangling pointers.
    unsafe fn store_vm_reference(state: &BridgeState, field: u64, value: u64) -> bool {
        let Some(young_ptr) = state.fn_addr(RVA_PHONE_YOUNG_BASE) else {
            return false;
        };
        let Some(old_ptr) = state.fn_addr(RVA_PHONE_OLD_BASE) else {
            return false;
        };
        let Some(cards_ptr) = state.fn_addr(RVA_PHONE_CARDS) else {
            return false;
        };
        let Some(young) = safe_read::<u64>(young_ptr as u64) else {
            return false;
        };
        let Some(old) = safe_read::<u64>(old_ptr as u64) else {
            return false;
        };
        let Some(cards) = safe_read::<u64>(cards_ptr as u64) else {
            return false;
        };
        if young == 0 || old == 0 || cards == 0 {
            return false;
        }
        if !safe_write(field, value) {
            return false;
        }
        if value >= young
            && value.wrapping_sub(young) < 0x20_0000
            && field >= old
            && field.wrapping_sub(old) < 0x100_0000
        {
            let card_addr = cards.wrapping_add((field - old) >> 9);
            let _ = safe_write(card_addr, 1u8);
        }
        true
    }

    unsafe fn append_phone_tile(
        state: &BridgeState,
        home: u64,
        app: Option<RegisteredApp>,
        publish: bool,
        slot_index: u32,
    ) -> bool {
        let Some(grid) = read_grid_with_template(state, home) else {
            return false;
        };
        if publish {
            if grid.count >= grid.room || slot_index != grid.count {
                return false;
            }
        } else if slot_index < grid.count || slot_index >= grid.room {
            return false;
        }

        let Some(wrapper) = vm_new_object(state, grid.wrapper_class) else {
            return false;
        };
        let Some(grid) = read_grid_with_template(state, home) else {
            return false;
        };
        if !vm_array_store(state, grid.storage, slot_index, wrapper) {
            return false;
        }
        if !safe_write(grid.storage + PHONE_ARRAY_LENGTH, grid.length.max(slot_index + 1)) {
            return false;
        }

        let Some(item) = vm_new_object(state, grid.item_class) else {
            return false;
        };
        let Some(grid) = read_grid_with_template(state, home) else {
            return false;
        };
        let Some(live_wrapper) =
            safe_read::<u64>(grid.storage + PHONE_ARRAY_ELEMENTS + (slot_index as u64) * 8)
        else {
            return false;
        };
        if live_wrapper == 0 {
            return false;
        }

        let live_item = item as u64;
        // Copy template fields (0x20 bytes from template_item + 8)
        let mut tpl = [0u8; PHONE_ITEM_FIELDS_LEN];
        if !is_readable((grid.template_item + 8) as usize, PHONE_ITEM_FIELDS_LEN)
            || !is_readable((live_item + 8) as usize, PHONE_ITEM_FIELDS_LEN)
        {
            return false;
        }
        std::ptr::copy_nonoverlapping(
            (grid.template_item + 8) as *const u8,
            tpl.as_mut_ptr(),
            PHONE_ITEM_FIELDS_LEN,
        );
        std::ptr::copy_nonoverlapping(
            tpl.as_ptr(),
            (live_item + 8) as *mut u8,
            PHONE_ITEM_FIELDS_LEN,
        );

        let f = live_item + 8;
        if let Some(app) = app {
            let icon = if state.find_uploaded_icon(app.icon_key).is_some() {
                app.icon_key
            } else {
                STOCK_SETTINGS_ICON_KEY
            };
            if !safe_write(f + PHONE_ITEM_ID, app.app_id)
                || !safe_write(f + PHONE_ITEM_LABEL, app.label_hash)
                || !safe_write(f + PHONE_ITEM_ICON, icon)
                || !safe_write(f + PHONE_ITEM_DOT, 0u8)
                || !safe_write(f + PHONE_ITEM_ENABLED, 1u8)
                || !safe_write(f + PHONE_ITEM_PULSE, 0u8)
            {
                return false;
            }
        }
        if !store_vm_reference(state, live_wrapper + PHONE_WRAPPER_ITEM, live_item)
            || !safe_write(live_wrapper + PHONE_WRAPPER_WORD, grid.template_word)
        {
            return false;
        }

        if !publish {
            return true;
        }

        for off in [PHONE_ITEM_ID, PHONE_ITEM_ICON, PHONE_ITEM_DOT, PHONE_ITEM_LABEL] {
            if !state.notify_field_locked(f + off) {
                return false;
            }
        }

        let Some(fresh) = read_grid_bounds(state, home) else {
            return false;
        };
        if fresh.count != grid.count {
            return false;
        }
        let new_count = fresh.count + 1;
        let new_len = fresh.length.max(new_count);
        if !safe_write(fresh.storage + PHONE_ARRAY_LENGTH, new_len)
            || !safe_write(fresh.list + PHONE_LIST_COUNT, new_count)
            || !safe_write(fresh.list + PHONE_LIST_CHANGES, fresh.changes + 1)
        {
            return false;
        }
        state.notify_appended_locked(home + state.grid_offset.load(Ordering::Acquire))
    }

    unsafe fn flush_phone_apps(state: &BridgeState, home: u64) {
        if home == 0 {
            return;
        }
        let Some(grid) = read_grid_with_template(state, home) else {
            return;
        };

        let mut registered: Vec<RegisteredApp> = match state.apps.lock() {
            Ok(g) => g.clone(),
            Err(_) => return,
        };
        registered.sort_by_key(|a| (a.order, a.app_id));
        if registered.is_empty() {
            return;
        }

        let stock_count = grid.count;
        let mut faded_stock = 0u32;
        for i in 0..stock_count {
            if let Some(t) = read_tile_fields(&grid, i) {
                if t.enabled == 0 {
                    faded_stock += 1;
                }
            }
        }

        let plan = compute_page_plan(registered.len(), stock_count, grid.room, faded_stock, 0);
        if plan.visible_slots == 0 {
            return;
        }

        let mut landed = 0u32;
        let mut allocated = 0u32;
        for i in 0..plan.visible_slots {
            let app = registered[i as usize];
            let ok = append_phone_tile(state, home, Some(app), true, stock_count + i);
            trace_log(&format!(
                "tile append id={:#010x} slot={} icon={:#018x} ok={ok}",
                app.app_id,
                stock_count + i,
                app.icon_key
            ));
            if !ok {
                break;
            }
            landed = i + 1;
            allocated = i + 1;
        }

        // Pre-allocate remaining free slots inside the fill window so live page turns never allocate.
        if landed == plan.visible_slots && plan.alloc_slots > allocated {
            while allocated < plan.alloc_slots
                && append_phone_tile(state, home, None, false, stock_count + allocated)
            {
                allocated += 1;
            }
        }
        trace_log(&format!(
            "fill flushed: stock={stock_count} room={} landed={landed}/{} pages={}",
            grid.room, plan.visible_slots, plan.page_count
        ));

        if let Ok(mut apps) = state.apps.lock() {
            for app in apps.iter_mut() {
                app.added = false;
            }
            for item in registered.iter().take(landed as usize) {
                if let Some(dst) = apps.iter_mut().find(|a| a.app_id == item.app_id) {
                    dst.added = true;
                }
            }
        }
        if let Ok(mut pages) = state.pages.lock() {
            *pages = PaginationState {
                grid_filled: true,
                stock_count,
                allocated_slots: allocated,
                page_index: 0,
                page_count: plan.page_count,
                order_saved: false,
                stock_saved: [SavedTile::default(); 64],
                fill_slot_at: [0u32; 64],
            };
        }
    }

    unsafe fn restore_phone_focus(state: &BridgeState, home: u64, holds_lock: bool) {
        let focus = match state.focus.lock() {
            Ok(mut g) => std::mem::take(&mut *g),
            Err(_) => return,
        };
        if focus.app_id == 0 || home == 0 {
            return;
        }
        let notify = |field: u64| {
            if holds_lock {
                let _ = state.notify_field_direct(field);
            } else {
                let _ = state.notify_field_locked(field);
            }
        };
        let label_f = home + PHONE_FIELD_FOCUSED_LABEL;
        if safe_read::<u32>(label_f) == Some(focus.label_hash) && safe_write(label_f, focus.prev_label) {
            notify(label_f);
        }
        let narr_f = home + PHONE_FIELD_NARRATION_LABEL;
        if safe_read::<u32>(narr_f) == Some(focus.label_hash) && safe_write(narr_f, focus.prev_narration) {
            notify(narr_f);
        }
        let vis_f = home + PHONE_FIELD_SHOW_APP_NAME;
        if safe_read::<u8>(vis_f) == Some(1) && safe_write(vis_f, focus.prev_visible) {
            notify(vis_f);
        }
        let en_f = home + PHONE_FIELD_APP_ENABLED;
        if safe_read::<u8>(en_f) == Some(1) && safe_write(en_f, focus.prev_open) {
            notify(en_f);
        }
    }

    unsafe fn turn_phone_page(state: &BridgeState, home: u64, requested_page: u32) -> bool {
        let Some(cleared_fn_addr) = state.fn_addr(RVA_PHONE_CLEARED_IMPL) else {
            return false;
        };
        let Some(appended_fn_addr) = state.fn_addr(RVA_PHONE_APPENDED_IMPL) else {
            return false;
        };
        let notify_cleared: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(cleared_fn_addr);
        let notify_appended: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(appended_fn_addr);

        let mut pages = match state.pages.lock() {
            Ok(g) => g.clone(),
            Err(_) => return false,
        };
        if !pages.grid_filled || pages.page_count < 2 {
            return false;
        }
        let mut registered: Vec<RegisteredApp> = match state.apps.lock() {
            Ok(g) => g.clone(),
            Err(_) => return false,
        };
        registered.sort_by_key(|a| (a.order, a.app_id));

        let stock = pages.stock_count;
        let wrappers = stock + pages.allocated_slots;

        if !state.take_ui_lock(true) {
            return false;
        }
        let result = (|| -> bool {
            let Some(grid) = read_grid_bounds(state, home) else {
                return false;
            };
            if grid.length < wrappers || wrappers > grid.room || grid.count > wrappers {
                return false;
            }

            let mut faded = 0u32;
            for k in 0..stock.min(64) {
                let tile = if pages.order_saved {
                    pages.stock_saved[k as usize]
                } else if let Some(t) = read_tile_fields(&grid, k) {
                    t
                } else {
                    continue;
                };
                if tile.enabled == 0 {
                    faded += 1;
                }
            }
            let plan = compute_page_plan(registered.len(), stock, grid.room, faded, requested_page);
            let target_count = plan.first_slot + plan.visible_slots;
            if target_count == 0 || target_count > wrappers {
                return false;
            }

            let mut current = [0u64; 64];
            for i in 0..wrappers.min(64) {
                let Some(w) = safe_read::<u64>(grid.storage + PHONE_ARRAY_ELEMENTS + (i as u64) * 8) else {
                    return false;
                };
                if w == 0 {
                    return false;
                }
                current[i as usize] = w;
            }

            if plan.page_index > 0 && !pages.order_saved {
                for i in 0..stock.min(64) {
                    let Some(mut t) = read_tile_fields(&grid, i) else {
                        return false;
                    };
                    t.written_dot = t.dot;
                    t.written = false;
                    pages.stock_saved[i as usize] = t;
                }
                for i in 0..wrappers.min(64) {
                    pages.fill_slot_at[i as usize] = i;
                }
                pages.order_saved = true;
            }

            let mut pos = [wrappers; 64];
            if pages.order_saved {
                for i in 0..wrappers.min(64) {
                    let k = pages.fill_slot_at[i as usize];
                    if k >= wrappers || pos[k as usize] != wrappers {
                        return false;
                    }
                    pos[k as usize] = i;
                }
                // Preserve live notification dot changes on stock tiles while on Page 2+.
                for i in 0..wrappers.min(64) {
                    let k = pages.fill_slot_at[i as usize];
                    if k < stock && pages.stock_saved[k as usize].written {
                        if let Some(now) = read_tile_fields(&grid, i) {
                            if now.dot != pages.stock_saved[k as usize].written_dot {
                                pages.stock_saved[k as usize].dot = now.dot;
                                pages.stock_saved[k as usize].written_dot = now.dot;
                            }
                        }
                    }
                }
            }

            let mut from = [0u32; 64];
            for i in 0..wrappers.min(64) {
                from[i as usize] = i;
            }
            if plan.page_index > 0 {
                let is_faded = |k: u32| k < stock && pages.stock_saved[k as usize].enabled == 0;
                for i in 0..target_count {
                    if !is_faded(from[i as usize]) {
                        continue;
                    }
                    let mut pick = wrappers;
                    for pass in 0..2 {
                        if pick != wrappers {
                            break;
                        }
                        for j in target_count..wrappers {
                            if !is_faded(from[j as usize]) && (pass == 1 || from[j as usize] >= stock) {
                                pick = j;
                                break;
                            }
                        }
                    }
                    if pick != wrappers {
                        from.swap(i as usize, pick as usize);
                    }
                }
            }

            if pages.order_saved {
                for i in 0..wrappers.min(64) {
                    let want = current[pos[from[i as usize] as usize] as usize];
                    if current[i as usize] != want
                        && !vm_array_store(state, grid.storage, i, want as *mut c_void)
                    {
                        return false;
                    }
                    pages.fill_slot_at[i as usize] = from[i as usize];
                }
            }

            if plan.page_index == 0 && pages.order_saved {
                for k in 0..stock.min(64) {
                    if !pages.stock_saved[k as usize].written {
                        continue;
                    }
                    let tile = pages.stock_saved[k as usize];
                    if !write_tile_fields(state, &grid, k, &tile, true) {
                        return false;
                    }
                    pages.stock_saved[k as usize].written = false;
                }
                pages.order_saved = false;
            }

            for i in 0..plan.visible_slots {
                let app = registered[plan.start_app_index + (i as usize)];
                let icon = if state.find_uploaded_icon(app.icon_key).is_some() {
                    app.icon_key
                } else {
                    STOCK_SETTINGS_ICON_KEY
                };
                let tile = SavedTile {
                    id: app.app_id,
                    label: app.label_hash,
                    icon,
                    dot: 0,
                    enabled: 1,
                    pulse: 0,
                    written: true,
                    written_dot: 0,
                };
                let idx = plan.first_slot + i;
                if !write_tile_fields(state, &grid, idx, &tile, true) {
                    return false;
                }
                let k = from[idx as usize];
                if k < stock {
                    pages.stock_saved[k as usize].written = true;
                    pages.stock_saved[k as usize].written_dot = 0;
                }
            }

            let grid_field = home + state.grid_offset.load(Ordering::Acquire);
            let mut changes = grid.changes + 1;
            if !safe_write(grid.list + PHONE_LIST_COUNT, 0u32)
                || !safe_write(grid.list + PHONE_LIST_CHANGES, changes)
            {
                return false;
            }
            notify_cleared(grid_field as *mut c_void);
            for c in 1..=target_count {
                changes += 1;
                if !safe_write(grid.list + PHONE_LIST_COUNT, c)
                    || !safe_write(grid.list + PHONE_LIST_CHANGES, changes)
                {
                    return false;
                }
                notify_appended(grid_field as *mut c_void);
            }

            pages.page_index = plan.page_index;
            pages.page_count = plan.page_count;

            if let Ok(mut apps) = state.apps.lock() {
                for app in apps.iter_mut() {
                    app.added = false;
                }
                for i in 0..plan.visible_slots {
                    let target = registered[plan.start_app_index + (i as usize)];
                    if let Some(dst) = apps.iter_mut().find(|a| a.app_id == target.app_id) {
                        dst.added = true;
                    }
                }
            }
            if let Ok(mut guard) = state.pages.lock() {
                *guard = pages;
            }
            restore_phone_focus(state, home, true);
            true
        })();
        state.take_ui_lock(false);
        result
    }

    // -----------------------------------------------------------------------
    // Hook Detours
    // -----------------------------------------------------------------------

    unsafe extern "C" fn detour_text_lookup(
        table: *mut u64,
        hash: u32,
        exact: u8,
        table_found: *mut u64,
    ) -> *mut c_void {
        let custom = lookup_custom_text_entry(hash);
        if !custom.is_null() {
            if !table.is_null() && is_readable(table as usize, 8) {
                std::ptr::write_unaligned(table, TEXT_ANY_TABLE);
            }
            if !table_found.is_null() && is_readable(table_found as usize, 8) {
                std::ptr::write_unaligned(table_found, TEXT_ANY_TABLE);
            }
            return custom;
        }
        let tramp = TRAMP_TEXT_LOOKUP.load(Ordering::Acquire);
        if tramp == 0 {
            return std::ptr::null_mut();
        }
        let orig: unsafe extern "C" fn(*mut u64, u32, u8, *mut u64) -> *mut c_void =
            std::mem::transmute(tramp);
        orig(table, hash, exact, table_found)
    }

    unsafe extern "C" fn detour_asset_override(
        context: *mut c_void,
        data: *mut c_void,
        asset_key: u64,
        place: *mut c_void,
    ) -> *mut c_void {
        let state_ptr = ACTIVE_STATE.load(Ordering::Acquire);
        if !state_ptr.is_null() && !context.is_null() && !data.is_null() && !place.is_null() {
            let state = &*state_ptr;
            if let Some((icon, is_wallpaper)) = state.find_override_picture(asset_key) {
                if let (Some(store_pic_addr), Some(renderer), Some(flags)) = (
                    state.fn_addr(RVA_STORE_PICTURE),
                    safe_read::<u64>(context as u64 + 0x18),
                    safe_read::<u32>(data as u64 + 0x10),
                ) {
                    if renderer != 0 && is_readable(place as usize, 16) {
                        // `0x141a2ff17` reads `rect` with `vmovaps`, which requires 16-byte alignment.
                        let mut rect = AlignedRect([0.0f32; 4]);
                        std::ptr::copy_nonoverlapping(place as *const f32, rect.0.as_mut_ptr(), 4);
                        let store_pic: unsafe extern "C" fn(
                            *mut c_void,
                            u32,
                            u64,
                            u32,
                            *const f32,
                        ) -> *mut c_void = std::mem::transmute(store_pic_addr);
                        let res = store_pic(
                            renderer as *mut c_void,
                            flags,
                            icon.key,
                            icon.texture_hash,
                            rect.0.as_ptr(),
                        );
                        if is_wallpaper && !state.logged_wallpaper_override.swap(true, Ordering::AcqRel) {
                            trace_log(&format!(
                                "asset_override served app wallpaper: asset={asset_key:#018x} dict={:#018x} {}x{} res={:#x}",
                                icon.key, icon.width, icon.height, res as usize
                            ));
                        }
                        if !res.is_null() {
                            return res;
                        }
                    }
                }
            }
        }
        let tramp = TRAMP_ASSET_OVERRIDE.load(Ordering::Acquire);
        if tramp == 0 {
            return std::ptr::null_mut();
        }
        let orig: unsafe extern "C" fn(*mut c_void, *mut c_void, u64, *mut c_void) -> *mut c_void =
            std::mem::transmute(tramp);
        orig(context, data, asset_key, place)
    }

    unsafe extern "C" fn detour_picture_ready(reference: *const c_void) -> u8 {
        let state_ptr = ACTIVE_STATE.load(Ordering::Acquire);
        if !state_ptr.is_null() && !reference.is_null() {
            if let Some(key) = safe_read::<u64>(reference as u64 + 8) {
                if (&*state_ptr).find_override_picture(key).is_some() {
                    return 1;
                }
            }
        }
        let tramp = TRAMP_PICTURE_READY.load(Ordering::Acquire);
        if tramp == 0 {
            return 0;
        }
        let orig: unsafe extern "C" fn(*const c_void) -> u8 = std::mem::transmute(tramp);
        orig(reference)
    }

    unsafe extern "C" fn detour_picture_size(out_size: *mut f32, key: u64) {
        let state_ptr = ACTIVE_STATE.load(Ordering::Acquire);
        if !state_ptr.is_null() && !out_size.is_null() && is_readable(out_size as usize, 8) {
            if let Some((icon, _)) = (&*state_ptr).find_override_picture(key) {
                std::ptr::write_unaligned(out_size, icon.width as f32);
                std::ptr::write_unaligned(out_size.add(1), icon.height as f32);
                return;
            }
        }
        let tramp = TRAMP_PICTURE_SIZE.load(Ordering::Acquire);
        if tramp != 0 {
            let orig: unsafe extern "C" fn(*mut f32, u64) = std::mem::transmute(tramp);
            orig(out_size, key);
        }
    }

    unsafe extern "C" fn detour_register_object(cell: *mut c_void) {
        let mut args = [0u64; 2];
        let have_args = read_cell_args(cell, &mut args);
        let tramp = TRAMP_REGISTER_OBJECT.load(Ordering::Acquire);
        if tramp != 0 {
            let orig: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(tramp);
            orig(cell);
        }
        let state_ptr = ACTIVE_STATE.load(Ordering::Acquire);
        if state_ptr.is_null() || !have_args {
            return;
        }
        let state = &*state_ptr;
        let name = args[0] as u32;
        let object = args[1];
        if object == 0 || name != PHONE_NAME_HOME {
            return;
        }
        let Some(klass) = safe_read::<u64>(object) else { return; };
        if safe_read::<u32>(klass + 0x18) != Some(PHONE_CLASS_HOME) {
            return;
        }
        let home = object + 8;
        let prev = state.home.swap(home, Ordering::AcqRel);
        if prev != home {
            trace_log(&format!("home registered: home={home:#x}"));
            state.app_screen_open.store(false, Ordering::Release);
            state.open_app_tag.store(0, Ordering::Release);
            state.home_hidden_for_app.store(false, Ordering::Release);
            state.saved_grid_count.store(0, Ordering::Release);
            state.applied_wallpaper_key.store(0, Ordering::Release);
            state.desired_wallpaper_key.store(0, Ordering::Release);
            state.orig_wallpaper_key.store(0, Ordering::Release);
            state.pending_inputs_sync.store(0, Ordering::Release);
            state.pending_page_turn.store(0, Ordering::Release);
            state.accept_record.store(0, Ordering::Release);
            if let Ok(mut f) = state.focus.lock() {
                *f = FocusState::default();
            }
            if let Ok(mut p) = state.pages.lock() {
                *p = PaginationState::default();
            }
            if let Ok(mut apps) = state.apps.lock() {
                for a in apps.iter_mut() {
                    a.added = false;
                    a.pending_launches = 0;
                }
            }
        }
    }

    unsafe extern "C" fn detour_unregister_object(cell: *mut c_void) {
        let mut args = [0u64; 1];
        let have_args = read_cell_args(cell, &mut args);
        let tramp = TRAMP_UNREGISTER_OBJECT.load(Ordering::Acquire);
        if tramp != 0 {
            let orig: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(tramp);
            orig(cell);
        }
        let state_ptr = ACTIVE_STATE.load(Ordering::Acquire);
        if state_ptr.is_null() || !have_args || args[0] == 0 {
            return;
        }
        let state = &*state_ptr;
        let home = state.home.load(Ordering::Acquire);
        if home == 0 || args[0] != home - 8 {
            return;
        }
        trace_log(&format!("home unregistered: home={home:#x}"));
        state.home.store(0, Ordering::Release);
        state.fill_active.store(false, Ordering::Release);
        state.app_screen_open.store(false, Ordering::Release);
        state.open_app_tag.store(0, Ordering::Release);
        state.home_hidden_for_app.store(false, Ordering::Release);
        state.saved_grid_count.store(0, Ordering::Release);
        state.applied_wallpaper_key.store(0, Ordering::Release);
        state.desired_wallpaper_key.store(0, Ordering::Release);
        state.orig_wallpaper_key.store(0, Ordering::Release);
        state.pending_inputs_sync.store(0, Ordering::Release);
        state.pending_page_turn.store(0, Ordering::Release);
        state.accept_record.store(0, Ordering::Release);
        if let Ok(mut f) = state.focus.lock() {
            *f = FocusState::default();
        }
        if let Ok(mut p) = state.pages.lock() {
            *p = PaginationState::default();
        }
        if let Ok(mut apps) = state.apps.lock() {
            for a in apps.iter_mut() {
                a.added = false;
                a.pending_launches = 0;
            }
        }
    }

    unsafe extern "C" fn detour_notify_field(cell: *mut c_void) {
        let mut args = [0u64; 1];
        let have_args = read_cell_args(cell, &mut args);
        let tramp = TRAMP_NOTIFY_FIELD.load(Ordering::Acquire);
        if tramp != 0 {
            let orig: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(tramp);
            orig(cell);
        }
        let state_ptr = ACTIVE_STATE.load(Ordering::Acquire);
        if state_ptr.is_null() || !have_args {
            return;
        }
        let state = &*state_ptr;
        let field = args[0];
        let home = state.home.load(Ordering::Acquire);
        if home == 0 {
            return;
        }

        // While one of our mod apps is open on Lucia's phone glass, keep `_enableInputs` at 0,
        // `_showAppName` at 0 (no floating bottom pill), and `_wallpaperTiledTextureId` locked
        // to our live app screen texture.
        if state.app_screen_open.load(Ordering::Acquire) {
            if field == home + PHONE_FIELD_ENABLE_INPUTS {
                if safe_read::<u8>(field) == Some(1) && safe_write(field, 0u8) {
                    let _ = state.notify_field_locked(field);
                }
            } else if field == home + PHONE_FIELD_SHOW_APP_NAME {
                if safe_read::<u8>(field) != Some(0) && safe_write(field, 0u8) {
                    let _ = state.notify_field_locked(field);
                }
            } else if field == home + PHONE_FIELD_WALLPAPER {
                let desired = state.desired_wallpaper_key.load(Ordering::Acquire);
                if desired != 0 {
                    if let Some(cur) = safe_read::<u64>(field) {
                        if cur != desired {
                            if cur != 0 && !(APP_WALLPAPER_KEY_BASE..=APP_WALLPAPER_KEY_MAX).contains(&cur) {
                                state.orig_wallpaper_key.store(cur, Ordering::Release);
                            }
                            if safe_write(field, desired) {
                                let _ = state.notify_field_locked(field);
                            }
                        }
                    }
                }
            }
            return;
        }

        // While one of our custom tiles is focused on the home grid, keep our pill label intact.
        let focus = match state.focus.lock() {
            Ok(g) => *g,
            Err(_) => return,
        };
        if focus.app_id == 0 {
            return;
        }
        if field == home + PHONE_FIELD_FOCUSED_LABEL || field == home + PHONE_FIELD_NARRATION_LABEL {
            if let Some(cur) = safe_read::<u32>(field) {
                if cur != focus.label_hash && safe_write(field, focus.label_hash) {
                    if let Ok(mut g) = state.focus.lock() {
                        if g.app_id == focus.app_id {
                            if field == home + PHONE_FIELD_FOCUSED_LABEL {
                                g.prev_label = cur;
                            } else {
                                g.prev_narration = cur;
                            }
                        }
                    }
                    let _ = state.notify_field_locked(field);
                }
            }
        } else if field == home + PHONE_FIELD_SHOW_APP_NAME || field == home + PHONE_FIELD_APP_ENABLED {
            if let Some(cur) = safe_read::<u8>(field) {
                if cur != 1 && safe_write(field, 1u8) {
                    if let Ok(mut g) = state.focus.lock() {
                        if g.app_id == focus.app_id {
                            if field == home + PHONE_FIELD_SHOW_APP_NAME {
                                g.prev_visible = cur;
                            } else {
                                g.prev_open = cur;
                            }
                        }
                    }
                    let _ = state.notify_field_locked(field);
                }
            }
        }
    }

    unsafe fn probe_grid_field(field: u64) -> bool {
        let Some(list) = safe_read::<u64>(field) else { return false; };
        if list == 0 || (list & 7) != 0 {
            return false;
        }
        let Some(storage) = safe_read::<u64>(list + PHONE_LIST_STORAGE) else { return false; };
        if storage == 0 || (storage & 7) != 0 {
            return false;
        }
        let Some(count) = safe_read::<u32>(list + PHONE_LIST_COUNT) else { return false; };
        let Some(length) = safe_read::<u32>(storage + PHONE_ARRAY_LENGTH) else { return false; };
        let Some(room) = safe_read::<u32>(storage + PHONE_ARRAY_ROOM) else { return false; };
        let Some(stride) = safe_read::<u32>(storage + 0x10) else { return false; };
        let Some(klass) = safe_read::<u64>(storage + 0x20) else { return false; };
        let Some(kind) = safe_read::<u32>(klass + 0x18) else { return false; };
        stride == 8 && kind == PHONE_CLASS_WRAPPER && count <= length && length <= room && room <= PHONE_GRID_MAX_ITEMS
    }

    unsafe extern "C" fn detour_notify_cleared(cell: *mut c_void) {
        let mut args = [0u64; 1];
        let have_args = read_cell_args(cell, &mut args);
        let tramp = TRAMP_NOTIFY_CLEARED.load(Ordering::Acquire);
        if tramp != 0 {
            let orig: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(tramp);
            orig(cell);
        }
        let state_ptr = ACTIVE_STATE.load(Ordering::Acquire);
        if state_ptr.is_null() || !have_args {
            return;
        }
        let state = &*state_ptr;
        let field = args[0];
        let home = state.home.load(Ordering::Acquire);
        if home == 0 {
            return;
        }
        let offset = field.saturating_sub(home);
        if offset != PHONE_FIELD_GRID && offset != PHONE_FIELD_GRID_ALT {
            return;
        }
        if offset != state.grid_offset.load(Ordering::Acquire) {
            if !probe_grid_field(field) {
                return;
            }
            state.grid_offset.store(offset, Ordering::Release);
        }

        trace_log(&format!("grid cleared: field={field:#x} offset={offset:#x}"));
        state.fill_active.store(true, Ordering::Release);
        restore_phone_focus(state, home, false);
        state.accept_record.store(0, Ordering::Release);
        if let Ok(mut p) = state.pages.lock() {
            *p = PaginationState::default();
        }
        if let Ok(mut apps) = state.apps.lock() {
            for a in apps.iter_mut() {
                a.added = false;
                a.pending_launches = 0;
            }
        }
    }

    unsafe extern "C" fn detour_create_text(cell: *mut c_void) {
        let mut args = [0u64; 3];
        let have_args = read_cell_args(cell, &mut args);
        let tramp = TRAMP_CREATE_TEXT.load(Ordering::Acquire);
        if tramp != 0 {
            let orig: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(tramp);
            orig(cell);
        }
        let state_ptr = ACTIVE_STATE.load(Ordering::Acquire);
        if state_ptr.is_null() || !have_args {
            return;
        }
        let state = &*state_ptr;
        if !state.fill_active.load(Ordering::Acquire) {
            return;
        }
        let matched_hash = args
            .iter()
            .map(|&a| a as u32)
            .find(|h| PHONE_TEXT_CARD_COUNTS.contains(h));
        let Some(card_hash) = matched_hash else {
            return;
        };
        state.fill_active.store(false, Ordering::Release);
        let home = state.home.load(Ordering::Acquire);
        trace_log(&format!("fill end: card_hash={card_hash:#010x} home={home:#x}"));
        if home != 0 {
            flush_phone_apps(state, home);
        }
    }

    unsafe extern "C" fn detour_phone_peek(cell: *mut c_void) {
        let state_ptr = ACTIVE_STATE.load(Ordering::Acquire);
        let mut args = [0u64; 2];
        let mut record_ptr = 0u64;
        let mut result_ptr = 0u64;
        if !state_ptr.is_null()
            && read_cell_args(cell, &mut args)
            && (args[0] as u32) == PHONE_EVENT_CHANNEL
            && args[1] != 0
        {
            record_ptr = args[1];
            result_ptr = safe_read::<u64>(cell as u64 + 8).unwrap_or(0);
        }

        let tramp = TRAMP_PHONE_PEEK.load(Ordering::Acquire);
        if tramp != 0 {
            let orig: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(tramp);
            orig(cell);
        }

        if state_ptr.is_null() || record_ptr == 0 || result_ptr == 0 {
            return;
        }
        let state = &*state_ptr;
        let home = state.home.load(Ordering::Acquire);
        if home == 0 {
            return;
        }

        // Drain deferred `_enableInputs` sync and page turns EXCLUSIVELY here on the
        // `cellphone` script thread so every GC handle notification runs in the exact right arena.
        let cur_frame = state.get_frame_count();
        match state.pending_inputs_sync.load(Ordering::Acquire) {
            1 => {
                state.pending_inputs_sync.store(0, Ordering::Release);
                if safe_write(home + PHONE_FIELD_ENABLE_INPUTS, 0u8) {
                    let _ = state.notify_field_locked(home + PHONE_FIELD_ENABLE_INPUTS);
                }
            }
            2 => {
                let target_f = state.re_enable_inputs_at_frame.load(Ordering::Acquire);
                if cur_frame >= target_f {
                    state.pending_inputs_sync.store(0, Ordering::Release);
                    if safe_write(home + PHONE_FIELD_ENABLE_INPUTS, 1u8) {
                        let _ = state.notify_field_locked(home + PHONE_FIELD_ENABLE_INPUTS);
                    }
                }
            }
            _ => {}
        }
        let req_page = state.pending_page_turn.swap(0, Ordering::AcqRel);
        if req_page > 0 && !state.app_screen_open.load(Ordering::Acquire) {
            let next_page = req_page - 1;
            let ok = turn_phone_page(state, home, next_page);
            trace_log(&format!("page turn -> page {} ok={ok}", next_page + 1));
        }

        // Sync our live Noesis `IMG_Wallpaper` (`home + 0x50`) app screen and home-icon/pill
        // hiding exclusively here on the `cellphone` script thread.
        let is_open = state.app_screen_open.load(Ordering::Acquire);
        if is_open {
            if !state.home_hidden_for_app.swap(true, Ordering::AcqRel) {
                let cur_wp = safe_read::<u64>(home + PHONE_FIELD_WALLPAPER).unwrap_or(0);
                if cur_wp != 0 && !(APP_WALLPAPER_KEY_BASE..=APP_WALLPAPER_KEY_MAX).contains(&cur_wp) {
                    state.orig_wallpaper_key.store(cur_wp, Ordering::Release);
                }
                if !state.logged_home_dump.swap(true, Ordering::AcqRel) {
                    let mut hex = String::new();
                    for off in (0x58u64..0xA0u64).step_by(4) {
                        let v = safe_read::<u32>(home + off).unwrap_or(0);
                        hex.push_str(&format!("{off:#04x}={v:#010x} "));
                    }
                    trace_log(&format!("home fields +0x58..0xA0: {hex}"));
                }
                let hidden = hide_grid_for_app(state, home);
                if safe_write(home + PHONE_FIELD_SHOW_APP_NAME, 0u8) {
                    let _ = state.notify_field_locked(home + PHONE_FIELD_SHOW_APP_NAME);
                }
                trace_log(&format!(
                    "app glass enter: hidden_icons={hidden} orig_wp={cur_wp:#018x}"
                ));
            }
            let desired = state.desired_wallpaper_key.load(Ordering::Acquire);
            if desired != 0
                && desired != state.applied_wallpaper_key.load(Ordering::Acquire)
                && safe_write(home + PHONE_FIELD_WALLPAPER, desired)
                && state.notify_field_locked(home + PHONE_FIELD_WALLPAPER)
            {
                state.applied_wallpaper_key.store(desired, Ordering::Release);
                if !state.logged_wallpaper_apply.swap(true, Ordering::AcqRel) {
                    trace_log(&format!("wallpaper applied for app: key={desired:#018x}"));
                }
            }
        } else if state.home_hidden_for_app.swap(false, Ordering::AcqRel) {
            let orig_wp = state.orig_wallpaper_key.load(Ordering::Acquire);
            if orig_wp != 0 && safe_write(home + PHONE_FIELD_WALLPAPER, orig_wp) {
                let _ = state.notify_field_locked(home + PHONE_FIELD_WALLPAPER);
            }
            state.applied_wallpaper_key.store(0, Ordering::Release);
            state.desired_wallpaper_key.store(0, Ordering::Release);
            let restored = restore_grid_after_app(state, home);
            if let Ok(mut f) = state.focus.lock() {
                *f = FocusState::default();
            }
            trace_log(&format!(
                "app glass exit: restored_icons={restored} orig_wp={orig_wp:#018x}"
            ));
        }

        let Some(has_event) = safe_read::<u64>(result_ptr) else {
            return;
        };
        if has_event != 1 {
            state.accept_record.store(0, Ordering::Release);
            return;
        }

        let Some(ev_type) = safe_read::<u32>(record_ptr) else { return; };
        let Some(ev_index) = safe_read::<u32>(record_ptr + 4) else { return; };
        let Some(ev_param) = safe_read::<u32>(record_ptr + 8) else { return; };

        // Zero control overlap: while one of our mod apps is open over Lucia's phone screen,
        // swallow every home-grid event (the script still pops its queue entry cleanly).
        if state.app_screen_open.load(Ordering::Acquire) {
            let _ = safe_write(record_ptr, 0u32);
            return;
        }
        // Grace window after pressing BACK [Ctrl] inside a mod app so the same Ctrl keypress
        // returns cleanly to the phone home grid instead of putting Lucia's phone away.
        if ev_param == PHONE_EVENT_EXIT
            && cur_frame < state.exit_suppress_until_frame.load(Ordering::Acquire)
        {
            let _ = safe_write(record_ptr, 0u32);
            return;
        }

        let inputs = safe_read::<u8>(home + PHONE_FIELD_ENABLE_INPUTS).unwrap_or(0);
        if inputs != 1 && ev_type != 0 {
            trace_ignored(state, home, "inputs off", [ev_type, ev_index, ev_param]);
        }
        if inputs != 1 || ev_param == PHONE_EVENT_EXIT {
            state.accept_record.store(0, Ordering::Release);
            restore_phone_focus(state, home, false);
            return;
        }

        // Launch custom app on Select (`Space` / `A`)
        if ev_type == PHONE_EVENT_SELECT && ev_param == PHONE_EVENT_LAUNCH {
            let mut focus = match state.focus.lock() {
                Ok(g) => *g,
                Err(_) => return,
            };
            if focus.app_id == 0 {
                let showing: Vec<(u32, u8)> = state
                    .apps
                    .lock()
                    .map(|apps| apps.iter().filter(|a| a.added).map(|a| (a.app_id, a.handle)).collect())
                    .unwrap_or_default();
                let ids: Vec<u32> = showing.iter().map(|app| app.0).collect();
                let tile = tile_at(state, home, ev_index);
                if let Some(id) = app_on_tile(tile, &ids) {
                    trace_log(&format!("no tile was selected: opening the one at slot={ev_index}"));
                    focus.app_id = id;
                    focus.ns_tag = showing.iter().find(|app| app.0 == id).map_or(0, |app| app.1);
                }
            }
            if focus.app_id != 0 {
                let _ = safe_write(record_ptr, 0u32);
                let repeat = state.accept_record.load(Ordering::Acquire) == record_ptr
                    && state.accept_app_id.load(Ordering::Acquire) == focus.app_id
                    && state.accept_index.load(Ordering::Acquire) == ev_index;
                if !repeat {
                    state.accept_record.store(record_ptr, Ordering::Release);
                    state.accept_app_id.store(focus.app_id, Ordering::Release);
                    state.accept_index.store(ev_index, Ordering::Release);
                    if let Ok(mut apps) = state.apps.lock() {
                        if let Some(app) = apps.iter_mut().find(|a| a.app_id == focus.app_id && a.added) {
                            app.pending_launches = app.pending_launches.saturating_add(1);
                        }
                    }
                    // Immediately lock stock phone home inputs to prevent even 1 frame of overlap.
                    trace_log(&format!("launch app id={:#010x} ns_tag={}", focus.app_id, focus.ns_tag));
                    state.open_app_tag.store(focus.ns_tag, Ordering::Release);
                    state.app_screen_open.store(true, Ordering::Release);
                    if safe_write(home + PHONE_FIELD_ENABLE_INPUTS, 0u8) {
                        let _ = state.notify_field_locked(home + PHONE_FIELD_ENABLE_INPUTS);
                    }
                }
                return;
            }
            let on_our_page = state.pages.lock().is_ok_and(|pages| pages.page_index > 0);
            if on_our_page {
                trace_ignored(state, home, "no tile selected", [ev_type, ev_index, ev_param]);
            }
            state.accept_record.store(0, Ordering::Release);
            return;
        }

        if ev_type == 0 {
            return;
        }
        if ev_type != PHONE_EVENT_FOCUS && ev_type != PHONE_EVENT_FOCUS_LOST {
            return;
        }

        if ev_type == PHONE_EVENT_FOCUS_LOST {
            let matches_ours = state
                .focus
                .lock()
                .map(|g| g.app_id != 0 && g.slot == ev_index && g.app_id == ev_param)
                .unwrap_or(false);
            if matches_ours {
                restore_phone_focus(state, home, false);
            }
            return;
        }

        // PHONE_EVENT_FOCUS
        state.last_focused_slot.store(ev_index, Ordering::Release);
        restore_phone_focus(state, home, false);

        let matched = state
            .apps
            .lock()
            .ok()
            .and_then(|apps| apps.iter().find(|a| a.added && a.app_id == ev_param).copied());

        let Some(app) = matched else {
            if state.pages.lock().is_ok_and(|pages| pages.page_index > 0) {
                trace_ignored(state, home, "selected tile is not ours", [ev_type, ev_index, ev_param]);
            }
            return; // stock tile: let the stock phone script handle its pill normally
        };

        let label_f = home + PHONE_FIELD_FOCUSED_LABEL;
        let narr_f = home + PHONE_FIELD_NARRATION_LABEL;
        let vis_f = home + PHONE_FIELD_SHOW_APP_NAME;
        let en_f = home + PHONE_FIELD_APP_ENABLED;
        let (Some(prev_label), Some(prev_narr), Some(prev_vis), Some(prev_open)) = (
            safe_read::<u32>(label_f),
            safe_read::<u32>(narr_f),
            safe_read::<u8>(vis_f),
            safe_read::<u8>(en_f),
        ) else {
            return;
        };

        if let Ok(mut g) = state.focus.lock() {
            *g = FocusState {
                app_id: app.app_id,
                ns_tag: app.handle,
                slot: ev_index,
                label_hash: app.label_hash,
                prev_label,
                prev_narration: prev_narr,
                prev_visible: prev_vis,
                prev_open,
            };
        }

        if safe_write(label_f, app.label_hash)
            && safe_write(narr_f, app.label_hash)
            && safe_write(vis_f, 1u8)
            && safe_write(en_f, 1u8)
        {
            let _ = state.notify_field_locked(label_f);
            let _ = state.notify_field_locked(narr_f);
            let _ = state.notify_field_locked(vis_f);
            let _ = state.notify_field_locked(en_f);
            let _ = safe_write(record_ptr, 0u32);
        }
    }

    // -----------------------------------------------------------------------
    // C-ABI vtable methods
    // -----------------------------------------------------------------------

    unsafe extern "C" fn abi_register_app(this: *const SharedNativePhone, ns_tag: u8) -> u8 {
        let Some(ns) = tag_to_namespace(ns_tag) else {
            return 0;
        };
        let state = &*((*this).state_ptr as *const BridgeState);
        let app_id = app_id_for_namespace(ns);
        let label_hash = label_hash_for_namespace(ns);
        let icon_key = icon_key_for_namespace(ns);
        if let Ok(mut apps) = state.apps.lock() {
            if !apps.iter().any(|a| a.app_id == app_id) {
                apps.push(RegisteredApp {
                    handle: ns_tag,
                    app_id,
                    order: app_order_for_namespace(ns),
                    label_hash,
                    icon_key,
                    added: false,
                    pending_launches: 0,
                });
            }
            return u8::from(state.phone_hooks_ok.load(Ordering::Acquire));
        }
        0
    }

    unsafe extern "C" fn abi_register_custom_app(
        this: *const SharedNativePhone,
        name_utf8: *const c_char,
        icon_rgba_128x128: *const u8,
        accent_top_rgb: u32,
        accent_bottom_rgb: u32,
        order: u32,
    ) -> u8 {
        if name_utf8.is_null() {
            return 0;
        }
        let state = &*((*this).state_ptr as *const BridgeState);
        if !state.phone_hooks_ok.load(Ordering::Acquire) {
            return 0;
        }
        let Ok(name_str) = CStr::from_ptr(name_utf8).to_str() else {
            return 0;
        };
        let trimmed = name_str.trim();
        if trimmed.is_empty() {
            return 0;
        }
        let Some(handle) = allocate_custom_handle(&state.next_custom_handle) else {
            return 0;
        };
        let slot_idx = (handle - 1) as usize;
        let mut label_bytes = trimmed.as_bytes().to_vec();
        label_bytes.push(0);
        let leaked = Box::leak(label_bytes.into_boxed_slice());
        TEXT_ENTRIES[slot_idx]
            .text
            .store(leaked.as_mut_ptr(), Ordering::Release);

        let app_id = app_id_for_handle(handle);
        let label_hash = label_hash_for_handle(handle);
        let icon_key = icon_key_for_handle(handle);
        let tex_hash = joaat_lower(&format!("larp_sdk_app_{handle}_{trimmed}"));

        let pixels = if !icon_rgba_128x128.is_null() {
            let len = (ICON_SIZE as usize) * (ICON_SIZE as usize) * 4;
            std::slice::from_raw_parts(icon_rgba_128x128, len).to_vec()
        } else {
            let top = if accent_top_rgb == 0 { 0x38_BD_F8 } else { accent_top_rgb };
            let bot = if accent_bottom_rgb == 0 { 0x1D_4E_D8 } else { accent_bottom_rgb };
            render_custom_icon_circle_rgba(top, bot, ICON_SIZE as usize)
        };

        if let Ok(mut pending) = state.pending_custom_icons.lock() {
            pending.push(PendingCustomIcon {
                slot_idx,
                key: icon_key,
                tex_hash,
                pixels,
            });
        }
        if let Ok(mut apps) = state.apps.lock() {
            apps.push(RegisteredApp {
                handle,
                app_id,
                order: 100 + order,
                label_hash,
                icon_key,
                added: false,
                pending_launches: 0,
            });
            trace_log(&format!(
                "SDK custom app registered: handle={handle} name='{trimmed}' id={app_id:#010x}"
            ));
            return handle;
        }
        0
    }

    unsafe extern "C" fn abi_poll_launch(this: *const SharedNativePhone, handle: u8) -> u8 {
        if handle == 0 || (handle as usize) > MAX_PHONE_APPS {
            return 0;
        }
        let state = &*((*this).state_ptr as *const BridgeState);
        let target_id = app_id_for_handle(handle);
        if let Ok(mut apps) = state.apps.lock() {
            if let Some(app) = apps.iter_mut().find(|a| a.app_id == target_id) {
                if app.pending_launches > 0 {
                    app.pending_launches -= 1;
                    return 1;
                }
            }
        }
        0
    }

    unsafe extern "C" fn abi_set_app_open(this: *const SharedNativePhone, ns_tag: u8, open: u8) {
        let state = &*((*this).state_ptr as *const BridgeState);
        if open != 0 {
            if state.home.load(Ordering::Acquire) == 0 || !claim_phone_owner(&state.open_app_tag, ns_tag) {
                return;
            }
            let was_open = state.app_screen_open.swap(true, Ordering::AcqRel);
            if !was_open {
                state.pending_inputs_sync.store(1, Ordering::Release);
            }
        } else {
            // Transition-only: NEVER touch `_enableInputs` unless THIS mod actually owned the open app.
            if state
                .open_app_tag
                .compare_exchange(ns_tag, 0, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                let cur_f = state.get_frame_count();
                state.app_screen_open.store(false, Ordering::Release);
                state.accept_record.store(0, Ordering::Release);
                // Suppress PHONE_EVENT_EXIT briefly so pressing BACK [Ctrl] returns to home grid
                // rather than putting Lucia's phone away.
                state.exit_suppress_until_frame.store(cur_f.saturating_add(18), Ordering::Release);
                state.re_enable_inputs_at_frame.store(cur_f.saturating_add(8), Ordering::Release);
                state.pending_inputs_sync.store(2, Ordering::Release);
            }
        }
    }

    unsafe extern "C" fn abi_upload_app_screen(
        this: *const SharedNativePhone,
        ns_tag: u8,
        rgba_ptr: *const u8,
        width: u32,
        height: u32,
    ) -> u8 {
        if rgba_ptr.is_null() || width == 0 || height == 0 {
            return 0;
        }
        let state = &*((*this).state_ptr as *const BridgeState);
        let cur_owner = state.open_app_tag.load(Ordering::Acquire);
        if cur_owner != 0 && cur_owner != ns_tag {
            return 0;
        }
        let len = (width as usize).saturating_mul(height as usize).saturating_mul(4);
        let slice = std::slice::from_raw_parts(rgba_ptr, len);
        u8::from(state.upload_app_screen_rgba(slice, width, height))
    }

    unsafe fn cstr_to_string(ptr: *const c_char) -> String {
        if ptr.is_null() {
            return String::new();
        }
        CStr::from_ptr(ptr).to_string_lossy().into_owned()
    }

    unsafe extern "C" fn abi_render_list_screen(
        this: *const SharedNativePhone,
        handle: u8,
        desc: *const LarpPhoneListC,
    ) -> u8 {
        if handle == 0 || desc.is_null() {
            return 0;
        }
        let state = &*((*this).state_ptr as *const BridgeState);
        let cur_owner = state.open_app_tag.load(Ordering::Acquire);
        if cur_owner != 0 && cur_owner != handle {
            return 0;
        }
        let d = &*desc;
        let style = CustomAppStyle {
            app_name: cstr_to_string(d.title),
            accent_top: if d.accent_top_rgb == 0 { 0x38_BD_F8 } else { d.accent_top_rgb },
            accent_bottom: if d.accent_bottom_rgb == 0 { 0x1D_4E_D8 } else { d.accent_bottom_rgb },
            bright_splash: false,
            splash_word_a: String::new(),
            splash_word_b: String::new(),
            splash_tagline: String::new(),
            show_bank_balance: d.show_bank != 0,
        };
        let mut tabs = Vec::new();
        if !d.tabs.is_null() && d.tab_count > 0 {
            let tab_ptrs = std::slice::from_raw_parts(d.tabs, (d.tab_count as usize).min(8));
            for &tp in tab_ptrs {
                tabs.push(cstr_to_string(tp));
            }
        }
        let mut rows = Vec::new();
        if !d.rows.is_null() && d.row_count > 0 {
            let raw_rows = std::slice::from_raw_parts(d.rows, (d.row_count as usize).min(256));
            for r in raw_rows {
                rows.push(PhoneRow {
                    title: cstr_to_string(r.title),
                    subtitle: cstr_to_string(r.subtitle),
                    badge: cstr_to_string(r.badge),
                    enabled: r.enabled != 0,
                });
            }
        }
        let Ok(mut surf_slot) = state.sdk_surface.lock() else {
            return 0;
        };
        if surf_slot.is_none() {
            *surf_slot = OffscreenSurface::new_surface();
        }
        let Some(surface) = surf_slot.as_mut() else {
            return 0;
        };
        let rgba = surface.render_custom_list(
            &style,
            d.bank_balance,
            &tabs,
            d.active_tab as usize,
            &rows,
            d.selected_index as usize,
        );
        u8::from(state.upload_app_screen_rgba(rgba, PHONE_W as u32, PHONE_H as u32))
    }

    unsafe extern "C" fn abi_render_splash_screen(
        this: *const SharedNativePhone,
        handle: u8,
        desc: *const LarpPhoneSplashC,
    ) -> u8 {
        if handle == 0 || desc.is_null() {
            return 0;
        }
        let state = &*((*this).state_ptr as *const BridgeState);
        let cur_owner = state.open_app_tag.load(Ordering::Acquire);
        if cur_owner != 0 && cur_owner != handle {
            return 0;
        }
        let d = &*desc;
        let style = CustomAppStyle {
            app_name: String::new(),
            accent_top: if d.accent_top_rgb == 0 { 0x38_BD_F8 } else { d.accent_top_rgb },
            accent_bottom: if d.accent_bottom_rgb == 0 { 0x1D_4E_D8 } else { d.accent_bottom_rgb },
            bright_splash: d.bright_splash != 0,
            splash_word_a: cstr_to_string(d.word_a),
            splash_word_b: cstr_to_string(d.word_b),
            splash_tagline: cstr_to_string(d.tagline),
            show_bank_balance: false,
        };
        let Ok(mut surf_slot) = state.sdk_surface.lock() else {
            return 0;
        };
        if surf_slot.is_none() {
            *surf_slot = OffscreenSurface::new_surface();
        }
        let Some(surface) = surf_slot.as_mut() else {
            return 0;
        };
        let rgba = surface.render_custom_splash(&style);
        u8::from(state.upload_app_screen_rgba(rgba, PHONE_W as u32, PHONE_H as u32))
    }

    unsafe extern "C" fn abi_poll_input(this: *const SharedNativePhone, handle: u8) -> u32 {
        if handle == 0 {
            return 0;
        }
        let state = &*((*this).state_ptr as *const BridgeState);
        if !state.app_screen_open.load(Ordering::Acquire)
            || state.open_app_tag.load(Ordering::Acquire) != handle
        {
            return 0;
        }
        let Ok(mut tracker) = state.sdk_input.lock() else {
            return 0;
        };
        let snap = tracker.sample(sample_live_key_mask());
        let mut mask = 0u32;
        if snap.edge(KeyCode::Up).just_pressed || snap.edge(KeyCode::PadUp).just_pressed {
            mask |= LARP_PHONE_INPUT_UP;
        }
        if snap.edge(KeyCode::Down).just_pressed || snap.edge(KeyCode::PadDown).just_pressed {
            mask |= LARP_PHONE_INPUT_DOWN;
        }
        if snap.edge(KeyCode::Left).just_pressed || snap.edge(KeyCode::PadLeft).just_pressed {
            mask |= LARP_PHONE_INPUT_LEFT | LARP_PHONE_INPUT_TAB_PREV;
        }
        if snap.edge(KeyCode::Right).just_pressed || snap.edge(KeyCode::PadRight).just_pressed {
            mask |= LARP_PHONE_INPUT_RIGHT | LARP_PHONE_INPUT_TAB_NEXT;
        }
        if snap.edge(KeyCode::Space).just_pressed
            || snap.edge(KeyCode::Enter).just_pressed
            || snap.edge(KeyCode::PadConfirmA).just_pressed
        {
            mask |= LARP_PHONE_INPUT_SELECT;
        }
        if snap.edge(KeyCode::Back).just_pressed || snap.edge(KeyCode::PadCancelB).just_pressed {
            mask |= LARP_PHONE_INPUT_BACK;
        }
        mask
    }

    unsafe extern "C" fn abi_is_phone_open(this: *const SharedNativePhone) -> u8 {
        let state = &*((*this).state_ptr as *const BridgeState);
        u8::from(state.home.load(Ordering::Acquire) != 0)
    }

    unsafe extern "C" fn abi_is_app_open(this: *const SharedNativePhone) -> u8 {
        let state = &*((*this).state_ptr as *const BridgeState);
        let tag = state.open_app_tag.load(Ordering::Acquire);
        if tag == 0 || !state.app_screen_open.load(Ordering::Acquire) {
            return 0;
        }
        // Existing DLLs check for nonzero. The high bit distinguishes an owner from
        // the boolean true returned by the previous bridge.
        0x80 | tag
    }

    unsafe extern "C" fn abi_tick(
        this: *const SharedNativePhone,
        tick_number: u64,
        up_held: u8,
        down_held: u8,
    ) {
        let state = &*((*this).state_ptr as *const BridgeState);
        if tick_number != 0 && state.last_tick_number.swap(tick_number, Ordering::AcqRel) == tick_number {
            return;
        }
        state.ensure_icons_uploaded();
        state.drain_pending_custom_icons();
        state.drain_retired_textures();

        let home = state.home.load(Ordering::Acquire);
        if home == 0 || state.app_screen_open.load(Ordering::Acquire) {
            if let Ok(mut nav) = state.nav.lock() {
                nav.armed_dir = 0;
                nav.release_countdown = 0;
                nav.prev_up = up_held != 0;
                nav.prev_down = down_held != 0;
            }
            return;
        }

        let (page_index, page_count, filled) = match state.pages.lock() {
            Ok(p) => (p.page_index, p.page_count, p.grid_filled),
            Err(_) => return,
        };
        if !filled || page_count < 2 {
            return;
        }
        let Some(grid) = read_grid_bounds(state, home) else {
            return;
        };
        let slot = state.last_focused_slot.load(Ordering::Acquire);
        let up = up_held != 0;
        let down = down_held != 0;

        let mut trigger_page: Option<u32> = None;
        if let Ok(mut nav) = state.nav.lock() {
            let down_edge = down && !nav.prev_down;
            let up_edge = up && !nav.prev_up;

            if down_edge && slot < grid.count {
                let bottom_row = slot / PHONE_GRID_COLUMNS == (grid.count - 1) / PHONE_GRID_COLUMNS;
                if bottom_row && page_index + 1 < page_count {
                    nav.armed_dir = 1;
                    nav.armed_slot = slot;
                    nav.release_countdown = 0;
                }
            } else if up_edge && slot < grid.count {
                let top_row = slot < PHONE_GRID_COLUMNS;
                if top_row && page_index > 0 {
                    nav.armed_dir = -1;
                    nav.armed_slot = slot;
                    nav.release_countdown = 0;
                }
            }

            // Cancel if focus moved away before key release.
            if nav.armed_dir != 0 && slot != nav.armed_slot {
                nav.armed_dir = 0;
                nav.release_countdown = 0;
            }

            if nav.armed_dir == 1 && !down {
                nav.release_countdown += 1;
                if nav.release_countdown >= 5 {
                    trigger_page = Some(page_index + 1);
                    nav.armed_dir = 0;
                    nav.release_countdown = 0;
                }
            } else if nav.armed_dir == -1 && !up {
                nav.release_countdown += 1;
                if nav.release_countdown >= 5 {
                    trigger_page = Some(page_index.saturating_sub(1));
                    nav.armed_dir = 0;
                    nav.release_countdown = 0;
                }
            }

            nav.prev_up = up;
            nav.prev_down = down;
        }

        if let Some(next_page) = trigger_page {
            // Queue page turn for the `cellphone` script thread (`detour_phone_peek`).
            state.pending_page_turn.store(next_page + 1, Ordering::Release);
        }
    }

    unsafe extern "C" fn abi_status_summary(
        this: *const SharedNativePhone,
        out_buf: *mut u8,
        out_len: usize,
    ) -> usize {
        let state = &*((*this).state_ptr as *const BridgeState);
        let app_count = state.apps.lock().map(|g| g.len()).unwrap_or(0);
        let msg = format!(
            "text={} pic={} phone={} peek={} apps={}",
            state.text_hook_ok.load(Ordering::Acquire),
            state.picture_hooks_ok.load(Ordering::Acquire),
            state.phone_hooks_ok.load(Ordering::Acquire),
            state.peek_hook_ok.load(Ordering::Acquire),
            app_count
        );
        let bytes = msg.as_bytes();
        let n = bytes.len().min(out_len);
        if !out_buf.is_null() && n > 0 {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf, n);
        }
        n
    }

    pub(super) fn create_bridge(image_base: usize, image_size: usize) -> SharedNativePhone {
        let state = Box::into_raw(Box::new(BridgeState::new(image_base, image_size)));
        SharedNativePhone {
            magic: NATIVE_PHONE_MAGIC,
            register_app_fn: abi_register_app,
            poll_launch_fn: abi_poll_launch,
            set_app_open_fn: abi_set_app_open,
            is_phone_open_fn: abi_is_phone_open,
            is_app_open_fn: abi_is_app_open,
            tick_fn: abi_tick,
            status_summary_fn: abi_status_summary,
            upload_app_screen_fn: abi_upload_app_screen,
            register_custom_app_fn: abi_register_custom_app,
            render_list_screen_fn: abi_render_list_screen,
            render_splash_screen_fn: abi_render_splash_screen,
            poll_input_fn: abi_poll_input,
            state_ptr: state as *mut c_void,
        }
    }

    pub(super) fn activate_owner(bridge: *mut SharedNativePhone) {
        unsafe {
            let state = (*bridge).state_ptr as *mut BridgeState;
            ACTIVE_STATE.store(state, Ordering::Release);
            (*state).install_all_hooks();
            trace_log(&format!(
                "hooks installed: text={} pic={} phone={} peek={}",
                (*state).text_hook_ok.load(Ordering::Acquire),
                (*state).picture_hooks_ok.load(Ordering::Acquire),
                (*state).phone_hooks_ok.load(Ordering::Acquire),
                (*state).peek_hook_ok.load(Ordering::Acquire),
            ));
        }
    }
}

#[cfg(not(windows))]
#[allow(unsafe_op_in_unsafe_fn)]
mod platform {
    use super::*;

    pub(super) struct InitMutexGuard;
    pub(super) fn acquire_init_mutex() -> InitMutexGuard {
        InitMutexGuard
    }

    unsafe extern "C" fn stub_register(_this: *const SharedNativePhone, _tag: u8) -> u8 {
        1
    }
    unsafe extern "C" fn stub_poll(_this: *const SharedNativePhone, _tag: u8) -> u8 {
        0
    }
    unsafe extern "C" fn stub_set_open(_this: *const SharedNativePhone, _tag: u8, _open: u8) {}
    unsafe extern "C" fn stub_is_open(_this: *const SharedNativePhone) -> u8 {
        0
    }
    unsafe extern "C" fn stub_tick(_this: *const SharedNativePhone, _tick: u64, _up: u8, _down: u8) {}
    unsafe extern "C" fn stub_status(
        _this: *const SharedNativePhone,
        out_buf: *mut u8,
        out_len: usize,
    ) -> usize {
        let msg = b"stub";
        let n = msg.len().min(out_len);
        if !out_buf.is_null() && n > 0 {
            std::ptr::copy_nonoverlapping(msg.as_ptr(), out_buf, n);
        }
        n
    }

    unsafe extern "C" fn stub_upload(
        _this: *const SharedNativePhone,
        _tag: u8,
        _rgba: *const u8,
        _w: u32,
        _h: u32,
    ) -> u8 {
        1
    }

    unsafe extern "C" fn stub_register_custom(
        _this: *const SharedNativePhone,
        _name: *const c_char,
        _icon: *const u8,
        _top: u32,
        _bot: u32,
        _order: u32,
    ) -> u8 {
        6
    }

    unsafe extern "C" fn stub_render_list(
        _this: *const SharedNativePhone,
        _handle: u8,
        _desc: *const LarpPhoneListC,
    ) -> u8 {
        1
    }

    unsafe extern "C" fn stub_render_splash(
        _this: *const SharedNativePhone,
        _handle: u8,
        _desc: *const LarpPhoneSplashC,
    ) -> u8 {
        1
    }

    unsafe extern "C" fn stub_poll_input(_this: *const SharedNativePhone, _handle: u8) -> u32 {
        0
    }

    pub(super) fn create_bridge(_image_base: usize, _image_size: usize) -> SharedNativePhone {
        SharedNativePhone {
            magic: NATIVE_PHONE_MAGIC,
            register_app_fn: stub_register,
            poll_launch_fn: stub_poll,
            set_app_open_fn: stub_set_open,
            is_phone_open_fn: stub_is_open,
            is_app_open_fn: stub_is_open,
            tick_fn: stub_tick,
            status_summary_fn: stub_status,
            upload_app_screen_fn: stub_upload,
            register_custom_app_fn: stub_register_custom,
            render_list_screen_fn: stub_render_list,
            render_splash_screen_fn: stub_render_splash,
            poll_input_fn: stub_poll_input,
            state_ptr: std::ptr::null_mut(),
        }
    }

    pub(super) fn activate_owner(_bridge: *mut SharedNativePhone) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_phone_owner_cannot_be_overwritten_by_another_app() {
        let owner = AtomicU8::new(0);
        assert!(claim_phone_owner(&owner, 6));
        assert!(!claim_phone_owner(&owner, 7));
        assert!(claim_phone_owner(&owner, 6));
        assert_eq!(PhoneFocus::from_wire(0x80 | owner.load(Ordering::Acquire)), PhoneFocus::App(6));
        assert_eq!(PhoneFocus::from_wire(1), PhoneFocus::LegacyApp);
        assert_eq!(PhoneFocus::from_wire(0), PhoneFocus::Home);
    }

    #[test]
    fn select_opens_the_tile_it_is_on_even_if_no_selection_was_told() {
        let ours = [0x5641_0004, 0x5641_0009];
        assert_eq!(app_on_tile(Some(0x5641_0004), &ours), Some(0x5641_0004));
        assert_eq!(app_on_tile(Some(0x1234), &ours), None, "one of the game's own tiles");
        assert_eq!(app_on_tile(None, &ours), None);
    }

    #[test]
    fn full_app_slots_stay_full_instead_of_reusing_handles() {
        let next = AtomicU8::new(6);
        let handles: Vec<u8> = (0..1_000).filter_map(|_| allocate_custom_handle(&next)).collect();
        assert_eq!(handles, (6..=32).collect::<Vec<u8>>());
    }

    #[test]
    fn page_plan_splits_four_apps_across_two_pages_with_fourteen_stock_tiles() {
        // Matches Lucia's live 14-icon phone (2 free slots on Page 1 -> 2 apps on Page 1, 2 on Page 2).
        let p0 = compute_page_plan(4, 14, 16, 0, 0);
        assert_eq!(p0.page_index, 0);
        assert_eq!(p0.page_count, 2);
        assert_eq!(p0.first_slot, 14);
        assert_eq!(p0.visible_slots, 2);
        assert_eq!(p0.alloc_slots, 2);
        assert_eq!(p0.start_app_index, 0);

        let p1 = compute_page_plan(4, 14, 16, 0, 1);
        assert_eq!(p1.page_index, 1);
        assert_eq!(p1.page_count, 2);
        assert_eq!(p1.first_slot, 0);
        assert_eq!(p1.visible_slots, 2);
        assert_eq!(p1.alloc_slots, 2);
        assert_eq!(p1.start_app_index, 2);
    }

    #[test]
    fn page_plan_fits_two_apps_on_single_page_without_paging() {
        let p0 = compute_page_plan(2, 14, 16, 0, 0);
        assert_eq!(p0.page_count, 1);
        assert_eq!(p0.visible_slots, 2);
        assert_eq!(p0.first_slot, 14);
    }

    #[test]
    fn app_identifiers_and_keys_are_unique_across_all_mods() {
        let all = [
            ModNamespace::CareerGarage,
            ModNamespace::RentBusinesses,
            ModNamespace::Homes,
            ModNamespace::WalkInDealers,
        ];
        for i in 0..all.len() {
            for j in (i + 1)..all.len() {
                assert_ne!(app_id_for_namespace(all[i]), app_id_for_namespace(all[j]));
                assert_ne!(label_hash_for_namespace(all[i]), label_hash_for_namespace(all[j]));
                assert_ne!(icon_key_for_namespace(all[i]), icon_key_for_namespace(all[j]));
            }
        }
    }
}
