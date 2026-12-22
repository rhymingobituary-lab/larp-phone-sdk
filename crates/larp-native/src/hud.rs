//! Compact HUD / prompt text formatter and live GTA VI 1.0.2.1 `objective_text` renderer.
//!
//! Uses only the binary-verified 1.0.2.1 RVAs and 8-byte prologues resolved from local
//! `game_scarlett_master.exe` (studied from MIT-licensed `letilav0/VISE` `objective_text.cpp`).

use crate::image::GameImage;
use crate::ui::UiFrame;

/// Maximum HUD text length emitted to game subtitle/objective slots.
pub const MAX_HUD_TEXT_BYTES: usize = 220;

pub const RVA_OBJ_NATIVE_LOCK: u32 = 0x0AAD_44E0;
pub const RVA_OBJ_LOCK: u32 = 0x0000_4B40;
pub const RVA_OBJ_UNLOCK: u32 = 0x04D9_DAB0;
pub const RVA_OBJ_MANAGER: u32 = 0x0580_9FC0;
pub const RVA_OBJ_SET_TEXT: u32 = 0x0150_4870;
pub const RVA_OBJ_PRINT: u32 = 0x0150_3450;
pub const RVA_OBJ_CLEAR: u32 = 0x01A3_09E0;

const HUD_CODE_CHECKS: &[(u32, &[u8])] = &[
    (RVA_OBJ_LOCK, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53]),
    (RVA_OBJ_UNLOCK, &[0x48, 0x8B, 0x01, 0xFF, 0x49, 0x10, 0x75, 0x2A]),
    (RVA_OBJ_MANAGER, &[0x48, 0x8B, 0x05, 0x21, 0xAE, 0x61, 0x04, 0xC3]),
    (RVA_OBJ_SET_TEXT, &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x8D]),
    (RVA_OBJ_PRINT, &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89]),
    (RVA_OBJ_CLEAR, &[0x56, 0x48, 0x83, 0xEC, 0x20, 0x80, 0xB9, 0x30]),
];

/// Verified handle to GTA VI 1.0.2.1's native bottom-screen objective text display.
#[derive(Clone, Copy)]
pub struct LiveHud {
    base: usize,
}

impl LiveHud {
    /// Verifies all 6 audited 1.0.2.1 `objective_text` code prologues before enabling HUD output.
    pub fn bind(image: &GameImage) -> Option<Self> {
        if (RVA_OBJ_NATIVE_LOCK as usize) + 8 > image.size_of_image() {
            return None;
        }
        for &(rva, expected) in HUD_CODE_CHECKS {
            if image.check(rva, expected).is_err() {
                return None;
            }
        }
        Some(Self {
            base: image.base().as_ptr() as usize,
        })
    }

    /// Displays `text` in GTA VI's native bottom-screen text slot for `duration_ms`.
    ///
    /// # Safety
    /// Must be called only inside a validated `scrThread_interp` script context on 1.0.2.1.
    #[cfg(windows)]
    pub unsafe fn show(&self, text: &str, duration_ms: i32) {
        use std::ffi::{c_char, c_void, CString};

        let Ok(cstr) = CString::new(text) else {
            return;
        };
        let lock_obj = (self.base + RVA_OBJ_NATIVE_LOCK as usize) as *mut c_void;
        let lock_fn: unsafe extern "C" fn(*mut c_void) =
            unsafe { std::mem::transmute(self.base + RVA_OBJ_LOCK as usize) };
        let unlock_fn: unsafe extern "C" fn(*mut c_void) =
            unsafe { std::mem::transmute(self.base + RVA_OBJ_UNLOCK as usize) };
        let mgr_fn: unsafe extern "C" fn() -> *mut c_void =
            unsafe { std::mem::transmute(self.base + RVA_OBJ_MANAGER as usize) };
        let set_text_fn: unsafe extern "C" fn(*mut c_void, *const c_char) =
            unsafe { std::mem::transmute(self.base + RVA_OBJ_SET_TEXT as usize) };
        let print_fn: unsafe extern "C" fn(*mut c_void, i32) =
            unsafe { std::mem::transmute(self.base + RVA_OBJ_PRINT as usize) };

        unsafe {
            lock_fn(lock_obj);
            let mgr = mgr_fn();
            if !mgr.is_null() {
                set_text_fn(mgr, cstr.as_ptr());
                print_fn(mgr, duration_ms.clamp(250, 10_000));
            }
            unlock_fn(lock_obj);
        }
    }

    /// Displays text (no-op on non-Windows hosts).
    ///
    /// # Safety
    /// No-op on non-Windows hosts.
    #[cfg(not(windows))]
    pub unsafe fn show(&self, _text: &str, _duration_ms: i32) {
        let _ = self.base;
    }

    /// Clears the native bottom-screen text slot.
    ///
    /// # Safety
    /// Must be called only inside a validated `scrThread_interp` script context on 1.0.2.1.
    #[cfg(windows)]
    pub unsafe fn clear(&self) {
        use std::ffi::c_void;
        let lock_obj = (self.base + RVA_OBJ_NATIVE_LOCK as usize) as *mut c_void;
        let lock_fn: unsafe extern "C" fn(*mut c_void) =
            unsafe { std::mem::transmute(self.base + RVA_OBJ_LOCK as usize) };
        let unlock_fn: unsafe extern "C" fn(*mut c_void) =
            unsafe { std::mem::transmute(self.base + RVA_OBJ_UNLOCK as usize) };
        let mgr_fn: unsafe extern "C" fn() -> *mut c_void =
            unsafe { std::mem::transmute(self.base + RVA_OBJ_MANAGER as usize) };
        let clear_fn: unsafe extern "C" fn(*mut c_void) =
            unsafe { std::mem::transmute(self.base + RVA_OBJ_CLEAR as usize) };

        unsafe {
            lock_fn(lock_obj);
            let mgr = mgr_fn();
            if !mgr.is_null() {
                clear_fn(mgr);
            }
            unlock_fn(lock_obj);
        }
    }

    /// Clears text (no-op on non-Windows hosts).
    ///
    /// # Safety
    /// No-op on non-Windows hosts.
    #[cfg(not(windows))]
    pub unsafe fn clear(&self) {
        let _ = self.base;
    }
}

/// Formats a [`UiFrame`] into a single clean, printable line suitable for GTA VI's native
/// objective/interaction text display (or `None` if the frame is empty).
pub fn format_frame_for_hud(frame: &UiFrame) -> Option<String> {
    let raw = if let Some(panel) = &frame.active_panel {
        if let Some(item) = panel.items.get(panel.selected_index) {
            format!(
                "[{} - {}] > {} ({}) | {}",
                panel.title, panel.subtitle, item.label, item.detail, panel.footer_hint
            )
        } else {
            format!("[{} - {}] (Empty) | {}", panel.title, panel.subtitle, panel.footer_hint)
        }
    } else if let Some((_, toast)) = &frame.toast {
        toast.clone()
    } else {
        frame.prompts.first()?.text.clone()
    };

    let clean: String = raw
        .chars()
        .filter(|&c| c.is_ascii() && (' '..='~').contains(&c))
        .take(MAX_HUD_TEXT_BYTES)
        .collect();
    if clean.is_empty() {
        None
    } else {
        Some(clean)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{ModNamespace, UiItem, UiPanel};

    #[test]
    fn formats_panel_and_strips_control_chars() {
        let mut frame = UiFrame::empty();
        frame.set_panel(UiPanel {
            owner: ModNamespace::WalkInDealers,
            title: "Showroom".into(),
            subtitle: "Catalog".into(),
            selected_index: 0,
            items: vec![UiItem {
                id: "comet7".into(),
                label: "Pfister Comet S2".into(),
                detail: "$195000".into(),
                enabled: true,
            }],
            footer_hint: "Enter: Buy".into(),
        });
        let text = format_frame_for_hud(&frame).unwrap();
        assert!(text.contains("Pfister Comet S2"));
        assert!(text.len() <= MAX_HUD_TEXT_BYTES);
    }
}
