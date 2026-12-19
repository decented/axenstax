//! The island's layout invariants (§C.3): nothing overlaps, everything fits and
//! can be walked to, the island grows for new trials without moving a plot,
//! the same input gives the same island, and only unlocked trials get doorways.

use super::*;
use crate::trials::{TrialBests, TrialRef, TRIAL_ORDER};
use crate::trials_island_build::{inputs, layout_for};

/// Every trial open (as if all were unlocked), with its real diorama.
fn all_open() -> Vec<SlotInput> {
    let mut slots = inputs(&TrialBests::default());
    for s in &mut slots {
        s.state = SlotState::Open { title: s.token.to_string() };
    }
    slots
}

/// Every trial open, and many more on every shelf, as if the shelves kept
/// filling: the island grown well past today's.
fn grown() -> Vec<SlotInput> {
    let mut slots = all_open();
    for (i, district) in [District::Make, District::Tend, District::Tech, District::Brave, District::Bloom].into_iter().enumerate() {
        for n in 0..(12 + 3 * i) {
            let token: &'static str = Box::leak(format!("more-{district:?}-{n}").into_boxed_str());
            let diorama = vec![([0, 0, 0], block::STONE), ([4, 3, 1], block::OAK_PLANKS)];
            slots.push(SlotInput { token, district, state: SlotState::Open { title: token.to_string() }, diorama });
        }
    }
    slots
}

/// The islands every walk and doorway check runs on: all open, a fresh
/// player's, and the grown one (review 2, N3).
fn islands() -> Vec<(&'static str, IslandLayout)> {
    vec![("all open", layout(&all_open())), ("fresh", layout_for(&TrialBests::default())), ("grown", layout(&grown()))]
}

fn token_of(tref: &TrialRef) -> &'static str {
    match tref {
        TrialRef::Race(id) | TrialRef::Challenge(id) => id,
    }
}

/// Every footprint cell belongs to one trial (or to the island's shared works),
/// and no two doorways' plinths share ground.
fn assert_apart(island: &IslandLayout) {
    let mut seen: std::collections::HashMap<[i32; 3], &str> = std::collections::HashMap::new();
    for (token, cells) in &island.footprints {
        for c in cells {
            if let Some(other) = seen.insert(*c, token) {
                assert!(other == *token, "{token} and {other} both use {c:?}");
            }
        }
    }
    for (i, a) in island.doorways.iter().enumerate() {
        for b in &island.doorways[i + 1..] {
            let apart = a.zone_max[0] < b.zone_min[0]
                || b.zone_max[0] < a.zone_min[0]
                || a.zone_max[1] < b.zone_min[1]
                || b.zone_max[1] < a.zone_min[1];
            assert!(apart, "{} and {} share ground", a.token, b.token);
        }
    }
}

#[test]
fn every_trial_has_a_doorway_when_all_are_open() {
    let slots = all_open();
    // The clock corner does not grow (`trials_lint` says what to do past it).
    assert!(slots.iter().filter(|s| s.district == District::Clock).count() <= CLOCK_DOORWAYS);
    let island = layout(&slots);
    assert_eq!(island.doorways.len(), TRIAL_ORDER.len(), "every trial has a doorway when all are open");
    for (_, tref) in TRIAL_ORDER {
        let token = token_of(tref);
        assert!(island.doorway(token).is_some(), "{token} has no doorway");
        assert!(island.footprints.iter().any(|(t, _)| *t == token), "{token} has no plot");
    }
}

#[test]
fn the_island_grows_for_new_trials_and_no_plot_moves() {
    let before = layout(&all_open());
    let slots = grown();
    let after = layout(&slots);
    assert!(after.shape.rows > before.shape.rows && after.shape.bloom_rows > before.shape.bloom_rows, "it grew");
    assert_eq!(after.doorways.len(), slots.len(), "every new trial has a doorway too");
    assert_apart(&after);
    // Plots join behind the last row, so no plot moves; the Bloom isle as a
    // whole moves out with the shore, its plots keeping their places on it.
    let shift = (after.shape.isle_near() - before.shape.isle_near()) as f32;
    for d in &before.doorways {
        let mut want = d.clone();
        if before.shape.on_isle(d.zone_min[0], d.zone_min[1]) {
            want.return_pos[2] -= shift;
            for z in [&mut want.open_min[1], &mut want.open_max[1], &mut want.zone_min[1], &mut want.zone_max[1], &mut want.exhibit_at[2]] {
                *z -= shift as i32;
            }
        }
        assert_eq!(Some(&want), after.doorway(d.token), "{} moved when the island grew", d.token);
    }
    for d in &after.doorways {
        let (x, z) = (d.return_pos[0].floor() as i32, d.return_pos[2].floor() as i32);
        assert_eq!(after.ground(x, z), Some(Ground::Land), "{} returns off the land", d.token);
    }
}

#[test]
fn no_two_doorways_or_dioramas_overlap() {
    let island = layout(&all_open());
    assert_apart(&island);
}

#[test]
fn every_plot_stays_inside_its_district_and_off_the_plaza_and_track() {
    let island = layout(&all_open());
    for (token, cells) in island.footprints.iter().filter(|(t, _)| *t != SHARED) {
        for c in cells {
            assert_eq!(island.ground(c[0], c[2]), Some(Ground::Land), "{token} reaches {c:?}, past the land");
            assert!(ring(c[0], c[2]) > PLAZA_R, "{token} builds on the plaza at {c:?}");
        }
    }
    for (ttype, tref) in TRIAL_ORDER {
        let token = token_of(tref);
        let district = crate::trials_island_build::district_of(*ttype, *tref);
        let cells = &island.footprints.iter().find(|(t, _)| *t == token).expect("a plot").1;
        for c in cells {
            let (x, z) = (c[0], c[2]);
            let inside = match district {
                District::Make => x.abs() < -z && !island.shape.on_isle(x, z),
                District::Tend => z.abs() < x,
                District::Tech => x.abs() < z,
                District::Brave => z.abs() < -x,
                District::Bloom => island.shape.on_isle(x, z),
                District::Clock => ring(x, z) <= TRACK.1 + 1,
            };
            assert!(inside, "{token} ({district:?}) strays to {c:?}");
            if district != District::Clock {
                assert!(ring(x, z) > TRACK.1 + 1, "{token} builds on the track at {c:?}");
            }
        }
    }
}

#[test]
fn everything_fits_within_the_island() {
    let island = layout(&all_open());
    let b = island.shape.bounds();
    for x in b.min_x - 2..=b.max_x + 2 {
        for z in b.min_z - 2..=b.max_z + 2 {
            for y in MIN_Y - 1..=MAX_Y + 1 {
                if island.block_at(x, y, z) != KEEP {
                    assert!(island.ground(x, z).is_some() && (MIN_Y..=MAX_Y).contains(&y), "{x},{y},{z}");
                }
            }
        }
    }
    let land = |x: i32, z: i32| island.ground(x, z) == Some(Ground::Land);
    for s in &island.signs {
        assert!(land(s.pos[0], s.pos[2]), "sign at {:?}", s.pos);
    }
    for d in &island.doorways {
        assert!(land(d.return_pos[0].floor() as i32, d.return_pos[2].floor() as i32), "{} returns off the land", d.token);
        assert!(land(d.exhibit_at[0], d.exhibit_at[2]));
    }
}

/// Can a player walk from spawn to every doorway's return spot and into every
/// cell of its opening, on today's island and a grown one? (Floor under the
/// feet, room for the body; flowers are walked through.)
#[test]
fn every_doorway_can_be_walked_to_from_the_plaza() {
    for (name, island) in islands() {
        let open = |b: BlockId| b == block::AIR || [block::CORNFLOWER, block::FIELD_POPPY, block::BUTTERCUP].contains(&b);
        let stand = |x: i32, z: i32| {
            let floor = island.block_at(x, GROUND_Y, z);
            floor != KEEP && floor != block::WATER && floor != block::AIR
                && open(island.block_at(x, GROUND_Y + 1, z))
                && open(island.block_at(x, GROUND_Y + 2, z))
        };
        let mut seen = std::collections::HashSet::from([(0, 0)]);
        let mut queue = std::collections::VecDeque::from([(0, 0)]);
        while let Some((x, z)) = queue.pop_front() {
            for (nx, nz) in [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)] {
                if stand(nx, nz) && seen.insert((nx, nz)) {
                    queue.push_back((nx, nz));
                }
            }
        }
        for d in &island.doorways {
            let at = (d.return_pos[0].floor() as i32, d.return_pos[2].floor() as i32);
            assert!(seen.contains(&at), "{name}: {}'s doorway cannot be walked to", d.token);
            for x in d.open_min[0]..=d.open_max[0] {
                for z in d.open_min[1]..=d.open_max[1] {
                    assert!(seen.contains(&(x, z)), "{name}: {}'s opening at {x},{z} cannot be walked into", d.token);
                }
            }
        }
    }
}

#[test]
fn the_bloom_isle_is_in_sight_up_the_make_avenue_and_its_bridge_comes_with_its_trials() {
    let island = layout(&all_open());
    let s = island.shape;
    assert!(s.has_isle());
    // From the plaza, straight up the Make avenue, nothing stands in the way of the isle's tree.
    for z in -(s.isle_front_row() + 3)..=-(PLAZA_R + 1) {
        for x in -1..=1 {
            assert_eq!(island.block_at(x, GROUND_Y + 2, z), block::AIR, "the view north is blocked at {x},{z}");
        }
    }
    assert_eq!(island.block_at(0, GROUND_Y + 2, -(s.isle_front_row() + 4)), block::OAK_LOG, "the isle's tree");
    let deck = -(s.sand_r() + 2);
    assert_eq!(island.block_at(0, GROUND_Y, deck), block::OAK_PLANKS, "the bridge");
    assert!(island.signs.iter().any(|g| g.text.starts_with("Bloom")), "a signpost to the isle");
    // With no Bloom trial showing, the isle stands over the water with no bridge or signpost.
    let mut slots = inputs(&TrialBests::default());
    for slot in slots.iter_mut().filter(|t| t.district == District::Bloom) {
        slot.state = SlotState::Hidden;
    }
    let shut = layout(&slots);
    assert_eq!(shut.shape, s, "the island is the same size whatever is unlocked");
    assert_eq!(shut.block_at(0, GROUND_Y, deck), block::WATER);
    assert!(!shut.signs.iter().any(|g| g.text.starts_with("Bloom")));
    assert_eq!(shut.block_at(0, GROUND_Y + 2, -(s.isle_front_row() + 4)), block::OAK_LOG, "the isle is there");
    assert!(shut.doorways.iter().all(|d| !s.on_isle(d.zone_min[0], d.zone_min[1])));
}

#[test]
fn the_layout_is_deterministic() {
    let bests = TrialBests::default();
    assert_eq!(layout_for(&bests), layout_for(&bests));
    assert_eq!(layout(&all_open()), layout(&all_open()));
}

#[test]
fn a_trial_keeps_its_plot_whatever_else_unlocks() {
    let fresh = layout_for(&TrialBests::default());
    let full = layout(&all_open());
    for d in &fresh.doorways {
        assert_eq!(Some(d), full.doorway(d.token), "{} moved when others unlocked", d.token);
    }
}

#[test]
fn only_unlocked_trials_get_doorways_and_the_next_get_hint_plots() {
    let fresh = TrialBests::default();
    let island = layout_for(&fresh);
    let mut doors: Vec<&str> = island.doorways.iter().map(|d| d.token).collect();
    doors.sort_unstable();
    let mut want: Vec<&str> = TRIAL_ORDER
        .iter()
        .map(|(_, r)| token_of(r))
        .filter(|t| crate::trials_unlock::is_unlocked(t, &fresh))
        .collect();
    want.sort_unstable();
    assert_eq!(doors, want, "a fresh player sees the front shelf and the clock corner");
    // Having done Mine, the next ones show as roped-off plots, still no doorway.
    let mut started = TrialBests::default();
    started.mark_challenge_done(&crate::scenario::named_builtin_def("mine").unwrap().display_name);
    let hints = crate::trials_unlock::next_hints(&started);
    assert!(!hints.is_empty());
    let island = layout_for(&started);
    for (token, hint) in &hints {
        assert!(island.doorway(token).is_none(), "{token} is not unlocked yet");
        assert!(island.signs.iter().any(|s| s.text == *hint), "{token}'s hint sign stands");
    }
    for d in &island.doorways {
        assert!(crate::trials_unlock::is_unlocked(d.token, &started), "{} has a doorway", d.token);
    }
}

#[test]
fn signs_carry_names_and_hints_only_never_counts_or_money_words() {
    let island = layout(&all_open());
    for s in &island.signs {
        assert!(s.text.chars().count() <= crate::sign::SIGN_MAX_CHARS);
        assert!(!s.text.chars().any(|c| c.is_ascii_digit()), "a number on a sign: {:?}", s.text);
        let hits = crate::copy_lint::banned_in(&s.text, crate::copy_lint::BANNED_MONEY_WORDS);
        assert!(hits.is_empty(), "{hits:?}");
    }
    let body = include_str!("trials_island_layout.rs").split("#[cfg(test)]").next().unwrap();
    assert!(crate::copy_lint::banned_in(body, crate::copy_lint::BANNED_MONEY_WORDS).is_empty());
}

#[test]
fn a_doorway_opens_in_its_arch_and_holds_on_its_plinth_only() {
    // Every district's arch (all open), a fresh player's and a grown island.
    for (_, island) in islands() {
        for d in &island.doorways {
            let mid = |a: [i32; 2], b: [i32; 2]| [(a[0] + b[0]) as f32 / 2.0 + 0.5, (GROUND_Y + 1) as f32, (a[1] + b[1]) as f32 / 2.0 + 0.5];
            let inside = mid(d.open_min, d.open_max);
            assert!(d.opens_at(inside) && d.holds(inside), "{}", d.token);
            assert_eq!(island.doorway_opening_at(inside).map(|o| o.token), Some(d.token));
            assert!(!d.holds(d.return_pos), "{} returns the player outside the doorway", d.token);
            assert!(!d.opens_at([inside[0], inside[1] + 4.0, inside[2]]), "standing on the arch is not walking in");
            // The opening is open air, the return spot is clear ground.
            let cells = (d.open_min[0]..=d.open_max[0]).flat_map(|x| (d.open_min[1]..=d.open_max[1]).map(move |z| (x, z)));
            for (x, z) in cells {
                for y in GROUND_Y + 1..=GROUND_Y + 4 {
                    assert_eq!(island.block_at(x, y, z), block::AIR, "{} opening blocked at {x},{y},{z}", d.token);
                }
            }
            let (rx, rz) = (d.return_pos[0].floor() as i32, d.return_pos[2].floor() as i32);
            assert_eq!(island.block_at(rx, GROUND_Y + 1, rz), block::AIR, "{} return spot blocked", d.token);
            assert!(island.block_at(rx, GROUND_Y, rz) != block::WATER);
        }
    }
}

#[test]
fn liquids_in_a_diorama_are_cased_so_nothing_flows_or_burns() {
    let island = layout(&all_open());
    let liquid = |b| b == block::WATER || b == block::LAVA;
    let b = island.shape.bounds();
    for x in b.min_x..=b.max_x {
        for z in b.min_z..=b.max_z {
            if island.ground(x, z) != Some(Ground::Land) {
                continue;
            }
            for y in GROUND_Y..=MAX_Y {
                let b = island.block_at(x, y, z);
                if !liquid(b) {
                    continue;
                }
                let mut around = vec![(x + 1, y, z), (x - 1, y, z), (x, y, z + 1), (x, y, z - 1), (x, y - 1, z)];
                if b == block::LAVA {
                    around.push((x, y + 1, z));
                }
                for (nx, ny, nz) in around {
                    let n = island.block_at(nx, ny, nz);
                    assert!(n != block::AIR, "liquid at {x},{y},{z} touches air at {nx},{ny},{nz}");
                }
            }
        }
    }
}

#[test]
fn the_shore_is_sand_then_water_and_spawn_is_on_the_plaza() {
    let island = layout_for(&TrialBests::default());
    let s = island.shape;
    assert_eq!(island.block_at(0, GROUND_Y, s.axis_end(2) + 1), block::SAND);
    assert_eq!(island.block_at(s.island_r(), GROUND_Y, 0), block::WATER);
    assert_eq!(island.block_at(s.island_r() + 1, GROUND_Y, 0), KEEP, "the world beyond is untouched");
    let (sx, sz) = (SPAWN[0].floor() as i32, SPAWN[2].floor() as i32);
    assert_eq!(island.block_at(sx, GROUND_Y, sz), block::MARBLE);
    assert_eq!(island.block_at(sx, GROUND_Y + 1, sz), block::AIR);
    assert!(island.is_protected(s.island_r() + 1, 0) && !island.is_protected(s.island_r() + 2, 0));
    assert!(island.is_protected(0, -(s.isle_far() + 1)), "the isle is protected too");
    // A signpost to each district and one for the track; the Bloom isle's once its bridge is built.
    let all = [District::Make, District::Tend, District::Tech, District::Brave, District::Bloom, District::Clock];
    let posts = |l: &IslandLayout| l.signs.iter().filter(|g| all.iter().any(|d| d.signpost() == g.text)).count();
    let bloom_shows = inputs(&TrialBests::default()).iter().any(|t| t.district == District::Bloom && t.state != SlotState::Hidden);
    assert_eq!(posts(&island), if bloom_shows { 6 } else { 5 });
    assert_eq!(posts(&layout(&all_open())), 6);
}

#[test]
fn no_sand_or_gravel_rests_on_water_air_or_the_sea_floor() {
    for island in [layout(&all_open()), layout_for(&TrialBests::default())] {
        let b = island.shape.bounds();
        for x in b.min_x..=b.max_x {
            for z in b.min_z..=b.max_z {
                for y in MIN_Y..=MAX_Y {
                    if !block::falls(island.block_at(x, y, z)) {
                        continue;
                    }
                    let under = island.block_at(x, y - 1, z);
                    assert!(
                        under != KEEP && under != block::AIR && under != block::WATER,
                        "a falling block at {x},{y},{z} rests on {under}"
                    );
                }
            }
        }
    }
}

/// The island stands on the sea floor: under every land or beach column there
/// is no water, down to the sea's lowest row, so nothing
/// hangs over open sea (review 2, N12).
#[test]
fn the_island_stands_on_the_sea_floor() {
    let def = crate::scenario::trials_island_def();
    assert_eq!(def.water_depth.map(i32::from), Some(SEA_DEPTH), "the island world's sea is SEA_DEPTH deep");
    for (name, island) in islands() {
        let b = island.shape.bounds();
        for x in b.min_x..=b.max_x {
            for z in b.min_z..=b.max_z {
                // The land and its beaches (a bridge's deck spans open water).
                let top = island.block_at(x, GROUND_Y, z);
                if !matches!(island.ground(x, z), Some(Ground::Land | Ground::Sand)) || top == block::WATER {
                    continue;
                }
                // Down to the sea's lowest water row, over its sand floor.
                for y in GROUND_Y - SEA_DEPTH + 1..GROUND_Y {
                    let b = island.block_at(x, y, z);
                    assert!(b != KEEP && b != block::WATER && b != block::AIR, "{name}: {x},{z} hangs over {b} at {y}");
                }
            }
        }
    }
}

/// A rock or outcrop stands on natural ground, never on a scene's pond, a
/// channel's water or tilled soil (review 2, N11).
#[test]
fn no_stone_sits_on_water_or_tilled_soil() {
    for (name, island) in islands() {
        let b = island.shape.bounds();
        for x in b.min_x..=b.max_x {
            for z in b.min_z..=b.max_z {
                for y in GROUND_Y..=MAX_Y {
                    if island.block_at(x, y, z) != block::STONE {
                        continue;
                    }
                    let under = island.block_at(x, y - 1, z);
                    assert!(under != block::WATER && under != block::TILLED_SOIL, "{name}: a stone at {x},{y},{z} on {under}");
                }
            }
        }
    }
}

/// Shapes from the smallest island to one many rows past today's.
fn shapes() -> Vec<Shape> {
    (3..=7).flat_map(|rows| (0..=3).map(move |bloom_rows| Shape { rows, bloom_rows })).collect()
}

/// Every plot the shape has room for (used or not) and its walkway stand on
/// land, with land all round them: the coast never eats into a plot.
#[test]
fn the_coast_never_reaches_a_plot_or_its_walkway() {
    for shape in shapes() {
        let mut cells = Vec::new();
        for turns in 0..4 {
            for (d, x0) in shape.district_plots() {
                for u in -1..=SLOT_W {
                    for v in -2..SLOT_D + 1 {
                        cells.push(rot(turns, x0 + u, -(d + v)));
                    }
                }
            }
        }
        for (d, x0) in shape.bloom_plots() {
            for u in -1..=SLOT_W {
                for v in -2..SLOT_D + 1 {
                    cells.push((x0 + u, -(d + v)));
                }
            }
        }
        for (x, z) in cells {
            for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                assert_eq!(shape.ground(x + dx, z + dz), Some(Ground::Land), "{shape:?}: {},{} is not land", x + dx, z + dz);
            }
        }
        // The avenues run on to a straight beach of their own, past the core;
        // the bridge leaves from the coast's line.
        for turns in 0..4 {
            let end = shape.axis_end(turns);
            assert!(end > shape.core_r(), "{shape:?}: avenue {turns} ends in the core");
            for x in -3..=3 {
                let at = |d: i32| {
                    let (wx, wz) = rot(turns, x, -d);
                    shape.ground(wx, wz)
                };
                assert_eq!(at(end), Some(Ground::Land), "{shape:?}: avenue {turns}'s end at {x}");
                assert_eq!(at(end + 1), Some(Ground::Sand), "{shape:?}: avenue {turns}'s beach at {x}");
            }
        }
        if shape.has_isle() {
            assert_eq!(shape.axis_end(0), shape.land_r(), "{shape:?}: the bridge's end");
        }
        if shape.has_isle() {
            for x in -4..=4 {
                for d in shape.sand_r() + 1..=shape.sand_r() + shape::CHANNEL {
                    assert_eq!(shape.ground(x, -d), Some(Ground::Water), "{shape:?}: the channel at {x},{d}");
                }
            }
        }
    }
}

/// The island is an island, not a slab: its corners are rounded, its coast
/// comes and goes, its beach is two to five wide, and the isle is lobed.
#[test]
fn the_coast_is_shaped_not_square() {
    for shape in shapes() {
        let l = shape.land_r();
        // Even a headland at a corner stays inside the square's corner.
        for (sx, sz) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
            assert_ne!(shape.ground(sx * (l + 2), sz * (l + 2)), Some(Ground::Land), "{shape:?}: a square corner");
        }
        // Down the east coast, how far the land reaches on each row.
        let reach: Vec<i32> = (-l + 12..=l - 12)
            .map(|z| (0..=shape.island_r()).rev().find(|x| shape.ground(*x, z) == Some(Ground::Land)).unwrap())
            .collect();
        let (lo, hi) = (*reach.iter().min().unwrap(), *reach.iter().max().unwrap());
        assert!(hi - lo >= 3, "{shape:?}: the east coast is straight ({lo}..{hi})");
        let beach: Vec<i32> = (-l + 12..=l - 12)
            .map(|z| (0..=shape.island_r()).filter(|x| shape.ground(*x, z) == Some(Ground::Sand)).count() as i32)
            .collect();
        let mut sorted = beach.clone();
        sorted.sort_unstable();
        assert!(sorted[0] >= 1 && sorted[sorted.len() / 2] <= 6, "{shape:?}: beach widths {beach:?}");
        assert!(beach.iter().any(|b| *b >= 4), "{shape:?}: the beach never widens");
        if shape.has_isle() {
            let widths: Vec<i32> = (shape.isle_near()..shape.isle_far())
                .map(|d| (-80..=80).filter(|x| shape.on_isle(*x, -d)).count() as i32)
                .collect();
            let distinct: std::collections::BTreeSet<_> = widths.iter().collect();
            assert!(distinct.len() >= 4, "{shape:?}: the isle is a rectangle {widths:?}");
        }
    }
}

/// From spawn, facing north, the view runs clear down the avenue: no sign or
/// anything else stands within three blocks of its line before the bridge.
#[test]
fn the_landing_looks_clear_down_the_avenue() {
    for island in [layout(&all_open()), layout_for(&TrialBests::default())] {
        let s = island.shape;
        for z in -(s.land_r())..=-1 {
            for x in -2..=2 {
                for y in GROUND_Y + 1..=GROUND_Y + 3 {
                    let b = island.block_at(x, y, z);
                    assert!(b == block::AIR, "the avenue's line is crowded at {x},{y},{z} by {b}");
                }
            }
        }
        // Each district's signpost stands beside its own avenue, off its line.
        for g in &island.signs {
            if ring(g.pos[0], g.pos[2]) <= TRACK.1 + 1 {
                assert!(g.pos[0].abs().min(g.pos[2].abs()) >= 3, "a sign on an avenue's line: {:?}", g.pos);
            }
        }
    }
}

/// Each district builds its doorways its own way.
#[test]
fn every_district_has_its_own_arch() {
    for (name, slots) in [("all open", all_open()), ("grown", grown())] {
        let island = layout(&slots);
        let mut seen = Vec::new();
        for district in [District::Make, District::Tend, District::Tech, District::Brave, District::Bloom] {
            // The arch's pillar: one cell to the side of the opening. Every
            // doorway of a district builds the same arch.
            let looks: Vec<Vec<BlockId>> = slots
                .iter()
                .filter(|s| s.district == district)
                .map(|s| {
                    let d = island.doorway(s.token).unwrap_or_else(|| panic!("{name}: {} has no doorway", s.token));
                    let (x, z) = if d.open_min[0] == d.open_max[0] { (d.open_min[0], d.open_min[1] - 1) } else { (d.open_min[0] - 1, d.open_min[1]) };
                    (GROUND_Y + 1..=GROUND_Y + 7).map(|y| island.block_at(x, y, z)).collect()
                })
                .collect();
            let look = looks.first().cloned().unwrap_or_else(|| panic!("{name}: {district:?} has no doorway"));
            assert!(looks.iter().all(|l| *l == look), "{name}: {district:?} builds its arches two ways: {looks:?}");
            assert!(!seen.contains(&look), "{name}: {district:?} builds like another district: {look:?}");
            seen.push(look);
        }
    }
}

/// A diorama's busier end goes to the walkway.
#[test]
fn a_diorama_shows_its_subject_to_the_walkway() {
    let busy_far = vec![([0, 0, 0], block::GRASS), ([1, 0, 0], block::GRASS), ([4, 0, 0], block::GRASS), ([4, 1, 0], block::HAY_BALE), ([4, 2, 0], block::PUMPKIN)];
    assert!(!facing_front(&busy_far));
    let busy_near = vec![([0, 0, 0], block::HAY_BALE), ([0, 1, 0], block::PUMPKIN), ([4, 0, 0], block::GRASS)];
    assert!(facing_front(&busy_near));
    assert_eq!(diorama_len(&busy_far), 5);
    // Placed on the island, the far end's pumpkin stands at the walkway end of the plot.
    let island = layout(&[SlotInput { token: "t", district: District::Make, state: SlotState::Open { title: "T".into() }, diorama: busy_far }]);
    let d = island.doorway("t").unwrap();
    let front = -(d.zone_max[1] - d.zone_min[1]) / 2 + d.zone_max[1]; // the plinth's middle row
    let pumpkin = (island.shape.bounds().min_x..=island.shape.bounds().max_x)
        .flat_map(|x| (-60..0).map(move |z| (x, z)))
        .find(|(x, z)| island.block_at(*x, GROUND_Y + 2, *z) == block::PUMPKIN)
        .expect("the pumpkin is placed");
    assert!(pumpkin.1 >= front, "the subject stands at the back of the plot: {pumpkin:?}, plinth middle {front}");
}

/// Every district's lawn carries scenes in its own manner, and none of it
/// depends on what is unlocked (so it says nothing of trials still to come).
#[test]
fn scenery_dresses_the_lawn_the_same_whatever_is_unlocked() {
    let full = layout(&all_open());
    let fresh = layout_for(&TrialBests::default());
    assert_eq!(full.shape, fresh.shape);
    let mask = scenery::Mask::new(&full.shape);
    let b = full.shape.bounds();
    let mut dressed = std::collections::HashMap::<&str, usize>::new();
    let flower = |b: BlockId| [block::CORNFLOWER, block::FIELD_POPPY, block::BUTTERCUP, block::TALL_GRASS].contains(&b);
    for z in b.min_z..=b.max_z {
        for x in b.min_x..=b.max_x {
            if mask.blocked(x, z) {
                continue;
            }
            for y in MIN_Y..=MAX_Y {
                assert_eq!(full.block_at(x, y, z), fresh.block_at(x, y, z), "the lawn at {x},{y},{z} changes with what is unlocked");
            }
            let thing = (GROUND_Y + 1..=MAX_Y).any(|y| {
                let b = full.block_at(x, y, z);
                b != block::AIR && !flower(b) && b != block::GRASS && b != block::DIRT
            });
            if thing && full.ground(x, z) == Some(Ground::Land) {
                let key = if full.shape.on_isle(x, z) {
                    "bloom"
                } else if -z >= x.abs() {
                    "make"
                } else if x >= z.abs() {
                    "tend"
                } else if z >= x.abs() {
                    "tech"
                } else {
                    "brave"
                };
                *dressed.entry(key).or_default() += 1;
            }
        }
    }
    for key in ["make", "tend", "tech", "brave", "bloom"] {
        assert!(dressed.get(key).copied().unwrap_or(0) >= 30, "{key} is bare: {dressed:?}");
    }
}

/// A top-down map of the island, every trial open, for looking at the shape
/// without a GPU: one line per column, `x z y block r g b` (the highest block
/// the layout writes there), then the signs and doorways.
/// Run: ISLAND_MAP_OUT=<file> cargo test --lib -- --ignored island_map_dump
#[test]
#[ignore = "writes a map file for a person to look at"]
fn island_map_dump() {
    let Ok(path) = std::env::var("ISLAND_MAP_OUT") else { return };
    let reg = crate::block::BlockRegistry::new();
    let mut out = String::new();
    for (name, island) in [("all", layout(&all_open())), ("fresh", layout_for(&TrialBests::default()))] {
        let b = island.shape.bounds();
        out.push_str(&format!("map {name} {} {} {} {} rows {} bloom {}\n", b.min_x, b.max_x, b.min_z, b.max_z, island.shape.rows, island.shape.bloom_rows));
        for z in b.min_z..=b.max_z {
            for x in b.min_x..=b.max_x {
                let top = (MIN_Y..=MAX_Y).rev().find(|y| {
                    let id = island.block_at(x, *y, z);
                    id != KEEP && id != block::AIR
                });
                if let Some(y) = top {
                    let id = island.block_at(x, y, z);
                    let c = reg.get(id).color;
                    out.push_str(&format!("c {x} {z} {y} {} {:.3} {:.3} {:.3}\n", reg.get(id).name, c[0], c[1], c[2]));
                }
            }
        }
        for s in &island.signs {
            out.push_str(&format!("s {} {} {:?}\n", s.pos[0], s.pos[2], s.text.replace('\n', " / ")));
        }
        for d in &island.doorways {
            out.push_str(&format!("d {} {} {} {}\n", d.token, d.return_pos[0], d.return_pos[2], d.return_yaw));
        }
    }
    std::fs::write(path, out).unwrap();
}
