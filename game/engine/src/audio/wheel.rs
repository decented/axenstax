//! A rotating wheel is a block face, including on a joined client. Listen
//! for that face in the live terrain. No second power simulation or event queue.

use super::ambience::RATE;
use crate::block::WATER_WHEEL_TURNING;
use crate::chunk::CHUNK_SIZE;
use crate::world::{MAX_CHUNK_Y, World};
use ahash::AHashSet;
use glam::Vec3;

type Cell = (i32, i32, i32);
type Columns = AHashSet<(i32, i32)>;
const SIDE: i32 = CHUNK_SIZE as i32;
const RANGE: f32 = 28.0;
const PROBE_SECS: f32 = 0.25;

fn centre((x, y, z): Cell) -> Vec3 {
    Vec3::new(x as f32, y as f32, z as f32) + Vec3::splat(0.5)
}

fn gain(distance: f32) -> f32 {
    let u = ((RANGE - distance) / (RANGE - 3.0)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

// Only completed, live columns. An ordinary get_block can also see
// evicted terrain, and a block entity may outlive its loaded section.
fn turning(world: &World, columns: &Columns, (x, y, z): Cell) -> bool {
    let (cx, cy, cz) = World::block_to_chunk(x, y, z);
    let local = |v: i32| v.rem_euclid(SIDE) as usize;
    columns.contains(&(cx, cz))
        && world
            .get_chunk(cx, cy, cz)
            .is_some_and(|c| c.get(local(x), local(y), local(z)) == WATER_WHEEL_TURNING)
}

fn nearest(world: &World, columns: &Columns, eyes: impl Iterator<Item = Vec3>) -> Option<Cell> {
    let mut best = RANGE * RANGE;
    let mut source = None;
    for eye in eyes {
        // At most five sections along each axis. A section with no
        // turning face costs a counter read and no voxel scan.
        let section = |v: f32| (v.floor() as i32).div_euclid(SIDE);
        let span = |v: f32| section(v - RANGE)..=section(v + RANGE);
        for cx in span(eye.x) {
            for cz in span(eye.z) {
                if !columns.contains(&(cx, cz)) {
                    continue;
                }
                for cy in section(eye.y - RANGE).max(0)..=section(eye.y + RANGE).min(MAX_CHUNK_Y) {
                    let Some(chunk) = world
                        .get_chunk(cx, cy, cz)
                        .filter(|c| c.has_turning_wheels())
                    else {
                        continue;
                    };
                    let min = centre((cx * SIDE, cy * SIDE, cz * SIDE));
                    if eye.distance_squared(eye.clamp(min, min + Vec3::splat((SIDE - 1) as f32)))
                        >= best
                    {
                        continue;
                    }
                    chunk.for_each_cell_of(WATER_WHEEL_TURNING, |x, y, z| {
                        let at = (
                            cx * SIDE + x as i32,
                            cy * SIDE + y as i32,
                            cz * SIDE + z as i32,
                        );
                        let distance = eye.distance_squared(centre(at));
                        if distance < best {
                            source = Some(at);
                            best = distance;
                        }
                    });
                }
            }
        }
    }
    source
}

#[derive(Default)]
pub(crate) struct WheelSound {
    probe_in: f32,
    source: Option<Cell>,
    level: f32,
}

impl WheelSound {
    /// The live block found by the shared probe, before any audio fade.
    pub(crate) fn nearby(&self) -> bool {
        self.source.is_some()
    }

    /// The selected voice, heard from one eye. Call after `advance` has
    /// checked the live face this frame. No second search for captions.
    pub(crate) fn heard_by(&self, eye: Vec3) -> bool {
        self.source.is_some_and(|at| gain(eye.distance(centre(at))) > 0.0)
    }

    /// One voice for the nearest pair of local eye and wheel. A second
    /// player at the same mill must never double its loudness or tempo.
    pub(crate) fn advance(
        &mut self,
        world: &World,
        columns: &Columns,
        eyes: impl Iterator<Item = Vec3> + Clone,
        dt: f32,
    ) -> f32 {
        let eyes = eyes.filter(|eye| eye.is_finite());
        self.probe_in -= dt;
        if self.probe_in <= 0.0 {
            self.source = nearest(world, columns, eyes.clone());
            self.probe_in = PROBE_SECS;
        }
        let mut distance = RANGE;
        if let Some(at) = self.source.filter(|&at| turning(world, columns, at)) {
            for eye in eyes {
                distance = distance.min(eye.distance(centre(at)));
            }
        }
        if distance >= RANGE {
            self.level = 0.0;
            self.source = None;
        } else {
            self.level += (gain(distance) - self.level) * (1.0 - (-dt / 0.08).exp());
        }
        self.level
    }
}

// A short damped wooden resonance. Start at rest and ease in over
// three milliseconds. The recurrence needs one sine per partial.
fn ring(samples: &mut [f32], hz: f32, amplitude: f32, decay: f32) {
    let rate = RATE as f32;
    let (s, c) = (std::f32::consts::TAU * hz / rate).sin_cos();
    let damping = (-1.0 / (rate * decay)).exp();
    let (mut x, mut v) = (0.0, amplitude);
    for (i, out) in samples.iter_mut().enumerate() {
        *out += x * (i as f32 / (0.003 * rate)).min(1.0);
        (x, v) = (damping * (c * x + s * v), damping * (c * v - s * x));
    }
}

/// One eighth of a turn at 20 Hz. The picture and the sound keep the
/// same average pace even when the sound starts partway through a turn.
pub(crate) const PADDLE_TICKS: usize = 17;

// Eight paddles as on the turning face. Slightly different boards and
// water loads, one loose board tapping twice each turn. Times in ms.
const PADDLES: [(usize, f32, f32); 8] = [
    (80, 1.00, 194.0),
    (906, 0.55, 202.0),
    (1755, 0.73, 188.0),
    (2623, 0.40, 211.0),
    (3490, 0.83, 196.0),
    (4310, 0.65, 205.0),
    (5156, 0.47, 190.0),
    (6020, 0.74, 200.0),
];

pub(super) fn render() -> Vec<f32> {
    let ms = RATE as usize / 1000;
    let mut pcm = vec![0.0; PADDLES.len() * PADDLE_TICKS * 50 * ms];
    let mut seed = 0x5748_4545_u32;
    for (index, (start, load, hz)) in PADDLES.into_iter().enumerate() {
        let stroke = &mut pcm[start * ms..(start + 400) * ms];
        ring(stroke, hz, 0.058 * load, 0.045);
        ring(&mut stroke[..180 * ms], hz * 2.29, 0.041 * load, 0.021);
        ring(&mut stroke[..90 * ms], hz * 4.83, 0.019 * load, 0.009);
        if index == 0 {
            ring(&mut stroke[61 * ms..], 327.0, 0.037, 0.028);
        }
        // A little wash arrives behind the knock. The difference of two
        // low passes leaves a soft spray without bass rumble or sharp hiss.
        let (mut fast, mut slow) = (0.0, 0.0);
        let rise = 0.14 + 0.09 * load;
        for (i, sample) in stroke[16 * ms..].iter_mut().enumerate() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let white = (seed >> 8) as f32 / 8_388_608.0 - 1.0;
            fast += 0.45 * (white - fast);
            slow += 0.09 * (white - slow);
            let t = i as f32 / (384 * ms) as f32;
            let envelope = (t / rise).min(1.0) * (1.0 - t).powi(2);
            *sample += (fast - slow) * envelope * (0.022 + 0.026 * load);
        }
    }
    pcm
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{AIR, WATER_WHEEL, WINDMILL_TURNING};
    use crate::protocol::BlockChange;

    #[test]
    fn joined_wheel_follows_live_chunks_and_stops_between_searches() {
        let mut world = World::new();
        let mut columns = Columns::from_iter([(-2, -1)]);
        let eye = centre((-17, 65, -1)) + Vec3::X * 2.0;
        let swap = |world: &mut World, id| {
            world.apply_remote_block_change(&BlockChange::with_meta(-17, 65, -1, id, 0));
        };
        let mut wheel = WheelSound::default();
        let mut listen =
            |w: &World, cols: &Columns, dt| wheel.advance(w, cols, std::iter::once(eye), dt);
        swap(&mut world, WINDMILL_TURNING);
        assert_eq!(listen(&world, &columns, 0.25), 0.0);
        swap(&mut world, WATER_WHEEL_TURNING);
        assert_eq!(
            listen(&world, &columns, 0.01),
            0.0,
            "no scan on every frame"
        );
        assert!(listen(&world, &columns, 0.25) > 0.9);
        swap(&mut world, WATER_WHEEL);
        assert_eq!(listen(&world, &columns, 0.01), 0.0, "stall");
        swap(&mut world, WATER_WHEEL_TURNING);
        assert!(listen(&world, &columns, 0.25) > 0.9);
        columns.clear();
        assert_eq!(listen(&world, &columns, 0.01), 0.0, "released by client");
        assert_eq!(listen(&world, &columns, 0.25), 0.0, "not held yet");
        columns.insert((-2, -1));
        assert!(listen(&world, &columns, 0.25) > 0.9);
        assert!(world.evict_column(-2, -1));
        assert_eq!(world.get_block(-17, 65, -1), WATER_WHEEL_TURNING);
        assert_eq!(listen(&world, &columns, 0.01), 0.0, "evicted");
        assert_eq!(listen(&world, &columns, 0.25), 0.0);
        assert!(world.restore_column(-2, -1));
        assert!(listen(&world, &columns, 0.25) > 0.9);
        swap(&mut world, AIR);
        assert_eq!(listen(&world, &columns, 0.01), 0.0, "broken");
    }

    #[test]
    fn one_mix_uses_the_nearest_eye_and_wheel_in_three_dimensions() {
        let mut world = World::new();
        let columns = Columns::from_iter([(0, 0), (1, 0)]);
        world.set_block(0, 64, 0, WATER_WHEEL_TURNING);
        world.set_block(17, 64, 0, WATER_WHEEL_TURNING);
        let far = centre((0, 84, 0));
        let near = centre((17, 64, 4));
        let mix = |eyes: &[Vec3]| {
            WheelSound::default().advance(&world, &columns, eyes.iter().copied(), 0.25)
        };
        assert_eq!(mix(&[near]), mix(&[near, far, near]));
        assert_eq!(mix(&[far, near]), mix(&[near]));
        assert!(mix(&[near]) > 0.9);
        assert!((0.15..0.30).contains(&mix(&[far])));
        assert_eq!(mix(&[centre((0, 92, 0))]), 0.0);
        assert_eq!(mix(&[Vec3::splat(f32::NAN)]), 0.0);
        assert_eq!(mix(&[]), 0.0);
        let mut wheel = WheelSound::default();
        assert!(wheel.advance(&world, &columns, std::iter::once(near), 0.25) > 0.9);
        assert_eq!(
            wheel.advance(&world, &columns, std::iter::empty(), 0.01),
            0.0
        );
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    }

    // The splash should have more high-frequency content than
    // the short, resonant timber contact, even on the quietest paddle.
    fn brightness(samples: &[f32]) -> f32 {
        let energy = samples
            .windows(2)
            .map(|w| (w[0] - w[1]).powi(2))
            .sum::<f32>();
        (energy / samples.len() as f32).sqrt() / rms(samples)
    }

    #[test]
    fn eight_unequal_knocks_leave_room_for_the_wash_and_for_silence() {
        let pcm = render();
        assert_eq!(pcm, render());
        let ms = RATE as usize / 1000;
        assert_eq!(pcm.len(), 6800 * ms);
        assert!(pcm.iter().all(|x| x.is_finite() && x.abs() < 0.12));
        assert!((0.004..0.007).contains(&rms(&pcm)));
        let mut previous = 0;
        for (start, _, _) in PADDLES {
            let t = start * ms;
            assert!(pcm[previous..t].iter().all(|x| *x == 0.0));
            let knock = &pcm[t..t + 45 * ms];
            let wash = &pcm[t + 160 * ms..t + 290 * ms];
            assert!((0.010..0.035).contains(&rms(knock)));
            assert!(rms(wash) > 0.0015 && rms(wash) < rms(knock) * 0.25);
            assert!(brightness(knock) < 0.25 && brightness(wash) > 0.65);
            previous = t + 400 * ms;
        }
        assert!(pcm[previous..].iter().all(|x| *x == 0.0));
        let accent = PADDLES[0].0;
        let quiet = PADDLES[3].0;
        let after = |t| rms(&pcm[(t + 70) * ms..(t + 120) * ms]);
        assert!(after(accent) > after(quiet) * 2.0, "one board taps twice");
    }
}
