//! Gang hideout exclusion for vehicle placement, including both game and Rent locations.

use crate::illegal_operations::ILLEGAL_OPERATIONS;
use crate::tick::GameContext;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GangHideout {
    pub id: u32,
    pub gang_name: &'static str,
    pub center: [f32; 3],
    pub radius_m: f32,
}

pub const GANG_HIDEOUTS: &[GangHideout] = &[
    GangHideout { id: 1, gang_name: "Vice Docks Crew", center: [820.0, -1480.0, 7.2], radius_m: 65.0 },
    GangHideout { id: 2, gang_name: "Little Cuba Cartel", center: [-540.0, -760.0, 9.8], radius_m: 60.0 },
    GangHideout { id: 3, gang_name: "Gellhorn Bikers", center: [-1980.0, 1020.0, 19.0], radius_m: 70.0 },
    GangHideout { id: 4, gang_name: "Grassrivers Outlaws", center: [-1790.0, -610.0, 6.4], radius_m: 75.0 },
    GangHideout { id: 5, gang_name: "Ambrosia Syndicate", center: [-740.0, 2120.0, 24.5], radius_m: 65.0 },
];

/// How far the game may adjust a submitted spawn location.
pub(crate) const VEHICLE_PLACEMENT_RADIUS_M: f32 = 3.0;

fn includes(pos: [f32; 3], center: [f32; 3], radius: f32) -> bool {
    // Treat the whole map footprint as excluded, including ramps and different floors.
    radius.is_finite()
        && radius > 0.0
        && (pos[0] - center[0]).hypot(pos[1] - center[1]) <= radius + VEHICLE_PLACEMENT_RADIUS_M
}

/// The public map locates each operation by a pin. Use a buffer around that pin for placement.
const ILLEGAL_OPERATION_RADIUS_M: f32 = 75.0;

fn excludes(pos: [f32; 3], active: Option<([f32; 3], f32)>) -> bool {
    GANG_HIDEOUTS.iter().any(|zone| includes(pos, zone.center, zone.radius_m))
        || ILLEGAL_OPERATIONS.iter().any(|&[x, y]| includes(pos, [x, y, 0.0], ILLEGAL_OPERATION_RADIUS_M))
        || active.is_some_and(|(center, radius)| includes(pos, center, radius))
}

pub(crate) fn blocks_vehicle_placement(ctx: GameContext, pos: [f32; 3]) -> bool {
    excludes(pos, ctx.hub().and_then(|hub| hub.rent_hideout_exclusion()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_known_hideouts_block_placement_even_without_an_active_takeover() {
        for zone in GANG_HIDEOUTS {
            let [x, y, z] = zone.center;
            assert!(excludes([x, y, z], None));
            assert!(excludes([x, y, z + 30.0], None));
            assert!(excludes([x + zone.radius_m + 2.0, y, z], None));
            assert!(!excludes([x + zone.radius_m + 4.0, y, z], None));
        }
    }

    #[test]
    fn game_operations_are_excluded_including_the_bonus_location() {
        assert_eq!(ILLEGAL_OPERATIONS.len(), 41);
        for &[x, y] in ILLEGAL_OPERATIONS {
            assert!(excludes([x, y, 0.0], None));
            assert!(excludes([x + 74.0, y, 0.0], None));
        }
        // Manatee Motel, then a point away from Manatee and the adjacent RV park.
        assert!(excludes([-3011.2, -4118.4, 3.5], None));
        assert!(!excludes([-2911.2, -4118.4, 3.5], None));
        // PTT's Ultimate Edition store.
        assert!(excludes([-1705.6, -1817.6, 12.0], None));
    }

    #[test]
    fn previously_logged_job_spawns_at_hideouts_are_excluded() {
        for pos in [
            [-6322.0, 3272.1, 4.9], // Asian Fusion / Backroom Weed Front
            [-6425.6, 3227.0, 4.8], // Kingpin Bowling
            [-6518.2, 3554.9, 4.7], // June Import & Export
        ] {
            assert!(excludes(pos, None), "{pos:?}");
        }
        assert!(!excludes([-5241.0, 3498.6, 64.6], None)); // Taco Bomb Gellhorn
    }

    #[test]
    fn an_active_takeover_zone_outside_the_catalog_also_blocks_placement() {
        let active = Some(([100.0, 200.0, 10.0], 20.0));
        assert!(excludes([100.0, 200.0, 10.0], active));
        assert!(!excludes([124.0, 200.0, 10.0], active));
        assert!(!excludes([100.0, 200.0, 10.0], None));
    }
}
