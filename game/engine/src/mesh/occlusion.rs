//! Spec 03 §4.4. One classification per cell serves all six opaque face
//! passes. Only the one-cell shell is needed beyond the current section.
//! Missing cells are open. Block reads see the same evicted sections as
//! World::get_block and never bring a column back into memory.

use super::{AIR, BlockId, BlockRegistry, CHUNK_SIZE, Face, World};

pub(super) const SIDE: usize = CHUNK_SIZE + 2;
pub(super) const CELLS: usize = SIDE * SIDE * SIDE;
const X: isize = 1;
const Z: isize = SIDE as isize;
const Y: isize = Z * Z;

/// Two high bits in Vertex::tex_layer. Zero means unshaded, including
/// vertices from other passes that use the same shader entry.
const SHIFT: u32 = 24;

/// Occlusion counts in *emitted vertex order*. Keep all four in the greedy
/// merge key, so a gradient can run the full length of a straight wall.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Corners([u8; 4]);

impl Corners {
    pub(super) fn count(self, vertex: usize) -> u8 {
        self.0[vertex]
    }

    pub(super) fn layer_bits(self, vertex: usize) -> u32 {
        u32::from(self.0[vertex]) << SHIFT
    }

    /// Join the brighter pair. Counts increase as visibility decreases.
    pub(super) fn flip_diagonal(self) -> bool {
        let [a, b, c, d] = self.0;
        a + c > b + d
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cell {
    Open,
    /// Occludes the adjacent cube's face but does not take part in AO.
    Plain,
    Solid,
}

impl Cell {
    #[inline]
    fn classify(block: BlockId, at: (i32, i32, i32), world: &World, registry: &BlockRegistry) -> Self {
        // A partial piece, a sculpt with holes or a Workshop-hidden cell
        // cannot hide a cube face. This is also the greedy pass entry rule.
        if block == AIR
            || registry.renders_transparent(block)
            || crate::block_shape::is_shaped(block)
            || world.micro_registry.contains(block)
            || world.is_render_hidden(at.0, at.1, at.2)
        {
            return Self::Open;
        }
        if registry.contact_shading() && !registry.is_fast_leaf(block) && registry.light_emission(block) == 0 {
            Self::Solid
        } else {
            Self::Plain
        }
    }
}

pub(super) struct Neighbourhood {
    cells: [Cell; CELLS],
}

/// Coordinates to copy on one axis, as (section start, cache start, count).
pub(super) fn span(offset: i32) -> (usize, usize, usize) {
    match offset {
        -1 => (CHUNK_SIZE - 1, 0, 1),
        0 => (0, 1, CHUNK_SIZE),
        _ => (0, CHUNK_SIZE + 1, 1),
    }
}

impl Neighbourhood {
    pub(super) fn new(cx: i32, cy: i32, cz: i32, world: &World, registry: &BlockRegistry) -> Self {
        let mut cache = Self {
            cells: [Cell::Open; CELLS],
        };
        // Smooth light reads the same edges and corners (Spec 03 §4.3).
        let shade = registry.samples_neighbours();
        for dy in -1i32..=1 {
            for dz in -1i32..=1 {
                for dx in -1i32..=1 {
                    // Without contact shading or smooth light just six
                    // neighbouring slabs can affect face visibility. Omit
                    // edges and corners.
                    if !shade && dx.abs() + dy.abs() + dz.abs() > 1 {
                        continue;
                    }
                    let (sx, sy, sz) = (cx + dx, cy + dy, cz + dz);
                    let Some(chunk) = world.chunk_for_block_read(sx, sy, sz) else {
                        continue;
                    };
                    if chunk.is_empty() {
                        continue;
                    }
                    let (x, i, w) = span(dx);
                    let (y, j, h) = span(dy);
                    let (z, k, d) = span(dz);
                    let size = CHUNK_SIZE as i32;
                    let (ox, oy, oz) = (sx * size + x as i32, sy * size + y as i32, sz * size + z as i32);
                    for row_y in 0..h {
                        for row_z in 0..d {
                            let start = i + SIDE * (k + row_z + SIDE * (j + row_y));
                            for (col, cell) in cache.cells[start..start + w].iter_mut().enumerate() {
                                let block = chunk.get(x + col, y + row_y, z + row_z);
                                let at = (ox + col as i32, oy + row_y as i32, oz + row_z as i32);
                                *cell = Cell::classify(block, at, world, registry);
                            }
                        }
                    }
                }
            }
        }
        cache
    }

    /// None for a hidden face. The samples all lie in the plane immediately
    /// *outside* the face, so a continuous flat floor never shadows itself.
    #[inline]
    pub(super) fn face(&self, x: usize, y: usize, z: usize, face: Face) -> Option<Corners> {
        let here = index(x, y, z);
        let cell = self.cells[here as usize];
        if cell == Cell::Open {
            return None;
        }
        let (normal, u, v) = strides(face);
        let centre = here + normal;
        if self.cells[centre as usize] != Cell::Open {
            return None;
        }
        if cell == Cell::Plain {
            return Some(Corners::default());
        }
        let solid = |offset: isize| u8::from(self.cells[(centre + offset) as usize] == Cell::Solid);
        let (left, right, low, high) = (solid(-u), solid(u), solid(-v), solid(v));
        Some(Corners([
            corner(left, low, solid(-u - v)),
            corner(right, low, solid(u - v)),
            corner(right, high, solid(u + v)),
            corner(left, high, solid(-u + v)),
        ]))
    }
}

impl Neighbourhood {
    /// Would the cell at this cache index hide an adjacent cube face?
    #[inline]
    pub(super) fn hides_faces(&self, index: isize) -> bool {
        self.cells[index as usize] != Cell::Open
    }
}

/// Cache index of section cell (x, y, z).
#[inline]
pub(super) fn index(x: usize, y: usize, z: usize) -> isize {
    (x + 1 + SIDE * (z + 1 + SIDE * (y + 1))) as isize
}

/// Strides normal to the face, along vertex 0 -> 1 and 0 -> 3
/// respectively. See the winding in emit_quad_frac.
#[inline]
pub(super) fn strides(face: Face) -> (isize, isize, isize) {
    match face {
        Face::Top => (Y, Z, X),
        Face::Bottom => (-Y, X, Z),
        Face::North => (-Z, -X, Y),
        Face::South => (Z, X, Y),
        Face::East => (X, -Z, Y),
        Face::West => (-X, Z, Y),
    }
}

/// A corner enclosed by both sides receives no extra light through the
/// diagonal, even if the diagonally adjacent cell itself is empty.
fn corner(a: u8, b: u8, diagonal: u8) -> u8 {
    if a == 1 && b == 1 { 3 } else { a + b + diagonal }
}

#[cfg(test)]
mod tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod benchmark;
