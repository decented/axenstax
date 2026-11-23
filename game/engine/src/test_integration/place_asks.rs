//! Tier 3 S5 (decision 8) — the closed asks on the authority: `Place.closed_asks`, set at each recount
//! from every ask shown until then whose own condition (`land::ask_holds`) no longer holds, kept until the
//! next recount, never saved, cleared when a Removed Place is revived and kept when a village Place gets
//! its Hearth back. The Place view, the joiners and the boards' rows are other tests'.
//!
//! The cheap rig is a Steady authority with no terrain: grass on the Place's middle columns makes it alive
//! (the S1 farm test's ground), so it shows the Food asks 4, 5 and 6; a kitchen (a campfire with bread in
//! reach) closes ask 5. The save rig is the S1 restore-equivalence rig (`places_restore.rs`): terrain,
//! every footprint column loaded in every run, mobs off.

use glam::Vec3;

use super::authority_checkpoint::{persist_and_checkpoint, restore, sign_in};
use super::places::{break_hearth, host, lived_days, place_hearth, FOUNDER};
use crate::block;
use crate::chest::{ChestData, ChestTier};
use crate::item::{ItemStack, MaterialId};
use crate::places::hearth::Placement;
use crate::places::state::{Cell, Place, PlaceKey, PlaceKind, FOOTPRINT_COLUMNS};
use crate::places_edit::HearthEdit;
use crate::save::{self, WorldMeta, WorldsRootGuard};
use crate::site_board::{self, Job, Op};
use crate::test_harness::{TestConfig, TestHost};

const KEY: PlaceKey = PlaceKey::new(2, 2);
const HEARTH: Cell = (40, 64, 40);
const HOME: Vec3 = Vec3::new(40.5, 64.0, 42.5);

/// One Places step of real server ticks, mobs off (nothing spawns into the footprint).
fn step(h: &mut TestHost) {
    for _ in 0..20 {
        h.server.ecs.clear();
        h.tick(1);
    }
}

fn place(h: &TestHost, key: PlaceKey) -> &Place {
    &h.server.world.places.places[&key]
}

/// Run whole steps until the Place at `key` has been recounted (a recount is due every 1,200 ticks).
fn to_recount(h: &mut TestHost, key: PlaceKey) {
    let before = place(h, key).counted_tick;
    for _ in 0..70 {
        step(h);
        if place(h, key).counted_tick != before {
            return;
        }
    }
    panic!("no recount within 1,400 ticks");
}

/// The cheap rig: grass on the nine middle columns, a body at the Hearth, run until the Place is alive and
/// recounted while alive. It shows the Food asks.
fn alive_place() -> TestHost {
    let mut h = host(2);
    for x in 16..64 {
        for z in 16..64 {
            h.server.world.set_block(x, 63, z, block::GRASS);
        }
    }
    h.teleport_player(0, HOME);
    assert!(h.server.players[0].is_present_and_alive());
    place_hearth(&mut h.server.world, HEARTH, &FOUNDER).expect("a Place");
    for _ in 0..60 {
        step(&mut h);
        if place(&h, KEY).alive() {
            break;
        }
    }
    assert!(place(&h, KEY).alive(), "the grass makes it alive once Life is known");
    to_recount(&mut h, KEY);
    assert_eq!(place(&h, KEY).asks, [4, 5, 6], "alive, no crops, no kitchen, no animals: the Food asks");
    assert_eq!(place(&h, KEY).closed_asks, (1 << 1) | (1 << 2) | (1 << 3), "the Life asks shown while it was quiet closed when it came alive");
    h
}

/// A campfire with a chest of bread four blocks away: the kitchen mark (ask 5's gap closes).
fn kitchen(h: &mut TestHost) {
    h.server.world.set_block(40, 64, 46, block::CAMPFIRE);
    h.insert_chest_with(44, 64, 46, &[ItemStack::new_material(MaterialId::Bread, 3)]);
}

#[test]
fn an_ask_pushed_out_of_the_top_three_is_not_closed() {
    let mut h = alive_place();
    // At the same recount: the kitchen closes ask 5, and the Place goes quiet, so the Life asks come first
    // and push ask 6 (no third animal kind, still true) out of the top three. Life is set low by hand: the
    // grass would hold it up, and Life is not what this test is about.
    kitchen(&mut h);
    {
        let p = h.server.world.places.places.get_mut(&KEY).unwrap();
        p.life = 0;
        p.life_rem = 0;
    }
    to_recount(&mut h, KEY);
    let p = place(&h, KEY);
    assert!(p.quiet(), "quiet at the recount");
    assert!(p.asks.contains(&2) && p.asks.contains(&3), "the Life asks are shown: {:?}", p.asks);
    assert!(!p.asks.contains(&6), "ask 6 fell out of the top three: {:?}", p.asks);
    // Its gap is still open: no animal lives here (mobs are cleared every tick).
    assert!(h.server.ecs.iter().next().is_none());
    assert_eq!(p.closed_asks, 1 << 5, "only the kitchen's ask closed; falling out of the top three is not closing");
}

#[test]
fn a_closed_ask_is_ticked_until_the_next_recount() {
    let mut h = alive_place();
    kitchen(&mut h);
    to_recount(&mut h, KEY);
    let at = place(&h, KEY).counted_tick;
    assert_eq!(place(&h, KEY).asks, [4, 6, 7], "ask 7 takes the place of the closed one");
    assert_eq!(place(&h, KEY).closed_asks, 1 << 5);
    let mut steps = 0;
    while place(&h, KEY).counted_tick == at {
        assert_eq!(place(&h, KEY).closed_asks, 1 << 5, "ticked at every step until the next recount");
        step(&mut h);
        steps += 1;
        assert!(steps <= 61, "a recount is due 1,200 ticks after the last");
    }
    assert_eq!(steps, 60, "the tick lasted the whole 1,200 ticks");
    assert_eq!(place(&h, KEY).asks, [4, 6, 7]);
    assert_eq!(place(&h, KEY).closed_asks, 0, "gone at the next recount: no shown ask closed there");
}

#[test]
fn closed_asks_are_empty_after_a_reopen_a_new_incarnation_and_a_hearth_put_back() {
    // A Hearth put back: the Removed Place keeps its row, ticks included, until it is revived.
    let mut h = alive_place();
    kitchen(&mut h);
    to_recount(&mut h, KEY);
    let at = place(&h, KEY).counted_tick;
    assert_eq!(place(&h, KEY).closed_asks, 1 << 5);
    let incarnation = place(&h, KEY).incarnation;
    break_hearth(&mut h.server.world, HEARTH, Some(&FOUNDER), false).expect("the founder takes the Hearth of a Wild place");
    step(&mut h);
    assert!(place(&h, KEY).removed());
    assert_eq!(place(&h, KEY).closed_asks, 1 << 5, "a Removed row still holds its ticks");
    let edit = place_hearth(&mut h.server.world, HEARTH, &FOUNDER).expect("put back");
    assert_eq!(edit, HearthEdit::Place(Placement::Restore(KEY)));
    let p = place(&h, KEY);
    assert_eq!((p.kind, p.incarnation, p.counted_tick), (PlaceKind::Hearth, incarnation, at), "revived as it was, no recount between");
    assert_eq!(p.asks, [4, 6, 7], "the asks are kept");
    assert_eq!(p.closed_asks, 0, "and the ticks are not");

    // A new incarnation: the Removed row is forgotten after three lived days, then a Hearth founds anew.
    to_recount(&mut h, KEY);
    h.server.world.places.places.get_mut(&KEY).unwrap().closed_asks = 1 << 7; // a stale tick on the old row
    break_hearth(&mut h.server.world, HEARTH, Some(&FOUNDER), false).expect("taken again");
    step(&mut h);
    lived_days(&mut h.server.world, 4);
    step(&mut h);
    assert!(!h.server.world.places.places.contains_key(&KEY), "forgotten");
    let edit = place_hearth(&mut h.server.world, HEARTH, &FOUNDER).expect("founded again");
    assert_eq!(edit, HearthEdit::Place(Placement::Found(KEY)));
    assert!(place(&h, KEY).incarnation > incarnation, "a new incarnation");
    assert_eq!(place(&h, KEY).closed_asks, 0);

    // A reopen.
    let _root = WorldsRootGuard::new("place-asks-reopen");
    let mut a = the_run("asks-reopen");
    close_ask_2(&mut a);
    assert_eq!(place(&a, SAVED).closed_asks, 1 << 2, "ticked when saved");
    a.server.try_save().expect("the world saves");
    let b = loaded("asks-reopen");
    assert_eq!(place(&b, SAVED).asks, place(&a, SAVED).asks);
    assert_eq!(place(&b, SAVED).closed_asks, 0, "empty after the reopen");
}

// ── The save rig (the S1 restore-equivalence rig) ──────────────────────

const SEED: u32 = 4242;
const SAVED: PlaceKey = PlaceKey::new(10, 10);
const Y: i32 = 201;

fn saved_hearth() -> Cell {
    (SAVED.cx * 16 + 8, Y, SAVED.cz * 16 + 8)
}

fn saved_body() -> Vec3 {
    let c = saved_hearth();
    Vec3::new(c.0 as f32 + 2.5, Y as f32, c.2 as f32 + 2.5)
}

fn ready(mut h: TestHost) -> TestHost {
    h.server.simulates_block_machines = true;
    for i in 0..FOOTPRINT_COLUMNS {
        let (cx, cz) = SAVED.column_at(i).unwrap();
        h.server.ensure_column_loaded(cx, cz);
    }
    h
}

fn body(h: &mut TestHost) {
    let sp = &mut h.server.players[0];
    sp.connected = true;
    if !sp.is_present_and_alive() {
        sp.enter_world();
    }
    sp.player.pos = saved_body();
    sign_in(h);
}

fn start(name: &str) -> TestHost {
    ready(TestHost::start_seeded(TestConfig { seed: SEED, world_name: name.into(), do_initial_load: true, ..TestConfig::default() }, 1))
}

/// A Place on a stone platform high above the terrain, held quiet (Life known and 0; it can climb at most
/// about three a step, so it stays quiet through the test): it shows Life asks 2 and 3.
fn the_run(name: &str) -> TestHost {
    let mut h = start(name);
    let mut meta = WorldMeta::new(name);
    meta.pace = 2;
    meta.seed = SEED;
    meta.worldgen_version = h.server.world.generator.version();
    save::save_world_meta(name, &meta).unwrap();
    h.server.world.pace = 2;
    let c = saved_hearth();
    let w = &mut h.server.world;
    for x in c.0 - 3..=c.0 + 3 {
        for z in c.2 - 3..=c.2 + 3 {
            w.set_block(x, Y - 1, z, block::STONE);
        }
    }
    place_hearth(w, c, &FOUNDER).expect("a Place");
    let p = w.places.places.get_mut(&SAVED).unwrap();
    p.life_known = true;
    p.life = 0;
    body(&mut h);
    to_recount(&mut h, SAVED);
    let asks = place(&h, SAVED).asks;
    assert!(place(&h, SAVED).quiet() && asks.contains(&2) && asks.contains(&3), "the Life asks: {asks:?}");
    h
}

/// A run loaded from the world folder the save wrote.
fn loaded(name: &str) -> TestHost {
    let mut h = start(name);
    body(&mut h);
    h
}

/// A Commons Stone in the Place, then the recount: ask 2 closes.
fn close_ask_2(h: &mut TestHost) {
    let c = saved_hearth();
    h.server.world.place_player_block(c.0 + 2, Y, c.2, block::COMMONS_STONE);
    to_recount(h, SAVED);
    assert_eq!(place(h, SAVED).closed_asks, 1 << 2);
}

/// Every field of the Place but its ticks.
fn without_ticks(p: &Place) -> Place {
    Place { closed_asks: 0, ..p.clone() }
}

#[test]
fn a_save_taken_between_recounts_restores_the_same_asks_without_the_ticks_and_matches_again_at_the_next_recount() {
    let _root = WorldsRootGuard::new("place-asks-save");
    let name = "asks-save";
    let mut a = the_run(name);
    close_ask_2(&mut a);
    // Between recounts: a full Commons Shelf (ask 3's gap closes at the NEXT recount).
    step(&mut a);
    let c = saved_hearth();
    let shelf = (c.0 - 2, Y, c.2);
    a.server.world.place_player_block(shelf.0, shelf.1, shelf.2, block::COMMONS_SHELF);
    let mut chest = ChestData::for_tier(ChestTier::Shelf);
    for s in chest.slots.iter_mut() {
        *s = Some(ItemStack::new_block(block::STONE, 2));
    }
    a.server.world.insert_chest(shelf, chest);
    step(&mut a);
    let at = place(&a, SAVED).counted_tick;
    assert_eq!(place(&a, SAVED).closed_asks, 1 << 2, "the uninterrupted run is ticked when saved");
    a.server.try_save().expect("the world saves");
    let mut b = loaded(name);
    let bytes = persist_and_checkpoint(&mut a);
    let mut r = ready(TestHost::adopt(restore(&a, &bytes).expect("the checkpoint restores")));
    body(&mut r);
    for (label, other) in [("a reopen", &b), ("a checkpoint restore", &r)] {
        assert_eq!(other.server.tick_counter, a.server.tick_counter, "{label}: the clock");
        assert_eq!(place(other, SAVED).asks, place(&a, SAVED).asks, "{label}: the same asks");
        assert_eq!(place(other, SAVED).closed_asks, 0, "{label}: without the ticks");
        assert_eq!(without_ticks(place(other, SAVED)), without_ticks(place(&a, SAVED)), "{label}: every other field");
    }
    // Side by side to the next recount: every field but the ticks agrees at every step, then the ticks too.
    while place(&a, SAVED).counted_tick == at {
        step(&mut a);
        step(&mut b);
        step(&mut r);
        for (label, other) in [("a reopen", &b), ("a checkpoint restore", &r)] {
            assert_eq!(without_ticks(place(other, SAVED)), without_ticks(place(&a, SAVED)), "{label}: every other field");
        }
        assert!(a.server.tick_counter < at.unwrap() + 1_300, "the next recount comes");
    }
    assert_eq!(place(&a, SAVED).closed_asks, 1 << 3, "the Shelf closed ask 3");
    assert_eq!(place(&b, SAVED).closed_asks, 1 << 3, "a reopen: matches again");
    assert_eq!(place(&r, SAVED).closed_asks, 1 << 3, "a checkpoint restore: matches again");
}

#[test]
fn a_village_keeps_its_closed_tick_when_its_hearth_is_taken_and_replaced_between_recounts() {
    let mut h = host(2);
    // A spawn village on bare stone (no life term): a village Place, quiet, showing the Life asks.
    h.server.world.village_anchors.insert((0, 0), [40, 64, 40]);
    for x in 32..48 {
        for z in 32..48 {
            h.server.world.set_block(x, 63, z, block::STONE);
        }
    }
    h.teleport_player(0, HOME);
    step(&mut h);
    assert_eq!(place(&h, KEY).kind, PlaceKind::Village);
    for _ in 0..40 {
        step(&mut h);
    }
    to_recount(&mut h, KEY);
    assert!(place(&h, KEY).quiet() && place(&h, KEY).asks.contains(&2), "asks {:?}", place(&h, KEY).asks);
    let cell = (36, 64, 36);
    let edit = place_hearth(&mut h.server.world, cell, &FOUNDER).expect("a village hearth");
    assert_eq!(edit, HearthEdit::Place(Placement::Village(KEY)));
    h.server.world.place_player_block(44, 64, 44, block::COMMONS_STONE);
    to_recount(&mut h, KEY);
    let at = place(&h, KEY).counted_tick;
    assert_eq!(place(&h, KEY).closed_asks, 1 << 2, "the Commons Stone closed ask 2");
    // Taken and put back, between recounts.
    break_hearth(&mut h.server.world, cell, Some(&FOUNDER), true).expect("taken");
    step(&mut h);
    assert_eq!((place(&h, KEY).kind, place(&h, KEY).hearth), (PlaceKind::Village, None), "a village keeps its Place");
    let edit = place_hearth(&mut h.server.world, cell, &FOUNDER).expect("put back");
    assert_eq!(edit, HearthEdit::Place(Placement::Village(KEY)), "a Hearth attached again, not a revival");
    assert_eq!(place(&h, KEY).hearth, Some(cell));
    assert_eq!(place(&h, KEY).counted_tick, at, "no recount between");
    assert_eq!(place(&h, KEY).closed_asks, 1 << 2, "the tick is kept");
}

#[test]
fn a_closing_ask_gives_no_board_surge() {
    let mut h = alive_place();
    let board = (36, 64, 40);
    let tonight = 1;
    h.server.world.set_block(board.0, board.1, board.2, block::SITE_BOARD);
    site_board::use_board(&mut h.server.world, board, Op::add(Job::PlantTrees), tonight).expect("a job on the board");
    let tasks = h.server.world.site_boards[&board].clone();
    kitchen(&mut h);
    to_recount(&mut h, KEY);
    assert_eq!(place(&h, KEY).closed_asks, 1 << 5, "an ask closed");
    assert!(h.server.world.site_board_days.is_empty(), "no board surged");
    assert_eq!(h.server.world.site_boards[&board], tasks, "and the board's jobs are as they were");
    // The control: a job ticked done does surge, once a day.
    site_board::use_board(&mut h.server.world, board, Op::Toggle(0, Job::PlantTrees.to_u8()), tonight).expect("ticked");
    assert_eq!(h.server.world.site_board_days.get(&board), Some(&tonight), "a ticked job surges");
}
