//! Native GTA VI 1.0.2.1 HUD mobile notification cards, banners, and toasts.
//!
//! Uses only the binary-verified 1.0.2.1 RVAs and record offsets audited against local
//! `game_scarlett_master.exe` (studied from MIT-licensed `letilav0/VISE` `core/src/game_ui.cpp`).
//! Any prologue mismatch fails closed so game memory is never touched on an unverified build.

use crate::hud::{RVA_OBJ_LOCK, RVA_OBJ_NATIVE_LOCK, RVA_OBJ_UNLOCK};
use crate::image::GameImage;

/// Approximate two-line mobile card layout for concise mod messages.
pub fn fits_on_card(body: &str) -> bool {
    const COLS: usize = 25;
    let mut lines = 1;
    let mut used = 0;
    for word in body.split_whitespace() {
        let width = word.chars().count();
        if width > COLS {
            return false;
        }
        let next = used + usize::from(used != 0) + width;
        if next > COLS {
            lines += 1;
            used = width;
        } else {
            used = next;
        }
    }
    lines <= 2
}

pub const RVA_HUD_MANAGER: u32 = 0x0139_0610;
pub const RVA_HUD_POST: u32 = 0x01CA_1CD0;
pub const RVA_HUD_ALLOC: u32 = 0x04F9_7130;
pub const RVA_HUD_SET_STRING: u32 = 0x00C1_B970;
pub const RVA_HUD_CTOR_BANNER: u32 = 0x0587_B1A0; // type 0
pub const RVA_HUD_CTOR_TOAST: u32 = 0x05A7_A130;  // type 11
pub const RVA_HUD_CTOR_CARD: u32 = 0x0237_F0E0;   // type 12

const NOTICE_CODE_CHECKS: &[(u32, &[u8])] = &[
    (RVA_OBJ_LOCK, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53]),
    (RVA_OBJ_UNLOCK, &[0x48, 0x8B, 0x01, 0xFF, 0x49, 0x10, 0x75, 0x2A]),
    (RVA_HUD_MANAGER, &[0x48, 0x8B, 0x05, 0x99, 0x43, 0xA9, 0x08, 0xC3]),
    (RVA_HUD_POST, &[0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x38]),
    (RVA_HUD_ALLOC, &[0xBA, 0x10, 0x00, 0x00, 0x00, 0xE9]),
    (RVA_HUD_SET_STRING, &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89]),
    (RVA_HUD_CTOR_BANNER, &[0x56, 0x48, 0x83, 0xEC, 0x20, 0x31, 0xD2, 0x48]),
    (RVA_HUD_CTOR_TOAST, &[0x56, 0x48, 0x83, 0xEC, 0x20, 0xBA, 0x0B, 0x00]),
    (RVA_HUD_CTOR_CARD, &[0x56, 0x48, 0x83, 0xEC, 0x20, 0xBA, 0x0C, 0x00]),
];

// Audited GTA VI 1.0.2.1 HUD message record offsets.
#[cfg(windows)]
const REC_CATEGORY: usize = 0x34;
#[cfg(windows)]
const REC_BUTTONS: usize = 0x38;
#[cfg(windows)]
const REC_SOUND_A: usize = 0x3C;
#[cfg(windows)]
const REC_SOUND_B: usize = 0x40;
#[cfg(windows)]
const REC_TYPE: usize = 0x48;
#[cfg(windows)]
const REC_SECONDS: usize = 0x4C;
#[cfg(windows)]
const TYPE11_RECORD_SIZE: usize = 0x68;
#[cfg(windows)]
const TYPE11_LINE: usize = 0x60;
#[cfg(windows)]
const TYPE12_RECORD_SIZE: usize = 0xC8;
#[cfg(windows)]
const TYPE12_CATEGORY: u32 = 0x3310_4E7C;
#[cfg(windows)]
const TYPE12_TITLE: usize = 0x98;
#[cfg(windows)]
const TYPE12_LINE: usize = 0xA8;

/// Verified handle to GTA VI 1.0.2.1's native HUD mobile notification card queue.
#[derive(Clone, Copy)]
pub struct LiveNotifier {
    base: usize,
}

impl LiveNotifier {
    /// Verifies all 9 audited 1.0.2.1 HUD notice prologues before enabling native notifications.
    pub fn bind(image: &GameImage) -> Option<Self> {
        if (RVA_OBJ_NATIVE_LOCK as usize) + 8 > image.size_of_image() {
            return None;
        }
        for &(rva, expected) in NOTICE_CODE_CHECKS {
            if image.check(rva, expected).is_err() {
                return None;
            }
        }
        Some(Self {
            base: image.base().as_ptr() as usize,
        })
    }

    /// Posts a native GTA VI mobile notification card (`type 12`: app title + message body).
    ///
    /// # Safety
    /// Must be called only inside a validated `scrThread_interp` script context on 1.0.2.1.
    #[cfg(windows)]
    pub unsafe fn post_mobile_card(&self, title: &str, body: &str, seconds: f32) -> bool {
        use std::ffi::{c_char, c_void, CString};

        let clean_title: String = title
            .chars()
            .filter(|&c| can_show(c))
            .take(64)
            .collect();
        let clean_body: String = body
            .chars()
            .filter(|&c| can_show(c))
            .take(180)
            .collect();
        let (Ok(c_title), Ok(c_body)) = (CString::new(clean_title), CString::new(clean_body)) else {
            return false;
        };

        let lock_obj = (self.base + RVA_OBJ_NATIVE_LOCK as usize) as *mut c_void;
        let lock_fn: unsafe extern "C" fn(*mut c_void) =
            unsafe { std::mem::transmute(self.base + RVA_OBJ_LOCK as usize) };
        let unlock_fn: unsafe extern "C" fn(*mut c_void) =
            unsafe { std::mem::transmute(self.base + RVA_OBJ_UNLOCK as usize) };
        let mgr_fn: unsafe extern "C" fn() -> *mut c_void =
            unsafe { std::mem::transmute(self.base + RVA_HUD_MANAGER as usize) };
        let alloc_fn: unsafe extern "C" fn(usize) -> *mut u8 =
            unsafe { std::mem::transmute(self.base + RVA_HUD_ALLOC as usize) };
        let ctor_fn: unsafe extern "C" fn(*mut u8) -> *mut u8 =
            unsafe { std::mem::transmute(self.base + RVA_HUD_CTOR_CARD as usize) };
        let set_str_fn: unsafe extern "C" fn(*mut u8, *const c_char) =
            unsafe { std::mem::transmute(self.base + RVA_HUD_SET_STRING as usize) };
        let post_fn: unsafe extern "C" fn(*mut c_void, u32, *mut u8) -> u32 =
            unsafe { std::mem::transmute(self.base + RVA_HUD_POST as usize) };

        let mut posted = false;
        unsafe {
            lock_fn(lock_obj);
            let mgr = mgr_fn();
            if !mgr.is_null() {
                let rec = alloc_fn(TYPE12_RECORD_SIZE);
                if !rec.is_null() {
                    ctor_fn(rec);
                    std::ptr::write_unaligned(rec.add(REC_CATEGORY) as *mut u32, TYPE12_CATEGORY);
                    std::ptr::write_unaligned(rec.add(REC_BUTTONS) as *mut u32, 0u32);
                    std::ptr::write_unaligned(rec.add(REC_SOUND_A) as *mut u32, 0u32);
                    std::ptr::write_unaligned(rec.add(REC_SOUND_B) as *mut u32, 0u32);
                    std::ptr::write_unaligned(rec.add(REC_TYPE) as *mut u32, 12u32);
                    std::ptr::write_unaligned(
                        rec.add(REC_SECONDS) as *mut f32,
                        seconds.clamp(2.0, 12.0),
                    );
                    if !c_title.as_bytes().is_empty() {
                        set_str_fn(rec.add(TYPE12_TITLE), c_title.as_ptr());
                    }
                    if !c_body.as_bytes().is_empty() {
                        set_str_fn(rec.add(TYPE12_LINE), c_body.as_ptr());
                    }
                    let id = post_fn(mgr, 12, rec);
                    posted = id != 0;
                }
            }
            unlock_fn(lock_obj);
        }
        posted
    }

    /// Non-Windows stub.
    ///
    /// # Safety
    /// No-op on non-Windows hosts.
    #[cfg(not(windows))]
    pub unsafe fn post_mobile_card(&self, _title: &str, _body: &str, _seconds: f32) -> bool {
        let _ = self.base;
        false
    }

    /// Posts a native GTA VI single-line HUD objective toast (`type 11`).
    ///
    /// # Safety
    /// Must be called only inside a validated `scrThread_interp` script context on 1.0.2.1.
    #[cfg(windows)]
    pub unsafe fn post_toast(&self, line: &str, seconds: f32) -> bool {
        use std::ffi::{c_char, c_void, CString};

        let clean_line: String = line
            .chars()
            .filter(|&c| can_show(c))
            .take(180)
            .collect();
        let Ok(c_line) = CString::new(clean_line) else {
            return false;
        };
        if c_line.as_bytes().is_empty() {
            return false;
        }

        let lock_obj = (self.base + RVA_OBJ_NATIVE_LOCK as usize) as *mut c_void;
        let lock_fn: unsafe extern "C" fn(*mut c_void) =
            unsafe { std::mem::transmute(self.base + RVA_OBJ_LOCK as usize) };
        let unlock_fn: unsafe extern "C" fn(*mut c_void) =
            unsafe { std::mem::transmute(self.base + RVA_OBJ_UNLOCK as usize) };
        let mgr_fn: unsafe extern "C" fn() -> *mut c_void =
            unsafe { std::mem::transmute(self.base + RVA_HUD_MANAGER as usize) };
        let alloc_fn: unsafe extern "C" fn(usize) -> *mut u8 =
            unsafe { std::mem::transmute(self.base + RVA_HUD_ALLOC as usize) };
        let ctor_fn: unsafe extern "C" fn(*mut u8) -> *mut u8 =
            unsafe { std::mem::transmute(self.base + RVA_HUD_CTOR_TOAST as usize) };
        let set_str_fn: unsafe extern "C" fn(*mut u8, *const c_char) =
            unsafe { std::mem::transmute(self.base + RVA_HUD_SET_STRING as usize) };
        let post_fn: unsafe extern "C" fn(*mut c_void, u32, *mut u8) -> u32 =
            unsafe { std::mem::transmute(self.base + RVA_HUD_POST as usize) };

        let mut posted = false;
        unsafe {
            lock_fn(lock_obj);
            let mgr = mgr_fn();
            if !mgr.is_null() {
                let rec = alloc_fn(TYPE11_RECORD_SIZE);
                if !rec.is_null() {
                    ctor_fn(rec);
                    std::ptr::write_unaligned(rec.add(REC_CATEGORY) as *mut u32, 0u32);
                    std::ptr::write_unaligned(rec.add(REC_BUTTONS) as *mut u32, 0u32);
                    std::ptr::write_unaligned(rec.add(REC_SOUND_A) as *mut u32, 0u32);
                    std::ptr::write_unaligned(rec.add(REC_SOUND_B) as *mut u32, 0u32);
                    std::ptr::write_unaligned(rec.add(REC_TYPE) as *mut u32, 11u32);
                    std::ptr::write_unaligned(
                        rec.add(REC_SECONDS) as *mut f32,
                        seconds.clamp(2.0, 12.0),
                    );
                    set_str_fn(rec.add(TYPE11_LINE), c_line.as_ptr());
                    let id = post_fn(mgr, 11, rec);
                    posted = id != 0;
                }
            }
            unlock_fn(lock_obj);
        }
        posted
    }

    /// Non-Windows stub.
    ///
    /// # Safety
    /// No-op on non-Windows hosts.
    #[cfg(not(windows))]
    pub unsafe fn post_toast(&self, _line: &str, _seconds: f32) -> bool {
        let _ = self.base;
        false
    }
}

/// Plain text and western accented letters.
#[cfg(any(windows, test))]
fn can_show(c: char) -> bool {
    (' '..='~').contains(&c) || (c.is_alphabetic() && c <= 'ÿ')
}

#[cfg(test)]
mod shown_text {
    use super::can_show;

    #[test]
    fn the_apps_name_keeps_its_umlaut() {
        assert_eq!("Lüser\n\u{1F600}: 5€".chars().filter(|&c| can_show(c)).collect::<String>(), "Lüser: 5");
    }
}
