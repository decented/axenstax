//! Aqueduct (W §3.7). A raised row and its standing stone are the fixture. From there use
//! the real Places update, including the authority's scans, asks, guests and save boundary.

use glam::Vec3;

use super::places::{FOUNDER, break_hearth, host, lived_days, place_hearth};
use crate::block;
use crate::places::land::Land;
use crate::places::state::{ALIVE_PERMILLE, Cell, Place, PlaceKey, Rung};
use crate::places::step::{self, STEP_TICKS};
use crate::save::WorldsRootGuard;
use crate::test_harness::TestHost;
use crate::works::def::{self, AQUEDUCT};
use crate::works::irrigation::reaches;
use crate::works::raise::{SIZE_LESSER, live_gift};
use crate::works::state::{SIZE_FULL, SavedWork};
use crate::world::World;

const FARM: PlaceKey = PlaceKey::new(2, 2);
const WEST: PlaceKey = PlaceKey::new(-10, 2);
const EAST: PlaceKey = PlaceKey::new(14, 2);

fn hearth(k: PlaceKey) -> Cell {
    (16 * k.cx + 8, 64, 16 * k.cz + 8)
}

fn feet(k: PlaceKey) -> Vec3 {
    let (x, y, z) = hearth(k);
    Vec3::new(x as f32 + 1.5, y as f32 + 1.0, z as f32 + 0.5)
}

fn place(w: &mut World, k: PlaceKey) -> &mut Place {
    w.places.places.get_mut(&k).unwrap()
}

fn found(w: &mut World, k: PlaceKey, cell: Cell) {
    place_hearth(w, cell, &FOUNDER).unwrap();
    let p = place(w, k);
    p.life_known = true;
    p.life = 800;
    p.note_alive();
    p.land = Some(Land::Mixed);
    p.wrapped = true;
    p.capacity[0] = 9;
    p.counted_tick = Some(0);
}

fn aqueduct(w: &mut World, k: PlaceKey, size: u8) -> Cell {
    // Offset the stone a column from its centre. The stone's position cannot move the radius.
    let (x, y, z) = hearth(k);
    let stone = (x + 16, y, z);
    w.set_block(stone.0, stone.1, stone.2, block::WORK_STONE);
    let mut row = SavedWork::chosen(AQUEDUCT, k, w.places.places[&k].incarnation, stone, 0, 0);
    if size != 0 {
        let def = def::work(AQUEDUCT).unwrap();
        row.stage = (def.stages.len() - 1) as u8;
        row.step = (def.stages.last().unwrap().steps.len() - 1) as u8;
        row.finished_day = Some(0);
        row.size = size;
        row.raisings.push((0, size));
    }
    w.works.pick(row).expect("valid Work");
    crate::works::build::reindex(w);
    stone
}

pub(super) fn neighbour(w: &mut World, k: PlaceKey, size: u8) -> Cell {
    found(w, k, hearth(k));
    aqueduct(w, k, size)
}

fn run(h: &mut TestHost, present: &[Vec3], tick: u64) {
    let s = &mut h.server;
    crate::places_phase::run(&mut s.world, &s.ecs, &s.biome_gen, &s.registry, present, &[], tick);
}

fn progress(w: &World, k: PlaceKey) -> u32 {
    w.places.places[&k].rungs[0].progress
}

fn rise(food: u32) -> u32 {
    step::rise(9, food, Rung::Food.w10(), step::unit_ticks(2).unwrap()) as u32
}

#[test]
fn both_sizes_reach_the_inclusive_diagonal_but_never_the_giver() {
    let _root = WorldsRootGuard::new("irrigation-reach");
    // Cross both zero and a negative 16-column bucket boundary.
    let source = PlaceKey::new(-16, -1);
    for (size, radius) in [(SIZE_LESSER, 12), (SIZE_FULL, 16)] {
        let mut h = host(2);
        let w = &mut h.server.world;
        neighbour(w, source, size);
        assert!(!reaches(w, source));
        assert!(w.places.halos.is_empty());
        for (dx, dz, expected) in [
            (-radius, radius, true),
            (radius, -radius, true),
            (0, -radius, true),
            (radius + 1, 0, false),
            (-radius - 1, -radius, false),
            (0, radius + 1, false),
        ] {
            let key = PlaceKey::new(source.cx + dx, source.cz + dz);
            assert!(!reaches(w, key), "no Place there yet");
            found(w, key, hearth(key));
            assert_eq!(reaches(w, key), expected, "size {size}, offset ({dx}, {dz})");
        }
    }
}

#[test]
fn only_a_finished_standing_aqueduct_of_the_current_living_place_gives_water() {
    let _root = WorldsRootGuard::new("irrigation-lifetime");
    let mut h = host(2);
    let w = &mut h.server.world;
    found(w, FARM, hearth(FARM));
    let stone = neighbour(w, WEST, 0);
    assert!(!reaches(w, FARM));
    w.set_block(stone.0, stone.1, stone.2, block::AIR);
    aqueduct(w, WEST, SIZE_LESSER);
    let original = w.places.places[&WEST].incarnation;
    for (known, life, expected) in [(true, 449, false), (false, 900, false), (true, ALIVE_PERMILLE, true)] {
        let p = place(w, WEST);
        p.life = life;
        p.life_known = known;
        assert_eq!(live_gift(w, WEST, AQUEDUCT).is_some(), expected);
        assert_eq!(reaches(w, FARM), expected);
    }
    // Quiet receivers still have a lower need, but the usual Life rule gates their rise.
    place(w, FARM).life = 0;
    assert!(reaches(w, FARM));
    break_hearth(w, hearth(FARM), Some(&FOUNDER), false).unwrap();
    assert!(!reaches(w, FARM));
    place_hearth(w, hearth(FARM), &FOUNDER).unwrap();

    break_hearth(w, hearth(WEST), Some(&FOUNDER), false).unwrap();
    assert!(!reaches(w, FARM));
    crate::works::build::reindex(w);
    place_hearth(w, hearth(WEST), &FOUNDER).unwrap();
    assert!(reaches(w, FARM), "the same town restored within three days");
    break_hearth(w, hearth(WEST), Some(&FOUNDER), false).unwrap();
    lived_days(w, 5);
    found(w, WEST, hearth(WEST));
    assert_ne!(w.places.places[&WEST].incarnation, original);
    assert!(!reaches(w, FARM), "no inherited gift from the earlier town");
    w.set_block(stone.0, stone.1, stone.2, block::AIR);
    aqueduct(w, WEST, SIZE_FULL);
    assert!(reaches(w, FARM));
    w.set_block(stone.0, stone.1, stone.2, block::AIR);
    assert!(!reaches(w, FARM));
    w.set_block(stone.0, stone.1, stone.2, block::WORK_STONE);
    assert!(!reaches(w, FARM), "a bare replacement stone is not a raised Work");
}

#[test]
fn the_start_of_step_decides_in_both_key_orders_even_as_life_crosses_450() {
    let _root = WorldsRootGuard::new("irrigation-order");
    for source in [WEST, EAST] {
        let mut h = host(2);
        let w = &mut h.server.world;
        found(w, FARM, hearth(FARM));
        neighbour(w, source, SIZE_LESSER);
        let p = place(w, source);
        p.life = ALIVE_PERMILLE;
        p.life_rem = -2_399;
        p.columns[40].eco = 0;
        p.columns[40].aim = 0;
        let bodies = [feet(FARM), feet(source)];
        run(&mut h, &bodies, 20);
        let w = &mut h.server.world;
        assert_eq!(progress(w, FARM), rise(9));
        assert_eq!(progress(w, source), 0, "no self-irrigation");
        assert_eq!(w.places.places[&source].life, 449);
        assert!(!reaches(w, FARM), "the live Hearth can already see the change");
        place(w, source).columns[40].aim = 250;
        run(&mut h, &bodies, 40);
        assert!(reaches(&h.server.world, FARM));
        assert_eq!(
            progress(&h.server.world, FARM),
            rise(9),
            "the giver was quiet when this step began"
        );
        run(&mut h, &bodies, 60);
        assert_eq!(progress(&h.server.world, FARM), 2 * rise(9));
        assert_eq!(progress(&h.server.world, source), 0);
    }
}

#[test]
fn overlapping_gifts_do_not_stack_relay_or_run_an_empty_world() {
    let _root = WorldsRootGuard::new("irrigation-overlap");
    let mut h = host(2);
    let w = &mut h.server.world;
    found(w, FARM, hearth(FARM));
    neighbour(w, WEST, SIZE_LESSER);
    let second = neighbour(w, EAST, SIZE_FULL);
    let beyond = PlaceKey::new(11, 13);
    found(w, beyond, hearth(beyond));
    assert!(reaches(w, beyond));
    let before = w.places.clone();
    run(&mut h, &[], 20);
    assert_eq!(h.server.world.places, before);
    for (pace, creative) in [(0, false), (2, true)] {
        let w = &mut h.server.world;
        w.pace = pace;
        w.places.creative = creative;
        assert!(!reaches(w, FARM));
        run(&mut h, &[feet(FARM)], 40);
        assert_eq!(progress(&h.server.world, FARM), 0);
        assert_eq!(h.server.world.places.lived_ticks, 0);
    }
    h.server.world.places.creative = false;
    run(&mut h, &[feet(FARM)], 60);
    let w = &mut h.server.world;
    assert_eq!(progress(w, FARM), rise(9), "one reduction, with both givers absent");
    w.set_block(second.0, second.1, second.2, block::AIR);
    assert!(!reaches(w, beyond), "the irrigated farm cannot relay the gift");
    run(&mut h, &[feet(FARM)], 80);
    assert_eq!(progress(&h.server.world, FARM), 2 * rise(9));
    place(&mut h.server.world, FARM).life = 100;
    run(&mut h, &[feet(FARM)], 100);
    assert_eq!(progress(&h.server.world, FARM), 2 * rise(9), "quiet receivers cannot rise");
}

#[test]
fn a_village_receives_water_only_when_works_are_in_play() {
    use crate::plan_keep::KeepRole;
    let _root = WorldsRootGuard::new("irrigation-village");
    let mut h = host(2);
    let w = &mut h.server.world;
    w.village_anchors.insert((0, 0), [40, 64, 40]);
    assert_eq!(w.make_village_places(), 1);
    let p = place(w, FARM);
    p.life = 800;
    p.life_known = true;
    p.capacity[0] = 9;
    p.counted_tick = Some(0);
    assert_eq!(p.hearth, None);
    neighbour(w, WEST, SIZE_LESSER);
    for role in [KeepRole::Off, KeepRole::Asleep] {
        w.plan_keep.set_role(role);
        assert!(!reaches(w, FARM));
    }
    w.plan_keep.set_role(KeepRole::Keeps);
    {
        let _asleep = crate::hosted_server::NoLendForTest::on();
        assert!(!reaches(w, FARM));
        run(&mut h, &[feet(FARM)], 20);
        assert_eq!(progress(&h.server.world, FARM), 0);
    }
    assert!(reaches(&h.server.world, FARM));
    run(&mut h, &[feet(FARM)], 40);
    assert_eq!(progress(&h.server.world, FARM), rise(9));
}

#[test]
fn food_is_adjusted_before_land_pace_tide_and_rounding_and_nothing_else_changes() {
    use step::{need_effs, need_effs_for, tide_span, unit_ticks};
    let span = tide_span(unit_ticks(2).unwrap());
    for (land, pace, lived, expected) in [
        (Land::Mixed, 2, 0, 9),
        (Land::Farmland, 2, 0, 7),
        (Land::Upland, 2, 0, 11),
        (Land::Farmland, 1, 0, 3),
        (Land::Upland, 3, 0, 23),
        (Land::Mixed, 2, span / 2, 5),
        (Land::Farmland, 2, span / 2, 3),
        (Land::Upland, 2, span, 1),
        (Land::Mixed, 2, u64::MAX, 1),
    ] {
        let ordinary = need_effs(Some(land), pace, lived);
        let water = need_effs_for(Some(land), pace, lived, true);
        assert_eq!(water[0], expected, "{land:?}, pace {pace}, lived {lived}");
        assert_eq!(water[1..], ordinary[1..]);
    }
    assert_eq!(need_effs(Some(Land::Mixed), 2, 0), [12, 8, 8, 9, 6]);
}

#[test]
fn a_mixed_field_can_keep_turning_after_a_crop_loss_without_replacing_a_single_crop() {
    use crate::blight::{CropKind, blight_cell};
    use crate::mob::MobType;

    let _root = WorldsRootGuard::new("irrigation-harvest");
    let mut h = host(2);
    found(&mut h.server.world, FARM, hearth(FARM));
    neighbour(&mut h.server.world, WEST, SIZE_LESSER);
    for x in 32..48 {
        for (z, crop) in [
            (33, block::WHEAT_STAGE_3),
            (34, block::CARROT_STAGE_3),
            (35, block::POTATO_STAGE_3),
            (36, block::CORN_STAGE_3),
        ] {
            h.set_block(x, 63, z, block::TILLED_SOIL);
            h.set_block(x, 64, z, crop);
        }
    }
    h.set_block(46, 64, 46, block::FEAST_MARKER);
    for kind in [MobType::Cow, MobType::Cow, MobType::Sheep, MobType::Sheep] {
        crate::entity::spawn_mob(&mut h.server.ecs, kind, feet(FARM));
    }
    // Spend a real scan slot on the field and recount on each change.
    let recount = |h: &mut TestHost, tick| {
        let p = place(&mut h.server.world, FARM);
        p.cursor = 40;
        p.counted_tick = None;
        run(h, &[feet(FARM)], tick);
    };
    recount(&mut h, 20);
    assert_eq!(h.server.world.places.places[&FARM].capacity[0], 12);
    for x in 32..48 {
        blight_cell(&mut h.server.world, x, 64, 33, CropKind::Wheat);
    }
    recount(&mut h, 40);
    let w = &mut h.server.world;
    assert_eq!(
        w.places.places[&FARM].capacity[0], 10,
        "three remaining crops, two animal kinds and a Feast marker"
    );
    assert_eq!(w.places.places[&FARM].asks, [0; 3]);
    assert_eq!(progress(w, FARM), rise(12) + rise(10));
    place(w, WEST).life = 449;
    recount(&mut h, 60);
    let w = &mut h.server.world;
    assert_eq!(w.places.places[&FARM].capacity[0], 10);
    assert_eq!(progress(w, FARM), rise(12) + rise(10), "ordinary Food need is back");
    assert_eq!(w.places.places[&FARM].asks, [4, 5, 6]);
    for x in 32..48 {
        assert_eq!(w.get_block(x, 64, 33), block::BLIGHTED_CROP);
        for z in 34..37 {
            w.set_block(x, 64, z, block::AIR);
        }
    }
    place(w, WEST).life = 800;
    recount(&mut h, 80);
    let w = &h.server.world;
    assert!(reaches(w, FARM));
    assert_eq!(w.places.places[&FARM].capacity[0], 4);
    assert!(
        progress(w, FARM) < rise(12) + rise(10),
        "a serious shortage still costs progress"
    );
}

#[test]
fn a_real_reopen_rebuilds_reach_and_continues_without_a_visitor_at_the_source() {
    use super::plan_keep_save::{fresh, reopen};
    use crate::save::{WorldMeta, save_world_meta};

    let _root = WorldsRootGuard::new("irrigation-reopen");
    let mut h = fresh("water");
    let mut meta = WorldMeta::new("water");
    meta.seed = 42;
    meta.pace = 2;
    meta.worldgen_version = h.server.world.generator.version();
    save_world_meta("water", &meta).unwrap();
    let w = &mut h.server.world;
    w.pace = meta.pace;
    found(w, FARM, hearth(FARM));
    let stone = neighbour(w, WEST, SIZE_LESSER);
    run(&mut h, &[feet(FARM)], 20);
    h.server.tick_counter = 20;
    assert_eq!(progress(&h.server.world, FARM), rise(9));
    h.server.try_save().unwrap();
    drop(h);

    let mut back = reopen("water");
    let w = &mut back.server.world;
    assert_eq!(w.pace, 2);
    assert!(reaches(w, FARM));
    assert_eq!(progress(w, FARM), rise(9));
    let column = (stone.0.div_euclid(16), stone.2.div_euclid(16));
    assert!(w.evict_column(column.0, column.1) || w.is_column_evicted(column.0, column.1));
    run(&mut back, &[feet(FARM)], 40);
    let w = &back.server.world;
    assert_eq!(progress(w, FARM), 2 * rise(9));
    assert!(
        !w.column_holds_blocks(column.0, column.1),
        "the live stone check does not stream the giver in"
    );
}

#[test]
fn a_keyless_guest_alone_at_the_farm_can_help_without_gaining_standing() {
    use super::places_joined::{cell_beside, key_of, rig};
    let (_root, mut hs, mut guest, slot) = rig("irrigation", false);
    assert!(hs.server.players[slot].verified_pubkey.is_none());
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let k = key_of(cell);
    let tick = hs.server.tick_counter;
    let w = &mut hs.server.world;
    found(w, k, cell);
    place(w, k).counted_tick = Some(tick);
    let source = PlaceKey::new(k.cx - 12, k.cz);
    neighbour(w, source, SIZE_LESSER);
    let members = w.places.places[&k].members.clone();
    let lived = w.places.lived_ticks;
    for _ in 0..STEP_TICKS {
        guest.ack();
        hs.tick();
        guest.take_in();
    }
    let w = &hs.server.world;
    assert_eq!(w.places.lived_ticks, lived + STEP_TICKS);
    assert_eq!(progress(w, k), rise(9));
    assert_eq!(w.places.places[&k].members, members);
    assert_eq!(w.places.places[&source].cursor, 0, "the giver stayed inactive");
}

#[test]
fn a_lent_world_uses_its_own_aqueduct_exactly_once_per_step() {
    let _root = WorldsRootGuard::new("irrigation-lent");
    let (mut hs, mut host) = super::lent_world::start_lent("irrigation");
    let cell = super::places_joined::cell_beside(&hs, 0, 0, -3, 0);
    let k = super::places_joined::key_of(cell);
    host.world.pace = 2;
    found(&mut host.world, k, cell);
    neighbour(&mut host.world, PlaceKey::new(k.cx + 16, k.cz), SIZE_FULL);
    for _ in 0..STEP_TICKS {
        host.lend_tick(&mut hs);
    }
    assert_eq!(progress(&host.world, k), rise(9));
    assert_eq!(host.world.places.lived_ticks, STEP_TICKS);
}
