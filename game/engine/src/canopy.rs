//! A slow change of colour on the sunlit crowns (Spec 03 §2.2a). The terrain
//! mesh identifies the material once. Time affects only the camera uniform.

use crate::block::{self, BlockId};
use crate::chunk::Chunk;
use crate::texture_anim::AnimatedTexture;
use crate::world::World;

const DAY: u64 = crate::sim_clock::DAY_TICKS as u64;
const YEAR: u64 = 8 * DAY;
const STOCK: [u32; 3] = [
    block::TEX_OAK_LEAVES,
    block::TEX_BIRCH_LEAVES,
    block::TEX_DARK_OAK_LEAVES,
];

/// Codes index the three spare components of the carried-light header.
/// Conifers and leaves of warmer biomes retain their authored colours.
#[inline]
pub(crate) fn species(block: BlockId) -> u8 {
    match block {
        block::OAK_LEAVES => 1,
        block::BIRCH_LEAVES => 2,
        block::DARK_OAK_LEAVES => 3,
        _ => 0,
    }
}

/// Distinguish a hedge from the crown beside it in both greedy merge keys.
/// The face's existing sky channel gates colour even under artificial lights.
#[inline]
pub(crate) fn tag(id: BlockId, sky: u8, chunk: &Chunk, (x, y, z): (usize, usize, usize)) -> u8 {
    let code = species(id);
    if code != 0 && sky >= 8 && chunk.natural_leaf(x, y, z) {
        code
    } else {
        0
    }
}

/// Bits 26 and 27 follow the corner-shading pair. Only terrain gets them.
#[inline]
pub(crate) fn layer_bits(code: u8) -> u32 {
    u32::from(code) << 26
}

/// The server carries on from its saved tick, including at the host's
/// first lend. Until the first snapshot show the original summer palette.
/// A connection starts fresh. Ignore reversals and slew a discontinuous
/// or bogus clock by at most three seconds per received frame.
#[derive(Default)]
pub(crate) struct VisitorClock(Option<u64>);

impl VisitorClock {
    pub(crate) fn observe(&mut self, tick: u64) {
        self.0 = Some(self.0.map_or(tick, |old| tick.clamp(old, old.saturating_add(60))));
    }

    pub(crate) fn tick(&self) -> u64 {
        self.0.unwrap_or_default()
    }
}

/// Which base layers are the original leaf art, after pack composition?
/// Do this only when uploading the atlas. A pack can replace just one species
/// or animate it, even if its first frame happens to look like the original.
pub(crate) struct Stock([bool; 3]);

impl Stock {
    pub(crate) fn from_atlas(layers: &[Vec<u8>], animations: &[AnimatedTexture]) -> Self {
        Self(STOCK.map(|layer| {
            let Some(art) = layers.get(layer as usize) else {
                return false;
            };
            if animations.iter().any(|a| a.layer_index == layer) {
                return false;
            }
            let original = crate::texture_gen::deciduous_leaves(layer);
            if art.len() == original.len() {
                return *art == original;
            }
            let side = crate::texture_registry::square_side(art.len());
            crate::texture_registry::VALID_RESOLUTIONS.contains(&side)
                && *art == crate::texture_registry::scale_layer(&original, 16, side)
        }))
    }

    pub(crate) fn phases(&self, world: &World, tick: u64) -> [f32; 3] {
        if world.is_workshop || world.world_type != "normal" {
            return [0.0; 3];
        }
        // Reduce the integer first so old worlds keep the same precision as new ones.
        let day = (tick % YEAR) as f32 / DAY as f32;
        let peaks = [3.5, 3.0, 4.0];
        std::array::from_fn(|i| if self.0[i] { phase(day, peaks[i]) } else { 0.0 })
    }
}

/// Summer, autumn, winter, spring, summer. Hold the entire first day, then
/// ease to and from each stop. Birch catches gold before the low dark oak.
fn phase(day: f32, peak: f32) -> f32 {
    let (base, start, end) = if day <= 1.0 {
        return 0.0;
    } else if day < peak {
        (0.0, 1.0, peak)
    } else if day < 5.5 {
        (1.0, peak, 5.5)
    } else if day < 7.0 {
        (2.0, 5.5, 7.0)
    } else {
        (3.0, 7.0, 8.0)
    };
    let t = (day - start) / (end - start);
    base + t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests;
