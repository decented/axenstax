//! Tier 3 S5 step E1 — the Bloomery (block 384, `PowerDeviceKind` tag 17, record kind 2) in the registry,
//! its recipe crafted from what a Survival world gives, and the save version it moves (layout revision 12,
//! footer 76), with the restore's clamp of a Bloomery's timer. The Works record on every route is in
//! `works_mill.rs`, the joiner half in `hosted_server/c3d_places_tests.rs`, the card through the crafting
//! window in `window_ops.rs` and the local seats in `test_game_harness/tests/places.rs`.
//!
//! Every Bloomery here is unpowered: its machine step is the next step's (E2), so nothing here depends on it.

use crate::block::{self, BlockId, BlockRegistry};
use crate::chest::ChestData;
use crate::crafting::{CraftSlot, Tool, ToolMaterial, ToolType};
use crate::item::{Item, ItemStack, MaterialId};
use crate::meta::Facing;
use crate::places::saved::SavedMachine;
use crate::places::state::{Cell, Machine};
use crate::places::works;
use crate::power::{PowerDeviceData, PowerDeviceKind};
use crate::save::{self, world_dir, WorldsRootGuard};
use crate::save_format::{
    allowed_field_counts, check_version, footer_bytes, split_save_footer, WorldSaveError, SAVE_FORMAT_VERSION,
    SAVE_LAYOUT_REVISION, WORLD_SAVE_FIELD_COUNT,
};
use crate::server::GameServer;
use crate::sim_clock::MACHINE_BEAT;
use crate::test_harness::TestHost;
use crate::world::World;

const Y: i32 = 64;
/// Cells high above the terrain near the load centre, so a reopened world's generation never touches them.
const AT: Cell = (8, 120, 8);
const SAW: Cell = (4, 120, 8);
const MILL: Cell = (12, 120, 8);

// ── The registry ──────────────────────────────────────────────────────

/// Block 384 `genesis:bloomery` (hardness 2.0, a pickaxe's), a power block and a consumer that is never a
/// source, `PowerDeviceKind::Bloomery` appended as bincode tag 17, record kind 2 with a 400-tick period,
/// cell-keyed like every Works block, in no free class (`left_out` "works"), and no use of its own.
#[test]
fn the_bloomery_is_block_384_and_power_kind_17() {
    let reg = BlockRegistry::new();
    assert_eq!(block::BLOOMERY, 384);
    // Main 0.2.42's Cobbled Deepslate (385) follows it since the merge, then Tier 3 S12a's Gate Arch (386)
    // and Signal Lamp (387), then Tier 3 S8a's Gas Works (388), then Tier 3 S9-1's four Great Works blocks (389 to 392).
    assert_eq!(reg.len(), 393, "the Bloomery is followed by Cobbled Deepslate, S12a's two blocks, the Gas Works and S9-1's four");
    assert_eq!(reg.get(block::BLOOMERY + 1).name, "genesis:cobbled_deepslate");
    let def = reg.get(block::BLOOMERY);
    assert_eq!(def.name, "genesis:bloomery");
    assert!(def.solid && !def.transparent && !def.gravity);
    assert!(!block::flammable(block::BLOOMERY));
    assert_eq!(crate::crafting::block_hardness(block::BLOOMERY), 2.0);
    assert_eq!(crate::crafting::best_tool_for(block::BLOOMERY), Some(ToolType::Pickaxe));
    assert_eq!(reg.mine_drop(block::BLOOMERY), ItemStack::new_block(block::BLOOMERY, 1), "it drops itself");
    // A power block whose device is a consumer.
    assert!(block::is_power_block(block::BLOOMERY));
    assert_eq!(crate::power::device_kind_for_block(block::BLOOMERY), Some(PowerDeviceKind::Bloomery));
    assert_eq!(bincode::serialize(&PowerDeviceKind::Bloomery).unwrap(), 17u32.to_le_bytes(), "appended last");
    assert_eq!(bincode::serialize(&PowerDeviceKind::StoneMill).unwrap(), 16u32.to_le_bytes(), "nothing renumbered");
    let mut d = PowerDeviceData::new(PowerDeviceKind::Bloomery, Facing::North);
    for on in [false, true] {
        d.on = on;
        d.charge = 500;
        assert!(!crate::power::is_active_source(&d), "never a source, latched on {on} and charged");
    }
    assert!(!crate::power::is_toggle_class(PowerDeviceKind::Bloomery), "a right-click toggles nothing");
    // Its record.
    assert_eq!(works::kind_of_block(block::BLOOMERY), Some(works::BLOOMERY_KIND));
    assert_eq!(works::BLOOMERY_KIND, 2);
    assert_eq!(works::block_of_kind(2), Some(block::BLOOMERY));
    assert_eq!(works::period_of(2), Some(works::BLOOMERY_PERIOD));
    assert_eq!(works::BLOOMERY_PERIOD, 400);
    assert!(works::is_works_block(block::BLOOMERY));
    // Cell-keyed: blast-proof, never pushed; not the Plan skip's Hearth.
    assert!(crate::places::protect::is_cell_keyed(block::BLOOMERY));
    assert!(!crate::places::protect::is_place_block(block::BLOOMERY));
    assert!(crate::explosion::blast_resistance(block::BLOOMERY).is_infinite());
    assert!(!crate::piston::is_pushable(block::BLOOMERY));
    // In no free class.
    assert!(crate::places::materials::class_of(block::BLOOMERY).is_none());
    assert_eq!(crate::places::materials::left_out(block::BLOOMERY), Some("works"));
    // No use of its own: a right-click on it is a right-click on any solid block.
    assert_eq!(crate::block_use::UseKind::of_block(block::BLOOMERY), None);
    assert!(!crate::hands::block_takes_held_item(block::BLOOMERY));
    assert!(!crate::hands::block_has_use(block::BLOOMERY));
}

/// Decision 1: the six cobblestone come from what a Survival world gives (mining stone with a pickaxe, and
/// a powered Stone Mill's chest), never from a grant; the shaped recipe then crafts one Bloomery and takes
/// exactly six. The copper ingots and the furnace are given: they are not this test's subject.
#[test]
fn a_survival_player_crafts_a_bloomery_from_what_a_stone_mill_and_a_pickaxe_give() {
    let mut h = super::places::host(0);
    h.server.simulates_block_machines = true;
    let cobble = CraftSlot::Block(block::COBBLESTONE);
    let sp = &mut h.server.players[0];
    sp.inventory.set_slot(0, Some(ItemStack { item: Item::Tool(Tool::new(ToolType::Pickaxe, ToolMaterial::Stone)), count: 1 }));
    sp.hotbar_slot = 0;
    assert_eq!(h.carrying(cobble), 0, "no cobblestone to start with");
    // Three natural stone, mined with the pickaxe: each drops a cobblestone.
    for x in 30..33 {
        h.set_block(x, Y, 30, block::STONE);
        h.break_held((x, Y, 30));
        assert_eq!(h.get_block(x, Y, 30), block::AIR);
    }
    assert_eq!(h.carrying(cobble), 3, "mining stone gives cobblestone");
    // A powered Stone Mill on natural stone fills the chest above it.
    let mill = (40, Y, 40);
    h.set_block(mill.0, mill.1 - 1, mill.2, block::STONE);
    h.place_power_block(mill.0, mill.1, mill.2, block::STONE_MILL, Facing::North);
    h.place_power_block(mill.0 + 1, mill.1, mill.2, block::LEVER, Facing::North);
    h.toggle_lever(mill.0 + 1, mill.1, mill.2);
    let above = (mill.0, mill.1 + 1, mill.2);
    h.set_block(above.0, above.1, above.2, block::CHEST);
    h.server.world.insert_chest(above, ChestData::new());
    h.tick(3 * works::STONE_MILL_PERIOD + MACHINE_BEAT as u32);
    let chest = h.server.world.chest_at(above).expect("the mill's chest");
    let slot = chest.slots.iter().position(Option::is_some).expect("the mill put cobblestone out");
    assert_eq!(chest.slots[slot].as_ref().map(|s| (s.item.clone(), s.count >= 3)), Some((Item::Block(block::COBBLESTONE), true)));
    // Taken out of the chest as the chest window's take does.
    let server = &mut h.server;
    let chest = server.world.chest_at_mut(above).expect("the mill's chest");
    assert!(crate::chest_ui::withdraw_chest_slot(chest, slot, &mut server.players[0].inventory, true));
    assert!(h.carrying(cobble) >= 6, "six cobblestone, none of them granted");
    let inv = &mut h.server.players[0].inventory;
    assert!(inv.add_item(ItemStack::new_material(MaterialId::CopperIngot, 2)).is_none());
    assert!(inv.add_item(ItemStack::new_block(block::FURNACE, 1)).is_none());
    let before = h.carrying(cobble);
    let card = crate::crafting_catalogue::all_cards().iter().find(|c| c.name == "Bloomery").expect("the Bloomery card");
    assert_eq!(h.craft(card.example_grid), Some(ItemStack::new_block(block::BLOOMERY, 1)));
    assert_eq!(h.carrying(cobble), before - 6, "exactly six cobblestone");
    assert_eq!(h.carrying(CraftSlot::Material(MaterialId::CopperIngot)), 0);
    assert_eq!(h.carrying(CraftSlot::Block(block::FURNACE)), 0);
    assert_eq!(h.carrying(CraftSlot::Block(block::BLOOMERY)), 1);
}

// ── The save version ──────────────────────────────────────────────────

fn new_world(name: &str) -> GameServer {
    let mut s = GameServer::new(0, name.into(), 42);
    s.world.pace = 0;
    s
}

/// A Works block `id` at `cell`, with its device and `m` for its record.
fn works_at(w: &mut World, cell: Cell, id: BlockId, m: Machine) {
    w.set_block(cell.0, cell.1, cell.2, id);
    w.insert_power_device(cell, PowerDeviceData::new(crate::power::device_kind_for_block(id).expect("a Works device"), Facing::North));
    w.places.machines.insert(cell, m);
}

/// A latched Lever beside `cell`: a powered machine.
fn powered(w: &mut World, cell: Cell) {
    let lever = (cell.0 + 1, cell.1, cell.2);
    w.set_block(lever.0, lever.1, lever.2, block::LEVER);
    let mut dev = PowerDeviceData::new(PowerDeviceKind::Lever, Facing::North);
    dev.on = true;
    w.insert_power_device(lever, dev);
}

fn world_dat(name: &str) -> Vec<u8> {
    std::fs::read(world_dir(name).join("world.dat")).expect("world.dat")
}

/// `world.dat` rewritten under `version`: the same body, another footer. A footer before S6a's keep (77)
/// gets the body cut back to the 64 fields such a build wrote.
fn rewrite_footer(name: &str, version: u32) {
    let bytes = world_dat(name);
    let body = split_save_footer(&bytes).0;
    let mut body = if version < 77 {
        save::body_before_plan_keep(body)
    } else if version < 81 {
        save::body_before_plan_tables(body)
    } else if version < 83 {
        save::body_before_gates(body)
    } else {
        body.to_vec()
    };
    body.extend_from_slice(&footer_bytes(version));
    std::fs::write(world_dir(name).join("world.dat"), body).expect("world.dat rewritten");
}

/// The world opened again from its files, by a fresh authority that runs the machine phase.
fn reopen(name: &str) -> TestHost {
    let mut back = GameServer::new(0, name.into(), 42);
    back.initial_load().expect("the world opens");
    back.simulates_block_machines = true;
    TestHost::adopt(back)
}

fn record(h: &TestHost, cell: Cell) -> Machine {
    h.server.world.places.machines.get(&cell).cloned().expect("a machine record")
}

/// Layout revision 12 (block 384) made footer 76 with 64 fields (S6a's keep, field 65, has since made it 77, and
/// main 0.2.42's merge, layout revision 13, 78),
/// and a world an S3 or S4 build wrote (footer 75: the Sawmill and the Stone Mill, their records in field 64)
/// opens with its blocks, devices and records as they were saved, and is written back at this build's footer.
#[test]
fn a_footer_75_save_written_back_since_footer_76_still_loads() {
    // S6a's keep (field 65) has since taken the build to footer 77, and main 0.2.42's merge (layout revision
    // 13) to 78, and S11's mark key (layout revision 14) and two Plan tables (fields 66, 67) to 81, and S12a's blocks (layout revision 15) and lines (field 68) to 83, and S8a's Gas Works (layout revision 16) to 84, and S9-2's Works (field 69, layout revision 17) to 86: this pins footer 76's row and that a footer-75
    // world written back is written at this build's footer.
    assert_eq!((WORLD_SAVE_FIELD_COUNT, SAVE_LAYOUT_REVISION, SAVE_FORMAT_VERSION), (70, 19, 89));
    assert_eq!(allowed_field_counts(76), &[64]);
    assert_eq!(allowed_field_counts(75), &[64], "footer 75 is still in the table");
    let _root = WorldsRootGuard::new("bloomery-footer-75");
    let name = "footer75";
    let saw = Machine { kind: works::SAWMILL_KIND, last_output_tick: Some(40), timer: 7, grove: 5 };
    let mill = Machine { kind: works::STONE_MILL_KIND, last_output_tick: Some(41), timer: 52, grove: 0 };
    let mut s = new_world(name);
    works_at(&mut s.world, SAW, block::SAWMILL, saw.clone());
    works_at(&mut s.world, MILL, block::STONE_MILL, mill.clone());
    s.try_save().expect("the world saves");
    assert_eq!(split_save_footer(&world_dat(name)).1, Some(SAVE_FORMAT_VERSION), "written now: this build's footer");
    rewrite_footer(name, 75);
    assert!(save::world_open_refusal(name).is_none(), "an older footer is not refused");
    let h = reopen(name);
    let w = &h.server.world;
    assert_eq!((w.get_block(SAW.0, SAW.1, SAW.2), w.get_block(MILL.0, MILL.1, MILL.2)), (block::SAWMILL, block::STONE_MILL));
    assert_eq!(w.power_device_at(SAW).map(|d| d.kind), Some(PowerDeviceKind::Sawmill));
    assert_eq!(w.power_device_at(MILL).map(|d| d.kind), Some(PowerDeviceKind::StoneMill));
    assert_eq!(record(&h, SAW), saw, "the Sawmill's record as saved");
    assert_eq!(record(&h, MILL), mill, "the Stone Mill's record as saved");
    h.server.try_save().expect("saves again");
    assert_eq!(split_save_footer(&world_dat(name)).1, Some(SAVE_FORMAT_VERSION), "and is written back at this build's footer");
}

/// A footer one past this build's is a newer build's world: refused before anything is read into a world.
#[test]
fn a_footer_one_past_this_builds_is_refused_as_newer() {
    // Written when this build was footer 76; S6a's keep made 77 this build's own footer and main 0.2.42's
    // merge made 78 and S11's mark key and two Plan tables 81, S12a's blocks and lines 83, and S8a's Gas
    // Works 84, and S9-2's Works 86 (85 was written by none), and S8b P1's blimp pet row 87, and Plans with block state and Tier 3 books 89 (88 by the block-state lane's unreleased commits only), so the newer footer is now 90.
    assert_eq!(check_version(Some(90)), Err(WorldSaveError::NewerVersion { found: 90, supported: 89 }));
    assert!(check_version(Some(89)).is_ok() && check_version(Some(88)).is_ok() && check_version(Some(87)).is_ok() && check_version(Some(86)).is_ok() && check_version(Some(84)).is_ok() && check_version(Some(83)).is_ok() && check_version(Some(81)).is_ok() && check_version(Some(79)).is_ok() && check_version(Some(78)).is_ok() && check_version(Some(77)).is_ok() && check_version(Some(76)).is_ok() && check_version(Some(75)).is_ok());
    let _root = WorldsRootGuard::new("bloomery-footer-77");
    let name = "footer77";
    let mut s = new_world(name);
    works_at(&mut s.world, AT, block::BLOOMERY, works::fresh(works::BLOOMERY_KIND));
    s.try_save().expect("the world saves");
    rewrite_footer(name, 90);
    assert!(save::read_world_save(&world_dat(name)).err().expect("a newer footer is refused").is_newer_version());
    assert!(save::world_open_refusal(name).is_some(), "the open is refused");
    assert!(GameServer::new(0, name.into(), 42).initial_load().is_err(), "and the authority does not open it");
}

/// Nothing new is saved for the Bloomery: its burn time rides the device's existing `fuel` (field 41, tag 17,
/// item slots empty) and its timer and stamp the machine record (field 64, kind 2). Both come back as saved.
#[test]
fn a_bloomery_device_and_record_keep_their_saved_values() {
    let _root = WorldsRootGuard::new("bloomery-values");
    let name = "values";
    let m = Machine { kind: works::BLOOMERY_KIND, last_output_tick: Some(55), timer: 37, grove: 0 };
    let mut s = new_world(name);
    works_at(&mut s.world, AT, block::BLOOMERY, m.clone());
    s.world.power_device_at_mut(AT).unwrap().fuel = Some(crate::furnace::FurnaceData { fuel_ticks_remaining: 123, ..Default::default() });
    s.try_save().expect("the world saves");
    let saved = save::read_world_save(&world_dat(name)).expect("readable");
    let row = saved.power_devices.iter().find(|d| (d.x, d.y, d.z) == AT).expect("the device is saved");
    assert_eq!(bincode::serialize(&row.data.kind).unwrap(), 17u32.to_le_bytes(), "kind tag 17");
    assert_eq!(row.data.fuel.as_ref().map(|f| f.fuel_ticks_remaining), Some(123));
    let rows = &saved.places.as_ref().expect("field 64 carries the record").machines;
    assert_eq!(rows.iter().find(|r| r.cell == AT), Some(&SavedMachine { cell: AT, kind: 2, last_output_tick: Some(55), timer: 37, grove: 0 }));
    let h = reopen(name);
    let d = h.server.world.power_device_at(AT).expect("the device is back");
    assert_eq!(d.kind, PowerDeviceKind::Bloomery);
    let fuel = d.fuel.as_ref().expect("its fuel state");
    assert_eq!(fuel.fuel_ticks_remaining, 123, "the burn time");
    assert!(fuel.fuel.is_none() && fuel.input.is_none() && fuel.output.is_none(), "its item slots stay empty");
    assert_eq!(record(&h, AT), m, "the timer and the stamp");
}

/// S4's rule for the mills holds: a Sawmill restored at timer 7 (off the 4-tick stride) adds the stride and
/// resets to 0 when it crosses 600. The Bloomery's remainder rule (E2) is its own.
#[test]
fn a_restored_mill_timer_off_the_stride_resets_as_it_did_in_s4() {
    let _root = WorldsRootGuard::new("bloomery-off-stride");
    let name = "offstride";
    let mut s = new_world(name);
    works_at(&mut s.world, SAW, block::SAWMILL, Machine { kind: works::SAWMILL_KIND, last_output_tick: None, timer: 7, grove: 0 });
    powered(&mut s.world, SAW);
    s.try_save().expect("the world saves");
    let mut h = reopen(name);
    assert_eq!(record(&h, SAW).timer, 7, "restored as saved");
    let beat = MACHINE_BEAT as u32;
    h.tick(148 * beat);
    assert_eq!(record(&h, SAW).timer, 599, "148 powered steps of 4");
    h.tick(beat);
    assert_eq!(record(&h, SAW).timer, 0, "it crossed 600 and reset, keeping no remainder");
}

/// A footer-75 Sawmill saved at 599 reopens at 599 (the restore's clamp is the Bloomery's alone) and resets on
/// its next step.
#[test]
fn a_footer_75_sawmill_saved_at_599_reopens_at_599_and_resets_on_its_next_step() {
    let _root = WorldsRootGuard::new("bloomery-saw-599");
    let name = "saw599";
    let mut s = new_world(name);
    works_at(&mut s.world, SAW, block::SAWMILL, Machine { kind: works::SAWMILL_KIND, last_output_tick: Some(3), timer: 599, grove: 0 });
    powered(&mut s.world, SAW);
    s.try_save().expect("the world saves");
    rewrite_footer(name, 75);
    let mut h = reopen(name);
    assert_eq!(record(&h, SAW).timer, 599, "a Sawmill's timer is restored as it was saved");
    h.tick(MACHINE_BEAT as u32);
    assert_eq!(record(&h, SAW).timer, 0, "its next step crosses 600 and resets");
}

/// The restore clamps a Bloomery record's timer to at most 399, so the step that reaches 400 puts out one
/// ingot and never two; the mills' timers (a Sawmill's 800, a Stone Mill's 450) and the stamp are untouched.
#[test]
fn a_bloomery_record_saved_at_timer_800_restores_at_399_and_puts_out_one_ingot() {
    let _root = WorldsRootGuard::new("bloomery-800");
    let name = "timer800";
    let saw = Machine { kind: works::SAWMILL_KIND, last_output_tick: Some(6), timer: 800, grove: 0 };
    let mill = Machine { kind: works::STONE_MILL_KIND, last_output_tick: Some(7), timer: 450, grove: 0 };
    let mut s = new_world(name);
    works_at(&mut s.world, AT, block::BLOOMERY, Machine { kind: works::BLOOMERY_KIND, last_output_tick: Some(5), timer: 800, grove: 0 });
    works_at(&mut s.world, SAW, block::SAWMILL, saw.clone());
    works_at(&mut s.world, MILL, block::STONE_MILL, mill.clone());
    s.try_save().expect("the world saves");
    let rows = save::read_world_save(&world_dat(name)).expect("readable").places.expect("field 64").machines;
    assert_eq!(rows.iter().find(|r| r.cell == AT).map(|r| r.timer), Some(800), "saved as it stood");
    let mut h = reopen(name);
    assert_eq!(record(&h, AT), Machine { kind: works::BLOOMERY_KIND, last_output_tick: Some(5), timer: 399, grove: 0 });
    assert_eq!(record(&h, SAW), saw, "a Sawmill's timer is left as saved");
    assert_eq!(record(&h, MILL), mill, "and a Stone Mill's");
    // Powered, fed by the Stone Mill four blocks off, an unopened chest below and a unit burning with 10
    // ticks left: the next step reaches 400 and puts out one ingot, keeping 3, and never a second.
    powered(&mut h.server.world, AT);
    h.set_block(AT.0, AT.1 - 1, AT.2, block::CHEST);
    h.server.world.power_device_at_mut(AT).unwrap().fuel = Some(crate::furnace::FurnaceData { fuel_ticks_remaining: 10, ..Default::default() });
    let iron = |h: &TestHost| {
        let chest = h.server.world.chest_at((AT.0, AT.1 - 1, AT.2));
        chest.map_or(0, |c| c.slots.iter().flatten().filter(|s| s.item == Item::Material(MaterialId::IronIngot)).map(|s| u32::from(s.count)).sum::<u32>())
    };
    h.tick(MACHINE_BEAT as u32);
    let after = record(&h, AT);
    assert_eq!((iron(&h), after.timer, after.last_output_tick), (1, 3, Some(h.server.tick_counter)), "one ingot, remainder 3");
    h.tick(MACHINE_BEAT as u32);
    assert_eq!((iron(&h), record(&h, AT).timer), (1, 7), "and no second");
}

/// Review of the S5 diff, m6: the device keeps only the unit burning, so the restore clamps a Bloomery's
/// burn time left to the longest single unit's, one coal's 4,800 (no fuel in the table burns longer). A save
/// holding 48,000 with an empty fuel chest then makes at most what one coal could: twelve ingots, not 120.
#[test]
fn a_bloomery_saved_with_48000_burn_ticks_and_an_empty_fuel_chest_makes_at_most_what_one_coal_could() {
    assert_eq!(works::longest_unit_burn_ticks(), 4_800, "one coal");
    for id in 0..=block::BLOOMERY {
        assert!(crate::furnace::fuel_value(None, Some(id)).is_none_or(|t| t <= 4_800), "block {id} burns no longer than coal");
    }
    for n in 0..=u16::MAX {
        let Ok(m) = MaterialId::try_from(n) else { break };
        assert!(crate::furnace::fuel_value(Some(m), None).is_none_or(|t| t <= 4_800), "{m:?} burns no longer than coal");
    }
    one_coal_at_most_after_a_48000_save("burn48000", |_, _| {}, Some(works::BLOOMERY_KIND));
}

/// Second review of the S5 diff, finding 1: the burn clamp reaches a Bloomery whose block and device
/// survived the save but whose Works record did not (the row gone, or saved as another kind): the restore
/// makes it a fresh record, and its device's burn time is clamped all the same.
#[test]
fn a_bloomery_saved_with_48000_burn_ticks_and_no_record_of_its_kind_makes_at_most_what_one_coal_could() {
    one_coal_at_most_after_a_48000_save("burn48000-norow", |w, _| {
        w.places.machines.remove(&AT);
    }, None);
    // Third and fourth reviews, 5 and 2: the Sawmill row carries progress (a timer and an output stamp 100
    // ticks before the saving clock, so it counts as working); the repair must not keep it, or the
    // Bloomery would count as working before its first ingot.
    one_coal_at_most_after_a_48000_save("burn48000-wrongkind", |w, clock| {
        let sawmill = Machine { kind: works::SAWMILL_KIND, last_output_tick: Some(clock - 100), timer: 300, grove: 0b101 };
        assert!(works::is_working(&sawmill, clock), "the saved Sawmill row counts as working");
        *w.places.machines.get_mut(&AT).expect("the record") = sawmill;
    }, Some(works::SAWMILL_KIND));
}

/// A Bloomery power device saved in a column that is not in memory when the world reopens (no chunk, no
/// block): the device check leaves it, and the restore still clamps its burn time (third review, 2).
const ORPHAN: Cell = (4_000, 120, 4_000);

fn burn_at(w: &World, cell: Cell) -> Option<u32> {
    w.power_device_at(cell).map(|d| d.fuel.as_ref().map_or(0, |f| f.fuel_ticks_remaining))
}

/// A Steam Generator standing beside the Bloomery, saved with 48,000 burn ticks too: the clamp is the
/// Bloomery's only, so it is restored unchanged (fourth review, 5).
const STEAM: Cell = (AT.0, AT.1, AT.2 + 4);

/// The world's clock when the fixture saves (fourth review, 2: a stamp before it is a real, recent one).
const CLOCK: u64 = 30_000;

/// A Bloomery at `AT` saved with 48,000 burn ticks left at tick [`CLOCK`], its record edited by `row` (given
/// the clock) before the save (the saved row then has `saved_kind`, or none), an orphaned Bloomery device at
/// [`ORPHAN`] and a Steam Generator at [`STEAM`] saved with 48,000 too, reopened: a fresh Bloomery record,
/// one coal's burn on both Bloomery devices and the Steam Generator's unchanged (and a save written then
/// holds the same), twelve ingots, then nothing.
fn one_coal_at_most_after_a_48000_save(name: &str, row: impl FnOnce(&mut World, u64), saved_kind: Option<u8>) {
    let _root = WorldsRootGuard::new(&format!("bloomery-{name}"));
    let mut s = new_world(name);
    s.tick_counter = CLOCK;
    let long_burn = || Some(crate::furnace::FurnaceData { fuel_ticks_remaining: 48_000, ..Default::default() });
    works_at(&mut s.world, AT, block::BLOOMERY, works::fresh(works::BLOOMERY_KIND));
    s.world.power_device_at_mut(AT).unwrap().fuel = long_burn();
    let mut orphan = PowerDeviceData::new(PowerDeviceKind::Bloomery, Facing::North);
    orphan.fuel = long_burn();
    // Straight into the table: no block, no chunk, no column marked edited.
    s.world.block_entities.insert(ORPHAN, crate::world::BlockEntityData::PowerDevice(orphan));
    s.world.set_block(STEAM.0, STEAM.1, STEAM.2, block::STEAM_GENERATOR);
    let mut steam = PowerDeviceData::new(PowerDeviceKind::SteamGenerator, Facing::North);
    steam.fuel = long_burn();
    s.world.insert_power_device(STEAM, steam);
    row(&mut s.world, CLOCK);
    s.try_save().expect("the world saves");
    let saved = save::read_world_save(&world_dat(name)).expect("readable");
    let rows = saved.power_devices;
    let saved_burn = |cell: Cell| rows.iter().find(|d| (d.x, d.y, d.z) == cell).and_then(|d| d.data.fuel.as_ref()).map(|f| f.fuel_ticks_remaining);
    assert_eq!((saved_burn(AT), saved_burn(ORPHAN), saved_burn(STEAM)), (Some(48_000), Some(48_000), Some(48_000)), "{name}: saved as they stood");
    let machines = saved.places.map(|p| p.machines).unwrap_or_default();
    assert_eq!(machines.iter().find(|r| r.cell == AT).map(|r| r.kind), saved_kind, "{name}: the saved record");
    let mut h = reopen(name);
    assert_eq!(record(&h, AT), works::fresh(works::BLOOMERY_KIND), "{name}: a fresh Bloomery record after the restore, no saved progress kept");
    assert!(!h.server.world.is_column_present_at(ORPHAN.0, ORPHAN.2), "{name}: the orphan's column is not in memory");
    let restored = |w: &World| (burn_at(w, AT), burn_at(w, ORPHAN), burn_at(w, STEAM));
    assert_eq!(restored(&h.server.world), (Some(4_800), Some(4_800), Some(48_000)), "{name}: both Bloomeries at one coal's burn, the Steam Generator unchanged");
    h.server.try_save().expect("the world saves again");
    let again = save::read_world_save(&world_dat(name)).expect("readable").power_devices;
    let saved_again = |cell: Cell| {
        again.iter().find(|d| (d.x, d.y, d.z) == cell).map(|d| (d.data.kind, d.data.fuel.as_ref().map(|f| f.fuel_ticks_remaining)))
    };
    assert_eq!(
        (saved_again(AT), saved_again(ORPHAN), saved_again(STEAM)),
        (
            Some((PowerDeviceKind::Bloomery, Some(4_800))),
            Some((PowerDeviceKind::Bloomery, Some(4_800))),
            Some((PowerDeviceKind::SteamGenerator, Some(48_000)))
        ),
        "{name}: the second save holds both Bloomeries at exactly one coal's burn and the Steam Generator unchanged"
    );
    let burn = |h: &TestHost| burn_at(&h.server.world, AT).unwrap_or(0);
    // Powered, fed by the Stone Mill four blocks off, an empty opened chest above and an unopened one below.
    powered(&mut h.server.world, AT);
    h.set_block(AT.0, AT.1 - 1, AT.2, block::CHEST);
    h.set_block(AT.0, AT.1 + 1, AT.2, block::CHEST);
    h.server.world.insert_chest((AT.0, AT.1 + 1, AT.2), crate::chest::ChestData::new());
    works_at(&mut h.server.world, MILL, block::STONE_MILL, works::fresh(works::STONE_MILL_KIND));
    let iron = |h: &TestHost| {
        let chest = h.server.world.chest_at((AT.0, AT.1 - 1, AT.2));
        chest.map_or(0, |c| c.slots.iter().flatten().filter(|s| s.item == Item::Material(MaterialId::IronIngot)).map(|s| u32::from(s.count)).sum::<u32>())
    };
    h.tick(4_800 + 2 * MACHINE_BEAT as u32);
    assert_eq!((iron(&h), burn(&h), record(&h, AT).timer), (12, 0, 0), "{name}: twelve ingots and the burn is spent");
    h.tick(400);
    assert_eq!(iron(&h), 12, "{name}: and nothing more from an empty chest");
}

// ── Restore: a restored run against the uninterrupted one ─────────────

/// What a restore must carry for the Bloomery at `AT`: the fuel chest's slots, the burn time left, the
/// timer, the world tick, the iron ingots below and the stamp.
type BloomeryState = (Vec<Option<ItemStack>>, u32, u32, u64, u32, Option<u64>);

fn bloomery_state(h: &TestHost) -> BloomeryState {
    let w = &h.server.world;
    let fuel = w.chest_at((AT.0, AT.1 + 1, AT.2)).map(|c| c.slots.clone()).unwrap_or_default();
    let burn = w.power_device_at(AT).and_then(|d| d.fuel.as_ref()).map_or(0, |f| f.fuel_ticks_remaining);
    let iron = w.chest_at((AT.0, AT.1 - 1, AT.2)).map_or(0, |c| {
        c.slots.iter().flatten().filter(|s| s.item == Item::Material(MaterialId::IronIngot)).map(|s| u32::from(s.count)).sum()
    });
    let m = record(h, AT);
    (fuel, burn, m.timer, h.server.tick_counter, iron, m.last_output_tick)
}

/// A powered Bloomery at `AT` fed by a Stone Mill at `MILL`, 25 leaves in the chest above, an opened empty
/// chest below: every record and device fresh, as placed.
fn stocked(w: &mut World) {
    works_at(w, AT, block::BLOOMERY, works::fresh(works::BLOOMERY_KIND));
    powered(w, AT);
    works_at(w, MILL, block::STONE_MILL, works::fresh(works::STONE_MILL_KIND));
    let mut fuel = ChestData::new();
    fuel.slots[0] = Some(ItemStack::new_block(block::OAK_LEAVES, 25));
    for (y, chest) in [(AT.1 + 1, fuel), (AT.1 - 1, ChestData::new())] {
        w.set_block(AT.0, y, AT.2, block::CHEST);
        w.insert_chest((AT.0, y, AT.2), chest);
    }
}

/// Real ticks until the timer reads 396: one step before the output, twenty leaves drawn, the last with
/// four burn ticks left.
fn run_to_396(h: &mut TestHost) {
    for _ in 0..500 {
        if record(h, AT).timer == 396 {
            let (fuel, burn, _, _, iron, stamp) = bloomery_state(h);
            assert_eq!((fuel[0].as_ref().map(|s| s.count), burn, iron, stamp), (Some(5), 4, 0, None), "one step before the output");
            return;
        }
        h.tick(1);
    }
    panic!("the timer never read 396");
}

/// The two runs side by side, tick by tick, through the next output and the next draw after it: never two
/// ingots, never none.
fn side_by_side(a: &mut TestHost, b: &mut TestHost, what: &str) {
    assert_eq!(bloomery_state(a), bloomery_state(b), "{what}: straight after the restore");
    for t in 1..=12 {
        a.tick(1);
        b.tick(1);
        assert_eq!(bloomery_state(a), bloomery_state(b), "{what}: tick {t} after the restore");
    }
    let (fuel, burn, timer, _, iron, stamp) = bloomery_state(b);
    assert_eq!((iron, timer, burn, fuel[0].as_ref().map(|s| s.count)), (1, 8, 12, Some(4)), "{what}: one ingot, then the next leaf drawn");
    assert!(stamp.is_some(), "{what}: stamped");
}

/// A Bloomery saved one step before its output (timer 396, a leaf with four burn ticks left, five leaves in
/// the chest) puts out exactly one ingot on the same tick as the run that never stopped, and goes on to draw
/// its next leaf the same: through an ordinary reopen and through an `authority_checkpoint` restore.
#[test]
fn a_bloomery_restored_one_step_before_output_puts_out_one_ingot_as_the_uninterrupted_run_does() {
    let _root = WorldsRootGuard::new("bloomery-restore");
    // An ordinary reopen.
    let name = "restore";
    let mut s = new_world(name);
    stocked(&mut s.world);
    s.try_save().expect("the world saves");
    let mut a = reopen(name);
    run_to_396(&mut a);
    a.server.try_save().expect("saved one step before the output");
    let mut b = reopen(name);
    side_by_side(&mut a, &mut b, "a reopen");

    // A Keep checkpoint and its restore.
    let mut h = super::authority_checkpoint::fixture("bloomery-ckpt", 0);
    stocked(&mut h.server.world);
    run_to_396(&mut h);
    let bytes = super::authority_checkpoint::persist_and_checkpoint(&mut h);
    run_to_396(&mut h);
    let restored = super::authority_checkpoint::restore(&h, &bytes).expect("the checkpoint restores");
    let mut r = TestHost::adopt(restored);
    assert!(r.server.simulates_block_machines, "the restored authority runs its machine phase");
    side_by_side(&mut h, &mut r, "a checkpoint restore");
}
