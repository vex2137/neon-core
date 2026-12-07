//! Sound resource bank with rate-limiting, SFX volume scaling, and an on-demand 13-track synthwave jukebox.

use super::procedural_audio::{
    synth_crit_soft, synth_hit_soft, synth_kill_soft, synth_shield_hit_soft, synth_track,
    synth_wav, track_recipe, TrackCategory, TrackRecipe, ALL_TRACKS,
};
use super::{
    load_sound_from_bytes, play_sound, set_sound_volume, stop_sound, PlaySoundParams, Sound,
};
use crate::rng::GameRng;

/// Low trigger probability (~5%) for secret rare anomaly tracks on wave/stage transitions or skips.
pub const RARE_TRACK_CHANCE: f32 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MusicTrack {
    None,
    Menu,
    Combat,
    Boss,
}

/// Selects the next track ID for `context` without repeating `last_played` back-to-back.
/// Rare tracks (`TrackCategory::Rare`) only trigger when `allow_rare` is true and the ~5% roll succeeds.
pub fn pick_next_track(
    context: MusicTrack,
    last_played: Option<u8>,
    allow_rare: bool,
    rng: &mut GameRng,
) -> u8 {
    if allow_rare && context != MusicTrack::None && rng.next_f32() < RARE_TRACK_CHANCE {
        return pick_by_category(TrackCategory::Rare, last_played, rng);
    }
    let category = match context {
        MusicTrack::Menu | MusicTrack::None => TrackCategory::Menu,
        MusicTrack::Combat => TrackCategory::Combat,
        MusicTrack::Boss => TrackCategory::Boss,
    };
    pick_by_category(category, last_played, rng)
}

fn pick_by_category(category: TrackCategory, exclude: Option<u8>, rng: &mut GameRng) -> u8 {
    let mut all_in_cat = [0_u8; 8];
    let mut all_len = 0_usize;
    let mut candidates = [0_u8; 8];
    let mut cand_len = 0_usize;

    for recipe in &ALL_TRACKS {
        if recipe.category == category {
            if all_len < all_in_cat.len() {
                all_in_cat[all_len] = recipe.id;
                all_len += 1;
            }
            if Some(recipe.id) != exclude && cand_len < candidates.len() {
                candidates[cand_len] = recipe.id;
                cand_len += 1;
            }
        }
    }
    if cand_len > 0 {
        candidates[rng.range_usize(0, cand_len)]
    } else if all_len > 0 {
        all_in_cat[rng.range_usize(0, all_len)]
    } else {
        0
    }
}

pub struct SoundBank {
    pub shoot: Option<Sound>,
    pub hit: Option<Sound>,
    pub crit: Option<Sound>,
    pub shield_hit: Option<Sound>,
    pub boom: Option<Sound>,
    pub dash: Option<Sound>,
    pub lvlup: Option<Sound>,
    pub warden_cue: Option<Sound>,
    // Single on-demand loaded music handle to keep startup instant and RAM minimal.
    pub active_music_sound: Option<Sound>,
    pub active_track_id: Option<u8>,
    pub pending_track_id: Option<u8>,
    pub active_music_vol: f32,
    pub applied_music_vol: f32,
    pub music_fade: f32,
    pub music_playing: bool,
    pub shoot_cd: f32,
    pub hit_cd: f32,
    pub crit_cd: f32,
    pub shield_cd: f32,
    pub boom_cd: f32,
}

impl SoundBank {
    pub fn empty() -> Self {
        Self {
            shoot: None,
            hit: None,
            crit: None,
            shield_hit: None,
            boom: None,
            dash: None,
            lvlup: None,
            warden_cue: None,
            active_music_sound: None,
            active_track_id: None,
            pending_track_id: None,
            active_music_vol: 0.0,
            applied_music_vol: 0.0,
            music_fade: 0.0,
            music_playing: false,
            shoot_cd: 0.0,
            hit_cd: 0.0,
            crit_cd: 0.0,
            shield_cd: 0.0,
            boom_cd: 0.0,
        }
    }

    /// Loads only compact SFX buffers on startup so boot is instantaneous;
    /// full music tracks are synthesized & loaded on-demand via `poll_music_load`.
    pub async fn load_all(&mut self) {
        self.shoot = load_sound_from_bytes(&synth_wav(420.0, 120.0, 0.06, 0.18, false))
            .await
            .ok();
        self.hit = load_sound_from_bytes(&synth_hit_soft()).await.ok();
        self.crit = load_sound_from_bytes(&synth_crit_soft()).await.ok();
        self.shield_hit = load_sound_from_bytes(&synth_shield_hit_soft()).await.ok();
        self.boom = load_sound_from_bytes(&synth_kill_soft()).await.ok();
        self.dash = load_sound_from_bytes(&synth_wav(170.0, 500.0, 0.13, 0.26, false))
            .await
            .ok();
        self.lvlup = load_sound_from_bytes(&synth_wav(330.0, 740.0, 0.26, 0.28, false))
            .await
            .ok();
        self.warden_cue = load_sound_from_bytes(&synth_wav(460.0, 680.0, 0.18, 0.22, false))
            .await
            .ok();
    }

    /// Returns metadata for the currently playing (or queued) jukebox track.
    #[inline]
    #[allow(dead_code)]
    pub fn current_track_recipe(&self) -> Option<&'static TrackRecipe> {
        self.pending_track_id
            .or(self.active_track_id)
            .map(track_recipe)
    }

    /// Advances smooth fade-in / fade-out envelope so track switches & skips never click or pop.
    pub fn tick_music_fade(&mut self, dt: f32) {
        let safe_dt = if dt.is_finite() {
            dt.clamp(0.0, 0.1)
        } else {
            0.0
        };
        if self.pending_track_id.is_some() && self.music_playing {
            // Fast 180ms smooth fade-out before swapping tracks
            self.music_fade = (self.music_fade - safe_dt * 5.6).max(0.0);
        } else if self.music_playing && self.active_music_vol > 0.001 {
            // Smooth 340ms fade-in after starting a track
            self.music_fade = (self.music_fade + safe_dt * 2.95).min(1.0);
        } else {
            self.music_fade = 0.0;
        }

        if self.music_playing {
            let eff = (self.active_music_vol * self.music_fade).clamp(0.0, 1.0);
            if (self.applied_music_vol - eff).abs() > 0.008 {
                if let Some(ref snd) = self.active_music_sound {
                    set_sound_volume(snd, eff);
                }
                self.applied_music_vol = eff;
            }
        }
    }

    /// Requests a specific jukebox track ID and target volume (ducks/mutes smoothly, loads on demand).
    pub fn sync_track(&mut self, desired_id: Option<u8>, volume: f32) {
        let vol = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            0.0
        };

        if vol <= 0.001 || desired_id.is_none() {
            if self.music_playing {
                if let Some(ref snd) = self.active_music_sound {
                    stop_sound(snd);
                }
                self.music_playing = false;
            }
            self.active_music_vol = 0.0;
            self.applied_music_vol = 0.0;
            self.music_fade = 0.0;
            self.pending_track_id = None;
            return;
        }

        let target_id = desired_id.unwrap();
        if self.active_track_id == Some(target_id) && self.pending_track_id.is_none() {
            self.active_music_vol = vol;
            if !self.music_playing {
                if let Some(ref snd) = self.active_music_sound {
                    self.music_fade = 0.0;
                    self.applied_music_vol = 0.0;
                    play_sound(
                        snd,
                        PlaySoundParams {
                            looped: true,
                            volume: 0.0,
                        },
                    );
                    self.music_playing = true;
                }
            } else {
                let eff = (vol * self.music_fade).clamp(0.0, 1.0);
                if (self.applied_music_vol - eff).abs() > 0.015 {
                    if let Some(ref snd) = self.active_music_sound {
                        set_sound_volume(snd, eff);
                    }
                    self.applied_music_vol = eff;
                }
            }
        } else {
            // Queue on-demand synthesis + load for the new track ID (waits for smooth fade-out if playing).
            self.pending_track_id = Some(target_id);
            self.active_music_vol = vol;
        }
    }

    /// On-demand async loader: once any outgoing track has faded cleanly to silence, swaps to the
    /// requested track and fades it in smoothly without clicks or pops.
    pub async fn poll_music_load(&mut self) {
        if self.music_playing && self.music_fade > 0.02 {
            return;
        }
        let Some(next_id) = self.pending_track_id.take() else {
            return;
        };
        if let Some(prev) = self.active_music_sound.take() {
            stop_sound(&prev);
        }
        self.music_playing = false;
        self.active_track_id = None;
        self.music_fade = 0.0;
        self.applied_music_vol = 0.0;

        if self.active_music_vol <= 0.001 {
            return;
        }

        let wav = synth_track(next_id);
        if let Ok(snd) = load_sound_from_bytes(&wav).await {
            play_sound(
                &snd,
                PlaySoundParams {
                    looped: true,
                    volume: 0.0,
                },
            );
            self.active_music_sound = Some(snd);
            self.active_track_id = Some(next_id);
            self.music_playing = true;
        }
    }

    pub fn tick_cooldowns(&mut self, dt: f32) {
        self.shoot_cd = (self.shoot_cd - dt).max(0.0);
        self.hit_cd = (self.hit_cd - dt).max(0.0);
        self.crit_cd = (self.crit_cd - dt).max(0.0);
        self.shield_cd = (self.shield_cd - dt).max(0.0);
        self.boom_cd = (self.boom_cd - dt).max(0.0);
    }

    /// Plays a sound scaled by `sfx_gain` (`master_volume * sfx_volume` in `0.0..=1.0`).
    pub fn play(&self, snd: &Option<Sound>, sfx_gain: f32, vol: f32) {
        let final_vol = (vol * sfx_gain).clamp(0.0, 1.0);
        if final_vol <= 0.001 || !final_vol.is_finite() {
            return;
        }
        if let Some(s) = snd {
            play_sound(
                s,
                PlaySoundParams {
                    looped: false,
                    volume: final_vol,
                },
            );
        }
    }

    pub fn play_shoot_throttled(&mut self, sfx_gain: f32) {
        if self.shoot_cd <= 0.0 {
            self.play(&self.shoot, sfx_gain, 0.42);
            self.shoot_cd = 0.060;
        }
    }

    /// Plays softened hit SFX with 45ms cooldown so high-ROF weapons never stack into harsh noise.
    pub fn play_hit_throttled(&mut self, sfx_gain: f32) {
        if self.hit_cd <= 0.0 {
            self.play(&self.hit, sfx_gain, 0.20);
            self.hit_cd = 0.045;
        }
    }

    /// Plays softened critical hit SFX with 65ms cooldown.
    pub fn play_crit_throttled(&mut self, sfx_gain: f32) {
        if self.crit_cd <= 0.0 {
            self.play(&self.crit, sfx_gain, 0.24);
            self.crit_cd = 0.065;
        }
    }

    /// Plays softened shield-absorb SFX with 60ms cooldown.
    pub fn play_shield_hit_throttled(&mut self, sfx_gain: f32) {
        if self.shield_cd <= 0.0 {
            self.play(&self.shield_hit, sfx_gain, 0.28);
            self.shield_cd = 0.060;
        }
    }

    /// Plays softened enemy destruction SFX with 40ms cooldown to prevent multi-kill clipping.
    pub fn play_boom_throttled(&mut self, sfx_gain: f32, vol: f32) {
        if self.boom_cd <= 0.0 {
            self.play(&self.boom, sfx_gain, vol * 0.78);
            self.boom_cd = 0.040;
        }
    }
}
