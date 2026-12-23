use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

use larp_native::image::GameImage;
use larp_native::input::{sample_live_key_mask, KeyCode};
use larp_native::log::ModLogger;
use larp_native::native::{hashes, NativeRegistry, NativeValue, DEALERSHIP_SLICE_NATIVES};
use larp_native::native_phone::SharedNativePhone;
use larp_native::notify::LiveNotifier;
use larp_native::story::LiveStory;
use larp_native::tick::{GameContext, TickRegistration};
use larp_native::ui::ModNamespace;

use crate::launch_flow::{on_select, open_homestead, GameControls, Key, Selected, State, NOT_INSTALLED};

// HUD screen table and visibility fields from VISE's 1.0.2.1 pause-menu research
// (MIT, see THIRD-PARTY.md). Read the displayed screen, since the simulation's
// menu-pause flag does not reliably reflect the stock LarpCity pause menu.
const HUD_SCREEN_MANAGER_RVA: u32 = 0x0999_ABD8;
const SCREEN_COMPONENT_DATA_RVA: u32 = 0x04DF_8430;
const SCREEN_COMPONENT_DATA_CODE: [u8; 5] = [0x48, 0x8D, 0x41, 0x18, 0xC3];
const PAUSE_MENU_HASH: u32 = 0x01C4_6AD2;
const MAX_HUD_SCREENS: usize = 512;
// GET_FRAME_COUNT reads this 1.0.2.1 counter. The phone bridge ignores Exit
// for 18 game frames after releasing an app's ownership of the phone.
const GAME_FRAME_RVA: usize = 0x0ABB_EF44;
const PHONE_EXIT_GRACE_FRAMES: u32 = 18;
const POLL_PERIOD: Duration = Duration::from_millis(15);
const WAIT_LIMIT: Duration = Duration::from_secs(2);
const KEY_DOWN_TIME: Duration = Duration::from_millis(70);
const KEYEVENTF_KEYUP: u32 = 2;
const INPUT_KEYBOARD: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy)]
struct KeyboardInput {
    virtual_key: u16,
    scan_code: u16,
    flags: u32,
    time: u32,
    extra_info: usize,
}

#[repr(C)]
union InputPayload {
    keyboard: KeyboardInput,
    mouse_storage: [usize; 4],
}

#[repr(C)]
struct Input {
    kind: u32,
    payload: InputPayload,
}

const _: () = assert!(std::mem::size_of::<Input>() == 40);

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn GetCurrentProcessId() -> u32;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn ReadProcessMemory(
        process: *mut c_void,
        base: *const c_void,
        buffer: *mut c_void,
        size: usize,
        bytes_read: *mut usize,
    ) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn GetForegroundWindow() -> *mut c_void;
    fn GetWindowThreadProcessId(window: *mut c_void, pid: *mut u32) -> u32;
    fn GetAsyncKeyState(key: i32) -> i16;
    fn SendInput(count: u32, inputs: *const Input, size: i32) -> u32;
}

fn game_is_foreground() -> bool {
    let mut pid = 0;
    // Only send the game's documented shortcuts while the game owns the foreground window.
    unsafe {
        let window = GetForegroundWindow();
        !window.is_null()
            && GetWindowThreadProcessId(window, &mut pid) != 0
            && pid == GetCurrentProcessId()
    }
}

fn send_key(virtual_key: u16, flags: u32) -> bool {
    // Initialize the whole Win64 INPUT union, including the unused mouse-sized storage.
    let mut input = Input {
        kind: INPUT_KEYBOARD,
        payload: InputPayload {
            mouse_storage: [0; 4],
        },
    };
    input.payload.keyboard = KeyboardInput {
        virtual_key,
        scan_code: 0,
        flags,
        time: 0,
        extra_info: 0,
    };
    unsafe { SendInput(1, &input, std::mem::size_of::<Input>() as i32) == 1 }
}

fn read_memory(address: usize, value: &mut [u8]) -> bool {
    let mut bytes = 0;
    // ReadProcessMemory safely fails when the HUD frees or replaces an object.
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as *const c_void,
            value.as_mut_ptr().cast(),
            value.len(),
            &mut bytes,
        )
    };
    ok != 0 && bytes == value.len()
}

fn read_bytes<const N: usize>(address: usize) -> Option<[u8; N]> {
    let mut value = [0; N];
    read_memory(address, &mut value).then_some(value)
}

fn read_pointer(base: usize, offset: usize) -> Option<usize> {
    let pointer = usize::from_le_bytes(read_bytes(base.checked_add(offset)?)?);
    (pointer != 0).then_some(pointer)
}

#[derive(Clone, Copy)]
struct PauseScreen {
    manager_slot: usize,
    component_data_getter: usize,
}

impl PauseScreen {
    fn bind(image: &GameImage) -> Option<Self> {
        let rva = HUD_SCREEN_MANAGER_RVA as usize;
        if rva + std::mem::size_of::<usize>() > image.size_of_image() {
            return None;
        }
        Some(Self {
            manager_slot: image.base().as_ptr() as usize + rva,
            component_data_getter: image
                .check(SCREEN_COMPONENT_DATA_RVA, &SCREEN_COMPONENT_DATA_CODE)
                .ok()?
                .as_ptr() as usize,
        })
    }

    fn visibility(self) -> Option<bool> {
        let manager = read_pointer(self.manager_slot, 0)?;
        let count = usize::from(u16::from_le_bytes(read_bytes(manager.checked_add(0x28)?)?));
        if count > MAX_HUD_SCREENS {
            return None;
        }
        let entries = read_pointer(manager, 0x20)?;
        let mut table = [0; MAX_HUD_SCREENS * 16];
        let active = &mut table[..count * 16];
        if !read_memory(entries, active) {
            return None;
        }
        let entry = active
            .as_chunks::<16>()
            .0
            .iter()
            .find(|entry| entry[..4] == PAUSE_MENU_HASH.to_le_bytes())?;
        let component = usize::from_le_bytes(entry[8..16].try_into().ok()?);
        let vtable = read_pointer(component, 0)?;
        if read_pointer(vtable, 0x28)? != self.component_data_getter {
            return None;
        }
        let [low, b1, b2, b3, hidden_lo, hidden_hi, state] =
            read_bytes(component.checked_add(0x34)?)?;
        let visibility = u32::from_le_bytes([low, b1, b2, b3]);
        Some(
            state == 2
                && hidden_lo == 0
                && hidden_hi == 0
                && (visibility & 2 != 0 || visibility & 1 == 0),
        )
    }
}

struct Controls {
    phone: &'static SharedNativePhone,
    pause_screen: PauseScreen,
    game_frame: usize,
    phone_exit_frame: u32,
}

impl GameControls for Controls {
    fn reached(&self, state: State) -> bool {
        if !game_is_foreground() {
            return false;
        }
        match state {
            State::SelectReleased => {
                let select =
                    KeyCode::Enter.bit() | KeyCode::Space.bit() | KeyCode::PadConfirmA.bit();
                sample_live_key_mask() & select == 0
            }
            State::PhoneInputsReady => {
                !self.phone.is_app_open()
                    && read_bytes(self.game_frame)
                        .map(u32::from_le_bytes)
                        .is_some_and(|frame| frame >= self.phone_exit_frame)
            }
            State::PhoneClosed => !self.phone.is_phone_open(),
            State::Paused => self.pause_screen.visibility() == Some(true),
        }
    }

    fn wait_for(&self, state: State) -> bool {
        let start = Instant::now();
        while game_is_foreground() && start.elapsed() < WAIT_LIMIT {
            if self.reached(state) {
                return true;
            }
            thread::sleep(POLL_PERIOD);
        }
        false
    }

    fn tap(&self, key: Key) -> bool {
        let vk = match key {
            Key::Back => 0x08,      // Backspace, LarpCity's default Cancel
            Key::Pause => 0x1B,     // Esc, LarpCity's default Menu
            Key::Homestead => 0x48, // H, Homestead's default shortcut
        };
        if !game_is_foreground()
            || self.phone.is_app_open()
            || (key == Key::Back && !self.reached(State::PhoneInputsReady))
            || (key == Key::Homestead && !self.reached(State::Paused))
            || [0x10, 0x11, 0x12, vk]
                .into_iter()
                .any(|v| unsafe { GetAsyncKeyState(i32::from(v)) < 0 })
            || !send_key(vk, 0)
        {
            return false;
        }
        thread::sleep(KEY_DOWN_TIME);
        send_key(vk, KEYEVENTF_KEYUP)
    }
}

struct Runtime {
    phone: &'static SharedNativePhone,
    handle: u8,
    pause_screen: PauseScreen,
    game_frame: usize,
    registry: NativeRegistry,
    story: LiveStory,
    notifier: Option<LiveNotifier>,
    launching: AtomicBool,
    logger: ModLogger,
    _tick: TickRegistration,
}

static RUNTIME: OnceLock<Runtime> = OnceLock::new();

fn on_live_tick(ctx: GameContext) {
    let Some(rt) = RUNTIME.get() else { return };
    let keys = sample_live_key_mask();
    rt.phone.tick(
        ctx.tick_number(),
        keys & (KeyCode::Up.bit() | KeyCode::PadUp.bit()) != 0,
        keys & (KeyCode::Down.bit() | KeyCode::PadDown.bit()) != 0,
    );
    if !rt.phone.poll_launch_handle(rt.handle) {
        return;
    }
    // The bridge opened the app on Select and disabled input. This tile has no
    // screen of its own. Always release its ownership, even when launch is refused.
    rt.phone.set_app_open_handle(rt.handle, false);
    let is_playing =
        ctx.call(&rt.registry, hashes::IS_PLAYER_PLAYING, &[NativeValue::Int(0)]) == Ok(NativeValue::Bool(true));
    match on_select(is_homestead_loaded(), is_playing && !rt.story.mission_active()) {
        Selected::Open => {}
        Selected::NotNow => {
            rt.logger
                .info("Homestead shortcut is available in free roam");
            return;
        }
        Selected::SayNotInstalled => {
            // SAFETY: this runs inside a validated script tick.
            let posted = rt
                .notifier
                .is_some_and(|n| unsafe { n.post_mobile_card("Homestead", NOT_INSTALLED, 6.5) });
            rt.logger
                .info(&format!("Homestead is not installed (told: {posted})"));
            return;
        }
    }
    let Some(frame) = read_bytes(rt.game_frame).map(u32::from_le_bytes) else {
        rt.logger
            .warn("phone controls released; game frame counter unavailable");
        return;
    };
    if rt.launching.swap(true, Ordering::AcqRel) {
        return;
    }
    rt.logger
        .info("Homestead phone tile selected; restoring phone controls");
    if thread::Builder::new()
        .name("homestead-shortcut".into())
        .spawn(move || {
            let controls = Controls {
                phone: rt.phone,
                pause_screen: rt.pause_screen,
                game_frame: rt.game_frame,
                phone_exit_frame: frame.saturating_add(PHONE_EXIT_GRACE_FRAMES),
            };
            match open_homestead(&controls) {
                Ok(()) => rt.logger.info("H sent in the pause menu"),
                Err(reason) => rt
                    .logger
                    .warn(&format!("Homestead shortcut stopped: {reason}")),
            }
            rt.launching.store(false, Ordering::Release);
        })
        .is_err()
    {
        rt.launching.store(false, Ordering::Release);
        rt.logger.warn("could not start the shortcut worker");
    }
}

fn icon() -> Vec<u8> {
    let mut pixels = vec![0; 128 * 128 * 4];
    for y in 0..128usize {
        for x in 0..128usize {
            let radius = (x as i32 - 64).pow(2) + (y as i32 - 64).pow(2);
            if radius > 60 * 60 {
                continue;
            }
            let letter = (35..94).contains(&y)
                && ((36..47).contains(&x)
                    || (81..92).contains(&x)
                    || ((59..70).contains(&y) && (47..81).contains(&x)));
            let rgb = if letter {
                [245, 218, 166, 255]
            } else {
                [57, 34, 68, 255]
            };
            let offset = (y * 128 + x) * 4;
            pixels[offset..offset + 4].copy_from_slice(&rgb);
        }
    }
    pixels
}

/// Asked anew each time, as mods load in any order.
fn is_homestead_loaded() -> bool {
    let module_name: Vec<u16> = "homestead.dll\0".encode_utf16().collect();
    // SAFETY: the name is a wide string that ends in 0.
    !unsafe { GetModuleHandleW(module_name.as_ptr()) }.is_null()
}

pub(crate) fn start_dll(image: GameImage) {
    let logger = ModLogger::open(ModNamespace::Homes);
    let Some(pause_screen) = PauseScreen::bind(&image) else {
        logger.warn("pause screen cannot be identified in this title image");
        return;
    };
    if GAME_FRAME_RVA + 4 > image.size_of_image() {
        logger.warn("frame data is outside the verified title image");
        return;
    }
    let Some(story) = LiveStory::bind(&image) else {
        logger.warn("story state unavailable; phone shortcut disabled");
        return;
    };
    let Some(spec) = DEALERSHIP_SLICE_NATIVES
        .iter()
        .find(|spec| spec.hash == hashes::IS_PLAYER_PLAYING)
    else {
        return;
    };
    let Ok(registry) = NativeRegistry::bind_from_image(&image, std::slice::from_ref(spec)) else {
        logger.warn("player state unavailable; phone shortcut disabled");
        return;
    };
    let Ok(tick) = TickRegistration::install(&image, on_live_tick) else {
        logger.warn("script tick registration refused");
        return;
    };
    let Some(hub) = tick.hub() else { return };
    let base = image.base().as_ptr() as usize;
    let Some(phone) = SharedNativePhone::get_or_init(hub, base, image.size_of_image()) else {
        logger.warn("phone bridge unavailable");
        return;
    };
    let pixels = icon();
    let handle = unsafe {
        phone.register_custom_app(
            c"Homestead".as_ptr(),
            pixels.as_ptr(),
            0x39_22_44,
            0x22_11_2A,
            0,
        )
    };
    if handle == 0 {
        logger.warn("Homestead phone tile registration refused");
        return;
    }
    logger.info(&format!(
        "registered Homestead phone shortcut, handle {handle}"
    ));
    let _ = RUNTIME.set(Runtime {
        phone,
        handle,
        pause_screen,
        game_frame: base + GAME_FRAME_RVA,
        registry,
        story,
        notifier: LiveNotifier::bind(&image),
        launching: AtomicBool::new(false),
        logger,
        _tick: tick,
    });
}
