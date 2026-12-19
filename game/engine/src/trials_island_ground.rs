//! The Trials island's ground (part of `trials_island_layout`): land, beach
//! and sea, the plaza and its compass, the track, each district's avenue, the
//! bridge to the Bloom isle with the tree and garden at its heart, and the
//! wild flowers. Pure.

use super::coast::{hash, smooth, unit};
use super::shape::{Ground, Shape, CHANNEL, PLAZA_R, TRACK};
use super::{ring, District, Frame, Grid, GROUND_Y, MAX_Y, MIN_Y};
use crate::block::{self, BlockId};

const SEED_HILL: u32 = 0x4111_0004;
const SEED_GRAVEL: u32 = 0x6A7E_0005;
const SEED_DRIFT: u32 = 0xF10A_0006;

/// How many blocks a lawn column stands above the floor: low knolls on the
/// main island's shore lawn, never in the core (where every path runs), never
/// within two blocks of the water, and at most one block beside the core.
pub(super) fn rise(shape: &Shape, x: i32, z: i32) -> i32 {
    if shape.in_core(x, z) || shape.on_isle(x, z) || shape.ground(x, z) != Some(Ground::Land) {
        return 0;
    }
    let (out, swell, _) = shape.main_edge(x, z);
    let inland = swell - out;
    if inland < 2.5 {
        return 0;
    }
    let n = smooth(SEED_HILL, x, z, 6) * 0.75 + smooth(SEED_HILL ^ 7, x, z, 3) * 0.25;
    let h = ((n - 0.52) * 7.0).floor().clamp(0.0, 2.0) as i32;
    // Never on an avenue, and only a step beside one or beside the core.
    let off_axis = x.abs().min(z.abs());
    if off_axis <= 4 {
        return 0;
    }
    let beside = ring(x, z) <= shape.core_r() + 1 || off_axis <= 6;
    h.min((inland - 1.5) as i32).min(if beside { 1 } else { 2 })
}

/// Is this a shingle (gravel) stretch of beach? Away from the avenues' ends
/// and the bridge.
fn shingle(shape: &Shape, x: i32, z: i32) -> bool {
    x.abs().min(z.abs()) > 6 && !shape.on_isle(x, z) && smooth(SEED_GRAVEL, x, z, 8) > 0.66
}

/// Land, beach and sea over the whole built area; the plaza and its compass,
/// the track and the plaza's corner lanterns.
pub(super) fn base(g: &mut Grid, shape: &Shape) {
    let b = g.bounds;
    for z in b.min_z..=b.max_z {
        for x in b.min_x..=b.max_x {
            let Some(ground) = shape.ground(x, z) else { continue };
            for y in GROUND_Y + 1..=MAX_Y {
                g.set(x, y, z, block::AIR);
            }
            let r = ring(x, z);
            let top = match ground {
                Ground::Water => {
                    // Down to the bottom row, so an older island's earth there is washed away.
                    for y in MIN_Y..=GROUND_Y {
                        g.set(x, y, z, block::WATER);
                    }
                    continue;
                }
                Ground::Sand => {
                    // Sand over the water would fall: it rests on sandstone from the sea floor up.
                    for y in MIN_Y..GROUND_Y - 1 {
                        g.set(x, y, z, block::SANDSTONE);
                    }
                    g.set(x, GROUND_Y - 1, z, block::SAND);
                    g.set(x, GROUND_Y, z, if shingle(shape, x, z) { block::GRAVEL } else { block::SAND });
                    continue;
                }
                Ground::Land if shape.on_isle(x, z) => block::GRASS,
                Ground::Land if r < PLAZA_R => block::MARBLE,
                Ground::Land if r == PLAZA_R => block::SANDSTONE,
                Ground::Land if (TRACK.0..=TRACK.1).contains(&r) => District::Clock.colour(),
                Ground::Land => block::GRASS,
            };
            for y in MIN_Y..GROUND_Y {
                g.set(x, y, z, block::DIRT);
            }
            let h = rise(shape, x, z);
            for y in GROUND_Y..GROUND_Y + h {
                g.set(x, y, z, block::DIRT);
            }
            g.set(x, GROUND_Y + h, z, top);
        }
    }
    for (x, z) in [(-PLAZA_R, -PLAZA_R), (PLAZA_R, -PLAZA_R), (-PLAZA_R, PLAZA_R), (PLAZA_R, PLAZA_R)] {
        lamp(g, x, z, block::PAPER_LANTERN_WHITE);
    }
    compass(g);
}

/// The compass let into the plaza, flush: a marble heart (where a visit
/// starts), cream round it, an arm in each district's colour pointing down its
/// avenue (the north arm runs on in Bloom's pink, to the isle), copper between
/// and the clock corner's red at the four corners.
fn compass(g: &mut Grid) {
    for z in -2..=2_i32 {
        for x in -2..=2_i32 {
            let b = match (x, z) {
                (0, 0) => block::MARBLE,
                (0, -2..=-1) => District::Make.colour(),
                (1..=2, 0) => District::Tend.colour(),
                (0, 1..=2) => District::Tech.colour(),
                (-2..=-1, 0) => District::Brave.colour(),
                _ if x.abs() == 2 && z.abs() == 2 => District::Clock.colour(),
                _ if x.abs() == 1 && z.abs() == 1 => block::LIMESTONE,
                _ => block::GRANITE,
            };
            g.set(x, GROUND_Y, z, b);
        }
    }
    g.set(0, GROUND_Y, -3, District::Bloom.colour());
}

/// A lantern on a two-post stand.
fn lamp(g: &mut Grid, x: i32, z: i32, lantern: BlockId) {
    g.set(x, GROUND_Y + 1, z, block::FENCE_POST);
    g.set(x, GROUND_Y + 2, z, block::FENCE_POST);
    g.set(x, GROUND_Y + 3, z, lantern);
}

/// A district's avenue from the plaza through its rows to the beach, paved
/// and edged in its colour (the track stays the track), with a lamp each side
/// where it meets the sand (`lantern`: the district's own, or the Bloom isle's
/// where the avenue runs on over the bridge).
pub(super) fn avenue(f: &mut Frame<'_>, district: District, lantern: BlockId, shape: &Shape) {
    let end = shape.axis_end(f.turns);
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
/// of each rail (the avenue's lamps light the near end), stone footings at the
/// water's edges, and the isle's path on to its front row.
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
    // Footings: a stone pier under each rail at both ends of the water, and a
    // stone each side of the deck where it leaves the beach.
    for d in [water.0, water.1] {
        for x in [-3, 3] {
            for y in MIN_Y..GROUND_Y {
                f.own(x, y, -d, block::COBBLESTONE);
            }
        }
        for x in [-4, 4] {
            for y in MIN_Y..=GROUND_Y {
                f.own(x, y, -d, block::COBBLESTONE);
            }
        }
    }
    for d in shape.isle_near()..=shape.isle_front_row() + 1 {
        for x in -2..=2 {
            f.own(x, GROUND_Y, -d, if x.abs() == 2 { colour } else { block::SANDSTONE });
        }
    }
}

/// The isle's garden, where the bridge's path ends: the tree at its heart, a
/// willow over a little pond to one side, and drifts of flowers round them.
pub(super) fn isle_garden(f: &mut Frame<'_>, shape: &Shape) {
    let t = shape.isle_front_row() + 4;
    let z = -t;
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
    let (half, _) = shape.isle_garden();
    // The pond, east of the tree: three wide, four long, a reed edge.
    for dz in -1..=2 {
        for x in half - 2..=half {
            f.own(x, GROUND_Y, z + dz, block::WATER);
        }
    }
    for (x, dz) in [(half - 2, -2), (half, 3), (half - 1, 3)] {
        f.own(x, GROUND_Y + 1, z + dz, block::TALL_GRASS);
    }
    // The willow, west of the tree: a spruce trunk, a wide crown, and leaves
    // hanging from its rim.
    let wx = -(half - 1);
    for y in GROUND_Y + 1..=GROUND_Y + 4 {
        f.own(wx, y, z, block::SPRUCE_LOG);
    }
    for (y, r) in [(GROUND_Y + 5, 2_i32), (GROUND_Y + 6, 1)] {
        for dz in -r..=r {
            for dx in -r..=r {
                if r == 2 && dx.abs() == 2 && dz.abs() == 2 {
                    continue;
                }
                f.own(wx + dx, y, z + dz, block::JUNGLE_LEAVES);
            }
        }
    }
    for (dx, dz, low) in [(-2, -1, 3), (-2, 1, 2), (-1, 2, 3), (1, 2, 3), (2, 0, 3), (1, -2, 2), (-1, -2, 3)] {
        for y in GROUND_Y + low..GROUND_Y + 5 {
            f.own(wx + dx, y, z + dz, block::JUNGLE_LEAVES);
        }
    }
}

/// Wild flowers on the open lawn (never on a path, a plinth, or where a
/// doorway puts a player back): scattered everywhere, gathered into drifts of
/// one kind here and there, thick in the isle's garden.
pub(super) fn flowers(g: &mut Grid, shape: &Shape, keep_off: &dyn Fn(i32, i32) -> bool) {
    const KINDS: [BlockId; 3] = [block::CORNFLOWER, block::FIELD_POPPY, block::BUTTERCUP];
    let b = g.bounds;
    let (half, (g0, g1)) = shape.isle_garden();
    for z in b.min_z..=b.max_z {
        for x in b.min_x..=b.max_x {
            if ring(x, z) <= TRACK.1 + 1 {
                continue;
            }
            let y = GROUND_Y + rise(shape, x, z);
            if g.get(x, y, z) != block::GRASS || g.get(x, y + 1, z) != block::AIR {
                continue;
            }
            let garden = shape.on_isle(x, z) && x.abs() <= half && (g0..=g1).contains(&-z);
            let drift = !keep_off(x, z) && smooth(SEED_DRIFT, x, z, 7) > 0.74;
            let every = if garden { 2 } else if drift { 3 } else if shape.on_isle(x, z) { 6 } else { 29 };
            let h = hash(SEED_DRIFT, x, z);
            // Nothing grows in a doorway, on its plinth or where a visit comes back.
            let keep_clear = g.doorways.iter().any(|d| {
                let (rx, rz) = (d.return_pos[0].floor() as i32, d.return_pos[2].floor() as i32);
                let near_return = (x - rx).abs() <= 1 && (z - rz).abs() <= 1;
                let near_door = (d.open_min[0] - 2..=d.open_max[0] + 2).contains(&x)
                    && (d.open_min[1] - 2..=d.open_max[1] + 2).contains(&z);
                near_return || near_door
            });
            if keep_clear {
                continue;
            }
            if !h.is_multiple_of(every) {
                // Tufts of long grass in the lawn.
                if !garden && (h >> 7) % 9 == 4 {
                    g.set(x, y + 1, z, block::TALL_GRASS);
                }
                continue;
            }
            // A drift is mostly one kind (the kind of its patch); elsewhere any.
            let kind = if drift || garden {
                let patch = (unit(SEED_DRIFT ^ 3, x.div_euclid(5), z.div_euclid(5)) * 3.0) as usize;
                if h.is_multiple_of(5) { (patch + 1) % 3 } else { patch }
            } else {
                (h / every % 3) as usize
            };
            g.set(x, y + 1, z, KINDS[kind.min(2)]);
        }
    }
}
