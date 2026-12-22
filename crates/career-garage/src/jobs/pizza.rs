//! Pizza Delivery restaurants and customer drop-offs (real GTA VI `1.0.2.1` Leonida POIs).

use super::Point;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PizzaOrder {
    pub restaurant_name: &'static str,
    pub restaurant_pos: Point,
    pub customer_pos: Point,
}

pub const PIZZA_ORDERS: &[PizzaOrder] = &[
    // Port Gellhorn
    PizzaOrder {
        restaurant_name: "Taco Bomb Gellhorn",
        restaurant_pos: Point::new(-5248.1, 3513.3, 65.2),
        customer_pos: Point::new(-6361.9, 3532.1, 7.7),
    },
    PizzaOrder {
        restaurant_name: "Asian Fusion Gellhorn",
        restaurant_pos: Point::new(-6331.1, 3292.3, 5.8),
        customer_pos: Point::new(-6536.2, 3608.6, 5.8),
    },
    // Vice City
    PizzaOrder {
        restaurant_name: "Pizza Pete Crosstown",
        restaurant_pos: Point::new(-596.4, 654.2, 3.3),
        customer_pos: Point::new(-466.6, 1231.9, 3.8),
    },
    PizzaOrder {
        restaurant_name: "Crust Fund Stockyard",
        restaurant_pos: Point::new(-253.5, 1827.7, 3.4),
        customer_pos: Point::new(-978.3, 1382.4, 5.0),
    },
    PizzaOrder {
        restaurant_name: "Burger Shot Ocean Beach",
        restaurant_pos: Point::new(1720.6, 187.6, 4.0),
        customer_pos: Point::new(1951.1, 862.3, 4.7),
    },
];

pub fn order_for(index: usize) -> PizzaOrder {
    PIZZA_ORDERS[index % PIZZA_ORDERS.len()]
}
