//! Leonida property listings imported from Rent Mod, with separate lookup for old purchases.

use std::collections::{HashMap, HashSet};

use crate::address::Address;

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

/// Unique stable property identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PropertyId(pub u32);

/// Property category (banks are explicitly excluded from purchase eligibility).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PropertyKind {
    Restaurant,
    Bar,
    GasStation,
    PawnShop,
    Club,
    RetailShop,
    AutoWorkshop,
    Motel,
    House,
    Bank,
}

impl PropertyKind {
    fn from_rent_mod(kind: &str) -> Self {
        match kind {
            "Restaurant" | "Takeout" => Self::Restaurant,
            "Bar" => Self::Bar,
            "Gas Station" => Self::GasStation,
            "Pawn Shop" => Self::PawnShop,
            "Club" => Self::Club,
            "Pay 'n' Spray" => Self::AutoWorkshop,
            "Motel" => Self::Motel,
            "House" | "Apartments" => Self::House,
            "Bank" => Self::Bank,
            kind if kind.ends_with("Mod Shop") => Self::AutoWorkshop,
            _ => Self::RetailShop,
        }
    }

    /// Returns `true` iff this property kind may be purchased in the Rent mod.
    pub const fn is_purchasable(self) -> bool {
        !matches!(self, Self::Bank)
    }

    /// Returns `true` iff this property is eligible for gang takeovers (businesses only, never houses).
    pub const fn is_takeover_eligible(self) -> bool {
        self.is_purchasable() && !matches!(self, Self::House)
    }

    pub const fn base_price(self) -> u64 {
        match self {
            Self::Restaurant => 55_000,
            Self::Bar => 70_000,
            Self::GasStation => 65_000,
            Self::PawnShop => 48_000,
            Self::Club => 140_000,
            Self::RetailShop => 42_000,
            Self::AutoWorkshop => 80_000,
            Self::Motel => 110_000,
            Self::House => 95_000,
            Self::Bank => 0,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Restaurant => "Diner & Grill",
            Self::Bar => "Lounge & Bar",
            Self::GasStation => "Fuel & Mart",
            Self::PawnShop => "Pawn & Loans",
            Self::Club => "Nightclub",
            Self::RetailShop => "Corner Shop",
            Self::AutoWorkshop => "Motor Works",
            Self::Motel => "Inn & Motel",
            Self::House => "Residence",
            Self::Bank => "Bank",
        }
    }
}

/// Neighborhood pricing tiers across Leonida.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PriceTier {
    /// Downtown, Ocean Beach, Washington Beach (highest price band).
    Prime,
    /// Vice Beach, Little Cuba, Starfish, Wynwood.
    City,
    /// Key Lento, Port Gellhorn, Ambrosia.
    Town,
    /// Grassrivers, Kelly County, Leonida Keys (cheapest).
    Countryside,
}

impl PriceTier {
    /// Price multiplier in hundredths (e.g. 220 = 2.20x).
    pub const fn multiplier_pct(self) -> u64 {
        match self {
            Self::Prime => 220,
            Self::City => 145,
            Self::Town => 95,
            Self::Countryside => 60,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PropertyEntry {
    pub id: PropertyId,
    pub name: String,
    pub neighborhood: &'static str,
    pub tier: PriceTier,
    pub kind: PropertyKind,
    pub position: Point,
    pub price: u64,
    pub daily_rent: u64,
    pub address: String,
}

impl PropertyEntry {
    pub fn location_label(&self) -> &str {
        if self.address.is_empty() {
            self.neighborhood
        } else {
            &self.address
        }
    }
}

// Match upstream's v1.0 ID convention, which reserves IDs 1..=520 for our original grid.
// Rent Mod appends rows to keep its IDs stable. Keep the input in upstream order.
const RENT_MOD_ID_BASE: u32 = 10_000;
const DAILY_RENT_DIVISOR: u64 = 10;
type Listing = (&'static str, &'static str, &'static str, f32, f32, f32, u64, u64);
const RENT_MOD_LISTINGS: &[Listing] = include!(concat!(env!("OUT_DIR"), "/rent_catalog.rs"));

struct DistrictSpec {
    name: &'static str,
    tier: PriceTier,
    origin_x: f32,
    origin_y: f32,
    origin_z: f32,
    count: u32,
    prefix: &'static str,
}

const DISTRICTS: &[DistrictSpec] = &[
    DistrictSpec { name: "Ocean Beach", tier: PriceTier::Prime, origin_x: 1450.0, origin_y: -950.0, origin_z: 11.0, count: 48, prefix: "Ocean" },
    DistrictSpec { name: "Downtown Vice", tier: PriceTier::Prime, origin_x: 340.0, origin_y: 220.0, origin_z: 14.0, count: 52, prefix: "Downtown" },
    DistrictSpec { name: "Washington Beach", tier: PriceTier::Prime, origin_x: 1320.0, origin_y: -480.0, origin_z: 11.5, count: 42, prefix: "Washington" },
    DistrictSpec { name: "Vice Beach", tier: PriceTier::City, origin_x: 1580.0, origin_y: 360.0, origin_z: 12.2, count: 44, prefix: "Seabreeze" },
    DistrictSpec { name: "Little Cuba", tier: PriceTier::City, origin_x: -360.0, origin_y: -580.0, origin_z: 9.5, count: 46, prefix: "Havana" },
    DistrictSpec { name: "Wynwood", tier: PriceTier::City, origin_x: 490.0, origin_y: 940.0, origin_z: 13.0, count: 44, prefix: "Wynwood" },
    DistrictSpec { name: "Starfish Island", tier: PriceTier::City, origin_x: 940.0, origin_y: -140.0, origin_z: 10.5, count: 24, prefix: "Starfish" },
    DistrictSpec { name: "Port Gellhorn", tier: PriceTier::Town, origin_x: -1840.0, origin_y: 800.0, origin_z: 18.0, count: 50, prefix: "Gellhorn" },
    DistrictSpec { name: "Key Lento", tier: PriceTier::Town, origin_x: -1240.0, origin_y: -1620.0, origin_z: 8.5, count: 40, prefix: "Lento" },
    DistrictSpec { name: "Ambrosia", tier: PriceTier::Town, origin_x: -620.0, origin_y: 1940.0, origin_z: 24.0, count: 42, prefix: "Ambrosia" },
    DistrictSpec { name: "Grassrivers", tier: PriceTier::Countryside, origin_x: -1660.0, origin_y: -440.0, origin_z: 6.5, count: 34, prefix: "Glades" },
    DistrictSpec { name: "Kelly County", tier: PriceTier::Countryside, origin_x: -920.0, origin_y: 2640.0, origin_z: 26.0, count: 28, prefix: "Kelly" },
    DistrictSpec { name: "Leonida Keys", tier: PriceTier::Countryside, origin_x: 210.0, origin_y: -2400.0, origin_z: 5.5, count: 26, prefix: "Keys" },
];

const BUSINESS_CYCLE: &[PropertyKind] = &[
    PropertyKind::Restaurant,
    PropertyKind::RetailShop,
    PropertyKind::Bar,
    PropertyKind::GasStation,
    PropertyKind::PawnShop,
    PropertyKind::Club,
    PropertyKind::AutoWorkshop,
    PropertyKind::Motel,
    PropertyKind::Restaurant,
    PropertyKind::RetailShop,
    PropertyKind::House, // ~1 in 11 properties is a purchasable house
];

/// Full catalog of >500 purchasable Leonida properties.
#[derive(Debug, Clone)]
pub struct Catalog {
    entries: Vec<PropertyEntry>,
    index: HashMap<PropertyId, usize>,
    legacy_owned: HashMap<PropertyId, PropertyEntry>,
}

impl Catalog {
    /// Loads the upstream listings supplied at build time.
    pub fn default_leonida() -> Self {
        let entries = RENT_MOD_LISTINGS
            .iter()
            .enumerate()
            .map(|(index, &(name, kind, area, x, y, z, price, daily_rent))| PropertyEntry {
                id: PropertyId(RENT_MOD_ID_BASE + index as u32 + 1),
                name: name.to_owned(),
                neighborhood: area,
                tier: match area {
                    "Downtown" | "Ocean Beach" | "Washington Beach" => PriceTier::Prime,
                    "Vice Beach" | "Little Cuba" | "Starfish Island" | "Wynwood" => PriceTier::City,
                    "Key Lento" | "Port Gellhorn" | "Gellhorn" | "Ambrosia" => PriceTier::Town,
                    _ => PriceTier::Countryside,
                },
                kind: PropertyKind::from_rent_mod(kind),
                position: Point::new(x, y, z),
                price,
                daily_rent: daily_rent / DAILY_RENT_DIVISOR,
                // The SHOPS table has a neighborhood and a map pin, not a street address.
                address: String::new(),
            })
            .collect();
        Self::filter_eligible(entries)
    }

    /// Restore just the old listings present in the ledger. They can still pay rent and be sold.
    pub fn restore_legacy_owned(&mut self, owned: &HashSet<PropertyId>) {
        self.legacy_owned.clear();
        let mut next_id = 1u32;

        for district in DISTRICTS {
            for i in 0..district.count {
                let kind = BUSINESS_CYCLE[(i as usize) % BUSINESS_CYCLE.len()];
                if !kind.is_purchasable() {
                    continue;
                }
                let id = PropertyId(next_id);
                next_id += 1;
                if !owned.contains(&id) {
                    continue;
                }
                let col = (i % 8) as f32;
                let row = (i / 8) as f32;
                let pos = Point::new(
                    district.origin_x + (col - 3.5) * 42.0,
                    district.origin_y + (row - 3.0) * 46.0,
                    district.origin_z,
                );
                let raw_price = kind.base_price() * district.tier.multiplier_pct() / 100;
                // Round to nearest $500 for clean display.
                let price = ((raw_price + 250) / 500) * 500;
                let daily_rent = (price / 25).max(100) / DAILY_RENT_DIVISOR;
                let entry = PropertyEntry {
                    id,
                    name: format!("{} {} #{}", district.prefix, kind.label(), i + 1),
                    neighborhood: district.name,
                    tier: district.tier,
                    kind,
                    position: pos,
                    price,
                    daily_rent,
                    address: Address::for_point(pos),
                };
                self.legacy_owned.insert(id, entry);
            }
        }
    }

    /// Excludes any bank entries if constructed from an external POI list.
    pub fn filter_eligible(raw: Vec<PropertyEntry>) -> Self {
        let mut entries = Vec::new();
        let mut index = HashMap::new();
        for e in raw {
            if !e.kind.is_purchasable() || index.contains_key(&e.id) {
                continue;
            }
            index.insert(e.id, entries.len());
            entries.push(e);
        }
        Self { entries, index, legacy_owned: HashMap::new() }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, id: PropertyId) -> Option<&PropertyEntry> {
        self.get_listing(id).or_else(|| self.legacy_owned.get(&id))
    }

    pub(crate) fn get_listing(&self, id: PropertyId) -> Option<&PropertyEntry> {
        self.index.get(&id).map(|&idx| &self.entries[idx])
    }

    pub fn price(&self, id: PropertyId) -> Option<u64> {
        self.get(id).map(|e| e.price)
    }

    pub fn all(&self) -> &[PropertyEntry] {
        &self.entries
    }

    /// Returns all properties within `radius_m` of `point`, sorted closest first.
    pub fn near(&self, point: Point, radius_m: f32) -> Vec<PropertyId> {
        let mut found: Vec<(f32, PropertyId)> = self
            .entries
            .iter()
            .filter_map(|e| {
                let d = point.distance_to(e.position);
                (d <= radius_m).then_some((d, e.id))
            })
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        found.into_iter().map(|(_, id)| id).collect()
    }

    /// Returns up to `limit` (typically 40) nearest unowned properties for the For Sale page.
    pub fn nearest_for_sale(
        &self,
        point: Point,
        owned: &HashSet<PropertyId>,
        limit: usize,
    ) -> Vec<(PropertyId, f32)> {
        let mut found: Vec<(f32, PropertyId)> = self
            .entries
            .iter()
            .filter(|e| !owned.contains(&e.id))
            .map(|e| (point.distance_to(e.position), e.id))
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        found
            .into_iter()
            .take(limit)
            .map(|(d, id)| (id, d))
            .collect()
    }
}
