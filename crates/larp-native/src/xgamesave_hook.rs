//! Live `XGameSave` provider probe for LarpCity 1.2.6 / GTA VI 1.0.2.1.
//!
//! Resolves `xgameruntime.dll!QueryApiImpl` through the title's bound IAT (handling LARP's
//! backward-from-terminator import table layout) and verifies that the runtime exposes
//! `PROVIDER_GUID` / `IID_2026` before enabling story-save identity operations.

use crate::image::{find_bound_import, GameImage};
#[cfg(windows)]
use crate::save::xgamesave::Guid;
use crate::save::xgamesave::{IID_2026, PROVIDER_GUID};

/// Result of probing the live `XGameSave` provider object via `xgameruntime.dll!QueryApiImpl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XGameSaveProbe {
    pub provider_object: usize,
    pub vtable: usize,
}

impl XGameSaveProbe {
    /// Probes `xgameruntime.dll!QueryApiImpl(&PROVIDER_GUID, &IID_2026, &out)` through the
    /// validated title image's bound imports. Fails closed (`None`) if any import is unbound
    /// or the interface is missing.
    #[cfg(windows)]
    pub fn probe(image: &GameImage) -> Option<Self> {
        use std::ffi::{c_char, c_void};

        type GetModuleHandleAFn = unsafe extern "system" fn(*const c_char) -> *mut c_void;
        type LoadLibraryExAFn =
            unsafe extern "system" fn(*const c_char, *mut c_void, u32) -> *mut c_void;
        type GetProcAddressFn =
            unsafe extern "system" fn(*mut c_void, *const c_char) -> *mut c_void;
        type QueryApiImplFn =
            unsafe extern "system" fn(*const Guid, *const Guid, *mut *mut c_void) -> i32;

        // SAFETY: `image` was validated against 1.0.2.1 headers and size.
        let bytes = unsafe { image.as_bytes() };
        let is_exec = |addr: u64| addr >= 0x10000;
        let load_addr = find_bound_import(bytes, "LoadLibraryExA", &is_exec)?;
        let proc_addr = find_bound_import(bytes, "GetProcAddress", &is_exec)?;
        let get_mod_addr = find_bound_import(bytes, "GetModuleHandleA", &is_exec);

        let proc_fn: GetProcAddressFn = unsafe { std::mem::transmute(proc_addr as usize) };
        let dll_name = b"xgameruntime.dll\0";
        let mut runtime: *mut c_void = std::ptr::null_mut();
        if let Some(gm_addr) = get_mod_addr {
            let gm_fn: GetModuleHandleAFn = unsafe { std::mem::transmute(gm_addr as usize) };
            runtime = unsafe { gm_fn(dll_name.as_ptr().cast::<c_char>()) };
        }
        if runtime.is_null() {
            let load_fn: LoadLibraryExAFn = unsafe { std::mem::transmute(load_addr as usize) };
            runtime = unsafe { load_fn(dll_name.as_ptr().cast::<c_char>(), std::ptr::null_mut(), 0) };
        }
        if runtime.is_null() {
            return None;
        }
        let query_raw = unsafe { proc_fn(runtime, b"QueryApiImpl\0".as_ptr().cast::<c_char>()) };
        if query_raw.is_null() {
            return None;
        }
        let query_fn: QueryApiImplFn = unsafe { std::mem::transmute(query_raw) };
        let mut obj: *mut c_void = std::ptr::null_mut();
        let hr = unsafe { query_fn(&PROVIDER_GUID, &IID_2026, &mut obj) };
        if hr < 0 || obj.is_null() {
            return None;
        }
        let vtable = unsafe { *(obj as *const usize) };
        if vtable < 0x10000 {
            return None;
        }
        Some(Self {
            provider_object: obj as usize,
            vtable,
        })
    }

    #[cfg(not(windows))]
    pub fn probe(_image: &GameImage) -> Option<Self> {
        let _ = (find_bound_import::<fn(u64) -> bool>, PROVIDER_GUID, IID_2026);
        None
    }
}
