//! Progression systems: waves, experience, scenarios, stages, in-run upgrades, and hangar shop.

pub mod experience;
pub mod scenarios;
pub mod shop;
pub mod upgrades;
pub mod waves;

pub use experience::{
    combo_xp_multiplier, next_level_xp, scaled_shard_pickup, xp_threshold_for_level, Gem,
    INITIAL_LEVEL_XP,
};
pub use scenarios::{
    final_campaign_wave, scenario_by_id, stage_by_level, stage_number_for_wave, ScenarioSpec,
    StageSpec, SCENARIOS, STAGES, WAVES_PER_STAGE,
};
pub use shop::{max_level_for_id, SHOP_ITEMS};
#[cfg(test)]
pub use upgrades::{available_evolutions, EVOLUTION_REQ_LVL};
pub use upgrades::{roll_three_upgrades_for_player, UpgradeCard, ALL_UPGRADES};
pub use waves::{
    boss_count_for_wave, event_for_wave, wave_hp_scale, wave_spawn_rate, DifficultySpec,
    EndlessMultipliers, WaveEvent, DIFFICULTIES, WAVE_DURATION,
};
