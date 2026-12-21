//! Main 0.2.42 merged into Tier 3 (save format 78, layout revision 13; Spec 02 "Layout revision 13").
//!
//! Main's 0.2.42 wrote footer 73 as 63 `WorldSave` fields plus layout revision 10, with Cobbled Deepslate
//! (block 385) in its chunks; Tier 3 S1's dev build wrote footer 73 as 64 fields plus revision 9. Both
//! shapes must open on the merged build, and a world written now is footer 78.

use crate::block;
use crate::chunk::CHUNK_VOLUME;
use crate::save::{self, world_dir, WorldSave, WorldsRootGuard};
use crate::save_format::{allowed_field_counts, footer_bytes, split_save_footer, SAVE_FORMAT_VERSION};
use crate::server::GameServer;

/// The chunk the fixture writes: chunk y 4 (cells 64..80) of column (0, 0).
const KEY: (i32, i32, i32) = (0, 4, 0);

fn dat(name: &str) -> std::path::PathBuf {
    world_dir(name).join("world.dat")
}

/// `body` (a whole current `WorldSave` encoding) cut back to its first 63 fields: what a build with
/// no `places` (64), `plan_keep` (65), Plan tables (66, 67) or lines (68) wrote.
fn first_63_fields(body: &[u8]) -> Vec<u8> {
    let save: WorldSave = bincode::deserialize(body).expect("a body this build wrote");
    let tail = bincode::serialize(&(&save.places, &save.plan_keep, &save.plan_makers, &save.plan_marks, &save.gates, &save.works, &save.sign_writers, &save.library_shelves, &save.crop_clocks)).unwrap().len();
    body[..body.len() - tail].to_vec()
}

/// A chunk file as main 0.2.42's writer laid it out (`Chunk::as_bytes`): every cell's `u16` block id,
/// little-endian, then the placed mask, one bit per cell. Built here byte by byte, not with this
/// build's codec, and with no free mask (main has none).
fn main_chunk_file_all(id: u16, placed: bool) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(CHUNK_VOLUME * 2 + CHUNK_VOLUME / 8);
    for _ in 0..CHUNK_VOLUME {
        bytes.extend_from_slice(&id.to_le_bytes());
    }
    bytes.extend(std::iter::repeat_n(if placed { 0xFF } else { 0 }, CHUNK_VOLUME / 8));
    bytes
}

#[test]
fn a_main_0_2_42_save_with_cobbled_deepslate_loads_on_the_merged_build() {
    assert_eq!(SAVE_FORMAT_VERSION, 92, "The Libraries' shelves take 91 (field 71). The Aqueduct took 90 (layout revision 20). Plans with block state and Tier 3 books took 89 (field 70, layout revision 19) above S8b's 87; Tier 3 S9-2 took 86 (field 69, layout revision 17) above S8a's 84; S8a took 84 (layout revision 16) above S12a's 83 (field 68, layout revision 15), above S11's 81 (two fields, layout revision 14), above the merge's 78");
    assert_eq!(allowed_field_counts(73), &[63, 64], "footer 73 is main's 63 fields or Tier 3's dev 64");
    let _g = WorldsRootGuard::new("main-0242-save");
    let name = "main0242";
    let mut s = GameServer::new(0, name.into(), 42);
    s.world.set_block(1, 70, 1, block::STONE);
    s.try_save().expect("the world saves");
    assert_eq!(split_save_footer(&std::fs::read(dat(name)).unwrap()).1, Some(92), "written now: footer 92");

    // world.dat as main 0.2.42 wrote it: 63 fields under footer 73, a stack of Cobbled Deepslate in
    // the (legacy) bag.
    let bytes = std::fs::read(dat(name)).unwrap();
    let (body, _) = split_save_footer(&bytes);
    let mut save: WorldSave = bincode::deserialize(body).unwrap();
    save.inventory = vec![save::SavedSlot::Block { block_id: block::COBBLED_DEEPSLATE, count: 40 }];
    let mut main_body = first_63_fields(&bincode::serialize(&save).unwrap());
    main_body.extend_from_slice(&footer_bytes(73));
    std::fs::write(dat(name), &main_body).unwrap();
    // Its chunk: Cobbled Deepslate in every cell, all player-placed (main's writer shape).
    let chunks = world_dir(name).join("chunks");
    std::fs::create_dir_all(&chunks).unwrap();
    std::fs::write(chunks.join(format!("{}_{}_{}.chunk", KEY.0, KEY.1, KEY.2)), main_chunk_file_all(block::COBBLED_DEEPSLATE, true)).unwrap();

    let (back, damaged) = save::read_world_save_reporting(&std::fs::read(dat(name)).unwrap()).expect("main's footer-73 save decodes");
    assert!(!damaged);
    assert!(back.places.is_none() && back.plan_keep.is_none(), "the fields main never wrote default");
    assert_eq!(back.inventory, vec![save::SavedSlot::Block { block_id: block::COBBLED_DEEPSLATE, count: 40 }]);
    assert!(save::world_open_refusal(name).is_none(), "the merged build opens main's world");

    let mut s = GameServer::new(0, name.into(), 42);
    s.initial_load().expect("main's world opens");
    for (x, y, z) in [(0, 64, 0), (15, 79, 15), (7, 70, 3)] {
        assert_eq!(s.world.get_block(x, y, z), block::COBBLED_DEEPSLATE, "({x}, {y}, {z}) is still Cobbled Deepslate");
        assert!(s.world.is_placed(x, y, z), "and still player-placed");
        assert!(!s.world.is_free_cell(x, y, z), "a main chunk carries no free provenance");
    }
    // Written back at this build's footer, blocks intact.
    s.try_save().expect("saves again");
    assert_eq!(split_save_footer(&std::fs::read(dat(name)).unwrap()).1, Some(92));
    let mut s = GameServer::new(0, name.into(), 42);
    s.initial_load().expect("opens again");
    assert_eq!(s.world.get_block(15, 79, 15), block::COBBLED_DEEPSLATE);
}

#[test]
fn a_tier3_dev_footer_73_save_with_64_fields_loads_too() {
    let _g = WorldsRootGuard::new("tier3-dev-73-save");
    let name = "tier3dev73";
    let mut s = GameServer::new(0, name.into(), 42);
    s.world.set_block(2, 70, 2, block::COBBLED_DEEPSLATE);
    s.try_save().expect("the world saves");
    let bytes = std::fs::read(dat(name)).unwrap();
    let (body, _) = split_save_footer(&bytes);
    // Tier 3 S1's dev 73: fields 1..=64 (the Places table, no keep).
    let mut dev = save::body_before_plan_keep(body);
    dev.extend_from_slice(&footer_bytes(73));
    std::fs::write(dat(name), &dev).unwrap();
    let (back, damaged) = save::read_world_save_reporting(&std::fs::read(dat(name)).unwrap()).expect("Tier 3's dev 73 decodes");
    assert!(!damaged && back.plan_keep.is_none());
    let mut s = GameServer::new(0, name.into(), 42);
    s.initial_load().expect("the dev world opens");
    assert_eq!(s.world.get_block(2, 70, 2), block::COBBLED_DEEPSLATE);
}

/// Main 0.2.43 merged into Tier 3 (0.3.1): 0.2.43 still wrote footer 73 (63 fields + revision 10),
/// and its Spyglass is `ToolType`'s appended variant 13 inside the nested item save. A 0.2.43 world
/// holding one must open on this build, with the Spyglass still a Spyglass.
#[test]
fn a_main_0_2_43_save_holding_a_spyglass_loads_on_the_merged_build() {
    use crate::crafting::{ToolMaterial, ToolType, SPYGLASS_DURABILITY};
    assert_eq!(SAVE_FORMAT_VERSION, 92, "0.2.43 changed no save layout; Tier 3 S11 then took 81, S12a 83, S8a 84, S9-2 86, S8b 87, block state with books 89 and the Aqueduct 90");
    let _g = WorldsRootGuard::new("main-0243-save");
    let name = "main0243";
    let mut s = GameServer::new(0, name.into(), 42);
    s.world.set_block(1, 70, 1, block::STONE);
    s.try_save().expect("the world saves");

    let bytes = std::fs::read(dat(name)).unwrap();
    let (body, _) = split_save_footer(&bytes);
    let mut save: WorldSave = bincode::deserialize(body).unwrap();
    let spyglass = save::SavedSlot::Tool { tool_type: ToolType::Spyglass, material: ToolMaterial::Wood, durability: SPYGLASS_DURABILITY };
    save.inventory = vec![spyglass.clone()];
    let full = bincode::serialize(&save).unwrap();
    // The slot as 0.2.43's writer laid it out, byte by byte: `SavedSlot::Tool` (variant 2), tool
    // type 13 (the Spyglass, appended after the Shield's 12), material 0 (Wood), then durability.
    let mut main_slot = Vec::new();
    main_slot.extend_from_slice(&1u64.to_le_bytes());
    main_slot.extend_from_slice(&2u32.to_le_bytes());
    main_slot.extend_from_slice(&13u32.to_le_bytes());
    main_slot.extend_from_slice(&0u32.to_le_bytes());
    main_slot.extend_from_slice(&SPYGLASS_DURABILITY.to_le_bytes());
    assert!(full.windows(main_slot.len()).any(|w| w == main_slot), "the Spyglass encodes as 0.2.43 wrote it");
    let mut main_body = first_63_fields(&full);
    main_body.extend_from_slice(&footer_bytes(73));
    std::fs::write(dat(name), &main_body).unwrap();

    let (back, damaged) = save::read_world_save_reporting(&std::fs::read(dat(name)).unwrap()).expect("0.2.43's footer-73 save decodes");
    assert!(!damaged);
    assert_eq!(back.inventory, vec![spyglass], "the Spyglass is still a Spyglass");
    assert!(save::world_open_refusal(name).is_none(), "the merged build opens 0.2.43's world");
    let mut s = GameServer::new(0, name.into(), 42);
    s.initial_load().expect("0.2.43's world opens");
    assert_eq!(s.world.get_block(1, 70, 1), block::STONE);
    s.try_save().expect("saves again");
    assert_eq!(split_save_footer(&std::fs::read(dat(name)).unwrap()).1, Some(92), "written back at footer 92");
}
