//! Passive DLL bootstrap outside the Windows OS loader lock.
//!
//! LarpCity loads `.dll`/`.asi` mods via `LoadLibraryW` before the prepared title image
//! (`larp-image-<hash>.dll`) is mapped or its imports are bound. A feature DLL's `DllMain`
//! must therefore only call [`bootstrap`] (which schedules a single background worker thread)
//! and return immediately.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::image::{GameImage, ProbeError};

/// Polling configuration used while waiting for LARP to map and bind the title image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BootstrapConfig {
    pub poll_interval_ms: u64,
    pub max_wait_ms: u64,
}

impl Default for BootstrapConfig {
    fn default() -> Self {
        Self {
            poll_interval_ms: 50,
            max_wait_ms: 120_000,
        }
    }
}

/// Terminal outcome of [`run_bootstrap_loop`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootstrapOutcome {
    /// Target build matched and imports were bound; `start` was invoked once.
    Started,
    /// A non-transient mismatch occurred (wrong build/signature); mod stays inactive.
    InactiveMismatch(ProbeError),
    /// Timed out waiting for the target image or bound imports; mod stays inactive.
    TimedOut(ProbeError),
}

/// Deterministic, host-testable polling loop that waits for a valid [`GameImage`].
///
/// Transient startup errors (`ModuleNotFound`, `ImportsNotBound`) are retried until
/// `config.max_wait_ms` elapses. Any build or signature mismatch fails closed immediately
/// without invoking `start`.
pub fn run_bootstrap_loop<FProbe, FSleep, FStart>(
    config: BootstrapConfig,
    mut probe: FProbe,
    mut sleep: FSleep,
    start: FStart,
) -> BootstrapOutcome
where
    FProbe: FnMut() -> Result<GameImage, ProbeError>,
    FSleep: FnMut(u64),
    FStart: FnOnce(GameImage),
{
    let step = config.poll_interval_ms.max(1);
    let mut elapsed: u64 = 0;

    loop {
        match probe() {
            Ok(image) => {
                start(image);
                return BootstrapOutcome::Started;
            }
            Err(err) if err.is_transient() => {
                if elapsed >= config.max_wait_ms {
                    return BootstrapOutcome::TimedOut(err);
                }
                sleep(step);
                elapsed = elapsed.saturating_add(step);
            }
            Err(err) => {
                return BootstrapOutcome::InactiveMismatch(err);
            }
        }
    }
}

static BOOTSTRAP_SCHEDULED: AtomicBool = AtomicBool::new(false);

/// Schedules a single deferred worker outside the OS loader lock that waits for the
/// verified GTA VI 1.0.2.1 `larp-image-*.dll` and then calls `start(image)`.
///
/// Safe to invoke from `DllMain` on `DLL_PROCESS_ATTACH`. Returns `true` if the worker was
/// scheduled by this call, or `false` if bootstrap was already scheduled or thread creation
/// failed.
pub fn bootstrap(start: fn(GameImage)) -> bool {
    if BOOTSTRAP_SCHEDULED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return false;
    }

    schedule_worker(start)
}

#[cfg(windows)]
fn schedule_worker(start: fn(GameImage)) -> bool {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateThread(
            thread_attributes: *mut c_void,
            stack_size: usize,
            start_address: unsafe extern "system" fn(*mut c_void) -> u32,
            parameter: *mut c_void,
            creation_flags: u32,
            thread_id: *mut u32,
        ) -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn Sleep(dw_milliseconds: u32);
    }

    unsafe extern "system" fn worker_proc(param: *mut c_void) -> u32 {
        // SAFETY: `param` carries the `fn(GameImage)` function pointer passed to `CreateThread`.
        let start: fn(GameImage) = unsafe { std::mem::transmute(param) };
        let outcome = run_bootstrap_loop(
            BootstrapConfig::default(),
            GameImage::find,
            |ms| unsafe { Sleep(ms.min(u32::MAX as u64) as u32) },
            start,
        );
        if !matches!(outcome, BootstrapOutcome::Started) {
            use std::io::Write;
            let base = std::env::var_os("LOCALAPPDATA")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join("larp")
                .join("sandbox-logs");
            let _ = std::fs::create_dir_all(&base);
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(base.join("bootstrap_errors.log"))
            {
                let _ = writeln!(f, "[bootstrap] start={:#x} outcome={outcome:?}", param as usize);
            }
        }
        0
    }

    let param = start as *const () as *mut c_void;
    // SAFETY: `worker_proc` matches LPTHREAD_START_ROUTINE; `param` is a static fn pointer.
    let handle = unsafe {
        CreateThread(
            std::ptr::null_mut(),
            0,
            worker_proc,
            param,
            0,
            std::ptr::null_mut(),
        )
    };
    if handle.is_null() {
        BOOTSTRAP_SCHEDULED.store(false, Ordering::Release);
        return false;
    }
    // SAFETY: Closing the handle detaches the worker thread without terminating it.
    unsafe {
        let _ = CloseHandle(handle);
    }
    true
}

#[cfg(not(windows))]
fn schedule_worker(start: fn(GameImage)) -> bool {
    let builder = std::thread::Builder::new().name("larp-native-bootstrap".to_string());
    match builder.spawn(move || {
        let _ = run_bootstrap_loop(
            BootstrapConfig {
                poll_interval_ms: 1,
                max_wait_ms: 0,
            },
            GameImage::find,
            |ms| std::thread::sleep(std::time::Duration::from_millis(ms)),
            start,
        );
    }) {
        Ok(_) => true,
        Err(_) => {
            BOOTSTRAP_SCHEDULED.store(false, Ordering::Release);
            false
        }
    }
}

/// Emits a standard Windows `DllMain` entry point that disables thread attach/detach
/// notifications and delegates initialization to [`bootstrap`] outside the OS loader lock.
#[macro_export]
macro_rules! define_dll_entry {
    ($start:path) => {
        #[cfg(windows)]
        #[no_mangle]
        pub unsafe extern "system" fn DllMain(
            hinst_dll: *mut ::core::ffi::c_void,
            fdw_reason: u32,
            _lpv_reserved: *mut ::core::ffi::c_void,
        ) -> i32 {
            const DLL_PROCESS_ATTACH: u32 = 1;
            #[link(name = "kernel32")]
            extern "system" {
                fn DisableThreadLibraryCalls(hlib_module: *mut ::core::ffi::c_void) -> i32;
            }
            if fdw_reason == DLL_PROCESS_ATTACH {
                unsafe {
                    let _ = DisableThreadLibraryCalls(hinst_dll);
                }
                let _ = $crate::bootstrap::bootstrap($start);
            }
            1
        }
    };
}
