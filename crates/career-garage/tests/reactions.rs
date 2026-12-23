use larp_career_garage::reactions::{line_name, CrashWatch};

/// Drives at the given speeds, one frame of 33 ms each, and gives the crashes.
fn crashes(speeds: impl IntoIterator<Item = f32>) -> Vec<(f32, f32)> {
    let mut watch = CrashWatch::default();
    speeds.into_iter().enumerate().filter_map(|(i, speed)| watch.step(speed, i as i32 * 33)).collect()
}

#[test]
fn hitting_something_is_a_crash_and_braking_hard_is_not() {
    let steady = [20.0; 10];
    assert_eq!(crashes(steady.into_iter().chain([8.0, 7.0, 6.5])), [(20.0, 8.0)], "told once");
    // Over 10 m/s lost each second, as in an emergency stop.
    assert_eq!(crashes((0..60).map(|i| (20.0 - i as f32 * 0.35).max(0.0))), []);
    assert_eq!(crashes([0.0, 6.0, 12.0, 18.0]), [], "speeding up");
}

#[test]
fn two_crashes_apart_are_two_and_a_pause_in_the_game_is_none() {
    let mut watch = CrashWatch::default();
    assert_eq!(watch.step(15.0, 0), None);
    assert!(watch.step(2.0, 33).is_some());
    assert_eq!(watch.step(15.0, 5_000), None);
    assert!(watch.step(1.0, 5_033).is_some());
    assert_eq!(watch.step(20.0, 9_000), None);
    assert_eq!(watch.step(0.0, 60_000), None, "nothing is known of the time between");
}

#[test]
fn lines_are_named_by_the_hash_the_game_gives() {
    // GENERIC_HI, as any table of the last game's hashes has it.
    assert_eq!(line_name(larp_hash("generic_hi")), Some("GENERIC_HI"));
    assert_eq!(line_name(1), None);
}

fn larp_hash(name: &str) -> u32 {
    let mut h = 0u32;
    for b in name.bytes() {
        h = h.wrapping_add(u32::from(b));
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}
