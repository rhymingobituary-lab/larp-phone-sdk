//! Food Delivery restaurants and customer drop-offs (real GTA VI `1.0.2.1` Leonida POIs).

use super::Point;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FoodOrder {
    pub restaurant_name: &'static str,
    pub restaurant_pos: Point,
    pub customer_pos: Point,
}

/// Food goes to people near by: two or three for each restaurant, a few hundred metres off at most.
pub const FOOD_ORDERS: &[FoodOrder] = &[
    FoodOrder {
        restaurant_name: "Taco Bomb Gellhorn",
        restaurant_pos: Point::new(-5248.1, 3513.3, 65.2),
        customer_pos: Point::new(-5362.0, 3483.0, 67.0),
    },
    FoodOrder {
        restaurant_name: "Taco Bomb Gellhorn",
        restaurant_pos: Point::new(-5248.1, 3513.3, 65.2),
        customer_pos: Point::new(-5449.5, 3593.8, 68.5),
    },
    FoodOrder {
        restaurant_name: "Asian Fusion Gellhorn",
        restaurant_pos: Point::new(-6331.1, 3292.3, 5.8),
        customer_pos: Point::new(-6249.0, 3475.3, 8.6),
    },
    FoodOrder {
        restaurant_name: "Asian Fusion Gellhorn",
        restaurant_pos: Point::new(-6331.1, 3292.3, 5.8),
        customer_pos: Point::new(-6465.0, 3107.3, 5.1),
    },
    FoodOrder {
        restaurant_name: "Asian Fusion Gellhorn",
        restaurant_pos: Point::new(-6331.1, 3292.3, 5.8),
        customer_pos: Point::new(-6426.3, 3058.9, 6.6),
    },
    FoodOrder {
        restaurant_name: "Po' Co Po'Boys",
        restaurant_pos: Point::new(-6334.7, 3493.5, 7.0),
        customer_pos: Point::new(-6322.6, 3284.8, 5.5),
    },
    FoodOrder {
        restaurant_name: "Po' Co Po'Boys",
        restaurant_pos: Point::new(-6334.7, 3493.5, 7.0),
        customer_pos: Point::new(-6396.2, 3626.3, 8.0),
    },
    FoodOrder {
        restaurant_name: "Po' Co Po'Boys",
        restaurant_pos: Point::new(-6334.7, 3493.5, 7.0),
        customer_pos: Point::new(-6450.8, 3273.4, 4.5),
    },
    FoodOrder {
        restaurant_name: "Grill Seekers",
        restaurant_pos: Point::new(-6573.9, 3759.6, 7.4),
        customer_pos: Point::new(-6536.2, 3608.6, 5.8),
    },
    FoodOrder {
        restaurant_name: "Grill Seekers",
        restaurant_pos: Point::new(-6573.9, 3759.6, 7.4),
        customer_pos: Point::new(-6595.3, 3601.6, 5.6),
    },
    FoodOrder {
        restaurant_name: "Grill Seekers",
        restaurant_pos: Point::new(-6573.9, 3759.6, 7.4),
        customer_pos: Point::new(-6536.8, 3975.8, 9.6),
    },
    FoodOrder {
        restaurant_name: "Skully's Pizza",
        restaurant_pos: Point::new(-3773.5, 4902.8, 18.0),
        customer_pos: Point::new(-3959.2, 5004.6, 18.4),
    },
    FoodOrder {
        restaurant_name: "Skully's Pizza",
        restaurant_pos: Point::new(-3773.5, 4902.8, 18.0),
        customer_pos: Point::new(-4092.1, 4710.9, 32.6),
    },
    FoodOrder {
        restaurant_name: "Pizza Pete Crosstown",
        restaurant_pos: Point::new(-596.4, 654.2, 3.3),
        customer_pos: Point::new(-679.9, 489.1, 7.6),
    },
    FoodOrder {
        restaurant_name: "Pizza Pete Crosstown",
        restaurant_pos: Point::new(-596.4, 654.2, 3.3),
        customer_pos: Point::new(-483.6, 429.2, 4.4),
    },
    FoodOrder {
        restaurant_name: "Pizza Pete Crosstown",
        restaurant_pos: Point::new(-596.4, 654.2, 3.3),
        customer_pos: Point::new(-777.6, 474.6, 4.4),
    },
    FoodOrder {
        restaurant_name: "Crust Fund Stockyard",
        restaurant_pos: Point::new(-253.5, 1827.7, 3.4),
        customer_pos: Point::new(-316.7, 1667.3, 3.0),
    },
    FoodOrder {
        restaurant_name: "Crust Fund Stockyard",
        restaurant_pos: Point::new(-253.5, 1827.7, 3.4),
        customer_pos: Point::new(-408.8, 1914.9, 3.6),
    },
    FoodOrder {
        restaurant_name: "Crust Fund Stockyard",
        restaurant_pos: Point::new(-253.5, 1827.7, 3.4),
        customer_pos: Point::new(-201.7, 2040.8, 3.2),
    },
    FoodOrder {
        restaurant_name: "Burger Shot Ocean Beach",
        restaurant_pos: Point::new(1720.6, 187.6, 4.0),
        customer_pos: Point::new(1599.9, 365.8, 4.3),
    },
    FoodOrder {
        restaurant_name: "Burger Shot Ocean Beach",
        restaurant_pos: Point::new(1720.6, 187.6, 4.0),
        customer_pos: Point::new(1944.2, 137.0, 3.4),
    },
    FoodOrder {
        restaurant_name: "Burger Shot Ocean Beach",
        restaurant_pos: Point::new(1720.6, 187.6, 4.0),
        customer_pos: Point::new(1840.2, 347.1, 3.9),
    },
];

pub fn order_for(index: usize) -> FoodOrder {
    FOOD_ORDERS[index % FOOD_ORDERS.len()]
}
