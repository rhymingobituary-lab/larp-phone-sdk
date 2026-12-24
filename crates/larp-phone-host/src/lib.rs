//! Reusable GTA VI 1.0.2.1 3D Smartphone Host Runtime (`larp_phone_host.dll`).
//!
//! Drop `larp_phone_host.dll` into `Larp/mods/` alongside any third-party C, C++, or Rust mod
//! DLL. Third-party mods discover it dynamically via:
//!
//! ```c
//! HMODULE host = GetModuleHandleW(L"larp_phone_host.dll");
//! larp_phone_get_api_v1_fn get_api =
//!     (larp_phone_get_api_v1_fn)GetProcAddress(host, "larp_phone_get_api_v1");
//! const LarpPhoneApiV1* phone = get_api ? get_api() : NULL;
//! ```
//!
//! Automatically shares GTA VI's single `OwnedTickHub` and `SharedNativePhone` hook set so
//! multiple independent mods coexist on Jason/Lucia's 3D smartphone with zero hook conflicts.
//!
//! Apps may call from any thread. Whatever touches the game is kept by [`service::HostService`] and
//! carried out on the host's own script tick.

use std::ffi::{c_char, CStr};

use larp_native::native_phone::{LarpPhoneListC, LarpPhoneSplashC};
use larp_native::phone_ui::{PHONE_H, PHONE_W};

mod navigation;
pub mod records;
pub mod screen;
pub mod service;

use service::{HostService, ListScreen, Screen, SplashScreen};

/// [`LarpPhoneApiV1::load_record`] could not read the record, or was asked for one it never will.
pub const LOAD_FAILED: u32 = 0;
pub const LOAD_OK: u32 = 1;
pub const LOAD_NOT_FOUND: u32 = 2;
/// The buffer is smaller than the record; its size is still given.
pub const LOAD_TOO_SMALL: u32 = 3;

static SERVICE: HostService = HostService::new();

/// The host's state, behind every function of the table.
pub fn service() -> &'static HostService {
    &SERVICE
}

/// Current C-ABI contract version for [`LarpPhoneApiV1`].
pub const LARP_PHONE_ABI_VERSION: u32 = 1;

/// Stable C-ABI vtable exported by `larp_phone_host.dll` via `larp_phone_get_api_v1`.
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
    // Added after the first ten. New functions only ever go at the end.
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

// SAFETY: Function pointers and constants are immutable for the lifetime of the DLL.
unsafe impl Sync for LarpPhoneApiV1 {}

static HOST_API_V1: LarpPhoneApiV1 = LarpPhoneApiV1 {
    abi_version: LARP_PHONE_ABI_VERSION,
    struct_size: std::mem::size_of::<LarpPhoneApiV1>() as u32,
    canvas_width: PHONE_W as u32,
    canvas_height: PHONE_H as u32,
    icon_size: 128,
    safe_top_px: 264,
    is_ready: api_is_ready,
    is_phone_open: api_is_phone_open,
    is_app_open: api_is_app_open,
    register_app: api_register_app,
    poll_launch: api_poll_launch,
    set_app_open: api_set_app_open,
    poll_input: api_poll_input,
    upload_screen_rgba: api_upload_screen_rgba,
    render_list_screen: api_render_list_screen,
    render_splash_screen: api_render_splash_screen,
    post_card: api_post_card,
    read_bank_balance: api_read_bank_balance,
    request_charge: api_request_charge,
    request_payment: api_request_payment,
    poll_money: api_poll_money,
    save_record: api_save_record,
    load_record: api_load_record,
};

/// Returns the process-local [`LarpPhoneApiV1`] function table.
#[no_mangle]
pub extern "C" fn larp_phone_get_api_v1() -> *const LarpPhoneApiV1 {
    &HOST_API_V1 as *const LarpPhoneApiV1
}

/// Optional waypoint extension. Its table and version are independent of the v1 phone ABI.
#[repr(C)]
pub struct LarpPhoneWaypointV1 {
    pub abi_version: u32,
    pub struct_size: u32,
    pub is_available: extern "C" fn() -> u8,
    pub set_destination: extern "C" fn(u8, f32, f32, f32) -> u32,
    pub clear_destination: extern "C" fn(u8) -> u32,
    pub poll_destination: extern "C" fn(u8, u32) -> u32,
}

static WAYPOINT_API_V1: LarpPhoneWaypointV1 = LarpPhoneWaypointV1 {
    abi_version: 1,
    struct_size: std::mem::size_of::<LarpPhoneWaypointV1>() as u32,
    is_available: abi_waypoint_available,
    set_destination: abi_set_destination,
    clear_destination: abi_clear_destination,
    poll_destination: abi_poll_destination,
};

#[no_mangle]
pub extern "C" fn larp_phone_get_waypoint_v1() -> *const LarpPhoneWaypointV1 {
    &WAYPOINT_API_V1
}

extern "C" fn abi_waypoint_available() -> u8 {
    u8::from(win_host::waypoint_available())
}

extern "C" fn abi_set_destination(handle: u8, x: f32, y: f32, z: f32) -> u32 {
    request_destination(handle, Some([x, y, z]))
}

extern "C" fn abi_clear_destination(handle: u8) -> u32 {
    request_destination(handle, None)
}

fn request_destination(handle: u8, destination: Option<[f32; 3]>) -> u32 {
    if !win_host::waypoint_available() || !SERVICE.game_is_running(win_host::now_ms()) {
        return 0;
    }
    SERVICE.request_waypoint(handle, destination)
}

extern "C" fn abi_poll_destination(handle: u8, request: u32) -> u32 {
    SERVICE.waypoint_status(handle, request) as u32
}

#[cfg(windows)]
mod win_host {
    use std::sync::{atomic::Ordering, Mutex, OnceLock};
    use std::time::Instant;

    use larp_native::bank::LiveBank;
    use larp_native::image::GameImage;
    use larp_native::input::{namespace_to_tag, sample_live_key_mask, InputTracker, KeyCode};
    use larp_native::log::ModLogger;
    use larp_native::native::{hashes, NativeError, NativeRegistry, NativeValue, DEALERSHIP_SLICE_NATIVES};
    use larp_native::native_phone::{PhoneFocus, SharedNativePhone};
    use larp_native::notify::LiveNotifier;
    use larp_native::story::LiveStory;
    use larp_native::tick::{GameContext, TickRegistration};
    use larp_native::ui::ModNamespace;
    use larp_native::waypoint::{LiveWaypoint, Step};

    use super::service::{Game, Screen};

    /// How long a card stays up.
    const CARD_SECONDS: f32 = 6.5;

    pub(super) struct HostRuntime {
        pub(super) phone: &'static SharedNativePhone,
        registry: NativeRegistry,
        /// Optional features may be absent if their game bindings cannot be verified.
        bank: Option<LiveBank>,
        notifier: Option<LiveNotifier>,
        story: Option<LiveStory>,
        waypoint: Option<(LiveWaypoint, NativeRegistry)>,
        logger: ModLogger,
        started: Instant,
        tracker: Mutex<InputTracker>,
        _tick: TickRegistration,
    }

    unsafe impl Sync for HostRuntime {}
    unsafe impl Send for HostRuntime {}

    static HOST_RT: OnceLock<HostRuntime> = OnceLock::new();

    pub(super) fn active_phone() -> Option<&'static SharedNativePhone> {
        let rt = HOST_RT.get()?;
        let hub = rt._tick.hub()?;
        (!hub.failed_open.load(Ordering::Acquire)).then_some(rt.phone)
    }

    pub(super) fn waypoint_available() -> bool {
        active_phone().is_some() && HOST_RT.get().is_some_and(|rt| rt.waypoint.is_some() && rt.story.is_some())
    }

    pub(super) fn log(line: &str) {
        if let Some(rt) = HOST_RT.get() {
            rt.logger.info(line);
        }
    }

    /// The clock the host's ticks and apps' calls are timed by.
    pub(super) fn now_ms() -> u64 {
        HOST_RT.get().map_or(0, |rt| rt.started.elapsed().as_millis() as u64)
    }

    /// The game during one script tick.
    struct LiveGame<'a> {
        rt: &'a HostRuntime,
        ctx: GameContext,
    }

    impl LiveGame<'_> {
        fn ask(&self, native: u64, args: &[NativeValue]) -> Option<NativeValue> {
            self.ctx.call(&self.rt.registry, native, args).ok()
        }

        fn world_actions_blocked(&self) -> bool {
            let player = [NativeValue::Int(0)];
            self.rt.story.is_none_or(|story| story.mission_active())
                || self.ask(hashes::IS_PLAYER_PLAYING, &player) != Some(NativeValue::Bool(true))
                || self.ask(hashes::IS_PLAYER_DEAD, &player) != Some(NativeValue::Bool(false))
        }

        /// Whether there is a player character, as there is not in menus and while loading.
        fn has_player(&self) -> bool {
            matches!(self.ask(hashes::PLAYER_PED_ID, &[]), Some(NativeValue::Handle(h)) if h.is_valid())
        }
    }

    impl Game for LiveGame<'_> {
        fn set_app_open(&self, handle: u8, open: bool) {
            self.rt.phone.set_app_open_handle(handle, open);
        }

        fn show(&self, handle: u8, screen: &Screen) -> bool {
            let phone = self.rt.phone;
            match screen {
                // SAFETY: `with_c` lends strings and arrays that live until it returns.
                Screen::List(list) => {
                    list.with_c(|desc| unsafe { phone.render_list_screen_handle(handle, desc) })
                }
                Screen::Splash(splash) => {
                    splash.with_c(|desc| unsafe { phone.render_splash_screen_handle(handle, desc) })
                }
                // SAFETY: `Screen::copy_pixels` made the buffer `width * height * 4` bytes long.
                Screen::Pixels { rgba, width, height } => unsafe {
                    phone.upload_app_screen_handle(handle, rgba.as_ptr(), *width, *height)
                },
            }
        }

        fn is_phone_open(&self) -> bool {
            self.rt.phone.is_phone_open()
        }

        fn phone_focus(&self) -> PhoneFocus {
            self.rt.phone.focus()
        }

        fn hold_buttons(&self, hold: bool) {
            let Some(hub) = self.ctx.hub() else {
                return;
            };
            // Other mods, older builds too, act on a press only while no one else holds this. Police
            // response has no controls, so its tag is free to mean "an app has the buttons".
            let tag = namespace_to_tag(ModNamespace::PoliceResponse);
            if hold {
                let _ = hub.acquire_shared_focus(tag);
            } else {
                hub.release_shared_focus(tag);
            }
        }

        fn post_card(&self, title: &str, body: &str) -> bool {
            // SAFETY: only reached from the host's script tick.
            self.rt
                .notifier
                .is_some_and(|n| unsafe { n.post_mobile_card(title, body, CARD_SECONDS) })
        }

        /// Also blocked when it cannot be told, or when no card could say what happened.
        fn money_blocked(&self) -> bool {
            self.rt.notifier.is_none() || self.world_actions_blocked()
        }

        fn waypoint_blocked(&self) -> bool {
            self.world_actions_blocked()
                || self.rt.waypoint.as_ref().is_none_or(|(_, controls)| {
                    self.ctx.call(controls, hashes::IS_PLAYER_CONTROL_ON, &[NativeValue::Int(0)])
                        != Ok(NativeValue::Bool(true))
                })
        }

        fn read_waypoint(&self) -> Result<Option<[f32; 3]>, NativeError> {
            self.rt.waypoint.as_ref().ok_or(NativeError::ImageUnbound)?.0.read(self.ctx)
        }

        fn write_waypoint(&self, step: Step) -> bool {
            self.rt.waypoint.as_ref().is_some_and(|(map, _)| map.apply_navigation(self.ctx, step))
        }

        fn bank_balance(&self) -> Option<u64> {
            // SAFETY: only reached from the host's script tick.
            self.rt.bank.and_then(|bank| unsafe { bank.read_bank_balance() })
        }

        fn move_money(&self, delta: i64) -> Option<u64> {
            // SAFETY: only reached from the host's script tick.
            self.rt.bank.and_then(|bank| unsafe { bank.apply_bank_delta(delta) })
        }

        fn log(&self, line: &str) {
            self.rt.logger.info(line);
        }
    }

    fn on_host_tick(ctx: GameContext) {
        let Some(rt) = HOST_RT.get() else {
            return;
        };
        // In menus and while loading there is nothing to draw on, and the game is left alone.
        let game = LiveGame { rt, ctx };
        if !game.has_player() {
            super::service().suspend(&game);
            return;
        }
        let (up_held, down_held) = if let Ok(mut tr) = rt.tracker.try_lock() {
            let snap = tr.sample(sample_live_key_mask());
            (
                snap.edge(KeyCode::Up).down || snap.edge(KeyCode::PadUp).down,
                snap.edge(KeyCode::Down).down || snap.edge(KeyCode::PadDown).down,
            )
        } else {
            (false, false)
        };
        rt.phone.tick(ctx.tick_number(), up_held, down_held);
        super::service().tick(&game, now_ms());
    }

    pub(super) fn start_host(image: GameImage) {
        let logger = ModLogger::open_named("phone_host");
        let Ok(tick) = TickRegistration::install(&image, on_host_tick) else {
            logger.warn("script_tick install/chain refused; remaining inactive");
            return;
        };
        let Some(hub) = tick.hub() else {
            return;
        };
        let Some(phone) = SharedNativePhone::get_or_init(
            hub,
            image.base().as_ptr() as usize,
            image.size_of_image(),
        ) else {
            logger.warn("the phone could not be hooked; remaining inactive");
            return;
        };
        if !phone.hooks_ready() {
            logger.warn(&format!("required phone hooks unavailable: {}", phone.status_summary()));
            return;
        }
        const PLAYER_NATIVES: [u64; 3] =
            [hashes::PLAYER_PED_ID, hashes::IS_PLAYER_PLAYING, hashes::IS_PLAYER_DEAD];
        let player_specs: Vec<_> = DEALERSHIP_SLICE_NATIVES.iter().copied()
            .filter(|spec| PLAYER_NATIVES.contains(&spec.hash))
            .collect();
        let Some(registry) = (player_specs.len() == PLAYER_NATIVES.len())
            .then(|| NativeRegistry::bind_from_image(&image, &player_specs).ok())
            .flatten()
        else {
            logger.warn("required player natives unavailable; remaining inactive");
            return;
        };
        let bank = LiveBank::bind(&image);
        let notifier = LiveNotifier::bind(&image);
        let story = LiveStory::bind(&image);
        let waypoint = LiveWaypoint::bind_navigation(&image).zip(
            DEALERSHIP_SLICE_NATIVES.iter()
                .find(|spec| spec.hash == hashes::IS_PLAYER_CONTROL_ON)
                .and_then(|spec| NativeRegistry::bind_from_image(&image, std::slice::from_ref(spec)).ok()),
        );
        logger.info(&format!(
            "host ready on {}: bank_ok={} notify_ok={} story_ok={} waypoint_ok={} phone=[{}]",
            image.module_name(),
            bank.is_some(),
            notifier.is_some(),
            story.is_some(),
            waypoint.is_some(),
            phone.status_summary()
        ));
        super::service().keep_records_in(
            std::env::var_os("LOCALAPPDATA")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join("larp")
                .join("sandbox-saves")
                .join("sdk"),
        );
        let _ = HOST_RT.set(HostRuntime {
            phone,
            registry,
            bank,
            notifier,
            story,
            waypoint,
            logger,
            started: Instant::now(),
            tracker: Mutex::new(InputTracker::new()),
            _tick: tick,
        });
    }
}

#[cfg(not(windows))]
mod win_host {
    use larp_native::native_phone::SharedNativePhone;

    pub(super) fn active_phone() -> Option<&'static SharedNativePhone> {
        None
    }

    pub(super) fn waypoint_available() -> bool { false }

    pub(super) fn log(_line: &str) {}

    pub(super) fn now_ms() -> u64 {
        0
    }
}

extern "C" fn api_is_ready() -> u8 {
    u8::from(win_host::active_phone().is_some())
}

extern "C" fn api_is_phone_open() -> u8 {
    u8::from(win_host::active_phone().is_some_and(|p| p.is_phone_open()))
}

extern "C" fn api_is_app_open() -> u8 {
    u8::from(win_host::active_phone().is_some_and(|p| p.is_app_open()))
}

/// # Safety
/// `text` is null or a NUL-terminated string.
unsafe fn utf8<'a>(text: *const c_char) -> Option<&'a str> {
    if text.is_null() {
        None
    } else {
        unsafe { CStr::from_ptr(text) }.to_str().ok()
    }
}

unsafe extern "C" fn api_register_app(
    name_utf8: *const c_char,
    icon_rgba_128x128: *const u8,
    accent_top_rgb: u32,
    accent_bottom_rgb: u32,
    order: u32,
) -> u8 {
    let Some(p) = win_host::active_phone() else {
        return 0;
    };
    let Some(name) = (unsafe { utf8(name_utf8) }) else {
        return 0;
    };
    let handle = SERVICE.register(name, || unsafe {
        p.register_custom_app(name_utf8, icon_rgba_128x128, accent_top_rgb, accent_bottom_rgb, order)
    });
    if handle != 0 {
        win_host::log(&format!("app registered: '{}' handle={handle}", name.trim()));
    }
    handle
}

extern "C" fn api_poll_launch(handle: u8) -> u8 {
    u8::from(win_host::active_phone().is_some_and(|p| p.poll_launch_handle(handle)))
}

extern "C" fn api_set_app_open(handle: u8, open: u8) {
    SERVICE.set_app_open(handle, open != 0);
}

extern "C" fn api_poll_input(handle: u8) -> u32 {
    // Read even while the game stands still, so that a key held through it is not taken as new.
    let pressed = win_host::active_phone().map_or(0, |p| p.poll_input_handle(handle));
    if SERVICE.game_is_running(win_host::now_ms()) {
        pressed
    } else {
        0
    }
}

unsafe extern "C" fn api_upload_screen_rgba(
    handle: u8,
    rgba: *const u8,
    width: u32,
    height: u32,
) -> u8 {
    let screen = unsafe { Screen::copy_pixels(rgba, width, height) };
    u8::from(screen.is_some_and(|screen| SERVICE.show(handle, screen)))
}

unsafe extern "C" fn api_render_list_screen(handle: u8, desc: *const LarpPhoneListC) -> u8 {
    let Some(desc) = (unsafe { desc.as_ref() }) else {
        return 0;
    };
    let list = unsafe { ListScreen::copy_of(desc) };
    u8::from(SERVICE.show(handle, Screen::List(list)))
}

unsafe extern "C" fn api_render_splash_screen(handle: u8, desc: *const LarpPhoneSplashC) -> u8 {
    let Some(desc) = (unsafe { desc.as_ref() }) else {
        return 0;
    };
    let splash = unsafe { SplashScreen::copy_of(desc) };
    u8::from(SERVICE.show(handle, Screen::Splash(splash)))
}

unsafe extern "C" fn api_post_card(handle: u8, body_utf8: *const c_char) -> u8 {
    u8::from(unsafe { utf8(body_utf8) }.is_some_and(|body| SERVICE.post_card(handle, body)))
}

unsafe extern "C" fn api_read_bank_balance(balance_out: *mut u64) -> u8 {
    match (SERVICE.bank_balance(), unsafe { balance_out.as_mut() }) {
        (Some(balance), Some(out)) => {
            *out = balance;
            1
        }
        _ => 0,
    }
}

unsafe extern "C" fn api_request_charge(handle: u8, amount: u32, reason: *const c_char) -> u32 {
    SERVICE.request_charge(handle, amount, unsafe { utf8(reason) }.unwrap_or_default())
}

unsafe extern "C" fn api_request_payment(handle: u8, amount: u32, reason: *const c_char) -> u32 {
    SERVICE.request_payment(handle, amount, unsafe { utf8(reason) }.unwrap_or_default())
}

extern "C" fn api_poll_money(handle: u8, request: u32) -> u32 {
    SERVICE.money_status(handle, request) as u32
}

unsafe extern "C" fn api_save_record(
    handle: u8,
    record_utf8: *const c_char,
    data: *const u8,
    len: u32,
) -> u8 {
    let Some(record) = (unsafe { utf8(record_utf8) }) else {
        return 0;
    };
    // Checked before the slice is made, so that a wild length is never read.
    if len as usize > service::MAX_RECORD_BYTES || (data.is_null() && len != 0) {
        return 0;
    }
    let data = if len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(data, len as usize) }
    };
    u8::from(SERVICE.save_record(handle, record, data))
}

unsafe extern "C" fn api_load_record(
    handle: u8,
    record_utf8: *const c_char,
    buf: *mut u8,
    cap: u32,
    len_out: *mut u32,
) -> u32 {
    let mut found_len = 0;
    let result = match unsafe { utf8(record_utf8) }.map(|r| SERVICE.load_record(handle, r)) {
        Some(Ok(Some(data))) => {
            found_len = data.len() as u32;
            if data.len() > cap as usize || (buf.is_null() && !data.is_empty()) {
                LOAD_TOO_SMALL
            } else {
                if !data.is_empty() {
                    unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), buf, data.len()) };
                }
                LOAD_OK
            }
        }
        Some(Ok(None)) => LOAD_NOT_FOUND,
        _ => LOAD_FAILED,
    };
    if let Some(out) = unsafe { len_out.as_mut() } {
        *out = found_len;
    }
    result
}

#[cfg(windows)]
larp_native::define_dll_entry!(win_host::start_host);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exported_v1_api_reports_valid_abi_and_dimensions() {
        let ptr = larp_phone_get_api_v1();
        assert!(!ptr.is_null());
        let api = unsafe { &*ptr };
        assert_eq!(api.abi_version, LARP_PHONE_ABI_VERSION);
        assert_eq!(api.struct_size as usize, std::mem::size_of::<LarpPhoneApiV1>());
        assert_eq!(api.canvas_width, 512);
        assert_eq!(api.canvas_height, 1024);
        assert_eq!(api.icon_size, 128);
        assert_eq!(api.safe_top_px, 264);
    }
}
