use super::*;
use crate::meta::{with_aux, with_facing, with_state};

const TURNS: [Facing; 4] = [Facing::North, Facing::East, Facing::South, Facing::West];

/// A quarter turn clockwise seen from above is North to East to South to West, and four turns are none.
#[test]
fn a_turn_goes_north_east_south_west() {
    for (i, f) in TURNS.iter().enumerate() {
        for n in 0..8u8 {
            assert_eq!(turn(*f, n), TURNS[(i + usize::from(n)) % 4]);
        }
    }
    assert_eq!(turn(Facing::Up, 1), Facing::Up);
    assert_eq!(turn(Facing::Down, 3), Facing::Down);
}

/// A stair's facing turns with its Plan and its upside-down bit stays.
#[test]
fn a_stair_turns_with_its_plan() {
    let stair = block::STONE_STAIRS;
    for top in [false, true] {
        let m = with_facing(if top { with_state(0, 1) } else { 0 }, Facing::North);
        for n in 0..4u8 {
            let r = rotate(stair, m, n);
            assert_eq!(meta::facing(r), turn(Facing::North, n), "turn {n}");
            assert_eq!(block_shape::stairs_is_top(r), top, "turn {n} keeps the half");
        }
    }
}

/// The world's door box of a door's meta: where its closed panel stands and where it swings open.
fn door_boxes(m: u8) -> (Vec<block_shape::Aabb>, Vec<block_shape::Aabb>) {
    let closed = block_shape::render_cuboids(BlockShape::Door, m & !with_state(0, 1));
    let open = block_shape::render_cuboids(BlockShape::Door, block_shape::toggled_open(m & !with_state(0, 1)));
    (closed, open)
}

/// A box turned `n` quarter turns clockwise about the cell's centre (x, z) -> (1 - z, x).
fn turned_box(b: &block_shape::Aabb, n: u8) -> [i32; 4] {
    let mut c = [b.min[0], b.min[2], b.max[0], b.max[2]];
    for _ in 0..n % 4 {
        c = [1.0 - c[3], c[0], 1.0 - c[1], c[2]];
    }
    c.map(|v| (v * 16.0).round() as i32)
}

fn flat(b: &block_shape::Aabb) -> [i32; 4] {
    [b.min[0], b.min[2], b.max[0], b.max[2]].map(|v| (v * 16.0).round() as i32)
}

/// A door turned with its Plan stands where the turned door stood, and swings to the turned wall: the hinge bit
/// is chosen again on each turn, so the open door is the turned open door for both hinges and every facing.
#[test]
fn a_door_closed_and_open_turns_with_its_plan_hinges_included() {
    let door = block::OAK_DOOR;
    for f in TURNS {
        for right in [false, true] {
            let m = with_aux(with_facing(0, f), u8::from(right));
            let (closed, open) = door_boxes(m);
            for n in 0..4u8 {
                let r = rotate(door, m, n);
                assert_eq!(meta::facing(r), turn(f, n));
                let (rc, ro) = door_boxes(r);
                assert_eq!(flat(&rc[0]), turned_box(&closed[0], n), "{f:?} right {right} turn {n}: closed panel");
                assert_eq!(flat(&ro[0]), turned_box(&open[0], n), "{f:?} right {right} turn {n}: open panel");
            }
        }
    }
}

/// The same check for a stair's two boxes: the turned stair is the stair turned.
#[test]
fn a_stair_is_the_same_shape_turned() {
    for f in TURNS {
        let m = with_facing(0, f);
        let boxes = block_shape::render_cuboids(BlockShape::Stairs, m);
        for n in 0..4u8 {
            let r = block_shape::render_cuboids(BlockShape::Stairs, rotate(block::STONE_STAIRS, m, n));
            let mut want: Vec<[i32; 4]> = boxes.iter().map(|b| turned_box(b, n)).collect();
            let mut got: Vec<[i32; 4]> = r.iter().map(flat).collect();
            want.sort_unstable();
            got.sort_unstable();
            assert_eq!(got, want, "{f:?} turn {n}");
        }
    }
}

/// What a capture keeps: the built state, never the running state; nothing for a block whose byte is not
/// how it was built.
#[test]
fn a_capture_keeps_the_built_state_only() {
    let east = with_facing(0, Facing::East);
    assert_eq!(kept(block::STONE_STAIRS, with_aux(with_state(east, 1), 0b111)), with_state(east, 1), "a stair drops stray aux bits");
    assert_eq!(kept(block::STONE_SLAB, with_state(with_facing(0, Facing::Up), 3)), with_facing(0, Facing::Up));
    assert_eq!(kept(block::STONE, 0x5a), 0, "a full block keeps nothing");
    assert_eq!(kept(block::WATER, with_aux(0, 3)), 0, "a water level is not a design");
    assert_eq!(kept(block::COMMONS_SHELF, 0x1f), 0, "a shelf's fill is the authority's");
    assert_eq!(kept(block::LEVER, with_state(east, 1)), east, "a lever's latch is running state");
    let door = with_aux(with_state(east, 0b11), 0b111);
    assert_eq!(kept(block::OAK_DOOR, door), with_aux(with_state(east, 0b11), 1), "a door keeps its hinge bit only");
    let torch = crate::support::torch_meta([1, 0, 0]).unwrap();
    assert_eq!(kept(block::TORCH, torch), torch, "a torch keeps its recorded wall");
    assert_eq!(kept(block::TORCH, east), 0, "a torch byte that records no wall is nothing");
    let hung = crate::lantern::placement_meta([0, -1, 0]);
    assert_eq!(kept(block::LANTERN, hung), hung);
    assert_eq!(kept(block::LANTERN, 0), 0);
    for id in [block::GLASS_PANE, block::COBBLESTONE_WALL, block::PRESSURE_PLATE] {
        assert_eq!(kept(id, 0xff), 0, "block {id} draws from its neighbours or has no state");
    }
    // Kept is idempotent: a sound Plan's every byte is its own kept byte.
    for id in [block::STONE_STAIRS, block::OAK_DOOR, block::TORCH, block::LADDER, block::BED, block::OAK_TRAPDOOR] {
        for m in 0..=255u8 {
            assert_eq!(kept(id, kept(id, m)), kept(id, m));
        }
    }
}

/// A torch's and a ladder's recorded wall turns with the Plan and keeps its signature; a hanging lantern and a
/// snow layer do not turn.
#[test]
fn a_torch_and_a_ladder_turn_their_wall_and_a_lantern_stays() {
    for id in [block::TORCH, block::LADDER] {
        let m = crate::support::torch_meta([0, 0, 1]).unwrap(); // against the block to the north
        assert_eq!(crate::support::torch_support_dir(m), Some((0, 0, -1)));
        assert_eq!(crate::support::torch_support_dir(rotate(id, m, 1)), Some((1, 0, 0)), "north turned is east");
        assert_eq!(crate::support::torch_support_dir(rotate(id, m, 2)), Some((0, 0, 1)));
    }
    let floor = crate::support::torch_meta([0, 1, 0]).unwrap();
    assert_eq!(rotate(block::TORCH, floor, 1), floor, "a torch on a floor stays");
    let hung = crate::lantern::placement_meta([0, -1, 0]);
    assert_eq!(rotate(block::LANTERN, hung, 1), hung);
    assert_eq!(rotate(block::SNOW_LAYER, with_aux(0, 3), 1), with_aux(0, 3));
}

/// A door's bottom half writes its top half above it; a bed's foot its head the way it points; nothing else
/// has a second cell, and a door or bed with no facing (one from before) has none.
#[test]
fn the_second_cell_of_a_door_and_a_bed() {
    let m = with_facing(0, Facing::East);
    let (at, top) = companion(block::OAK_DOOR, [5, 60, 5], m).expect("a door's bottom has a top");
    assert_eq!(at, [5, 61, 5]);
    assert!(block_shape::door_is_top(top) && meta::facing(top) == Facing::East);
    assert!(is_second_cell(block::OAK_DOOR, top));
    assert_eq!(companion(block::OAK_DOOR, [5, 61, 5], top), None, "a top half has none");
    assert_eq!(companion(block::OAK_DOOR, [5, 60, 5], 0), None, "a door from before has none");
    let foot = crate::bed::foot_meta(Facing::South);
    let (at, head) = companion(block::BED, [0, 60, 0], foot).expect("a bed's foot has a head");
    assert_eq!(at, [0, 60, 1]);
    assert_eq!(crate::bed::part(head), crate::bed::BedPart::Head(Facing::South));
    assert!(is_second_cell(block::BED, head));
    assert_eq!(companion(block::BED, [0, 60, 0], 0), None, "a single bed");
    assert_eq!(companion(block::STONE_STAIRS, [0, 60, 0], m), None);
}

/// The guided build asks what a hand can choose: a stair's facing and half, a door's facing and half, never a
/// door's hinge or a gate's open bit.
#[test]
fn the_guide_asks_only_what_a_hand_chooses() {
    let north = with_facing(0, Facing::North);
    let east = with_facing(0, Facing::East);
    assert!(guide_matches(block::STONE_STAIRS, north, north));
    assert!(!guide_matches(block::STONE_STAIRS, north, east));
    assert!(!guide_matches(block::STONE_STAIRS, with_state(north, 1), north), "upside down is another stair");
    assert!(guide_matches(block::OAK_DOOR, with_aux(north, 1), north), "the hinge is not asked");
    assert!(guide_matches(block::OAK_DOOR, north, block_shape::toggled_open(north)), "nor whether it is open");
    assert!(guide_matches(block::OAK_FENCE_GATE, north, block_shape::toggled_open(north)));
    assert!(guide_matches(block::STONE, 0, 0x12), "a block with no state matches whatever its byte");
}

/// The ghost draws a stair as its two boxes, a door as its bottom and top panels, a stone as one cell.
#[test]
fn the_ghost_draws_each_blocks_own_shape() {
    assert_eq!(ghost_boxes(block::STONE, 0, (1, 2, 3)), vec![([1.0, 2.0, 3.0], [1.0, 1.0, 1.0])]);
    assert_eq!(ghost_boxes(block::STONE_STAIRS, with_facing(0, Facing::North), (0, 0, 0)).len(), 2);
    let door = ghost_boxes(block::OAK_DOOR, with_facing(0, Facing::North), (0, 0, 0));
    assert_eq!(door.len(), 2, "the bottom panel and the top panel");
    assert_eq!(door[1].0[1], 1.0, "the top half one cell up");
    assert!(door.iter().all(|(_, size)| size[2] < 0.5), "thin panels on the north wall");
}

// ── Capture, file, load, build ────────────────────────────────────────

const BASE: i32 = 60;

/// Empty loaded chunks over the site and dirt at `BASE` under it.
fn site() -> crate::world::World {
    let mut w = crate::world::World::new();
    for cx in -1..=2 {
        for cy in 3..=4 {
            for cz in -1..=2 {
                w.insert_chunk(cx, cy, cz, crate::chunk::Chunk::new());
            }
        }
    }
    for x in -4..20 {
        for z in -4..20 {
            w.set_block(x, BASE, z, block::DIRT);
        }
    }
    w
}

/// A small build on a stone floor at `BASE + 1` (x 0..4, z 0..3): a stair climbing north, a stair upside down
/// facing west, a top slab, a door facing east with its top half and a right hinge, and a bed pointing south.
fn the_build(w: &mut crate::world::World) {
    for x in 0..4 {
        for z in 0..3 {
            w.set_block(x, BASE + 1, z, block::STONE);
        }
    }
    let y = BASE + 2;
    let mut put = |x: i32, y: i32, z: i32, id: BlockId, m: u8| {
        w.set_block(x, y, z, id);
        w.set_meta((x, y, z), m);
    };
    put(3, y, 2, block::BIRCH_LOG, meta::LogAxis::X.meta());
    put(0, y, 0, block::STONE_STAIRS, with_facing(0, Facing::North));
    put(0, y, 2, block::STONE_STAIRS, with_state(with_facing(0, Facing::West), 1));
    put(3, y, 0, block::STONE_SLAB, with_facing(0, Facing::Up));
    let door = with_aux(with_facing(0, Facing::East), 1);
    put(2, y, 0, block::OAK_DOOR, door);
    put(2, y + 1, 0, block::OAK_DOOR, crate::use_edits::door_top_meta(door));
    put(1, y, 1, block::BED, crate::bed::foot_meta(Facing::South));
    put(1, y, 2, block::BED, crate::bed::head_meta(Facing::South));
}

/// Every non-air cell of the region over `base` (x and z from `lo` to `hi`), as (relative position, block, meta).
fn region(w: &crate::world::World, origin: (i32, i32, i32), size: i32) -> Vec<((i32, i32, i32), BlockId, u8)> {
    let mut out = Vec::new();
    for x in 0..size {
        for y in 0..size {
            for z in 0..size {
                let (wx, wy, wz) = (origin.0 + x, origin.1 + y, origin.2 + z);
                let id = w.get_block(wx, wy, wz);
                if id != block::AIR {
                    out.push(((x, y, z), id, w.meta_at(wx, wy, wz)));
                }
            }
        }
    }
    out
}

/// Capture to a `.axeplan` file, read it back, admit it and build it in each of the four turns: every block
/// stands where the turned build puts it with its state turned (the door whole, its hinge swinging to the
/// turned wall, the bed's head the way it points); and the Plan costs one door and one bed.
#[test]
fn capture_file_load_and_build_keeps_every_state_in_every_turn() {
    let mut src = site();
    the_build(&mut src);
    let tiles: Vec<(i32, i32, i32)> = (0..4).flat_map(|x| (0..3).map(move |z| (x, BASE, z))).collect();
    let plan = crate::plan::capture_from_tiles(&src, &tiles, "creative").expect("captured").data;
    assert_eq!(plan.version, crate::plan::META_PLAN_VERSION);
    assert_eq!((plan.width, plan.depth, plan.height), (4, 3, 3));
    let counts = crate::plan::cell_block_counts(&plan.cells);
    assert_eq!((counts.get(&block::OAK_DOOR), counts.get(&block::BED)), (Some(&1), Some(&1)), "one door, one bed");
    assert!(crate::plan_wash::is_sound(&plan, crate::plan_wash::blocks()));

    // Through a file.
    let bytes = crate::plan_file::encode(&plan, &crate::plan_tables::PlanTables::default()).expect("a file");
    let admitted = crate::plan_file::admit(crate::plan_file::decode(&bytes).expect("reads")).expect("admitted");
    assert_eq!(admitted.plan.cells, plan.cells, "every cell and its state come back");
    assert_eq!(crate::plan_wash::design_hash(&admitted.plan), crate::plan_wash::design_hash(&plan));

    let reg = block::BlockRegistry::new();
    // The captured region, relative to its corner (x 0, y BASE + 1, z 0).
    let original = region(&src, (0, BASE + 1, 0), 5);
    for n in 0..4u8 {
        let mut w = site();
        let anchor = (6, BASE, 6);
        let mut inv = crate::inventory::Inventory::new();
        crate::plan::start_build(&mut w, &reg, "creative", admitted.plan.clone(), n, anchor, &mut inv, &[(100, 100, 100)])
            .unwrap_or_else(|e| panic!("turn {n}: {e:?}"));
        for _ in 0..1000 {
            if crate::plan::build_is_complete(&w, anchor) {
                break;
            }
            crate::plan::tick_build(&mut w, anchor);
        }
        assert!(crate::plan::build_is_complete(&w, anchor));
        crate::plan::complete_build(&mut w, anchor).expect("finishes");
        // The expected build: the original cells turned as a Plan turns them, at the stamp's destinations.
        let mut want: Vec<((i32, i32, i32), BlockId, u8)> = original
            .iter()
            .map(|&((x, y, z), id, m)| {
                let c = crate::plan::CapturedCell { rx: x as u8, ry: y as u8, rz: z as u8, block_id: id, meta: m };
                let t = crate::plan::rotate_cells(&[c], n, plan.width, plan.depth)[0];
                let (wx, wy, wz) = crate::plan::stamp_destination(anchor, &t);
                ((wx - anchor.0, wy - anchor.1 - 1, wz - anchor.2), id, rotate(id, m, n))
            })
            .collect();
        let mut got = region(&w, (anchor.0, anchor.1 + 1, anchor.2), 5);
        // The plaque takes the cell at the footprint's centre, whatever the Plan put there.
        let plaque = got.iter().find(|c| c.1 == block::ARCHITECT_PLAQUE).map(|c| c.0).expect("a plaque");
        assert_eq!(w.meta_at(anchor.0 + plaque.0, anchor.1 + 1 + plaque.1, anchor.2 + plaque.2), 0, "a plaque has no state");
        got.retain(|c| c.0 != plaque);
        want.retain(|c| c.0 != plaque);
        want.sort_unstable();
        got.sort_unstable();
        assert_eq!(got, want, "turn {n}");
        let beam = got.iter().find(|c| c.1 == block::BIRCH_LOG).expect("beam");
        let axis = if n % 2 == 0 { meta::LogAxis::X } else { meta::LogAxis::Z };
        assert_eq!(beam.2, axis.meta());
        assert!(!guide_matches(beam.1, beam.2, 0), "an upright log cannot satisfy the guide");
        // The door stands whole and swings to the turned wall.
        let door = got.iter().find(|&&(_, id, m)| id == block::OAK_DOOR && !block_shape::door_is_top(m)).unwrap();
        let at = [anchor.0 + door.0.0, anchor.1 + 1 + door.0.1, anchor.2 + door.0.2];
        assert!(crate::two_cell::companion(&w, at).is_some(), "turn {n}: a pair");
        assert_eq!(meta::facing(door.2), turn(Facing::East, n));
    }
}

/// A Plan made before block state (every cell 0) builds as it always did: a door in it is two door cells with no
/// state and no second cell is written for either.
#[test]
fn a_plan_with_no_state_builds_as_before() {
    let cells = vec![
        crate::plan::CapturedCell { rx: 0, ry: 0, rz: 0, block_id: block::OAK_DOOR, meta: 0 },
        crate::plan::CapturedCell { rx: 0, ry: 1, rz: 0, block_id: block::OAK_DOOR, meta: 0 },
        crate::plan::CapturedCell { rx: 1, ry: 0, rz: 0, block_id: block::STONE_STAIRS, meta: 0 },
    ];
    let plan = crate::plan::PlanData::built_in_from_cells("old".into(), 2, 1, 2, cells);
    assert_eq!(plan.version, 1, "no state, no lift");
    let reg = block::BlockRegistry::new();
    let mut w = site();
    let anchor = (6, BASE, 6);
    let mut inv = crate::inventory::Inventory::new();
    crate::plan::start_build(&mut w, &reg, "creative", plan, 1, anchor, &mut inv, &[(100, 100, 100)]).unwrap();
    while !crate::plan::build_is_complete(&w, anchor) {
        crate::plan::tick_build(&mut w, anchor);
    }
    let got = region(&w, (anchor.0, anchor.1 + 1, anchor.2), 3);
    let doors: Vec<_> = got.iter().filter(|c| c.1 == block::OAK_DOOR).collect();
    assert_eq!(doors.len(), 2);
    assert!(got.iter().filter(|c| c.1 != block::ARCHITECT_PLAQUE).all(|c| c.2 == 0), "no state written");
}

// ── Second halves, legacy guides, wrong-facing settlement, valid states ─

/// A one-cell Plan of `id` with state `m` (lifted to block state when `m` is not 0).
fn one_cell(id: BlockId, m: u8) -> crate::plan::PlanData {
    let cells = vec![crate::plan::CapturedCell { rx: 0, ry: 0, rz: 0, block_id: id, meta: m }];
    crate::plan::PlanData::built_in_from_cells("one".into(), 1, 1, 1, cells)
}

/// The placement check judges the second half the stamp writes itself (a bed's head one cell the way it points,
/// a door's top half above it) with the Plan's own cells: nobody may stand in it and it must be clear, and the
/// joined build's Plot rule asks its column too.
#[test]
fn placement_judges_the_second_halves_the_stamp_writes() {
    use crate::plan::{validate_placement, PlacementCheck};
    let reg = block::BlockRegistry::new();
    let anchor = (6, BASE, 6);
    let bed = one_cell(block::BED, crate::bed::foot_meta(Facing::South));
    let head = (6, BASE + 1, 7);
    let w = site();
    assert_eq!(validate_placement(&w, &reg, &bed, anchor, 0, &[]), PlacementCheck::Valid);
    assert_eq!(validate_placement(&w, &reg, &bed, anchor, 0, &[head]), PlacementCheck::PlayerInside, "someone in the head's cell");
    let mut blocked = site();
    blocked.set_block(head.0, head.1, head.2, block::STONE);
    assert_eq!(validate_placement(&blocked, &reg, &bed, anchor, 0, &[]), PlacementCheck::VolumeOccupied, "the head's cell is not clear");
    // Turned once, the bed points west: its head is one cell west of the foot.
    let mut west = site();
    west.set_block(5, BASE + 1, 6, block::STONE);
    assert_eq!(validate_placement(&west, &reg, &bed, anchor, 1, &[]), PlacementCheck::VolumeOccupied, "the turned head");
    assert_eq!(validate_placement(&blocked, &reg, &bed, anchor, 1, &[]), PlacementCheck::Valid, "the unturned head's cell is no longer asked");
    assert_eq!(
        crate::plan::footprint_columns(&bed, anchor, 0),
        Some(vec![(6, 6), (6, 7)]),
        "the head's column is held to the Plot rule"
    );

    let door = one_cell(block::OAK_DOOR, with_facing(0, Facing::North));
    let mut capped = site();
    capped.set_block(6, BASE + 2, 6, block::STONE);
    assert_eq!(validate_placement(&capped, &reg, &door, anchor, 0, &[]), PlacementCheck::VolumeOccupied, "the door's top half");
    assert_eq!(validate_placement(&w, &reg, &door, anchor, 0, &[(6, BASE + 2, 6)]), PlacementCheck::PlayerInside);
}

/// A guide laid from a Plan before block state matches by block alone (its stairs read meta 0, which no hand
/// places); a Plan with state still asks the facing.
#[test]
fn a_legacy_guide_matches_by_block_alone() {
    use crate::build_guide::{verify_cell, CellStatus};
    let north = with_facing(0, Facing::North);
    for v in [1, 2] {
        assert_eq!(verify_cell(v, block::STONE_STAIRS, 0, block::STONE_STAIRS, north), CellStatus::Correct, "version {v}");
        assert_eq!(verify_cell(v, block::STONE_STAIRS, 0, block::STONE, 0), CellStatus::Wrong);
        assert_eq!(verify_cell(v, block::STONE_STAIRS, 0, block::AIR, 0), CellStatus::Missing);
    }
    let v3 = crate::plan::META_PLAN_VERSION;
    assert_eq!(verify_cell(v3, block::STONE_STAIRS, north, block::STONE_STAIRS, north), CellStatus::Correct);
    assert_eq!(verify_cell(v3, block::STONE_STAIRS, north, block::STONE_STAIRS, with_facing(0, Facing::East)), CellStatus::Wrong);
    // Through a guide: a legacy stair placed by hand completes it.
    let legacy = crate::plan::PlanData::built_in_from_cells(
        "old".into(),
        1,
        1,
        1,
        vec![crate::plan::CapturedCell { rx: 0, ry: 0, rz: 0, block_id: block::STONE_STAIRS, meta: 0 }],
    );
    let guide = crate::build_guide::BuildGuide::new("old".into(), [0, 0, 0], legacy.cells.clone(), crate::build_steps::StepMode::Whole, legacy.version);
    assert_eq!(guide.verify(|_, _, _| (block::STONE_STAIRS, north))[0].1, CellStatus::Correct);
}

/// An automated build does not settle its stair on one a hand put there facing the wrong way: the stamp writes
/// it facing as designed, paid from the lock; and a restore does not presettle it either.
#[test]
fn a_wrong_facing_stair_is_not_settled() {
    let reg = block::BlockRegistry::new();
    let anchor = (6, BASE, 6);
    let at = (6, BASE + 1, 6);
    let north = with_facing(0, Facing::North);
    let east = with_facing(0, Facing::East);
    let plan = one_cell(block::STONE_STAIRS, north);
    assert_eq!(plan.version, crate::plan::META_PLAN_VERSION);
    let start = |w: &mut crate::world::World| {
        let mut inv = crate::inventory::Inventory::new();
        let _ = inv.add_item(crate::item::ItemStack::new_block(block::STONE_STAIRS, 1));
        crate::plan::start_build(w, &reg, "survival", plan.clone(), 0, anchor, &mut inv, &[(100, 100, 100)]).unwrap();
        assert_eq!(w.construction_anchors[&anchor].locked_materials.len(), 1, "one stair locked");
    };
    let put = |w: &mut crate::world::World, m: u8| {
        w.set_block(at.0, at.1, at.2, block::STONE_STAIRS);
        w.set_meta(at, m);
    };

    // The stamp.
    let mut w = site();
    start(&mut w);
    put(&mut w, east);
    while !crate::plan::build_is_complete(&w, anchor) {
        crate::plan::tick_build(&mut w, anchor);
    }
    assert_eq!(w.get_block(at.0, at.1, at.2), block::STONE_STAIRS);
    assert_eq!(meta::facing(w.meta_at(at.0, at.1, at.2)), Facing::North, "written again as designed");
    assert!(w.construction_anchors[&anchor].locked_materials.is_empty(), "paid from the lock");

    // The restore.
    let mut w = site();
    start(&mut w);
    put(&mut w, east);
    crate::plan::presettle_on_restore(&mut w);
    assert!(!w.presettled.contains_key(&anchor), "a wrong-facing stair is not presettled");
    assert_eq!(w.construction_anchors[&anchor].locked_materials.len(), 1, "nothing debited");
    // One standing as designed is (the old rule, kept).
    put(&mut w, north);
    crate::plan::presettle_on_restore(&mut w);
    assert!(w.presettled.get(&anchor).is_some_and(|c| c.contains_key(&at)));
}

/// Admission refuses a state its block cannot stand in: a facing code past the six faces, a door, stair,
/// trapdoor or gate facing Up, a stair's half past 1. The zero default (Down) stays valid.
#[test]
fn soundness_refuses_states_a_block_cannot_stand_in() {
    let six = 6u8;
    assert!(!is_valid_state(block::OAK_DOOR, six), "a door coded 6");
    assert!(!is_valid_state(block::STONE_SLAB, 7), "no block reads code 7");
    assert!(!is_valid_state(block::OAK_DOOR, with_facing(0, Facing::Up)));
    assert!(!is_valid_state(block::STONE_STAIRS, with_state(with_facing(0, Facing::North), 2)));
    assert!(is_valid_state(block::OAK_DOOR, 0), "the zero default");
    assert!(is_valid_state(block::OAK_DOOR, block_shape::toggled_open(0)), "an old door, opened");
    assert!(is_valid_state(block::STONE_STAIRS, with_state(with_facing(0, Facing::West), 1)));
    assert!(is_valid_state(block::STONE_SLAB, with_facing(0, Facing::Up)));

    let blocks = crate::plan_wash::blocks();
    assert!(crate::plan_wash::is_sound(&one_cell(block::OAK_DOOR, with_facing(0, Facing::North)), blocks));
    let mut bad = one_cell(block::OAK_DOOR, with_facing(0, Facing::North));
    bad.cells[0].meta = six;
    assert_eq!(kept(block::OAK_DOOR, six), six, "the bitmask alone lets it through");
    assert!(!crate::plan_wash::is_sound(&bad, blocks), "a door coded 6 is not sound");
}
