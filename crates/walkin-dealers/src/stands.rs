//! Walk-in showroom display-vehicle scanning that excludes traffic and moving cars.

use crate::catalog::{DealerCatalog, DealerLocation, ModelOffer, Point};

/// Maximum speed (m/s) allowed for a stationary showroom display vehicle.
pub const MAX_DISPLAY_SPEED_MPS: f32 = 0.25;

/// Maximum distance (m) from the player to a display car to trigger a walk-in stand prompt.
pub const STAND_INTERACT_RADIUS_M: f32 = 4.5;

/// Live vehicle observed near a dealership during a script tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ObservedVehicle {
    pub handle: i32,
    pub model_hash: u64,
    pub position: Point,
    pub speed_mps: f32,
    pub has_driver: bool,
}

/// Resolved stationary display car that the player is standing beside.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelectedStandCar {
    pub handle: i32,
    pub offer: ModelOffer,
    pub distance_to_player_m: f32,
}

/// Pure showroom display-vehicle selector.
pub struct StandScan;

impl StandScan {
    /// Selects the intended stationary showroom display car closest to `player_pos`.
    ///
    /// Rejects vehicles that:
    /// - are outside `dealer.showroom_radius_m`,
    /// - are moving (`speed_mps > MAX_DISPLAY_SPEED_MPS`) or occupied by a driver,
    /// - are farther than [`STAND_INTERACT_RADIUS_M`] from the player, or
    /// - are not present in `catalog`.
    pub fn select(
        catalog: &DealerCatalog,
        dealer: &DealerLocation,
        player_pos: Point,
        observed: &[ObservedVehicle],
    ) -> Option<SelectedStandCar> {
        let mut best: Option<SelectedStandCar> = None;

        for veh in observed {
            if veh.has_driver || veh.speed_mps > MAX_DISPLAY_SPEED_MPS {
                continue;
            }
            if veh.position.distance_to(dealer.center) > dealer.showroom_radius_m {
                continue;
            }
            let dist_player = veh.position.distance_to(player_pos);
            if dist_player > STAND_INTERACT_RADIUS_M {
                continue;
            }
            let Some(offer) = catalog.offer_by_hash(veh.model_hash) else {
                continue;
            };
            let candidate = SelectedStandCar {
                handle: veh.handle,
                offer,
                distance_to_player_m: dist_player,
            };
            best = match best {
                None => Some(candidate),
                Some(prev) => {
                    let closer = candidate.distance_to_player_m < prev.distance_to_player_m
                        || ((candidate.distance_to_player_m - prev.distance_to_player_m).abs()
                            < 1e-4
                            && candidate.handle < prev.handle);
                    if closer { Some(candidate) } else { Some(prev) }
                }
            };
        }

        best
    }
}
