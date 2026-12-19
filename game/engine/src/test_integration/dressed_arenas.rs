//! Trials P2-1 and P2-6: arenas dressed in real scenery, and the seed-pinned
//! runs on the current generator.
//!
//! A trial on a natural world stands on a `pad` (`arena_build::pad`) on a
//! pinned `arena_seed`. These tests generate each pinned world exactly as a
//! fresh launch does (the v4 generator, the spawn column's spawn point, the
//! arena built through `arena_build::build_arena`, then relit) and prove, with
//! no GPU: the pad is level and open to the sky, every arena block has a floor
//! under it (or a block beside it), every mob stands in air on solid ground, and there is scenery in
//! the start view. The races' courses and the timed runs' spawns are proven
//! the same way. `check_pad` is the lint half (`trials_lint`'s ground check).

use crate::biome::{BiomeGenerator, Generator};
use crate::block::{self, BlockId, BlockRegistry};
use crate::chunk::CHUNK_SIZE;
use crate::scenario::{ArenaPad, ArenaSetup, ScenarioDef};
use crate::world::World;

/// Whether `def` builds on a natural world (not flat, not the Workshop).
pub(crate) fn natural(def: &ScenarioDef) -> bool {
    !matches!(def.world_type.as_deref(), Some("flat") | Some("workshop"))
}

fn block_named(name: &str) -> Option<BlockId> {
    crate::commands::builtins::give::resolve_item(name, 1).ok().and_then(|s| s.item.as_block())
}

/// Every `[dx, dy, dz]` the arena writes or stands a mob on.
fn arena_cells(arena: &ArenaSetup) -> Vec<[i32; 3]> {
    let mut out: Vec<[i32; 3]> = arena.blocks.iter().map(|b| b.at).collect();
    for f in &arena.fills {
        out.push(f.from);
        out.push(f.to);
    }
    for m in &arena.mobs {
        let fan = ((m.count.max(1) - 1) as f32 * 0.8 + 0.5).floor() as i32;
        out.push(m.at);
        out.push([m.at[0] + fan, m.at[1], m.at[2]]);
    }
    out
}

/// The lint half: an arena on a natural world has a pinned seed and a pad
/// within the caps, every cell it writes is on the pad and under its clear
/// height, and its `look` is near.
pub(super) fn check_pad(token: &str, def: &ScenarioDef, arena: &ArenaSetup) -> Result<(), String> {
    if let Some(at) = arena.look
        && !at.iter().all(|n| (-32..=32).contains(n))
    {
        return Err(format!("{token}: `look` {at:?} is more than 32 cells from the spawn; keep it near the arena."));
    }
    if !natural(def) {
        return Ok(());
    }
    let fix = "docs/authoring/trials.md \"Dressed arenas\"";
    let Some(pad) = &arena.pad else {
        return Err(format!(
            "{token}: an arena on a natural world needs a `pad` (level ground cleared for it), or its blocks can \
             be buried or float. Add one, or set `\"world_type\": \"flat\"` ({fix})."
        ));
    };
    if def.arena_seed.is_none() {
        return Err(format!(
            "{token}: a dressed arena needs a pinned `arena_seed`, so its spot is the one that was checked ({fix})."
        ));
    }
    if !pad.within_limits() {
        return Err(format!(
            "{token}: the pad {:?}..{:?} (with its blend ring) reaches more than {} cells from the spawn, or covers \
             more than {} columns: keep it round the spawn ({fix}).",
            pad.from,
            pad.to,
            crate::scenario::MAX_PAD_REACH,
            crate::scenario::MAX_PAD_COLUMNS
        ));
    }
    if pad.columns() > crate::scenario::MAX_PAD_COLUMNS
        || !(2..=crate::scenario::MAX_PAD_CLEAR).contains(&pad.clear)
        || !(0..=crate::scenario::MAX_PAD_BLEND).contains(&pad.blend)
    {
        return Err(format!(
            "{token}: the pad is over a cap (at most {} columns, `clear` 2 to {}, `blend` 0 to {}) ({fix}).",
            crate::scenario::MAX_PAD_COLUMNS,
            crate::scenario::MAX_PAD_CLEAR,
            crate::scenario::MAX_PAD_BLEND
        ));
    }
    for name in [&pad.floor, &pad.under] {
        if block_named(name).is_none_or(|id| block::is_fluid(id)) {
            return Err(format!("{token}: pad block `{name}` is not a solid block ({fix})."));
        }
    }
    for at in arena_cells(arena) {
        if !pad.covers(at[0], at[2]) {
            return Err(format!(
                "{token}: arena cell {at:?} is off the pad {:?}..{:?}: grow the pad to cover it ({fix}).",
                pad.from, pad.to
            ));
        }
        if at[1] >= pad.clear - 1 {
            return Err(format!("{token}: arena cell {at:?} is above the pad's clear height {} ({fix}).", pad.clear));
        }
    }
    Ok(())
}

/// A natural world generated as a fresh launch generates it: v4 at `seed`,
/// `radius` chunk columns round the spawn column, lit. Returns the world, its
/// generator and the spawn cell (the arena's origin).
pub(crate) fn launch_world(seed: u32, radius: i32) -> (World, BiomeGenerator, (i32, i32, i32)) {
    let bg = BiomeGenerator::new(seed, Generator::V4);
    let mut world = World::new();
    let registry = BlockRegistry::new();
    let (scx, scz) = crate::chunk_stream::world_spawn_chunk(&world, &bg);
    for cx in scx - radius..=scx + radius {
        for cz in scz - radius..=scz + radius {
            world.generate_column(cx, cz, &bg);
        }
    }
    for cx in scx - radius..=scx + radius {
        for cz in scz - radius..=scz + radius {
            crate::lighting::run_initial_pass_for_column(&mut world, cx, cz, &registry);
        }
    }
    let spawn = crate::chunk_stream::world_spawn_point(&world, &bg);
    (world, bg, (spawn.x.floor() as i32, spawn.y.floor() as i32, spawn.z.floor() as i32))
}

/// The chunk radius that holds `pad` and its ring round the spawn.
fn radius_for(pad: &ArenaPad) -> i32 {
    let (lo, hi) = pad.bounds();
    let reach = [lo[0], lo[1], hi[0], hi[1]].iter().map(|v| v.abs()).max().unwrap_or(0) + pad.blend_cells() + 2;
    reach / CHUNK_SIZE as i32 + 2
}

/// Ground a mob or a block can stand on.
fn solid(registry: &BlockRegistry, id: BlockId) -> bool {
    id != block::AIR && !block::is_fluid(id) && registry.is_solid(id)
}

/// Every bundled trial with a natural-world arena, `(token, def)`.
pub(crate) fn dressed_trials() -> Vec<(&'static str, ScenarioDef)> {
    let mut out = vec![(
        "onboarding",
        crate::scenario::load_scenario_def(crate::scenario::ONBOARDING_JSON).expect("onboarding parses"),
    )];
    for (name, bytes) in crate::scenario::EXPLORER_CHALLENGES {
        out.push((name, crate::scenario::load_scenario_def(bytes).expect("bundled trial parses")));
    }
    for name in ["hash-dash", "satori-rush"] {
        out.push((name, crate::scenario::named_builtin_def(name).expect("a built-in run")));
    }
    out.retain(|(_, d)| d.arena.is_some() && natural(d));
    out
}

/// Build `token`'s arena on its pinned seed and list what is wrong with it.
fn problems(token: &str, def: &ScenarioDef) -> Vec<String> {
    let arena = def.arena.as_ref().expect("dressed trials have an arena");
    let pad = arena.pad.as_ref().expect("the lint holds every dressed arena to a pad");
    let seed = def.arena_seed.expect("the lint holds every dressed arena to a seed");
    let (mut world, _bg, origin) = launch_world(seed, radius_for(pad));
    let registry = BlockRegistry::new();
    let (mut water, mut lava, mut ecs) =
        (crate::water::WaterSystem::new(), crate::lava::LavaSystem::new(), hecs::World::new());
    crate::arena_build::build_arena(&mut world, &mut water, &mut lava, &mut ecs, &registry, origin, arena);
    let (ox, oy, oz) = origin;
    let mut bad = Vec::new();
    let authored: std::collections::HashSet<[i32; 3]> = {
        let mut set: std::collections::HashSet<[i32; 3]> = arena.blocks.iter().map(|b| b.at).collect();
        for f in &arena.fills {
            for dx in f.from[0].min(f.to[0])..=f.from[0].max(f.to[0]) {
                for dy in f.from[1].min(f.to[1])..=f.from[1].max(f.to[1]) {
                    for dz in f.from[2].min(f.to[2])..=f.from[2].max(f.to[2]) {
                        set.insert([dx, dy, dz]);
                    }
                }
            }
        }
        set
    };
    let floor = block_named(&pad.floor).unwrap();
    let (lo, hi) = pad.bounds();
    // The pad: its floor, ground under it, open air above it, open sky.
    for dz in lo[1]..=hi[1] {
        for dx in lo[0]..=hi[0] {
            let (x, z) = (ox + dx, oz + dz);
            if !authored.contains(&[dx, -1, dz]) && world.get_block(x, oy - 1, z) != floor {
                bad.push(format!("pad [{dx}, {dz}]: floor is {} not {floor}", world.get_block(x, oy - 1, z)));
            }
            if !authored.contains(&[dx, -2, dz]) && !solid(&registry, world.get_block(x, oy - 2, z)) {
                bad.push(format!("pad [{dx}, {dz}]: nothing solid under the floor"));
            }
            for dy in 0..48 {
                let here = world.get_block(x, oy + dy, z);
                if !authored.contains(&[dx, dy, dz]) && dy < pad.clear && solid(&registry, here) {
                    bad.push(format!("pad [{dx}, {dz}]: solid {here} at dy {dy}, under the clear height"));
                    break;
                }
                if dy >= pad.clear && solid(&registry, here) && !block::is_any_leaves(here) {
                    bad.push(format!("pad [{dx}, {dz}]: ground {here} hangs over the pad at dy {dy}"));
                    break;
                }
            }
            let open = (0..pad.clear).all(|dy| !authored.contains(&[dx, dy, dz]));
            if open && world.sky_light_at(x, oy + pad.clear - 1, z) < 14 {
                bad.push(format!("pad [{dx}, {dz}]: not open to the sky"));
            }
        }
    }
    // Every single arena block has something under it, or beside it (a
    // lintel or an awning rests on its posts, a crown of leaves on its trunk).
    for b in &arena.blocks {
        let [dx, dy, dz] = b.at;
        let (x, y, z) = (ox + dx, oy + dy, oz + dz);
        let held = [(0, -1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)]
            .iter()
            .any(|&(ax, ay, az)| world.get_block(x + ax, y + ay, z + az) != block::AIR);
        if !held {
            bad.push(format!("block {} at {:?} floats (air under it)", b.block, b.at));
        }
    }
    // Every fill's bottom layer has something under it.
    for f in &arena.fills {
        let y = f.from[1].min(f.to[1]) - 1;
        for dx in f.from[0].min(f.to[0])..=f.from[0].max(f.to[0]) {
            for dz in f.from[2].min(f.to[2])..=f.from[2].max(f.to[2]) {
                if world.get_block(ox + dx, oy + y, oz + dz) == block::AIR {
                    bad.push(format!("fill {} floats at [{dx}, {y}, {dz}]", f.block));
                }
            }
        }
    }
    // Every mob stands in air (feet and head) on solid ground.
    for m in &arena.mobs {
        for i in 0..m.count.max(1) {
            let x = (ox as f32 + m.at[0] as f32 + 0.5 + i as f32 * 0.8).floor() as i32;
            let (y, z) = (oy + m.at[1], oz + m.at[2]);
            let (feet, head, ground) = (world.get_block(x, y, z), world.get_block(x, y + 1, z), world.get_block(x, y - 1, z));
            if feet != block::AIR || head != block::AIR || !solid(&registry, ground) {
                bad.push(format!("mob {} #{i} at {:?}: feet {feet}, head {head}, ground {ground}", m.mob, m.at));
            }
        }
    }
    // Scenery in the start view: water, trees or a rise within 64 cells of the
    // spawn, in a 100-degree cone round the look direction.
    let look = arena.look.unwrap_or([1, 0, 0]);
    let dir = glam::Vec2::new(look[0] as f32, look[2] as f32).normalize_or(glam::Vec2::X);
    let (mut water, mut trees, mut rise, mut seen) = (0, 0, 0, 0);
    for ddx in (-64i32..=64).step_by(2) {
        for ddz in (-64i32..=64).step_by(2) {
            let v = glam::Vec2::new(ddx as f32, ddz as f32);
            let d = v.length();
            if !(16.0..=64.0).contains(&d) || v.dot(dir) / d < 0.64 {
                continue;
            }
            let (x, z) = (ox + ddx, oz + ddz);
            let top = world.column_top_y(x, z);
            let Some(y) = (0..=top).rev().find(|&y| world.get_block(x, y, z) != block::AIR) else { continue };
            seen += 1;
            let b = world.get_block(x, y, z);
            if block::is_fluid(b) {
                water += 1;
            } else if block::is_any_leaves(b) || block::is_any_log_block(b) {
                trees += 1;
            } else if y >= oy + 4 {
                rise += 1;
            }
        }
    }
    let scenery = water + trees + rise;
    eprintln!("DRESSED {token} seed {seed} origin {origin:?}: view water {water} trees {trees} rise {rise} of {seen}");
    if seen == 0 || scenery * 10 < seen {
        bad.push(format!("the start view is bare: water {water}, trees {trees}, rises {rise} of {seen} columns"));
    }
    if water * 10 > seen * 7 {
        bad.push(format!("the start view is mostly water ({water} of {seen} columns)"));
    }
    bad
}

#[test]
fn every_dressed_arena_stands_level_on_its_pinned_seed() {
    let trials = dressed_trials();
    assert!(!trials.is_empty(), "no dressed trials found: this test would prove nothing");
    let mut bad = Vec::new();
    for (token, def) in &trials {
        for p in problems(token, def) {
            bad.push(format!("{token}: {p}"));
        }
    }
    assert!(bad.is_empty(), "{} problems:\n{}", bad.len(), bad.join("\n"));
}

/// The top ground of a column (leaves, logs, plants and air skipped; water
/// counts, and reads as wet).
fn top(world: &World, registry: &BlockRegistry, x: i32, z: i32) -> (i32, BlockId) {
    let ceiling = world.column_top_y(x, z);
    for y in (1..=ceiling).rev() {
        let b = world.get_block(x, y, z);
        if block::is_fluid(b) || solid(registry, b) && !block::is_any_leaves(b) && !block::is_any_log_block(b) {
            return (y, b);
        }
    }
    (-1, block::AIR)
}

/// Every race's course on its pinned seed: the start and finish columns are
/// dry ground, not a tree (the start teleport and the finish beacon snap to
/// the top block, leaves and all), and the line between is mostly land. The
/// Sprint's line is open, dry and nearly flat end to end ("nothing to dodge").
#[test]
fn every_race_course_is_dry_open_land_on_its_pinned_seed() {
    let registry = BlockRegistry::new();
    let mut bad = Vec::new();
    for def in crate::trials::CATALOG {
        let bg = BiomeGenerator::new(def.seed, Generator::V4);
        let mut world = World::new();
        let anchor_world = World::new();
        let anchor = crate::chunk_stream::world_spawn_xz(&anchor_world, &bg);
        let [sx, sz, fx, fz] = crate::trials::course_cells(def, anchor);
        let len = ((fx - sx) as f32).hypot((fz - sz) as f32);
        let steps = len.ceil() as i32;
        let cs = CHUNK_SIZE as i32;
        let mut done = std::collections::HashSet::new();
        let line: Vec<(i32, i32)> = (0..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                ((sx as f32 + (fx - sx) as f32 * t).floor() as i32, (sz as f32 + (fz - sz) as f32 * t).floor() as i32)
            })
            .collect();
        for &(x, z) in &line {
            for (cx, cz) in [(x.div_euclid(cs), z.div_euclid(cs))] {
                if done.insert((cx, cz)) {
                    world.generate_column(cx, cz, &bg);
                }
            }
        }
        let (mut wet, mut treed, mut steep) = (0, 0, 0);
        let mut last = top(&world, &registry, sx, sz).0;
        for &(x, z) in &line {
            let (y, b) = top(&world, &registry, x, z);
            if block::is_fluid(b) {
                wet += 1;
            }
            let above = world.get_block(x, y + 1, z);
            if block::is_any_log_block(above) || block::is_any_log_block(world.get_block(x, y + 2, z)) {
                treed += 1;
            }
            if (y - last).abs() > 1 {
                steep += 1;
            }
            last = y;
        }
        let n = line.len();
        eprintln!(
            "COURSE {} seed {} anchor {anchor:?} start ({sx},{sz}) finish ({fx},{fz}): {n} cells, wet {wet}, trees {treed}, steps>1 {steep}",
            def.id, def.seed
        );
        for (what, x, z) in [("start", sx, sz), ("finish", fx, fz)] {
            let (y, b) = top(&world, &registry, x, z);
            // The race stands the runner on the column's top block, so a
            // crown anywhere over the start would be where it begins.
            let over = (1..=24).any(|dy| {
                let c = world.get_block(x, y + dy, z);
                block::is_any_leaves(c) || block::is_any_log_block(c)
            });
            if block::is_fluid(b) || y < 63 || over {
                bad.push(format!("{}: the {what} ({x}, {z}) is not open dry ground (top {b} at y {y}, tree over it {over})", def.id));
            }
        }
        if def.id == "sprint" && (wet > 0 || treed > 0 || steep > 2) {
            bad.push(format!("sprint: the line is not open and flat (wet {wet}, trees {treed}, big steps {steep})"));
        }
        if wet * 5 > n {
            bad.push(format!("{}: more than a fifth of the line is water ({wet} of {n})", def.id));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The timed runs that pin a seed with no arena (Scavenger, Dig Dash, Satori
/// Rush) start on dry, preferred ground on the current generator.
#[test]
fn the_seeded_runs_start_on_dry_ground_on_the_current_generator() {
    let defs = [
        ("scavenger", crate::scenario::named_builtin_def("scavenger").unwrap()),
        ("hash-dash", crate::scenario::hash_dash_def()),
        ("satori-rush", crate::scenario::satori_rush_def()),
    ];
    for (token, def) in defs {
        let seed = def.arena_seed.unwrap_or_else(|| panic!("{token} pins a seed"));
        let bg = BiomeGenerator::new(seed, Generator::V4);
        let col = crate::spawn_search::world_spawn_column(&bg);
        assert_eq!(col.kind, crate::spawn_search::SpawnKind::Preferred, "{token}: seed {seed} spawns on {col:?}");
    }
}
