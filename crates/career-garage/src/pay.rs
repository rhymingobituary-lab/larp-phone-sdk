//! Job pay math: +10% on-time tip, 50% late pay, +8%/level through level 10, 0.5x–10.0x multiplier.

pub const MIN_PAY_MULTIPLIER: f64 = 0.5;
pub const MAX_PAY_MULTIPLIER: f64 = 10.0;
pub const MAX_JOB_LEVEL: u8 = 10;
pub const ROUNDS_PER_LEVEL: u32 = 5;

pub struct Pay;

impl Pay {
    /// Clamps a user-configured pay multiplier to the documented `0.5..=10.0` range.
    pub fn clamp_multiplier(multiplier: f64) -> f64 {
        if !multiplier.is_finite() {
            return 1.0;
        }
        multiplier.clamp(MIN_PAY_MULTIPLIER, MAX_PAY_MULTIPLIER)
    }

    /// Computes final payout for one job completion:
    /// - Level bonus: `+8%` per level above 1 (up to level 10 -> `+72%`).
    /// - Timing: on-time adds `+10%` tip (`x1.10`); late halves pay (`x0.50`).
    /// - Multiplier: clamped to `0.5..=10.0`.
    pub fn for_completion(base: u64, level: u8, on_time: bool, multiplier: f64) -> u64 {
        let clamped_lvl = level.clamp(1, MAX_JOB_LEVEL);
        let level_factor = 1.0 + f64::from(clamped_lvl - 1) * 0.08;
        let timing_factor = if on_time { 1.10 } else { 0.50 };
        let mult = Self::clamp_multiplier(multiplier);
        ((base as f64) * level_factor * timing_factor * mult).round().max(1.0) as u64
    }

    /// The pay for a whole shift: each stop at [`Self::for_completion`]'s rate.
    pub fn for_shift(base: u64, level: u8, on_time: u32, late: u32, multiplier: f64) -> u64 {
        u64::from(on_time) * Self::for_completion(base, level, true, multiplier)
            + u64::from(late) * Self::for_completion(base, level, false, multiplier)
    }
}
