//! Modal UI overlays: Pause (with Save & Quit), expanded two-column Settings, LevelUp draft, and GameOver.

use super::world_render::render_world;
use super::{
    draw_centered_text, ui_button_hit_x, ui_button_v_focused, CYAN, GOLD, GREEN, PINK, PURPLE,
    SLATE,
};
use crate::game::{Game, ScreenState, Settings, Viewport};
use crate::input::MenuNavInput;
use macroquad::prelude::*;

pub const SETTINGS_ITEM_COUNT: usize = 16; // 15 settings (8 left + 7 right) + Back button

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseAction {
    Resume,
    OpenSettings,
    SaveAndQuit,
    AbortRun,
    NextTrack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageTransitionAction {
    RepairHull,
    BonusUpgrade,
}

/// Pure Stage Intermission navigation state machine (testable headless).
pub fn step_stage_transition_nav(
    focus_idx: &mut usize,
    nav: MenuNavInput,
) -> Option<StageTransitionAction> {
    if *focus_idx >= 2 {
        *focus_idx = 0;
    }
    if nav.up || nav.down || nav.left || nav.right || nav.prev_tab || nav.next_tab {
        *focus_idx = 1 - *focus_idx;
    }
    if nav.confirm {
        return Some(if *focus_idx == 0 {
            StageTransitionAction::RepairHull
        } else {
            StageTransitionAction::BonusUpgrade
        });
    }
    if nav.back {
        return Some(StageTransitionAction::RepairHull);
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectorClearAction {
    ExtractVictory,
    EnterEndless,
}

/// Pure Sector Clear (Extract vs Endless Sector) navigation state machine (testable headless).
pub fn step_sector_clear_nav(
    focus_idx: &mut usize,
    nav: MenuNavInput,
) -> Option<SectorClearAction> {
    if *focus_idx >= 2 {
        *focus_idx = 0;
    }
    if nav.up || nav.down || nav.left || nav.right || nav.prev_tab || nav.next_tab {
        *focus_idx = 1 - *focus_idx;
    }
    if nav.confirm {
        return Some(if *focus_idx == 0 {
            SectorClearAction::EnterEndless
        } else {
            SectorClearAction::ExtractVictory
        });
    }
    if nav.back {
        return Some(SectorClearAction::ExtractVictory);
    }
    None
}

/// Pure pause-overlay navigation state machine (testable headless).
pub fn step_pause_nav(focus_idx: &mut usize, nav: MenuNavInput) -> Option<PauseAction> {
    if nav.back {
        return Some(PauseAction::Resume);
    }
    if nav.next_tab {
        return Some(PauseAction::NextTrack);
    }
    if *focus_idx >= 5 {
        *focus_idx = 0;
    }
    if nav.up {
        *focus_idx = if *focus_idx == 0 { 4 } else { *focus_idx - 1 };
    } else if nav.down {
        *focus_idx = (*focus_idx + 1) % 5;
    }
    if nav.confirm {
        return Some(match *focus_idx {
            0 => PauseAction::Resume,
            1 => PauseAction::OpenSettings,
            2 => PauseAction::SaveAndQuit,
            3 => PauseAction::AbortRun,
            _ => PauseAction::NextTrack,
        });
    }
    None
}

/// Pure level-up 3-card draft navigation state machine (testable headless).
pub fn step_levelup_nav(focus_idx: &mut usize, nav: MenuNavInput) -> Option<usize> {
    if *focus_idx >= 3 {
        *focus_idx = 0;
    }
    if nav.up || nav.left || nav.prev_tab {
        *focus_idx = if *focus_idx == 0 { 2 } else { *focus_idx - 1 };
    } else if nav.down || nav.right || nav.next_tab {
        *focus_idx = (*focus_idx + 1) % 3;
    }
    if nav.confirm {
        Some(*focus_idx)
    } else {
        None
    }
}

/// Pure two-column Settings navigation & adjustment helper (returns `true` if user chose Back).
/// Left column: indices `0..=6` + `14` (Audio, Graphics & Path Tracing). Right column: `7..=13` (Controls & System). Back: `15`.
pub fn step_settings_nav(
    settings: &mut Settings,
    focus_idx: &mut usize,
    nav: MenuNavInput,
) -> bool {
    if nav.back {
        return true;
    }
    if *focus_idx >= SETTINGS_ITEM_COUNT {
        *focus_idx = 0;
    }

    let is_slider = matches!(*focus_idx, 0 | 1 | 2 | 3 | 6 | 10 | 13 | 14);
    if nav.prev_tab || nav.next_tab {
        if *focus_idx < 7 {
            *focus_idx += 7;
        } else if *focus_idx == 14 {
            *focus_idx = 13;
        } else if (7..=13).contains(focus_idx) {
            *focus_idx -= 7;
        }
        return false;
    }
    if nav.up {
        *focus_idx = match *focus_idx {
            15 => 14,
            14 => 6,
            0 | 7 => 15,
            x => x - 1,
        };
    } else if nav.down {
        *focus_idx = match *focus_idx {
            15 => 0,
            6 => 14,
            14 | 13 => 15,
            x => x + 1,
        };
    } else if nav.left {
        if is_slider {
            adjust_setting(settings, *focus_idx, -1);
        } else if (7..=13).contains(focus_idx) {
            *focus_idx -= 7;
        } else if *focus_idx < 7 {
            *focus_idx += 7;
        }
    } else if nav.right {
        if is_slider {
            adjust_setting(settings, *focus_idx, 1);
        } else if *focus_idx < 7 {
            *focus_idx += 7;
        } else if (7..=13).contains(focus_idx) {
            *focus_idx -= 7;
        }
    } else if nav.confirm {
        if *focus_idx == 15 {
            return true;
        }
        cycle_or_toggle_setting(settings, *focus_idx);
    }
    false
}

fn adjust_setting(settings: &mut Settings, idx: usize, delta: i32) {
    match idx {
        0 => settings.step_master_volume(delta),
        1 => settings.step_sfx_volume(delta),
        2 => settings.step_music_volume(delta),
        3 => settings.step_shake(delta),
        6 => settings.step_graphics_quality(delta),
        10 => settings.step_deadzone(delta),
        13 => settings.step_render_scale(delta),
        14 => settings.step_path_tracing(delta),
        _ => cycle_or_toggle_setting(settings, idx),
    }
}

fn cycle_or_toggle_setting(settings: &mut Settings, idx: usize) {
    match idx {
        0 => settings.cycle_master_volume(),
        1 => settings.cycle_sfx_volume(),
        2 => settings.cycle_music_volume(),
        3 => settings.cycle_shake(),
        4 => settings.hit_stop = !settings.hit_stop,
        5 => settings.dmg_nums = !settings.dmg_nums,
        6 => settings.cycle_graphics_quality(),
        7 => settings.auto_aim = !settings.auto_aim,
        8 => settings.auto_fire = !settings.auto_fire,
        9 => settings.fixed_stick = !settings.fixed_stick,
        10 => settings.cycle_deadzone(),
        11 => settings.vibration = !settings.vibration,
        12 => settings.perf_hud = !settings.perf_hud,
        13 => settings.cycle_render_scale(),
        14 => settings.cycle_path_tracing(),
        _ => {}
    }
}

pub fn render_paused(game: &mut Game, vp: Viewport, nav: MenuNavInput, pause_toggle: bool) {
    render_world(game, vp);
    let s = vp.scale;
    let vw = vp.vw;
    let vh = vp.vh;

    let mut action = if pause_toggle {
        Some(PauseAction::Resume)
    } else {
        step_pause_nav(&mut game.ui_focus.pause_idx, nav)
    };

    let show_focus = game.ui_focus.gamepad_nav_active;
    let fidx = game.ui_focus.pause_idx;

    draw_rectangle(0.0, 0.0, vp.sw, vp.sh, Color::from_rgba(4, 6, 11, 210));
    draw_centered_text("PAUZA", vw * 0.5 * s, vh * 0.14 * s, 34.0 * s, CYAN);

    // Subtle currently playing track badge (highlights rare tracks in gold)
    let cur_track = game.active_track();
    let track_lbl = if cur_track.rare {
        format!("* RARE TRACK: {} *", cur_track.name)
    } else {
        format!("UTWOR: {}", cur_track.name)
    };
    draw_centered_text(
        &track_lbl,
        vw * 0.5 * s,
        (vh * 0.14 + 26.0) * s,
        13.5 * s,
        if cur_track.rare { GOLD } else { LIGHTGRAY },
    );

    let bw = 290.0;
    let bx = vw * 0.5 - bw * 0.5;
    let by = vh * 0.24;
    if ui_button_v_focused(
        Rect::new(bx, by, bw, 46.0),
        s,
        "WZNOW",
        None,
        CYAN,
        show_focus && fidx == 0,
    ) {
        action = Some(PauseAction::Resume);
    }
    if ui_button_v_focused(
        Rect::new(bx, by + 56.0, bw, 46.0),
        s,
        "OPCJE",
        None,
        GOLD,
        show_focus && fidx == 1,
    ) {
        action = Some(PauseAction::OpenSettings);
    }
    if ui_button_v_focused(
        Rect::new(bx, by + 112.0, bw, 46.0),
        s,
        "ZAPISZ I WYJDZ",
        Some("Zapisuje postep do wznowienia"),
        GREEN,
        show_focus && fidx == 2,
    ) {
        action = Some(PauseAction::SaveAndQuit);
    }
    if ui_button_v_focused(
        Rect::new(bx, by + 168.0, bw, 46.0),
        s,
        "PRZERWIJ LOT",
        Some("Konczy lot i zachowuje shardy"),
        PINK,
        show_focus && fidx == 3,
    ) {
        action = Some(PauseAction::AbortRun);
    }
    if ui_button_v_focused(
        Rect::new(bx, by + 224.0, bw, 44.0),
        s,
        "NASTEPNY UTWOR",
        Some(cur_track.name),
        if cur_track.rare { GOLD } else { PURPLE },
        show_focus && fidx == 4,
    ) {
        action = Some(PauseAction::NextTrack);
    }

    if game.ui_focus.gamepad_nav_active || game.gamepad.last_snapshot.connected {
        let gl = game.gamepad.layout();
        let prompt = format!(
            "[D-PAD] WYBOR   {} ZATWIERDZ   {} NASTEPNY UTWOR   {} WZNOW",
            gl.confirm_label(),
            gl.rb_label(),
            gl.back_label()
        );
        draw_centered_text(
            &prompt,
            vw * 0.5 * s,
            (vh - 18.0) * s,
            12.0 * s,
            Color::from_rgba(165, 195, 225, 210),
        );
    }

    if let Some(act) = action {
        match act {
            PauseAction::Resume => game.resume_run(),
            PauseAction::OpenSettings => {
                game.prev_state = ScreenState::Paused;
                game.ui_focus.settings_idx = 0;
                game.state = ScreenState::Settings;
            }
            PauseAction::SaveAndQuit => game.save_and_quit_to_menu(),
            PauseAction::AbortRun => game.finish_run(false),
            PauseAction::NextTrack => game.skip_music_track(),
        }
    }
}

pub fn render_settings(game: &mut Game, vp: Viewport, nav: MenuNavInput) {
    let s = vp.scale;
    let vw = vp.vw;
    let vh = vp.vh;

    let mut close_requested =
        step_settings_nav(&mut game.settings, &mut game.ui_focus.settings_idx, nav);
    let show_focus = game.ui_focus.gamepad_nav_active;
    let fidx = game.ui_focus.settings_idx;

    draw_centered_text("OPCJE SYSTEMU", vw * 0.5 * s, 36.0 * s, 26.0 * s, CYAN);

    // Quick clickable jukebox skip pill in Settings header
    let cur_track = game.active_track();
    let skip_lbl = if cur_track.rare {
        format!("* {} * [NASTEPNY]", cur_track.name)
    } else {
        format!("UTWOR: {} [NASTEPNY]", cur_track.name)
    };
    let skip_w = 240.0;
    let skip_rect = Rect::new(vw - vp.safe_x - skip_w, 12.0, skip_w, 28.0);
    if ui_button_v_focused(
        skip_rect,
        s,
        &skip_lbl,
        None,
        if cur_track.rare { GOLD } else { PURPLE },
        false,
    ) {
        game.skip_music_track();
    }

    let total_w = (vw - vp.safe_x * 2.0).min(760.0);
    let gap_x = 14.0;
    let col_w = (total_w - gap_x) * 0.5;
    let left_x = vw * 0.5 - total_w * 0.5;
    let right_x = left_x + col_w + gap_x;

    // Column headers
    draw_centered_text(
        "AUDIO & EFEKTY",
        (left_x + col_w * 0.5) * s,
        68.0 * s,
        14.0 * s,
        GOLD,
    );
    draw_centered_text(
        "STEROWANIE & SYSTEM",
        (right_x + col_w * 0.5) * s,
        68.0 * s,
        14.0 * s,
        GOLD,
    );

    let start_y = 74.0;
    let row_h = ((vh - 144.0) / 8.0).clamp(34.0, 44.0);
    let btn_h = (row_h - 4.0).max(30.0);

    let st = game.settings;
    let shake_txt = match st.shake_intensity {
        0 => "OFF",
        1..=75 => "50%",
        _ => "100%",
    };
    let q_eff = st.effective_quality();
    let q_col = match q_eff {
        crate::game::GraphicsQuality::Low => SLATE,
        crate::game::GraphicsQuality::Medium => GOLD,
        crate::game::GraphicsQuality::High => GREEN,
        crate::game::GraphicsQuality::Ultra => PURPLE,
        crate::game::GraphicsQuality::Max => PINK,
    };
    let pt_col = match st.path_tracing {
        crate::game::PathTracingMode::Off => SLATE,
        crate::game::PathTracingMode::Hybrid => CYAN,
        crate::game::PathTracingMode::Full => PINK,
    };
    let rows: [(String, &'static str, Color, bool); 15] = [
        // Left column: Audio + Graphics (indices 0..7)
        (
            format!("GLOSNOSC GLOWNA: {}%", st.master_volume),
            "< -10% | +10% >",
            if st.master_volume > 0 { CYAN } else { SLATE },
            true,
        ),
        (
            format!("EFEKTY SFX: {}%", st.sfx_volume),
            "< -10% | +10% >",
            if st.sfx_volume > 0 { CYAN } else { SLATE },
            true,
        ),
        (
            format!("GLOSNOSC MUZYKI: {}%", st.music_volume),
            "< Synthwave 0% - 100% >",
            if st.music_volume > 0 { PURPLE } else { SLATE },
            true,
        ),
        (
            format!("SHAKE EKRANU: {}", shake_txt),
            "< OFF / 50% / 100% >",
            if st.shake_intensity > 0 { CYAN } else { SLATE },
            true,
        ),
        (
            format!(
                "HIT-STOP: {}",
                if st.hit_stop { "WLACZONY" } else { "WYLACZONY" }
            ),
            "Pauza klatki przy trafieniu",
            if st.hit_stop { CYAN } else { SLATE },
            false,
        ),
        (
            format!(
                "OBRAZENIA: {}",
                if st.dmg_nums { "WLACZONE" } else { "WYLACZONE" }
            ),
            "Plywajace liczby trafien",
            if st.dmg_nums { CYAN } else { SLATE },
            false,
        ),
        (
            format!("JAKOSC GRAFIKI: {}", q_eff.label()),
            "< NISKA / SREDNIA / WYSOKA / ULTRA / MAX >",
            q_col,
            true,
        ),
        // Right column: Controls + Display/Perf (indices 7..14)
        (
            format!(
                "AUTO-AIM: {}",
                if st.auto_aim { "WLACZONY" } else { "WYLACZONY" }
            ),
            "Automatyczne namierzanie wrogow",
            if st.auto_aim { CYAN } else { SLATE },
            false,
        ),
        (
            format!(
                "AUTO-FIRE: {}",
                if st.auto_fire {
                    "WLACZONY"
                } else {
                    "WYLACZONY"
                }
            ),
            "Wylacz, aby strzelac spustem/LPM",
            if st.auto_fire { CYAN } else { SLATE },
            false,
        ),
        (
            format!(
                "DRAZEK DOTYKU: {}",
                if st.fixed_stick { "STALY" } else { "PLYWAJACY" }
            ),
            "Pozycja lewego drazka dotykowego",
            CYAN,
            false,
        ),
        (
            format!("MARTWA STREFA: {}%", st.stick_deadzone),
            "< 5% - 30% (Dotyk + Pad) >",
            CYAN,
            true,
        ),
        (
            format!(
                "WIBRACJE PADA: {}",
                if st.vibration {
                    "WLACZONE"
                } else {
                    "WYLACZONE"
                }
            ),
            "Delikatne impulsy (domyslnie WYLACZONE)",
            if st.vibration { GREEN } else { SLATE },
            false,
        ),
        (
            format!(
                "PERF HUD: {}",
                if st.perf_hud { "WLACZONY" } else { "WYLACZONY" }
            ),
            "Licznik FPS, ms i liczby obiektow",
            if st.perf_hud { GOLD } else { SLATE },
            false,
        ),
        (
            format!("ROZDZIELCZOSC RENDERU: {}%", st.render_scale),
            "< 75% - 200% (Super-Sampling) >",
            if st.render_scale > 100 {
                PURPLE
            } else if st.render_scale < 100 {
                GOLD
            } else {
                CYAN
            },
            true,
        ),
        // Index 14: Path Tracing placed cleanly on row 7 of left column (right below JAKOSC GRAFIKI)
        (
            format!("PATH TRACING: {}", st.path_tracing.label()),
            "< WYLACZONY / HYBRYDOWY / PELNY (SDF GI) >",
            pt_col,
            true,
        ),
    ];

    for (idx, (label, sub, col, is_slider)) in rows.iter().enumerate() {
        let (rx, row_idx) = if idx < 7 {
            (left_x, idx)
        } else if idx == 14 {
            (left_x, 7)
        } else {
            (right_x, idx - 7)
        };
        let ry = start_y + row_idx as f32 * row_h;
        let rect = Rect::new(rx, ry, col_w, btn_h);

        let hit_x = ui_button_hit_x(rect, s);
        let _ = ui_button_v_focused(rect, s, label, Some(sub), *col, show_focus && fidx == idx);
        if let Some(rel_x) = hit_x {
            game.ui_focus.settings_idx = idx;
            if *is_slider {
                if rel_x < 0.35 {
                    adjust_setting(&mut game.settings, idx, -1);
                } else if rel_x > 0.65 {
                    adjust_setting(&mut game.settings, idx, 1);
                } else {
                    cycle_or_toggle_setting(&mut game.settings, idx);
                }
            } else {
                cycle_or_toggle_setting(&mut game.settings, idx);
            }
            game.commit_settings();
        }
    }

    let back_w = total_w.min(340.0);
    let back_y = (start_y + 8.0 * row_h + 6.0).min(vh - 50.0);
    if ui_button_v_focused(
        Rect::new(vw * 0.5 - back_w * 0.5, back_y, back_w, 40.0),
        s,
        "ZAPISZ I WROC",
        None,
        GOLD,
        show_focus && fidx == 15,
    ) {
        close_requested = true;
    }

    if game.ui_focus.gamepad_nav_active || game.gamepad.last_snapshot.connected {
        let gl = game.gamepad.layout();
        let prompt = format!(
            "[D-PAD] NAWIGACJA/SUWAK   {} ZMIEN   {} KOLUMNA   {} WROC",
            gl.confirm_label(),
            gl.tabs_label(),
            gl.back_label()
        );
        draw_centered_text(
            &prompt,
            vw * 0.5 * s,
            (vh - 7.0) * s,
            11.5 * s,
            Color::from_rgba(165, 195, 225, 210),
        );
    }

    if nav.any_pressed() {
        game.commit_settings();
    }

    if close_requested {
        game.commit_settings();
        game.touch.clear();
        game.state = game.prev_state;
    }
}

pub fn render_level_up(game: &mut Game, vp: Viewport, nav: MenuNavInput) {
    render_world(game, vp);
    let s = vp.scale;
    let vw = vp.vw;

    let mut chosen_slot = step_levelup_nav(&mut game.ui_focus.levelup_idx, nav);
    if is_key_pressed(KeyCode::Key1) {
        chosen_slot = Some(0);
    } else if is_key_pressed(KeyCode::Key2) {
        chosen_slot = Some(1);
    } else if is_key_pressed(KeyCode::Key3) {
        chosen_slot = Some(2);
    }

    let show_focus = game.ui_focus.gamepad_nav_active;
    let fidx = game.ui_focus.levelup_idx;

    draw_rectangle(0.0, 0.0, vp.sw, vp.sh, Color::from_rgba(4, 6, 11, 215));
    draw_centered_text("OVERCLOCK RDZENIA", vw * 0.5 * s, 68.0 * s, 32.0 * s, CYAN);
    let cw = (vw - vp.safe_x * 2.0).min(460.0);
    let choices = game.level_choices;
    for (i, opt) in choices.iter().enumerate() {
        let is_evo = opt.id >= 12;
        let (tag, card_col) = if is_evo {
            ("[EWOLUCJA OVERCLOCK]", GOLD)
        } else {
            match opt.id {
                0..=3 | 10 => ("[BRON]", CYAN),
                4..=6 => ("[UMIEJETNOSC]", PURPLE),
                _ => ("[PRZETRWANIE]", GREEN),
            }
        };
        let rect = Rect::new(vw * 0.5 - cw * 0.5, 110.0 + i as f32 * 88.0, cw, 74.0);
        if is_evo {
            draw_rectangle_lines(
                (rect.x - 4.0) * s,
                (rect.y - 4.0) * s,
                (rect.w + 8.0) * s,
                (rect.h + 8.0) * s,
                2.0 * s,
                PURPLE,
            );
        }
        let titled = format!("{}  {}", opt.title, tag);
        if ui_button_v_focused(
            rect,
            s,
            &titled,
            Some(opt.desc),
            card_col,
            show_focus && fidx == i,
        ) {
            chosen_slot = Some(i);
        }
    }

    if game.ui_focus.gamepad_nav_active || game.gamepad.last_snapshot.connected {
        let gl = game.gamepad.layout();
        let prompt = format!(
            "[D-PAD] / {} KARTA   {} WYBIERZ ULEPSZENIE",
            gl.tabs_label(),
            gl.confirm_label()
        );
        draw_centered_text(
            &prompt,
            vw * 0.5 * s,
            (vp.vh - 22.0) * s,
            12.5 * s,
            Color::from_rgba(165, 195, 225, 210),
        );
    }

    if let Some(slot) = chosen_slot {
        let id = choices[slot.min(2)].id;
        game.apply_upgrade(id);
    }
}

pub fn render_stage_transition(game: &mut Game, vp: Viewport, nav: MenuNavInput) {
    render_world(game, vp);
    let s = vp.scale;
    let vw = vp.vw;
    let vh = vp.vh;

    let mut action = step_stage_transition_nav(&mut game.ui_focus.stage_trans_idx, nav);
    let show_focus = game.ui_focus.gamepad_nav_active;
    let fidx = game.ui_focus.stage_trans_idx;

    let next_stage = crate::progression::stage_by_level(game.pending_stage_level);
    let accent = next_stage.grid_color(255);

    draw_rectangle(0.0, 0.0, vp.sw, vp.sh, Color::from_rgba(4, 6, 11, 222));
    draw_centered_text(
        &format!("POZIOM {} UKONCZONY!", game.stage_level),
        vw * 0.5 * s,
        vh * 0.17 * s,
        24.0 * s,
        GOLD,
    );
    draw_centered_text(
        &format!(
            "NASTEPNY: POZIOM {} - {}",
            next_stage.level, next_stage.name
        ),
        vw * 0.5 * s,
        (vh * 0.17 + 36.0) * s,
        28.0 * s,
        accent,
    );
    draw_centered_text(
        next_stage.subtitle,
        vw * 0.5 * s,
        (vh * 0.17 + 64.0) * s,
        15.0 * s,
        LIGHTGRAY,
    );

    let bw = (vw - vp.safe_x * 2.0).min(460.0);
    let bx = vw * 0.5 - bw * 0.5;
    let by = vh * 0.40;

    if ui_button_v_focused(
        Rect::new(bx, by, bw, 68.0),
        s,
        "NAPRAWA POLOWA",
        Some("Odzyskaj +45% HP oraz pelna tarcze przed kolejnym poziomem"),
        GREEN,
        show_focus && fidx == 0,
    ) {
        action = Some(StageTransitionAction::RepairHull);
    }

    if ui_button_v_focused(
        Rect::new(bx, by + 84.0, bw, 68.0),
        s,
        "BONUSOWY OVERCLOCK",
        Some("Dobierz dodatkowa karte ulepszenia przed wejsciem do sektora"),
        CYAN,
        show_focus && fidx == 1,
    ) {
        action = Some(StageTransitionAction::BonusUpgrade);
    }

    if game.ui_focus.gamepad_nav_active || game.gamepad.last_snapshot.connected {
        let gl = game.gamepad.layout();
        let prompt = format!("[D-PAD] WYBOR   {} ZATWIERDZ", gl.confirm_label());
        draw_centered_text(
            &prompt,
            vw * 0.5 * s,
            (vh - 22.0) * s,
            12.5 * s,
            Color::from_rgba(165, 195, 225, 210),
        );
    }

    if let Some(act) = action {
        match act {
            StageTransitionAction::RepairHull => game.complete_stage_transition(false, vp),
            StageTransitionAction::BonusUpgrade => game.complete_stage_transition(true, vp),
        }
    }
}

pub fn render_sector_clear(game: &mut Game, vp: Viewport, nav: MenuNavInput) {
    render_world(game, vp);
    let s = vp.scale;
    let vw = vp.vw;
    let vh = vp.vh;

    let mut action = step_sector_clear_nav(&mut game.ui_focus.sector_clear_idx, nav);
    let show_focus = game.ui_focus.gamepad_nav_active;
    let fidx = game.ui_focus.sector_clear_idx;

    draw_rectangle(0.0, 0.0, vp.sw, vp.sh, Color::from_rgba(4, 6, 11, 220));
    draw_centered_text(
        "SEKTOR OCZYSZCZONY!",
        vw * 0.5 * s,
        vh * 0.20 * s,
        34.0 * s,
        GOLD,
    );
    draw_centered_text(
        "OVERLORD BOSS POKONANY - WYBIERZ KOLEJNY KROK",
        vw * 0.5 * s,
        (vh * 0.20 + 34.0) * s,
        15.5 * s,
        CYAN,
    );

    let bonus = (game.run_shards / 4).max(50);
    let bw = (vw - vp.safe_x * 2.0).min(460.0);
    let bx = vw * 0.5 - bw * 0.5;
    let by = vh * 0.38;

    if ui_button_v_focused(
        Rect::new(bx, by, bw, 68.0),
        s,
        "SEKTOR NIESKONCZONY (OVERDRIVE)",
        Some("Kontynuuj z eskalujacymi mnoznikami wrogow i +30%/petla nagrod"),
        PURPLE,
        show_focus && fidx == 0,
    ) {
        action = Some(SectorClearAction::EnterEndless);
    }

    let extract_sub = format!("Zakoncz lot zwyciestwem (+{} bonusowych SHARDS)", bonus);
    if ui_button_v_focused(
        Rect::new(bx, by + 84.0, bw, 68.0),
        s,
        "EKSTRAKCJA DO HANGARU",
        Some(&extract_sub),
        GREEN,
        show_focus && fidx == 1,
    ) {
        action = Some(SectorClearAction::ExtractVictory);
    }

    if game.ui_focus.gamepad_nav_active || game.gamepad.last_snapshot.connected {
        let gl = game.gamepad.layout();
        let prompt = format!(
            "[D-PAD] WYBOR   {} ZATWIERDZ   {} EKSTRAKCJA",
            gl.confirm_label(),
            gl.back_label()
        );
        draw_centered_text(
            &prompt,
            vw * 0.5 * s,
            (vh - 22.0) * s,
            12.5 * s,
            Color::from_rgba(165, 195, 225, 210),
        );
    }

    if let Some(act) = action {
        match act {
            SectorClearAction::EnterEndless => game.enter_endless_mode(vp),
            SectorClearAction::ExtractVictory => game.extract_victory(),
        }
    }
}

pub fn render_game_over(game: &mut Game, vp: Viewport, victory: bool, nav: MenuNavInput) {
    let s = vp.scale;
    let vw = vp.vw;
    let vh = vp.vh;

    let title = if victory {
        "SEKTOR DEMO OCZYSZCZONY"
    } else {
        "RDZEN ZNISZCZONY"
    };
    let diff = game.difficulty();
    let ship = game.selected_ship();

    draw_centered_text(
        title,
        vw * 0.5 * s,
        vh * 0.22 * s,
        34.0 * s,
        if victory { CYAN } else { PINK },
    );
    draw_centered_text(
        &format!("{}  |  {} ({:.1}x)", ship.name, diff.name, diff.shard_mult),
        vw * 0.5 * s,
        (vh * 0.22 + 34.0) * s,
        17.0 * s,
        diff.color(),
    );
    if game.is_new_record {
        draw_centered_text(
            "* NOWY REKORD OSOBISTY! *",
            vw * 0.5 * s,
            (vh * 0.22 + 62.0) * s,
            19.0 * s,
            GOLD,
        );
    }

    let stat_y = vh * 0.22 + if game.is_new_record { 96.0 } else { 76.0 };
    draw_centered_text(
        &format!("FALA: {}  |  POZIOM: {}", game.wave, game.level),
        vw * 0.5 * s,
        stat_y * s,
        22.0 * s,
        WHITE,
    );
    draw_centered_text(
        &format!(
            "ZNISZCZENI: {}  |  SHARDS: +{}",
            game.kills, game.run_shards
        ),
        vw * 0.5 * s,
        (stat_y + 32.0) * s,
        22.0 * s,
        GOLD,
    );
    draw_centered_text(
        &format!(
            "NAJLEPSZA FALA: {}  |  REKORD KILLS: {}",
            game.meta.best_wave, game.meta.best_kills
        ),
        vw * 0.5 * s,
        (stat_y + 62.0) * s,
        16.0 * s,
        LIGHTGRAY,
    );
    if ui_button_v_focused(
        Rect::new(vw * 0.5 - 150.0, stat_y + 92.0, 300.0, 54.0),
        s,
        "POWROT DO HANGARU",
        None,
        CYAN,
        game.ui_focus.gamepad_nav_active,
    ) || nav.confirm
        || nav.back
    {
        game.touch.clear();
        game.ui_focus.menu_idx = 0;
        game.state = ScreenState::Menu;
    }

    if game.ui_focus.gamepad_nav_active || game.gamepad.last_snapshot.connected {
        let gl = game.gamepad.layout();
        let prompt = format!(
            "{} / {} POWROT DO HANGARU",
            gl.confirm_label(),
            gl.back_label()
        );
        draw_centered_text(
            &prompt,
            vw * 0.5 * s,
            (vh - 22.0) * s,
            12.5 * s,
            Color::from_rgba(165, 195, 225, 210),
        );
    }
}
