//! Top-level screen state, expanded user settings, and wave announcement banner state.

use crate::effects::TextBuf;
use crate::game::config::{MAX_GHOSTS, MAX_GHOSTS_EXTREME, MAX_PARTICLES, MAX_PARTICLES_EXTREME};
use macroquad::color::Color;

/// 5-tier visual quality preset controlling multi-pass neon glow, trails, grid lights, post-FX, and particles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum GraphicsQuality {
    Low = 0,
    Medium = 1,
    #[default]
    High = 2,
    Ultra = 3,
    Max = 4,
}

impl GraphicsQuality {
    #[inline]
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Low,
            1 => Self::Medium,
            2 => Self::High,
            3 => Self::Ultra,
            _ => Self::Max,
        }
    }

    #[inline]
    pub fn as_u8(self) -> u8 {
        self as u8
    }

    #[inline]
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "NISKA",
            Self::Medium => "SREDNIA",
            Self::High => "WYSOKA",
            Self::Ultra => "ULTRA",
            Self::Max => "MAX",
        }
    }

    #[inline]
    pub fn particle_cap(self) -> usize {
        match self {
            Self::Low => MAX_PARTICLES / 2,
            Self::Medium => (MAX_PARTICLES * 3) / 4,
            Self::High | Self::Ultra => MAX_PARTICLES,
            Self::Max => MAX_PARTICLES_EXTREME,
        }
    }

    #[inline]
    pub fn ghost_cap(self) -> usize {
        match self {
            Self::Low => 0,
            Self::Medium => 16,
            Self::High => 32,
            Self::Ultra => MAX_GHOSTS,
            Self::Max => MAX_GHOSTS_EXTREME,
        }
    }
}

/// Real-time GPU 2D SDF Path Tracing & Global Illumination mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum PathTracingMode {
    #[default]
    Off = 0,
    Hybrid = 1,
    Full = 2,
}

impl PathTracingMode {
    #[inline]
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Off,
            1 => Self::Hybrid,
            _ => Self::Full,
        }
    }

    #[inline]
    pub fn as_u8(self) -> u8 {
        self as u8
    }

    #[inline]
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "WYLACZONY",
            Self::Hybrid => "HYBRYDOWY",
            Self::Full => "PELNY",
        }
    }

    #[inline]
    pub fn ray_count(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Hybrid => 6,
            Self::Full => 10,
        }
    }
}

pub const RENDER_SCALES: [u16; 5] = [75, 100, 125, 150, 200];

/// Snaps any arbitrary percentage to the nearest supported render scale preset.
#[inline]
pub fn snap_render_scale(val: u16) -> u16 {
    let mut best = 100_u16;
    let mut best_diff = u16::MAX;
    for &preset in &RENDER_SCALES {
        let diff = val.abs_diff(preset);
        if diff < best_diff {
            best_diff = diff;
            best = preset;
        }
    }
    best
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenState {
    Menu,
    Playing,
    Paused,
    Settings,
    LevelUp,
    StageTransition,
    SectorClear,
    GameOver { victory: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    // Audio
    pub sound: bool,
    pub master_volume: u8, // 0..=100 in 10% steps
    pub sfx_volume: u8,    // 0..=100 in 10% steps
    pub music_volume: u8,  // 0..=100 (default 55, adjustable in 10% steps)

    // Visual & Feel
    pub shake_intensity: u8, // 0 = Off, 50 = 50%, 100 = 100%
    pub hit_stop: bool,
    pub dmg_nums: bool,
    pub high_particles: bool, // backward-compatible flag synced with graphics_quality
    pub graphics_quality: GraphicsQuality,
    pub path_tracing: PathTracingMode,
    pub render_scale: u16, // 75, 100, 125, 150, 200 (%)

    // Controls
    pub fixed_stick: bool,
    pub auto_aim: bool,
    pub auto_fire: bool,
    pub stick_deadzone: u8, // 5..=30 in 5% steps
    pub vibration: bool,    // OFF by default for desktop/DualSense comfort

    // Diagnostics
    pub perf_hud: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sound: true,
            master_volume: 100,
            sfx_volume: 100,
            music_volume: 55,
            shake_intensity: 100,
            hit_stop: true,
            dmg_nums: true,
            high_particles: true,
            graphics_quality: GraphicsQuality::High,
            path_tracing: PathTracingMode::Off,
            render_scale: 100,
            fixed_stick: false,
            auto_aim: true,
            auto_fire: true,
            stick_deadzone: 15,
            vibration: false,
            perf_hud: false,
        }
    }
}

impl Settings {
    /// Clamps and snaps all numeric setting values to valid ranges.
    #[inline]
    pub fn validated(mut self) -> Self {
        self.master_volume = ((self.master_volume.min(100) + 5) / 10) * 10;
        self.sfx_volume = ((self.sfx_volume.min(100) + 5) / 10) * 10;
        self.music_volume = self.music_volume.min(100);
        self.shake_intensity = if self.shake_intensity == 0 {
            0
        } else if self.shake_intensity <= 75 {
            50
        } else {
            100
        };
        self.render_scale = snap_render_scale(self.render_scale);
        let dz = self.stick_deadzone.clamp(5, 30);
        self.stick_deadzone = ((dz + 2) / 5) * 5;
        self.stick_deadzone = self.stick_deadzone.clamp(5, 30);
        self
    }

    /// Effective graphics quality tier, respecting legacy `high_particles = false`.
    #[inline]
    pub fn effective_quality(self) -> GraphicsQuality {
        if !self.high_particles && self.graphics_quality >= GraphicsQuality::High {
            GraphicsQuality::Low
        } else {
            self.graphics_quality
        }
    }

    /// Render resolution multiplier (`0.75` .. `2.0`).
    #[inline]
    pub fn render_scale_f32(self) -> f32 {
        snap_render_scale(self.render_scale) as f32 * 0.01
    }

    /// Effective SFX gain in `0.0..=1.0`, factoring in mute toggle, master volume, and SFX volume.
    #[inline]
    pub fn effective_sfx_gain(self) -> f32 {
        if !self.sound {
            0.0
        } else {
            (self.master_volume.min(100) as f32 * 0.01) * (self.sfx_volume.min(100) as f32 * 0.01)
        }
    }

    /// Effective background music gain in `0.0..=1.0`, factoring in mute toggle, master, and music volume.
    #[inline]
    pub fn effective_music_gain(self) -> f32 {
        if !self.sound {
            0.0
        } else {
            (self.master_volume.min(100) as f32 * 0.01) * (self.music_volume.min(100) as f32 * 0.01)
        }
    }

    /// Camera shake multiplier (`0.0`, `0.5`, or `1.0`).
    #[inline]
    pub fn shake_scale(self) -> f32 {
        (self.shake_intensity.min(100) as f32) * 0.01
    }

    /// Normalized analog / virtual stick deadzone in `0.05..=0.30`.
    #[inline]
    pub fn deadzone_f32(self) -> f32 {
        (self.stick_deadzone.clamp(5, 30) as f32) * 0.01
    }

    /// Active particle cap respecting Graphics Quality & legacy `high_particles`.
    #[inline]
    pub fn particle_cap(self) -> usize {
        self.effective_quality().particle_cap()
    }

    pub fn step_graphics_quality(&mut self, delta: i32) {
        let next = (self.graphics_quality.as_u8() as i32 + delta).clamp(0, 4) as u8;
        self.graphics_quality = GraphicsQuality::from_u8(next);
        self.high_particles = self.graphics_quality >= GraphicsQuality::High;
        self.path_tracing = if self.graphics_quality == GraphicsQuality::Max {
            PathTracingMode::Full
        } else {
            PathTracingMode::Off
        };
    }

    pub fn cycle_graphics_quality(&mut self) {
        let next = (self.graphics_quality.as_u8() + 1) % 5;
        self.graphics_quality = GraphicsQuality::from_u8(next);
        self.high_particles = self.graphics_quality >= GraphicsQuality::High;
        self.path_tracing = if self.graphics_quality == GraphicsQuality::Max {
            PathTracingMode::Full
        } else {
            PathTracingMode::Off
        };
    }

    pub fn step_path_tracing(&mut self, delta: i32) {
        let next = (self.path_tracing.as_u8() as i32 + delta).clamp(0, 2) as u8;
        self.path_tracing = PathTracingMode::from_u8(next);
    }

    pub fn cycle_path_tracing(&mut self) {
        let next = (self.path_tracing.as_u8() + 1) % 3;
        self.path_tracing = PathTracingMode::from_u8(next);
    }

    pub fn step_render_scale(&mut self, delta: i32) {
        let cur = snap_render_scale(self.render_scale);
        let idx = RENDER_SCALES.iter().position(|&p| p == cur).unwrap_or(1) as i32;
        let next = (idx + delta).clamp(0, (RENDER_SCALES.len() - 1) as i32) as usize;
        self.render_scale = RENDER_SCALES[next];
    }

    pub fn cycle_render_scale(&mut self) {
        let cur = snap_render_scale(self.render_scale);
        let idx = RENDER_SCALES.iter().position(|&p| p == cur).unwrap_or(1);
        self.render_scale = RENDER_SCALES[(idx + 1) % RENDER_SCALES.len()];
    }

    pub fn step_master_volume(&mut self, delta: i32) {
        let next = (self.master_volume as i32 + delta * 10).clamp(0, 100) as u8;
        self.master_volume = next;
        self.sound = self.master_volume > 0;
    }

    pub fn cycle_master_volume(&mut self) {
        self.master_volume = if self.master_volume >= 100 {
            0
        } else {
            (self.master_volume + 10).min(100)
        };
        self.sound = self.master_volume > 0;
    }

    pub fn step_sfx_volume(&mut self, delta: i32) {
        self.sfx_volume = (self.sfx_volume as i32 + delta * 10).clamp(0, 100) as u8;
    }

    pub fn cycle_sfx_volume(&mut self) {
        self.sfx_volume = if self.sfx_volume >= 100 {
            0
        } else {
            (self.sfx_volume + 10).min(100)
        };
    }

    pub fn step_music_volume(&mut self, delta: i32) {
        let snapped = ((self.music_volume as i32 + 5) / 10) * 10;
        self.music_volume = (snapped + delta * 10).clamp(0, 100) as u8;
    }

    pub fn cycle_music_volume(&mut self) {
        let snapped = ((self.music_volume as i32 + 5) / 10) * 10;
        self.music_volume = if snapped >= 100 {
            0
        } else {
            (snapped + 10).min(100) as u8
        };
    }

    pub fn step_shake(&mut self, delta: i32) {
        let idx = match self.shake_intensity {
            0 => 0_i32,
            1..=75 => 1,
            _ => 2,
        };
        let next = (idx + delta).clamp(0, 2);
        self.shake_intensity = match next {
            0 => 0,
            1 => 50,
            _ => 100,
        };
    }

    pub fn cycle_shake(&mut self) {
        self.shake_intensity = match self.shake_intensity {
            0 => 50,
            1..=75 => 100,
            _ => 0,
        };
    }

    pub fn step_deadzone(&mut self, delta: i32) {
        self.stick_deadzone = (self.stick_deadzone as i32 + delta * 5).clamp(5, 30) as u8;
    }

    pub fn cycle_deadzone(&mut self) {
        self.stick_deadzone = if self.stick_deadzone >= 30 {
            5
        } else {
            (self.stick_deadzone + 5).min(30)
        };
    }
}

#[derive(Clone, Copy)]
pub struct BannerState {
    pub title: TextBuf<64>,
    pub subtitle: TextBuf<80>,
    pub timer: f32,
    pub color: Color,
}

impl BannerState {
    pub fn new() -> Self {
        Self {
            title: TextBuf::new(),
            subtitle: TextBuf::new(),
            timer: 0.0,
            color: Color::from_rgba(5, 217, 232, 255),
        }
    }

    pub fn show(&mut self, title: &str, subtitle: &str, duration: f32, color: Color) {
        self.title = TextBuf::from_str_trunc(title);
        self.subtitle = TextBuf::from_str_trunc(subtitle);
        self.timer = duration.max(0.0);
        self.color = color;
    }

    pub fn tick(&mut self, dt: f32) {
        if self.timer > 0.0 {
            self.timer = (self.timer - dt).max(0.0);
        }
    }
}

impl Default for BannerState {
    fn default() -> Self {
        Self::new()
    }
}
