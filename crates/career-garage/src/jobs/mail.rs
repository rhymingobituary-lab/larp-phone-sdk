//! Mail Carrier four-stop delivery rounds (real GTA VI `1.0.2.1` Leonida POIs).

use super::Point;

pub const STOPS_PER_ROUND: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MailRound {
    pub route_name: &'static str,
    pub stops: [Point; STOPS_PER_ROUND],
}

pub const MAIL_ROUNDS: &[MailRound] = &[
    MailRound {
        route_name: "Port Gellhorn Postal Loop",
        stops: [
            Point::new(-6366.4, 2774.5, 11.4),
            Point::new(-6322.6, 3284.8, 5.5),
            Point::new(-6396.2, 3626.3, 8.0),
            Point::new(-6402.7, 3912.9, 17.6),
        ],
    },
    MailRound {
        route_name: "Vice City Crosstown Loop",
        stops: [
            Point::new(-1820.4, 442.5, 3.7),
            Point::new(-1125.1, 1315.3, 5.7),
            Point::new(-670.7, 1385.5, 3.7),
            Point::new(-610.5, 739.5, 3.1),
        ],
    },
    MailRound {
        route_name: "Ocean Beach Postal Loop",
        stops: [
            Point::new(1655.1, 443.3, 3.6),
            Point::new(1823.7, 917.3, 3.9),
            Point::new(1951.1, 862.3, 4.7),
            Point::new(1825.4, 1020.5, 4.0),
        ],
    },
];

pub fn round_for(index: usize) -> MailRound {
    MAIL_ROUNDS[index % MAIL_ROUNDS.len()]
}
