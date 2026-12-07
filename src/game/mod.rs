//! Top-level `Game` state container and deterministic per-frame simulation orchestrator.

pub mod config;
pub mod session;
pub mod state;

pub use config::{
    Viewport, ARENA_RADIUS, MAX_BULLETS, MAX_EBULLETS, MAX_ENEMIES, MAX_GEMS, MAX_HAZARDS,
    MAX_MINES,
};
pub use state::{BannerState, GraphicsQuality, PathTracingMode, ScreenState, Settings};

use crate::audio::{pick_next_track, track_recipe, MusicTrack, SoundBank};
use crate::combat::{
    apply_player_damage, roll_hit_damage, roll_kill_reward, update_enemy_bullets, update_gems,
    update_hazards, Bullet, EnemyBullet, Mine,
};
use crate::effects::{EffectsPool, TextBuf};
use crate::enemies::{
    compute_spawn_position, create_enemy, roll_wave_enemy_kind_themed, update_enemies_ai, Enemy,
    EnemyKind, WARDEN_AURA_RADIUS,
};
use crate::input::{FrameInput, GamepadManager, HapticEvent, TouchState};
use crate::performance::PerfMetrics;
use crate::persistence::{MetaSave, RunSnapshot, RunSummary};
use crate::player::{
    ship_by_id, try_trigger_dash, update_aim, update_player_movement, update_primary_weapon,
    PlayerState, ShipSpec, EVO_EMP_SINGULARITY, EVO_ORBITAL_STORM,
};
use crate::progression::{
    final_campaign_wave, next_level_xp, scenario_by_id, stage_by_level, wave_spawn_rate,
    DifficultySpec, EndlessMultipliers, Gem, ScenarioSpec, StageSpec, UpgradeCard, WaveEvent,
    ALL_UPGRADES, DIFFICULTIES, INITIAL_LEVEL_XP, WAVE_DURATION,
};
use crate::rng::GameRng;
use crate::world::{
    clamp_to_arena, generate_starfield, tick_hazard_spawner, BeaconObjective, BeaconTickEvent,
    HazardZone, SpatialGrid, Star,
};
use macroquad::color::{Color, WHITE};
use macroquad::math::{vec2, Vec2};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, Default)]
pub struct UiFocusState {
    pub menu_idx: usize,
    pub pause_idx: usize,
    pub settings_idx: usize,
    pub levelup_idx: usize,
    pub stage_trans_idx: usize,
    pub sector_clear_idx: usize,
    pub gamepad_nav_active: bool,
}

pub struct Game {
    pub state: ScreenState,
    pub prev_state: ScreenState,
    pub shop_tab: u8,
    pub settings: Settings,
    pub meta: MetaSave,
    pub persist_saves: bool,
    pub saved_run_summary: Option<RunSummary>,
    pub sounds: SoundBank,
    pub rng: GameRng,
    pub metrics: PerfMetrics,

    pub bullets: Vec<Bullet>,
    pub e_bullets: Vec<EnemyBullet>,
    pub hazards: Vec<HazardZone>,
    pub mines: Vec<Mine>,
    pub enemies: Vec<Enemy>,
    pub enemy_shielded: Vec<bool>,
    pub enemies_dirty: bool,
    pub grid: SpatialGrid,
    pub gems: Vec<Gem>,
    pub stars: Vec<Star>,
    pub effects: EffectsPool,

    pub player: PlayerState,
    pub xp: f32,
    pub next_xp: f32,
    pub level: u32,
    pub wave: u32,
    pub stage_level: u32,
    pub pending_stage_level: u32,
    pub wave_timer: f32,
    pub wave_event: WaveEvent,
    pub endless_mode: bool,
    pub endless_loop: u32,
    pub banner: BannerState,
    pub hazard_spawn_timer: f32,
    pub beacon_spawn_timer: f32,
    pub beacon: BeaconObjective,
    pub combo: u32,
    pub combo_timer: f32,
    pub spawn_accum: f32,
    pub run_shards: u32,
    pub kills: u32,
    pub is_new_record: bool,
    pub xp_popup_accum: f32,
    pub shard_popup_accum: u32,
    pub pickup_popup_timer: f32,

    pub touch: TouchState,
    pub gamepad: GamepadManager,
    pub ui_focus: UiFocusState,
    pub level_choices: [UpgradeCard; 3],

    // Jukebox track rotation & HUD toast state
    pub current_track_id: u8,
    pub current_music_ctx: MusicTrack,
    pub track_toast_timer: f32,
}

impl Game {
    pub fn new(sounds: SoundBank) -> Self {
        let mut rng = GameRng::from_entropy();
        let meta = MetaSave::load();
        Self::build(sounds, meta, true, GamepadManager::new(), &mut rng)
    }

    /// Deterministic constructor for headless unit/regression tests and benchmarks (never touches disk).
    #[cfg(test)]
    pub fn new_headless(seed: u64, meta: MetaSave) -> Self {
        let mut rng = GameRng::seeded(seed);
        Self::build(
            SoundBank::empty(),
            meta.validated(),
            false,
            GamepadManager::headless(),
            &mut rng,
        )
    }

    fn build(
        sounds: SoundBank,
        meta: MetaSave,
        persist_saves: bool,
        gamepad: GamepadManager,
        rng: &mut GameRng,
    ) -> Self {
        let stars = generate_starfield(rng, 160);
        let settings = meta.settings.validated();
        let mut effects = EffectsPool::new();
        effects.set_particle_cap(settings.particle_cap());
        let saved_run_summary = if persist_saves {
            RunSnapshot::load_summary_default()
        } else {
            None
        };
        Self {
            state: ScreenState::Menu,
            prev_state: ScreenState::Menu,
            shop_tab: 0,
            settings,
            meta,
            persist_saves,
            saved_run_summary,
            sounds,
            rng: *rng,
            metrics: PerfMetrics::new(),

            bullets: Vec::with_capacity(MAX_BULLETS),
            e_bullets: Vec::with_capacity(MAX_EBULLETS),
            hazards: Vec::with_capacity(MAX_HAZARDS),
            mines: Vec::with_capacity(MAX_MINES),
            enemies: Vec::with_capacity(MAX_ENEMIES),
            enemy_shielded: Vec::with_capacity(MAX_ENEMIES),
            enemies_dirty: false,
            grid: SpatialGrid::with_capacity(MAX_ENEMIES),
            gems: Vec::with_capacity(MAX_GEMS),
            stars,
            effects,

            player: PlayerState::default(),
            xp: 0.0,
            next_xp: INITIAL_LEVEL_XP,
            level: 1,
            wave: 1,
            stage_level: 1,
            pending_stage_level: 1,
            wave_timer: 0.0,
            wave_event: WaveEvent::Normal,
            endless_mode: false,
            endless_loop: 0,
            banner: BannerState::new(),
            hazard_spawn_timer: 5.0,
            beacon_spawn_timer: 14.0,
            beacon: BeaconObjective::default(),
            combo: 0,
            combo_timer: 0.0,
            spawn_accum: 0.0,
            run_shards: 0,
            kills: 0,
            is_new_record: false,
            xp_popup_accum: 0.0,
            shard_popup_accum: 0,
            pickup_popup_timer: 0.0,

            touch: TouchState::default(),
            gamepad,
            ui_focus: UiFocusState::default(),
            level_choices: [ALL_UPGRADES[0], ALL_UPGRADES[1], ALL_UPGRADES[2]],
            current_track_id: 0,
            current_music_ctx: MusicTrack::Menu,
            track_toast_timer: 0.0,
        }
    }

    #[inline]
    pub fn difficulty(&self) -> DifficultySpec {
        DIFFICULTIES[(self.meta.difficulty as usize).min(DIFFICULTIES.len() - 1)]
    }

    #[inline]
    pub fn selected_ship(&self) -> ShipSpec {
        ship_by_id(self.meta.selected_ship)
    }

    #[inline]
    pub fn scenario(&self) -> ScenarioSpec {
        scenario_by_id(self.meta.selected_scenario)
    }

    #[inline]
    pub fn current_stage(&self) -> StageSpec {
        stage_by_level(self.stage_level)
    }

    /// Rotates the jukebox to a fresh non-repeating track for `context` (with ~5% rare roll if `allow_rare`).
    pub fn rotate_music_track(&mut self, context: MusicTrack, allow_rare: bool) {
        let next_id = pick_next_track(
            context,
            Some(self.current_track_id),
            allow_rare,
            &mut self.rng,
        );
        self.current_track_id = next_id;
        self.current_music_ctx = context;
        self.track_toast_timer = 3.8;
    }

    /// Manually skips to the next jukebox track within the active musical context (Pause/Settings action).
    pub fn skip_music_track(&mut self) {
        let ctx = match self.state {
            ScreenState::Menu => MusicTrack::Menu,
            ScreenState::Settings if self.prev_state == ScreenState::Menu => MusicTrack::Menu,
            _ => {
                if self.wave_event == WaveEvent::Boss
                    || self.endless_mode
                    || self
                        .enemies
                        .iter()
                        .any(|e| e.alive && e.kind == EnemyKind::Boss)
                {
                    MusicTrack::Boss
                } else {
                    MusicTrack::Combat
                }
            }
        };
        self.rotate_music_track(ctx, true);
    }

    /// Returns metadata for the active jukebox track.
    #[inline]
    pub fn active_track(&self) -> &'static crate::audio::procedural_audio::TrackRecipe {
        track_recipe(self.current_track_id)
    }

    /// Synchronizes procedural synthwave background music track, context rotation, and ducking.
    pub fn sync_music(&mut self, dt: f32) {
        if self.track_toast_timer > 0.0 {
            self.track_toast_timer = (self.track_toast_timer - dt).max(0.0);
        }
        let base_vol = self.settings.effective_music_gain();
        let boss_active = self.wave_event == WaveEvent::Boss
            || self.endless_mode
            || self.player.overdrive_timer > 0.0
            || self
                .enemies
                .iter()
                .any(|e| e.alive && e.kind == EnemyKind::Boss);
        let (desired_ctx, vol) = match self.state {
            ScreenState::Menu => (MusicTrack::Menu, base_vol),
            ScreenState::Playing => (
                if boss_active {
                    MusicTrack::Boss
                } else {
                    MusicTrack::Combat
                },
                base_vol,
            ),
            ScreenState::Paused
            | ScreenState::LevelUp
            | ScreenState::StageTransition
            | ScreenState::SectorClear => (
                if boss_active {
                    MusicTrack::Boss
                } else {
                    MusicTrack::Combat
                },
                base_vol * 0.42,
            ),
            ScreenState::Settings => {
                if self.prev_state == ScreenState::Menu {
                    (MusicTrack::Menu, base_vol * 0.75)
                } else {
                    (
                        if boss_active {
                            MusicTrack::Boss
                        } else {
                            MusicTrack::Combat
                        },
                        base_vol * 0.38,
                    )
                }
            }
            ScreenState::GameOver { .. } => (MusicTrack::Menu, base_vol * 0.45),
        };

        // Keep rare tracks playing through normal combat until the next explicit rotation/stage transition.
        let playing_rare = track_recipe(self.current_track_id).rare;
        if desired_ctx != self.current_music_ctx
            && !(playing_rare && matches!(desired_ctx, MusicTrack::Combat | MusicTrack::Boss))
        {
            let allow_rare = matches!(desired_ctx, MusicTrack::Combat | MusicTrack::Boss);
            self.rotate_music_track(desired_ctx, allow_rare);
        }

        self.sounds.sync_track(Some(self.current_track_id), vol);
        self.sounds.tick_music_fade(dt);
    }

    pub fn rebuild_spatial_grid(&mut self) {
        self.grid.rebuild(
            self.enemies
                .iter()
                .enumerate()
                .map(|(i, e)| (i, e.alive, e.pos)),
        );
    }

    pub fn compact_dead_enemies(&mut self) {
        if self.enemies_dirty {
            self.enemies.retain(|e| e.alive);
            self.enemies_dirty = false;
        }
    }

    pub fn find_nearest_enemy_spatial(
        &self,
        origin: Vec2,
        max_range: f32,
        exclude: &[usize],
    ) -> Option<usize> {
        self.grid.find_nearest(origin, max_range, |idx| {
            let e = &self.enemies[idx];
            if e.alive && !exclude.contains(&idx) {
                Some(e.pos)
            } else {
                None
            }
        })
    }

    /// Updates the pre-allocated `enemy_shielded` mask for enemies protected by a living Warden aura.
    pub fn refresh_warden_shields(&mut self) {
        let len = self.enemies.len();
        self.enemy_shielded.clear();
        self.enemy_shielded.resize(len, false);

        let aura_r2 = WARDEN_AURA_RADIUS * WARDEN_AURA_RADIUS;
        for w_idx in 0..len {
            let w = &self.enemies[w_idx];
            if !w.alive || w.kind != EnemyKind::Warden {
                continue;
            }
            let wpos = w.pos;
            self.grid.for_each_in_aabb(wpos, WARDEN_AURA_RADIUS, |idx| {
                if idx != w_idx {
                    let e = &self.enemies[idx];
                    if e.alive
                        && e.kind != EnemyKind::Warden
                        && e.pos.distance_squared(wpos) <= aura_r2
                    {
                        self.enemy_shielded[idx] = true;
                    }
                }
                true
            });
        }
    }

    /// Pure simulation tick decoupled from Macroquad input polling so tests can step frames directly.
    pub fn step_playing(&mut self, dt: f32, input: FrameInput, vp: Viewport) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let sim_start = std::time::Instant::now();

        let sfx_gain = self.settings.effective_sfx_gain();
        let shake_scale = self.settings.shake_scale();
        self.effects.set_particle_cap(self.settings.particle_cap());
        self.effects
            .set_ghost_cap(self.settings.effective_quality().ghost_cap());

        if input.pause_pressed {
            self.pause_run();
            return;
        }
        if input.dash_pressed {
            let dash_was_ready = self.player.dash_cd <= 0.0;
            if let Some((pos, dmg, rad)) = try_trigger_dash(
                &mut self.player,
                input.move_dir,
                self.meta.selected_ship,
                &self.sounds,
                &mut self.effects,
                sfx_gain,
                shake_scale,
            ) {
                self.spawn_mine(pos, dmg, rad);
            }
            if dash_was_ready {
                self.gamepad
                    .trigger_haptic(HapticEvent::Dash, self.settings.vibration);
            }
        }
        // Manual Overdrive activation (RT/R1 when charge is full, or F/RightShift)
        if input.overdrive_pressed
            && self.player.overdrive_charge >= 100.0
            && self.player.overdrive_timer <= 0.5
        {
            self.player.overdrive_charge = 0.0;
            let od_dur = 4.8 + self.meta.overdrive_lvl as f32 * 0.7;
            self.player.overdrive_timer = self.player.overdrive_timer.max(od_dur);
            let gold = Color::from_rgba(249, 200, 14, 255);
            self.effects
                .spawn_shockwave(self.player.pos, 240.0, gold, 0.44);
            self.effects.add_chroma_flash(0.85);
            self.effects.spawn_text(
                self.player.pos + vec2(0.0, -26.0),
                TextBuf::from_str_trunc("OVERDRIVE AKTYWNY!"),
                gold,
            );
            self.sounds.play(&self.sounds.lvlup, sfx_gain, 0.85);
            self.effects.add_shake(5.0, shake_scale);
            self.gamepad
                .trigger_haptic(HapticEvent::Overdrive, self.settings.vibration);
        }

        if self.effects.consume_hit_stop(dt) {
            return;
        }

        let diff = self.difficulty();
        let scenario = self.scenario();
        let stage = self.current_stage();
        self.player.tick_vitals(dt, self.meta.shield_lvl);
        if scenario.passive_overdrive_charge > 0.0 && self.player.overdrive_timer <= 0.0 {
            self.player.overdrive_charge =
                (self.player.overdrive_charge + scenario.passive_overdrive_charge * dt).min(100.0);
        }
        self.banner.tick(dt);
        if self.combo_timer > 0.0 {
            self.combo_timer -= dt;
            if self.combo_timer <= 0.0 {
                self.combo = 0;
            }
        }

        // Wave progression (22s waves)
        self.wave_timer += dt;
        if self.wave_timer >= WAVE_DURATION {
            self.wave_timer = 0.0;
            self.advance_wave(vp);
            if self.state != ScreenState::Playing {
                return;
            }
        }

        // Dynamic wave spawner (with Scenario & Stage composition)
        let spawn_rate = (wave_spawn_rate(self.wave, self.wave_event, diff)
            * scenario.spawn_rate_mult)
            .min(20.0);
        self.spawn_accum += dt * spawn_rate;
        while self.spawn_accum >= 1.0 {
            self.spawn_accum -= 1.0;
            let kind = roll_wave_enemy_kind_themed(
                self.wave,
                self.stage_level,
                self.wave_event,
                scenario,
                &mut self.rng,
            );
            self.spawn_enemy(kind, vp);
        }

        // Orbital Hazard Strikes (boosted by Stage & Meteor Swarm Scenario)
        tick_hazard_spawner(
            &mut self.hazards,
            &mut self.hazard_spawn_timer,
            dt,
            self.wave,
            self.wave_event,
            diff,
            scenario.hazard_rate_mult * stage.hazard_mult,
            scenario.force_early_hazards,
            self.player.pos,
            self.player.vel,
            &mut self.rng,
        );

        // Overload Beacon objective
        match self.beacon.tick(
            &mut self.beacon_spawn_timer,
            dt,
            self.player.pos,
            &mut self.rng,
        ) {
            BeaconTickEvent::Spawned => {
                if self.banner.timer <= 0.4 {
                    self.banner.show(
                        "PRZEKAZNIK MOCY AKTYWNY",
                        "PRZEJMIJ ZLOTY PUNKT NA RADARZE - OVERDRIVE + SHARDS",
                        3.0,
                        Color::from_rgba(249, 200, 14, 255),
                    );
                }
            }
            BeaconTickEvent::Captured => {
                self.complete_beacon();
                if self.state != ScreenState::Playing {
                    return;
                }
            }
            BeaconTickEvent::None | BeaconTickEvent::Expired => {}
        }

        // Player movement & spatial grid rebuild (once per frame)
        update_player_movement(
            &mut self.player,
            input.move_dir,
            self.meta.selected_ship,
            dt,
            &mut self.effects,
            &mut self.rng,
        );
        self.effects.record_ribbon(self.player.pos, dt);
        self.rebuild_spatial_grid();
        self.refresh_warden_shields();

        // Manual Supernova / EMP pulse (East/West on gamepad or Q/E on keyboard)
        if input.emp_pressed && self.player.manual_emp_cd <= 0.0 {
            self.player.manual_emp_cd = if self.player.has_evolution(EVO_EMP_SINGULARITY) {
                3.5
            } else {
                5.5
            };
            self.trigger_nova();
            self.effects.add_chroma_flash(0.75);
            self.sounds.play(&self.sounds.boom, sfx_gain, 0.72);
            self.effects.add_shake(5.5, shake_scale);
            self.gamepad
                .trigger_haptic(HapticEvent::EmpBlast, self.settings.vibration);
        }

        // Aiming & Primary weapon
        let nearest_pos = self
            .find_nearest_enemy_spatial(self.player.pos, 620.0, &[])
            .map(|idx| self.enemies[idx].pos);
        update_aim(
            &mut self.player,
            input.manual_aim_dir,
            nearest_pos,
            self.settings.auto_aim,
        );
        update_primary_weapon(
            &mut self.player,
            &mut self.bullets,
            &mut self.sounds,
            sfx_gain,
            self.settings.auto_aim,
            self.settings.auto_fire,
            input.fire_held,
            input.manual_aim_dir.is_some(),
            nearest_pos.is_some(),
            self.meta.overdrive_lvl,
            dt,
        );

        // Orbital saws (+ BURZA ORBITALNA evolution chain arcs)
        if self.player.orbit_count > 0 {
            let storm_evo = self.player.has_evolution(EVO_ORBITAL_STORM);
            self.player.orbit_angle += dt * if storm_evo { 4.4 } else { 3.6 };
            let count = self.player.orbit_count;
            let orbit_dmg = self.player.orbit_dmg * dt * 8.0;
            let blade_r = if storm_evo { 15.0 } else { 12.0 };
            let mut hit_buf = [0usize; 32];
            for i in 0..count {
                let a = self.player.orbit_angle + (i as f32 * std::f32::consts::TAU) / count as f32;
                let bpos = self.player.pos + Vec2::from_angle(a) * 74.0;
                let mut hit_len = 0_usize;
                self.grid.for_each_in_aabb(bpos, 56.0, |idx| {
                    let e = &self.enemies[idx];
                    if e.alive {
                        let rr = e.radius + blade_r;
                        if e.pos.distance_squared(bpos) < rr * rr && hit_len < hit_buf.len() {
                            hit_buf[hit_len] = idx;
                            hit_len += 1;
                        }
                    }
                    true
                });
                for &idx in &hit_buf[..hit_len] {
                    self.damage_enemy(idx, orbit_dmg, bpos, false);
                    if storm_evo && self.rng.next_f32() < 0.22 {
                        if let Some(chain_idx) =
                            self.find_nearest_enemy_spatial(bpos, 175.0, &[idx])
                        {
                            let cpos = self.enemies[chain_idx].pos;
                            self.effects.spawn_arc(bpos, cpos);
                            self.damage_enemy(chain_idx, orbit_dmg * 1.4, cpos, false);
                        }
                    }
                }
            }
        }

        // Chain Tesla
        if self.player.tesla_lvl > 0 {
            self.player.tesla_timer -= dt;
            if self.player.tesla_timer <= 0.0 {
                self.player.tesla_timer = (1.4 - self.player.tesla_lvl as f32 * 0.18).max(0.45);
                self.trigger_tesla();
            }
        }

        // EMP Nova
        if self.player.nova_lvl > 0 {
            self.player.nova_timer -= dt;
            if self.player.nova_timer <= 0.0 {
                let base_cd = (4.5 - self.player.nova_lvl as f32 * 0.45).max(1.8);
                self.player.nova_timer = if self.player.has_evolution(EVO_EMP_SINGULARITY) {
                    (base_cd * 0.70).max(1.25)
                } else {
                    base_cd
                };
                self.trigger_nova();
            }
        }

        // Player bullets + spatial grid collisions (+ AEGIS ricochet)
        let arena_r2 = ARENA_RADIUS * ARENA_RADIUS;
        let mut bi = self.bullets.len();
        let mut bullet_hits = [0usize; 16];
        while bi > 0 {
            bi -= 1;
            let vel = self.bullets[bi].vel;
            self.bullets[bi].pos += vel * dt;
            self.bullets[bi].life -= dt;
            let bpos = self.bullets[bi].pos;
            if self.bullets[bi].life <= 0.0 || bpos.length_squared() > arena_r2 {
                self.bullets.swap_remove(bi);
                continue;
            }
            let bdmg = self.bullets[bi].dmg;
            let pierce = self.bullets[bi].pierce.max(1) as usize;
            let max_hits = pierce.min(bullet_hits.len());
            let mut hit_len = 0_usize;

            self.grid.for_each_in_aabb(bpos, 45.0, |idx| {
                let e = &self.enemies[idx];
                if e.alive {
                    let rr = e.radius + 7.0;
                    if e.pos.distance_squared(bpos) < rr * rr {
                        bullet_hits[hit_len] = idx;
                        hit_len += 1;
                        if hit_len >= max_hits {
                            return false;
                        }
                    }
                }
                true
            });

            if hit_len > 0 {
                for &idx in &bullet_hits[..hit_len] {
                    self.damage_enemy(idx, bdmg, bpos, true);
                }
                self.bullets[bi].pierce -= hit_len as i32;
                if self.bullets[bi].pierce <= 0 {
                    if self.bullets[bi].bounces > 0 {
                        if let Some(next_idx) =
                            self.find_nearest_enemy_spatial(bpos, 280.0, &bullet_hits[..hit_len])
                        {
                            let to_next = self.enemies[next_idx].pos - bpos;
                            let d2 = to_next.length_squared();
                            if d2 > 1.0 {
                                let spd = self.bullets[bi].vel.length().max(760.0);
                                self.bullets[bi].vel = (to_next / d2.sqrt()) * spd;
                                self.bullets[bi].bounces -= 1;
                                self.bullets[bi].pierce = 1;
                                self.bullets[bi].life = self.bullets[bi].life.max(0.45);
                                self.effects.spawn_arc(bpos, self.enemies[next_idx].pos);
                                continue;
                            }
                        }
                    }
                    self.bullets.swap_remove(bi);
                }
            }
        }

        // Phantom Wraith proximity plasma mines
        let mut mi = self.mines.len();
        while mi > 0 {
            mi -= 1;
            self.mines[mi].life -= dt;
            let mpos = self.mines[mi].pos;
            let near = self.find_nearest_enemy_spatial(mpos, 62.0, &[]).is_some();
            if near || self.mines[mi].life <= 0.0 {
                self.detonate_mine(mi);
            }
        }

        // Single conditional compaction pass before AI update, then AI update
        self.compact_dead_enemies();
        let ai_outcome = update_enemies_ai(
            &mut self.enemies,
            &mut self.e_bullets,
            &mut self.effects,
            &self.sounds,
            sfx_gain,
            self.player.pos,
            self.player.dash_timer > 0.0,
            self.wave,
            diff,
            dt,
        );
        if ai_outcome.any_died {
            self.enemies_dirty = true;
        }
        // Spawn Warden micro-drones (fast, compact Swarmer units)
        for &dpos in &ai_outcome.drone_spawns[..ai_outcome.drone_spawn_len] {
            if self.enemies.len() < MAX_ENEMIES {
                let before = self.enemies.len();
                self.spawn_enemy_at(EnemyKind::Swarmer, clamp_to_arena(dpos, 25.0), false);
                if self.enemies.len() > before {
                    if let Some(drone) = self.enemies.last_mut() {
                        drone.radius = 9.0;
                        drone.speed *= 1.25;
                        drone.hp *= 0.65;
                        drone.max_hp *= 0.65;
                    }
                }
            }
        }
        if ai_outcome.player_pull.length_squared() > 0.0 {
            self.player.pos = clamp_to_arena(self.player.pos + ai_outcome.player_pull, 18.0);
        }
        if ai_outcome.player_damage > 0.0
            && self.damage_player(ai_outcome.player_damage, ai_outcome.player_shake)
        {
            return;
        }
        self.compact_dead_enemies();

        // Enemy bullets vs player
        let eb_hits = update_enemy_bullets(
            &mut self.e_bullets,
            self.player.pos,
            self.player.dash_timer > 0.0,
            dt,
            &mut self.effects,
            &mut self.rng,
        );
        if eb_hits.damage > 0.0 && self.damage_player(eb_hits.damage, eb_hits.shake) {
            return;
        }

        // Orbital Hazard detonations vs player
        let hz_hits = update_hazards(
            &mut self.hazards,
            self.player.pos,
            self.player.dash_timer > 0.0,
            dt,
            &mut self.effects,
            &self.sounds,
            sfx_gain,
            &mut self.rng,
        );
        if hz_hits.damage > 0.0 && self.damage_player(hz_hits.damage, hz_hits.shake) {
            return;
        }

        // Gems & XP level-up
        let pickups = update_gems(
            &mut self.gems,
            self.player.pos,
            self.player.magnet_radius,
            self.player.greed_mult,
            self.combo,
            dt,
        );
        if pickups.xp_gained > 0.0 || pickups.shards_gained > 0 {
            self.xp += pickups.xp_gained;
            self.xp_popup_accum += pickups.xp_gained;
            self.run_shards = self.run_shards.saturating_add(pickups.shards_gained);
            self.shard_popup_accum = self.shard_popup_accum.saturating_add(pickups.shards_gained);

            if self.xp >= self.next_xp {
                self.xp -= self.next_xp;
                self.level = self.level.saturating_add(1);
                self.next_xp = next_level_xp(self.level);
                self.sounds.play(&self.sounds.lvlup, sfx_gain, 0.8);
                self.effects.spawn_shockwave(
                    self.player.pos,
                    175.0,
                    Color::from_rgba(125, 249, 255, 255),
                    0.42,
                );
                self.roll_levelup();
                return;
            }
        }

        // Batched crisp floating +XP / +SHARD popups
        if self.pickup_popup_timer > 0.0 {
            self.pickup_popup_timer = (self.pickup_popup_timer - dt).max(0.0);
        }
        if self.pickup_popup_timer <= 0.0
            && (self.shard_popup_accum > 0 || self.xp_popup_accum >= 6.0)
        {
            let ppos = self.player.pos;
            if self.shard_popup_accum > 0 {
                let amt = self.shard_popup_accum;
                self.shard_popup_accum = 0;
                let mut tb = TextBuf::<32>::new();
                let _ = write!(&mut tb, "+{} SHARD", amt);
                self.effects.spawn_text(
                    ppos + vec2(self.rng.range_f32(-12.0, 12.0), -30.0),
                    tb,
                    Color::from_rgba(249, 200, 14, 255),
                );
            }
            if self.xp_popup_accum >= 6.0 {
                let amt = self.xp_popup_accum.round() as u32;
                self.xp_popup_accum = 0.0;
                let mut tb = TextBuf::<32>::new();
                let _ = write!(&mut tb, "+{} XP", amt);
                self.effects.spawn_text(
                    ppos + vec2(self.rng.range_f32(-14.0, 14.0), -18.0),
                    tb,
                    Color::from_rgba(125, 249, 255, 255),
                );
            }
            self.pickup_popup_timer = 0.16;
        }

        // Update VFX and record rolling performance metrics (including actual simulation step time)
        self.effects.update(dt);
        #[cfg(not(target_arch = "wasm32"))]
        let sim_ms = sim_start.elapsed().as_secs_f32() * 1000.0;
        #[cfg(target_arch = "wasm32")]
        let sim_ms = 0.0_f32;
        self.metrics.record_frame_with_sim(
            dt,
            sim_ms,
            self.enemies.len(),
            self.bullets.len(),
            self.e_bullets.len(),
            self.effects.particles.len(),
            self.grid.occupied_cells(),
        );
    }

    pub fn trigger_tesla(&mut self) {
        let mut cur = self.player.pos;
        let mut hit = [0usize; 16];
        let mut hit_len = 0_usize;
        let jumps = ((2 + self.player.tesla_lvl) as usize).min(hit.len());
        let dmg = self.player.bullet_dmg * (0.8 + self.player.tesla_lvl as f32 * 0.25);

        for _ in 0..jumps {
            if let Some(idx) = self.find_nearest_enemy_spatial(cur, 260.0, &hit[..hit_len]) {
                hit[hit_len] = idx;
                hit_len += 1;
                let target_pos = self.enemies[idx].pos;
                self.effects.spawn_arc(cur, target_pos);
                self.damage_enemy(idx, dmg, target_pos, true);
                cur = target_pos;
            } else {
                break;
            }
        }
    }

    pub fn trigger_nova(&mut self) {
        let singularity = self.player.has_evolution(EVO_EMP_SINGULARITY);
        let base_rad = if self.player.nova_lvl > 0 {
            145.0 + self.player.nova_lvl as f32 * 28.0 + self.meta.supernova_lvl as f32 * 14.0
        } else {
            120.0 + self.meta.supernova_lvl as f32 * 14.0
        };
        let rad = if singularity {
            base_rad * 1.45
        } else {
            base_rad
        };
        let ppos = self.player.pos;
        self.effects.spawn_shockwave(
            ppos,
            rad,
            if singularity {
                Color::from_rgba(249, 200, 14, 255)
            } else {
                Color::from_rgba(184, 41, 234, 255)
            },
            0.38,
        );

        if self.meta.supernova_lvl > 0 || singularity {
            let clear_r = rad + 45.0;
            let clear_r2 = clear_r * clear_r;
            self.e_bullets
                .retain(|eb| eb.pos.distance_squared(ppos) > clear_r2);
            self.effects
                .spawn_ring(ppos, clear_r, Color::from_rgba(125, 249, 255, 255), 0.28);
        }

        let base_dmg = self.player.bullet_dmg
            * (1.1 + self.player.nova_lvl as f32 * 0.35 + self.meta.supernova_lvl as f32 * 0.12);
        let dmg = if singularity {
            base_dmg * 1.85
        } else {
            base_dmg
        };
        let mut targets = [0usize; 96];
        let mut target_len = 0_usize;

        self.grid.for_each_in_aabb(ppos, rad + 40.0, |i| {
            let e = &self.enemies[i];
            if e.alive {
                let rr = rad + e.radius;
                if e.pos.distance_squared(ppos) < rr * rr && target_len < targets.len() {
                    targets[target_len] = i;
                    target_len += 1;
                }
            }
            true
        });

        for &i in &targets[..target_len] {
            if !self.enemies[i].alive {
                continue;
            }
            let diff = self.enemies[i].pos - ppos;
            let d2 = diff.length_squared();
            if d2 > 0.01 {
                self.enemies[i].pos =
                    clamp_to_arena(self.enemies[i].pos + (diff / d2.sqrt()) * 95.0, 20.0);
            }
            let epos = self.enemies[i].pos;
            self.damage_enemy(i, dmg, epos, true);
        }
    }

    pub fn damage_enemy(&mut self, idx: usize, raw_dmg: f32, hit_pos: Vec2, show_num: bool) {
        if idx >= self.enemies.len() || !self.enemies[idx].alive {
            return;
        }
        // Warden protective aura reduces damage taken by nearby allies by 40%.
        let shielded = idx < self.enemy_shielded.len() && self.enemy_shielded[idx];
        let effective_raw = if shielded { raw_dmg * 0.60 } else { raw_dmg };
        let roll = roll_hit_damage(
            effective_raw,
            self.player.crit_chance,
            show_num,
            &mut self.rng,
        );
        if roll.damage <= 0.0 {
            return;
        }

        self.enemies[idx].hp -= roll.damage;
        self.enemies[idx].flash = 0.075;
        if show_num && self.settings.dmg_nums {
            let col = if shielded {
                Color::from_rgba(0, 235, 195, 255)
            } else if roll.is_crit || roll.damage >= 35.0 {
                Color::from_rgba(249, 200, 14, 255)
            } else {
                WHITE
            };
            let pos = self.enemies[idx].pos
                + vec2(self.rng.range_f32(-8.0, 8.0), -self.enemies[idx].radius);
            let mut tb = TextBuf::<32>::new();
            if roll.is_crit {
                let _ = write!(&mut tb, "{}!", roll.damage.ceil() as i32);
            } else {
                let _ = write!(&mut tb, "{}", roll.damage.ceil() as i32);
            }
            self.effects.spawn_text(pos, tb, col);
        }

        if self.enemies[idx].hp <= 0.0 && self.enemies[idx].alive {
            self.enemies[idx].alive = false;
            self.enemies_dirty = true;
            self.kills = self.kills.saturating_add(1);
            self.combo = self.combo.saturating_add(1);
            self.combo_timer = 3.2;

            let kind = self.enemies[idx].kind;
            let elite = self.enemies[idx].elite;
            let epos = self.enemies[idx].pos;
            let erad = self.enemies[idx].radius;
            let e_angle = self.enemies[idx].angle;

            // Build manual Overdrive charge on kills
            let od_gain = match kind {
                EnemyKind::Boss => 35.0,
                EnemyKind::Warden | EnemyKind::Vortex => 12.0,
                _ if elite => 10.0,
                _ => 3.5,
            };
            self.player.overdrive_charge = (self.player.overdrive_charge + od_gain).min(100.0);

            let sfx_gain = self.settings.effective_sfx_gain();
            self.sounds.play_boom_throttled(
                sfx_gain,
                if kind == EnemyKind::Boss {
                    1.0
                } else if elite || kind == EnemyKind::Warden {
                    0.8
                } else {
                    0.6
                },
            );
            self.effects.add_shake(
                if kind == EnemyKind::Boss {
                    12.0
                } else if elite || kind == EnemyKind::Warden {
                    6.5
                } else {
                    3.5
                },
                self.settings.shake_scale(),
            );
            if kind == EnemyKind::Boss {
                self.effects.add_hit_stop(0.055, self.settings.hit_stop);
                self.gamepad
                    .trigger_haptic(HapticEvent::BossKill, self.settings.vibration);
            } else if elite {
                self.effects.add_hit_stop(0.024, self.settings.hit_stop);
                self.gamepad
                    .trigger_haptic(HapticEvent::EliteKill, self.settings.vibration);
            }

            let col = kind.base_color(false);
            if kind == EnemyKind::Boss || elite || kind == EnemyKind::Warden {
                self.effects.spawn_shockwave(
                    epos,
                    erad * if kind == EnemyKind::Boss { 3.8 } else { 3.0 },
                    col,
                    0.34,
                );
            } else {
                self.effects.spawn_ring(epos, erad * 2.5, col, 0.24);
            }

            let base_count = if kind == EnemyKind::Boss {
                28
            } else if elite || kind == EnemyKind::Warden {
                15
            } else {
                9
            };
            let count = self.effects.scaled_burst_count(base_count);
            for _ in 0..count {
                let a = self.rng.range_f32(0.0, std::f32::consts::TAU);
                let spd = self.rng.range_f32(70.0, 290.0);
                self.effects.spawn_particle(
                    epos,
                    Vec2::from_angle(a) * spd,
                    self.rng.range_f32(0.25, 0.5),
                    3.5,
                    col,
                );
            }

            if kind == EnemyKind::Boss {
                for _ in 0..4 {
                    let off = vec2(
                        self.rng.range_f32(-26.0, 26.0),
                        self.rng.range_f32(-26.0, 26.0),
                    );
                    self.spawn_enemy_at(EnemyKind::Swarmer, epos + off, false);
                }
                if self.meta.overdrive_lvl > 0 {
                    let od = 3.5 + self.meta.overdrive_lvl as f32 * 0.45;
                    self.player.overdrive_timer = self.player.overdrive_timer.max(od);
                    self.effects.spawn_text(
                        epos + vec2(0.0, -24.0),
                        TextBuf::from_str_trunc("BOSS OVERDRIVE!"),
                        Color::from_rgba(249, 200, 14, 255),
                    );
                }
            } else if kind == EnemyKind::Bomber {
                let pellets = if elite { 8 } else { 6 };
                let b_spd = 230.0 + (self.wave as f32 * 8.0).min(110.0);
                let b_dmg = 11.0
                    * (1.0 + self.wave.saturating_sub(1) as f32 * 0.14)
                    * self.difficulty().dmg_mult;
                for p in 0..pellets {
                    let a = e_angle + (p as f32 * std::f32::consts::TAU) / pellets as f32;
                    self.spawn_e_bullet(epos, Vec2::from_angle(a) * b_spd, b_dmg, 4.8);
                }
            }

            let reward = roll_kill_reward(kind, elite, &mut self.rng);
            let endless_mult = EndlessMultipliers::for_loop(self.endless_loop).reward_mult;
            let final_xp = (reward.xp * endless_mult).round();
            let final_shard = if reward.shard > 0 {
                ((reward.shard as f32 * endless_mult).round() as u32).max(1)
            } else {
                0
            };
            self.spawn_gem(epos, final_xp, final_shard);

            // Final Campaign Overlord Boss defeated -> offer Extract vs Endless Sector!
            if kind == EnemyKind::Boss
                && self.wave == final_campaign_wave()
                && !self.endless_mode
                && !self
                    .enemies
                    .iter()
                    .any(|e| e.alive && e.kind == EnemyKind::Boss)
            {
                self.touch.clear();
                self.ui_focus.sector_clear_idx = 0;
                self.sounds
                    .play(&self.sounds.lvlup, self.settings.effective_sfx_gain(), 1.0);
                self.state = ScreenState::SectorClear;
            }
        } else {
            let sfx_gain = self.settings.effective_sfx_gain();
            if roll.is_crit {
                self.sounds.play_crit_throttled(sfx_gain);
            } else {
                self.sounds.play_hit_throttled(sfx_gain);
            }
            self.effects.spawn_particle(
                hit_pos,
                vec2(
                    self.rng.range_f32(-70.0, 70.0),
                    self.rng.range_f32(-70.0, 70.0),
                ),
                0.14,
                2.5,
                WHITE,
            );
        }
    }

    pub fn damage_player(&mut self, amount: f32, shake_amt: f32) -> bool {
        let out = apply_player_damage(&mut self.player, amount);
        // AEGIS BASTION recovers its energy barrier faster after absorbing a hit.
        if self.meta.selected_ship == 4 && self.player.shield_delay > 2.2 {
            self.player.shield_delay = 2.2;
        }
        if out.shield_absorbed >= 3.0 {
            self.sounds
                .play_shield_hit_throttled(self.settings.effective_sfx_gain());
            self.effects.spawn_ring(
                self.player.pos,
                34.0,
                Color::from_rgba(125, 249, 255, 255),
                0.18,
            );
        }
        let shake_scale = self.settings.shake_scale();
        if out.hp_lost <= 0.0 {
            if out.shield_absorbed > 0.0 {
                self.effects.add_shake(shake_amt * 0.45, shake_scale);
                self.gamepad
                    .trigger_haptic(HapticEvent::ShieldHit, self.settings.vibration);
            }
            return false;
        }

        self.effects.hurt_flash = (self.effects.hurt_flash + 0.45).min(1.0);
        self.effects.add_shake(shake_amt, shake_scale);
        self.gamepad
            .trigger_haptic(HapticEvent::PlayerHullHit, self.settings.vibration);
        if out.lethal {
            self.finish_run(false);
            return true;
        }
        false
    }

    pub fn spawn_e_bullet(&mut self, pos: Vec2, vel: Vec2, dmg: f32, radius: f32) {
        if self.e_bullets.len() >= MAX_EBULLETS {
            return;
        }
        self.e_bullets.push(EnemyBullet {
            pos,
            vel,
            dmg,
            life: 3.6,
            radius,
        });
    }

    pub fn spawn_mine(&mut self, pos: Vec2, dmg: f32, radius: f32) {
        if self.mines.len() >= MAX_MINES {
            self.detonate_mine(0);
        }
        self.mines.push(Mine {
            pos,
            life: 9.0,
            dmg,
            radius,
        });
    }

    pub fn detonate_mine(&mut self, idx: usize) {
        if idx >= self.mines.len() {
            return;
        }
        let m = self.mines.swap_remove(idx);
        let purple = Color::from_rgba(184, 41, 234, 255);
        self.effects.spawn_ring(m.pos, m.radius, purple, 0.34);
        self.sounds
            .play(&self.sounds.boom, self.settings.effective_sfx_gain(), 0.7);
        let burst = self.effects.scaled_burst_count(12);
        for _ in 0..burst {
            let a = self.rng.range_f32(0.0, std::f32::consts::TAU);
            let spd = self.rng.range_f32(80.0, 260.0);
            self.effects
                .spawn_particle(m.pos, Vec2::from_angle(a) * spd, 0.32, 3.5, purple);
        }

        let mut targets = [0usize; 64];
        let mut target_len = 0_usize;
        self.grid.for_each_in_aabb(m.pos, m.radius + 42.0, |i| {
            let e = &self.enemies[i];
            if e.alive {
                let rr = m.radius + e.radius;
                if e.pos.distance_squared(m.pos) <= rr * rr && target_len < targets.len() {
                    targets[target_len] = i;
                    target_len += 1;
                }
            }
            true
        });
        for &i in &targets[..target_len] {
            self.damage_enemy(i, m.dmg, m.pos, true);
        }

        let clear_r2 = (m.radius + 18.0) * (m.radius + 18.0);
        self.e_bullets
            .retain(|eb| eb.pos.distance_squared(m.pos) > clear_r2);
    }

    pub fn spawn_enemy(&mut self, kind: EnemyKind, vp: Viewport) {
        let pos = compute_spawn_position(self.player.pos, vp, &mut self.rng);
        self.spawn_enemy_at(kind, pos, true);
    }

    pub fn spawn_enemy_at(&mut self, kind: EnemyKind, pos: Vec2, allow_elite: bool) {
        if self.enemies.len() >= MAX_ENEMIES {
            return;
        }
        let diff = self.difficulty();
        let scenario = self.scenario();
        let mut enemy = create_enemy(kind, pos, self.wave, diff, allow_elite, &mut self.rng);
        // Apply Scenario enemy mutators (Glass Cannon speed, Reactor Overload extra elites)
        enemy.speed *= scenario.enemy_speed_mult;
        if allow_elite
            && !enemy.elite
            && kind != EnemyKind::Boss
            && scenario.elite_chance_bonus > 0.0
            && self.rng.next_f32() < scenario.elite_chance_bonus
        {
            enemy.elite = true;
            enemy.max_hp *= 2.2;
            enemy.hp = enemy.max_hp;
            enemy.speed *= 1.15;
            enemy.radius *= 1.26;
        }
        if self.endless_loop > 0 {
            let em = EndlessMultipliers::for_loop(self.endless_loop);
            enemy.hp *= em.hp_mult;
            enemy.max_hp *= em.hp_mult;
            enemy.speed *= em.speed_mult;
        }
        if kind == EnemyKind::Warden {
            self.sounds.play(
                &self.sounds.warden_cue,
                self.settings.effective_sfx_gain(),
                0.45,
            );
        }
        self.enemies.push(enemy);
    }

    pub fn spawn_gem(&mut self, pos: Vec2, xp: f32, shard: u32) {
        if self.gems.len() >= MAX_GEMS {
            return;
        }
        self.gems.push(Gem { pos, xp, shard });
    }
}
