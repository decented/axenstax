//! Spec 03 §4.3. Smooth light: a block- and sky-light value for each corner
//! of an opaque terrain face, baked into the mesh. The shader already
//! interpolates both channels across a triangle, so this costs no new pass.
//!
//! Each corner averages up to four cells of the plane just outside the face:
//! the cell in front, its two neighbours towards the corner and the diagonal.
//! A cell that would hide a face is left out, and so is the diagonal when both
//! sides are closed (light does not leak round a closed corner).

use super::occlusion::{self, Corners, Neighbourhood};
use super::{Chunk, Face, World};

/// 12 is the least common multiple of the sample counts 1 to 4, so
/// `sum * 12 / count` is an exact integer and fits the greedy merge key.
const SCALE: u16 = 12;

/// A corner channel at full level 15.
const FULL: f32 = 15.0 * SCALE as f32;

/// One contact shading step takes a tenth off, about a level and a half of
/// light near the top of the range. Weighs counts against stored light.
const CONTACT_STEP: i32 = 18;

/// (block, sky) per corner in emitted vertex order, each a mean light level
/// times [`SCALE`]. All zero when smooth light is off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct CornerLight([[u8; 2]; 4]);

impl CornerLight {
    /// (block, sky) for one vertex, 0 to 1.
    pub(super) fn channels(self, vertex: usize) -> (f32, f32) {
        let [block, sky] = self.0[vertex];
        (f32::from(block) / FULL, f32::from(sky) / FULL)
    }

    /// Join the brighter pair, judged by contact shading and light together,
    /// so a dark corner is not stretched across the quad. Equal light leaves
    /// the contact rule unchanged.
    pub(super) fn flip_diagonal(self, shading: Corners) -> bool {
        let dark = |i: usize| {
            let [block, sky] = self.0[i];
            i32::from(shading.count(i)) * CONTACT_STEP - i32::from(block.max(sky))
        };
        dark(0) + dark(2) > dark(1) + dark(3)
    }
}

/// Light of a section and its one-cell shell, packed `block | sky << 4` in
/// the [`Neighbourhood`] layout. Shell cells read the same chunks as
/// `World::block_light_at` and `World::sky_light_at`, with the same fallback
/// for a missing section (no block light, open sky).
pub(super) struct LightField {
    cells: [u8; occlusion::CELLS],
}

impl LightField {
    pub(super) fn new(cx: i32, cy: i32, cz: i32, chunk: &Chunk, world: &World) -> Self {
        let mut field = Self {
            cells: [0; occlusion::CELLS],
        };
        for dy in -1i32..=1 {
            for dz in -1i32..=1 {
                for dx in -1i32..=1 {
                    let source = if (dx, dy, dz) == (0, 0, 0) {
                        Some(chunk)
                    } else {
                        world.get_chunk(cx + dx, cy + dy, cz + dz)
                    };
                    let (x, i, w) = occlusion::span(dx);
                    let (y, j, h) = occlusion::span(dy);
                    let (z, k, d) = occlusion::span(dz);
                    for row_y in 0..h {
                        for row_z in 0..d {
                            let start = i + occlusion::SIDE * (k + row_z + occlusion::SIDE * (j + row_y));
                            for (col, cell) in field.cells[start..start + w].iter_mut().enumerate() {
                                *cell = match source {
                                    Some(c) => {
                                        let (a, b, e) = (x + col, y + row_y, z + row_z);
                                        c.block_light_at(a, b, e) | c.sky_light_at(a, b, e) << 4
                                    }
                                    None => 15 << 4,
                                };
                            }
                        }
                    }
                }
            }
        }
        field
    }

    /// The four corners of a visible face of the cube at section cell
    /// (x, y, z). `shape` must have reported the face visible.
    pub(super) fn corners(&self, shape: &Neighbourhood, x: usize, y: usize, z: usize, face: Face) -> CornerLight {
        let (normal, u, v) = occlusion::strides(face);
        let centre = occlusion::index(x, y, z) + normal;
        let open = |offset: isize| !shape.hides_faces(centre + offset);
        let corner = |su: isize, sv: isize| {
            let (side_a, side_b) = (su * u, sv * v);
            let (a, b) = (open(side_a), open(side_b));
            let mut sum = [0u16; 2];
            let mut count = 0u16;
            let mut add = |offset: isize| {
                let cell = self.cells[(centre + offset) as usize];
                sum[0] += u16::from(cell & 15);
                sum[1] += u16::from(cell >> 4);
                count += 1;
            };
            add(0);
            if a {
                add(side_a);
            }
            if b {
                add(side_b);
            }
            if (a || b) && open(side_a + side_b) {
                add(side_a + side_b);
            }
            let k = SCALE / count;
            [(sum[0] * k) as u8, (sum[1] * k) as u8]
        };
        CornerLight([corner(-1, -1), corner(1, -1), corner(1, 1), corner(-1, 1)])
    }
}

#[cfg(test)]
mod tests;
