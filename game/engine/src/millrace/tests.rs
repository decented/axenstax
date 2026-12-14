//! Play the small site on real terrain. The railway and town exercises supply late-game Places.
//! Nothing in the start, the repairs or the operating mill turns a rung for the player.

use super::*;
use crate::block::BlockRegistry;
use crate::hands::Hand;
use crate::places::state::{FULL, Rung};
use crate::sim_clock::MACHINE_BEAT;
use crate::test_harness::{TestConfig, TestHost};
use crate::test_integration::places::{FOUNDER, place_hearth};
use crate::{cart, chunk_stream, places, save, spawn_safety, world_archive};
use glam::Vec3;

mod grove;
mod itinerary;
mod paths;
mod quarry_walk;
mod sail_beds;
mod sightlines;
mod slipway;
mod survey;
mod town;

fn new_world() -> (WorldMeta, SpawnPref) {
    let mut meta = WorldMeta::new(NAME);
    meta.world_type = OPTION.into();
    meta.commands_enabled = false;
    meta.pace = 2;
    meta.time_lock = "night".into();
    meta.mobs_enabled = false;
    let pref = configure_new(&mut meta, SpawnPref::NearVillage);
    (meta, pref)
}

fn read(world: &World, at: Cell) -> BlockId {
    let (x, y, z) = cell(at);
    world.get_block(x, y, z)
}

fn feet(at: Cell) -> Vec3 {
    let (x, y, z) = cell(at);
    Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5)
}

#[test]
fn only_the_create_choice_requests_a_crossing_once() {
    let (mut meta, mut pref) = new_world();
    assert_eq!(meta.world_type, "normal");
    assert_eq!(meta.seed, SEED);
    assert_eq!(meta.worldgen_version, Generator::V4.version());
    assert_eq!(meta.time_lock, "cycle");
    assert!(meta.mobs_enabled && !meta.satoshi_enabled && !meta.keep_inventory);
    assert_eq!(meta.pace, 2);
    assert!(!meta.commands_enabled);
    assert!(!SpawnPref::all().contains(&pref));
    assert!(take_request(&mut pref));
    assert_eq!(pref, SpawnPref::Default);
    assert!(!take_request(&mut pref));
    // Even the very same name, seed and rules without the transient choice do nothing.
    let before = serde_json::to_value(&meta).unwrap();
    let mut normal = configure_new(&mut meta, SpawnPref::InForest);
    assert!(!take_request(&mut normal));
    assert_eq!(normal, SpawnPref::InForest);
    assert_eq!(serde_json::to_value(&meta).unwrap(), before);
    meta.mark_creative();
    meta.world_type = OPTION.into();
    assert_eq!(configure_new(&mut meta, SpawnPref::Default), SpawnPref::Default);
}

/// The guide character stays out of the Crossing, so its signs say a Hearth is how to settle and what makes one. Each
/// sign is whole: a longer text would be cut off without a word.
#[test]
fn the_signs_tell_a_newcomer_how_to_settle() {
    let h = start();
    let words = |at: Cell| h.world().sign_at(cell(at)).expect("a sign").text.replace('\n', " ");
    let bothy = words(BOTHY_SIGN);
    assert!(bothy.starts_with(NAME) && bothy.ends_with("To settle, craft a Hearth and Use it."), "{bothy}");
    let quarry = words((12, 2, 14));
    assert!(quarry.ends_with("8 round a campfire make a Hearth."), "{quarry}");
}

/// Stop at the loader's pregen boundary. Geography checks need the
/// actual tree cover, shore and slopes before the first edit.
fn generated() -> TestHost {
    let (meta, _) = new_world();
    let mut host = TestHost::start_seeded(
        TestConfig {
            generator: Generator::V4,
            seed: SEED,
            ..TestConfig::default()
        },
        1,
    );
    let s = &mut host.server;
    s.world.apply_meta_rules(&meta);
    assert!(
        !install(&mut s.world, &mut s.ecs, &s.biome_gen),
        "no writes before pregen"
    );
    let columns = chunk_stream::spawn_pregen_columns(&s.world, &s.biome_gen);
    for (cx, cz) in columns {
        s.world.generate_column(cx, cz, &s.biome_gen);
    }
    host
}

fn start() -> TestHost {
    let mut host = generated();
    let s = &mut host.server;
    let columns = chunk_stream::spawn_pregen_columns(&s.world, &s.biome_gen);
    let seam = (MILL.0, MILL.1 - 1, MILL.2);
    let foundation = read(&s.world, seam);
    assert_eq!(foundation, block::STONE);
    assert!(
        install(&mut s.world, &mut s.ecs, &s.biome_gen),
        "site unavailable, block entities at {:?}",
        s.world.block_entities.keys().collect::<Vec<_>>()
    );
    assert_eq!(read(&s.world, seam), foundation);
    assert!(works::stone_mill_stands_on_natural_stone(&s.world, cell(MILL)));
    for at in [STORE, HOME, JETTY, RIM, WHEEL, MILL, STOPPER, shore::HATCH] {
        let (x, y, z) = cell(at);
        assert!(!s.world.is_placed(x, y, z));
        assert!(!s.world.is_free_cell(x, y, z));
        assert!(s.world.author_at(x, y, z).is_none());
    }
    for (cx, cz) in columns {
        s.water.register_column_sources(cx, cz, &s.world);
    }
    host
}

fn can_aim(h: &TestHost, from: Cell, at: Cell) {
    let w = h.world();
    let r = &h.server.registry;
    assert!(spawn_safety::can_stand_exactly(w, r, feet(from)), "footing at {from:?}");
    let eye = crate::physics::Player::new(feet(from)).eye_pos();
    let aim = (feet(at) + 0.5 * Vec3::Y - eye).normalize();
    let (x, y, z) = cell(at);
    let hit = crate::raycast::cast_ray(eye, aim, 4.5, w, r);
    assert_eq!(
        hit.map(|hit| hit.block_pos),
        Some([x, y, z]),
        "from {from:?} towards {at:?}"
    );
}

#[test]
fn shelter_and_both_banks_are_reachable_without_a_bridge_or_an_item() {
    let mut h = start();
    let registry = &h.server.registry;
    assert_eq!(
        chunk_stream::world_spawn_point(h.world(), &h.server.biome_gen),
        feet(START)
    );
    assert!(crate::support::settle(&mut h.server.world, registry).is_empty());
    assert!(h.world().campfire_at(cell(FIRE)).unwrap().is_lit());
    assert_eq!(read(h.world(), (-4, 6, 1)), block::SPRUCE_PLANKS);
    can_aim(&h, (0, 1, 0), BOTHY_SIGN);
    can_aim(&h, (-2, 1, 1), STORE);
    can_aim(&h, (-4, 1, 1), FIRE);
    can_aim(&h, (6, 3, 19), STOPPER);
    can_aim(&h, (11, -1, 17), OUTPUT);
    can_aim(&h, (1, 1, 12), (1, 0, 13));
    can_aim(&h, (3, 1, 12), (3, 0, 13));
    for n in [7, 8] {
        assert_eq!(read(h.world(), (0, 0, n)), block::AIR);
        assert_eq!(read(h.world(), (2, 1, n)), block::AIR);
        assert_eq!(read(h.world(), (2, -3, n)), block::WATER);
    }

    // Walk the grassy west bank, under the low roof and out along the top road. No swim,
    // equipment or leap across the missing span, at most a single step up or down at a time.
    let mut here = START;
    for (x, n) in [
        (1, 0),
        (-4, 0),
        (-4, -2),
        (-8, -2),
        (-8, -1),
        (-8, 2),
        (-12, 2),
        (-12, 12),
        (-8, 12),
        (-8, 10),
        (-8, 12),
        (4, 12),
        (4, 15),
        (6, 15),
        (6, 16),
        (6, 19),
    ] {
        while here.0 != x || here.2 != n {
            let nx = here.0 + (x - here.0).signum();
            let nn = here.2 + (n - here.2).signum();
            here = [here.1, here.1 + 1, here.1 - 1]
                .into_iter()
                .map(|y| (nx, y, nn))
                .find(|&at| spawn_safety::can_stand_exactly(h.world(), registry, feet(at)))
                .unwrap_or_else(|| panic!("no dry step from {here:?} towards ({x}, {n})"));
        }
    }

    let eye = crate::physics::Player::new(feet((-8, 0, 10))).eye_pos();
    assert!(crate::fishing::finds_water(
        eye,
        Vec3::new(0.0, -1.75, 1.0).normalize(),
        |x, y, z| h.world().is_water(x, y, z)
    ));
}

fn run_mill(world: &mut World, registry: &BlockRegistry, from: u64, ticks: u64) {
    for now in from + 1..=from + ticks {
        power::power_tick(world, now, &[], crate::wind::WindSample::CALM, registry);
        if now % MACHINE_BEAT == 0 {
            places::mill::tick(world, now, &mut Vec::new());
        }
    }
}

fn open_mill(h: &mut TestHost) {
    let (sx, sy, sz) = cell(SOURCE);
    assert!(h.server.water.is_source(sx, sy, sz));
    run_mill(&mut h.server.world, &h.server.registry, 0, 100);
    assert_eq!(read(h.world(), WHEEL), block::WATER_WHEEL);
    assert_eq!(read(h.world(), LIGHT), block::ELECTRIC_LAMP);
    assert_eq!(h.world().chest_at(cell(OUTPUT)).unwrap().occupied(), 0);
    assert_eq!(h.world().places.machines[&cell(MILL)].last_output_tick, None);

    let pick = h.server.world.chest_at_mut(cell(STORE)).unwrap().slots[2].take();
    h.server.players[0].inventory.set_slot(0, pick);
    assert_eq!(h.break_held(cell(STOPPER)).replacement, block::AIR);
    let (x, y, z) = cell(STOPPER);
    let s = &mut h.server;
    s.water.notify_block_removed(x, y, z, &s.world);
    for _ in 0..8 {
        s.water.tick_spread(&mut s.world);
    }
    assert!(power::has_current_neighbour(&s.world, cell(WHEEL)));
    run_mill(&mut s.world, &s.registry, 100, 112);
    assert_eq!(read(&s.world, WHEEL), block::WATER_WHEEL_TURNING);
    assert_eq!(read(&s.world, LIGHT), block::ELECTRIC_LAMP_LIT);
    assert_eq!(read(&s.world, (9, -2, 16)), block::CABLE_LIT);
}

#[test]
fn one_real_current_produces_cobble_and_survives_a_save_and_an_export() {
    let mut h = start();
    let lip = (2, 1, 6);
    roll(&mut h, HOME, Vec3::NEG_Z, lip);
    open_mill(&mut h);
    let s = &mut h.server;
    assert_eq!(
        s.world.chest_at(cell(OUTPUT)).unwrap().slots[0],
        Some(ItemStack::new_block(block::COBBLESTONE, 1))
    );
    assert!(s.world.places.machines[&cell(MILL)].last_output_tick.is_some());
    assert!(s.world.places.places.is_empty());
    assert_eq!(s.world.places.lived_ticks, 0);
    assert!(!places::free_here(&s.world, cell(MILL), block::COBBLESTONE));
    // Carry the actual open flap through the same column push and both archives.
    slipway::toggle(&mut s.world);
    check_push(&s.world, &s.registry);

    // An altered roof must stay altered on a return or a shared copy.
    let roof = (13, 4, 9);
    can_aim(&h, (13, 1, 9), roof);
    assert_eq!(read(h.world(), roof), block::SLATE);
    assert_eq!(h.break_held(cell(roof)).replacement, block::AIR);
    let s = &mut h.server;
    let mut player = crate::player_slot::PlayerSlot::new(0, feet(START), 1.0);
    player.inventory.set_slot(0, s.players[0].inventory.take_slot(0));
    let carts = save::carts_to_saved(&s.ecs);
    let save = save::try_build_world_save(&s.world, &[player], SEED, &carts, &[], None, None).unwrap();
    let (meta, _) = new_world();
    let owned = world_archive::pack_world(&meta, &save, &s.world, &[]).unwrap();
    let share = world_archive::pack_world_for_export(&meta, save, &s.world, &[]).unwrap();
    for (bytes, import) in [(owned, false), (share, true)] {
        let mut after = World::new();
        let (meta, save, _) = if import {
            world_archive::unpack_world_for_import(&bytes, &mut after)
        } else {
            world_archive::unpack_world_to_play(&bytes, &mut after)
        }
        .unwrap();
        assert_eq!(meta.world_type, "normal");
        assert_eq!(save.carts.len(), 1);
        assert_eq!(save.carts[0].data.cell, cell(lip));
        after.apply_meta_rules(&meta);
        save::apply_world_save_state(&mut after, &save);
        assert_eq!(after.places.machines[&cell(MILL)], s.world.places.machines[&cell(MILL)]);
        assert!(after.chest_at(cell(STORE)).unwrap().slots[2].is_none());
        let mut empty = hecs::World::new();
        assert!(
            !install(&mut after, &mut empty, &s.biome_gen),
            "refuse to replace an occupied site"
        );
        assert!(empty.is_empty());
        assert_eq!(read(&after, STOPPER), block::WATER);
        slipway::check_open(&after);
        sail_beds::check_stem(&after, shore::BLIGHT);
        assert_eq!(read(&after, roof), block::AIR);
        assert_eq!(read(&after, (12, 4, 9)), block::SLATE);
        for x in [12, 13] {
            let eye = crate::physics::Player::new(feet((x, 1, 9))).eye_pos();
            assert_eq!(crate::rain::exposed(&after, &s.registry, eye), x == roof.0);
        }
        run_mill(&mut after, &s.registry, 212, 100);
        assert_eq!(
            after.chest_at(cell(OUTPUT)).unwrap().slots[0],
            Some(ItemStack::new_block(block::COBBLESTONE, 2))
        );
    }
}

fn check_push(host: &World, registry: &BlockRegistry) {
    use crate::protocol;
    let mut intake = crate::chunk_intake::ChunkIntake::default();
    let mut joined = World::new();
    let mut loaded = ahash::AHashSet::new();
    let mut columns = std::collections::BTreeSet::new();
    let marks = [
        WHEEL, LIGHT, MILL, OUTPUT, STOPPER, HOME, FIRE, BOTHY_SIGN, JETTY, RIM,
        (-9, -1, 6), (-8, -4, 8), (-9, 4, 6), (-11, 10, 8),
        (12, 4, 9), (13, 4, 10), (11, 1, 6), (10, 0, 4),
        shore::HATCH, (-14, 2, -15), (-20, -4, -13),
        shore::BLIGHT, shore::BEDS_SIGN, (-14, -3, -6), (-13, -4, -7),
    ];
    for at in marks {
        let (x, y, z) = cell(at);
        let (cx, cy, cz) = World::block_to_chunk(x, y, z);
        assert!(host.section_edited(cx, cy, cz));
        columns.insert((cx, cz));
    }
    for (cx, cz) in columns {
        for cy in 0..=crate::world::MAX_CHUNK_Y {
            for raw in crate::chunk_push::build_chunk_packets(host, (cx, cy, cz)) {
                let (_, payload) = protocol::deserialize_header(&raw).unwrap();
                let pkt = protocol::safe_deserialize(payload).unwrap();
                intake.apply(&mut joined, &mut loaded, registry, &pkt);
            }
        }
        assert!(loaded.contains(&(cx, cz)));
    }
    for at in marks {
        assert_eq!(read(&joined, at), read(host, at), "joined site {at:?}");
    }
    let (x, y, z) = cell((13, 4, 10));
    assert_eq!(joined.meta_at(x, y, z), host.meta_at(x, y, z));
    let sign = joined.sign_at(cell(BOTHY_SIGN)).unwrap();
    assert_eq!(sign.writer, Some(crate::writing::Writer::Game));
    assert!(sign.text.contains(NAME));
    assert!(joined.places.machines.is_empty(), "the owner runs the machine");
    slipway::check_open(&joined);
    sail_beds::check_stem(&joined, shore::BLIGHT);
    let beds = joined.sign_at(cell(shore::BEDS_SIGN)).unwrap();
    assert_eq!(beds.writer, Some(crate::writing::Writer::Game));
    assert!(beds.text.contains("canvas"));
}

fn roll(h: &mut TestHost, from: Cell, towards: Vec3, stop: Cell) {
    let (x, y, z) = cell(from);
    let id = h.dispatch_cart(x, y, z, towards).expect("parked cart");
    for _ in 0..400 {
        cart::tick_carts(&mut h.server.ecs, &mut h.server.world);
        if h.cart_data(id).speed == 0.0 {
            assert_eq!(h.cart_data(id).cell, cell(stop), "cart from {from:?}");
            return;
        }
    }
    panic!("cart from {from:?} never parked");
}

#[test]
fn a_real_cart_carries_supplies_either_way_and_still_parks_at_a_fork_in_plenty() {
    let mut h = start();
    let lip = (2, 1, 6);
    let fork = (2, 1, 13);
    let left = (1, 1, 13);
    let right = (3, 1, 13);
    let freight = (3, 1, 0);
    roll(&mut h, HOME, Vec3::NEG_Z, lip);
    roll(&mut h, lip, Vec3::Z, HOME);
    assert_eq!(h.world().chest_at(cell(STORE)).unwrap().occupied(), 5);
    for slot in 0..2 {
        let stack = h.server.world.chest_at_mut(cell(STORE)).unwrap().slots[slot].take();
        h.server.players[0].inventory.set_slot(slot, stack);
    }
    h.server.players[0].hotbar_slot = 0;
    // The near west edge is optional. All three lanes of the main breach
    // and the torn edge can be repaired from the original ten boards.
    for n in 4..=6 {
        assert_eq!(
            h.place_held(Hand::Main, cell((0, 0, n)), &FOUNDER),
            Some((block::OAK_PLANKS, false))
        );
    }
    for n in [7, 8] {
        for x in 0..=2 {
            assert_eq!(
                h.place_held(Hand::Main, cell((x, 0, n)), &FOUNDER),
                Some((block::OAK_PLANKS, false))
            );
        }
    }
    assert_eq!(h.server.players[0].inventory.slot(0).unwrap().count, 1);
    h.server.players[0].hotbar_slot = 1;
    for n in [7, 8] {
        assert_eq!(
            h.place_held(Hand::Main, cell((2, 1, n)), &FOUNDER),
            Some((TRACK, false))
        );
    }
    assert_eq!(h.server.players[0].inventory.slot(1).unwrap().count, 4);
    roll(&mut h, HOME, Vec3::NEG_Z, fork);
    roll(&mut h, fork, Vec3::Z, HOME);

    // A player founds an ordinary Place. Neither the infrastructure nor that act grants free rails.
    place_hearth(&mut h.server.world, cell((-4, 1, 2)), &FOUNDER).unwrap();
    assert!(!places::free_here(h.world(), cell(right), TRACK));
    assert_eq!(h.place_held(Hand::Main, cell(right), &FOUNDER), Some((TRACK, false)));
    let parcel = h.server.world.chest_at_mut(cell(STORE)).unwrap().slots[3]
        .take()
        .unwrap();
    assert_eq!(parcel, ItemStack::new_material(MaterialId::Bread, 2));
    h.server.world.chest_at_mut(cell(freight)).unwrap().slots[0] = Some(parcel.clone());
    roll(&mut h, HOME, Vec3::NEG_Z, RIM);
    assert_eq!(
        h.world().chest_at(cell((12, 2, 13))).unwrap().slots[0].as_ref(),
        Some(&parcel)
    );
    assert_eq!(h.world().chest_at(cell(OUTPUT)).unwrap().occupied(), 0);
    roll(&mut h, RIM, Vec3::NEG_X, HOME);
    assert_eq!(
        h.world().chest_at(cell(freight)).unwrap().slots[0].as_ref(),
        Some(&parcel)
    );
    h.break_held(cell(right));

    // Advance only this test fixture to the late game, so the choice can be tried with free
    // rails. Keep testing the real held pattern, free bit, absence of a drop and depot transfer.
    let place = h.server.world.places.places.values_mut().next().unwrap();
    place.life_known = true;
    place.life = 1000;
    for rung in [Rung::Food, Rung::Wood, Rung::Stone, Rung::Iron] {
        place.rungs[rung.index()].progress = FULL;
        place.rungs[rung.index()].relatch();
    }
    let pattern = h.server.players[0].inventory.slot(1).unwrap().clone();
    assert_eq!(h.place_held(Hand::Main, cell(left), &FOUNDER), Some((TRACK, true)));
    roll(&mut h, HOME, Vec3::NEG_Z, JETTY);
    assert_eq!(
        h.world().chest_at(cell((-10, 0, 13))).unwrap().slots[0].as_ref(),
        Some(&parcel)
    );
    roll(&mut h, JETTY, Vec3::X, HOME);
    assert_eq!(h.place_held(Hand::Main, cell(right), &FOUNDER), Some((TRACK, true)));
    assert_eq!(h.server.players[0].inventory.slot(1), Some(&pattern));
    roll(&mut h, HOME, Vec3::NEG_Z, fork);
    assert!(h.break_held(cell(left)).drops.is_empty());
    roll(&mut h, fork, Vec3::X, RIM);
    assert_eq!(
        h.world().chest_at(cell((12, 2, 13))).unwrap().slots[0].as_ref(),
        Some(&parcel)
    );
}

mod shots;
