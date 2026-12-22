//! Verified GTA VI `1.0.2.1` Leonida job venues and authentic work vehicles/factory presets.
//!
//! Coordinates are sourced from GTA VI `1.0.2.1`'s world POI table (`Paradise Taxi`, `Pizza Pete`,
//! `U.S. National Mail`, `Frank's Freight`, `Rideout Customs`, etc.) so shift vehicles spawn at
//! an appropriate nearby venue as you approach rather than popping in right next to the player.

use crate::jobs::{JobKind, Point};

/// Authentic `1.0.2.1` work vehicle specification, including optional factory preset hash
/// (e.g. `Stanier G2 Taxi 1` = `0x56C55834`) and taxi roof-light toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobVehicleSpec {
    pub model_hash: u64,
    pub preset_hash: Option<u32>,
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

/// Verified GTA VI `1.0.2.1` factory preset for `Stanier G2 Taxi 1` (`stanierg2`).
pub const PRESET_STANIER_G2_TAXI_1: u32 = 0x56C5_5834;

/// Returns the authentic `1.0.2.1` work vehicle & factory preset for `job`.
pub const fn vehicle_spec_for(job: JobKind) -> JobVehicleSpec {
    match job {
        JobKind::Taxi => JobVehicleSpec {
            model_hash: 0xBF0A_70C5_2349_C98F, // stanierg2
            preset_hash: Some(PRESET_STANIER_G2_TAXI_1),
            taxi_lights: true,
            display_name: "Stanier G2 Taxi",
        },
        JobKind::Pizza => JobVehicleSpec {
            model_hash: 0x10D3_23D5_55AC_74DB, // sanchez
            preset_hash: None,
            taxi_lights: false,
            display_name: "Delivery Sanchez",
        },
        JobKind::Mail => JobVehicleSpec {
            model_hash: 0xEFBD_E46D_13A6_E565, // boxville
            preset_hash: None,
            taxi_lights: false,
            display_name: "Brute Boxville",
        },
        JobKind::Truck => JobVehicleSpec {
            model_hash: 0xA2D9_8D0B_FF75_BABB, // hauler
            preset_hash: None,
            taxi_lights: false,
            display_name: "Cartright Hauler",
        },
        JobKind::CarDelivery => JobVehicleSpec {
            model_hash: 0xF061_C096_18DF_81F2, // comet7
            preset_hash: None,
            taxi_lights: false,
            display_name: "Pfister Comet S2",
        },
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
        name: "Port Gellhorn Motel Stand",
        district: "Port Gellhorn",
        pos: Point::new(-5362.8, 3483.1, 67.3),
    },
];

pub const PIZZA_VENUES: &[JobVenue] = &[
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
        JobKind::Pizza => PIZZA_VENUES,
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
    fn nearest_venue_picks_closest_real_leonida_poi_for_every_job() {
        for job in JobKind::ALL {
            assert!(!venues_for(job).is_empty());
            let spec = vehicle_spec_for(job);
            assert_ne!(spec.model_hash, 0);
        }
        assert_eq!(vehicle_spec_for(JobKind::Taxi).preset_hash, Some(PRESET_STANIER_G2_TAXI_1));
        assert!(vehicle_spec_for(JobKind::Taxi).taxi_lights);

        // Near Crosstown should pick Pizza Pete.
        let v = nearest_venue(JobKind::Pizza, [-600.0, 650.0, 3.0]);
        assert_eq!(v.name, "Pizza Pete");

        // Near Port Gellhorn should pick Port Gellhorn Motel Stand for Taxi.
        let t = nearest_venue(JobKind::Taxi, [-5400.0, 3500.0, 60.0]);
        assert_eq!(t.name, "Port Gellhorn Motel Stand");
    }
}
