//! The Trials island's little scenes (part of `trials_island_layout`, laid
//! by `trials_island_scenery`): three kinds for each district, each in its
//! manner. A scene is drawn in its own cells `(u, v)`, `h` above the ground;
//! the scenery turns it and sets it on the lawn. Pure data.

use super::shape::Shape;
use crate::block::{self, BlockId};

/// One scene's drawing: `put(u, v, h, block)` puts a block `h` above the
/// ground at scene cell `(u, v)` (`h` 0 replaces the turf).
pub(super) type Draw = fn(&mut dyn FnMut(i32, i32, i32, BlockId));

/// A kind of scene: its size, whether it needs flat ground, and its drawing.
pub(super) struct Scene {
    pub(super) w: i32,
    pub(super) d: i32,
    pub(super) flat: bool,
    pub(super) draw: Draw,
}

/// A tree: a trunk `tall` high at `(u, v)` and a crown of `leaves` on top.
fn tree(put: &mut dyn FnMut(i32, i32, i32, BlockId), u: i32, v: i32, tall: i32, log: BlockId, leaves: BlockId, wide: bool) {
    for h in 1..=tall {
        put(u, v, h, log);
    }
    let r: i32 = if wide { 2 } else { 1 };
    for (h, r) in [(tall, r), (tall + 1, r), (tall + 2, r - 1)] {
        for dv in -r..=r {
            for du in -r..=r {
                let corner = r == 2 && du.abs() == 2 && dv.abs() == 2;
                if corner || (du == 0 && dv == 0 && h == tall) {
                    continue;
                }
                put(u + du, v + dv, h, leaves);
            }
        }
    }
    if !wide {
        put(u, v, tall + 3, leaves);
    }
}

/// Logs stacked three, two, one.
fn log_stack(put: &mut dyn FnMut(i32, i32, i32, BlockId), u: i32, v: i32, log: BlockId) {
    for (dv, h) in [(0, 1), (1, 1), (2, 1), (0, 2), (1, 2), (0, 3)] {
        put(u, v + dv, h, log);
    }
}

const MAKE: [Scene; 3] = [
    // An apple tree, poppies fallen under it, and a stack of logs.
    Scene {
        w: 7,
        d: 5,
        flat: false,
        draw: |put| {
            tree(put, 2, 2, 3, block::OAK_LOG, block::OAK_LEAVES, true);
            for (u, v) in [(1, 4), (3, 0), (0, 1)] {
                put(u, v, 1, block::FIELD_POPPY);
            }
            log_stack(put, 6, 1, block::OAK_LOG);
        },
    },
    // A timber shelter over a workbench, logs stacked beside it.
    Scene {
        w: 7,
        d: 5,
        flat: true,
        draw: |put| {
            for (u, v) in [(0, 0), (4, 0), (0, 3), (4, 3)] {
                for h in 1..=2 {
                    put(u, v, h, block::SPRUCE_FENCE_POST);
                }
            }
            for u in 0..=4 {
                for v in 0..=3 {
                    put(u, v, 3, block::SPRUCE_PLANKS);
                }
            }
            put(1, 2, 1, block::CRAFTING_TABLE);
            put(2, 2, 1, block::OAK_PLANKS);
            log_stack(put, 6, 1, block::OAK_LOG);
            put(5, 4, 1, block::OAK_LOG);
        },
    },
    // Two stacks of logs and a chopping stump.
    Scene {
        w: 5,
        d: 5,
        flat: false,
        draw: |put| {
            log_stack(put, 0, 0, block::OAK_LOG);
            log_stack(put, 4, 2, block::BIRCH_LOG);
            put(2, 2, 1, block::OAK_LOG);
            put(2, 4, 1, block::TALL_GRASS);
        },
    },
];

const TEND: [Scene; 3] = [
    // A fenced bed of wheat, carrots and beetroot.
    Scene {
        w: 7,
        d: 5,
        flat: true,
        draw: |put| {
            for u in 0..7 {
                for v in 0..5 {
                    if u == 0 || u == 6 || v == 0 || v == 4 {
                        if (u, v) != (3, 0) {
                            put(u, v, 1, block::FENCE_POST);
                        }
                    } else {
                        put(u, v, 0, block::TILLED_SOIL);
                        let crop = [block::WHEAT_STAGE_3, block::CARROT_STAGE_3, block::BEETROOT_STAGE_3][(v - 1) as usize];
                        put(u, v, 1, crop);
                    }
                }
            }
        },
    },
    // Hay bales and a water trough.
    Scene {
        w: 7,
        d: 5,
        flat: true,
        draw: |put| {
            for (u, v, h) in [(0, 1, 1), (1, 1, 1), (0, 2, 1), (0, 1, 2), (6, 4, 1)] {
                put(u, v, h, block::HAY_BALE);
            }
            for (u, v) in [(2, 2), (5, 2), (3, 1), (4, 1), (3, 3), (4, 3)] {
                put(u, v, 1, block::SPRUCE_PLANKS);
            }
            put(3, 2, 1, block::WATER);
            put(4, 2, 1, block::WATER);
        },
    },
    // Three birches.
    Scene {
        w: 7,
        d: 5,
        flat: false,
        draw: |put| {
            tree(put, 1, 1, 4, block::BIRCH_LOG, block::BIRCH_LEAVES, false);
            tree(put, 4, 3, 5, block::BIRCH_LOG, block::BIRCH_LEAVES, false);
            tree(put, 5, 1, 3, block::BIRCH_LOG, block::BIRCH_LEAVES, false);
            put(2, 3, 1, block::TALL_GRASS);
            put(3, 0, 1, block::TALL_GRASS);
        },
    },
];

const TECH: [Scene; 3] = [
    // A stone workshop with windows and a chimney, a lamp wired to it.
    Scene {
        w: 7,
        d: 5,
        flat: true,
        draw: |put| {
            for u in 1..=5 {
                for v in 1..=3 {
                    if u == 1 || u == 5 || v == 1 || v == 3 {
                        for h in 1..=2 {
                            let corner = (u == 1 || u == 5) && (v == 1 || v == 3);
                            put(u, v, h, if corner { block::SLATE } else { block::COBBLESTONE });
                        }
                    }
                    put(u, v, 3, block::SLATE);
                }
            }
            put(3, 1, 1, block::AIR);
            put(3, 1, 2, block::AIR);
            put(1, 2, 2, block::GLASS);
            put(5, 2, 2, block::GLASS);
            put(5, 3, 4, block::COBBLESTONE);
            for u in 0..=2 {
                put(u, 0, 1, block::CABLE);
            }
            put(0, 1, 1, block::IRON_BLOCK);
            put(0, 1, 2, block::ELECTRIC_LAMP);
        },
    },
    // A copper-lined water channel with a grate across it.
    Scene {
        w: 7,
        d: 5,
        flat: true,
        draw: |put| {
            for u in 0..7 {
                put(u, 1, 0, block::GRANITE);
                put(u, 3, 0, block::GRANITE);
                put(u, 2, 0, if u == 0 || u == 6 { block::GRANITE } else { block::WATER });
            }
            put(3, 2, 1, block::IRON_BARS);
            for u in [1, 5] {
                put(u, 4, 1, block::IRON_BLOCK);
                put(u, 4, 2, block::ELECTRIC_LAMP);
            }
        },
    },
    // A little machine on a slate plinth, wired to a lamp post.
    Scene {
        w: 5,
        d: 5,
        flat: true,
        draw: |put| {
            for u in 1..=3 {
                for v in 1..=3 {
                    put(u, v, 0, block::SLATE);
                }
            }
            put(2, 2, 1, block::IRON_BLOCK);
            put(2, 2, 2, block::GRANITE);
            put(2, 2, 3, block::ELECTRIC_LAMP);
            put(3, 2, 1, block::CABLE);
            put(4, 2, 1, block::CABLE);
            put(4, 0, 1, block::SPRUCE_FENCE_POST);
            put(4, 0, 2, block::SPRUCE_FENCE_POST);
            put(4, 0, 3, block::ELECTRIC_LAMP);
        },
    },
];

const BRAVE: [Scene; 3] = [
    // A broken length of battlement, rubble and a violet banner.
    Scene {
        w: 7,
        d: 5,
        flat: false,
        draw: |put| {
            for (u, tall) in [(0, 2), (1, 3), (2, 1), (3, 3), (4, 2), (6, 1)] {
                for h in 1..=tall {
                    put(u, 2, h, if (u + h) % 3 == 0 { block::COBBLESTONE } else { block::COBBLED_DEEPSLATE });
                }
            }
            put(3, 2, 4, block::BANNER_PURPLE);
            for (u, v) in [(1, 4), (4, 0), (6, 3)] {
                put(u, v, 1, block::COBBLESTONE);
            }
        },
    },
    // A training yard: dark timber posts, a straw dummy, a banner on a pole.
    Scene {
        w: 7,
        d: 5,
        flat: true,
        draw: |put| {
            for u in 1..=5 {
                for v in 1..=3 {
                    put(u, v, 0, block::GRAVEL);
                }
            }
            for (u, v) in [(1, 1), (3, 3), (5, 1)] {
                put(u, v, 1, block::DARK_OAK_LOG);
                put(u, v, 2, block::DARK_OAK_LOG);
            }
            put(6, 3, 1, block::DARK_OAK_FENCE_POST);
            put(6, 3, 2, block::HAY_BALE);
            put(6, 3, 3, block::PUMPKIN);
            put(0, 4, 1, block::DARK_OAK_FENCE_POST);
            put(0, 4, 2, block::DARK_OAK_FENCE_POST);
            put(0, 4, 3, block::BANNER_PURPLE);
        },
    },
    // The broken corner of a tower.
    Scene {
        w: 5,
        d: 5,
        flat: false,
        draw: |put| {
            for (u, v, tall) in [(0, 0, 4), (1, 0, 3), (2, 0, 1), (0, 1, 3), (0, 2, 2), (3, 0, 1)] {
                for h in 1..=tall {
                    put(u, v, h, block::COBBLED_DEEPSLATE);
                }
            }
            put(0, 0, 5, block::BANNER_PURPLE);
            put(2, 2, 1, block::COBBLESTONE);
            put(3, 3, 1, block::COBBLESTONE);
        },
    },
];

const BLOOM: [Scene; 3] = [
    // A drift of flowers round a tuft of grass.
    Scene {
        w: 7,
        d: 5,
        flat: false,
        draw: |put| {
            for u in 0..7_i32 {
                for v in 0..5_i32 {
                    let (du, dv) = (u - 3, v - 2);
                    if du * du * 4 + dv * dv * 9 > 36 {
                        continue;
                    }
                    let b = if du.abs() <= 1 && dv == 0 {
                        block::TALL_GRASS
                    } else if (u + 2 * v) % 4 == 0 {
                        block::BUTTERCUP
                    } else {
                        block::FIELD_POPPY
                    };
                    put(u, v, 1, b);
                }
            }
        },
    },
    // A little willow.
    Scene {
        w: 5,
        d: 5,
        flat: false,
        draw: |put| {
            tree(put, 2, 2, 3, block::SPRUCE_LOG, block::JUNGLE_LEAVES, true);
            for (u, v) in [(0, 1), (4, 3), (1, 4), (3, 0), (0, 3), (4, 1)] {
                put(u, v, 2, block::JUNGLE_LEAVES);
            }
        },
    },
    // A pond with reeds and flowers at its edge.
    Scene {
        w: 7,
        d: 5,
        flat: true,
        draw: |put| {
            for u in 2..=4 {
                for v in 1..=3 {
                    put(u, v, 0, block::WATER);
                }
            }
            for (u, v, b) in [
                (1, 1, block::TALL_GRASS),
                (5, 3, block::TALL_GRASS),
                (5, 2, block::TALL_GRASS),
                (1, 3, block::CORNFLOWER),
                (5, 1, block::CORNFLOWER),
                (3, 0, block::BUTTERCUP),
                (3, 4, block::CORNFLOWER),
            ] {
                put(u, v, 1, b);
            }
        },
    },
];

/// Which district's manner a lawn column is dressed in.
pub(super) fn manner(shape: &Shape, x: i32, z: i32) -> &'static [Scene] {
    if shape.on_isle(x, z) {
        &BLOOM
    } else if -z >= x.abs() {
        &MAKE
    } else if x >= z.abs() {
        &TEND
    } else if z >= x.abs() {
        &TECH
    } else {
        &BRAVE
    }
}
