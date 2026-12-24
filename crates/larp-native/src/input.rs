//! Keyboard/controller edge tracking and namespaced input ownership across standalone DLLs.
//!
//! Ensures two simultaneously loaded feature DLLs (for example walk-in dealerships and
//! jobs/garage) cannot both consume a purchase keypress or fight over menu navigation on
//! the same frame.

use crate::ui::ModNamespace;

/// Logical keyboard and controller inputs tracked by standalone mods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum KeyCode {
    Enter = 0,
    InteractE = 1,
    Back = 2,
    Up = 3,
    Down = 4,
    Left = 5,
    Right = 6,
    F4 = 7,
    F5 = 8,
    F6 = 9,
    F7 = 16,
    Space = 17,
    /// The physical D-pad button, without the phone's stick and shoulder aliases.
    DpadRight = 18,
    PadConfirmA = 10,
    PadCancelB = 11,
    PadUp = 12,
    PadDown = 13,
    PadLeft = 14,
    PadRight = 15,
}

impl KeyCode {
    pub const fn bit(self) -> u32 {
        1u32 << (self as u8)
    }

    /// Returns `true` when this key represents either keyboard confirm (`Enter`/`E`) or
    /// controller confirm (`A`).
    pub const fn is_confirm(self) -> bool {
        matches!(self, Self::Enter | Self::Space | Self::InteractE | Self::PadConfirmA)
    }
}

/// Per-frame edge state for a single key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyEdge {
    pub down: bool,
    pub just_pressed: bool,
    pub just_released: bool,
}

/// Tracks previous-frame vs current-frame key masks to produce clean rising/falling edges.
#[derive(Debug, Clone, Default)]
pub struct InputTracker {
    prev_mask: u32,
}

impl InputTracker {
    pub const fn new() -> Self {
        Self { prev_mask: 0 }
    }

    /// Advances the tracker with the newly sampled raw key bitmask and returns an
    /// [`InputSnapshot`] for the current tick.
    pub fn sample(&mut self, current_mask: u32) -> InputSnapshot {
        let just_pressed = current_mask & !self.prev_mask;
        let just_released = !current_mask & self.prev_mask;
        self.prev_mask = current_mask;
        InputSnapshot {
            down_mask: current_mask,
            just_pressed_mask: just_pressed,
            just_released_mask: just_released,
            consumed_mask: 0,
            focused_owner: None,
        }
    }
}

/// Per-frame input snapshot with single-consumer edge claiming and modal focus arbitration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InputSnapshot {
    down_mask: u32,
    just_pressed_mask: u32,
    just_released_mask: u32,
    consumed_mask: u32,
    focused_owner: Option<ModNamespace>,
}

impl InputSnapshot {
    /// Creates an empty snapshot with no keys pressed.
    pub const fn empty() -> Self {
        Self {
            down_mask: 0,
            just_pressed_mask: 0,
            just_released_mask: 0,
            consumed_mask: 0,
            focused_owner: None,
        }
    }

    /// Sets the namespace currently holding exclusive modal UI focus for this frame.
    pub fn set_focused_owner(&mut self, owner: Option<ModNamespace>) {
        self.focused_owner = owner;
    }

    /// Returns the namespace holding modal focus, if any.
    pub const fn focused_owner(&self) -> Option<ModNamespace> {
        self.focused_owner
    }

    /// Reads the raw edge state of `key` (ignoring consumption and focus).
    pub const fn edge(&self, key: KeyCode) -> KeyEdge {
        let b = key.bit();
        KeyEdge {
            down: (self.down_mask & b) != 0,
            just_pressed: (self.just_pressed_mask & b) != 0,
            just_released: (self.just_released_mask & b) != 0,
        }
    }

    /// Returns `true` if `namespace` is allowed to read/consume interactive keys this frame.
    pub fn can_use_input(&self, namespace: ModNamespace) -> bool {
        match self.focused_owner {
            None => true,
            Some(owner) => owner == namespace,
        }
    }

    /// Attempts to consume a rising-edge keypress for `namespace`.
    ///
    /// Returns `true` at most once per frame for `key`, and returns `false` if another
    /// namespace currently holds modal focus or already consumed the key on this frame.
    pub fn consume_pressed(&mut self, namespace: ModNamespace, key: KeyCode) -> bool {
        if !self.can_use_input(namespace) {
            return false;
        }
        let b = key.bit();
        if (self.just_pressed_mask & b) == 0 || (self.consumed_mask & b) != 0 {
            return false;
        }
        self.consumed_mask |= b;
        true
    }

    /// Returns `true` if `key` has already been consumed on this frame.
    pub const fn is_consumed(&self, key: KeyCode) -> bool {
        (self.consumed_mask & key.bit()) != 0
    }
}

/// Coordinates exclusive modal menu focus across simultaneously loaded standalone mods.
#[derive(Debug, Default)]
pub struct InputArbiter {
    focused: Option<ModNamespace>,
}

impl InputArbiter {
    pub const fn new() -> Self {
        Self { focused: None }
    }

    /// Attempts to claim exclusive UI focus for `namespace`.
    /// Succeeds if no other namespace currently holds focus (or if `namespace` already holds it).
    pub fn acquire_focus(&mut self, namespace: ModNamespace) -> bool {
        match self.focused {
            None => {
                self.focused = Some(namespace);
                true
            }
            Some(owner) => owner == namespace,
        }
    }

    /// Releases focus if currently held by `namespace`.
    pub fn release_focus(&mut self, namespace: ModNamespace) {
        if self.focused == Some(namespace) {
            self.focused = None;
        }
    }

    /// Returns the namespace that currently holds exclusive focus, if any.
    pub const fn focused(&self) -> Option<ModNamespace> {
        self.focused
    }

    /// Binds the current focus owner into an [`InputSnapshot`] for a tick.
    pub fn apply_to(&self, snapshot: &mut InputSnapshot) {
        snapshot.set_focused_owner(self.focused);
    }

    /// Synchronizes local arbiter state from the process-local [`crate::hook::OwnedTickHub`]
    /// so simultaneously loaded standalone DLLs never fight over modal UI focus.
    pub fn sync_from_hub(&mut self, hub: &crate::hook::OwnedTickHub) {
        self.focused = namespace_from_tag(hub.shared_focus_tag());
    }

    /// Pushes this mod's focus transition back to the process-local [`crate::hook::OwnedTickHub`].
    pub fn sync_to_hub(&self, hub: &crate::hook::OwnedTickHub, my_ns: ModNamespace) {
        let tag = namespace_to_tag(my_ns);
        if self.focused == Some(my_ns) {
            let _ = hub.acquire_shared_focus(tag);
        } else {
            hub.release_shared_focus(tag);
        }
    }
}

pub const fn namespace_to_tag(ns: ModNamespace) -> u8 {
    match ns {
        ModNamespace::WalkInDealers => 1,
        ModNamespace::RentBusinesses => 2,
        ModNamespace::CareerGarage => 3,
        ModNamespace::Homes => 4,
        ModNamespace::PoliceResponse => 5,
    }
}

pub const fn namespace_from_tag(tag: u8) -> Option<ModNamespace> {
    match tag {
        1 => Some(ModNamespace::WalkInDealers),
        2 => Some(ModNamespace::RentBusinesses),
        3 => Some(ModNamespace::CareerGarage),
        4 => Some(ModNamespace::Homes),
        5 => Some(ModNamespace::PoliceResponse),
        _ => None,
    }
}

/// Samples current Windows keyboard (`GetAsyncKeyState`) and controller (`XInputGetState`,
/// dynamically loaded from `xinput1_4.dll` / `xinput9_1_0.dll`) bitmask into [`KeyCode`] bits.
#[cfg(windows)]
pub fn sample_live_key_mask() -> u32 {
    use std::ffi::c_void;
    use std::sync::OnceLock;

    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(vkey: i32) -> i16;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryA(name: *const u8) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    }

    #[repr(C)]
    #[derive(Default)]
    struct XInputGamepad {
        buttons: u16,
        left_trigger: u8,
        right_trigger: u8,
        thumb_lx: i16,
        thumb_ly: i16,
        thumb_rx: i16,
        thumb_ry: i16,
    }
    #[repr(C)]
    #[derive(Default)]
    struct XInputState {
        packet_number: u32,
        gamepad: XInputGamepad,
    }
    type XInputGetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;

    static XINPUT_FN: OnceLock<Option<XInputGetStateFn>> = OnceLock::new();
    let xinput = *XINPUT_FN.get_or_init(|| {
        for dll in [b"xinput1_4.dll\0".as_slice(), b"xinput9_1_0.dll\0".as_slice()] {
            let h = unsafe { LoadLibraryA(dll.as_ptr()) };
            if !h.is_null() {
                let proc = unsafe { GetProcAddress(h, c"XInputGetState".as_ptr().cast()) };
                if !proc.is_null() {
                    return Some(unsafe { std::mem::transmute::<*mut c_void, XInputGetStateFn>(proc) });
                }
            }
        }
        None
    });

    let down = |vk: i32| (unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000) != 0;
    let mut mask = 0u32;
    if down(0x0D) { mask |= KeyCode::Enter.bit(); }      // VK_RETURN
    if down(0x20) { mask |= KeyCode::Space.bit(); }      // VK_SPACE (GTA VI phone Select)
    if down(0x45) { mask |= KeyCode::InteractE.bit(); }  // 'E'
    if down(0x11) || down(0x08) || down(0x1B) { mask |= KeyCode::Back.bit(); } // VK_CONTROL (GTA VI phone Back) / Backspace / Esc
    if down(0x26) { mask |= KeyCode::Up.bit(); }         // VK_UP
    if down(0x28) { mask |= KeyCode::Down.bit(); }       // VK_DOWN
    if down(0x25) { mask |= KeyCode::Left.bit(); }       // VK_LEFT
    if down(0x27) { mask |= KeyCode::Right.bit(); }      // VK_RIGHT
    if down(0x73) { mask |= KeyCode::F4.bit(); }         // VK_F4
    if down(0x74) { mask |= KeyCode::F5.bit(); }         // VK_F5
    if down(0x75) { mask |= KeyCode::F6.bit(); }         // VK_F6
    if down(0x76) { mask |= KeyCode::F7.bit(); }         // VK_F7

    if let Some(get_state) = xinput {
        let mut st = XInputState::default();
        if unsafe { get_state(0, &mut st) } == 0 {
            let b = st.gamepad.buttons;
            if (b & 0x1000) != 0 { mask |= KeyCode::PadConfirmA.bit(); } // A
            if (b & 0x2000) != 0 { mask |= KeyCode::PadCancelB.bit(); }  // B
            if (b & 0x0001) != 0 || st.gamepad.thumb_ly > 16_384 { mask |= KeyCode::PadUp.bit(); }
            if (b & 0x0002) != 0 || st.gamepad.thumb_ly < -16_384 { mask |= KeyCode::PadDown.bit(); }
            if (b & 0x0004) != 0 || (b & 0x0100) != 0 || st.gamepad.thumb_lx < -16_384 { mask |= KeyCode::PadLeft.bit(); }  // DPAD_LEFT / LB / Left stick
            if (b & 0x0008) != 0 { mask |= KeyCode::DpadRight.bit(); }
            if (b & 0x0008) != 0 || (b & 0x0200) != 0 || st.gamepad.thumb_lx > 16_384 { mask |= KeyCode::PadRight.bit(); }  // DPAD_RIGHT / RB / Left stick
        }
    }
    mask
}

#[cfg(not(windows))]
pub fn sample_live_key_mask() -> u32 {
    0
}
