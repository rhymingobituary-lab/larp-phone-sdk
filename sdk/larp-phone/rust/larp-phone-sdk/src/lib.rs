//! Zero-dependency Rust client SDK for `larp_phone_host.dll` (GTA VI 1.0.2.1 3D Smartphone).
//!
//! Discovers `larp_phone_host.dll` dynamically at runtime via `GetModuleHandleW` + `GetProcAddress`
//! — no `.lib` import library required.
//!
//! Call it from any thread: the host draws, posts cards and moves money on the game's own thread.

use std::ffi::{c_char, CString};

pub const LARP_PHONE_ABI_VERSION: u32 = 1;

pub const INPUT_UP: u32 = 1 << 0;
pub const INPUT_DOWN: u32 = 1 << 1;
pub const INPUT_LEFT: u32 = 1 << 2;
pub const INPUT_RIGHT: u32 = 1 << 3;
pub const INPUT_SELECT: u32 = 1 << 4;
pub const INPUT_BACK: u32 = 1 << 5;
pub const INPUT_TAB_PREV: u32 = 1 << 6;
pub const INPUT_TAB_NEXT: u32 = 1 << 7;

/// The most one charge or payment may move.
pub const MAX_MONEY: u32 = 1_000_000_000;
/// The largest saved record.
pub const MAX_RECORD_BYTES: usize = 64 * 1024;

pub const LOAD_FAILED: u32 = 0;
pub const LOAD_OK: u32 = 1;
pub const LOAD_NOT_FOUND: u32 = 2;
pub const LOAD_TOO_SMALL: u32 = 3;

/// A record that is there but cannot be read, or was never one that could exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreadable;

/// What became of a charge or payment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum MoneyStatus {
    /// No such request of this app's.
    Unknown = 0,
    /// Not carried out yet: ask again shortly.
    Pending = 1,
    Done = 2,
    NotEnough = 3,
    /// A story mission is running, or the player is not in control.
    Blocked = 4,
    /// The balance could not be read.
    NoBalance = 5,
    /// The bank would not move the money.
    Refused = 6,
}

impl MoneyStatus {
    fn from_raw(raw: u32) -> Self {
        match raw {
            1 => Self::Pending,
            2 => Self::Done,
            3 => Self::NotEnough,
            4 => Self::Blocked,
            5 => Self::NoBalance,
            6 => Self::Refused,
            _ => Self::Unknown,
        }
    }
}

/// What became of a destination request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum WaypointStatus {
    Unknown = 0,
    Pending = 1,
    Done = 2,
    Blocked = 3,
    Busy = 4,
    Refused = 5,
}

impl WaypointStatus {
    fn from_raw(raw: u32) -> Self {
        match raw {
            1 => Self::Pending,
            2 => Self::Done,
            3 => Self::Blocked,
            4 => Self::Busy,
            5 => Self::Refused,
            _ => Self::Unknown,
        }
    }
}

#[repr(C)]
pub struct LarpPhoneWaypointV1 {
    pub abi_version: u32,
    pub struct_size: u32,
    pub is_available: extern "C" fn() -> u8,
    pub set_destination: extern "C" fn(u8, f32, f32, f32) -> u32,
    pub clear_destination: extern "C" fn(u8) -> u32,
    pub poll_destination: extern "C" fn(u8, u32) -> u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct LarpPhoneRowC {
    pub title: *const c_char,
    pub subtitle: *const c_char,
    pub badge: *const c_char,
    pub enabled: u8,
}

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

#[repr(C)]
pub struct LarpPhoneApiV1 {
    pub abi_version: u32,
    pub struct_size: u32,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub icon_size: u32,
    pub safe_top_px: u32,
    pub is_ready: extern "C" fn() -> u8,
    pub is_phone_open: extern "C" fn() -> u8,
    pub is_app_open: extern "C" fn() -> u8,
    pub register_app: unsafe extern "C" fn(
        name_utf8: *const c_char,
        icon_rgba_128x128: *const u8,
        accent_top_rgb: u32,
        accent_bottom_rgb: u32,
        order: u32,
    ) -> u8,
    pub poll_launch: extern "C" fn(handle: u8) -> u8,
    pub set_app_open: extern "C" fn(handle: u8, open: u8),
    pub poll_input: extern "C" fn(handle: u8) -> u32,
    pub upload_screen_rgba:
        unsafe extern "C" fn(handle: u8, rgba: *const u8, width: u32, height: u32) -> u8,
    pub render_list_screen: unsafe extern "C" fn(handle: u8, desc: *const LarpPhoneListC) -> u8,
    pub render_splash_screen:
        unsafe extern "C" fn(handle: u8, desc: *const LarpPhoneSplashC) -> u8,
    pub post_card: unsafe extern "C" fn(handle: u8, body_utf8: *const c_char) -> u8,
    pub read_bank_balance: unsafe extern "C" fn(balance_out: *mut u64) -> u8,
    pub request_charge:
        unsafe extern "C" fn(handle: u8, amount: u32, reason_utf8: *const c_char) -> u32,
    pub request_payment:
        unsafe extern "C" fn(handle: u8, amount: u32, reason_utf8: *const c_char) -> u32,
    pub poll_money: extern "C" fn(handle: u8, request: u32) -> u32,
    pub save_record: unsafe extern "C" fn(
        handle: u8,
        record_utf8: *const c_char,
        data: *const u8,
        len: u32,
    ) -> u8,
    pub load_record: unsafe extern "C" fn(
        handle: u8,
        record_utf8: *const c_char,
        buf: *mut u8,
        cap: u32,
        len_out: *mut u32,
    ) -> u32,
}

/// Safe high-level row for [`PhoneClient::render_list`].
#[derive(Debug, Clone)]
pub struct PhoneListRow {
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    pub enabled: bool,
}

/// Safe wrapper over `larp_phone_host.dll`'s C-ABI vtable.
#[derive(Clone, Copy)]
pub struct PhoneClient {
    api: &'static LarpPhoneApiV1,
    waypoint: Option<&'static LarpPhoneWaypointV1>,
}

impl PhoneClient {
    /// Dynamically discovers `larp_phone_host.dll` in the current process.
    pub fn try_connect() -> Option<Self> {
        #[cfg(windows)]
        {
            use std::ffi::c_void;
            #[link(name = "kernel32")]
            extern "system" {
                fn GetModuleHandleW(name: *const u16) -> *mut c_void;
                fn GetProcAddress(module: *mut c_void, proc_name: *const u8) -> *const c_void;
            }
            let wide: Vec<u16> = "larp_phone_host.dll\0".encode_utf16().collect();
            let module = unsafe { GetModuleHandleW(wide.as_ptr()) };
            if module.is_null() {
                return None;
            }
            let sym = unsafe { GetProcAddress(module, c"larp_phone_get_api_v1".as_ptr().cast()) };
            if sym.is_null() {
                return None;
            }
            let get_api: extern "C" fn() -> *const LarpPhoneApiV1 =
                unsafe { std::mem::transmute(sym) };
            let ptr = get_api();
            if ptr.is_null() {
                return None;
            }
            let api = unsafe { &*ptr };
            if api.abi_version != LARP_PHONE_ABI_VERSION
                || (api.struct_size as usize) < std::mem::size_of::<LarpPhoneApiV1>()
            {
                return None;
            }
            let waypoint_symbol = unsafe { GetProcAddress(module, c"larp_phone_get_waypoint_v1".as_ptr().cast()) };
            let waypoint = if waypoint_symbol.is_null() {
                None
            } else {
                let get_waypoint: extern "C" fn() -> *const LarpPhoneWaypointV1 =
                    unsafe { std::mem::transmute(waypoint_symbol) };
                let ptr = get_waypoint();
                // Inspect the two-field prefix before reading a potentially shorter table.
                let header = unsafe { ptr.cast::<[u32; 2]>().as_ref() };
                header.filter(|&&[version, size]| {
                    version == 1 && size as usize >= std::mem::size_of::<LarpPhoneWaypointV1>()
                }).map(|_| unsafe { &*ptr })
            };
            Some(Self { api, waypoint })
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    pub fn is_ready(&self) -> bool {
        (self.api.is_ready)() != 0
    }

    pub fn is_phone_open(&self) -> bool {
        (self.api.is_phone_open)() != 0
    }

    pub fn is_app_open(&self) -> bool {
        (self.api.is_app_open)() != 0
    }

    /// Whether the optional extension is supported by the running host and game.
    pub fn waypoint_available(&self) -> bool {
        self.waypoint.is_some_and(|api| (api.is_available)() != 0)
    }

    /// Queues a map waypoint in world coordinates while this app is in the foreground.
    pub fn set_destination(&self, handle: u8, [x, y, z]: [f32; 3]) -> Option<u32> {
        let request = (self.waypoint?.set_destination)(handle, x, y, z);
        (request != 0).then_some(request)
    }

    /// Releases your marker, restoring the previous one if your marker is still on the map.
    pub fn clear_destination(&self, handle: u8) -> Option<u32> {
        let request = (self.waypoint?.clear_destination)(handle);
        (request != 0).then_some(request)
    }

    /// Result of the latest destination request for this app.
    pub fn destination_status(&self, handle: u8, request: u32) -> WaypointStatus {
        self.waypoint.map_or(WaypointStatus::Unknown, |api| {
            WaypointStatus::from_raw((api.poll_destination)(handle, request))
        })
    }

    /// Registers a new custom app tile on Jason/Lucia's 3D phone.
    /// Pass `icon_rgba_128x128 = None` to auto-generate a branded circular icon.
    pub fn register_app(
        &self,
        name: &str,
        icon_rgba_128x128: Option<&[u8]>,
        accent_top_rgb: u32,
        accent_bottom_rgb: u32,
        order: u32,
    ) -> Option<u8> {
        let cname = CString::new(name).ok()?;
        let icon_ptr = match icon_rgba_128x128 {
            Some(px) if px.len() == 128 * 128 * 4 => px.as_ptr(),
            Some(_) => return None,
            None => std::ptr::null(),
        };
        let handle = unsafe {
            (self.api.register_app)(cname.as_ptr(), icon_ptr, accent_top_rgb, accent_bottom_rgb, order)
        };
        (handle != 0).then_some(handle)
    }

    pub fn poll_launch(&self, handle: u8) -> bool {
        (self.api.poll_launch)(handle) != 0
    }

    pub fn set_app_open(&self, handle: u8, open: bool) {
        (self.api.set_app_open)(handle, u8::from(open));
    }

    pub fn poll_input(&self, handle: u8) -> u32 {
        (self.api.poll_input)(handle)
    }

    pub fn upload_screen_rgba(&self, handle: u8, rgba: &[u8], width: u32, height: u32) -> bool {
        if rgba.len() != (width as usize).saturating_mul(height as usize).saturating_mul(4) {
            return false;
        }
        unsafe { (self.api.upload_screen_rgba)(handle, rgba.as_ptr(), width, height) != 0 }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_list(
        &self,
        handle: u8,
        title: &str,
        accent_top_rgb: u32,
        accent_bottom_rgb: u32,
        bank_balance: Option<u64>,
        tabs: &[&str],
        active_tab: usize,
        rows: &[PhoneListRow],
        selected_index: usize,
    ) -> bool {
        let Ok(c_title) = CString::new(title) else { return false; };
        let c_tabs: Vec<CString> = tabs
            .iter()
            .filter_map(|t| CString::new(*t).ok())
            .collect();
        let tab_ptrs: Vec<*const c_char> = c_tabs.iter().map(|s| s.as_ptr()).collect();

        let c_row_strings: Vec<(CString, CString, CString, bool)> = rows
            .iter()
            .map(|r| {
                (
                    CString::new(r.title.as_str()).unwrap_or_default(),
                    CString::new(r.subtitle.as_str()).unwrap_or_default(),
                    CString::new(r.badge.as_str()).unwrap_or_default(),
                    r.enabled,
                )
            })
            .collect();
        let c_rows: Vec<LarpPhoneRowC> = c_row_strings
            .iter()
            .map(|(t, s, b, en)| LarpPhoneRowC {
                title: t.as_ptr(),
                subtitle: s.as_ptr(),
                badge: b.as_ptr(),
                enabled: u8::from(*en),
            })
            .collect();

        let desc = LarpPhoneListC {
            title: c_title.as_ptr(),
            accent_top_rgb,
            accent_bottom_rgb,
            bank_balance: bank_balance.unwrap_or(0),
            show_bank: u8::from(bank_balance.is_some()),
            tabs: if tab_ptrs.is_empty() { std::ptr::null() } else { tab_ptrs.as_ptr() },
            tab_count: tab_ptrs.len() as u32,
            active_tab: active_tab as u32,
            rows: if c_rows.is_empty() { std::ptr::null() } else { c_rows.as_ptr() },
            row_count: c_rows.len() as u32,
            selected_index: selected_index as u32,
        };
        unsafe { (self.api.render_list_screen)(handle, &desc) != 0 }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_splash(
        &self,
        handle: u8,
        word_a: &str,
        word_b: &str,
        tagline: &str,
        accent_top_rgb: u32,
        accent_bottom_rgb: u32,
        bright_splash: bool,
    ) -> bool {
        let Ok(ca) = CString::new(word_a) else { return false; };
        let Ok(cb) = CString::new(word_b) else { return false; };
        let Ok(ct) = CString::new(tagline) else { return false; };
        let desc = LarpPhoneSplashC {
            word_a: ca.as_ptr(),
            word_b: cb.as_ptr(),
            tagline: ct.as_ptr(),
            accent_top_rgb,
            accent_bottom_rgb,
            bright_splash: u8::from(bright_splash),
        };
        unsafe { (self.api.render_splash_screen)(handle, &desc) != 0 }
    }
}

/// Cards, money and saved records.
impl PhoneClient {
    /// Posts a phone card titled with the app's name. About two lines of 25 characters show.
    pub fn post_card(&self, handle: u8, body: &str) -> bool {
        CString::new(body).is_ok_and(|body| unsafe { (self.api.post_card)(handle, body.as_ptr()) != 0 })
    }

    /// The BuckMe balance, if it can be read.
    pub fn bank_balance(&self) -> Option<u64> {
        let mut balance = 0;
        (unsafe { (self.api.read_bank_balance)(&mut balance) } != 0).then_some(balance)
    }

    /// Asks to take money from the player. Gives a number for [`Self::money_status`], or `None` if
    /// the request will not do or the app's last one is still waiting.
    pub fn charge(&self, handle: u8, amount: u32, reason: &str) -> Option<u32> {
        let reason = CString::new(reason).ok()?;
        let request = unsafe { (self.api.request_charge)(handle, amount, reason.as_ptr()) };
        (request != 0).then_some(request)
    }

    /// Like [`Self::charge`], but pays the player.
    pub fn pay(&self, handle: u8, amount: u32, reason: &str) -> Option<u32> {
        let reason = CString::new(reason).ok()?;
        let request = unsafe { (self.api.request_payment)(handle, amount, reason.as_ptr()) };
        (request != 0).then_some(request)
    }

    pub fn money_status(&self, handle: u8, request: u32) -> MoneyStatus {
        MoneyStatus::from_raw((self.api.poll_money)(handle, request))
    }

    /// Writes a record of this app's: a name of `a-z 0-9 - _`, up to 32 long.
    pub fn save_record(&self, handle: u8, record: &str, data: &[u8]) -> bool {
        let Ok(record) = CString::new(record) else {
            return false;
        };
        if data.len() > MAX_RECORD_BYTES {
            return false;
        }
        let len = data.len() as u32;
        unsafe { (self.api.save_record)(handle, record.as_ptr(), data.as_ptr(), len) != 0 }
    }

    /// `Ok(None)` if there is no such record yet.
    pub fn load_record(&self, handle: u8, record: &str) -> Result<Option<Vec<u8>>, Unreadable> {
        let record = CString::new(record).map_err(|_| Unreadable)?;
        let mut data = vec![0; MAX_RECORD_BYTES];
        let mut len = 0;
        let result = unsafe {
            let cap = data.len() as u32;
            (self.api.load_record)(handle, record.as_ptr(), data.as_mut_ptr(), cap, &mut len)
        };
        match result {
            LOAD_OK => {
                data.truncate(len as usize);
                Ok(Some(data))
            }
            LOAD_NOT_FOUND => Ok(None),
            _ => Err(Unreadable),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_struct_sizes_are_nonzero_and_stable() {
        assert!(std::mem::size_of::<LarpPhoneApiV1>() >= 96);
        assert!(std::mem::size_of::<LarpPhoneListC>() >= 56);
        assert!(std::mem::size_of::<LarpPhoneRowC>() >= 24);
    }
}
