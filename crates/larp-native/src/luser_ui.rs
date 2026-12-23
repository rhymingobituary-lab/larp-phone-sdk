//! How the Lüser app looks: a thin white wordmark on black for rides, black on green for Eats.
//! A parody with its own lettering, colours and jokes; nothing is taken from anyone's logo.

use crate::phone_ui::{fill_rounded_rect_grad, PHONE_H, PHONE_W};

/// "Lüser", as coverage from 0 to 255, drawn from the Ubuntu font.
const WORDMARK: &[u8; WORDMARK_W * WORDMARK_H] = include_bytes!("../assets/luser_wordmark_256.bin");
const WORDMARK_W: usize = 256;
const WORDMARK_H: usize = 79;

/// Colours of one tab, as 0xRRGGBB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub background: u32,
    pub text: u32,
    pub faint: u32,
    pub card: u32,
    /// The highlighted row and tab.
    pub chosen: u32,
    pub chosen_text: u32,
    pub chosen_faint: u32,
    pub headline: &'static str,
}

pub const RIDES: Theme = Theme {
    background: 0x00_00_00,
    text: 0xFF_FF_FF,
    faint: 0x9A_9A_9A,
    card: 0x1C_1C_1C,
    chosen: 0xFF_FF_FF,
    chosen_text: 0x00_00_00,
    chosen_faint: 0x55_55_55,
    headline: "Go nowhere",
};

pub const EATS: Theme = Theme {
    background: 0x14_B8_66,
    text: 0x0B_0B_0B,
    faint: 0x0C_45_28,
    card: 0x3C_CC_85,
    chosen: 0xFF_FF_FF,
    chosen_text: 0x0B_0B_0B,
    chosen_faint: 0x55_55_55,
    headline: "Cold food near you",
};

pub const SETTINGS: Theme = Theme {
    background: 0x1C_1C_1E,
    text: 0xFF_FF_FF,
    faint: 0x9A_9A_9A,
    card: 0x33_33_36,
    chosen: 0xFF_FF_FF,
    chosen_text: 0x00_00_00,
    chosen_faint: 0x55_55_55,
    headline: "Terms may hurt",
};

/// The tab of Lüser Eats, which has the longer name on it.
pub const EATS_TAB: usize = 1;

/// The themes by tab.
pub const fn theme(tab: usize) -> Theme {
    match tab {
        0 => RIDES,
        EATS_TAB => EATS,
        _ => SETTINGS,
    }
}

pub const EDGE: i32 = 24;
pub const HEADER_Y: i32 = 272;
pub const TAB_Y: i32 = 334;
pub const TAB_H: i32 = 48;
pub const TAB_W: i32 = 148;
/// Three tabs fill the width between the edges.
pub const TAB_GAP: i32 = 10;
pub const HEADLINE_Y: i32 = 404;
pub const ROW_Y: i32 = 520;
pub const ROW_H: i32 = 104;
pub const ROW_GAP: i32 = 14;

/// Everything on the screen but the words.
pub fn draw_chrome(buf: &mut [u8], theme: Theme, tabs: usize, tab: usize, rows: usize, chosen: usize) {
    let (w, h) = (PHONE_W as i32, PHONE_H as i32);
    fill_rounded_rect_grad(buf, 0, 0, w, h, 0.0, theme.background, theme.background, 255);
    for i in 0..tabs {
        let color = if i == tab { theme.chosen } else { theme.card };
        let x = EDGE + i as i32 * (TAB_W + TAB_GAP);
        fill_rounded_rect_grad(buf, x, TAB_Y, TAB_W, TAB_H, TAB_H as f32 / 2.0, color, color, 255);
    }
    for i in 0..rows {
        let color = if i == chosen { theme.chosen } else { theme.card };
        let y = ROW_Y + i as i32 * (ROW_H + ROW_GAP);
        fill_rounded_rect_grad(buf, EDGE, y, w - 2 * EDGE, ROW_H, 14.0, color, color, 255);
    }
}

/// How much of the pixel at (`x`, `y`) the wordmark covers when it is `width` wide.
fn wordmark_coverage(x: usize, y: usize, width: usize) -> u8 {
    let span = |i: usize, limit: usize| {
        let from = i * WORDMARK_W / width;
        from..((i + 1) * WORDMARK_W).div_ceil(width).min(limit).max(from)
    };
    let (rows, columns) = (span(y, WORDMARK_H), span(x, WORDMARK_W));
    let count = rows.len() * columns.len();
    let sum: usize = rows.flat_map(|r| columns.clone().map(move |c| WORDMARK[r * WORDMARK_W + c] as usize)).sum();
    sum.checked_div(count).unwrap_or(0) as u8
}

/// The app's icon: a black disc with the small white wordmark, as straight RGBA.
pub fn icon_rgba(size: usize) -> Vec<u8> {
    let mut out = vec![0u8; size * size * 4];
    let radius = size as f32 * 0.48;
    let width = size * 60 / 100;
    let height = WORDMARK_H * width / WORDMARK_W;
    let (left, top) = ((size - width) / 2, (size - height) / 2);
    for y in 0..size {
        for x in 0..size {
            let centre = size as f32 / 2.0;
            let from_centre = (x as f32 + 0.5 - centre).hypot(y as f32 + 0.5 - centre);
            let alpha = ((radius - from_centre + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
            // A thin rim, so that it does not vanish on a dark wallpaper.
            let rim = if from_centre > radius - 1.8 { 70 } else { 0 };
            let inside = (left..left + width).contains(&x) && (top..top + height).contains(&y);
            let white = if inside { wordmark_coverage(x - left, y - top, width) } else { rim };
            out[(y * size + x) * 4..][..4].copy_from_slice(&[white, white, white, alpha]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_is_a_black_disc_with_white_letters() {
        let icon = icon_rgba(128);
        let pixel = |x: usize, y: usize| &icon[(y * 128 + x) * 4..][..4];
        assert_eq!(pixel(0, 0)[3], 0, "round");
        assert_eq!(pixel(64, 20), [0, 0, 0, 255]);
        let lit = icon.chunks(4).filter(|p| p[0] > 200 && p[3] == 255).count();
        assert!((100..2_000).contains(&lit), "{lit} white pixels");
    }

    /// Writes the icon and both tabs, without their words, for looking at.
    #[test]
    #[ignore = "writes files to LUSER_PREVIEW"]
    fn preview() {
        let dir = std::path::PathBuf::from(std::env::var("LUSER_PREVIEW").unwrap());
        std::fs::write(dir.join("icon.rgba"), icon_rgba(128)).unwrap();
        for tab in 0..3 {
            let mut buf = vec![0u8; PHONE_W * PHONE_H * 4];
            draw_chrome(&mut buf, theme(tab), 3, tab, 2, 0);
            std::fs::write(dir.join(format!("tab{tab}.bgra")), buf).unwrap();
        }
    }

    #[test]
    fn the_tabs_look_nothing_alike() {
        let mut buf = vec![0u8; PHONE_W * PHONE_H * 4];
        let mut corner = |tab| {
            draw_chrome(&mut buf, theme(tab), 3, tab, 2, 0);
            [buf[2], buf[1], buf[0], buf[3]]
        };
        assert_eq!(corner(0), [0, 0, 0, 255]);
        assert_eq!(corner(1), [0x14, 0xB8, 0x66, 255]);
        assert_eq!(corner(2), [0x1C, 0x1C, 0x1E, 255]);
        assert_eq!(EDGE + 3 * TAB_W + 2 * TAB_GAP, PHONE_W as i32 - EDGE, "all three fit");
    }
}
