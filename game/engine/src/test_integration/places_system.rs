//! Tier 3 S1 step 4a — the Places system on a real world (T §3.2, §3.4, §3.5, §4.2, §5.1, §11.1):
//! the run every path makes once every 20 ticks, with its scans, Life, recount, village founding,
//! expiry and the Creative pause. `TestHost` drives the dedicated-server path (a `GameServer` that
//! owns its world); the lend window is driven the way `lent_world.rs` does. The pure rules are in
//! `places::tests*`; these prove the wiring reads the real world.

use glam::Vec3;

use super::places::{break_hearth, host, lived_days, place_hearth, FOUNDER};
use crate::block;
use crate::bloom::natural::NaturalCache;
use crate::item::{ItemStack, MaterialId};
use crate::mob::MobType;
use crate::places::hearth::{Placement, Refusal};
use crate::places::scan::ScanSource;
use crate::places::state::{Place, PlaceKey, PlaceKind, RungPhase, MARK_FEAST, MARK_KITCHEN};
use crate::places::step::{need_effs, supplies, STEP_TICKS};
use crate::places_edit::HearthEdit;
use crate::places_phase;
use crate::places_reads::WorldReads;
use crate::play_mode::PlayMode;
use crate::sim_lend::SimSystem;
use crate::test_harness::TestHost;

/// A body standing in the footprint of the Place keyed `(2, 2)` (the Hearth at (40, 64, 40)).
const HOME: Vec3 = Vec3::new(40.5, 70.0, 40.5);

/// Fill the 16 x 16 columns `cx0..=cx1` x `cz0..=cz1` with grass at `y = 63`.
fn grass(h: &mut TestHost, cx: std::ops::RangeInclusive<i32>, cz: std::ops::RangeInclusive<i32>) {
    for x in cx.start() * 16..(cx.end() + 1) * 16 {
        for z in cz.start() * 16..(cz.end() + 1) * 16 {
            h.server.world.set_block(x, 63, z, block::GRASS);
        }
    }
}

/// A player standing at `pos`, present and alive.
fn stand(h: &mut TestHost, pos: Vec3) {
    h.teleport_player(0, pos);
    assert!(h.server.players[0].is_present_and_alive(), "the test body counts as present");
}

fn place(h: &TestHost, key: PlaceKey) -> &Place {
    &h.server.world.places.places[&key]
}

const KEY: PlaceKey = PlaceKey::new(2, 2);

// ── The system runs ─────────────────────────────────────────────────────

#[test]
fn the_live_places_recount_reads_working_mills_and_keeps_their_records() {
    let mut h = host(2);
    stand(&mut h, HOME);
    place_hearth(&mut h.server.world, (40, 64, 40), &FOUNDER).unwrap();
    for (x, block) in [(41, block::SAWMILL), (42, block::STONE_MILL)] {
        h.place_power_block(x, 64, 40, block, crate::meta::Facing::North);
        h.server.world.places.machines.get_mut(&(x, 64, 40)).unwrap().last_output_tick = Some(1);
    }
    h.tick(20);
    assert_eq!(place(&h, KEY).capacity[1..3], [2, 3]);
    assert_eq!(h.server.world.places.machines.len(), 2);
}

#[test]
fn the_places_system_runs_on_a_dedicated_server() {
    let mut h = host(2);
    stand(&mut h, HOME);
    place_hearth(&mut h.server.world, (40, 64, 40), &FOUNDER).unwrap();
    // The Hearth's own column is the only loaded one, at index 40 of the footprint: 14 steps reach it.
    h.tick(20 * 15);
    let w = &h.server.world;
    assert_eq!(h.server.tick_counter, 300);
    assert_eq!(w.sim_tally.get(SimSystem::Places), 15, "once every 20 ticks of the world's counter");
    assert_eq!(w.places.lived_ticks, 15 * STEP_TICKS, "a body is present: each step adds 20");
    let p = &w.places.places[&KEY];
    assert!(p.columns[40].scanned(), "the loaded column was read against its natural top");
    assert_eq!(w.places.scan_after, Some(KEY));
    assert_eq!(p.cursor, 45, "three slots a step, 15 steps");
    assert!(p.counted_tick.is_some(), "an active Place is counted at its first step");
    // A world with no pace never runs the system.
    let mut none = host(0);
    stand(&mut none, HOME);
    none.tick(60);
    assert_eq!(none.server.world.sim_tally.get(SimSystem::Places), 0);
    assert_eq!(none.server.world.places.lived_ticks, 0);
}

#[test]
fn an_empty_dedicated_server_with_its_spawn_place_loaded_neither_rises_nor_slips() {
    let mut h = host(2);
    h.server.world.village_anchors.insert((0, 0), [40, 64, 40]);
    h.server.world.set_block(40, 63, 40, block::STONE);
    h.server.players[0].connected = false;
    h.tick(20);
    assert_eq!(place(&h, KEY).kind, PlaceKind::Village, "the spawn village became a Place");
    // A Place part-way up the ladder and part-way down it.
    {
        let p = h.server.world.places.places.get_mut(&KEY).unwrap();
        p.life = 800;
        p.life_known = true;
        p.rungs[0].progress = 700_000_000;
        p.rungs[1].progress = 600_000_000;
        p.capacity = [15, 3, 0, 0, 0];
        p.counted_tick = Some(20);
    }
    let before = h.server.world.places.clone();
    h.tick(20 * 20);
    assert!(h.server.world.sim_tally.get(SimSystem::Places) >= 21, "the system ran");
    assert_eq!(h.server.world.places, before, "nobody stands in it: nothing scanned, eased, counted, risen or slipped, and no lived tick");
    // The same Place with a body in it does move.
    h.server.players[0].connected = true;
    stand(&mut h, Vec3::new(40.5, 70.0, 40.5));
    h.tick(20 * 5);
    let p = place(&h, KEY);
    assert_ne!(p.cursor, 0, "now it is scanned");
    assert!(p.rungs[0].progress > 700_000_000, "and a supplied rung rises");
    assert!(h.server.world.places.lived_ticks > 0);
}

#[test]
fn a_creative_spell_freezes_a_place_and_does_not_pump_it() {
    let mut h = host(2);
    stand(&mut h, HOME);
    place_hearth(&mut h.server.world, (40, 64, 40), &FOUNDER).unwrap();
    h.tick(20 * 10);
    assert!(!h.server.world.places.creative);
    let live = h.server.world.places.clone();
    assert!(live.lived_ticks > 0 && place(&h, KEY).cursor > 0);
    // A kept Removed Place that would be forgotten, and a village that would be founded, meanwhile.
    let gone = PlaceKey::new(60, 60);
    let mut removed = Place::new(gone, PlaceKind::Removed, 9);
    removed.removed_lived_day = 0;
    h.server.world.places.places.insert(gone, removed);
    lived_days(&mut h.server.world, 10);
    h.server.world.village_anchors.insert((5, 5), [400, 64, 400]);
    let frozen = h.server.world.places.clone();

    // The flag follows the mode on the very next tick, which is not a Places step, in both directions.
    h.set_play_mode(PlayMode::Creative);
    h.tick(1);
    assert!(!places_phase::is_step_tick(h.server.tick_counter), "a tick between two steps");
    assert!(h.server.world.places.creative, "Creative is seen on the tick it starts");
    h.set_play_mode(PlayMode::Survival);
    h.tick(1);
    assert!(!places_phase::is_step_tick(h.server.tick_counter));
    assert!(!h.server.world.places.creative, "and Survival on the tick it starts");
    h.set_play_mode(PlayMode::Creative);
    h.tick(20 * 10);
    let w = &h.server.world;
    assert!(w.places.creative, "set at the start of the tick, not only on a Places step");
    let mut now = w.places.clone();
    now.creative = false;
    assert_eq!(now, frozen, "nothing scanned, eased, counted or stepped; no lived tick; nothing expired or founded");
    assert!(w.places.places.contains_key(&gone), "an expired Place is kept while the system is paused");
    assert!(!w.places.places.contains_key(&PlaceKey::new(25, 25)), "and no village is founded");

    // Survival again: the first step forgets the one whose days ran out, founds the village, and carries on.
    h.set_play_mode(PlayMode::Survival);
    h.tick(20);
    let w = &h.server.world;
    assert!(!w.places.creative);
    assert!(!w.places.places.contains_key(&gone), "forgotten on the first step after Creative ends");
    assert!(w.places.places.contains_key(&PlaceKey::new(25, 25)), "the village is founded");
    assert!(w.places.lived_ticks > frozen.lived_ticks);
}

#[test]
fn a_village_becomes_a_place_and_a_hearth_cannot_overlap_it() {
    let mut h = host(2);
    lived_days(&mut h.server.world, 4);
    h.server.players[0].connected = false;
    h.server.world.village_anchors.insert((0, 0), [40, 64, 40]);
    // A second anchor whose 9 x 9 overlaps the first is skipped, never queued: the earlier Place stands.
    h.server.world.village_anchors.insert((1, 0), [120, 64, 40]);
    h.tick(20);
    let w = &h.server.world;
    assert_eq!(w.places.places.len(), 1);
    let v = &w.places.places[&KEY];
    assert_eq!((v.kind, v.incarnation, v.hearth, v.founder.clone()), (PlaceKind::Village, 1, None, None));
    // A Hearth whose footprint only overlaps the village is refused; one standing inside it becomes its hearth.
    assert_eq!(place_hearth(&mut h.server.world, (130, 64, 40), &FOUNDER), Err(Refusal::VillageOverlap));
    assert_eq!(h.get_block(130, 64, 40), block::AIR);
    assert_eq!(
        place_hearth(&mut h.server.world, (60, 64, 40), &FOUNDER),
        Ok(HearthEdit::Place(Placement::Village(KEY)))
    );
    assert_eq!(h.server.world.places.places[&KEY].hearth, Some((60, 64, 40)));
    assert_eq!(place_hearth(&mut h.server.world, (61, 64, 40), &FOUNDER), Err(Refusal::HasHearth));
    // The system leaves a standing village hearth alone, and does not make the village twice.
    h.tick(40);
    assert_eq!(h.server.world.places.places.len(), 1);
    assert_eq!(h.server.world.places.places[&KEY].hearth, Some((60, 64, 40)));
    // A world with no pace makes no village Place.
    let mut none = host(0);
    none.server.world.village_anchors.insert((0, 0), [40, 64, 40]);
    none.tick(40);
    assert!(none.server.world.places.places.is_empty());
}

#[test]
fn a_broken_hearth_is_restored_within_three_lived_days_and_then_forgotten() {
    let mut h = host(2);
    h.server.players[0].connected = false; // lived days move only where this test moves them
    lived_days(&mut h.server.world, 4);
    let cell = (40, 64, 40);
    place_hearth(&mut h.server.world, cell, &FOUNDER).unwrap();
    h.tick(20);
    break_hearth(&mut h.server.world, cell, Some(&FOUNDER), false).unwrap();
    assert!(place(&h, KEY).removed());
    // Two lived days on, the system keeps it, and the same column restores it as it was.
    lived_days(&mut h.server.world, 2);
    h.tick(20);
    assert!(place(&h, KEY).removed(), "kept for three lived days");
    assert_eq!(
        place_hearth(&mut h.server.world, cell, &FOUNDER),
        Ok(HearthEdit::Place(Placement::Restore(KEY)))
    );
    let p = place(&h, KEY);
    assert_eq!((p.kind, p.incarnation, p.founder.clone()), (PlaceKind::Hearth, 1, Some(FOUNDER)));
    // Broken again, it is forgotten by the system once three lived days have run.
    break_hearth(&mut h.server.world, cell, Some(&FOUNDER), false).unwrap();
    lived_days(&mut h.server.world, 2);
    h.tick(20);
    assert!(h.server.world.places.places.contains_key(&KEY));
    lived_days(&mut h.server.world, 1);
    h.tick(20);
    assert!(!h.server.world.places.places.contains_key(&KEY), "forgotten, whether or not anyone is near");

    // The backstop: a standing Place whose Hearth cell holds no Hearth (a path that did not tell the
    // table) loses it at the next run; a village's hearth is cleared the same way.
    let far = (400, 64, 400);
    place_hearth(&mut h.server.world, far, &FOUNDER).unwrap();
    h.server.world.set_block(401, 63, 400, block::STONE);
    let key = PlaceKey::new(25, 25);
    h.server.world.places.places.get_mut(&key).unwrap().hearth = Some((401, 64, 400));
    let village = PlaceKey::new(45, 45);
    let mut v = Place::new(village, PlaceKind::Village, 5);
    v.hearth = Some((721, 64, 720));
    h.server.world.places.places.insert(village, v);
    h.server.world.set_block(721, 63, 720, block::STONE);
    h.tick(20);
    let w = &h.server.world;
    assert!(w.places.places[&key].removed() && w.places.places[&key].hearth.is_none());
    assert_eq!((w.places.places[&village].kind, w.places.places[&village].hearth), (PlaceKind::Village, None));
    // A hearth in a column nobody has loaded cannot be judged gone.
    let mut w2 = host(2);
    let k2 = PlaceKey::new(60, 60);
    let mut unloaded = Place::new(k2, PlaceKind::Hearth, 1);
    unloaded.hearth = Some((960, 64, 960));
    w2.server.world.places.places.insert(k2, unloaded);
    w2.server.players[0].connected = false;
    w2.tick(20);
    assert!(!w2.server.world.places.places[&k2].removed(), "an unloaded column reads as air; it is not evidence");
}

#[test]
fn a_hearth_the_world_drops_founds_restores_and_becomes_nothing() {
    // A cell above the top (or below the bottom) holds no block: `World::set_block` drops the write, so
    // the placement judged fine changes no Place (the local arm refuses it before taking the item;
    // `places_edit::apply` is the second line, on every path).
    let mut h = host(2);
    lived_days(&mut h.server.world, 4);
    for y in [crate::world::WORLD_HEIGHT, -1] {
        let cell = (40, y, 40);
        assert_eq!(place_hearth(&mut h.server.world, cell, &FOUNDER), Ok(HearthEdit::Place(Placement::Found(KEY))));
        assert_eq!(h.server.world.get_block(cell.0, cell.1, cell.2), block::AIR, "no block stands there (y {y})");
        assert!(h.server.world.places.places.is_empty(), "so no Place is founded (y {y})");
    }
    // A removed Place is not restored by a Hearth that never stood.
    let low = (40, 64, 40);
    place_hearth(&mut h.server.world, low, &FOUNDER).unwrap();
    break_hearth(&mut h.server.world, low, Some(&FOUNDER), false).unwrap();
    let top = (40, crate::world::WORLD_HEIGHT, 40);
    assert_eq!(place_hearth(&mut h.server.world, top, &FOUNDER), Ok(HearthEdit::Place(Placement::Restore(KEY))));
    assert!(place(&h, KEY).removed(), "still Removed");
    // And a village's hearth stays unset.
    let village = PlaceKey::new(25, 25);
    h.server.world.places.places.insert(village, Place::new(village, PlaceKind::Village, 1));
    let above = (400, crate::world::WORLD_HEIGHT, 400);
    assert_eq!(place_hearth(&mut h.server.world, above, &FOUNDER), Ok(HearthEdit::Place(Placement::Village(village))));
    assert_eq!(place(&h, village).hearth, None);
}

#[test]
fn a_recount_marked_due_runs_on_the_next_step_in_a_young_world() {
    let mut h = host(2);
    stand(&mut h, HOME);
    place_hearth(&mut h.server.world, (40, 64, 40), &FOUNDER).unwrap();
    h.tick(20);
    assert_eq!(place(&h, KEY).counted_tick, Some(20), "counted at its first step");
    h.tick(20);
    assert_eq!(place(&h, KEY).counted_tick, Some(20), "young world, nothing due before 1,200 ticks");
    // Placing or breaking a Works block marks it due (S3 writes this): None at tick 40.
    h.server.world.places.places.get_mut(&KEY).unwrap().counted_tick = None;
    h.tick(19);
    assert_eq!(place(&h, KEY).counted_tick, None, "not before the next step");
    h.tick(1);
    assert_eq!(h.server.tick_counter, 60);
    assert_eq!(place(&h, KEY).counted_tick, Some(60), "recounted on the very next step, however young the world");
}

// ── The lend window ─────────────────────────────────────────────────────

#[test]
fn the_places_system_runs_once_inside_the_lend_window() {
    use super::lent_world::start_lent;
    let (mut hs, mut host) = start_lent("places");
    host.world.pace = 2;
    // The body is the host's own seat, in the server's `players`; its Place is the host's world's.
    let at = hs.server.players[0].player.pos;
    let cell = (at.x.floor() as i32, at.y.floor() as i32 - 3, at.z.floor() as i32);
    super::places::place_hearth(&mut host.world, cell, &FOUNDER).unwrap();
    let key = PlaceKey::new(PlaceKey::column_of(cell.0), PlaceKey::column_of(cell.2));
    assert!(hs.server.players[0].is_present_and_alive());
    assert!(!SimSystem::Places.runs_on(crate::sim_lend::SimSide::HostClient, true), "the host client never runs it");
    assert!(SimSystem::Places.runs_on(crate::sim_lend::SimSide::Server, true));
    let before = host.world.sim_tally.get(SimSystem::Places);
    let mut steps = 0;
    for _ in 0..40 {
        let tally = host.world.sim_tally;
        host.lend_tick(&mut hs);
        let ran = host.world.sim_tally.get(SimSystem::Places) - tally.get(SimSystem::Places);
        assert!(ran <= 1, "ran {ran} times in one window");
        if ran == 1 {
            assert!(crate::places_phase::is_step_tick(hs.server.tick_counter), "on a 20-tick beat only");
            steps += 1;
        }
    }
    assert_eq!(host.world.sim_tally.get(SimSystem::Places) - before, steps);
    assert_eq!(steps, 2, "two beats in 40 ticks");
    let p = &host.world.places.places[&key];
    assert_eq!(host.world.places.lived_ticks, 2 * STEP_TICKS, "the host's seat is a present body");
    assert_eq!(p.cursor, 6, "three columns a step in the host's own world");
}

// ── The count each path reports ─────────────────────────────────────────

/// How many times the Places system ran on a dedicated server over `ticks` ticks of a world with a
/// pace and a standing Hearth (`SimTally`). The standalone leg is `GameState::tick`'s own call
/// (`test_game_harness`), the lending host's is below; `bloom::glue`'s sibling test asks all three.
pub(crate) fn places_steps_on_a_dedicated_server(ticks: u64) -> u64 {
    let mut h = host(2);
    stand(&mut h, HOME);
    place_hearth(&mut h.server.world, (40, 64, 40), &FOUNDER).unwrap();
    h.tick(ticks as u32);
    h.server.world.sim_tally.get(SimSystem::Places)
}

/// The same inside a lending host's window: how many times the Places system ran on the host's
/// world over `ticks` lent ticks.
pub(crate) fn places_steps_in_a_lend_window(ticks: u64) -> u64 {
    use super::lent_world::start_lent;
    let (mut hs, mut host) = start_lent("places-count");
    host.world.pace = 2;
    let at = hs.server.players[0].player.pos;
    let cell = (at.x.floor() as i32, at.y.floor() as i32 - 3, at.z.floor() as i32);
    place_hearth(&mut host.world, cell, &FOUNDER).unwrap();
    assert!(hs.server.players[0].is_present_and_alive());
    let before = host.world.sim_tally.get(SimSystem::Places);
    for _ in 0..ticks {
        host.lend_tick(&mut hs);
    }
    host.world.sim_tally.get(SimSystem::Places) - before
}

// ── What a scan reads ───────────────────────────────────────────────────

fn reads_of<'a>(h: &'a TestHost, memo: &'a mut NaturalCache, ecs: &'a hecs::World) -> WorldReads<'a> {
    WorldReads::new(&h.server.world, memo, &h.server.biome_gen, &h.server.registry, ecs, &[], 0)
}

#[test]
fn a_scan_reads_crops_kitchens_and_feast_marks_and_both_life_bytes() {
    let mut h = host(2);
    grass(&mut h, 2..=2, 2..=2);
    // 16 wheat on tilled soil, 15 carrot (one short), a field flower that grows wild, and a blighted crop.
    for x in 32..48 {
        h.server.world.set_block(x, 64, 33, block::WHEAT_STAGE_3);
    }
    for x in 32..47 {
        h.server.world.set_block(x, 64, 35, block::CARROT_STAGE_1);
    }
    h.server.world.set_block(32, 64, 37, block::CORNFLOWER);
    h.server.world.set_block(33, 64, 37, block::BLIGHTED_CROP);
    // A campfire with a chest of bread within 8 blocks: a kitchen. A Feast Marker: a Feast.
    h.server.world.set_block(40, 64, 44, block::CAMPFIRE);
    h.insert_chest_with(44, 64, 44, &[ItemStack::new_material(MaterialId::Bread, 3)]);
    h.set_block(46, 64, 46, block::FEAST_MARKER);
    let ecs = hecs::World::new();
    let mut memo = NaturalCache::default();
    let col = reads_of(&h, &mut memo, &ecs).read_column(2, 2).expect("a loaded column reads");
    assert_eq!(col.crops[0], 16, "wheat");
    assert_eq!(col.crops[1], 15, "carrot");
    assert_eq!(col.crops[7], 0, "a wild flower on grass is no crop; a blighted one counts for no kind");
    assert_eq!(col.marks, MARK_KITCHEN | MARK_FEAST);
    assert!(col.eco <= 250 && col.aim <= 250 && col.scanned());
    assert_eq!(col.aim, col.eco, "no people term, no looted shelf: the target is the life term");
    assert!(memo.contains((2, 2)), "the memo holds the top it generated");
    // A chest with no food, or one out of reach, makes no kitchen; an unloaded column reads as nothing.
    h.insert_chest_with(44, 64, 44, &[ItemStack::new_material(MaterialId::Stick, 3)]);
    h.insert_chest_with(50, 64, 44, &[ItemStack::new_material(MaterialId::Bread, 3)]);
    let col = reads_of(&h, &mut memo, &ecs).read_column(2, 2).unwrap();
    assert_eq!(col.marks & MARK_KITCHEN, 0, "no food within 8 blocks of the campfire: the bread is 10 away");
    assert_ne!(col.marks & MARK_FEAST, 0, "the Feast mark does not depend on the kitchen");
    assert!(reads_of(&h, &mut memo, &ecs).read_column(40, 40).is_none(), "an unloaded column is passed over");
}

#[test]
fn a_commons_stone_lifts_the_target_of_a_column_the_life_term_leaves_at_nothing() {
    let mut h = host(2);
    // Two stone floors that are no natural top: bare ground, eco 0. One has a Commons Stone's area on it.
    for (cx, cz) in [(2, 2), (10, 10)] {
        for x in cx * 16..cx * 16 + 16 {
            for z in cz * 16..cz * 16 + 16 {
                h.server.world.set_block(x, 70, z, block::STONE);
            }
        }
    }
    h.server.world.set_block(40, 60, 40, block::COMMONS_STONE);
    let ecs = hecs::World::new();
    let mut memo = NaturalCache::default();
    let near = reads_of(&h, &mut memo, &ecs).read_column(2, 2).unwrap();
    let far = reads_of(&h, &mut memo, &ecs).read_column(10, 10).unwrap();
    assert_eq!((near.eco, far.eco), (0, 0));
    assert_eq!(far.aim, 0);
    assert!((17..=18).contains(&near.aim), "k = 0.1: target 0.07, stored round(0.07 * 250): {}", near.aim);
}

// ── Food, on a real world ───────────────────────────────────────────────

/// Same 64 beds, supplies and animals. Change only the planting, then
/// remove all of one crop. Compare the authority's readings at the same
/// point in time, before the tide has eased the need for Food.
#[test]
fn a_mixed_field_can_lose_its_wheat_and_still_feed_a_steady_place() {
    use crate::blight::{self, CropKind};
    use crate::places::{capacity, land::Land, step::StepReads};

    let mut h = host(2);
    grass(&mut h, 2..=2, 2..=2);
    place_hearth(&mut h.server.world, (40, 64, 40), &FOUNDER).unwrap();
    h.set_block(40, 64, 44, block::CAMPFIRE);
    h.insert_chest_with(44, 64, 44, &[ItemStack::new_material(MaterialId::Bread, 3)]);
    h.set_block(46, 64, 46, block::FEAST_MARKER);
    for kind in [MobType::Cow, MobType::Cow, MobType::Sheep, MobType::Sheep] {
        crate::entity::spawn_mob(&mut h.server.ecs, kind, Vec3::new(42.5, 65.0, 44.5));
    }
    let need = need_effs(Some(Land::Mixed), 2, 0);
    assert_eq!(need[0], 12);
    let mut memo = NaturalCache::default();
    let mut read = |h: &TestHost| {
        let mut reads = reads_of(h, &mut memo, &h.server.ecs);
        let col = reads.read_column(2, 2).unwrap();
        let (capacity, gaps) = capacity::count(&[col], &reads.count_reads(KEY));
        assert!(gaps.kitchen && gaps.feast && gaps.animal_kinds == 2);
        let crops = crate::growth::collect_crop_positions(&h.server.world);
        let fields = blight::find_monocultures(&h.server.world, &crops);
        (supplies(&capacity, &need)[0], fields.dominant_at(32, 33))
    };
    for x in 32..48 {
        for z in 33..37 {
            h.set_block(x, 63, z, block::TILLED_SOIL);
            h.set_block(x, 64, z, block::WHEAT_STAGE_3);
        }
    }
    assert_eq!(read(&h), (8, Some(CropKind::Wheat)));
    for x in 32..38 {
        h.set_block(x, 64, 34, block::CARROT_STAGE_3);
    }
    assert_eq!(read(&h), (8, Some(CropKind::Wheat)), "58 of 64 is still over nine tenths");
    h.set_block(38, 64, 34, block::CARROT_STAGE_3);
    assert_eq!(read(&h), (8, None), "57 of 64 is below nine tenths");
    for x in 32..48 {
        h.set_block(x, 64, 34, block::CARROT_STAGE_3);
        h.set_block(x, 64, 35, block::POTATO_STAGE_3);
        h.set_block(x, 64, 36, block::CORN_STAGE_3);
    }
    assert_eq!(read(&h), (14, None));
    for x in 32..48 {
        blight::blight_cell(&mut h.server.world, x, 64, 33, CropKind::Wheat);
    }
    assert_eq!(read(&h), (need[0], None), "three food crops still meet the need");
    for x in 32..48 {
        h.set_block(x, 64, 33, block::AIR);
        h.set_block(x, 64, 33, block::WHEAT_STAGE_0);
    }
    assert_eq!(read(&h), (14, None), "young plants count again");
}

#[test]
fn a_farm_of_three_crop_kinds_and_two_animal_kinds_gives_food_eight_and_the_rung_turns_when_the_place_is_alive() {
    let mut h = host(1); // Sprint
    grass(&mut h, 1..=3, 1..=3);
    // Three food crops, 16 cells each, spread over two columns; and the Hearth.
    for x in 32..48 {
        h.server.world.set_block(x, 64, 33, block::WHEAT_STAGE_3);
        h.server.world.set_block(x, 64, 35, block::CARROT_STAGE_3);
    }
    for x in 16..32 {
        h.server.world.set_block(x, 64, 33, block::POTATO_STAGE_3);
    }
    place_hearth(&mut h.server.world, (40, 64, 40), &FOUNDER).unwrap();
    // Two cows and two sheep in the place; one pig (not enough for a kind).
    for kind in [MobType::Cow, MobType::Cow, MobType::Sheep, MobType::Sheep, MobType::Pig] {
        crate::entity::spawn_mob(&mut h.server.ecs, kind, Vec3::new(42.5, 65.0, 44.5));
    }
    let mut turning_at = None;
    for k in 1..=420u64 {
        let s = &mut h.server;
        places_phase::run(&mut s.world, &s.ecs, &s.biome_gen, &s.registry, &[HOME], &[], k * 20);
        let p = &s.world.places.places[&KEY];
        if turning_at.is_none() && p.rungs[0].phase() != RungPhase::Scarce {
            turning_at = Some(k);
            assert_eq!(p.rungs[0].phase(), RungPhase::Turning, "the rung starts Turning");
            assert!(p.alive(), "a quiet place cannot rise");
        }
    }
    let p = place(&h, KEY);
    assert_eq!(p.capacity, [8, 0, 0, 0, 0], "3 crop kinds (6) and 2 animal kinds (2): §5.1");
    let need = need_effs(p.land, 1, h.server.world.places.lived_ticks);
    let s = supplies(&p.capacity, &need);
    assert!(s[0] >= need[0], "supply {} meets need {}", s[0], need[0]);
    assert!(turning_at.is_some_and(|k| k > 27), "not before Life is known (the first wrap, 27 steps): {turning_at:?}");
    assert_eq!(p.rungs[1].progress, 0, "Wood has no capacity and Food is not yet Plentiful");
    assert!(p.life >= 450 && p.life_known);
}
