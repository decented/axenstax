//! Tier 3 S9-1 — the generator of the Lighthouse's three stage Plans (`assets/works/lighthouse_*.plan.json`).
//!
//! Run `cargo test --lib regenerate_lighthouse_plans -- --ignored` to write the files; the ordinary test
//! `the_lighthouse_plans_match_their_generator` fails when a file and this generator disagree. The shape
//! (Spec W §3.2, the plan's owner call 8): 13 x 13 x 40 in three stages of 8, 24 and 8 layers.
//! - Footing: a round cobblestone wall with a south door and two windows, the stone's hall inside (every cell
//!   within the wall is AIR up to the platform), and a cobblestone platform on top.
//! - Tower: a round cobblestone wall, glass windows on the four sides at two heights, and four Keystone
//!   sockets (holes in the wall, AIR in the Plan) on the four sides.
//! - Lamp room: a cobblestone gallery, a plinth under the lamp cell, a glass room round the lamp cell (AIR), a roof
//!   and a finial.
//!
//! The lamp, plaque and socket cells are in `assets/works/lighthouse.json`; `works_lint` checks each is AIR in
//! every stage Plan that covers it, and that the lamp and the plaque stand on what their blocks need.

use crate::block::{self, BlockId};
use crate::plan::{CapturedCell, DevelopState, PlanData, PlanKind, PlanLicense};

/// The footprint's side and its centre index.
const SIDE: u8 = 13;
const MID: i32 = 6;

/// The stage-relative layer of the tower's Keystone sockets (Work layer 8 + 11 = 19).
pub(super) const SOCKET_LAYER: u8 = 11;

fn r2(x: u8, z: u8) -> i32 {
    let (dx, dz) = (i32::from(x) - MID, i32::from(z) - MID);
    dx * dx + dz * dz
}

/// One of the four side cells of a ring at distance `d` from the centre: (x, z).
fn sides(d: i32) -> [(u8, u8); 4] {
    let c = |v: i32| v as u8;
    [(c(MID), c(MID - d)), (c(MID + d), c(MID)), (c(MID), c(MID + d)), (c(MID - d), c(MID))]
}

pub(super) fn plan(name: &str, height: u8, cell: impl FnMut(u8, u8, u8) -> Option<BlockId>) -> PlanData {
    sized_plan(name, [SIDE, SIDE, height], cell)
}

/// A stage Plan of `[width, depth, height]`, one block per cell that `cell(x, y, z)` fills.
pub(super) fn sized_plan(name: &str, [width, depth, height]: [u8; 3], mut cell: impl FnMut(u8, u8, u8) -> Option<BlockId>) -> PlanData {
    let mut cells = Vec::new();
    for ry in 0..height {
        for rx in 0..width {
            for rz in 0..depth {
                if let Some(block_id) = cell(rx, ry, rz) {
                    cells.push(CapturedCell { rx, ry, rz, block_id, meta: 0 });
                }
            }
        }
    }
    PlanData {
        mark: None,
        version: 1,
        name: name.to_string(),
        author_npub: String::new(),
        license: PlanLicense::CC0,
        derivation_chain: Vec::new(),
        is_master: false,
        width,
        depth,
        height,
        cells,
        authored_in: "survival".to_string(),
        develop_state: DevelopState::Developed,
        kind: PlanKind::Building,
        marker: None,
    }
}

fn footing() -> PlanData {
    let windows = [(0u8, 3u8, MID as u8), (SIDE - 1, 3, MID as u8)];
    plan("The Lighthouse: Footing", 8, |x, y, z| {
        let d = r2(x, z);
        if y == 7 {
            return (d <= 40).then_some(block::COBBLESTONE);
        }
        if !(25..=40).contains(&d) {
            return None; // outside the round, or the hall within it
        }
        if x == MID as u8 && z >= SIDE - 2 && y <= 1 {
            return None; // the south door
        }
        if windows.contains(&(x, y, z)) {
            return Some(block::GLASS);
        }
        Some(block::COBBLESTONE)
    })
}

fn tower() -> PlanData {
    let ring = |x: u8, z: u8| (13..=20).contains(&r2(x, z));
    plan("The Lighthouse: Tower", 24, |x, y, z| {
        if !ring(x, z) {
            return None;
        }
        let on_side = sides(4).contains(&(x, z));
        if on_side && y == SOCKET_LAYER {
            return None; // a Keystone socket
        }
        if on_side && (y == 4 || y == 18) {
            return Some(block::GLASS);
        }
        Some(block::COBBLESTONE)
    })
}

fn lamp_room() -> PlanData {
    plan("The Lighthouse: Lamp Room", 8, |x, y, z| {
        let d = r2(x, z);
        match y {
            0 => (d <= 25).then_some(block::COBBLESTONE),
            // S9-7 carry-in — the lamp's plinth: the lamp (Work layer 34, this Plan's layer 2) stands on it.
            1 if d == 0 => Some(block::COBBLESTONE),
            1..=4 => (5..=10).contains(&d).then_some(block::GLASS),
            5 => (d <= 13).then_some(block::COBBLESTONE),
            6 => (d <= 5).then_some(block::COBBLESTONE),
            _ => (d == 0).then_some(block::COBBLESTONE),
        }
    })
}

/// The three stage Plans, by their names in `works::def::STAGE_PLAN_SOURCES`.
pub(crate) fn lighthouse_stage_plans() -> Vec<(&'static str, PlanData)> {
    vec![("lighthouse_footing", footing()), ("lighthouse_tower", tower()), ("lighthouse_lamp", lamp_room())]
}

/// A stage Plan as its bundled file: the `plan_registry::BundledPlan` form, compact, one line.
pub(crate) fn file_text(plan: &PlanData) -> String {
    let bundled = crate::plan_registry::BundledPlan { plan: plan.clone(), category: None };
    serde_json::to_string(&bundled).expect("a Plan serialises") + "\n"
}

pub(super) fn asset_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/works").join(format!("{name}.plan.json"))
}

/// Writes the three files. Run on purpose only.
#[test]
#[ignore = "writes assets/works/lighthouse_*.plan.json; run it after changing this generator"]
fn regenerate_lighthouse_plans() {
    for (name, plan) in lighthouse_stage_plans() {
        std::fs::write(asset_path(name), file_text(&plan)).expect("the asset is written");
    }
}

#[test]
fn the_lighthouse_plans_match_their_generator() {
    for (name, plan) in lighthouse_stage_plans() {
        let (_, bundled) = super::def::STAGE_PLAN_SOURCES.iter().find(|(n, _)| *n == name).expect("listed");
        assert_eq!(*bundled, file_text(&plan), "{name}: run regenerate_lighthouse_plans (--ignored)");
        assert_eq!(super::def::stage_plan(name).as_ref(), Some(&plan), "{name}: parses back to the generated Plan");
    }
}
