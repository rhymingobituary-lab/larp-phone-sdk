//! What the places jobs go to are called, as the game's map has them (names from VISE's list, MIT).

use crate::jobs::Point;

const NAMES: &[(Point, &str)] = &[
    (Point::new(-5248.1, 3513.3, 65.2), "Taco Bomb"),
    (Point::new(-6378.7, 3579.2, 7.6), "Delights Cabaret"),
    (Point::new(-6373.2, 3845.0, 18.4), "Avery Pawn"),
    (Point::new(-6366.4, 2774.5, 11.4), "Bargain World"),
    (Point::new(-6746.8, 4041.3, 3.8), "Gellhorn Outfitters"),
    (Point::new(-5449.5, 3593.8, 68.5), "Mitchel Auto Center"),
    (Point::new(-6361.9, 3532.1, 7.7), "24/7 Port Gellhorn"),
    (Point::new(-6426.3, 3058.9, 6.6), "Buck's Pawn"),
    (Point::new(-2208.1, 149.9, 15.1), "Vice City Airport"),
    (Point::new(-777.6, 474.6, 4.4), "Annabelle Hotel"),
    (Point::new(-466.6, 1231.9, 3.8), "Bayside Apartment"),
    (Point::new(1825.4, 1020.5, 4.0), "Atlantic Court Garage"),
    (Point::new(1655.1, 443.3, 3.6), "Thompson Court Garage"),
    (Point::new(-655.3, 216.8, 4.4), "Quickscope"),
    (Point::new(-1211.8, 130.7, 4.4), "Martez Empeños"),
    (Point::new(-343.4, 1709.1, 3.9), "NE 15th Street Garage"),
    (Point::new(-6331.1, 3292.3, 5.8), "Asian Fusion"),
    (Point::new(-6536.2, 3608.6, 5.8), "Sarena's Bargain Store"),
    (Point::new(-6334.7, 3493.5, 7.0), "Po' Co Po'Boys"),
    (Point::new(-6573.9, 3759.6, 7.4), "Grill Seekers Bar & Grill"),
    (Point::new(-6322.6, 3284.8, 5.5), "Pearl House Hair Salon"),
    (Point::new(-3773.5, 4902.8, 18.0), "Skully's Pizza"),
    (Point::new(-596.4, 654.2, 3.3), "Pizza Pete"),
    (Point::new(-253.5, 1827.7, 3.4), "Crust Fund"),
    (Point::new(1720.6, 187.6, 4.0), "Burger Shot"),
    (Point::new(1951.1, 862.3, 4.7), "Shore Court Garage"),
    (Point::new(-6396.2, 3626.3, 8.0), "Freedom Tattoo"),
    (Point::new(-6402.7, 3912.9, 17.6), "Cash Flow"),
    (Point::new(-1820.4, 442.5, 3.7), "Domestic Timbers"),
    (Point::new(-1125.1, 1315.3, 5.7), "Zenon's Pawn Shop"),
    (Point::new(-670.7, 1385.5, 3.7), "Caledonia Boulevard Garage"),
    (Point::new(-610.5, 739.5, 3.1), "Big House Storage Inc"),
    (Point::new(1823.7, 917.3, 3.9), "Pay 'n' Spray"),
    (Point::new(-6510.2, 3555.0, 5.3), "June Import & Export"),
    (Point::new(-6626.4, 3654.5, 5.4), "Port Gellhorn Station"),
    (Point::new(-1586.5, 637.0, 4.4), "Frank's Freight"),
    (Point::new(-3271.6, -2961.4, 8.8), "Leonida Truck Stop"),
    (Point::new(-1719.8, 765.4, 4.8), "Genoa Cargo"),
    (Point::new(-6407.6, 2615.1, 17.1), "Whisler Motorsport"),
    (Point::new(-6291.9, 4226.6, 24.0), "Wasteland Off-Road"),
    (Point::new(-2642.0, 826.1, 3.5), "Leonida Auto World"),
    (Point::new(-1611.9, 390.0, 6.8), "Vice Auto Customs"),
    (Point::new(-1151.4, -126.5, 3.5), "Euroform Automotive"),
    (Point::new(-872.3, 975.0, 4.8), "Rideout Customs"),
    (Point::new(-5362.0, 3483.0, 67.0), "Starlet Motel"),
    (Point::new(-6249.0, 3475.3, 8.6), "Powell's Construction"),
    (Point::new(-6465.0, 3107.3, 5.1), "Olsen Paper Co."),
    (Point::new(-6450.8, 3273.4, 4.5), "Watkins Auto Parts"),
    (Point::new(-6595.3, 3601.6, 5.6), "Dollar Domain"),
    (Point::new(-6536.8, 3975.8, 9.6), "Gellhorn Drive-In"),
    (Point::new(-3959.2, 5004.6, 18.4), "Mud Club Auto Repair"),
    (Point::new(-4092.1, 4710.9, 32.6), "Mud Club BBQ Tent"),
    (Point::new(-679.9, 489.1, 7.6), "NINE1NINE Bar"),
    (Point::new(-483.6, 429.2, 4.4), "Nauticus Condos"),
    (Point::new(-316.7, 1667.3, 3.0), "Pronto Art"),
    (Point::new(-408.8, 1914.9, 3.6), "Sound4Sound"),
    (Point::new(-201.7, 2040.8, 3.2), "Vice Noveltease"),
    (Point::new(1599.9, 365.8, 4.3), "Venus Fitness"),
    (Point::new(1944.2, 137.0, 3.4), "Hathaway Apts"),
    (Point::new(1840.2, 347.1, 3.9), "Calder House"),
];

/// The name of the place at `at`, if a job goes there.
pub fn name_of(at: Point) -> Option<&'static str> {
    let is_there = |place: Point| (place.x - at.x).hypot(place.y - at.y) <= 3.0;
    NAMES.iter().find(|(place, _)| is_there(*place)).map(|(_, name)| *name)
}

/// `text` with the name of the place at `at` after `word`, such as "Drop off" and "at".
pub fn with_place(text: &str, word: &str, at: Point) -> String {
    name_of(at).map_or_else(|| text.into(), |name| format!("{text} {word} {name}"))
}
