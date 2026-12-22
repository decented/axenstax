//! Animate only the stock torch head, leaving custom art and pack schedules alone.
use crate::{block::TEX_TORCH, texture_anim::AnimatedTexture};

#[derive(Default)]
pub(super) struct Flame {
    frames: Vec<Vec<u8>>,
    last: usize,
}

impl Flame {
    pub(super) fn from_atlas(layers: &[Vec<u8>], animations: &[AnimatedTexture]) -> Self {
        let Some(tile) = layers.get(TEX_TORCH as usize) else {
            return Self::default();
        };
        if tile.len() != 16 * 16 * 4
            || animations.iter().any(|a| a.layer_index == TEX_TORCH)
            || animations.len() >= crate::texture_registry::MAX_ANIMATED_TEXTURES
        {
            return Self::default();
        }
        if tile != &crate::texture_gen::gen_torch()
            && !image::load_from_memory(include_bytes!("../../assets/look/blocks/torch.png"))
                .is_ok_and(|image| image.to_rgba8().as_raw() == tile)
        {
            return Self::default();
        }
        let mut frames = vec![tile.clone()];
        // The two centre columns are the shaft UV window. Let the hot core
        // lean either way and sink a row, leaving the shaft and socket still.
        for (hot, top) in [(7, 3), (8, 4), (8, 3), (7, 5)] {
            let mut next = tile.clone();
            for y in 3..8 {
                for x in 7..=8 {
                    let i = 4 * (y * 16 + x);
                    if next[i + 3] == 0 {
                        continue;
                    }
                    let rgb = if y < top {
                        [190, 69, 14]
                    } else if y == top && x == hot {
                        [255, 248, 167]
                    } else if y <= 5 {
                        [255, 185, 41]
                    } else {
                        [243, 108, 18]
                    };
                    next[i..i + 3].copy_from_slice(&rgb);
                }
            }
            frames.push(next);
        }
        Self { frames, last: 0 }
    }

    fn advance(&mut self, tick: Option<u64>) -> Option<&[u8]> {
        let cycle = [0, 1, 2, 3, 2, 0, 4, 1, 3];
        let frame = tick.map_or(0, |t| cycle[((t / 3) % cycle.len() as u64) as usize]);
        if self.frames.is_empty() || self.last == frame {
            return None;
        }
        self.last = frame;
        Some(&self.frames[frame])
    }
}

impl super::Renderer {
    pub(crate) fn show_flames(&mut self, tick: Option<u64>) {
        if self.block_tex_size == 16
            && let Some(pixels) = self.flame.advance(tick)
        {
            crate::mipmap::write_layer_with_mips(
                &self.queue,
                &self.block_texture,
                TEX_TORCH,
                pixels,
                16,
                crate::mipmap::atlas_mip_levels(16, self.block_mipmaps),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flame_moves_above_the_handle_and_reduced_motion_restores_the_art() {
        let mut layers = vec![vec![]; TEX_TORCH as usize + 1];
        let tile = crate::texture_gen::gen_torch();
        layers[TEX_TORCH as usize] = tile.clone();
        let mut flame = Flame::from_atlas(&layers, &[]);
        let moved = flame.advance(Some(3)).unwrap();
        assert_ne!(moved, tile);
        assert_eq!(moved[8 * 16 * 4..], tile[8 * 16 * 4..]);
        assert!(flame.advance(Some(4)).is_none());
        assert_eq!(flame.advance(None).unwrap(), tile);
        layers[TEX_TORCH as usize][0] ^= 1;
        assert!(Flame::from_atlas(&layers, &[]).frames.is_empty());
    }
}
