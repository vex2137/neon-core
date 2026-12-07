//! Brotato-style pre-run Scenarios (mutators) and 5-Stage Thematic Level definitions.

use crate::game::config::{CAMPAIGN_MAX_WAVE, DEMO_MAX_WAVE};
use macroquad::color::Color;

pub const WAVES_PER_STAGE: u32 = 3;

/// Returns the final Overlord Boss wave for the current build (`8` in demo, `15` in full 5-stage campaign).
#[inline]
pub fn final_campaign_wave() -> u32 {
    if cfg!(feature = "demo") {
        DEMO_MAX_WAVE
    } else {
        CAMPAIGN_MAX_WAVE
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ScenarioSpec {
    pub id: u32,
    pub name: &'static str,
    pub short_name: &'static str,
    pub desc: &'static str,
    pub rgb: [u8; 3],
    pub player_dmg_mult: f32,
    pub player_crit_bonus: f32,
    pub player_hp_mult: f32,
    pub player_fire_interval_mult: f32,
    pub player_shield_mult: f32,
    pub player_flat_shield: f32,
    pub player_shield_regen_mult: f32,
    pub passive_overdrive_charge: f32,
    pub enemy_speed_mult: f32,
    pub spawn_rate_mult: f32,
    pub hazard_rate_mult: f32,
    pub force_early_hazards: bool,
    pub elite_chance_bonus: f32,
    pub heavy_warden_bomber: bool,
    pub shard_mult: f32,
}

impl ScenarioSpec {
    #[inline]
    pub fn color(self) -> Color {
        Color::from_rgba(self.rgb[0], self.rgb[1], self.rgb[2], 255)
    }
}

pub const SCENARIOS: [ScenarioSpec; 5] = [
    ScenarioSpec {
        id: 0,
        name: "STANDARDOWY SEKTOR",
        short_name: "STANDARD",
        desc: "Zbalansowane zasady kampanii 5 poziomow",
        rgb: [5, 217, 232],
        player_dmg_mult: 1.0,
        player_crit_bonus: 0.0,
        player_hp_mult: 1.0,
        player_fire_interval_mult: 1.0,
        player_shield_mult: 1.0,
        player_flat_shield: 0.0,
        player_shield_regen_mult: 1.0,
        passive_overdrive_charge: 0.0,
        enemy_speed_mult: 1.0,
        spawn_rate_mult: 1.0,
        hazard_rate_mult: 1.0,
        force_early_hazards: false,
        elite_chance_bonus: 0.0,
        heavy_warden_bomber: false,
        shard_mult: 1.0,
    },
    ScenarioSpec {
        id: 1,
        name: "SZKLANA ARMATA",
        short_name: "SZKLANA ARMATA",
        desc: "+65% DMG, +20% CRIT | -45% HP, szybsi wrogowie (+25% Shards)",
        rgb: [255, 58, 92],
        player_dmg_mult: 1.65,
        player_crit_bonus: 0.20,
        player_hp_mult: 0.55,
        player_fire_interval_mult: 1.0,
        player_shield_mult: 1.0,
        player_flat_shield: 0.0,
        player_shield_regen_mult: 1.0,
        passive_overdrive_charge: 0.0,
        enemy_speed_mult: 1.18,
        spawn_rate_mult: 1.08,
        hazard_rate_mult: 1.0,
        force_early_hazards: false,
        elite_chance_bonus: 0.04,
        heavy_warden_bomber: false,
        shard_mult: 1.25,
    },
    ScenarioSpec {
        id: 2,
        name: "ROJ METEORYTOW",
        short_name: "METEORYTY",
        desc: "Deszcz meteorytow + roje zasadzek | +35% Shards",
        rgb: [255, 145, 20],
        player_dmg_mult: 1.0,
        player_crit_bonus: 0.0,
        player_hp_mult: 1.0,
        player_fire_interval_mult: 1.0,
        player_shield_mult: 1.0,
        player_flat_shield: 0.0,
        player_shield_regen_mult: 1.0,
        passive_overdrive_charge: 0.0,
        enemy_speed_mult: 1.06,
        spawn_rate_mult: 1.32,
        hazard_rate_mult: 2.15,
        force_early_hazards: true,
        elite_chance_bonus: 0.0,
        heavy_warden_bomber: false,
        shard_mult: 1.35,
    },
    ScenarioSpec {
        id: 3,
        name: "PRZECIAZENIE REAKTORA",
        short_name: "REAKTOR",
        desc: "+40% ROF i staly ladunek Overdrive | Wiecej Elit (+20% Shards)",
        rgb: [249, 200, 14],
        player_dmg_mult: 1.05,
        player_crit_bonus: 0.0,
        player_hp_mult: 1.0,
        player_fire_interval_mult: 0.71,
        player_shield_mult: 1.0,
        player_flat_shield: 0.0,
        player_shield_regen_mult: 1.0,
        passive_overdrive_charge: 8.5,
        enemy_speed_mult: 1.05,
        spawn_rate_mult: 1.12,
        hazard_rate_mult: 1.1,
        force_early_hazards: false,
        elite_chance_bonus: 0.16,
        heavy_warden_bomber: false,
        shard_mult: 1.20,
    },
    ScenarioSpec {
        id: 4,
        name: "TWIERDZA OBLEZONA",
        short_name: "TWIERDZA",
        desc: "+80% Tarcza + Regen | Fale Wardenow i Bombowcow (+25% Shards)",
        rgb: [0, 235, 195],
        player_dmg_mult: 1.0,
        player_crit_bonus: 0.0,
        player_hp_mult: 1.10,
        player_fire_interval_mult: 1.0,
        player_shield_mult: 1.80,
        player_flat_shield: 45.0,
        player_shield_regen_mult: 1.60,
        passive_overdrive_charge: 0.0,
        enemy_speed_mult: 1.0,
        spawn_rate_mult: 1.10,
        hazard_rate_mult: 1.15,
        force_early_hazards: false,
        elite_chance_bonus: 0.06,
        heavy_warden_bomber: true,
        shard_mult: 1.25,
    },
];

#[inline]
pub fn scenario_by_id(id: u32) -> ScenarioSpec {
    SCENARIOS[(id as usize).min(SCENARIOS.len() - 1)]
}

/// Visual palette and combat flavor for each of the 5 thematic campaign Stages.
#[derive(Clone, Copy, Debug)]
pub struct StageSpec {
    pub level: u32, // 1..=5
    pub name: &'static str,
    pub subtitle: &'static str,
    pub bg_rgb: [u8; 3],
    pub grid_rgb: [u8; 3],
    pub accent_rgb: [u8; 3],
    pub wall_rgb: [u8; 3],
    pub hazard_mult: f32,
}

impl StageSpec {
    #[inline]
    pub fn bg_color(self) -> Color {
        Color::from_rgba(self.bg_rgb[0], self.bg_rgb[1], self.bg_rgb[2], 255)
    }

    #[inline]
    pub fn grid_color(self, a: u8) -> Color {
        Color::from_rgba(self.grid_rgb[0], self.grid_rgb[1], self.grid_rgb[2], a)
    }

    #[inline]
    pub fn accent_color(self, a: u8) -> Color {
        Color::from_rgba(
            self.accent_rgb[0],
            self.accent_rgb[1],
            self.accent_rgb[2],
            a,
        )
    }

    #[inline]
    pub fn wall_color(self, a: u8) -> Color {
        Color::from_rgba(self.wall_rgb[0], self.wall_rgb[1], self.wall_rgb[2], a)
    }
}

pub const STAGES: [StageSpec; 5] = [
    StageSpec {
        level: 1,
        name: "ZEWNETRZNA ORBITA",
        subtitle: "Sektor startowy - lekkie patrole i zwiad",
        bg_rgb: [5, 8, 18],
        grid_rgb: [5, 217, 232],
        accent_rgb: [255, 42, 109],
        wall_rgb: [255, 42, 109],
        hazard_mult: 1.0,
    },
    StageSpec {
        level: 2,
        name: "PAS ASTEROIDOW",
        subtitle: "Zwiekszony ostrzal orbitalny i roje bombowcow",
        bg_rgb: [15, 10, 6],
        grid_rgb: [249, 170, 24],
        accent_rgb: [255, 110, 30],
        wall_rgb: [255, 130, 20],
        hazard_mult: 1.35,
    },
    StageSpec {
        level: 3,
        name: "NEONOWA KUZNIA",
        subtitle: "Eskadry snajperow i tarcze Wardenow",
        bg_rgb: [18, 6, 14],
        grid_rgb: [255, 58, 118],
        accent_rgb: [255, 175, 45],
        wall_rgb: [255, 58, 92],
        hazard_mult: 1.15,
    },
    StageSpec {
        level: 4,
        name: "RDZEN PRZETWARZANIA",
        subtitle: "Wiry grawitacyjne, ciezkie czolgi i drony",
        bg_rgb: [4, 15, 14],
        grid_rgb: [5, 245, 165],
        accent_rgb: [0, 215, 255],
        wall_rgb: [0, 235, 195],
        hazard_mult: 1.25,
    },
    StageSpec {
        level: 5,
        name: "CYTADELA OVERLORDA",
        subtitle: "Finalny szturm - pokonaj Overlorda sektora",
        bg_rgb: [12, 5, 22],
        grid_rgb: [184, 52, 240],
        accent_rgb: [255, 58, 92],
        wall_rgb: [215, 48, 255],
        hazard_mult: 1.40,
    },
];

/// Maps any wave number (`1..`) to its thematic campaign stage (`1..=5`, cycling in Endless).
#[inline]
pub fn stage_number_for_wave(wave: u32) -> u32 {
    let w = wave.max(1);
    let raw_stage = (w - 1) / WAVES_PER_STAGE;
    if raw_stage < STAGES.len() as u32 {
        raw_stage + 1
    } else {
        (raw_stage % STAGES.len() as u32) + 1
    }
}

#[inline]
pub fn stage_by_level(stage_level: u32) -> StageSpec {
    let idx = stage_level.clamp(1, STAGES.len() as u32) as usize - 1;
    STAGES[idx]
}
