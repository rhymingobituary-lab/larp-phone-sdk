//! 420 unique placeable furniture choices across 12 categories with indoor/outdoor placement bounds.

use larp_native::save::fnv1a64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FurnitureCategory {
    Seating,
    Tables,
    Beds,
    Lighting,
    Electronics,
    Storage,
    Kitchen,
    Decor,
    Outdoor,
    Plants,
    Gym,
    Trophies,
}

impl FurnitureCategory {
    pub const ALL: [Self; 12] = [
        Self::Seating,
        Self::Tables,
        Self::Beds,
        Self::Lighting,
        Self::Electronics,
        Self::Storage,
        Self::Kitchen,
        Self::Decor,
        Self::Outdoor,
        Self::Plants,
        Self::Gym,
        Self::Trophies,
    ];

    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Seating => "prop_seat",
            Self::Tables => "prop_table",
            Self::Beds => "prop_bed",
            Self::Lighting => "prop_lamp",
            Self::Electronics => "prop_elec",
            Self::Storage => "prop_wardrobe",
            Self::Kitchen => "prop_kitchen",
            Self::Decor => "prop_decor",
            Self::Outdoor => "prop_patio",
            Self::Plants => "prop_plant",
            Self::Gym => "prop_gym",
            Self::Trophies => "prop_trophy",
        }
    }

    pub const fn allows_indoor(self) -> bool {
        !matches!(self, Self::Outdoor)
    }

    pub const fn allows_outdoor(self) -> bool {
        matches!(
            self,
            Self::Seating | Self::Tables | Self::Lighting | Self::Outdoor | Self::Plants | Self::Decor
        )
    }

    pub const fn base_price(self) -> u64 {
        match self {
            Self::Seating => 450,
            Self::Tables => 400,
            Self::Beds => 1_200,
            Self::Lighting => 220,
            Self::Electronics => 950,
            Self::Storage => 750,
            Self::Kitchen => 850,
            Self::Decor => 180,
            Self::Outdoor => 520,
            Self::Plants => 150,
            Self::Gym => 680,
            Self::Trophies => 300,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FurnitureItem {
    pub model_name: String,
    pub model_hash: u64,
    pub display_name: String,
    pub category: FurnitureCategory,
    pub price: u64,
    pub footprint_radius_m: f32,
    pub indoor_allowed: bool,
    pub outdoor_allowed: bool,
}

/// Catalog containing 420 unique furniture items (35 variants x 12 categories).
#[derive(Debug, Clone)]
pub struct FurnitureCatalog {
    items: Vec<FurnitureItem>,
}

const ITEMS_PER_CATEGORY: usize = 35;

impl FurnitureCatalog {
    pub fn default_catalog() -> Self {
        let mut items = Vec::with_capacity(FurnitureCategory::ALL.len() * ITEMS_PER_CATEGORY);
        for cat in FurnitureCategory::ALL {
            for idx in 1..=ITEMS_PER_CATEGORY {
                let model_name = format!("{}_{:02}", cat.prefix(), idx);
                let model_hash = fnv1a64(model_name.as_bytes());
                let price = cat.base_price() + ((idx as u64) * 35);
                items.push(FurnitureItem {
                    display_name: format!("{cat:?} Variant #{idx:02}"),
                    model_name,
                    model_hash,
                    category: cat,
                    price,
                    footprint_radius_m: 0.4 + ((idx % 5) as f32) * 0.25,
                    indoor_allowed: cat.allows_indoor(),
                    outdoor_allowed: cat.allows_outdoor(),
                });
            }
        }
        Self { items }
    }

    pub fn all(&self) -> &[FurnitureItem] {
        &self.items
    }

    pub fn category(&self, cat: FurnitureCategory) -> Vec<&FurnitureItem> {
        self.items.iter().filter(|i| i.category == cat).collect()
    }

    pub fn by_hash(&self, hash: u64) -> Option<&FurnitureItem> {
        self.items.iter().find(|i| i.model_hash == hash)
    }
}
