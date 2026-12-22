//! Leonida street address resolver for property listings.

use crate::catalog::Point;

struct StreetSegment {
    name: &'static str,
    x: f32,
    y: f32,
    block_step: f32,
}

const LEONIDA_STREETS: &[StreetSegment] = &[
    StreetSegment { name: "Ocean Dr", x: 1520.0, y: -880.0, block_step: 14.0 },
    StreetSegment { name: "Washington Ave", x: 1380.0, y: -520.0, block_step: 16.0 },
    StreetSegment { name: "Seabreeze Ln", x: 1610.0, y: 240.0, block_step: 15.0 },
    StreetSegment { name: "Biscayne Blvd", x: 640.0, y: 120.0, block_step: 18.0 },
    StreetSegment { name: "Flagler St", x: 310.0, y: 280.0, block_step: 16.0 },
    StreetSegment { name: "Calle Ocho", x: -340.0, y: -540.0, block_step: 15.0 },
    StreetSegment { name: "Starfish Causeway", x: 960.0, y: -120.0, block_step: 20.0 },
    StreetSegment { name: "Wynwood Art Way", x: 480.0, y: 920.0, block_step: 17.0 },
    StreetSegment { name: "Gellhorn Harbor Rd", x: -1820.0, y: 780.0, block_step: 18.0 },
    StreetSegment { name: "Key Lento Hwy", x: -1240.0, y: -1640.0, block_step: 22.0 },
    StreetSegment { name: "Ambrosia Mill Rd", x: -620.0, y: 1920.0, block_step: 20.0 },
    StreetSegment { name: "Grassrivers Trail", x: -1680.0, y: -420.0, block_step: 24.0 },
    StreetSegment { name: "Kelly County Rte 9", x: -940.0, y: 2680.0, block_step: 25.0 },
    StreetSegment { name: "Keys Overseas Pkwy", x: 220.0, y: -2420.0, block_step: 24.0 },
];

pub struct Address;

impl Address {
    /// Resolves a deterministic street number and street name for any world coordinate.
    pub fn for_point(point: Point) -> String {
        let mut best = &LEONIDA_STREETS[0];
        let mut best_dist = f32::MAX;
        for seg in LEONIDA_STREETS {
            let dx = point.x - seg.x;
            let dy = point.y - seg.y;
            let d = (dx * dx + dy * dy).sqrt();
            if d < best_dist {
                best_dist = d;
                best = seg;
            }
        }
        let raw_num = (((point.x - best.x).abs() + (point.y - best.y).abs()) / best.block_step)
            .round() as u32;
        let street_num = 100 + (raw_num % 890);
        format!("{street_num} {}", best.name)
    }
}
