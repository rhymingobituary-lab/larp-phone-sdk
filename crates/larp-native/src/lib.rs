//! Build-time static native adapter for standalone LarpCity 1.2.6 / GTA VI 1.0.2.1 mods.
//!
//! This crate is statically linked into each independent feature DLL. There is no shared
//! runtime DLL, no VISE runtime requirement, and no VIper runtime requirement.
//!
//! All build constants in [`profile`] are pinned to the locally verified GTA VI 1.0.2.1
//! executable (`game_scarlett_master.exe`). Any mismatch in PE headers, import binding,
//! hook prologue bytes, or script context causes the mod to fail closed and remain inactive.

pub mod bank;
pub mod bootstrap;
pub mod doors;
pub mod gps;
pub mod hideouts;
pub mod hook;
pub mod hud;
mod illegal_operations;
pub mod image;
pub mod input;
pub mod log;
pub mod luser_ui;
pub mod money;
pub mod native;
pub mod native_phone;
pub mod notify;
pub mod parking;
pub mod parts;
pub mod ped;
pub mod peds;
pub mod phone_ui;
pub mod plate;
pub mod police;
pub mod prop;
pub mod prop_set;
pub mod spaces;
pub mod save;
pub mod script_type;
pub mod spawn;
pub mod staging;
pub mod story;
pub mod tick;
pub mod trailer;
pub mod ui;
pub mod vehicles;
pub mod waypoint;
pub mod xgamesave_hook;

/// Pinned GTA VI 1.0.2.1 (`game_scarlett_master.exe`) build profile and verified signatures.
pub mod profile {
    /// Human-readable target game build identifier.
    pub const BUILD_ID: &str = "1.0.2.1";

    /// Expected SHA-256 of the unpatched `game_scarlett_master.exe` image on disk.
    pub const EXPECTED_SHA256: &str =
        "e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993";

    /// Expected BLAKE3 hash computed by `larp-loader::prepare` for `game_scarlett_master.exe`
    /// (verified from isolated LarpCity 1.2.6 dry-run cache).
    pub const EXPECTED_BLAKE3: &str =
        "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

    /// Expected mapped module filename created by `larp-loader::prepare`:
    /// `larp-image-<first-16-hex-of-blake3>.dll`.
    pub const EXPECTED_LARP_IMAGE_NAME: &str = "larp-image-b99f876b74d4a77f.dll";

    /// Prefix used when scanning loaded modules for a LarpCity-prepared title image.
    pub const LARP_IMAGE_PREFIX: &str = "larp-image-";

    /// COFF FileHeader `TimeDateStamp` for GTA VI 1.0.2.1.
    pub const EXPECTED_PE_TIMESTAMP: u32 = 0x6AF7_83D4;

    /// OptionalHeader `SizeOfImage` for GTA VI 1.0.2.1 (184,995,840 bytes).
    pub const EXPECTED_PE_SIZE_OF_IMAGE: u32 = 0x0B06_D000;

    /// Verified RVA of `scrThread_interp` (script-interpreter tick entry).
    pub const RVA_SCRIPT_TICK: u32 = 0x03DE_2550;

    /// Verified 19-byte stock prologue at [`RVA_SCRIPT_TICK`] (ends cleanly on an
    /// instruction boundary before `vmovdqa [rsp+0x4c0], xmm6`, with no PC-relative operands).
    pub const EXPECTED_SCRIPT_TICK_PROLOGUE: [u8; 19] = [
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC,
        0xD8, 0x04, 0x00, 0x00,
    ];
}

#[cfg(test)]
mod tests {
    use super::profile;

    #[test]
    fn pinned_profile_matches_audited_constants() {
        assert_eq!(profile::BUILD_ID, "1.0.2.1");
        assert_eq!(profile::EXPECTED_SHA256.len(), 64);
        assert_eq!(profile::EXPECTED_BLAKE3.len(), 64);
        assert!(profile::EXPECTED_LARP_IMAGE_NAME.starts_with(profile::LARP_IMAGE_PREFIX));
        assert!(profile::EXPECTED_LARP_IMAGE_NAME.contains(&profile::EXPECTED_BLAKE3[..16]));
        assert_eq!(profile::EXPECTED_PE_TIMESTAMP, 0x6AF7_83D4);
        assert_eq!(profile::EXPECTED_PE_SIZE_OF_IMAGE, 184_995_840);
        assert_eq!(profile::EXPECTED_SCRIPT_TICK_PROLOGUE.len(), 19);
    }
}
