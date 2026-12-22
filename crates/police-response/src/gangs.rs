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
    /// Recognised by ped model rather than by territory.
    GangByModel,
    Unknown,
}

/// Models of known gang members in GTA VI 1.0.2.1, from Police Response Time by viper-mods
/// (GPL-3.0-or-later).
pub const GANG_PED_MODELS: [u64; 6] = [
    0xB71C_A950_F8EA_DFE5, // g_m_m_polillanegra_00
    0x99AA_B817_C549_B47E,
    0x724A_BB11_BF7F_968F, // g_m_m_cashcity_00
    0xC678_1EFA_67D2_DAE7, // g_m_m_kingfishers_00
    0xF409_F72C_EE49_EDE6, // g_m_m_finalchapter_00
    0xBC9F_F63E_CE77_DB3C, // g_m_m_koltandassoc_00
];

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
                | Self::GangByModel
        )
    }

    pub fn from_ped_model(model_hash: u64) -> Self {
        if GANG_PED_MODELS.contains(&model_hash) {
            Self::GangByModel
        } else {
            Self::Unknown
        }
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
