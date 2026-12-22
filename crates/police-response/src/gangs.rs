//! Identified gang relationship-group classification (generic hostile NPCs do NOT qualify).

use crate::controller::Point;

/// Minimum number of identified nearby gang members required to qualify a free-roam gang report.
pub const MIN_IDENTIFIED_GANG_MEMBERS: usize = 2;

/// Search radius (meters) around the incident scene for identified gang members.
pub const GANG_SCENE_RADIUS_M: f32 = 45.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RelationshipGroup {
    Civilian,
    GenericHostile,
    LawEnforcement,
    GangViceDocks,
    GangLittleCuba,
    GangGellhornBikers,
    GangGrassrivers,
    GangAmbrosia,
    Unknown,
}

impl RelationshipGroup {
    /// Returns `true` ONLY for explicitly identified gang relationship groups.
    /// Generic hostile NPCs, civilians, law enforcement, and unknown groups return `false`.
    pub const fn is_identified_gang(self) -> bool {
        matches!(
            self,
            Self::GangViceDocks
                | Self::GangLittleCuba
                | Self::GangGellhornBikers
                | Self::GangGrassrivers
                | Self::GangAmbrosia
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NearbyPed {
    pub handle: u32,
    pub group: RelationshipGroup,
    pub position: Point,
}

/// Returns `true` iff at least [`MIN_IDENTIFIED_GANG_MEMBERS`] identified gang peds are
/// within [`GANG_SCENE_RADIUS_M`] of `scene`.
pub fn qualifies_as_gang_incident(scene: Point, nearby_peds: &[NearbyPed]) -> bool {
    let count = nearby_peds
        .iter()
        .filter(|p| {
            p.group.is_identified_gang() && p.position.distance_to(scene) <= GANG_SCENE_RADIUS_M
        })
        .count();
    count >= MIN_IDENTIFIED_GANG_MEMBERS
}
