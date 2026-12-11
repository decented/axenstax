//! Tier 3 S6b-2 (Agent 1, plan final §11) — the local start and capture pinned byte for byte across the
//! mechanical split of `plan.rs` (`lock_rows`, `insert_build`, `capture_from_tiles`). These use only the
//! functions that existed before the split, so the same digests were taken at `6e3e7da1` and must not move.

use super::*;
use sha2::{Digest, Sha256};

fn hex(d: [u8; 32]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

fn digest_of(world: &World, inv: &crate::inventory::Inventory, res: &Result<(i32, i32, i32), BuildStartError>) -> String {
    let mut h = Sha256::new();
    h.update(format!("{res:?}"));
    let mut anchors: Vec<_> = world.construction_anchors.iter().collect();
    anchors.sort_by_key(|(k, _)| **k);
    for (k, a) in anchors {
        h.update(format!("{k:?}"));
        h.update(bincode::serialize(a).unwrap());
    }
    for i in 0..36 {
        h.update(format!("{:?}", inv.slot(i)));
    }
    hex(h.finalize().into())
}

fn inv(pairs: &[(BlockId, u32)]) -> crate::inventory::Inventory {
    let mut inv = crate::inventory::Inventory::new();
    for &(bid, n) in pairs {
        let mut remaining = n;
        while remaining > 0 {
            let take = remaining.min(64) as u8;
            let _ = inv.add_item(crate::item::ItemStack::new_block(bid, take));
            remaining -= u32::from(take);
        }
    }
    inv
}

/// A 4 x 3 floor of dirt at y 60, a two-material Plan of 3 x 2 x 2 (stone and planks, 300 stone so a row
/// splits across stacks), and one destination already standing as its planned block (a changed quote).
fn scene() -> (World, PlanData) {
    let mut w = World::new();
    for x in 0..4 {
        for z in 0..4 {
            w.set_block(x, 60, z, block::DIRT);
        }
    }
    let mut plan = PlanData::debug_3x3_stone();
    plan.width = 3;
    plan.depth = 2;
    plan.height = 2;
    plan.cells = Vec::new();
    for x in 0..3u8 {
        for z in 0..2u8 {
            plan.cells.push(CapturedCell { rx: x, ry: 0, rz: z, block_id: block::STONE, meta: 0 });
            plan.cells.push(CapturedCell { rx: x, ry: 1, rz: z, block_id: block::OAK_PLANKS, meta: 0 });
        }
    }
    (w, plan)
}

fn run(mode: &str, rot: u8, rule: PlacementRule, bag: &[(BlockId, u32)], settled: bool) -> String {
    let reg = crate::block::BlockRegistry::new();
    let (mut w, plan) = scene();
    if settled {
        // The cell (1, 61, 0) already holds stone: under the Work rule it is not paid for.
        w.set_block(1, 61, 0, block::STONE);
    }
    let mut bag = inv(bag);
    let res = start_build_for(&mut w, &reg, mode, plan, rot, (0, 60, 0), &mut bag, &[(100, 100, 100)], rule);
    digest_of(&w, &bag, &res)
}

#[test]
fn the_local_start_is_byte_identical_across_the_split() {
    let got = [
        run("survival", 0, PlacementRule::Flat, &[(block::STONE, 300), (block::OAK_PLANKS, 10)], false),
        run("survival", 1, PlacementRule::Flat, &[(block::STONE, 7), (block::OAK_PLANKS, 6)], false),
        run("creative", 2, PlacementRule::Flat, &[], false),
        run("survival", 0, PlacementRule::Flat, &[(block::STONE, 5), (block::OAK_PLANKS, 6)], false), // a failed lock takes nothing
        run("survival", 3, PlacementRule::Work, &[(block::STONE, 6), (block::OAK_PLANKS, 6)], true), // S9 stage, a changed quote
    ];
    let want = PINNED_STARTS;
    for (i, (g, w)) in got.iter().zip(want.iter()).enumerate() {
        assert_eq!(g, w, "start case {i} moved");
    }
}

#[test]
fn capture_is_byte_identical_across_the_split() {
    let (mut w, _) = scene();
    let top = crate::mesh::Face::Top.index();
    for x in 0..3 {
        for z in 0..2 {
            w.set_face_attachment((x, 60, z), top, crate::world::FaceAttachment::BlueprintBlank);
            w.set_block(x, 61, z, if (x + z) % 2 == 0 { block::STONE } else { block::OAK_PLANKS });
        }
    }
    w.set_block(1, 62, 1, block::GLASS);
    let mut h = Sha256::new();
    for (start, mode) in [((0, 60, 0), "survival"), ((2, 60, 1), "creative"), ((3, 60, 3), "survival")] {
        match capture(&w, start, mode) {
            Ok(c) => {
                h.update(bincode::serialize(&c.data).unwrap());
                h.update(format!("{:?}", c.tile_positions));
            }
            Err(e) => h.update(format!("{e:?}")),
        }
    }
    let got = hex(h.finalize().into());
    assert_eq!(got, PINNED_CAPTURE);
}

const PINNED_STARTS: [&str; 5] = [
    "b359cd42c7021104e93f5cda9f973cbba8df31835526c60e404fac413eb6cc58",
    "3a1873503ca1e9a00eb95a786280268ef130e052f987aefc224b9e961c1d6aa3",
    "d6f60fd4e1471a1ac68b588fdf7da256525e755380356b04c1668c7080621bb6",
    "7a81ee0ebdb87b441948ef2248200d0ce3627b35ee453061c8f3864d217e2d99",
    "f2c2baabc278da619c61357578622b85c610dde4af1ff44e98a20f8ed59f49dc",
];
const PINNED_CAPTURE: &str = "dcad4a776e33cccb81a86a57952ddaaefe7ade0be76b1bdc0a0c8bc1096c0c9a";

#[test]
fn lock_rows_takes_sorted_rows_or_nothing() {
    let mut bag = inv(&[(block::STONE, 300), (block::OAK_PLANKS, 3)]);
    let locked = lock_rows(&[(block::STONE, 300), (block::OAK_PLANKS, 3)], &mut bag).unwrap();
    assert_eq!(locked.iter().map(|s| u32::from(s.count)).collect::<Vec<_>>(), vec![255, 45, 3], "split at 255");
    assert!((0..36).all(|i| bag.slot(i).is_none()));
    let mut bag = inv(&[(block::STONE, 4)]);
    let before = format!("{:?}", (0..36).map(|i| bag.slot(i).cloned()).collect::<Vec<_>>());
    assert!(matches!(lock_rows(&[(block::STONE, 5)], &mut bag), Err(BuildStartError::MissingMaterials(_, 5, 4))));
    assert_eq!(format!("{:?}", (0..36).map(|i| bag.slot(i).cloned()).collect::<Vec<_>>()), before, "nothing taken");
}

#[test]
fn footprint_columns_turn_with_the_plan_and_refuse_overflow() {
    let (_, plan) = scene(); // 3 wide, 2 deep
    let c0 = footprint_columns(&plan, (10, 60, 20), 0).unwrap();
    assert_eq!(c0.len(), 6);
    assert_eq!((c0[0], c0[5]), ((10, 20), (12, 21)));
    let c1 = footprint_columns(&plan, (10, 60, 20), 1).unwrap();
    assert_eq!(c1.len(), 6);
    assert_eq!(c1.iter().map(|c| c.0).max(), Some(11), "turned: 2 wide");
    assert_eq!(c1.iter().map(|c| c.1).max(), Some(22), "and 3 deep");
    assert_eq!(footprint_columns(&plan, (i32::MAX - 1, 60, 0), 0), None, "x overflow");
    assert_eq!(footprint_columns(&plan, (0, i32::MAX, 0), 0), None, "y overflow");
    assert_eq!(footprint_columns(&plan, (0, 60, 0), 4), None, "rot 4");
    let mut bad = plan.clone();
    bad.cells.push(CapturedCell { rx: 3, ry: 0, rz: 0, block_id: block::STONE, meta: 0 });
    assert_eq!(footprint_columns(&bad, (0, 60, 0), 1), None, "a cell outside its own footprint");
}

#[test]
fn capture_from_tiles_is_capture_after_the_flood_fill() {
    let (mut w, _) = scene();
    let top = crate::mesh::Face::Top.index();
    for x in 0..2 {
        w.set_face_attachment((x, 60, 0), top, crate::world::FaceAttachment::BlueprintBlank);
        w.set_block(x, 61, 0, block::STONE);
    }
    let a = capture(&w, (0, 60, 0), "survival").unwrap();
    let b = capture_from_tiles(&w, &flood_fill_tiles(&w, (0, 60, 0)), "survival").unwrap();
    assert_eq!(bincode::serialize(&a.data).unwrap(), bincode::serialize(&b.data).unwrap());
    assert!(matches!(capture_from_tiles(&w, &[], "survival"), Err(CaptureRefusal::Disconnected)));
}
