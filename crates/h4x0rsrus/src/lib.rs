//! Standalone LarpCity hacker/sandbox 3D smartphone app (`larp_h4x0rsrus.dll` — `H4x0rsRus`).
//!
//! Pure black (`#000000`) & phosphor green (`#00FF41`) terminal UI with `>_` icon:
//! - **Banks ("H4ck the banks!")**: Credits `+$10k`, `+$50k`, `+$100k`, `+$1M` strictly to
//!   BuckMe Bank balance only (never touches wallet cash).
//! - **HAARP ("H4ck the planet!")**: Curated GTA VI 1.0.2.1 weather overrides + natural restore.
//! - **Police ("H4ck the Police!")**: One-shot Clear Wanted Level + Never Wanted toggle.
//!
//! Independently removable: delete `larp_h4x0rsrus.dll` from `Larp/mods/` to remove cleanly.

pub mod terminal_ui;

/// BuckMe Bank-only credit amounts on the `Banks` tab.
pub const BANK_GRANTS: [(&str, &str, i64); 4] = [
    ("Wire +$10,000", "Inject into BuckMe Bank only", 10_000),
    ("Wire +$50,000", "Inject into BuckMe Bank only", 50_000),
    ("Wire +$100,000", "Inject into BuckMe Bank only", 100_000),
    ("Wire +$1,000,000", "Inject into BuckMe Bank only", 1_000_000),
];

/// Verified GTA VI 1.0.2.1 weather presets for the `HAARP` ("H4ck the planet!") tab.
/// Each preset lists preferred 1.0.2.1 weather keys in priority order for live loaded-table
/// resolution (`0x0AB45E80` / `0x0AB45EB8`), preventing unloaded hashes from ever being sent.
pub const WEATHER_PRESETS: [(&str, &str, &[&str]); 9] = [
    ("Sunny", "Temp -> Fixed -> Normal", &["sunny", "extrasunny", "sun"]),
    ("Clear Skies", "Temp -> Fixed -> Normal", &["clear", "sunny"]),
    ("Clouds", "Temp -> Fixed -> Normal", &["clouds", "cloudy"]),
    ("Overcast", "Temp -> Fixed -> Normal", &["overcast", "clouds"]),
    ("Rainstorm", "Temp -> Fixed -> Normal", &["rain", "drizzle"]),
    ("Thunderstorm", "Temp -> Fixed -> Normal", &["thunder", "thunderstorm"]),
    ("Dense Fog", "Temp -> Fixed -> Normal", &["fog", "foggy", "misty"]),
    ("Hurricane", "Temp -> Fixed -> Normal", &["hurricane", "thunder"]),
    ("Restore Natural", "Release HAARP weather override", &[]),
];

/// Active HAARP weather mode cycled per preset: Temporary -> Fixed -> Normal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherMode {
    Temporary,
    Fixed,
}

/// Resulting action when the player activates a row on the `HAARP` tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherTransition {
    Apply {
        label: &'static str,
        aliases: &'static [&'static str],
        mode: WeatherMode,
    },
    RestoreNormal,
}

/// Picks the first alias whose lowercase JOAAT hash is present in `loaded_hashes`.
/// If `loaded_hashes` is empty (table unavailable), falls back to `aliases[0]`.
pub fn resolve_weather_hash(aliases: &[&str], loaded_hashes: &[u32]) -> Option<u32> {
    if aliases.is_empty() {
        return None;
    }
    if loaded_hashes.is_empty() {
        return Some(weather_joaat(aliases[0]));
    }
    for &name in aliases {
        let h = weather_joaat(name);
        if loaded_hashes.contains(&h) {
            return Some(h);
        }
    }
    None
}

/// Standard GTA/RAGE lowercase JOAAT hash for weather preset names (`MISC::SET_CURR_WEATHER_STATE`).
pub fn weather_joaat(name: &str) -> u32 {
    let mut h: u32 = 0;
    for b in name.bytes() {
        h = h.wrapping_add(b.to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h = h.wrapping_add(h << 15);
    h
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HackerTab {
    Banks = 0,
    Haarp = 1,
    Police = 2,
}

impl HackerTab {
    pub const fn next(self) -> Self {
        match self {
            Self::Banks => Self::Haarp,
            Self::Haarp => Self::Police,
            Self::Police => Self::Banks,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            Self::Banks => Self::Police,
            Self::Haarp => Self::Banks,
            Self::Police => Self::Haarp,
        }
    }

    pub const fn prompt_line(self) -> &'static str {
        match self {
            Self::Banks => "root@buckme:~# H4ck the banks!",
            Self::Haarp => "root@haarp:~# H4ck the planet!",
            Self::Police => "root@lcpd:~# H4ck the Police!",
        }
    }

    pub const fn item_count(self) -> usize {
        match self {
            Self::Banks => BANK_GRANTS.len(),
            Self::Haarp => WEATHER_PRESETS.len(),
            Self::Police => 2,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HackerState {
    pub open: bool,
    pub tab: HackerTab,
    pub selected: usize,
    pub never_wanted: bool,
    pub active_weather: Option<(usize, WeatherMode)>,
    pub status_line: String,
}

impl Default for HackerState {
    fn default() -> Self {
        Self {
            open: false,
            tab: HackerTab::Banks,
            selected: 0,
            never_wanted: false,
            active_weather: None,
            status_line: String::new(),
        }
    }
}

/// What to say some time after the wanted level was cleared, when it can be seen whether that held.
pub fn purge_result(wanted_level: i32, is_sought: bool) -> &'static str {
    if wanted_level > 0 || is_sought {
        "> [!!] LCPD still hunting. Try again"
    } else {
        "> [OK] LCPD wanted purged"
    }
}

impl HackerState {
    /// Cycles a `HAARP` weather row through:
    /// 1st select -> `Temporary` (unfrozen, follows normal cycle after),
    /// 2nd select -> `Fixed` (locked/frozen),
    /// 3rd select -> `RestoreNormal` (natural cycle restored).
    /// Selecting a different weather starts it in `Temporary`.
    pub fn cycle_weather(&mut self, index: usize) -> WeatherTransition {
        let Some((label, _, aliases)) = WEATHER_PRESETS.get(index) else {
            self.active_weather = None;
            return WeatherTransition::RestoreNormal;
        };
        if aliases.is_empty() {
            self.active_weather = None;
            return WeatherTransition::RestoreNormal;
        }
        let next_mode = match self.active_weather {
            Some((cur_idx, WeatherMode::Temporary)) if cur_idx == index => Some(WeatherMode::Fixed),
            Some((cur_idx, WeatherMode::Fixed)) if cur_idx == index => None,
            _ => Some(WeatherMode::Temporary),
        };
        match next_mode {
            Some(mode) => {
                self.active_weather = Some((index, mode));
                WeatherTransition::Apply {
                    label,
                    aliases,
                    mode,
                }
            }
            None => {
                self.active_weather = None;
                WeatherTransition::RestoreNormal
            }
        }
    }

    pub fn build_screen(&self, bank_balance: u64, wanted_level: i32) -> terminal_ui::TerminalScreen {
        let rows = match self.tab {
            HackerTab::Banks => BANK_GRANTS
                .iter()
                .map(|(title, sub, _)| terminal_ui::TerminalRow {
                    title: (*title).to_string(),
                    subtitle: (*sub).to_string(),
                    badge: "EXEC".to_string(),
                })
                .collect(),
            HackerTab::Haarp => WEATHER_PRESETS
                .iter()
                .enumerate()
                .map(|(idx, (label, sub, aliases))| {
                    let badge = if aliases.is_empty() {
                        "RESET".to_string()
                    } else {
                        match self.active_weather {
                            Some((cur_idx, WeatherMode::Temporary)) if cur_idx == idx => {
                                "[TEMP]".to_string()
                            }
                            Some((cur_idx, WeatherMode::Fixed)) if cur_idx == idx => {
                                "[LOCK]".to_string()
                            }
                            _ => "SET".to_string(),
                        }
                    };
                    terminal_ui::TerminalRow {
                        title: (*label).to_string(),
                        subtitle: (*sub).to_string(),
                        badge,
                    }
                })
                .collect(),
            HackerTab::Police => vec![
                terminal_ui::TerminalRow {
                    title: "Clear Wanted Level".to_string(),
                    subtitle: format!("Purge LCPD heat (current: {wanted_level}*)"),
                    badge: "PURGE".to_string(),
                },
                terminal_ui::TerminalRow {
                    title: "Never Wanted".to_string(),
                    subtitle: "Continuously spoof clean record".to_string(),
                    badge: if self.never_wanted {
                        "[ON]".to_string()
                    } else {
                        "[OFF]".to_string()
                    },
                },
            ],
        };
        terminal_ui::TerminalScreen {
            bank_balance,
            active_tab: self.tab as usize,
            prompt_line: self.tab.prompt_line().to_string(),
            selected: self.selected.min(rows.len().saturating_sub(1)),
            rows,
            status_line: self.status_line.clone(),
        }
    }
}

#[cfg(windows)]
mod win_entry {
    use std::ffi::CString;
    use std::sync::{Mutex, OnceLock};

    use larp_native::bank::LiveBank;
    use larp_native::image::GameImage;
    use larp_native::input::{sample_live_key_mask, InputTracker, KeyCode};
    use larp_native::native::{hashes, NativeRegistry, NativeValue, DEALERSHIP_SLICE_NATIVES};
    use larp_native::native_phone::{
        SharedNativePhone, LARP_PHONE_INPUT_BACK, LARP_PHONE_INPUT_DOWN, LARP_PHONE_INPUT_LEFT,
        LARP_PHONE_INPUT_RIGHT, LARP_PHONE_INPUT_SELECT, LARP_PHONE_INPUT_UP,
    };
    use larp_native::notify::LiveNotifier;
    use larp_native::phone_ui::{PHONE_H, PHONE_W};
    use larp_native::tick::{GameContext, TickRegistration};

    use crate::terminal_ui::win_terminal::TerminalRenderer;
    use crate::terminal_ui::{render_hacker_icon_rgba, TerminalScreen, TERM_BG, TERM_GREEN};
    use crate::{
        purge_result, resolve_weather_hash, HackerState, HackerTab, WeatherMode, WeatherTransition, BANK_GRANTS,
    };

    // Binary-verified 1.0.2.1 live weather table RVAs (0x38-byte entries, u32 JOAAT hash at +0x00).
    const RVA_WEATHER_COUNT: usize = 0x0AB4_5E80;
    const RVA_WEATHER_TABLE: usize = 0x0AB4_5EB8;
    const WEATHER_ENTRY_STRIDE: usize = 0x38;

    fn read_loaded_weather_hashes(image_base: usize, image_size: usize) -> Vec<u32> {
        if image_base == 0 || RVA_WEATHER_TABLE + 8 > image_size {
            return Vec::new();
        }
        let count = unsafe { std::ptr::read_unaligned((image_base + RVA_WEATHER_COUNT) as *const u32) };
        let table = unsafe { std::ptr::read_unaligned((image_base + RVA_WEATHER_TABLE) as *const usize) };
        if count == 0 || count > 256 || table < 0x10000 {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..(count as usize) {
            let h = unsafe {
                std::ptr::read_unaligned((table + i * WEATHER_ENTRY_STRIDE) as *const u32)
            };
            if h != 0 && !out.contains(&h) {
                out.push(h);
            }
        }
        out
    }

    struct LiveState {
        app: HackerState,
        renderer: Option<TerminalRenderer>,
        last_screen: Option<TerminalScreen>,
        splash_ticks: u8,
        splash_drawn: bool,
        tracker: InputTracker,
        purge_check_ticks: Option<u8>,
        cases: larp_native::spawn::PoliceCases,
    }

    struct LiveRuntime {
        image_base: usize,
        image_size: usize,
        registry: NativeRegistry,
        bank: Option<LiveBank>,
        notifier: Option<LiveNotifier>,
        phone: &'static SharedNativePhone,
        handle: u8,
        logger: larp_native::log::ModLogger,
        state: Mutex<LiveState>,
        _tick: TickRegistration,
    }

    unsafe impl Sync for LiveRuntime {}
    unsafe impl Send for LiveRuntime {}

    static LIVE_RUNTIME: OnceLock<LiveRuntime> = OnceLock::new();

    /// About a second, for the game to act on it.
    const PURGE_CHECK_TICKS: u8 = 40;
    const CASES_EVERY_TICKS: u64 = 15;

    /// Closes what is left of the police cases the player was in, once cleared.
    fn close_cases(ctx: GameContext, rt: &LiveRuntime, st: &mut LiveState) {
        let closed = st.cases.close_open(ctx, &rt.registry);
        if !closed.is_empty() {
            rt.logger.info(&format!("purge: police cases {closed:?} were still open: closed"));
        }
    }

    fn wanted_level(ctx: GameContext, rt: &LiveRuntime, player: larp_native::native::EntityHandle) -> i32 {
        match ctx.call(&rt.registry, hashes::GET_PLAYER_WANTED_LEVEL, &[NativeValue::Handle(player)]) {
            Ok(NativeValue::Int(level)) => level,
            _ => 0,
        }
    }

    fn on_live_tick(ctx: GameContext) {
        let Some(rt) = LIVE_RUNTIME.get() else {
            return;
        };
        let Ok(mut st) = rt.state.try_lock() else {
            return;
        };

        let ped_handle = match ctx.call(&rt.registry, hashes::PLAYER_PED_ID, &[]) {
            Ok(NativeValue::Handle(h)) if h.is_valid() => h,
            _ => return,
        };

        // Drive shared phone tick (deduplicated per tick_number across all installed DLLs)
        let snap_keys = st.tracker.sample(sample_live_key_mask());
        let up_held = snap_keys.edge(KeyCode::Up).down || snap_keys.edge(KeyCode::PadUp).down;
        let down_held = snap_keys.edge(KeyCode::Down).down || snap_keys.edge(KeyCode::PadDown).down;
        rt.phone.tick(ctx.tick_number(), up_held, down_held);

        // Continuous Never Wanted spoof
        let police = || larp_native::spawn::PoliceFile::read(ctx, &rt.registry, ped_handle);
        let is_time_to_look = ctx.tick_number().is_multiple_of(CASES_EVERY_TICKS);
        if is_time_to_look {
            let file = police();
            let is_clear = wanted_level(ctx, rt, ped_handle) == 0 && !file.is_open();
            if st.app.never_wanted && is_clear {
                close_cases(ctx, rt, &mut st);
            }
            st.cases.note(file);
        }
        if st.app.never_wanted && (wanted_level(ctx, rt, ped_handle) > 0 || (is_time_to_look && police().is_open())) {
            st.cases.note(police());
            larp_native::spawn::forget_crimes(ctx, &rt.registry, ped_handle);
        }
        if let Some(left) = st.purge_check_ticks {
            st.purge_check_ticks = left.checked_sub(1);
            if left == 0 {
                // Not a chase that has begun since.
                if wanted_level(ctx, rt, ped_handle) == 0 {
                    close_cases(ctx, rt, &mut st);
                }
                let wanted = wanted_level(ctx, rt, ped_handle);
                let file = police();
                let sought = file.is_open();
                rt.logger.info(&format!("purge: wanted level is now {wanted}, police: {file:?}"));
                st.app.status_line = purge_result(wanted, sought).to_string();
                if let Some(notifier) = rt.notifier {
                    let text = if wanted > 0 || sought { "Police are still after you" } else { "Wanted level cleared!" };
                    unsafe { notifier.post_mobile_card("H4x0rsRus", text, 4.0) };
                }
            }
        }

        // Sync phone open/close lifecycle
        if st.app.open && !rt.phone.is_phone_open() {
            st.app.open = false;
            st.last_screen = None;
            rt.phone.set_app_open_handle(rt.handle, false);
            return;
        }

        if !st.app.open && rt.phone.poll_launch_handle(rt.handle) {
            st.app.open = true;
            st.app.selected = 0;
            st.splash_ticks = 14;
            st.splash_drawn = false;
            st.last_screen = None;
            rt.phone.set_app_open_handle(rt.handle, true);
        }

        if !st.app.open {
            return;
        }

        if st.renderer.is_none() {
            st.renderer = TerminalRenderer::new();
        }

        // Splash phase (also drains held Space edge from launch)
        if st.splash_ticks > 0 {
            st.splash_ticks -= 1;
            let _ = rt.phone.poll_input_handle(rt.handle);
            if !st.splash_drawn {
                st.splash_drawn = true;
                if let Some(r) = st.renderer.as_mut() {
                    let rgba = r.render_splash();
                    unsafe {
                        let _ = rt.phone.upload_app_screen_handle(
                            rt.handle,
                            rgba.as_ptr(),
                            PHONE_W as u32,
                            PHONE_H as u32,
                        );
                    }
                }
            }
            return;
        }

        let input = rt.phone.poll_input_handle(rt.handle);
        let post_note = |msg: &str| {
            if let Some(n) = rt.notifier {
                unsafe { n.post_mobile_card("H4x0rsRus", msg, 4.5) };
            }
        };

        if (input & LARP_PHONE_INPUT_BACK) != 0 {
            st.app.open = false;
            st.last_screen = None;
            rt.phone.set_app_open_handle(rt.handle, false);
            return;
        }

        let count = st.app.tab.item_count().max(1);
        if (input & LARP_PHONE_INPUT_DOWN) != 0 {
            st.app.selected = (st.app.selected + 1) % count;
        } else if (input & LARP_PHONE_INPUT_UP) != 0 {
            st.app.selected = st.app.selected.checked_sub(1).unwrap_or(count - 1);
        } else if (input & LARP_PHONE_INPUT_RIGHT) != 0 {
            st.app.tab = st.app.tab.next();
            st.app.selected = 0;
        } else if (input & LARP_PHONE_INPUT_LEFT) != 0 {
            st.app.tab = st.app.tab.prev();
            st.app.selected = 0;
        } else if (input & LARP_PHONE_INPUT_SELECT) != 0 {
            match st.app.tab {
                HackerTab::Banks => {
                    if let Some((label, _, delta)) = BANK_GRANTS.get(st.app.selected) {
                        match rt.bank.and_then(|b| unsafe { b.apply_bank_delta(*delta) }) {
                            Some(new_bal) => {
                                let msg = format!("BuckMe credited ({label}) -> ${new_bal}");
                                st.app.status_line = format!("> [OK] BuckMe: ${new_bal}");
                                post_note(&msg);
                            }
                            None => {
                                st.app.status_line = "> [ERR] BuckMe write failed".to_string();
                                post_note("BuckMe bank write unavailable on this frame");
                            }
                        }
                    }
                }
                HackerTab::Haarp => {
                    let prev_weather = st.app.active_weather;
                    let sel = st.app.selected;
                    match st.app.cycle_weather(sel) {
                        WeatherTransition::Apply {
                            label,
                            aliases,
                            mode,
                        } => {
                            let loaded = read_loaded_weather_hashes(rt.image_base, rt.image_size);
                            if let Some(h) = resolve_weather_hash(aliases, &loaded) {
                                let frozen = mode == WeatherMode::Fixed;
                                let _ = ctx.call(&rt.registry, hashes::CLEAR_OVERRIDE_WEATHER, &[]);
                                let _ = ctx.call(
                                    &rt.registry,
                                    hashes::CLEAR_WEATHER_TYPE_PERSIST,
                                    &[],
                                );
                                let _ = ctx.call(
                                    &rt.registry,
                                    hashes::SET_CURR_WEATHER_STATE,
                                    &[
                                        NativeValue::Uint(h),
                                        NativeValue::Uint(h),
                                        NativeValue::Float(0.0),
                                        NativeValue::Bool(frozen),
                                    ],
                                );
                                let _ = ctx.call(
                                    &rt.registry,
                                    hashes::SET_WEATHER_TYPE_FROZEN,
                                    &[NativeValue::Bool(frozen)],
                                );
                                if frozen {
                                    st.app.status_line = format!("> [HAARP] {label} [LOCKED]");
                                    post_note(&format!("HAARP fixed weather: {label} (click again for normal)"));
                                } else {
                                    st.app.status_line = format!("> [HAARP] {label} [TEMP cycle]");
                                    post_note(&format!("HAARP set {label} (normal cycle; click again to lock)"));
                                }
                            } else {
                                st.app.active_weather = prev_weather;
                                st.app.status_line = format!("> [ERR] {label} not loaded");
                                post_note(&format!("Weather '{label}' is not loaded in this zone"));
                            }
                        }
                        WeatherTransition::RestoreNormal => {
                            let _ = ctx.call(&rt.registry, hashes::CLEAR_OVERRIDE_WEATHER, &[]);
                            let _ = ctx.call(&rt.registry, hashes::CLEAR_WEATHER_TYPE_PERSIST, &[]);
                            let _ = ctx.call(
                                &rt.registry,
                                hashes::SET_WEATHER_TYPE_FROZEN,
                                &[NativeValue::Bool(false)],
                            );
                            st.app.status_line = "> [HAARP] Natural cycle restored".to_string();
                            post_note("HAARP released - natural weather restored");
                        }
                    }
                }
                HackerTab::Police => {
                    if st.app.selected == 0 {
                        rt.logger.info(&format!("purge: wanted level was {}, police: {:?}", wanted_level(ctx, rt, ped_handle), police()));
                        st.cases.note(police());
                        larp_native::spawn::forget_crimes(ctx, &rt.registry, ped_handle);
                        st.app.status_line = "> Purging LCPD records...".to_string();
                        st.purge_check_ticks = Some(PURGE_CHECK_TICKS);
                    } else {
                        st.app.never_wanted = !st.app.never_wanted;
                        if st.app.never_wanted {
                            larp_native::spawn::forget_crimes(ctx, &rt.registry, ped_handle);
                        }
                        let state_str = if st.app.never_wanted { "ENABLED" } else { "DISABLED" };
                        st.app.status_line = format!("> [OK] Never Wanted: {state_str}");
                        post_note(&format!("Never Wanted {state_str}"));
                    }
                }
            }
        }

        let bank_bal = rt
            .bank
            .and_then(|b| unsafe { b.read_bank_balance() })
            .unwrap_or(0);
        let wanted = match ctx.call(
            &rt.registry,
            hashes::GET_PLAYER_WANTED_LEVEL,
            &[NativeValue::Handle(ped_handle)],
        ) {
            Ok(NativeValue::Int(w)) => w,
            _ => 0,
        };
        let screen = st.app.build_screen(bank_bal, wanted);
        if st.last_screen.as_ref() != Some(&screen) {
            let mut uploaded = false;
            if let Some(r) = st.renderer.as_mut() {
                let rgba = r.render_screen(&screen);
                uploaded = unsafe {
                    rt.phone.upload_app_screen_handle(
                        rt.handle,
                        rgba.as_ptr(),
                        PHONE_W as u32,
                        PHONE_H as u32,
                    )
                };
            }
            if uploaded {
                st.last_screen = Some(screen);
            }
        }
    }

    pub fn start_dll(image: GameImage) {
        let Ok(registry) = NativeRegistry::bind_from_image(&image, DEALERSHIP_SLICE_NATIVES) else {
            return;
        };
        let bank = LiveBank::bind(&image);
        let notifier = LiveNotifier::bind(&image);
        let Ok(tick) = TickRegistration::install(&image, on_live_tick) else {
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
            return;
        };
        let icon = render_hacker_icon_rgba(128);
        let cname = CString::new("H4x0rsRus").expect("static cstr");
        let handle = unsafe {
            phone.register_custom_app(cname.as_ptr(), icon.as_ptr(), TERM_GREEN, TERM_BG, 5)
        };
        if handle == 0 {
            return;
        }
        let _ = LIVE_RUNTIME.set(LiveRuntime {
            image_base: image.base().as_ptr() as usize,
            image_size: image.size_of_image(),
            registry,
            bank,
            notifier,
            phone,
            handle,
            logger: larp_native::log::ModLogger::open_named("h4x0rsrus"),
            state: Mutex::new(LiveState {
                app: HackerState::default(),
                renderer: None,
                last_screen: None,
                splash_ticks: 0,
                splash_drawn: false,
                tracker: InputTracker::new(),
                purge_check_ticks: None,
                cases: larp_native::spawn::PoliceCases::default(),
            }),
            _tick: tick,
        });
    }
}

#[cfg(windows)]
larp_native::define_dll_entry!(win_entry::start_dll);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hacker_tabs_cycle_and_build_bank_haarp_police_screens() {
        let mut st = HackerState::default();
        assert_eq!(st.tab, HackerTab::Banks);
        assert_eq!(st.tab.prompt_line(), "root@buckme:~# H4ck the banks!");
        let s_bank = st.build_screen(8_905, 0);
        assert_eq!(s_bank.rows.len(), 4);
        assert_eq!(s_bank.bank_balance, 8_905);

        st.tab = st.tab.next();
        assert_eq!(st.tab, HackerTab::Haarp);
        assert_eq!(st.tab.prompt_line(), "root@haarp:~# H4ck the planet!");

        // 1st select -> Temporary ([TEMP]), 2nd -> Fixed ([LOCK]), 3rd -> RestoreNormal
        let t1 = st.cycle_weather(5);
        assert!(matches!(
            t1,
            WeatherTransition::Apply {
                label: "Thunderstorm",
                mode: WeatherMode::Temporary,
                ..
            }
        ));
        let s_temp = st.build_screen(8_905, 0);
        assert_eq!(s_temp.rows.len(), 9);
        assert_eq!(s_temp.rows[5].badge, "[TEMP]");
        assert_eq!(s_temp.rows[8].badge, "RESET");

        let t2 = st.cycle_weather(5);
        assert!(matches!(
            t2,
            WeatherTransition::Apply {
                label: "Thunderstorm",
                mode: WeatherMode::Fixed,
                ..
            }
        ));
        let s_lock = st.build_screen(8_905, 0);
        assert_eq!(s_lock.rows[5].badge, "[LOCK]");

        let t3 = st.cycle_weather(5);
        assert_eq!(t3, WeatherTransition::RestoreNormal);
        let s_norm = st.build_screen(8_905, 0);
        assert_eq!(s_norm.rows[5].badge, "SET");

        // Switching to a different weather starts in Temporary
        let _ = st.cycle_weather(5);
        let t_other = st.cycle_weather(6);
        assert!(matches!(
            t_other,
            WeatherTransition::Apply {
                label: "Dense Fog",
                mode: WeatherMode::Temporary,
                ..
            }
        ));

        // Live table alias resolution picks loaded 1.0.2.1 hash and refuses unloaded presets
        let loaded = [weather_joaat("fog"), weather_joaat("thunder")];
        assert_eq!(
            resolve_weather_hash(&["fog", "foggy"], &loaded),
            Some(weather_joaat("fog"))
        );
        assert_eq!(resolve_weather_hash(&["snow"], &loaded), None);

        st.tab = st.tab.next();
        assert_eq!(st.tab, HackerTab::Police);
        assert_eq!(st.tab.prompt_line(), "root@lcpd:~# H4ck the Police!");
        let s_pol = st.build_screen(8_905, 3);
        assert_eq!(s_pol.rows.len(), 2);
        assert!(s_pol.rows[0].subtitle.contains("3*"));
        assert_eq!(s_pol.rows[1].badge, "[OFF]");

        assert!(purge_result(0, false).contains("[OK]")
            && [(2, true), (2, false), (0, true)].iter().all(|&(stars, sought)| purge_result(stars, sought).contains("still")));

        st.never_wanted = true;
        let s_pol_on = st.build_screen(8_905, 0);
        assert_eq!(s_pol_on.rows[1].badge, "[ON]");
    }

    #[test]
    fn bank_grants_match_expected_tiers() {
        let amounts: Vec<i64> = BANK_GRANTS.iter().map(|(_, _, a)| *a).collect();
        assert_eq!(amounts, vec![10_000, 50_000, 100_000, 1_000_000]);
    }

    #[test]
    fn weather_joaat_hashes_match_case_insensitively() {
        assert_eq!(weather_joaat("extrasunny"), weather_joaat("EXTRASUNNY"));
        assert_ne!(weather_joaat("rain"), weather_joaat("hurricane"));
    }
}
