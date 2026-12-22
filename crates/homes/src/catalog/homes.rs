//! 13 purchasable Leonida homes with interior/yard bounds, wardrobe, and bed coordinates.

use super::{HomeId, Point};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HomeSpec {
    pub id: HomeId,
    pub code: &'static str,
    pub name: &'static str,
    pub district: &'static str,
    pub price: u64,
    pub entry: Point,
    pub interior_radius_m: f32,
    pub has_yard: bool,
    pub yard_radius_m: f32,
    pub furniture_budget: u16,
}

pub const HOMES: [HomeSpec; 13] = [
    HomeSpec { id: HomeId(1), code: "ocean_view_suite", name: "Ocean View Penthouse", district: "Ocean Beach", price: 420_000, entry: Point::new(1510.0, -910.0, 18.0), interior_radius_m: 18.0, has_yard: false, yard_radius_m: 0.0, furniture_budget: 90 },
    HomeSpec { id: HomeId(2), code: "vice_beach_bungalow", name: "Seabreeze Beach Bungalow", district: "Vice Beach", price: 285_000, entry: Point::new(1625.0, 310.0, 12.2), interior_radius_m: 16.0, has_yard: true, yard_radius_m: 26.0, furniture_budget: 80 },
    HomeSpec { id: HomeId(3), code: "starfish_villa", name: "Starfish Island Villa", district: "Starfish Island", price: 890_000, entry: Point::new(960.0, -155.0, 11.4), interior_radius_m: 24.0, has_yard: true, yard_radius_m: 40.0, furniture_budget: 140 },
    HomeSpec { id: HomeId(4), code: "downtown_loft", name: "Biscayne Tower Loft", district: "Downtown Vice", price: 365_000, entry: Point::new(355.0, 240.0, 42.0), interior_radius_m: 17.0, has_yard: false, yard_radius_m: 0.0, furniture_budget: 85 },
    HomeSpec { id: HomeId(5), code: "little_cuba_casita", name: "Calle Ocho Casita", district: "Little Cuba", price: 165_000, entry: Point::new(-375.0, -545.0, 9.6), interior_radius_m: 14.0, has_yard: true, yard_radius_m: 22.0, furniture_budget: 70 },
    HomeSpec { id: HomeId(6), code: "wynwood_studio", name: "Wynwood Artist Studio", district: "Wynwood", price: 210_000, entry: Point::new(495.0, 915.0, 13.0), interior_radius_m: 15.0, has_yard: false, yard_radius_m: 0.0, furniture_budget: 75 },
    HomeSpec { id: HomeId(7), code: "washington_townhouse", name: "Washington Ave Townhouse", district: "Washington Beach", price: 340_000, entry: Point::new(1350.0, -490.0, 11.6), interior_radius_m: 16.0, has_yard: true, yard_radius_m: 20.0, furniture_budget: 85 },
    HomeSpec { id: HomeId(8), code: "gellhorn_cottage", name: "Gellhorn Harbor Cottage", district: "Port Gellhorn", price: 145_000, entry: Point::new(-1825.0, 795.0, 18.2), interior_radius_m: 14.0, has_yard: true, yard_radius_m: 28.0, furniture_budget: 70 },
    HomeSpec { id: HomeId(9), code: "key_lento_stilt", name: "Key Lento Stilt House", district: "Key Lento", price: 240_000, entry: Point::new(-1235.0, -1615.0, 8.8), interior_radius_m: 15.0, has_yard: true, yard_radius_m: 25.0, furniture_budget: 75 },
    HomeSpec { id: HomeId(10), code: "ambrosia_ranch", name: "Ambrosia Farmhouse", district: "Ambrosia", price: 195_000, entry: Point::new(-610.0, 1955.0, 24.1), interior_radius_m: 16.0, has_yard: true, yard_radius_m: 38.0, furniture_budget: 95 },
    HomeSpec { id: HomeId(11), code: "grassrivers_cabin", name: "Grassrivers Bayou Cabin", district: "Grassrivers", price: 115_000, entry: Point::new(-1675.0, -455.0, 6.4), interior_radius_m: 13.0, has_yard: true, yard_radius_m: 32.0, furniture_budget: 65 },
    HomeSpec { id: HomeId(12), code: "kelly_homestead", name: "Kelly County Homestead", district: "Kelly County", price: 155_000, entry: Point::new(-930.0, 2655.0, 26.2), interior_radius_m: 15.0, has_yard: true, yard_radius_m: 42.0, furniture_budget: 90 },
    HomeSpec { id: HomeId(13), code: "keys_marina_house", name: "Leonida Keys Marina Home", district: "Leonida Keys", price: 510_000, entry: Point::new(225.0, -2410.0, 5.8), interior_radius_m: 19.0, has_yard: true, yard_radius_m: 34.0, furniture_budget: 110 },
];
