//! Three map showrooms with deterministic daily 8-car stock rotation plus boats & aircraft.

use crate::jobs::Point;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ShowroomId {
    ViceCityCasinoLot = 0,
    LeonidaAutoWorld = 1,
    WhislerMotorsport = 2,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShowroomInfo {
    pub id: ShowroomId,
    pub name: &'static str,
    pub position: Point,
}

pub const SHOWROOMS: [ShowroomInfo; 3] = [
    ShowroomInfo { id: ShowroomId::ViceCityCasinoLot, name: "Vice City Casino Lot", position: Point::new(1120.0, 180.0, 12.8) },
    ShowroomInfo { id: ShowroomId::LeonidaAutoWorld, name: "Leonida Auto World", position: Point::new(-260.0, -340.0, 10.4) },
    ShowroomInfo { id: ShowroomId::WhislerMotorsport, name: "Whisler Motorsport", position: Point::new(-1740.0, 910.0, 18.5) },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VehicleDomain {
    Car,
    Boat,
    Helicopter,
    Plane,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VehicleOffer {
    pub model_name: &'static str,
    pub model_hash: u64,
    pub display_name: &'static str,
    pub domain: VehicleDomain,
    pub price: u64,
}

/// Real calendar date used for stable daily showroom rotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RealDate {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

impl RealDate {
    /// Today's date in UTC.
    pub fn today() -> Self {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        Self::from_unix_secs(now.map_or(0, |d| d.as_secs()))
    }

    pub fn from_unix_secs(secs: u64) -> Self {
        // Howard Hinnant's `civil_from_days`, for dates from 1970 on.
        let z = secs / 86_400 + 719_468;
        let era = z / 146_097;
        let doe = z % 146_097;
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + u64::from(month <= 2);
        Self { year: year as u16, month: month as u8, day: day as u8 }
    }
}

/// Verified GTA VI 1.0.2.1 cars used for showroom daily rotation (24 distinct models).
pub const CAR_POOL: &[VehicleOffer] = &[
    VehicleOffer { model_name: "tempesta", model_hash: 0xC5DF_EB18_0225_A12A, display_name: "Pegassi Tempesta", domain: VehicleDomain::Car, price: 325_000 },
    VehicleOffer { model_name: "furia", model_hash: 0x53A3_F4AE_497E_0C3B, display_name: "Piccia Furia", domain: VehicleDomain::Car, price: 410_000 },
    VehicleOffer { model_name: "zorrusso", model_hash: 0xE2DB_600C_92AC_9F01, display_name: "Granforma Zorrusso", domain: VehicleDomain::Car, price: 480_000 },
    VehicleOffer { model_name: "thrax", model_hash: 0x9861_6824_B640_027A, display_name: "Truffade Thrax", domain: VehicleDomain::Car, price: 590_000 },
    VehicleOffer { model_name: "banshee", model_hash: 0x4892_BE1F_9E76_DE37, display_name: "Bravado Banshee", domain: VehicleDomain::Car, price: 115_000 },
    VehicleOffer { model_name: "coquette4", model_hash: 0x96F7_9E5E_3405_B7E9, display_name: "Invetero Coquette D10", domain: VehicleDomain::Car, price: 185_000 },
    VehicleOffer { model_name: "comet7", model_hash: 0xF061_C096_18DF_81F2, display_name: "Pfister Comet S2", domain: VehicleDomain::Car, price: 195_000 },
    VehicleOffer { model_name: "italirsx", model_hash: 0xFC18_EF4C_CE88_602D, display_name: "Grotti Itali RSX", domain: VehicleDomain::Car, price: 295_000 },
    VehicleOffer { model_name: "elegy", model_hash: 0xD3A1_9CEC_E719_C563, display_name: "'90 Annis Elegy", domain: VehicleDomain::Car, price: 78_000 },
    VehicleOffer { model_name: "sultan", model_hash: 0x17E4_7FD6_41C9_4862, display_name: "Emperor Sultan", domain: VehicleDomain::Car, price: 54_000 },
    VehicleOffer { model_name: "growler", model_hash: 0x45F4_1128_D3E3_CCE2, display_name: "Pfister Growler", domain: VehicleDomain::Car, price: 162_000 },
    VehicleOffer { model_name: "buffalo6", model_hash: 0x006F_B871_5D52_8CAE, display_name: "'19 Bravado Buffalo", domain: VehicleDomain::Car, price: 68_000 },
    VehicleOffer { model_name: "cheetah2", model_hash: 0xA7F6_AF9F_0637_077C, display_name: "'95 Grotti Cheetah", domain: VehicleDomain::Car, price: 215_000 },
    VehicleOffer { model_name: "infernus2", model_hash: 0x5416_13F9_417C_82BA, display_name: "'96 Pegassi Infernus", domain: VehicleDomain::Car, price: 225_000 },
    VehicleOffer { model_name: "cometretro", model_hash: 0xD13C_8787_9EDB_AE35, display_name: "'88 Pfister Comet", domain: VehicleDomain::Car, price: 148_000 },
    VehicleOffer { model_name: "gauntlet4", model_hash: 0x1E4C_5B33_9626_C217, display_name: "Bravado Gauntlet Hellfire", domain: VehicleDomain::Car, price: 96_000 },
    VehicleOffer { model_name: "dominator7", model_hash: 0xC9B1_8CF6_B7CC_F553, display_name: "Vapid Dominator ASP", domain: VehicleDomain::Car, price: 88_000 },
    VehicleOffer { model_name: "baller8", model_hash: 0x4099_2EE4_E6B8_203D, display_name: "Gallivanter Baller ST-D", domain: VehicleDomain::Car, price: 118_000 },
    VehicleOffer { model_name: "contender", model_hash: 0xDEAC_7974_8CD8_CB2C, display_name: "Karin Contender", domain: VehicleDomain::Car, price: 62_000 },
    VehicleOffer { model_name: "kamacho", model_hash: 0x42DC_813E_B4C3_3611, display_name: "Canis Kamacho", domain: VehicleDomain::Car, price: 76_000 },
    VehicleOffer { model_name: "riata", model_hash: 0x1798_B68C_10F9_C5D6, display_name: "Vapid Riata", domain: VehicleDomain::Car, price: 66_000 },
    VehicleOffer { model_name: "cognoscenti", model_hash: 0x76E8_A9BA_E0C0_7D92, display_name: "Enus Cognoscenti", domain: VehicleDomain::Car, price: 135_000 },
    VehicleOffer { model_name: "sandking_4dr", model_hash: 0x5414_B212_485D_F7C9, display_name: "Vapid Sandking XL", domain: VehicleDomain::Car, price: 54_000 },
    VehicleOffer { model_name: "akane", model_hash: 0x81C1_7FD1_616D_25F4, display_name: "Declasse Akane", domain: VehicleDomain::Car, price: 89_000 },
];

/// Verified GTA VI 1.0.2.1 boats, helicopters, and planes sold directly from the menu.
pub const WATER_AND_AIR_CATALOG: &[VehicleOffer] = &[
    VehicleOffer { model_name: "airgator", model_hash: 0x1088_0FEC_5B24_5C35, display_name: "Airgator Airboat 09", domain: VehicleDomain::Boat, price: 64_000 },
    VehicleOffer { model_name: "jetmax", model_hash: 0x71C4_65A1_4056_5342, display_name: "Shitzu Jetmax", domain: VehicleDomain::Boat, price: 145_000 },
    VehicleOffer { model_name: "pontoon", model_hash: 0x7864_97C0_8FD0_81F8, display_name: "Hulls Pontoon", domain: VehicleDomain::Boat, price: 52_000 },
    VehicleOffer { model_name: "seacab", model_hash: 0x0040_8EAD_CA42_BEF4, display_name: "Hulls Seacab", domain: VehicleDomain::Boat, price: 98_000 },
    VehicleOffer { model_name: "maverick", model_hash: 0x7261_F9EA_A39B_720E, display_name: "Buckingham Maverick", domain: VehicleDomain::Helicopter, price: 780_000 },
    VehicleOffer { model_name: "buzzard", model_hash: 0x964E_35F7_7D2E_6F77, display_name: "Bottcher Buzzard", domain: VehicleDomain::Helicopter, price: 1_250_000 },
    VehicleOffer { model_name: "dodo", model_hash: 0xAFBE_2516_20DA_F34D, display_name: "Mammoth Dodo", domain: VehicleDomain::Plane, price: 460_000 },
    VehicleOffer { model_name: "mammatus", model_hash: 0x67A1_CBFE_0ADD_FD54, display_name: "Lapwing Mammatus", domain: VehicleDomain::Plane, price: 310_000 },
    VehicleOffer { model_name: "shamal", model_hash: 0xA12D_0ADF_B58E_0BC1, display_name: "Buckingham Shamal", domain: VehicleDomain::Plane, price: 1_150_000 },
    VehicleOffer { model_name: "nimbus", model_hash: 0xE083_1068_7813_3705, display_name: "Lapwing Nimbus", domain: VehicleDomain::Plane, price: 1_650_000 },
];

pub struct Showroom;

impl Showroom {
    /// Returns the deterministic 8-car stock for `dealer` on `date`.
    /// Stable across relaunches on the same real calendar date and rotates daily.
    pub fn stock(dealer: ShowroomId, date: RealDate) -> [VehicleOffer; 8] {
        let mut seed: u64 = (u64::from(date.year) << 16)
            | (u64::from(date.month) << 8)
            | u64::from(date.day);
        seed ^= (u64::from(dealer as u8) + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);

        let mut indices: Vec<usize> = (0..CAR_POOL.len()).collect();
        // Deterministic Fisher-Yates shuffle using SplitMix64.
        let mut state = seed;
        for i in (1..indices.len()).rev() {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            let j = (z as usize) % (i + 1);
            indices.swap(i, j);
        }

        std::array::from_fn(|slot| CAR_POOL[indices[slot]])
    }
}
