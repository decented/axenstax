//! The Wind Turbine's blades. The turning block (319) already carries the
//! authority's answer; this only turns the picture on its atlas layer, one of
//! [`STEPS`] frames every [`STEP_TICKS`] game ticks, so every turning turbine in
//! view turns together (as the Water Wheel's paddles do, `renderer::wheel`).
//! A pack that draws its own turning turbine, or animates the layer, keeps it.
//! One 16 x 16 layer write at most ten times a second, nothing per block, so the
//! cost is the same on a phone at Potato as at High.

use crate::block::TEX_WINDMILL_TURNING as LAYER;
use crate::texture_anim::AnimatedTexture;
use crate::turbine_art::{STEPS, STEP_TICKS};
use std::sync::OnceLock;

const SIZE: u32 = 16;

struct Faces {
    still: Vec<u8>,
    steps: [Vec<u8>; STEPS],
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
            && !animations.iter().any(|anim| anim.layer_index == LAYER)
            && layers.get(LAYER as usize).is_some_and(|layer| layer == &faces().still);
        Self { stock, last: None }
    }

    /// The picture to write for `tick` (None: the resting picture), or None when
    /// the layer already shows it.
    fn changed(&mut self, tick: Option<u64>) -> Option<&'static [u8]> {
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
            && let Some(pixels) = self.turbine.changed(tick)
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
        layers[LAYER as usize] = crate::turbine_art::turning();
        layers
    }

    #[test]
    fn a_frame_every_two_ticks_and_none_twice() {
        let mut blades = Blades::from_atlas(&atlas(), &[]);
        assert!(blades.changed(None).is_none(), "the atlas already rests");
        assert_eq!(blades.changed(Some(0)).unwrap(), faces().steps[0]);
        assert!(blades.changed(Some(1)).is_none(), "same frame, no upload");
        assert_eq!(blades.changed(Some(2)).unwrap(), faces().steps[1]);
        assert_eq!(blades.changed(Some(STEP_TICKS * STEPS as u64)).unwrap(), faces().steps[0], "round again");
        assert_eq!(blades.changed(None).unwrap(), faces().still, "reduced motion rests the blades");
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
        let custom = AnimatedTexture {
            layer_index: LAYER,
            frames: vec![faces().still.clone(), vec![45; 1024]],
            schedule: vec![(0, 1), (1, 1)],
        };
        assert!(!Blades::from_atlas(&layers, std::slice::from_ref(&custom)).stock);
        let other = AnimatedTexture { layer_index: LAYER - 1, ..custom };
        assert!(Blades::from_atlas(&layers, std::slice::from_ref(&other)).stock);
        let full = vec![other; crate::texture_registry::MAX_ANIMATED_TEXTURES];
        assert!(!Blades::from_atlas(&layers, &full).stock);
        layers[LAYER as usize][0] ^= 1;
        assert!(!Blades::from_atlas(&layers, &[]).stock, "a pack's own picture");
        assert!(!Blades::from_atlas(&[], &[]).stock);
    }
}
