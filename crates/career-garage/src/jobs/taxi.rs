//! Taxi Driver routes (real GTA VI `1.0.2.1` Leonida passenger pickup and drop-off stops).

use super::Point;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TaxiOrder {
    pub pickup: Point,
    pub dropoff: Point,
    pub label: &'static str,
}

pub const TAXI_ORDERS: &[TaxiOrder] = &[
    TaxiOrder {
        pickup: Point::new(-5248.1, 3513.3, 65.2),
        dropoff: Point::new(-6378.7, 3579.2, 7.6),
        label: "Taco Bomb -> Delights Cabaret",
    },
    // Port Gellhorn fares (real 1.0.2.1 POIs)
    TaxiOrder {
        pickup: Point::new(-6378.7, 3579.2, 7.6),
        dropoff: Point::new(-6407.6, 2615.1, 17.1),
        label: "Delights Cabaret -> Whisler Motorsport",
    },
    TaxiOrder {
        pickup: Point::new(-6366.4, 2774.5, 11.4),
        dropoff: Point::new(-6746.8, 4041.3, 3.8),
        label: "Bargain World -> Gellhorn Outfitters",
    },
    TaxiOrder {
        pickup: Point::new(-5449.5, 3593.8, 68.5),
        dropoff: Point::new(-6361.9, 3532.1, 7.7),
        label: "Mitchel Auto Center -> 24/7 Port Gellhorn",
    },
    TaxiOrder {
        pickup: Point::new(-6426.3, 3058.9, 6.6),
        dropoff: Point::new(-5449.5, 3593.8, 68.5),
        label: "Buck's Pawn -> Mitchel Auto Center",
    },
    // Vice City fares (real 1.0.2.1 POIs)
    TaxiOrder {
        pickup: Point::new(-2208.1, 149.9, 15.1),
        dropoff: Point::new(-777.6, 474.6, 4.4),
        label: "VCIA Airport -> Annabelle Hotel",
    },
    TaxiOrder {
        pickup: Point::new(-466.6, 1231.9, 3.8),
        dropoff: Point::new(1825.4, 1020.5, 4.0),
        label: "Bayside -> Ocean Beach",
    },
    TaxiOrder {
        pickup: Point::new(1655.1, 443.3, 3.6),
        dropoff: Point::new(-655.3, 216.8, 4.4),
        label: "Thompson Court -> Downtown Vice",
    },
    TaxiOrder {
        pickup: Point::new(-1211.8, 130.7, 4.4),
        dropoff: Point::new(-343.4, 1709.1, 3.9),
        label: "Little Cuba -> Stockyard",
    },
];

pub fn order_for(index: usize) -> TaxiOrder {
    TAXI_ORDERS[index % TAXI_ORDERS.len()]
}
