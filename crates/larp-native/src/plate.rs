//! Number plates. The game has no script call for the text of one any more, so this goes through
//! the functions behind it, as VISE (MIT) does for its garage (`seh_set_vehicle_plate_text`).

use crate::image::GameImage;
use crate::native::EntityHandle;
use crate::prop::read_memory;
use crate::tick::GameContext;

/// The game's plates hold this many characters.
pub const PLATE_LEN: usize = 8;

/// `(EntityHandle*) -> vehicle`, null for anything else.
const FIND_VEHICLE: (u32, &[u8]) = (0x00D3_5050, &[0x56, 0x48, 0x83, 0xEC, 0x20, 0xE8, 0x76, 0x22, 0x70, 0xFF, 0x48, 0x85, 0xC0, 0x74, 0x1E, 0x48]);
/// `(entity id) -> visuals`, or null; the model instance is at +0x08.
const VISUALS: (u32, &[u8]) = (0x04EC_8C40, &[0x89, 0xC8, 0x25, 0x00, 0x00, 0x3E, 0x00, 0x3D, 0x00, 0x00, 0x04, 0x00, 0x75, 0x3A, 0x81, 0xE1, 0xFF, 0xFF, 0x01, 0x00, 0x0F, 0xAF, 0x0D, 0x89, 0x53, 0xCF, 0x05, 0x48, 0x8B, 0x05, 0x8E, 0x53, 0xCF, 0x05, 0x83, 0xC1, 0x16, 0x0F, 0xB7, 0x04, 0x48, 0x48, 0x3D, 0xFF, 0xFF, 0x00, 0x00, 0x74]);
/// `(entity id) -> fitted parts`, or null; the plate is kept at +0x508.
const MOD_PARTS: (u32, &[u8]) = (0x04E6_8150, &[0x89, 0xC8, 0x25, 0x00, 0x00, 0x3E, 0x00, 0x3D, 0x00, 0x00, 0x04, 0x00, 0x75, 0x3A, 0x81, 0xE1, 0xFF, 0xFF, 0x01, 0x00, 0x0F, 0xAF, 0x0D, 0x79, 0x5E, 0xD5, 0x05, 0x48, 0x8B, 0x05, 0x7E, 0x5E, 0xD5, 0x05, 0x83, 0xC1, 0x1E, 0x0F, 0xB7, 0x04, 0x48, 0x48, 0x3D, 0xFF, 0xFF, 0x00, 0x00, 0x74]);
/// `(model instance) -> plate`, or null.
const GET_PLATE: (u32, &[u8]) = (0x0037_D880, &[0x48, 0x83, 0xE1, 0xF0, 0x48, 0x8B, 0x41, 0x28, 0x48, 0x85, 0xC0, 0x74, 0x12, 0x8B, 0x88, 0x54]);
/// `(plate, text, start, length) -> count`.
const SET_TEXT: (u32, &[u8]) = (0x038A_34C0, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xB9, 0x88, 0x00, 0x00]);
/// `(model instance, plate)`: puts the plate on the model.
const SHOW_PLATE: (u32, &[u8]) = (0x03D3_B2B0, &[0x48, 0x83, 0xE1, 0xF0, 0x48, 0x8B, 0x41, 0x28, 0x48, 0x85, 0xC0, 0x74, 0x15, 0x49, 0x89, 0xD0]);

#[derive(Clone, Copy)]
pub struct LivePlates {
    find_vehicle: usize,
    visuals: usize,
    mod_parts: usize,
    get_plate: usize,
    set_text: usize,
    show_plate: usize,
}

/// `text` as a plate shows it, or `None` if it does not fit: exactly eight capitals or digits.
fn plate_text(text: &str) -> Option<[u8; PLATE_LEN]> {
    let bytes: [u8; PLATE_LEN] = text.as_bytes().try_into().ok()?;
    bytes.iter().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()).then_some(bytes)
}

fn read_ptr(at: usize) -> Option<usize> {
    let mut raw = [0; 8];
    read_memory(at, &mut raw).then(|| u64::from_le_bytes(raw) as usize).filter(|&at| at >= 0x1_0000)
}

impl LivePlates {
    pub fn bind(image: &GameImage) -> Option<Self> {
        let at = |(rva, code): (u32, &[u8])| Some(image.check(rva, code).ok()?.as_ptr() as usize);
        Some(Self {
            find_vehicle: at(FIND_VEHICLE)?,
            visuals: at(VISUALS)?,
            mod_parts: at(MOD_PARTS)?,
            get_plate: at(GET_PLATE)?,
            set_text: at(SET_TEXT)?,
            show_plate: at(SHOW_PLATE)?,
        })
    }

    /// Puts `text` on the plates of `vehicle`. `_ctx` shows that this is the game's script thread.
    pub fn set(&self, _ctx: GameContext, vehicle: EntityHandle, text: &str) -> bool {
        self.try_set(vehicle, text).is_some()
    }

    fn try_set(&self, vehicle: EntityHandle, text: &str) -> Option<()> {
        #[repr(align(16))]
        struct Handle(#[allow(dead_code)] [u64; 2]);
        let text = plate_text(text)?;
        let mut c_text = [0u8; PLATE_LEN + 1];
        c_text[..PLATE_LEN].copy_from_slice(&text);
        let handle = Handle(vehicle.0);
        // SAFETY: every function matched its code, and each pointer is checked before it is passed
        // on or written through.
        unsafe {
            let find_vehicle: unsafe extern "C" fn(*const Handle) -> usize = std::mem::transmute(self.find_vehicle);
            let visuals: unsafe extern "C" fn(u32) -> usize = std::mem::transmute(self.visuals);
            let mod_parts: unsafe extern "C" fn(u32) -> usize = std::mem::transmute(self.mod_parts);
            let get_plate: unsafe extern "C" fn(usize) -> usize = std::mem::transmute(self.get_plate);
            let set_text: unsafe extern "C" fn(usize, *const u8, i32, i32) -> i32 = std::mem::transmute(self.set_text);
            let show_plate: unsafe extern "C" fn(usize, usize) = std::mem::transmute(self.show_plate);

            let entity = Some(find_vehicle(&handle)).filter(|&at| at != 0)?;
            let mut id = [0; 4];
            let id = read_memory(entity + 0x9C, &mut id).then(|| u32::from_le_bytes(id)).filter(|&id| id != 0)?;
            let visuals = Some(visuals(id)).filter(|&at| at != 0)?;
            let instance = read_ptr(visuals + 0x08)?;
            let plate = Some(get_plate(instance)).filter(|&at| at != 0)?;
            // The glyphs at +0x80 are written, and the font at +0x88 with its own data is needed.
            read_ptr(read_ptr(plate + 0x88)? + 0x10)?;
            if set_text(plate, c_text.as_ptr(), 0, PLATE_LEN as i32) == 0 {
                return None;
            }
            show_plate(instance, plate);
            // Kept with the fitted parts too, or the next change of parts would bring the old one back.
            let parts = mod_parts(id);
            let mut kept = [0; PLATE_LEN + 1];
            if parts != 0 && read_memory(parts + 0x508, &mut kept) {
                std::ptr::copy_nonoverlapping(text.as_ptr(), (parts + 0x508) as *mut u8, PLATE_LEN);
                *((parts + 0x510) as *mut u8) = kept[PLATE_LEN] | 1;
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_fits_a_plate_goes_on_one() {
        assert_eq!(plate_text("LUSER123"), Some(*b"LUSER123"));
        for text in ["LUSER12", "LUSER1234", "luser123", "LUSER 12", "L\u{dc}SER12"] {
            assert_eq!(plate_text(text), None, "{text}");
        }
    }
}
