//! Whether a place has an inside to walk into, found out from the game for any place.

/// How far from its spot on the map a place's inside is looked for. Taco Bomb's is 17 m off.
const LOOK_WITHIN_M: f32 = 20.0;
const STEP_M: f32 = 4.0;
/// Asked at this height, for the floor to be below.
const ABOVE_M: f32 = 1.0;
/// Insides are loaded as the player comes closer: nothing is made of finding none before this.
const SURE_WITHIN_M: f32 = 30.0;
const SURE_AFTER_MS: i32 = 1_500;
pub const LOOK_EVERY_MS: i32 = 500;

/// Where to ask the game for an inside around `place`.
pub fn points_around(place: [f32; 3]) -> impl Iterator<Item = [f32; 3]> {
    let steps = (LOOK_WITHIN_M / STEP_M) as i32;
    (-steps..=steps).flat_map(move |x| (-steps..=steps).map(move |y| (x as f32 * STEP_M, y as f32 * STEP_M)))
        .filter(|(dx, dy)| dx.hypot(*dy) <= LOOK_WITHIN_M)
        .map(move |(dx, dy)| [place[0] + dx, place[1] + dy, place[2] + ABOVE_M])
}

/// Watches a place while the player comes closer, until it is sure to have no inside.
#[derive(Debug, Default)]
pub struct InsideWatch {
    none_since_ms: Option<i32>,
}

impl InsideWatch {
    /// Takes in whether an inside was `found` (None if the game could not be asked) with the player
    /// `away` metres off. True once there is sure to be none.
    pub fn is_outdoors(&mut self, found: Option<bool>, away: f32, now_ms: i32) -> bool {
        if found != Some(false) || away > SURE_WITHIN_M {
            self.none_since_ms = None;
            return false;
        }
        now_ms.saturating_sub(*self.none_since_ms.get_or_insert(now_ms)) >= SURE_AFTER_MS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inside_of_a_place_is_looked_for_well_around_its_spot() {
        // Taco Bomb: its spot, and where the player was first inside it.
        let (spot, inside) = ([-5248.1, 3513.3, 65.2], [-5262.3_f32, 3521.8]);
        let nearest = points_around(spot).map(|at| (at[0] - inside[0]).hypot(at[1] - inside[1])).fold(f32::MAX, f32::min);
        assert!(nearest < STEP_M, "{nearest}");
        assert!(points_around(spot).count() < 100, "cheap enough to ask");
    }

    #[test]
    fn a_place_is_outdoors_only_when_no_inside_turns_up_close_by_for_a_while() {
        let mut watch = InsideWatch::default();
        assert!(!watch.is_outdoors(Some(false), 45.0, 0), "too far to tell");
        assert!(!watch.is_outdoors(Some(false), 25.0, 5_000), "may still be loading");
        assert!(!watch.is_outdoors(Some(false), 20.0, 6_000));
        assert!(watch.is_outdoors(Some(false), 15.0, 6_500));
    }

    #[test]
    fn an_inside_or_no_answer_is_never_taken_for_outdoors() {
        let mut watch = InsideWatch::default();
        for now_ms in (0..10_000).step_by(500) {
            assert!(!watch.is_outdoors(Some(true), 10.0, now_ms));
            assert!(!watch.is_outdoors(None, 10.0, now_ms));
        }
        assert!(!watch.is_outdoors(Some(false), 10.0, 10_000), "starts over");
    }
}
