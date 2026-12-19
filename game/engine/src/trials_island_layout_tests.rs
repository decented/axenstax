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
    let mut slots = all_open();
    // Many more trials on every shelf, as if the shelves kept filling.
    for (i, district) in [District::Make, District::Tend, District::Tech, District::Brave, District::Bloom].into_iter().enumerate() {
        for n in 0..(12 + 3 * i) {
            let token: &'static str = Box::leak(format!("more-{district:?}-{n}").into_boxed_str());
            let diorama = vec![([0, 0, 0], block::STONE), ([4, 3, 1], block::OAK_PLANKS)];
            slots.push(SlotInput { token, district, state: SlotState::Open { title: token.to_string() }, diorama });
        }
    }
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

/// Can a player walk from spawn to every doorway's return spot? (Floor under
/// the feet, room for the body; flowers are walked through.)
#[test]
fn every_doorway_can_be_walked_to_from_the_plaza() {
    for island in [layout(&all_open()), layout_for(&TrialBests::default())] {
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
            assert!(seen.contains(&at), "{}'s doorway cannot be walked to", d.token);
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
    let island = layout_for(&TrialBests::default());
    for d in &island.doorways {
        let mid = |a: [i32; 2], b: [i32; 2]| [(a[0] + b[0]) as f32 / 2.0 + 0.5, (GROUND_Y + 1) as f32, (a[1] + b[1]) as f32 / 2.0 + 0.5];
        let inside = mid(d.open_min, d.open_max);
        assert!(d.opens_at(inside) && d.holds(inside), "{}", d.token);
        assert_eq!(island.doorway_opening_at(inside).map(|o| o.token), Some(d.token));
        assert!(!d.holds(d.return_pos), "{} returns the player outside the doorway", d.token);
        assert!(!d.opens_at([inside[0], inside[1] + 4.0, inside[2]]), "standing on the arch is not walking in");
        // The opening is open air, the return spot is clear ground.
        for (x, z) in [(d.open_min[0], d.open_min[1]), (d.open_max[0], d.open_max[1])] {
            for y in GROUND_Y + 1..=GROUND_Y + 4 {
                assert_eq!(island.block_at(x, y, z), block::AIR, "{} opening blocked at {x},{y},{z}", d.token);
            }
        }
        let (rx, rz) = (d.return_pos[0].floor() as i32, d.return_pos[2].floor() as i32);
        assert_eq!(island.block_at(rx, GROUND_Y + 1, rz), block::AIR, "{} return spot blocked", d.token);
        assert!(island.block_at(rx, GROUND_Y, rz) != block::WATER);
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
    assert_eq!(island.block_at(0, GROUND_Y, s.land_r() + 1), block::SAND);
    assert_eq!(island.block_at(s.island_r(), GROUND_Y, 0), block::WATER);
    assert_eq!(island.block_at(s.island_r() + 1, GROUND_Y, 0), KEEP, "the world beyond is untouched");
    let (sx, sz) = (SPAWN[0].floor() as i32, SPAWN[2].floor() as i32);
    assert_eq!(island.block_at(sx, GROUND_Y, sz), block::MARBLE);
    assert_eq!(island.block_at(sx, GROUND_Y + 1, sz), block::AIR);
    assert!(island.is_protected(s.island_r() + 1, 0) && !island.is_protected(s.island_r() + 2, 0));
    assert!(island.is_protected(0, -(s.isle_far() + 1)), "the isle is protected too");
    // A signpost to each district and one for the track; the Bloom isle's once its bridge is built.
    let posts = |l: &IslandLayout| l.signs.iter().filter(|g| ring(g.pos[0], g.pos[2]) <= PLAZA_R).count();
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
