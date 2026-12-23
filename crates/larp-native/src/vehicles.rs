//! The vehicles around the player, from the list the game keeps for them.
//!
//! `GET_CLOSEST_VEHICLE` looks at who sits in each vehicle in range, and crashes the game when
//! one of them is not fully there (1.0.2.1, 0x144BEBB60). So it is not for looking around with.

use crate::native::{hashes, EntityHandle, NativeRegistry, NativeValue};
use crate::peds::handles_in;
use crate::tick::GameContext;

/// How far the list reaches when it is not full.
const REACH_M: f32 = 45.0;
/// The most the list holds: the nearest ones. Never seen longer, and 24 again and again.
const MAY_BE_FULL: usize = 24;

#[derive(Debug, Clone, Default)]
pub struct NearbyVehicles {
    all: Vec<(EntityHandle, [f32; 3])>,
    around: [f32; 3],
    reach: f32,
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl NearbyVehicles {
    pub fn find(ctx: GameContext, registry: &NativeRegistry) -> Self {
        let position = |of: EntityHandle| {
            match ctx.call(registry, hashes::GET_ENTITY_COORDS, &[NativeValue::Handle(of), NativeValue::Bool(true)]) {
                Ok(NativeValue::Vec3(at)) if at.iter().all(|v| v.is_finite()) => Some(at),
                _ => None,
            }
        };
        let Ok(NativeValue::Handle(ped)) = ctx.call(registry, hashes::PLAYER_PED_ID, &[]) else {
            return Self::default();
        };
        let Some(around) = position(ped) else {
            return Self::default();
        };
        let mut array: usize = 0;
        let called = ctx.call(
            registry,
            hashes::GET_PED_NEARBY_VEHICLES,
            &[NativeValue::Handle(ped), NativeValue::U64(&raw mut array as u64)],
        );
        // SAFETY: the native wrote `array` through the pointer above.
        let array = unsafe { std::ptr::read_volatile(&raw const array) };
        let handles = called.ok().and_then(|_| handles_in(array));
        handles.map_or_else(Self::default, |handles| {
            Self::new(around, handles.into_iter().filter_map(|veh| Some((veh, position(veh)?))).collect())
        })
    }

    pub(crate) fn new(around: [f32; 3], all: Vec<(EntityHandle, [f32; 3])>) -> Self {
        let farthest = all.iter().map(|v| distance(v.1, around)).fold(0.0, f32::max);
        let reach = if all.len() >= MAY_BE_FULL { farthest.min(REACH_M) } else { REACH_M };
        Self { all, around, reach }
    }

    /// Every vehicle there is, by position only: it vouches for anywhere.
    pub(crate) fn everywhere(positions: Vec<[f32; 3]>) -> Self {
        let all = positions.into_iter().map(|at| (EntityHandle([0; 2]), at)).collect();
        Self { all, around: [0.0; 3], reach: f32::INFINITY }
    }

    pub fn all(&self) -> &[(EntityHandle, [f32; 3])] {
        &self.all
    }

    /// Whether a vehicle is within `radius` of `pos`, or `None` where the list does not reach.
    pub fn is_near(&self, pos: [f32; 3], radius: f32) -> Option<bool> {
        let found = self.all.iter().any(|(_, at)| distance(*at, pos) <= radius && (at[2] - pos[2]).abs() <= 4.0);
        (found || distance(pos, self.around) + radius <= self.reach).then_some(found)
    }

    /// Whether a vehicle is in the way of one that stands at `pos`, `half_length` to either end: in
    /// its place or right before or behind it, but not in the next space beside it. `None` where the
    /// list does not reach.
    pub(crate) fn is_in_way(&self, pos: [f32; 3], heading_rad: f32, half_length: f32) -> Option<bool> {
        const HALF_WIDTH_M: f32 = 1.9;
        /// From the middle of a car to about its end.
        const HALF_OTHER_M: f32 = 2.0;
        let (sin, cos) = heading_rad.sin_cos();
        let found = self.all.iter().any(|(_, at)| {
            let (dx, dy) = (at[0] - pos[0], at[1] - pos[1]);
            let (aside, along) = (dx * cos + dy * sin, dy * cos - dx * sin);
            aside.abs() < HALF_WIDTH_M && along.abs() < half_length + HALF_OTHER_M && (at[2] - pos[2]).abs() <= 4.0
        });
        (found || distance(pos, self.around) + half_length + HALF_OTHER_M <= self.reach).then_some(found)
    }

    /// Those within `radius` of `pos`, or `None` where the list does not reach.
    pub fn within(&self, pos: [f32; 3], radius: f32) -> Option<impl Iterator<Item = EntityHandle> + '_> {
        self.is_near(pos, radius)?;
        Some(self.all.iter().filter(move |v| distance(v.1, pos) <= radius).map(|v| v.0))
    }

    /// The one closest to the player, within `radius`.
    pub fn closest(&self, radius: f32) -> Option<EntityHandle> {
        let away = |v: &(EntityHandle, [f32; 3])| distance(v.1, self.around);
        self.all.iter().filter(|v| away(v) <= radius).min_by(|a, b| away(a).total_cmp(&away(b))).map(|v| v.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(count: u8) -> NearbyVehicles {
        let all = (0..count).map(|i| (EntityHandle([u64::from(i) + 1, 1]), [f32::from(i) * 2.0 + 2.0, 0.0, 0.0]));
        NearbyVehicles::new([0.0; 3], all.collect())
    }

    #[test]
    fn it_only_vouches_for_as_far_as_it_reaches() {
        let some = row(3);
        assert_eq!(some.is_near([4.0, 1.0, 0.0], 1.5), Some(true));
        assert_eq!(some.is_near([20.0, 0.0, 0.0], 2.0), Some(false));
        assert_eq!(some.is_near([44.0, 0.0, 0.0], 2.0), None);
        assert_eq!(some.closest(3.0), Some(EntityHandle([1, 1])));
        assert_eq!(some.closest(1.0), None);
        // A full list ends at its farthest vehicle, here 25 m away.
        let full = (0..24u8).map(|i| (EntityHandle([u64::from(i) + 1, 1]), [f32::from(i) + 2.0, 0.0, 0.0]));
        let full = NearbyVehicles::new([0.0; 3], full.collect());
        assert_eq!(full.is_near([0.0, 26.0, 0.0], 2.0), None);
        assert_eq!(full.is_near([0.0, 20.0, 0.0], 2.0), Some(false));
        // 18 cars, as at Taco Bomb on 23 Dec, are all there are.
        assert_eq!(row(18).is_near([0.0, 40.0, 0.0], 2.0), Some(false));
        let everywhere = NearbyVehicles::everywhere(vec![[900.0, 0.0, 0.0]]);
        assert_eq!(everywhere.is_near([901.0, 0.0, 0.0], 2.0), Some(true));
        assert_eq!(everywhere.is_near([400.0, 0.0, 0.0], 2.0), Some(false));
        // No list at all vouches for nothing.
        assert_eq!(NearbyVehicles::default().is_near([0.0; 3], 1.0), None);
    }
}
