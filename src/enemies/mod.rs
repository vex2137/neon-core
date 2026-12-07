//! Enemy subsystem: archetype types, spawning/scaling, and AI/boss phases.

pub mod ai;
pub mod spawning;
pub mod types;

pub use ai::update_enemies_ai;
#[cfg(test)]
pub use spawning::roll_wave_enemy_kind;
pub use spawning::{compute_spawn_position, create_enemy, roll_wave_enemy_kind_themed};
pub use types::{Enemy, EnemyKind, WARDEN_AURA_RADIUS};
