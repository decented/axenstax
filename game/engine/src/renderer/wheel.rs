//! Stock Water Wheel. The turning block already carries the authority's
//! answer. Only its paddles move. The housing, axle and water stay put.
//!
//! Two stock pictures turn: the procedural one (the classic look), whose eight
//! paddles are redrawn round the axle each tick, and the built-in look's
//! (`assets/look/blocks/water_wheel*.png`), whose wheel is drawn in that
//! tile's colours at each angle under the turning tile's water. A resource
//! pack's own turning picture, or its own animation of the layer, is left alone.

use crate::audio::wheel::PADDLE_TICKS;
use crate::block::TEX_WATER_WHEEL_TURNING as LAYER;
use crate::texture_anim::AnimatedTexture;
use std::sync::OnceLock;

const SIZE: u32 = 16;

/// Frames in the built-in look's turn: its wheel has four spokes, so it repeats
/// every quarter turn, two paddle strokes of the sound (`PADDLE_TICKS` each).
const LOOK_STEPS: usize = 2 * PADDLE_TICKS;

struct Faces {
    still: Vec<u8>,
    /// One per tick, round to the start again.
    steps: Vec<Vec<u8>>,
}

fn classic() -> &'static Faces {
    static FACES: OnceLock<Faces> = OnceLock::new();
    FACES.get_or_init(|| {
        let still = crate::texture_gen::gen_water_wheel_turning();
        let steps = (0..PADDLE_TICKS).map(|tick| moving_face(&still, tick)).collect();
        Faces { still, steps }
    })
}

fn decode(png: &[u8]) -> Vec<u8> {
    image::load_from_memory(png).map(|i| i.to_rgba8().into_raw()).unwrap_or_default()
}

fn look() -> &'static Faces {
    static FACES: OnceLock<Faces> = OnceLock::new();
    FACES.get_or_init(|| {
        let still = decode(include_bytes!("../../assets/look/blocks/water_wheel_turning.png"));
        let steps = if still.len() == (SIZE * SIZE * 4) as usize {
            (0..LOOK_STEPS).map(|i| turned_face(&still, i)).collect()
        } else {
            Vec::new()
        };
        Faces { still, steps }
    })
}

fn moving_face(stock: &[u8], tick: usize) -> Vec<u8> {
    let mut pixels = stock.to_owned();
    let pitch = std::f32::consts::TAU / 8.0;
    let angle = pitch * tick as f32 / PADDLE_TICKS as f32;
    for (i, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (i % SIZE as usize) as f32 - 7.5;
        let y = (i / SIZE as usize) as f32 - 7.5;
        let r = (x * x + y * y).sqrt();
        if !(2.4..6.4).contains(&r) {
            continue;
        }
        // Angular distance to the nearest board. Estimate coverage within
        // one texel at this radius to avoid blinking as a spoke turns.
        let offset = (y.atan2(x) - angle + 0.5 * pitch).rem_euclid(pitch) - 0.5 * pitch;
        let cover = (0.5 + (0.17 * pitch - offset.abs()) * r).clamp(0.0, 1.0);
        let bevel = (offset * r).clamp(-0.6, 0.6) * 32.0;
        let wet = ((y - 2.5) / 3.5).clamp(0.0, 1.0);
        let backing = [58.0, 62.0, 70.0];
        let timber = [163.0 - 25.0 * wet, 122.0 - 14.0 * wet, 74.0 + 14.0 * wet];
        for c in 0..3 {
            pixel[c] = (backing[c] + cover * (timber[c] + bevel - backing[c])).round() as u8;
        }
    }
    pixels
}

/// Whether an RGBA texel is the built-in look's water (its blues and foam).
fn is_water(p: &[u8]) -> bool {
    u16::from(p[2]) > u16::from(p[0]) + 40
}

/// The built-in look's wheel colours (`assets/look/blocks/water_wheel.png`):
/// the dark between the spokes, the rim and spoke edges, the spokes' faces and
/// the bright hub ring and paddle ends.
const DARK: [u8; 4] = [36, 35, 49, 255];
const RIM: [u8; 4] = [141, 75, 39, 255];
const SPOKE: [u8; 4] = [190, 115, 51, 255];
const BRIGHT: [u8; 4] = [229, 160, 71, 255];

/// The built-in look's wheel `i` steps into a quarter turn, drawn as its tile is
/// (a rim, four spokes with bright paddle ends, a square hub) so it stays crisp
/// at every angle; the housing round it and the turning tile's water in front
/// stay put.
fn turned_face(turning: &[u8], i: usize) -> Vec<u8> {
    let angle = std::f32::consts::FRAC_PI_2 * i as f32 / LOOK_STEPS as f32;
    let mut out = turning.to_owned();
    for (j, pixel) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (dx, dy) = ((j % SIZE as usize) as f32 - 7.5, (j / SIZE as usize) as f32 - 7.5);
        let r = dx.hypot(dy);
        if is_water(pixel) || r > 7.6 {
            continue;
        }
        let mut c = if r >= 5.6 { RIM } else { DARK };
        for k in 0..4 {
            let (uy, ux) = (angle + k as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
            let (along, across) = (dx * ux + dy * uy, (dx * uy - dy * ux).abs());
            if along > 0.0 && across <= 1.05 {
                c = if r >= 6.3 {
                    BRIGHT
                } else if across <= 0.55 {
                    SPOKE
                } else {
                    RIM
                };
            }
        }
        let hub = dx.abs().max(dy.abs());
        if hub <= 2.0 {
            c = if hub > 1.0 { BRIGHT } else { DARK };
        }
        *pixel = c;
    }
    out
}

pub(super) struct Paddles {
    faces: Option<&'static Faces>,
    last: Option<usize>,
}

impl Paddles {
    pub(super) fn from_atlas(layers: &[Vec<u8>], animations: &[AnimatedTexture]) -> Self {
        let free = animations.len() < crate::texture_registry::MAX_ANIMATED_TEXTURES
            && !animations.iter().any(|anim| anim.layer_index == LAYER);
        let faces = layers
            .get(LAYER as usize)
            .filter(|_| free)
            .and_then(|layer| [classic(), look()].into_iter().find(|f| !f.steps.is_empty() && layer == &f.still));
        Self { faces, last: None }
    }

    fn changed(&mut self, tick: Option<u64>) -> Option<&'static [u8]> {
        let faces = self.faces?;
        let step = tick.map(|t| (t % faces.steps.len() as u64) as usize);
        if step == self.last {
            return None;
        }
        self.last = step;
        Some(match step {
            Some(i) => &faces.steps[i],
            None => &faces.still,
        })
    }
}

impl super::Renderer {
    pub(crate) fn has_stock_wheel(&self) -> bool {
        self.wheel.faces.is_some() && self.block_tex_size == SIZE
    }

    pub(crate) fn show_paddles(&mut self, tick: Option<u64>) {
        if self.block_tex_size == SIZE
            && let Some(pixels) = self.wheel.changed(tick)
        {
            crate::mipmap::write_layer_with_mips(
                &self.queue,
                &self.block_texture,
                LAYER,
                pixels,
                SIZE,
                crate::mipmap::atlas_mip_levels(SIZE, self.block_mipmaps),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atlas() -> Vec<Vec<u8>> {
        let mut layers = vec![Vec::new(); LAYER as usize + 1];
        layers[LAYER as usize] = crate::texture_gen::gen_water_wheel_turning();
        layers
    }

    fn faces() -> &'static Faces {
        classic()
    }

    #[test]
    fn eight_equal_strokes_take_one_audio_loop_and_leave_the_axle_in_place() {
        assert_eq!(8 * PADDLE_TICKS, 136);
        let set = faces();
        for (i, step) in set.steps.iter().enumerate() {
            assert_eq!(step.len(), 16 * 16 * 4);
            assert_ne!(step, &set.still);
            assert!(!set.steps[..i].contains(step));
            let mut moving = 0;
            for (j, (here, next)) in step
                .chunks_exact(4)
                .zip(set.steps[(i + 1) % PADDLE_TICKS].chunks_exact(4))
                .enumerate()
            {
                assert_eq!(here[3], 255);
                let r = (j as f32 % 16.0 - 7.5).hypot((j / 16) as f32 - 7.5);
                if !(2.4..6.4).contains(&r) {
                    assert_eq!(here, &set.still[j * 4..j * 4 + 4]);
                }
                if here != next {
                    moving += 1;
                }
            }
            assert!(
                moving >= 24,
                "the join between steps {i} and the next must also move"
            );
        }
    }

    #[test]
    fn no_duplicate_upload_on_pause_and_one_to_restore_the_static_cue() {
        let mut wheel = Paddles::from_atlas(&atlas(), &[]);
        assert!(wheel.changed(None).is_none());
        assert!(wheel.changed(Some(3)).is_some());
        assert!(wheel.changed(Some(3)).is_none());
        assert!(wheel.changed(Some(20)).is_none());
        assert!(wheel.changed(Some(21)).is_some());
        assert_eq!(wheel.changed(None).unwrap(), faces().still);
        assert!(wheel.changed(None).is_none());
        assert!(wheel.changed(Some(u64::MAX)).is_some());
    }

    #[test]
    fn packs_keep_their_layers_and_their_animation_budget() {
        let mut layers = atlas();
        let custom = AnimatedTexture {
            layer_index: LAYER,
            frames: vec![faces().still.clone(), vec![45; 1024]],
            schedule: vec![(0, 1), (1, 1)],
        };
        assert!(Paddles::from_atlas(&layers, std::slice::from_ref(&custom)).faces.is_none());
        let other = AnimatedTexture {
            layer_index: LAYER - 1,
            ..custom
        };
        assert!(Paddles::from_atlas(&layers, std::slice::from_ref(&other)).faces.is_some());
        let full = vec![other; crate::texture_registry::MAX_ANIMATED_TEXTURES];
        assert!(Paddles::from_atlas(&layers, &full).faces.is_none());
        layers[LAYER as usize][0] ^= 1;
        assert!(Paddles::from_atlas(&layers, &[]).faces.is_none());
        assert!(Paddles::from_atlas(&[], &[]).faces.is_none());
    }

    /// The built-in look's wheel (the default) turns as the classic one does: its
    /// atlas layer is recognised, and its frames turn the still tile's wheel a
    /// quarter turn, every one different, under water and a housing that stay put.
    #[test]
    fn the_built_in_look_turns_its_paddles_too() {
        let mut layers = crate::texture_gen::generate_textures();
        assert!(Paddles::from_atlas(&layers, &[]).faces.is_some(), "classic");
        crate::look_art::apply(&mut layers);
        let wheel = Paddles::from_atlas(&layers, &[]);
        let faces = wheel.faces.expect("the built-in look's wheel turns");
        assert!(std::ptr::eq(faces, look()));
        let still = decode(include_bytes!("../../assets/look/blocks/water_wheel.png"));
        for c in [DARK, RIM, SPOKE, BRIGHT] {
            assert!(still.chunks_exact(4).any(|p| p == c), "{c:?} is the look's own colour");
        }
        assert_eq!(faces.steps.len(), LOOK_STEPS);
        for (i, step) in faces.steps.iter().enumerate() {
            assert_eq!(step.len(), (SIZE * SIZE * 4) as usize);
            assert!(!faces.steps[..i].contains(step), "step {i} repeats an earlier one");
            for (j, (here, rest)) in step.chunks_exact(4).zip(faces.still.chunks_exact(4)).enumerate() {
                let (x, y) = ((j % 16) as f32 - 7.5, (j / 16) as f32 - 7.5);
                if is_water(rest) || x.hypot(y) > 7.6 {
                    assert_eq!(here, rest, "step {i}: the water and the housing stay put");
                }
                assert_eq!(here[3], 255);
            }
        }
        // Drawn in the look's own colours, and a quarter turn comes round again.
        let palette: std::collections::BTreeSet<[u8; 4]> =
            still.chunks_exact(4).map(|p| p.try_into().unwrap()).collect();
        for p in faces.steps.iter().flat_map(|s| s.chunks_exact(4)) {
            let p: [u8; 4] = p.try_into().unwrap();
            assert!(palette.contains(&p) || is_water(&p) || faces.still.chunks_exact(4).any(|q| q == p), "{p:?}");
        }
        assert_eq!(turned_face(&faces.still, LOOK_STEPS), faces.steps[0]);
        // A pack's own turning picture is left alone.
        let mut layers = layers;
        layers[LAYER as usize][0] ^= 1;
        assert!(Paddles::from_atlas(&layers, &[]).faces.is_none());
    }
}
