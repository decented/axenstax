use super::*;
use crate::gates::{layout_of, RUN_UP_CELLS};
use crate::item::{Item, ItemStack};
use crate::plan::{build_is_complete, start_build, tick_build};
use crate::world::World;

const ANCHOR: (i32, i32, i32) = (0, 60, 0);

/// Empty chunks over the whole site, so the placement check finds them loaded.
fn chunks(w: &mut World) {
    for cx in -2..=3 {
        for cy in 3..=5 {
            for cz in -2..=3 {
                w.insert_chunk(cx, cy, cz, crate::chunk::Chunk::new());
            }
        }
    }
}

/// Dirt at the anchor's level under every column any turn of the station can use.
fn ground() -> World {
    let mut w = World::new();
    chunks(&mut w);
    for x in -2..30 {
        for z in -2..30 {
            w.set_block(x, ANCHOR.1, z, block::DIRT);
        }
    }
    w
}

/// The station built through the real Plan build (Creative, so no materials), turned `rotations`.
fn built(rotations: u8) -> World {
    let reg = block::BlockRegistry::new();
    let mut w = ground();
    let mut inv = crate::inventory::Inventory::new();
    start_build(&mut w, &reg, "creative", railway_station_plan(), rotations, ANCHOR, &mut inv, &[(100, 100, 100)])
        .expect("the station can be placed on flat ground");
    for _ in 0..10_000 {
        if build_is_complete(&w, ANCHOR) {
            break;
        }
        tick_build(&mut w, ANCHOR);
    }
    assert!(build_is_complete(&w, ANCHOR), "the build finished");
    w
}

/// Every cell of the built volume holding `id`.
fn cells_of(w: &World, id: BlockId) -> Vec<(i32, i32, i32)> {
    let mut out = Vec::new();
    for x in -2..30 {
        for y in ANCHOR.1..ANCHOR.1 + 2 + i32::from(HEIGHT) {
            for z in -2..30 {
                if w.get_block(x, y, z) == id {
                    out.push((x, y, z));
                }
            }
        }
    }
    out
}

/// The built station is a working Gate Arch layout, in all four turns: `gates::layout_of` accepts the
/// keystone, the run-up is the sixteen cells, and the lamp stands beside the last of them.
#[test]
fn the_built_station_is_a_valid_gate_layout_in_every_turn() {
    for rotations in 0..4 {
        let w = built(rotations);
        let arches = cells_of(&w, block::GATE_ARCH);
        assert_eq!(arches.len(), 1, "turn {rotations}: one Gate Arch");
        let layout = layout_of(&w, arches[0]).unwrap_or_else(|| panic!("turn {rotations}: the layout is valid"));
        assert_eq!(layout.cells, RUN_UP_CELLS as i32, "turn {rotations}: the run-up is the sixteen cells");
        assert_eq!(cells_of(&w, crate::rail::TRACK).len(), RUN_UP_CELLS as usize + 1, "turn {rotations}: no other track");
        assert_eq!(cells_of(&w, block::SIGNAL_LAMP).len(), 1, "turn {rotations}: one Signal Lamp");
    }
}

/// A rider in a cart is never hit: every track cell has at least two clear cells over it (the arch's two, the
/// canopy's three).
#[test]
fn every_track_cell_has_two_clear_cells_over_it() {
    for rotations in 0..4 {
        let w = built(rotations);
        for (x, y, z) in cells_of(&w, crate::rail::TRACK) {
            for dy in 1..=2 {
                assert_eq!(w.get_block(x, y + dy, z), block::AIR, "turn {rotations}: clear over the track at {:?}", (x, y + dy, z));
            }
        }
    }
}

/// Lanterns stand on what holds them, so nothing the build places drops at the next support pass.
#[test]
fn every_attached_block_is_held_once_built() {
    let reg = block::BlockRegistry::new();
    for rotations in 0..4 {
        let w = built(rotations);
        for x in -2..30 {
            for y in ANCHOR.1..ANCHOR.1 + 2 + i32::from(HEIGHT) {
                for z in -2..30 {
                    let id = w.get_block(x, y, z);
                    assert!(
                        crate::support::is_supported(&w, &reg, (x, y, z), id, w.meta_at(x, y, z)),
                        "turn {rotations}: block {id} at {:?} is held",
                        (x, y, z)
                    );
                }
            }
        }
    }
}

/// The stairs and the door face the way the station was drawn, turned with it, in all four turns: every cell
/// with a state stands where the turned Plan puts it with the turned state (a bench's back to the wall, the roof
/// pitched up to its ridge, the steps climbing onto the platform), and the door stands whole, its top half over
/// its bottom, closed, facing out of the doorway turned.
#[test]
fn the_stairs_and_the_door_face_the_right_way_in_every_turn() {
    use crate::meta::{facing, Facing};
    use crate::plan::{rotate_cells, stamp_destination};
    use crate::plan_meta::turn;
    let plan = railway_station_plan();
    let stated = plan.cells.iter().filter(|c| c.meta != 0).count();
    assert!(stated >= 30, "benches, roof, steps and the door carry a state ({stated})");
    let stairs = spruce(VShape::Stairs);
    for rotations in 0..4u8 {
        let w = built(rotations);
        let turned = rotate_cells(&plan.cells, rotations, plan.width, plan.depth);
        for (cell, before) in turned.iter().zip(&plan.cells) {
            let (x, y, z) = stamp_destination(ANCHOR, cell);
            assert_eq!(w.get_block(x, y, z), cell.block_id, "turn {rotations}: {:?}", (x, y, z));
            if cell.meta != 0 {
                assert_eq!(w.meta_at(x, y, z), cell.meta, "turn {rotations}: the state at {:?}", (x, y, z));
            }
            if before.block_id == stairs || before.block_id == block::STONE_STAIRS {
                assert_eq!(facing(cell.meta), turn(facing(before.meta), rotations), "turn {rotations}: a stair turns");
            }
        }
        // The door: one, whole, closed, facing east turned.
        let doors = cells_of(&w, spruce(VShape::Door));
        assert_eq!(doors.len(), 2, "turn {rotations}: one door, two halves");
        let (bottom, top) = if doors[0].1 < doors[1].1 { (doors[0], doors[1]) } else { (doors[1], doors[0]) };
        assert_eq!((top.0, top.1, top.2), (bottom.0, bottom.1 + 1, bottom.2), "turn {rotations}: the top over the bottom");
        let (bm, tm) = (w.meta_at(bottom.0, bottom.1, bottom.2), w.meta_at(top.0, top.1, top.2));
        assert!(!crate::block_shape::door_is_top(bm) && crate::block_shape::door_is_top(tm), "turn {rotations}");
        assert!(!crate::block_shape::is_open(bm) && !crate::block_shape::is_open(tm), "turn {rotations}: closed");
        assert_eq!(facing(bm), turn(Facing::East, rotations), "turn {rotations}: the door turns");
        assert_eq!(facing(tm), facing(bm));
        assert_eq!(crate::two_cell::companion(&w, [bottom.0, bottom.1, bottom.2]), Some([top.0, top.1, top.2]), "a pair");
        // One door item builds it: the Plan holds the bottom half only.
        assert_eq!(plan.cells.iter().filter(|c| c.block_id == spruce(VShape::Door)).count(), 1);
    }
}

/// The station is a Plan with block state: version 3, and its state is in its design hash.
#[test]
fn the_station_carries_its_state_in_its_design() {
    let plan = railway_station_plan();
    assert_eq!(plan.version, crate::plan::META_PLAN_VERSION);
    let mut flat = plan.clone();
    for c in &mut flat.cells {
        c.meta = 0;
    }
    assert_ne!(crate::plan_wash::design_hash(&flat), crate::plan_wash::design_hash(&plan), "the state is hashed");
    let bytes = bincode::serialize(&plan).unwrap();
    assert_eq!(bincode::deserialize::<PlanData>(&bytes).unwrap(), plan, "and survives an encoding");
}

/// The Plan is a sound, built-in shipped Plan, its awarded form keepable (a plaque may keep it), resolved by
/// every client without a stored body; it uses only blocks a Survival player can get, the Gate Arch, the
/// Signal Lamp and the track among them, at full price (nothing is free).
#[test]
fn the_plan_is_built_in_sound_and_costs_its_real_blocks() {
    let plan = railway_station_plan();
    let blocks = crate::plan_wash::blocks();
    assert_eq!(plan.name, RAILWAY_STATION);
    assert!(crate::plan_wash::is_sound(&plan, blocks));
    assert!(crate::plan_wash::is_keepable(&crate::plan_wash::award_shipped(&plan), blocks));
    assert!(crate::plan_store::is_builtin(&plan));
    assert_eq!(crate::plan_store::resolve(crate::plan::marker(&plan)), Some(plan.clone()));
    assert_eq!(plan, railway_station_plan(), "made the same every time");

    let counts = crate::builder::cell_block_counts(&plan);
    let count = |id: BlockId| counts.iter().find(|(b, _)| *b == id).map_or(0, |(_, n)| *n);
    assert_eq!(count(block::GATE_ARCH), 1);
    assert_eq!(count(block::SIGNAL_LAMP), 1);
    assert_eq!(count(crate::rail::TRACK), RUN_UP_CELLS + 1);
    assert!(count(block::COBBLESTONE) as usize >= usize::from(WIDTH) * usize::from(DEPTH), "the deck");
    // Mined or dug, or smelted (stone), or crafted from a recipe card.
    let gathered = [block::COBBLESTONE, block::STONE, block::SPRUCE_LOG, block::GRAVEL];
    let reg = block::BlockRegistry::new();
    for (id, n) in &counts {
        assert!(
            gathered.contains(id) || crate::crafting_catalogue::recipe_index_for_output(&Item::Block(*id)).is_some(),
            "block {id} (x{n}) is one a Survival player can get"
        );
        eprintln!("{n:>4} x {}", reg.get(*id).name);
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod table {
    use super::*;
    use crate::drafting::{draw_ready_made, DrawRefusal};
    use crate::plan_copy::Seat;
    use crate::play_mode::PlayMode;
    use crate::player_slot::PlayerSlot;

    fn seat_with_paper(n: u8) -> PlayerSlot {
        let mut s = PlayerSlot::new(0, glam::Vec3::ZERO, 1.0);
        if n > 0 {
            assert!(s.inventory.add_item(ItemStack::new_block(block::BLUEPRINT_PAPER, n)).is_none());
        }
        s
    }

    fn paper(s: &PlayerSlot) -> u32 {
        (0..36)
            .filter_map(|i| s.inventory.slot(i))
            .filter(|st| st.item == Item::Block(block::BLUEPRINT_PAPER))
            .map(|st| u32::from(st.count))
            .sum()
    }

    fn stations(s: &PlayerSlot) -> usize {
        (0..36)
            .filter_map(|i| s.inventory.slot(i))
            .filter(|st| st.item == Item::Plan(Box::new(railway_station_plan())))
            .count()
    }

    /// Spec B §5.8 — a Survival seat draws the station for 1 Blueprint Paper; a Creative seat for nothing.
    #[test]
    fn drawing_the_station_costs_one_paper_in_survival_and_nothing_in_creative() {
        let plan = railway_station_plan();
        let mut s = seat_with_paper(2);
        draw_ready_made(Seat { slot: &mut s, index: 0, mode: PlayMode::Survival, web: false }, &plan).expect("drawn");
        assert_eq!((paper(&s), stations(&s)), (1, 1));

        let mut c = seat_with_paper(0);
        draw_ready_made(Seat { slot: &mut c, index: 0, mode: PlayMode::Creative, web: false }, &plan).expect("drawn");
        assert_eq!(stations(&c), 1);
    }

    /// A refusal changes nothing: no paper, no room, or a seat that may not take a Plan.
    #[test]
    fn a_refused_draw_changes_nothing() {
        let plan = railway_station_plan();
        let mut s = seat_with_paper(0);
        let r = draw_ready_made(Seat { slot: &mut s, index: 0, mode: PlayMode::Survival, web: false }, &plan);
        assert_eq!(r, Err(DrawRefusal::NoPaper));
        assert_eq!(stations(&s), 0);

        let mut full = seat_with_paper(1);
        while full.inventory.free_slot_count() > 0 {
            full.inventory.add_item(ItemStack::new_block(block::STONE, 64));
        }
        let r = draw_ready_made(Seat { slot: &mut full, index: 0, mode: PlayMode::Survival, web: false }, &plan);
        assert_eq!(r, Err(DrawRefusal::NoRoom));
        assert_eq!((paper(&full), stations(&full)), (1, 0));

        let mut spectator = seat_with_paper(1);
        let r = draw_ready_made(Seat { slot: &mut spectator, index: 0, mode: PlayMode::Spectator, web: false }, &plan);
        assert_eq!(r, Err(DrawRefusal::NotNow));
        assert_eq!((paper(&spectator), stations(&spectator)), (1, 0));
    }
}

/// A look at the built station on the GPU (no assertion beyond the frame being written): five views, saved as
/// PNG files under `STATION_SHOT_DIR` (default `/tmp/station-shots`), each name led by `STATION_SHOT_PREFIX` (default `station-`).
#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "needs a GPU adapter holding the block atlas — run: cargo test --lib -- --ignored station_plan_shot"]
fn station_plan_shot() {
    let reg = block::BlockRegistry::new();
    let mut w = World::new();
    chunks(&mut w);
    for x in -24..40 {
        for z in -24..48 {
            w.set_block(x, ANCHOR.1 - 1, z, block::DIRT);
            w.set_block(x, ANCHOR.1, z, block::GRASS);
        }
    }
    let mut inv = crate::inventory::Inventory::new();
    start_build(&mut w, &reg, "creative", railway_station_plan(), 0, ANCHOR, &mut inv, &[(100, 100, 100)]).unwrap();
    while !build_is_complete(&w, ANCHOR) {
        tick_build(&mut w, ANCHOR);
    }
    w.load_bundled_micro_models(&reg);
    for cx in -2..=3 {
        for cz in -2..=3 {
            crate::lighting::run_initial_pass_for_column(&mut w, cx, cz, &reg);
        }
    }
    let dir = std::env::var("STATION_SHOT_DIR").unwrap_or_else(|_| "/tmp/station-shots".to_string());
    std::fs::create_dir_all(&dir).unwrap();
    let textures = crate::texture_gen::generate_textures();
    let (width, height) = (1600u32, 900u32);
    let mut renderer = pollster::block_on(crate::renderer::Renderer::new_headless(width, height, &textures));
    for (cx, cy, cz) in w.chunk_positions().collect::<Vec<_>>() {
        let meshes = crate::mesh::build_chunk_meshes(cx, cy, cz, &w, &reg);
        renderer.upload_chunk((cx, cy, cz), &meshes);
    }
    renderer.sync_micro_models(&w.micro_registry);
    let views = [
        ("platform.png", glam::Vec3::new(15.0, 70.0, 27.0), glam::Vec3::new(3.0, 63.0, 8.0)),
        ("arch.png", glam::Vec3::new(-7.0, 67.0, 13.0), glam::Vec3::new(2.0, 63.5, 2.0)),
        ("above.png", glam::Vec3::new(20.0, 82.0, -6.0), glam::Vec3::new(4.0, 62.0, 10.0)),
        ("approach.png", glam::Vec3::new(1.5, 65.0, 32.0), glam::Vec3::new(1.5, 63.0, 1.0)),
        ("from-platform.png", glam::Vec3::new(3.5, 63.6, 15.0), glam::Vec3::new(1.5, 63.5, 1.0)),
    ];
    let prefix = std::env::var("STATION_SHOT_PREFIX").unwrap_or_else(|_| "station-".to_string());
    for (name, eye, target) in views {
        let view = glam::camera::rh::view::look_at_mat4(eye, target, glam::Vec3::Y);
        let proj = glam::camera::rh::proj::directx::perspective(60.0_f32.to_radians(), width as f32 / height as f32, 0.1, 300.0);
        let camera = crate::camera::CameraUniform {
            view_proj: (proj * view).to_cols_array_2d(),
            camera_pos: [eye.x, eye.y, eye.z, 0.0],
            sun_dir: [0.3, 1.0, 0.5, 1.0],
            fog: crate::camera::default_fog(),
            params: [1.0, 0.0, 0.0, 0.0],
            cam_right: [1.0, 0.0, 0.0, 0.0],
            cam_up: [0.0, 1.0, 0.0, 0.0],
            bloom_origin: crate::camera::BLOOM_ORIGIN_OFF,
            bloom_grid: crate::camera::BLOOM_GRID_NEUTRAL,
            carried: crate::camera::CARRIED_LIGHTS_OFF,
        };
        renderer.update_camera(0, &camera);
        let path = format!("{dir}/{prefix}{name}");
        renderer.render_to_png(&path);
        assert!(std::path::Path::new(&path).exists(), "{path} written");
    }
}
