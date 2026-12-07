//! Player hull specifications (`SHIPS`) and per-run player combat/physics state.

use crate::persistence::MetaSave;
use crate::progression::{DifficultySpec, ScenarioSpec};
use macroquad::color::Color;
use macroquad::math::Vec2;

#[derive(Clone, Copy, Debug)]
pub struct ShipSpec {
    pub id: u32,
    pub name: &'static str,
    pub short_name: &'static str,
    pub perk: &'static str,
    pub cost: u32,
    pub rgb: [u8; 3],
}

impl ShipSpec {
    #[inline]
    pub fn color(self) -> Color {
        Color::from_rgba(self.rgb[0], self.rgb[1], self.rgb[2], 255)
    }

    #[inline]
    pub fn color_a(self, a: u8) -> Color {
        Color::from_rgba(self.rgb[0], self.rgb[1], self.rgb[2], a)
    }
}

/// Evolution bitmask flags on `PlayerState::evolutions_mask`.
pub const EVO_HYPER_PLASMA: u8 = 1 << 0;
pub const EVO_ORBITAL_STORM: u8 = 1 << 1;
pub const EVO_EMP_SINGULARITY: u8 = 1 << 2;

pub const SHIPS: [ShipSpec; 5] = [
    ShipSpec {
        id: 0,
        name: "INTERCEPTOR",
        short_name: "INTERCEPTOR",
        perk: "Zbalansowane statystyki bojowe",
        cost: 0,
        rgb: [5, 217, 232],
    },
    ShipSpec {
        id: 1,
        name: "VIPER MK-II",
        short_name: "VIPER",
        perk: "+22% Spd, +28% ROF, +1 Salwa, -15% HP",
        cost: 1500,
        rgb: [5, 255, 161],
    },
    ShipSpec {
        id: 2,
        name: "TITAN DREADNOUGHT",
        short_name: "TITAN",
        perk: "+70% HP, +60 Tarcza, Strzelba 4x Plazma",
        cost: 4500,
        rgb: [249, 200, 14],
    },
    ShipSpec {
        id: 3,
        name: "PHANTOM WRAITH",
        short_name: "PHANTOM",
        perk: "-32% Dash CD, +15% CRIT, Miny po Dashu",
        cost: 9000,
        rgb: [184, 41, 234],
    },
    ShipSpec {
        id: 4,
        name: "AEGIS BASTION",
        short_name: "AEGIS",
        perk: "+110 Tarcza + szybki regen, Przebijajace rykoszety",
        cost: 14000,
        rgb: [90, 200, 255],
    },
];

pub fn ship_by_id(id: u32) -> ShipSpec {
    SHIPS[(id as usize).min(SHIPS.len() - 1)]
}

#[derive(Clone, Copy, Debug)]
pub struct PlayerState {
    pub pos: Vec2,
    pub vel: Vec2,
    pub aim_angle: f32,
    pub thrust_accum: f32,

    pub dash_timer: f32,
    pub dash_duration: f32,
    pub dash_cd: f32,
    pub dash_max_cd: f32,
    pub dash_dir: Vec2,

    pub hp: f32,
    pub max_hp: f32,
    pub shield: f32,
    pub max_shield: f32,
    pub shield_delay: f32,
    pub hp_regen: f32,
    pub crit_chance: f32,
    pub greed_mult: f32,

    pub move_speed: f32,
    pub fire_cd: f32,
    pub fire_interval: f32,
    pub bullet_dmg: f32,
    pub bullet_count: i32,
    pub bullet_pierce: i32,
    pub bullet_spread: f32,
    pub magnet_radius: f32,

    pub orbit_count: i32,
    pub orbit_angle: f32,
    pub orbit_dmg: f32,
    pub tesla_lvl: i32,
    pub tesla_timer: f32,
    pub nova_lvl: i32,
    pub nova_timer: f32,
    pub overdrive_timer: f32,

    // v0.3.0 progression, ship traits & active abilities
    pub overdrive_charge: f32, // 0.0..=100.0; triggers manual Overdrive via RT/R1 or F
    pub manual_emp_cd: f32,    // cooldown for manual EMP/Supernova button (East/West or Q/E)
    pub bullet_bounces: u8,    // ricochet charges (AEGIS starts with 1)
    pub shield_regen_mult: f32,
    pub upgrade_lvls: [u8; 12],
    pub evolutions_mask: u8,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            pos: Vec2::ZERO,
            vel: Vec2::ZERO,
            aim_angle: 0.0,
            thrust_accum: 0.0,
            dash_timer: 0.0,
            dash_duration: 0.18,
            dash_cd: 0.0,
            dash_max_cd: 1.6,
            dash_dir: Vec2::X,
            hp: 100.0,
            max_hp: 100.0,
            shield: 0.0,
            max_shield: 0.0,
            shield_delay: 0.0,
            hp_regen: 0.0,
            crit_chance: 0.0,
            greed_mult: 1.0,
            move_speed: 275.0,
            fire_cd: 0.0,
            fire_interval: 0.21,
            bullet_dmg: 18.0,
            bullet_count: 1,
            bullet_pierce: 1,
            bullet_spread: 0.11,
            magnet_radius: 130.0,
            orbit_count: 0,
            orbit_angle: 0.0,
            orbit_dmg: 16.0,
            tesla_lvl: 0,
            tesla_timer: 0.0,
            nova_lvl: 0,
            nova_timer: 0.0,
            overdrive_timer: 0.0,
            overdrive_charge: 0.0,
            manual_emp_cd: 0.0,
            bullet_bounces: 0,
            shield_regen_mult: 1.0,
            upgrade_lvls: [0; 12],
            evolutions_mask: 0,
        }
    }
}

impl PlayerState {
    /// Computes starting player stats for a new run from permanent meta upgrades, ship, and difficulty.
    pub fn from_meta(meta: &MetaSave, diff: DifficultySpec) -> Self {
        let ship_id = meta.selected_ship;
        let prestige_dmg = 1.0 + meta.prestige_lvl as f32 * 0.10;
        let prestige_hp = 1.0 + meta.prestige_lvl as f32 * 0.08;
        let prestige_shards = 1.0 + meta.prestige_lvl as f32 * 0.10;

        let dash_duration = 0.18 + meta.dash_lvl as f32 * 0.015;
        let ship_dash_mult = if ship_id == 3 { 0.68 } else { 1.0 };
        let dash_max_cd = (1.6 * 0.88_f32.powi(meta.dash_lvl as i32) * ship_dash_mult).max(0.42);

        let ship_hp_mult = match ship_id {
            1 => 0.85,
            2 => 1.7,
            4 => 1.2,
            _ => 1.0,
        };
        let max_hp = ((100.0 + meta.hp_lvl as f32 * 30.0) * prestige_hp * ship_hp_mult).round();
        let ship_shield_bonus = match ship_id {
            2 => 60.0,
            4 => 110.0,
            _ => 0.0,
        };
        let max_shield = meta.shield_lvl as f32 * 35.0 + ship_shield_bonus;
        let shield_regen_mult = if ship_id == 4 { 1.6 } else { 1.0 };
        let hp_regen = meta.regen_lvl as f32 * 1.5;
        let crit_chance =
            (meta.crit_lvl as f32 * 0.08 + if ship_id == 3 { 0.15 } else { 0.0 }).min(0.90);
        let greed_mult = (1.0 + meta.greed_lvl as f32 * 0.20) * prestige_shards * diff.shard_mult;

        let ship_dmg_mult = match ship_id {
            2 => 1.35,
            4 => 1.18,
            _ => 1.0,
        };
        let bullet_dmg = 18.0 * (1.0 + meta.dmg_lvl as f32 * 0.15) * prestige_dmg * ship_dmg_mult;
        let ship_rof_mult = match ship_id {
            1 => 0.78,
            2 => 1.35,
            4 => 1.08,
            _ => 1.0,
        };
        let fire_interval = (0.21 * 0.91_f32.powi(meta.rate_lvl as i32) * ship_rof_mult).max(0.048);
        let ship_spd_mult = match ship_id {
            1 => 1.22,
            2 => 0.86,
            4 => 0.94,
            _ => 1.0,
        };
        let move_speed = 275.0 * (1.0 + meta.spd_lvl as f32 * 0.08) * ship_spd_mult;

        let ship_extra_bullets = match ship_id {
            1 => 1,
            2 => 3,
            _ => 0,
        };
        let bullet_count = 1 + meta.start_salvo_lvl as i32 + ship_extra_bullets;
        let ship_extra_pierce = if ship_id == 4 { 2 } else { 0 };
        let bullet_pierce = 1 + (meta.start_salvo_lvl / 2) as i32 + ship_extra_pierce;
        let bullet_bounces = if ship_id == 4 { 1 } else { 0 };
        let bullet_spread = match ship_id {
            2 => 0.165,
            4 => 0.08,
            _ => 0.11,
        };
        let magnet_radius = 130.0 * (1.0 + meta.mag_lvl as f32 * 0.35);

        let orbit_count = meta.drone_lvl as i32;
        let orbit_dmg = 16.0 + meta.drone_lvl as f32 * 4.0;
        let nova_lvl = meta.supernova_lvl.div_ceil(2) as i32;
        let tesla_lvl = (meta.supernova_lvl / 2) as i32;

        Self {
            pos: Vec2::ZERO,
            vel: Vec2::ZERO,
            aim_angle: 0.0,
            thrust_accum: 0.0,
            dash_timer: 0.0,
            dash_duration,
            dash_cd: 0.0,
            dash_max_cd,
            dash_dir: Vec2::X,
            hp: max_hp,
            max_hp,
            shield: max_shield,
            max_shield,
            shield_delay: 0.0,
            hp_regen,
            crit_chance,
            greed_mult,
            move_speed,
            fire_cd: 0.0,
            fire_interval,
            bullet_dmg,
            bullet_count,
            bullet_pierce,
            bullet_spread,
            magnet_radius,
            orbit_count,
            orbit_angle: 0.0,
            orbit_dmg,
            tesla_lvl,
            tesla_timer: 1.0,
            nova_lvl,
            nova_timer: 1.6,
            overdrive_timer: 0.0,
            overdrive_charge: 0.0,
            manual_emp_cd: 0.0,
            bullet_bounces,
            shield_regen_mult,
            upgrade_lvls: [0; 12],
            evolutions_mask: 0,
        }
    }

    #[inline]
    pub fn has_evolution(&self, evo_bit: u8) -> bool {
        (self.evolutions_mask & evo_bit) != 0
    }

    /// Applies Brotato-style pre-run Scenario mutators onto starting player stats.
    pub fn apply_scenario(&mut self, sc: ScenarioSpec) {
        self.bullet_dmg = (self.bullet_dmg * sc.player_dmg_mult).clamp(1.0, 1_000_000.0);
        self.crit_chance = (self.crit_chance + sc.player_crit_bonus).clamp(0.0, 0.95);
        self.max_hp = (self.max_hp * sc.player_hp_mult).round().max(25.0);
        self.hp = self.max_hp;
        self.fire_interval = (self.fire_interval * sc.player_fire_interval_mult).max(0.045);
        if sc.player_shield_mult != 1.0 || sc.player_flat_shield > 0.0 {
            self.max_shield =
                ((self.max_shield + sc.player_flat_shield) * sc.player_shield_mult).round();
            self.shield = self.max_shield;
        }
        self.shield_regen_mult = (self.shield_regen_mult * sc.player_shield_regen_mult).min(4.0);
        self.greed_mult *= sc.shard_mult;
    }

    /// Applies an in-run level-up upgrade card (`0..=11` base, `12..=14` evolved synergies).
    pub fn apply_upgrade(&mut self, id: u8) {
        if (id as usize) < self.upgrade_lvls.len() {
            let slot = &mut self.upgrade_lvls[id as usize];
            *slot = slot.saturating_add(1).min(20);
        }
        match id {
            0 => self.bullet_count = self.bullet_count.saturating_add(1).min(24),
            1 => self.bullet_dmg = (self.bullet_dmg * 1.25).min(1_000_000.0),
            2 => self.fire_interval = (self.fire_interval * 0.83).max(0.045),
            3 => self.bullet_pierce = self.bullet_pierce.saturating_add(1).min(24),
            4 => {
                self.orbit_count = self.orbit_count.saturating_add(1).min(16);
                self.orbit_dmg += 6.0;
            }
            5 => self.tesla_lvl = self.tesla_lvl.saturating_add(1).min(20),
            6 => self.nova_lvl = self.nova_lvl.saturating_add(1).min(20),
            7 => self.dash_max_cd = (self.dash_max_cd * 0.75).max(0.45),
            8 => {
                self.max_hp += 25.0;
                self.hp = (self.hp + self.max_hp * 0.4).min(self.max_hp);
            }
            9 => self.magnet_radius = (self.magnet_radius * 1.45).min(2400.0),
            10 => self.crit_chance = (self.crit_chance + 0.15).min(0.95),
            11 => self.hp_regen += 3.0,
            // Evolved / Overclocked Synergies
            12 => {
                self.evolutions_mask |= EVO_HYPER_PLASMA;
                self.bullet_dmg = (self.bullet_dmg * 1.35).min(1_000_000.0);
                self.bullet_pierce = self.bullet_pierce.saturating_add(1).min(24);
                if self.bullet_bounces > 0 {
                    self.bullet_bounces = self.bullet_bounces.saturating_add(1).min(4);
                }
            }
            13 => {
                self.evolutions_mask |= EVO_ORBITAL_STORM;
                self.orbit_count = self.orbit_count.saturating_add(2).min(16);
                self.orbit_dmg = (self.orbit_dmg * 1.5).min(50_000.0);
            }
            14 => {
                self.evolutions_mask |= EVO_EMP_SINGULARITY;
                self.nova_lvl = self.nova_lvl.saturating_add(1).min(20);
                self.crit_chance = (self.crit_chance + 0.10).min(0.95);
            }
            _ => {}
        }
    }

    /// Ticks passive regeneration, plasma shield recharge, overdrive duration, and manual EMP CD.
    pub fn tick_vitals(&mut self, dt: f32, shield_lvl: u32) {
        if self.hp_regen > 0.0 && self.hp < self.max_hp {
            self.hp = (self.hp + self.hp_regen * dt).min(self.max_hp);
        }
        if self.max_shield > 0.0 {
            if self.shield_delay > 0.0 {
                self.shield_delay = (self.shield_delay - dt).max(0.0);
            } else if self.shield < self.max_shield {
                let s_regen = (18.0 + shield_lvl as f32 * 5.0) * self.shield_regen_mult.max(0.5);
                self.shield = (self.shield + s_regen * dt).min(self.max_shield);
            }
        }
        if self.overdrive_timer > 0.0 {
            self.overdrive_timer = (self.overdrive_timer - dt).max(0.0);
        }
        if self.manual_emp_cd > 0.0 {
            self.manual_emp_cd = (self.manual_emp_cd - dt).max(0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progression::DIFFICULTIES;

    #[test]
    fn titan_ship_receives_bonus_hull_shield_and_quad_salvo() {
        let meta = MetaSave {
            selected_ship: 2,
            unlocked_ships_mask: 0b1111,
            ..MetaSave::default()
        };
        let p = PlayerState::from_meta(&meta, DIFFICULTIES[0]);
        assert_eq!(p.max_hp, 170.0);
        assert_eq!(p.max_shield, 60.0);
        assert_eq!(p.bullet_count, 4);
    }

    #[test]
    fn upgrades_respect_safety_caps_and_update_stats() {
        let mut p = PlayerState::default();
        for _ in 0..30 {
            p.apply_upgrade(2); // ROF
            p.apply_upgrade(7); // Dash CD
            p.apply_upgrade(10); // Crit
        }
        assert!((p.fire_interval - 0.045).abs() < 1e-5);
        assert!((p.dash_max_cd - 0.45).abs() < 1e-5);
        assert!((p.crit_chance - 0.95).abs() < 1e-5);
    }
}
