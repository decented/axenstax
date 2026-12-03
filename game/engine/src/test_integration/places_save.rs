//! Tier 3 S1 — `WorldSave` field 64, `places` (spec T §11.2): a world saved before it,
//! the carrier and when it is present, a torn meta, the Shelf baselines through a save
//! and through a Keep checkpoint, and what a world change leaves behind. The export,
//! handover and power-device halves are in `world_export/tests.rs`,
//! `handover/live/eligibility.rs` and `save.rs`, beside the fixtures they use.

use super::authority_checkpoint::{fixture, persist_and_checkpoint, restore};
use crate::authorship::AuthorKey;
use crate::block;
use crate::chest::{ChestData, ChestTier};
use crate::item::ItemStack;
use crate::places::state::{Machine, Member, Place, PlaceKey, PlaceKind, Places};
use crate::save::{self, world_dir, WorldMeta, WorldSave, WorldsRootGuard};
use crate::save_format::{footer_bytes, split_save_footer};
use crate::server::GameServer;
use crate::shelf::{is_looted, DayMark};
use crate::world::World;

const POS: (i32, i32, i32) = (3, 70, 3);

fn saved_world_save(world: &str) -> WorldSave {
    save::read_world_save(&std::fs::read(world_dir(world).join("world.dat")).unwrap()).unwrap()
}

/// A Place with a founder and a member, as a Hearth's would be.
fn a_place(cx: i32, cz: i32) -> Place {
    let mut p = Place::new(PlaceKey::new(cx, cz), PlaceKind::Hearth, 1);
    p.founder = Some(AuthorKey::Npub("npub1founder".into()));
    p.hearth = Some((cx * 16 + 8, 64, cz * 16 + 8));
    p.members.insert(
        AuthorKey::Npub("npub1founder".into()),
        Member { joined_seq: 0, joined_lived_day: 0, last_name: "Founder".into() },
    );
    p
}

fn a_machine() -> Machine {
    Machine { kind: 0, last_output_tick: Some(40), timer: 7, grove: 5 }
}

/// A server whose world has one Commons Shelf holding `held` of its 27 slots.
fn shelf_server(name: &str, pace: u8, held: usize) -> GameServer {
    let mut s = GameServer::new(0, name.into(), 42);
    s.world.pace = pace;
    put_a_shelf(&mut s.world, held);
    s
}

fn put_a_shelf(world: &mut World, held: usize) {
    world.place_player_block(POS.0, POS.1, POS.2, block::COMMONS_SHELF);
    world.insert_chest(POS, ChestData::for_tier(ChestTier::Shelf));
    hold(world, held);
}

/// Leave exactly `held` slots of the shelf holding something.
fn hold(world: &mut World, held: usize) {
    for (i, slot) in world.chest_at_mut(POS).unwrap().slots.iter_mut().enumerate() {
        *slot = (i < held).then(|| ItemStack::new_block(block::STONE, 2));
    }
}

/// One look at the shelf on world day 0, as the shared machine phase takes it.
fn look(world: &mut World) {
    crate::shelf::tick(world, 0, &mut Vec::new());
}

// ── A world from before the field ───────────────────────────────────────────

/// A world saved before field 64 (footer 72, 63 fields, a `world_meta.json` with no pace)
/// opens with no turn: no Place, no pace, nothing to offer (T §2.4), and its next save
/// writes no carrier.
#[test]
fn a_world_saved_before_places_loads_with_no_turn() {
    let _root = WorldsRootGuard::new("places-before");
    let mut s = GameServer::new(0, "old".into(), 42);
    s.world.place_player_block(5, 64, 5, block::STONE);
    s.try_save().unwrap();

    // The world this build wrote, cut back to what footer 72 held: no field 65, and field 64 was one
    // None byte.
    let path = world_dir("old").join("world.dat");
    let bytes = std::fs::read(&path).unwrap();
    let (body, version) = split_save_footer(&bytes);
    assert_eq!(version, Some(crate::save_format::SAVE_FORMAT_VERSION));
    let mut body = crate::save::body_before_plan_keep(body);
    assert_eq!(body.pop(), Some(0), "a pace-0 world with no machine writes field 64 as None");
    body.extend_from_slice(&footer_bytes(72));
    std::fs::write(&path, body).unwrap();
    // And a meta with no `pace` key at all.
    let mut meta = serde_json::to_value(WorldMeta::new("old")).unwrap();
    meta.as_object_mut().unwrap().remove("pace").expect("the meta writes a pace");
    meta["seed"] = 42.into();
    meta["worldgen_version"] = s.world.generator.version().into();
    std::fs::write(world_dir("old").join("world_meta.json"), serde_json::to_vec(&meta).unwrap()).unwrap();

    assert!(save::world_open_refusal("old").is_none(), "an older footer is not refused");
    assert_eq!(save::peek_world_meta("old").unwrap().pace, 0, "serde default 0");
    let (old, damaged) = save::read_world_save_reporting(&std::fs::read(&path).unwrap()).unwrap();
    assert!(!damaged && old.places.is_none());

    let mut back = GameServer::new(0, "old".into(), 42);
    back.initial_load().unwrap();
    assert_eq!(back.world.pace, 0);
    assert_eq!(back.world.places, Places::default(), "no Place, the first incarnation next");
    assert_eq!(back.world.get_block(5, 64, 5), block::STONE, "and the world is as it was");
    for _ in 0..3 {
        back.tick();
    }
    back.try_save().unwrap();
    let again = saved_world_save("old");
    assert!(again.places.is_none(), "still no carrier");
    assert_eq!(split_save_footer(&std::fs::read(&path).unwrap()).1, Some(crate::save_format::SAVE_FORMAT_VERSION));
}

// ── The carrier, and when it is there ───────────────────────────────────────

/// `Some` when the pace is not 0 (even with no Place), and when a machine or a crew is held at
/// any pace; never for the Shelf baselines alone; the keg lighters only where the pace is not 0.
#[test]
fn the_presence_rule_of_field_64() {
    use crate::places_save::capture;
    let key = AuthorKey::Npub("npub1lighter".into());
    let mut w = World::new();
    assert!(capture(&w).is_none(), "pace 0, nothing held");

    w.shelf_days.insert(POS, DayMark { day: 0, start_fill: 127 });
    assert!(capture(&w).is_none(), "the Shelf baselines alone never write it");

    w.places.lighters.insert((1, 64, 1), key.clone());
    assert!(capture(&w).is_none(), "nor a lighter at pace 0");

    w.pace = 1;
    let sprint = capture(&w).expect("a pace not 0 carries itself, with no Place yet");
    assert_eq!((sprint.pace, sprint.places.len(), sprint.shelf_days.len(), sprint.lighters.len()), (1, 0, 1, 1));

    w.pace = 0;
    w.places.crews.insert((9, 64, 9));
    let crews = capture(&w).expect("a crew is carried at pace 0");
    assert_eq!((crews.pace, crews.crews.clone()), (0, vec![(9, 64, 9)]));
    assert!(crews.lighters.is_empty(), "the lighters are written only where the pace is not 0");
    assert_eq!(crews.shelf_days.len(), 1, "the baselines ride along once there is a carrier");

    // Every list is sorted, whatever order the world made them in.
    w.pace = 2;
    w.places.places.insert(PlaceKey::new(5, 5), a_place(5, 5));
    w.places.places.insert(PlaceKey::new(-4, 9), a_place(-4, 9));
    w.places.machines.insert((9, 64, 9), a_machine());
    w.places.machines.insert((-2, 64, 0), a_machine());
    w.shelf_days.insert((-8, 70, 1), DayMark { day: 0, start_fill: 40 });
    let full = capture(&w).unwrap();
    assert_eq!(full.places.iter().map(|p| p.key).collect::<Vec<_>>(), vec![(-4, 9), (5, 5)]);
    assert_eq!(full.machines.iter().map(|m| m.cell).collect::<Vec<_>>(), vec![(-2, 64, 0), (9, 64, 9)]);
    assert_eq!(full.shelf_days.iter().map(|d| d.cell).collect::<Vec<_>>(), vec![(-8, 70, 1), POS]);
}

/// Pace 0 and one machine row: the carrier is written, and read back whole. The same world
/// without the row writes none.
#[test]
fn a_pace_zero_world_with_a_machine_row_keeps_its_carrier() {
    let _root = WorldsRootGuard::new("places-machine");
    let mut s = GameServer::new(0, "m".into(), 42);
    s.world.place_player_block(5, 64, 5, block::STONE);
    s.try_save().unwrap();
    assert!(saved_world_save("m").places.is_none(), "pace 0 and no row: no carrier");

    // The row's cell holds its Works block (a restore drops a record whose cell does not, T §11.2).
    s.world.set_block(4, 64, 4, block::SAWMILL);
    s.world.places.machines.insert((4, 64, 4), a_machine());
    s.world.places.lighters.insert((6, 64, 6), AuthorKey::Npub("npub1x".into()));
    s.try_save().unwrap();
    let saved = saved_world_save("m").places.expect("a machine row alone writes the carrier");
    assert_eq!((saved.pace, saved.places.len(), saved.machines.len()), (0, 0, 1));
    assert!(saved.lighters.is_empty(), "a keg's lighter is written only where the pace is not 0");

    let mut back = GameServer::new(0, "m".into(), 42);
    back.initial_load().unwrap();
    assert_eq!(back.world.places.machines.get(&(4, 64, 4)), Some(&a_machine()), "restored");
    assert_eq!(back.world.pace, 0);
    // And a second save of the restored world writes the same field.
    back.try_save().unwrap();
    assert_eq!(saved_world_save("m").places, Some(saved));
}

/// A world with a turn saves its whole table and loads it back, and a save of the loaded world
/// is the same bytes.
#[test]
fn the_place_table_survives_a_save_and_a_save_of_the_restore_is_the_same() {
    let _root = WorldsRootGuard::new("places-roundtrip");
    let mut s = GameServer::new(0, "r".into(), 42);
    s.world.pace = 2;
    s.world.place_player_block(5, 64, 5, block::STONE);
    s.world.places.lived_ticks = 12_345;
    s.world.places.next_incarnation = 3;
    s.world.places.scan_after = Some(PlaceKey::new(5, 5));
    s.world.places.places.insert(PlaceKey::new(5, 5), a_place(5, 5));
    s.world.places.places.insert(PlaceKey::new(-4, 9), a_place(-4, 9));
    // Each Place's Hearth stands in its chunk: the restore check (T §11.2) takes a Hearth cell whose
    // column has no chunk as missing.
    for (cx, cz) in [(5, 5), (-4, 9)] {
        s.world.place_player_block(cx * 16 + 8, 64, cz * 16 + 8, block::HEARTH);
    }
    // Tier 3 S7: a restore keeps a crew row only beside its own Survival anchor, so the row has one.
    s.world.construction_anchors.insert(
        (1, 64, 1),
        crate::plan::ConstructionAnchorData {
            is_creative_build: false,
            ..super::plan_keep::anchor_data(crate::plan::PlanData::debug_3x3_stone(), (1, 64, 1))
        },
    );
    s.world.places.crews.insert((1, 64, 1));
    s.try_save().unwrap();
    let first = saved_world_save("r");
    let places = first.places.clone().expect("written");
    assert_eq!((places.pace, places.lived_ticks, places.next_incarnation), (2, 12_345, 3));

    let mut meta = WorldMeta::new("r");
    meta.pace = 2;
    meta.seed = 42;
    meta.worldgen_version = s.world.generator.version();
    save::save_world_meta("r", &meta).unwrap();
    let mut back = GameServer::new(0, "r".into(), 42);
    back.initial_load().unwrap();
    assert_eq!(back.world.pace, 2, "from the meta");
    assert_eq!(back.world.places.places.len(), 2);
    assert_eq!(back.world.places.lived_ticks, 12_345);
    assert_eq!(back.world.places.scan_after, Some(PlaceKey::new(5, 5)));
    assert_eq!(back.world.places.places[&PlaceKey::new(5, 5)], a_place(5, 5));
    assert_eq!(
        bincode::serialize(&crate::places_save::capture(&back.world)).unwrap(),
        bincode::serialize(&first.places).unwrap(),
        "the restored table saves to the same bytes"
    );
}

/// A torn `world_meta.json` is rebuilt from `world.dat`, and the pace comes from the Places carrier.
#[test]
fn a_torn_meta_gets_its_pace_back_from_the_places_field() {
    let _root = WorldsRootGuard::new("places-torn");
    for pace in [1u8, 3] {
        let name = format!("torn{pace}");
        let mut s = GameServer::new(0, name.clone(), 42);
        s.world.pace = pace;
        s.world.place_player_block(5, 64, 5, block::STONE);
        s.try_save().unwrap();
        let mut meta = WorldMeta::new(&name);
        meta.pace = pace;
        meta.seed = 42;
        meta.worldgen_version = s.world.generator.version();
        save::save_world_meta(&name, &meta).unwrap();
        assert_eq!(save::peek_world_meta(&name).unwrap().pace, pace, "before the tear");

        std::fs::write(world_dir(&name).join("world_meta.json"), b"{\"display_name\": \"to").unwrap();
        let rebuilt = save::peek_world_meta(&name).expect("a torn meta is rebuilt from world.dat");
        assert_eq!(rebuilt.pace, pace, "the pace came back from field 64");
        assert_eq!(rebuilt.seed, 42);
    }
    // A world with no carrier is rebuilt with no turn.
    let mut s = GameServer::new(0, "torn0".into(), 42);
    s.world.place_player_block(5, 64, 5, block::STONE);
    s.try_save().unwrap();
    std::fs::write(world_dir("torn0").join("world_meta.json"), b"{").unwrap();
    assert_eq!(save::peek_world_meta("torn0").unwrap().pace, 0);
}

// ── The Shelf baselines ─────────────────────────────────────────────────────

/// Only a Commons Shelf takes its baseline back, and only one a Shelf can have; any other row is
/// a warned drop and nothing else changes.
#[test]
fn a_shelf_baseline_is_restored_only_onto_a_shelf() {
    use crate::places::saved::{SavedPlaces, SavedShelfDay};
    let row = |cell, start_fill| SavedShelfDay { cell, day: 4, start_fill };
    let mut save = save::minimal_world_save_for_tests(1);
    save.places = Some(SavedPlaces {
        pace: 2,
        lived_ticks: 0,
        next_incarnation: 1,
        scan_after: None,
        places: Vec::new(),
        machines: Vec::new(),
        crews: Vec::new(),
        shelf_days: vec![row(POS, 100), row((9, 70, 9), 100), row((3, 71, 3), 100), row((4, 70, 4), 200)],
        lighters: Vec::new(),
    });
    let mut w = World::new();
    put_a_shelf(&mut w, 5);
    w.set_block(4, 70, 4, block::COMMONS_SHELF);
    w.set_block(3, 71, 3, block::STONE);
    save::apply_world_save_state(&mut w, &save);
    assert_eq!(w.shelf_days.len(), 1, "the other rows are dropped");
    assert_eq!(w.shelf_days[&POS], DayMark { day: 4, start_fill: 100 });
    assert!(w.places.shelf_days.is_empty(), "the world's own table holds none: the baselines live beside the shelf rule");
}

/// Fill 127 at the day's first look, 80 at the save, then a withdrawal: the shelf is looted
/// as in a run that never stopped, through a save and a load and through a Keep checkpoint
/// and its restore. Without the baseline a restart would start the day at 61 and call it
/// not looted. (A 27-slot shelf has no slot count for fill 60: 13 held is 61, 12 is 56; both
/// are "half of 127 or less".)
#[test]
fn a_shelf_looted_after_a_restore_is_looted_as_in_an_uninterrupted_run() {
    let _root = WorldsRootGuard::new("places-shelf");

    // The uninterrupted run, and the same world saved at 80.
    let mut run = shelf_server("shelf-run", 2, 27);
    look(&mut run.world);
    assert_eq!(run.world.shelf_days[&POS], DayMark { day: 0, start_fill: 127 }, "the day began full");
    hold(&mut run.world, 17);
    look(&mut run.world);
    assert_eq!(run.world.meta_at(POS.0, POS.1, POS.2), 80, "fill 80, not looted");
    run.try_save().unwrap();
    assert_eq!(
        saved_world_save("shelf-run").places.expect("a pace-2 world writes its carrier").shelf_days.iter().map(|d| (d.cell, d.day, d.start_fill)).collect::<Vec<_>>(),
        vec![(POS, 0, 127)]
    );
    hold(&mut run.world, 13);
    look(&mut run.world);
    assert!(is_looted(run.world.meta_at(POS.0, POS.1, POS.2)), "the uninterrupted run: looted");

    // Saved and loaded.
    let mut back = GameServer::new(0, "shelf-run".into(), 42);
    back.initial_load().unwrap();
    assert_eq!(back.world.shelf_days[&POS], DayMark { day: 0, start_fill: 127 }, "the baseline came back");
    assert!(!is_looted(back.world.meta_at(POS.0, POS.1, POS.2)));
    hold(&mut back.world, 13);
    look(&mut back.world);
    assert!(is_looted(back.world.meta_at(POS.0, POS.1, POS.2)), "a save and a load: looted, the same");

    // Checkpointed and restored through the authority API.
    let mut h = fixture("shelf-ckpt", 0);
    h.server.world.pace = 2;
    put_a_shelf(&mut h.server.world, 27);
    look(&mut h.server.world);
    hold(&mut h.server.world, 17);
    look(&mut h.server.world);
    let bytes = persist_and_checkpoint(&mut h);
    hold(&mut h.server.world, 13);
    look(&mut h.server.world);
    assert!(is_looted(h.server.world.meta_at(POS.0, POS.1, POS.2)), "the uninterrupted run: looted");
    let mut restored = restore(&h, &bytes).expect("the checkpoint restores");
    assert_eq!(restored.world.shelf_days[&POS], DayMark { day: 0, start_fill: 127 }, "the baseline came back");
    hold(&mut restored.world, 13);
    look(&mut restored.world);
    assert!(is_looted(restored.world.meta_at(POS.0, POS.1, POS.2)), "a checkpoint and its restore: looted, the same");

    // A pace-0 world has no carrier, so its baselines stay runtime only, as built.
    let mut zero = shelf_server("shelf-zero", 0, 27);
    look(&mut zero.world);
    hold(&mut zero.world, 17);
    look(&mut zero.world);
    zero.try_save().unwrap();
    assert!(saved_world_save("shelf-zero").places.is_none());
    let mut zero_back = GameServer::new(0, "shelf-zero".into(), 42);
    zero_back.initial_load().unwrap();
    assert!(zero_back.world.shelf_days.is_empty(), "no carrier, no baseline");
}

// ── Lifetime ────────────────────────────────────────────────────────────────

/// Leave a world holding free cells, a machine record, a lighter, a crew and a Place, and enter
/// another at the same coordinates: none of it is there. A generation twin inherits none.
#[test]
fn a_new_world_entered_at_the_same_coordinates_holds_no_places() {
    let key = PlaceKey::new(0, 0);
    let mut w = World::new();
    w.pace = 2;
    put_a_shelf(&mut w, 27);
    look(&mut w);
    w.places.lived_ticks = 777;
    w.places.next_incarnation = 5;
    w.places.scan_after = Some(key);
    w.places.places.insert(key, a_place(0, 0));
    w.places.machines.insert((2, 64, 2), a_machine());
    w.places.crews.insert((3, 64, 3));
    w.places.lighters.insert((4, 64, 4), AuthorKey::Npub("npub1l".into()));
    w.free_cells.insert((0, 4, 0), [u64::MAX; crate::chunk::PLACED_WORDS]);
    assert!(!w.shelf_days.is_empty());

    // A generation twin keeps configuration only.
    let twin = w.generation_twin();
    assert_eq!(twin.places, Places::default());
    assert!(twin.free_cells.is_empty() && twin.shelf_days.is_empty() && twin.places_memo.len() == 0);

    // The world is left (`World::clear`) and another is entered at the same coordinates.
    w.clear();
    assert_eq!(w.places, Places::default(), "the Place table, the machines, the crews, the lighters and the counters");
    assert!(w.free_cells.is_empty() && w.shelf_days.is_empty() && w.places_memo.len() == 0);
    put_a_shelf(&mut w, 3);
    save::apply_world_save_state(&mut w, &save::minimal_world_save_for_tests(9));
    assert!(w.places.place_at_column(0, 0).is_none(), "no Place at the same coordinates");
    assert!(w.places.machines.is_empty() && w.places.crews.is_empty() && w.places.lighters.is_empty());
    assert_eq!(w.places.next_incarnation, 1);
    assert!(w.free_cells.is_empty());
    assert!(w.shelf_days.is_empty(), "the new world's shelf starts its day afresh");
}

/// The digest sees the Place table, so a Keep's twin and checkpoint cannot disagree about it.
#[test]
fn the_digest_sees_the_place_table() {
    let mut s = GameServer::new(0, "digest".into(), 42);
    s.world.pace = 2;
    let before = s.sim_digest();
    s.world.places.places.insert(PlaceKey::new(0, 0), a_place(0, 0));
    let with_place = s.sim_digest();
    assert_ne!(before, with_place);
    s.world.places.places.get_mut(&PlaceKey::new(0, 0)).unwrap().life = 600;
    assert_ne!(with_place, s.sim_digest(), "Life is state");
    let before_pace = s.sim_digest();
    s.world.pace = 3;
    assert_ne!(before_pace, s.sim_digest(), "and so is the pace");
}

// ── The pace through copies (T §2.2) ────────────────────────────────────────

/// A fork is the same world on a new folder, and the Place table in its copied `world.dat` runs on
/// the pace its metadata names: `save::fork_world` carries the source's pace over, for every pace.
#[test]
fn a_forked_world_keeps_its_pace() {
    let _root = WorldsRootGuard::new("pace-fork");
    for pace in 0..=save::PACE_MAX {
        let folder = format!("source{pace}");
        let mut meta = WorldMeta::new(&folder);
        meta.pace = pace;
        save::write_world_folder(&folder, &meta, &save::minimal_world_save_for_tests(3), &World::new()).unwrap();
        let fork = save::fork_world(&folder, &format!("Source {pace}")).expect("the world forks");
        assert_ne!(fork, folder);
        assert_eq!(save::peek_world_meta(&fork).expect("the fork's meta reads").pace, pace, "pace {pace}");
        assert_eq!(save::load_world_meta(&folder).pace, pace, "the source is untouched");
    }
}
