//! Experience gems, combo XP multiplier, and next-level threshold scaling.

use macroquad::math::Vec2;

#[derive(Clone, Copy, Debug)]
pub struct Gem {
    pub pos: Vec2,
    pub xp: f32,
    pub shard: u32,
}

/// Base XP threshold for Level 1 -> Level 2 for steady, meaningful upgrade pacing.
pub const INITIAL_LEVEL_XP: f32 = 45.0;

/// Combo XP multiplier: `+2.5%` per kill in chain, capped at `2.0x`.
#[inline]
pub fn combo_xp_multiplier(combo: u32) -> f32 {
    1.0 + (combo as f32 * 0.025).min(1.0)
}

/// Hybrid polynomial-exponential XP curve for advancing from `level` to `level + 1`.
///
/// Tuned so combat flows cleanly without frequent level-up pauses (~1–1.5 upgrades per wave early,
/// ramping smoothly through mid/late waves so each upgrade feels weighty and impactful).
#[inline]
pub fn xp_threshold_for_level(level: u32) -> f32 {
    let l = level.max(1).saturating_sub(1) as f32;
    let linear_step = 36.0_f32;
    let curve_factor = 22.0_f32;
    let poly = INITIAL_LEVEL_XP + l * linear_step + l.powf(1.80) * curve_factor;
    let exp_tail = if l > 4.0 {
        1.09_f32.powf((l - 4.0).min(40.0))
    } else {
        1.0
    };
    (poly * exp_tail).floor()
}

/// Computes next level XP requirement for `new_level` (alias for `xp_threshold_for_level`).
#[inline]
pub fn next_level_xp(new_level: u32) -> f32 {
    xp_threshold_for_level(new_level)
}

/// Computes shards awarded from a shard gem with greed/difficulty multiplier.
#[inline]
pub fn scaled_shard_pickup(base_shard: u32, greed_mult: f32) -> u32 {
    if base_shard == 0 {
        return 0;
    }
    let mult = if greed_mult.is_finite() && greed_mult > 0.0 {
        greed_mult
    } else {
        1.0
    };
    ((base_shard as f32 * mult).round() as u32).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combo_multiplier_scales_and_caps_at_2x() {
        assert!((combo_xp_multiplier(0) - 1.0).abs() < 1e-5);
        assert!((combo_xp_multiplier(20) - 1.5).abs() < 1e-5);
        assert!((combo_xp_multiplier(40) - 2.0).abs() < 1e-5);
        assert!((combo_xp_multiplier(500) - 2.0).abs() < 1e-5);
    }

    #[test]
    fn next_level_xp_follows_hybrid_curve() {
        assert_eq!(xp_threshold_for_level(1), 45.0);
        assert_eq!(xp_threshold_for_level(2), 103.0);
        assert_eq!(xp_threshold_for_level(3), 193.0);
        assert_eq!(xp_threshold_for_level(4), 311.0);
        assert_eq!(xp_threshold_for_level(5), 455.0);
        assert_eq!(next_level_xp(0), 45.0);
        // Mid/late game scales steadily to keep combat uninterrupted
        assert!(xp_threshold_for_level(10) > 2000.0);
        assert!(xp_threshold_for_level(15) > 7000.0);
        assert!(xp_threshold_for_level(20) > 18000.0);
    }

    #[test]
    fn scaled_shard_pickup_preserves_minimum_one_for_nonzero() {
        assert_eq!(scaled_shard_pickup(0, 2.5), 0);
        assert_eq!(scaled_shard_pickup(1, 0.2), 1);
        assert_eq!(scaled_shard_pickup(3, 1.6), 5);
    }
}
