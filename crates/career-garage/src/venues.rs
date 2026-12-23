//! Verified GTA VI `1.0.2.1` Leonida job venues and authentic work vehicles/factory presets.
//!
//! Coordinates are sourced from GTA VI `1.0.2.1`'s world POI table (`Paradise Taxi`, `Pizza Pete`,
//! `U.S. National Mail`, `Frank's Freight`, `Rideout Customs`, etc.) so shift vehicles spawn at
//! an appropriate nearby venue as you approach rather than popping in right next to the player.

use crate::jobs::{JobKind, Point};

/// Authentic `1.0.2.1` work vehicle specification, including optional extra parts
/// (e.g. `Stanier G2 Taxi 1` = `0x56C55834`) and taxi roof-light toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobVehicleSpec {
    pub model_hash: u64,
    /// Single parts to add to the vehicle as it comes. Not a whole factory version: that swaps the
    /// body for one the game may never show (the taxi on 23 Dec).
    pub extra_parts: &'static [u32],
    pub taxi_lights: bool,
    pub display_name: &'static str,
}

/// A real Leonida venue where a shift vehicle is staged and dispatch messages originate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JobVenue {
    pub name: &'static str,
    pub district: &'static str,
    pub pos: Point,
}

/// Restaurants without a way in, as seen in game.
const NO_WAY_IN: [&str; 1] = ["Po' Co Po'Boys"];

/// Whether the restaurant at `pos` may have an inside to collect the food in. The rest are tried.
pub fn can_go_inside(pos: [f32; 3]) -> bool {
    let is_there = |venue: &&JobVenue| (venue.pos.x - pos[0]).hypot(venue.pos.y - pos[1]) <= 3.0;
    FOOD_VENUES.iter().find(is_there).is_none_or(|venue| !NO_WAY_IN.contains(&venue.name))
}

impl JobVehicleSpec {
    /// Whether it is got on rather than in: only the food bike, not its spare.
    pub fn is_bike(&self) -> bool {
        self.model_hash == vehicle_spec_for(JobKind::Food).model_hash
    }
}

/// The roof part of the factory version "Stanier G2 Taxi 1" (0x56C55834), as read in game.
pub const TAXI_ROOF_SIGN: u32 = 0x0C09_6441;

/// Returns the authentic `1.0.2.1` work vehicle & factory preset for `job`.
pub const fn vehicle_spec_for(job: JobKind) -> JobVehicleSpec {
    match job {
        JobKind::Taxi => JobVehicleSpec {
            model_hash: 0xBF0A_70C5_2349_C98F, // stanierg2
            extra_parts: &[TAXI_ROOF_SIGN],
            taxi_lights: true,
            display_name: "Stanier G2 Taxi",
        },
        JobKind::Food => JobVehicleSpec {
            model_hash: 0xA4E8_29B7_E368_EF47, // nimbe, a scooter with a top box
            extra_parts: &[],
            taxi_lights: false,
            display_name: "Nagasaki Nimbe",
        },
        JobKind::Mail => JobVehicleSpec {
            model_hash: 0xEFBD_E46D_13A6_E565, // boxville
            extra_parts: &[],
            taxi_lights: false,
            display_name: "Brute Boxville",
        },
        JobKind::Truck => JobVehicleSpec {
            model_hash: 0xA2D9_8D0B_FF75_BABB, // hauler
            extra_parts: &[],
            taxi_lights: false,
            display_name: "Cartright Hauler",
        },
        JobKind::CarDelivery => JobVehicleSpec {
            model_hash: 0xF061_C096_18DF_81F2, // comet7
            extra_parts: &[],
            taxi_lights: false,
            display_name: "Pfister Comet S2",
        },
    }
}

/// The plate of a work vehicle: LUSER and three digits, as plates have no umlauts.
pub fn work_plate(seed: u32) -> String {
    // Neighbouring seeds give plates that look unrelated.
    format!("LUSER{:03}", (seed.wrapping_mul(0x9E37_79B1) >> 8) % 1_000)
}

/// What to use if the work vehicle does not appear: one that is known to, where the usual one is
/// not. `None` means trying the same again.
pub const fn spare_vehicle_for(job: JobKind) -> Option<JobVehicleSpec> {
    match job {
        JobKind::Food => Some(JobVehicleSpec {
            model_hash: 0xBCAF_15C8_4573_7BDD, // vivanite, a minivan
            extra_parts: &[],
            taxi_lights: false,
            display_name: "Karin Vivanite",
        }),
        _ => None,
    }
}

pub const TAXI_VENUES: &[JobVenue] = &[
    JobVenue {
        name: "Paradise Taxi",
        district: "Vice City",
        pos: Point::new(-2375.6, 493.2, 3.5),
    },
    JobVenue {
        name: "Vice City Airport Cab Stand",
        district: "VCIA",
        pos: Point::new(-2208.1, 149.9, 15.1),
    },
    JobVenue {
        name: "Annabelle Hotel Taxi Stand",
        district: "Downtown",
        pos: Point::new(-777.6, 474.6, 4.4),
    },
    JobVenue {
        name: "Y Hotel Taxi Stand",
        district: "Vice Beach",
        pos: Point::new(1890.6, 1601.2, 5.3),
    },
    JobVenue {
        name: "Taco Bomb Gellhorn",
        district: "Port Gellhorn",
        pos: Point::new(-5248.1, 3513.3, 65.2),
    },
    JobVenue {
        name: "Delights Cabaret",
        district: "Port Gellhorn",
        pos: Point::new(-6378.7, 3579.2, 7.6),
    },
    JobVenue {
        name: "Kingpin Bowling",
        district: "Port Gellhorn",
        pos: Point::new(-6414.8, 3215.6, 5.5),
    },
    JobVenue {
        name: "Bargain World",
        district: "Port Gellhorn",
        pos: Point::new(-6366.4, 2774.5, 11.4),
    },
];

pub const FOOD_VENUES: &[JobVenue] = &[
    JobVenue {
        name: "Pizza Pete",
        district: "Crosstown",
        pos: Point::new(-596.4, 654.2, 3.3),
    },
    JobVenue {
        name: "Crust Fund",
        district: "Stockyard",
        pos: Point::new(-253.5, 1827.7, 3.4),
    },
    JobVenue {
        name: "Burger Shot Ocean Beach",
        district: "Ocean Beach",
        pos: Point::new(1720.6, 187.6, 4.0),
    },
    JobVenue {
        name: "Skully's Pizza",
        district: "Ambrosia",
        pos: Point::new(-3773.5, 4902.8, 18.0),
    },
    JobVenue {
        name: "Taco Bomb Gellhorn",
        district: "Port Gellhorn",
        pos: Point::new(-5248.1, 3513.3, 65.2),
    },
    JobVenue {
        name: "Asian Fusion",
        district: "Port Gellhorn",
        pos: Point::new(-6331.1, 3292.3, 5.8),
    },
    JobVenue {
        name: "Po' Co Po'Boys",
        district: "Port Gellhorn",
        pos: Point::new(-6334.7, 3493.5, 7.0),
    },
    JobVenue {
        name: "Grill Seekers",
        district: "Port Gellhorn",
        pos: Point::new(-6573.9, 3759.6, 7.4),
    },
];

pub const MAIL_VENUES: &[JobVenue] = &[
    JobVenue {
        name: "U.S. National Mail",
        district: "Vice City",
        pos: Point::new(-2083.4, 425.2, 3.5),
    },
    JobVenue {
        name: "Out for Delivery Depot",
        district: "Keys",
        pos: Point::new(-2546.6, -3019.0, 11.3),
    },
    JobVenue {
        name: "Eager Beaver Express",
        district: "Port Gellhorn",
        pos: Point::new(-6344.3, 2744.1, 12.9),
    },
];

pub const TRUCK_VENUES: &[JobVenue] = &[
    JobVenue {
        name: "Frank's Freight",
        district: "Vice Port",
        pos: Point::new(-1586.5, 637.0, 4.4),
    },
    JobVenue {
        name: "C. S. Shipping Co.",
        district: "Vice Port",
        pos: Point::new(-1509.8, 730.0, 4.4),
    },
    JobVenue {
        name: "Genoa Cargo",
        district: "Vice Port",
        pos: Point::new(-1719.8, 765.4, 4.8),
    },
    JobVenue {
        name: "Leonida Truck Stop",
        district: "South Leonida",
        pos: Point::new(-3271.6, -2961.4, 8.8),
    },
    JobVenue {
        name: "June Import & Export",
        district: "Port Gellhorn",
        pos: Point::new(-6510.2, 3555.0, 5.3),
    },
];

pub const CAR_DELIVERY_VENUES: &[JobVenue] = &[
    JobVenue {
        name: "Rideout Customs",
        district: "Vice City",
        pos: Point::new(-872.3, 975.0, 4.8),
    },
    JobVenue {
        name: "Euroform Automotive",
        district: "Downtown",
        pos: Point::new(-1151.4, -126.5, 3.5),
    },
    JobVenue {
        name: "Vice Auto Customs",
        district: "Vice City",
        pos: Point::new(-1611.9, 390.0, 6.8),
    },
    JobVenue {
        name: "Leonida Auto World",
        district: "Airport District",
        pos: Point::new(-2642.0, 826.1, 3.5),
    },
    JobVenue {
        name: "Whisler Motorsport",
        district: "Port Gellhorn",
        pos: Point::new(-6407.6, 2615.1, 17.1),
    },
    JobVenue {
        name: "Coastal Auto Care",
        district: "Keys",
        pos: Point::new(-3092.3, -6616.1, 2.4),
    },
];

pub fn venues_for(job: JobKind) -> &'static [JobVenue] {
    match job {
        JobKind::Taxi => TAXI_VENUES,
        JobKind::Food => FOOD_VENUES,
        JobKind::Mail => MAIL_VENUES,
        JobKind::Truck => TRUCK_VENUES,
        JobKind::CarDelivery => CAR_DELIVERY_VENUES,
    }
}

/// Selects the nearest appropriate Leonida venue to `player_pos` for `job`.
pub fn nearest_venue(job: JobKind, player_pos: [f32; 3]) -> JobVenue {
    let list = venues_for(job);
    let mut best = list[0];
    let mut best_d2 = f32::INFINITY;
    for &v in list {
        let dx = v.pos.x - player_pos[0];
        let dy = v.pos.y - player_pos[1];
        let d2 = dx * dx + dy * dy;
        if d2 < best_d2 {
            best_d2 = d2;
            best = v;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn food_is_put_out_at_once_where_there_is_no_way_in() {
        let at = |name: &str| {
            let pos = FOOD_VENUES.iter().find(|venue| venue.name == name).unwrap().pos;
            [pos.x, pos.y, pos.z]
        };
        assert!(!can_go_inside(at("Po' Co Po'Boys")));
        assert!(can_go_inside(at("Taco Bomb Gellhorn")));
        assert!(NO_WAY_IN.iter().all(|name| FOOD_VENUES.iter().any(|venue| venue.name == *name)));
    }

    #[test]
    fn nearest_venue_picks_closest_real_leonida_poi_for_every_job() {
        for job in JobKind::ALL {
            assert!(!venues_for(job).is_empty());
            let spec = vehicle_spec_for(job);
            assert_ne!(spec.model_hash, 0);
        }
        assert_eq!(vehicle_spec_for(JobKind::Taxi).extra_parts, [TAXI_ROOF_SIGN]);
        assert!(vehicle_spec_for(JobKind::Taxi).taxi_lights);

        assert!(vehicle_spec_for(JobKind::Food).is_bike() && !vehicle_spec_for(JobKind::Taxi).is_bike());
        assert!(!spare_vehicle_for(JobKind::Food).unwrap().is_bike());
        assert_ne!(spare_vehicle_for(JobKind::Food).unwrap().model_hash, vehicle_spec_for(JobKind::Food).model_hash);

        // Near Crosstown should pick Pizza Pete.
        let v = nearest_venue(JobKind::Food, [-600.0, 650.0, 3.0]);
        assert_eq!(v.name, "Pizza Pete");

    }

    #[test]
    fn work_vehicles_keep_their_body_and_get_our_plates() {
        let plates: Vec<_> = (0..200).map(work_plate).collect();
        assert!(plates.iter().all(|p| p.len() == 8 && p.starts_with("LUSER") && p[5..].parse::<u16>().is_ok()));
        assert!(plates.windows(2).all(|two| two[0] != two[1]));
    }

    #[test]
    fn port_gellhorn_jobs_start_at_a_fitting_business_near_the_player() {
        // Where the player stood on 23 Dec, when food meant a 1.1 km ride past other restaurants.
        for (job, player) in [
            (JobKind::Food, [-6386.0, 3622.0, 8.0]),
            (JobKind::Taxi, [-6386.0, 3622.0, 8.0]),
            (JobKind::Taxi, [-6400.0, 3200.0, 5.0]),
            (JobKind::Taxi, [-6350.0, 2780.0, 11.0]),
            (JobKind::Taxi, [-5362.0, 3483.0, 67.0]),
        ] {
            let venue = nearest_venue(job, player);
            let away = (venue.pos.x - player[0]).hypot(venue.pos.y - player[1]);
            assert!(away < 250.0, "{job:?}: {} is {away:.0} m away", venue.name);
            let is_fitting = !venue.name.contains("Motel") && !venue.name.contains("Gas");
            assert!(is_fitting, "{job:?}: {}", venue.name);
        }
    }
}
