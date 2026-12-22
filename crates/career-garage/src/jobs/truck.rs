//! Intercity Truck Driver freight hauls (real GTA VI `1.0.2.1` Leonida POIs).

use super::Point;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TruckHaul {
    pub depot_name: &'static str,
    pub pickup: Point,
    pub dropoff: Point,
}

pub const TRUCK_HAULS: &[TruckHaul] = &[
    TruckHaul {
        depot_name: "June Import -> Gellhorn Station",
        pickup: Point::new(-6510.2, 3555.0, 5.3),
        dropoff: Point::new(-5449.5, 3593.8, 68.5),
    },
    TruckHaul {
        depot_name: "Gellhorn Harbor -> Ambrosia Depot",
        pickup: Point::new(-6626.4, 3654.5, 5.4),
        dropoff: Point::new(-3773.5, 4902.8, 18.0),
    },
    TruckHaul {
        depot_name: "Frank's Freight -> Leonida Truck Stop",
        pickup: Point::new(-1586.5, 637.0, 4.4),
        dropoff: Point::new(-3271.6, -2961.4, 8.8),
    },
    TruckHaul {
        depot_name: "Genoa Cargo -> Stockyard",
        pickup: Point::new(-1719.8, 765.4, 4.8),
        dropoff: Point::new(-343.4, 1709.1, 3.9),
    },
];

pub fn haul_for(index: usize) -> TruckHaul {
    TRUCK_HAULS[index % TRUCK_HAULS.len()]
}
