use larp_career_garage::pay::Pay;

#[test]
fn pay_calculates_tip_late_penalty_level_bonus_and_multiplier_bounds() {
    // Level 1, 1.0x, on time (+10% tip): 1000 -> 1100
    assert_eq!(Pay::for_completion(1_000, 1, true, 1.0), 1_100);
    // Level 1, 1.0x, late (50%): 1000 -> 500
    assert_eq!(Pay::for_completion(1_000, 1, false, 1.0), 500);
    // Level 10 (+72%), 1.0x, on time (+10%): 1000 * 1.72 * 1.10 = 1892
    assert_eq!(Pay::for_completion(1_000, 10, true, 1.0), 1_892);
    // Level beyond 10 caps at level 10.
    assert_eq!(Pay::for_completion(1_000, 25, true, 1.0), 1_892);
    // Multiplier bounds 0.5..=10.0.
    assert_eq!(Pay::for_completion(1_000, 1, false, 0.1), 250); // clamped to 0.5x
    assert_eq!(Pay::for_completion(1_000, 1, false, 99.0), 5_000); // clamped to 10.0x
}
