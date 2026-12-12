//! Particle framework (2026-07-05) — the "grows a particle framework" that
//! three systems were explicitly waiting on (explosion.rs, block_interact.rs,
//! hud_ui.rs rain).
//!
//! CPU-simulated pool → GPU-instanced camera-facing billboards. STRICTLY
//! client-side visual: no protocol, no save, no server involvement — the sim
//! runs per-FRAME with real dt (not the 20 TPS tick), capacity is gated by
//! `GraphicsSettings.particles` (Off / Reduced / Full), and everything is
//! deterministic (position+seed hashes, no RNG — house discipline).
//!
//! Feel knobs live in the constants below — the playtest tunes them.

use glam::Vec3;

use crate::block;

/// Pool capacity per graphics level. Off disables the system entirely (the
/// legacy 2D rain streak overlay stays in that mode).
pub const CAP_REDUCED: usize = 512;
pub const CAP_FULL: usize = 2048;

/// Gravity for heavy particles (chips, embers, splash), blocks/s².
const GRAVITY: f32 = 18.0;
/// Air drag per second (velocity multiplier ≈ drag^dt).
const DRAG_PER_SEC: f32 = 0.55;
/// Rain fall speed, blocks/s.
const RAIN_FALL: f32 = 22.0;
/// Snow fall speed, blocks/s.
const SNOW_FALL: f32 = 1.6;

/// Murmur-style avalanche (the growth.rs lesson: plain xors keep parity).
fn hash(seed: u64) -> u64 {
    let mut h = seed;
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^ (h >> 33)
}

/// Deterministic float in [-1, 1) from (seed, lane).
fn jitter(seed: u64, lane: u64) -> f32 {
    let h = hash(seed.wrapping_add(lane.wrapping_mul(0x9E37_79B9_7F4A_7C15)));
    ((h & 0xFFFF) as f32 / 32768.0) - 1.0
}

/// Deterministic float in [0, 1).
fn unit(seed: u64, lane: u64) -> f32 {
    (jitter(seed, lane) + 1.0) * 0.5
}

/// Firefly blink: 0 (dark) to 1 (lit) over a mote's life. A rounded pulse, off
/// for about a third of each cycle. The phase is taken from `max_life`.
fn blink_factor(rate: f32, max_life: f32, life: f32) -> f32 {
    let phase = (max_life * 7.31).fract() * std::f32::consts::TAU;
    let wave = 0.5 + 0.5 * ((max_life - life) * rate * std::f32::consts::TAU + phase).sin();
    ((wave - 0.35) / 0.65).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Debug)]
pub struct Particle {
    pub pos: Vec3,
    pub vel: Vec3,
    /// Seconds remaining.
    pub life: f32,
    /// Starting life (drives the fade curve).
    pub max_life: f32,
    /// World-space half-extent of the billboard.
    pub size: f32,
    pub color: [f32; 4],
    pub tex_layer: u32,
    /// Fraction of [`GRAVITY`] applied (0 = floats, 1 = falls hard).
    pub gravity: f32,
    /// 0 = no drag, 1 = full [`DRAG_PER_SEC`].
    pub drag: f32,
    /// Dies on crossing below this Y (snow, splashes).
    pub kill_y: f32,
    /// Smoke-style growth: size multiplier per second (0 = constant size).
    pub grow: f32,
    /// Firefly blink: pulses per second (0 = steady). Modulates alpha, and a
    /// blinking mote is a light of its own, so it is never dimmed by the dark
    /// around it. The phase comes from `max_life`, which is unique per mote.
    pub blink: f32,
}

/// The texture is not a reliable way to decide what to keep. For
/// example snowflakes and smoke share the same layer.
struct LiveParticle {
    particle: Particle,
    drifting: bool,
}

pub struct ParticleSystem {
    pool: Vec<LiveParticle>,
    cap: usize,
    reduce_motion: bool,
}

impl Default for ParticleSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl ParticleSystem {
    pub fn new() -> Self {
        Self { pool: Vec::new(), cap: CAP_FULL, reduce_motion: false }
    }

    /// Apply the graphics setting. Off clears the pool immediately.
    pub fn set_cap(&mut self, level: crate::graphics_settings::ParticleLevel) {
        use crate::graphics_settings::ParticleLevel as L;
        self.cap = match level {
            L::Off => 0,
            L::Reduced => CAP_REDUCED,
            L::Full => CAP_FULL,
        };
        if self.pool.len() > self.cap {
            self.pool.truncate(self.cap);
        }
    }

    /// No production caller — tested directly.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn live(&self) -> usize {
        self.pool.len()
    }

    pub fn is_enabled(&self) -> bool {
        self.cap > 0
    }

    /// True when ambient emitters should halve their rates (Reduced tier).
    pub fn is_reduced(&self) -> bool {
        self.cap == CAP_REDUCED
    }

    pub fn clear(&mut self) {
        self.pool.clear();
    }

    /// Remove even the long-lived snow and fireflies on the first frame
    /// after a change. Keep action feedback such as smoke, chips and bolts.
    pub(crate) fn set_reduce_motion(&mut self, enabled: bool) {
        if enabled && !self.reduce_motion {
            self.pool.retain(|p| !p.drifting);
        }
        self.reduce_motion = enabled;
    }

    fn spawn(&mut self, particle: Particle) {
        if self.pool.len() < self.cap {
            self.pool.push(LiveParticle { particle, drifting: false });
        }
    }

    fn drift(&mut self, particle: Particle) {
        if !self.reduce_motion && self.pool.len() < self.cap {
            self.pool.push(LiveParticle { particle, drifting: true });
        }
    }

    // ── Burst emitters (deterministic per seed) ────────────────────────

    /// Block-break chips: block-coloured squares thrown out and down.
    pub fn burst_chips(&mut self, pos: Vec3, color: [f32; 3], n: usize, seed: u64) {
        for i in 0..n as u64 {
            self.spawn(Particle {
                pos: pos + Vec3::new(jitter(seed, i * 3) * 0.3, unit(seed, i * 3 + 1) * 0.4, jitter(seed, i * 3 + 2) * 0.3),
                vel: Vec3::new(jitter(seed, i * 5) * 2.5, 2.0 + unit(seed, i * 5 + 1) * 2.5, jitter(seed, i * 5 + 2) * 2.5),
                life: 0.4 + unit(seed, i * 7) * 0.4,
                max_life: 0.8,
                size: 0.05 + unit(seed, i * 11) * 0.04,
                color: [color[0], color[1], color[2], 1.0],
                tex_layer: block::TEX_PARTICLE_CHIP,
                gravity: 1.0,
                drag: 0.4,
                kill_y: f32::MIN,
                grow: 0.0,
                blink: 0.0,
            });
        }
    }

    /// Crumbs from a bite of food (Spec 05 §6.4.2): `n` tiny flecks, each in
    /// one of `colours` (the colours of the texels the bite took off), loosed
    /// from `pos` with a small outward and upward push and then falling under
    /// full gravity. Smaller and gentler than block chips.
    pub fn burst_crumbs(&mut self, pos: Vec3, colours: &[[f32; 3]], n: usize, seed: u64) {
        if colours.is_empty() {
            return;
        }
        for i in 0..n as u64 {
            let c = colours[(i as usize + seed as usize) % colours.len()];
            self.spawn(Particle {
                pos: pos + Vec3::new(jitter(seed, i * 3) * 0.06, jitter(seed, i * 3 + 1) * 0.03, jitter(seed, i * 3 + 2) * 0.06),
                vel: Vec3::new(jitter(seed, i * 5) * 0.9, 0.3 + unit(seed, i * 5 + 1) * 0.8, jitter(seed, i * 5 + 2) * 0.9),
                life: 0.45 + unit(seed, i * 7) * 0.35,
                max_life: 0.8,
                size: 0.018 + unit(seed, i * 11) * 0.017,
                color: [c[0], c[1], c[2], 1.0],
                tex_layer: block::TEX_PARTICLE_CHIP,
                gravity: 1.0,
                drag: 0.3,
                kill_y: f32::MIN,
                grow: 0.0,
                blink: 0.0,
            });
        }
    }

    /// Block-break chips sampling the block's OWN texture (mini block faces,
    /// reads better than a flat tint at 16 px). Explosion debris keeps the
    /// flat-colour variant.
    pub fn burst_chips_textured(&mut self, pos: Vec3, tex_layer: u32, n: usize, seed: u64) {
        for i in 0..n as u64 {
            self.spawn(Particle {
                pos: pos + Vec3::new(jitter(seed, i * 3) * 0.3, unit(seed, i * 3 + 1) * 0.4, jitter(seed, i * 3 + 2) * 0.3),
                vel: Vec3::new(jitter(seed, i * 5) * 2.5, 2.0 + unit(seed, i * 5 + 1) * 2.5, jitter(seed, i * 5 + 2) * 2.5),
                life: 0.4 + unit(seed, i * 7) * 0.4,
                max_life: 0.8,
                size: 0.05 + unit(seed, i * 11) * 0.04,
                color: [1.0, 1.0, 1.0, 1.0],
                tex_layer,
                gravity: 1.0,
                drag: 0.4,
                kill_y: f32::MIN,
                grow: 0.0,
                blink: 0.0,
            });
        }
    }

    /// Lightning bolt: a bright white-blue column of sparks from the strike
    /// point up into the sky, gone in a blink (the flash carries the drama).
    pub fn bolt(&mut self, ground: Vec3, height: f32, seed: u64) {
        let steps = height as u64;
        for i in 0..steps {
            let sway = jitter(seed, i) * 0.35;
            self.spawn(Particle {
                pos: ground + Vec3::new(sway, i as f32, jitter(seed, i + 97) * 0.35),
                vel: Vec3::ZERO,
                life: 0.18 + unit(seed, i + 41) * 0.08,
                max_life: 0.26,
                size: 0.16,
                color: [0.92, 0.95, 1.0, 1.0],
                tex_layer: block::TEX_PARTICLE_SPARK,
                gravity: 0.0,
                drag: 0.0,
                kill_y: f32::MIN,
                grow: 0.0,
                blink: 0.0,
            });
        }
    }

    /// Rising, growing, fading smoke.
    pub fn burst_smoke(&mut self, pos: Vec3, n: usize, seed: u64) {
        for i in 0..n as u64 {
            self.spawn(Particle {
                pos: pos + Vec3::new(jitter(seed, i * 3) * 0.25, unit(seed, i * 3 + 1) * 0.2, jitter(seed, i * 3 + 2) * 0.25),
                vel: Vec3::new(jitter(seed, i * 5) * 0.3, 0.8 + unit(seed, i * 5 + 1) * 0.6, jitter(seed, i * 5 + 2) * 0.3),
                life: 1.5 + unit(seed, i * 7),
                max_life: 2.5,
                size: 0.10 + unit(seed, i * 11) * 0.06,
                color: [0.25, 0.24, 0.23, 0.55],
                tex_layer: block::TEX_PARTICLE_SOFT,
                gravity: 0.0,
                drag: 0.15,
                kill_y: f32::MIN,
                grow: 0.35,
                blink: 0.0,
            });
        }
    }

    /// Fire embers — bright sparks that pop up and rain back down.
    pub fn burst_embers(&mut self, pos: Vec3, n: usize, seed: u64) {
        for i in 0..n as u64 {
            self.spawn(Particle {
                pos: pos + Vec3::new(jitter(seed, i * 3) * 0.3, 0.2, jitter(seed, i * 3 + 2) * 0.3),
                vel: Vec3::new(jitter(seed, i * 5) * 1.2, 2.5 + unit(seed, i * 5 + 1) * 2.0, jitter(seed, i * 5 + 2) * 1.2),
                life: 0.5 + unit(seed, i * 7) * 0.5,
                max_life: 1.0,
                size: 0.03,
                color: [1.0, 0.62, 0.18, 1.0],
                tex_layer: block::TEX_PARTICLE_SPARK,
                gravity: 0.55,
                drag: 0.2,
                kill_y: f32::MIN,
                grow: 0.0,
                blink: 0.0,
            });
        }
    }

    /// Trial finished — bright, many-coloured sparks thrown up round the player
    /// that drift slowly down (the moment before a postcard is taken).
    pub fn burst_confetti(&mut self, pos: Vec3, n: usize, seed: u64) {
        const COLOURS: [[f32; 3]; 6] = [
            [1.0, 0.82, 0.30],
            [0.45, 0.85, 1.0],
            [1.0, 0.45, 0.55],
            [0.55, 1.0, 0.55],
            [0.85, 0.6, 1.0],
            [1.0, 0.65, 0.25],
        ];
        for i in 0..n as u64 {
            let c = COLOURS[(i as usize) % COLOURS.len()];
            self.spawn(Particle {
                pos: pos + Vec3::new(jitter(seed, i * 3) * 1.2, unit(seed, i * 3 + 1) * 0.6, jitter(seed, i * 3 + 2) * 1.2),
                vel: Vec3::new(jitter(seed, i * 5) * 2.4, 3.0 + unit(seed, i * 5 + 1) * 3.0, jitter(seed, i * 5 + 2) * 2.4),
                life: 1.4 + unit(seed, i * 7) * 1.0,
                max_life: 2.4,
                size: 0.08 + unit(seed, i * 11) * 0.06,
                color: [c[0], c[1], c[2], 1.0],
                tex_layer: block::TEX_PARTICLE_SPARK,
                gravity: 0.35,
                drag: 0.9,
                kill_y: f32::MIN,
                grow: 0.0,
                blink: 0.0,
            });
        }
    }

    /// Water splash — white-blue droplets out and up.
    pub fn burst_splash(&mut self, pos: Vec3, n: usize, seed: u64) {
        for i in 0..n as u64 {
            self.spawn(Particle {
                pos: pos + Vec3::new(jitter(seed, i * 3) * 0.35, 0.05, jitter(seed, i * 3 + 2) * 0.35),
                vel: Vec3::new(jitter(seed, i * 5) * 2.0, 2.2 + unit(seed, i * 5 + 1) * 1.8, jitter(seed, i * 5 + 2) * 2.0),
                life: 0.35 + unit(seed, i * 7) * 0.25,
                max_life: 0.6,
                size: 0.045,
                color: [0.75, 0.85, 1.0, 0.9],
                tex_layer: block::TEX_PARTICLE_SOFT,
                gravity: 1.0,
                drag: 0.25,
                kill_y: pos.y - 0.3,
                grow: 0.0,
                blink: 0.0,
            });
        }
    }

    /// Small directional puff (dispenser muzzle, arrow loose).
    pub fn puff(&mut self, pos: Vec3, dir: Vec3, n: usize, seed: u64) {
        for i in 0..n as u64 {
            self.spawn(Particle {
                pos,
                vel: dir * (1.5 + unit(seed, i * 5) * 1.0)
                    + Vec3::new(jitter(seed, i * 3) * 0.5, jitter(seed, i * 3 + 1) * 0.5, jitter(seed, i * 3 + 2) * 0.5),
                life: 0.25 + unit(seed, i * 7) * 0.15,
                max_life: 0.4,
                size: 0.06,
                color: [0.8, 0.8, 0.8, 0.6],
                tex_layer: block::TEX_PARTICLE_SOFT,
                gravity: 0.0,
                drag: 0.6,
                kill_y: f32::MIN,
                grow: 0.4,
                blink: 0.0,
            });
        }
    }

    /// Sapling-growth poof — fresh green motes.
    pub fn poof_green(&mut self, pos: Vec3, n: usize, seed: u64) {
        for i in 0..n as u64 {
            self.spawn(Particle {
                pos: pos + Vec3::new(jitter(seed, i * 3) * 0.4, unit(seed, i * 3 + 1) * 0.8, jitter(seed, i * 3 + 2) * 0.4),
                vel: Vec3::new(jitter(seed, i * 5) * 0.6, 0.5 + unit(seed, i * 5 + 1) * 0.8, jitter(seed, i * 5 + 2) * 0.6),
                life: 0.6 + unit(seed, i * 7) * 0.5,
                max_life: 1.1,
                size: 0.05,
                color: [0.45, 0.85, 0.35, 0.9],
                tex_layer: block::TEX_PARTICLE_SOFT,
                gravity: 0.05,
                drag: 0.3,
                kill_y: f32::MIN,
                grow: 0.1,
                blink: 0.0,
            });
        }
    }

    /// Flame licks — small orange motes that rise from a lit hearth and fade (Tier 3 S2, the lit
    /// Hearth). Soft like the smoke, warm like the embers, and gone inside a second.
    pub fn flame(&mut self, pos: Vec3, n: usize, seed: u64) {
        for i in 0..n as u64 {
            self.spawn(Particle {
                pos: pos + Vec3::new(jitter(seed, i * 3) * 0.28, unit(seed, i * 3 + 1) * 0.15, jitter(seed, i * 3 + 2) * 0.28),
                vel: Vec3::new(jitter(seed, i * 5) * 0.25, 0.9 + unit(seed, i * 5 + 1) * 0.7, jitter(seed, i * 5 + 2) * 0.25),
                life: 0.5 + unit(seed, i * 7) * 0.35,
                max_life: 0.85,
                size: 0.11 + unit(seed, i * 11) * 0.05,
                color: [1.0, 0.55, 0.14, 0.85],
                tex_layer: block::TEX_PARTICLE_SOFT,
                gravity: 0.0,
                drag: 0.2,
                kill_y: f32::MIN,
                grow: -0.3,
                blink: 0.0,
            });
        }
    }

    /// Bee trail mote: a tiny golden speck that hangs briefly where the bee
    /// just was.
    pub fn bee_mote(&mut self, pos: Vec3, seed: u64) {
        self.spawn(Particle {
            pos: pos + Vec3::new(jitter(seed, 1) * 0.1, jitter(seed, 2) * 0.1, jitter(seed, 3) * 0.1),
            vel: Vec3::new(0.0, -0.15, 0.0),
            life: 0.5 + unit(seed, 4) * 0.3,
            max_life: 0.8,
            size: 0.025,
            color: [1.0, 0.85, 0.35, 0.8],
            tex_layer: block::TEX_PARTICLE_SOFT,
            gravity: 0.0,
            drag: 0.0,
            kill_y: f32::MIN,
            grow: 0.0,
            blink: 0.0,
        });
    }

    /// Hammer mote (Tier 3 S7, a crew at work): a small bright spark that pops up over a villager's head
    /// and falls back, as if from a hammer swing. Presentation only.
    pub fn hammer_mote(&mut self, pos: Vec3, seed: u64) {
        self.spawn(Particle {
            pos: pos + Vec3::new(jitter(seed, 1) * 0.15, 0.0, jitter(seed, 2) * 0.15),
            vel: Vec3::new(jitter(seed, 3) * 0.6, 1.8 + unit(seed, 4) * 0.6, jitter(seed, 5) * 0.6),
            life: 0.45 + unit(seed, 6) * 0.2,
            max_life: 0.65,
            size: 0.04,
            color: [1.0, 0.88, 0.55, 1.0],
            tex_layer: block::TEX_PARTICLE_SOFT,
            gravity: 1.0,
            drag: 0.3,
            kill_y: f32::MIN,
            grow: 0.0,
            blink: 0.0,
        });
    }

    /// Pollen mote (living world, daytime): a pale speck that drifts slowly
    /// on the air and fades out. Gentle and sparse; it says "this place is
    /// alive" and nothing more.
    pub fn pollen_mote(&mut self, pos: Vec3, seed: u64) {
        self.drift(Particle {
            pos,
            vel: Vec3::new(
                0.10 + jitter(seed, 1) * 0.10,
                0.02 + unit(seed, 2) * 0.06,
                jitter(seed, 3) * 0.12,
            ),
            life: 6.0 + unit(seed, 4) * 4.0,
            max_life: 10.0,
            size: 0.022 + unit(seed, 5) * 0.012,
            color: [1.0, 0.96, 0.7, 0.6],
            tex_layer: block::TEX_PARTICLE_SOFT,
            gravity: 0.0,
            drag: 0.0,
            kill_y: f32::MIN,
            grow: 0.0,
            blink: 0.0,
        });
    }

    /// Firefly (living world, night): a yellow-green glow that wanders and
    /// blinks (alpha pulses about 0.7 times a second, each mote on its own
    /// phase).
    pub fn firefly(&mut self, pos: Vec3, seed: u64) {
        let life = 7.0 + unit(seed, 4) * 5.0;
        self.drift(Particle {
            pos,
            vel: Vec3::new(jitter(seed, 1) * 0.25, jitter(seed, 2) * 0.10, jitter(seed, 3) * 0.25),
            life,
            max_life: life,
            size: 0.04,
            color: [0.78, 1.0, 0.3, 0.95],
            tex_layer: block::TEX_PARTICLE_SOFT,
            gravity: 0.0,
            drag: 0.0,
            kill_y: f32::MIN,
            grow: 0.0,
            blink: 0.55 + unit(seed, 6) * 0.3,
        });
    }

    /// One rain streak. The live column check in `tick_world` keeps it
    /// out of shelter, including on its first frame.
    pub fn rain_streak(&mut self, spawn: Vec3) {
        self.drift(Particle {
            pos: spawn,
            vel: Vec3::new(0.0, -RAIN_FALL, 0.0),
            life: 3.0,
            max_life: 3.0,
            size: 0.09,
            color: [0.62, 0.72, 0.92, 0.55],
            tex_layer: block::TEX_PARTICLE_STREAK,
            gravity: 0.0,
            drag: 0.0,
            kill_y: f32::MIN,
            grow: 0.0,
            blink: 0.0,
        });
    }

    /// One drifting snowflake (ambient tundra/mountain weather).
    pub fn snow_flake(&mut self, spawn: Vec3, kill_y: f32, seed: u64) {
        self.drift(Particle {
            pos: spawn,
            vel: Vec3::new(jitter(seed, 1) * 0.4, -SNOW_FALL - unit(seed, 2) * 0.6, jitter(seed, 3) * 0.4),
            life: 14.0,
            max_life: 14.0,
            size: 0.035,
            color: [0.95, 0.96, 1.0, 0.85],
            tex_layer: block::TEX_PARTICLE_SOFT,
            gravity: 0.0,
            drag: 0.0,
            kill_y,
            grow: 0.0,
            blink: 0.0,
        });
    }

    // ── Simulation + instance build ────────────────────────────────────

    /// A fast drop can skip a whole cell in a slow frame. Check the
    /// column above its lower edge so no drop survives below a new roof.
    pub(crate) fn tick_world(
        &mut self,
        dt: f32,
        world: &crate::world::World,
        registry: &block::BlockRegistry,
        raining: bool,
    ) {
        self.tick(dt, |p| {
            if p.tex_layer == block::TEX_PARTICLE_STREAK {
                !raining || !crate::rain::exposed(world, registry, p.pos - Vec3::Y * p.size)
            } else {
                let cell = p.pos.floor().as_ivec3();
                registry.is_solid(world.get_block(cell.x, cell.y, cell.z))
            }
        });
    }

    /// Advance the pool by `dt` seconds (call per frame, clamp dt upstream).
    fn tick(&mut self, dt: f32, collides: impl Fn(&Particle) -> bool) {
        let mut i = 0;
        while i < self.pool.len() {
            let p = &mut self.pool[i].particle;
            p.life -= dt;
            p.vel.y -= GRAVITY * p.gravity * dt;
            let drag = 1.0 - (1.0 - DRAG_PER_SEC) * p.drag * dt;
            p.vel *= drag.clamp(0.0, 1.0);
            p.pos += p.vel * dt;
            if p.grow > 0.0 {
                p.size += p.size * p.grow * dt;
            }
            let dead = p.life <= 0.0 || p.pos.y < p.kill_y || collides(p);
            if dead {
                self.pool.swap_remove(i);
            } else {
                i += 1;
            }
        }
    }

    /// Build the GPU instances for every live particle. Alpha fades out over
    /// the final 40% of life so nothing pops. `light_at` returns the local
    /// effective light 0..=15 — particles in a dark cave dim instead of
    /// glowing (sparks/embers are exempt: they ARE light sources visually).
    /// Pass `|_, _, _| 15` for full-bright (tests).
    pub fn instances(
        &self,
        light_at: impl Fn(i32, i32, i32) -> u8,
        out: &mut Vec<crate::mesh::ParticleInstance>,
    ) {
        out.clear();
        for LiveParticle { particle: p, .. } in &self.pool {
            let frac = (p.life / p.max_life).clamp(0.0, 1.0);
            let mut alpha = p.color[3] * (frac / 0.4).min(1.0);
            if p.blink > 0.0 {
                alpha *= blink_factor(p.blink, p.max_life, p.life);
            }
            let lit = if p.tex_layer == block::TEX_PARTICLE_SPARK || p.blink > 0.0 {
                1.0
            } else {
                let l = light_at(
                    p.pos.x.floor() as i32,
                    p.pos.y.floor() as i32,
                    p.pos.z.floor() as i32,
                ) as f32
                    / 15.0;
                l.max(0.25)
            };
            out.push(crate::mesh::ParticleInstance {
                pos: [p.pos.x, p.pos.y, p.pos.z],
                size: p.size,
                color: [p.color[0] * lit, p.color[1] * lit, p.color[2] * lit, alpha],
                tex_layer: p.tex_layer,
                _pad: [0; 3],
            });
        }
    }
}

/// Public deterministic jitter in [-1, 1) for ambient spawn scatter (the
/// game-loop weather emitters).
pub fn ambient_jitter(seed: u64, lane: u64) -> f32 {
    jitter(seed, lane)
}

/// Where a falling weather particle spawned at `(x, from_y, z)` should die:
/// the top surface of the first non-air block below (roofs shelter interiors),
/// or far below if the column is open all the way down.
pub fn surface_kill_y(world: &crate::world::World, x: f32, from_y: f32, z: f32) -> f32 {
    let (bx, bz) = (x.floor() as i32, z.floor() as i32);
    let start = from_y.floor() as i32;
    for y in (start - 64..=start).rev() {
        if world.get_block(bx, y, bz) != block::AIR {
            return y as f32 + 1.05;
        }
    }
    from_y - 80.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphics_settings::ParticleLevel;

    #[test]
    fn cap_is_respected_and_off_disables() {
        let mut ps = ParticleSystem::new();
        ps.set_cap(ParticleLevel::Reduced);
        for k in 0..CAP_REDUCED + 200 {
            ps.burst_chips(Vec3::ZERO, [1.0, 0.0, 0.0], 1, k as u64);
        }
        assert_eq!(ps.live(), CAP_REDUCED, "reduced cap holds");
        ps.set_cap(ParticleLevel::Off);
        assert_eq!(ps.live(), 0, "off clears the pool");
        ps.burst_smoke(Vec3::ZERO, 8, 1);
        assert_eq!(ps.live(), 0, "off spawns nothing");
        assert!(!ps.is_enabled());
    }

    #[test]
    fn particles_expire_by_life_and_by_kill_y() {
        let mut ps = ParticleSystem::new();
        ps.snow_flake(Vec3::new(0.0, 10.5, 0.0), 10.0, 1);
        ps.burst_chips(Vec3::ZERO, [0.5; 3], 1, 7);
        assert_eq!(ps.live(), 2);
        // 1 s: the flake crosses kill_y=10; the chip (max
        // life 0.8s) times out.
        for _ in 0..60 {
            ps.tick(1.0 / 60.0, |_| false);
        }
        assert_eq!(ps.live(), 0, "both expiry paths fire");
    }

    #[test]
    fn rain_checks_tall_and_new_roofs_without_hiding_the_view_outside() {
        let registry = block::BlockRegistry::new();
        for level in [ParticleLevel::Full, ParticleLevel::Reduced] {
            let mut world = crate::world::World::new();
            let mut ps = ParticleSystem::new();
            ps.set_cap(level);
            world.set_block(0, 110, 0, block::GLASS);
            for x in 0..3 {
                ps.rain_streak(Vec3::new(x as f32 + 0.5, 74.0, 0.5));
            }
            ps.tick_world(0.01, &world, &registry, true);
            assert_eq!(ps.live(), 2, "a tall ceiling stops a drop born underneath it");
            world.set_block(1, 72, 0, block::STONE);
            ps.tick_world(0.1, &world, &registry, true);
            assert_eq!(ps.live(), 1, "a slow frame cannot skip through a newly placed roof");
            assert_eq!(ps.pool[0].particle.pos.x, 2.5);
            world.set_block(2, 90, 0, block::STONE);
            ps.tick_world(0.01, &world, &registry, true);
            assert_eq!(ps.live(), 0, "a new roof clears rain already beneath it");
            ps.rain_streak(Vec3::new(3.5, 74.0, 0.5));
            ps.tick_world(0.01, &world, &registry, false);
            assert_eq!(ps.live(), 0, "clearing the weather stops the last few drops");
        }
    }

    #[test]
    fn bursts_are_deterministic_per_seed() {
        let mut a = ParticleSystem::new();
        let mut b = ParticleSystem::new();
        a.burst_embers(Vec3::new(1.0, 2.0, 3.0), 6, 42);
        b.burst_embers(Vec3::new(1.0, 2.0, 3.0), 6, 42);
        let (mut ia, mut ib) = (Vec::new(), Vec::new());
        a.instances(|_, _, _| 15, &mut ia);
        b.instances(|_, _, _| 15, &mut ib);
        assert_eq!(ia.len(), 6);
        for (x, y) in ia.iter().zip(ib.iter()) {
            assert_eq!(x.pos, y.pos);
            assert_eq!(x.color, y.color);
        }
        let mut c = ParticleSystem::new();
        c.burst_embers(Vec3::new(1.0, 2.0, 3.0), 6, 43);
        let mut ic = Vec::new();
        c.instances(|_, _, _| 15, &mut ic);
        assert_ne!(ia[0].pos, ic[0].pos, "different seed differs");
    }

    #[test]
    fn flame_licks_rise_and_are_deterministic_per_seed() {
        let mut a = ParticleSystem::new();
        let mut b = ParticleSystem::new();
        a.flame(Vec3::new(1.0, 2.0, 3.0), 3, 9);
        b.flame(Vec3::new(1.0, 2.0, 3.0), 3, 9);
        assert_eq!(a.live(), 3);
        let (mut ia, mut ib) = (Vec::new(), Vec::new());
        a.instances(|_, _, _| 15, &mut ia);
        b.instances(|_, _, _| 15, &mut ib);
        for (x, y) in ia.iter().zip(ib.iter()) {
            assert_eq!(x.pos, y.pos);
        }
        a.tick(0.25, |_| false);
        let mut later = Vec::new();
        a.instances(|_, _, _| 15, &mut later);
        assert!(later.iter().zip(ia.iter()).all(|(l, f)| l.pos[1] > f.pos[1]), "flame rises");
        a.tick(1.5, |_| false);
        assert_eq!(a.live(), 0, "and is gone within two seconds");
    }

    #[test]
    fn bolt_and_textured_chips_spawn_expected_counts() {
        let mut ps = ParticleSystem::new();
        ps.bolt(Vec3::new(0.5, 64.0, 0.5), 40.0, 7);
        assert_eq!(ps.live(), 40, "one spark per block of bolt height");
        let mut ic = Vec::new();
        ps.instances(|_, _, _| 15, &mut ic);
        assert!(ic.iter().all(|i| i.tex_layer == crate::block::TEX_PARTICLE_SPARK));
        let mut ps2 = ParticleSystem::new();
        ps2.burst_chips_textured(Vec3::ZERO, 123, 10, 9);
        let mut ic2 = Vec::new();
        ps2.instances(|_, _, _| 15, &mut ic2);
        assert_eq!(ic2.len(), 10);
        assert!(
            ic2.iter().all(|i| i.tex_layer == 123 && i.color[0] == 1.0),
            "textured chips sample the block's layer untinted"
        );
        // Bolt sparks die fast (the flash carries the drama, not lingering dots).
        for _ in 0..30 {
            ps.tick(1.0 / 60.0, |_| false);
        }
        assert_eq!(ps.live(), 0, "bolt gone within half a second");
    }

    #[test]
    fn wall_collision_kills_particles() {
        let mut ps = ParticleSystem::new();
        ps.burst_chips(Vec3::new(0.5, 10.5, 0.5), [1.0; 3], 4, 3);
        // Everything above y=10 counts as solid → chips die on first tick.
        ps.tick(0.05, |p| p.pos.y >= 10.0);
        assert_eq!(ps.live(), 0, "chips fly into the wall and die");
    }

    #[test]
    fn dark_caves_dim_particles_but_sparks_stay_bright() {
        let mut ps = ParticleSystem::new();
        ps.burst_smoke(Vec3::ZERO, 1, 5);
        ps.burst_embers(Vec3::ZERO, 1, 5);
        let mut dark = Vec::new();
        ps.instances(|_, _, _| 0, &mut dark);
        let mut lit = Vec::new();
        ps.instances(|_, _, _| 15, &mut lit);
        let (smoke_i, spark_i) = if dark[0].tex_layer == crate::block::TEX_PARTICLE_SPARK {
            (1, 0)
        } else {
            (0, 1)
        };
        assert!(
            dark[smoke_i].color[0] < lit[smoke_i].color[0],
            "smoke dims in the dark"
        );
        assert_eq!(
            dark[spark_i].color[0], lit[spark_i].color[0],
            "embers/sparks are their own light source"
        );
    }

    #[test]
    fn alpha_fades_toward_end_of_life() {
        let mut ps = ParticleSystem::new();
        ps.burst_smoke(Vec3::ZERO, 1, 9);
        let mut early = Vec::new();
        ps.instances(|_, _, _| 15, &mut early);
        // Age the particle to its final 10% of life.
        let p_life = {
            let mut l = 0.0;
            for _ in 0..2000 {
                ps.tick(0.001, |_| false);
                let mut now = Vec::new();
                ps.instances(|_, _, _| 15, &mut now);
                if now.is_empty() {
                    break;
                }
                l = now[0].color[3];
            }
            l
        };
        assert!(
            p_life < early[0].color[3],
            "alpha near death ({p_life}) is below spawn alpha ({})",
            early[0].color[3]
        );
    }

    #[test]
    fn smoke_grows_and_instance_count_tracks_pool() {
        let mut ps = ParticleSystem::new();
        ps.burst_smoke(Vec3::ZERO, 4, 5);
        let mut before = Vec::new();
        ps.instances(|_, _, _| 15, &mut before);
        ps.tick(0.5, |_| false);
        let mut after = Vec::new();
        ps.instances(|_, _, _| 15, &mut after);
        assert_eq!(before.len(), 4);
        assert_eq!(after.len(), ps.live());
        assert!(after[0].size > before[0].size, "smoke grows");
    }

    #[test]
    fn reduce_motion_clears_live_weather_and_motes_but_keeps_action_feedback() {
        let weather = |ps: &mut ParticleSystem| {
            ps.rain_streak(Vec3::Y);
            ps.snow_flake(Vec3::ZERO, -2.0, 1);
            ps.pollen_mote(Vec3::X, 2);
            ps.firefly(Vec3::Z, 3);
        };
        for level in [ParticleLevel::Full, ParticleLevel::Reduced] {
            let mut ps = ParticleSystem::new();
            ps.set_cap(level);
            weather(&mut ps);
            ps.burst_smoke(Vec3::ZERO, 2, 4);
            ps.bolt(Vec3::ZERO, 3.0, 5);
            assert_eq!(ps.live(), 9);
            ps.set_reduce_motion(true);
            assert_eq!(ps.live(), 5);
            weather(&mut ps);
            ps.burst_chips(Vec3::ZERO, [1.0; 3], 1, 6);
            let mut instances = Vec::new();
            ps.instances(|_, _, _| 15, &mut instances);
            assert_eq!(instances.len(), 6);
            assert_eq!(ps.is_reduced(), level == ParticleLevel::Reduced);
            ps.set_reduce_motion(false);
            weather(&mut ps);
            assert_eq!(ps.live(), 10);
            ps.set_cap(ParticleLevel::Off);
            ps.set_reduce_motion(true);
            ps.set_reduce_motion(false);
            weather(&mut ps);
            assert_eq!(ps.live(), 0);
        }
    }

    #[test]
    fn pollen_and_fireflies_spawn_and_respect_the_caps() {
        let mut ps = ParticleSystem::new();
        ps.pollen_mote(Vec3::ZERO, 1);
        ps.firefly(Vec3::ZERO, 2);
        assert_eq!(ps.live(), 2);
        let mut ic = Vec::new();
        ps.instances(|_, _, _| 0, &mut ic);
        // In the dark, pollen dims to the floor; a firefly is its own light.
        assert!(ic[0].color[1] < 0.3, "pollen dims: {}", ic[0].color[1]);
        assert!(ic[1].color[1] > 0.9, "firefly glows: {}", ic[1].color[1]);
        ps.set_cap(ParticleLevel::Off);
        ps.pollen_mote(Vec3::ZERO, 3);
        ps.firefly(Vec3::ZERO, 4);
        assert_eq!(ps.live(), 0, "off spawns neither");
        ps.set_cap(ParticleLevel::Reduced);
        for k in 0..CAP_REDUCED + 50 {
            ps.firefly(Vec3::ZERO, k as u64);
        }
        assert_eq!(ps.live(), CAP_REDUCED);
    }

    #[test]
    fn a_firefly_blinks_between_dark_and_lit() {
        let (mut lo, mut hi) = (1.0_f32, 0.0_f32);
        for step in 0..400 {
            let life = 9.0 - step as f32 * 0.02;
            let f = blink_factor(0.7, 9.0, life);
            lo = lo.min(f);
            hi = hi.max(f);
        }
        assert!(lo < 0.05, "goes dark: {lo}");
        assert!(hi > 0.95, "comes fully lit: {hi}");
    }
}


#[cfg(test)]
mod shader_guard {
    /// WGSL errors otherwise surface only at RUNTIME pipeline creation (native
    /// window / browser) — parse the shader at test time so a bad edit fails
    /// `cargo test`, not the first frame. Uses wgpu's re-exported naga.
    #[test]
    fn shader_wgsl_parses() {
        let src = include_str!("shader.wgsl");
        wgpu::naga::front::wgsl::parse_str(src).expect("shader.wgsl must parse");
    }

    #[test]
    fn overlay_wgsl_parses() {
        let src = include_str!("overlay.wgsl");
        wgpu::naga::front::wgsl::parse_str(src).expect("overlay.wgsl must parse");
    }

}
