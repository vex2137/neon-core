//! Integration, regression, determinism, and simulation performance benchmark tests.

use crate::combat::Bullet;
use crate::enemies::EnemyKind;
use crate::game::{Game, ScreenState, Viewport};
use crate::input::FrameInput;
use crate::persistence::MetaSave;
use crate::progression::WAVE_DURATION;
use macroquad::math::{vec2, Vec2};

#[test]
fn full_simulation_is_deterministic_for_identical_seeds_and_inputs() {
    let vp = Viewport::from_dimensions(2400.0, 1080.0);
    let mut a = Game::new_headless(2026, MetaSave::default());
    let mut b = Game::new_headless(2026, MetaSave::default());
    a.start_run(vp);
    b.start_run(vp);

    let input = FrameInput {
        move_dir: vec2(0.8, -0.6).normalize(),
        manual_aim_dir: None,
        fire_held: false,
        dash_pressed: false,
        emp_pressed: false,
        overdrive_pressed: false,
        pause_pressed: false,
    };

    for step in 0..180 {
        let mut frame_in = input;
        if step == 45 {
            frame_in.dash_pressed = true;
        }
        a.step_playing(1.0 / 60.0, frame_in, vp);
        b.step_playing(1.0 / 60.0, frame_in, vp);
        if a.state == ScreenState::LevelUp {
            let pick = a.level_choices[0].id;
            a.apply_upgrade(pick);
            b.apply_upgrade(pick);
        }
    }

    assert_eq!(a.player.pos, b.player.pos);
    assert_eq!(a.kills, b.kills);
    assert_eq!(a.enemies.len(), b.enemies.len());
    assert_eq!(a.run_shards, b.run_shards);
    assert_eq!(a.level, b.level);
}

#[test]
fn dead_enemies_do_not_take_damage_or_award_double_kills() {
    let vp = Viewport::from_dimensions(1280.0, 720.0);
    let mut game = Game::new_headless(77, MetaSave::default());
    game.start_run(vp);
    game.enemies.clear();
    game.spawn_enemy_at(EnemyKind::Swarmer, vec2(80.0, 0.0), false);
    assert_eq!(game.enemies.len(), 1);

    game.damage_enemy(0, 500.0, vec2(80.0, 0.0), false);
    assert!(!game.enemies[0].alive);
    assert_eq!(game.kills, 1);

    // Calling damage_enemy again on the dead index must be a complete no-op.
    game.damage_enemy(0, 500.0, vec2(80.0, 0.0), false);
    assert_eq!(game.kills, 1);
    assert_eq!(game.gems.len(), 1);
}

#[test]
fn bullet_collision_kills_enemy_and_consumes_pierce() {
    let vp = Viewport::from_dimensions(1280.0, 720.0);
    let mut game = Game::new_headless(99, MetaSave::default());
    game.start_run(vp);
    game.enemies.clear();
    game.player.fire_cd = 1.0;
    game.spawn_enemy_at(EnemyKind::Swarmer, vec2(100.0, 0.0), false);
    game.bullets.push(Bullet {
        pos: vec2(96.0, 0.0),
        vel: vec2(400.0, 0.0),
        dmg: 100.0,
        life: 1.0,
        pierce: 1,
        bounces: 0,
        evolved: false,
    });

    game.step_playing(1.0 / 60.0, FrameInput::default(), vp);
    assert_eq!(game.kills, 1);
    assert!(game.bullets.is_empty());
    assert_eq!(game.gems.len(), 1);
}

#[test]
fn wave_progression_advances_after_wave_duration_and_spawns_boss_on_wave_3() {
    let vp = Viewport::from_dimensions(1280.0, 720.0);
    let mut game = Game::new_headless(333, MetaSave::default());
    game.start_run(vp);
    assert_eq!(game.wave, 1);

    game.wave_timer = WAVE_DURATION - 0.01;
    game.step_playing(0.02, FrameInput::default(), vp);
    assert_eq!(game.wave, 2);

    game.wave_timer = WAVE_DURATION - 0.01;
    game.step_playing(0.02, FrameInput::default(), vp);
    assert_eq!(game.wave, 3);
    assert!(game.enemies.iter().any(|e| e.kind == EnemyKind::Boss));
}

#[test]
fn dash_grants_invulnerability_against_enemy_bullets_and_hazards() {
    let vp = Viewport::from_dimensions(1280.0, 720.0);
    let mut game = Game::new_headless(55, MetaSave::default());
    game.start_run(vp);
    game.enemies.clear();
    let start_hp = game.player.hp;

    // Trigger dash on this frame while an enemy bullet sits directly on top of player.
    game.spawn_e_bullet(Vec2::ZERO, Vec2::ZERO, 50.0, 12.0);
    let input = FrameInput {
        move_dir: vec2(1.0, 0.0),
        dash_pressed: true,
        ..FrameInput::default()
    };
    game.step_playing(1.0 / 60.0, input, vp);
    assert_eq!(game.player.hp, start_hp);
    assert!(game.player.dash_timer > 0.0);
    assert!(game.player.dash_cd > 0.0);
}

#[test]
fn level_up_clears_active_touch_sticks_regression() {
    let vp = Viewport::from_dimensions(1280.0, 720.0);
    let mut game = Game::new_headless(88, MetaSave::default());
    game.start_run(vp);
    game.touch.left_stick.touch_id = Some(42);
    game.touch.left_stick.dir = vec2(1.0, 0.0);

    game.roll_levelup();
    assert_eq!(game.state, ScreenState::LevelUp);
    assert_eq!(game.touch.left_stick.touch_id, None);
    assert_eq!(game.touch.left_stick.dir, Vec2::ZERO);
}

#[test]
fn chain_tesla_and_emp_nova_damage_nearby_enemies_without_panicking() {
    let vp = Viewport::from_dimensions(1280.0, 720.0);
    let mut game = Game::new_headless(1234, MetaSave::default());
    game.start_run(vp);
    game.enemies.clear();
    game.player.tesla_lvl = 3;
    game.player.nova_lvl = 2;

    for i in 0..8 {
        let a = i as f32 * std::f32::consts::TAU / 8.0;
        game.spawn_enemy_at(EnemyKind::Tank, Vec2::from_angle(a) * 110.0, false);
    }
    game.rebuild_spatial_grid();

    let hp_before: f32 = game.enemies.iter().map(|e| e.hp).sum();
    game.trigger_tesla();
    game.trigger_nova();
    let hp_after: f32 = game.enemies.iter().map(|e| e.hp).sum();
    assert!(hp_after < hp_before);
    assert!(!game.effects.arcs.is_empty());
}

#[test]
fn benchmark_heavy_combat_simulation_step() {
    let vp = Viewport::from_dimensions(2400.0, 1080.0);
    let meta = MetaSave {
        drone_lvl: 4,
        supernova_lvl: 6,
        start_salvo_lvl: 4,
        shield_lvl: 5,
        ..MetaSave::default()
    };
    let mut game = Game::new_headless(202601, meta);
    game.start_run(vp);

    // Populate heavy combat scenario: 300 enemies, 180 bullets, 120 enemy bullets.
    for i in 0..300 {
        let a = i as f32 * 0.21;
        let r = 180.0 + (i % 15) as f32 * 45.0;
        let kind = EnemyKind::from_u8((i % 7) as u8);
        game.spawn_enemy_at(kind, Vec2::from_angle(a) * r, true);
    }
    for i in 0..120 {
        let a = i as f32 * 0.3;
        game.spawn_e_bullet(
            Vec2::from_angle(a) * 400.0,
            Vec2::from_angle(a + 2.0) * 200.0,
            10.0,
            5.0,
        );
    }

    let input = FrameInput {
        move_dir: vec2(0.7, 0.7).normalize(),
        ..FrameInput::default()
    };
    let frames = 240;
    let t0 = std::time::Instant::now();
    for _ in 0..frames {
        game.player.hp = game.player.max_hp; // keep alive for full benchmark
        game.step_playing(1.0 / 60.0, input, vp);
        if game.state == ScreenState::LevelUp {
            game.apply_upgrade(game.level_choices[0].id);
        }
    }
    let elapsed = t0.elapsed();
    let avg_us = elapsed.as_secs_f64() * 1_000_000.0 / frames as f64;
    println!(
        "[BENCH] heavy_combat_300_enemies: {} frames in {:.2} ms (avg {:.1} us/frame, kills={}, grid_cells={})",
        frames,
        elapsed.as_secs_f64() * 1000.0,
        avg_us,
        game.kills,
        game.grid.occupied_cells()
    );
    // Sanity check: simulation stays well under a 16.6ms 60fps budget even in debug mode.
    assert!(avg_us < 16_000.0);
}

#[test]
fn benchmark_textbuf_vs_heap_string_and_spatial_grid_vs_linear() {
    use crate::effects::TextBuf;
    use crate::rng::GameRng;
    use crate::world::SpatialGrid;
    use std::fmt::Write;
    use std::hint::black_box;

    // 1. Hot-path formatting: heap `format!` (before) vs stack `TextBuf` (after)
    let iters = 50_000_usize;
    let t_heap = std::time::Instant::now();
    let mut heap_bytes = 0_usize;
    for i in 0..iters {
        let s = format!("HULL {}/{} | {}!", i % 300, 300, i % 999);
        heap_bytes += black_box(s.len());
    }
    let heap_us = t_heap.elapsed().as_secs_f64() * 1_000_000.0;

    let t_stack = std::time::Instant::now();
    let mut stack_bytes = 0_usize;
    for i in 0..iters {
        let mut tb = TextBuf::<32>::new();
        let _ = write!(&mut tb, "HULL {}/{} | {}!", i % 300, 300, i % 999);
        stack_bytes += black_box(tb.as_str().len());
    }
    let stack_us = t_stack.elapsed().as_secs_f64() * 1_000_000.0;
    assert_eq!(heap_bytes, stack_bytes);

    // 2. Local bullet-vs-enemy queries: linear O(N) scan vs SpatialGrid O(1) cell lookup
    let mut rng = GameRng::seeded(555);
    let enemies: Vec<Vec2> = (0..400)
        .map(|_| {
            vec2(
                rng.range_f32(-2600.0, 2600.0),
                rng.range_f32(-2600.0, 2600.0),
            )
        })
        .collect();
    let queries: Vec<Vec2> = (0..200)
        .map(|_| {
            vec2(
                rng.range_f32(-2600.0, 2600.0),
                rng.range_f32(-2600.0, 2600.0),
            )
        })
        .collect();
    let mut grid = SpatialGrid::with_capacity(420);
    grid.rebuild(enemies.iter().enumerate().map(|(i, &p)| (i, true, p)));

    let rounds = 200;
    let t_lin = std::time::Instant::now();
    let mut lin_hits = 0_usize;
    for _ in 0..rounds {
        for &q in &queries {
            for &ep in &enemies {
                if ep.distance_squared(q) < 45.0 * 45.0 {
                    lin_hits += 1;
                }
            }
        }
    }
    let lin_us = t_lin.elapsed().as_secs_f64() * 1_000_000.0;

    let t_grid = std::time::Instant::now();
    let mut grid_hits = 0_usize;
    for _ in 0..rounds {
        for &q in &queries {
            grid.for_each_in_aabb(q, 45.0, |idx| {
                if enemies[idx].distance_squared(q) < 45.0 * 45.0 {
                    grid_hits += 1;
                }
                true
            });
        }
    }
    let grid_us = t_grid.elapsed().as_secs_f64() * 1_000_000.0;
    assert_eq!(lin_hits, grid_hits);

    println!(
        "[BENCH] formatting ({} iters): heap String={:.1} us vs stack TextBuf={:.1} us ({:.2}x faster)",
        iters,
        heap_us,
        stack_us,
        heap_us / stack_us.max(1.0)
    );
    println!(
        "[BENCH] 400-enemy x 200-bullet queries ({} rounds): linear={:.1} us vs SpatialGrid={:.1} us ({:.2}x faster, hits={})",
        rounds,
        lin_us,
        grid_us,
        lin_us / grid_us.max(1.0),
        grid_hits
    );
}

#[test]
fn mid_run_save_and_resume_preserves_full_state_and_determinism() {
    use crate::persistence::run_save::{delete_run_save_at, RunSnapshot};
    use crate::world::hazards::spawn_hazard;

    let vp = Viewport::from_dimensions(2400.0, 1080.0);
    let meta = MetaSave {
        selected_ship: 3, // Phantom Wraith
        unlocked_ships_mask: 0b1111,
        difficulty: 1, // Hardcore
        shield_lvl: 3,
        ..MetaSave::default()
    };
    let mut original = Game::new_headless(424242, meta);
    original.start_run(vp);
    original.wave = 4;
    original.wave_timer = 11.5;
    original.level = 5;
    original.xp = 42.25;
    original.next_xp = 110.0;
    original.combo = 9;
    original.combo_timer = 2.4;
    original.run_shards = 135;
    original.kills = 47;
    original.player.pos = vec2(220.0, -145.0);
    original.player.vel = vec2(60.0, -30.0);
    original.player.hp = 82.0;
    original.player.shield = 44.0;
    original.player.apply_upgrade(4); // Orbital Saws
    original.player.apply_upgrade(5); // Chain Tesla
    original.player.apply_upgrade(6); // EMP Nova
    original.spawn_mine(vec2(180.0, -100.0), 90.0, 138.0);
    spawn_hazard(&mut original.hazards, vec2(260.0, -90.0), 70.0, 1.1, 30.0);
    original
        .beacon
        .spawn_near(original.player.pos, &mut original.rng);
    original.spawn_enemy_at(EnemyKind::Boss, vec2(450.0, -140.0), false);

    let dir = std::env::temp_dir().join(format!("neon_core_run_rt_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("neon_core_run.dat");

    let snap = original.capture_run_snapshot();
    snap.save_to_path(&path).expect("save mid-run snapshot");

    let loaded = RunSnapshot::load_from_path(&path).expect("load mid-run snapshot");
    let mut resumed = Game::new_headless(1, MetaSave::default());
    resumed.restore_run_snapshot(loaded);

    assert_eq!(resumed.meta.selected_ship, 3);
    assert_eq!(resumed.meta.difficulty, 1);
    assert_eq!(resumed.wave, 4);
    assert_eq!(resumed.level, 5);
    assert_eq!(resumed.run_shards, 135);
    assert_eq!(resumed.kills, 47);
    assert_eq!(resumed.player.orbit_count, original.player.orbit_count);
    assert_eq!(resumed.player.tesla_lvl, original.player.tesla_lvl);
    assert_eq!(resumed.player.nova_lvl, original.player.nova_lvl);
    assert_eq!(resumed.mines.len(), original.mines.len());
    assert_eq!(resumed.hazards.len(), original.hazards.len());
    assert_eq!(resumed.beacon.active, original.beacon.active);
    assert_eq!(resumed.enemies.len(), original.enemies.len());
    assert_eq!(resumed.rng.state(), original.rng.state());

    // Step both simulations forward identically — RNG and physics must stay synchronized.
    let frame_in = FrameInput {
        move_dir: vec2(1.0, 0.25).normalize(),
        ..FrameInput::default()
    };
    for _ in 0..30 {
        original.step_playing(1.0 / 60.0, frame_in, vp);
        resumed.step_playing(1.0 / 60.0, frame_in, vp);
    }
    assert!((original.player.pos - resumed.player.pos).length() < 1e-3);
    assert_eq!(original.kills, resumed.kills);
    assert_eq!(original.rng.state(), resumed.rng.state());

    delete_run_save_at(&path);
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mid_run_save_corruption_recovers_from_backup_and_death_clears_save() {
    use crate::persistence::run_save::{
        delete_run_save_at, parse_run_v1, serialize_run_v1, RunParseError, RunSnapshot,
    };

    let vp = Viewport::from_dimensions(1280.0, 720.0);
    let mut game = Game::new_headless(9001, MetaSave::default());
    game.start_run(vp);
    game.wave = 3;
    game.kills = 25;

    let dir = std::env::temp_dir().join(format!("neon_core_run_bak_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("neon_core_run.dat");

    let snap1 = game.capture_run_snapshot();
    snap1.save_to_path(&path).expect("first run save");

    game.wave = 5;
    game.kills = 60;
    let snap2 = game.capture_run_snapshot();
    snap2
        .save_to_path(&path)
        .expect("second run save creates .bak");

    // Tampered checksum must be rejected directly by parser.
    let tampered = serialize_run_v1(&snap2).replace("wave=5", "wave=99");
    assert_eq!(
        parse_run_v1(&tampered).unwrap_err(),
        RunParseError::CorruptChecksum
    );

    // Corrupt primary on disk -> loader quarantines `.corrupt` and recovers `.bak` (wave 3).
    std::fs::write(&path, tampered).expect("write tampered primary");
    let recovered = RunSnapshot::load_from_path(&path).expect("recover from .bak");
    assert_eq!(recovered.wave, 3);
    assert_eq!(recovered.kills, 25);
    assert!(dir.join("neon_core_run.dat.corrupt").exists());

    // Delete on run completion clears both primary and backup files.
    delete_run_save_at(&path);
    assert!(!path.exists());
    assert!(!dir.join("neon_core_run.dat.bak").exists());

    // In-game finish_run clears cached summary to prevent save-scumming.
    game.save_active_run();
    assert!(game.saved_run_summary.is_some());
    game.finish_run(false);
    assert!(game.saved_run_summary.is_none());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn expanded_settings_persist_in_v2_and_older_v2_saves_keep_defaults() {
    use crate::game::Settings;
    use crate::persistence::migration::{parse_save, serialize_v2, SAVE_HEADER_V2};

    let custom = Settings {
        sound: true,
        master_volume: 70,
        sfx_volume: 60,
        music_volume: 40,
        shake_intensity: 50,
        hit_stop: false,
        dmg_nums: false,
        high_particles: false,
        graphics_quality: crate::game::GraphicsQuality::Low,
        path_tracing: crate::game::PathTracingMode::Hybrid,
        render_scale: 150,
        fixed_stick: true,
        auto_aim: false,
        auto_fire: false,
        stick_deadzone: 25,
        vibration: false,
        perf_hud: true,
    };
    let meta = MetaSave {
        shards: 5555,
        dmg_lvl: 7,
        settings: custom,
        ..MetaSave::default()
    };
    let encoded = serialize_v2(&meta);
    let (decoded, _) = parse_save(&encoded).expect("v2 with settings parses");
    assert_eq!(decoded.settings, custom);
    assert!((decoded.settings.effective_sfx_gain() - 0.42).abs() < 1e-4);
    assert!((decoded.settings.shake_scale() - 0.5).abs() < 1e-4);

    // Older v2 save without any `set_*` keys must preserve progression and apply default settings.
    let legacy_v2 = format!("{SAVE_HEADER_V2}\nshards=888\ndmg_lvl=4\nbest_wave=14\n");
    let (loaded, _) = parse_save(&legacy_v2).expect("older v2 without settings parses");
    assert_eq!(loaded.shards, 888);
    assert_eq!(loaded.dmg_lvl, 4);
    assert_eq!(loaded.best_wave, 14);
    assert_eq!(loaded.settings, Settings::default());
}

#[test]
fn settings_affect_auto_fire_shake_hit_stop_and_particle_density() {
    use crate::game::Settings;

    let vp = Viewport::from_dimensions(1280.0, 720.0);
    let meta = MetaSave {
        settings: Settings {
            auto_fire: false,
            shake_intensity: 50,
            hit_stop: false,
            high_particles: false,
            ..Settings::default()
        },
        ..MetaSave::default()
    };
    let mut game = Game::new_headless(707, meta);
    game.start_run(vp);
    game.enemies.clear();
    game.spawn_enemy_at(EnemyKind::Tank, vec2(120.0, 0.0), false);

    // With Auto-Fire OFF and fire_held=false, player must NOT shoot automatically.
    game.step_playing(1.0 / 60.0, FrameInput::default(), vp);
    assert!(game.bullets.is_empty());

    // Holding fire trigger shoots immediately.
    game.step_playing(
        1.0 / 60.0,
        FrameInput {
            fire_held: true,
            ..FrameInput::default()
        },
        vp,
    );
    assert!(!game.bullets.is_empty());

    // Particle cap is 50% on Low density, shake scales by 50%, hit-stop stays 0 when disabled.
    assert_eq!(
        game.effects.max_particles,
        crate::game::config::MAX_PARTICLES / 2
    );
    game.effects.add_shake(10.0, game.settings.shake_scale());
    assert!((game.effects.shake - 5.0).abs() < 1e-4);
    game.effects.add_hit_stop(0.05, game.settings.hit_stop);
    assert_eq!(game.effects.hit_stop, 0.0);
}

#[test]
fn gamepad_deadzone_twin_stick_and_input_merging_work_correctly() {
    use crate::game::Settings;
    use crate::input::{merge_playing_inputs, GamepadManager, RawGamepadState};

    let mut mgr = GamepadManager::headless();
    let settings = Settings {
        stick_deadzone: 20,
        ..Settings::default()
    };

    // Frame 1: drift inside 20% deadzone is ignored; right stick deflected; RT pulled, LT pulled, East pressed.
    let raw1 = RawGamepadState {
        connected: true,
        left_stick: vec2(0.12, -0.08),
        right_stick: vec2(0.0, -0.9),
        rt: 0.85,
        lt: 0.90,
        east: true,
        ..RawGamepadState::default()
    };
    let snap1 = mgr.process_raw(raw1, 1.0 / 60.0, settings);
    assert_eq!(snap1.move_dir, Vec2::ZERO);
    assert!(snap1.aim_dir.is_some());
    assert!((snap1.aim_dir.unwrap() - vec2(0.0, -1.0)).length() < 1e-4);
    assert!(snap1.fire_held);
    assert!(snap1.overdrive_pressed); // RT rising edge
    assert!(snap1.dash_pressed); // LT rising edge (separate from RT)
    assert!(snap1.emp_pressed); // East rising edge

    // Frame 2: holding buttons keeps fire_held true, but rising-edge actions must NOT re-trigger.
    let snap2 = mgr.process_raw(raw1, 1.0 / 60.0, settings);
    assert!(snap2.fire_held);
    assert!(!snap2.overdrive_pressed);
    assert!(!snap2.dash_pressed);
    assert!(!snap2.emp_pressed);

    // Frame 3: pulling ONLY RT fires without accidentally triggering Dash.
    let raw3 = RawGamepadState {
        connected: true,
        rt: 0.9,
        ..RawGamepadState::default()
    };
    let _ = mgr.process_raw(RawGamepadState::default(), 1.0 / 60.0, settings);
    let snap3 = mgr.process_raw(raw3, 1.0 / 60.0, settings);
    assert!(snap3.fire_held);
    assert!(snap3.overdrive_pressed);
    assert!(!snap3.dash_pressed);
    assert!(snap3.aim_dir.is_none()); // Released right stick smoothly falls back to auto-aim

    // Twin-stick right stick overrides mouse/touch aim in merge_playing_inputs.
    let merged = merge_playing_inputs(
        Vec2::ZERO,
        vec2(1.0, 0.0),
        snap1,
        Some(vec2(1.0, 0.0)),
        Some(vec2(-1.0, 0.0)),
        false,
        false,
        false,
    );
    assert!((merged.move_dir - vec2(1.0, 0.0)).length() < 1e-4);
    assert!((merged.manual_aim_dir.unwrap() - vec2(0.0, -1.0)).length() < 1e-4);
    assert!(merged.fire_held);
    assert!(merged.dash_pressed);
    assert!(merged.emp_pressed);
    assert!(merged.overdrive_pressed);
}

#[test]
fn gamepad_menu_levelup_pause_and_settings_navigation_work() {
    use crate::game::Settings;
    use crate::input::MenuNavInput;
    use crate::ui::menus::step_menu_focus;
    use crate::ui::overlays::{step_levelup_nav, step_pause_nav, step_settings_nav, PauseAction};

    // 1. Main menu tab switch (RB) + jump to Resume Run (Back) + Confirm (A)
    let mut tab = 0_u8;
    let mut menu_idx = 0_usize;
    step_menu_focus(
        &mut tab,
        &mut menu_idx,
        MenuNavInput {
            next_tab: true,
            ..MenuNavInput::default()
        },
        true,
    );
    assert_eq!(tab, 1);
    assert_eq!(menu_idx, 0);

    step_menu_focus(
        &mut tab,
        &mut menu_idx,
        MenuNavInput {
            back: true,
            ..MenuNavInput::default()
        },
        true,
    );
    // Tab 1 has 5 cards + 3 difficulties => action_start = 8 (Resume Run)
    assert_eq!(menu_idx, 8);
    let act = step_menu_focus(
        &mut tab,
        &mut menu_idx,
        MenuNavInput {
            confirm: true,
            ..MenuNavInput::default()
        },
        true,
    );
    assert_eq!(act, Some(8));

    // 2. Level-up 3-card draft cycling with RB / Right and confirm
    let mut lu_idx = 0_usize;
    assert_eq!(
        step_levelup_nav(
            &mut lu_idx,
            MenuNavInput {
                next_tab: true,
                ..MenuNavInput::default()
            }
        ),
        None
    );
    assert_eq!(lu_idx, 1);
    assert_eq!(
        step_levelup_nav(
            &mut lu_idx,
            MenuNavInput {
                confirm: true,
                ..MenuNavInput::default()
            }
        ),
        Some(1)
    );

    // 3. Pause overlay navigation to Save & Quit (index 2)
    let mut p_idx = 0_usize;
    step_pause_nav(
        &mut p_idx,
        MenuNavInput {
            down: true,
            ..MenuNavInput::default()
        },
    );
    step_pause_nav(
        &mut p_idx,
        MenuNavInput {
            down: true,
            ..MenuNavInput::default()
        },
    );
    assert_eq!(
        step_pause_nav(
            &mut p_idx,
            MenuNavInput {
                confirm: true,
                ..MenuNavInput::default()
            }
        ),
        Some(PauseAction::SaveAndQuit)
    );

    // 4. Settings overlay slider adjustment (Master Volume -10%) + Back
    let mut st = Settings::default();
    let mut s_idx = 0_usize; // Master Volume slider
    assert!(!step_settings_nav(
        &mut st,
        &mut s_idx,
        MenuNavInput {
            left: true,
            ..MenuNavInput::default()
        }
    ));
    assert_eq!(st.master_volume, 90);
    assert!(step_settings_nav(
        &mut st,
        &mut s_idx,
        MenuNavInput {
            back: true,
            ..MenuNavInput::default()
        }
    ));
}

#[test]
fn v03_xp_curve_and_early_wave_scaling_are_smooth_and_non_spammy() {
    use crate::progression::{
        wave_hp_scale, wave_spawn_rate, xp_threshold_for_level, WaveEvent, DIFFICULTIES,
        INITIAL_LEVEL_XP,
    };

    // Balanced early levels 1–3 so upgrades feel meaningful without spamming overlays.
    assert_eq!(INITIAL_LEVEL_XP, 45.0);
    assert!(xp_threshold_for_level(1) >= 40.0);
    assert!(xp_threshold_for_level(2) >= 90.0);
    assert!(xp_threshold_for_level(3) >= 170.0);

    // Strictly monotonic and steep in mid-to-late game to prevent constant level-up spam.
    let mut prev = 0.0;
    for lvl in 1..=25 {
        let cur = xp_threshold_for_level(lvl);
        assert!(
            cur > prev,
            "XP curve must be strictly increasing at level {lvl}"
        );
        prev = cur;
    }
    assert!(xp_threshold_for_level(12) > 850.0);
    assert!(xp_threshold_for_level(20) > 3500.0);

    // Early wave HP & spawn rates ramp smoothly across Normal, Hardcore, and Nightmare.
    for diff in DIFFICULTIES {
        let hp1 = wave_hp_scale(1, diff);
        let hp4 = wave_hp_scale(4, diff);
        let hp8 = wave_hp_scale(8, diff);
        assert!(hp1 < hp4 && hp4 < hp8);
        if diff.id > 0 {
            // Early wave 1 eases the raw difficulty HP multiplier compared to wave 5+.
            assert!(hp1 < diff.hp_mult);
        }
        let r1 = wave_spawn_rate(1, WaveEvent::Normal, diff);
        let r5 = wave_spawn_rate(5, WaveEvent::Normal, diff);
        assert!(r1 < r5);
    }
}

#[test]
fn v03_aegis_bastion_5th_ship_ricochet_dash_and_save_checksum() {
    use crate::persistence::migration::{parse_save, serialize_v2};
    use crate::player::{PlayerState, SHIPS};
    use crate::progression::DIFFICULTIES;

    assert_eq!(SHIPS.len(), 5);
    assert_eq!(SHIPS[4].short_name, "AEGIS");

    // 5th ship unlocks via bit 4 (0b10000) and persists cleanly with valid checksum.
    let meta = MetaSave {
        shards: 20_000,
        selected_ship: 4,
        unlocked_ships_mask: 0b1_1111,
        ..MetaSave::default()
    };
    let encoded = serialize_v2(&meta);
    let (decoded, _) = parse_save(&encoded).expect("v2 save with 5th ship parses");
    assert_eq!(decoded.selected_ship, 4);
    assert_eq!(decoded.unlocked_ships_mask, 0b1_1111);

    // Verify AEGIS base stats: +110 shield, +2 pierce (total 3), 1 ricochet bounce.
    let ps = PlayerState::from_meta(&decoded, DIFFICULTIES[0]);
    assert_eq!(ps.max_shield, 110.0);
    assert_eq!(ps.bullet_pierce, 3);
    assert_eq!(ps.bullet_bounces, 1);

    // Verify AEGIS dash barrier surge and bullet ricochet to a second enemy.
    let vp = Viewport::from_dimensions(1280.0, 720.0);
    let mut game = Game::new_headless(5050, decoded);
    game.start_run(vp);
    game.enemies.clear();
    game.player.fire_cd = 2.0;
    game.player.shield = 50.0;

    // Trigger dash -> restores +20% max shield (22.0 -> 72.0).
    game.step_playing(
        1.0 / 60.0,
        FrameInput {
            dash_pressed: true,
            ..FrameInput::default()
        },
        vp,
    );
    assert!((game.player.shield - 72.0).abs() < 1.0);

    // Ricochet test: bullet with pierce=1, bounces=1 hits enemy 0 and redirects toward enemy 1.
    game.spawn_enemy_at(EnemyKind::Tank, vec2(100.0, 0.0), false);
    game.spawn_enemy_at(EnemyKind::Tank, vec2(100.0, 120.0), false);
    game.bullets.push(Bullet {
        pos: vec2(96.0, 0.0),
        vel: vec2(600.0, 0.0),
        dmg: 20.0,
        life: 1.0,
        pierce: 1,
        bounces: 1,
        evolved: false,
    });
    game.step_playing(1.0 / 60.0, FrameInput::default(), vp);
    assert_eq!(game.bullets.len(), 1);
    assert_eq!(game.bullets[0].bounces, 0);
    assert!(game.bullets[0].vel.y > 400.0); // redirected downward toward enemy 1
}

#[test]
fn v03_warden_spawning_shield_aura_and_micro_drone_deployment() {
    use crate::enemies::roll_wave_enemy_kind;
    use crate::progression::WaveEvent;
    use crate::rng::GameRng;

    let mut rng = GameRng::seeded(777);
    // Warden must NOT spawn before wave 6.
    for w in 1..=5 {
        for _ in 0..100 {
            assert_ne!(
                roll_wave_enemy_kind(w, WaveEvent::Normal, &mut rng),
                EnemyKind::Warden
            );
        }
    }
    // Warden spawns on wave 6+.
    let saw_warden =
        (0..200).any(|_| roll_wave_enemy_kind(6, WaveEvent::Normal, &mut rng) == EnemyKind::Warden);
    assert!(saw_warden);

    // Verify Warden shield aura mitigates damage to nearby allies by 40%.
    let vp = Viewport::from_dimensions(1280.0, 720.0);
    let mut game = Game::new_headless(8080, MetaSave::default());
    game.start_run(vp);
    game.enemies.clear();
    game.player.crit_chance = 0.0;
    game.spawn_enemy_at(EnemyKind::Warden, vec2(200.0, 0.0), false);
    game.spawn_enemy_at(EnemyKind::Tank, vec2(260.0, 0.0), false); // inside 165px aura
    game.spawn_enemy_at(EnemyKind::Tank, vec2(600.0, 0.0), false); // outside aura
    game.rebuild_spatial_grid();
    game.refresh_warden_shields();

    assert!(!game.enemy_shielded[0]); // Warden doesn't shield itself
    assert!(game.enemy_shielded[1]); // Nearby tank is shielded
    assert!(!game.enemy_shielded[2]); // Distant tank is unshielded

    let hp_shielded_before = game.enemies[1].hp;
    let hp_unshielded_before = game.enemies[2].hp;
    game.damage_enemy(1, 50.0, vec2(260.0, 0.0), false);
    game.damage_enemy(2, 50.0, vec2(600.0, 0.0), false);
    assert!(((hp_shielded_before - game.enemies[1].hp) - 30.0).abs() < 1e-3);
    assert!(((hp_unshielded_before - game.enemies[2].hp) - 50.0).abs() < 1e-3);

    // Trigger Warden micro-drone deployment by expiring its shoot_cd.
    game.enemies[0].shoot_cd = 0.01;
    let count_before = game.enemies.len();
    game.step_playing(0.05, FrameInput::default(), vp);
    assert!(game.enemies.len() > count_before);
}

#[test]
fn v03_weapon_evolutions_and_endless_mode_with_run_save_compat() {
    use crate::persistence::run_save::{parse_run_v1, serialize_run_v1};
    use crate::player::{EVO_HYPER_PLASMA, EVO_ORBITAL_STORM};
    use crate::progression::{available_evolutions, EVOLUTION_REQ_LVL};
    use crate::ui::overlays::{step_sector_clear_nav, SectorClearAction};

    let vp = Viewport::from_dimensions(1280.0, 720.0);
    let mut game = Game::new_headless(9999, MetaSave::default());
    game.start_run(vp);

    // Upgrade ROZDZIELACZ LUF (0) and PLAZMA OVERCHARGE (1) to EVOLUTION_REQ_LVL.
    for _ in 0..EVOLUTION_REQ_LVL {
        game.apply_upgrade(0);
        game.apply_upgrade(1);
    }
    let (evos, len) = available_evolutions(&game.player.upgrade_lvls, game.player.evolutions_mask);
    assert_eq!(len, 1);
    assert_eq!(evos[0].unwrap().id, 12); // HIPER-PLAZMA OVERCLOCK

    // Rolling level-up must surface the unlocked Evolution in slot 0.
    game.roll_levelup();
    assert_eq!(game.level_choices[0].id, 12);
    let dmg_before = game.player.bullet_dmg;
    game.apply_upgrade(12);
    assert!(game.player.has_evolution(EVO_HYPER_PLASMA));
    assert!(game.player.bullet_dmg > dmg_before * 1.30);

    // Also unlock BURZA ORBITALNA (13) via PILA ORBITALNA (4) + LUK TESLI (5).
    for _ in 0..EVOLUTION_REQ_LVL {
        game.apply_upgrade(4);
        game.apply_upgrade(5);
    }
    game.roll_levelup();
    assert_eq!(game.level_choices[0].id, 13);
    game.apply_upgrade(13);
    assert!(game.player.has_evolution(EVO_ORBITAL_STORM));

    // Defeating the Final Overlord Boss triggers SectorClear -> Endless Overdrive Mode!
    let cap_wave = crate::progression::final_campaign_wave();
    game.wave = cap_wave;
    game.stage_level = crate::progression::stage_number_for_wave(cap_wave);
    game.enemies.clear();
    game.spawn_enemy_at(EnemyKind::Boss, vec2(200.0, 0.0), false);
    game.damage_enemy(0, 1_000_000.0, vec2(200.0, 0.0), false);
    assert_eq!(game.state, ScreenState::SectorClear);

    // Verify gamepad navigation on SectorClear overlay
    let mut sc_idx = 0_usize;
    assert_eq!(
        step_sector_clear_nav(
            &mut sc_idx,
            crate::input::MenuNavInput {
                confirm: true,
                ..Default::default()
            }
        ),
        Some(SectorClearAction::EnterEndless)
    );
    assert_eq!(
        step_sector_clear_nav(
            &mut sc_idx,
            crate::input::MenuNavInput {
                down: true,
                confirm: true,
                ..Default::default()
            }
        ),
        Some(SectorClearAction::ExtractVictory)
    );

    // Enter Endless Sector -> wave cap_wave + 1, loop 1, active gameplay.
    game.enter_endless_mode(vp);
    assert!(game.endless_mode);
    assert_eq!(game.endless_loop, 1);
    assert_eq!(game.wave, cap_wave + 1);
    assert_eq!(game.state, ScreenState::Playing);

    // Mid-run save round-trip preserves evolutions, endless mode, and loop counter.
    let snap = game.capture_run_snapshot();
    let raw = serialize_run_v1(&snap);
    let parsed = parse_run_v1(&raw).expect("v0.3 run save parses cleanly");
    assert!(parsed.endless_mode);
    assert_eq!(parsed.endless_loop, 1);
    assert_eq!(
        parsed.player.evolutions_mask,
        EVO_HYPER_PLASMA | EVO_ORBITAL_STORM
    );
    assert_eq!(parsed.player.upgrade_lvls[0], EVOLUTION_REQ_LVL);

    // Extraction grants +25% victory bonus shards (at least +50).
    let shards_before = game.run_shards;
    game.extract_victory();
    assert_eq!(game.state, ScreenState::GameOver { victory: true });
    assert!(game.run_shards >= shards_before + 50);
}

#[test]
fn v04_gamepad_layout_detection_glyphs_and_tamed_haptics() {
    use crate::game::Settings;
    use crate::input::{GamepadLayout, GamepadManager, HapticEvent, RawGamepadState};

    // 1. Controller brand detection
    assert_eq!(
        GamepadLayout::from_device_name(
            "Sony Interactive Entertainment DualSense Wireless Controller"
        ),
        GamepadLayout::PlayStation
    );
    assert_eq!(
        GamepadLayout::from_device_name("PS5 Controller"),
        GamepadLayout::PlayStation
    );
    assert_eq!(
        GamepadLayout::from_device_name("Wireless Controller"),
        GamepadLayout::PlayStation
    );
    assert_eq!(
        GamepadLayout::from_device_name("Nintendo Switch Pro Controller"),
        GamepadLayout::Nintendo
    );
    assert_eq!(
        GamepadLayout::from_device_name("Xbox Series X Controller"),
        GamepadLayout::Xbox
    );

    // 2. Dynamic glyph labels for PlayStation vs Xbox
    let ps = GamepadLayout::PlayStation;
    assert_eq!(ps.confirm_label(), "[X]");
    assert_eq!(ps.back_label(), "[O]");
    assert_eq!(ps.west_label(), "[KWADRAT]");
    assert_eq!(ps.north_label(), "[TROJKAT]");
    assert_eq!(ps.lb_label(), "[L1]");
    assert_eq!(ps.rb_label(), "[R1]");
    assert_eq!(ps.lt_label(), "[L2]");
    assert_eq!(ps.rt_label(), "[R2]");
    assert_eq!(ps.dash_label(), "[L2/X]");
    assert_eq!(ps.emp_label(), "[O/KWADRAT]");

    let xb = GamepadLayout::Xbox;
    assert_eq!(xb.confirm_label(), "[A]");
    assert_eq!(xb.back_label(), "[B]");
    assert_eq!(xb.tabs_label(), "[LB]/[RB]");
    assert_eq!(xb.dash_label(), "[LT/A]");

    // 3. Tamed haptics: cooldown throttling, intensity cap <= 0.50, priority override, and mute
    let mut mgr = GamepadManager::headless();
    mgr.set_layout(GamepadLayout::PlayStation);
    assert_eq!(mgr.layout(), GamepadLayout::PlayStation);
    assert!(!mgr.trigger_haptic(HapticEvent::BossKill, false)); // disabled
    assert!(mgr.trigger_haptic(HapticEvent::Dash, true)); // first pulse accepted
    assert!(!mgr.trigger_haptic(HapticEvent::Dash, true)); // rapid repeat throttled
    assert!(!mgr.trigger_haptic(HapticEvent::ShieldHit, true)); // similar intensity throttled
    assert!(mgr.trigger_haptic(HapticEvent::BossKill, true)); // high-impact overrides

    // After cooldown expires (0.45s), new Dash pulse is accepted again.
    let _ = mgr.process_raw(RawGamepadState::default(), 0.45, Settings::default());
    assert!(mgr.trigger_haptic(HapticEvent::Dash, true));
}

#[test]
fn v04_procedural_synthwave_music_tracks_are_valid_non_clipping_wavs() {
    use crate::audio::procedural_audio::{synth_music_boss, synth_music_combat, synth_music_menu};

    for (name, wav) in [
        ("menu", synth_music_menu()),
        ("combat", synth_music_combat()),
        ("boss", synth_music_boss()),
    ] {
        assert!(
            wav.len() > 100_000,
            "{name} track should be multi-second PCM WAV"
        );
        assert_eq!(&wav[0..4], b"RIFF", "{name} RIFF header");
        assert_eq!(&wav[8..16], b"WAVEfmt ", "{name} WAVE header");
        assert_eq!(&wav[36..40], b"data", "{name} data chunk");
        let data_len = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]) as usize;
        assert_eq!(wav.len(), 44 + data_len, "{name} exact data length");
        assert_eq!(data_len % 2, 0);

        let samples: Vec<i16> = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| i16::from_le_bytes(c))
            .collect();
        let max_abs = samples.iter().map(|&s| (s as i32).abs()).max().unwrap_or(0);
        let rms = (samples.iter().map(|&s| (s as f64).powi(2)).sum::<f64>()
            / samples.len().max(1) as f64)
            .sqrt();
        assert!(rms > 400.0, "{name} track must be audible (rms={rms})");
        assert!(
            max_abs < 32_760,
            "{name} track must not hard-clip (max={max_abs})"
        );
        // Smooth loop boundaries prevent clicks/pops on repeat
        assert!(samples[0].abs() < 200, "{name} loop start smooth");
        assert!(
            samples[samples.len() - 1].abs() < 200,
            "{name} loop end smooth"
        );
    }
}

#[test]
fn v04_scenarios_mutators_and_five_stage_campaign_progression() {
    use crate::progression::{scenario_by_id, stage_number_for_wave, SCENARIOS, STAGES};
    use crate::ui::overlays::{step_stage_transition_nav, StageTransitionAction};

    assert_eq!(SCENARIOS.len(), 5);
    assert_eq!(STAGES.len(), 5);
    assert_eq!(stage_number_for_wave(1), 1);
    assert_eq!(stage_number_for_wave(3), 1);
    assert_eq!(stage_number_for_wave(4), 2);
    assert_eq!(stage_number_for_wave(7), 3);
    assert_eq!(stage_number_for_wave(10), 4);
    assert_eq!(stage_number_for_wave(13), 5);
    assert_eq!(stage_number_for_wave(15), 5);

    let vp = Viewport::from_dimensions(1280.0, 720.0);

    // 1. Glass Cannon scenario (+65% DMG, +20% CRIT, -45% HP)
    let mut base_game = Game::new_headless(111, MetaSave::default());
    base_game.start_run(vp);
    let mut gc_game = Game::new_headless(
        111,
        MetaSave {
            selected_scenario: 1,
            ..MetaSave::default()
        },
    );
    gc_game.start_run(vp);
    assert!((gc_game.player.bullet_dmg - base_game.player.bullet_dmg * 1.65).abs() < 0.01);
    assert!((gc_game.player.crit_chance - 0.20).abs() < 1e-4);
    assert!((gc_game.player.max_hp - 55.0).abs() < 1e-3);

    // 2. Reactor Overload scenario (+40% ROF & passive overdrive charge)
    let mut ro_game = Game::new_headless(
        222,
        MetaSave {
            selected_scenario: 3,
            ..MetaSave::default()
        },
    );
    ro_game.start_run(vp);
    assert!(ro_game.player.fire_interval < base_game.player.fire_interval * 0.75);
    ro_game.step_playing(0.5, FrameInput::default(), vp);
    assert!(ro_game.player.overdrive_charge >= 4.0);

    // 3. Besieged Fortress scenario (+80% shield & flat bonus + faster regen)
    let mut fort_game = Game::new_headless(
        333,
        MetaSave {
            selected_scenario: 4,
            ..MetaSave::default()
        },
    );
    fort_game.start_run(vp);
    assert!(fort_game.player.max_shield >= 80.0);
    assert!(fort_game.player.shield_regen_mult >= 1.5);
    assert!(scenario_by_id(4).heavy_warden_bomber);

    // 4. Multi-stage transition between Level 1 (wave 3) -> Level 2 (wave 4)
    let mut st_game = Game::new_headless(444, MetaSave::default());
    st_game.start_run(vp);
    st_game.wave = 3;
    st_game.stage_level = 1;
    st_game.advance_wave(vp);
    assert_eq!(st_game.state, ScreenState::StageTransition);
    assert_eq!(st_game.pending_stage_level, 2);

    // StageTransition gamepad nav
    let mut st_idx = 0_usize;
    assert_eq!(
        step_stage_transition_nav(
            &mut st_idx,
            crate::input::MenuNavInput {
                down: true,
                confirm: true,
                ..Default::default()
            }
        ),
        Some(StageTransitionAction::BonusUpgrade)
    );

    // Selecting Repair transitions to Level 2 Playing and restores HP
    st_game.player.hp = 40.0;
    st_game.complete_stage_transition(false, vp);
    assert_eq!(st_game.stage_level, 2);
    assert_eq!(st_game.state, ScreenState::Playing);
    assert!(st_game.player.hp > 80.0);
}

#[test]
fn v04_save_v2_and_run_v1_backward_compat_for_music_scenario_and_stage() {
    use crate::persistence::migration::{parse_save, serialize_v2, SAVE_HEADER_V2};
    use crate::persistence::run_save::{parse_run_v1, serialize_run_v1};

    // 1. V2 save roundtrip with music_volume, selected_scenario, best_stage, scenario_best_wave
    let mut meta = MetaSave {
        shards: 999,
        selected_scenario: 3,
        best_stage: 4,
        best_wave: 12,
        scenario_best_wave: [12, 9, 6, 11, 4],
        ..MetaSave::default()
    };
    meta.settings.music_volume = 70;
    let encoded = serialize_v2(&meta);
    let (decoded, _) = parse_save(&encoded).expect("v0.4 v2 save parses");
    assert_eq!(decoded.settings.music_volume, 70);
    assert_eq!(decoded.selected_scenario, 3);
    assert_eq!(decoded.best_stage, 4);
    assert_eq!(decoded.scenario_best_wave, [12, 9, 6, 11, 4]);

    // 2. Float set_music_vol=0.55 and legacy v2 without music/scenario parse cleanly
    let float_v2 = format!("{SAVE_HEADER_V2}\nshards=100\nset_music_vol=0.55\n");
    let (f_loaded, _) = parse_save(&float_v2).expect("float set_music_vol parses");
    assert_eq!(f_loaded.settings.music_volume, 55);
    assert_eq!(f_loaded.selected_scenario, 0);

    // 3. Run V1 round-trip preserves scenario_id & stage_level
    let vp = Viewport::from_dimensions(1280.0, 720.0);
    let mut game = Game::new_headless(
        555,
        MetaSave {
            selected_scenario: 2,
            ..MetaSave::default()
        },
    );
    game.start_run(vp);
    game.wave = 7;
    game.stage_level = 3;
    let snap = game.capture_run_snapshot();
    let raw = serialize_run_v1(&snap);
    let parsed = parse_run_v1(&raw).expect("v0.4 run save parses");
    assert_eq!(parsed.scenario_id, 2);
    assert_eq!(parsed.stage_level, 3);
}

#[test]
fn v041_vibration_defaults_off_and_graphics_settings_persist_with_legacy_compat() {
    use crate::game::{GraphicsQuality, Settings};
    use crate::input::{GamepadManager, HapticEvent, MenuNavInput, RawGamepadState};
    use crate::persistence::migration::{parse_save, serialize_v2, SAVE_HEADER_V2};
    use crate::ui::overlays::step_settings_nav;

    // 1. Default profile has vibration OFF, High graphics, 100% render scale.
    let def = Settings::default();
    assert!(!def.vibration);
    assert_eq!(def.graphics_quality, GraphicsQuality::High);
    assert_eq!(def.render_scale, 100);

    // 2. Settings overlay adjusts JAKOSC GRAFIKI (idx 6) and ROZDZIELCZOSC RENDERU (idx 13).
    let mut st = def;
    let mut idx = 6_usize;
    step_settings_nav(
        &mut st,
        &mut idx,
        MenuNavInput {
            right: true,
            ..Default::default()
        },
    );
    assert_eq!(st.graphics_quality, GraphicsQuality::Ultra);

    idx = 13;
    step_settings_nav(
        &mut st,
        &mut idx,
        MenuNavInput {
            right: true,
            ..Default::default()
        },
    );
    assert_eq!(st.render_scale, 125);
    step_settings_nav(
        &mut st,
        &mut idx,
        MenuNavInput {
            right: true,
            ..Default::default()
        },
    );
    assert_eq!(st.render_scale, 150);

    // 3. NEON_CORE_SAVE_V2 round-trips graphics_quality & render_scale with checksum.
    let meta = MetaSave {
        settings: st,
        ..MetaSave::default()
    };
    let encoded = serialize_v2(&meta);
    let (decoded, _) = parse_save(&encoded).expect("v0.4.1 v2 save parses");
    assert_eq!(decoded.settings.graphics_quality, GraphicsQuality::Ultra);
    assert_eq!(decoded.settings.render_scale, 150);
    assert!(!decoded.settings.vibration);

    // 4. Legacy v2 save with set_high_particles=0 (and no set_graphics_quality) maps to Low.
    let legacy = format!("{SAVE_HEADER_V2}\nshards=321\nset_high_particles=0\n");
    let (leg_loaded, _) = parse_save(&legacy).expect("legacy v2 parses");
    assert_eq!(leg_loaded.settings.graphics_quality, GraphicsQuality::Low);
    assert_eq!(leg_loaded.settings.render_scale, 100);
    assert!(!leg_loaded.settings.vibration);

    // 5. Turning vibration OFF in process_raw calls stop_rumble cleanly.
    let mut mgr = GamepadManager::headless();
    assert!(mgr.trigger_haptic(HapticEvent::Dash, true));
    let _ = mgr.process_raw(RawGamepadState::default(), 0.016, Settings::default());
    // Immediately re-enabling after stop_rumble accepts a fresh pulse (cooldown cleared).
    assert!(mgr.trigger_haptic(HapticEvent::Dash, true));
}

#[test]
fn v041_perf_metrics_stabilizes_180hz_fps_without_jitter() {
    use crate::performance::PerfMetrics;

    let mut m = PerfMetrics::new();
    // Simulate 200 frames at ~180Hz with realistic sub-millisecond OS jitter (179.4..180.6 FPS).
    for i in 0..200 {
        let hz = if i % 2 == 0 { 179.5_f32 } else { 180.4_f32 };
        m.record_frame_with_sim(1.0 / hz, 0.35, 10, 20, 5, 30, 8);
        if i >= 60 {
            assert_eq!(
                m.display_fps(),
                180,
                "180Hz readout must stay locked to 180 without 179/180 flicker (frame {i})"
            );
        }
    }
}

#[test]
fn v041_softened_sfx_and_ambient_menu_music_are_valid_and_throttled() {
    use crate::audio::procedural_audio::{
        synth_crit_soft, synth_hit_soft, synth_kill_soft, synth_music_menu, synth_shield_hit_soft,
    };
    use crate::audio::SoundBank;

    for (name, wav) in [
        ("menu_ambient", synth_music_menu()),
        ("hit_soft", synth_hit_soft()),
        ("crit_soft", synth_crit_soft()),
        ("shield_hit_soft", synth_shield_hit_soft()),
        ("kill_soft", synth_kill_soft()),
    ] {
        assert_eq!(&wav[0..4], b"RIFF", "{name} RIFF header");
        assert_eq!(&wav[8..16], b"WAVEfmt ", "{name} WAVE header");
        assert_eq!(&wav[36..40], b"data", "{name} data chunk");
        let data_len = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]) as usize;
        assert_eq!(wav.len(), 44 + data_len, "{name} exact length");
        assert!(data_len >= 512, "{name} non-empty");

        let samples: Vec<i16> = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| i16::from_le_bytes(c))
            .collect();
        let max_abs = samples.iter().map(|&s| (s as i32).abs()).max().unwrap_or(0);
        assert!(max_abs > 500, "{name} must be audible (max={max_abs})");
        assert!(max_abs < 32_000, "{name} must not clip (max={max_abs})");
    }

    // Verify SoundBank per-sound cooldowns engage and decay cleanly.
    let mut bank = SoundBank::empty();
    bank.play_hit_throttled(1.0);
    bank.play_crit_throttled(1.0);
    bank.play_shield_hit_throttled(1.0);
    bank.play_boom_throttled(1.0, 0.8);
    assert!((bank.hit_cd - 0.045).abs() < 1e-5);
    assert!((bank.crit_cd - 0.065).abs() < 1e-5);
    assert!((bank.shield_cd - 0.060).abs() < 1e-5);
    assert!((bank.boom_cd - 0.040).abs() < 1e-5);
    bank.tick_cooldowns(0.1);
    assert_eq!(bank.hit_cd, 0.0);
    assert_eq!(bank.crit_cd, 0.0);
}

#[test]
fn v050_all_13_jukebox_tracks_synthesize_valid_non_clipping_seamless_wavs() {
    use crate::audio::procedural_audio::{synth_track, ALL_TRACKS};

    assert_eq!(ALL_TRACKS.len(), 13);
    let common_cnt = ALL_TRACKS.iter().filter(|t| !t.rare).count();
    let rare_cnt = ALL_TRACKS.iter().filter(|t| t.rare).count();
    assert_eq!(common_cnt, 10);
    assert_eq!(rare_cnt, 3);
    assert_eq!(ALL_TRACKS[10].name, "EKSPERYMENT: PSYCHO");
    assert_eq!(ALL_TRACKS[11].name, "SOLAR ANOMALY");
    assert_eq!(ALL_TRACKS[12].name, "VOID SIGNAL 2137");

    for rec in &ALL_TRACKS {
        let wav = synth_track(rec.id);
        assert!(
            wav.len() > 80_000,
            "{} should be multi-second WAV",
            rec.name
        );
        assert_eq!(&wav[0..4], b"RIFF", "{} RIFF", rec.name);
        assert_eq!(&wav[8..16], b"WAVEfmt ", "{} WAVE", rec.name);
        assert_eq!(&wav[36..40], b"data", "{} data", rec.name);
        let data_len = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]) as usize;
        assert_eq!(wav.len(), 44 + data_len, "{} exact data len", rec.name);

        let samples: Vec<i16> = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| i16::from_le_bytes(c))
            .collect();
        let max_abs = samples.iter().map(|&s| (s as i32).abs()).max().unwrap_or(0);
        let rms = (samples.iter().map(|&s| (s as f64).powi(2)).sum::<f64>()
            / samples.len().max(1) as f64)
            .sqrt();
        assert!(rms > 350.0, "{} must be audible (rms={rms})", rec.name);
        assert!(
            max_abs < 32_760,
            "{} must not clip (max={max_abs})",
            rec.name
        );
        assert!(samples[0].abs() < 250, "{} smooth loop start", rec.name);
        assert!(
            samples[samples.len() - 1].abs() < 250,
            "{} smooth loop end",
            rec.name
        );
    }
}

#[test]
fn v050_jukebox_rotation_avoids_duplicates_and_rare_triggers_only_on_roll() {
    use crate::audio::procedural_audio::track_recipe;
    use crate::audio::{pick_next_track, MusicTrack};
    use crate::rng::GameRng;
    use crate::ui::overlays::{step_pause_nav, PauseAction};

    let mut rng = GameRng::seeded(2137);
    // 1. Common rotation never repeats back-to-back and never leaks rare tracks when allow_rare=false.
    for ctx in [MusicTrack::Menu, MusicTrack::Combat, MusicTrack::Boss] {
        let mut prev: Option<u8> = None;
        for _ in 0..80 {
            let next = pick_next_track(ctx, prev, false, &mut rng);
            assert!(
                !track_recipe(next).rare,
                "rare track must not leak when allow_rare=false"
            );
            if let Some(p) = prev {
                assert_ne!(next, p, "back-to-back duplicate in context {ctx:?}");
            }
            prev = Some(next);
        }
    }

    // 2. With allow_rare=true, rare tracks trigger at ~5% probability and all 3 are reachable.
    let mut rare_hits = 0_usize;
    let mut seen_rare = [false; 3];
    for _ in 0..2000 {
        let id = pick_next_track(MusicTrack::Combat, Some(3), true, &mut rng);
        if track_recipe(id).rare {
            rare_hits += 1;
            seen_rare[(id - 10) as usize] = true;
        }
    }
    assert!(
        (45..=170).contains(&rare_hits),
        "expected ~5% rare triggers (~100/2000), got {rare_hits}"
    );
    assert!(
        seen_rare.iter().all(|&s| s),
        "all 3 rare tracks must be reachable"
    );

    // 3. Pause overlay NextTrack action works via RB shortcut and menu slot 4.
    let mut p_idx = 0_usize;
    assert_eq!(
        step_pause_nav(
            &mut p_idx,
            crate::input::MenuNavInput {
                next_tab: true,
                ..Default::default()
            }
        ),
        Some(PauseAction::NextTrack)
    );
    p_idx = 4;
    assert_eq!(
        step_pause_nav(
            &mut p_idx,
            crate::input::MenuNavInput {
                confirm: true,
                ..Default::default()
            }
        ),
        Some(PauseAction::NextTrack)
    );
}

#[test]
fn v050_max_graphics_quality_persists_and_elevates_budgets() {
    use crate::game::{GraphicsQuality, Settings};
    use crate::input::MenuNavInput;
    use crate::persistence::migration::{parse_save, serialize_v2};
    use crate::ui::overlays::step_settings_nav;

    assert_eq!(GraphicsQuality::Max.as_u8(), 4);
    assert_eq!(GraphicsQuality::Max.label(), "MAX");
    // MAX particle cap is 1.75x Ultra (1120 vs 640) and ghost cap is elevated (72 vs 48).
    assert_eq!(GraphicsQuality::Ultra.particle_cap(), 640);
    assert_eq!(GraphicsQuality::Max.particle_cap(), 1120);
    assert!(GraphicsQuality::Max.ghost_cap() > GraphicsQuality::Ultra.ghost_cap());

    // Step from High -> Ultra -> Max via Settings nav and persist through NEON_CORE_SAVE_V2.
    let mut st = Settings::default();
    let mut idx = 6_usize;
    step_settings_nav(
        &mut st,
        &mut idx,
        MenuNavInput {
            right: true,
            ..Default::default()
        },
    );
    assert_eq!(st.graphics_quality, GraphicsQuality::Ultra);
    step_settings_nav(
        &mut st,
        &mut idx,
        MenuNavInput {
            right: true,
            ..Default::default()
        },
    );
    assert_eq!(st.graphics_quality, GraphicsQuality::Max);

    let meta = MetaSave {
        settings: st,
        ..MetaSave::default()
    };
    let encoded = serialize_v2(&meta);
    assert!(encoded.contains("set_graphics_quality=4"));
    let (decoded, _) = parse_save(&encoded).expect("v0.5.0 v2 save with MAX quality parses");
    assert_eq!(decoded.settings.graphics_quality, GraphicsQuality::Max);

    // Verify Game applies MAX caps, ribbon recording, and chroma flash decay.
    let vp = Viewport::from_dimensions(1280.0, 720.0);
    let mut game = Game::new_headless(5050, decoded);
    game.start_run(vp);
    game.step_playing(
        1.0 / 60.0,
        FrameInput {
            move_dir: vec2(1.0, 0.0),
            ..Default::default()
        },
        vp,
    );
    assert_eq!(game.effects.max_particles, 1120);
    assert_eq!(game.effects.max_ghosts, 72);
    assert!(game.effects.scaled_burst_count(10) >= 16);
    assert!(game.effects.ribbon_len >= 1);

    game.effects.add_chroma_flash(0.9);
    assert!(game.effects.chroma_flash >= 0.89);
    game.effects.update(0.1);
    assert!(game.effects.chroma_flash < 0.9);
}

#[test]
fn v060_path_tracing_mode_persists_auto_toggles_with_max_and_packs_scene() {
    use crate::enemies::{create_enemy, EnemyKind};
    use crate::game::{GraphicsQuality, PathTracingMode, Settings};
    use crate::input::MenuNavInput;
    use crate::persistence::migration::{parse_save, serialize_v2, SAVE_HEADER_V2};
    use crate::ui::overlays::step_settings_nav;
    use crate::ui::world_render::{pack_path_tracer_scene, PT_MAX_LIGHTS, PT_MAX_OCCLUDERS};

    assert_eq!(PathTracingMode::Off.label(), "WYLACZONY");
    assert_eq!(PathTracingMode::Hybrid.label(), "HYBRYDOWY");
    assert_eq!(PathTracingMode::Full.label(), "PELNY");
    assert_eq!(PathTracingMode::Off.ray_count(), 0);
    assert_eq!(PathTracingMode::Hybrid.ray_count(), 6);
    assert_eq!(PathTracingMode::Full.ray_count(), 10);

    // 1. Selecting MAX auto-enables Full path tracing; stepping down to Ultra resets it to Off.
    let mut st = Settings::default();
    assert_eq!(st.path_tracing, PathTracingMode::Off);
    let mut idx = 6_usize; // JAKOSC GRAFIKI
    step_settings_nav(
        &mut st,
        &mut idx,
        MenuNavInput {
            right: true,
            ..Default::default()
        },
    );
    assert_eq!(st.graphics_quality, GraphicsQuality::Ultra);
    assert_eq!(st.path_tracing, PathTracingMode::Off);
    step_settings_nav(
        &mut st,
        &mut idx,
        MenuNavInput {
            right: true,
            ..Default::default()
        },
    );
    assert_eq!(st.graphics_quality, GraphicsQuality::Max);
    assert_eq!(st.path_tracing, PathTracingMode::Full);
    step_settings_nav(
        &mut st,
        &mut idx,
        MenuNavInput {
            left: true,
            ..Default::default()
        },
    );
    assert_eq!(st.graphics_quality, GraphicsQuality::Ultra);
    assert_eq!(st.path_tracing, PathTracingMode::Off);

    // 2. Manual PATH TRACING stepper at Settings index 14 toggles Off -> Hybrid -> Full.
    idx = 14;
    step_settings_nav(
        &mut st,
        &mut idx,
        MenuNavInput {
            right: true,
            ..Default::default()
        },
    );
    assert_eq!(st.path_tracing, PathTracingMode::Hybrid);

    // 3. NEON_CORE_SAVE_V2 round-trips set_path_tracing cleanly with valid checksum.
    let meta = MetaSave {
        settings: st,
        ..MetaSave::default()
    };
    let encoded = serialize_v2(&meta);
    assert!(encoded.contains("set_path_tracing=1"));
    let (decoded, _) = parse_save(&encoded).expect("v0.6.0 save with set_path_tracing parses");
    assert_eq!(decoded.settings.path_tracing, PathTracingMode::Hybrid);

    // 4. Backward compatibility: v0.5.0 save with MAX quality and no set_path_tracing upgrades to Full.
    let legacy_max = format!("{SAVE_HEADER_V2}\nshards=50\nset_graphics_quality=4\n");
    let (parsed_legacy, _) =
        parse_save(&legacy_max).expect("v0.5.0 MAX save without set_path_tracing parses");
    assert_eq!(
        parsed_legacy.settings.graphics_quality,
        GraphicsQuality::Max
    );
    assert_eq!(parsed_legacy.settings.path_tracing, PathTracingMode::Full);

    // 5. Scene uniform packing gathers player, explosions, projectiles, and prioritizes Boss/Warden occluders.
    let vp = Viewport::from_dimensions(1280.0, 720.0);
    let mut game = Game::new_headless(6060, decoded);
    game.start_run(vp);
    let diff = crate::progression::DIFFICULTIES[0];
    let boss = create_enemy(
        EnemyKind::Boss,
        game.player.pos + vec2(180.0, 40.0),
        5,
        diff,
        false,
        &mut game.rng,
    );
    let warden = create_enemy(
        EnemyKind::Warden,
        game.player.pos + vec2(-150.0, 90.0),
        5,
        diff,
        false,
        &mut game.rng,
    );
    game.enemies.push(boss);
    game.enemies.push(warden);
    game.effects.spawn_ring(
        game.player.pos + vec2(60.0, -40.0),
        80.0,
        macroquad::color::GOLD,
        0.4,
    );
    let cam_rect = macroquad::math::Rect::new(
        game.player.pos.x - vp.vw * 0.5,
        game.player.pos.y - vp.vh * 0.5,
        vp.vw,
        vp.vh,
    );
    let packed = pack_path_tracer_scene(&game, cam_rect);
    assert!(packed.num_lights >= 3 && packed.num_lights <= PT_MAX_LIGHTS);
    assert!(packed.num_occluders >= 2 && packed.num_occluders <= PT_MAX_OCCLUDERS);
    // Player ship core is light 0, thruster is light 1, explosion ring is light 2.
    assert!((packed.lights_pos[0].x - game.player.pos.x).abs() < 1e-3);
    assert!(packed.lights_col[2].w > 0.5);
}

#[test]
fn v060_music_tracks_have_distinct_tempos_genres_and_spectral_envelope_variance() {
    use crate::audio::procedural_audio::{synth_track, ALL_TRACKS};
    use std::collections::HashSet;

    assert_eq!(ALL_TRACKS.len(), 13);

    // All 13 tracks must have distinct tempos (ranging from 84 BPM Ambient to 170 BPM DnB) and distinct styles.
    let bpms: HashSet<u32> = ALL_TRACKS.iter().map(|t| t.bpm.round() as u32).collect();
    assert_eq!(bpms.len(), 13, "all 13 tracks should have unique BPMs");
    let min_bpm = ALL_TRACKS
        .iter()
        .map(|t| t.bpm)
        .fold(f32::INFINITY, f32::min);
    let max_bpm = ALL_TRACKS.iter().map(|t| t.bpm).fold(0.0_f32, f32::max);
    assert!(
        min_bpm <= 86.0 && max_bpm >= 165.0,
        "expected wide tempo spread (84..170), got {min_bpm}..{max_bpm}"
    );

    let mut zcrs = Vec::with_capacity(13);
    let mut env_vars = Vec::with_capacity(13);

    for rec in &ALL_TRACKS {
        let wav = synth_track(rec.id);
        let samples: Vec<i16> = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| i16::from_le_bytes(c))
            .collect();

        let max_abs = samples.iter().map(|&s| (s as i32).abs()).max().unwrap_or(0);
        assert!(
            max_abs < 32_760,
            "{} must not clip (max={max_abs})",
            rec.name
        );

        // Zero-crossing rate (spectral brightness proxy)
        let crossings = samples
            .windows(2)
            .filter(|w| (w[0] >= 0) != (w[1] >= 0))
            .count();
        let zcr = crossings as f64 / samples.len().max(1) as f64;
        zcrs.push((rec.name, zcr));

        // 50ms window RMS envelope variance (rhythmic transient punchiness proxy)
        let win = 1102_usize; // ~50ms at 22050Hz
        let mut win_rms = Vec::with_capacity(samples.len() / win);
        for chunk in samples.chunks_exact(win) {
            let mean_sq = chunk.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / win as f64;
            win_rms.push(mean_sq.sqrt());
        }
        let mean_e = win_rms.iter().sum::<f64>() / win_rms.len().max(1) as f64;
        let std_e = (win_rms.iter().map(|&e| (e - mean_e).powi(2)).sum::<f64>()
            / win_rms.len().max(1) as f64)
            .sqrt();
        let coeff_var = std_e / mean_e.max(1.0);
        env_vars.push((rec.name, coeff_var));
    }

    let zcr_min = zcrs.iter().map(|x| x.1).fold(f64::INFINITY, f64::min);
    let zcr_max = zcrs.iter().map(|x| x.1).fold(0.0_f64, f64::max);
    let env_min = env_vars.iter().map(|x| x.1).fold(f64::INFINITY, f64::min);
    let env_max = env_vars.iter().map(|x| x.1).fold(0.0_f64, f64::max);

    // Confirm real spectral diversity (warm low-passed ambient vs crisp chiptune/DnB/glitch)
    assert!(
        zcr_max / zcr_min.max(1e-6) > 2.2,
        "expected strong spectral ZCR diversity across 13 genres (min={zcr_min:.4}, max={zcr_max:.4})"
    );
    // Confirm real rhythmic dynamic diversity (smooth ambient drone vs punchy halftime/breakbeat/dub)
    assert!(
        env_max / env_min.max(1e-6) > 1.8,
        "expected strong rhythmic envelope diversity across 13 genres (min={env_min:.4}, max={env_max:.4})"
    );
}

#[test]
fn v062_rebalanced_xp_curve_and_damped_pickup_prevent_levelup_spam() {
    use crate::combat::update_gems;
    use crate::progression::{xp_threshold_for_level, Gem};

    // Cumulative XP to reach LVL 14 must be substantial so 2 minutes of kills doesn't hit LVL 14.
    let cum_to_14: f32 = (1..14).map(xp_threshold_for_level).sum();
    assert!(
        cum_to_14 > 14_000.0,
        "expected steady progression (>14000 cumulative XP to LVL 14), got {cum_to_14}"
    );

    // Greed scales Shards fully while moderating XP multiplier stacking.
    let mut gems = vec![Gem {
        pos: vec2(0.0, 0.0),
        xp: 10.0,
        shard: 4,
    }];
    let totals = update_gems(&mut gems, vec2(0.0, 0.0), 120.0, 2.0, 40, 1.0 / 60.0);
    assert_eq!(
        totals.shards_gained, 8,
        "shards still receive full 2.0x greed"
    );
    assert!(
        totals.xp_gained > 18.0 && totals.xp_gained < 25.0,
        "XP stacking should be damped (got {})",
        totals.xp_gained
    );
}

#[test]
fn v062_hud_layout_non_overlapping_touch_autohide_and_music_fade() {
    use crate::audio::SoundBank;
    use crate::game::Settings;
    use crate::input::TouchState;
    use crate::ui::hud::compute_top_hud_layout;
    use macroquad::prelude::{Touch, TouchPhase};

    // 1. Top-center HUD layout maintains clear vertical separation on both wide & compact viewports.
    for free_gap in [380.0_f32, 140.0_f32] {
        let lay = compute_top_hud_layout(free_gap, 68.0);
        assert!(lay.subtitle_y - lay.wave_y >= 19.0);
        assert!(lay.banner_y - lay.subtitle_y >= 14.0);
        assert!(lay.banner_sub_y - lay.banner_title_y >= 18.0);
        assert!(lay.banner_sub_y < lay.banner_y + lay.banner_h);
    }

    // 2. Desktop touch controls auto-hide by default, appear on touch, and hide on KB/mouse/gamepad.
    let vp = Viewport::from_dimensions(1280.0, 720.0);
    let mut ts = TouchState::default();
    assert!(
        !ts.touch_ui_visible,
        "virtual touch UI hidden by default on desktop"
    );
    ts.process_touches(
        &[Touch {
            id: 7,
            phase: TouchPhase::Started,
            position: vec2(140.0, 520.0),
        }],
        vp,
        Settings::default(),
    );
    assert!(
        ts.touch_ui_visible,
        "touch input reveals virtual touch controls"
    );
    ts.on_non_touch_input();
    assert!(
        !ts.touch_ui_visible,
        "desktop non-touch input hides virtual controls"
    );

    // 3. SoundBank smooth fade-out/fade-in envelope transitions without instant clicks.
    let mut bank = SoundBank::empty();
    bank.music_playing = true;
    bank.active_track_id = Some(0);
    bank.active_music_vol = 0.6;
    bank.music_fade = 1.0;
    bank.sync_track(Some(3), 0.6);
    assert_eq!(bank.pending_track_id, Some(3));
    bank.tick_music_fade(0.10);
    assert!(
        bank.music_fade < 0.6 && bank.music_fade > 0.0,
        "fade-out ramps smoothly"
    );
    bank.tick_music_fade(0.15);
    assert_eq!(
        bank.music_fade, 0.0,
        "fade-out completes cleanly to silence"
    );
}
