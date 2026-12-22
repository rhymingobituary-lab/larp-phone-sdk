//! Customer Car Delivery to workshop orders (real GTA VI `1.0.2.1` Leonida POIs).

use super::Point;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CarDeliveryOrder {
    pub vehicle_name: &'static str,
    pub model_hash: u64,
    pub pickup: Point,
    pub workshop: Point,
}

pub const CAR_DELIVERY_ORDERS: &[CarDeliveryOrder] = &[
    CarDeliveryOrder {
        vehicle_name: "Pfister Comet S2",
        model_hash: 0xF061_C096_18DF_81F2,
        pickup: Point::new(-6407.6, 2615.1, 17.1),
        workshop: Point::new(-6291.9, 4226.6, 24.0),
    },
    CarDeliveryOrder {
        vehicle_name: "Bravado Gauntlet Hellfire",
        model_hash: 0x1E4C_5B33_9626_C217,
        pickup: Point::new(-2642.0, 826.1, 3.5),
        workshop: Point::new(-1611.9, 390.0, 6.8),
    },
    CarDeliveryOrder {
        vehicle_name: "'95 Grotti Cheetah",
        model_hash: 0xA7F6_AF9F_0637_077C,
        pickup: Point::new(-1151.4, -126.5, 3.5),
        workshop: Point::new(-872.3, 975.0, 4.8),
    },
];

pub fn order_for(index: usize) -> CarDeliveryOrder {
    CAR_DELIVERY_ORDERS[index % CAR_DELIVERY_ORDERS.len()]
}
