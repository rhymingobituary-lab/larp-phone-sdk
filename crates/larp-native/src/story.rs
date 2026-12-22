//! Read-only view of the game's story state: whether a mission is running, which save is loaded.

use crate::image::GameImage;

/// Setter behind `MISC::SET_MISSION_FLAG`: `cmp [flag], cl; je +6; mov [flag], cl; ret`.
/// Reading the flag through it follows VISE (MIT); see `THIRD-PARTY.md`.
const RVA_SET_MISSION_FLAG: u32 = 0x03E9_5DE0;
const SET_MISSION_FLAG_CODE: [u8; 15] = [
    0x38, 0x0D, 0x52, 0xB0, 0xFA, 0x05, 0x74, 0x06, 0x88, 0x0D, 0x4A, 0xB0, 0xFA, 0x05, 0xC3,
];

/// NUL-terminated name of the story save container in use, such as `SARC0003`.
const RVA_ACTIVE_SAVE_NAME: u32 = 0x078B_4880;
const ACTIVE_SAVE_NAME_LEN: usize = 0x16;

/// RVA of the byte a `cmp [rip + disp32], cl` at `code_rva` reads.
fn mission_flag_rva(code_rva: u32, code: &[u8; 15]) -> u32 {
    let disp = i32::from_le_bytes([code[2], code[3], code[4], code[5]]);
    code_rva.wrapping_add(6).wrapping_add_signed(disp)
}

/// Reads a NUL-terminated ASCII save name, or `None` if it is not one.
#[cfg_attr(not(windows), allow(dead_code))]
fn parse_save_name(raw: &[u8]) -> Option<String> {
    let len = raw.iter().position(|&b| b == 0)?;
    let name = &raw[..len];
    (!name.is_empty() && name.iter().all(u8::is_ascii_alphanumeric))
        .then(|| String::from_utf8_lossy(name).into_owned())
}

/// Live story state of a verified GTA VI 1.0.2.1 image.
#[derive(Debug, Clone, Copy)]
pub struct LiveStory {
    #[cfg_attr(not(windows), allow(dead_code))]
    mission_flag: usize,
    #[cfg_attr(not(windows), allow(dead_code))]
    save_name: usize,
}

impl LiveStory {
    pub fn bind(image: &GameImage) -> Option<Self> {
        image.check(RVA_SET_MISSION_FLAG, &SET_MISSION_FLAG_CODE).ok()?;
        let base = image.base().as_ptr() as usize;
        Some(Self {
            mission_flag: base + mission_flag_rva(RVA_SET_MISSION_FLAG, &SET_MISSION_FLAG_CODE) as usize,
            save_name: base + RVA_ACTIVE_SAVE_NAME as usize,
        })
    }

    /// Whether the game has its mission flag set.
    #[cfg(windows)]
    pub fn mission_active(&self) -> bool {
        // SAFETY: `bind` derived this address inside the mapped image from verified code.
        unsafe { std::ptr::read_volatile(self.mission_flag as *const u8) != 0 }
    }

    #[cfg(not(windows))]
    pub fn mission_active(&self) -> bool {
        false
    }

    /// Name of the story save container the game is using, if one is set.
    #[cfg(windows)]
    pub fn active_save_name(&self) -> Option<String> {
        // SAFETY: the buffer lies in the mapped image's data section and has no alignment needs.
        let raw = unsafe {
            std::ptr::read_volatile(self.save_name as *const [u8; ACTIVE_SAVE_NAME_LEN])
        };
        parse_save_name(&raw)
    }

    #[cfg(not(windows))]
    pub fn active_save_name(&self) -> Option<String> {
        let _ = ACTIVE_SAVE_NAME_LEN;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_instructions_of_the_setter_point_at_the_same_flag() {
        // `mov [rip + 0x05FAB04A], cl` ends 14 bytes in, so it must give the same address.
        assert_eq!(mission_flag_rva(RVA_SET_MISSION_FLAG, &SET_MISSION_FLAG_CODE), 0x09E4_0E38);
        assert_eq!(RVA_SET_MISSION_FLAG + 14 + 0x05FA_B04A, 0x09E4_0E38);
    }

    #[test]
    fn only_a_terminated_plain_name_counts_as_a_save() {
        assert_eq!(parse_save_name(b"SARC0003\0\0junk"), Some("SARC0003".to_string()));
        assert_eq!(parse_save_name(b"\0\0\0"), None);
        assert_eq!(parse_save_name(b"SARC0003"), None);
        assert_eq!(parse_save_name(b"\xFF\x01\0"), None);
    }
}
