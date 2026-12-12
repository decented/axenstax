//! The old crossing is a place to fish even when the town could replace
//! the missing walk. Check both uses on the installed, loaded site.

use super::*;
use crate::authorship::AuthorKey;
use crate::block::WoodSpecies;
use crate::leaf_decay::LeafDecaySystem;
use crate::places::grove::{Reach, grown_tree};
use crate::raycast::{RayHit, cast_ray, cast_ray_fluid};

const PIER: Cell = (-9, 0, 6);
const STEP: Cell = (-10, -2, 9);

#[test]
fn both_trees_are_rooted_and_the_low_bough_only_loses_its_leaves_if_felled() {
    let mut h = start();
    let reach = Reach::of(h.world(), cell((-12, 1, 6)));
    let oak = grown_tree(h.world(), &reach, cell((-11, 1, 5))).expect("living oak");
    let birch = grown_tree(h.world(), &reach, cell((-13, 1, 8))).expect("living birch");
    assert_eq!(oak.species, WoodSpecies::DarkOak);
    assert_eq!(birch.species, WoodSpecies::Birch);
    assert!(oak.cells.contains(&cell((-9, 4, 6))));
    assert!(birch.cells.contains(&cell((-11, 8, 8))));
    assert!(h.world().places.places.is_empty());

    // A neighbouring cut may queue the whole grove for a support check.
    // No piece of either canopy should float free on its first check.
    let mut decay = LeafDecaySystem::new();
    let mut crown = Vec::new();
    for x in -13..=-7 {
        for n in 3..=10 {
            for y in 3..=10 {
                let at = (x, y, n);
                let id = read(h.world(), at);
                if block::is_any_leaves(id) {
                    crown.push((at, id));
                }
            }
        }
    }
    let (x, y, z) = cell((-10, 6, 6));
    decay.on_log_broken(x, y, z, h.world());
    for _ in 0..256 {
        decay.tick(&mut h.server.world);
    }
    for (at, id) in crown {
        assert_eq!(read(h.world(), at), id, "unsupported leaf at {at:?}");
    }
    let tip = (-8, 3, 6);
    assert_eq!(read(h.world(), tip), block::DARK_OAK_LEAVES);
    for (x, y, z) in oak.cells {
        assert_eq!(h.break_held((x, y, z)).replacement, block::AIR);
        decay.on_log_broken(x, y, z, h.world());
    }
    for _ in 0..256 {
        decay.tick(&mut h.server.world);
    }
    assert_eq!(read(h.world(), tip), block::AIR);
    assert_eq!(read(h.world(), (-11, 10, 8)), block::BIRCH_LEAVES);
    assert!(crate::sapling::can_plant_sapling_at(
        oak.root.0,
        oak.root.1,
        oak.root.2,
        h.world()
    ));
}

/// A physical sightline as well as a legal cast. The fishing test alone
/// can find water under a deck.
fn pool_view(h: &TestHost) -> RayHit {
    let w = h.world();
    assert!(spawn_safety::can_stand_exactly(w, &h.server.registry, feet(PIER)));
    let eye = crate::physics::Player::new(feet(PIER)).eye_pos();
    let dir = (feet((-9, -3, 8)) + Vec3::Y * 0.5 - eye).normalize();
    assert!(crate::fishing::finds_water(eye, dir, |x, y, z| w.is_water(x, y, z)));
    cast_ray_fluid(eye, dir, 6.0, w, &h.server.registry, |_, _| true).unwrap()
}

fn open_cast(h: &TestHost) {
    let w = h.world();
    let hit = pool_view(h);
    let (x, y, z) = cell((-9, -3, 8));
    assert_eq!(hit.block_pos, [x, y, z]);
    assert_eq!(hit.block, block::WATER);
    assert_eq!(read(w, (-10, -2, 7)), block::PAPYRUS_STAGE_3);
    for n in 7..=9 {
        assert_eq!(read(w, (-9, -1, n)), block::AIR);
        assert_eq!(read(w, (-9, -3, n)), block::WATER);
        assert_eq!(read(w, (if n == 8 { -8 } else { -9 }, -4, n)), block::SLATE);
    }
    for n in [6, 10] {
        assert_eq!(read(w, (-10, 0, n)), block::LIMESTONE);
        assert_eq!(read(w, (-9, -1, n)), block::BIRCH_LOG);
    }
}

fn repair(h: &mut TestHost, material: BlockId, free: bool) {
    h.teleport_player(0, feet(STEP));
    assert!(spawn_safety::can_stand_exactly(
        h.world(),
        &h.server.registry,
        feet(STEP)
    ));
    let eye = h.server.players[0].player.eye_pos();
    // Stand on the lowest limestone step. Aim at the exposed north
    // face, adding one block at a time until the jetty meets the pier.
    for n in 7..=9 {
        let at = (-9, -1, n);
        let face = feet((-9, -1, n - 1)) + Vec3::new(0.0, 0.5, -0.49);
        let ray = cast_ray(eye, (face - eye).normalize(), 4.5, h.world(), &h.server.registry).unwrap();
        let [x, y, z] = ray.block_pos;
        assert_eq!(ray.face_normal, [0, 0, -1]);
        assert_eq!((x, y, z - 1), cell(at));
        assert_eq!(
            h.place_held(Hand::Main, cell(at), &AuthorKey::Local(0)),
            Some((material, free))
        );
        assert_eq!(read(h.world(), (-9, -3, n)), block::WATER);
    }
    assert_eq!(pool_view(h).block, material);
    // From the bothy path to the landing without climbing back up the bank.
    for n in 3..=12 {
        let at = (-9, i32::from(n < 5), n);
        assert!(
            spawn_safety::can_stand_exactly(h.world(), &h.server.registry, feet(at)),
            "footing at {at:?}"
        );
    }
}

#[test]
fn the_old_walk_costs_three_boards_before_plenty() {
    let mut h = start();
    open_cast(&h);
    let boards = h.server.world.chest_at_mut(cell(STORE)).unwrap().slots[0].take();
    h.server.players[0].inventory.set_slot(0, boards);
    repair(&mut h, block::OAK_PLANKS, false);
    assert_eq!(h.server.players[0].inventory.slot(0).unwrap().count, 7);
}

#[test]
fn the_returning_builder_can_reopen_the_pool_after_a_free_repair_and_a_restart() {
    let _root = save::WorldsRootGuard::new("millrace-grove");
    drop(town::prepare());
    let mut h = town::local();
    h.tick(40);
    h.teleport_player(0, feet((1, 1, 8)));
    h.tick(40);
    open_cast(&h);
    // The sample and pick from Millrace Return, with the real mill stocked.
    for (slot, source) in [(0, 5), (1, 2)] {
        let stack = h.server.world.chest_at_mut(cell(STORE)).unwrap().slots[source].take();
        h.server.players[0].inventory.set_slot(slot, stack);
    }
    let held = h.server.players[0].inventory.slot(0).unwrap().clone();
    repair(&mut h, block::COBBLESTONE, true);
    assert_eq!(h.server.players[0].inventory.slot(0), Some(&held));
    h.server.try_save().unwrap();
    drop(h);

    let mut h = town::local();
    h.server.players[0].hotbar_slot = 1;
    for n in 7..=9 {
        let at = cell((-9, -1, n));
        assert_eq!(h.world().get_block(at.0, at.1, at.2), block::COBBLESTONE);
        assert!(h.world().is_free_cell(at.0, at.1, at.2));
        assert!(h.break_held(at).drops.is_empty());
    }
    assert_eq!(h.server.players[0].inventory.slot(0), Some(&held));
    open_cast(&h);
}
