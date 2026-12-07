//! Player subsystem: hull specs, combat stats, movement, aiming/weapons, and abilities.

pub mod abilities;
pub mod movement;
pub mod stats;
pub mod weapons;

pub use abilities::try_trigger_dash;
pub use movement::update_player_movement;
#[cfg(test)]
pub use stats::EVO_HYPER_PLASMA;
pub use stats::{ship_by_id, PlayerState, ShipSpec, EVO_EMP_SINGULARITY, EVO_ORBITAL_STORM, SHIPS};
pub use weapons::{update_aim, update_primary_weapon};
