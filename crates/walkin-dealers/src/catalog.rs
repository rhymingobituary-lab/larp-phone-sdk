//! Dealership locations, showroom stands, and verified GTA VI 1.0.2.1 vehicle offers.

use larp_native::parking::Craft;
use std::collections::HashSet;

/// 3D world position in GTA VI coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn distance_to(self, other: Self) -> f32 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        let dz = self.z - other.z;
        (dx * dx + dy * dy + dz * dz).sqrt()
    }
}

/// Unique identifier for a dealership site or catalog spot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DealerId(pub u32);

/// Interaction mode supported by a dealership spot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DealerKind {
    WalkInStand,
    CatalogDesk,
    Both,
}

/// Vehicle class filter categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VehicleClass {
    Super,
    Sports,
    SportsClassic,
    Muscle,
    Suv,
    OffRoad,
    Sedan,
    Motorcycle,
    Boat,
    Helicopter,
    Plane,
}

impl VehicleClass {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Super => "Super",
            Self::Sports => "Sports",
            Self::SportsClassic => "Sports classic",
            Self::Muscle => "Muscle",
            Self::Suv => "SUV",
            Self::OffRoad => "Off-road",
            Self::Sedan => "Sedan",
            Self::Motorcycle => "Motorcycle",
            Self::Boat => "Boat",
            Self::Helicopter => "Helicopter",
            Self::Plane => "Plane",
        }
    }

    /// What it needs around it when it is delivered, if it is no road vehicle.
    pub const fn craft(self) -> Option<Craft> {
        match self {
            Self::Boat => Some(Craft::Boat),
            Self::Helicopter => Some(Craft::Helicopter),
            Self::Plane => Some(Craft::Plane),
            _ => None,
        }
    }
}

/// One purchasable vehicle with its binary-verified 64-bit `MurmurHash3_x64_128` hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelOffer {
    pub model_name: &'static str,
    pub model_hash: u64,
    pub display_name: &'static str,
    pub brand: &'static str,
    pub class: VehicleClass,
    pub price: u64,
    pub seats: u8,
    pub top_speed_mph: u16,
}

/// One mapped dealership site with showroom scan bounds and local delivery pad.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DealerLocation {
    pub id: DealerId,
    pub code: &'static str,
    pub name_en: &'static str,
    pub name_de: &'static str,
    pub kind: DealerKind,
    pub center: Point,
    pub showroom_radius_m: f32,
    pub delivery_pos: Point,
    pub delivery_heading: f32,
    pub blip_sprite: u32,
}

/// Verified GTA VI 1.0.2.1 street vehicle offers (64-bit `MurmurHash3_x64_128` hashes).
pub const VERIFIED_VEHICLES: &[ModelOffer] = &[
    // Super
    ModelOffer { model_name: "tempesta", model_hash: 0xC5DF_EB18_0225_A12A, display_name: "Pegassi Tempesta", brand: "Pegassi", class: VehicleClass::Super, price: 325_000, seats: 2, top_speed_mph: 196 },
    ModelOffer { model_name: "furia", model_hash: 0x53A3_F4AE_497E_0C3B, display_name: "Piccia Furia", brand: "Piccia", class: VehicleClass::Super, price: 410_000, seats: 2, top_speed_mph: 204 },
    ModelOffer { model_name: "zorrusso", model_hash: 0xE2DB_600C_92AC_9F01, display_name: "Granforma Zorrusso", brand: "Granforma", class: VehicleClass::Super, price: 480_000, seats: 2, top_speed_mph: 209 },
    ModelOffer { model_name: "thrax", model_hash: 0x9861_6824_B640_027A, display_name: "Truffade Thrax", brand: "Truffade", class: VehicleClass::Super, price: 590_000, seats: 2, top_speed_mph: 215 },
    // Sports
    ModelOffer { model_name: "banshee", model_hash: 0x4892_BE1F_9E76_DE37, display_name: "Bravado Banshee", brand: "Bravado", class: VehicleClass::Sports, price: 115_000, seats: 2, top_speed_mph: 178 },
    ModelOffer { model_name: "coquette4", model_hash: 0x96F7_9E5E_3405_B7E9, display_name: "Invetero Coquette D10", brand: "Invetero", class: VehicleClass::Sports, price: 185_000, seats: 2, top_speed_mph: 192 },
    ModelOffer { model_name: "comet7", model_hash: 0xF061_C096_18DF_81F2, display_name: "Pfister Comet S2", brand: "Pfister", class: VehicleClass::Sports, price: 195_000, seats: 2, top_speed_mph: 190 },
    ModelOffer { model_name: "italirsx", model_hash: 0xFC18_EF4C_CE88_602D, display_name: "Grotti Itali RSX", brand: "Grotti", class: VehicleClass::Sports, price: 295_000, seats: 2, top_speed_mph: 201 },
    ModelOffer { model_name: "elegy", model_hash: 0xD3A1_9CEC_E719_C563, display_name: "'90 Annis Elegy", brand: "Annis", class: VehicleClass::Sports, price: 78_000, seats: 2, top_speed_mph: 168 },
    ModelOffer { model_name: "sultan", model_hash: 0x17E4_7FD6_41C9_4862, display_name: "Emperor Sultan", brand: "Emperor", class: VehicleClass::Sports, price: 54_000, seats: 4, top_speed_mph: 156 },
    ModelOffer { model_name: "futo", model_hash: 0x4C40_15FE_B328_AF2C, display_name: "'85 Karin Futo", brand: "Karin", class: VehicleClass::Sports, price: 26_000, seats: 2, top_speed_mph: 144 },
    ModelOffer { model_name: "growler", model_hash: 0x45F4_1128_D3E3_CCE2, display_name: "Pfister Growler", brand: "Pfister", class: VehicleClass::Sports, price: 162_000, seats: 2, top_speed_mph: 184 },
    ModelOffer { model_name: "buffalo6", model_hash: 0x006F_B871_5D52_8CAE, display_name: "'19 Bravado Buffalo", brand: "Bravado", class: VehicleClass::Sports, price: 68_000, seats: 4, top_speed_mph: 165 },
    ModelOffer { model_name: "akane", model_hash: 0x81C1_7FD1_616D_25F4, display_name: "Declasse Akane", brand: "Declasse", class: VehicleClass::Sports, price: 89_000, seats: 2, top_speed_mph: 171 },
    // Sports Classics
    ModelOffer { model_name: "cheetah2", model_hash: 0xA7F6_AF9F_0637_077C, display_name: "'95 Grotti Cheetah", brand: "Grotti", class: VehicleClass::SportsClassic, price: 215_000, seats: 2, top_speed_mph: 186 },
    ModelOffer { model_name: "infernus2", model_hash: 0x5416_13F9_417C_82BA, display_name: "'96 Pegassi Infernus", brand: "Pegassi", class: VehicleClass::SportsClassic, price: 225_000, seats: 2, top_speed_mph: 188 },
    ModelOffer { model_name: "cometretro", model_hash: 0xD13C_8787_9EDB_AE35, display_name: "'88 Pfister Comet", brand: "Pfister", class: VehicleClass::SportsClassic, price: 148_000, seats: 2, top_speed_mph: 175 },
    ModelOffer { model_name: "moocher", model_hash: 0x071F_190F_26C0_24CC, display_name: "'83 Willard Moocher", brand: "Willard", class: VehicleClass::SportsClassic, price: 34_000, seats: 4, top_speed_mph: 128 },
    // Muscle
    ModelOffer { model_name: "gauntlet4", model_hash: 0x1E4C_5B33_9626_C217, display_name: "Bravado Gauntlet Hellfire", brand: "Bravado", class: VehicleClass::Muscle, price: 96_000, seats: 2, top_speed_mph: 176 },
    ModelOffer { model_name: "dominator7", model_hash: 0xC9B1_8CF6_B7CC_F553, display_name: "Vapid Dominator ASP", brand: "Vapid", class: VehicleClass::Muscle, price: 88_000, seats: 2, top_speed_mph: 174 },
    ModelOffer { model_name: "picador", model_hash: 0x0BF6_0E40_7434_5147, display_name: "'72 Declasse Picador", brand: "Declasse", class: VehicleClass::Muscle, price: 31_000, seats: 2, top_speed_mph: 138 },
    ModelOffer { model_name: "yosemite", model_hash: 0x3A3B_70BC_9FAE_DEE9, display_name: "'67 Declasse Yosemite", brand: "Declasse", class: VehicleClass::Muscle, price: 46_000, seats: 2, top_speed_mph: 145 },
    ModelOffer { model_name: "blast", model_hash: 0xFDA9_BEA1_D416_F987, display_name: "Mer-Can Blast", brand: "Mer-Can", class: VehicleClass::Muscle, price: 63_000, seats: 2, top_speed_mph: 162 },
    // SUVs
    ModelOffer { model_name: "baller8", model_hash: 0x4099_2EE4_E6B8_203D, display_name: "Gallivanter Baller ST-D", brand: "Gallivanter", class: VehicleClass::Suv, price: 118_000, seats: 4, top_speed_mph: 152 },
    ModelOffer { model_name: "contender", model_hash: 0xDEAC_7974_8CD8_CB2C, display_name: "Karin Contender", brand: "Karin", class: VehicleClass::Suv, price: 62_000, seats: 4, top_speed_mph: 136 },
    ModelOffer { model_name: "reclaimer", model_hash: 0x2C53_994D_504C_B073, display_name: "Vapid Reclaimer", brand: "Vapid", class: VehicleClass::Suv, price: 58_000, seats: 4, top_speed_mph: 140 },
    ModelOffer { model_name: "reclaimerclassic", model_hash: 0x272C_FEA2_B47C_0A26, display_name: "'70 Vapid Reclaimer", brand: "Vapid", class: VehicleClass::Suv, price: 44_000, seats: 4, top_speed_mph: 126 },
    // Off-Road
    ModelOffer { model_name: "bison", model_hash: 0x81BD_C927_EE9C_8D03, display_name: "Bravado Bison", brand: "Bravado", class: VehicleClass::OffRoad, price: 39_000, seats: 4, top_speed_mph: 128 },
    ModelOffer { model_name: "bobcatxl", model_hash: 0x5003_005B_5D44_2414, display_name: "'84 Declasse Bobcat XL", brand: "Declasse", class: VehicleClass::OffRoad, price: 29_000, seats: 2, top_speed_mph: 122 },
    ModelOffer { model_name: "kamacho", model_hash: 0x42DC_813E_B4C3_3611, display_name: "Canis Kamacho", brand: "Canis", class: VehicleClass::OffRoad, price: 76_000, seats: 4, top_speed_mph: 142 },
    ModelOffer { model_name: "rebel", model_hash: 0xE6D0_23B8_48F1_A02C, display_name: "'84 Karin Rebel", brand: "Karin", class: VehicleClass::OffRoad, price: 24_000, seats: 2, top_speed_mph: 118 },
    ModelOffer { model_name: "riata", model_hash: 0x1798_B68C_10F9_C5D6, display_name: "Vapid Riata", brand: "Vapid", class: VehicleClass::OffRoad, price: 66_000, seats: 2, top_speed_mph: 135 },
    ModelOffer { model_name: "sandking_4dr", model_hash: 0x5414_B212_485D_F7C9, display_name: "Vapid Sandking XL", brand: "Vapid", class: VehicleClass::OffRoad, price: 54_000, seats: 4, top_speed_mph: 130 },
    // Sedans
    ModelOffer { model_name: "stanierg2", model_hash: 0xBF0A_70C5_2349_C98F, display_name: "Vapid Stanier G2", brand: "Vapid", class: VehicleClass::Sedan, price: 28_000, seats: 4, top_speed_mph: 132 },
    // Motorcycles
    ModelOffer { model_name: "sanchez", model_hash: 0x10D3_23D5_55AC_74DB, display_name: "Maibatsu Sanchez", brand: "Maibatsu", class: VehicleClass::Motorcycle, price: 14_500, seats: 2, top_speed_mph: 116 },
    ModelOffer { model_name: "double", model_hash: 0xBBE5_73F0_B7DA_49A8, display_name: "Dinka Double-T", brand: "Dinka", class: VehicleClass::Motorcycle, price: 28_500, seats: 2, top_speed_mph: 162 },
    ModelOffer { model_name: "manchez", model_hash: 0x5021_84DC_CEAD_EC47, display_name: "Maibatsu Manchez", brand: "Maibatsu", class: VehicleClass::Motorcycle, price: 19_500, seats: 2, top_speed_mph: 124 },
];

/// Boats and aircraft, on a tab of their own. Their seats and speeds are not known, so they are 0 and
/// not shown. Not all of them need be in the game: see [`only_in_game`].
pub const BOATS_AND_AIRCRAFT: &[ModelOffer] = &[
    ModelOffer { model_name: "airgator", model_hash: 0x1088_0FEC_5B24_5C35, display_name: "Airgator Airboat 09", brand: "Airgator", class: VehicleClass::Boat, price: 64_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "pontoon", model_hash: 0x7864_97C0_8FD0_81F8, display_name: "Hulls Pontoon", brand: "Hulls", class: VehicleClass::Boat, price: 52_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "seacab", model_hash: 0x0040_8EAD_CA42_BEF4, display_name: "Hulls Seacab", brand: "Hulls", class: VehicleClass::Boat, price: 98_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "fortune", model_hash: 0x14B8_68D4_1CBF_2B96, display_name: "Rugger Fortune", brand: "Rugger", class: VehicleClass::Boat, price: 88_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "cretacean", model_hash: 0xEB82_3EA1_DAEE_0460, display_name: "Rugger Cretacean", brand: "Rugger", class: VehicleClass::Boat, price: 76_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "hemming", model_hash: 0x743D_62FA_BE07_D567, display_name: "Rugger Hemming", brand: "Rugger", class: VehicleClass::Boat, price: 82_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "rhode", model_hash: 0x9B5F_FA9D_722E_F2D7, display_name: "Rugger Rhode", brand: "Rugger", class: VehicleClass::Boat, price: 94_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "dinghy", model_hash: 0xCA0D_7CD2_9165_7C2A, display_name: "Dingus Como", brand: "Dingus", class: VehicleClass::Boat, price: 24_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "nepa", model_hash: 0x32C2_9D59_D28A_CF7A, display_name: "Dingus Nepa", brand: "Dingus", class: VehicleClass::Boat, price: 28_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "azure", model_hash: 0x56A1_339A_B42C_C155, display_name: "Seashark Azure", brand: "Seashark", class: VehicleClass::Boat, price: 17_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "sedna", model_hash: 0x5C11_A6E0_1395_A464, display_name: "Seashark Sedna", brand: "Seashark", class: VehicleClass::Boat, price: 19_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "squalo", model_hash: 0x1894_B0C6_83E7_E218, display_name: "Shitzu Squalo", brand: "Shitzu", class: VehicleClass::Boat, price: 120_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "speeder700gt", model_hash: 0xEED9_24E1_31E0_F119, display_name: "Speeder 700 GT", brand: "Speeder", class: VehicleClass::Boat, price: 165_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "marquis", model_hash: 0xBACE_FD45_7E06_5833, display_name: "Calder Marquis", brand: "Calder", class: VehicleClass::Boat, price: 210_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "dibnah", model_hash: 0x253F_4593_66E7_DC59, display_name: "Calder Dibnah", brand: "Calder", class: VehicleClass::Boat, price: 68_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "yakuruna", model_hash: 0x13BE_53D0_08CE_965F, display_name: "Calder Yakuruna", brand: "Calder", class: VehicleClass::Boat, price: 72_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "flatdeck", model_hash: 0xC5BD_5234_49A9_3C6F, display_name: "Hulls Flatdeck", brand: "Hulls", class: VehicleClass::Boat, price: 46_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "maverick", model_hash: 0x7261_F9EA_A39B_720E, display_name: "Buckingham Maverick", brand: "Buckingham", class: VehicleClass::Helicopter, price: 780_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "buzzard", model_hash: 0x964E_35F7_7D2E_6F77, display_name: "Bottcher Buzzard", brand: "Bottcher", class: VehicleClass::Helicopter, price: 1_250_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "seasparrow", model_hash: 0xA71A_14DE_62AB_C578, display_name: "Nagasaki Sea Sparrow", brand: "Nagasaki", class: VehicleClass::Helicopter, price: 520_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "swift", model_hash: 0x82DB_2B6C_2C21_A79A, display_name: "Buckingham Swift", brand: "Buckingham", class: VehicleClass::Helicopter, price: 1_400_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "supervolito", model_hash: 0x1B71_D290_1009_EB57, display_name: "Buckingham SuperVolito", brand: "Buckingham", class: VehicleClass::Helicopter, price: 1_550_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "volatus", model_hash: 0xD1AC_77F0_E14D_BC67, display_name: "Buckingham Volatus", brand: "Buckingham", class: VehicleClass::Helicopter, price: 1_750_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "cargobob", model_hash: 0x2716_9B29_EB40_B641, display_name: "Hauners Cargobob", brand: "Hauners", class: VehicleClass::Helicopter, price: 2_100_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "dodo", model_hash: 0xAFBE_2516_20DA_F34D, display_name: "Mammoth Dodo", brand: "Mammoth", class: VehicleClass::Plane, price: 460_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "mammatus", model_hash: 0x67A1_CBFE_0ADD_FD54, display_name: "Lapwing Mammatus", brand: "Lapwing", class: VehicleClass::Plane, price: 310_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "shamal", model_hash: 0xA12D_0ADF_B58E_0BC1, display_name: "Buckingham Shamal", brand: "Buckingham", class: VehicleClass::Plane, price: 1_150_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "nimbus", model_hash: 0xE083_1068_7813_3705, display_name: "Lapwing Nimbus", brand: "Lapwing", class: VehicleClass::Plane, price: 1_650_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "duster", model_hash: 0xA445_99A2_25B9_44EE, display_name: "Bottcher Duster", brand: "Bottcher", class: VehicleClass::Plane, price: 240_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "duster2", model_hash: 0x0170_7A89_3E97_0344, display_name: "Lapwing 300-H", brand: "Lapwing", class: VehicleClass::Plane, price: 275_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "mallard", model_hash: 0xF9C6_1F0E_9075_2BED, display_name: "Lapwing Mallard", brand: "Lapwing", class: VehicleClass::Plane, price: 540_000, seats: 0, top_speed_mph: 0 },
    ModelOffer { model_name: "216cstreamer", model_hash: 0xA10B_B1F7_EDA7_D841, display_name: "Streamer 216-C", brand: "Streamer", class: VehicleClass::Plane, price: 880_000, seats: 0, top_speed_mph: 0 },
];

/// What the game says a vehicle is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Road,
    Craft(Craft),
    Train,
}

impl ModelOffer {
    /// Whether it is sold as what the game says it is, `None` being that the game has none. A name in
    /// its code is no proof of either: the Jetmax has no model, and the "Airmule" is a train.
    pub fn is_as_sold(&self, kind: Option<Kind>) -> bool {
        kind == Some(self.class.craft().map_or(Kind::Road, Kind::Craft))
    }
}

/// The offer of this model, if it is sold at all.
pub fn offer_of(model_hash: u64) -> Option<&'static ModelOffer> {
    VERIFIED_VEHICLES.iter().chain(BOATS_AND_AIRCRAFT).find(|offer| offer.model_hash == model_hash)
}

/// The offers that are as sold.
pub fn only_in_game(offers: &[ModelOffer], is_as_sold: impl Fn(&ModelOffer) -> bool) -> Vec<ModelOffer> {
    offers.iter().copied().filter(|offer| is_as_sold(offer)).collect()
}

/// What the vehicle of this model needs around it, if it is a boat or an aircraft.
pub fn craft_of(model_hash: u64) -> Option<Craft> {
    BOATS_AND_AIRCRAFT.iter().find(|offer| offer.model_hash == model_hash)?.class.craft()
}

/// Real GTA VI `1.0.2.1` Leonida automotive dealership & showroom locations.
pub const DEFAULT_DEALERS: &[DealerLocation] = &[
    DealerLocation {
        id: DealerId(1),
        code: "whisler_motorsport",
        name_en: "Whisler Motorsport",
        name_de: "Whisler Motorsport",
        kind: DealerKind::Both,
        center: Point::new(-6407.6, 2615.1, 17.1),
        showroom_radius_m: 28.0,
        delivery_pos: Point::new(-6398.0, 2622.0, 17.1),
        delivery_heading: 180.0,
        blip_sprite: 225,
    },
    DealerLocation {
        id: DealerId(2),
        code: "leonida_auto_world",
        name_en: "Leonida Auto World",
        name_de: "Leonida Auto World",
        kind: DealerKind::Both,
        center: Point::new(-2642.0, 826.1, 3.5),
        showroom_radius_m: 28.0,
        delivery_pos: Point::new(-2635.0, 820.0, 3.5),
        delivery_heading: 90.0,
        blip_sprite: 225,
    },
    DealerLocation {
        id: DealerId(3),
        code: "vice_auto_customs",
        name_en: "Vice Auto Customs",
        name_de: "Vice Auto Customs",
        kind: DealerKind::Both,
        center: Point::new(-1611.9, 390.0, 6.8),
        showroom_radius_m: 28.0,
        delivery_pos: Point::new(-1605.0, 384.0, 6.8),
        delivery_heading: 270.0,
        blip_sprite: 225,
    },
    DealerLocation {
        id: DealerId(4),
        code: "rideout_customs",
        name_en: "Rideout Customs",
        name_de: "Rideout Customs",
        kind: DealerKind::Both,
        center: Point::new(-872.3, 975.0, 4.8),
        showroom_radius_m: 26.0,
        delivery_pos: Point::new(-866.0, 969.0, 4.8),
        delivery_heading: 0.0,
        blip_sprite: 225,
    },
    DealerLocation {
        id: DealerId(5),
        code: "euroform_automotive",
        name_en: "Euroform Automotive",
        name_de: "Euroform Automotive",
        kind: DealerKind::Both,
        center: Point::new(-1151.4, -126.5, 3.5),
        showroom_radius_m: 26.0,
        delivery_pos: Point::new(-1145.0, -132.0, 3.5),
        delivery_heading: 45.0,
        blip_sprite: 225,
    },
    DealerLocation {
        id: DealerId(6),
        code: "coastal_auto_care",
        name_en: "Coastal Auto Care",
        name_de: "Coastal Auto Care",
        kind: DealerKind::Both,
        center: Point::new(-3092.3, -6616.1, 2.4),
        showroom_radius_m: 26.0,
        delivery_pos: Point::new(-3086.0, -6610.0, 2.4),
        delivery_heading: 135.0,
        blip_sprite: 225,
    },
];

/// Dealership & vehicle offer catalog with spatial lookup and brand/class filtering.
#[derive(Debug, Clone)]
pub struct DealerCatalog {
    dealers: Vec<DealerLocation>,
    offers: Vec<ModelOffer>,
}

impl DealerCatalog {
    pub fn default_leonida() -> Self {
        Self {
            dealers: DEFAULT_DEALERS.to_vec(),
            offers: VERIFIED_VEHICLES.to_vec(),
        }
    }

    pub fn from_parts(dealers: Vec<DealerLocation>, offers: Vec<ModelOffer>) -> Result<Self, &'static str> {
        let catalog = Self { dealers, offers };
        catalog.validate()?;
        Ok(catalog)
    }

    /// Validates unique dealer IDs/codes, unique model hashes, positive prices, and valid radii.
    pub fn validate(&self) -> Result<(), &'static str> {
        let mut ids = HashSet::new();
        let mut codes = HashSet::new();
        for d in &self.dealers {
            if !ids.insert(d.id) {
                return Err("duplicate dealer id");
            }
            if !codes.insert(d.code) {
                return Err("duplicate dealer code");
            }
            if d.showroom_radius_m <= 0.0 {
                return Err("non-positive showroom radius");
            }
        }
        let mut hashes = HashSet::new();
        for o in &self.offers {
            if o.model_hash == 0 || o.price == 0 {
                return Err("invalid offer hash or price");
            }
            if !hashes.insert(o.model_hash) {
                return Err("duplicate vehicle model hash");
            }
        }
        Ok(())
    }

    /// Takes what is not as sold off sale. If that is everything, the answer is not believed and all
    /// stays: false is returned.
    pub fn keep_only_in_game(&mut self, is_as_sold: impl Fn(&ModelOffer) -> bool) -> bool {
        let kept = only_in_game(&self.offers, is_as_sold);
        if kept.is_empty() {
            return false;
        }
        self.offers = kept;
        true
    }

    pub fn dealers(&self) -> &[DealerLocation] {
        &self.dealers
    }

    pub fn dealer(&self, id: DealerId) -> Option<&DealerLocation> {
        self.dealers.iter().find(|d| d.id == id)
    }

    /// Returns the nearest dealership to `point` regardless of distance.
    pub fn nearest(&self, point: Point) -> Option<&DealerLocation> {
        self.dealers.iter().min_by(|a, b| {
            point
                .distance_to(a.center)
                .total_cmp(&point.distance_to(b.center))
                .then_with(|| a.id.cmp(&b.id))
        })
    }

    /// Returns all dealership IDs within `radius_m` of `point`, sorted closest first.
    pub fn nearby(&self, point: Point, radius_m: f32) -> Vec<DealerId> {
        let mut found: Vec<(f32, DealerId)> = self
            .dealers
            .iter()
            .filter_map(|d| {
                let dist = point.distance_to(d.center);
                (dist <= radius_m).then_some((dist, d.id))
            })
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        found.into_iter().map(|(_, id)| id).collect()
    }

    /// Filters catalog offers by optional brand (case-insensitive) and optional class.
    pub fn filter(&self, brand: Option<&str>, class: Option<VehicleClass>) -> Vec<ModelOffer> {
        self.offers
            .iter()
            .copied()
            .filter(|o| {
                brand.is_none_or(|b| o.brand.eq_ignore_ascii_case(b))
                    && class.is_none_or(|c| o.class == c)
            })
            .collect()
    }

    /// Looks up a purchasable offer by its verified 64-bit model hash.
    pub fn offer_by_hash(&self, hash: u64) -> Option<ModelOffer> {
        self.offers.iter().copied().find(|o| o.model_hash == hash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_game_has_is_for_sale() {
        let mut catalog = DealerCatalog::default_leonida();
        let (gone, stays) = (VERIFIED_VEHICLES[0], VERIFIED_VEHICLES[1]);
        assert!(catalog.keep_only_in_game(|offer| *offer != gone));
        assert_eq!(catalog.offer_by_hash(gone.model_hash), None);
        assert_eq!(catalog.offer_by_hash(stays.model_hash), Some(stays));
    }

    #[test]
    fn an_answer_that_leaves_no_car_is_not_believed() {
        let mut catalog = DealerCatalog::default_leonida();
        assert!(!catalog.keep_only_in_game(|_| false));
        assert_eq!(catalog.filter(None, None).len(), VERIFIED_VEHICLES.len());
    }

    #[test]
    fn a_vehicle_is_sold_only_as_what_the_game_says_it_is() {
        let plane = BOATS_AND_AIRCRAFT.iter().find(|offer| offer.class == VehicleClass::Plane).unwrap();
        assert!(plane.is_as_sold(Some(Kind::Craft(Craft::Plane))));
        for other in [None, Some(Kind::Train), Some(Kind::Road), Some(Kind::Craft(Craft::Boat))] {
            assert!(!plane.is_as_sold(other), "{other:?}");
        }
        assert!(VERIFIED_VEHICLES[0].is_as_sold(Some(Kind::Road)) && !VERIFIED_VEHICLES[0].is_as_sold(Some(Kind::Train)));
    }

    #[test]
    fn nothing_is_listed_twice() {
        let all: Vec<_> = VERIFIED_VEHICLES.iter().chain(BOATS_AND_AIRCRAFT).copied().collect();
        assert_eq!(DealerCatalog::from_parts(Vec::new(), all).map(|_| ()), Ok(()));
        assert!(BOATS_AND_AIRCRAFT.iter().all(|offer| offer.class.craft().is_some()));
    }
}
