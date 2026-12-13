//! The generator of the Library's three stage Plans (`assets/works/library_*.plan.json`).
//!
//! Run `cargo test --lib regenerate_library_plans -- --ignored` to write the files; the ordinary test
//! `the_library_plans_match_their_generator` fails when a file and this generator disagree. The shape: a
//! 17 x 13 x 20 Work in three stages of 6, 7 and 7 layers, a long hall with the door in the middle of the south side.
//! - Reading room: stone walls on a cobblestone course, dark oak posts, tall windows, and a Keystone socket each
//!   side of the door at eye level, with a low bookcase behind it to aim at. Bookcases line the north wall and the
//!   ends. A lectern stands before the north window: the raising sets the plaque on it, so it is where the shelf
//!   is read. The ground inside is left as the builders made it, level with the door.
//! - Roof: a dark oak roof stepping up to its ridge over stone gables, open inside to the rafters, and the foot of
//!   the lantern.
//! - Lantern: a glass lantern over the middle of the hall with the lamp in it, and its cap.
//!
//! The lamp, plaque and socket cells are in `assets/works/library.json`; `works_lint` checks each is AIR in
//! every stage Plan that covers it.

use super::lighthouse_gen::{asset_path, file_text, sized_plan};
use crate::block::{self, BlockId};
use crate::plan::PlanData;

const WIDTH: u8 = 17;
const DEPTH: u8 = 13;
/// The layer each stage starts at, then the top of the Work.
const LAYERS: [u8; 4] = [0, 6, 13, 20];

/// The books on a bookcase's two filled rows, so no two neighbours along a wall match.
fn book(x: i32, y: i32, z: i32) -> BlockId {
    [block::WALLPAPER_RED, block::WALLPAPER_GREEN, block::WALLPAPER_BLUE][(x + y + z).rem_euclid(3) as usize]
}

/// A cell of the reading room, from the stone. `None` is AIR.
fn reading_room(x: i32, y: i32, z: i32) -> Option<BlockId> {
    let (ax, az) = (x.abs(), z.abs());
    if ax > 7 || az > 5 {
        return None; // under the eaves
    }
    if ax < 7 && az < 5 {
        return furniture(x, y, z);
    }
    if y == 5 {
        return Some(block::DARK_OAK_PLANKS); // the plate the roof sits on
    }
    let front = z == 5;
    if front && ax <= 1 && y <= 2 {
        return None; // the door, three wide and three high
    }
    if front && ax == 3 && y == 1 {
        return None; // a Keystone socket
    }
    let ends = ax == 7;
    if (ends && (az == 5 || az == 2)) || (!ends && (ax == 2 || ax == 4)) {
        return Some(block::DARK_OAK_LOG);
    }
    if front && ax <= 1 {
        return Some(if y == 3 { block::DARK_OAK_PLANKS } else { block::GLASS });
    }
    // Tall windows at the front, behind the lectern and in the middle of each end; a high light over the bookcases.
    let tall = if ends { az <= 1 } else { ax <= 1 || (front && ax >= 5) };
    let glazed = if tall { y >= 1 } else if front { y >= 3 } else { y == 4 };
    Some(match (y, glazed) {
        (_, true) => block::GLASS,
        (0, false) => block::COBBLESTONE,
        _ => block::STONE,
    })
}

fn furniture(x: i32, y: i32, z: i32) -> Option<BlockId> {
    let ax = x.abs();
    if (x, y, z) == (0, 0, -3) {
        return Some(block::DARK_OAK_PLANKS); // the lectern
    }
    // Two low cases beside the door, each with a light on it. They stand behind the sockets.
    if z == 4 && (ax == 3 || ax == 4) {
        return match y {
            0 => Some(book(x, y, z)),
            1 => Some(block::DARK_OAK_PLANKS),
            2 if ax == 3 => Some(block::LANTERN),
            _ => None,
        };
    }
    let north = z == -4 && ax >= 2;
    let end = ax == 6 && (z == -3 || z == -2);
    if y > 3 || !(north || end) {
        return None;
    }
    let upright = north && (ax == 2 || ax == 6);
    Some(if upright || y % 2 == 1 { block::DARK_OAK_PLANKS } else { book(x, y, z) })
}

/// A cell of the roof and the lantern's foot, from the stone.
fn roof(x: i32, y: i32, z: i32) -> Option<BlockId> {
    let (ax, az) = (x.abs(), z.abs());
    let eaves = 12 - y; // how far out the roof stands at this layer
    let d = ax.max(az);
    if y >= 10 && d <= 2 {
        // The lantern's foot, open to the hall below but for the beam the lamp stands over.
        let beam = y == 12 && z == 0;
        return (d == 2 || beam).then_some(if ax == 2 && az == 2 { block::DARK_OAK_LOG } else { block::DARK_OAK_PLANKS });
    }
    if az == eaves || az == eaves - 1 {
        return Some(block::DARK_OAK_PLANKS);
    }
    if ax == 7 && az < eaves {
        let light = (y == 8 && az <= 1) || ((y == 7 || y == 9) && az == 0);
        return Some(if light { block::GLASS } else { block::STONE });
    }
    None
}

/// A cell of the lantern, from the stone.
fn lantern(x: i32, y: i32, z: i32) -> Option<BlockId> {
    let (ax, az) = (x.abs(), z.abs());
    let d = ax.max(az);
    match y {
        // The lamp (layer 14) stands on its post.
        13 if d == 0 => Some(block::DARK_OAK_PLANKS),
        13..=15 if d == 2 => Some(if ax == 2 && az == 2 { block::DARK_OAK_LOG } else { block::GLASS }),
        16..=18 => (d <= 19 - y).then_some(block::DARK_OAK_PLANKS),
        19 => (d == 0).then_some(block::DARK_OAK_LOG),
        _ => None,
    }
}

fn stage(at: usize, name: &str, cell: fn(i32, i32, i32) -> Option<BlockId>) -> PlanData {
    let (low, high) = (LAYERS[at], LAYERS[at + 1]);
    let from_stone = |v: u8, side: u8| i32::from(v) - i32::from(side / 2);
    sized_plan(name, [WIDTH, DEPTH, high - low], |x, y, z| cell(from_stone(x, WIDTH), i32::from(low + y), from_stone(z, DEPTH)))
}

/// The three stage Plans, by their names in `works::def::STAGE_PLAN_SOURCES`.
fn library_stage_plans() -> [(&'static str, PlanData); 3] {
    [
        ("library_room", stage(0, "The Library: Reading Room", reading_room)),
        ("library_roof", stage(1, "The Library: Roof", roof)),
        ("library_lantern", stage(2, "The Library: Lantern", lantern)),
    ]
}

/// Writes the three files. Run on purpose only.
#[test]
#[ignore = "writes assets/works/library_*.plan.json; run it after changing this generator"]
fn regenerate_library_plans() {
    for (name, plan) in library_stage_plans() {
        std::fs::write(asset_path(name), file_text(&plan)).expect("the asset is written");
    }
}

#[test]
fn the_library_plans_match_their_generator() {
    let work = super::def::work(super::def::LIBRARY).expect("the Library");
    assert_eq!(work.stages.len(), 3);
    assert_eq!((work.footprint, work.height), ([WIDTH, DEPTH], LAYERS[3]));
    for (i, (step, (name, plan))) in work.stages.iter().zip(library_stage_plans()).enumerate() {
        assert_eq!(step.plan.as_deref(), Some(name));
        assert_eq!(step.offset, [-8, i16::from(LAYERS[i]), -6]);
        let (_, bundled) = super::def::STAGE_PLAN_SOURCES.iter().find(|(n, _)| *n == name).expect("listed");
        assert_eq!(*bundled, file_text(&plan), "{name}: run regenerate_library_plans (--ignored)");
        assert_eq!(super::def::stage_plan(name).as_ref(), Some(&plan), "{name}: parses back to the generated Plan");
    }
}

mod routes;
#[cfg(not(target_arch = "wasm32"))]
mod shots;
