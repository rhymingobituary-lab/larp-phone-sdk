//! 20 purchasable garages totaling 22 parking spaces across Leonida.

use super::{GarageId, Point, SpaceId};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GarageSpec {
    pub id: GarageId,
    pub code: &'static str,
    pub name: &'static str,
    pub district: &'static str,
    pub price: u64,
    pub entry: Point,
    pub first_space: SpaceId,
    pub capacity: u8,
}

impl GarageSpec {
    pub fn space_ids(&self) -> Vec<SpaceId> {
        (0..u16::from(self.capacity))
            .map(|offset| SpaceId(self.first_space.0 + offset))
            .collect()
    }
}

/// 20 garages: 18 single-bay + 2 two-bay garages = 22 total parking spaces (`SpaceId(1..=22)`).
pub const GARAGES: [GarageSpec; 20] = [
    GarageSpec { id: GarageId(1), code: "gar_ocean_1", name: "Ocean Beach Bay 1", district: "Ocean Beach", price: 45_000, entry: Point::new(1495.0, -920.0, 11.0), first_space: SpaceId(1), capacity: 2 },
    GarageSpec { id: GarageId(2), code: "gar_ocean_2", name: "Ocean Beach Alley Lockup", district: "Ocean Beach", price: 32_000, entry: Point::new(1420.0, -870.0, 11.1), first_space: SpaceId(3), capacity: 1 },
    GarageSpec { id: GarageId(3), code: "gar_wash_1", name: "Washington Ave Garage", district: "Washington Beach", price: 36_000, entry: Point::new(1340.0, -510.0, 11.5), first_space: SpaceId(4), capacity: 1 },
    GarageSpec { id: GarageId(4), code: "gar_vbeach_1", name: "Vice Beach Lockup", district: "Vice Beach", price: 34_000, entry: Point::new(1615.0, 295.0, 12.1), first_space: SpaceId(5), capacity: 1 },
    GarageSpec { id: GarageId(5), code: "gar_vbeach_2", name: "Seabreeze Side Garage", district: "Vice Beach", price: 30_000, entry: Point::new(1570.0, 415.0, 12.3), first_space: SpaceId(6), capacity: 1 },
    GarageSpec { id: GarageId(6), code: "gar_starfish_1", name: "Starfish Estate Twin Garage", district: "Starfish Island", price: 85_000, entry: Point::new(972.0, -148.0, 11.2), first_space: SpaceId(7), capacity: 2 },
    GarageSpec { id: GarageId(7), code: "gar_downtown_1", name: "Biscayne Underground Bay", district: "Downtown Vice", price: 42_000, entry: Point::new(365.0, 215.0, 14.0), first_space: SpaceId(9), capacity: 1 },
    GarageSpec { id: GarageId(8), code: "gar_downtown_2", name: "Flagler Storage Unit", district: "Downtown Vice", price: 35_000, entry: Point::new(295.0, 275.0, 13.8), first_space: SpaceId(10), capacity: 1 },
    GarageSpec { id: GarageId(9), code: "gar_cuba_1", name: "Calle Ocho Carport", district: "Little Cuba", price: 24_000, entry: Point::new(-365.0, -555.0, 9.5), first_space: SpaceId(11), capacity: 1 },
    GarageSpec { id: GarageId(10), code: "gar_cuba_2", name: "Havana Yard Lockup", district: "Little Cuba", price: 22_000, entry: Point::new(-445.0, -610.0, 9.4), first_space: SpaceId(12), capacity: 1 },
    GarageSpec { id: GarageId(11), code: "gar_wynwood_1", name: "Wynwood Rollup Bay", district: "Wynwood", price: 28_000, entry: Point::new(485.0, 935.0, 13.0), first_space: SpaceId(13), capacity: 1 },
    GarageSpec { id: GarageId(12), code: "gar_wynwood_2", name: "Art District Workshop Bay", district: "Wynwood", price: 31_000, entry: Point::new(540.0, 880.0, 13.1), first_space: SpaceId(14), capacity: 1 },
    GarageSpec { id: GarageId(13), code: "gar_gellhorn_1", name: "Gellhorn Harbor Garage", district: "Port Gellhorn", price: 25_000, entry: Point::new(-1835.0, 785.0, 18.0), first_space: SpaceId(15), capacity: 1 },
    GarageSpec { id: GarageId(14), code: "gar_gellhorn_2", name: "Gellhorn Industrial Unit", district: "Port Gellhorn", price: 23_000, entry: Point::new(-1790.0, 875.0, 18.3), first_space: SpaceId(16), capacity: 1 },
    GarageSpec { id: GarageId(15), code: "gar_lento_1", name: "Key Lento Boat & Car Bay", district: "Key Lento", price: 29_000, entry: Point::new(-1250.0, -1605.0, 8.6), first_space: SpaceId(17), capacity: 1 },
    GarageSpec { id: GarageId(16), code: "gar_ambrosia_1", name: "Ambrosia Mill Barn", district: "Ambrosia", price: 26_000, entry: Point::new(-625.0, 1945.0, 24.0), first_space: SpaceId(18), capacity: 1 },
    GarageSpec { id: GarageId(17), code: "gar_ambrosia_2", name: "Ambrosia East Shed", district: "Ambrosia", price: 21_000, entry: Point::new(-575.0, 1890.0, 23.9), first_space: SpaceId(19), capacity: 1 },
    GarageSpec { id: GarageId(18), code: "gar_grass_1", name: "Grassrivers Tin Garage", district: "Grassrivers", price: 18_000, entry: Point::new(-1665.0, -445.0, 6.5), first_space: SpaceId(20), capacity: 1 },
    GarageSpec { id: GarageId(19), code: "gar_kelly_1", name: "Kelly County Pole Barn", district: "Kelly County", price: 22_000, entry: Point::new(-915.0, 2640.0, 26.0), first_space: SpaceId(21), capacity: 1 },
    GarageSpec { id: GarageId(20), code: "gar_keys_1", name: "Leonida Keys Causeway Bay", district: "Leonida Keys", price: 38_000, entry: Point::new(210.0, -2395.0, 5.7), first_space: SpaceId(22), capacity: 1 },
];

pub fn total_spaces() -> usize {
    GARAGES.iter().map(|g| usize::from(g.capacity)).sum()
}
