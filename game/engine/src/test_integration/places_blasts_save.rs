//! Tier 3 S2 step B2 — the keg lighters through saves, restarts and a Keep checkpoint (T §7.5,
//! §11.2 "Interrupted saves", §15): a hand-lit fuse keeps its lighter across a save and a restart; a
//! row whose keg was broken is cleared when it is broken; a keg replaced at the same cell after a
//! save cut short inherits only the last commit's fuse and lighter; and a checkpoint restore keeps a
//! burning keg's lighter. The three save sites are the ones `places_interrupted.rs` drives.

use super::places::{lived_days, place_hearth, FOUNDER};
use super::places_blasts::{at, built, fuse};
use super::places_interrupted::{Rig, CELL, SITES};
use crate::authorship::AuthorKey;
use crate::block;
use crate::fire::FireSystem;
use crate::hand_strike;
use crate::places::state::Cell;
use crate::save::WorldsRootGuard;
use crate::server::GameServer;
use crate::test_harness::TestHost;
use crate::world::World;

const GUEST: AuthorKey = AuthorKey::Local(1);

/// `by` strikes the keg at `cell` of `world`, as the hand strike does.
fn light(world: &mut World, cell: Cell, by: &AuthorKey) {
    let (mut fire, registry) = (FireSystem::new(), block::BlockRegistry::new());
    assert!(hand_strike::strike(world, &mut fire, &registry, cell, 0, Some(by)).is_some(), "the keg takes the strike");
}

/// A restarted server running on a world the loader gave back, as the dedicated one would.
fn run(world: World, ticks: u32) -> World {
    let mut s = GameServer::new(0, "places-blasts-run".to_string(), 42);
    s.world = world;
    s.simulates_block_machines = true;
    s.set_play_mode(crate::play_mode::PlayMode::Survival);
    let mut h = TestHost::adopt(s);
    h.tick(ticks);
    std::mem::replace(&mut h.server.world, World::new())
}

/// A fuse lit by hand, the world saved mid-fuse and restarted with nobody there: the row came back
/// with the fuse and the wall still clears. A keg broken mid-fuse took its row at once, so the next
/// save has none for it.
#[test]
fn a_hand_lit_fuse_keeps_its_lighter_across_a_save_and_restart() {
    let _root = WorldsRootGuard::new("places-blasts-restart");
    for site in SITES {
        let mut rig = Rig::new(site, "lit");
        lived_days(rig.world(), 5);
        place_hearth(rig.world(), CELL, &FOUNDER).expect("the founder's Hearth");
        let (keg, wall, broken) = ((CELL.0 + 3, CELL.1, CELL.2), (CELL.0 + 3, CELL.1, CELL.2 + 3), (CELL.0 + 8, CELL.1, CELL.2 + 8));
        for k in [keg, broken] {
            rig.world().place_player_block_as(k.0, k.1, k.2, block::BLASTING_KEG, Some(&FOUNDER));
        }
        rig.world().place_player_block_as(wall.0, wall.1, wall.2, block::STONE, Some(&FOUNDER));
        light(rig.world(), keg, &FOUNDER);
        light(rig.world(), broken, &FOUNDER);
        assert_eq!(rig.world().places.lighters.len(), 2);
        // The second keg is broken mid-fuse: its row goes in the same step.
        rig.world().set_block(broken.0, broken.1, broken.2, block::AIR);
        rig.world().remove_block_entity(broken);
        assert!(!rig.world().places.lighters.contains_key(&broken), "{site:?}: a broken keg takes its row");
        rig.save().expect("a whole save");

        let w = rig.load();
        assert_eq!(w.places.lighters.get(&keg), Some(&FOUNDER), "{site:?}: the row came back");
        assert_eq!(w.places.lighters.len(), 1, "{site:?}: and none for the keg broken before the save");
        assert_eq!(w.power_device_at(keg).map(|d| d.charge), Some(crate::power::KEG_FUSE_TICKS), "{site:?}: with its fuse");
        let w = run(w, 340);
        assert_eq!(w.get_block(keg.0, keg.1, keg.2), block::AIR, "{site:?}: the keg went off");
        assert_eq!(w.get_block(wall.0, wall.1, wall.2), block::AIR, "{site:?}: and its lighter, long gone, still clears the wall");
        assert!(w.places.lighters.is_empty());
    }
}

/// A keg lit by the founder, saved whole; then broken, a keg of the guest's put in its cell, a keg
/// elsewhere never lit, and a save cut after the chunk file and before `world.dat`. The restored world
/// has the old record under the new chunk: the replacement resumes the committed fuse with the
/// committed lighter, which is no more than the last commit's permission; the other keg has neither.
#[test]
fn a_keg_replaced_at_the_same_cell_after_a_save_cut_short_inherits_only_the_last_commits_fuse_and_lighter() {
    let _root = WorldsRootGuard::new("places-blasts-cut");
    for site in SITES {
        let mut rig = Rig::new(site, "swap");
        lived_days(rig.world(), 5);
        place_hearth(rig.world(), CELL, &FOUNDER).expect("the founder's Hearth");
        let (keg, other) = ((CELL.0 + 3, CELL.1, CELL.2), (CELL.0 + 6, CELL.1, CELL.2));
        rig.world().place_player_block_as(keg.0, keg.1, keg.2, block::BLASTING_KEG, Some(&FOUNDER));
        light(rig.world(), keg, &FOUNDER);
        rig.save().expect("the first save is whole");

        // Since the commit: the keg is broken and another put in its cell; one more keg, never lit.
        rig.world().set_block(keg.0, keg.1, keg.2, block::AIR);
        rig.world().remove_block_entity(keg);
        assert!(rig.world().places.lighters.is_empty(), "{site:?}: broken, so its row is gone");
        rig.world().place_player_block_as(keg.0, keg.1, keg.2, block::BLASTING_KEG, Some(&GUEST));
        rig.world().place_player_block_as(other.0, other.1, other.2, block::BLASTING_KEG, Some(&GUEST));
        rig.save_cut_after(1);

        let w = rig.load();
        assert_eq!(w.get_block(keg.0, keg.1, keg.2), block::BLASTING_KEG, "{site:?}: the replacement came back");
        assert_eq!(w.places.lighters.get(&keg), Some(&FOUNDER), "{site:?}: with the committed lighter");
        assert_eq!(w.power_device_at(keg).map(|d| d.charge), Some(crate::power::KEG_FUSE_TICKS), "{site:?}: and the committed fuse");
        assert!(!w.places.lighters.contains_key(&other), "{site:?}: a keg the commit held unlit has no row");
        assert_eq!(w.power_device_at(other).map_or(0, |d| d.charge), 0, "{site:?}: and no fuse");
        assert_eq!(w.places.lighters.len(), 1, "{site:?}: nothing more");
    }
}

/// A Keep checkpoint restore brings back a burning keg's lighter with its fuse (it rides field 64,
/// restored after the devices), and the restored authority carries on to the same blast.
#[test]
fn a_checkpoint_restore_keeps_a_burning_kegs_lighter() {
    use super::authority_checkpoint::{persist_and_checkpoint, restore};
    use crate::save::{save_world_meta, WorldMeta};
    use crate::test_harness::TestConfig;
    let _root = WorldsRootGuard::new("places-blasts-checkpoint");
    let name = "places-blasts-checkpoint";
    let mut h = TestHost::start_seeded(
        TestConfig { seed: 7, world_name: name.into(), do_initial_load: false, ..TestConfig::default() },
        1,
    );
    let mut meta = WorldMeta::new(name);
    meta.pace = 2;
    meta.seed = 7;
    meta.worldgen_version = h.server.world.generator.version();
    save_world_meta(name, &meta).unwrap();
    h.server.world.pace = 2;
    h.server.simulates_block_machines = true;
    let (hearth, keg, wall) = ((40, 64, 40), (43, 64, 40), (43, 64, 43));
    lived_days(&mut h.server.world, 4);
    place_hearth(&mut h.server.world, hearth, &FOUNDER).expect("the founder's Hearth");
    built(&mut h, keg, block::BLASTING_KEG, &FOUNDER);
    built(&mut h, wall, block::STONE, &FOUNDER);
    light(&mut h.server.world, keg, &FOUNDER);
    h.tick(10);
    let burning = fuse(&h, keg);
    assert!(burning > 0 && burning < crate::power::KEG_FUSE_TICKS);

    let bytes = persist_and_checkpoint(&mut h);
    let mut r = TestHost::adopt(restore(&h, &bytes).expect("the checkpoint restores"));
    r.server.simulates_block_machines = true;
    assert_eq!(r.server.world.places.lighters.get(&keg), Some(&FOUNDER), "the row came back");
    assert_eq!(fuse(&r, keg), burning, "with the fuse");
    r.tick(340);
    assert_eq!(at(&r, keg), block::AIR, "the keg went off");
    assert_eq!(at(&r, wall), block::AIR, "and its restored lighter cleared the wall");
}
