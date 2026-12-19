//! The Trials island's ground (part of `trials_island_layout`): land, sand and
//! sea, the plaza, the track, each district's avenue, the bridge to the Bloom
//! isle with the tree at its heart, and the wild flowers. Pure.

use super::shape::{Ground, Shape, CHANNEL, PLAZA_R, TRACK};
use super::{ring, District, Frame, Grid, GROUND_Y, MAX_Y, MIN_Y};
use crate::block::{self, BlockId};

/// Land, sand and sea over the whole built area; the plaza, the track and the
/// plaza's corner lanterns.
pub(super) fn base(g: &mut Grid, shape: &Shape) {
    let b = g.bounds;
    for z in b.min_z..=b.max_z {
        for x in b.min_x..=b.max_x {
            let Some(ground) = shape.ground(x, z) else { continue };
            for y in GROUND_Y + 1..=MAX_Y {
                g.set(x, y, z, block::AIR);
            }
            let r = ring(x, z);
            let (under, top) = match ground {
                Ground::Water => {
                    g.set(x, GROUND_Y, z, block::WATER);
                    g.set(x, GROUND_Y - 1, z, block::WATER);
                    continue;
                }
                Ground::Sand => (block::SAND, block::SAND),
                Ground::Land if shape.on_isle(x, z) => (block::DIRT, block::GRASS),
                Ground::Land if r < PLAZA_R => (block::DIRT, block::MARBLE),
                Ground::Land if r == PLAZA_R => (block::DIRT, block::SANDSTONE),
                Ground::Land if (TRACK.0..=TRACK.1).contains(&r) => (block::DIRT, District::Clock.colour()),
                Ground::Land => (block::DIRT, block::GRASS),
            };
            for y in MIN_Y..GROUND_Y {
                // Sand over the sea floor would fall: it rests on a sandstone course.
                g.set(x, y, z, if y == MIN_Y && under == block::SAND { block::SANDSTONE } else { under });
            }
            g.set(x, GROUND_Y, z, top);
        }
    }
    for (x, z) in [(-PLAZA_R, -PLAZA_R), (PLAZA_R, -PLAZA_R), (-PLAZA_R, PLAZA_R), (PLAZA_R, PLAZA_R)] {
        lamp(g, x, z, block::PAPER_LANTERN_WHITE);
    }
}

/// A lantern on a two-post stand.
fn lamp(g: &mut Grid, x: i32, z: i32, lantern: BlockId) {
    g.set(x, GROUND_Y + 1, z, block::FENCE_POST);
    g.set(x, GROUND_Y + 2, z, block::FENCE_POST);
    g.set(x, GROUND_Y + 3, z, lantern);
}

/// A district's avenue from the plaza through its rows to the shore, paved
/// and edged in its colour (the track stays the track), with a lamp each side
/// where it meets the sand (`lantern`: the district's own, or the Bloom isle's
/// where the avenue runs on over the bridge).
pub(super) fn avenue(f: &mut Frame<'_>, district: District, lantern: BlockId, shape: &Shape) {
    let end = shape.land_r();
    for z in -end..=-(PLAZA_R + 1) {
        if (TRACK.0..=TRACK.1).contains(&-z) {
            continue;
        }
        for x in -2..=2 {
            f.set(x, GROUND_Y, z, if x.abs() == 2 { district.colour() } else { block::SANDSTONE });
        }
    }
    for x in [-3, 3] {
        for y in GROUND_Y + 1..=GROUND_Y + 2 {
            f.own(x, y, -end, block::FENCE_POST);
        }
        f.own(x, GROUND_Y + 3, -end, lantern);
    }
}

/// The bridge from the north shore to the Bloom isle: a plank deck over the
/// sand and the channel, railed over the water with a pink lamp at the far end
/// of each rail (the avenue's lamps light the near end), and the isle's path on
/// to its front row.
pub(super) fn bridge(f: &mut Frame<'_>, shape: &Shape) {
    let colour = District::Bloom.colour();
    let water = (shape.sand_r() + 1, shape.sand_r() + CHANNEL);
    for d in shape.land_r() + 1..shape.isle_near() {
        for x in -3..=3_i32 {
            let deck = if x.abs() == 3 { block::SPRUCE_PLANKS } else { block::OAK_PLANKS };
            f.own(x, GROUND_Y, -d, deck);
        }
        if (water.0..=water.1).contains(&d) {
            for x in [-3, 3] {
                f.own(x, GROUND_Y + 1, -d, block::FENCE_POST);
                if d == water.1 {
                    f.own(x, GROUND_Y + 2, -d, block::FENCE_POST);
                    f.own(x, GROUND_Y + 3, -d, District::Bloom.lantern());
                }
            }
        }
    }
    for d in shape.isle_near()..=shape.isle_front_row() + 1 {
        for x in -2..=2 {
            f.own(x, GROUND_Y, -d, if x.abs() == 2 { colour } else { block::SANDSTONE });
        }
    }
}

/// The tree at the heart of the Bloom isle, where the bridge's path ends.
pub(super) fn isle_tree(f: &mut Frame<'_>, shape: &Shape) {
    let z = -(shape.isle_front_row() + 4);
    for y in GROUND_Y + 1..=GROUND_Y + 4 {
        f.own(0, y, z, block::OAK_LOG);
    }
    for (y, r) in [(GROUND_Y + 4, 2_i32), (GROUND_Y + 5, 2), (GROUND_Y + 6, 1), (GROUND_Y + 7, 0)] {
        for dz in -r..=r {
            for dx in -r..=r {
                let corner = r == 2 && dx.abs() == 2 && dz.abs() == 2;
                if corner || (dx == 0 && dz == 0 && y <= GROUND_Y + 4) {
                    continue;
                }
                f.own(dx, y, z + dz, block::OAK_LEAVES);
            }
        }
    }
}

/// Slim birches along the four diagonals, between the districts, from just
/// past the track to the shore: never on a plot (a plot stays strictly inside
/// its wedge) and with leaves only above the tallest diorama.
pub(super) fn diagonal_trees(g: &mut Grid, shape: &Shape) {
    const FIRST: i32 = 16;
    const STEP: i32 = 8;
    let mut k = FIRST;
    while k <= shape.land_r() - 2 {
        for (sx, sz) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let (x, z) = (sx * k, sz * k);
            for y in GROUND_Y + 1..=GROUND_Y + 5 {
                g.set(x, y, z, block::BIRCH_LOG);
            }
            for (y, r) in [(GROUND_Y + 5, 1_i32), (GROUND_Y + 6, 1), (GROUND_Y + 7, 0)] {
                for dz in -r..=r {
                    for dx in -r..=r {
                        if g.get(x + dx, y, z + dz) == block::AIR {
                            g.set(x + dx, y, z + dz, block::BIRCH_LEAVES);
                        }
                    }
                }
            }
        }
        k += STEP;
    }
}

/// Wild flowers on the open lawn (never on a path, a plinth, or where a
/// doorway puts a player back), thick on the Bloom isle.
pub(super) fn flowers(g: &mut Grid, shape: &Shape) {
    const KINDS: [BlockId; 3] = [block::CORNFLOWER, block::FIELD_POPPY, block::BUTTERCUP];
    let b = g.bounds;
    for z in b.min_z..=b.max_z {
        for x in b.min_x..=b.max_x {
            if ring(x, z) <= TRACK.1 + 1 || g.get(x, GROUND_Y, z) != block::GRASS || g.get(x, GROUND_Y + 1, z) != block::AIR {
                continue;
            }
            let every = if shape.on_isle(x, z) { 5 } else { 23 };
            let h = (x.wrapping_mul(73_856_093) ^ z.wrapping_mul(19_349_663)) as u32;
            if !h.is_multiple_of(every) {
                continue;
            }
            let keep_clear = g.doorways.iter().any(|d| {
                let (rx, rz) = (d.return_pos[0].floor() as i32, d.return_pos[2].floor() as i32);
                (x - rx).abs() <= 1 && (z - rz).abs() <= 1
            });
            if !keep_clear {
                g.set(x, GROUND_Y + 1, z, KINDS[(h / every % 3) as usize]);
            }
        }
    }
}
