//! The Wind Turbine's blades. The turning block (319) already carries the
//! authority's answer; this only turns the picture on its four atlas layers (the
//! rotor's quarters, `block::TEX_TURBINE_ROTOR_TURNING`), one of [`STEPS`] frames
//! every [`STEP_TICKS`] game ticks, so every turning turbine in view turns
//! together (as the Water Wheel's paddles do, `renderer::wheel`). A pack that
//! draws its own turning rotor, or animates one of its layers, keeps it. Four
//! 16 x 16 layer writes at most ten times a second, nothing per block, so the
//! cost is the same on a phone at Potato as at High.

use crate::block::TEX_TURBINE_ROTOR_TURNING as LAYERS;
use crate::texture_anim::AnimatedTexture;
use crate::turbine_art::{STEPS, STEP_TICKS};
use std::sync::OnceLock;

const SIZE: u32 = crate::turbine_art::TILE as u32;

type Quarters = [Vec<u8>; 4];

struct Faces {
    still: Quarters,
    steps: [Quarters; STEPS],
}

fn faces() -> &'static Faces {
    static FACES: OnceLock<Faces> = OnceLock::new();
    FACES.get_or_init(|| Faces {
        still: crate::turbine_art::turning(),
        steps: std::array::from_fn(crate::turbine_art::step),
    })
}

pub(super) struct Blades {
    stock: bool,
    last: Option<usize>,
}

impl Blades {
    pub(super) fn from_atlas(layers: &[Vec<u8>], animations: &[AnimatedTexture]) -> Self {
        // Like the wheel, it takes a slot of the pack's animation budget.
        let stock = animations.len() < crate::texture_registry::MAX_ANIMATED_TEXTURES
            && !animations.iter().any(|anim| LAYERS.contains(&anim.layer_index))
            && LAYERS
                .iter()
                .zip(&faces().still)
                .all(|(&layer, still)| layers.get(layer as usize).is_some_and(|l| l == still));
        Self { stock, last: None }
    }

    /// The pictures to write for `tick` (None: the resting picture), or None when
    /// the layers already show them.
    fn changed(&mut self, tick: Option<u64>) -> Option<&'static Quarters> {
        let step = tick.map(|t| (t / STEP_TICKS % STEPS as u64) as usize);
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
    /// Turn the blades to `tick`'s frame, or rest them (None: reduced motion, or
    /// not playing).
    pub(crate) fn show_blades(&mut self, tick: Option<u64>) {
        if self.block_tex_size == SIZE
            && let Some(quarters) = self.turbine.changed(tick)
        {
            for (&layer, pixels) in LAYERS.iter().zip(quarters) {
                crate::mipmap::write_layer_with_mips(
                    &self.queue,
                    &self.block_texture,
                    layer,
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
        let mut layers = vec![Vec::new(); *LAYERS.iter().max().unwrap() as usize + 1];
        for (&layer, q) in LAYERS.iter().zip(crate::turbine_art::turning()) {
            layers[layer as usize] = q;
        }
        layers
    }

    #[test]
    fn a_frame_every_two_ticks_and_none_twice() {
        let mut blades = Blades::from_atlas(&atlas(), &[]);
        assert!(blades.changed(None).is_none(), "the atlas already rests");
        assert_eq!(blades.changed(Some(0)).unwrap(), &faces().steps[0]);
        assert!(blades.changed(Some(1)).is_none(), "same frame, no upload");
        assert_eq!(blades.changed(Some(2)).unwrap(), &faces().steps[1]);
        assert_eq!(blades.changed(Some(STEP_TICKS * STEPS as u64)).unwrap(), &faces().steps[0], "round again");
        assert_eq!(blades.changed(None).unwrap(), &faces().still, "reduced motion rests the blades");
        assert!(blades.changed(None).is_none());
        assert!(blades.changed(Some(u64::MAX)).is_some());
    }

    #[test]
    fn the_built_in_look_and_the_classic_look_both_turn() {
        let mut layers = crate::texture_gen::generate_textures();
        assert!(Blades::from_atlas(&layers, &[]).stock, "classic");
        crate::look_art::apply(&mut layers);
        assert!(Blades::from_atlas(&layers, &[]).stock, "built-in look");
    }

    #[test]
    fn packs_keep_their_turbine() {
        let mut layers = atlas();
        for &layer in &LAYERS {
            let custom = AnimatedTexture {
                layer_index: layer,
                frames: vec![layers[layer as usize].clone(), vec![45; 1024]],
                schedule: vec![(0, 1), (1, 1)],
            };
            assert!(!Blades::from_atlas(&layers, std::slice::from_ref(&custom)).stock, "layer {layer}");
        }
        let other = AnimatedTexture { layer_index: LAYERS[0] - 1, frames: vec![vec![45; 1024]], schedule: vec![(0, 1)] };
        assert!(Blades::from_atlas(&layers, std::slice::from_ref(&other)).stock);
        let full = vec![other; crate::texture_registry::MAX_ANIMATED_TEXTURES];
        assert!(!Blades::from_atlas(&layers, &full).stock);
        for &layer in &LAYERS {
            let mut drawn = layers.clone();
            drawn[layer as usize][0] ^= 1;
            assert!(!Blades::from_atlas(&drawn, &[]).stock, "a pack's own picture on layer {layer}");
        }
        layers.truncate(LAYERS[3] as usize);
        assert!(!Blades::from_atlas(&layers, &[]).stock);
        assert!(!Blades::from_atlas(&[], &[]).stock);
    }
}
