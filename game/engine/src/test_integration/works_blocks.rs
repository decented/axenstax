//! Tier 3 S9-1 — the Great Works blocks (389 to 392): the cell-keyed three hold against blasts, pistons and
//! fire; the Work Plaque and the Ribbon are never items on any path; a dispenser tosses the two craftable ones
//! and places neither. Spec W §3, the S9 plan's S9-1.

use crate::block::{self, BlockId};
use crate::explosion::{resolve_blast, BLAST_RADIUS, KEG_BLAST_POWER};
use crate::fire::FireSystem;
use crate::item::{Item, ItemStack};
use crate::plan::{CapturedCell, ConstructionAnchorData, PlanData};
use crate::world::World;

const KEYED: [BlockId; 3] = [block::WORK_STONE, block::WORK_KEYSTONE, block::WORK_PLAQUE];

/// The Foundation Stone, a Keystone and the Work Plaque are keyed by their cell (`works::is_work_keyed`, read by
/// `places::protect::is_cell_keyed`): a keg beside one clears the dirt and leaves it, a piston column stops at
/// it, and fire neither lights it nor spreads into it. The Ribbon is not keyed: a keg takes it.
#[test]
fn every_keystone_is_cell_keyed_blast_proof_unpushable_and_never_lit() {
    for keyed in KEYED {
        assert!(crate::places::protect::is_cell_keyed(keyed), "block {keyed} is keyed by its cell");
        let mut h = super::places::host(2);
        let cell = (40, 64, 40);
        let w = &mut h.server.world;
        w.set_block(cell.0, cell.1, cell.2, keyed);
        w.set_block(41, 64, 40, block::DIRT);
        w.set_block(39, 64, 40, block::BLASTING_KEG);
        let out = resolve_blast(w, (39, 64, 40), BLAST_RADIUS, KEG_BLAST_POWER, None);
        assert!(out.destroyed.iter().any(|(p, _)| *p == (41, 64, 40)), "the control: the blast clears the dirt");
        assert_eq!(w.get_block(40, 64, 40), keyed, "block {keyed} is blast-proof");
        assert!(crate::explosion::blast_resistance(keyed).is_infinite());
        w.set_block(36, 64, 40, block::PISTON);
        w.set_meta((36, 64, 40), 5); // facing +X
        for x in 37..=39 {
            w.set_block(x, 64, 40, block::STONE);
        }
        assert!(crate::piston::extend(w, (36, 64, 40), 5).is_empty(), "blocked by block {keyed}");
        assert_eq!(w.get_block(40, 64, 40), keyed);
        assert!(!crate::piston::is_pushable(keyed));
        let mut fire = FireSystem::new();
        assert!(!fire.ignite(w, 40, 64, 40, 0, None), "block {keyed} is never lit");
        for (x, z) in [(40, 41), (41, 40), (40, 39)] {
            w.set_block(x, 64, z, block::OAK_PLANKS);
        }
        assert!(fire.ignite(w, 41, 65, 40, 0, None));
        for t in 1..400 {
            fire.tick(w, t, false, true);
            assert_eq!(w.get_block(40, 64, 40), keyed, "spread never takes block {keyed} (tick {t})");
        }
        assert!(!block::flammable(keyed));
    }
    // The veto is the keyed rule, not the families: a keyed block that a family WOULD burn stays unlit.
    for keyed in KEYED {
        block::TEST_FLAMMABLE.with(|c| c.set(Some(keyed)));
        let burns = block::flammable(keyed);
        block::TEST_FLAMMABLE.with(|c| c.set(None));
        assert!(!burns, "block {keyed}: the keyed veto holds even inside a burning family");
    }
    // The control: a Ribbon is a hanging, not keyed; a keg beside it takes it.
    assert!(!crate::places::protect::is_cell_keyed(block::RIBBON));
    let mut h = super::places::host(2);
    let w = &mut h.server.world;
    w.set_block(40, 64, 40, block::RIBBON);
    w.set_block(39, 64, 40, block::BLASTING_KEG);
    resolve_blast(w, (39, 64, 40), BLAST_RADIUS, KEG_BLAST_POWER, None);
    assert_eq!(w.get_block(40, 64, 40), block::AIR, "a Ribbon is not blast-proof");
}

fn lay_tile(w: &mut World, x: i32, y: i32, z: i32) {
    w.set_block(x, y, z, block::DIRT);
    w.set_face_attachment((x, y, z), crate::mesh::Face::Top.index(), crate::world::FaceAttachment::BlueprintBlank);
}

fn creative_anchor(plan: PlanData, at: (i32, i32, i32)) -> ConstructionAnchorData {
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

/// A Work Plaque and a Ribbon are never items (`works::never_an_item`), on every path that makes or carries one:
/// a break's drop, `/give` by every name and by number, the Creative palette, pick-block, a Plan capture (AIR),
/// a Plan stamp (skipped, at no cost) and a `/we` copy and paste (AIR).
#[test]
fn no_item_path_yields_a_ribbon_or_a_work_plaque() {
    let reg = block::BlockRegistry::new();
    let is_never = |item: &Item| matches!(item, Item::Block(b) if crate::works::never_an_item(*b));
    for id in crate::works::NEVER_AN_ITEM {
        // Drop tables: the plain and the seeded drop, and a hand break's yield with a pickaxe.
        assert_eq!(reg.mine_drop(id).count, 0, "{id}: the drop table gives nothing");
        for seed in 0..8 {
            assert_eq!(reg.mine_drop_with_seed(id, seed).count, 0, "{id}: no seeded drop");
        }
        let mut w = World::new();
        w.set_block(5, 64, 5, id);
        let pick = crate::crafting::Tool::new(crate::crafting::ToolType::Pickaxe, crate::crafting::ToolMaterial::Iron);
        let y = crate::break_drops::break_yield(&w, &reg, id, (5, 64, 5), Some(&pick), 7, &crate::break_drops::PopKeys { secret: &[0; 32], world_seed: 0, epoch: 0 }, false);
        assert!(y.drops.is_empty(), "{id}: a break yields nothing");
        // `/give` by display name, registry name, short name and number.
        let registry_name = reg.get(id).name;
        let shown = Item::Block(id).name(&reg);
        let short = registry_name.rsplit_once(':').unwrap().1;
        for typed in [registry_name, shown.as_str(), short, &id.to_string()] {
            assert!(crate::commands::builtins::give::resolve_item(typed, 1).is_err(), "{id}: /give {typed} is refused");
        }
        // The Creative palette and pick-block.
        assert!(crate::pick_block::pick_item_for(id).is_none(), "{id}: pick-block picks nothing");
        assert!(crate::pick_block::picks_nothing_reason(id).is_some());
        // A Plan stamp asks the one claim predicate and skips it, at no cost.
        assert!(crate::commons::placement_refused(&w, id, 5, 5), "{id}: a stamp skips it");
    }
    assert!(
        !crate::inventory_explorer::enumerate_all_items(&reg).iter().any(|e| is_never(&e.item)),
        "the Creative palette lists neither"
    );
    // No recipe card makes either.
    assert!(!crate::crafting_catalogue::all_cards().iter().any(|c| is_never(&c.output.item)), "no recipe makes either");

    // Plan capture: a wall with a Ribbon and a Work Plaque in it is captured with both as AIR (left out).
    let mut w = World::new();
    for x in 0..3 {
        lay_tile(&mut w, x, 70, 0);
    }
    w.set_block(0, 71, 0, block::STONE);
    w.set_block(1, 71, 0, block::WORK_PLAQUE);
    w.set_block(2, 71, 0, block::STONE);
    w.set_block(1, 72, 0, block::RIBBON);
    w.set_block(0, 72, 0, block::STONE);
    w.set_block(0, 73, 0, block::STONE);
    let c = crate::plan::capture(&w, (0, 70, 0), "creative").expect("capture");
    assert!(c.data.cells.iter().all(|cell| !crate::works::never_an_item(cell.block_id)), "captured as AIR");
    assert_eq!(c.data.cells.len(), 4, "the four stones, and nothing for the plaque or the ribbon");

    // Plan stamp: a Plan that holds them (an old or hand-made file) stamps the rest and leaves their cells AIR;
    // its quote counts neither.
    let mut plan = PlanData::debug_3x3_stone();
    plan.height = 2;
    plan.cells.push(CapturedCell { rx: 0, ry: 1, rz: 0, block_id: block::WORK_PLAQUE });
    plan.cells.push(CapturedCell { rx: 2, ry: 1, rz: 2, block_id: block::RIBBON });
    let quote = crate::places::hooks::paid_cells(&World::new(), &plan, (10, 64, 10), 0);
    assert_eq!(quote.get(&block::STONE), Some(&9), "the stones are quoted");
    assert!(crate::works::NEVER_AN_ITEM.iter().all(|b| !quote.contains_key(b)), "the quote counts neither");
    let mut w = World::new();
    let at = (10, 64, 10);
    w.construction_anchors.insert(at, creative_anchor(plan, at));
    for _ in 0..40 {
        crate::plan::tick_build(&mut w, at);
        if crate::plan::build_is_complete(&w, at) {
            break;
        }
    }
    let mut seen = Vec::new();
    for x in 9..=14 {
        for y in 63..=68 {
            for z in 9..=14 {
                seen.push(w.get_block(x, y, z));
            }
        }
    }
    assert_eq!(seen.iter().filter(|&&b| b == block::STONE).count(), 9, "the stones stand");
    assert!(seen.iter().all(|b| !crate::works::never_an_item(*b)), "neither was stamped");

    // `/we` copy and paste: both come out as AIR, and the paste never makes a second one.
    let mut w = World::new();
    w.set_block(0, 64, 0, block::WORK_PLAQUE);
    w.set_block(1, 64, 0, block::RIBBON);
    w.set_block(2, 64, 0, block::STONE);
    let clip = crate::worldedit::region_copy(&w, [0, 64, 0], [2, 64, 0]);
    assert_eq!(clip.blocks, vec![block::AIR, block::AIR, block::STONE], "copied as AIR");
    let raw = crate::worldedit::Clipboard { dims: [2, 1, 1], blocks: vec![block::WORK_PLAQUE, block::RIBBON] };
    let mut changed = Vec::new();
    crate::worldedit::clipboard_paste(&mut w, &raw, [0, 70, 0], &mut changed);
    assert_eq!((w.get_block(0, 70, 0), w.get_block(1, 70, 0)), (block::AIR, block::AIR), "a held clipboard pastes AIR");
    let mut changed = Vec::new();
    crate::worldedit::clipboard_paste(&mut w, &clip, [0, 80, 0], &mut changed);
    assert_eq!(w.get_block(2, 80, 0), block::STONE, "the control: the rest pastes");
}

/// The `const` lists that cannot call `works::never_an_item` hold the same two ids.
#[test]
fn never_an_item_ids_are_on_every_const_list() {
    for id in crate::works::NEVER_AN_ITEM {
        assert!(crate::commands::builtins::give_names::NOT_GIVEABLE_BLOCKS.contains(&id), "{id}: not giveable");
        assert!(crate::pick_block::PICKS_NOTHING.iter().any(|(b, _)| *b == id), "{id}: picks nothing");
    }
}

/// A dispenser holding a Keystone or a Foundation Stone tosses it as an item (`EjectKind::Toss`) and places
/// neither: the cell in front stays AIR and the stack flies out whole.
#[test]
fn a_dispenser_tosses_a_keystone_and_a_foundation_stone_and_places_neither() {
    let registry = block::BlockRegistry::new();
    for id in [block::WORK_KEYSTONE, block::WORK_STONE] {
        for machine in [block::DISPENSER, block::DROPPER] {
            let item = Item::Block(id);
            let kind = crate::dispenser::eject_decision(machine, &item);
            assert_eq!(kind, crate::dispenser::EjectKind::Toss, "{machine} tosses block {id}");
            let mut w = World::new();
            let (mut ecs, mut water, mut lava, mut fire) =
                (hecs::World::new(), crate::water::WaterSystem::new(), crate::lava::LavaSystem::new(), FireSystem::new());
            let mut ctx = crate::block_machines::MachineCtx { world: &mut w, ecs: &mut ecs, water: &mut water, lava: &mut lava, fire: &mut fire, registry: &registry, tick: 0 };
            let order = crate::dispenser::EjectOrder { pos: (10, 64, 10), facing: crate::meta::Facing::East, stack: ItemStack::new_block(id, 1), kind };
            let out = crate::dispenser::realise_order(&mut ctx, order);
            assert!(matches!(out.effect, crate::dispenser::EjectEffect::Tossed), "{machine}: tossed");
            assert!(out.changes.is_empty(), "{machine}: no block change");
            assert_eq!(w.get_block(11, 64, 10), block::AIR, "{machine}: block {id} is not placed in front");
            let thrown: Vec<ItemStack> = ecs.query::<&crate::entity::ItemEntity>().iter().map(|(_, e)| e.stack.clone()).collect();
            assert_eq!(thrown, vec![ItemStack::new_block(id, 1)], "{machine}: the stack flies out whole");
        }
    }
}
