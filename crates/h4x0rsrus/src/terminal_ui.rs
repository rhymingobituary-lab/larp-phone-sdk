//! Pure black (`#000000`) & phosphor green (`#00FF41`) terminal UI & `>_` icon renderer
//! for `H4x0rsRus` on GTA VI's 3D smartphone glass (`512x1024`).

use larp_native::phone_ui::{
    fill_rounded_rect_grad, stroke_rounded_rect, visible_row_range, PHONE_H, PHONE_W, VISIBLE_ROWS,
};
#[cfg(windows)]
use larp_native::phone_ui::format_money;

pub const TERM_BG: u32 = 0x00_00_00;
pub const TERM_CARD: u32 = 0x03_0B_04;
pub const TERM_CARD_SEL: u32 = 0x06_1A_0A;
pub const TERM_GREEN: u32 = 0x00_FF_41;
pub const TERM_GREEN_SOFT: u32 = 0x39_D3_53;
pub const TERM_GREEN_DIM: u32 = 0x16_65_34;
pub const TERM_LINE: u32 = 0x0A_38_14;

const CONTENT_X: i32 = 24;
const CONTENT_W: i32 = PHONE_W as i32 - 48;
const HEADER_Y: i32 = 272;
const TAB_Y: i32 = 336;
#[cfg(windows)]
const PROMPT_Y: i32 = 392;
const ROW_START_Y: i32 = 426;
const ROW_H: i32 = 96;
const ROW_GAP: i32 = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalRow {
    pub title: String,
    pub subtitle: String,
    pub badge: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalScreen {
    pub bank_balance: u64,
    pub active_tab: usize,
    pub prompt_line: String,
    pub selected: usize,
    pub rows: Vec<TerminalRow>,
    pub status_line: String,
}

/// Signed distance from point `(px, py)` to line segment `(ax, ay)-(bx, by)`.
#[inline]
fn dist_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let wx = px - ax;
    let wy = py - ay;
    let len_sq = vx * vx + vy * vy;
    let t = if len_sq > 1e-6 {
        ((wx * vx + wy * vy) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = wx - vx * t;
    let dy = wy - vy * t;
    (dx * dx + dy * dy).sqrt()
}

/// Draws the circular black + phosphor green `>_` hacker icon onto a premultiplied BGRA
/// `PHONE_W x PHONE_H` canvas at `(x, y)` with diameter `size`.
pub fn draw_terminal_icon_bgra(buf: &mut [u8], x: i32, y: i32, size: i32) {
    let rad = size as f32 * 0.48;
    fill_rounded_rect_grad(buf, x, y, size, size, rad, 0x03_12_06, 0x00_00_00, 255);
    stroke_rounded_rect(buf, x, y, size, size, rad, (size as f32 * 0.032).max(1.8), TERM_GREEN, 245);

    let s = size as f32;
    let thick = (s * 0.055).max(1.8);
    // `>` chevron vertices
    let gx0 = x as f32 + s * 0.24;
    let gy0 = y as f32 + s * 0.32;
    let gx1 = x as f32 + s * 0.46;
    let gy1 = y as f32 + s * 0.50;
    let gy2 = y as f32 + s * 0.68;
    // `_` underscore cursor vertices
    let ux0 = x as f32 + s * 0.54;
    let ux1 = x as f32 + s * 0.78;
    let uy = y as f32 + s * 0.68;

    let x0 = x.max(0) as usize;
    let y0 = y.max(0) as usize;
    let x1 = (x + size).min(PHONE_W as i32) as usize;
    let y1 = (y + size).min(PHONE_H as i32) as usize;

    for py in y0..y1 {
        let fy = py as f32 + 0.5;
        for px in x0..x1 {
            let fx = px as f32 + 0.5;
            let d1 = dist_segment(fx, fy, gx0, gy0, gx1, gy1);
            let d2 = dist_segment(fx, fy, gx1, gy1, gx0, gy2);
            let d3 = dist_segment(fx, fy, ux0, uy, ux1, uy);
            let d = d1.min(d2).min(d3);
            let cov = (thick - d + 0.75).clamp(0.0, 1.0);
            if cov > 0.0 {
                let idx = (py * PHONE_W + px) * 4;
                let sa = (cov * 255.0).round() as u32;
                let inv = 255 - sa;
                // Blend bright #00FF41 (R=0, G=255, B=65)
                let db = buf[idx] as u32;
                let dg = buf[idx + 1] as u32;
                let dr = buf[idx + 2] as u32;
                buf[idx] = ((65 * sa + db * inv + 127) / 255).min(255) as u8;
                buf[idx + 1] = ((255 * sa + dg * inv + 127) / 255).min(255) as u8;
                buf[idx + 2] = ((dr * inv + 127) / 255).min(255) as u8;
                buf[idx + 3] = 255;
            }
        }
    }
}

/// Renders the `128x128` straight-alpha RGBA8 circular `>_` app icon for GTA VI's 3D phone grid.
pub fn render_hacker_icon_rgba(size: usize) -> Vec<u8> {
    let mut canvas = vec![0u8; PHONE_W * PHONE_H * 4];
    let s = size.min(PHONE_W).min(PHONE_H) as i32;
    draw_terminal_icon_bgra(&mut canvas, 0, 0, s);

    let su = s as usize;
    let mut out = vec![0u8; su * su * 4];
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

/// Draws pure-black + phosphor-green terminal chrome for the splash screen.
pub fn render_hacker_splash_chrome(buf: &mut [u8]) {
    let w = PHONE_W as i32;
    let h = PHONE_H as i32;
    fill_rounded_rect_grad(buf, 0, 0, w, h, 0.0, TERM_BG, TERM_BG, 255);
    // Subtle CRT scanlines
    for y in (28..h - 28).step_by(8) {
        fill_rounded_rect_grad(buf, 24, y, w - 48, 1, 0.0, 0x05_24_0C, 0x05_24_0C, 90);
    }
    stroke_rounded_rect(buf, 22, 22, w - 44, h - 44, 16.0, 2.2, TERM_GREEN, 220);
    draw_terminal_icon_bgra(buf, w / 2 - 52, h / 2 - 86, 104);
}

/// Draws pure-black + phosphor-green terminal chrome for the interactive `H4x0rsRus` app.
pub fn render_hacker_screen_chrome(buf: &mut [u8], screen: &TerminalScreen) {
    let w = PHONE_W as i32;
    let h = PHONE_H as i32;
    fill_rounded_rect_grad(buf, 0, 0, w, h, 0.0, TERM_BG, TERM_BG, 255);
    for y in (268..h - 12).step_by(6) {
        fill_rounded_rect_grad(buf, 0, y, w, 1, 0.0, 0x03_14_06, 0x03_14_06, 75);
    }

    // Header bar
    draw_terminal_icon_bgra(buf, CONTENT_X, HEADER_Y + 6, 40);
    fill_rounded_rect_grad(buf, 0, HEADER_Y + 56, w, 1, 0.0, TERM_LINE, TERM_LINE, 240);

    // 3 terminal tabs: Banks | HAARP | Police
    let tab_w = CONTENT_W / 3;
    for i in 0..3 {
        let tx = CONTENT_X + i * tab_w;
        if i as usize == screen.active_tab {
            fill_rounded_rect_grad(buf, tx + 6, TAB_Y + 44, tab_w - 12, 3, 1.5, TERM_GREEN, TERM_GREEN, 255);
        }
    }
    fill_rounded_rect_grad(buf, CONTENT_X, TAB_Y + 48, CONTENT_W, 1, 0.0, TERM_LINE, TERM_LINE, 220);

    // Command cards
    let (start, end) = visible_row_range(screen.rows.len(), screen.selected);
    for (slot, idx) in (start..end).enumerate() {
        let ry = ROW_START_Y + (slot as i32) * (ROW_H + ROW_GAP);
        let sel = idx == screen.selected;
        if sel {
            fill_rounded_rect_grad(buf, CONTENT_X, ry, CONTENT_W, ROW_H, 10.0, TERM_CARD_SEL, TERM_CARD, 255);
            stroke_rounded_rect(buf, CONTENT_X, ry, CONTENT_W, ROW_H, 10.0, 2.6, TERM_GREEN, 250);
        } else {
            fill_rounded_rect_grad(buf, CONTENT_X, ry, CONTENT_W, ROW_H, 10.0, TERM_CARD, TERM_BG, 255);
            stroke_rounded_rect(buf, CONTENT_X, ry, CONTENT_W, ROW_H, 10.0, 1.0, TERM_LINE, 200);
        }
    }

    if screen.rows.len() > VISIBLE_ROWS {
        let track_y = ROW_START_Y;
        let track_h = (VISIBLE_ROWS as i32) * (ROW_H + ROW_GAP) - ROW_GAP;
        let thumb_h = ((track_h as f32) * (VISIBLE_ROWS as f32 / screen.rows.len() as f32)).max(36.0) as i32;
        let max_start = (screen.rows.len() - VISIBLE_ROWS).max(1) as f32;
        let frac = (start as f32 / max_start).clamp(0.0, 1.0);
        let thumb_y = track_y + ((track_h - thumb_h) as f32 * frac) as i32;
        fill_rounded_rect_grad(buf, w - 10, track_y, 4, track_h, 2.0, TERM_LINE, TERM_LINE, 200);
        fill_rounded_rect_grad(buf, w - 10, thumb_y, 4, thumb_h, 2.0, TERM_GREEN, TERM_GREEN, 240);
    }
}

#[cfg(windows)]
pub mod win_terminal {
    use std::ffi::c_void;

    use super::*;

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

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn bgr(rgb: u32) -> u32 {
        let r = (rgb >> 16) & 0xFF;
        let g = (rgb >> 8) & 0xFF;
        let b = rgb & 0xFF;
        r | (g << 8) | (b << 16)
    }

    pub struct TerminalRenderer {
        mem_dc: Hdc,
        dib: Hbitmap,
        bits: *mut u8,
        font_splash_big: Hfont,
        font_splash_sub: Hfont,
        font_header: Hfont,
        font_tab: Hfont,
        font_prompt: Hfont,
        font_row_title: Hfont,
        font_row_sub: Hfont,
        font_badge: Hfont,
        rgba_scratch: Vec<u8>,
    }

    unsafe impl Send for TerminalRenderer {}

    impl Drop for TerminalRenderer {
        fn drop(&mut self) {
            unsafe {
                for f in [
                    self.font_splash_big,
                    self.font_splash_sub,
                    self.font_header,
                    self.font_tab,
                    self.font_prompt,
                    self.font_row_title,
                    self.font_row_sub,
                    self.font_badge,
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

    impl TerminalRenderer {
        pub fn new() -> Option<Self> {
            let mem_dc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
            if mem_dc.is_null() {
                return None;
            }
            let bmi = BitmapInfoHeader {
                size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                width: PHONE_W as i32,
                height: -(PHONE_H as i32),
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
            let face = wide("Consolas");
            let mk_font = |h: i32, weight: i32| unsafe {
                CreateFontW(
                    -h, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, ANTIALIASED_QUALITY, 0, face.as_ptr(),
                )
            };
            Some(Self {
                mem_dc,
                dib,
                bits,
                font_splash_big: mk_font(54, 700),
                font_splash_sub: mk_font(22, 700),
                font_header: mk_font(26, 700),
                font_tab: mk_font(20, 700),
                font_prompt: mk_font(18, 700),
                font_row_title: mk_font(23, 700),
                font_row_sub: mk_font(17, 400),
                font_badge: mk_font(21, 700),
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
            let mut r = RectW { left, top, right, bottom };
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

        fn to_opaque_rgba(&mut self) -> &[u8] {
            let src = unsafe { std::slice::from_raw_parts(self.bits, PHONE_W * PHONE_H * 4) };
            let dst = &mut self.rgba_scratch;
            for i in 0..(PHONE_W * PHONE_H) {
                let p = i * 4;
                dst[p] = src[p + 2];
                dst[p + 1] = src[p + 1];
                dst[p + 2] = src[p];
                dst[p + 3] = 255;
            }
            dst
        }

        pub fn render_splash(&mut self) -> &[u8] {
            let buf = unsafe { std::slice::from_raw_parts_mut(self.bits, PHONE_W * PHONE_H * 4) };
            render_hacker_splash_chrome(buf);
            let w = PHONE_W as i32;
            let h = PHONE_H as i32;
            unsafe {
                self.draw_text(
                    self.font_splash_big,
                    "H4x0rsRus",
                    32,
                    h / 2 + 44,
                    w - 32,
                    h / 2 + 114,
                    TERM_GREEN,
                    DT_CENTER,
                );
                self.draw_text(
                    self.font_splash_sub,
                    "> H4ck the planet!_",
                    36,
                    h / 2 + 124,
                    w - 36,
                    h / 2 + 168,
                    TERM_GREEN_SOFT,
                    DT_CENTER,
                );
            }
            self.to_opaque_rgba()
        }

        pub fn render_screen(&mut self, screen: &TerminalScreen) -> &[u8] {
            let buf = unsafe { std::slice::from_raw_parts_mut(self.bits, PHONE_W * PHONE_H * 4) };
            render_hacker_screen_chrome(buf, screen);
            let w = PHONE_W as i32;
            let bank_str = format_money(screen.bank_balance);

            unsafe {
                self.draw_text(
                    self.font_header,
                    "H4x0rsRus",
                    CONTENT_X + 52,
                    HEADER_Y,
                    w - 172,
                    HEADER_Y + 52,
                    TERM_GREEN,
                    DT_LEFT,
                );
                self.draw_text(
                    self.font_tab,
                    &bank_str,
                    w - 168,
                    HEADER_Y,
                    w - CONTENT_X,
                    HEADER_Y + 52,
                    TERM_GREEN_SOFT,
                    DT_RIGHT,
                );

                let tabs = ["Banks", "HAARP", "Police"];
                let tab_w = CONTENT_W / 3;
                for (i, label) in tabs.iter().enumerate() {
                    let tx = CONTENT_X + (i as i32) * tab_w;
                    let col = if i == screen.active_tab { TERM_GREEN } else { TERM_GREEN_DIM };
                    self.draw_text(
                        self.font_tab,
                        label,
                        tx + 4,
                        TAB_Y,
                        tx + tab_w - 4,
                        TAB_Y + 42,
                        col,
                        DT_CENTER,
                    );
                }

                self.draw_text(
                    self.font_prompt,
                    &screen.prompt_line,
                    CONTENT_X,
                    PROMPT_Y,
                    w - CONTENT_X,
                    PROMPT_Y + 28,
                    TERM_GREEN_SOFT,
                    DT_LEFT,
                );

                let (start, end) = visible_row_range(screen.rows.len(), screen.selected);
                for (slot, idx) in (start..end).enumerate() {
                    let row = &screen.rows[idx];
                    let ry = ROW_START_Y + (slot as i32) * (ROW_H + ROW_GAP);
                    let sel = idx == screen.selected;
                    let title_col = if sel { TERM_GREEN } else { TERM_GREEN_SOFT };
                    let sub_col = if sel { TERM_GREEN_SOFT } else { TERM_GREEN_DIM };
                    let has_badge = !row.badge.is_empty();
                    let text_right = if has_badge { w - CONTENT_X - 150 } else { w - CONTENT_X - 16 };

                    self.draw_text(
                        self.font_row_title,
                        &row.title,
                        CONTENT_X + 16,
                        ry + 12,
                        text_right,
                        ry + 48,
                        title_col,
                        DT_LEFT,
                    );
                    self.draw_text(
                        self.font_row_sub,
                        &row.subtitle,
                        CONTENT_X + 16,
                        ry + 50,
                        text_right,
                        ry + 82,
                        sub_col,
                        DT_LEFT,
                    );
                    if has_badge {
                        self.draw_text(
                            self.font_badge,
                            &row.badge,
                            w - CONTENT_X - 146,
                            ry + 12,
                            w - CONTENT_X - 16,
                            ry + ROW_H - 12,
                            TERM_GREEN,
                            DT_RIGHT,
                        );
                    }
                }

                let bottom_text = if !screen.status_line.is_empty() {
                    screen.status_line.clone()
                } else {
                    format!("> {} / {}_", screen.selected + 1, screen.rows.len().max(1))
                };
                self.draw_text(
                    self.font_row_sub,
                    &bottom_text,
                    CONTENT_X,
                    PHONE_H as i32 - 44,
                    w - CONTENT_X,
                    PHONE_H as i32 - 14,
                    TERM_GREEN_SOFT,
                    DT_CENTER,
                );
            }
            self.to_opaque_rgba()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_green_on_black_icon_and_terminal_chrome() {
        let icon = render_hacker_icon_rgba(128);
        assert_eq!(icon.len(), 128 * 128 * 4);
        // Verify bright green pixels (#00FF41) exist inside the >_ icon
        let green_pixels = icon
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[1] > 200 && px[0] < 30 && px[3] > 200)
            .count();
        assert!(green_pixels > 200, "expected visible green >_ glyph pixels");

        let mut buf = vec![0u8; PHONE_W * PHONE_H * 4];
        render_hacker_splash_chrome(&mut buf);
        assert_eq!(buf[3], 255);
    }
}
