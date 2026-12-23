//! Whether a place has an inside to walk into, found out from the game for any place.

/// How far from its spot on the map a place's inside is looked for. Taco Bomb's is 17 m off.
pub const LOOK_WITHIN_M: f32 = 20.0;
const STEP_M: f32 = 4.0;
/// Asked at this height, for the floor to be below.
const ABOVE_M: f32 = 1.0;
/// Insides are loaded as the player comes closer: nothing is made of finding none before this.
pub const SURE_WITHIN_M: f32 = 30.0;
const SURE_AFTER_MS: i32 = 1_500;
pub const LOOK_EVERY_MS: i32 = 500;

/// Where to ask the game for an inside around `place`, the nearest first: that is its own.
pub fn points_around(place: [f32; 3]) -> impl Iterator<Item = [f32; 3]> {
    let steps = (LOOK_WITHIN_M / STEP_M) as i32;
    let mut points: Vec<_> = (-steps..=steps)
        .flat_map(|x| (-steps..=steps).map(move |y| (x as f32 * STEP_M, y as f32 * STEP_M)))
        .filter(|(dx, dy)| dx.hypot(*dy) <= LOOK_WITHIN_M)
        .collect();
    points.sort_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1)));
    points.into_iter().map(move |(dx, dy)| [place[0] + dx, place[1] + dy, place[2] + ABOVE_M])
}

/// Since when something has been so at every look.
#[derive(Debug, Default)]
struct HeldSince {
    since_ms: Option<i32>,
    looked_ms: Option<i32>,
}

impl HeldSince {
    /// Whether it `is_so` now and has been long enough to be sure. Starts over after a break.
    fn is_sure(&mut self, is_so: bool, now_ms: i32) -> bool {
        const BREAK_MS: i32 = 2 * LOOK_EVERY_MS;
        let is_break = self.looked_ms.replace(now_ms).is_some_and(|at| now_ms.saturating_sub(at) > BREAK_MS);
        if !is_so || is_break {
            self.since_ms = None;
        }
        is_so && now_ms.saturating_sub(*self.since_ms.get_or_insert(now_ms)) >= SURE_AFTER_MS
    }
}

/// Watches a place while the player comes closer, until it is sure to have no inside.
#[derive(Debug, Default)]
pub struct InsideWatch(HeldSince);

impl InsideWatch {
    /// Takes in whether an inside was `found` (None if the game could not be asked) with the player
    /// `away` metres off. True once there is sure to be none.
    pub fn is_outdoors(&mut self, found: Option<bool>, away: f32, now_ms: i32) -> bool {
        self.0.is_sure(found == Some(false) && away <= SURE_WITHIN_M, now_ms)
    }
}

/// How far from a door to ask what is on either side of it.
const BESIDE_DOOR_M: f32 = 1.5;
const SIDES: usize = 8;
/// What the game answers for the inside at a point out of doors.
pub const OUTDOORS: i32 = 0;

/// All around a door, as which way it faces depends on the door.
pub fn points_beside(door: [f32; 3]) -> [[f32; 3]; SIDES] {
    std::array::from_fn(|i| {
        let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
        [door[0] + cos * BESIDE_DOOR_M, door[1] + sin * BESIDE_DOOR_M, door[2] + 0.5]
    })
}

/// A door between a place's inside and the open air.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WayIn {
    pub is_locked: bool,
    /// Before it, out of doors.
    pub outside: [f32; 3],
}

impl WayIn {
    /// Whether the door at `door` is one, by the inside at each of `points_beside` it, where `inside`
    /// is that of the place.
    pub fn from_sides(door: [f32; 3], is_locked: bool, sides: &[([f32; 3], i32)], inside: i32) -> Option<Self> {
        let open: Vec<_> = sides.iter().filter(|side| side.1 == OUTDOORS).map(|side| side.0).collect();
        if open.is_empty() || !sides.iter().any(|side| side.1 == inside) {
            return None;
        }
        // The middle of the outer side, as far out as the points.
        let (dx, dy) = open.iter().fold((0.0, 0.0), |sum, at| (sum.0 + at[0] - door[0], sum.1 + at[1] - door[1]));
        let length = f32::hypot(dx, dy);
        let outside = if length < 0.1 {
            open[0]
        } else {
            [door[0] + dx / length * BESIDE_DOOR_M, door[1] + dy / length * BESIDE_DOOR_M, door[2]]
        };
        Some(Self { is_locked, outside })
    }
}

/// Watches the ways into a place, until it is sure to be shut.
#[derive(Debug, Default)]
pub struct ShutWatch(HeldSince);

impl ShutWatch {
    /// Takes in the `ways` into `place`, or None if the game could not tell them all. Once every one
    /// has been locked for a while: where to stand before the nearest that is not up on a roof.
    pub fn before_door(&mut self, ways: Option<&[WayIn]>, place: [f32; 3], now_ms: i32) -> Option<[f32; 3]> {
        const ON_LEVEL_M: f32 = 3.0;
        let ways = ways.unwrap_or_default();
        let off = |way: &WayIn| (way.outside[0] - place[0]).hypot(way.outside[1] - place[1]);
        let nearest = ways
            .iter()
            .filter(|way| (way.outside[2] - place[2]).abs() <= ON_LEVEL_M)
            .min_by(|a, b| off(a).total_cmp(&off(b)));
        let is_shut = nearest.is_some() && ways.iter().all(|way| way.is_locked);
        self.0.is_sure(is_shut, now_ms).then_some(nearest?.outside)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCKED: WayIn = WayIn { is_locked: true, outside: [5.0, 0.0, 0.0] };

    #[test]
    fn a_way_in_has_the_place_on_one_side_and_the_open_air_on_the_other() {
        // The inside is to the west.
        let door = [10.0, 20.0, 5.0];
        let with = |inside: fn([f32; 3]) -> i32| points_beside(door).map(|at| (at, inside(at)));
        let sides = with(|at| if at[0] < 10.1 { 7 } else { OUTDOORS });
        let way = WayIn::from_sides(door, true, &sides, 7).unwrap();
        assert!(way.is_locked && way.outside[0] > 11.0 && (way.outside[1] - 20.0).abs() < 0.1, "{way:?}");
        assert_eq!(WayIn::from_sides(door, true, &sides, 8), None, "of another place");
        assert_eq!(WayIn::from_sides(door, true, &with(|_| 7), 7), None, "between two rooms");
        assert_eq!(WayIn::from_sides(door, true, &with(|_| OUTDOORS), 7), None, "a gate");
    }

    #[test]
    fn a_place_is_shut_once_every_way_in_has_been_locked_for_a_while() {
        let mut watch = ShutWatch::default();
        let back = WayIn { is_locked: true, outside: [0.0, 9.0, 0.0] };
        let roof = WayIn { is_locked: true, outside: [1.0, 0.0, 6.0] };
        let mut at = |now_ms| watch.before_door(Some(&[back, roof, LOCKED]), [0.0; 3], now_ms);
        assert_eq!((at(0), at(500), at(1_000)), (None, None, None), "may still be loading");
        assert_eq!(at(1_500), Some(LOCKED.outside), "the nearest door, not that on the roof");
    }

    #[test]
    fn a_place_seen_shut_before_is_looked_at_anew_when_the_player_comes_back() {
        let mut watch = ShutWatch::default();
        assert_eq!(watch.before_door(Some(&[LOCKED]), [0.0; 3], 0), None);
        assert_eq!(watch.before_door(Some(&[LOCKED]), [0.0; 3], 60_000), None);
        assert_eq!(watch.before_door(Some(&[LOCKED]), [0.0; 3], 60_500), None);
    }

    #[test]
    fn a_place_with_an_open_door_or_none_known_is_never_taken_for_shut() {
        let open = WayIn { is_locked: false, ..LOCKED };
        let open_upstairs = WayIn { is_locked: false, outside: [1.0, 0.0, 6.0] };
        let roof_only = WayIn { is_locked: true, ..open_upstairs };
        for ways in [Some(&[LOCKED, open][..]), Some(&[LOCKED, open_upstairs]), Some(&[roof_only]), Some(&[]), None] {
            let mut watch = ShutWatch::default();
            for now_ms in (0..10_000).step_by(500) {
                assert_eq!(watch.before_door(ways, [0.0; 3], now_ms), None, "{ways:?}");
            }
            assert_eq!(watch.before_door(Some(&[LOCKED]), [0.0; 3], 10_000), None, "starts over");
        }
    }

    #[test]
    fn the_inside_of_a_place_is_looked_for_well_around_its_spot() {
        // Taco Bomb: its spot, and where the player was first inside it.
        let (spot, inside) = ([-5248.1, 3513.3, 65.2], [-5262.3_f32, 3521.8]);
        let nearest = points_around(spot).map(|at| (at[0] - inside[0]).hypot(at[1] - inside[1])).fold(f32::MAX, f32::min);
        assert!(nearest < STEP_M, "{nearest}");
        assert!(points_around(spot).count() < 100, "cheap enough to ask");
        assert_eq!(points_around(spot).next().unwrap()[..2], spot[..2], "its own inside, not that next door");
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
