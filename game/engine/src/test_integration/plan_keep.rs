//! Tier 3 S6a step F1a — the keep, in memory: the plan's "Keep (`TestHost`, real ticks, real anchors)" group,
//! every test that needs no save, no restore and no admission (`would_fit`). Builds run through the real
//! machine step (`sim_machines::tick_construction` → `plan::complete_build`) on a `TestHost`, a dedicated
//! `HostedServer` or a lending host's window; villages through `World::generate_column`; breaks through each
//! writer's own path. A copy is looked up through `plan_copy::body_for`.
//!
//! Some named tests have a leg that needs a reopen (S6a step F2) or a copy taken through `take_local` (step
//! F3); here they hold the in-memory leg only, and each says what is left in its doc comment.

use crate::biome::BiomeGenerator;
use crate::block;
use crate::chunk::CHUNK_SIZE;
use crate::plan::{self, content_hash, marker, CapturedCell, ConstructionAnchorData, DerivationLink, PlanData, PlanLicense};
use crate::plan_copy::{body_for, CopyRefusal};
use crate::plan_keep::{self, KeepRole, PlaquePlan};
use crate::plan_wash::{award_shipped, washed};
use crate::test_harness::{TestConfig, TestHost};
use crate::world::World;

type Cell = (i32, i32, i32);
const Y: i32 = 64;

pub(super) fn host() -> TestHost {
    let mut h = TestHost::start_with(TestConfig::default());
    h.server.simulates_block_machines = true;
    h
}

pub(super) fn link(name: &str, hash: [u8; 32]) -> DerivationLink {
    DerivationLink { author_npub: String::new(), plan_name: name.into(), license: PlanLicense::default(), captured_at: 0, plan_hash: hash }
}

/// A design of `n` stone cells in a row along x, its own self link in its chain (as a capture makes it).
pub(super) fn design(name: &str, n: u8) -> PlanData {
    let mut p = PlanData::debug_3x3_stone();
    p.name = name.into();
    p.cells = (0..n).map(|rx| CapturedCell { rx, ry: 0, rz: 0, block_id: block::STONE, meta: 0 }).collect();
    (p.width, p.depth, p.height) = (n, 1, 1);
    p.derivation_chain = vec![link(name, content_hash(&p))];
    p
}

pub(super) fn anchor_data(plan: PlanData, at: Cell) -> ConstructionAnchorData {
    ConstructionAnchorData {
        plan,
        rotations: 0,
        anchor: at,
        placed_index: 0,
        locked_materials: Vec::new(),
        is_creative_build: true,
        pace_divider: 1,
        pace_counter: 0,
        builder_credit: None,
    }
}

/// Where `complete_build` puts the plaque of a build of `plan` anchored at `at` (rotation 0): the first
/// plaque block up from the floor's central cell.
pub(super) fn plaque_of(world: &World, plan: &PlanData, at: Cell) -> Option<Cell> {
    let (x, z) = (at.0 + i32::from(plan.width / 2), at.2 + i32::from(plan.depth / 2));
    (at.1 + 1..at.1 + 9).map(|y| (x, y, z)).find(|c| world.get_block(c.0, c.1, c.2) == block::ARCHITECT_PLAQUE)
}

/// A floor under the footprint (so the columns are loaded), the anchor, and the real machine step until the
/// build is done. Returns the plaque's cell.
pub(super) fn build(h: &mut TestHost, plan: &PlanData, at: Cell) -> Cell {
    for x in 0..i32::from(plan.width) {
        for z in 0..i32::from(plan.depth) {
            h.set_block(at.0 + x, at.1, at.2 + z, block::STONE);
        }
    }
    h.server.world.construction_anchors.insert(at, anchor_data(plan.clone(), at));
    for _ in 0..5000 {
        if !h.server.world.construction_anchors.contains_key(&at) {
            break;
        }
        h.tick(4);
    }
    assert!(!h.server.world.construction_anchors.contains_key(&at), "the build finished");
    plaque_of(&h.server.world, plan, at).expect("the build has a plaque")
}

/// The binding at `cell` names `award`, and a copy from it is `award`.
pub(super) fn assert_copies(world: &mut World, cell: Cell, award: &PlanData, what: &str) {
    assert_eq!(world.plan_keep.binding(cell).map(|b| b.marker), Some(marker(award)), "{what}: the binding");
    assert_eq!(body_for(world, cell).as_ref(), Ok(award), "{what}: the copy");
}

/// The village nearest the origin on seed 42 (v2), generated whole into `world` (7 x 7 columns round its
/// anchor). Returns the generator and the village's plaque cells, sorted.
pub(super) fn generate_village(world: &mut World) -> (BiomeGenerator, Vec<Cell>) {
    let bg = BiomeGenerator::new(42, crate::biome::Generator::V2);
    let layout = (-10..10)
        .flat_map(|gx| (-10..10).map(move |gz| (gx, gz)))
        .find_map(|(gx, gz)| crate::village_gen::layout_for_cell(42, gx, gz, &bg))
        .expect("a village near the origin");
    let [ax, _, az] = layout.anchor_world;
    let (cx, cz) = (ax.div_euclid(CHUNK_SIZE as i32), az.div_euclid(CHUNK_SIZE as i32));
    for dcx in -3..=3 {
        for dcz in -3..=3 {
            world.generate_column(cx + dcx, cz + dcz, &bg);
        }
    }
    let mut cells: Vec<Cell> = world.procgen_plaque_sources.iter().copied().collect();
    cells.sort_unstable();
    assert!(!cells.is_empty(), "the village has plaques");
    (bg, cells)
}

/// The bundled Plan a village plaque's row was made from.
fn shipped_for(world: &World, cell: Cell) -> PlanData {
    let row = &world.architect_plaques[&cell];
    crate::plan_registry::PlanRegistry::bundled()
        .entries()
        .iter()
        .map(|e| e.plan.clone())
        .find(|p| p.derivation_chain == row.chain)
        .expect("a bundled Plan's row")
}

// ── Binding ─────────────────────────────────────────────────────────

#[test]
fn a_finished_builds_plaque_is_bound_to_its_washed_body() {
    let mut h = host();
    let mut plan = design("My Lovely Wall", 3);
    plan.author_npub = "npub1typed".into();
    let cell = build(&mut h, &plan, (6, Y, 6));
    let award = washed(&plan);
    let w = &mut h.server.world;
    assert_eq!(w.plan_keep.binding(cell), Some(PlaquePlan { marker: marker(&award), generated: false }));
    assert!(w.architect_plaques.contains_key(&cell), "the lineage row stands beside it");
    // Kept deflated: the stored bytes inflate to the body's store encoding.
    let stored = w.plan_keep.stored(&marker(&award)).expect("the body is kept");
    assert_eq!(plan_keep::inflate_bounded(stored, 1 << 20), Some(plan_keep::encode(&award)));
    assert_copies(w, cell, &award, "the build");
    assert_eq!(w.plan_keep.bodies().count(), 1);
}

#[test]
fn two_designs_that_share_a_build_key_do_not_share_a_body() {
    let mut h = host();
    let a = design("Shared", 3);
    let mut b = design("Shared", 3);
    b.cells[1].block_id = block::OAK_PLANKS;
    b.derivation_chain = a.derivation_chain.clone(); // the same frozen key, another design
    assert_eq!(crate::plan_builds::build_key(&a), crate::plan_builds::build_key(&b));
    let (ca, cb) = (build(&mut h, &a, (6, Y, 6)), build(&mut h, &b, (20, Y, 6)));
    let w = &mut h.server.world;
    assert_ne!(marker(&washed(&a)), marker(&washed(&b)));
    assert_copies(w, ca, &washed(&a), "A");
    assert_copies(w, cb, &washed(&b), "B");
    assert_eq!(body_for(w, cb).unwrap().cells[1].block_id, block::OAK_PLANKS, "B's copy is B's design");
    assert_eq!(w.plan_keep.bodies().count(), 2);
}

#[test]
fn a_build_that_was_not_counted_still_binds_its_plaque() {
    let mut h = host();
    let plan = design("Never Stamped", 3);
    let at = (6, Y, 6);
    h.set_block(at.0, at.1, at.2, block::STONE);
    h.server.world.construction_anchors.insert(at, anchor_data(plan.clone(), at));
    // Completed before any cell was stamped: no cell of it stands, so it is not counted.
    let done = plan::complete_build(&mut h.server.world, at).expect("completed");
    let cell = done.plaque.expect("a plaque");
    assert!(h.server.world.plan_builds.is_empty(), "the build was not counted");
    assert_copies(&mut h.server.world, cell, &washed(&plan), "the uncounted build");
}

#[test]
fn a_plaque_moved_up_by_a_chest_gives_the_copy_and_one_with_nowhere_to_go_leaves_nothing() {
    let top = crate::world::WORLD_HEIGHT - 1;
    for (anchor_y, chest_y, want) in [(top - 1, top, None), (top - 2, top - 1, Some((61, top, 61))), (Y, Y + 1, Some((61, Y + 2, 61)))] {
        let mut h = host();
        let anchor = (60, anchor_y, 60);
        let plan = PlanData::debug_3x3_stone();
        h.server.world.construction_anchors.insert(anchor, anchor_data(plan.clone(), anchor));
        let mut c = crate::chest::ChestData::new();
        c.slots[0] = Some(crate::item::ItemStack::new_block(block::DIAMOND_BLOCK, 1));
        h.set_block(61, chest_y, 61, block::CHEST);
        h.server.world.insert_chest((61, chest_y, 61), c);
        let done = plan::complete_build(&mut h.server.world, anchor).expect("completed");
        assert_eq!(done.plaque, want, "chest at {chest_y}");
        let w = &mut h.server.world;
        assert_eq!(w.plan_keep.binding((61, chest_y, 61)), None, "chest at {chest_y}: the chest's cell has no binding");
        match want {
            Some(raised) => assert_copies(w, raised, &washed(&plan), "the raised plaque"),
            None => {
                assert!(w.plan_keep.is_empty(), "no plaque, no binding and no body left unreferenced");
                assert!(w.architect_plaques.is_empty());
            }
        }
    }
}

/// The client caller of `process_builder_commissions` (`GameState::tick_builder_commissions`) is driven by
/// `game_harness_a_commissioned_build_binds_its_plaque` (local GPU).
#[test]
fn a_commissioned_build_binds_its_plaque() {
    let plan = design("Commissioned", 3);
    let mut world = World::new();
    let mut ecs = hecs::World::new();
    crate::entity::spawn_mob(&mut ecs, crate::mob::MobType::Villager, glam::Vec3::new(1.0, 64.0, 0.5));
    let id = ecs.query::<&crate::entity::MobKind>().iter().map(|(id, _)| id).last().expect("a villager");
    let commission = crate::builder::BuilderCommission {
        plan: plan.clone(),
        anchor: [1, 64, 0],
        rotations: 0,
        locked_materials: Vec::new(),
        fee_sats: 0,
        commissioner_npub: "local-player-0".into(),
        village_id: None,
        workstation: [0, 64, 0],
        status: crate::builder::CommissionStatus::PathingToSite,
        created_tick: 0,
        status_entered_tick: 0,
    };
    let vc = crate::villager::VillagerComponent {
        profession: crate::villager::Profession::Builder,
        claimed_workstation: Some([0, 64, 0]),
        commission: Some(commission),
        ..Default::default()
    };
    let _ = ecs.insert_one(id, vc);
    for t in 1..=600u64 {
        crate::builder::process_builder_commissions(&mut ecs, &mut world, t, |_: &str| true);
        if !world.architect_plaques.is_empty() {
            break;
        }
    }
    let (&cell, row) = world.architect_plaques.iter().next().expect("the Builder finished");
    assert!(row.builder_credit.is_some(), "a commissioned plaque");
    assert_copies(&mut world, cell, &washed(&plan), "the commission");
}

#[test]
fn a_newly_built_starter_hut_copies_under_a_two_word_name_and_a_village_house_under_its_shipped_name() {
    let mut h = host();
    let hut = crate::satoshi::starter_hut_plan();
    let cell = build(&mut h, &hut, (6, Y, 6));
    let copy = body_for(&mut h.server.world, cell).expect("the hut's copy");
    assert_eq!(copy, washed(&hut));
    assert_ne!(copy.name, hut.name);
    assert_eq!(copy.name, crate::plan_wash::name_of(&crate::plan_wash::design_hash(&hut)), "two words from its design");
    assert!(!copy.is_master);

    let mut world = World::new();
    let (_, plaques) = generate_village(&mut world);
    for cell in plaques {
        let shipped = shipped_for(&world, cell);
        let copy = body_for(&mut world, cell).expect("a village house's copy");
        assert_eq!(copy, award_shipped(&shipped));
        assert_eq!(copy.name, shipped.name, "the shipped name");
        assert!(!copy.is_master);
        assert_eq!(world.plan_keep.binding(cell).map(|b| b.generated), Some(true));
    }
}

#[test]
fn a_plaque_built_over_a_plaque_replaces_the_row_the_binding_and_the_generated_flag() {
    // A player's build finished over a village's plaque cell.
    let mut world = World::new();
    let (bg, plaques) = generate_village(&mut world);
    let target = plaques[0];
    let mine = design("Over The Village", 1);
    let anchor = (target.0, target.1 - 1, target.2);
    world.construction_anchors.insert(anchor, anchor_data(mine.clone(), anchor));
    let done = plan::complete_build(&mut world, anchor).expect("completed");
    assert_eq!(done.plaque, Some(target), "the plaque is written over the village's");
    assert_eq!(world.architect_plaques[&target].chain, mine.derivation_chain, "the row is the player's");
    assert!(!world.procgen_plaque_sources.contains(&target), "the generated flag is cleared");
    assert_eq!(world.plan_keep.binding(target), Some(PlaquePlan { marker: marker(&washed(&mine)), generated: false }));
    assert_copies(&mut world, target, &washed(&mine), "the player's build, installed last");

    // A village column generated live over a cell a player's plaque holds.
    let mut world = World::new();
    world.construction_anchors.insert(anchor, anchor_data(mine.clone(), anchor));
    assert_eq!(plan::complete_build(&mut world, anchor).expect("completed").plaque, Some(target));
    assert_copies(&mut world, target, &washed(&mine), "the player's plaque");
    world.generate_column(target.0.div_euclid(CHUNK_SIZE as i32), target.2.div_euclid(CHUNK_SIZE as i32), &bg);
    let shipped = shipped_for(&world, target);
    assert!(world.procgen_plaque_sources.contains(&target), "the village's flag");
    assert_eq!(world.plan_keep.binding(target).map(|b| b.generated), Some(true));
    assert_copies(&mut world, target, &award_shipped(&shipped), "the village, installed last");
    assert!(world.plan_keep.stored(&marker(&washed(&mine))).is_none(), "the player's unshared body went");
}

// ── Retiring ────────────────────────────────────────────────────────

/// One bound plaque in a fresh host at `(6, Y, 6)`; returns the host, the plaque's cell and its award.
fn one_plaque(name: &str) -> (TestHost, Cell, PlanData) {
    let mut h = host();
    let plan = design(name, 3);
    let cell = build(&mut h, &plan, (6, Y, 6));
    (h, cell, washed(&plan))
}

fn assert_retired(world: &World, cell: Cell, award: &PlanData, how: &str) {
    assert_eq!(world.plan_keep.binding(cell), None, "{how}: the binding");
    assert!(!world.architect_plaques.contains_key(&cell), "{how}: the row");
    assert!(!world.procgen_plaque_sources.contains(&cell), "{how}: the flag");
    assert!(world.plan_keep.stored(&marker(award)).is_none(), "{how}: the unshared body");
}

/// Each break is asserted at once, before any tick (so before any sweep).
#[test]
fn a_broken_plaque_retires_its_binding_its_row_and_an_unshared_body() {
    // A local seat's break.
    let (mut h, cell, award) = one_plaque("Broken By Hand");
    h.break_held(cell);
    assert_eq!(h.get_block(cell.0, cell.1, cell.2), block::AIR);
    assert_retired(&h.server.world, cell, &award, "a local seat");

    // A blast.
    let (mut h, cell, award) = one_plaque("Blown Up");
    let blast = crate::explosion::resolve_blast(&mut h.server.world, (cell.0 + 1, cell.1, cell.2), 3.0, 4.0, None);
    assert!(blast.destroyed.iter().any(|(c, _)| *c == cell), "the blast took the plaque");
    assert_retired(&h.server.world, cell, &award, "a blast");

    // A command (`/we set`).
    let (mut h, cell, award) = one_plaque("Filled Over");
    let mut changed = Vec::new();
    crate::worldedit::region_set(&mut h.server.world, [cell.0, cell.1, cell.2], [cell.0, cell.1, cell.2], block::STONE, &mut changed);
    assert_retired(&h.server.world, cell, &award, "a command");

    // A joiner's break, on the authority through its edit path.
    let (_g, mut hs, mut j, slot) = super::places_joined::rig("plan-keep-break", true);
    let cell = super::places_joined::cell_beside(&hs, slot, 2, 0, 0);
    let plan = design("Broken By A Joiner", 1);
    let anchor = (cell.0, cell.1 - 1, cell.2);
    hs.server.world.construction_anchors.insert(anchor, anchor_data(plan.clone(), anchor));
    assert_eq!(plan::complete_build(&mut hs.server.world, anchor).and_then(|d| d.plaque), Some(cell));
    assert_copies(&mut hs.server.world, cell, &washed(&plan), "before the joiner's break");
    super::places_joined::wire(&mut j, &mut hs, super::places_joined::edit(cell, block::AIR));
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::AIR, "the joiner broke it");
    assert_retired(&hs.server.world, cell, &washed(&plan), "a joiner");
}

/// The row and binding a cut save leaves at an air cell (written straight into the tables, as a restore
/// does): a Mason's Mark placed there by hand, before any sweep, has neither.
#[test]
fn a_hand_placed_masons_mark_has_no_plan_even_where_one_was_bound() {
    let (mut h, cell, award) = one_plaque("Under The Mark");
    let row = h.server.world.architect_plaques[&cell].clone();
    let blob = h.server.world.plan_keep.stored(&marker(&award)).unwrap().to_vec().into_boxed_slice();
    h.break_held(cell);
    // Put back what a save cut after the chunk and before `world.dat` leaves behind.
    let w = &mut h.server.world;
    w.architect_plaques.insert(cell, row);
    w.plan_keep.store_raw(marker(&award), blob);
    w.plan_keep.bind_raw(cell, PlaquePlan { marker: marker(&award), generated: false });
    // A Mason's Mark placed by hand: the plaque block arrives with no installer.
    h.place_block(cell.0, cell.1, cell.2, block::ARCHITECT_PLAQUE);
    let w = &mut h.server.world;
    assert_eq!(w.get_block(cell.0, cell.1, cell.2), block::ARCHITECT_PLAQUE);
    assert_retired(w, cell, &award, "a hand-placed Mark");
    assert_eq!(body_for(w, cell), Err(CopyRefusal::NotKept));
}

#[test]
fn a_generated_block_written_over_a_bound_plaque_retires_it_at_once() {
    let mut world = World::new();
    let (_, plaques) = generate_village(&mut world);
    let cell = plaques[0];
    let award = award_shipped(&shipped_for(&world, cell));
    assert_copies(&mut world, cell, &award, "the village plaque");
    // Every other plaque of the same award is retired first, so this one holds the last body.
    let others: Vec<Cell> = world.plan_keep.bindings().filter(|(c, b)| *c != cell && b.marker == marker(&award)).map(|(c, _)| c).collect();
    for c in others {
        world.with_worldgen(|w| w.set_block(c.0, c.1, c.2, block::STONE));
    }
    world.with_worldgen(|w| w.set_block(cell.0, cell.1, cell.2, block::STONE));
    assert_retired(&world, cell, &award, "a generated block");

    // A real case: seed 2042's village (the golden test's structure columns) writes a house's oak planks
    // over another house's plaque at (299, 65, -234). Every row, flag and binding left by generation sits on
    // a plaque block.
    let bg = BiomeGenerator::new(2042, crate::biome::Generator::V2);
    let mut world = World::new();
    for cx in 15..=21 {
        for cz in -17..=-11 {
            world.generate_column(cx, cz, &bg);
        }
    }
    let over = (299, 65, -234);
    assert_eq!(world.get_block(over.0, over.1, over.2), block::OAK_PLANKS, "a plank was generated over the plaque");
    assert!(!world.architect_plaques.contains_key(&over) && !world.procgen_plaque_sources.contains(&over));
    assert_eq!(world.plan_keep.binding(over), None);
    let cells: Vec<Cell> = world
        .architect_plaques
        .keys()
        .chain(world.procgen_plaque_sources.iter())
        .copied()
        .chain(world.plan_keep.bindings().map(|(c, _)| c))
        .collect();
    assert!(!cells.is_empty());
    for c in cells {
        assert_eq!(world.get_block(c.0, c.1, c.2), block::ARCHITECT_PLAQUE, "{c:?} holds a plaque");
    }
}

#[test]
fn a_body_shared_by_two_plaques_outlives_the_first() {
    let mut h = host();
    let plan = design("Twice", 3);
    let award = washed(&plan);
    let (a, b) = (build(&mut h, &plan, (6, Y, 6)), build(&mut h, &plan, (20, Y, 6)));
    assert_eq!(h.server.world.plan_keep.bodies().count(), 1, "one body for both");
    h.break_held(a);
    assert!(h.server.world.plan_keep.stored(&marker(&award)).is_some(), "the second still binds it");
    assert_copies(&mut h.server.world, b, &award, "the second");
    h.break_held(b);
    assert!(h.server.world.plan_keep.is_empty(), "gone with the last");
}

/// The stored blob under a marker is spoiled; before anyone presses Copy the same design is built again
/// elsewhere; after a reopen both plaques give the copy.
#[test]
fn a_second_build_of_a_design_whose_stored_bytes_were_damaged_repairs_them() {
    let _g = crate::save::WorldsRootGuard::new("plan-keep-repair");
    let mut server = crate::server::GameServer::new(0, "repair".into(), 42);
    server.simulates_block_machines = true;
    let mut h = TestHost::adopt(server);
    let plan = design("Spoiled", 3);
    let award = washed(&plan);
    let a = build(&mut h, &plan, (6, Y, 6));
    h.server.world.plan_keep.store_raw(marker(&award), vec![0xDE, 0xAD].into_boxed_slice());
    let b = build(&mut h, &plan, (20, Y, 6));
    let want = plan_keep::deflate(&plan_keep::encode(&award));
    assert_eq!(h.server.world.plan_keep.stored(&marker(&award)), Some(&want[..]), "the bind wrote its own bytes");
    assert_copies(&mut h.server.world, a, &award, "the first plaque");
    assert_copies(&mut h.server.world, b, &award, "the second plaque");
    h.server.try_save().unwrap();
    let mut back = crate::server::GameServer::new(0, "repair".into(), 42);
    back.initial_load().unwrap();
    assert_copies(&mut back.world, a, &award, "the first plaque after a reopen");
    assert_copies(&mut back.world, b, &award, "the second plaque after a reopen");
}

#[test]
fn a_thousand_and_twenty_five_distinct_builds_all_copy() {
    let mut world = World::new();
    let mut built = Vec::new();
    for i in 0..1025i32 {
        let plan = design(&format!("Design {i}"), 1);
        let anchor = ((i % 32) * 3, Y, (i / 32) * 3);
        world.construction_anchors.insert(anchor, anchor_data(plan.clone(), anchor));
        let cell = plan::complete_build(&mut world, anchor).and_then(|d| d.plaque).expect("a plaque");
        built.push((cell, washed(&plan)));
    }
    assert_eq!(world.plan_keep.bodies().count(), 1025);
    for (cell, award) in &built {
        assert_eq!(body_for(&mut world, *cell).as_ref(), Ok(award), "{cell:?}");
    }
}

#[test]
fn evicting_and_reloading_a_column_keeps_its_bindings() {
    let (mut h, cell, award) = one_plaque("Streamed");
    let (cx, cz) = (cell.0.div_euclid(CHUNK_SIZE as i32), cell.2.div_euclid(CHUNK_SIZE as i32));
    assert!(h.server.world.evict_column(cx, cz), "the edited column is kept in the evicted store");
    h.tick(8);
    assert_eq!(h.server.world.plan_keep.binding(cell).map(|b| b.marker), Some(marker(&award)), "out: left alone");
    assert!(h.server.world.restore_column(cx, cz));
    h.tick(8);
    assert!(h.server.world.architect_plaques.contains_key(&cell));
    assert_copies(&mut h.server.world, cell, &award, "back in");
}

#[test]
fn a_generation_twin_starts_with_an_empty_keep_and_leaves_the_worlds_alone() {
    let mut world = World::new();
    let (bg, plaques) = generate_village(&mut world);
    let before: Vec<_> = world.plan_keep.bindings().collect();
    let mut twin = world.generation_twin();
    assert!(twin.plan_keep.is_empty());
    assert_eq!(twin.plan_keep.role(), KeepRole::Keeps);
    let c = plaques[0];
    twin.generate_column(c.0.div_euclid(CHUNK_SIZE as i32), c.2.div_euclid(CHUNK_SIZE as i32), &bg);
    assert!(twin.plan_keep.binding(c).is_some(), "the twin binds its own");
    assert_eq!(world.plan_keep.bindings().collect::<Vec<_>>(), before, "the world's keep is untouched");
}

#[test]
fn the_sweep_leaves_an_unloaded_cell_alone_and_drops_a_loaded_one_that_is_not_a_plaque() {
    let (mut h, cell, award) = one_plaque("Swept");
    let row = h.server.world.architect_plaques[&cell].clone();
    let blob = h.server.world.plan_keep.stored(&marker(&award)).unwrap().to_vec().into_boxed_slice();
    let m = marker(&award);
    // Loaded air cells beside the build's floor; unloaded ones in a column nothing has loaded.
    let (loaded, loaded_row_only) = ((7, Y + 3, 7), (8, Y + 3, 7));
    let (far, far_row_only) = ((4000, Y + 3, 4000), (4001, Y + 3, 4000));
    assert!(h.server.world.is_column_present_at(loaded.0, loaded.2) && !h.server.world.is_column_present_at(far.0, far.2));
    let w = &mut h.server.world;
    for c in [loaded, loaded_row_only, far, far_row_only] {
        w.architect_plaques.insert(c, row.clone());
    }
    w.plan_keep.store_raw(m, blob);
    w.plan_keep.bind_raw(loaded, PlaquePlan { marker: m, generated: false });
    w.plan_keep.bind_raw(far, PlaquePlan { marker: m, generated: false });
    h.tick(8);
    let houses = |h: &TestHost| crate::village_bell_ui::collect_houses_near_bell((7, Y, 7), &h.server.world.architect_plaques, 10_000);
    let listed = |h: &TestHost, c: Cell| houses(h).iter().any(|e| e.plaque_pos == c);
    let w = &h.server.world;
    assert_eq!(w.plan_keep.binding(loaded), None, "a loaded air cell's binding is dropped");
    assert!(!w.architect_plaques.contains_key(&loaded) && !w.architect_plaques.contains_key(&loaded_row_only), "and its rows");
    assert!(!listed(&h, loaded) && !listed(&h, loaded_row_only), "and the Village Bell lists neither");
    assert!(h.server.world.plan_keep.binding(far).is_some(), "an unloaded cell is left alone");
    assert!(h.server.world.architect_plaques.contains_key(&far_row_only) && listed(&h, far_row_only));
    assert_copies(&mut h.server.world, cell, &award, "the real plaque, untouched");
    // The far column loads with air at those cells: they go too.
    h.set_block(far.0, Y, far.2, block::STONE);
    h.tick(8);
    let w = &h.server.world;
    assert_eq!(w.plan_keep.binding(far), None);
    assert!(!w.architect_plaques.contains_key(&far) && !w.architect_plaques.contains_key(&far_row_only));
    assert!(!listed(&h, far) && !listed(&h, far_row_only));
}

/// The role is the one `GameState::fix_keep_role` gives a joined client's world.
#[test]
fn a_joined_clients_world_keeps_nothing() {
    let mut world = World::new();
    world.plan_keep.set_role(KeepRole::Off);
    let (_, plaques) = generate_village(&mut world);
    assert!(!world.architect_plaques.is_empty(), "the village's rows, as before");
    assert!(world.plan_keep.is_empty(), "both maps of its keep are empty");
    assert_eq!(world.plan_keep.bindings().count() + world.plan_keep.bodies().count(), 0);
    assert_eq!(body_for(&mut world, plaques[0]), Err(CopyRefusal::NotKept));
}

/// The lending host and the dedicated server, on real `HostedServer`s. Standalone and `--solo-hosted` are
/// `game_harness_a_plaque_is_bound_on_each_execution` (local GPU).
#[test]
fn a_plaque_is_bound_on_each_execution() {
    let plan = design("Everywhere", 3);
    let award = washed(&plan);
    let floor = |w: &mut World, at: Cell| {
        for x in 0..3 {
            w.set_block(at.0 + x, at.1, at.2, block::STONE);
        }
    };

    // A dedicated server (0 local seats, owns its world).
    let _g = crate::save::WorldsRootGuard::new("plan-keep-dedicated");
    let mut hs = super::push_joiner::start_dedicated("plan-keep-dedicated");
    assert_eq!(hs.server.world.plan_keep.role(), KeepRole::Keeps);
    let at = (6, Y, 6);
    floor(&mut hs.server.world, at);
    hs.server.world.construction_anchors.insert(at, anchor_data(plan.clone(), at));
    for _ in 0..200 {
        hs.tick();
    }
    let cell = plaque_of(&hs.server.world, &plan, at).expect("the dedicated server finished the build");
    assert_copies(&mut hs.server.world, cell, &award, "a dedicated server");

    // A lending host: the build runs in the host's world, inside the lend window.
    let (mut hs, mut host) = super::lent_world::start_lent("plan-keep");
    assert_eq!(host.world.plan_keep.role(), KeepRole::Keeps);
    floor(&mut host.world, at);
    host.world.construction_anchors.insert(at, anchor_data(plan.clone(), at));
    for _ in 0..200 {
        host.lend_tick(&mut hs);
    }
    let cell = plaque_of(&host.world, &plan, at).expect("the lending host finished the build");
    assert_copies(&mut host.world, cell, &award, "a lending host");
}

#[test]
fn a_dedicated_server_started_with_the_flag_keeps_its_world() {
    // The bind half of `a_dedicated_server_started_with_the_flag_binds_and_saves_an_award` (its save leg is
    // S6a step F2): `--no-lend` on a dedicated server, which has one world, keeps.
    let _flag = crate::hosted_server::NoLendForTest::on();
    let _g = crate::save::WorldsRootGuard::new("plan-keep-dedicated-flag");
    let mut hs = super::push_joiner::start_dedicated("plan-keep-dedicated-flag");
    assert_eq!(hs.server.world.plan_keep.role(), KeepRole::Keeps);
    let plan = design("Flagged", 1);
    let at = (6, Y, 6);
    hs.server.world.set_block(at.0, at.1, at.2, block::STONE);
    hs.server.world.construction_anchors.insert(at, anchor_data(plan.clone(), at));
    for _ in 0..100 {
        hs.tick();
    }
    let cell = plaque_of(&hs.server.world, &plan, at).expect("finished");
    assert_copies(&mut hs.server.world, cell, &washed(&plan), "a flagged dedicated server");
}

/// The owning server of a two-world host (`--no-lend`, local seats) sleeps; the rest of
/// `a_two_world_hosts_keep_sleeps` needs a reopen and the plaque window (S6a steps F2, F3).
#[test]
fn an_owning_server_with_local_seats_sleeps() {
    let mut hs = super::joiner_authority::start_open_server("plan-keep-asleep");
    assert!(hs.mirrors_host_plots());
    assert_eq!(hs.server.world.plan_keep.role(), KeepRole::Asleep);
    let plan = design("Asleep", 1);
    let at = (6, Y, 6);
    hs.server.world.construction_anchors.insert(at, anchor_data(plan.clone(), at));
    let cell = plan::complete_build(&mut hs.server.world, at).and_then(|d| d.plaque).expect("a plaque");
    assert!(hs.server.world.architect_plaques.contains_key(&cell), "the row, as before S6a");
    assert!(hs.server.world.plan_keep.is_empty(), "and no binding");
    assert_eq!(body_for(&mut hs.server.world, cell), Err(CopyRefusal::Asleep));
    // Nothing is retired either: the row outlives its block, as before S6a.
    hs.server.world.set_block(cell.0, cell.1, cell.2, block::AIR);
    assert_eq!(crate::plan_keep::sweep(&mut hs.server.world), 0);
    assert!(hs.server.world.architect_plaques.contains_key(&cell));
}

#[test]
fn oak_manors_repeated_cell_ends_as_the_later_block_and_its_copy_keeps_both_entries_in_order() {
    for asset in ["Oak Manor", "Townhouse"] {
        let shipped = crate::plan_registry::PlanRegistry::bundled()
            .entries()
            .iter()
            .map(|e| e.plan.clone())
            .find(|p| p.name.contains(asset))
            .unwrap_or_else(|| panic!("{asset} is bundled"));
        // The repeated cells, each with its entries in stored order.
        let mut seen: std::collections::BTreeMap<(u8, u8, u8), Vec<u16>> = Default::default();
        for c in &shipped.cells {
            seen.entry((c.rx, c.ry, c.rz)).or_default().push(c.block_id);
        }
        let repeated: Vec<_> = seen.into_iter().filter(|(_, ids)| ids.len() > 1).collect();
        assert!(!repeated.is_empty(), "{asset} repeats a cell");
        if asset == "Oak Manor" {
            assert!(repeated.iter().any(|(c, ids)| *c == (0, 3, 0) && ids == &vec![9, 7]), "{asset}: (0, 3, 0) is 9 then 7: {repeated:?}");
        }
        let mut h = host();
        let at = (6, Y, 6);
        let cell = build(&mut h, &shipped, at);
        let copy = body_for(&mut h.server.world, cell).expect("the copy");
        for ((rx, ry, rz), ids) in &repeated {
            let (x, y, z) = (at.0 + i32::from(*rx), at.1 + 1 + i32::from(*ry), at.2 + i32::from(*rz));
            if (x, y, z) != cell {
                assert_eq!(h.get_block(x, y, z), *ids.last().unwrap(), "{asset}: the finished building holds the later block at {:?}", (rx, ry, rz));
            }
            let copied: Vec<u16> = copy.cells.iter().filter(|c| (c.rx, c.ry, c.rz) == (*rx, *ry, *rz)).map(|c| c.block_id).collect();
            assert_eq!(&copied, ids, "{asset}: the copy keeps both entries in order");
        }
    }
}

// ── Wash, through plan_builds ───────────────────────────────────────

#[test]
fn a_build_from_a_washed_three_generation_copy_counts_for_itself_and_each_ancestor_after_a_reopen() {
    let _g = crate::save::WorldsRootGuard::new("plan-keep-wash-counts");
    let mut original = design("Grandchild", 3);
    let own = original.derivation_chain[0].plan_hash;
    original.derivation_chain = vec![link("Grandparent", [1; 32]), link("Parent", [2; 32]), link("Grandchild", own)];
    let copy = washed(&original);
    let mut server = crate::server::GameServer::new(0, "wash-counts".into(), 42);
    server.simulates_block_machines = true;
    let mut h = TestHost::adopt(server);
    build(&mut h, &copy, (6, Y, 6));
    let counts = |t: &crate::plan_builds::PlanBuilds| {
        [own, [1; 32], [2; 32]].map(|k| t.counts(&k))
    };
    let want = [
        crate::plan_builds::PlanCounts { built: 1, built_from: 0 },
        crate::plan_builds::PlanCounts { built: 0, built_from: 1 },
        crate::plan_builds::PlanCounts { built: 0, built_from: 1 },
    ];
    assert_eq!(counts(&h.server.world.plan_builds), want, "for itself and each ancestor");
    h.server.try_save().unwrap();
    let mut back = crate::server::GameServer::new(0, "wash-counts".into(), 42);
    back.initial_load().unwrap();
    assert_eq!(counts(&back.world.plan_builds), want, "after a reopen");
}
