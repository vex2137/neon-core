//! World-space rendering with high-DPI virtual camera, frustum culling, and zero-alloc ship geometry.

use super::draw_centered_text;
use crate::enemies::{EnemyKind, WARDEN_AURA_RADIUS};
use crate::game::{Game, GraphicsQuality, PathTracingMode, Viewport, ARENA_RADIUS};
use crate::player::{EVO_EMP_SINGULARITY, EVO_ORBITAL_STORM};
use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation};
use macroquad::prelude::*;

pub const PT_MAX_LIGHTS: usize = 18;
pub const PT_MAX_OCCLUDERS: usize = 18;

/// Flat GPU uniform payload for the 2D SDF multi-bounce path tracer (packable & testable headless).
#[derive(Clone, Debug)]
pub struct PathTracerUniforms {
    pub lights_pos: [Vec4; PT_MAX_LIGHTS],
    pub lights_col: [Vec4; PT_MAX_LIGHTS],
    pub num_lights: usize,
    pub occ_pos: [Vec4; PT_MAX_OCCLUDERS],
    pub occ_col: [Vec4; PT_MAX_OCCLUDERS],
    pub num_occluders: usize,
    pub stage_col: Vec4,
}

impl Default for PathTracerUniforms {
    fn default() -> Self {
        Self {
            lights_pos: [Vec4::ZERO; PT_MAX_LIGHTS],
            lights_col: [Vec4::ZERO; PT_MAX_LIGHTS],
            num_lights: 0,
            occ_pos: [Vec4::ZERO; PT_MAX_OCCLUDERS],
            occ_col: [Vec4::ZERO; PT_MAX_OCCLUDERS],
            num_occluders: 0,
            stage_col: Vec4::new(0.05, 0.75, 0.92, 0.08),
        }
    }
}

impl PathTracerUniforms {
    #[inline]
    fn push_light(&mut self, pos: Vec2, radius: f32, cutoff: f32, col: Color, intensity: f32) {
        if self.num_lights < PT_MAX_LIGHTS {
            let idx = self.num_lights;
            self.lights_pos[idx] = Vec4::new(pos.x, pos.y, radius.max(4.0), cutoff.max(48.0));
            self.lights_col[idx] = Vec4::new(col.r, col.g, col.b, intensity.max(0.0));
            self.num_lights += 1;
        }
    }
}

/// Packs the top dynamic emissive light sources and physical SDF occluders around `cam_rect`.
pub fn pack_path_tracer_scene(game: &Game, cam_rect: Rect) -> PathTracerUniforms {
    let mut u = PathTracerUniforms::default();
    let stage = game.current_stage();
    let sc = stage.grid_color(255);
    // Keep ambient stage floor luminance ultra-low (~0.008) to preserve deep obsidian void contrast.
    u.stage_col = Vec4::new(sc.r, sc.g, sc.b, 0.008);

    let center = vec2(cam_rect.x + cam_rect.w * 0.5, cam_rect.y + cam_rect.h * 0.5);
    let margin = 360.0;
    let lmin_x = cam_rect.x - margin;
    let lmax_x = cam_rect.x + cam_rect.w + margin;
    let lmin_y = cam_rect.y - margin;
    let lmax_y = cam_rect.y + cam_rect.h + margin;

    // 1. Player ship crisp core emitter + tight directional thruster plume
    let p = game.player.pos;
    let ship = game.selected_ship();
    let od = game.player.overdrive_timer > 0.0;
    let ship_col = if od {
        Color::from_rgba(249, 200, 14, 255)
    } else if game.player.dash_timer > 0.0 {
        WHITE
    } else {
        ship.color()
    };
    u.push_light(
        p,
        15.0,
        if od { 250.0 } else { 205.0 },
        ship_col,
        if od { 1.55 } else { 1.05 },
    );

    let fwd = Vec2::from_angle(game.player.aim_angle);
    let thruster_pos = p - fwd * 14.0;
    let thrust_boost = (game.player.vel.length() / 260.0).clamp(0.35, 1.15);
    u.push_light(
        thruster_pos,
        8.5,
        92.0,
        if od {
            Color::from_rgba(255, 185, 45, 255)
        } else {
            ship.color()
        },
        0.46 * thrust_boost,
    );

    // 2. High-energy shockwave / EMP / explosion rings
    for r in &game.effects.rings {
        if u.num_lights >= PT_MAX_LIGHTS - 4 {
            break;
        }
        if r.pos.x < lmin_x || r.pos.x > lmax_x || r.pos.y < lmin_y || r.pos.y > lmax_y {
            continue;
        }
        let life_frac = (r.life / r.max_life.max(0.01)).clamp(0.0, 1.0);
        u.push_light(
            r.pos,
            (r.radius * 0.40).clamp(14.0, 72.0),
            (r.radius * 2.4).clamp(180.0, 310.0),
            r.color,
            life_frac * 1.95,
        );
    }

    // 3. Overload Beacon & Orbital Hazards
    if game.beacon.active && u.num_lights < PT_MAX_LIGHTS - 3 {
        let bp = game.beacon.pos;
        if bp.x >= lmin_x && bp.x <= lmax_x && bp.y >= lmin_y && bp.y <= lmax_y {
            u.push_light(bp, 26.0, 220.0, Color::from_rgba(249, 200, 14, 255), 1.05);
        }
    }
    for h in &game.hazards {
        if u.num_lights >= PT_MAX_LIGHTS - 3 {
            break;
        }
        if h.pos.x < lmin_x || h.pos.x > lmax_x || h.pos.y < lmin_y || h.pos.y > lmax_y {
            continue;
        }
        let prog = 1.0 - (h.timer / h.max_timer.max(0.01)).clamp(0.0, 1.0);
        u.push_light(
            h.pos,
            (h.radius * 0.42).clamp(16.0, 62.0),
            (h.radius * 2.2).clamp(150.0, 250.0),
            Color::from_rgba(255, 58, 92, 255),
            0.50 + prog * 1.10,
        );
    }

    // 4. Player projectiles (tight local plasma pools — crisp illumination without background wash)
    let mut bullet_slots = 0_usize;
    for b in &game.bullets {
        if u.num_lights >= PT_MAX_LIGHTS - 2 || bullet_slots >= 8 {
            break;
        }
        if b.pos.x < lmin_x || b.pos.x > lmax_x || b.pos.y < lmin_y || b.pos.y > lmax_y {
            continue;
        }
        let col = if b.evolved {
            Color::from_rgba(255, 70, 210, 255)
        } else if b.bounces > 0 {
            Color::from_rgba(80, 210, 255, 255)
        } else {
            ship.color()
        };
        u.push_light(
            b.pos,
            if b.evolved { 10.0 } else { 7.0 },
            if b.evolved { 155.0 } else { 120.0 },
            col,
            if b.evolved { 1.00 } else { 0.72 },
        );
        bullet_slots += 1;
    }

    // 5. Enemy plasma bolts
    for eb in &game.e_bullets {
        if u.num_lights >= PT_MAX_LIGHTS - 1 {
            break;
        }
        if eb.pos.x < lmin_x || eb.pos.x > lmax_x || eb.pos.y < lmin_y || eb.pos.y > lmax_y {
            continue;
        }
        u.push_light(
            eb.pos,
            7.5,
            115.0,
            Color::from_rgba(255, 52, 108, 255),
            0.68,
        );
    }

    // 6. Nearest bright XP shards / Plasma Mines to fill remaining light slots
    for m in &game.mines {
        if u.num_lights >= PT_MAX_LIGHTS {
            break;
        }
        if m.pos.x < lmin_x || m.pos.x > lmax_x || m.pos.y < lmin_y || m.pos.y > lmax_y {
            continue;
        }
        u.push_light(
            m.pos,
            11.0,
            120.0,
            Color::from_rgba(184, 41, 234, 255),
            0.62,
        );
    }
    for g in &game.gems {
        if u.num_lights >= PT_MAX_LIGHTS {
            break;
        }
        if g.pos.x < cam_rect.x
            || g.pos.x > cam_rect.x + cam_rect.w
            || g.pos.y < cam_rect.y
            || g.pos.y > cam_rect.y + cam_rect.h
        {
            continue;
        }
        let is_shard = g.shard > 0;
        let col = if is_shard {
            Color::from_rgba(249, 200, 14, 255)
        } else {
            Color::from_rgba(0, 245, 160, 255)
        };
        u.push_light(
            g.pos,
            6.0,
            if is_shard { 90.0 } else { 72.0 },
            col,
            if is_shard { 0.48 } else { 0.30 },
        );
    }

    // Pack physical SDF occluders: prioritize Bosses, Wardens, Elites, then nearest enemies.
    let mut candidates: [(f32, usize); PT_MAX_OCCLUDERS] =
        [(f32::MAX, usize::MAX); PT_MAX_OCCLUDERS];
    let mut cand_len = 0_usize;
    for (idx, e) in game.enemies.iter().enumerate() {
        if !e.alive {
            continue;
        }
        if e.pos.x < lmin_x || e.pos.x > lmax_x || e.pos.y < lmin_y || e.pos.y > lmax_y {
            continue;
        }
        let d2 = (e.pos - center).length_squared();
        let priority_bias = match e.kind {
            EnemyKind::Boss => -1_000_000.0,
            EnemyKind::Warden => -500_000.0,
            _ if e.elite => -250_000.0,
            _ => 0.0,
        };
        let score = d2 + priority_bias;
        if cand_len < PT_MAX_OCCLUDERS {
            candidates[cand_len] = (score, idx);
            cand_len += 1;
        } else {
            let mut worst_i = 0_usize;
            let mut worst_s = candidates[0].0;
            for (ci, &(s, _)) in candidates.iter().enumerate().skip(1) {
                if s > worst_s {
                    worst_s = s;
                    worst_i = ci;
                }
            }
            if score < worst_s {
                candidates[worst_i] = (score, idx);
            }
        }
    }

    for &(_, e_idx) in &candidates[..cand_len] {
        let e = &game.enemies[e_idx];
        let enraged = e.kind == EnemyKind::Boss && e.hp < e.max_hp * 0.5;
        let ec = e.kind.base_color(enraged);
        let refl = match e.kind {
            EnemyKind::Boss => 0.85,
            EnemyKind::Warden => 0.80,
            EnemyKind::Tank => 0.70,
            _ => 0.55,
        };
        let emissive_rim = match e.kind {
            EnemyKind::Boss => 0.65,
            EnemyKind::Warden => 0.55,
            _ if e.elite => 0.45,
            _ => 0.25,
        };
        let slot = u.num_occluders;
        u.occ_pos[slot] = Vec4::new(e.pos.x, e.pos.y, e.radius.max(6.0), refl);
        u.occ_col[slot] = Vec4::new(ec.r, ec.g, ec.b, emissive_rim);
        u.num_occluders += 1;
    }

    u
}

const PT_VERTEX_SHADER: &str = "#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;

varying vec2 uv;
varying vec4 color;

uniform mat4 Model;
uniform mat4 Projection;

void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    color = color0 / 255.0;
    uv = texcoord;
}
";

const PT_ADDITIVE_FRAGMENT_SHADER: &str = "#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif

varying vec2 uv;
varying vec4 color;
uniform sampler2D Texture;

void main() {
    vec3 gi = texture2D(Texture, uv).rgb;
    gl_FragColor = vec4(gi * color.rgb, color.a);
}
";

const PT_SDF_FRAGMENT_SHADER: &str = "#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif

varying vec2 uv;
varying vec4 color;

uniform sampler2D Texture;
uniform vec4 u_cam_rect;
uniform vec4 u_prev_cam_rect;
uniform vec4 u_params;
uniform vec4 u_counts;
uniform vec4 u_stage_col;
uniform vec4 u_lights_pos[18];
uniform vec4 u_lights_col[18];
uniform vec4 u_occ_pos[18];
uniform vec4 u_occ_col[18];

// Evaluates scene physical SDF (arena perimeter wall + enemy/warden/boss discs).
float map_occluders(
    vec2 p,
    int n_occ,
    out vec2 hit_n,
    out vec3 hit_albedo,
    out float hit_refl,
    out float hit_emissive
) {
    float r_len = length(p);
    float d_best = u_params.y - r_len;
    hit_n = r_len > 0.001 ? (-p / r_len) : vec2(0.0, -1.0);
    hit_albedo = u_stage_col.rgb;
    hit_refl = 0.72;
    hit_emissive = 0.14;

    for (int i = 0; i < 18; i++) {
        if (i >= n_occ) {
            break;
        }
        vec4 oc = u_occ_pos[i];
        vec2 diff = p - oc.xy;
        float dist = length(diff);
        float d = dist - oc.z;
        if (d < d_best) {
            d_best = d;
            hit_n = dist > 0.001 ? (diff / dist) : vec2(1.0, 0.0);
            vec4 ocol = u_occ_col[i];
            hit_albedo = ocol.rgb;
            hit_refl = oc.w;
            hit_emissive = ocol.a;
        }
    }
    return d_best;
}

// Fast distance-only occluder query for soft shadow marching (skips occluders enclosing the light).
float map_shadow_sdf(vec2 p, vec2 light_pos, int n_occ) {
    float d_best = u_params.y - length(p);
    for (int i = 0; i < 18; i++) {
        if (i >= n_occ) {
            break;
        }
        vec4 oc = u_occ_pos[i];
        if (length(light_pos - oc.xy) > oc.z + 5.0) {
            float d = length(p - oc.xy) - oc.z;
            d_best = min(d_best, d);
        }
    }
    return d_best;
}

// Soft SDF shadow visibility along segment p -> light_pos (6 fixed steps, early exit, WebGL1 safe).
float soft_shadow(vec2 ro, vec2 light_pos, float max_dist, int n_occ) {
    if (max_dist < 10.0) {
        return 1.0;
    }
    vec2 rd = (light_pos - ro) / max_dist;
    float vis = 1.0;
    float t = 10.0;
    float step_len = (max_dist - 14.0) * 0.1666667;
    if (step_len < 2.0) {
        return 1.0;
    }
    for (int s = 0; s < 6; s++) {
        vec2 sp = ro + rd * t;
        float d = map_shadow_sdf(sp, light_pos, n_occ);
        if (d < 0.0) {
            return 0.02;
        }
        vis = min(vis, clamp(4.2 * d / max(t, 12.0), 0.02, 1.0));
        t += step_len;
    }
    return vis;
}

// Direct radiance arriving at a bounce hit point from the top 4 primary emitters.
vec3 bounce_direct_light(vec2 hp, vec2 hn, int n_lights) {
    vec3 acc = u_stage_col.rgb * 0.015;
    for (int j = 0; j < 4; j++) {
        if (j >= n_lights) {
            break;
        }
        vec4 lp = u_lights_pos[j];
        vec4 lc = u_lights_col[j];
        vec2 to_l = lp.xy - hp;
        float dist = length(to_l);
        float cutoff = max(lp.w, 80.0);
        if (dist > cutoff) {
            continue;
        }
        vec2 ldir = dist > 0.001 ? (to_l / dist) : hn;
        float ndl = max(dot(hn, ldir), 0.08);
        float q = 1.0 - dist / cutoff;
        float atten = lc.a * q * q / (1.0 + dist * dist / (lp.z * lp.z * 6.0));
        acc += lc.rgb * atten * ndl;
    }
    return acc;
}

void main() {
    vec2 world_pos = u_cam_rect.xy + uv * u_cam_rect.zw;
    int n_lights = int(u_counts.x + 0.5);
    int n_occ = int(u_counts.y + 0.5);
    int ray_count = u_params.w > 8.0 ? 10 : 6;
    float ray_count_f = u_params.w > 8.0 ? 10.0 : 6.0;

    // 1. Crisp, high-contrast local direct lighting with smooth per-emitter quadratic windowing
    //    and soft SDF shadows cast behind enemies, bosses, and arena walls.
    vec3 direct = u_stage_col.rgb * u_stage_col.a;
    for (int j = 0; j < 18; j++) {
        if (j >= n_lights) {
            break;
        }
        vec4 lp = u_lights_pos[j];
        float cutoff = max(lp.w, 60.0);
        vec2 to_l = lp.xy - world_pos;
        float dist2 = dot(to_l, to_l);
        if (dist2 > cutoff * cutoff) {
            continue;
        }
        float dist = sqrt(dist2);
        vec4 lc = u_lights_col[j];
        float q = 1.0 - dist / cutoff;
        float atten = lc.a * (q * q) / (1.0 + dist2 / (lp.z * lp.z * 5.2));
        float core = exp(-dist / max(lp.z * 1.15, 10.0)) * lc.a * 0.28;
        float vis = (dist > 12.0 && (atten + core) > 0.015)
            ? soft_shadow(world_pos, lp.xy, dist, n_occ)
            : 1.0;

        direct += lc.rgb * (atten * 0.62 * vis + core * (0.20 + 0.80 * vis));
    }

    // 2. Pure 2-bounce surface Global Illumination off occluders (enemies, bosses, arena walls).
    //    Omitting direct-light ray hits here eliminates spiky radial streaks & halves GPU cost!
    float ign = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
    float base_ang = fract(ign + u_params.x * 0.61803398875) * 6.2831853;

    vec3 gi = vec3(0.0);
    for (int r = 0; r < 10; r++) {
        if (r >= ray_count) {
            break;
        }
        float ang = base_ang + (float(r) + 0.5) * (6.2831853 / ray_count_f);
        vec2 ro = world_pos;
        vec2 rd = vec2(cos(ang), sin(ang));
        vec3 throughput = vec3(1.0);

        for (int bounce = 0; bounce < 2; bounce++) {
            float t = 5.0;
            float max_t = bounce == 0 ? 220.0 : 145.0;
            bool hit_surface = false;
            vec2 hit_p = ro;
            vec2 hit_n = vec2(0.0, 1.0);
            vec3 hit_albedo = vec3(0.5);
            float hit_refl = 0.5;
            float hit_emissive = 0.0;

            for (int step_i = 0; step_i < 7; step_i++) {
                if (bounce == 1 && step_i >= 5) {
                    break;
                }
                vec2 p = ro + rd * t;
                float d_o = map_occluders(p, n_occ, hit_n, hit_albedo, hit_refl, hit_emissive);
                if (d_o < 1.5) {
                    hit_surface = true;
                    hit_p = p;
                    break;
                }
                t += clamp(d_o, 6.0, 64.0);
                if (t > max_t) {
                    break;
                }
            }

            if (!hit_surface) {
                break;
            }

            vec3 b_lit = bounce_direct_light(hit_p, hit_n, n_lights);
            float dist_atten = 1.0 / (1.0 + t * t * 0.00022 + t * 0.012);
            gi += throughput * (hit_albedo * b_lit * 0.85 + hit_albedo * hit_emissive * 0.16) * dist_atten;

            // Bounce 2: blend glossy reflection with smooth hemisphere scatter
            vec2 refl_dir = reflect(rd, hit_n);
            float scatter_a = (fract(ign * 3.17 + float(r) * 0.381966 + u_params.x * 0.27) - 0.5) * 1.9;
            float cs = cos(scatter_a);
            float sn = sin(scatter_a);
            vec2 diff_dir = vec2(hit_n.x * cs - hit_n.y * sn, hit_n.x * sn + hit_n.y * cs);
            rd = normalize(mix(diff_dir, refl_dir, hit_refl));
            ro = hit_p + hit_n * 3.0;
            throughput *= hit_albedo * 0.52;
        }
    }
    gi /= ray_count_f;

    // High-contrast composition: crisp local neon pools + smooth colored GI bounces on dark obsidian floor.
    vec3 radiance = direct * 0.44 + gi * 0.34;
    radiance = radiance / (vec3(1.0) + radiance * 0.72);
    float lum = dot(radiance, vec3(0.2126, 0.7152, 0.0722));
    if (lum > 0.46) {
        radiance *= 0.46 / lum;
    }

    // 3. Responsive, ghost-free world-space temporal accumulation / denoising
    vec2 prev_uv = (world_pos - u_prev_cam_rect.xy) / max(u_prev_cam_rect.zw, vec2(1.0));
    float blend = u_params.z;
    if (blend < 0.99 && prev_uv.x > 0.002 && prev_uv.x < 0.998 && prev_uv.y > 0.002 && prev_uv.y < 0.998) {
        vec3 hist = texture2D(Texture, prev_uv).rgb;
        // Tight clamp prevents muddy smear trails behind moving ships & rapid projectiles
        hist = clamp(hist, radiance * 0.42, radiance * 1.40 + vec3(0.025));
        radiance = mix(hist, radiance, blend);
    }

    gl_FragColor = vec4(radiance, 1.0);
}
";

struct PathTracerGpu {
    pt_material: Option<Material>,
    add_material: Option<Material>,
    failed: bool,
    rt_ping: Option<RenderTarget>,
    rt_pong: Option<RenderTarget>,
    use_pong: bool,
    width: u32,
    height: u32,
    prev_cam_rect: Rect,
    history_valid: bool,
    frame_idx: u32,
    last_mode: PathTracingMode,
}

impl PathTracerGpu {
    fn new() -> Self {
        Self {
            pt_material: None,
            add_material: None,
            failed: false,
            rt_ping: None,
            rt_pong: None,
            use_pong: false,
            width: 0,
            height: 0,
            prev_cam_rect: Rect::new(0.0, 0.0, 1.0, 1.0),
            history_valid: false,
            frame_idx: 0,
            last_mode: PathTracingMode::Off,
        }
    }

    fn ensure_materials(&mut self) -> bool {
        if self.failed {
            return false;
        }
        if self.pt_material.is_some() && self.add_material.is_some() {
            return true;
        }
        let pt_params = MaterialParams {
            uniforms: vec![
                UniformDesc::new("u_cam_rect", UniformType::Float4),
                UniformDesc::new("u_prev_cam_rect", UniformType::Float4),
                UniformDesc::new("u_params", UniformType::Float4),
                UniformDesc::new("u_counts", UniformType::Float4),
                UniformDesc::new("u_stage_col", UniformType::Float4),
                UniformDesc::new("u_lights_pos", UniformType::Float4).array(PT_MAX_LIGHTS),
                UniformDesc::new("u_lights_col", UniformType::Float4).array(PT_MAX_LIGHTS),
                UniformDesc::new("u_occ_pos", UniformType::Float4).array(PT_MAX_OCCLUDERS),
                UniformDesc::new("u_occ_col", UniformType::Float4).array(PT_MAX_OCCLUDERS),
            ],
            ..Default::default()
        };
        let add_params = MaterialParams {
            pipeline_params: PipelineParams {
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Value(BlendValue::SourceAlpha),
                    BlendFactor::One,
                )),
                ..Default::default()
            },
            ..Default::default()
        };
        let pt_res = load_material(
            ShaderSource::Glsl {
                vertex: PT_VERTEX_SHADER,
                fragment: PT_SDF_FRAGMENT_SHADER,
            },
            pt_params,
        );
        let add_res = load_material(
            ShaderSource::Glsl {
                vertex: PT_VERTEX_SHADER,
                fragment: PT_ADDITIVE_FRAGMENT_SHADER,
            },
            add_params,
        );
        match (pt_res, add_res) {
            (Ok(pt_m), Ok(add_m)) => {
                self.pt_material = Some(pt_m);
                self.add_material = Some(add_m);
                true
            }
            _ => {
                // Gracefully fall back to Off on unsupported/legacy GPUs.
                self.failed = true;
                self.pt_material = None;
                self.add_material = None;
                false
            }
        }
    }

    fn render_gi(
        &mut self,
        game: &Game,
        vp: Viewport,
        cam_rect: Rect,
        mode: PathTracingMode,
        time_now: f32,
    ) -> Option<(Texture2D, Material)> {
        if mode == PathTracingMode::Off || !self.ensure_materials() {
            self.history_valid = false;
            self.last_mode = PathTracingMode::Off;
            return None;
        }
        if !vp.sw.is_finite() || !vp.sh.is_finite() || vp.sw < 32.0 || vp.sh < 32.0 {
            return None;
        }

        // Fixed 0.5x internal resolution (capped at 960x540) with linear upsampling keeps 180 FPS even at 200% render scale.
        let w = ((vp.sw * 0.5).round() as u32).clamp(128, 960);
        let h = ((vp.sh * 0.5).round() as u32).clamp(72, 540);
        if self.rt_ping.is_none() || self.rt_pong.is_none() || self.width != w || self.height != h {
            let a = render_target(w, h);
            let b = render_target(w, h);
            a.texture.set_filter(FilterMode::Linear);
            b.texture.set_filter(FilterMode::Linear);
            self.rt_ping = Some(a);
            self.rt_pong = Some(b);
            self.width = w;
            self.height = h;
            self.history_valid = false;
        }

        let uniforms = pack_path_tracer_scene(game, cam_rect);
        let pt_mat = self.pt_material.as_ref()?.clone();
        let add_mat = self.add_material.as_ref()?.clone();

        let (dst_rt, src_rt) = if self.use_pong {
            (
                self.rt_pong.as_ref()?.clone(),
                self.rt_ping.as_ref()?.clone(),
            )
        } else {
            (
                self.rt_ping.as_ref()?.clone(),
                self.rt_pong.as_ref()?.clone(),
            )
        };

        let reset_hist = !self.history_valid || self.last_mode != mode;
        let temporal_alpha = if reset_hist {
            1.0
        } else if mode == PathTracingMode::Full {
            0.38
        } else {
            0.44
        };

        self.frame_idx = self.frame_idx.wrapping_add(1);
        let jitter = (self.frame_idx & 1023) as f32;
        let ray_count_f = mode.ray_count() as f32;

        pt_mat.set_uniform(
            "u_cam_rect",
            Vec4::new(cam_rect.x, cam_rect.y, cam_rect.w, cam_rect.h),
        );
        pt_mat.set_uniform(
            "u_prev_cam_rect",
            Vec4::new(
                self.prev_cam_rect.x,
                self.prev_cam_rect.y,
                self.prev_cam_rect.w,
                self.prev_cam_rect.h,
            ),
        );
        pt_mat.set_uniform(
            "u_params",
            Vec4::new(jitter, ARENA_RADIUS, temporal_alpha, ray_count_f),
        );
        pt_mat.set_uniform(
            "u_counts",
            Vec4::new(
                uniforms.num_lights as f32,
                uniforms.num_occluders as f32,
                time_now,
                if game.player.overdrive_timer > 0.0 {
                    1.0
                } else {
                    0.0
                },
            ),
        );
        pt_mat.set_uniform("u_stage_col", uniforms.stage_col);
        pt_mat.set_uniform_array("u_lights_pos", &uniforms.lights_pos);
        pt_mat.set_uniform_array("u_lights_col", &uniforms.lights_col);
        pt_mat.set_uniform_array("u_occ_pos", &uniforms.occ_pos);
        pt_mat.set_uniform_array("u_occ_col", &uniforms.occ_col);

        let mut pt_cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, w as f32, h as f32));
        pt_cam.zoom.y = -pt_cam.zoom.y;
        pt_cam.render_target = Some(dst_rt.clone());
        set_camera(&pt_cam);
        gl_use_material(&pt_mat);
        draw_texture_ex(
            &src_rt.texture,
            0.0,
            0.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(w as f32, h as f32)),
                ..Default::default()
            },
        );
        gl_use_default_material();
        set_default_camera();

        self.prev_cam_rect = cam_rect;
        self.history_valid = true;
        self.last_mode = mode;
        self.use_pong = !self.use_pong;

        Some((dst_rt.texture.clone(), add_mat))
    }
}

/// Cached off-screen render target for supersampling (`75%`–`200%`) plus GPU 2D SDF Path Tracer buffers.
pub struct WorldSurface {
    target: Option<RenderTarget>,
    width: u32,
    height: u32,
    path_tracer: PathTracerGpu,
}

impl WorldSurface {
    pub fn new() -> Self {
        Self {
            target: None,
            width: 0,
            height: 0,
            path_tracer: PathTracerGpu::new(),
        }
    }

    /// Returns a linear-filtered `RenderTarget` sized to `(sw * scale, sh * scale)`,
    /// or `None` when `scale_mult` is `1.0` (direct native rendering with zero extra copy).
    pub fn ensure(&mut self, sw: f32, sh: f32, scale_mult: f32) -> Option<RenderTarget> {
        if (scale_mult - 1.0).abs() < 0.01 || !sw.is_finite() || !sh.is_finite() {
            self.target = None;
            self.width = 0;
            self.height = 0;
            return None;
        }
        let mult = scale_mult.clamp(0.75, 2.0);
        let w = ((sw * mult).round() as u32).clamp(64, 4096);
        let h = ((sh * mult).round() as u32).clamp(64, 4096);
        if self.target.is_none() || self.width != w || self.height != h {
            let rt = render_target(w, h);
            rt.texture.set_filter(FilterMode::Linear);
            self.target = Some(rt);
            self.width = w;
            self.height = h;
        }
        self.target.clone()
    }
}

impl Default for WorldSurface {
    fn default() -> Self {
        Self::new()
    }
}

/// Computes stack-allocated hull vertices for all 5 playable ship archetypes (zero heap allocation).
#[inline]
fn ship_hull_vertices(ship_id: u32, p: Vec2, aim_angle: f32) -> ([Vec2; 7], usize) {
    let fwd = Vec2::from_angle(aim_angle);
    let right_v = vec2(-fwd.y, fwd.x);
    match ship_id {
        1 => (
            [
                p + fwd * 24.0,
                p - fwd * 4.0 + right_v * 16.0,
                p - fwd * 15.0 + right_v * 7.0,
                p - fwd * 8.0,
                p - fwd * 15.0 - right_v * 7.0,
                p - fwd * 4.0 - right_v * 16.0,
                Vec2::ZERO,
            ],
            6,
        ),
        2 => (
            [
                p + fwd * 19.0 + right_v * 6.0,
                p + fwd * 6.0 + right_v * 18.0,
                p - fwd * 15.0 + right_v * 14.0,
                p - fwd * 18.0,
                p - fwd * 15.0 - right_v * 14.0,
                p + fwd * 6.0 - right_v * 18.0,
                p + fwd * 19.0 - right_v * 6.0,
            ],
            7,
        ),
        3 => (
            [
                p + fwd * 22.0,
                p + fwd * 4.0 + right_v * 13.0,
                p - fwd * 17.0 + right_v * 15.0,
                p - fwd * 6.0,
                p - fwd * 17.0 - right_v * 15.0,
                p + fwd * 4.0 - right_v * 13.0,
                Vec2::ZERO,
            ],
            6,
        ),
        4 => (
            // AEGIS BASTION: hexagonal heavy shield prow
            [
                p + fwd * 22.0,
                p + fwd * 10.0 + right_v * 17.0,
                p - fwd * 10.0 + right_v * 17.0,
                p - fwd * 17.0 + right_v * 7.0,
                p - fwd * 17.0 - right_v * 7.0,
                p - fwd * 10.0 - right_v * 17.0,
                p + fwd * 10.0 - right_v * 17.0,
            ],
            7,
        ),
        _ => (
            [
                p + fwd * 20.0,
                p + Vec2::from_angle(aim_angle + 2.4) * 15.0,
                p - fwd * 7.0,
                p + Vec2::from_angle(aim_angle - 2.4) * 15.0,
                Vec2::ZERO,
                Vec2::ZERO,
                Vec2::ZERO,
            ],
            4,
        ),
    }
}

/// Fast circle-vs-camera-AABB intersection check for culling large landmark rings.
#[inline]
fn ring_intersects_view(radius: f32, cam_rect: Rect) -> bool {
    let cx = (0.0_f32).clamp(cam_rect.x, cam_rect.x + cam_rect.w);
    let cy = (0.0_f32).clamp(cam_rect.y, cam_rect.y + cam_rect.h);
    let min_d2 = cx * cx + cy * cy;
    let fx = cam_rect.x.abs().max((cam_rect.x + cam_rect.w).abs());
    let fy = cam_rect.y.abs().max((cam_rect.y + cam_rect.h).abs());
    let max_d2 = fx * fx + fy * fy;
    let r_pad = radius + 24.0;
    let r_inner = (radius - 24.0).max(0.0);
    min_d2 <= r_pad * r_pad && max_d2 >= r_inner * r_inner
}

pub fn render_world(game: &Game, vp: Viewport) {
    render_world_ex(game, vp, None);
}

pub fn render_world_ex(game: &Game, vp: Viewport, surface: Option<&mut WorldSurface>) {
    let vw = vp.vw;
    let vh = vp.vh;
    let shake = game.effects.shake;
    let (sx, sy) = if shake > 0.0 {
        // Deterministic-free fast visual jitter derived from frame time phase
        let t = get_time() as f32;
        ((t * 73.1).sin() * shake, (t * 97.7).cos() * shake)
    } else {
        (0.0, 0.0)
    };

    let quality = game.settings.effective_quality();
    let med_fx = quality >= GraphicsQuality::Medium;
    let high_fx = quality >= GraphicsQuality::High;
    let ultra_fx = quality >= GraphicsQuality::Ultra;
    let max_fx = quality >= GraphicsQuality::Max;
    let time_now = get_time() as f32;
    let stage = game.current_stage();
    let boss_or_od = game.player.overdrive_timer > 0.0
        || game.wave_event == crate::progression::WaveEvent::Boss
        || game.endless_mode;

    let cam_rect = Rect::new(
        game.player.pos.x - vw * 0.5 + sx,
        game.player.pos.y - vh * 0.5 + sy,
        vw,
        vh,
    );

    let (active_rt, pt_gi) = if let Some(s) = surface {
        let gi = s
            .path_tracer
            .render_gi(game, vp, cam_rect, game.settings.path_tracing, time_now);
        let rt = s.ensure(vp.sw, vp.sh, game.settings.render_scale_f32());
        (rt, gi)
    } else {
        (None, None)
    };
    if let Some(ref rt) = active_rt {
        // Bind off-screen supersampled/scaled FBO in virtual screen coordinates for backdrop + starfield
        let mut screen_cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, vp.sw, vp.sh));
        screen_cam.zoom.y = -screen_cam.zoom.y;
        screen_cam.render_target = Some(rt.clone());
        set_camera(&screen_cam);
        clear_background(stage.bg_color());
    }

    // Multi-layered parallax starfield & drifting cyber data-dust tinted by Stage palette
    let star_col_far = Color::from_rgba(140, 210, 255, 95);
    let star_col_near = stage.grid_color(135);
    for (idx, star) in game.stars.iter().enumerate() {
        if !med_fx && (idx & 1) == 1 {
            continue;
        }
        let drift = if (idx & 3) == 0 { time_now * 14.0 } else { 0.0 };
        let x = ((star.pos.x - game.player.pos.x * star.depth + drift).rem_euclid(3200.0)) - 800.0;
        let y = ((star.pos.y - game.player.pos.y * star.depth).rem_euclid(3200.0)) - 800.0;
        if x >= -5.0 && x <= vw + 5.0 && y >= -5.0 && y <= vh + 5.0 {
            let col = if star.depth > 0.4 {
                star_col_near
            } else {
                star_col_far
            };
            draw_rectangle(
                x * vp.scale,
                y * vp.scale,
                star.size * vp.scale,
                star.size * vp.scale,
                col,
            );
        }
    }

    // Virtual world camera zoomed by viewport scale (bound to off-screen target when scaled)
    let vmin_x = cam_rect.x - 60.0;
    let vmax_x = cam_rect.x + vw + 60.0;
    let vmin_y = cam_rect.y - 60.0;
    let vmax_y = cam_rect.y + vh + 60.0;

    let mut cam = Camera2D::from_display_rect(cam_rect);
    cam.zoom.y = -cam.zoom.y;
    cam.render_target = active_rt.clone();
    set_camera(&cam);

    // Subtle ambient arena core reactor glow at world origin when visible
    if high_fx && ring_intersects_view(420.0, cam_rect) {
        let core_pulse = 1.0 + (time_now * 1.8).sin() * 0.08;
        draw_circle(0.0, 0.0, 260.0 * core_pulse, stage.grid_color(10));
        draw_circle(0.0, 0.0, 120.0 * core_pulse, stage.accent_color(14));
        if ultra_fx {
            draw_circle(0.0, 0.0, 390.0 * core_pulse, stage.grid_color(7));
        }
    }

    // Stage-themed Neon Cyber Grid with pulsing energy intersection nodes
    let grid = 80.0;
    let start_x = ((cam_rect.x / grid).floor() * grid).max(-ARENA_RADIUS);
    let end_x = (cam_rect.x + vw).min(ARENA_RADIUS);
    let start_y = ((cam_rect.y / grid).floor() * grid).max(-ARENA_RADIUS);
    let end_y = (cam_rect.y + vh).min(ARENA_RADIUS);
    let grid_col = stage.grid_color(24);
    let major_grid_col = stage.grid_color(44);

    let mut gx = start_x;
    while gx <= end_x {
        let is_major = ((gx / grid).round() as i32).rem_euclid(3) == 0;
        draw_line(
            gx,
            start_y,
            gx,
            end_y,
            if is_major { 1.4 } else { 0.9 },
            if is_major { major_grid_col } else { grid_col },
        );
        gx += grid;
    }
    let mut gy = start_y;
    while gy <= end_y {
        let is_major = ((gy / grid).round() as i32).rem_euclid(3) == 0;
        draw_line(
            start_x,
            gy,
            end_x,
            gy,
            if is_major { 1.4 } else { 0.9 },
            if is_major { major_grid_col } else { grid_col },
        );
        gy += grid;
    }

    // Glowing pulsing energy nodes at major grid intersections (240px spacing, high_fx only)
    if high_fx {
        let node_step = grid * 3.0;
        let nx0 = ((cam_rect.x / node_step).floor() * node_step).max(-ARENA_RADIUS);
        let ny0 = ((cam_rect.y / node_step).floor() * node_step).max(-ARENA_RADIUS);
        let pulse = 0.55 + 0.45 * (time_now * 2.6).sin();
        let node_col = stage.accent_color((pulse * 95.0) as u8);
        let mut nx = nx0;
        while nx <= end_x {
            let mut ny = ny0;
            while ny <= end_y {
                if nx * nx + ny * ny < (ARENA_RADIUS - 40.0) * (ARENA_RADIUS - 40.0) {
                    draw_rectangle(nx - 2.2, ny - 2.2, 4.4, 4.4, node_col);
                }
                ny += node_step;
            }
            nx += node_step;
        }
    }

    // Real-time GPU 2D SDF Path Tracing & Global Illumination floor composite (additive over obsidian grid)
    if let Some((ref gi_tex, ref add_mat)) = pt_gi {
        let strength = if game.settings.path_tracing == PathTracingMode::Full {
            0.76
        } else {
            0.64
        };
        gl_use_material(add_mat);
        draw_texture_ex(
            gi_tex,
            cam_rect.x,
            cam_rect.y,
            Color::new(1.0, 1.0, 1.0, strength),
            DrawTextureParams {
                dest_size: Some(vec2(cam_rect.w, cam_rect.h)),
                ..Default::default()
            },
        );
        gl_use_default_material();
    }

    // MAX Preset fallback: Dynamic Arena Grid Lighting when GPU Path Tracing is Off
    if max_fx && pt_gi.is_none() {
        let p = game.player.pos;
        let p_light = if game.player.overdrive_timer > 0.0 {
            Color::from_rgba(249, 200, 14, 24)
        } else {
            game.selected_ship().color_a(20)
        };
        draw_circle(p.x, p.y, 135.0, p_light);
        let mut p_inner = p_light;
        p_inner.a *= 1.45;
        draw_circle(p.x, p.y, 68.0, p_inner);

        for r in &game.effects.rings {
            if r.pos.x + r.radius < vmin_x
                || r.pos.x - r.radius > vmax_x
                || r.pos.y + r.radius < vmin_y
                || r.pos.y - r.radius > vmax_y
            {
                continue;
            }
            let a = (r.life / r.max_life).clamp(0.0, 1.0) * 0.14;
            let mut lc = r.color;
            lc.a = a;
            draw_circle(r.pos.x, r.pos.y, (r.radius * 1.35).min(360.0), lc);
        }

        for e in &game.enemies {
            if !e.alive || (e.kind != EnemyKind::Boss && e.kind != EnemyKind::Warden) {
                continue;
            }
            if e.pos.x + 180.0 < vmin_x
                || e.pos.x - 180.0 > vmax_x
                || e.pos.y + 180.0 < vmin_y
                || e.pos.y - 180.0 > vmax_y
            {
                continue;
            }
            let mut ec = e
                .kind
                .base_color(e.kind == EnemyKind::Boss && e.hp < e.max_hp * 0.5);
            ec.a = 0.11;
            draw_circle(e.pos.x, e.pos.y, e.radius * 3.4, ec);
        }

        let mut bullet_lights = 0_usize;
        for b in &game.bullets {
            if bullet_lights >= 24 {
                break;
            }
            if (!b.evolved && b.bounces == 0)
                || b.pos.x < vmin_x
                || b.pos.x > vmax_x
                || b.pos.y < vmin_y
                || b.pos.y > vmax_y
            {
                continue;
            }
            let lc = if b.evolved {
                Color::from_rgba(255, 90, 215, 22)
            } else {
                Color::from_rgba(90, 200, 255, 18)
            };
            draw_circle(b.pos.x, b.pos.y, 44.0, lc);
            bullet_lights += 1;
        }
    }

    // Sector landmark rings & reactive glowing energy perimeter wall (frustum-culled)
    let ring_col = stage.grid_color(38);
    if ring_intersects_view(950.0, cam_rect) {
        draw_circle_lines(0.0, 0.0, 950.0, 1.6, ring_col);
    }
    if ring_intersects_view(1900.0, cam_rect) {
        draw_circle_lines(0.0, 0.0, 1900.0, 1.6, ring_col);
    }
    if ring_intersects_view(ARENA_RADIUS, cam_rect) {
        let wall_pulse = if boss_or_od {
            0.65 + 0.35 * (time_now * 6.0).sin()
        } else {
            0.85
        };
        let wall_col = if game.player.overdrive_timer > 0.0 {
            Color::from_rgba(249, 200, 14, (wall_pulse * 255.0) as u8)
        } else {
            stage.wall_color((wall_pulse * 255.0) as u8)
        };
        if high_fx {
            let mut outer = wall_col;
            outer.a = 0.25 * wall_pulse;
            draw_circle_lines(0.0, 0.0, ARENA_RADIUS, 18.0, outer);
            draw_poly_lines(
                0.0,
                0.0,
                24,
                ARENA_RADIUS - 14.0,
                (time_now * 4.0) % 360.0,
                2.0,
                stage.grid_color(60),
            );
        }
        draw_circle_lines(0.0, 0.0, ARENA_RADIUS, 3.0, wall_col);
    }

    // Overload Beacon capture zone
    if game.beacon.active {
        let b = game.beacon;
        if b.pos.x + b.radius >= vmin_x
            && b.pos.x - b.radius <= vmax_x
            && b.pos.y + b.radius >= vmin_y
            && b.pos.y - b.radius <= vmax_y
        {
            let gold = Color::from_rgba(249, 200, 14, 255);
            draw_circle(
                b.pos.x,
                b.pos.y,
                b.radius,
                Color::from_rgba(249, 200, 14, 22),
            );
            draw_circle_lines(
                b.pos.x,
                b.pos.y,
                b.radius,
                2.0,
                Color::from_rgba(249, 200, 14, 150),
            );
            let prog = (b.progress / b.duration).clamp(0.0, 1.0);
            if prog > 0.0 {
                let segs = 28;
                let max_a = prog * std::f32::consts::TAU;
                let start_a = -std::f32::consts::FRAC_PI_2;
                let r_arc = b.radius - 4.0;
                for seg in 0..segs {
                    let a0 = start_a + (seg as f32 / segs as f32) * max_a;
                    let a1 = start_a + ((seg + 1) as f32 / segs as f32) * max_a;
                    let p0 = b.pos + Vec2::from_angle(a0) * r_arc;
                    let p1 = b.pos + Vec2::from_angle(a1) * r_arc;
                    draw_line(p0.x, p0.y, p1.x, p1.y, 4.5, gold);
                }
            }
            draw_poly_lines(
                b.pos.x,
                b.pos.y,
                4,
                16.0,
                (b.ttl * 2.2).to_degrees(),
                2.5,
                gold,
            );
            draw_centered_text("PRZEKAZNIK", b.pos.x, b.pos.y - b.radius - 8.0, 14.0, gold);
        }
    }

    // Orbital Hazard Strike telegraphs
    for h in &game.hazards {
        if h.pos.x + h.radius < vmin_x
            || h.pos.x - h.radius > vmax_x
            || h.pos.y + h.radius < vmin_y
            || h.pos.y - h.radius > vmax_y
        {
            continue;
        }
        let p = 1.0 - (h.timer / h.max_timer).clamp(0.0, 1.0);
        let fill_a = ((0.07 + p * 0.14) * 255.0) as u8;
        draw_circle(
            h.pos.x,
            h.pos.y,
            h.radius,
            Color::from_rgba(255, 58, 92, fill_a),
        );
        draw_circle_lines(
            h.pos.x,
            h.pos.y,
            h.radius,
            2.0,
            Color::from_rgba(255, 58, 92, 200),
        );
        draw_circle_lines(
            h.pos.x,
            h.pos.y,
            (h.radius * p).max(2.0),
            2.5,
            Color::from_rgba(255, 58, 92, 245),
        );
        let cross = Color::from_rgba(255, 255, 255, 190);
        draw_line(h.pos.x - 10.0, h.pos.y, h.pos.x + 10.0, h.pos.y, 1.5, cross);
        draw_line(h.pos.x, h.pos.y - 10.0, h.pos.x, h.pos.y + 10.0, 1.5, cross);
    }

    // Expanding rings & dual-band neon shockwaves
    for r in &game.effects.rings {
        if r.pos.x + r.radius < vmin_x
            || r.pos.x - r.radius > vmax_x
            || r.pos.y + r.radius < vmin_y
            || r.pos.y - r.radius > vmax_y
        {
            continue;
        }
        let alpha = (r.life / r.max_life).clamp(0.0, 1.0);
        let mut c = r.color;
        if r.shockwave {
            if high_fx {
                let mut bloom = c;
                bloom.a = alpha * 0.32;
                draw_circle_lines(r.pos.x, r.pos.y, r.radius, 9.0, bloom);
            }
            c.a = alpha;
            draw_circle_lines(r.pos.x, r.pos.y, r.radius, 3.2, c);
            if r.radius > 16.0 {
                let mut inner = WHITE;
                inner.a = alpha * 0.65;
                draw_circle_lines(r.pos.x, r.pos.y, r.radius * 0.80, 1.6, inner);
            }
        } else {
            c.a = alpha;
            draw_circle_lines(r.pos.x, r.pos.y, r.radius, 2.8, c);
        }
    }

    // MAX Preset: Smooth connected volumetric neon ribbon trail behind player ship
    if max_fx && game.effects.ribbon_len >= 2 {
        let len = game.effects.ribbon_len;
        let base_c = if game.player.overdrive_timer > 0.0 {
            Color::from_rgba(249, 200, 14, 255)
        } else {
            game.selected_ship().color()
        };
        for i in 1..len {
            let t = i as f32 / (len - 1).max(1) as f32;
            let p0 = game.effects.ribbon[i - 1];
            let p1 = game.effects.ribbon[i];
            if p0.distance_squared(p1) > 220.0 * 220.0 {
                continue;
            }
            let mut halo = base_c;
            halo.a = t * 0.22;
            draw_line(p0.x, p0.y, p1.x, p1.y, 2.0 + t * 13.0, halo);
            let mut core = base_c;
            core.a = t * 0.55;
            draw_line(p0.x, p0.y, p1.x, p1.y, 1.0 + t * 4.5, core);
        }
    }

    // Player motion afterimage & Dash ghost trails
    for ghost in &game.effects.ghosts {
        if ghost.pos.x < vmin_x
            || ghost.pos.x > vmax_x
            || ghost.pos.y < vmin_y
            || ghost.pos.y > vmax_y
        {
            continue;
        }
        let alpha =
            (ghost.life / ghost.max_life).clamp(0.0, 1.0) * if ghost.is_dash { 0.58 } else { 0.24 };
        let mut gc = ghost.color;
        gc.a = alpha;
        let (pts, n_pts) = ship_hull_vertices(ghost.ship_id, ghost.pos, ghost.angle);
        for i in 0..n_pts {
            let a = pts[i];
            let b = pts[(i + 1) % n_pts];
            draw_line(
                a.x,
                a.y,
                b.x,
                b.y,
                if ghost.is_dash { 2.6 } else { 1.5 },
                gc,
            );
        }
    }

    // XP & Shard gems (culled; hoisted colors; MAX volumetric halos)
    let shard_col = Color::from_rgba(249, 200, 14, 255);
    let shard_halo = Color::from_rgba(249, 200, 14, 42);
    let xp_col = Color::from_rgba(5, 217, 232, 255);
    let xp_halo = Color::from_rgba(5, 217, 232, 34);
    for g in &game.gems {
        if g.pos.x < vmin_x || g.pos.x > vmax_x || g.pos.y < vmin_y || g.pos.y > vmax_y {
            continue;
        }
        if g.shard > 0 {
            if max_fx {
                draw_circle(g.pos.x, g.pos.y, 12.5, shard_halo);
            }
            draw_circle(g.pos.x, g.pos.y, 5.5, shard_col);
        } else {
            if max_fx {
                draw_circle(g.pos.x, g.pos.y, 8.5, xp_halo);
            }
            draw_circle(g.pos.x, g.pos.y, 3.5, xp_col);
        }
    }

    // Player bullets (culled; respects GraphicsQuality; distinct visuals for AEGIS ricochet & Hyper-Plasma)
    let std_glow = Color::from_rgba(5, 217, 232, 85);
    let evo_glow = Color::from_rgba(249, 200, 14, 120);
    let evo_core = Color::from_rgba(255, 90, 215, 255);
    let rail_glow = Color::from_rgba(90, 200, 255, 110);
    let max_std_halo = Color::from_rgba(5, 217, 232, 34);
    let max_evo_halo = Color::from_rgba(249, 200, 14, 48);
    let max_rail_halo = Color::from_rgba(90, 200, 255, 44);
    for b in &game.bullets {
        if b.pos.x < vmin_x || b.pos.x > vmax_x || b.pos.y < vmin_y || b.pos.y > vmax_y {
            continue;
        }
        let tail_mult = if max_fx {
            if b.evolved {
                0.048
            } else {
                0.036
            }
        } else if b.evolved {
            0.036
        } else {
            0.028
        };
        let tail = b.pos - b.vel * tail_mult;
        if b.evolved {
            if max_fx {
                draw_line(b.pos.x, b.pos.y, tail.x, tail.y, 16.0, max_evo_halo);
            }
            if high_fx {
                draw_line(b.pos.x, b.pos.y, tail.x, tail.y, 10.0, evo_glow);
            }
            draw_line(b.pos.x, b.pos.y, tail.x, tail.y, 4.0, evo_core);
            draw_line(b.pos.x, b.pos.y, tail.x, tail.y, 1.8, WHITE);
        } else if b.bounces > 0 {
            if max_fx {
                draw_line(b.pos.x, b.pos.y, tail.x, tail.y, 14.0, max_rail_halo);
            }
            if high_fx {
                draw_line(b.pos.x, b.pos.y, tail.x, tail.y, 8.0, rail_glow);
            }
            draw_line(b.pos.x, b.pos.y, tail.x, tail.y, 3.0, WHITE);
        } else {
            if max_fx {
                draw_line(b.pos.x, b.pos.y, tail.x, tail.y, 12.0, max_std_halo);
            }
            if high_fx {
                draw_line(b.pos.x, b.pos.y, tail.x, tail.y, 7.0, std_glow);
            }
            draw_line(b.pos.x, b.pos.y, tail.x, tail.y, 2.5, WHITE);
        }
    }

    // Tesla lightning arcs (frustum-culled)
    let arc_col = Color::from_rgba(125, 249, 255, 255);
    for (idx, a) in game.effects.arcs.iter().enumerate() {
        let min_x = a.a.x.min(a.b.x);
        let max_x = a.a.x.max(a.b.x);
        let min_y = a.a.y.min(a.b.y);
        let max_y = a.a.y.max(a.b.y);
        if max_x < vmin_x || min_x > vmax_x || max_y < vmin_y || min_y > vmax_y {
            continue;
        }
        let phase = time_now * 60.0 + idx as f32 * 3.1;
        let mid = (a.a + a.b) * 0.5 + vec2(phase.sin() * 10.0, (phase * 1.37).cos() * 10.0);
        draw_line(a.a.x, a.a.y, mid.x, mid.y, 2.5, arc_col);
        draw_line(mid.x, mid.y, a.b.x, a.b.y, 2.5, arc_col);
    }

    // Enemy bullets (culled; respects high_particles to reduce overdraw on low mode)
    let eb_glow = Color::from_rgba(255, 58, 92, 76);
    let eb_core = Color::from_rgba(255, 58, 92, 255);
    for eb in &game.e_bullets {
        if eb.pos.x < vmin_x || eb.pos.x > vmax_x || eb.pos.y < vmin_y || eb.pos.y > vmax_y {
            continue;
        }
        if high_fx {
            draw_circle(eb.pos.x, eb.pos.y, eb.radius * 1.9, eb_glow);
        }
        draw_circle(eb.pos.x, eb.pos.y, eb.radius, eb_core);
        draw_circle(eb.pos.x, eb.pos.y, eb.radius * 0.45, WHITE);
    }

    // Enemies (8 archetypes including Warden shield-carrier)
    let warden_aura_col = Color::from_rgba(0, 235, 195, 58);
    let warden_ring_col = Color::from_rgba(0, 235, 195, 165);
    let elite_ring_col = Color::from_rgba(255, 255, 255, 165);
    let hp_bg_col = Color::from_rgba(255, 255, 255, 50);
    for (idx, e) in game.enemies.iter().enumerate() {
        if !e.alive {
            continue;
        }
        let cull_pad = if e.kind == EnemyKind::Warden {
            WARDEN_AURA_RADIUS + 20.0
        } else {
            e.radius + 20.0
        };
        if e.pos.x + cull_pad < vmin_x
            || e.pos.x - cull_pad > vmax_x
            || e.pos.y + cull_pad < vmin_y
            || e.pos.y - cull_pad > vmax_y
        {
            continue;
        }

        if e.kind == EnemyKind::Sniper && e.shoot_cd > 0.0 && e.shoot_cd < 0.45 {
            let la = ((0.35 + (0.45 - e.shoot_cd) * 1.4).clamp(0.0, 1.0) * 255.0) as u8;
            draw_line(
                e.pos.x,
                e.pos.y,
                game.player.pos.x,
                game.player.pos.y,
                1.5,
                Color::from_rgba(255, 58, 92, la),
            );
        }
        if e.kind == EnemyKind::Vortex {
            let vr = 44.0 + (e.timer * 5.0).sin() * 6.0;
            draw_circle_lines(
                e.pos.x,
                e.pos.y,
                vr,
                1.5,
                Color::from_rgba(125, 110, 255, 72),
            );
        }
        if e.kind == EnemyKind::Warden {
            let pulse = (e.timer * 3.2).sin() * 5.0;
            if high_fx {
                draw_circle(
                    e.pos.x,
                    e.pos.y,
                    WARDEN_AURA_RADIUS + pulse,
                    Color::from_rgba(0, 235, 195, 16),
                );
            }
            draw_circle_lines(
                e.pos.x,
                e.pos.y,
                WARDEN_AURA_RADIUS + pulse,
                1.6,
                warden_aura_col,
            );
            draw_poly_lines(
                e.pos.x,
                e.pos.y,
                4,
                e.radius * 0.55,
                (-e.angle * 1.8).to_degrees(),
                1.8,
                warden_ring_col,
            );
        }

        let enraged_boss = e.kind == EnemyKind::Boss && e.hp < e.max_hp * 0.5;
        let base_col = if e.flash > 0.0 {
            WHITE
        } else {
            e.kind.base_color(enraged_boss)
        };
        if e.elite {
            draw_circle_lines(e.pos.x, e.pos.y, e.radius + 5.0, 1.5, elite_ring_col);
        }
        if idx < game.enemy_shielded.len() && game.enemy_shielded[idx] {
            draw_circle_lines(e.pos.x, e.pos.y, e.radius + 4.0, 1.6, warden_ring_col);
        }
        let draw_r = if e.flash > 0.0 {
            e.radius * 1.12
        } else {
            e.radius
        };
        let deg = e.angle.to_degrees();
        let sides = e.kind.polygon_sides();
        // Solid dark obsidian inner silhouette + glowing reactor core for crisp figure-ground contrast
        draw_poly(
            e.pos.x,
            e.pos.y,
            sides,
            draw_r * 0.92,
            deg,
            Color::from_rgba(8, 12, 24, 215),
        );
        if high_fx || e.kind == EnemyKind::Boss || e.kind == EnemyKind::Warden {
            let mut glow_col = base_col;
            glow_col.a = 0.28;
            draw_poly_lines(e.pos.x, e.pos.y, sides, draw_r, deg, 7.0, glow_col);
        }
        draw_poly_lines(e.pos.x, e.pos.y, sides, draw_r, deg, 2.2, base_col);
        if max_fx {
            let mut halo = base_col;
            halo.a = 0.16;
            draw_circle(e.pos.x, e.pos.y, draw_r * 1.45, halo);
        }
        draw_circle(e.pos.x, e.pos.y, (draw_r * 0.26).clamp(2.2, 8.0), base_col);

        if (e.kind == EnemyKind::Tank
            || e.kind == EnemyKind::Boss
            || e.kind == EnemyKind::Vortex
            || e.kind == EnemyKind::Warden
            || e.elite)
            && e.hp < e.max_hp
        {
            let ratio = (e.hp / e.max_hp).clamp(0.0, 1.0);
            if e.kind == EnemyKind::Boss || e.kind == EnemyKind::Warden || e.elite {
                // Crisp radial HP arc around high-priority units
                let segs = 12;
                let arc_r = e.radius + 9.0;
                let start_a = -std::f32::consts::FRAC_PI_2;
                let span = ratio * std::f32::consts::TAU;
                for s_i in 0..segs {
                    let a0 = start_a + (s_i as f32 / segs as f32) * span;
                    let a1 = start_a + ((s_i + 1) as f32 / segs as f32) * span;
                    let p0 = e.pos + Vec2::from_angle(a0) * arc_r;
                    let p1 = e.pos + Vec2::from_angle(a1) * arc_r;
                    draw_line(p0.x, p0.y, p1.x, p1.y, 2.4, base_col);
                }
            } else {
                let bw = e.radius * 2.0;
                draw_rectangle(
                    e.pos.x - e.radius,
                    e.pos.y - e.radius - 10.0,
                    bw,
                    4.0,
                    hp_bg_col,
                );
                draw_rectangle(
                    e.pos.x - e.radius,
                    e.pos.y - e.radius - 10.0,
                    bw * ratio,
                    4.0,
                    base_col,
                );
            }
        }
    }

    // Orbital saws (+ BURZA ORBITALNA evolution ring lightning)
    if game.player.orbit_count > 0 {
        let storm_evo = game.player.has_evolution(EVO_ORBITAL_STORM);
        let col = if storm_evo {
            Color::from_rgba(125, 249, 255, 255)
        } else {
            Color::from_rgba(5, 255, 161, 255)
        };
        let blade_r = if storm_evo { 10.5 } else { 8.5 };
        let cnt = game.player.orbit_count;
        let mut prev_pos: Option<Vec2> = None;
        let mut first_pos: Option<Vec2> = None;
        for i in 0..cnt {
            let a = game.player.orbit_angle + (i as f32 * std::f32::consts::TAU) / cnt as f32;
            let bpos = game.player.pos + Vec2::from_angle(a) * 74.0;
            if storm_evo {
                if let Some(prev) = prev_pos {
                    draw_line(
                        prev.x,
                        prev.y,
                        bpos.x,
                        bpos.y,
                        1.6,
                        Color::from_rgba(184, 41, 234, 150),
                    );
                } else {
                    first_pos = Some(bpos);
                }
                prev_pos = Some(bpos);
            }
            draw_circle_lines(bpos.x, bpos.y, blade_r, 2.5, col);
        }
        if storm_evo && cnt > 2 {
            if let (Some(first), Some(last)) = (first_pos, prev_pos) {
                draw_line(
                    last.x,
                    last.y,
                    first.x,
                    first.y,
                    1.6,
                    Color::from_rgba(184, 41, 234, 150),
                );
            }
        }
    }

    // Phantom Wraith Plasma Mines
    for m in &game.mines {
        if m.pos.x + 28.0 < vmin_x
            || m.pos.x - 28.0 > vmax_x
            || m.pos.y + 28.0 < vmin_y
            || m.pos.y - 28.0 > vmax_y
        {
            continue;
        }
        let pulse = 18.0 + (m.life * 8.0).sin() * 3.0;
        draw_circle_lines(
            m.pos.x,
            m.pos.y,
            pulse,
            1.5,
            Color::from_rgba(184, 41, 234, 110),
        );
        draw_poly_lines(
            m.pos.x,
            m.pos.y,
            6,
            9.0,
            (m.life * 2.5).to_degrees(),
            2.2,
            Color::from_rgba(184, 41, 234, 255),
        );
        draw_circle(m.pos.x, m.pos.y, 3.5, Color::from_rgba(255, 42, 109, 255));
    }

    // Player ship (stack-allocated hull geometry)
    let p = game.player.pos;
    let ship = game.selected_ship();
    if game.player.has_evolution(EVO_EMP_SINGULARITY) {
        let pulse = 31.0 + (time_now * 4.5).sin() * 3.0;
        draw_circle_lines(p.x, p.y, pulse, 1.6, Color::from_rgba(249, 200, 14, 105));
    }
    if game.player.max_shield > 0.0 && game.player.shield > 0.5 {
        let sa = ((0.28 + 0.42 * (game.player.shield / game.player.max_shield)).clamp(0.0, 1.0)
            * 255.0) as u8;
        let shield_r = if ship.id == 4 { 27.5 } else { 25.0 };
        draw_circle_lines(p.x, p.y, shield_r, 2.2, Color::from_rgba(125, 249, 255, sa));
        if ship.id == 4 {
            draw_poly_lines(
                p.x,
                p.y,
                6,
                shield_r + 2.5,
                (time_now * 28.0) % 360.0,
                1.4,
                Color::from_rgba(90, 200, 255, sa / 2),
            );
        }
    }
    let ship_col = if game.player.dash_timer > 0.0 {
        WHITE
    } else if game.player.overdrive_timer > 0.0 {
        Color::from_rgba(249, 200, 14, 255)
    } else {
        ship.color()
    };
    let glow = if game.player.overdrive_timer > 0.0 {
        Color::from_rgba(249, 200, 14, 115)
    } else {
        ship.color_a(85)
    };
    let (pts, n_pts) = ship_hull_vertices(ship.id, p, game.player.aim_angle);
    // Animated engine thruster plume scaled by velocity / Overdrive
    let fwd = Vec2::from_angle(game.player.aim_angle);
    let right_v = vec2(-fwd.y, fwd.x);
    let thrust_ratio = (game.player.vel.length() / 260.0).clamp(0.25, 1.4);
    let flicker = 0.8 + 0.25 * (time_now * 42.0).sin();
    let plume_len = (14.0 + thrust_ratio * 12.0) * flicker;
    let plume_col = if game.player.overdrive_timer > 0.0 {
        Color::from_rgba(249, 200, 14, 210)
    } else {
        ship.color_a(185)
    };
    let nozzle_a = p - fwd * 12.0 + right_v * 4.5;
    let nozzle_b = p - fwd * 12.0 - right_v * 4.5;
    let tip = p - fwd * (12.0 + plume_len);
    draw_triangle(nozzle_a, nozzle_b, tip, plume_col);
    draw_triangle(
        p - fwd * 11.0 + right_v * 2.2,
        p - fwd * 11.0 - right_v * 2.2,
        p - fwd * (11.0 + plume_len * 0.55),
        WHITE,
    );

    // Multi-part filled dark obsidian chassis + volumetric MAX halos + glowing neon hull trim
    if max_fx {
        let mut h1 = ship_col;
        h1.a = 0.11;
        draw_circle(p.x, p.y, 48.0, h1);
        let mut h2 = ship_col;
        h2.a = 0.18;
        draw_circle(p.x, p.y, 28.0, h2);
        let mut exh = plume_col;
        exh.a = 0.24;
        draw_circle(tip.x, tip.y, 18.0, exh);
    }
    let hull_fill = Color::from_rgba(8, 14, 28, 235);
    for i in 0..n_pts {
        draw_triangle(p, pts[i], pts[(i + 1) % n_pts], hull_fill);
    }
    for i in 0..n_pts {
        let a = pts[i];
        let b = pts[(i + 1) % n_pts];
        if ultra_fx {
            let mut ultra_glow = glow;
            ultra_glow.a *= 0.45;
            draw_line(a.x, a.y, b.x, b.y, 13.0, ultra_glow);
        }
        if med_fx {
            draw_line(a.x, a.y, b.x, b.y, 7.5, glow);
        }
        draw_line(a.x, a.y, b.x, b.y, 2.5, ship_col);
    }
    draw_circle(p.x + fwd.x * 4.0, p.y + fwd.y * 4.0, 3.2, WHITE);
    draw_circle_lines(p.x + fwd.x * 4.0, p.y + fwd.y * 4.0, 5.2, 1.4, ship_col);

    // Off-screen Overload Beacon indicator
    if game.beacon.active {
        let bdiff = game.beacon.pos - p;
        if bdiff.x.abs() > vw * 0.44 || bdiff.y.abs() > vh * 0.44 {
            let ind = p + bdiff.normalize() * 56.0;
            let deg = bdiff.y.atan2(bdiff.x).to_degrees();
            draw_poly_lines(
                ind.x,
                ind.y,
                4,
                6.5,
                deg,
                2.2,
                Color::from_rgba(249, 200, 14, 255),
            );
        }
    }

    // Off-screen enemy radar dots (fast inv_len normalization)
    let boss_dot_col = Color::from_rgba(184, 41, 234, 255);
    let warden_dot_col = Color::from_rgba(0, 235, 195, 230);
    let std_dot_col = Color::from_rgba(255, 42, 109, 170);
    for (idx, e) in game.enemies.iter().enumerate() {
        if !e.alive {
            continue;
        }
        if e.kind != EnemyKind::Boss && e.kind != EnemyKind::Warden && !e.elite && (idx & 3) != 0 {
            continue;
        }
        let diff = e.pos - p;
        if diff.x.abs() > vw * 0.48 || diff.y.abs() > vh * 0.48 {
            let d2 = diff.length_squared();
            if d2 > 1.0 {
                let ind = p + (diff / d2.sqrt()) * 46.0;
                let (c, r) = if e.kind == EnemyKind::Boss {
                    (boss_dot_col, 4.5)
                } else if e.kind == EnemyKind::Warden {
                    (warden_dot_col, 3.8)
                } else if e.elite {
                    (WHITE, 3.5)
                } else {
                    (std_dot_col, 2.5)
                };
                draw_circle(ind.x, ind.y, r, c);
            }
        }
    }

    // Particles
    for pt in &game.effects.particles {
        if pt.pos.x < vmin_x || pt.pos.x > vmax_x || pt.pos.y < vmin_y || pt.pos.y > vmax_y {
            continue;
        }
        let mut c = pt.color;
        c.a = (pt.life / pt.max_life).clamp(0.0, 1.0);
        draw_rectangle(
            pt.pos.x - pt.size * 0.5,
            pt.pos.y - pt.size * 0.5,
            pt.size,
            pt.size,
            c,
        );
    }

    // Subtle secondary volumetric GI bounce sheen over hulls & particles when Path Tracing is active
    if let Some((ref gi_tex, ref add_mat)) = pt_gi {
        let bounce_alpha = if game.settings.path_tracing == PathTracingMode::Full {
            0.10
        } else {
            0.07
        };
        gl_use_material(add_mat);
        draw_texture_ex(
            gi_tex,
            cam_rect.x,
            cam_rect.y,
            Color::new(1.0, 1.0, 1.0, bounce_alpha),
            DrawTextureParams {
                dest_size: Some(vec2(cam_rect.w, cam_rect.h)),
                ..Default::default()
            },
        );
        gl_use_default_material();
    }

    set_default_camera();

    // If world was rendered to a scaled/supersampled render target, blit cleanly to full viewport.
    if let Some(ref rt) = active_rt {
        draw_texture_ex(
            &rt.texture,
            0.0,
            0.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(vp.sw, vp.sh)),
                ..Default::default()
            },
        );
    }

    // MAX Preset: Cyberpunk Post-Processing Overlay (edge vignette, subtle scanlines, chromatic edge flash)
    if max_fx {
        let s = vp.scale;
        // 1. Crisp procedural multi-step edge vignette framing
        let vig_t = (26.0 * s).min(vp.sh * 0.12);
        let vig_outer = Color::from_rgba(2, 4, 10, 92);
        let vig_inner = Color::from_rgba(2, 4, 10, 40);
        draw_rectangle(0.0, 0.0, vp.sw, vig_t, vig_outer);
        draw_rectangle(0.0, vp.sh - vig_t, vp.sw, vig_t, vig_outer);
        draw_rectangle(0.0, vig_t, vig_t, vp.sh - vig_t * 2.0, vig_outer);
        draw_rectangle(vp.sw - vig_t, vig_t, vig_t, vp.sh - vig_t * 2.0, vig_outer);
        draw_rectangle_lines(
            vig_t,
            vig_t,
            (vp.sw - vig_t * 2.0).max(1.0),
            (vp.sh - vig_t * 2.0).max(1.0),
            vig_t * 0.75,
            vig_inner,
        );

        // 2. Subtle horizontal cyberpunk scanlines
        let scan_step = (4.0 * s).max(3.0);
        let scan_col = Color::from_rgba(0, 0, 0, 20);
        let mut sy_line = 0.0_f32;
        while sy_line < vp.sh {
            draw_rectangle(0.0, sy_line, vp.sw, 1.0, scan_col);
            sy_line += scan_step;
        }

        // 3. Reactive chromatic aberration / shockwave edge flash (EMP, Overdrive, Boss spawn)
        let od_pulse = if game.player.overdrive_timer > 0.0 {
            0.22 + 0.10 * (time_now * 7.5).sin()
        } else {
            0.0
        };
        let chroma = game.effects.chroma_flash.max(od_pulse);
        if chroma > 0.02 {
            let ca = (chroma * 125.0).clamp(0.0, 140.0) as u8;
            let band = (6.0 + chroma * 10.0) * s;
            let cyan_edge = Color::from_rgba(5, 217, 232, ca);
            let mag_edge = Color::from_rgba(255, 42, 109, ca);
            draw_rectangle(0.0, 0.0, band, vp.sh, cyan_edge);
            draw_rectangle(vp.sw - band, 0.0, band, vp.sh, mag_edge);
            draw_rectangle(
                band,
                0.0,
                (vp.sw - band * 2.0).max(0.0),
                band * 0.55,
                cyan_edge,
            );
            draw_rectangle(
                band,
                vp.sh - band * 0.55,
                (vp.sw - band * 2.0).max(0.0),
                band * 0.55,
                mag_edge,
            );
        }
    }

    // Floating damage & +XP / +SHARD popups rendered at native high-DPI ui_scale
    let s = vp.scale;
    for t in &game.effects.texts {
        if t.pos.x < vmin_x || t.pos.x > vmax_x || t.pos.y < vmin_y || t.pos.y > vmax_y {
            continue;
        }
        let scr_x = (t.pos.x - cam_rect.x) * s;
        let scr_y = (t.pos.y - cam_rect.y) * s;
        let alpha = (t.life * 2.0).clamp(0.0, 1.0);
        let mut c = t.color;
        c.a = alpha;
        let f_sz = 15.5 * s;
        let shadow = Color::from_rgba(4, 6, 11, (alpha * 210.0) as u8);
        draw_centered_text(
            t.val.as_str(),
            scr_x + 1.2 * s,
            scr_y + 1.2 * s,
            f_sz,
            shadow,
        );
        draw_centered_text(t.val.as_str(), scr_x, scr_y, f_sz, c);
    }
}
