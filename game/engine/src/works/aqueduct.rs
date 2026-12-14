//! The Aqueduct's three bundled Plans. Read each layer from north to south,
//! west to east. The Cornerstone is in the middle of the first layer.
//! Run the ignored regenerate_aqueduct_plans test to publish a change to
//! the maps. The ordinary test below pins all three files byte for byte.

use super::lighthouse_gen::{asset_path, file_text};
use crate::block;
use crate::plan::{CapturedCell, DevelopState, PlanData, PlanKind, PlanLicense};

type Layer = [&'static str; 7];
const WIDTH: usize = 21;

// Four flared feet. The two small sandstone seats face the fields,
// one to carry the plaque. The stair flights begin on the far side.
const FOOTINGS: &[Layer] = &[
    // 0
    [
        "CCC...............CCC",
        "CCC...CCC...CCC...CCC",
        "CCC...CCC...CCC...CCC",
        "CCC...CCC...CCC...CCC",
        "CCC...CCC...CCC...CCC",
        "CCC...CCC...CCC...CCC",
        "........S...S........",
    ],
    // 1
    [
        ".CC...............CC.",
        ".C.....C.....C.....C.",
        ".C.....C.....C.....C.",
        "CC.....C.....C.....CC",
        ".C.....C.....C.....C.",
        ".S....CSC...CSC....S.",
        ".....................",
    ],
];

// Three stepped arches. On the south face a sandstone frame surrounds
// each socket, with cobblestone set back a block to aim at. Blue under
// glass in the two outer piers continues down from the channel.
const ARCADE: &[Layer] = &[
    // 2
    [
        "..CC.............CC..",
        ".C.....C.....C.....C.",
        ".C.....C.....C.....C.",
        "GB.....C.....C.....BG",
        ".C.....C.....C.....C.",
        ".C....S.S...S.S....C.",
        ".....................",
    ],
    // 3
    [
        "...CC...........CC...",
        ".C.....C.....C.....C.",
        ".C.....C.....C.....C.",
        "GB.....C.....C.....BG",
        ".C.....C.....C.....C.",
        ".S.....S.....S.....S.",
        ".....................",
    ],
    // 4
    [
        "....CC.........CC....",
        ".CS...SCS...SCS...SC.",
        "CCC...CCC...CCC...CCC",
        "GBC...CCC...CCC...CBG",
        "CCC...CCC...CCC...CCC",
        ".CS...SCS...SCS...SC.",
        ".....................",
    ],
    // 5
    [
        ".....CC.......CC.....",
        ".CS...SCS...SCS...SC.",
        "CCC...CCC...CCC...CCC",
        "GBC...CCC...CCC...CBG",
        "CCC...CCC...CCC...CCC",
        ".CS...SCS...SCS...SC.",
        ".....................",
    ],
    // 6
    [
        "......CC.....CC......",
        ".C.S.S.C.S.S.C.S.S.C.",
        "CCCC.CCCCC.CCCCC.CCCC",
        "GBCC.CCCCC.CCCCC.CCBG",
        "CCCC.CCCCC.CCCCC.CCCC",
        ".C.S.S.C.S.S.C.S.S.C.",
        ".....................",
    ],
    // 7
    [
        ".......CC...CC.......",
        ".C..S..C..S..C..S..C.",
        "CCCCCCCCCCCCCCCCCCCCC",
        "GBCCCCCCCCCCCCCCCCCBG",
        "CCCCCCCCCCCCCCCCCCCCC",
        ".C..S..C..S..C..S..C.",
        ".....................",
    ],
];

// The stairs meet on the north walk. Over the side spans the southern
// walk is glass, letting a visitor look down at the arches. A short
// oak canopy shelters the lamp. Keep both walks clear of the finials.
const CHANNEL: &[Layer] = &[
    // 8
    [
        "........OOOOO........",
        "OOOOOOOOOOOOOOOOOOOOO",
        "CCCCCCCCCCCCCCCCCCCCC",
        "GBCCCCCCCCCCCCCCCCCBG",
        "CCCCCCCCCCCCCCCCCCCCC",
        "OOGGGGGOOOOOOOGGGGGOO",
        ".....................",
    ],
    // 9
    [
        ".....................",
        ".....................",
        "GCGGGGGGGCGCGGGGGGGCG",
        "BBBBBBBBBBBBBBBBBBBBB",
        "GCGGGGGGGCGCGGGGGGGCG",
        ".....................",
        ".....................",
    ],
    // 10
    [
        ".....................",
        ".....................",
        ".S.......SGS.......S.",
        ".....................",
        ".S.......SGS.......S.",
        ".....................",
        ".....................",
    ],
    // 11
    [
        ".....................",
        ".....................",
        ".C........C........C.",
        ".....................",
        ".C........C........C.",
        "..........O..........",
        ".....................",
    ],
];

fn stage(name: &str, layers: &[Layer]) -> PlanData {
    let mut cells = Vec::new();
    for (y, layer) in layers.iter().enumerate() {
        for (z, row) in layer.iter().enumerate() {
            assert_eq!(row.len(), WIDTH, "{name} row {z} at layer {y}");
            for (x, tile) in row.bytes().enumerate() {
                let block_id = match tile {
                    b'.' => continue,
                    b'C' => block::COBBLESTONE,
                    b'S' => block::SANDSTONE,
                    b'O' => block::OAK_PLANKS,
                    b'G' => block::GLASS,
                    b'B' => block::WALLPAPER_BLUE,
                    _ => panic!("unknown tile at {x}, {y}, {z} in {name}"),
                };
                cells.push(CapturedCell {
                    rx: x as u8,
                    ry: y as u8,
                    rz: z as u8,
                    block_id,
                    meta: 0,
                });
            }
        }
    }
    cells.sort_by_key(|c| (c.ry, c.rx, c.rz));
    PlanData {
        mark: None,
        version: 1,
        name: format!("The Aqueduct: {name}"),
        author_npub: String::new(),
        license: PlanLicense::CC0,
        derivation_chain: Vec::new(),
        is_master: false,
        width: WIDTH as u8,
        depth: layers[0].len() as u8,
        height: layers.len() as u8,
        cells,
        authored_in: "survival".to_string(),
        develop_state: DevelopState::Developed,
        kind: PlanKind::Building,
        marker: None,
    }
}

fn plans() -> [(&'static str, PlanData); 3] {
    [
        ("aqueduct_footings", stage("Footings", FOOTINGS)),
        ("aqueduct_arcade", stage("Arcade", ARCADE)),
        ("aqueduct_channel", stage("Channel", CHANNEL)),
    ]
}

#[test]
#[ignore = "writes assets/works/aqueduct_*.plan.json after a change to the maps"]
fn regenerate_aqueduct_plans() {
    for (name, plan) in plans() {
        std::fs::write(asset_path(name), file_text(&plan)).expect("write the stage Plan");
    }
}

#[test]
fn the_aqueduct_plans_match_their_generator() {
    let work = super::def::work(4).expect("the Aqueduct");
    assert_eq!(work.stages.len(), 3);
    let mut height = 0;
    for (step, (name, plan)) in work.stages.iter().zip(plans()) {
        assert_eq!(step.plan.as_deref(), Some(name));
        assert_eq!(step.offset, [-10, height, -3]);
        assert_eq!(work.footprint, [plan.width, plan.depth]);
        height += i16::from(plan.height);
        let (_, bundled) = super::def::STAGE_PLAN_SOURCES
            .iter()
            .find(|(n, _)| *n == name)
            .expect("listed");
        assert_eq!(
            *bundled,
            file_text(&plan),
            "{name} differs, run regenerate_aqueduct_plans (--ignored)"
        );
        assert_eq!(super::def::stage_plan(name).as_ref(), Some(&plan));
    }
    assert_eq!(height, i16::from(work.height));
}

pub(super) mod routes;
#[cfg(not(target_arch = "wasm32"))]
mod shots;
