//! Zero-allocation rolling frame-time and entity telemetry tracker.

const WINDOW_LEN: usize = 120;
const FPS_UPDATE_INTERVAL_SEC: f32 = 0.25;
const COMMON_REFRESH_RATES: [u32; 11] = [30, 60, 75, 90, 120, 144, 165, 180, 240, 300, 360];

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub struct FrameSnapshot {
    pub avg_ms: f32,
    pub max_ms: f32,
    pub sim_avg_ms: f32,
    pub display_fps: u32,
    pub enemies: usize,
    pub bullets: usize,
    pub e_bullets: usize,
    pub particles: usize,
    pub grid_cells_used: usize,
}

pub struct PerfMetrics {
    samples_ms: [f32; WINDOW_LEN],
    sim_samples_ms: [f32; WINDOW_LEN],
    sum_ms: f32,
    sum_sim_ms: f32,
    cached_max_ms: f32,
    cursor: usize,
    count: usize,
    fps_accum_dt: f32,
    fps_accum_frames: u32,
    display_fps: u32,
    last_snapshot: FrameSnapshot,
}

impl PerfMetrics {
    pub fn new() -> Self {
        Self {
            samples_ms: [0.0; WINDOW_LEN],
            sim_samples_ms: [0.0; WINDOW_LEN],
            sum_ms: 0.0,
            sum_sim_ms: 0.0,
            cached_max_ms: 0.0,
            cursor: 0,
            count: 0,
            fps_accum_dt: 0.0,
            fps_accum_frames: 0,
            display_fps: 0,
            last_snapshot: FrameSnapshot {
                avg_ms: 0.0,
                max_ms: 0.0,
                sim_avg_ms: 0.0,
                display_fps: 0,
                enemies: 0,
                bullets: 0,
                e_bullets: 0,
                particles: 0,
                grid_cells_used: 0,
            },
        }
    }

    #[inline]
    pub fn display_fps(&self) -> u32 {
        self.display_fps
    }

    fn update_display_fps(&mut self, dt_seconds: f32, avg_ms: f32, max_ms: f32) {
        if !dt_seconds.is_finite() || dt_seconds <= 0.0 {
            return;
        }
        self.fps_accum_dt += dt_seconds;
        self.fps_accum_frames = self.fps_accum_frames.saturating_add(1);

        let should_update = self.fps_accum_dt >= FPS_UPDATE_INTERVAL_SEC || self.display_fps == 0;
        if !should_update {
            return;
        }

        let bucket_fps = self.fps_accum_frames as f32 / self.fps_accum_dt.max(1e-4);
        let rolling_fps = if avg_ms > 0.05 {
            1000.0 / avg_ms
        } else {
            bucket_fps
        };
        let smoothed_fps = if self.count >= 16 {
            rolling_fps * 0.72 + bucket_fps * 0.28
        } else {
            bucket_fps
        };

        // Snap to standard refresh rates within ±1.5 FPS when frame-time variance is low.
        let low_variance = (max_ms - avg_ms).abs() <= 3.0;
        let mut candidate = smoothed_fps.round().max(1.0) as u32;
        if low_variance {
            for &rate in &COMMON_REFRESH_RATES {
                if (smoothed_fps - rate as f32).abs() <= 1.5 {
                    candidate = rate;
                    break;
                }
            }
        } else if self.display_fps > 0 && (smoothed_fps - self.display_fps as f32).abs() < 0.85 {
            candidate = self.display_fps;
        }

        self.display_fps = candidate;
        if self.fps_accum_dt >= FPS_UPDATE_INTERVAL_SEC {
            self.fps_accum_dt = 0.0;
            self.fps_accum_frames = 0;
        }
    }

    #[cfg(test)]
    pub fn record_frame(
        &mut self,
        dt_seconds: f32,
        enemies: usize,
        bullets: usize,
        e_bullets: usize,
        particles: usize,
        grid_cells_used: usize,
    ) {
        self.record_frame_with_sim(
            dt_seconds,
            0.0,
            enemies,
            bullets,
            e_bullets,
            particles,
            grid_cells_used,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_frame_with_sim(
        &mut self,
        dt_seconds: f32,
        sim_ms: f32,
        enemies: usize,
        bullets: usize,
        e_bullets: usize,
        particles: usize,
        grid_cells_used: usize,
    ) {
        let ms = if dt_seconds.is_finite() {
            (dt_seconds * 1000.0).clamp(0.0, 1000.0)
        } else {
            0.0
        };
        let sim = if sim_ms.is_finite() {
            sim_ms.clamp(0.0, 1000.0)
        } else {
            0.0
        };

        let evicted = if self.count == WINDOW_LEN {
            let old = self.samples_ms[self.cursor];
            self.sum_ms = (self.sum_ms - old).max(0.0);
            self.sum_sim_ms = (self.sum_sim_ms - self.sim_samples_ms[self.cursor]).max(0.0);
            Some(old)
        } else {
            self.count += 1;
            None
        };

        self.samples_ms[self.cursor] = ms;
        self.sim_samples_ms[self.cursor] = sim;
        self.sum_ms += ms;
        self.sum_sim_ms += sim;
        self.cursor = (self.cursor + 1) % WINDOW_LEN;

        if ms >= self.cached_max_ms {
            self.cached_max_ms = ms;
        } else if evicted.is_some_and(|old| (old - self.cached_max_ms).abs() < 1e-4) {
            let mut max_ms = 0.0_f32;
            for &s in &self.samples_ms[..self.count] {
                if s > max_ms {
                    max_ms = s;
                }
            }
            self.cached_max_ms = max_ms;
        }

        let denom = self.count.max(1) as f32;
        let avg_ms = self.sum_ms / denom;
        self.update_display_fps(dt_seconds, avg_ms, self.cached_max_ms);
        self.last_snapshot = FrameSnapshot {
            avg_ms,
            max_ms: self.cached_max_ms,
            sim_avg_ms: self.sum_sim_ms / denom,
            display_fps: self.display_fps,
            enemies,
            bullets,
            e_bullets,
            particles,
            grid_cells_used,
        };
    }

    #[allow(dead_code)]
    pub fn snapshot(&self) -> FrameSnapshot {
        self.last_snapshot
    }
}

impl Default for PerfMetrics {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rolling_metrics_tracks_average_and_peak() {
        let mut m = PerfMetrics::new();
        m.record_frame(0.016, 10, 20, 5, 30, 8);
        m.record_frame(0.032, 12, 22, 6, 35, 9);
        let snap = m.snapshot();
        assert!((snap.avg_ms - 24.0).abs() < 0.01);
        assert!((snap.max_ms - 32.0).abs() < 0.01);
        assert_eq!(snap.enemies, 12);
        assert_eq!(snap.bullets, 22);
        assert_eq!(snap.e_bullets, 6);
        assert_eq!(snap.particles, 35);
        assert_eq!(snap.grid_cells_used, 9);
    }
}
