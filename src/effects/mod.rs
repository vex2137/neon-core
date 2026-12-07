//! Visual effects pool: particles, rings, arcs, floating texts, screen shake, hit-stop.

pub mod floating_text;
pub mod particles;

pub use floating_text::{DmgText, TextBuf};
pub use particles::{ArcBolt, Particle, Ring, TrailGhost};

use crate::game::config::{
    MAX_ARCS, MAX_GHOSTS, MAX_GHOSTS_EXTREME, MAX_PARTICLES, MAX_PARTICLES_EXTREME, MAX_RINGS,
    MAX_TEXTS,
};
use macroquad::color::Color;
use macroquad::math::Vec2;

pub const RIBBON_CAP: usize = 18;

pub struct EffectsPool {
    pub particles: Vec<Particle>,
    pub rings: Vec<Ring>,
    pub texts: Vec<DmgText>,
    pub arcs: Vec<ArcBolt>,
    pub ghosts: Vec<TrailGhost>,
    /// Stack-allocated continuous player ribbon trail for `GraphicsQuality::Max`.
    pub ribbon: [Vec2; RIBBON_CAP],
    pub ribbon_len: usize,
    pub ribbon_accum: f32,
    pub max_particles: usize,
    pub max_ghosts: usize,
    pub shake: f32,
    pub hit_stop: f32,
    pub hurt_flash: f32,
    /// Chromatic aberration / shockwave edge flash intensity (`0.0..=1.0`, `MAX` mode).
    pub chroma_flash: f32,
}

impl EffectsPool {
    pub fn new() -> Self {
        Self {
            particles: Vec::with_capacity(MAX_PARTICLES_EXTREME),
            rings: Vec::with_capacity(MAX_RINGS),
            texts: Vec::with_capacity(MAX_TEXTS),
            arcs: Vec::with_capacity(MAX_ARCS),
            ghosts: Vec::with_capacity(MAX_GHOSTS_EXTREME),
            ribbon: [Vec2::ZERO; RIBBON_CAP],
            ribbon_len: 0,
            ribbon_accum: 0.0,
            max_particles: MAX_PARTICLES,
            max_ghosts: MAX_GHOSTS,
            shake: 0.0,
            hit_stop: 0.0,
            hurt_flash: 0.0,
            chroma_flash: 0.0,
        }
    }

    pub fn set_particle_cap(&mut self, cap: usize) {
        self.max_particles = cap.clamp(32, MAX_PARTICLES_EXTREME);
        if self.particles.len() > self.max_particles {
            self.particles.truncate(self.max_particles);
        }
    }

    pub fn set_ghost_cap(&mut self, cap: usize) {
        self.max_ghosts = cap.min(MAX_GHOSTS_EXTREME);
        if self.ghosts.len() > self.max_ghosts {
            self.ghosts.truncate(self.max_ghosts);
        }
    }

    /// Scales burst particle counts by active quality budget (Low = 0.5x, High/Ultra = 1x, Max = 1.6x).
    #[inline]
    pub fn scaled_burst_count(&self, base_count: usize) -> usize {
        if self.max_particles > MAX_PARTICLES {
            ((base_count as f32 * 1.65).round() as usize).max(1)
        } else if self.max_particles < MAX_PARTICLES {
            (base_count / 2).max(1)
        } else {
            base_count
        }
    }

    pub fn clear(&mut self) {
        self.particles.clear();
        self.rings.clear();
        self.texts.clear();
        self.arcs.clear();
        self.ghosts.clear();
        self.ribbon_len = 0;
        self.ribbon_accum = 0.0;
        self.shake = 0.0;
        self.hit_stop = 0.0;
        self.hurt_flash = 0.0;
        self.chroma_flash = 0.0;
    }

    /// Appends the player's current position to the zero-alloc connected ribbon trail.
    pub fn record_ribbon(&mut self, pos: Vec2, dt: f32) {
        self.ribbon_accum += dt;
        if self.ribbon_accum < 0.014 && self.ribbon_len > 0 {
            return;
        }
        self.ribbon_accum = 0.0;
        if self.ribbon_len < RIBBON_CAP {
            self.ribbon[self.ribbon_len] = pos;
            self.ribbon_len += 1;
        } else {
            self.ribbon.copy_within(1..RIBBON_CAP, 0);
            self.ribbon[RIBBON_CAP - 1] = pos;
        }
    }

    /// Triggers a brief chromatic-aberration / neon edge flash in `MAX` graphics mode.
    pub fn add_chroma_flash(&mut self, amount: f32) {
        if amount.is_finite() && amount > 0.0 {
            self.chroma_flash = self.chroma_flash.max(amount.clamp(0.0, 1.0));
        }
    }

    pub fn spawn_particle(&mut self, pos: Vec2, vel: Vec2, life: f32, size: f32, color: Color) {
        if self.particles.len() >= self.max_particles {
            return;
        }
        self.particles.push(Particle {
            pos,
            vel,
            life,
            max_life: life.max(0.001),
            size,
            color,
        });
    }

    pub fn spawn_ring(&mut self, pos: Vec2, max_radius: f32, color: Color, life: f32) {
        self.spawn_ring_ex(pos, max_radius, color, life, false);
    }

    /// Spawns a high-impact dual-band neon shockwave ring (EMP, Boss/Elite kill, Level-Up).
    pub fn spawn_shockwave(&mut self, pos: Vec2, max_radius: f32, color: Color, life: f32) {
        self.spawn_ring_ex(pos, max_radius, color, life, true);
    }

    fn spawn_ring_ex(
        &mut self,
        pos: Vec2,
        max_radius: f32,
        color: Color,
        life: f32,
        shockwave: bool,
    ) {
        if self.rings.len() >= MAX_RINGS {
            return;
        }
        self.rings.push(Ring {
            pos,
            radius: 4.0,
            max_radius,
            life,
            max_life: life.max(0.001),
            color,
            shockwave,
        });
    }

    /// Spawns a fading ship silhouette afterimage for motion trails and Dash ghosts.
    pub fn spawn_ghost(
        &mut self,
        pos: Vec2,
        angle: f32,
        ship_id: u32,
        color: Color,
        life: f32,
        is_dash: bool,
    ) {
        let cap = self.max_ghosts;
        if cap == 0 {
            return;
        }
        if self.ghosts.len() >= cap {
            self.ghosts.swap_remove(0);
        }
        self.ghosts.push(TrailGhost {
            pos,
            angle,
            ship_id,
            life,
            max_life: life.max(0.001),
            color,
            is_dash,
        });
    }

    pub fn spawn_text(&mut self, pos: Vec2, val: TextBuf<32>, color: Color) {
        if self.texts.len() >= MAX_TEXTS {
            return;
        }
        self.texts.push(DmgText {
            pos,
            val,
            life: 0.55,
            color,
        });
    }

    pub fn spawn_arc(&mut self, a: Vec2, b: Vec2) {
        if self.arcs.len() >= MAX_ARCS {
            return;
        }
        self.arcs.push(ArcBolt { a, b, life: 0.14 });
    }

    /// Applies camera shake scaled by `shake_scale` (`0.0`, `0.5`, or `1.0`).
    pub fn add_shake(&mut self, amount: f32, shake_scale: f32) {
        if shake_scale > 0.0 && amount.is_finite() && shake_scale.is_finite() {
            self.shake = self.shake.max(amount * shake_scale.clamp(0.0, 1.0));
        }
    }

    /// Schedules impact freeze-frame when `enabled` is true.
    pub fn add_hit_stop(&mut self, duration: f32, enabled: bool) {
        if enabled && duration.is_finite() && duration > 0.0 {
            self.hit_stop = self.hit_stop.max(duration);
        }
    }

    /// Consumes hit-stop time. Returns `true` if simulation should pause this frame.
    pub fn consume_hit_stop(&mut self, dt: f32) -> bool {
        if self.hit_stop > 0.0 {
            self.hit_stop = (self.hit_stop - dt).max(0.0);
            if self.shake > 0.0 {
                self.shake = (self.shake - dt * 22.0).max(0.0);
            }
            return true;
        }
        false
    }

    pub fn update(&mut self, dt: f32) {
        if self.hurt_flash > 0.0 {
            self.hurt_flash = (self.hurt_flash - dt * 2.8).max(0.0);
        }
        if self.chroma_flash > 0.0 {
            self.chroma_flash = (self.chroma_flash - dt * 2.2).max(0.0);
        }

        let mut pi = self.particles.len();
        while pi > 0 {
            pi -= 1;
            let vel = self.particles[pi].vel;
            self.particles[pi].pos += vel * dt;
            self.particles[pi].life -= dt;
            if self.particles[pi].life <= 0.0 {
                self.particles.swap_remove(pi);
            }
        }

        let mut ri = self.rings.len();
        while ri > 0 {
            ri -= 1;
            self.rings[ri].life -= dt;
            let ratio = (self.rings[ri].life / self.rings[ri].max_life).max(0.0);
            self.rings[ri].radius = self.rings[ri].max_radius * (1.0 - ratio);
            if self.rings[ri].life <= 0.0 {
                self.rings.swap_remove(ri);
            }
        }

        let mut ti = self.texts.len();
        while ti > 0 {
            ti -= 1;
            self.texts[ti].pos.y -= 52.0 * dt;
            self.texts[ti].life -= dt;
            if self.texts[ti].life <= 0.0 {
                self.texts.swap_remove(ti);
            }
        }

        let mut ai = self.arcs.len();
        while ai > 0 {
            ai -= 1;
            self.arcs[ai].life -= dt;
            if self.arcs[ai].life <= 0.0 {
                self.arcs.swap_remove(ai);
            }
        }

        let mut gi = self.ghosts.len();
        while gi > 0 {
            gi -= 1;
            self.ghosts[gi].life -= dt;
            if self.ghosts[gi].life <= 0.0 {
                self.ghosts.swap_remove(gi);
            }
        }

        if self.shake > 0.0 {
            self.shake = (self.shake - dt * 30.0).max(0.0);
        }
    }
}

impl Default for EffectsPool {
    fn default() -> Self {
        Self::new()
    }
}
