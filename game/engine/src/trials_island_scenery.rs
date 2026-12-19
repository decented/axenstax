//! The Trials island's scenery (part of `trials_island_layout`): little
//! scenes on the open lawn in each district's own manner, the clock corner's
//! flags and benches, flowers and stones on the banks by the bridge, outcrops
//! on the beaches and rocks out at sea. Pure.
//!
//! Scenery never stands on a plot (open, hinted, hidden or not yet used), its
//! walkway, an avenue, the plaza or the track, so it neither blocks a way to a
//! doorway nor tells how many trials are still to come: the [`Mask`] covers
//! every plot the island has room for, whatever is unlocked.

use super::coast::{hash, smooth};
use super::ground::rise;
use super::shape::{Ground, Shape, SLOT_D, SLOT_W, TRACK};
use super::scenes::{manner, Scene};
use super::{ring, rot, Bounds, District, Grid, GROUND_Y, MIN_Y};
use crate::block::{self, BlockId};

const SEED_CLUSTER: u32 = 0x5CE7_0007;
const SEED_ROCK: u32 = 0x0C7C_0008;
/// Candidate scene centres: a grid this far apart, each nudged up to `JITTER`.
const SPACING: i32 = 10;
const JITTER: i32 = 3;
/// Seeded spots tried in each grid cell.
const TRIES: u32 = 6;

/// The columns scenery keeps off.
pub(super) struct Mask {
    bounds: Bounds,
    cells: Vec<bool>,
}

impl Mask {
    pub(super) fn new(shape: &Shape) -> Mask {
        let bounds = shape.bounds();
        let w = (bounds.max_x - bounds.min_x + 1) as usize;
        let d = (bounds.max_z - bounds.min_z + 1) as usize;
        let mut m = Mask { bounds, cells: vec![false; w * d] };
        let (garden, _) = shape.isle_garden();
        for z in bounds.min_z..=bounds.max_z {
            for x in bounds.min_x..=bounds.max_x {
                let isle = shape.on_isle(x, z) || (shape.has_isle() && -z > shape.sand_r() + 1);
                let keep = if isle {
                    x.abs() <= garden + 1
                } else {
                    ring(x, z) <= TRACK.1 + 2 || x.abs().min(z.abs()) <= 4
                };
                if keep {
                    m.mark(x, z);
                }
            }
        }
        // Every plot the island has room for, its walkway and two blocks round it.
        let plot = |m: &mut Mask, turns: u8, d: i32, x0: i32| {
            for u in -3..=SLOT_W + 2 {
                for v in -4..=SLOT_D {
                    let (x, z) = rot(turns, x0 + u, -(d + v));
                    m.mark(x, z);
                }
            }
        };
        for turns in 0..4 {
            for (d, x0) in shape.district_plots() {
                plot(&mut m, turns, d, x0);
            }
        }
        for (d, x0) in shape.bloom_plots() {
            plot(&mut m, 0, d, x0);
        }
        m
    }

    fn slot(&self, x: i32, z: i32) -> Option<usize> {
        let b = self.bounds;
        b.contains(x, z).then(|| ((z - b.min_z) * (b.max_x - b.min_x + 1) + (x - b.min_x)) as usize)
    }

    fn mark(&mut self, x: i32, z: i32) {
        if let Some(i) = self.slot(x, z) {
            self.cells[i] = true;
        }
    }

    /// Does scenery keep off this column? (Everything off the built area too.)
    pub(super) fn blocked(&self, x: i32, z: i32) -> bool {
        self.slot(x, z).is_none_or(|i| self.cells[i])
    }
}

/// Lay all the scenery.
pub(super) fn dress(g: &mut Grid, shape: &Shape, mask: &Mask) {
    clock_corners(g);
    scenes(g, shape, mask);
    banks(g, shape);
    stones(g, shape);
}


/// Scenes on a grid over the open lawn: each candidate tries its district's
/// kinds (in an order its hash picks) until one fits.
fn scenes(g: &mut Grid, shape: &Shape, mask: &Mask) {
    let b = g.bounds;
    let mut gz = b.min_z;
    while gz <= b.max_z {
        let mut gx = b.min_x;
        while gx <= b.max_x {
            // A few seeded spots in this grid cell, each kind of scene and each
            // turn at each: the first that fits is built.
            'cell: for attempt in 0..TRIES {
                let h = hash(SEED_CLUSTER ^ attempt.wrapping_mul(0x9E37), gx, gz);
                let span = (2 * JITTER + 1) as u32;
                let cx = gx + (h % span) as i32 - JITTER;
                let cz = gz + ((h / span) % span) as i32 - JITTER;
                let kinds = manner(shape, cx, cz);
                let first = (h >> 12) as usize;
                for k in 0..kinds.len() {
                    let scene = &kinds[(first + k) % kinds.len()];
                    for t in 0..4 {
                        let turn = (((h >> 20) + t) % 4) as u8;
                        if try_scene(g, shape, mask, scene, cx, cz, turn) {
                            break 'cell;
                        }
                    }
                }
            }
            gx += SPACING;
        }
        gz += SPACING;
    }
}

/// A scene cell's column, the scene centred on `(cx, cz)` and turned.
fn scene_cell(scene: &Scene, cx: i32, cz: i32, turn: u8, u: i32, v: i32) -> (i32, i32) {
    let (dx, dz) = rot(turn, u - scene.w / 2, v - scene.d / 2);
    (cx + dx, cz + dz)
}

fn try_scene(g: &mut Grid, shape: &Shape, mask: &Mask, scene: &Scene, cx: i32, cz: i32, turn: u8) -> bool {
    // Every cell (and one round, for crowns) is open lawn, all at one height: a
    // scene drawn over a knoll's slope would break its crown or wall into steps.
    let (x0, z0) = scene_cell(scene, cx, cz, turn, 0, 0);
    let level = rise(shape, x0, z0);
    for v in -1..=scene.d {
        for u in -1..=scene.w {
            let (x, z) = scene_cell(scene, cx, cz, turn, u, v);
            if mask.blocked(x, z) || shape.ground(x, z) != Some(Ground::Land) {
                return false;
            }
            let y = GROUND_Y + rise(shape, x, z);
            if (scene.flat && y != GROUND_Y) || y != GROUND_Y + level {
                return false;
            }
            if g.get(x, y, z) != block::GRASS || (1..=7).any(|h| g.get(x, y + h, z) != block::AIR) {
                return false;
            }
        }
    }
    (scene.draw)(&mut |u, v, h, b| {
        let (x, z) = scene_cell(scene, cx, cz, turn, u, v);
        g.set(x, GROUND_Y + level + h, z, b);
    });
    true
}

/// The clock corner's dressing, at each outer corner of the track: a flag on
/// a pole, a stone bench facing the track and two course markers.
fn clock_corners(g: &mut Grid) {
    let edge = TRACK.1 + 1;
    for turns in 0..4_u8 {
        let mut put = |x: i32, z: i32, h: i32, b: BlockId| {
            let (wx, wz) = rot(turns, x, z);
            g.set(wx, GROUND_Y + h, wz, b);
        };
        put(edge, -edge, 1, block::FENCE_POST);
        put(edge, -edge, 2, block::FENCE_POST);
        put(edge, -edge, 3, if turns % 2 == 0 { block::BANNER_RED } else { block::BANNER_WHITE });
        put(edge - 2, -edge, 1, block::STONE_SLAB);
        put(edge - 3, -edge, 1, block::STONE_SLAB);
        put(edge, -(edge - 2), 1, District::Clock.colour());
        put(edge, -(edge - 4), 1, block::WALLPAPER_WHITE);
    }
}

/// The banks either side of the bridge: grass and flowers gathered on both
/// shores, a stone or two among them.
fn banks(g: &mut Grid, shape: &Shape) {
    if !shape.has_isle() {
        return;
    }
    let near = shape.land_r() - 1;
    let far = shape.isle_near() + 1;
    for (cx, d, seed) in [(-6, near, 1), (6, near, 2), (-5, far, 3), (5, far, 4), (8, near - 1, 5)] {
        for dz in -1..=1 {
            for dx in -2..=2 {
                let (x, z) = (cx + dx, -(d + dz));
                if g.get(x, GROUND_Y, z) != block::GRASS || g.get(x, GROUND_Y + 1, z) != block::AIR {
                    continue;
                }
                let h = hash(seed, x, z);
                let b = match h % 7 {
                    0 => block::COBBLESTONE,
                    1 | 2 => block::TALL_GRASS,
                    3 => block::FIELD_POPPY,
                    4 => block::BUTTERCUP,
                    5 => block::CORNFLOWER,
                    _ => continue,
                };
                g.set(x, GROUND_Y + 1, z, b);
            }
        }
    }
}

/// Low stone outcrops at the water's edge, and a few rocks standing out at sea.
fn stones(g: &mut Grid, shape: &Shape) {
    let b = g.bounds;
    let facing_isle = |x: i32, z: i32| shape.has_isle() && -z > x.abs() - 6;
    for z in b.min_z..=b.max_z {
        for x in b.min_x..=b.max_x {
            if x.abs().min(z.abs()) <= 6 || facing_isle(x, z) || shape.in_core(x, z) || shape.on_isle(x, z) {
                continue;
            }
            let ground = shape.ground(x, z);
            let (out, swell, _) = shape.main_edge(x, z);
            let shore = ground == Some(Ground::Sand) || (ground == Some(Ground::Land) && swell - out < 1.5);
            let n = smooth(SEED_ROCK, x, z, 5);
            if !shore || n < 0.8 {
                continue;
            }
            // On natural ground only, never a scene's pond, channel or tilled soil.
            let y = GROUND_Y + rise(shape, x, z);
            if g.get(x, y + 1, z) != block::AIR || ![block::GRASS, block::SAND, block::GRAVEL].contains(&g.get(x, y, z)) {
                continue;
            }
            g.set(x, y + 1, z, block::STONE);
            if n > 0.87 {
                g.set(x, y + 2, z, block::COBBLESTONE);
            }
        }
    }
    // Rocks at sea, on three bearings away from the isle.
    for (dx, dz) in [(2_i32, 3_i32), (-3, 2), (3, -1)] {
        let m = dx.abs().max(dz.abs());
        let at = |t: i32| (dx * t / m, dz * t / m);
        let Some(t) = (shape.core_r()..shape.island_r()).find(|t| {
            (0..=2).all(|k| {
                let (x, z) = at(t + k);
                shape.ground(x, z) == Some(Ground::Water)
            })
        }) else {
            continue;
        };
        let (x, z) = at(t + 2);
        let h = hash(SEED_ROCK, x, z);
        for (i, (rx, rz)) in [(0, 0), (1, 0), (0, 1), (1, 1)].into_iter().enumerate() {
            let (rx, rz) = (x + rx, z + rz);
            if i == 3 && h.is_multiple_of(2) {
                continue;
            }
            let clear = (-1..=1).all(|a| (-1..=1).all(|c| shape.ground(rx + a, rz + c) == Some(Ground::Water)));
            if !clear {
                continue;
            }
            let top = GROUND_Y + if i == 0 { 2 } else { 1 };
            for y in MIN_Y..=top {
                g.set(rx, y, rz, if y > GROUND_Y { block::COBBLESTONE } else { block::STONE });
            }
        }
    }
}
