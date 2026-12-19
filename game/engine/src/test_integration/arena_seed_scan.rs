//! The search the dressed arenas' pinned seeds came from (ignored: it
//! generates hundreds of worlds). For each trial it ranks seeds whose spawn
//! (the current generator's spawn column) is a fair spot: level enough to pad
//! with little cut or fill, no water, trees or buildings on or next to the pad,
//! and a pleasant start view towards the arena: water, trees or hills in sight,
//! no cliff face close in front, not all sea.
//!
//! Run: SCAN_SEEDS=400 SCAN_TRIALS=fish,ride cargo test --lib -- --ignored --nocapture arena_seed_scan
//! (SCAN_TRIALS defaults to every bundled arena trial; `race` scans the race
//! courses instead.)

use super::dressed_arenas::launch_world;
use crate::biome::{Biome, BiomeGenerator, Generator};
use crate::block::{self, BlockRegistry};
use crate::scenario::ArenaSetup;
use crate::world::World;

fn seed_list(n: u32) -> Vec<u32> {
    (1..=n).map(|i| i.wrapping_mul(2_654_435_761) ^ 0x7A1A).collect()
}

/// A trial's footprint (arena extent plus a margin, always round the spawn)
/// and the look direction (towards the arena's middle).
fn footprint(arena: &ArenaSetup) -> ([i32; 2], [i32; 2], glam::Vec2) {
    if let (Some(pad), Some(look)) = (&arena.pad, arena.look) {
        let (lo, hi) = pad.bounds();
        return (lo, hi, glam::Vec2::new(look[0] as f32, look[2] as f32).normalize_or(glam::Vec2::X));
    }
    let (mut lo, mut hi) = ([-2, -2], [2, 2]);
    let mut sum = glam::Vec2::ZERO;
    let mut n = 0.0;
    let mut take = |at: [i32; 3]| {
        lo = [lo[0].min(at[0] - 2), lo[1].min(at[2] - 2)];
        hi = [hi[0].max(at[0] + 2), hi[1].max(at[2] + 2)];
        sum += glam::Vec2::new(at[0] as f32, at[2] as f32);
        n += 1.0;
    };
    for b in &arena.blocks {
        take(b.at);
    }
    for m in &arena.mobs {
        take(m.at);
    }
    for f in &arena.fills {
        take(f.from);
        take(f.to);
    }
    let dir = if n > 0.0 { (sum / n).normalize_or(glam::Vec2::X) } else { glam::Vec2::X };
    (lo, hi, dir)
}

fn made(registry: &BlockRegistry, id: block::BlockId) -> bool {
    let name = registry.get(id).name;
    ["plank", "cobble", "glass", "chest", "torch", "fence", "brick", "door", "bed", "book", "furnace", "craft", "lantern", "hay", "wool", "slab", "stair", "rail", "path", "farmland", "wheat", "carrot", "potato", "bell", "lectern", "barrel"]
        .iter()
        .any(|w| name.contains(w))
}

struct Spot {
    seed: u32,
    origin: (i32, i32, i32),
    score: f32,
    note: String,
}

/// Top ground (not leaves or logs), and whether water stands on it.
fn ground(world: &World, registry: &BlockRegistry, x: i32, z: i32) -> (i32, bool, block::BlockId) {
    let ceiling = world.column_top_y(x, z);
    for y in (1..=ceiling).rev() {
        let b = world.get_block(x, y, z);
        if block::is_fluid(b) {
            return (y, true, b);
        }
        if b != block::AIR && registry.is_solid(b) && !block::is_any_leaves(b) && !block::is_any_log_block(b) {
            return (y, false, b);
        }
    }
    (-1, false, block::AIR)
}

fn judge(world: &World, registry: &BlockRegistry, origin: (i32, i32, i32), lo: [i32; 2], hi: [i32; 2], dir: glam::Vec2) -> Option<(f32, String)> {
    let (ox, oy, oz) = origin;
    let floor = oy - 1;
    let mut cut_fill = 0;
    // The pad and its ring (blend 4) plus a canopy margin of 3: dry, no trunk,
    // nothing built.
    for dz in lo[1] - 7..=hi[1] + 7 {
        for dx in lo[0] - 7..=hi[0] + 7 {
            let (x, z) = (ox + dx, oz + dz);
            let (y, wet, b) = ground(world, registry, x, z);
            let ring = dx < lo[0] - 4 || dx > hi[0] + 4 || dz < lo[1] - 4 || dz > hi[1] + 4;
            if y < 0 {
                return None;
            }
            for yy in y + 1..=y + 12 {
                let c = world.get_block(x, yy, z);
                if block::is_any_log_block(c) {
                    return None;
                }
                if !ring && block::is_any_leaves(c) {
                    return None;
                }
            }
            if ring {
                continue;
            }
            if wet || made(registry, b) || made(registry, world.get_block(x, y + 1, z)) {
                return None;
            }
            let on_pad = (lo[0]..=hi[0]).contains(&dx) && (lo[1]..=hi[1]).contains(&dz);
            if on_pad {
                cut_fill += (y - floor).abs();
            } else if (y - floor).abs() > 6 {
                cut_fill += (y - floor).abs() - 6;
            }
        }
    }
    let cols = ((hi[0] - lo[0] + 1) * (hi[1] - lo[1] + 1)) as f32;
    let mean_dev = cut_fill as f32 / cols;
    if mean_dev > 1.2 {
        return None;
    }
    // The view: a cone of 100 degrees round `dir`, 14 to 72 cells out.
    let (mut water, mut trees, mut rise, mut cliff, mut seen) = (0, 0, 0, 0, 0);
    for ddx in (-72i32..=72).step_by(2) {
        for ddz in (-72i32..=72).step_by(2) {
            let v = glam::Vec2::new(ddx as f32, ddz as f32);
            let d = v.length();
            if !(14.0..=72.0).contains(&d) || v.dot(dir) / d < 0.64 {
                continue;
            }
            let (x, z) = (ox + ddx, oz + ddz);
            let (y, wet, _) = ground(world, registry, x, z);
            if y < 0 {
                continue;
            }
            seen += 1;
            let treed = (y + 1..=y + 8).any(|yy| block::is_any_leaves(world.get_block(x, yy, z)));
            if wet {
                water += 1;
            } else if treed {
                trees += 1;
            }
            if !wet && y >= oy + 5 {
                rise += 1;
            }
            if d < 26.0 && y >= oy + 12 {
                cliff += 1;
            }
        }
    }
    if seen == 0 {
        return None;
    }
    let f = |n: i32| n as f32 / seen as f32;
    let (w, t, r, c) = (f(water), f(trees), f(rise), f(cliff));
    if w > 0.6 || c > 0.05 {
        return None;
    }
    // Want some of each: a little water, some trees, some rising ground.
    let score = (w.min(0.25) * 4.0) + (t.min(0.35) * 3.0) + (r.min(0.3) * 2.0) - mean_dev * 0.5
        + if w > 0.02 && t > 0.05 { 0.6 } else { 0.0 };
    Some((score, format!("water {:.2} trees {:.2} rise {:.2} cliff {:.2} dev {:.2}", w, t, r, c, mean_dev)))
}

#[test]
#[ignore = "a long search over hundreds of generated worlds; run by hand when picking seeds"]
fn arena_seed_scan() {
    let n: u32 = std::env::var("SCAN_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(200);
    let want: Option<Vec<String>> = std::env::var("SCAN_TRIALS").ok().map(|v| v.split(',').map(str::to_string).collect());
    if want.as_ref().is_some_and(|w| w.iter().any(|t| t == "race")) {
        return race_scan(n);
    }
    let registry = BlockRegistry::new();
    let mut trials: Vec<(&str, ArenaSetup)> = Vec::new();
    for (name, bytes) in crate::scenario::EXPLORER_CHALLENGES {
        let def = crate::scenario::load_scenario_def(bytes).unwrap();
        if let Some(a) = def.arena {
            trials.push((name, a));
        }
    }
    let ob = crate::scenario::load_scenario_def(crate::scenario::ONBOARDING_JSON).unwrap();
    trials.push(("onboarding", ob.arena.unwrap()));
    if let Some(w) = &want {
        trials.retain(|(t, _)| w.iter().any(|x| x == t));
    }
    let mut best: Vec<Vec<Spot>> = trials.iter().map(|_| Vec::new()).collect();
    for seed in seed_list(n) {
        let bg = BiomeGenerator::new(seed, Generator::V4);
        let col = crate::spawn_search::world_spawn_column(&bg);
        if col.kind != crate::spawn_search::SpawnKind::Preferred {
            continue;
        }
        // Cheap first look from the pure height field: the spawn must sit on
        // ground within 3 of its neighbours over 12 cells, with some water or
        // relief within 64.
        let y0 = bg.surface_y(col.x, col.z);
        let level = (-12..=12).step_by(3).all(|a| (-12..=12).step_by(3).all(|b| (bg.surface_y(col.x + a, col.z + b) - y0).abs() <= 3));
        if !level {
            continue;
        }
        let mut interest = 0;
        for a in (-64..=64).step_by(8) {
            for b in (-64..=64).step_by(8) {
                let y = bg.surface_y(col.x + a, col.z + b);
                if y < 63 || matches!(bg.biome_at(col.x + a, col.z + b), Biome::River) || y > y0 + 6 {
                    interest += 1;
                }
            }
        }
        if interest < 6 {
            continue;
        }
        let (world, _bg, origin) = launch_world(seed, 5);
        for (i, (_, arena)) in trials.iter().enumerate() {
            let (lo, hi, dir) = footprint(arena);
            if let Some((score, note)) = judge(&world, &registry, origin, lo, hi, dir) {
                best[i].push(Spot { seed, origin, score, note });
            }
        }
    }
    for (i, (token, arena)) in trials.iter().enumerate() {
        let (lo, hi, dir) = footprint(arena);
        best[i].sort_by(|a, b| b.score.total_cmp(&a.score));
        eprintln!("SCAN {token} footprint {lo:?}..{hi:?} look {dir:?}: {} spots", best[i].len());
        for s in best[i].iter().take(8) {
            eprintln!("SCAN   {token} seed {} origin {:?} score {:.2} {}", s.seed, s.origin, s.score, s.note);
        }
    }
}

/// Seeds whose race courses (offsets from the spawn column) are dry open land.
fn race_scan(n: u32) {
    let registry = BlockRegistry::new();
    for def in crate::trials::CATALOG {
        let mut found = 0;
        for seed in seed_list(n) {
            let bg = BiomeGenerator::new(seed, Generator::V4);
            let col = crate::spawn_search::world_spawn_column(&bg);
            if col.kind != crate::spawn_search::SpawnKind::Preferred {
                continue;
            }
            let [sx, sz, fx, fz] = crate::trials::course_cells(def, (col.x, col.z));
            // Pure pass along the line first.
            let steps = (((fx - sx) as f32).hypot((fz - sz) as f32)).ceil() as i32;
            let pts: Vec<(i32, i32)> = (0..=steps)
                .map(|i| {
                    let t = i as f32 / steps as f32;
                    ((sx as f32 + (fx - sx) as f32 * t) as i32, (sz as f32 + (fz - sz) as f32 * t) as i32)
                })
                .collect();
            let wet = pts.iter().filter(|&&(x, z)| bg.surface_y(x, z) < 63 || matches!(bg.biome_at(x, z), Biome::River | Biome::Ocean | Biome::DeepOcean)).count();
            let mut steep = 0;
            for w in pts.windows(2) {
                if (bg.surface_y(w[0].0, w[0].1) - bg.surface_y(w[1].0, w[1].1)).abs() > 1 {
                    steep += 1;
                }
            }
            let ok = if def.id == "sprint" { wet == 0 && steep <= 1 } else { wet * 8 <= pts.len() };
            if !ok || bg.surface_y(fx, fz) < 64 {
                continue;
            }
            // Then the real blocks along the line.
            let mut world = World::new();
            let cs = crate::chunk::CHUNK_SIZE as i32;
            let mut done = std::collections::HashSet::new();
            for &(x, z) in &pts {
                if done.insert((x.div_euclid(cs), z.div_euclid(cs))) {
                    world.generate_column(x.div_euclid(cs), z.div_euclid(cs), &bg);
                }
            }
            let (mut wet, mut treed) = (0, 0);
            for &(x, z) in &pts {
                let (y, w, _) = ground(&world, &registry, x, z);
                wet += w as i32;
                treed += (y + 1..=y + 3).any(|yy| {
                    let c = world.get_block(x, yy, z);
                    block::is_any_log_block(c) || block::is_any_leaves(c)
                }) as i32;
            }
            let ends_clear = [(sx, sz), (fx, fz)].iter().all(|&(x, z)| {
                let (y, w, _) = ground(&world, &registry, x, z);
                !w && y >= 63 && !(y + 1..=y + 4).any(|yy| {
                    let c = world.get_block(x, yy, z);
                    block::is_any_log_block(c) || block::is_any_leaves(c)
                })
            });
            let good = ends_clear && if def.id == "sprint" { wet == 0 && treed == 0 } else { wet as usize * 6 <= pts.len() };
            if good {
                eprintln!("RACE {} seed {seed} spawn ({}, {}) wet {wet} trees {treed} of {}", def.id, col.x, col.z, pts.len());
                found += 1;
                if found >= 6 {
                    break;
                }
            }
        }
    }
}
