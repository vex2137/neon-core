//! Procedural PCM WAV synthesizer for Neon Core's sound effects and 13-genre music jukebox.

/// Synthesizes a 16-bit mono 22.05 kHz WAV buffer with exponential frequency sweep.
pub fn synth_wav(
    freq_start: f32,
    freq_end: f32,
    duration: f32,
    volume: f32,
    square: bool,
) -> Vec<u8> {
    let sample_rate = 22_050_u32;
    let safe_dur = if duration.is_finite() {
        duration.clamp(0.005, 5.0)
    } else {
        0.05
    };
    let safe_start = if freq_start.is_finite() {
        freq_start.max(1.0)
    } else {
        220.0
    };
    let safe_end = if freq_end.is_finite() {
        freq_end.max(1.0)
    } else {
        110.0
    };
    let safe_vol = if volume.is_finite() {
        volume.clamp(0.0, 1.0)
    } else {
        0.25
    };

    let num_samples = (sample_rate as f32 * safe_dur) as usize;
    let data_size = (num_samples * 2) as u32;
    let mut buf = Vec::with_capacity(44 + data_size as usize);

    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_size).to_le_bytes());
    buf.extend_from_slice(b"WAVEfmt ");
    buf.extend_from_slice(&16_u32.to_le_bytes());
    buf.extend_from_slice(&1_u16.to_le_bytes());
    buf.extend_from_slice(&1_u16.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    buf.extend_from_slice(&2_u16.to_le_bytes());
    buf.extend_from_slice(&16_u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_size.to_le_bytes());

    let inv_samples = 1.0_f32 / num_samples.max(1) as f32;
    let ratio = safe_end / safe_start;
    let mut phase = 0.0_f32;
    for i in 0..num_samples {
        let t = i as f32 * inv_samples;
        let freq = safe_start * ratio.powf(t);
        phase += freq / sample_rate as f32;
        let wave = if square {
            if phase.fract() < 0.5 {
                1.0_f32
            } else {
                -1.0_f32
            }
        } else {
            (phase * std::f32::consts::TAU).sin()
        };
        let env = (1.0_f32 - t).powf(1.6_f32) * safe_vol;
        let sample = (wave * env * 32_767.0_f32).clamp(-32_767.0_f32, 32_767.0_f32) as i16;
        buf.extend_from_slice(&sample.to_le_bytes());
    }
    buf
}

// ============================================================================
// Alias-Free Analog DSP Primitives & Multi-Genre Background Music
// ============================================================================

const MUSIC_SAMPLE_RATE: u32 = 22_050;

#[inline]
fn midi_to_hz(midi: i32) -> f32 {
    440.0 * 2.0_f32.powf((midi - 69) as f32 / 12.0)
}

#[inline]
fn tri_wave(phase: f32) -> f32 {
    1.0 - 4.0 * (phase.fract() - 0.5).abs()
}

/// Alias-free warm 5-harmonic analog sawtooth using Chebyshev recurrence (zero raspy buzz).
#[inline]
fn analog_saw(phase: f32) -> f32 {
    let a = phase.fract() * std::f32::consts::TAU;
    let s1 = a.sin();
    let c1 = a.cos();
    let s2 = 2.0 * s1 * c1;
    let c2 = 2.0 * c1 * c1 - 1.0;
    let s3 = s2 * c1 + c2 * s1;
    let s4 = 2.0 * s2 * c2;
    let c4 = 2.0 * c2 * c2 - 1.0;
    let s5 = s4 * c1 + c4 * s1;
    (s1 + 0.50 * s2 + 0.33 * s3 + 0.22 * s4 + 0.14 * s5) * 0.54
}

/// Alias-free warm odd-harmonic analog square/pulse using Chebyshev recurrence.
#[inline]
fn analog_square(phase: f32) -> f32 {
    let a = phase.fract() * std::f32::consts::TAU;
    let s1 = a.sin();
    let c1 = a.cos();
    let s2 = 2.0 * s1 * c1;
    let c2 = 2.0 * c1 * c1 - 1.0;
    let s3 = s2 * c1 + c2 * s1;
    let s4 = 2.0 * s2 * c2;
    let c4 = 2.0 * c2 * c2 - 1.0;
    let s5 = s4 * c1 + c4 * s1;
    (s1 + 0.33 * s3 + 0.18 * s5) * 0.72
}

/// Smooth band-softened PWM wave for retro chiptune lead (clean upper harmonics, zero low-end buzz).
#[inline]
fn pwm_wave_soft(phase: f32, duty: f32) -> f32 {
    let p = phase.fract();
    let raw = if p < duty { 1.0 } else { -1.0 };
    raw * 0.65 + (p * std::f32::consts::TAU).sin() * 0.35
}

/// 15-bit retro arcade Galois LFSR noise generator (crisp 8-bit hi-hats & snares).
#[inline]
fn lfsr_noise(state: &mut u16) -> f32 {
    let bit = (*state ^ (*state >> 1)) & 1;
    *state = (*state >> 1) | (bit << 14);
    if (*state & 1) != 0 {
        1.0
    } else {
        -1.0
    }
}

/// Stable 2-pole resonant State-Variable Filter (low-pass output) with safe resonance headroom.
#[inline]
fn svf_lowpass(input: f32, f_coeff: f32, damp: f32, lp: &mut f32, bp: &mut f32) -> f32 {
    let f = f_coeff.clamp(0.02, 0.72);
    let q = damp.clamp(0.38, 1.8);
    let hp = input - *lp - q * *bp;
    *bp = (*bp + f * hp).clamp(-1.8, 1.8);
    *lp = (*lp + f * *bp).clamp(-1.8, 1.8);
    *lp
}

/// Clean punchy analog kick drum (pure pitch-enveloped sub sine + subtle attack click, never flubby).
#[inline]
fn clean_kick(kt: f32, base_hz: f32, drop_hz: f32, decay: f32) -> f32 {
    if kt > 0.32 {
        return 0.0;
    }
    let att = (kt * 420.0).min(1.0);
    let pitch_env = (-kt * 36.0).exp();
    let phase = base_hz * kt + (drop_hz / 36.0) * (1.0 - pitch_env);
    let body = (phase * std::f32::consts::TAU).sin() * (-kt * decay).exp();
    let click = (kt * 920.0 * std::f32::consts::TAU).sin() * (-kt * 160.0).exp() * 0.14;
    (body + click) * att
}

/// Clean crisp snare drum (tight tonal punch + high-passed filtered snap).
#[inline]
fn clean_snare(st: f32, noise_sample: f32, prev_noise: f32, decay: f32) -> f32 {
    if st > 0.28 {
        return 0.0;
    }
    let att = (st * 360.0).min(1.0);
    let body = (st * 195.0 * std::f32::consts::TAU).sin() * (-st * 26.0).exp() * 0.52;
    let hp_noise = (noise_sample - prev_noise) * 0.55;
    let snap = hp_noise * (-st * decay).exp() * 0.78;
    (body + snap) * att
}

/// Crisp high-passed hi-hat (zero muddy mid-low clutter).
#[inline]
fn clean_hat(ht: f32, noise_sample: f32, prev_noise: f32, decay: f32) -> f32 {
    if ht > 0.12 {
        return 0.0;
    }
    let hp = (noise_sample - prev_noise) * 0.5;
    hp * (-ht * decay).exp()
}

/// Deterministic fast hash noise in `-1.0..=1.0` for percussion synthesis.
#[inline]
fn perc_noise(idx: usize) -> f32 {
    let mut x = (idx as u32).wrapping_mul(0x9E37_79B9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    (x as f32 / u32::MAX as f32) * 2.0 - 1.0
}

/// Encodes mono floating-point samples into a 16-bit PCM WAV buffer with gentle mastering limiter,
/// DC offset removal, and smooth loop-boundary crossfade to prevent clicks/pops.
fn encode_pcm16_wav(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let num_samples = samples.len();
    let data_size = (num_samples * 2) as u32;
    let mut buf = Vec::with_capacity(44 + data_size as usize);

    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_size).to_le_bytes());
    buf.extend_from_slice(b"WAVEfmt ");
    buf.extend_from_slice(&16_u32.to_le_bytes());
    buf.extend_from_slice(&1_u16.to_le_bytes());
    buf.extend_from_slice(&1_u16.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    buf.extend_from_slice(&2_u16.to_le_bytes());
    buf.extend_from_slice(&16_u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_size.to_le_bytes());

    let fade_len = 160.min(num_samples / 8);
    let mut dc_x1 = 0.0_f32;
    let mut dc_y1 = 0.0_f32;

    for (i, &raw) in samples.iter().enumerate() {
        let mut s = if raw.is_finite() { raw } else { 0.0 };
        // Gentle DC blocker keeps sub-bass centered and prevents woofer flub.
        let hp = s - dc_x1 + 0.996 * dc_y1;
        dc_x1 = s;
        dc_y1 = hp;
        s = hp;

        if fade_len > 0 {
            if i < fade_len {
                s *= i as f32 / fade_len as f32;
            } else if i >= num_samples - fade_len {
                s *= (num_samples - 1 - i) as f32 / fade_len as f32;
            }
        }
        // Gentle transparent mastering curve (stays linear below 0.65, softly cushions peaks).
        let limited = (s * 0.78).tanh() * 0.90;
        let pcm = (limited * 32_767.0).clamp(-32_767.0, 32_767.0) as i16;
        buf.extend_from_slice(&pcm.to_le_bytes());
    }
    buf
}

/// Warm, muted sub-thud + gentle low-passed tactile click for rapid weapon hits (non-fatiguing).
pub fn synth_hit_soft() -> Vec<u8> {
    let sr = MUSIC_SAMPLE_RATE as f32;
    let num_samples = (sr * 0.046) as usize;
    let mut out = vec![0.0_f32; num_samples];
    let mut phase = 0.0_f32;
    let mut lp1 = 0.0_f32;
    let mut lp2 = 0.0_f32;
    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / num_samples.max(1) as f32;
        let freq = 340.0 * (125.0_f32 / 340.0).powf(t);
        phase += freq / sr;
        let raw = (phase * std::f32::consts::TAU).sin() * 0.72 + tri_wave(phase) * 0.28;
        let attack = (t * 14.0).min(1.0);
        let env = attack * (1.0 - t).powf(2.1) * 0.22;
        lp1 += 0.24 * (raw * env - lp1);
        lp2 += 0.28 * (lp1 - lp2);
        *slot = lp2;
    }
    encode_pcm16_wav(&out, MUSIC_SAMPLE_RATE)
}

/// Warm resonant harmonic double-pulse for critical hits (distinct yet soft and pleasant).
pub fn synth_crit_soft() -> Vec<u8> {
    let sr = MUSIC_SAMPLE_RATE as f32;
    let num_samples = (sr * 0.068) as usize;
    let mut out = vec![0.0_f32; num_samples];
    let mut p1 = 0.0_f32;
    let mut p2 = 0.0_f32;
    let mut lp = 0.0_f32;
    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / num_samples.max(1) as f32;
        let f1 = 460.0 * (260.0_f32 / 460.0).powf(t);
        let f2 = 690.0 * (390.0_f32 / 690.0).powf(t);
        p1 += f1 / sr;
        p2 += f2 / sr;
        let raw =
            (p1 * std::f32::consts::TAU).sin() * 0.65 + (p2 * std::f32::consts::TAU).sin() * 0.35;
        let attack = (t * 12.0).min(1.0);
        let env = attack * (1.0 - t).powf(1.9) * 0.24;
        lp += 0.28 * (raw * env - lp);
        *slot = lp;
    }
    encode_pcm16_wav(&out, MUSIC_SAMPLE_RATE)
}

/// Soft low-mid energy pulse when plasma shield absorbs incoming damage.
pub fn synth_shield_hit_soft() -> Vec<u8> {
    let sr = MUSIC_SAMPLE_RATE as f32;
    let num_samples = (sr * 0.062) as usize;
    let mut out = vec![0.0_f32; num_samples];
    let mut p = 0.0_f32;
    let mut lp = 0.0_f32;
    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / num_samples.max(1) as f32;
        let freq = 420.0 * (220.0_f32 / 420.0).powf(t);
        p += freq / sr;
        let raw = (p * std::f32::consts::TAU).sin() * 0.78
            + (p * 1.5 * std::f32::consts::TAU).sin() * 0.22;
        let attack = (t * 10.0).min(1.0);
        let env = attack * (1.0 - t).powf(1.8) * 0.26;
        lp += 0.26 * (raw * env - lp);
        *slot = lp;
    }
    encode_pcm16_wav(&out, MUSIC_SAMPLE_RATE)
}

/// Warm sub-bass pop/bloom for enemy destructions (replaces harsh square-wave buzz).
pub fn synth_kill_soft() -> Vec<u8> {
    let sr = MUSIC_SAMPLE_RATE as f32;
    let num_samples = (sr * 0.175) as usize;
    let mut out = vec![0.0_f32; num_samples];
    let mut p = 0.0_f32;
    let mut noise_lp = 0.0_f32;
    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / num_samples.max(1) as f32;
        let freq = 155.0 * (42.0_f32 / 155.0).powf(t);
        p += freq / sr;
        let body = (p * std::f32::consts::TAU).sin() * (1.0 - t).powf(1.7) * 0.34;
        let raw_n = perc_noise(i.wrapping_mul(7) + 13) * (1.0 - t).powf(2.6) * 0.14;
        noise_lp += 0.10 * (raw_n - noise_lp);
        *slot = body + noise_lp;
    }
    encode_pcm16_wav(&out, MUSIC_SAMPLE_RATE)
}

// ============================================================================
// Multi-Genre 13-Track Procedural Music Jukebox (10 Common + 3 Rare)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackCategory {
    Menu,
    Combat,
    Boss,
    Rare,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MusicStyle {
    CosmicAmbient,
    SpaceRhodes,
    DubElectro,
    OutrunLead,
    BreakbeatDnB,
    AcidTechno,
    ChiptuneArcade,
    DarksynthIndustrial,
    HalfTimeBoss,
    CyberMetalBoss,
    PsychoTripHop,
    SolarTrance,
    VoidGlitch,
}

#[derive(Clone, Copy, Debug)]
pub struct TrackRecipe {
    pub id: u8,
    pub name: &'static str,
    pub category: TrackCategory,
    pub rare: bool,
    pub bpm: f32,
    pub style: MusicStyle,
    pub roots: [i32; 4],
    pub chords: [[i32; 4]; 4],
    pub motif: [i32; 8],
    pub cutoff_base: f32,
    pub drive: f32,
}

pub const ALL_TRACKS: [TrackRecipe; 13] = [
    // --- 3 Common Menu / Hangar Tracks (0..3) ---
    TrackRecipe {
        id: 0,
        name: "NEON HORIZON",
        category: TrackCategory::Menu,
        rare: false,
        bpm: 84.0,
        style: MusicStyle::CosmicAmbient,
        roots: [38, 34, 41, 36], // Dm9 -> Bbmaj7 -> Fmaj7 -> Cadd9
        chords: [
            [50, 53, 57, 64],
            [46, 50, 53, 57],
            [48, 53, 57, 64],
            [48, 52, 55, 62],
        ],
        motif: [69, 74, 72, 69, 65, 69, 72, 64],
        cutoff_base: 0.035,
        drive: 0.88,
    },
    TrackRecipe {
        id: 1,
        name: "ORBITAL DRIFT",
        category: TrackCategory::Menu,
        rare: false,
        bpm: 96.0,
        style: MusicStyle::SpaceRhodes,
        roots: [33, 38, 41, 40], // A Dorian: Am9 -> D9 -> Fmaj7 -> Em7
        chords: [
            [45, 48, 52, 59],
            [50, 54, 57, 60],
            [48, 53, 57, 60],
            [47, 52, 55, 62],
        ],
        motif: [64, 67, 69, 71, 69, 67, 64, 62],
        cutoff_base: 0.060,
        drive: 0.88,
    },
    TrackRecipe {
        id: 2,
        name: "HANGAR PROTOCOL",
        category: TrackCategory::Menu,
        rare: false,
        bpm: 108.0,
        style: MusicStyle::DubElectro,
        roots: [40, 36, 33, 35], // E minor dark dub
        chords: [
            [52, 55, 59, 64],
            [48, 52, 55, 59],
            [45, 48, 52, 57],
            [47, 51, 54, 59],
        ],
        motif: [64, 67, 66, 64, 62, 59, 64, 67],
        cutoff_base: 0.085,
        drive: 0.90,
    },
    // --- 5 Common Combat Tracks (3..8) ---
    TrackRecipe {
        id: 3,
        name: "CYBER PULSE",
        category: TrackCategory::Combat,
        rare: false,
        bpm: 126.0,
        style: MusicStyle::OutrunLead,
        roots: [38, 34, 36, 33], // Dm -> Bb -> C -> Am
        chords: [
            [62, 65, 69, 74],
            [58, 62, 65, 70],
            [60, 64, 67, 72],
            [57, 60, 64, 69],
        ],
        motif: [69, 72, 74, 72, 69, 67, 65, 69],
        cutoff_base: 0.22,
        drive: 0.92,
    },
    TrackRecipe {
        id: 4,
        name: "CHROME RUNNER",
        category: TrackCategory::Combat,
        rare: false,
        bpm: 170.0,
        style: MusicStyle::BreakbeatDnB,
        roots: [33, 31, 29, 36], // Am -> G -> F -> C liquid DnB
        chords: [
            [57, 60, 64, 69],
            [55, 59, 62, 67],
            [53, 57, 60, 65],
            [60, 64, 67, 72],
        ],
        motif: [69, 72, 76, 74, 72, 71, 69, 64],
        cutoff_base: 0.20,
        drive: 0.92,
    },
    TrackRecipe {
        id: 5,
        name: "VOLTAGE SURGE",
        category: TrackCategory::Combat,
        rare: false,
        bpm: 132.0,
        style: MusicStyle::AcidTechno,
        roots: [40, 40, 43, 38], // E minor electro-acid
        chords: [
            [52, 55, 59, 64],
            [52, 57, 60, 64],
            [55, 59, 62, 67],
            [50, 54, 57, 62],
        ],
        motif: [0, 12, 3, 7, 12, 0, 10, 7],
        cutoff_base: 0.24,
        drive: 0.92,
    },
    TrackRecipe {
        id: 6,
        name: "MIDNIGHT VECTOR",
        category: TrackCategory::Combat,
        rare: false,
        bpm: 150.0,
        style: MusicStyle::ChiptuneArcade,
        roots: [36, 32, 34, 31], // Cm -> Ab -> Bb -> Gm retro arcade
        chords: [
            [60, 63, 67, 72],
            [56, 60, 63, 68],
            [58, 62, 65, 70],
            [55, 58, 62, 67],
        ],
        motif: [72, 75, 79, 77, 75, 74, 72, 70],
        cutoff_base: 0.30,
        drive: 0.90,
    },
    TrackRecipe {
        id: 7,
        name: "PLASMA STORM",
        category: TrackCategory::Combat,
        rare: false,
        bpm: 136.0,
        style: MusicStyle::DarksynthIndustrial,
        roots: [42, 38, 40, 37], // F#m -> D -> E -> C#m darksynth
        chords: [
            [54, 57, 61, 66],
            [50, 54, 57, 62],
            [52, 56, 59, 64],
            [49, 52, 56, 61],
        ],
        motif: [66, 69, 68, 66, 64, 66, 73, 71],
        cutoff_base: 0.25,
        drive: 0.92,
    },
    // --- 2 Common Boss / Endgame Tracks (8..10) ---
    TrackRecipe {
        id: 8,
        name: "TITAN APPROACH",
        category: TrackCategory::Boss,
        rare: false,
        bpm: 140.0,
        style: MusicStyle::HalfTimeBoss,
        roots: [38, 39, 36, 38], // D Phrygian heavy half-time boss
        chords: [
            [50, 51, 53, 57],
            [51, 53, 55, 58],
            [48, 50, 53, 55],
            [50, 53, 57, 58],
        ],
        motif: [62, 63, 65, 62, 69, 67, 65, 63],
        cutoff_base: 0.24,
        drive: 0.92,
    },
    TrackRecipe {
        id: 9,
        name: "OVERLORD PROTOCOL",
        category: TrackCategory::Boss,
        rare: false,
        bpm: 164.0,
        style: MusicStyle::CyberMetalBoss,
        roots: [40, 41, 36, 39], // E Harmonic Minor / Phrygian climax
        chords: [
            [52, 55, 59, 64],
            [53, 57, 60, 65],
            [48, 52, 55, 60],
            [51, 54, 59, 63],
        ],
        motif: [76, 75, 76, 79, 77, 76, 71, 75],
        cutoff_base: 0.28,
        drive: 0.93,
    },
    // --- 3 Rare Secret / Anomaly Tracks (10..13, ~5% trigger chance) ---
    TrackRecipe {
        id: 10,
        name: "EKSPERYMENT: PSYCHO",
        category: TrackCategory::Rare,
        rare: true,
        bpm: 94.0,
        style: MusicStyle::PsychoTripHop,
        roots: [36, 37, 34, 36], // Dark C Phrygian swung trip-hop
        chords: [
            [48, 49, 55, 61],
            [49, 52, 55, 60],
            [46, 49, 53, 58],
            [48, 51, 54, 60],
        ],
        motif: [60, 61, 67, 66, 61, 60, 58, 61],
        cutoff_base: 0.16,
        drive: 0.91,
    },
    TrackRecipe {
        id: 11,
        name: "SOLAR ANOMALY",
        category: TrackCategory::Rare,
        rare: true,
        bpm: 134.0,
        style: MusicStyle::SolarTrance,
        roots: [38, 42, 45, 43], // Ethereal D Lydian uplifting trance
        chords: [
            [62, 66, 69, 74],
            [66, 69, 73, 78],
            [69, 73, 76, 81],
            [67, 71, 74, 79],
        ],
        motif: [74, 78, 81, 80, 78, 76, 74, 73],
        cutoff_base: 0.24,
        drive: 0.90,
    },
    TrackRecipe {
        id: 12,
        name: "VOID SIGNAL 2137",
        category: TrackCategory::Rare,
        rare: true,
        bpm: 148.0,
        style: MusicStyle::VoidGlitch,
        roots: [37, 38, 35, 37], // C# Phrygian crisp dark electro-glitch
        chords: [
            [61, 62, 68, 73],
            [62, 64, 68, 74],
            [59, 61, 66, 71],
            [61, 64, 68, 73],
        ],
        motif: [73, 74, 68, 73, 76, 74, 71, 73],
        cutoff_base: 0.28,
        drive: 0.92,
    },
];

#[inline]
pub fn track_recipe(id: u8) -> &'static TrackRecipe {
    &ALL_TRACKS[(id as usize).min(ALL_TRACKS.len() - 1)]
}

/// Synthesizes any of the 13 distinct multi-genre jukebox tracks into a seamless 16-bit PCM WAV.
pub fn synth_track(id: u8) -> Vec<u8> {
    let rec = track_recipe(id);
    match rec.style {
        MusicStyle::CosmicAmbient => synth_cosmic_ambient(rec),
        MusicStyle::SpaceRhodes => synth_space_rhodes(rec),
        MusicStyle::DubElectro => synth_dub_electro(rec),
        MusicStyle::OutrunLead => synth_outrun_lead(rec),
        MusicStyle::BreakbeatDnB => synth_breakbeat_dnb(rec),
        MusicStyle::AcidTechno => synth_acid_techno(rec),
        MusicStyle::ChiptuneArcade => synth_chiptune_arcade(rec),
        MusicStyle::DarksynthIndustrial => synth_darksynth_industrial(rec),
        MusicStyle::HalfTimeBoss => synth_halftime_boss(rec),
        MusicStyle::CyberMetalBoss => synth_cybermetal_boss(rec),
        MusicStyle::PsychoTripHop => synth_psycho_triphop(rec),
        MusicStyle::SolarTrance => synth_solar_trance(rec),
        MusicStyle::VoidGlitch => synth_void_glitch(rec),
    }
}

/// Track 0: `NEON HORIZON` (84 BPM) — Beatless Cosmic Ambient / Drone with lush chorus pads & FM bells.
fn synth_cosmic_ambient(rec: &TrackRecipe) -> Vec<u8> {
    let sr = MUSIC_SAMPLE_RATE as f32;
    let beat_sec = 60.0 / rec.bpm;
    let num_samples = (16.0 * beat_sec * sr).round() as usize;
    let mut out = vec![0.0_f32; num_samples];

    let mut pad_lp1 = 0.0_f32;
    let mut pad_lp2 = 0.0_f32;
    let mut sub_lp = 0.0_f32;
    let mut sub_phase = 0.0_f32;
    let mut sub_hz = midi_to_hz(rec.roots[0]);

    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let beat = t / beat_sec;
        let bar = ((beat / 4.0) as usize).min(3);
        let bar_frac = (beat % 4.0) / 4.0;
        let voicing = rec.chords[bar];

        let swell = (bar_frac * 5.0).min(1.0) * ((1.0 - bar_frac) * 6.0).min(1.0);
        let chorus = (t * std::f32::consts::TAU / (beat_sec * 8.0)).sin() * 0.0028;

        let mut pad = 0.0_f32;
        for (vi, &note) in voicing.iter().enumerate() {
            let hz = midi_to_hz(note);
            let det = if (vi & 1) == 0 {
                1.0 + chorus
            } else {
                1.0 - chorus
            };
            pad += (t * hz * std::f32::consts::TAU).sin() * 0.50
                + tri_wave(t * hz * det) * 0.28
                + (t * hz * (det * 1.0025) * std::f32::consts::TAU).sin() * 0.22;
        }
        pad = (pad / 4.0) * (0.74 + 0.26 * swell);
        let sweep = 0.5 + 0.5 * (t * std::f32::consts::TAU / (beat_sec * 16.0)).sin();
        let cut = rec.cutoff_base + sweep * 0.036;
        pad_lp1 += cut * (pad - pad_lp1);
        pad_lp2 += (cut * 1.3) * (pad_lp1 - pad_lp2);

        // Smooth gliding velvety sub-drone
        sub_hz += (midi_to_hz(rec.roots[bar]) - sub_hz) * 0.003;
        sub_phase += sub_hz / sr;
        let sub_raw = (sub_phase * std::f32::consts::TAU).sin() * 0.88
            + (sub_phase * 2.0 * std::f32::consts::TAU).sin() * 0.12;
        sub_lp += 0.05 * (sub_raw * (0.82 + 0.18 * sweep) - sub_lp);

        // Shimmering 2-op FM glass bell harmonics
        let bell_idx = (beat * 0.5) as usize % 8;
        let bell_t = (beat * 0.5).fract() * (beat_sec * 2.0);
        let bell_hz = midi_to_hz(rec.motif[bell_idx]);
        let bell_env = (bell_t * 28.0).min(1.0) * (-bell_t * 2.2).exp();
        let fm_mod =
            (t * bell_hz * 2.0 * std::f32::consts::TAU).sin() * (1.2 * (-bell_t * 4.0).exp());
        let bell = (t * bell_hz * std::f32::consts::TAU + fm_mod).sin() * bell_env * 0.22;

        *slot = (pad_lp2 * 0.50 + sub_lp * 0.30 + bell) * rec.drive;
    }

    encode_pcm16_wav(&out, MUSIC_SAMPLE_RATE)
}

/// Track 1: `ORBITAL DRIFT` (96 BPM) — Downtempo Space Chill with warm Rhodes piano & soft brushed rim.
fn synth_space_rhodes(rec: &TrackRecipe) -> Vec<u8> {
    let sr = MUSIC_SAMPLE_RATE as f32;
    let beat_sec = 60.0 / rec.bpm;
    let num_samples = (16.0 * beat_sec * sr).round() as usize;
    let mut out = vec![0.0_f32; num_samples];

    let mut rhodes_lp = 0.0_f32;
    let mut lead_lp = 0.0_f32;
    let mut bass_phase = 0.0_f32;
    let mut bass_hz = midi_to_hz(rec.roots[0]);
    let mut prev_n = 0.0_f32;

    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let beat = t / beat_sec;
        let bar = ((beat / 4.0) as usize).min(3);
        let beat_in_bar = beat % 4.0;
        let s_in_bar = (beat * 4.0) as usize % 16;
        let s16_frac = (beat * 4.0).fract();

        let n_now = perc_noise(i.wrapping_mul(5) + 3);
        let kick = if s_in_bar == 0 || s_in_bar == 10 {
            clean_kick(s16_frac * (beat_sec * 0.25), 46.0, 58.0, 12.0) * 0.36
        } else {
            0.0
        };
        let rim = if (2.0..2.18).contains(&beat_in_bar) {
            let rt = (beat_in_bar - 2.0) * beat_sec;
            let click = (rt * 620.0 * std::f32::consts::TAU).sin() * (-rt * 48.0).exp();
            let brush = (n_now - prev_n) * 0.5 * (-rt * 28.0).exp() * 0.35;
            (click * 0.42 + brush) * 0.22
        } else {
            0.0
        };
        prev_n = n_now;

        let chord_t = if beat_in_bar < 2.5 {
            beat_in_bar * beat_sec
        } else {
            (beat_in_bar - 2.5) * beat_sec
        };
        let trem = 0.88 + 0.12 * (t * 4.2 * std::f32::consts::TAU).sin();
        let tine_env = (-chord_t * 11.0).exp();
        let body_env = (chord_t * 50.0).min(1.0) * (-chord_t * 1.3).exp();
        let mut rhodes = 0.0_f32;
        for &n in &rec.chords[bar] {
            let hz = midi_to_hz(n);
            rhodes += (t * hz * std::f32::consts::TAU).sin() * body_env * 0.72
                + (t * hz * 2.0 * std::f32::consts::TAU).sin() * body_env * 0.20
                + (t * hz * 4.0 * std::f32::consts::TAU).sin() * tine_env * 0.12;
        }
        rhodes = (rhodes / 4.0) * trem;
        rhodes_lp += (rec.cutoff_base + 0.11) * (rhodes - rhodes_lp);

        bass_hz += (midi_to_hz(rec.roots[bar]) - bass_hz) * 0.005;
        bass_phase += bass_hz / sr;
        let bass = (bass_phase * std::f32::consts::TAU).sin() * 0.28;

        let m_step = (beat * 2.0) as usize;
        let m_t = (beat * 2.0).fract() * (beat_sec * 0.5);
        let m_hz = midi_to_hz(rec.motif[m_step % 8]);
        let m_env = if m_step.is_multiple_of(3) {
            (m_t * 36.0).min(1.0) * (-m_t * 3.4).exp()
        } else {
            0.0
        };
        let m_raw =
            ((t * m_hz * std::f32::consts::TAU).sin() * 0.62 + tri_wave(t * m_hz) * 0.38) * m_env;
        lead_lp += 0.18 * (m_raw - lead_lp);

        *slot = (kick + rim + bass + rhodes_lp * 0.48 + lead_lp * 0.25) * rec.drive;
    }

    encode_pcm16_wav(&out, MUSIC_SAMPLE_RATE)
}

/// Track 2: `HANGAR PROTOCOL` (108 BPM) — Dark Dub-Electro with 3+3+2 warm bass & tape-delay chord stabs.
fn synth_dub_electro(rec: &TrackRecipe) -> Vec<u8> {
    let sr = MUSIC_SAMPLE_RATE as f32;
    let beat_sec = 60.0 / rec.bpm;
    let num_samples = (16.0 * beat_sec * sr).round() as usize;
    let mut out = vec![0.0_f32; num_samples];

    let delay_len = (beat_sec * 0.75 * sr).round() as usize;
    let mut delay_buf = vec![0.0_f32; delay_len.max(64)];
    let mut d_pos = 0_usize;
    let mut bass_lp = 0.0_f32;
    let mut bass_phase = 0.0_f32;
    let mut bass_hz = midi_to_hz(rec.roots[0]);
    let mut stab_lp = 0.0_f32;
    let mut prev_n = 0.0_f32;

    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let beat = t / beat_sec;
        let bar = ((beat / 4.0) as usize).min(3);
        let s16 = (beat * 4.0) as usize;
        let s16_frac = (beat * 4.0).fract();
        let sb = s16 % 16;

        let n_now = perc_noise(i.wrapping_mul(13) + 5);
        let kick = if matches!(sb, 0 | 6 | 10) {
            clean_kick(s16_frac * (beat_sec * 0.25), 45.0, 82.0, 14.0) * 0.46
        } else {
            0.0
        };
        let rim = if matches!(sb, 4 | 12) {
            clean_snare(s16_frac * (beat_sec * 0.25), n_now, prev_n, 24.0) * 0.25
        } else {
            0.0
        };
        let shaker = if !sb.is_multiple_of(2) {
            clean_hat(s16_frac * (beat_sec * 0.25), n_now, prev_n, 52.0) * 0.14
        } else {
            0.0
        };
        prev_n = n_now;

        let b_trig = matches!(sb, 0 | 3 | 6 | 8 | 11 | 14);
        let target_hz = midi_to_hz(rec.roots[bar] + if sb == 14 { 12 } else { 0 });
        bass_hz += (target_hz - bass_hz) * 0.04;
        bass_phase += bass_hz / sr;
        let att = (s16_frac * 14.0).min(1.0);
        let b_env = if b_trig {
            att * (1.0 - s16_frac * 0.65)
        } else {
            0.25
        };
        let b_raw =
            (bass_phase * std::f32::consts::TAU).sin() * 0.65 + analog_saw(bass_phase) * 0.40;
        bass_lp += 0.12 * (b_raw * b_env - bass_lp);

        let stab_dry = if sb == 2 || (sb == 10 && bar % 2 == 1) {
            let st = s16_frac * (beat_sec * 0.25);
            let env = (st * 180.0).min(1.0) * (-st * 10.0).exp();
            let mut ch = 0.0_f32;
            for &n in &rec.chords[bar] {
                let hz = midi_to_hz(n);
                ch += analog_saw(t * hz) * 0.55 + tri_wave(t * hz * 1.003) * 0.45;
            }
            (ch / 4.0) * env
        } else {
            0.0
        };
        let delayed = delay_buf[d_pos];
        let stab_sum = stab_dry + delayed * 0.52;
        stab_lp += (rec.cutoff_base + 0.09) * (stab_sum - stab_lp);
        delay_buf[d_pos] = stab_lp;
        d_pos = (d_pos + 1) % delay_buf.len();

        *slot = (kick + rim + shaker + bass_lp * 0.40 + stab_lp * 0.38) * rec.drive;
    }

    encode_pcm16_wav(&out, MUSIC_SAMPLE_RATE)
}

/// Track 3: `CYBER PULSE` (126 BPM) — Classic Driving Outrun with creamy octave bass & soaring vibrato lead.
fn synth_outrun_lead(rec: &TrackRecipe) -> Vec<u8> {
    let sr = MUSIC_SAMPLE_RATE as f32;
    let beat_sec = 60.0 / rec.bpm;
    let num_samples = (16.0 * beat_sec * sr).round() as usize;
    let mut out = vec![0.0_f32; num_samples];

    let mut bass_lp1 = 0.0_f32;
    let mut bass_lp2 = 0.0_f32;
    let mut bass_phase = 0.0_f32;
    let mut bass_hz = midi_to_hz(rec.roots[0]);
    let mut lead_lp = 0.0_f32;
    let mut lead_phase = 0.0_f32;
    let mut lead_phase2 = 0.0_f32;
    let mut lead_hz = midi_to_hz(rec.motif[0]);
    let mut pad_lp = 0.0_f32;
    let mut prev_n = 0.0_f32;

    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let beat = t / beat_sec;
        let bar = ((beat / 4.0) as usize).min(3);
        let beat_in_bar = beat % 4.0;
        let beat_frac = beat.fract();
        let step8 = (beat * 2.0) as usize;
        let step8_frac = (beat * 2.0).fract();

        let n_now = perc_noise(i.wrapping_mul(7) + 11);
        let kick = clean_kick(beat_frac * beat_sec, 46.0, 96.0, 15.0) * 0.50;
        let snare_t = if (1.0..2.0).contains(&beat_in_bar) {
            (beat_in_bar - 1.0) * beat_sec
        } else if beat_in_bar >= 3.0 {
            (beat_in_bar - 3.0) * beat_sec
        } else {
            1.0
        };
        let snare = clean_snare(snare_t, n_now, prev_n, 14.0) * 0.34;
        let hat = clean_hat(step8_frac * (beat_sec * 0.5), n_now, prev_n, 55.0) * 0.14;
        prev_n = n_now;

        // Warm Juno-style 8th-note octave bass (continuous phase + 2-pole filter, zero buzz)
        let b_oct = if step8 % 2 == 1 { 12 } else { 0 };
        bass_hz += (midi_to_hz(rec.roots[bar] + b_oct) - bass_hz) * 0.08;
        bass_phase += bass_hz / sr;
        let sidechain = (beat_frac * 3.8).min(1.0);
        let b_env = (step8_frac * 18.0).min(1.0) * (1.0 - step8_frac * 0.55) * sidechain;
        let b_raw =
            (bass_phase * std::f32::consts::TAU).sin() * 0.58 + analog_saw(bass_phase) * 0.52;
        bass_lp1 += 0.18 * (b_raw * b_env - bass_lp1);
        bass_lp2 += 0.24 * (bass_lp1 - bass_lp2);

        // Lush poly-synth chord pad
        let mut pad = 0.0_f32;
        for &n in &rec.chords[bar] {
            let hz = midi_to_hz(n - 12);
            pad += analog_saw(t * hz) * 0.55 + tri_wave(t * hz * 1.004) * 0.45;
        }
        pad_lp += 0.09 * ((pad / 4.0) * sidechain - pad_lp);

        // Soaring heroic Outrun lead melody with portamento + 5.5Hz vibrato
        let m_idx = (bar * 2 + (beat_in_bar * 0.5) as usize) % 8;
        let phrase_t = (beat_in_bar % 2.0) * beat_sec;
        let vibrato =
            1.0 + 0.007 * (t * 5.5 * std::f32::consts::TAU).sin() * (phrase_t * 2.5).min(1.0);
        lead_hz += (midi_to_hz(rec.motif[m_idx]) - lead_hz) * 0.03;
        lead_phase += (lead_hz * vibrato) / sr;
        lead_phase2 += (lead_hz * vibrato * 1.005) / sr;
        let l_env = (phrase_t * 36.0).min(1.0) * (0.62 + 0.38 * (-phrase_t * 1.6).exp());
        let l_raw = (analog_saw(lead_phase) * 0.52
            + analog_saw(lead_phase2) * 0.34
            + tri_wave(lead_phase * 0.5) * 0.28)
            * l_env;
        lead_lp += rec.cutoff_base * (l_raw - lead_lp);

        *slot = (kick + snare + hat + bass_lp2 * 0.36 + pad_lp * 0.18 + lead_lp * 0.32) * rec.drive;
    }

    encode_pcm16_wav(&out, MUSIC_SAMPLE_RATE)
}

/// Track 4: `CHROME RUNNER` (170 BPM) — Liquid/Neuro Breakbeat DnB (clean Amen groove + smooth Reese sub).
fn synth_breakbeat_dnb(rec: &TrackRecipe) -> Vec<u8> {
    let sr = MUSIC_SAMPLE_RATE as f32;
    let beat_sec = 60.0 / rec.bpm;
    let num_samples = (32.0 * beat_sec * sr).round() as usize;
    let mut out = vec![0.0_f32; num_samples];

    let mut reese_lp1 = 0.0_f32;
    let mut reese_lp2 = 0.0_f32;
    let mut r_p1 = 0.0_f32;
    let mut r_p2 = 0.0_f32;
    let mut r_hz = midi_to_hz(rec.roots[0]);
    let mut stab_lp = 0.0_f32;
    let mut prev_n = 0.0_f32;

    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let beat = t / beat_sec;
        let bar_total = (beat / 4.0) as usize;
        let bar = bar_total % 4;
        let s16 = (beat * 4.0) as usize;
        let s16_frac = (beat * 4.0).fract();
        let sb = s16 % 16;

        let n_now = perc_noise(i.wrapping_mul(11) + 23);
        let kick_hit = sb == 0 || sb == 10 || (bar_total % 2 == 1 && sb == 2);
        let kick = if kick_hit {
            clean_kick(s16_frac * (beat_sec * 0.25), 54.0, 102.0, 21.0) * 0.54
        } else {
            0.0
        };

        let main_snare = sb == 4 || sb == 12;
        let ghost_snare = matches!(sb, 7 | 9 | 15);
        let snare = if main_snare || ghost_snare {
            let amp = if main_snare { 0.42 } else { 0.14 };
            clean_snare(s16_frac * (beat_sec * 0.25), n_now, prev_n, 26.0) * amp
        } else {
            0.0
        };

        let s32_frac = (beat * 8.0).fract();
        let hat_acc = if sb.is_multiple_of(2) { 0.18 } else { 0.11 };
        let hat = clean_hat(s32_frac * (beat_sec * 0.125), n_now, prev_n, 75.0) * hat_acc;
        prev_n = n_now;

        // Smooth liquid Reese sub-bass (clean sine sub + gently detuned 2-pole filtered analog saws)
        r_hz += (midi_to_hz(rec.roots[bar]) - r_hz) * 0.008;
        let det = 0.0045 + 0.002 * (t * 1.2 * std::f32::consts::TAU).sin();
        r_p1 += (r_hz * (1.0 - det)) / sr;
        r_p2 += (r_hz * (1.0 + det)) / sr;
        let r_raw = (r_p1 * std::f32::consts::TAU).sin() * 0.58
            + analog_saw(r_p1) * 0.24
            + analog_saw(r_p2) * 0.24;
        let r_cut =
            0.09 + 0.07 * (0.5 + 0.5 * (t * std::f32::consts::TAU / (beat_sec * 4.0)).sin());
        reese_lp1 += r_cut * (r_raw - reese_lp1);
        reese_lp2 += (r_cut * 1.4) * (reese_lp1 - reese_lp2);

        // Warm liquid synth chords + melodic B-section hook
        let stab_raw = if sb == 0 || (sb == 6 && bar_total >= 4) {
            let st = s16_frac * (beat_sec * 0.25);
            let mut ch = 0.0_f32;
            for &n in &rec.chords[bar] {
                let hz = midi_to_hz(n);
                ch += (t * hz * std::f32::consts::TAU).sin() * 0.65 + tri_wave(t * hz) * 0.35;
            }
            (ch / 4.0) * (st * 140.0).min(1.0) * (-st * 7.0).exp()
        } else if bar_total >= 4 && sb.is_multiple_of(4) {
            let mt = s16_frac * (beat_sec * 0.25);
            let m_hz = midi_to_hz(rec.motif[(bar * 2 + sb / 8) % 8]);
            (tri_wave(t * m_hz) * 0.55 + analog_saw(t * m_hz) * 0.45) * (-mt * 8.0).exp() * 0.52
        } else {
            0.0
        };
        stab_lp += rec.cutoff_base * (stab_raw - stab_lp);

        *slot = (kick + snare + hat + reese_lp2 * 0.42 + stab_lp * 0.34) * rec.drive;
    }

    encode_pcm16_wav(&out, MUSIC_SAMPLE_RATE)
}

/// Track 5: `VOLTAGE SURGE` (132 BPM) — Clean Acid Electro with smooth resonant 303 line & crisp drums.
fn synth_acid_techno(rec: &TrackRecipe) -> Vec<u8> {
    let sr = MUSIC_SAMPLE_RATE as f32;
    let beat_sec = 60.0 / rec.bpm;
    let num_samples = (16.0 * beat_sec * sr).round() as usize;
    let mut out = vec![0.0_f32; num_samples];

    let mut svf_lp = 0.0_f32;
    let mut svf_bp = 0.0_f32;
    let mut cur_hz = midi_to_hz(rec.roots[0]);
    let mut acid_phase = 0.0_f32;
    let mut sub_phase = 0.0_f32;
    let mut prev_n = 0.0_f32;

    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let beat = t / beat_sec;
        let bar = ((beat / 4.0) as usize).min(3);
        let s16 = (beat * 4.0) as usize;
        let s16_frac = (beat * 4.0).fract();
        let sb = s16 % 16;

        let n_now = perc_noise(i.wrapping_mul(17) + 19);
        let kick = if matches!(sb, 0 | 6 | 10 | 14) {
            clean_kick(s16_frac * (beat_sec * 0.25), 48.0, 105.0, 16.0) * 0.52
        } else {
            0.0
        };
        let snare = if matches!(sb, 4 | 12) {
            clean_snare(s16_frac * (beat_sec * 0.25), n_now, prev_n, 20.0) * 0.36
        } else {
            0.0
        };
        let cowbell = if sb == 2 || sb == 11 {
            let ct = s16_frac * (beat_sec * 0.25);
            let c1 = (t * 545.0 * std::f32::consts::TAU).sin();
            let c2 = (t * 815.0 * std::f32::consts::TAU).sin();
            (c1 + c2) * 0.5 * (-ct * 30.0).exp() * 0.14
        } else {
            0.0
        };
        let hat = clean_hat(
            s16_frac * (beat_sec * 0.25),
            n_now,
            prev_n,
            if sb % 4 == 2 { 26.0 } else { 68.0 },
        ) * if sb % 4 == 2 { 0.18 } else { 0.10 };
        prev_n = n_now;

        // Clean resonant TB-303 melody with continuous phase + warm sub foundation (zero buzzing)
        let target_hz = midi_to_hz(rec.roots[bar] + 12 + rec.motif[sb % 8]);
        let glide = if sb == 5 || sb == 13 { 0.005 } else { 0.08 };
        cur_hz += (target_hz - cur_hz) * glide;
        acid_phase += cur_hz / sr;
        sub_phase += midi_to_hz(rec.roots[bar]) / sr;

        let accent = if matches!(sb, 0 | 3 | 7 | 11 | 14) {
            1.0
        } else {
            0.50
        };
        let att = (s16_frac * 18.0).min(1.0);
        let acid_osc = (analog_saw(acid_phase) * 0.65 + analog_square(acid_phase) * 0.35) * att;
        let sweep_lfo = 0.5 + 0.5 * (t * std::f32::consts::TAU / (beat_sec * 8.0)).sin();
        let env_decay = (-s16_frac * (2.8 - accent * 0.8)).exp();
        let f_cut =
            0.08 + (rec.cutoff_base + sweep_lfo * 0.22) * env_decay * (0.65 + 0.45 * accent);
        let acid_filt = svf_lowpass(acid_osc, f_cut, 0.42, &mut svf_lp, &mut svf_bp);
        let clean_sub = (sub_phase * std::f32::consts::TAU).sin() * (1.0 - s16_frac * 0.45) * 0.26;

        *slot = (kick + snare + cowbell + hat + clean_sub + acid_filt * 0.34) * rec.drive;
    }

    encode_pcm16_wav(&out, MUSIC_SAMPLE_RATE)
}

/// Track 6: `MIDNIGHT VECTOR` (150 BPM) — Retro Chiptune Arcade (clean PWM melody, triangle bass, LFSR hats).
fn synth_chiptune_arcade(rec: &TrackRecipe) -> Vec<u8> {
    let sr = MUSIC_SAMPLE_RATE as f32;
    let beat_sec = 60.0 / rec.bpm;
    let num_samples = (32.0 * beat_sec * sr).round() as usize;
    let mut out = vec![0.0_f32; num_samples];

    let mut lfsr: u16 = 0x5A3D;
    let mut prev_lfsr = 0.0_f32;
    let mut bass_phase = 0.0_f32;
    let mut lead_phase = 0.0_f32;

    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let beat = t / beat_sec;
        let bar_total = (beat / 4.0) as usize;
        let bar = bar_total % 4;
        let s16 = (beat * 4.0) as usize;
        let s16_frac = (beat * 4.0).fract();
        let sb = s16 % 16;

        let kick = if matches!(sb, 0 | 4 | 8 | 12 | 14) {
            clean_kick(s16_frac * (beat_sec * 0.25), 52.0, 95.0, 20.0) * 0.44
        } else {
            0.0
        };

        let n_val = lfsr_noise(&mut lfsr);
        let hp_n = (n_val - prev_lfsr) * 0.5;
        prev_lfsr = n_val;
        let lfsr_drums = if sb == 4 || sb == 12 {
            let st = s16_frac * (beat_sec * 0.25);
            hp_n * (-st * 24.0).exp() * 0.28
        } else if !sb.is_multiple_of(2) {
            let ht = s16_frac * (beat_sec * 0.25);
            hp_n * (-ht * 70.0).exp() * 0.14
        } else {
            0.0
        };

        // Pure bouncy NES triangle bass (continuous phase, zero aliasing)
        let b_shift = match sb % 4 {
            1 => 12,
            3 => 7,
            _ => 0,
        };
        bass_phase += midi_to_hz(rec.roots[bar] + b_shift) / sr;
        let tri_bass = tri_wave(bass_phase) * (1.0 - s16_frac * 0.22) * 0.34;

        // Clean PWM Square Lead melody with sweeping duty cycle
        let m_idx = (bar * 2 + (sb / 8)) % 8;
        let lead_note = rec.motif[(m_idx + if sb % 4 == 3 { 1 } else { 0 }) % 8]
            + if bar_total >= 4 && sb % 8 >= 6 { 12 } else { 0 };
        lead_phase += midi_to_hz(lead_note) / sr;
        let duty = 0.28 + 0.14 * (t * 2.2 * std::f32::consts::TAU).sin();
        let att = (s16_frac * 18.0).min(1.0);
        let l_env =
            att * if matches!(sb, 1 | 5 | 9 | 13) {
                0.55
            } else {
                1.0
            } * (1.0 - s16_frac * 0.45);
        let pwm_lead = pwm_wave_soft(lead_phase, duty) * l_env * 0.24;

        // Classic 24Hz rapid chiptune chord arpeggio channel
        let arp_tick = (t * 24.0) as usize % 3;
        let arp_hz = midi_to_hz(rec.chords[bar][arp_tick]);
        let arp_ch = analog_square(t * arp_hz) * 0.12;

        *slot = (kick + lfsr_drums + tri_bass + pwm_lead + arp_ch) * rec.drive;
    }

    encode_pcm16_wav(&out, MUSIC_SAMPLE_RATE)
}

/// Track 7: `PLASMA STORM` (136 BPM) — Tight Melodic Darksynth (clean punchy chugs + dark brassy lead).
fn synth_darksynth_industrial(rec: &TrackRecipe) -> Vec<u8> {
    let sr = MUSIC_SAMPLE_RATE as f32;
    let beat_sec = 60.0 / rec.bpm;
    let num_samples = (16.0 * beat_sec * sr).round() as usize;
    let mut out = vec![0.0_f32; num_samples];

    let mut bass_lp1 = 0.0_f32;
    let mut bass_lp2 = 0.0_f32;
    let mut bass_p = 0.0_f32;
    let mut fifth_p = 0.0_f32;
    let mut lead_lp = 0.0_f32;
    let mut lead_p = 0.0_f32;
    let mut prev_n = 0.0_f32;

    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let beat = t / beat_sec;
        let bar = ((beat / 4.0) as usize).min(3);
        let s16 = (beat * 4.0) as usize;
        let s16_frac = (beat * 4.0).fract();
        let sb = s16 % 16;

        let n_now = perc_noise(i.wrapping_mul(5) + 7);
        let kick = if matches!(sb, 0 | 4 | 8 | 12 | 14) {
            clean_kick(s16_frac * (beat_sec * 0.25), 48.0, 110.0, 18.0) * 0.54
        } else {
            0.0
        };
        let snare = if sb == 4 || sb == 12 {
            clean_snare(s16_frac * (beat_sec * 0.25), n_now, prev_n, 17.0) * 0.36
        } else {
            0.0
        };
        let hat = clean_hat(s16_frac * (beat_sec * 0.25), n_now, prev_n, 62.0) * 0.13;
        prev_n = n_now;

        // Clean punchy darksynth power-bass (pure sub + warm filtered saw + fifth, NO raspy clipping)
        let r_hz = midi_to_hz(rec.roots[bar]);
        bass_p += r_hz / sr;
        fifth_p += (r_hz * 1.498) / sr;
        let att = (s16_frac * 20.0).min(1.0);
        let env =
            att * if matches!(sb, 0 | 3 | 6 | 8 | 11 | 14) {
                1.0
            } else {
                0.48
            } * (1.0 - s16_frac * 0.52);
        let sub = (bass_p * std::f32::consts::TAU).sin() * 0.55;
        let mid = analog_saw(bass_p) * 0.42 + analog_saw(fifth_p) * 0.24;
        bass_lp1 += 0.20 * (mid * env - bass_lp1);
        bass_lp2 += 0.26 * (bass_lp1 - bass_lp2);

        // Fierce clean darksynth melodic lead
        let m_hz = midi_to_hz(rec.motif[(bar * 2 + sb / 8) % 8]);
        lead_p += m_hz / sr;
        let l_raw = (analog_saw(lead_p) * 0.55 + analog_square(lead_p * 1.004) * 0.35)
            * (0.50 + 0.50 * (1.0 - s16_frac * 0.6));
        lead_lp += rec.cutoff_base * (l_raw - lead_lp);

        *slot =
            (kick + snare + hat + sub * env * 0.34 + bass_lp2 * 0.30 + lead_lp * 0.28) * rec.drive;
    }

    encode_pcm16_wav(&out, MUSIC_SAMPLE_RATE)
}

/// Track 8: `TITAN APPROACH` (140 BPM) — Cinematic Half-Time Boss (clean sub wobble + epic brassy chords).
fn synth_halftime_boss(rec: &TrackRecipe) -> Vec<u8> {
    let sr = MUSIC_SAMPLE_RATE as f32;
    let beat_sec = 60.0 / rec.bpm;
    let num_samples = (16.0 * beat_sec * sr).round() as usize;
    let mut out = vec![0.0_f32; num_samples];

    let mut mid_lp1 = 0.0_f32;
    let mut mid_lp2 = 0.0_f32;
    let mut brass_lp = 0.0_f32;
    let mut bass_p = 0.0_f32;
    let mut bass_hz = midi_to_hz(rec.roots[0]);
    let mut prev_n = 0.0_f32;

    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let beat = t / beat_sec;
        let bar = ((beat / 4.0) as usize).min(3);
        let beat_in_bar = beat % 4.0;
        let s16 = (beat * 4.0) as usize;
        let s16_frac = (beat * 4.0).fract();
        let sb = s16 % 16;

        let n_now = perc_noise(i.wrapping_mul(9) + 1);
        let kick = if sb == 0 || sb == 10 || (bar == 3 && sb == 14) {
            clean_kick(s16_frac * (beat_sec * 0.25), 42.0, 102.0, 12.0) * 0.58
        } else {
            0.0
        };
        let snare = if (2.0..2.6).contains(&beat_in_bar) {
            clean_snare((beat_in_bar - 2.0) * beat_sec, n_now, prev_n, 10.5) * 0.44
        } else {
            0.0
        };
        let hat = clean_hat(s16_frac * (beat_sec * 0.25), n_now, prev_n, 58.0) * 0.11;
        prev_n = n_now;

        // Clean weighty half-time sub + musical resonant mid-wobble (ZERO harsh FM fuzz/farting!)
        let wob_rate = match bar {
            0 => 0.5,
            1 => 1.0,
            2 => 1.5,
            _ => 2.0,
        };
        let wobble = 0.5 + 0.5 * (beat * wob_rate * std::f32::consts::TAU).sin();
        bass_hz += (midi_to_hz(rec.roots[bar]) - bass_hz) * 0.015;
        bass_p += bass_hz / sr;
        let sub_pure = (bass_p * std::f32::consts::TAU).sin() * (0.68 + 0.32 * wobble) * 0.36;
        // Octave-up warm reese mid layer carries the wobble cleanly in 140-600Hz without muddying the sub!
        let mid_raw = analog_saw(bass_p * 2.0) * 0.55 + analog_saw(bass_p * 2.012) * 0.45;
        let cut = 0.06 + wobble * 0.22;
        mid_lp1 += cut * (mid_raw - mid_lp1);
        mid_lp2 += (cut * 1.35) * (mid_lp1 - mid_lp2);

        // Epic cinematic Phrygian synth brass lead
        let br_hz = midi_to_hz(rec.motif[bar * 2]);
        let br_env = (beat_in_bar * 1.4).min(1.0) * (1.0 - beat_in_bar * 0.18);
        let br_raw = (analog_saw(t * br_hz) * 0.5 + analog_saw(t * br_hz * 1.005) * 0.5) * br_env;
        brass_lp += 0.16 * (br_raw - brass_lp);

        *slot = (kick + snare + hat + sub_pure + mid_lp2 * 0.30 + brass_lp * 0.26) * rec.drive;
    }

    encode_pcm16_wav(&out, MUSIC_SAMPLE_RATE)
}

/// Track 9: `OVERLORD PROTOCOL` (164 BPM) — High-Energy Cyber-Metal Boss (clean double-bass + Phrygian shred).
fn synth_cybermetal_boss(rec: &TrackRecipe) -> Vec<u8> {
    let sr = MUSIC_SAMPLE_RATE as f32;
    let beat_sec = 60.0 / rec.bpm;
    let num_samples = (32.0 * beat_sec * sr).round() as usize;
    let mut out = vec![0.0_f32; num_samples];

    let mut bass_lp = 0.0_f32;
    let mut bass_p = 0.0_f32;
    let mut shred_lp = 0.0_f32;
    let mut shred_p = 0.0_f32;
    let mut prev_n = 0.0_f32;

    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let beat = t / beat_sec;
        let bar_total = (beat / 4.0) as usize;
        let bar = bar_total % 4;
        let s16 = (beat * 4.0) as usize;
        let s16_frac = (beat * 4.0).fract();
        let sb = s16 % 16;

        let n_now = perc_noise(i.wrapping_mul(11) + 3);
        let kick_hit = if bar == 3 {
            sb.is_multiple_of(2)
        } else {
            matches!(sb, 0 | 2 | 6 | 8 | 10 | 14)
        };
        let kick = if kick_hit {
            clean_kick(s16_frac * (beat_sec * 0.25), 52.0, 112.0, 22.0) * 0.50
        } else {
            0.0
        };
        let snare_hit = sb == 4 || sb == 12 || (bar == 3 && (sb == 13 || sb == 15));
        let snare = if snare_hit {
            clean_snare(s16_frac * (beat_sec * 0.25), n_now, prev_n, 22.0) * 0.36
        } else {
            0.0
        };
        let hat = clean_hat(s16_frac * (beat_sec * 0.25), n_now, prev_n, 70.0) * 0.14;
        prev_n = n_now;

        // Clean tight driving bass (pure sub + warm filtered fifth)
        let r_hz = midi_to_hz(rec.roots[bar]);
        bass_p += r_hz / sr;
        let b_sub = (bass_p * std::f32::consts::TAU).sin() * 0.52;
        let b_mid = analog_saw(bass_p * 2.0) * 0.38;
        bass_lp += 0.20 * (b_mid - bass_lp);

        // Blistering clean Phrygian harmonic-minor shred lead
        let shred_note = rec.motif[sb % 8] + if bar_total >= 4 && sb >= 12 { 12 } else { 0 };
        let vib = 1.0 + 0.006 * (t * 7.0 * std::f32::consts::TAU).sin();
        shred_p += (midi_to_hz(shred_note) * vib) / sr;
        let att = (s16_frac * 20.0).min(1.0);
        let s_raw = (analog_saw(shred_p) * 0.58 + analog_square(shred_p * 1.003) * 0.32)
            * att
            * (1.0 - s16_frac * 0.38);
        shred_lp += rec.cutoff_base * (s_raw - shred_lp);

        *slot = (kick + snare + hat + b_sub * 0.34 + bass_lp * 0.26 + shred_lp * 0.32) * rec.drive;
    }

    encode_pcm16_wav(&out, MUSIC_SAMPLE_RATE)
}

/// Rare Track 10: `EKSPERYMENT: PSYCHO` (94 BPM) — Swung dusty boom-bap trip-hop, deep clean 808, eerie chimes.
fn synth_psycho_triphop(rec: &TrackRecipe) -> Vec<u8> {
    let sr = MUSIC_SAMPLE_RATE as f32;
    let beat_sec = 60.0 / rec.bpm;
    let num_samples = (16.0 * beat_sec * sr).round() as usize;
    let mut out = vec![0.0_f32; num_samples];

    let mut sub_lp = 0.0_f32;
    let mut stab_lp = 0.0_f32;
    let mut chime_lp = 0.0_f32;
    let mut sub_hz = midi_to_hz(rec.roots[0]);
    let mut sub_phase = 0.0_f32;
    let mut prev_n = 0.0_f32;

    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let beat = t / beat_sec;
        let bar = ((beat / 4.0) as usize).min(3);

        // 62% boom-bap swing timing
        let pair_idx = (beat * 2.0) as usize;
        let pair_frac = (beat * 2.0).fract();
        let (swung_sub, s_frac) = if pair_frac < 0.62 {
            (0_usize, pair_frac / 0.62)
        } else {
            (1_usize, (pair_frac - 0.62) / 0.38)
        };
        let sb = (pair_idx * 2 + swung_sub) % 16;

        let n_now = perc_noise(i.wrapping_mul(11) + 5);
        let kick = if matches!(sb, 0 | 7 | 10) {
            clean_kick(s_frac * (beat_sec * 0.25), 42.0, 88.0, 11.0) * 0.56
        } else {
            0.0
        };
        let snare = if matches!(sb, 4 | 12) {
            clean_snare(s_frac * (beat_sec * 0.25), n_now, prev_n, 14.0) * 0.38
        } else {
            0.0
        };
        let hat = clean_hat(s_frac * (beat_sec * 0.25), n_now, prev_n, 48.0)
            * if sb.is_multiple_of(2) { 0.14 } else { 0.09 };
        prev_n = n_now;

        // Silky gliding 808 sub-bass (continuous phase)
        sub_hz += (midi_to_hz(rec.roots[bar]) - sub_hz) * 0.0025;
        sub_phase += sub_hz / sr;
        let sub_raw =
            (sub_phase * std::f32::consts::TAU).sin() * 0.90 + tri_wave(sub_phase * 2.0) * 0.10;
        sub_lp += 0.08 * (sub_raw - sub_lp);

        // Warm dark Rhodes/synth minor-second chord stabs
        let stab_raw = if sb == 0 || sb == 11 {
            let st = s_frac * (beat_sec * 0.25);
            let mut s_ch = 0.0_f32;
            for &n in &rec.chords[bar] {
                let hz = midi_to_hz(n);
                s_ch += analog_saw(t * hz) * 0.45 + tri_wave(t * hz * 1.004) * 0.55;
            }
            (s_ch / 4.0) * (st * 120.0).min(1.0) * (-st * 6.0).exp()
        } else {
            0.0
        };
        stab_lp += 0.14 * (stab_raw - stab_lp);

        // Eerie haunting detuned metallic chimes
        let chime_raw = if matches!(sb, 2 | 6 | 14) {
            let ct = s_frac * (beat_sec * 0.25);
            let hz = midi_to_hz(rec.motif[sb % 8] + 12);
            let a = (t * hz * std::f32::consts::TAU).sin();
            let b = (t * hz * 1.012 * std::f32::consts::TAU).sin();
            (a * 0.55 + b * 0.45) * (ct * 160.0).min(1.0) * (-ct * 6.0).exp() * 0.28
        } else {
            0.0
        };
        chime_lp += 0.20 * (chime_raw - chime_lp);

        *slot = (kick + snare + hat + sub_lp * 0.40 + stab_lp * 0.30 + chime_lp) * rec.drive;
    }

    encode_pcm16_wav(&out, MUSIC_SAMPLE_RATE)
}

/// Rare Track 11: `SOLAR ANOMALY` (134 BPM) — Euphoric Uplifting Cosmic Trance (lush supersaw + crystal FM).
fn synth_solar_trance(rec: &TrackRecipe) -> Vec<u8> {
    let sr = MUSIC_SAMPLE_RATE as f32;
    let beat_sec = 60.0 / rec.bpm;
    let num_samples = (16.0 * beat_sec * sr).round() as usize;
    let mut out = vec![0.0_f32; num_samples];

    let mut pad_lp = 0.0_f32;
    let mut pluck_lp = 0.0_f32;
    let mut sub_p = 0.0_f32;
    let mut prev_n = 0.0_f32;

    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let beat = t / beat_sec;
        let bar = ((beat / 4.0) as usize).min(3);
        let beat_frac = beat.fract();
        let s16 = (beat * 4.0) as usize;
        let s16_frac = (beat * 4.0).fract();

        let n_now = perc_noise(i.wrapping_mul(7) + 13);
        let kick = clean_kick(beat_frac * beat_sec, 48.0, 86.0, 16.0) * 0.46;
        let hat = if (0.5..0.95).contains(&beat_frac) {
            clean_hat((beat_frac - 0.5) * beat_sec, n_now, prev_n, 20.0) * 0.20
        } else {
            0.0
        };
        prev_n = n_now;

        // Clean rolling off-beat trance bassline
        let off_env = if beat_frac >= 0.45 {
            ((beat_frac - 0.45) * 4.5).min(1.0) * (1.0 - beat_frac * 0.50)
        } else {
            0.10
        };
        sub_p += midi_to_hz(rec.roots[bar]) / sr;
        let sub = ((sub_p * std::f32::consts::TAU).sin() * 0.70 + analog_saw(sub_p) * 0.30)
            * off_env
            * 0.34;

        // Shimmering sidechain-pumped Lydian supersaw chord pad
        let sidechain = 0.30 + 0.70 * (beat_frac * 2.5).min(1.0);
        let mut pad = 0.0_f32;
        for &n in &rec.chords[bar] {
            let hz = midi_to_hz(n);
            pad += analog_saw(t * hz * 0.996) * 0.36
                + analog_saw(t * hz * 1.004) * 0.36
                + tri_wave(t * hz * 1.498) * 0.28;
        }
        pad_lp += 0.12 * ((pad / 4.0) * sidechain - pad_lp);

        // Sparkling crystal FM trance melody
        let p_hz = midi_to_hz(rec.motif[(bar * 2 + (s16 % 8) / 4) % 8]);
        let att = (s16_frac * 22.0).min(1.0);
        let p_env = att * (1.0 - s16_frac).powf(1.8);
        let fm = (t * p_hz * 2.0 * std::f32::consts::TAU).sin() * (1.1 * p_env);
        let p_raw = (t * p_hz * std::f32::consts::TAU + fm).sin() * p_env;
        pluck_lp += rec.cutoff_base * (p_raw - pluck_lp);

        *slot = (kick + hat + sub + pad_lp * 0.36 + pluck_lp * 0.30) * rec.drive;
    }

    encode_pcm16_wav(&out, MUSIC_SAMPLE_RATE)
}

/// Rare Track 12: `VOID SIGNAL 2137` (148 BPM) — Crisp Electro-Glitch Overdrive (stutter fills + clean synth stabs).
fn synth_void_glitch(rec: &TrackRecipe) -> Vec<u8> {
    let sr = MUSIC_SAMPLE_RATE as f32;
    let beat_sec = 60.0 / rec.bpm;
    let num_samples = (32.0 * beat_sec * sr).round() as usize;
    let mut out = vec![0.0_f32; num_samples];

    let mut bass_lp = 0.0_f32;
    let mut bass_p = 0.0_f32;
    let mut bass_hz = midi_to_hz(rec.roots[0]);
    let mut lead_p = 0.0_f32;
    let mut svf_lp = 0.0_f32;
    let mut svf_bp = 0.0_f32;
    let mut prev_n = 0.0_f32;

    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let beat = t / beat_sec;
        let bar = ((beat / 4.0) as usize) % 4;
        let beat_in_bar = beat % 4.0;
        let s16 = (beat * 4.0) as usize;
        let s16_frac = (beat * 4.0).fract();
        let sb = s16 % 16;

        let n_now = perc_noise(i.wrapping_mul(13) + 7);
        let is_stutter = bar == 3 && beat_in_bar >= 3.25;
        let kick = if is_stutter || matches!(sb, 0 | 3 | 8 | 11) {
            let kt = if is_stutter {
                (beat * 8.0).fract() * (beat_sec * 0.125)
            } else {
                s16_frac * (beat_sec * 0.25)
            };
            clean_kick(kt, 50.0, 108.0, 19.0) * 0.52
        } else {
            0.0
        };
        let snare = if sb == 4 || sb == 12 {
            clean_snare(s16_frac * (beat_sec * 0.25), n_now, prev_n, 24.0) * 0.36
        } else {
            0.0
        };
        let hat = clean_hat(s16_frac * (beat_sec * 0.25), n_now, prev_n, 72.0) * 0.15;
        prev_n = n_now;

        // Smoothly gated rhythmic electro bass (clean sub + warm analog saw, zero harsh clicks)
        let b_oct = if s16.is_multiple_of(3) { 12 } else { 0 };
        bass_hz += (midi_to_hz(rec.roots[bar] + b_oct) - bass_hz) * 0.06;
        bass_p += bass_hz / sr;
        let gate_env = (s16_frac * 20.0).min(1.0) * (1.0 - s16_frac * 0.72).max(0.08);
        let b_sub = (bass_p * std::f32::consts::TAU).sin() * 0.56;
        let b_mid = analog_saw(bass_p) * 0.44;
        bass_lp += 0.22 * (b_mid * gate_env - bass_lp);

        // Crisp staccato electro-glitch synth lead with resonant sweep (no ugly 4-bit bass buzz)
        let g_hz = midi_to_hz(rec.motif[sb % 8] + if is_stutter { 12 } else { 0 });
        lead_p += g_hz / sr;
        let g_gate = if (s16 * 5 + bar).is_multiple_of(3) {
            1.0
        } else {
            0.38
        };
        let att = (s16_frac * 22.0).min(1.0);
        let g_raw = (analog_saw(lead_p) * 0.52 + pwm_wave_soft(lead_p, 0.28) * 0.48)
            * att
            * (1.0 - s16_frac).powf(1.7)
            * g_gate;
        let g_filt = svf_lowpass(
            g_raw,
            0.22 + 0.24 * (1.0 - s16_frac),
            0.46,
            &mut svf_lp,
            &mut svf_bp,
        );

        *slot = (kick + snare + hat + b_sub * gate_env * 0.32 + bass_lp * 0.28 + g_filt * 0.32)
            * rec.drive;
    }

    encode_pcm16_wav(&out, MUSIC_SAMPLE_RATE)
}

/// Backward-compatible entry point for the default Hangar / Menu track (`NEON HORIZON`).
#[cfg(test)]
pub fn synth_music_menu() -> Vec<u8> {
    synth_track(0)
}

/// Backward-compatible entry point for the default Combat track (`CYBER PULSE`).
#[cfg(test)]
pub fn synth_music_combat() -> Vec<u8> {
    synth_track(3)
}

/// Backward-compatible entry point for the default Boss track (`TITAN APPROACH`).
#[cfg(test)]
pub fn synth_music_boss() -> Vec<u8> {
    synth_track(8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synth_wav_produces_valid_riff_header_and_length() {
        let wav = synth_wav(460.0, 110.0, 0.1, 0.25, true);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(&wav[36..40], b"data");
        let data_len = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]) as usize;
        assert_eq!(wav.len(), 44 + data_len);
        assert_eq!(data_len, 2205 * 2);
    }

    #[test]
    fn synth_wav_handles_non_finite_parameters_safely() {
        let wav = synth_wav(f32::NAN, -50.0, f32::INFINITY, 2.5, false);
        assert!(wav.len() > 44);
        assert_eq!(&wav[0..4], b"RIFF");
    }
}
