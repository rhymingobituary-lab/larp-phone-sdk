//! An app's screen, copied out of its own memory so that it can be drawn later by the host's tick.

use std::ffi::{c_char, CStr, CString};

use larp_native::native_phone::{LarpPhoneListC, LarpPhoneRowC, LarpPhoneSplashC};

/// The most tabs and rows the phone draws.
const MAX_TABS: usize = 8;
const MAX_ROWS: usize = 256;
/// Larger raw screens than this are refused.
pub const MAX_PIXELS_SIDE: u32 = 2048;

pub enum Screen {
    List(ListScreen),
    Splash(SplashScreen),
    Pixels { rgba: Vec<u8>, width: u32, height: u32 },
}

pub struct ListScreen {
    title: CString,
    accent_top: u32,
    accent_bottom: u32,
    bank_balance: u64,
    show_bank: u8,
    tabs: Vec<CString>,
    active_tab: u32,
    /// Title, subtitle, badge and whether the row is enabled.
    rows: Vec<(CString, CString, CString, u8)>,
    selected: u32,
}

pub struct SplashScreen {
    word_a: CString,
    word_b: CString,
    tagline: CString,
    accent_top: u32,
    accent_bottom: u32,
    bright: u8,
}

/// # Safety
/// `text` is null or a NUL-terminated string.
unsafe fn owned(text: *const c_char) -> CString {
    if text.is_null() {
        CString::default()
    } else {
        unsafe { CStr::from_ptr(text) }.to_owned()
    }
}

/// # Safety
/// `items` is null or points to `count` items.
unsafe fn slice<'a, T>(items: *const T, count: u32, most: usize) -> &'a [T] {
    if items.is_null() {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(items, (count as usize).min(most)) }
    }
}

impl ListScreen {
    /// # Safety
    /// `desc` and everything it points to must be valid for the duration of the call.
    pub unsafe fn copy_of(desc: &LarpPhoneListC) -> Self {
        unsafe {
            Self {
                title: owned(desc.title),
                accent_top: desc.accent_top_rgb,
                accent_bottom: desc.accent_bottom_rgb,
                bank_balance: desc.bank_balance,
                show_bank: desc.show_bank,
                tabs: slice(desc.tabs, desc.tab_count, MAX_TABS).iter().map(|&t| owned(t)).collect(),
                active_tab: desc.active_tab,
                rows: slice(desc.rows, desc.row_count, MAX_ROWS)
                    .iter()
                    .map(|r| (owned(r.title), owned(r.subtitle), owned(r.badge), r.enabled))
                    .collect(),
                selected: desc.selected_index,
            }
        }
    }

    pub fn title(&self) -> String {
        self.title.to_string_lossy().into_owned()
    }

    /// Lends `draw` the screen in the form the phone takes it.
    pub fn with_c<R>(&self, draw: impl FnOnce(&LarpPhoneListC) -> R) -> R {
        let tabs: Vec<*const c_char> = self.tabs.iter().map(|t| t.as_ptr()).collect();
        let rows: Vec<LarpPhoneRowC> = self
            .rows
            .iter()
            .map(|(title, subtitle, badge, enabled)| LarpPhoneRowC {
                title: title.as_ptr(),
                subtitle: subtitle.as_ptr(),
                badge: badge.as_ptr(),
                enabled: *enabled,
            })
            .collect();
        draw(&LarpPhoneListC {
            title: self.title.as_ptr(),
            accent_top_rgb: self.accent_top,
            accent_bottom_rgb: self.accent_bottom,
            bank_balance: self.bank_balance,
            show_bank: self.show_bank,
            tabs: tabs.as_ptr(),
            tab_count: tabs.len() as u32,
            active_tab: self.active_tab,
            rows: rows.as_ptr(),
            row_count: rows.len() as u32,
            selected_index: self.selected,
        })
    }
}

impl SplashScreen {
    /// # Safety
    /// `desc` and everything it points to must be valid for the duration of the call.
    pub unsafe fn copy_of(desc: &LarpPhoneSplashC) -> Self {
        unsafe {
            Self {
                word_a: owned(desc.word_a),
                word_b: owned(desc.word_b),
                tagline: owned(desc.tagline),
                accent_top: desc.accent_top_rgb,
                accent_bottom: desc.accent_bottom_rgb,
                bright: desc.bright_splash,
            }
        }
    }

    pub fn first_word(&self) -> String {
        self.word_a.to_string_lossy().into_owned()
    }

    /// Lends `draw` the screen in the form the phone takes it.
    pub fn with_c<R>(&self, draw: impl FnOnce(&LarpPhoneSplashC) -> R) -> R {
        draw(&LarpPhoneSplashC {
            word_a: self.word_a.as_ptr(),
            word_b: self.word_b.as_ptr(),
            tagline: self.tagline.as_ptr(),
            accent_top_rgb: self.accent_top,
            accent_bottom_rgb: self.accent_bottom,
            bright_splash: self.bright,
        })
    }
}

impl Screen {
    /// Raw RGBA8 pixels, or `None` if the size is not one the phone takes.
    ///
    /// # Safety
    /// `rgba` must point to `width * height * 4` readable bytes.
    pub unsafe fn copy_pixels(rgba: *const u8, width: u32, height: u32) -> Option<Self> {
        let fits = |side: u32| side > 0 && side <= MAX_PIXELS_SIDE;
        if rgba.is_null() || !fits(width) || !fits(height) {
            return None;
        }
        let len = width as usize * height as usize * 4;
        let rgba = unsafe { std::slice::from_raw_parts(rgba, len) }.to_vec();
        Some(Self::Pixels { rgba, width, height })
    }
}
