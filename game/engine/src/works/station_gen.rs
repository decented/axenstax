//! Tier 3 S12b — the generator of the Station's three stage Plans (`assets/works/station_*.plan.json`).
//!
//! Run `cargo test --lib regenerate_station_plans -- --ignored` to write the files; the ordinary test
//! `the_station_plans_match_their_generator` fails when a file and this generator disagree. The shape: a
//! 13 x 13 x 22 Work in three stages of 6, 10 and 6 layers, square where the Lighthouse is round.
//! - Hall: a square cobblestone hall (walls at distance 5 from the stone) with a door in each side and glass
//!   windows, the stone's hall inside (AIR), and a cobblestone roof.
//! - Clock tower: a 5 x 5 cobblestone tower on the roof, glass windows east and west, and two Keystone
//!   sockets (holes, AIR in the Plan) north and south.
//! - Clock room: a floor on the tower, a plinth under the lamp cell, a glass room round it, a roof and a
//!   finial.
//!
//! The lamp, plaque and socket cells are in `assets/works/station.json`; `works_lint` checks each is AIR in
//! every stage Plan that covers it, and that the lamp and the plaque stand on what their blocks need.

use super::lighthouse_gen::{asset_path, file_text, plan};
use crate::block;
use crate::plan::PlanData;

const MID: i32 = 6;

/// The stage-relative layer of the tower's Keystone sockets (Work layer 6 + 5 = 11).
const SOCKET_LAYER: u8 = 5;

/// Chebyshev distance from the centre column.
fn d(x: u8, z: u8) -> i32 {
    (i32::from(x) - MID).abs().max((i32::from(z) - MID).abs())
}

fn hall() -> PlanData {
    plan("The Station: Hall", 6, |x, y, z| {
        let dist = d(x, z);
        if y == 5 {
            return (dist <= 5).then_some(block::COBBLESTONE);
        }
        if dist != 5 {
            return None; // outside the hall, or the stone's hall within it
        }
        let along = if i32::from(x) == MID - 5 || i32::from(x) == MID + 5 { i32::from(z) - MID } else { i32::from(x) - MID };
        if along.abs() <= 1 && y <= 2 {
            return None; // a door in each side, three wide
        }
        if along.abs() == 3 && (2..=3).contains(&y) {
            return Some(block::GLASS);
        }
        Some(block::COBBLESTONE)
    })
}

fn tower() -> PlanData {
    let mid = MID as u8;
    plan("The Station: Clock Tower", 10, |x, y, z| {
        if d(x, z) != 2 {
            return None;
        }
        if x == mid && (z == mid - 2 || z == mid + 2) && y == SOCKET_LAYER {
            return None; // a Keystone socket
        }
        if z == mid && (y == 3 || y == 7) {
            return Some(block::GLASS);
        }
        Some(block::COBBLESTONE)
    })
}

fn clock_room() -> PlanData {
    plan("The Station: Clock Room", 6, |x, y, z| {
        let dist = d(x, z);
        match y {
            0 => (dist <= 3).then_some(block::COBBLESTONE),
            // The lamp (Work layer 18, this Plan's layer 2) stands on its plinth.
            1 if dist == 0 => Some(block::COBBLESTONE),
            1..=3 => (dist == 3).then_some(block::GLASS),
            4 => (dist <= 3).then_some(block::COBBLESTONE),
            _ => (dist == 0).then_some(block::COBBLESTONE),
        }
    })
}

/// The three stage Plans, by their names in `works::def::STAGE_PLAN_SOURCES`.
pub(crate) fn station_stage_plans() -> Vec<(&'static str, PlanData)> {
    vec![("station_hall", hall()), ("station_tower", tower()), ("station_clock", clock_room())]
}

/// Writes the three files. Run on purpose only.
#[test]
#[ignore = "writes assets/works/station_*.plan.json; run it after changing this generator"]
fn regenerate_station_plans() {
    for (name, plan) in station_stage_plans() {
        std::fs::write(asset_path(name), file_text(&plan)).expect("the asset is written");
    }
}

#[test]
fn the_station_plans_match_their_generator() {
    for (name, plan) in station_stage_plans() {
        let (_, bundled) = super::def::STAGE_PLAN_SOURCES.iter().find(|(n, _)| *n == name).expect("listed");
        assert_eq!(*bundled, file_text(&plan), "{name}: run regenerate_station_plans (--ignored)");
        assert_eq!(super::def::stage_plan(name).as_ref(), Some(&plan), "{name}: parses back to the generated Plan");
    }
}
