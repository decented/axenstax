//! Tier 3 S3 step C2h (the review of C2g) — what a Plan's stamp and plaque do to the cells they replace:
//! never destroy stored items (one recogniser, shared in spirit with the blast's spill code), return every
//! recoverable face attachment exactly once, settle an exact container match on a resumed build, keep the
//! plaque inside the world, build and spill locked stacks in block-id order, and a resumed build that pays
//! each paid cell once and a free cell never. Every rule is marked "[D] (S3, review of C2g, 2026-11-18)" in
//! the spec (§5.3, §6.2, §11.2).

use super::places::host;
use super::plan_paid_cells::{bag, first_x_outside, locked_stone, prepare_site, start, stone_in};
use crate::block;
use crate::chest::ChestData;
use crate::item::{Item, ItemStack, MaterialId};
use crate::meta::Facing;
use crate::places::state::Cell;
use crate::plan::{self, ConstructionAnchorData, PlanData};
use crate::power::{PowerDeviceData, PowerDeviceKind};
use crate::test_harness::TestHost;
use crate::world::{FaceAttachment, World, WORLD_HEIGHT};

const ANCHOR: Cell = (60, 63, 60);
/// The Plan's first cell, and its centre (where the plaque goes).
const FIRST: Cell = (60, 64, 60);
const CENTRE: Cell = (61, 64, 61);

fn anchor_data(plan: PlanData, anchor: Cell, locked: Vec<ItemStack>) -> ConstructionAnchorData {
    ConstructionAnchorData {
        plan,
        rotations: 0,
        anchor,
        placed_index: 0,
        locked_materials: locked,
        is_creative_build: false,
        pace_divider: 1,
        pace_counter: 0,
        builder_credit: None,
    }
}

/// A 3 x 3 stone Plan with `first` swapped in for its first cell, locked as a Survival start locks it
/// (eight stone and one of `first`), stamped to the end. Returns what the stamps placed, skipped and
/// recovered.
fn stamp(h: &mut TestHost, first: block::BlockId) -> plan::BuildStep {
    let mut design = PlanData::debug_3x3_stone();
    design.cells[0].block_id = first;
    let locked = vec![ItemStack::new_block(block::STONE, 8), ItemStack::new_block(first, 1)];
    h.server.world.construction_anchors.insert(ANCHOR, anchor_data(design, ANCHOR, locked));
    run(h, ANCHOR)
}

fn run(h: &mut TestHost, anchor: Cell) -> plan::BuildStep {
    let mut all = plan::BuildStep::default();
    for _ in 0..12 {
        let step = plan::tick_build_reporting(&mut h.server.world, anchor);
        all.placed.extend(step.placed);
        all.skipped.extend(step.skipped);
        all.recovered.extend(step.recovered);
    }
    all
}

fn coal(n: u8) -> ItemStack {
    ItemStack::new_material(MaterialId::Coal, n)
}

fn count_of(chest: &ChestData, id: block::BlockId) -> u32 {
    chest.slots.iter().flatten().filter(|s| matches!(s.item, Item::Block(b) if b == id)).map(|s| u32::from(s.count)).sum()
}

/// A Steam Generator at `cell` holding two coal in its fuel box.
fn stocked_generator(w: &mut World, cell: Cell) {
    w.set_block(cell.0, cell.1, cell.2, block::STEAM_GENERATOR);
    let mut d = PowerDeviceData::new(PowerDeviceKind::SteamGenerator, Facing::Up);
    assert!(crate::power::try_load_generator_fuel(&mut d, &coal(1)));
    assert!(crate::power::try_load_generator_fuel(&mut d, &coal(1)));
    w.insert_power_device(cell, d);
}

fn fuel_in(w: &World, cell: Cell) -> u8 {
    w.power_device_at(cell).and_then(|d| d.fuel.as_ref()).and_then(|f| f.fuel.as_ref()).map_or(0, |s| s.count)
}

fn stocked_rack(w: &mut World, cell: Cell) {
    w.set_block(cell.0, cell.1, cell.2, block::DRYING_RACK);
    let mut rack = crate::drying_rack::DryingRackData::default();
    rack.slots[0] = crate::drying_rack::RackSlot { species: Some(crate::drying_rack::LogSpecies::Oak), seasoning_ticks: 7 };
    w.drying_racks.insert(cell, rack);
}

fn latent_print(w: &mut World, cell: Cell) {
    w.insert_latent_print(cell, crate::latent_print::LatentPrintData { plan_data: named_design("a printed design") });
}

fn named_design(name: &str) -> PlanData {
    let mut d = PlanData::debug_3x3_stone();
    d.name = name.to_string();
    d
}

/// [D] (S3, review of C3b, 2026-11-18) item 9 (re-based from C2h's pin): the stamp's recogniser means EVERY block
/// that holds a player's items, not "what a blast spills today". The store list: a Steam Generator that holds
/// fuel, a Drying Rack that holds a log, a saved Latent Print, a chest of every tier and a Commons Shelf, a
/// furnace in either lit state, an item frame, a composter, a dispenser and a dropper, a grave, a campfire in
/// either lit state, a vendor with stock. Each is recognised; an empty generator or rack, a lever, a Tip Jar,
/// a hive, a sign and nothing are not.
///
/// The `spills_today` column is a RECORD of what `explosion::spill_block_contents` actually empties (it never
/// decides the list, and the blast is not changed in S3): `cleanup_chest` (like `cleanup_furnace` and
/// `cleanup_grave`) removes whatever block entity is at the cell, so a blast spills only a chest, a Steam
/// Generator's fuel and a Drying Rack (not a block entity) and DELETES what a furnace, a Latent Print, an item
/// frame, a composter, a dispenser or dropper, a grave, a campfire or a vendor holds. A fix to the spill fails
/// the column here and the column is updated with it. "Spilled implies recognised" holds either way.
#[test]
fn the_stamp_predicate_recognises_every_item_holding_store() {
    use crate::chest::ChestTier;
    // (what, how to make it, is it a store, does a blast spill it today)
    type Make = Box<dyn Fn(&mut World, Cell)>;
    let mut fixtures: Vec<(String, Make, bool, bool)> = Vec::new();
    fixtures.push(("a stocked Steam Generator".into(), Box::new(stocked_generator), true, true));
    fixtures.push(("a stocked Drying Rack".into(), Box::new(stocked_rack), true, true));
    fixtures.push(("a saved Latent Print".into(), Box::new(latent_print), true, false));
    for tier in ChestTier::ALL.into_iter().chain([ChestTier::Shelf]) {
        fixtures.push((
            format!("a stocked {tier:?} chest"),
            Box::new(move |w: &mut World, c: Cell| {
                w.set_block(c.0, c.1, c.2, tier.block_id());
                let mut d = ChestData::for_tier(tier);
                d.slots[0] = Some(ItemStack::new_block(block::DIAMOND_BLOCK, 2));
                w.insert_chest(c, d);
            }),
            true,
            true,
        ));
    }
    // [D] (S3, review of C3c, 2026-11-19) item 14: an UNOPENED chest of every tier and the Shelf (the block with no
    // `ChestData` yet, which a mill fills) is a store by its block id alone, and a stocked auction is one by its
    // entity. Each fixture fails the test when its half of the recogniser is removed.
    for tier in ChestTier::ALL.into_iter().chain([ChestTier::Shelf]) {
        fixtures.push((
            format!("an unopened {tier:?} chest (no data yet)"),
            Box::new(move |w: &mut World, c: Cell| w.set_block(c.0, c.1, c.2, tier.block_id())),
            true,
            false,
        ));
    }
    fixtures.push((
        "an auction holding a lot".into(),
        Box::new(|w: &mut World, c: Cell| {
            w.set_block(c.0, c.1, c.2, block::AUCTION_BLOCK);
            let mut d = crate::auction::AuctionData::new(crate::auction::AuctionOwner::LocalPlayer(0));
            d.lot = Some(coal(1));
            w.insert_auction(c, d);
        }),
        true,
        false,
    ));
    for lit in [false, true] {
        fixtures.push((
            format!("a furnace holding an item (lit {lit})"),
            Box::new(move |w: &mut World, c: Cell| {
                w.set_block(c.0, c.1, c.2, if lit { block::FURNACE_LIT } else { block::FURNACE });
                w.insert_furnace(c, crate::furnace::FurnaceData { input: Some(coal(1)), ..Default::default() });
            }),
            true,
            false,
        ));
    }
    fixtures.push((
        "an item frame holding an item".into(),
        Box::new(|w: &mut World, c: Cell| {
            w.set_block(c.0, c.1, c.2, block::ITEM_FRAME);
            w.insert_item_frame(c, crate::item_frame::ItemFrameData { item: Some(coal(1)), rotation: 0 });
        }),
        true,
        false,
    ));
    fixtures.push((
        "a composter holding an item".into(),
        Box::new(|w: &mut World, c: Cell| {
            w.set_block(c.0, c.1, c.2, block::COMPOSTER);
            w.insert_composter(c, crate::workstation::WorkstationState { input: Some(coal(1)), ..Default::default() });
        }),
        true,
        false,
    ));
    for (what, id) in [("a dispenser", block::DISPENSER), ("a dropper", block::DROPPER)] {
        fixtures.push((
            format!("{what} holding an item"),
            Box::new(move |w: &mut World, c: Cell| {
                w.set_block(c.0, c.1, c.2, id);
                let mut d = crate::dispenser::DispenserData::new();
                d.chest.slots[0] = Some(coal(1));
                w.insert_dispenser(c, d);
            }),
            true,
            false,
        ));
    }
    fixtures.push((
        "a grave holding an item".into(),
        Box::new(|w: &mut World, c: Cell| {
            w.set_block(c.0, c.1, c.2, block::GRAVE);
            w.insert_grave(c, crate::grave::GraveData::from_snapshot(vec![Some(coal(2))], 0));
        }),
        true,
        false,
    ));
    for lit in [false, true] {
        fixtures.push((
            format!("a campfire (lit {lit})"),
            Box::new(move |w: &mut World, c: Cell| {
                w.set_block(c.0, c.1, c.2, if lit { block::CAMPFIRE } else { block::CAMPFIRE_UNLIT });
                let mut d = crate::campfire::CampfireData::default();
                d.slots[0].item = Some(MaterialId::Coal);
                w.insert_campfire(c, d);
            }),
            true,
            false,
        ));
    }
    fixtures.push((
        "a vendor with stock".into(),
        Box::new(|w: &mut World, c: Cell| {
            w.set_block(c.0, c.1, c.2, block::VENDOR_BLOCK);
            w.insert_vendor(c, crate::vendor::VendorData { slot: Some(coal(1)), ..Default::default() });
        }),
        true,
        false,
    ));
    let not_stores: [(&str, fn(&mut World, Cell)); 7] = [
        ("an empty Steam Generator", |w, c| w.insert_power_device(c, PowerDeviceData::new(PowerDeviceKind::SteamGenerator, Facing::Up))),
        ("an empty Drying Rack", |w, c| {
            w.drying_racks.insert(c, crate::drying_rack::DryingRackData::default());
        }),
        ("a lever", |w, c| w.insert_power_device(c, PowerDeviceData::new(PowerDeviceKind::Lever, Facing::Up))),
        ("a Tip Jar", |w, c| w.insert_tip_jar(c, crate::tip_jar::TipJarData::default())),
        ("a hive", |w, c| w.insert_hive(c, crate::bee_hive::HiveData::default())),
        ("a sign", |w, c| w.insert_sign(c, crate::sign::SignData::default())),
        ("nothing", |_, _| {}),
    ];
    for (what, make) in not_stores {
        fixtures.push((what.into(), Box::new(make), false, false));
    }
    for (what, make, stocked, spills_today) in fixtures {
        let mut w = World::new();
        let cell = (5, 70, 5);
        make(&mut w, cell);
        let here = w.get_block(cell.0, cell.1, cell.2);
        let recognised = crate::places::protect::holds_stored_items(&w, cell, here);
        let (spilled, _) = crate::explosion::spill_block_contents(&mut w, cell);
        assert_eq!(recognised, stocked, "{what}: the stamp's recogniser");
        assert_eq!(!spilled.is_empty(), spills_today, "{what}: what the blast spills today ({spilled:?})");
        assert!(!spills_today || recognised, "{what}: the blast spills it but the stamp's recogniser misses it");
    }
}

/// [D] (S3, review of C3b, 2026-11-18) item 9: a stocked furnace (unlit and lit) and a grave on a Plan's path
/// keep their contents through the stamp (skipped at no cost) and through the plaque (which steps past them).
#[test]
fn a_stocked_furnace_and_grave_survive_a_stamp_and_the_plaque() {
    type Store = (&'static str, fn(&mut World, Cell), fn(&World, Cell) -> bool);
    fn furnace(lit: bool, w: &mut World, c: Cell) {
        w.set_block(c.0, c.1, c.2, if lit { block::FURNACE_LIT } else { block::FURNACE });
        w.insert_furnace(c, crate::furnace::FurnaceData { input: Some(coal(3)), ..Default::default() });
    }
    let stores: [Store; 3] = [
        ("a stocked furnace", |w, c| furnace(false, w, c), |w, c| w.furnace_at(c).and_then(|f| f.input.as_ref()).map(|s| s.count) == Some(3)),
        ("a stocked lit furnace", |w, c| furnace(true, w, c), |w, c| w.furnace_at(c).and_then(|f| f.input.as_ref()).map(|s| s.count) == Some(3)),
        (
            "a grave",
            |w, c| {
                w.set_block(c.0, c.1, c.2, block::GRAVE);
                w.insert_grave(c, crate::grave::GraveData::from_snapshot(vec![Some(coal(2))], 0));
            },
            |w, c| w.grave_at(c).is_some_and(|g| g.remaining().iter().map(|s| u32::from(s.count)).sum::<u32>() == 2),
        ),
    ];
    for (what, make, intact) in stores {
        let mut h = host(0);
        make(&mut h.server.world, FIRST);
        let here = h.get_block(FIRST.0, FIRST.1, FIRST.2);
        let step = stamp(&mut h, block::STONE);
        assert!(!step.placed.iter().any(|&(x, y, z, _)| (x, y, z) == FIRST), "{what}: nothing is written over it");
        assert_eq!(step.skipped, vec![block::STONE], "{what}: skipped at no cost");
        assert_eq!(h.get_block(FIRST.0, FIRST.1, FIRST.2), here, "{what}: the block stands");
        assert!(intact(&h.server.world, FIRST), "{what}: what it holds is intact after the stamp");
        let mut h = host(0);
        stamp(&mut h, block::STONE);
        make(&mut h.server.world, CENTRE);
        let done = plan::complete_build(&mut h.server.world, ANCHOR).expect("completed");
        assert_eq!(done.plaque, Some((61, 65, 61)), "{what}: the plaque steps past it to the next cell up");
        assert!(intact(&h.server.world, CENTRE), "{what}: what it holds is intact after the plaque");
    }
}

/// [D] (S3, review of C2g, 2026-11-18) item 1: a stocked Steam Generator, a stocked Drying Rack and a saved
/// Latent Print on a Plan's path keep what they hold through the stamp (skipped at no cost) and through the
/// plaque (which steps past them to the next cell up).
#[test]
fn a_stocked_generator_rack_and_print_survive_a_stamp_and_the_plaque() {
    type Store = (&'static str, fn(&mut World, Cell), fn(&World, Cell) -> bool);
    let stores: [Store; 3] = [
        ("a stocked Steam Generator", stocked_generator, |w, c| fuel_in(w, c) == 2),
        ("a stocked Drying Rack", stocked_rack, |w, c| w.drying_racks.get(&c).is_some_and(|r| r.occupied_slots() == 1)),
        ("a saved Latent Print", latent_print, |w, c| w.latent_print_at(c).is_some_and(|p| p.plan_data.name == "a printed design")),
    ];
    for (what, make, intact) in stores {
        // The stamp.
        let mut h = host(0);
        make(&mut h.server.world, FIRST);
        let here = h.get_block(FIRST.0, FIRST.1, FIRST.2);
        let step = stamp(&mut h, block::STONE);
        assert!(!step.placed.iter().any(|&(x, y, z, _)| (x, y, z) == FIRST), "{what}: nothing is written over it");
        assert_eq!(step.skipped, vec![block::STONE], "{what}: skipped at no cost");
        assert_eq!(h.get_block(FIRST.0, FIRST.1, FIRST.2), here, "{what}: the block stands");
        assert!(intact(&h.server.world, FIRST), "{what}: what it holds is intact after the stamp");
        // The plaque.
        let mut h = host(0);
        stamp(&mut h, block::STONE);
        make(&mut h.server.world, CENTRE);
        let done = plan::complete_build(&mut h.server.world, ANCHOR).expect("completed");
        assert_eq!(done.plaque, Some((61, 65, 61)), "{what}: the plaque steps past it to the next cell up");
        assert!(intact(&h.server.world, CENTRE), "{what}: what it holds is intact after the plaque");
    }
}

/// [D] (S3, review of C2g, 2026-11-18) item 2: a stamp or the plaque that replaces a block hands back every
/// recoverable face attachment exactly once: a captured Plan laid on the cell comes back as the item with its
/// design, a wallpaper as its block. Through the build's step, the spill and the world.
#[test]
fn a_stamp_and_the_plaque_hand_back_every_recoverable_attachment_exactly_once() {
    let design = named_design("a captured design");
    let plans_in = |ecs: &mut hecs::World| -> Vec<PlanData> {
        ecs.query::<&crate::entity::ItemEntity>()
            .iter()
            .filter_map(|(_, it)| match &it.stack.item {
                Item::Plan(p) => Some((**p).clone()),
                _ => None,
            })
            .collect()
    };
    let items_in = |ecs: &mut hecs::World| ecs.query::<&crate::entity::ItemEntity>().iter().count();

    // [D] (S3, review of C3c, 2026-11-19) item 14: the exact items, counts and cleared faces of all three
    // kinds of attachment (a captured Plan, a wallpaper, a laid blank sheet), in face order, once each.
    let recovered_of = |recovered: &[(Cell, ItemStack)]| -> Vec<(Cell, Item, u8)> {
        recovered.iter().map(|(cell, stack)| (*cell, stack.item.clone(), stack.count)).collect()
    };
    let no_face_left = |w: &World, cell: Cell| (0..6).all(|f| w.face_attachment_at(cell, f).is_none());

    // An ordinary stamp.
    let mut h = host(0);
    h.server.world.set_face_attachment(FIRST, 0, FaceAttachment::Blueprint(Box::new(design.clone())));
    h.server.world.set_face_attachment(FIRST, 1, FaceAttachment::Wallpaper(block::WALLPAPER_GREEN));
    h.server.world.set_face_attachment(FIRST, 2, FaceAttachment::BlueprintBlank);
    let step = stamp(&mut h, block::STONE);
    assert_eq!(
        recovered_of(&step.recovered),
        vec![
            (FIRST, Item::Plan(Box::new(design.clone())), 1),
            (FIRST, Item::Block(block::WALLPAPER_GREEN), 1),
            (FIRST, Item::Block(block::BLUEPRINT_PAPER), 1),
        ],
        "the captured Plan with its design, the wallpaper block and the blank sheet, once each, at the cell they came off"
    );
    let mut ecs = hecs::World::new();
    plan::spill_recovered(&mut ecs, step.recovered);
    assert_eq!(plans_in(&mut ecs), vec![design.clone()], "the captured Plan is a real item, once, with its design");
    assert_eq!(items_in(&mut ecs), 3, "and the wallpaper and the blank sheet are the other two items");
    assert!(no_face_left(&h.server.world, FIRST), "every face of the cell is clear");

    // The plaque, over the cell above a chest it stepped past (the reviewer's case).
    let mut h = host(0);
    let step = stamp(&mut h, block::STONE);
    assert!(step.recovered.is_empty(), "no attachments, nothing recovered");
    let mut chest = ChestData::new();
    chest.slots[0] = Some(ItemStack::new_block(block::DIAMOND_BLOCK, 4));
    h.set_block(CENTRE.0, CENTRE.1, CENTRE.2, block::CHEST);
    h.server.world.insert_chest(CENTRE, chest);
    h.set_block(61, 65, 61, block::STONE);
    h.server.world.set_face_attachment((61, 65, 61), 5, FaceAttachment::Blueprint(Box::new(design.clone())));
    h.server.world.set_face_attachment((61, 65, 61), 3, FaceAttachment::Wallpaper(block::WALLPAPER_GREEN));
    h.server.world.set_face_attachment((61, 65, 61), 0, FaceAttachment::BlueprintBlank);
    let done = plan::complete_build(&mut h.server.world, ANCHOR).expect("completed");
    assert_eq!(done.plaque, Some((61, 65, 61)), "the plaque went over the solid block above the chest");
    assert_eq!(
        recovered_of(&done.recovered),
        vec![
            ((61, 65, 61), Item::Block(block::BLUEPRINT_PAPER), 1),
            ((61, 65, 61), Item::Block(block::WALLPAPER_GREEN), 1),
            ((61, 65, 61), Item::Plan(Box::new(design.clone())), 1),
        ],
        "the blank sheet (top), the wallpaper (south) and the laid Plan (west) in face order, once each"
    );
    assert!(no_face_left(&h.server.world, (61, 65, 61)), "every face of the plaque's cell is clear");
    let mut ecs = hecs::World::new();
    plan::spill_recovered(&mut ecs, done.recovered);
    assert_eq!(plans_in(&mut ecs), vec![design], "the laid Plan came back once, with its design");
    assert_eq!(items_in(&mut ecs), 3, "three items in all");
    assert_eq!(count_of(h.chest_at(61, 64, 61).expect("the chest"), block::DIAMOND_BLOCK), 4);
}

/// [D] (S3, review of C2g, 2026-11-18) item 2, through the real machine phase (`sim_machines::tick_construction`,
/// the generic sweep every authority runs): a Plan with no commission credit, a laid captured Plan on a cell the
/// stamp replaces and another on the cell above a chest the plaque steps to. Run to completion, each comes back
/// exactly once as a ground item with its design (ground items plus anything a body picked up). A commission
/// (`builder.rs`) spills through the same two calls but is not driven here: it needs a villager and a commissioner.
#[test]
fn the_machine_phase_spills_a_laid_plan_from_a_stamp_and_from_the_plaque_exactly_once() {
    let mut h = host(0);
    h.server.simulates_block_machines = true;
    let mut chest = ChestData::new();
    chest.slots[0] = Some(ItemStack::new_block(block::DIAMOND_BLOCK, 2));
    h.set_block(CENTRE.0, CENTRE.1, CENTRE.2, block::CHEST);
    h.server.world.insert_chest(CENTRE, chest);
    h.set_block(61, 65, 61, block::STONE);
    h.server.world.set_face_attachment(FIRST, 0, FaceAttachment::Blueprint(Box::new(named_design("laid under a stamp"))));
    h.server.world.set_face_attachment((61, 65, 61), 5, FaceAttachment::Blueprint(Box::new(named_design("laid under the plaque"))));
    let locked = vec![ItemStack::new_block(block::STONE, 9)];
    h.server.world.construction_anchors.insert(ANCHOR, anchor_data(PlanData::debug_3x3_stone(), ANCHOR, locked));
    h.tick(80);
    assert!(!h.server.world.construction_anchors.contains_key(&ANCHOR), "the build ran to completion");
    assert_eq!(h.get_block(61, 65, 61), block::ARCHITECT_PLAQUE, "the plaque stepped past the chest");
    let mut names: Vec<String> = h
        .server
        .ecs
        .query::<&crate::entity::ItemEntity>()
        .iter()
        .filter_map(|(_, it)| match &it.stack.item {
            Item::Plan(p) => Some(p.name.clone()),
            _ => None,
        })
        .collect();
    for slot in &h.server.players {
        names.extend((0..36).filter_map(|i| slot.inventory.slot(i)).filter_map(|st| match &st.item {
            Item::Plan(p) => Some(p.name.clone()),
            _ => None,
        }));
    }
    names.sort();
    assert_eq!(names, vec!["laid under a stamp".to_string(), "laid under the plaque".to_string()], "each laid Plan came back once");
}

/// [D] (S3, review of C2g, 2026-11-18) item 3: a resumed Plan settles a cell that already holds exactly the
/// container it would stamp BEFORE the container guard: its locked material is consumed, nothing is written,
/// the contents are untouched, and completion hands back no second chest. A different container is still
/// skipped (and its item returned); a plain block that already matches is settled too (C3c, below).
#[test]
fn a_resumed_plan_settles_an_exact_container_match_and_refunds_nothing() {
    let has = |done: &plan::CompletedBuild, id: block::BlockId| {
        done.leftovers.iter().any(|s| matches!(s.item, Item::Block(b) if b == id))
    };
    // A chest stood where the Plan's chest is: the interrupted save left its chunk, not the anchor's progress.
    let mut h = host(0);
    let mut c = ChestData::new();
    c.slots[0] = Some(ItemStack::new_block(block::DIAMOND_BLOCK, 3));
    h.set_block(FIRST.0, FIRST.1, FIRST.2, block::CHEST);
    h.server.world.insert_chest(FIRST, c);
    let step = stamp(&mut h, block::CHEST);
    assert!(!step.placed.iter().any(|&(x, y, z, _)| (x, y, z) == FIRST), "nothing is written over it");
    assert!(step.skipped.is_empty(), "settled, not skipped: {:?}", step.skipped);
    assert_eq!(count_of(h.chest_at(60, 64, 60).expect("its data"), block::DIAMOND_BLOCK), 3, "its contents are untouched");
    let done = plan::complete_build(&mut h.server.world, ANCHOR).expect("completed");
    assert!(!has(&done, block::CHEST), "no second chest comes back: {:?}", done.leftovers);
    assert!(!has(&done, block::STONE), "and every stone was used: {:?}", done.leftovers);

    // A different container is skipped, as before, and its item is returned.
    let mut h = host(0);
    h.server.world.insert_furnace(FIRST, crate::furnace::FurnaceData::default());
    let step = stamp(&mut h, block::CHEST);
    assert_eq!(step.skipped, vec![block::CHEST], "a furnace is not a chest");
    let done = plan::complete_build(&mut h.server.world, ANCHOR).expect("completed");
    assert!(has(&done, block::CHEST), "its chest comes back: {:?}", done.leftovers);

    // A plain block that matches is settled too, by its own bit [D] (S3, review of C3b, 2026-11-18): it is not
    // written again (a re-stamp would pay again on a resumed build), and its locked unit is used, not refunded.
    let mut h = host(0);
    h.set_block(FIRST.0, FIRST.1, FIRST.2, block::STONE);
    let step = stamp(&mut h, block::STONE);
    assert!(!step.placed.iter().any(|&(x, y, z, _)| (x, y, z) == FIRST), "a plain match is not written again");
    assert!(step.skipped.is_empty(), "and not skipped: {:?}", step.skipped);
    let done = plan::complete_build(&mut h.server.world, ANCHOR).expect("completed");
    assert!(!has(&done, block::STONE), "its stone was used, not refunded: {:?}", done.leftovers);
}

/// [D] (S3, review of C2g, 2026-11-18) item 5: the plaque's candidates are legal heights. A chest at the
/// top of the world leaves no cell, so there is no plaque: nothing is recorded, written or broadcast.
#[test]
fn the_plaque_stays_inside_the_world() {
    let top = WORLD_HEIGHT - 1;
    for (anchor_y, chest_y, want) in [(top - 1, top, None), (top - 2, top - 1, Some((61, top, 61)))] {
        let mut h = host(0);
        let anchor = (60, anchor_y, 60);
        h.server.world.construction_anchors.insert(anchor, anchor_data(PlanData::debug_3x3_stone(), anchor, Vec::new()));
        let mut c = ChestData::new();
        c.slots[0] = Some(ItemStack::new_block(block::DIAMOND_BLOCK, 1));
        h.set_block(61, chest_y, 61, block::CHEST);
        h.server.world.insert_chest((61, chest_y, 61), c);
        let done = plan::complete_build(&mut h.server.world, anchor).expect("completed");
        assert_eq!(done.plaque, want, "chest at {chest_y}");
        assert_eq!(h.server.world.architect_plaques.len(), usize::from(want.is_some()), "chest at {chest_y}: the plaque record");
        assert_eq!(h.get_block(61, WORLD_HEIGHT, 61), block::AIR, "nothing is written above the world");
        assert_eq!(h.get_block(61, chest_y, 61), block::CHEST, "the chest stands");
    }
}

/// [D] (S3, review of C2g, 2026-11-18) item 6: the locked stacks are built in block-id order whatever the
/// material map's order, and a refund spills in block-id order whatever order the stacks are handed in.
#[test]
fn locked_stacks_are_built_and_spilled_in_block_id_order() {
    // The production lock, fed 32 fresh maps (each hashes with its own seed, so iteration orders differ).
    for round in 0..32 {
        let mut counts = ahash::AHashMap::new();
        let ids = if round % 2 == 0 { [block::STONE, block::DIRT, block::OAK_PLANKS, block::GLASS] } else { [block::GLASS, block::OAK_PLANKS, block::DIRT, block::STONE] };
        for id in ids {
            counts.insert(id, 2u32);
        }
        let mut inv = crate::inventory::Inventory::new();
        for id in ids {
            let _ = inv.add_item(ItemStack::new_block(id, 5));
        }
        let locked = plan::lock_materials_for_mode("survival", &counts, &mut inv).expect("enough");
        let blocks: Vec<_> = locked.iter().map(|s| match s.item { Item::Block(b) => b, _ => 0 }).collect();
        let mut sorted = blocks.clone();
        sorted.sort_unstable();
        assert_eq!(blocks, sorted, "round {round}: locked in block-id order");
    }
    // The production spill, fed both orders: every material gets the same throw.
    let throws = |stacks: Vec<ItemStack>| {
        let mut ecs = hecs::World::new();
        plan::spill_leftovers(&mut ecs, (0, 60, 0), stacks);
        let mut out: Vec<(u32, u32, u32)> = ecs
            .query::<(&crate::entity::ItemEntity, &crate::entity::Velocity)>()
            .iter()
            .map(|(_, (it, v))| (match it.stack.item { Item::Block(b) => u32::from(b), _ => 0 }, v.0.x.to_bits(), v.0.z.to_bits()))
            .collect();
        out.sort_unstable();
        out
    };
    let a = ItemStack::new_block(block::DIRT, 3);
    let b = ItemStack::new_block(block::STONE, 4);
    assert_eq!(throws(vec![a.clone(), b.clone()]), throws(vec![b, a]), "the order stacks are handed in decides nothing");
}

/// [D] (S3, review of C2g, 2026-11-18) item 9: a Survival Plan with free and paid cells, a save cut after
/// some cells were stamped (the chunks hold them, `world.dat` holds the anchor from the start), then the
/// replay. The player's materials are taken once in total (at the start), a free cell takes nothing on the
/// replay, and no refund duplicates a unit.
#[test]
fn a_plan_build_resumed_after_an_interrupted_save_pays_nothing_twice() {
    let mut h = super::free_provenance::free_world();
    let edge = first_x_outside(&h);
    // Three cells outside the Place are paid; the six inside are free.
    let anchor = prepare_site(&mut h, edge - 2);
    let mut inv = bag(5);
    start(&mut h, anchor, &mut inv).expect("the start locks the three paid cells");
    assert_eq!((stone_in(&inv), locked_stone(&h, anchor)), (2, 3), "three were taken, once, at the start");
    let at_start = h.server.world.construction_anchors[&anchor].clone();

    // The save-cut: the chunks keep eight stamped cells (stamp order is rx-major: the six free cells inside the Place
    // and two of the three paid ones), `world.dat` keeps the anchor as it was at the start.
    for _ in 0..4 {
        plan::tick_build_reporting(&mut h.server.world, anchor);
    }
    let stamped_before_cut = (0..3).flat_map(|dx| (0..3).map(move |dz| (anchor.0 + dx, anchor.1 + 1, anchor.2 + dz))).filter(|c| h.get_block(c.0, c.1, c.2) == block::STONE).count();
    assert_eq!(stamped_before_cut, 8, "eight cells were stamped before the cut");
    let free_before_cut = (0..3).flat_map(|dx| (0..3).map(move |dz| (anchor.0 + dx, anchor.1 + 1, anchor.2 + dz))).filter(|c| h.server.world.is_free_cell(c.0, c.1, c.2)).count();
    assert_eq!((free_before_cut, locked_stone(&h, anchor)), (6, 1), "six free cells took nothing and two paid ones took two of the three locked");
    h.server.world.construction_anchors.insert(anchor, at_start);

    // The replay [D] (S3, review of C3b, 2026-11-18): a cell that already holds its block is settled by the block's
    // own free bit (a free one takes nothing, a paid one takes a locked unit), and a cell not yet stamped
    // takes a unit only if it is paid. Over the whole replay the three paid cells are paid for exactly once.
    // Tightened in C3r (the review of C3c, its table row 2): the first two cells in stamp order are free matches
    // inside the Place, so right after them the lock is still the three it was; and after the replay every
    // destination holds its stone with the bit its place gives it (the six inside free, the three outside paid).
    plan::tick_build_reporting(&mut h.server.world, anchor);
    assert_eq!(locked_stone(&h, anchor), 3, "the first two cells were free matches and consumed nothing");
    let mut took = 0;
    while !plan::build_is_complete(&h.server.world, anchor) {
        let before = locked_stone(&h, anchor);
        plan::tick_build_reporting(&mut h.server.world, anchor);
        took += before - locked_stone(&h, anchor);
    }
    assert_eq!(took, 3, "the three paid cells are paid for once more from the locked units, no more");
    for dx in 0..3 {
        for dz in 0..3 {
            let c = (anchor.0 + dx, anchor.1 + 1, anchor.2 + dz);
            let got = (h.get_block(c.0, c.1, c.2), h.server.world.is_free_cell(c.0, c.1, c.2));
            assert_eq!(got, (block::STONE, dx < 2), "the destination {c:?} after the replay");
        }
    }
    let done = plan::complete_build(&mut h.server.world, anchor).expect("completed");
    assert!(done.leftovers.is_empty(), "no unit is refunded twice (all three were used): {:?}", done.leftovers);
    assert_eq!(stone_in(&inv), 2, "the bag was charged once, at the start");
    // The plaque replaces the Plan's centre cell, which is inside the Place, and is written PAID whatever the
    // build cost ([D] review of C3c, 2026-11-19): five of the six cells inside the Place stay free, the plaque's
    // cell is paid, and the three outside were not free.
    let free_count = (0..3).flat_map(|dx| (0..3).map(move |dz| (anchor.0 + dx, anchor.1 + 1, anchor.2 + dz))).filter(|c| h.server.world.is_free_cell(c.0, c.1, c.2)).count();
    assert_eq!(free_count, 5, "five cells inside the Place are free; the plaque over the centre one is paid, and the three outside were not");
}
