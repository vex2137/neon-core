//! Run lifecycle transitions: starting runs, mid-run save/resume, pausing, wave transitions, and finishing runs.

use super::config::{Viewport, ARENA_RADIUS};
use super::state::ScreenState;
use super::Game;
use crate::effects::TextBuf;
use crate::enemies::EnemyKind;
use crate::input::HapticEvent;
use crate::persistence::{RunSnapshot, RunSummary};
use crate::progression::{
    boss_count_for_wave, event_for_wave, final_campaign_wave, next_level_xp,
    roll_three_upgrades_for_player, stage_by_level, stage_number_for_wave, WaveEvent,
    INITIAL_LEVEL_XP, WAVES_PER_STAGE,
};
use crate::rng::GameRng;
use crate::world::clamp_to_arena;
use macroquad::color::Color;
use macroquad::math::{vec2, Vec2};
use std::fmt::Write;

impl Game {
    pub fn start_run(&mut self, vp: Viewport) {
        // Starting a fresh run clears any previously saved mid-run state.
        self.delete_saved_run();

        self.bullets.clear();
        self.e_bullets.clear();
        self.hazards.clear();
        self.mines.clear();
        self.enemies.clear();
        self.enemy_shielded.clear();
        self.enemies_dirty = false;
        self.gems.clear();
        self.effects.clear();
        self.effects.set_particle_cap(self.settings.particle_cap());
        self.touch.clear();

        let diff = self.difficulty();
        let ship = self.selected_ship();
        let scenario = self.scenario();
        self.player = crate::player::PlayerState::from_meta(&self.meta, diff);
        self.player.apply_scenario(scenario);

        self.wave = 1;
        self.stage_level = 1;
        self.pending_stage_level = 1;
        self.wave_timer = 0.0;
        self.wave_event = WaveEvent::Normal;
        self.endless_mode = false;
        self.endless_loop = 0;

        let stage1 = stage_by_level(1);
        let mut title = TextBuf::<64>::new();
        let _ = write!(
            &mut title,
            "POZIOM 1: {} - {}",
            stage1.name, ship.short_name
        );
        let mut sub = TextBuf::<80>::new();
        if scenario.id > 0 {
            let _ = write!(&mut sub, "SCENARIUSZ: {} [{}]", scenario.name, diff.name);
        } else if diff.id == 0 {
            sub.push_str(stage1.subtitle);
        } else {
            let _ = write!(
                &mut sub,
                "MNOZNIK SHARDOW {:.1}x - EKSTREMALNE ZAGROZENIE",
                diff.shard_mult
            );
        }
        self.banner
            .show(title.as_str(), sub.as_str(), 3.4, stage1.grid_color(255));

        self.hazard_spawn_timer = if diff.id == 2 { 3.2 } else { 5.0 };
        self.beacon_spawn_timer = 14.0;
        self.beacon.reset();
        self.combo = 0;
        self.combo_timer = 0.0;
        self.spawn_accum = 0.0;
        self.level = 1;
        self.xp = 0.0;
        self.next_xp = INITIAL_LEVEL_XP;
        self.run_shards = 0;
        self.kills = 0;
        self.is_new_record = false;
        self.xp_popup_accum = 0.0;
        self.shard_popup_accum = 0;
        self.pickup_popup_timer = 0.0;

        for _ in 0..(6 + diff.id * 2) {
            self.spawn_enemy(EnemyKind::Swarmer, vp);
        }
        self.rotate_music_track(crate::audio::MusicTrack::Combat, true);
        self.state = ScreenState::Playing;
    }

    /// Captures a complete, deterministic mid-run snapshot for serialization.
    pub fn capture_run_snapshot(&self) -> RunSnapshot {
        RunSnapshot {
            ship_id: self.meta.selected_ship,
            difficulty: self.meta.difficulty,
            scenario_id: self.meta.selected_scenario,
            stage_level: self.stage_level,
            wave: self.wave,
            wave_timer: self.wave_timer,
            wave_event: self.wave_event,
            endless_mode: self.endless_mode,
            endless_loop: self.endless_loop,
            rng_state: self.rng.state(),
            xp: self.xp,
            next_xp: self.next_xp,
            level: self.level,
            combo: self.combo,
            combo_timer: self.combo_timer,
            spawn_accum: self.spawn_accum,
            run_shards: self.run_shards,
            kills: self.kills,
            hazard_spawn_timer: self.hazard_spawn_timer,
            beacon_spawn_timer: self.beacon_spawn_timer,
            beacon: self.beacon,
            player: self.player,
            enemies: self.enemies.iter().copied().filter(|e| e.alive).collect(),
            bullets: self.bullets.clone(),
            e_bullets: self.e_bullets.clone(),
            hazards: self.hazards.clone(),
            mines: self.mines.clone(),
            gems: self.gems.clone(),
        }
    }

    /// Restores a previously saved mid-run snapshot and enters active gameplay.
    pub fn restore_run_snapshot(&mut self, snap: RunSnapshot) {
        let snap = snap.validated();
        self.meta.selected_ship = snap.ship_id;
        self.meta.difficulty = snap.difficulty;
        self.meta.selected_scenario = snap.scenario_id;
        self.wave = snap.wave;
        self.stage_level = snap.stage_level;
        self.pending_stage_level = snap.stage_level;
        self.wave_timer = snap.wave_timer;
        self.wave_event = snap.wave_event;
        self.endless_mode = snap.endless_mode;
        self.endless_loop = snap.endless_loop;
        self.rng = GameRng::seeded(snap.rng_state);
        self.xp = snap.xp;
        self.next_xp = snap.next_xp;
        self.level = snap.level;
        self.combo = snap.combo;
        self.combo_timer = snap.combo_timer;
        self.spawn_accum = snap.spawn_accum;
        self.run_shards = snap.run_shards;
        self.kills = snap.kills;
        self.hazard_spawn_timer = snap.hazard_spawn_timer;
        self.beacon_spawn_timer = snap.beacon_spawn_timer;
        self.beacon = snap.beacon;
        self.player = snap.player;
        self.enemies = snap.enemies;
        self.enemy_shielded.clear();
        self.enemies_dirty = false;
        self.bullets = snap.bullets;
        self.e_bullets = snap.e_bullets;
        self.hazards = snap.hazards;
        self.mines = snap.mines;
        self.gems = snap.gems;
        self.effects.clear();
        self.effects.set_particle_cap(self.settings.particle_cap());
        self.touch.clear();
        self.is_new_record = false;
        self.xp_popup_accum = 0.0;
        self.shard_popup_accum = 0;
        self.pickup_popup_timer = 0.0;
        self.rebuild_spatial_grid();

        let ship = self.selected_ship();
        let diff = self.difficulty();
        let mut title = TextBuf::<64>::new();
        let _ = write!(
            &mut title,
            "WZNOWIONO - FALA {} ({})",
            self.wave, ship.short_name
        );
        self.banner
            .show(title.as_str(), "KONTYNUACJA MISJI", 2.4, diff.color());
        self.state = ScreenState::Playing;
    }

    /// Saves the active run to disk (when persistence is enabled) and updates cached menu summary.
    pub fn save_active_run(&mut self) {
        let snap = self.capture_run_snapshot();
        let summary = snap.summary();
        if self.persist_saves {
            snap.save_default();
        }
        self.saved_run_summary = Some(summary);
    }

    /// Saves the active run and returns to the Hangar/Main Menu.
    pub fn save_and_quit_to_menu(&mut self) {
        self.touch.clear();
        self.save_active_run();
        self.ui_focus.menu_idx = 0;
        self.state = ScreenState::Menu;
    }

    /// Loads `neon_core_run.dat` from disk and resumes it. Returns `true` if a valid save existed.
    pub fn resume_saved_run(&mut self) -> bool {
        if let Some(snap) = RunSnapshot::load_default() {
            self.restore_run_snapshot(snap);
            true
        } else {
            self.saved_run_summary = None;
            false
        }
    }

    /// Deletes any mid-run save file (called on run end or starting a new run).
    pub fn delete_saved_run(&mut self) {
        if self.persist_saves {
            RunSnapshot::delete_default();
        }
        self.saved_run_summary = None;
    }

    /// Refreshes the cached `RunSummary` from disk without blocking hot paths.
    #[allow(dead_code)]
    pub fn refresh_saved_run_summary(&mut self) -> Option<RunSummary> {
        if self.persist_saves {
            self.saved_run_summary = RunSnapshot::load_summary_default();
        }
        self.saved_run_summary
    }

    /// Syncs expanded `Settings` into `MetaSave`, updates live effect caps, and persists to disk.
    pub fn commit_settings(&mut self) {
        self.settings = self.settings.validated();
        self.effects.set_particle_cap(self.settings.particle_cap());
        if !self.settings.vibration {
            self.gamepad.stop_rumble();
        }
        self.meta.settings = self.settings;
        if self.persist_saves {
            self.meta.save();
        }
    }

    pub fn pause_run(&mut self) {
        if self.state == ScreenState::Playing {
            self.touch.clear();
            self.gamepad.stop_rumble();
            self.save_active_run();
            self.ui_focus.pause_idx = 0;
            self.state = ScreenState::Paused;
        }
    }

    pub fn resume_run(&mut self) {
        self.touch.clear();
        self.state = ScreenState::Playing;
    }

    pub fn roll_levelup(&mut self) {
        self.touch.clear();
        self.level_choices = roll_three_upgrades_for_player(
            &self.player.upgrade_lvls,
            self.player.evolutions_mask,
            &mut self.rng,
        );
        self.ui_focus.levelup_idx = 0;
        self.state = ScreenState::LevelUp;
    }

    pub fn apply_upgrade(&mut self, id: u8) {
        self.player.apply_upgrade(id);
        if id >= 12 {
            let gold = Color::from_rgba(249, 200, 14, 255);
            self.effects
                .spawn_shockwave(self.player.pos, 240.0, gold, 0.45);
            self.effects.spawn_text(
                self.player.pos + vec2(0.0, -32.0),
                TextBuf::from_str_trunc("EWOLUCJA ODBLOKOWANA!"),
                gold,
            );
            self.sounds
                .play(&self.sounds.lvlup, self.settings.effective_sfx_gain(), 1.0);
            self.gamepad
                .trigger_haptic(HapticEvent::Overdrive, self.settings.vibration);
        }
        self.touch.clear();
        self.state = ScreenState::Playing;
    }

    /// Completes a Stage Intermission choice (field repair or bonus upgrade card) and launches the new Stage.
    pub fn complete_stage_transition(&mut self, bonus_upgrade: bool, vp: Viewport) {
        self.touch.clear();
        self.stage_level = self.pending_stage_level.clamp(1, 5);
        self.e_bullets.clear();

        if !bonus_upgrade {
            self.player.hp = (self.player.hp + self.player.max_hp * 0.45).min(self.player.max_hp);
            self.player.shield = self.player.max_shield;
        }

        self.launch_wave_encounter(vp);
        self.rotate_music_track(crate::audio::MusicTrack::Combat, true);

        let stage = stage_by_level(self.stage_level);
        let mut title = TextBuf::<64>::new();
        let _ = write!(&mut title, "POZIOM {}: {}", stage.level, stage.name);
        self.banner
            .show(title.as_str(), stage.subtitle, 3.8, stage.grid_color(255));

        if bonus_upgrade {
            self.roll_levelup();
        } else {
            self.state = ScreenState::Playing;
        }
    }

    /// Extracts after clearing the final Sector Overlord Boss, awarding a +25% victory shard bonus.
    pub fn extract_victory(&mut self) {
        let bonus = (self.run_shards / 4).max(50);
        self.run_shards = self.run_shards.saturating_add(bonus);
        self.sounds
            .play(&self.sounds.lvlup, self.settings.effective_sfx_gain(), 0.95);
        self.finish_run(true);
    }

    /// Enters Endless Overdrive Mode (`SEKTOR NIESKONCZONY`) with escalating loop multipliers.
    pub fn enter_endless_mode(&mut self, vp: Viewport) {
        self.touch.clear();
        self.endless_mode = true;
        self.endless_loop = 1;
        // Emergency field repair & overdrive boost for entering Endless Sector
        self.player.hp = (self.player.hp + self.player.max_hp * 0.40).min(self.player.max_hp);
        self.player.shield = self.player.max_shield;
        self.player.overdrive_timer = self.player.overdrive_timer.max(6.0);
        self.e_bullets.clear();

        let cap_wave = final_campaign_wave();
        if self.wave <= cap_wave {
            self.wave = cap_wave;
        }
        self.wave_timer = 0.0;
        self.state = ScreenState::Playing;
        self.advance_wave(vp);
        self.banner.show(
            "SEKTOR NIESKONCZONY - PETLA 1",
            "ESKALUJACE MNOZNIKI WROGOW I NAGROD (OVERDRIVE!)",
            4.0,
            Color::from_rgba(249, 200, 14, 255),
        );
    }

    pub fn finish_run(&mut self, victory: bool) {
        self.touch.clear();
        self.gamepad.stop_rumble();
        // Immediately delete mid-run save on death/completion to prevent save-scumming.
        self.delete_saved_run();

        self.meta.shards = self.meta.shards.saturating_add(self.run_shards);
        self.is_new_record = self.wave > self.meta.best_wave || self.kills > self.meta.best_kills;
        if self.wave > self.meta.best_wave {
            self.meta.best_wave = self.wave;
        }
        if self.stage_level > self.meta.best_stage {
            self.meta.best_stage = self.stage_level.min(5);
        }
        let sc_idx =
            (self.meta.selected_scenario as usize).min(self.meta.scenario_best_wave.len() - 1);
        if self.wave > self.meta.scenario_best_wave[sc_idx] {
            self.meta.scenario_best_wave[sc_idx] = self.wave;
        }
        if self.kills > self.meta.best_kills {
            self.meta.best_kills = self.kills;
        }
        if self.persist_saves {
            self.meta.save();
        }
        self.state = ScreenState::GameOver { victory };
    }

    pub fn advance_wave(&mut self, vp: Viewport) {
        let cap_wave = final_campaign_wave();
        self.wave = self.wave.saturating_add(1);
        if !self.endless_mode && self.wave > cap_wave {
            self.wave = cap_wave;
            self.touch.clear();
            self.ui_focus.sector_clear_idx = 0;
            self.state = ScreenState::SectorClear;
            return;
        }

        let next_stage = stage_number_for_wave(self.wave);
        if !self.endless_mode && next_stage > self.stage_level && self.wave <= cap_wave {
            // Pause briefly between thematic Stages (POZIOM 1->2->3->4->5) for an Intermission bonus!
            self.pending_stage_level = next_stage;
            self.touch.clear();
            self.ui_focus.stage_trans_idx = 0;
            self.sounds
                .play(&self.sounds.lvlup, self.settings.effective_sfx_gain(), 0.85);
            self.save_active_run();
            self.state = ScreenState::StageTransition;
            return;
        }

        self.stage_level = next_stage;
        if self.endless_mode && self.wave > cap_wave {
            let new_loop = 1 + (self.wave - cap_wave - 1) / (WAVES_PER_STAGE * 2);
            if new_loop > self.endless_loop {
                self.endless_loop = new_loop;
            }
        }

        self.launch_wave_encounter(vp);
        if self.wave_event != WaveEvent::Boss {
            self.rotate_music_track(crate::audio::MusicTrack::Combat, true);
        }
    }

    fn launch_wave_encounter(&mut self, vp: Viewport) {
        let cap_wave = final_campaign_wave();
        let w = self.wave;
        let diff = self.difficulty();
        let ev = if !self.endless_mode && w == cap_wave {
            WaveEvent::Boss
        } else {
            event_for_wave(w)
        };
        self.wave_event = ev;

        let mut title = TextBuf::<64>::new();
        match ev {
            WaveEvent::Boss => {
                let boss_cnt = boss_count_for_wave(w, diff);
                if !self.endless_mode && w == cap_wave {
                    let _ = write!(
                        &mut title,
                        "POZIOM {} - FINALNY OVERLORD BOSS!",
                        self.stage_level
                    );
                } else {
                    let _ = write!(
                        &mut title,
                        "POZ {} FALA {} - BOSS x{}!",
                        self.stage_level, w, boss_cnt
                    );
                }
                let sub = if !self.endless_mode && w == cap_wave {
                    "POKONAJ BOSSA: EKSTRAKCJA LUB SEKTOR NIESKONCZONY"
                } else if boss_cnt >= 2 {
                    "WIELU BOSSOW + ESKORTA SNAJPEROW I WARDENOW"
                } else {
                    "UNIKAJ FAL POCISKOW - DASH DAJE NIESMIERTELNOSC"
                };
                self.banner.show(
                    title.as_str(),
                    sub,
                    3.6,
                    Color::from_rgba(184, 41, 234, 255),
                );
                self.effects.add_chroma_flash(0.90);
                self.rotate_music_track(crate::audio::MusicTrack::Boss, true);
                for _ in 0..boss_cnt {
                    self.spawn_enemy(EnemyKind::Boss, vp);
                }
                if w >= 6 {
                    self.spawn_enemy(EnemyKind::Warden, vp);
                }
                for _ in 0..(2 + w / 4 + diff.id) {
                    self.spawn_enemy(EnemyKind::Sniper, vp);
                }
            }
            WaveEvent::Swarm => {
                let _ = write!(&mut title, "FALA {} - ROJ ZASADZKI!", w);
                self.banner.show(
                    title.as_str(),
                    "OTACZAJA CIE SZYBKIE JEDNOSTKI",
                    3.6,
                    Color::from_rgba(255, 123, 0, 255),
                );
                let ring_cnt = (9 + w).min(20);
                for k in 0..ring_cnt {
                    let a = (k as f32 * std::f32::consts::TAU) / ring_cnt as f32;
                    let pos = clamp_to_arena(self.player.pos + Vec2::from_angle(a) * 430.0, 50.0);
                    let kind = if k.is_multiple_of(3) {
                        EnemyKind::Dasher
                    } else {
                        EnemyKind::Swarmer
                    };
                    self.spawn_enemy_at(kind, pos, true);
                }
            }
            WaveEvent::Orbital => {
                let _ = write!(&mut title, "FALA {} - OSTRZAL ORBITALNY!", w);
                self.banner.show(
                    title.as_str(),
                    "UCIEKAJ Z CZERWONYCH STREF UDERZENIA",
                    3.6,
                    Color::from_rgba(255, 58, 92, 255),
                );
                self.hazard_spawn_timer = 0.55;
            }
            WaveEvent::Sniper => {
                let _ = write!(&mut title, "FALA {} - ESKADRA SNAJPEROW!", w);
                self.banner.show(
                    title.as_str(),
                    "UWAGA NA LASERY NAMIERZAJACE I WIRY",
                    3.6,
                    Color::from_rgba(125, 110, 255, 255),
                );
                for k in 0..(4 + w / 2) {
                    let kind = if k.is_multiple_of(3) && w >= 5 {
                        EnemyKind::Vortex
                    } else {
                        EnemyKind::Sniper
                    };
                    self.spawn_enemy(kind, vp);
                }
            }
            WaveEvent::Bomber | WaveEvent::Normal => {
                let _ = write!(&mut title, "FALA {} - FALA BOMBOWCOW!", w);
                self.banner.show(
                    title.as_str(),
                    "NISZCZ Z DYSTANSU - EKSPLODUJA ODLAMKAMI",
                    3.6,
                    Color::from_rgba(170, 255, 45, 255),
                );
                for _ in 0..(5 + w / 2) {
                    self.spawn_enemy(EnemyKind::Bomber, vp);
                }
            }
        }
        self.sounds
            .play(&self.sounds.lvlup, self.settings.effective_sfx_gain(), 0.55);
        // Auto-save checkpoint on every wave transition.
        self.save_active_run();
    }

    pub fn complete_beacon(&mut self) {
        let bpos = self.beacon.pos;
        self.beacon.reset();
        self.beacon_spawn_timer = 22.0;

        let od_dur = 5.5 + self.meta.overdrive_lvl as f32 * 1.2;
        self.player.overdrive_timer = self.player.overdrive_timer.max(od_dur);

        let bonus_shards = ((6 + self.wave * 2) as f32 * self.player.greed_mult).round() as u32;
        let bonus_xp = (22.0 + self.wave as f32 * 6.0) * self.player.greed_mult;
        self.run_shards = self.run_shards.saturating_add(bonus_shards);
        self.xp += bonus_xp;

        let clear_r2 = 480.0 * 480.0;
        self.e_bullets
            .retain(|eb| eb.pos.distance_squared(bpos) > clear_r2);

        let gold = Color::from_rgba(249, 200, 14, 255);
        self.effects.spawn_shockwave(bpos, 360.0, gold, 0.5);
        let mut msg = TextBuf::<32>::new();
        let _ = write!(&mut msg, "OVERDRIVE! +{} SHARDS", bonus_shards);
        self.effects.spawn_text(bpos + vec2(0.0, -28.0), msg, gold);
        self.sounds
            .play(&self.sounds.lvlup, self.settings.effective_sfx_gain(), 0.95);
        self.effects.add_shake(7.0, self.settings.shake_scale());
        self.effects.add_hit_stop(0.045, self.settings.hit_stop);
        self.gamepad
            .trigger_haptic(HapticEvent::Overdrive, self.settings.vibration);

        if self.xp >= self.next_xp {
            self.xp -= self.next_xp;
            self.level = self.level.saturating_add(1);
            self.next_xp = next_level_xp(self.level);
            self.roll_levelup();
        }
    }

    #[allow(dead_code)]
    pub(crate) fn arena_radius() -> f32 {
        ARENA_RADIUS
    }
}
