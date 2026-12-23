//! Native in-phone 3D glass UI renderer for GTA VI's smartphone (`MV_Phone`).
//!
//! Renders full-bleed `512x1024` portrait RGBA8 app screens and launch splashes directly
//! inside GTA VI's Noesis 3D phone glass pass (`SCRN_HomeScreen` -> `IMG_Wallpaper`,
//! `home + 0x50`) via double-buffered `TxdStore` dictionaries + `detour_asset_override`,
//! while hiding the home app icons (`home + 0x28`) and hover pill (`home + 0x90`) —
//! **zero** floating Win32 window, **zero** fake phone bezel, and visual styling matched
//! directly to GTA VI's native dark-mode phone apps (`My Vehicles`, `rydeme`, `scooter bros`).
//!
//! Branded satirical Leonida apps:
//! - **WageSlave** (`larp_career_garage.dll`) — Corporate Hustle Amber
//! - **BuckMe Foreclosures** (`larp_rent_businesses.dll`) — Vault Crimson
//! - **Sinkhole Realty** (`larp_homes.dll`) — Florida Coastal Teal
//! - **Leonida Super Autos** (`larp_walkin_dealers.dll`) — Super Autos Cyan

use crate::ui::ModNamespace;

/// Lore-friendly Leonida mobile app brand identity (icon glyph, accent colors, splash mood).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppBrand {
    pub namespace: ModNamespace,
    pub app_name: &'static str,
    pub splash_word_a: &'static str,
    pub splash_word_b: &'static str,
    pub short_badge: &'static str,
    pub tagline: &'static str,
    pub hotkey_hint: &'static str,
    /// Primary accent RGB (`0xRRGGBB`).
    pub accent_top: u32,
    /// Secondary gradient RGB (`0xRRGGBB`).
    pub accent_bottom: u32,
    /// If `true`, splash uses a full-bleed vibrant accent fill (like `scooter bros`);
    /// if `false`, splash uses deep OLED navy + thin neon inset frame (like `rydeme`).
    pub bright_splash: bool,
    /// Icon glyph kind drawn procedurally with crisp vector anti-aliasing.
    pub glyph: AppGlyph,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppGlyph {
    BoltWheel,
    SkylineKey,
    PalmHome,
    SportsCar,
    Shield,
}

impl AppBrand {
    pub const fn for_namespace(ns: ModNamespace) -> Self {
        match ns {
            ModNamespace::CareerGarage => Self {
                namespace: ns,
                app_name: "WageSlave",
                splash_word_a: "wage",
                splash_word_b: "slave",
                short_badge: "WS",
                tagline: "1099 Independent Felon • No Benefits",
                hotkey_hint: "Space",
                accent_top: 0xF5_9E_0B,
                accent_bottom: 0xB9_1C_1C,
                bright_splash: false,
                glyph: AppGlyph::BoltWheel,
            },
            ModNamespace::RentBusinesses => Self {
                namespace: ns,
                app_name: "BuckMe Foreclosures",
                splash_word_a: "buckme",
                splash_word_b: "foreclosures",
                short_badge: "BF",
                tagline: "Passive Income, Active Evictions",
                hotkey_hint: "Space",
                accent_top: 0xEF_44_44,
                accent_bottom: 0x99_1B_1B,
                bright_splash: false,
                glyph: AppGlyph::SkylineKey,
            },
            ModNamespace::Homes => Self {
                namespace: ns,
                app_name: "Sinkhole Realty",
                splash_word_a: "sinkhole",
                splash_word_b: "realty",
                short_badge: "SR",
                tagline: "Overpriced Drywall & Flood Zones",
                hotkey_hint: "Space",
                accent_top: 0x14_B8_A6,
                accent_bottom: 0x0F_76_6E,
                bright_splash: true,
                glyph: AppGlyph::PalmHome,
            },
            ModNamespace::WalkInDealers => Self {
                namespace: ns,
                app_name: "Leonida Super Autos",
                splash_word_a: "leonida",
                splash_word_b: "autos",
                short_badge: "LSA",
                tagline: "No Credit? No Problem. No Brakes.",
                hotkey_hint: "Space/E",
                accent_top: 0x06_B6_D4,
                accent_bottom: 0x1D_4E_D8,
                bright_splash: false,
                glyph: AppGlyph::SportsCar,
            },
            ModNamespace::PoliceResponse => Self {
                namespace: ns,
                app_name: "911 Scan",
                splash_word_a: "911",
                splash_word_b: "scan",
                short_badge: "PD",
                tagline: "Leonida Dispatch Monitor",
                hotkey_hint: "AUTO",
                accent_top: 0x3B_82_F6,
                accent_bottom: 0x1E_3A_8A,
                bright_splash: false,
                glyph: AppGlyph::Shield,
            },
        }
    }
}

/// One row rendered inside an open in-phone app screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhoneRow {
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    pub enabled: bool,
}

/// Complete immutable snapshot of an active mobile app screen rendered onto the 3D phone glass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhoneScreenSnapshot {
    pub owner: ModNamespace,
    pub clock_hhmm: String,
    pub bank_balance: u64,
    pub tabs: Vec<String>,
    pub active_tab: usize,
    pub selected_index: usize,
    pub rows: Vec<PhoneRow>,
    pub footer_hint: String,
    pub banner: Option<(String, String)>,
}

impl PhoneScreenSnapshot {
    /// Reads the live GTA VI in-game clock (`HH:MM`).
    pub fn read_clock_hhmm(
        ctx: crate::tick::GameContext,
        registry: &crate::native::NativeRegistry,
    ) -> String {
        let h = match ctx.call(registry, crate::native::hashes::GET_CLOCK_HOURS, &[]) {
            Ok(crate::native::NativeValue::Int(v)) => v.rem_euclid(24),
            _ => 12,
        };
        let m = match ctx.call(registry, crate::native::hashes::GET_CLOCK_MINUTES, &[]) {
            Ok(crate::native::NativeValue::Int(v)) => v.rem_euclid(60),
            _ => 0,
        };
        format!("{h:02}:{m:02}")
    }

    /// Builds a branded mobile app screen from a mod's [`crate::ui::UiPanel`].
    pub fn from_ui_panel(
        panel: &crate::ui::UiPanel,
        clock_hhmm: String,
        bank_balance: u64,
        tabs: Vec<String>,
        active_tab: usize,
    ) -> Self {
        let rows = panel
            .items
            .iter()
            .map(|item| {
                let (subtitle, badge) = if let Some((left, right)) = item.detail.rsplit_once(" | ") {
                    (left.to_string(), right.to_string())
                } else if item.detail.starts_with('$') || item.detail.starts_with('x') {
                    (String::new(), item.detail.clone())
                } else {
                    (item.detail.clone(), String::new())
                };
                PhoneRow {
                    title: item.label.clone(),
                    subtitle,
                    badge,
                    enabled: item.enabled,
                }
            })
            .collect();
        Self {
            owner: panel.owner,
            clock_hhmm,
            bank_balance,
            tabs,
            active_tab,
            selected_index: panel.selected_index,
            rows,
            footer_hint: panel.footer_hint.clone(),
            banner: None,
        }
    }
}

/// Portrait wallpaper canvas dimensions (`512x1024`, power-of-two verified on GTA VI 1.0.2.1
/// `IMG_Wallpaper`) rendered directly onto GTA VI's 3D phone glass inside Noesis `MV_Phone`.
pub const PHONE_W: usize = 512;
pub const PHONE_H: usize = 1024;

/// Premultiplied BGRA pixel helper (`[b, g, r, a]`) on a `PHONE_W x PHONE_H` canvas.
#[inline]
fn blend_pixel(buf: &mut [u8], x: usize, y: usize, r: u8, g: u8, b: u8, a: u8) {
    if x >= PHONE_W || y >= PHONE_H || a == 0 {
        return;
    }
    let idx = (y * PHONE_W + x) * 4;
    if a == 255 {
        buf[idx] = b;
        buf[idx + 1] = g;
        buf[idx + 2] = r;
        buf[idx + 3] = 255;
        return;
    }
    let sa = a as u32;
    let inv = 255 - sa;
    let db = buf[idx] as u32;
    let dg = buf[idx + 1] as u32;
    let dr = buf[idx + 2] as u32;
    let da = buf[idx + 3] as u32;

    let sr = (r as u32 * sa + 127) / 255;
    let sg = (g as u32 * sa + 127) / 255;
    let sb = (b as u32 * sa + 127) / 255;

    buf[idx] = (sb + (db * inv + 127) / 255).min(255) as u8;
    buf[idx + 1] = (sg + (dg * inv + 127) / 255).min(255) as u8;
    buf[idx + 2] = (sr + (dr * inv + 127) / 255).min(255) as u8;
    buf[idx + 3] = (sa + (da * inv + 127) / 255).min(255) as u8;
}

#[inline]
fn rgb_parts(hex: u32) -> (u8, u8, u8) {
    (((hex >> 16) & 0xFF) as u8, ((hex >> 8) & 0xFF) as u8, (hex & 0xFF) as u8)
}

#[inline]
fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    let t = t.clamp(0.0, 1.0);
    (a as f32 + (b as f32 - a as f32) * t).round() as u8
}

/// Draws an anti-aliased vertical-gradient rounded rectangle into a premultiplied BGRA canvas.
#[allow(clippy::too_many_arguments)]
pub fn fill_rounded_rect_grad(
    buf: &mut [u8],
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    radius: f32,
    top_rgb: u32,
    bot_rgb: u32,
    alpha: u8,
) {
    if w <= 0 || h <= 0 || alpha == 0 {
        return;
    }
    let (r0, g0, b0) = rgb_parts(top_rgb);
    let (r1, g1, b1) = rgb_parts(bot_rgb);
    let x0 = x.max(0) as usize;
    let y0 = y.max(0) as usize;
    let x1 = (x + w).min(PHONE_W as i32) as usize;
    let y1 = (y + h).min(PHONE_H as i32) as usize;
    if radius <= 0.0 {
        for py in y0..y1 {
            let t = (py as f32 - y as f32) / (h.max(1) as f32);
            let r = lerp_u8(r0, r1, t);
            let g = lerp_u8(g0, g1, t);
            let b = lerp_u8(b0, b1, t);
            for px in x0..x1 {
                blend_pixel(buf, px, py, r, g, b, alpha);
            }
        }
        return;
    }
    let cx = x as f32 + w as f32 * 0.5;
    let cy = y as f32 + h as f32 * 0.5;
    let hx = w as f32 * 0.5 - radius;
    let hy = h as f32 * 0.5 - radius;

    for py in y0..y1 {
        let t = (py as f32 - y as f32) / (h.max(1) as f32);
        let r = lerp_u8(r0, r1, t);
        let g = lerp_u8(g0, g1, t);
        let b = lerp_u8(b0, b1, t);
        for px in x0..x1 {
            let dx = ((px as f32 + 0.5 - cx).abs() - hx).max(0.0);
            let dy = ((py as f32 + 0.5 - cy).abs() - hy).max(0.0);
            let dist = (dx * dx + dy * dy).sqrt() - radius;
            let cov = (0.5 - dist).clamp(0.0, 1.0);
            if cov > 0.0 {
                let a = ((alpha as f32) * cov).round() as u8;
                blend_pixel(buf, px, py, r, g, b, a);
            }
        }
    }
}

/// Draws a crisp anti-aliased rounded outline border (matching GTA VI's `rydeme` / `My Vehicles` selection rings).
#[allow(clippy::too_many_arguments)]
pub fn stroke_rounded_rect(
    buf: &mut [u8],
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    radius: f32,
    thickness: f32,
    rgb: u32,
    alpha: u8,
) {
    let (r, g, b) = rgb_parts(rgb);
    let pad = (thickness.ceil() as i32).max(1);
    let x0 = (x - pad).max(0) as usize;
    let y0 = (y - pad).max(0) as usize;
    let x1 = (x + w + pad).min(PHONE_W as i32) as usize;
    let y1 = (y + h + pad).min(PHONE_H as i32) as usize;
    let cx = x as f32 + w as f32 * 0.5;
    let cy = y as f32 + h as f32 * 0.5;
    let hx = w as f32 * 0.5 - radius;
    let hy = h as f32 * 0.5 - radius;

    for py in y0..y1 {
        for px in x0..x1 {
            let dx = ((px as f32 + 0.5 - cx).abs() - hx).max(0.0);
            let dy = ((py as f32 + 0.5 - cy).abs() - hy).max(0.0);
            let sd = (dx * dx + dy * dy).sqrt() - radius;
            let ring = (thickness * 0.5 + 0.5 - sd.abs()).clamp(0.0, 1.0);
            if ring > 0.0 {
                let a = ((alpha as f32) * ring).round() as u8;
                blend_pixel(buf, px, py, r, g, b, a);
            }
        }
    }
}

/// Draws a procedural vector emblem inside a square bounding box `[x..x+size, y..y+size]`.
fn draw_glyph(buf: &mut [u8], x: i32, y: i32, size: i32, brand: AppBrand, fg_rgb: u32) {
    let u = (size as f32 / 44.0).max(0.5);
    let cx = x + size / 2;
    let cy = y + size / 2;
    match brand.glyph {
        AppGlyph::BoltWheel => {
            stroke_rounded_rect(
                buf,
                x + (8.0 * u) as i32,
                y + (8.0 * u) as i32,
                size - (16.0 * u) as i32,
                size - (16.0 * u) as i32,
                (size as f32 - 16.0 * u) * 0.5,
                2.8 * u,
                fg_rgb,
                240,
            );
            fill_rounded_rect_grad(
                buf,
                cx - (3.2 * u) as i32,
                cy - (9.5 * u) as i32,
                (6.4 * u) as i32,
                (10.5 * u) as i32,
                1.5,
                fg_rgb,
                0xFE_F0_8A,
                255,
            );
            fill_rounded_rect_grad(
                buf,
                cx - (1.0 * u) as i32,
                cy - (1.0 * u) as i32,
                (6.4 * u) as i32,
                (10.5 * u) as i32,
                1.5,
                0xFE_F0_8A,
                fg_rgb,
                255,
            );
        }
        AppGlyph::SkylineKey => {
            fill_rounded_rect_grad(
                buf,
                x + (9.0 * u) as i32,
                y + (18.0 * u) as i32,
                (7.0 * u) as i32,
                (15.0 * u) as i32,
                1.8,
                fg_rgb,
                0xFE_CA_CA,
                245,
            );
            fill_rounded_rect_grad(
                buf,
                x + (18.0 * u) as i32,
                y + (10.0 * u) as i32,
                (9.0 * u) as i32,
                (23.0 * u) as i32,
                2.2,
                fg_rgb,
                fg_rgb,
                255,
            );
            fill_rounded_rect_grad(
                buf,
                x + (29.0 * u) as i32,
                y + (15.0 * u) as i32,
                (7.0 * u) as i32,
                (18.0 * u) as i32,
                1.8,
                fg_rgb,
                0xFD_E6_8A,
                245,
            );
        }
        AppGlyph::PalmHome => {
            for step in 0..((10.0 * u) as i32) {
                let rw = ((4.0 + step as f32 * 2.1) * u) as i32;
                fill_rounded_rect_grad(
                    buf,
                    cx - rw / 2,
                    y + (9.0 * u) as i32 + step,
                    rw,
                    2,
                    0.5,
                    fg_rgb,
                    fg_rgb,
                    250,
                );
            }
            fill_rounded_rect_grad(
                buf,
                x + (12.0 * u) as i32,
                y + (19.0 * u) as i32,
                (20.0 * u) as i32,
                (14.0 * u) as i32,
                2.5,
                fg_rgb,
                0xCC_FB_F1,
                250,
            );
            fill_rounded_rect_grad(
                buf,
                cx - (3.0 * u) as i32,
                y + (24.0 * u) as i32,
                (6.0 * u) as i32,
                (9.0 * u) as i32,
                1.5,
                brand.accent_bottom,
                brand.accent_bottom,
                245,
            );
        }
        AppGlyph::SportsCar => {
            fill_rounded_rect_grad(
                buf,
                x + (13.0 * u) as i32,
                y + (14.0 * u) as i32,
                (18.0 * u) as i32,
                (8.0 * u) as i32,
                4.0 * u,
                fg_rgb,
                0xE0_F2_FE,
                245,
            );
            fill_rounded_rect_grad(
                buf,
                x + (7.0 * u) as i32,
                y + (20.0 * u) as i32,
                (30.0 * u) as i32,
                (8.0 * u) as i32,
                3.5 * u,
                fg_rgb,
                0xBA_E6_FD,
                255,
            );
            fill_rounded_rect_grad(
                buf,
                x + (11.0 * u) as i32,
                y + (26.0 * u) as i32,
                (6.0 * u) as i32,
                (6.0 * u) as i32,
                3.0 * u,
                0x0F_17_2A,
                0x0F_17_2A,
                255,
            );
            fill_rounded_rect_grad(
                buf,
                x + (27.0 * u) as i32,
                y + (26.0 * u) as i32,
                (6.0 * u) as i32,
                (6.0 * u) as i32,
                3.0 * u,
                0x0F_17_2A,
                0x0F_17_2A,
                255,
            );
        }
        AppGlyph::Shield => {
            stroke_rounded_rect(
                buf,
                x + (11.0 * u) as i32,
                y + (9.0 * u) as i32,
                (22.0 * u) as i32,
                (26.0 * u) as i32,
                6.0 * u,
                2.5 * u,
                fg_rgb,
                245,
            );
        }
    }
}

/// Draws a circular branded badge icon at `(x, y)` with diameter `size`.
pub fn draw_branded_icon(buf: &mut [u8], x: i32, y: i32, size: i32, brand: AppBrand) {
    let rad = size as f32 * 0.48;
    fill_rounded_rect_grad(buf, x, y, size, size, rad, brand.accent_top, brand.accent_bottom, 255);
    fill_rounded_rect_grad(
        buf,
        x + (size as f32 * 0.14) as i32,
        y + (size as f32 * 0.05) as i32,
        (size as f32 * 0.72) as i32,
        (size as f32 * 0.28) as i32,
        rad * 0.5,
        0xFF_FF_FF,
        0xFF_FF_FF,
        42,
    );
    stroke_rounded_rect(buf, x, y, size, size, rad, 1.5, 0xFF_FF_FF, 95);
    draw_glyph(buf, x, y, size, brand, 0xFF_FF_FF);
}

/// Renders a circular RGBA8 (`[R, G, B, A]`, straight alpha) branded app icon for GTA VI's
/// native 3D smartphone home grid (`DXGI_FORMAT_R8G8B8A8_UNORM`).
pub fn render_brand_icon_circle_rgba(brand: AppBrand, size: usize) -> Vec<u8> {
    let mut canvas = vec![0u8; PHONE_W * PHONE_H * 4];
    let s = size.min(PHONE_W).min(PHONE_H) as i32;
    draw_branded_icon(&mut canvas, 0, 0, s, brand);

    let mut out = vec![0u8; (s as usize) * (s as usize) * 4];
    let su = s as usize;
    for y in 0..su {
        for x in 0..su {
            let src = (y * PHONE_W + x) * 4;
            let dst = (y * su + x) * 4;
            let a = canvas[src + 3];
            if a == 0 {
                continue;
            }
            let af = a as u32;
            let b = ((canvas[src] as u32 * 255 + af / 2) / af).min(255) as u8;
            let g = ((canvas[src + 1] as u32 * 255 + af / 2) / af).min(255) as u8;
            let r = ((canvas[src + 2] as u32 * 255 + af / 2) / af).min(255) as u8;
            out[dst] = r;
            out[dst + 1] = g;
            out[dst + 2] = b;
            out[dst + 3] = a;
        }
    }
    out
}

/// Renders a custom circular RGBA8 (`[R, G, B, A]`, straight alpha) badge icon for a
/// third-party phone app when the caller does not provide custom pixel data.
pub fn render_custom_icon_circle_rgba(accent_top: u32, accent_bottom: u32, size: usize) -> Vec<u8> {
    let brand = AppBrand {
        namespace: ModNamespace::CareerGarage,
        app_name: "App",
        splash_word_a: "app",
        splash_word_b: "",
        short_badge: "AP",
        tagline: "",
        hotkey_hint: "Space",
        accent_top,
        accent_bottom,
        bright_splash: false,
        glyph: AppGlyph::Shield,
    };
    render_brand_icon_circle_rgba(brand, size)
}

/// Custom styling overrides for third-party apps rendered through the native GTA VI dark-mode UI.
#[derive(Debug, Clone)]
pub struct CustomAppStyle {
    pub app_name: String,
    pub accent_top: u32,
    pub accent_bottom: u32,
    pub bright_splash: bool,
    pub splash_word_a: String,
    pub splash_word_b: String,
    pub splash_tagline: String,
    pub show_bank_balance: bool,
}

/// Renders a full-bleed `512x1024` OLED dark-mode chrome frame using a third-party app's accent colors.
pub fn render_custom_phone_chrome(
    buf: &mut [u8],
    accent_top: u32,
    accent_bottom: u32,
    tabs_len: usize,
    active_tab: usize,
    rows_len: usize,
    selected_index: usize,
) {
    let w = PHONE_W as i32;
    let h = PHONE_H as i32;
    let badge_brand = AppBrand {
        namespace: ModNamespace::CareerGarage,
        app_name: "",
        splash_word_a: "",
        splash_word_b: "",
        short_badge: "",
        tagline: "",
        hotkey_hint: "",
        accent_top,
        accent_bottom,
        bright_splash: false,
        glyph: AppGlyph::Shield,
    };

    fill_rounded_rect_grad(buf, 0, 0, w, h, 0.0, 0x05_07_0D, 0x04_05_09, 255);
    draw_branded_icon(buf, CONTENT_X, HEADER_Y + 6, 40, badge_brand);
    fill_rounded_rect_grad(buf, 0, HEADER_Y + 60, w, 1, 0.0, 0x1A_20_30, 0x1A_20_30, 220);

    let tab_count = tabs_len.max(1);
    let tab_w = CONTENT_W / (tab_count as i32);
    for i in 0..tab_count {
        let tx = CONTENT_X + (i as i32) * tab_w;
        if i == active_tab {
            fill_rounded_rect_grad(
                buf,
                tx + 6,
                TAB_Y + 46,
                tab_w - 12,
                4,
                2.0,
                accent_top,
                accent_top,
                255,
            );
        }
    }
    fill_rounded_rect_grad(buf, CONTENT_X, TAB_Y + 50, CONTENT_W, 1, 0.0, 0x17_1D_2B, 0x17_1D_2B, 200);

    let (start, end) = visible_row_range(rows_len, selected_index);
    for (slot, idx) in (start..end).enumerate() {
        let ry = ROW_START_Y + (slot as i32) * (ROW_H + ROW_GAP);
        let selected = idx == selected_index;
        if selected {
            fill_rounded_rect_grad(buf, CONTENT_X, ry, CONTENT_W, ROW_H, 14.0, 0x10_14_20, 0x0C_0F_19, 255);
            stroke_rounded_rect(buf, CONTENT_X, ry, CONTENT_W, ROW_H, 14.0, 2.8, accent_top, 245);
        } else {
            fill_rounded_rect_grad(buf, CONTENT_X, ry, CONTENT_W, ROW_H, 14.0, 0x0D_10_19, 0x0B_0D_15, 255);
            stroke_rounded_rect(buf, CONTENT_X, ry, CONTENT_W, ROW_H, 14.0, 1.0, 0x1A_20_30, 180);
        }
    }

    if rows_len > VISIBLE_ROWS {
        let track_y = ROW_START_Y;
        let track_h = (VISIBLE_ROWS as i32) * (ROW_H + ROW_GAP) - ROW_GAP;
        let thumb_h = ((track_h as f32) * (VISIBLE_ROWS as f32 / rows_len as f32)).max(36.0) as i32;
        let max_start = (rows_len - VISIBLE_ROWS).max(1) as f32;
        let frac = (start as f32 / max_start).clamp(0.0, 1.0);
        let thumb_y = track_y + ((track_h - thumb_h) as f32 * frac) as i32;
        fill_rounded_rect_grad(buf, w - 10, track_y, 4, track_h, 2.0, 0x15_1A_26, 0x15_1A_26, 200);
        fill_rounded_rect_grad(buf, w - 10, thumb_y, 4, thumb_h, 2.0, accent_top, accent_top, 210);
    }
}

/// Visible row window layout constants for the full-bleed `512x1024` GTA VI native app UI.
/// Top `0..260` keeps the OLED glass clean beneath the live clock/weather bar (`0..96`) and
/// stock Reminders card (`102..256`) until we hide Reminders too.
pub const VISIBLE_ROWS: usize = 5;
const CONTENT_X: i32 = 24;
const CONTENT_W: i32 = PHONE_W as i32 - 48; // 464px
const HEADER_Y: i32 = 272;
const TAB_Y: i32 = 340;
const ROW_START_Y: i32 = 406;
const ROW_H: i32 = 104;
const ROW_GAP: i32 = 14;

/// Computes the `(start, end)` visible row slice centered around `selected_index`.
pub fn visible_row_range(total: usize, selected_index: usize) -> (usize, usize) {
    if total <= VISIBLE_ROWS {
        return (0, total);
    }
    let start = selected_index
        .saturating_sub(VISIBLE_ROWS / 2)
        .min(total - VISIBLE_ROWS);
    (start, (start + VISIBLE_ROWS).min(total))
}

/// Renders an authentic GTA VI full-bleed app launch splash (`rydeme` / `scooter bros` aesthetic)
/// into `buf` (opaque BGRA `PHONE_W x PHONE_H`).
pub fn render_splash_chrome(buf: &mut [u8], brand: AppBrand) {
    let w = PHONE_W as i32;
    let h = PHONE_H as i32;
    if brand.bright_splash {
        // Full-bleed signature surface with subtle concentric arcs (like `scooter bros`)
        fill_rounded_rect_grad(buf, 0, 0, w, h, 0.0, brand.accent_top, brand.accent_bottom, 255);
        for ring in [360, 520, 680] {
            stroke_rounded_rect(
                buf,
                w - ring / 2,
                h / 2 - ring / 2,
                ring,
                ring,
                ring as f32 * 0.5,
                22.0,
                0xFF_FF_FF,
                22,
            );
        }
    } else {
        // Ultra-dark OLED navy + subtle geometric lines + crisp hairline brand frame (like `rydeme`)
        fill_rounded_rect_grad(buf, 0, 0, w, h, 0.0, 0x07_09_12, 0x05_06_0C, 255);
        // Subtle diagonal map/grid motif
        for i in 0..8 {
            let y = 90 + i * 104;
            fill_rounded_rect_grad(buf, 34, y, w - 68, 2, 0.0, 0x16_1C_2E, 0x16_1C_2E, 70);
        }
        for i in 0..5 {
            let x = 80 + i * 88;
            fill_rounded_rect_grad(buf, x, 34, 2, h - 68, 0.0, 0x16_1C_2E, 0x16_1C_2E, 70);
        }
        stroke_rounded_rect(buf, 22, 22, w - 44, h - 44, 18.0, 2.2, brand.accent_top, 215);
    }
    // Centered crisp brand mark above the splash wordmark (below top 256px safe zone)
    draw_branded_icon(buf, w / 2 - 48, h / 2 - 72, 96, brand);
}

/// Renders the full-bleed edge-to-edge GTA VI in-phone app surface (matching `My Vehicles` &
/// `rydeme`: deep matte OLED background, calm header, clean underline tabs, spacious rounded
/// cards with thin glowing selection ring, zero fake bezel/status-bar/keybind-footer clutter).
pub fn render_phone_chrome(buf: &mut [u8], snap: &PhoneScreenSnapshot) {
    let w = PHONE_W as i32;
    let h = PHONE_H as i32;
    let brand = AppBrand::for_namespace(snap.owner);

    // 1. Full-bleed edge-to-edge OLED dark surface (fills 100% of the 3D phone glass)
    fill_rounded_rect_grad(buf, 0, 0, w, h, 0.0, 0x05_07_0D, 0x04_05_09, 255);

    // 2. Clean app header divider + brand emblem
    draw_branded_icon(buf, CONTENT_X, HEADER_Y + 6, 40, brand);
    fill_rounded_rect_grad(buf, 0, HEADER_Y + 60, w, 1, 0.0, 0x1A_20_30, 0x1A_20_30, 220);

    // 3. Minimalist flat GTA VI tab bar with crisp accent underline on active tab
    let tab_count = snap.tabs.len().max(1);
    let tab_w = CONTENT_W / (tab_count as i32);
    for i in 0..tab_count {
        let tx = CONTENT_X + (i as i32) * tab_w;
        if i == snap.active_tab {
            fill_rounded_rect_grad(
                buf,
                tx + 6,
                TAB_Y + 46,
                tab_w - 12,
                4,
                2.0,
                brand.accent_top,
                brand.accent_top,
                255,
            );
        }
    }
    fill_rounded_rect_grad(
        buf,
        CONTENT_X,
        TAB_Y + 50,
        CONTENT_W,
        1,
        0.0,
        0x17_1D_2B,
        0x17_1D_2B,
        200,
    );

    // 4. Spacious rounded row cards (up to 6 visible, matching `My Vehicles` / `rydeme`)
    let (start, end) = visible_row_range(snap.rows.len(), snap.selected_index);
    for (slot, idx) in (start..end).enumerate() {
        let ry = ROW_START_Y + (slot as i32) * (ROW_H + ROW_GAP);
        let selected = idx == snap.selected_index;
        if selected {
            fill_rounded_rect_grad(buf, CONTENT_X, ry, CONTENT_W, ROW_H, 14.0, 0x10_14_20, 0x0C_0F_19, 255);
            // Iconic thin glowing selection outline (like `rydeme`'s pink ring & `My Vehicles`'s white ring)
            stroke_rounded_rect(buf, CONTENT_X, ry, CONTENT_W, ROW_H, 14.0, 2.8, brand.accent_top, 245);
        } else {
            fill_rounded_rect_grad(buf, CONTENT_X, ry, CONTENT_W, ROW_H, 14.0, 0x0D_10_19, 0x0B_0D_15, 255);
            stroke_rounded_rect(buf, CONTENT_X, ry, CONTENT_W, ROW_H, 14.0, 1.0, 0x1A_20_30, 180);
        }
    }

    // 5. Minimal scrollbar thumb on right edge when list exceeds one screen
    if snap.rows.len() > VISIBLE_ROWS {
        let track_y = ROW_START_Y;
        let track_h = (VISIBLE_ROWS as i32) * (ROW_H + ROW_GAP) - ROW_GAP;
        let thumb_h = ((track_h as f32) * (VISIBLE_ROWS as f32 / snap.rows.len() as f32))
            .max(36.0) as i32;
        let max_start = (snap.rows.len() - VISIBLE_ROWS).max(1) as f32;
        let frac = (start as f32 / max_start).clamp(0.0, 1.0);
        let thumb_y = track_y + ((track_h - thumb_h) as f32 * frac) as i32;
        fill_rounded_rect_grad(buf, w - 10, track_y, 4, track_h, 2.0, 0x15_1A_26, 0x15_1A_26, 200);
        fill_rounded_rect_grad(buf, w - 10, thumb_y, 4, thumb_h, 2.0, brand.accent_top, brand.accent_top, 210);
    }
}

/// Formats a dollar figure with clean thousands commas (`16686` -> `"$16,686"`).
pub fn format_money(amount: u64) -> String {
    let raw = amount.to_string();
    let mut out = String::with_capacity(raw.len() + raw.len() / 3 + 1);
    out.push('$');
    for (idx, ch) in raw.chars().enumerate() {
        if idx > 0 && (raw.len() - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

#[cfg(windows)]
pub mod glass_renderer {
    //! Offscreen `512x896` RGBA8 rasterizer (zero floating window!) using a memory DC +
    //! TrueType `Segoe UI` fonts, feeding straight into `SharedNativePhone::upload_app_screen`
    //! so GTA VI renders the texture directly onto Lucia/Jason's 3D phone glass mesh.

    use std::ffi::c_void;

    use super::*;
    use crate::native_phone::SharedNativePhone;

    type Hdc = *mut c_void;
    type Hbitmap = *mut c_void;
    type Hgdiobj = *mut c_void;
    type Hfont = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct RectW {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    struct BitmapInfoHeader {
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bit_count: u16,
        compression: u32,
        size_image: u32,
        x_pels: i32,
        y_pels: i32,
        clr_used: u32,
        clr_important: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn DrawTextW(hdc: Hdc, text: *const u16, count: i32, rect: *mut RectW, format: u32) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
        fn CreateDIBSection(
            hdc: Hdc,
            pbmi: *const BitmapInfoHeader,
            usage: u32,
            ppv_bits: *mut *mut u8,
            hsection: *mut c_void,
            offset: u32,
        ) -> Hbitmap;
        fn SelectObject(hdc: Hdc, obj: Hgdiobj) -> Hgdiobj;
        fn SetBkMode(hdc: Hdc, mode: i32) -> i32;
        fn SetTextColor(hdc: Hdc, color: u32) -> u32;
        fn CreateFontW(
            height: i32,
            width: i32,
            esc: i32,
            orient: i32,
            weight: i32,
            italic: u32,
            underline: u32,
            strike: u32,
            charset: u32,
            out_prec: u32,
            clip_prec: u32,
            quality: u32,
            pitch: u32,
            face: *const u16,
        ) -> Hfont;
        fn DeleteObject(obj: Hgdiobj) -> i32;
        fn DeleteDC(hdc: Hdc) -> i32;
    }

    const TRANSPARENT_BK: i32 = 1;
    const DT_LEFT: u32 = 0x0000_0000;
    const DT_CENTER: u32 = 0x0000_0001;
    const DT_RIGHT: u32 = 0x0000_0002;
    const DT_VCENTER: u32 = 0x0000_0004;
    const DT_SINGLELINE: u32 = 0x0000_0020;
    const DT_END_ELLIPSIS: u32 = 0x0000_8000;
    const DT_NOPREFIX: u32 = 0x0000_0800;
    const ANTIALIASED_QUALITY: u32 = 4;
    const SPLASH_TICKS: u8 = 16;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn bgr(rgb: u32) -> u32 {
        let (r, g, b) = rgb_parts(rgb);
        (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
    }

    pub(crate) struct OffscreenSurface {
        mem_dc: Hdc,
        dib: Hbitmap,
        bits: *mut u8,
        font_splash_big: Hfont,
        font_splash_sub: Hfont,
        font_header: Hfont,
        font_bank: Hfont,
        font_tab: Hfont,
        font_row_title: Hfont,
        font_row_sub: Hfont,
        font_badge: Hfont,
        font_wordmark: Hfont,
        font_wordmark_bold: Hfont,
        font_headline: Hfont,
        rgba_scratch: Vec<u8>,
    }

    unsafe impl Send for OffscreenSurface {}

    impl Drop for OffscreenSurface {
        fn drop(&mut self) {
            unsafe {
                for f in [
                    self.font_splash_big,
                    self.font_splash_sub,
                    self.font_header,
                    self.font_bank,
                    self.font_tab,
                    self.font_row_title,
                    self.font_row_sub,
                    self.font_badge,
                    self.font_wordmark,
                    self.font_wordmark_bold,
                    self.font_headline,
                ] {
                    if !f.is_null() {
                        let _ = DeleteObject(f);
                    }
                }
                if !self.dib.is_null() {
                    let _ = DeleteObject(self.dib);
                }
                if !self.mem_dc.is_null() {
                    let _ = DeleteDC(self.mem_dc);
                }
            }
        }
    }

    impl OffscreenSurface {
        fn new() -> Option<Self> {
            let mem_dc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
            if mem_dc.is_null() {
                return None;
            }
            let bmi = BitmapInfoHeader {
                size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                width: PHONE_W as i32,
                height: -(PHONE_H as i32), // top-down DIB
                planes: 1,
                bit_count: 32,
                compression: 0,
                size_image: 0,
                x_pels: 0,
                y_pels: 0,
                clr_used: 0,
                clr_important: 0,
            };
            let mut bits: *mut u8 = std::ptr::null_mut();
            let dib = unsafe {
                CreateDIBSection(mem_dc, &bmi, 0, &mut bits, std::ptr::null_mut(), 0)
            };
            if dib.is_null() || bits.is_null() {
                unsafe {
                    let _ = DeleteDC(mem_dc);
                }
                return None;
            }
            unsafe {
                let _ = SelectObject(mem_dc, dib);
                let _ = SetBkMode(mem_dc, TRANSPARENT_BK);
            }
            let face = wide("Segoe UI");
            let mk_font = |h: i32, weight: i32| unsafe {
                CreateFontW(
                    -h,
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    ANTIALIASED_QUALITY,
                    0,
                    face.as_ptr(),
                )
            };
            Some(Self {
                mem_dc,
                dib,
                bits,
                font_splash_big: mk_font(56, 700),
                font_splash_sub: mk_font(22, 400),
                font_header: mk_font(26, 600),
                font_bank: mk_font(20, 600),
                font_tab: mk_font(20, 600),
                font_row_title: mk_font(24, 600),
                font_row_sub: mk_font(18, 400),
                font_badge: mk_font(22, 700),
                font_wordmark: mk_font(38, 300),
                font_wordmark_bold: mk_font(38, 700),
                font_headline: mk_font(42, 700),
                rgba_scratch: vec![0u8; PHONE_W * PHONE_H * 4],
            })
        }

        #[allow(clippy::too_many_arguments)]
        unsafe fn draw_text(
            &self,
            font: Hfont,
            text: &str,
            left: i32,
            top: i32,
            right: i32,
            bottom: i32,
            rgb: u32,
            flags: u32,
        ) {
            let old = unsafe { SelectObject(self.mem_dc, font) };
            unsafe { SetTextColor(self.mem_dc, bgr(rgb)) };
            let mut r = RectW {
                left,
                top,
                right,
                bottom,
            };
            let w = wide(text);
            unsafe {
                DrawTextW(
                    self.mem_dc,
                    w.as_ptr(),
                    (w.len().saturating_sub(1)) as i32,
                    &mut r,
                    flags | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
                );
                let _ = SelectObject(self.mem_dc, old);
            }
        }

        fn bgra_dib_to_opaque_rgba(&mut self) -> &[u8] {
            let src = unsafe { std::slice::from_raw_parts(self.bits, PHONE_W * PHONE_H * 4) };
            let dst = &mut self.rgba_scratch;
            for i in 0..(PHONE_W * PHONE_H) {
                let p = i * 4;
                dst[p] = src[p + 2];     // R
                dst[p + 1] = src[p + 1]; // G
                dst[p + 2] = src[p];     // B
                dst[p + 3] = 255;        // Opaque glass surface
            }
            dst
        }

        fn render_splash(&mut self, brand: AppBrand) -> &[u8] {
            let buf = unsafe { std::slice::from_raw_parts_mut(self.bits, PHONE_W * PHONE_H * 4) };
            render_splash_chrome(buf, brand);
            let w = PHONE_W as i32;
            let h = PHONE_H as i32;
            let word_col = if brand.bright_splash { 0x0A_0D_14 } else { 0xF8_FA_FC };
            let accent_col = if brand.bright_splash { 0xFF_FF_FF } else { brand.accent_top };
            let sub_col = if brand.bright_splash { 0x0F_17_2A } else { 0x94_A3_B8 };
            unsafe {
                self.draw_text(
                    self.font_splash_big,
                    brand.splash_word_a,
                    36,
                    h / 2 + 44,
                    w - 36,
                    h / 2 + 110,
                    word_col,
                    DT_CENTER,
                );
                self.draw_text(
                    self.font_splash_big,
                    brand.splash_word_b,
                    36,
                    h / 2 + 106,
                    w - 36,
                    h / 2 + 172,
                    accent_col,
                    DT_CENTER,
                );
                self.draw_text(
                    self.font_splash_sub,
                    brand.tagline,
                    44,
                    h - 118,
                    w - 44,
                    h - 76,
                    sub_col,
                    DT_CENTER,
                );
            }
            self.bgra_dib_to_opaque_rgba()
        }

        pub(crate) fn render_custom_splash(&mut self, style: &CustomAppStyle) -> &[u8] {
            let brand = AppBrand {
                namespace: ModNamespace::CareerGarage,
                app_name: "App",
                splash_word_a: "",
                splash_word_b: "",
                short_badge: "",
                tagline: "",
                hotkey_hint: "",
                accent_top: style.accent_top,
                accent_bottom: style.accent_bottom,
                bright_splash: style.bright_splash,
                glyph: AppGlyph::Shield,
            };
            let buf = unsafe { std::slice::from_raw_parts_mut(self.bits, PHONE_W * PHONE_H * 4) };
            render_splash_chrome(buf, brand);
            let w = PHONE_W as i32;
            let h = PHONE_H as i32;
            let word_col = if style.bright_splash { 0x0A_0D_14 } else { 0xF8_FA_FC };
            let accent_col = if style.bright_splash { 0xFF_FF_FF } else { style.accent_top };
            let sub_col = if style.bright_splash { 0x0F_17_2A } else { 0x94_A3_B8 };
            unsafe {
                self.draw_text(
                    self.font_splash_big,
                    &style.splash_word_a,
                    36,
                    h / 2 + 44,
                    w - 36,
                    h / 2 + 110,
                    word_col,
                    DT_CENTER,
                );
                if !style.splash_word_b.is_empty() {
                    self.draw_text(
                        self.font_splash_big,
                        &style.splash_word_b,
                        36,
                        h / 2 + 106,
                        w - 36,
                        h / 2 + 172,
                        accent_col,
                        DT_CENTER,
                    );
                }
                if !style.splash_tagline.is_empty() {
                    self.draw_text(
                        self.font_splash_sub,
                        &style.splash_tagline,
                        44,
                        h - 118,
                        w - 44,
                        h - 76,
                        sub_col,
                        DT_CENTER,
                    );
                }
            }
            self.bgra_dib_to_opaque_rgba()
        }

        pub(crate) fn render_custom_list(
            &mut self,
            style: &CustomAppStyle,
            bank_balance: u64,
            tabs: &[String],
            active_tab: usize,
            rows: &[PhoneRow],
            selected_index: usize,
        ) -> &[u8] {
            let buf = unsafe { std::slice::from_raw_parts_mut(self.bits, PHONE_W * PHONE_H * 4) };
            render_custom_phone_chrome(
                buf,
                style.accent_top,
                style.accent_bottom,
                tabs.len(),
                active_tab,
                rows.len(),
                selected_index,
            );
            let w = PHONE_W as i32;
            let bank_str = format_money(bank_balance);

            unsafe {
                self.draw_text(
                    self.font_header,
                    &style.app_name,
                    CONTENT_X + 52,
                    HEADER_Y,
                    if style.show_bank_balance { w - 170 } else { w - CONTENT_X },
                    HEADER_Y + 52,
                    0xF1_F5_F9,
                    DT_LEFT,
                );
                if style.show_bank_balance {
                    self.draw_text(
                        self.font_bank,
                        &bank_str,
                        w - 166,
                        HEADER_Y,
                        w - CONTENT_X,
                        HEADER_Y + 52,
                        0x94_A3_B8,
                        DT_RIGHT,
                    );
                }

                let tab_count = tabs.len().max(1);
                let tab_w = CONTENT_W / (tab_count as i32);
                for (i, tname) in tabs.iter().enumerate() {
                    let tx = CONTENT_X + (i as i32) * tab_w;
                    let col = if i == active_tab { 0xFF_FF_FF } else { 0x64_74_8B };
                    self.draw_text(
                        self.font_tab,
                        tname,
                        tx + 4,
                        TAB_Y,
                        tx + tab_w - 4,
                        TAB_Y + 44,
                        col,
                        DT_CENTER,
                    );
                }

                let (start, end) = visible_row_range(rows.len(), selected_index);
                if rows.is_empty() {
                    self.draw_text(
                        self.font_row_title,
                        "Empty",
                        CONTENT_X,
                        ROW_START_Y + 70,
                        w - CONTENT_X,
                        ROW_START_Y + 120,
                        0x47_55_69,
                        DT_CENTER,
                    );
                } else {
                    for (slot, idx) in (start..end).enumerate() {
                        let row = &rows[idx];
                        let ry = ROW_START_Y + (slot as i32) * (ROW_H + ROW_GAP);
                        let selected = idx == selected_index;
                        let title_col = if !row.enabled {
                            0x47_55_69
                        } else if selected {
                            0xFF_FF_FF
                        } else {
                            0xE2_E8_F0
                        };
                        let has_badge = !row.badge.is_empty();
                        let text_right = if has_badge { w - CONTENT_X - 156 } else { w - CONTENT_X - 20 };

                        if row.subtitle.is_empty() {
                            self.draw_text(
                                self.font_row_title,
                                &row.title,
                                CONTENT_X + 20,
                                ry + 10,
                                text_right,
                                ry + ROW_H - 10,
                                title_col,
                                DT_LEFT,
                            );
                        } else {
                            self.draw_text(
                                self.font_row_title,
                                &row.title,
                                CONTENT_X + 20,
                                ry + 14,
                                text_right,
                                ry + 50,
                                title_col,
                                DT_LEFT,
                            );
                            self.draw_text(
                                self.font_row_sub,
                                &row.subtitle,
                                CONTENT_X + 20,
                                ry + 52,
                                text_right,
                                ry + 84,
                                0x8B_95_A7,
                                DT_LEFT,
                            );
                        }
                        if has_badge {
                            let badge_col = if selected { style.accent_top } else { 0xCB_D5_E1 };
                            self.draw_text(
                                self.font_badge,
                                &row.badge,
                                w - CONTENT_X - 152,
                                ry + 12,
                                w - CONTENT_X - 18,
                                ry + ROW_H - 12,
                                badge_col,
                                DT_RIGHT,
                            );
                        }
                    }
                }

                if !rows.is_empty() {
                    let count_str = format!("{} / {}", selected_index + 1, rows.len());
                    self.draw_text(
                        self.font_row_sub,
                        &count_str,
                        CONTENT_X,
                        PHONE_H as i32 - 44,
                        w - CONTENT_X,
                        PHONE_H as i32 - 14,
                        0x47_55_69,
                        DT_CENTER,
                    );
                }
            }

            self.bgra_dib_to_opaque_rgba()
        }

        pub(crate) fn new_surface() -> Option<Self> {
            Self::new()
        }

        fn render_screen(&mut self, snap: &PhoneScreenSnapshot) -> &[u8] {
            let buf = unsafe { std::slice::from_raw_parts_mut(self.bits, PHONE_W * PHONE_H * 4) };
            render_phone_chrome(buf, snap);

            let brand = AppBrand::for_namespace(snap.owner);
            let w = PHONE_W as i32;
            let bank_str = format_money(snap.bank_balance);

            unsafe {
                // Header: clean app title left, BuckMe balance right
                self.draw_text(
                    self.font_header,
                    brand.app_name,
                    CONTENT_X + 52,
                    HEADER_Y,
                    w - 170,
                    HEADER_Y + 52,
                    0xF1_F5_F9,
                    DT_LEFT,
                );
                self.draw_text(
                    self.font_bank,
                    &bank_str,
                    w - 166,
                    HEADER_Y,
                    w - CONTENT_X,
                    HEADER_Y + 52,
                    0x94_A3_B8,
                    DT_RIGHT,
                );

                // Minimalist flat tab strip
                let tab_count = snap.tabs.len().max(1);
                let tab_w = CONTENT_W / (tab_count as i32);
                for (i, tname) in snap.tabs.iter().enumerate() {
                    let tx = CONTENT_X + (i as i32) * tab_w;
                    let col = if i == snap.active_tab { 0xFF_FF_FF } else { 0x64_74_8B };
                    self.draw_text(
                        self.font_tab,
                        tname,
                        tx + 4,
                        TAB_Y,
                        tx + tab_w - 4,
                        TAB_Y + 44,
                        col,
                        DT_CENTER,
                    );
                }

                // Spacious cards matching GTA VI's `My Vehicles` / `rydeme`
                let (start, end) = visible_row_range(snap.rows.len(), snap.selected_index);
                if snap.rows.is_empty() {
                    self.draw_text(
                        self.font_row_title,
                        "Empty",
                        CONTENT_X,
                        ROW_START_Y + 70,
                        w - CONTENT_X,
                        ROW_START_Y + 120,
                        0x47_55_69,
                        DT_CENTER,
                    );
                } else {
                    for (slot, idx) in (start..end).enumerate() {
                        let row = &snap.rows[idx];
                        let ry = ROW_START_Y + (slot as i32) * (ROW_H + ROW_GAP);
                        let selected = idx == snap.selected_index;
                        let title_col = if !row.enabled {
                            0x47_55_69
                        } else if selected {
                            0xFF_FF_FF
                        } else {
                            0xE2_E8_F0
                        };
                        let has_badge = !row.badge.is_empty();
                        let text_right = if has_badge { w - CONTENT_X - 156 } else { w - CONTENT_X - 20 };

                        if row.subtitle.is_empty() {
                            self.draw_text(
                                self.font_row_title,
                                &row.title,
                                CONTENT_X + 20,
                                ry + 10,
                                text_right,
                                ry + ROW_H - 10,
                                title_col,
                                DT_LEFT,
                            );
                        } else {
                            self.draw_text(
                                self.font_row_title,
                                &row.title,
                                CONTENT_X + 20,
                                ry + 14,
                                text_right,
                                ry + 50,
                                title_col,
                                DT_LEFT,
                            );
                            self.draw_text(
                                self.font_row_sub,
                                &row.subtitle,
                                CONTENT_X + 20,
                                ry + 52,
                                text_right,
                                ry + 84,
                                0x8B_95_A7,
                                DT_LEFT,
                            );
                        }
                        if has_badge {
                            let badge_col = if selected { brand.accent_top } else { 0xCB_D5_E1 };
                            self.draw_text(
                                self.font_badge,
                                &row.badge,
                                w - CONTENT_X - 152,
                                ry + 12,
                                w - CONTENT_X - 18,
                                ry + ROW_H - 12,
                                badge_col,
                                DT_RIGHT,
                            );
                        }
                    }
                }

                // Quiet bottom index indicator (no keybind spam — GTA VI HUD shows SELECT/BACK)
                if !snap.rows.is_empty() {
                    let count_str = format!("{} / {}", snap.selected_index + 1, snap.rows.len());
                    self.draw_text(
                        self.font_row_sub,
                        &count_str,
                        CONTENT_X,
                        PHONE_H as i32 - 44,
                        w - CONTENT_X,
                        PHONE_H as i32 - 14,
                        0x47_55_69,
                        DT_CENTER,
                    );
                }
            }

            self.bgra_dib_to_opaque_rgba()
        }
    }

    impl OffscreenSurface {
        /// A screen of the Lüser app; its tab is `snap.active_tab`.
        fn render_luser(&mut self, snap: &PhoneScreenSnapshot) -> &[u8] {
            use crate::luser_ui::*;
            let theme = theme(snap.active_tab);
            let buf = unsafe { std::slice::from_raw_parts_mut(self.bits, PHONE_W * PHONE_H * 4) };
            draw_chrome(buf, theme, snap.tabs.len(), snap.active_tab, snap.rows.len(), snap.selected_index);
            let right = PHONE_W as i32 - EDGE;
            let status = snap.banner.as_ref().map_or("", |(text, _)| text.as_str());
            unsafe {
                self.draw_luser_name(snap.active_tab, EDGE, HEADER_Y, theme.text);
                let bank = format_money(snap.bank_balance);
                self.draw_text(self.font_bank, &bank, right - 150, HEADER_Y, right, HEADER_Y + 52, theme.text, DT_RIGHT);
                for (i, tab) in snap.tabs.iter().enumerate() {
                    let x = EDGE + i as i32 * (TAB_W + TAB_GAP);
                    let color = if i == snap.active_tab { theme.chosen_text } else { theme.text };
                    self.draw_text(self.font_tab, tab, x, TAB_Y, x + TAB_W, TAB_Y + TAB_H, color, DT_CENTER);
                }
                self.draw_text(self.font_headline, theme.headline, EDGE, HEADLINE_Y, right, HEADLINE_Y + 58, theme.text, DT_LEFT);
                self.draw_text(self.font_row_sub, status, EDGE, HEADLINE_Y + 62, right, HEADLINE_Y + 94, theme.faint, DT_LEFT);
                for (i, row) in snap.rows.iter().enumerate() {
                    let y = ROW_Y + i as i32 * (ROW_H + ROW_GAP);
                    let chosen = i == snap.selected_index;
                    let (text, faint) =
                        if chosen { (theme.chosen_text, theme.chosen_faint) } else { (theme.text, theme.faint) };
                    self.draw_text(self.font_row_title, &row.title, EDGE + 20, y + 14, right - 156, y + 50, text, DT_LEFT);
                    self.draw_text(self.font_row_sub, &row.subtitle, EDGE + 20, y + 52, right - 156, y + 84, faint, DT_LEFT);
                    self.draw_text(self.font_badge, &row.badge, right - 152, y + 12, right - 18, y + ROW_H - 12, text, DT_RIGHT);
                }
            }
            self.bgra_dib_to_opaque_rgba()
        }

        unsafe fn text_width(&self, font: Hfont, text: &str) -> i32 {
            const DT_CALCRECT: u32 = 0x400;
            let mut r = RectW { left: 0, top: 0, right: 0, bottom: 0 };
            let w = wide(text);
            unsafe {
                let old = SelectObject(self.mem_dc, font);
                DrawTextW(
                    self.mem_dc,
                    w.as_ptr(),
                    (w.len().saturating_sub(1)) as i32,
                    &mut r,
                    DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
                );
                let _ = SelectObject(self.mem_dc, old);
            }
            r.right - r.left
        }

        /// Where "Eats" starts after a thin "Lüser", one ordinary space on.
        unsafe fn eats_offset(&self) -> i32 {
            unsafe { self.text_width(self.font_wordmark, "Lüser ") }
        }

        unsafe fn luser_name_width(&self, tab: usize) -> i32 {
            if tab != crate::luser_ui::EATS_TAB {
                unsafe { self.text_width(self.font_wordmark, "Lüser") }
            } else {
                unsafe { self.eats_offset() + self.text_width(self.font_wordmark_bold, "Eats") }
            }
        }

        /// "Lüser", or "Lüser Eats" with the second word bold, from `x` on.
        unsafe fn draw_luser_name(&self, tab: usize, x: i32, y: i32, color: u32) {
            let right = PHONE_W as i32;
            unsafe {
                self.draw_text(self.font_wordmark, "Lüser", x, y, right, y + 52, color, DT_LEFT);
                if tab == crate::luser_ui::EATS_TAB {
                    let x = x + self.eats_offset();
                    self.draw_text(self.font_wordmark_bold, "Eats", x, y, right, y + 52, color, DT_LEFT);
                }
            }
        }

        /// The opening screen: nothing but the small wordmark.
        fn render_luser_splash(&mut self, tab: usize) -> &[u8] {
            let theme = crate::luser_ui::theme(tab);
            let buf = unsafe { std::slice::from_raw_parts_mut(self.bits, PHONE_W * PHONE_H * 4) };
            crate::luser_ui::draw_chrome(buf, theme, 0, 0, 0, 0);
            unsafe {
                let x = (PHONE_W as i32 - self.luser_name_width(tab)) / 2;
                self.draw_luser_name(tab, x, PHONE_H as i32 / 2 - 26, theme.text);
            }
            self.bgra_dib_to_opaque_rgba()
        }
    }

    /// Whose look a screen has.
    #[derive(Clone, Copy)]
    enum Skin {
        Brand(ModNamespace),
        /// The Lüser app, by its handle on the phone.
        Luser(u8),
    }

    /// Per-DLL offscreen 3D phone-glass renderer. Uploads updated `512x896` RGBA8 textures
    /// into GTA VI's `TxdStore` only on splash launch or state changes (zero floating window).
    pub struct PhoneGlassRenderer {
        surface: Option<OffscreenSurface>,
        last_snap: Option<PhoneScreenSnapshot>,
        splash_remaining: u8,
        splash_drawn: bool,
    }

    impl Default for PhoneGlassRenderer {
        fn default() -> Self {
            Self::new()
        }
    }

    impl PhoneGlassRenderer {
        pub const fn new() -> Self {
            Self {
                surface: None,
                last_snap: None,
                splash_remaining: 0,
                splash_drawn: false,
            }
        }

        /// Triggers the authentic GTA VI brief launch splash screen when opening an app.
        pub fn begin_splash(&mut self) {
            self.splash_remaining = SPLASH_TICKS;
            self.splash_drawn = false;
            self.last_snap = None;
        }

        /// Publishes or clears the app's screen directly onto GTA VI's 3D phone glass via `np`.
        pub fn publish(
            &mut self,
            np: &SharedNativePhone,
            owner: ModNamespace,
            snapshot: Option<PhoneScreenSnapshot>,
        ) {
            self.show(np, Skin::Brand(owner), snapshot);
        }

        /// The same for the Lüser app, which `np` knows by `handle`.
        pub fn publish_luser(&mut self, np: &SharedNativePhone, handle: u8, snapshot: PhoneScreenSnapshot) {
            self.show(np, Skin::Luser(handle), Some(snapshot));
        }

        fn show(&mut self, np: &SharedNativePhone, skin: Skin, snapshot: Option<PhoneScreenSnapshot>) {
            let upload = |rgba: &[u8]| match skin {
                Skin::Brand(owner) => np.upload_app_screen(owner, rgba, PHONE_W as u32, PHONE_H as u32),
                // SAFETY: the surface is a whole screen of RGBA pixels.
                Skin::Luser(handle) => rgba.len() == PHONE_W * PHONE_H * 4
                    && unsafe { np.upload_app_screen_handle(handle, rgba.as_ptr(), PHONE_W as u32, PHONE_H as u32) },
            };
            let Some(snap) = snapshot else {
                self.last_snap = None;
                self.splash_remaining = 0;
                self.splash_drawn = false;
                return;
            };

            if self.surface.is_none() {
                self.surface = OffscreenSurface::new();
            }
            let Some(surface) = self.surface.as_mut() else {
                return;
            };

            if self.splash_remaining > 0 {
                self.splash_remaining -= 1;
                if !self.splash_drawn {
                    self.splash_drawn = true;
                    let _ = upload(match skin {
                        Skin::Brand(owner) => surface.render_splash(AppBrand::for_namespace(owner)),
                        Skin::Luser(_) => surface.render_luser_splash(snap.active_tab),
                    });
                }
                return;
            }

            if self.last_snap.as_ref() != Some(&snap) {
                let rgba = match skin {
                    Skin::Brand(_) => surface.render_screen(&snap),
                    Skin::Luser(_) => surface.render_luser(&snap),
                };
                if upload(rgba) {
                    self.last_snap = Some(snap);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_full_bleed_phone_glass_and_splash_for_every_mod_app() {
        let mut buf = vec![0u8; PHONE_W * PHONE_H * 4];
        for ns in [
            ModNamespace::CareerGarage,
            ModNamespace::RentBusinesses,
            ModNamespace::Homes,
            ModNamespace::WalkInDealers,
        ] {
            let brand = AppBrand::for_namespace(ns);
            assert!(!brand.app_name.is_empty());

            render_splash_chrome(&mut buf, brand);
            assert_eq!(buf[3], 255, "splash must be full-bleed opaque edge-to-edge");

            let snap = PhoneScreenSnapshot {
                owner: ns,
                clock_hhmm: "14:30".into(),
                bank_balance: 250_000,
                tabs: vec!["Main".into(), "Shop".into()],
                active_tab: 0,
                selected_index: 0,
                rows: vec![PhoneRow {
                    title: "Item One".into(),
                    subtitle: "Subtitle".into(),
                    badge: "$45,000".into(),
                    enabled: true,
                }],
                footer_hint: String::new(),
                banner: None,
            };
            render_phone_chrome(&mut buf, &snap);
            // Full-bleed edge-to-edge opaque surface for GTA VI's 3D phone render target
            assert_eq!(buf[3], 255);
            assert_eq!(buf[((PHONE_H / 2) * PHONE_W + (PHONE_W / 2)) * 4 + 3], 255);
        }
    }

    #[test]
    fn formats_money_with_commas() {
        assert_eq!(format_money(0), "$0");
        assert_eq!(format_money(950), "$950");
        assert_eq!(format_money(16_686), "$16,686");
        assert_eq!(format_money(1_250_000), "$1,250,000");
    }
}
