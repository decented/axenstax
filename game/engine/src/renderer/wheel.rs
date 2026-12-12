//! Stock Water Wheel. The turning block already carries the authority's
//! answer. Only its paddles move. The housing, axle and water stay put.

use crate::audio::wheel::PADDLE_TICKS;
use crate::block::TEX_WATER_WHEEL_TURNING as LAYER;
use crate::texture_anim::AnimatedTexture;
use std::sync::OnceLock;

const SIZE: u32 = 16;

struct Faces {
    still: Vec<u8>,
    steps: [Vec<u8>; PADDLE_TICKS],
}

fn faces() -> &'static Faces {
    static FACES: OnceLock<Faces> = OnceLock::new();
    FACES.get_or_init(|| {
        let still = crate::texture_gen::gen_water_wheel_turning();
        let steps = std::array::from_fn(|tick| moving_face(&still, tick));
        Faces { still, steps }
    })
}

fn moving_face(stock: &[u8], tick: usize) -> Vec<u8> {
    let mut pixels = stock.to_owned();
    let pitch = std::f32::consts::TAU / 8.0;
    let angle = pitch * tick as f32 / PADDLE_TICKS as f32;
    for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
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

pub(super) struct Paddles {
    stock: bool,
    last: Option<usize>,
}

impl Paddles {
    pub(super) fn from_atlas(layers: &[Vec<u8>], animations: &[AnimatedTexture]) -> Self {
        let stock = animations.len() < crate::texture_registry::MAX_ANIMATED_TEXTURES
            && !animations.iter().any(|anim| anim.layer_index == LAYER)
            && layers
                .get(LAYER as usize)
                .is_some_and(|layer| layer == &faces().still);
        Self { stock, last: None }
    }

    fn changed(&mut self, tick: Option<u64>) -> Option<&'static [u8]> {
        let step = tick.map(|t| (t % PADDLE_TICKS as u64) as usize);
        if !self.stock || step == self.last {
            return None;
        }
        self.last = step;
        Some(match step {
            Some(i) => &faces().steps[i],
            None => &faces().still,
        })
    }
}

impl super::Renderer {
    pub(crate) fn has_stock_wheel(&self) -> bool {
        self.wheel.stock && self.block_tex_size == SIZE
    }

    pub(crate) fn show_paddles(&mut self, tick: Option<u64>) {
        if self.block_tex_size == SIZE {
            if let Some(pixels) = self.wheel.changed(tick) {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atlas() -> Vec<Vec<u8>> {
        let mut layers = vec![Vec::new(); LAYER as usize + 1];
        layers[LAYER as usize] = crate::texture_gen::gen_water_wheel_turning();
        layers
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
        assert!(!Paddles::from_atlas(&layers, std::slice::from_ref(&custom)).stock);
        let other = AnimatedTexture {
            layer_index: LAYER - 1,
            ..custom
        };
        assert!(Paddles::from_atlas(&layers, std::slice::from_ref(&other)).stock);
        let full = vec![other; crate::texture_registry::MAX_ANIMATED_TEXTURES];
        assert!(!Paddles::from_atlas(&layers, &full).stock);
        layers[LAYER as usize][0] ^= 1;
        assert!(!Paddles::from_atlas(&layers, &[]).stock);
        assert!(!Paddles::from_atlas(&[], &[]).stock);
    }
}
