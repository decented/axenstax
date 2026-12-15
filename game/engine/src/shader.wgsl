// Axe'n'Stax — Chunk shader with texture array sampling.
//
// Bind group 0: camera uniform (view_proj, camera_pos, sun_dir).
// Bind group 1: block texture array + sampler.

struct CameraUniform {
    view_proj: mat4x4<f32>,
    // xyz = eye; w = view flag bits as a whole number (VIEW_*, `camera::view_flags`).
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,       // xyz = sun or moon light, w = brightness including lightning
    // Spec 39 — distance fog derived from the live render distance (fixes the
    // pop-in bug). xy = terrain fog (start, end); zw = water fog (start, end).
    // Fog "off" pushes all four very far so nothing fades.
    fog: vec4<f32>,
    // x = user brightness control; yzw = live sky horizon RGB.
    params: vec4<f32>,
    // Particle billboarding (2026-07-05): the camera's world-space right/up
    // (xyz). The spare w components carry solar X and signed sky clarity.
    cam_right: vec4<f32>,
    cam_up: vec4<f32>,
    // Living-world bloom (spec 2026-11-08 §2). bloom_origin: xy = world x/z of
    // the grid's min corner, z = cell size (0 = grid off, so nothing is graded
    // and nothing sways), w = shader clock in seconds. bloom_grid: 16 x 16
    // region levels, row-major in z then x, four to a vec4.
    bloom_origin: vec4<f32>,
    bloom_grid: array<vec4<f32>, 64>,
    // Carried light (off-hand plan slice 4, Spec 03 §4.7a). carried[0].x = how many
    // lights (0..8), yzw are oak, birch and dark oak phases. carried[1..=8] =
    // (world x, y, z, level 0..15), nearest the camera first. All zero on the
    // viewmodel pass (its world_pos is view space and the hand is lit on the CPU).
    carried: array<vec4<f32>, 9>,
};

@group(0) @binding(0)
var<uniform> camera: CameraUniform;

// User brightness/gamma control (graphics-menu slider). Applies `pow(c, 1/x)`
// to a lit surface colour: x = 1.0 is neutral, x > 1 brightens (lifts shadows
// like a gamma slider), x < 1 darkens. x ≤ 0 (e.g. a zeroed uniform on a path
// that never set it) is treated as neutral, so brightness can never produce a
// black screen. Applied at every lit world-surface output; unlit overlays
// (crack/decal) are left alone.
fn apply_user_brightness(c: vec3<f32>) -> vec3<f32> {
    let x = camera.params.x;
    let lit = max(c, vec3<f32>(0.0));
    // Neutral (the default) and unset uniforms skip the per-fragment pow. The
    // branch is on a uniform, so it is coherent across the whole draw.
    if (abs(x - 1.0) < 0.0001 || x <= 0.001) {
        return lit;
    }
    return pow(lit, vec3<f32>(1.0 / x));
}

// ── Living-world bloom: colour grade and grass sway (spec §2) ────────────────
// CPU mirror + tests: `bloom/present.rs` (`grade`, `sample_level`, `sway_amplitude`).
fn bloom_cell(i: i32, j: i32) -> f32 {
    let k = u32(clamp(j, 0, 15) * 16 + clamp(i, 0, 15));
    return camera.bloom_grid[k >> 2u][k & 3u];
}

// The level in the camera's own cell.
fn bloom_camera_level() -> f32 {
    let g = floor((camera.camera_pos.xz - camera.bloom_origin.xy) / max(camera.bloom_origin.z, 0.0001));
    return bloom_cell(i32(g.x), i32(g.y));
}

// Bilinear level at a world x/z (cell centres are the sample points). Outside
// the grid, or with the grid off, the camera-cell level (0.6 when off).
fn bloom_level_at(xz: vec2<f32>) -> f32 {
    let cell = camera.bloom_origin.z;
    if (cell <= 0.0) {
        return 0.6;
    }
    let g = (xz - camera.bloom_origin.xy) / cell;
    if (g.x < 0.0 || g.y < 0.0 || g.x >= 16.0 || g.y >= 16.0) {
        return bloom_camera_level();
    }
    let u = g - vec2<f32>(0.5);
    let f = floor(u);
    let t = u - f;
    let i = i32(f.x);
    let j = i32(f.y);
    let a = mix(bloom_cell(i, j), bloom_cell(i + 1, j), t.x);
    let b = mix(bloom_cell(i, j + 1), bloom_cell(i + 1, j + 1), t.x);
    return mix(a, b, t.y);
}

// >= 0.45 and <= 0.75: unchanged. Below 0.45: desaturate toward luminance (15%
// saturation left at level 0) with a slight cool cast. Above 0.75: up to +15%
// saturation with a slight warm lift.
fn bloom_grade_level(c: vec3<f32>, level: f32) -> vec3<f32> {
    let lum = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    if (level < 0.45) {
        let t = clamp(1.0 - level / 0.45, 0.0, 1.0);
        let g = mix(vec3<f32>(lum), c, 1.0 - 0.85 * t);
        return max(g * mix(vec3<f32>(1.0), vec3<f32>(0.95, 0.98, 1.04), t), vec3<f32>(0.0));
    }
    if (level > 0.75) {
        let t = clamp((level - 0.75) / 0.25, 0.0, 1.0);
        let g = mix(vec3<f32>(lum), c, 1.0 + 0.15 * t);
        return max(g * mix(vec3<f32>(1.0), vec3<f32>(1.04, 1.015, 0.95), t), vec3<f32>(0.0));
    }
    return c;
}

fn bloom_grade(c: vec3<f32>, world_xz: vec2<f32>) -> vec3<f32> {
    if (camera.bloom_origin.z <= 0.0) {
        return c;
    }
    return bloom_grade_level(c, bloom_level_at(world_xz));
}

// Sky and fog horizon: graded by the level in the camera's own cell.
fn bloom_grade_camera(c: vec3<f32>) -> vec3<f32> {
    if (camera.bloom_origin.z <= 0.0) {
        return c;
    }
    return bloom_grade_level(c, bloom_camera_level());
}

// Grass sway amplitude (blocks at the plant's tip) by local level: a small
// baseline from day one (SWAY_BASE at 0.3 and below), gentle (0.035) at 0.6, a
// bit more (0.06) at 1.0, so bloom still reads as more alive.
const SWAY_BASE: f32 = 0.012;
fn bloom_sway_amplitude(level: f32) -> f32 {
    return SWAY_BASE + (0.035 - SWAY_BASE) * smoothstep(0.3, 0.6, level) + 0.025 * smoothstep(0.6, 1.0, level);
}

// The renderer supplies the live horizon colour, including weather/lightning.
// Standalone uniforms with no supplied colour retain the day/night fallback.
fn sky_horizon() -> vec3<f32> {
    let b = camera.sun_dir.w;
    let fallback = vec3<f32>(0.01 + 0.52 * b, 0.01 + 0.71 * b, 0.05 + 0.85 * b);
    let base = select(fallback, camera.params.yzw, any(camera.params.yzw != vec3<f32>(0.0)));
    return bloom_grade_camera(base);
}

// ── One light rule (Spec 03 §4.7) ────────────────────────────────────────────
// CPU twin + tests: `world_light.rs` (the drift guard there checks these
// constants). A surface has two light channels, block (torches, lava, lamps)
// and sky, each 0..1, and they light it in two different ways:
//   sky term   = sky_shade(n) * clamp(sky * sun.w, LIGHT_FLOOR, 1)
//   block term = BLOCK_LIGHT_COLOUR * min(block, 1) * face_shade(n)
//   light      = per-channel max of the two
//   colour     = torch_tone(texture) * light (torch_tone below)
// The block term has no time input: a torch lights a room the same at noon and
// midnight. (Until 2026-11-12 the channels were merged first and the merged
// value scaled by sky_shade, so torchlight dimmed with the sun.) Branch-free.
// Warm sun, cool shade (The Look, 2026-12-15): the sun leans warm and the day's
// ambient leans cool, each scaled so its luminance is what it was (the sun's
// 0.9785, the ambient's 0.2907), so noon is no brighter or darker, only form
// reads from hue as well. A low sun turns golden: its colour mixes towards
// SUN_LOW (the sun's luminance too) by 1 - smoothstep(SUN_LOW_FROM, SUN_LOW_TO,
// light y). The moon keeps the old neutral MOON_COLOUR and never turns golden.
// Revised after a blind look round read the first pick cooler: the ambient keeps
// three tenths of its first cool shift, on every face, and the sun leans further
// warm, so sunlit grass is at least 4% redder over blue than before and shade at
// most 4% bluer over red (CPU twin tests in `world_light`).
const SKY_AMBIENT_NIGHT: vec3<f32> = vec3<f32>(0.12, 0.13, 0.18);
const SKY_AMBIENT_DAY: vec3<f32> = vec3<f32>(0.2845, 0.2905, 0.3111);
const SUN_COLOUR: vec3<f32> = vec3<f32>(1.0508, 0.9773, 0.7776);
const SUN_LOW: vec3<f32> = vec3<f32>(1.2077, 0.942, 0.6642);
const SUN_LOW_FROM: f32 = 0.05;
const SUN_LOW_TO: f32 = 0.35;
const MOON_COLOUR: vec3<f32> = vec3<f32>(1.0, 0.98, 0.9);
const SUN_WEIGHT: f32 = 0.6;
const LIGHT_FLOOR: f32 = 0.08;
const BLOCK_LIGHT_COLOUR: vec3<f32> = vec3<f32>(1.0, 0.9, 0.7);
const FACE_SHADE_TOP: f32 = 1.0;
const FACE_SHADE_BOTTOM: f32 = 0.5;
const FACE_SHADE_Z: f32 = 0.8;
const FACE_SHADE_X: f32 = 0.6;
// Avatar vertices keep the skin layer in the low 16 bits of tex_layer and the
// block-light level (0..15) in bits 20..23 (their `light` is the fade alpha).
const AVATAR_LAYER_MASK: u32 = 0xFFFFu;
const AVATAR_BLOCK_SHIFT: u32 = 20u;
const AVATAR_BLOCK_MASK: u32 = 0xFu;

// The key light's colour for a light direction `l` (unit): the moon's while the
// clarity in cam_up.w carries its sign bit (`Sky::apply`; the bit, not `< 0`, so
// a night with no clarity, -0, still counts), else the sun's, golden when low.
fn key_light_colour(l: vec3<f32>) -> vec3<f32> {
    let night = (bitcast<u32>(camera.cam_up.w) >> 31u) == 1u;
    let low = 1.0 - smoothstep(SUN_LOW_FROM, SUN_LOW_TO, l.y);
    return select(mix(SUN_COLOUR, SUN_LOW, low), MOON_COLOUR, night);
}

// The sun-and-ambient shade of a face (what sky light is multiplied by).
fn sky_shade(n: vec3<f32>) -> vec3<f32> {
    let b = camera.sun_dir.w;
    let ambient = SKY_AMBIENT_NIGHT + SKY_AMBIENT_DAY * b;
    let l = normalize(camera.sun_dir.xyz);
    let ndotl = max(dot(n, l), 0.0);
    return ambient + key_light_colour(l) * b * ndotl * SUN_WEIGHT;
}

// `sky_level` is already scaled by the day's brightness (sky * sun.w).
fn sky_term(n: vec3<f32>, sky_level: f32) -> vec3<f32> {
    return sky_shade(n) * min(max(sky_level, LIGHT_FLOOR), 1.0);
}

// Minecraft's fixed face shade for block light: top 1.0, bottom 0.5, north and
// south 0.8, east and west 0.6. Other normals mix by their squared components;
// a zero normal is unshaded. Both select arms are evaluated, so the divisor is
// kept away from zero.
fn face_shade(n: vec3<f32>) -> f32 {
    let n2 = n * n;
    let len2 = n2.x + n2.y + n2.z;
    let y_shade = select(FACE_SHADE_BOTTOM, FACE_SHADE_TOP, n.y > 0.0);
    let weighted = n2.x * FACE_SHADE_X + n2.y * y_shade + n2.z * FACE_SHADE_Z;
    return select(1.0, weighted / max(len2, 0.000001), len2 > 0.000001);
}

// Carried light (CPU twin `world_light::carried_block`): the block channel of a
// surface at `p` is the max of its voxel block light and every carried light's
// level less one per block of distance (voxel light's own falloff), 0..1. No
// occlusion and no facing test: a carried light can glow faintly through a thin
// wall. Presentation only; the emissive sentinel (> 1.5) passes through the max.
const CARRIED_MAX: u32 = 8u;
const CARRIED_LEVELS: f32 = 15.0;
fn carried_block(p: vec3<f32>, block_level: f32) -> f32 {
    let count = min(u32(camera.carried[0].x), CARRIED_MAX);
    var level = block_level;
    for (var i = 0u; i < count; i = i + 1u) {
        let l = camera.carried[i + 1u];
        level = max(level, max(l.w - distance(p, l.xyz), 0.0) / CARRIED_LEVELS);
    }
    return level;
}

fn block_term(n: vec3<f32>, block_level: f32) -> vec3<f32> {
    return BLOCK_LIGHT_COLOUR * (min(block_level, 1.0) * face_shade(n));
}

// Torch tone (CPU twin `world_light::torch_tone`): where the block term outshines
// the sky's own light (no cave floor), pull the texture colour towards its
// luminance tinted amber (TORCH_AMBER, luminance 1, so brightness holds), up to
// TORCH_DESATURATE where block light is all there is, so torchlit grass and stone
// glow warm amber, not neon or milky grey. 0 with no block light, so daylight and
// unlit faces are untouched; no time input under cover.
const TORCH_DESATURATE: f32 = 0.45;
const TORCH_AMBER: vec3<f32> = vec3<f32>(1.22, 0.98, 0.64);
fn torch_tone(c: vec3<f32>, n: vec3<f32>, block_level: f32, sky_level: f32) -> vec3<f32> {
    let sky = dot(sky_shade(n), LUMA) * clamp(sky_level * camera.sun_dir.w, 0.0, 1.0);
    let block = dot(block_term(n, block_level), LUMA);
    let dominance = clamp((block - sky) / max(block, 0.0001), 0.0, 1.0);
    return mix(c, TORCH_AMBER * dot(c, LUMA), TORCH_DESATURATE * dominance);
}

// The rule for a surface carrying the two raw channels (`light` = block,
// `sky_light` = sky): what its texture colour is multiplied by.
fn world_light(n: vec3<f32>, block_level: f32, sky_level: f32) -> vec3<f32> {
    return max(sky_term(n, sky_level * camera.sun_dir.w), block_term(n, block_level));
}

struct SkyOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) ray: vec3<f32>,
    @location(1) @interpolate(flat) horizon: vec3<f32>,
    @location(2) @interpolate(flat) zenith: vec3<f32>,
    @location(3) @interpolate(flat) sun: vec3<f32>,
    // Twilight, visible disc, stars, fair-weather cloud.
    @location(4) @interpolate(flat) weights: vec4<f32>,
};

const SKY_LEAN: f32 = 0.58; // camera/sky.rs

@vertex
fn vs_sky(@builtin(vertex_index) vertex: u32) -> SkyOutput {
    var out: SkyOutput;
    let p = vec2<f32>(f32((vertex << 1u) & 2u), f32(vertex & 2u)) * 2.0 - 1.0;
    out.clip = vec4<f32>(p, 1.0, 1.0);

    // Perspective VP rows give scaled right/up and unit forward. The ray
    // is affine up to normalisation. Do the divisions only at the corners.
    let m = camera.view_proj;
    let right = vec3<f32>(m[0][0], m[1][0], m[2][0]);
    let up = vec3<f32>(m[0][1], m[1][1], m[2][1]);
    let forward = vec3<f32>(m[0][3], m[1][3], m[2][3]);
    out.ray = forward + p.x * right / max(dot(right, right), 0.0001)
                      + p.y * up / max(dot(up, up), 0.0001);

    // The identical graded colour goes into land fog. Preserve white flashes.
    let h = sky_horizon();
    out.horizon = h;
    let white = smoothstep(0.8, 0.98, min(h.r, min(h.g, h.b)));
    out.zenith = h * mix(vec3<f32>(0.35, 0.55, 0.86), vec3<f32>(1.0), white);

    // The signed solar height survives the light's hand-off at the horizon.
    let y = select(camera.sun_dir.y, -camera.sun_dir.y, camera.cam_up.w < 0.0);
    out.sun = vec3<f32>(camera.cam_right.w, y, y * SKY_LEAN);
    out.weights = vec4<f32>(1.0 - smoothstep(0.015, 0.42, abs(y)),
                            smoothstep(0.035, 0.105, abs(y)),
                            smoothstep(0.04, 0.35, -y),
                            smoothstep(-0.04, 0.17, y));
    return out;
}

// Stereographic coordinates cover the upper hemisphere without a join or a
// pole. One jittered point at most per cell. No texture, time or eye position.
fn starlight(ray: vec3<f32>, pixel: f32) -> f32 {
    let scale = (1.0 + ray.y) / 30.0;
    let uv = ray.xz / scale;
    let cell = vec2<u32>(floor(uv) + 32.0);
    var h = cell.x + cell.y * 64u;
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = (h ^ (h >> 15u)) * 0x846ca68bu;
    h = h ^ (h >> 16u);
    if ((h & 3u) != 0u) { return 0.0; }
    let offset = vec2<f32>(f32((h >> 8u) & 255u), f32((h >> 16u) & 255u));
    let p = (fract(uv) - 0.18 - offset * (0.64 / 255.0)) * scale;
    let size = f32(h >> 24u) / 255.0;
    let radius = max(0.0007 + 0.0014 * size * size, pixel * 0.56);
    let alpha = 1.0 - smoothstep(radius - pixel * 0.56, radius + pixel * 0.56, length(p));
    return alpha * (0.075 + 0.52 * size * size * size);
}

fn sky_box(p: vec2<f32>, half_size: vec2<f32>) -> f32 {
    let q = abs(p) - half_size;
    return max(q.x, q.y);
}

// Distant banks like courses of stone. Vary the height and proportions on
// the four bearings. Leave the gaps open, including at every face boundary.
fn sky_bank(ray: vec3<f32>, pixel: f32) -> f32 {
    let across = abs(ray.x) > abs(ray.z);
    let face = select(ray.xz, ray.zx, across);
    let u = face.x / face.y;
    let high = face.y > 0.0;
    let base = select(0.18, 0.28, high) + select(0.0, 0.06, across);
    let p = vec2<f32>(u + select(0.14, 0.33, across), ray.y - base);
    let ledge = sky_box(p, vec2<f32>(0.46, 0.013));
    let shelf = sky_box(p - vec2<f32>(-0.046, 0.030), vec2<f32>(0.30, 0.020));
    let crown = sky_box(p - vec2<f32>(0.085, 0.068), vec2<f32>(0.135, select(0.027, 0.046, high)));
    let strand = sky_box(p - vec2<f32>(0.790, -0.034), vec2<f32>(0.184, 0.009));
    let edge = min(min(ledge, shelf), min(crown, strand));
    return (1.0 - smoothstep(-pixel, pixel, edge)) * mix(0.23, 0.50, smoothstep(0.0, 0.038, p.y));
}

// ── The cloud layer (Spec 03 §6.3) ───────────────────────────────────────────
// CPU twins and tests: `camera/sky.rs` (`cloud` module, `Sky::clouds`). The
// Clouds setting rides in |cam_up.w|: CLOUDS_ON is added to the clarity there.
// The layer is a slab CLOUD_DEPTH thick whose underside is at world y
// CLOUD_BASE, or CLOUD_CLEARANCE above the eye if that is higher, so it never
// comes down on a flyer and still gives a walker parallax. It is cut into
// CLOUD_CELL-block cells, a hash of each cell and its 3 x 3 block deciding which
// are filled, and drifts along +x by the shader clock (held by Reduce motion).
// Sky pass only, so it is always behind terrain.
const CLOUDS_ON: f32 = 2.0;
const CLOUD_BASE: f32 = 160.0;
const CLOUD_CLEARANCE: f32 = 40.0;
const CLOUD_DEPTH: f32 = 4.0;
const CLOUD_CELL: f32 = 12.0;
const CLOUD_DRIFT: f32 = 0.6;
const CLOUD_COVER: f32 = 0.28;
// Clouds let a little sky through, so a big bank reads soft, not a stark sheet.
const CLOUD_OPACITY: f32 = 0.85;
const CLOUD_COVER_WET: f32 = 0.8;
const CLOUD_STEPS: i32 = 6;

fn cloud_hash(c: vec2<i32>) -> f32 {
    var h = (bitcast<u32>(c.x) * 0x9E3779B1u) ^ (bitcast<u32>(c.y) * 0x85EBCA77u);
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = (h ^ (h >> 15u)) * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return f32(h & 0xFFFFu) / 65536.0;
}

// The cell's own hash plus its 3 x 3 block's, so clouds gather into banks.
// Floor division in integers (a float divide may round a multiple of 3 down).
fn cloud_filled(cell: vec2<f32>, threshold: f32) -> bool {
    let i = vec2<i32>(cell);
    let coarse = select(i / 3, (i - 2) / 3, i < vec2<i32>(0)) + vec2<i32>(7919, -7919);
    return cloud_hash(i) + cloud_hash(coarse) < threshold;
}

// The threshold on that sum (two uniforms) that fills `cover` of the cells.
fn cloud_threshold(cover: f32) -> f32 {
    let p = clamp(cover, 0.0, 1.0);
    return select(2.0 - sqrt(2.0 * (1.0 - p)), sqrt(2.0 * p), p <= 0.5);
}

// What an upward ray meets in the slab: x = 0 nothing, 1 an underside, 2 or 3 a
// side facing x or z; yz = that side's normal (x, z); w = distance along the ray.
fn cloud_hit(ray: vec3<f32>, threshold: f32) -> vec4<f32> {
    let eye = camera.camera_pos.xyz;
    let floor_y = max(CLOUD_BASE, eye.y + CLOUD_CLEARANCE);
    let origin = eye.xz - vec2<f32>(camera.bloom_origin.w * CLOUD_DRIFT, 0.0);
    let t0 = (floor_y - eye.y) / ray.y;
    let t1 = (floor_y + CLOUD_DEPTH - eye.y) / ray.y;
    let a = (origin + ray.xz * t0) / CLOUD_CELL;
    let d = ray.xz * (t1 - t0) / CLOUD_CELL;
    var cell = floor(a);
    if (cloud_filled(cell, threshold)) {
        return vec4<f32>(1.0, 0.0, 0.0, t0);
    }
    // Walk the cells the ray crosses on its way up through the slab.
    let forward = d > vec2<f32>(0.0);
    let dir = select(vec2<f32>(-1.0), vec2<f32>(1.0), forward);
    let inv = 1.0 / max(abs(d), vec2<f32>(0.000001));
    var next = select(a - cell, cell + 1.0 - a, forward) * inv;
    for (var i = 0; i < CLOUD_STEPS; i = i + 1) {
        let across_x = next.x < next.y;
        let s = min(next.x, next.y);
        if (s >= 1.0) {
            break;
        }
        if (across_x) {
            cell.x += dir.x;
            next.x += inv.x;
        } else {
            cell.y += dir.y;
            next.y += inv.y;
        }
        if (cloud_filled(cell, threshold)) {
            let normal = select(vec2<f32>(0.0, -dir.y), vec2<f32>(-dir.x, 0.0), across_x);
            return vec4<f32>(select(3.0, 2.0, across_x), normal, mix(t0, t1, s));
        }
    }
    return vec4<f32>(0.0);
}

// Flat-shaded clouds over `colour`: sides the bright cream of a cloud top (a
// sunward side brightest), undersides slightly darker; peach undersides and
// warm sides at dawn and dusk, dim and cool at night; rain (low clarity) fills
// more cells and greys them. Cells too small on screen to draw cleanly fade
// out by their own projected size, and distance hazes them into the horizon.
fn cloud_layer(colour: vec3<f32>, ray: vec3<f32>, clarity: f32, dusk: f32, horizon: vec3<f32>, pixel: f32) -> vec3<f32> {
    let wet = 1.0 - clarity;
    let hit = cloud_hit(ray, cloud_threshold(mix(CLOUD_COVER, CLOUD_COVER_WET, wet)));
    if (hit.x == 0.0) {
        return colour;
    }
    let height = max(CLOUD_BASE, camera.camera_pos.y + CLOUD_CLEARANCE) - camera.camera_pos.y;
    let size = CLOUD_CELL * ray.y * ray.y / height;
    let alpha = smoothstep(2.0 * pixel, 6.0 * pixel, size) * smoothstep(0.0, 0.25, clarity);
    let sunward = max(dot(vec3<f32>(hit.y, 0.0, hit.z), normalize(camera.sun_dir.xyz)), 0.0);
    // Cream #FAF5E6 and a darker underside #E3E4DD; peach #FBD9B5 and #F2B48C.
    let side = vec3<f32>(0.955, 0.913, 0.791) * (0.88 + 0.12 * sunward) * select(1.0, 0.95, hit.x == 3.0);
    let under = vec3<f32>(0.768, 0.776, 0.723);
    let warm_side = vec3<f32>(0.965, 0.693, 0.462) * (0.88 + 0.12 * sunward);
    let warm_under = vec3<f32>(0.888, 0.456, 0.262);
    var face = select(mix(side, warm_side, dusk * 0.8), mix(under, warm_under, dusk), hit.x == 1.0);
    face = mix(face, vec3<f32>(dot(face, LUMA) * 0.72), wet * 0.8);
    let day = smoothstep(0.08, 0.6, camera.sun_dir.w);
    face *= mix(vec3<f32>(0.06, 0.07, 0.1), vec3<f32>(1.0), day);
    face = mix(face, horizon, 0.6 * (1.0 - smoothstep(0.1, 0.6, ray.y)));
    return mix(colour, face, alpha * CLOUD_OPACITY);
}

// A pale cut edge, blue earthshine and two small stepped seas on the
// illuminated side. The moon never reaches the pole, so north stays up.
fn moon_colour(sky: vec3<f32>, ray: vec3<f32>, moon: vec3<f32>, pixel: f32) -> vec3<f32> {
    let right = normalize(cross(moon, vec3<f32>(0.0, 1.0, 0.0)));
    let up = cross(right, moon);
    let p = vec2<f32>(dot(ray, right), dot(ray, up)) / 0.043;
    let q = abs(p);
    let edge = max(max(q.x, q.y), (q.x + q.y) * 0.7071);
    let aa = pixel / 0.043;
    let face = 1.0 - smoothstep(0.96 - aa, 0.96 + aa, edge);
    let dark = length((p - vec2<f32>(0.63, 0.16)) * vec2<f32>(1.30, 0.93));
    let lit = smoothstep(0.91 - aa, 0.96 + aa, dark);
    let sea = min(sky_box(p + vec2<f32>(0.46, 0.35), vec2<f32>(0.17, 0.10)),
                  sky_box(p + vec2<f32>(0.59, 0.19), vec2<f32>(0.09, 0.09)));
    let stone = vec3<f32>(0.73, 0.85, 0.96) * mix(0.62, 1.0, smoothstep(-aa, aa, sea));
    return mix(sky, mix(vec3<f32>(0.064, 0.097, 0.18), stone, lit), face);
}

@fragment
fn fs_sky(in: SkyOutput) -> @location(0) vec4<f32> {
    if camera_underwater() {
        return vec4<f32>(apply_user_brightness(underwater_fog_colour()), 1.0);
    }
    let ray = in.ray / max(length(in.ray), 0.0001);
    let base = mix(in.horizon, in.zenith, smoothstep(0.0, 0.85, ray.y));
    // The Clouds setting rides on the clarity's magnitude (`Sky::clouds`).
    let magnitude = abs(camera.cam_up.w);
    let clouds = magnitude >= 1.5;
    let clarity = select(magnitude, magnitude - CLOUDS_ON, clouds);
    if (clarity == 0.0) {
        return vec4<f32>(apply_user_brightness(base), 1.0);
    }
    // Angular footprint before any per-pixel branch, including split and zoom.
    let pixel = max(length(dpdy(ray)), 0.00001);
    var colour = base;
    if (ray.y > 0.0) {
        let facing = max(dot(ray, in.sun), 0.0);
        let warmth = facing * facing * in.weights.x;
        colour = mix(base, vec3<f32>(0.93, 0.32, 0.095), 0.46 * warmth * facing * facing);
        if (in.weights.z > 0.0 && ray.y > 0.12) {
            let stars = starlight(ray, pixel) * in.weights.z * smoothstep(0.12, 0.32, ray.y);
            colour += vec3<f32>(0.84, 0.91, 1.0) * stars;
        }
        let day = camera.cam_up.w > 0.0;
        let body = select(-in.sun, in.sun, day);
        let delta = ray - body;
        let d2 = dot(delta, delta);
        if (d2 < 0.0484 && in.weights.y > 0.0) {
            let rim = max(1.0 - d2 / 0.0484, 0.0);
            let glow = max(1.0 - d2 / 0.0081, 0.0);
            if (day) {
                let gold = mix(vec3<f32>(1.0, 0.94, 0.67), vec3<f32>(1.0, 0.65, 0.22), in.weights.x);
                var sun = mix(colour, gold, rim * rim * 0.18 + glow * glow * 0.36);
                // Chord of two degrees. A butter-coloured edge around a white heart.
                let disc = 1.0 - smoothstep(0.0349 - pixel, 0.0349 + pixel, sqrt(d2));
                let core = mix(vec3<f32>(1.0, 1.0, 0.945), gold, smoothstep(0.00036, 0.0014, d2));
                sun = mix(sun, core, disc);
                colour = mix(colour, sun, in.weights.y);
            } else {
                var night = colour + vec3<f32>(0.035, 0.055, 0.105) * (rim * rim + glow * glow);
                if (d2 < 0.0036) {
                    night = moon_colour(night, ray, body, pixel);
                }
                colour = mix(colour, night, in.weights.y);
            }
        }
        // The still distant banks are the sky with Clouds off (Potato); the
        // cloud layer below replaces them when it is on.
        if (!clouds && in.weights.w > 0.0 && ray.y > 0.12 && ray.y < 0.47) {
            let bank = sky_bank(ray, pixel) * in.weights.w;
            let cloud = mix(vec3<f32>(0.94, 0.96, 1.0), vec3<f32>(1.0, 0.59, 0.33), warmth);
            colour = mix(colour, cloud, bank * mix(0.20, 1.0, in.sun.y));
        }
    }
    // Nothing to tint a fogged horizon, or any part of a submerged viewport.
    colour = mix(base, colour, clarity * smoothstep(0.0, 0.09, ray.y));
    // Over the sun, moon and stars; after the cover fade, so rain greys the
    // clouds rather than washing them out, until full cover takes the sky.
    // Below 0.03 a cell is far under a pixel and fully faded anyway.
    if (clouds && ray.y > 0.03) {
        colour = cloud_layer(colour, ray, clarity, in.weights.x, in.horizon, pixel);
    }
    return vec4<f32>(apply_user_brightness(colour), 1.0);
}

@group(1) @binding(2) var held_art: texture_2d<f32>;

@group(1) @binding(0)
var block_textures: texture_2d_array<f32>;

@group(1) @binding(1)
var block_sampler: sampler;

// Bind group 2: per-avatar 64×64 skin texture + sampler. Sampled by
// `fs_avatar` (the avatar pipeline) instead of the shared block array, so the
// player model can carry a dedicated skin with sub-rect UVs. Nearest-filtered
// like the block sampler — pixel-art skins must not blur.
@group(2) @binding(0)
var skin_texture: texture_2d_array<f32>;

@group(2) @binding(1)
var skin_sampler: sampler;

// The Gallery — one hi-res painting texture per hung quad (its OWN 2D texture at
// the artwork's native resolution, NOT the 16×16 block array). Bindings 2/3 of
// group 2 are otherwise unused, so paintings sit alongside the avatar skin slots
// without a clash. Linear-filtered (smooth photographic art, unlike pixel skins).
@group(2) @binding(2)
var painting_tex: texture_2d<f32>;

@group(2) @binding(3)
var painting_samp: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tex_layer: u32,
    @location(3) uv: vec2<f32>,
    // Block-light channel (torches, lava, lamps), 0..1, or the > 1.5 emissive
    // sentinel. On the avatar pipeline: the fade alpha instead.
    @location(4) light: f32,
    // P1 (2026-07-04): separate sky-light channel, scaled by time-of-day in the
    // light rule (`world_light`) so nights darken sky-lit surfaces while
    // torches keep working. Every feeder passes real (block, sky) channels: a
    // `light` with `sky_light` 0 renders as torchlight (warm, unshaded, as
    // bright at midnight as at noon). On the avatar pipeline: sky already
    // scaled by the day's brightness.
    @location(5) sky_light: f32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) world_pos: vec3<f32>,
    @location(2) @interpolate(flat) tex_layer: u32,
    @location(3) uv: vec2<f32>,
    @location(4) light: f32,
    @location(5) sky_light: f32,
    @location(6) contact: f32,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = camera.view_proj * vec4<f32>(in.position, 1.0);
    out.normal = in.normal;
    out.world_pos = in.position;
    // Opaque terrain only (Spec 03 §4.4). Strip the corner count before
    // flat interpolation, including for passes that sample an unmasked layer.
    out.contact = 1.0 - 0.1 * f32((in.tex_layer >> 24u) & 3u);
    out.tex_layer = in.tex_layer & ~0x03000000u;
    out.uv = in.uv;
    out.light = in.light;
    out.sky_light = in.sky_light;
    return out;
}

// --- Instanced plant billboards (flowers / grass / crops) ---
// Vertex buffer 0: shared unit cross (local position in [0,1]^3 + uv).
// Vertex buffer 1 (per instance): world-min corner, AABB size, texture
// layer, block light. The unit cross is scaled by `size` and offset by
// `pos` so each instance keeps its species' footprint.
struct PlantVertexInput {
    @location(0) local: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) inst_pos: vec3<f32>,
    @location(3) inst_size: vec3<f32>,
    @location(4) tex_layer: u32,
    @location(5) light: f32,
    @location(6) sky: f32,
};

@vertex
fn vs_plant(in: PlantVertexInput) -> VertexOutput {
    var out: VertexOutput;
    var world = in.inst_pos + in.local * in.inst_size;
    // Living-world grass sway: the tip (local.y = 1) leans, the root stays put.
    // Every plant sways a little from day one; the bloom term is added only
    // where a grid is bound (level 0, the baseline alone, with the grid off).
    // The clock is held at 0 by Reduce motion and on paths with no grid, so the
    // plants then stand still. Phase from the plant's own position so a meadow
    // ripples rather than nodding in step.
    let level = select(0.0, bloom_level_at(in.inst_pos.xz), camera.bloom_origin.z > 0.0);
    let amp = bloom_sway_amplitude(level);
    let t = camera.bloom_origin.w;
    let ph = in.inst_pos.x * 0.7 + in.inst_pos.z * 0.45;
    let lean = in.local.y * in.local.y * amp * in.inst_size.y;
    world.x += lean * sin(t * 1.7 + ph);
    world.z += lean * sin(t * 1.3 + ph * 1.3 + 1.7);
    out.clip_position = camera.view_proj * vec4<f32>(world, 1.0);
    out.normal = vec3<f32>(0.0, 1.0, 0.0); // up-facing → even, never self-shadowed
    out.world_pos = world;
    // The Look: tall grass (103) is one of three drawn tufts (103, 64, 65), picked
    // from the plant's own cell so a meadow does not repeat one silhouette
    // (`look_art::TALL_GRASS`). Classic: 64 and 65 copy tall grass.
    var plant_layer = in.tex_layer;
    if ((in.tex_layer & LEAF_LAYER_MASK) == 103u) {
        let k = cell_hash(in.inst_pos + vec3<f32>(0.5), vec3<f32>(0.0)) % 3u;
        plant_layer = (in.tex_layer & ~LEAF_LAYER_MASK) | select(select(65u, 64u, k == 1u), 103u, k == 0u);
    }
    out.tex_layer = plant_layer;
    out.uv = in.uv;
    out.light = in.light;
    // Campaign N — sky rides its own channel so plants dim at night.
    out.contact = 1.0;
    out.sky_light = in.sky;
    return out;
}

// --- Instanced micro-models (owner-inbox #18) ---
// Vertex buffer 0: a baked sub-voxel shell's full `Vertex` (position in the host
// block's [0,1]^3 model space, real per-face normal, baked texture layer, uv,
// baked light). Vertex buffer 1 (per instance): host block min corner + unit
// size + (far-LOD) tex layer + placement light. Unlike vs_plant this keeps the
// shell's REAL per-vertex normal (so the 3D form gets directional shading) and
// takes the texture per-vertex from the shell (paint-with-blocks); the instance
// supplies only placement + light. Renders through fs_main (opaque, no cutout).
struct MicroVertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tex_layer: u32,
    @location(3) uv: vec2<f32>,
    @location(4) light: f32,
    @location(5) sky_light: f32,
    @location(6) inst_pos: vec3<f32>,
    @location(7) inst_size: vec3<f32>,
    @location(8) inst_tex_layer: u32,
    @location(9) inst_light: f32,
    @location(10) inst_sky: f32,
};

@vertex
fn vs_micro(in: MicroVertexInput) -> VertexOutput {
    var out: VertexOutput;
    let world = in.inst_pos + in.position * in.inst_size;
    out.clip_position = camera.view_proj * vec4<f32>(world, 1.0);
    out.normal = in.normal;        // real per-face normal → 3D directional shading
    out.world_pos = world;
    out.tex_layer = in.tex_layer;  // per-vertex, baked from the source block
    out.uv = in.uv;
    out.light = in.inst_light;     // placement light (baked vertex light is FULL_BRIGHT)
    // Campaign N — placement sky light rides its own channel (night dimming).
    out.contact = 1.0;
    out.sky_light = in.inst_sky;
    return out;
}

@fragment
fn fs_plant(in: VertexOutput) -> @location(0) vec4<f32> {
    // The layer is tex_layer's low 16 bits; bit 18 (GREY_FLAG) greys a plant.
    let texel = textureSample(block_textures, block_sampler, in.uv, i32(in.tex_layer & LEAF_LAYER_MASK));
    // Alpha cutout — the cross billboard's transparent texels are dropped so
    // the plant reads as a stem, not a quad. (The chunk fs_main forces
    // alpha=1, which is fine for cubes but wrong for billboards.)
    if (texel.a < 0.5) {
        discard;
    }
    // Tall grass takes the colour drift as the grass under it does.
    let tex_color = vec4<f32>(drift_tint(texel.rgb, in.tex_layer & LEAF_LAYER_MASK, in.world_pos.xz), texel.a);
    let brightness = camera.sun_dir.w;
    // The one light rule (Spec 03 §4.7), like fs_main. `light` is the block
    // channel and `sky_light` the sky channel; the normal is straight up
    // (vs_plant), so the block term is unshaded.
    var lit = torch_tone(tex_color.rgb, in.normal, carried_block(in.world_pos, in.light), in.sky_light) * world_light(in.normal, carried_block(in.world_pos, in.light), in.sky_light);
    // The Blighted Crop (GREY_FLAG): ash grey, the lit colour's luminance
    // darkened a little, so it reads grey beside healthy crops by day and by
    // torchlight alike (greyed before the light, a torch would tint it warm).
    if ((in.tex_layer & GREY_FLAG) != 0u) {
        lit = vec3<f32>(dot(lit, LUMA) * BLIGHT_GREY);
    }
    lit = bloom_grade(lit, in.world_pos.xz);

    let final_color = world_fog(lit, in.world_pos, in.sky_light);
    return vec4<f32>(apply_user_brightness(final_color), 1.0);
}

// "Leaves: Fast" (Perf B2): the mesher sets bit 16 of `tex_layer` on a leaf face
// it draws in this opaque pass (`mesh::LEAF_FILL_FLAG`). The leaf texture has
// cutout holes (alpha 0) that the transparent pass would discard; here there is
// nothing behind them, so a hole shows a darkened leaf colour instead of a
// stray texel (the texture's own rgb under alpha 0 is not guaranteed to be leaf
// coloured). Uses the texture's smallest mip (the alpha-weighted average leaf
// colour when mipmaps are on, else the texel itself); a near-black result falls
// back to a dark leaf green so a hole is never a black spot.
const LEAF_FILL_FLAG: u32 = 0x10000u;
const LEAF_LAYER_MASK: u32 = 0xFFFFu;

// Item sprites (`item_model`): the mesher and the item builders set bit 17 of
// tex_layer (`mesh::CUTOUT_FLAG`) on every face of a framed, held or dropped
// sprite item. fs_main_cutout drops a texel whose full-size alpha is below 0.5,
// so a flat item shows its silhouette, not the square it is painted on. The
// terrain's fs_main never reads the bit (it must not discard).
const CUTOUT_FLAG: u32 = 0x20000u;
// The Blighted Crop (`mesh::GREY_FLAG`, bit 18 of a plant instance's
// tex_layer): fs_plant draws it ash grey, the lit colour's luminance times
// BLIGHT_GREY. The atlas has no free layer for a grey crop.
const GREY_FLAG: u32 = 0x40000u;
// Cobbled Deepslate (`mesh::DARK_FLAG`, bit 19 of tex_layer on its faces and
// its item cube): shade_block multiplies the borrowed cobblestone texel by
// DEEPSLATE_SHADE, darker and a little cooler. The atlas has no free layer.
const DARK_FLAG: u32 = 0x80000u;
const DEEPSLATE_SHADE: vec3<f32> = vec3<f32>(0.42, 0.42, 0.47);
const BLIGHT_GREY: f32 = 0.85;
// Rec. 709 luminance weights (as bloom_grade_level uses).
const LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);

// ── The water look (Spec 03 §4.7b). One place: the CPU twin and its tests are
// `water_look.rs`, which checks these lines word for word. ──
// The surface colour in linear light: Minecraft's default water tint (#3F76E4).
const WATER_COLOUR: vec3<f32> = vec3<f32>(0.0497, 0.1812, 0.7758);
// The water texture's mean linear luminance: a texel's luminance over this is the
// ripple that modulates WATER_COLOUR, so any water texture keeps its pattern.
const WATER_TEX_LUMA: f32 = 0.139;
// How much of the colour behind the surface it hides (the seabed shows through).
const WATER_ALPHA: f32 = 0.72;
// Camera under water: the fog colour by day (linear), how far it starts and is
// whole, its night floor (a share of the day colour), and the tint near the eye.
const UNDERWATER_FOG_COLOUR: vec3<f32> = vec3<f32>(0.02, 0.1, 0.35);
const UNDERWATER_FOG_START: f32 = 2.0;
const UNDERWATER_FOG_END: f32 = 40.0;
const UNDERWATER_NIGHT: f32 = 0.2;
const UNDERWATER_TINT: vec3<f32> = vec3<f32>(0.45, 0.7, 1.0);

// View flag bits in camera_pos.w (CPU twin `camera::view_flags`, whose test checks
// these lines): under water, and the colour drift (Medium preset and up).
const VIEW_UNDERWATER: u32 = 1u;
const VIEW_COLOUR_DRIFT: u32 = 2u;

fn view_flags() -> u32 {
    return u32(max(camera.camera_pos.w, 0.0));
}

fn camera_underwater() -> bool {
    return (view_flags() & VIEW_UNDERWATER) != 0u;
}

fn underwater_fog_colour() -> vec3<f32> {
    return UNDERWATER_FOG_COLOUR * max(camera.sun_dir.w, UNDERWATER_NIGHT);
}

// A colour seen from under water `dist` blocks away: tinted near the eye, fading
// into the blue fog with distance.
fn underwater_fog(c: vec3<f32>, dist: f32) -> vec3<f32> {
    let f = clamp((dist - UNDERWATER_FOG_START) / (UNDERWATER_FOG_END - UNDERWATER_FOG_START), 0.0, 1.0);
    return mix(c * UNDERWATER_TINT, underwater_fog_colour(), f);
}

// Height haze (The Look, 2026-12-15; CPU twin `world_light::haze`): far, low
// ground fades towards the fog colour sooner than far peaks, so valleys read deep
// and mountains stand out. Up to HAZE_MAX from HAZE_START of the fog's start out
// to its end, whole below HAZE_SEA + HAZE_LOW and gone above HAZE_SEA + HAZE_HIGH
// (HAZE_SEA is `biome::SEA_LEVEL`). Fog off pushes both ends far, so it is off too.
// Outdoors only: the haze is scaled by smoothstep(HAZE_SKY_FROM, HAZE_SKY_TO) of
// the surface's own sky channel, so caves, rooms and overhangs get none (a cave's
// far end once glowed pale blue-grey against its torches). It has no time input,
// so it is the same share by day and at dusk.
const HAZE_MAX: f32 = 0.22;
const HAZE_START: f32 = 0.35;
const HAZE_SEA: f32 = 62.0;
const HAZE_LOW: f32 = 4.0;
const HAZE_HIGH: f32 = 56.0;
const HAZE_SKY_FROM: f32 = 0.3;
const HAZE_SKY_TO: f32 = 0.8;

// Distance fog for a world surface with sky channel `sky` (0..1, not scaled by
// the day): the sky-coloured terrain fog with the height haze, or under water the
// blue water fog (no haze).
fn world_fog(lit: vec3<f32>, world_pos: vec3<f32>, sky: f32) -> vec3<f32> {
    let dist = distance(world_pos, camera.camera_pos.xyz);
    if camera_underwater() {
        return underwater_fog(lit, dist);
    }
    let f = clamp((dist - camera.fog.x) / (camera.fog.y - camera.fog.x), 0.0, 1.0);
    let haze = HAZE_MAX * smoothstep(camera.fog.x * HAZE_START, camera.fog.y, dist) * (1.0 - smoothstep(HAZE_SEA + HAZE_LOW, HAZE_SEA + HAZE_HIGH, world_pos.y)) * smoothstep(HAZE_SKY_FROM, HAZE_SKY_TO, sky);
    return mix(lit, sky_horizon(), max(f, haze));
}

fn fast_leaf_fill(uv: vec2<f32>, layer: i32) -> vec3<f32> {
    let avg = textureSampleLevel(block_textures, block_sampler, uv, layer, 4.0).rgb;
    let dark = max(avg.r, max(avg.g, avg.b)) < 0.02;
    return select(avg, vec3<f32>(0.05, 0.14, 0.04), dark) * 0.6;
}

// The Look: a hash of the block's own cell, so every face of one block agrees and a
// greedy quad still varies cell by cell.
fn cell_hash(world_pos: vec3<f32>, normal: vec3<f32>) -> u32 {
    let c = vec3<i32>(floor(world_pos - normal * 0.5));
    var h = (u32(c.x) * 73856093u) ^ (u32(c.y) * 19349663u) ^ (u32(c.z) * 83492791u);
    h = (h ^ (h >> 13u)) * 1540483477u;
    return h ^ (h >> 15u);
}

// ── Colour drift (The Look, 2026-12-15; CPU twin `world_light::drift`, which
// checks these lines) ──
// A slow colour field over world x/z, so a meadow or a forest has broad patches,
// warmer here and cooler there, never a per-block speckle: value noise on a
// DRIFT_CELL lattice plus a half-weight octave on DRIFT_CELL_FINE, smoothstep
// bilinear, -1..1, from the world position (it never moves with the camera).
// Plants and leaves (DRIFT_PLANT_LOW and the layers in drift_tint) gain
// d * DRIFT_GREEN times the texel's own green, so browns and flowers barely move;
// ground and rock (DRIFT_ROCK_LOW) change brightness only, by d * DRIFT_ROCK, with
// d sampled DRIFT_ROCK_OFFSET blocks along x so rock and grass patches don't line
// up. Every other layer (planks, built blocks, ore nuggets, water, items) is left
// alone. Branch-free within a draw: one field evaluation a fragment, its offset picked
// by class, and none at all when the Colour drift setting is off (VIEW_COLOUR_DRIFT).
// Zero-mean (revised after blind look round 4, where the plain value noise left a
// whole view a little cool): each 2 x 2 block of lattice points shares one hashed
// value with alternating signs (drift_value), so any row or column pair cancels and
// a large patch averages to zero in both octaves; DRIFT_GREEN's blue term is -0.02
// (was -0.035).
const DRIFT_CELL: f32 = 48.0;
const DRIFT_CELL_FINE: f32 = 19.0;
const DRIFT_FINE_SALT: u32 = 0x9E3779B9u;
const DRIFT_GREEN: vec3<f32> = vec3<f32>(0.045, 0.02, -0.02);
const DRIFT_ROCK: f32 = 0.04;
const DRIFT_ROCK_OFFSET: f32 = 1000.0;
const DRIFT_PLANT_LOW: u32 = 0x0380010Cu;
const DRIFT_ROCK_LOW: u32 = 0x3C007023u;

fn drift_hash(c: vec2<i32>, salt: u32) -> f32 {
    var h = (u32(c.x) * 73856093u) ^ (u32(c.y) * 83492791u) ^ salt;
    h = (h ^ (h >> 13u)) * 1540483477u;
    h = h ^ (h >> 15u);
    return f32(h & 0xFFFFu) * (2.0 / 65535.0) - 1.0;
}

// A lattice point's value: its 2 x 2 block's hash, negated on the odd diagonal.
fn drift_value(c: vec2<i32>, salt: u32) -> f32 {
    return drift_hash(c >> vec2<u32>(1u), salt) * f32(1 - 2 * ((c.x ^ c.y) & 1));
}

fn drift_octave(xz: vec2<f32>, cell: f32, salt: u32) -> f32 {
    let p = xz / cell;
    let i = vec2<i32>(floor(p));
    let f = p - floor(p);
    let s = f * f * (3.0 - 2.0 * f);
    let a = drift_value(i, salt);
    let b = drift_value(i + vec2<i32>(1, 0), salt);
    let c = drift_value(i + vec2<i32>(0, 1), salt);
    let d = drift_value(i + vec2<i32>(1, 1), salt);
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

fn drift(xz: vec2<f32>) -> f32 {
    return (drift_octave(xz, DRIFT_CELL, 0u) + 0.5 * drift_octave(xz, DRIFT_CELL_FINE, DRIFT_FINE_SALT)) / 1.5;
}

// A texel `c` of texture layer `layer` at world `xz`, with the colour drift.
// Potato and Low leave it off (it cost frames on phones): the test is on a
// uniform, so the whole draw skips the field's hashes rather than scaling by 0.
fn drift_tint(c: vec3<f32>, layer: u32, xz: vec2<f32>) -> vec3<f32> {
    if ((view_flags() & VIEW_COLOUR_DRIFT) == 0u) {
        return c;
    }
    let bit = select(0u, 1u << (layer & 31u), layer < 32u);
    let plant = f32(((DRIFT_PLANT_LOW & bit) != 0u) | (layer == 64u) | (layer == 65u) | (layer == 103u) | (layer == 192u) | ((layer - 421u) < 5u));
    let rock = f32((DRIFT_ROCK_LOW & bit) != 0u);
    let d = drift(xz + vec2<f32>(rock * DRIFT_ROCK_OFFSET, 0.0));
    return (c + plant * d * c.g * DRIFT_GREEN) * (1.0 + rock * d * DRIFT_ROCK);
}

// Grass top (2), dirt (1) and stone (0) each have drawn variants in layers 23 to 29
// (`look_art::VARIANTS`), one picked per block, so a field shows no repeat grid while
// greedy quads stay whole. In the classic look the variant layers copy the base tile.
fn variant_layer(layer: i32, h: u32) -> i32 {
    if (layer > 2) { return layer; }
    if (layer == 2) {
        let k = h % 4u;
        return select(select(select(25, 24, k == 1u), 23, k == 0u), 2, k == 3u);
    }
    let k = h % 3u;
    if (layer == 1) { return select(select(27, 26, k == 0u), 1, k == 2u); }
    return select(select(29, 28, k == 0u), 0, k == 2u);
}

// Ores (`look_art::ORE_OVERLAYS`): the first of the ore's four overlay layers, or -1.
fn ore_overlay_first(layer: i32) -> i32 {
    switch layer {
        case 86: { return 48; }
        case 87: { return 52; }
        case 508: { return 56; }
        case 88: { return 60; }
        case 401: { return 89; }
        case 231: { return 150; }
        case 400: { return 201; }
        default: { return -1; }
    }
}

// The block texel under a fragment (tex_layer's low 16 bits are the layer). An ore is
// the cell's stone variant with one of four overlays on it, turned a quarter turn at a
// time; explicit gradients keep the turned tile's edges free of mip seams.
fn sample_block(in: VertexOutput) -> vec4<f32> {
    let dx = dpdx(in.uv);
    let dy = dpdy(in.uv);
    let raw = i32(in.tex_layer & LEAF_LAYER_MASK);
    let h = cell_hash(in.world_pos, in.normal);
    let ore = ore_overlay_first(raw);
    let layer = select(variant_layer(raw, h), variant_layer(0, h), ore >= 0);
    let texel = textureSampleGrad(block_textures, block_sampler, in.uv, layer, dx, dy);
    // The colour drift goes on the block's own texel (an ore's stone, not its
    // nuggets), so an ore block's stone matches the stone round it.
    let base = vec4<f32>(drift_tint(texel.rgb, u32(select(raw, 0, ore >= 0)), in.world_pos.xz), texel.a);
    if (ore < 0) { return base; }
    let f = fract(in.uv);
    let turn = (h >> 8u) % 4u;
    var r = f;
    if (turn == 1u) { r = vec2<f32>(1.0 - f.y, f.x); }
    if (turn == 2u) { r = vec2<f32>(1.0 - f.x, 1.0 - f.y); }
    if (turn == 3u) { r = vec2<f32>(f.y, 1.0 - f.x); }
    let o = textureSampleGrad(block_textures, block_sampler, floor(in.uv) + r, ore + i32((h >> 4u) % 4u), dx, dy);
    return vec4<f32>(mix(base.rgb, o.rgb, o.a), max(base.a, o.a));
}

// The green channel carries the strongest speckle in the stock leaf art.
// Move some of it towards gold on the birch, ochre on oak and copper on
// dark oak. Keep shade green, winter cool and spring just a little fresher.
// Static face sky light, independent of the eye, rain, time of day and lamps.
fn canopy_colour(in: VertexOutput, colour: vec3<f32>) -> vec3<f32> {
    let leaf_id = (in.tex_layer >> 26u) & 3u;
    if (leaf_id == 0u) { return colour; }
    let season = camera.carried[0][leaf_id];
    if (season <= 0.0) { return colour; }
    var autumn = vec3<f32>(1.1, -0.21, 0.065);
    if (leaf_id == 2u) { autumn = vec3<f32>(1.04, -0.07, 0.015); }
    if (leaf_id == 3u) { autumn = vec3<f32>(1.22, -0.35, 0.085); }
    let winter = vec3<f32>(0.18, -0.16, 0.13);
    let spring = vec3<f32>(0.09, 0.1, 0.02);
    let weights = max(vec3<f32>(0.0), vec3<f32>(1.0) - abs(vec3<f32>(1.0, 2.0, 3.0) - vec3<f32>(season)));
    let shift = weights.x * autumn + weights.y * winter + weights.z * spring;
    return colour + shift * (colour.g * smoothstep(0.5, 1.0, in.sky_light));
}

// The one body of fs_main and fs_main_cutout, everything after the texture
// sample: the fast-leaf fill, the light rule, the emissive mix, fog and the
// underwater tint. One copy, so the two entry points can't drift apart.
fn shade_block(in: VertexOutput, tex_sample: vec4<f32>) -> vec4<f32> {
    let layer = i32(in.tex_layer & LEAF_LAYER_MASK);
    var tex_color = tex_sample;
    if ((in.tex_layer & LEAF_FILL_FLAG) != 0u && tex_sample.a < 0.5) {
        tex_color = vec4<f32>(fast_leaf_fill(in.uv, layer), 1.0);
    }
    if ((in.tex_layer & DARK_FLAG) != 0u) {
        tex_color = vec4<f32>(tex_color.rgb * DEEPSLATE_SHADE, tex_color.a);
    }
    tex_color = vec4<f32>(canopy_colour(in, tex_color.rgb), tex_color.a);

    let brightness = camera.sun_dir.w;
    // Spec 30 / Spec 03 §4.7 — the one light rule. `light` is the block
    // channel (torches, lava, lamps; BFS-propagated), `sky_light` the sky
    // channel. Sky light dims with the day (sun.w) and is shaded by the sun;
    // block light keeps its warm colour and a fixed per-face shade at any hour.
    // A sealed cave with neither drops to the LIGHT_FLOOR, not to black.
    // The torch tone reads the same block channel (the repeated carried_block is
    // the same pure call; its loop is empty unless someone carries a light).
    let lit_normal = torch_tone(tex_color.rgb, in.normal, carried_block(in.world_pos, in.light), in.sky_light) * world_light(in.normal, carried_block(in.world_pos, in.light), in.sky_light) * in.contact;
    // Emissive sentinel: a vertex `light` > 1.5 marks a self-glowing part (a
    // torch's own faces, Satoshi's amulet, the GlowSquid; `Vertex::EMISSIVE`).
    // Render it mostly unlit so it glows even in a dim hut. All other geometry
    // uses light <= 1.0, so this mix is inert for everything else.
    let lit = bloom_grade(mix(lit_normal, tex_color.rgb, step(1.5, in.light) * 0.85), in.world_pos.xz);

    // Distance fog: the sky-coloured terrain fog, or the blue water fog when the
    // camera is under water (camera_pos.w).
    let final_color = world_fog(lit, in.world_pos, in.sky_light);

    return vec4<f32>(apply_user_brightness(final_color), 1.0);
}

// Opaque terrain (the chunk pipeline) and micro-model shells. It never
// discards: a fragment shader that may discard costs early depth testing on
// many GPUs, and much more on tile-based mobile GPUs, and terrain is most of a
// frame's fragments. Cut-out item sprites go through fs_main_cutout instead.
@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    return shade_block(in, sample_block(in));
}

// fs_main plus the item-sprite cutout, for the pipelines that draw item
// sprites: the entity pipeline (held and dropped items, the first-person held
// item, and each chunk's framed sprites, `ChunkMeshes::cutout`). A vertex with
// CUTOUT_FLAG drops a texel whose alpha is below 0.5; anything else is drawn
// as fs_main draws it. The test reads the full-size texel (mip level 0): a
// two-texel torch handle averages to half alpha one mip down and would vanish
// at a distance. The colour still comes from the mipmapped sample, taken
// first, in uniform control flow.
@fragment
fn fs_main_cutout(in: VertexOutput) -> @location(0) vec4<f32> {
    let dx = dpdx(in.uv);
    let dy = dpdy(in.uv);
    if ((in.tex_layer & 0x100000u) != 0u) {
        let tile = in.tex_layer & 0xffffu;
        let origin = vec2<u32>(tile % 32u, tile / 32u) * 32u;
        let pixel = vec2<u32>(clamp(in.uv * 32.0, vec2<f32>(0.0), vec2<f32>(31.0)));
        let texel = textureLoad(held_art, vec2<i32>(origin + pixel), 0);
        if ((in.tex_layer & CUTOUT_FLAG) != 0u && texel.a < 0.5) { discard; }
        return shade_block(in, texel);
    }
    let tex_sample = textureSampleGrad(block_textures, block_sampler, in.uv, i32(in.tex_layer & LEAF_LAYER_MASK), dx, dy);
    if ((in.tex_layer & CUTOUT_FLAG) != 0u
        && textureSampleLevel(block_textures, block_sampler, in.uv, i32(in.tex_layer & LEAF_LAYER_MASK), 0.0).a < 0.5) {
        discard;
    }
    return shade_block(in, tex_sample);
}

// Avatar fragment shader — identical lighting/fog/underwater to `fs_main`, but
// samples the dedicated `skin_texture` (group 2) instead of the block array,
// and alpha-cuts so the skin's transparent texels (e.g. the unused overlay
// layer) are dropped rather than drawn as opaque blocks. The avatar pipeline
// uses REPLACE blending, so the cutout is what gives the model clean edges.
@fragment
fn fs_avatar(in: VertexOutput) -> @location(0) vec4<f32> {
    // Sample the per-avatar skin texture array (mirrors the block-array idiom;
    // the low 16 bits of tex_layer select this player's skin — 0 = local
    // player, Phase 2 default; bits 20..23 carry the block-light level).
    let tex_color = textureSample(skin_texture, skin_sampler, in.uv, i32(in.tex_layer & AVATAR_LAYER_MASK));
    // Alpha cutout — drop transparent skin texels (no model matrix here, so we
    // discard rather than blend; REPLACE blending can't fade these out).
    if (tex_color.a < 0.5) {
        discard;
    }

    // Phase 3 — self-avatar fade-on-occlusion. The avatar pipeline repurposes the
    // per-vertex `light` channel as a fade alpha (1.0 = opaque; remote avatars and
    // the viewmodel arm always pass 1.0, so they never fade). Screen-door dither:
    // discard a fraction of fragments by a 4×4 Bayer threshold keyed to the pixel,
    // so a partially-faded body shows the scene through a fine stipple — this works
    // with the opaque REPLACE pipeline (no alpha blending, no depth sorting).
    // Render-only; the aim ray is untouched.
    let fade = in.light;
    if (fade < 0.999) {
        var bayer = array<f32, 16>(
             0.0 / 16.0,  8.0 / 16.0,  2.0 / 16.0, 10.0 / 16.0,
            12.0 / 16.0,  4.0 / 16.0, 14.0 / 16.0,  6.0 / 16.0,
             3.0 / 16.0, 11.0 / 16.0,  1.0 / 16.0,  9.0 / 16.0,
            15.0 / 16.0,  7.0 / 16.0, 13.0 / 16.0,  5.0 / 16.0
        );
        let px = u32(in.clip_position.x) % 4u;
        let py = u32(in.clip_position.y) % 4u;
        // Strict `<` so even at fade→0 the lowest-threshold pixel (bayer 0) survives
        // (a faint stipple) rather than the body vanishing entirely.
        if (fade < bayer[py * 4u + px]) {
            discard;
        }
    }

    let brightness = camera.sun_dir.w;
    // The one light rule (Spec 03 §4.7), with the channels where an avatar
    // keeps them: the `light` channel is the Phase-3 fade alpha (consumed by
    // the dither above), so `sky_light` carries sky ALREADY scaled by the day's
    // brightness on the CPU (not multiplied by sun.w again here) and the
    // block-light level rides in bits 20..23 of tex_layer
    // (`entity_model::set_avatar_light`). `push_skin_quad`'s defaults (sky 1.0,
    // no block bits) give the sky term alone, as before.
    let block_level = carried_block(in.world_pos, f32((in.tex_layer >> AVATAR_BLOCK_SHIFT) & AVATAR_BLOCK_MASK) / 15.0);
    let shade = max(sky_term(in.normal, in.sky_light), block_term(in.normal, block_level));
    let lit = tex_color.rgb * shade;

    // Distance fog: the sky-coloured terrain fog, or the blue water fog when the
    // camera is under water (camera_pos.w). The haze reads the raw sky channel,
    // so an avatar's (scaled by the day on the CPU) is unscaled first.
    let final_color = world_fog(lit, in.world_pos, min(in.sky_light / max(camera.sun_dir.w, 0.05), 1.0));

    return vec4<f32>(apply_user_brightness(final_color), 1.0);
}

// Block-break crack overlay (Spec 05 §2.2). Samples a crack-stage layer from
// the block texture array and returns it unlit — the texture carries its own
// alpha, so only the crack pixels darken the block face. No lighting or fog, so
// cracks read identically in caves and daylight.
@fragment
fn fs_crack(in: VertexOutput) -> @location(0) vec4<f32> {
    return textureSample(block_textures, block_sampler, in.uv, i32(in.tex_layer));
}

// Owner-inbox #1/2/3 — wallpaper face-overlay decal. Samples the wallpaper
// layer, drops fully-transparent texels (alpha cutout, like fs_plant) so future
// translucent/bordered wallpaper works, and multiplies by the baked vertex
// light so the paper darkens in dim rooms instead of glowing.
@fragment
fn fs_decal(in: VertexOutput) -> @location(0) vec4<f32> {
    let c = textureSample(block_textures, block_sampler, in.uv, i32(in.tex_layer));
    if (c.a < 0.5) {
        discard;
    }
    // The one light rule (Spec 03 §4.7), the same as the wall under it. Since
    // 2026-11-12 the paper also takes the sun-and-ambient face shade, so in
    // daylight it darkens to match its wall instead of reading brighter.
    return vec4<f32>(torch_tone(c.rgb, in.normal, carried_block(in.world_pos, in.light), in.sky_light) * world_light(in.normal, carried_block(in.world_pos, in.light), in.sky_light), c.a);
}

// The Gallery — hung painting. Samples the dedicated hi-res texture and lights
// it like a piece under bright gallery lighting: a high ambient floor so the art
// reads true even on a wall the sun doesn't hit, plus a gentle directional term
// so it isn't perfectly flat. Shares the terrain fog so distant art fades with
// the world. Opaque (the quad IS the frame).
@fragment
fn fs_painting(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex_color = textureSample(painting_tex, painting_samp, in.uv);
    let sun_dir = normalize(camera.sun_dir.xyz);
    let brightness = camera.sun_dir.w;
    let sun_color = vec3<f32>(1.0, 0.98, 0.9) * brightness;
    // Bright, near-flat gallery lighting — high ambient so colours stay true.
    let ambient = vec3<f32>(0.45, 0.46, 0.48) + vec3<f32>(0.4, 0.41, 0.42) * brightness;
    let ndotl = max(dot(normalize(in.normal), sun_dir), 0.0);
    let lit = tex_color.rgb * (ambient + sun_color * ndotl * 0.25);

    let dist = distance(in.world_pos, camera.camera_pos.xyz);
    let fog_start = camera.fog.x;
    let fog_end = camera.fog.y;
    let fog_color = sky_horizon();
    let fog_factor = clamp((dist - fog_start) / (fog_end - fog_start), 0.0, 1.0);
    let final_color = mix(lit, fog_color, fog_factor);
    return vec4<f32>(apply_user_brightness(final_color), 1.0);
}

// Exhibits — standing billboard. Same gallery lighting as `fs_painting`, but a
// hard alpha cut-out (like `fs_plant` / `fs_avatar`): transparent texels are
// discarded so a PNG cut-out reads as the object, not a rectangle. Returns the
// texel alpha so the surviving edge stays crisp.
@fragment
fn fs_painting_alpha(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex_color = textureSample(painting_tex, painting_samp, in.uv);
    if (tex_color.a < 0.5) {
        discard;
    }
    let sun_dir = normalize(camera.sun_dir.xyz);
    let brightness = camera.sun_dir.w;
    let sun_color = vec3<f32>(1.0, 0.98, 0.9) * brightness;
    let ambient = vec3<f32>(0.45, 0.46, 0.48) + vec3<f32>(0.4, 0.41, 0.42) * brightness;
    let ndotl = max(dot(normalize(in.normal), sun_dir), 0.0);
    let lit = tex_color.rgb * (ambient + sun_color * ndotl * 0.25);

    let dist = distance(in.world_pos, camera.camera_pos.xyz);
    let fog_start = camera.fog.x;
    let fog_end = camera.fog.y;
    let fog_color = sky_horizon();
    let fog_factor = clamp((dist - fog_start) / (fog_end - fog_start), 0.0, 1.0);
    let final_color = mix(lit, fog_color, fog_factor);
    return vec4<f32>(apply_user_brightness(final_color), tex_color.a);
}

@fragment
fn fs_water(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex_color = textureSample(block_textures, block_sampler, in.uv, i32(in.tex_layer));
    // The water look (§4.7b): WATER_COLOUR, rippled by the texture's own pattern,
    // lit by the one light rule (§4.7) like every other surface, sky channel
    // included, so open water by day is a clear blue, not the 0.08 floor.
    let ripple = dot(tex_color.rgb, LUMA) / WATER_TEX_LUMA;
    let lit = bloom_grade(WATER_COLOUR * ripple * world_light(in.normal, carried_block(in.world_pos, in.light), in.sky_light), in.world_pos.xz);

    let dist = distance(in.world_pos, camera.camera_pos.xyz);
    var final_color: vec3<f32>;
    if camera_underwater() {
        // The surface seen from below fades into the same blue as everything else.
        final_color = underwater_fog(lit, dist);
    } else {
        // Its own nearer distance pair (fog.zw), into the horizon like the land.
        let fog_factor = clamp((dist - camera.fog.z) / (camera.fog.w - camera.fog.z), 0.0, 1.0);
        final_color = mix(lit, sky_horizon(), fog_factor);
    }
    return vec4<f32>(apply_user_brightness(final_color), WATER_ALPHA);
}

// Only fully opaque texels write depth. Holes and partly translucent glass
// retain the previous terrain depth, so water behind them stays visible.
@fragment
fn fs_solid_depth(in: VertexOutput) -> @location(0) vec4<f32> {
    let alpha = sample_block(in).a;
    if (alpha < 0.9999) { discard; }
    return vec4<f32>(0.0);
}

// Transparent-solid fragment (#131) — glass + other solid+transparent blocks.
// Same lighting + fog as fs_main, but it OUTPUTS THE TEXTURE'S OWN ALPHA (so
// glass's translucent edges read as glass) and runs in the alpha-blended,
// depth-read-only transparent pass. The near-zero-alpha discard means a future
// cutout-alpha leaf texture renders as see-through holes ("fancy" leaves) with
// no extra plumbing.
@fragment
fn fs_transparent(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex_color = sample_block(in);
    if (tex_color.a < 0.04) { discard; }

    // Solid transparent surfaces receive the same two channels as terrain and
    // the same light rule (Spec 03 §4.7).
    let leaves = canopy_colour(in, tex_color.rgb);
    let lit = bloom_grade(torch_tone(leaves, in.normal, carried_block(in.world_pos, in.light), in.sky_light) * world_light(in.normal, carried_block(in.world_pos, in.light), in.sky_light), in.world_pos.xz);
    let final_color = world_fog(lit, in.world_pos, in.sky_light);
    return vec4<f32>(apply_user_brightness(final_color), tex_color.a);
}

// --- Spec 39 Phase 5: render-scale blit ---
// --- Particle billboards (2026-07-05) ---
// Vertex buffer 0: the shared unit quad (PlantGeoVertex — local xy in
// [-0.5, 0.5], z 0, uv). Vertex buffer 1 (per instance): world pos + size
// (one vec4), colour, texture layer. The quad is expanded toward the camera
// with cam_right/cam_up, so every particle faces the viewport's own eye.
struct ParticleVertexInput {
    @location(0) local: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) pos_size: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) tex_layer: u32,
};

struct ParticleOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) tex_layer: u32,
};

@vertex
fn vs_particle(in: ParticleVertexInput) -> ParticleOutput {
    var out: ParticleOutput;
    let centre = in.pos_size.xyz;
    let size = in.pos_size.w;
    let world = centre
        + camera.cam_right.xyz * (in.local.x * size * 2.0)
        + camera.cam_up.xyz * (in.local.y * size * 2.0);
    out.clip_position = camera.view_proj * vec4<f32>(world, 1.0);
    out.uv = in.uv;
    out.color = in.color;
    out.tex_layer = in.tex_layer;
    return out;
}

@fragment
fn fs_particle(in: ParticleOutput) -> @location(0) vec4<f32> {
    let tex = textureSample(block_textures, block_sampler, in.uv, i32(in.tex_layer));
    // Night factor: particles dim with the sky so rain/smoke doesn't glow in
    // the dark (sun_dir.w = sky brightness; floor keeps embers readable).
    let night = mix(0.35, 1.0, camera.sun_dir.w);
    let a = tex.a * in.color.a;
    if (a < 0.01) {
        discard;
    }
    return vec4<f32>(tex.rgb * in.color.rgb * night, a);
}

// Upscales the offscreen world target (rendered at render_scale × resolution)
// to the full-resolution surface. Fullscreen triangle, no vertex buffer.
struct BlitOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_blit(@builtin(vertex_index) vid: u32) -> BlitOut {
    var out: BlitOut;
    // Oversized triangle covering the screen: uv (0,0),(2,0),(0,2).
    let x = f32((vid << 1u) & 2u);
    let y = f32(vid & 2u);
    out.uv = vec2<f32>(x, y);
    out.clip = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    return out;
}

@group(0) @binding(0) var blit_tex: texture_2d<f32>;
@group(0) @binding(1) var blit_samp: sampler;

@fragment
fn fs_blit(in: BlitOut) -> @location(0) vec4<f32> {
    return textureSample(blit_tex, blit_samp, in.uv);
}
