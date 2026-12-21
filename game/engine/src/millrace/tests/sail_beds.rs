//! The two grey stems tell a different story from a field that can start
//! an outbreak. Nothing here injects a spread roll, light, seed or fibre.
use super::quarry_walk::walk;
use super::*;
use crate::authorship::AuthorKey;
use crate::blight::{self, CropKind};
use crate::bloom::{BloomField, TickInput};
use crate::crafting::CraftSlot::{Block, Empty, Material};
use crate::growth::{self, Conditions};
use crate::item::Item;
use crate::millrace::shore::{BEDS_SIGN, BLIGHT};
use crate::physics::Player;
use crate::protocol::BlockChange;
use crate::use_edits::{self, Before, UseKind, Verdict};

const FOLDER: &str = "millrace-sailmaker";
const NEIGHBOUR: Cell = (-12, -3, -7);
const HEMP: [Cell; 4] = [(-12, -3, -5), (-14, -3, -5), (-14, -3, -7), (-14, -3, -9)];
const POPPY: Cell = (-14, -3, -6);
const PATCH: Cell = (-15, 2, -15);
const ABOVE_PATCH: Cell = (-15, 3, -15);
const PIER: Cell = (-15, -2, -15);

pub(super) fn check_stem(w: &World, at: Cell) {
    let (x, y, z) = cell(at);
    assert_eq!(blight::kind_remembered(w, x, y, z), Some(CropKind::Hemp));
    assert!(!w.is_placed(x, y, z) && !w.is_free_cell(x, y, z));
    assert_eq!(w.author_at(x, y, z), None);
}

fn beside((x, y, n): Cell) -> Cell {
    (if x == -14 { -15 } else { -11 }, y, n)
}

#[test]
fn the_low_sail_beds_have_two_dry_edges_and_contain_the_old_blight() {
    let h = start();
    let w = h.world();
    let mut p = Player::new(feet((-4, 1, 1)));
    for at in [
        (-4, 1, 0),
        (-9, 1, 0),
        (-9, -2, -4),
        (-11, -3, -4),
        (-15, -3, -4),
        (-15, -3, -9),
        (-15, -3, -4),
        (-11, -3, -4),
        (-11, -3, -9),
    ] {
        walk(&h, &mut p, at, false);
    }
    walk(&h, &mut p, (-9, -2, -9), true);
    for at in [(-9, -2, -14), (-15, -2, -14), PIER] {
        walk(&h, &mut p, at, false);
    }

    // The path passes close enough for the existing gardener line and
    // the short game sign. Neither interrupts the first view at the cart.
    let overlook = (-10, -2, -4);
    can_aim(&h, overlook, BEDS_SIGN);
    assert!(!crate::gardener_lines::blight_near(w, feet(START)));
    assert!(crate::gardener_lines::blight_near(w, feet(overlook)));
    can_aim(&h, beside(BEDS_SIGN), BEDS_SIGN);
    for at in HEMP.into_iter().chain([BLIGHT, NEIGHBOUR, POPPY, (-14, -3, -8)]) {
        can_aim(&h, beside(at), at);
        assert_eq!(read(w, (at.0, at.1 - 1, at.2)), block::TILLED_SOIL);
    }
    check_stem(w, BLIGHT);
    let crops = growth::collect_crop_positions(w);
    let (x, _, z) = cell(BLIGHT);
    assert_eq!(blight::find_monocultures(w, &crops).dominant_at(x, z), None);
    for (x, _, n) in [BLIGHT, NEIGHBOUR] {
        // There is no spot a player can till or plant against the infection
        // without first rebuilding the rim or filling the channel.
        for (dx, dn) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            if [BLIGHT, NEIGHBOUR].contains(&(x + dx, -3, n + dn)) {
                continue;
            }
            let soil = read(w, (x + dx, -4, n + dn));
            assert!(matches!(soil, block::SLATE | block::LIMESTONE | block::WATER));
            assert!(!crate::tool_uses::hoe_tills(Some(soil), [0, 1, 0], false));
        }
    }
    for n in -8..=-5 {
        let (x, y, z) = cell((-13, -4, n));
        assert_eq!(w.get_block(x, y, z), block::WATER);
        assert!(h.server.water.is_source(x, y, z));
        assert!(h.server.registry.is_solid(w.get_block(x, y - 1, z)));
    }
}

fn restart(h: TestHost) -> TestHost {
    let clock = h.server.tick_counter;
    h.server.try_save().unwrap();
    drop(h);
    reopen(clock)
}

fn reopen(clock: u64) -> TestHost {
    let mut s = crate::server::GameServer::new(1, FOLDER.into(), SEED);
    s.initial_load_generating(false).unwrap();
    assert_eq!(s.tick_counter, clock);
    s.simulates_block_machines = true;
    TestHost::adopt(s)
}

fn stand(h: &mut TestHost, at: Cell) {
    assert!(spawn_safety::can_stand_exactly(h.world(), &h.server.registry, feet(at)), "{at:?}");
    h.teleport_player(0, feet(at));
}

fn harvest(h: &mut TestHost, at: Cell) {
    let from = beside(at);
    stand(h, from);
    can_aim(h, from, at);
    let crop = h.break_held(cell(at));
    assert!(crop.crop && !crop.drops.is_empty());
    assert_eq!(crop.replacement, block::AIR);
}

fn select(h: &mut TestHost, item: Item) -> usize {
    let p = &mut h.server.players[0];
    p.hotbar_slot = (0..9).find(|&i| p.inventory.slot(i).is_some_and(|s| s.item == item)).expect("carried item");
    p.hotbar_slot
}

// Aim at the empty bed, check both the local Use gate and the server's
// sowing rule, then spend a real seed and use the ordinary planting writer.
fn sow(h: &mut TestHost, at: Cell, seed: MaterialId) {
    stand(h, beside(at));
    let eye = h.server.players[0].player.eye_pos();
    let aim = (feet(at) - eye).normalize();
    let hit = crate::raycast::cast_ray(eye, aim, 4.5, h.world(), &h.server.registry).unwrap();
    let (x, y, z) = cell(at);
    assert_eq!(hit.block_pos, [x, y - 1, z]);
    assert!(crate::tool_uses::seeds_sown(Some(hit.block), hit.face_normal));
    let first = use_edits::sown_crop(seed).unwrap();
    let before = Before { old: read(h.world(), at), source: false };
    let change = BlockChange::with_meta(x, y, z, first, 0);
    let rule = use_edits::judge(UseKind::Sow, Some(&Item::Material(seed)), &change, before, h.world());
    assert_eq!(rule.verdict, Verdict::Legal);
    let slot = select(h, Item::Material(seed));
    assert!(h.server.players[0].inventory.consume_one_material(slot, seed));
    h.server.world.place_player_block_as(x, y, z, first, Some(&AuthorKey::Local(0)));
    assert_eq!(growth::conditions(h.world(), (x, y, z), false), Conditions::Watered);
}

// Let the ordinary rotating field rescan the full 16 by 16 region. No
// Trial probe, time multiplier or change to the presentation level.
fn life(h: &TestHost, field: &mut BloomField) -> f32 {
    let s = &h.server;
    for _ in 0..8 {
        field.tick(&TickInput {
            world: &s.world,
            ecs: &s.ecs,
            biome_gen: &s.biome_gen,
            registry: &s.registry,
            local_players: &[s.players[0].player.pos],
            remote_players: &[],
            creative: false,
            dt: 0.05,
            allow_grey_event: true,
            told_people: None,
            natural_known: true,
        });
    }
    field.region_terms((11, -13)).unwrap().0
}

// Exercise 25 minutes of ordinary farm scans in the lit bed without
// simulating unrelated movement, combat and nightfall for 30,000 ticks.
fn grow_in_daylight(h: &mut TestHost) {
    let s = &mut h.server;
    let start = s.tick_counter;
    for tick in start + 1..=start + 25 * 60 * 20 {
        if growth::crops_should_advance(tick) {
            growth::tick_growth(&mut s.world, tick, SEED, true);
        }
    }
    s.tick_counter += 25 * 60 * 20;
}

fn mend_sail(h: &mut TestHost) {
    use crate::item::MaterialId::{Canvas, HempFibre, RedDye, Stick};
    let fibre = Material(HempFibre);
    assert_eq!(h.carrying(fibre), 4);
    stand(h, (-4, 1, 2));
    can_aim(h, (-4, 1, 2), STORE);
    can_aim(h, (-4, 1, 2), (-6, 1, 2));
    let chest = h.server.world.chest_at_mut(cell(STORE)).unwrap();
    assert_eq!(chest.slots[0], Some(ItemStack::new_block(block::OAK_PLANKS, 10)));
    for _ in 0..2 {
        assert!(crate::chest_ui::withdraw_chest_slot(chest, 0, &mut h.server.players[0].inventory, false));
    }
    let oak = Block(block::OAK_PLANKS);
    assert_eq!(h.carrying(oak), 2);
    let blank = [Empty; 3];
    h.craft([[oak, Empty, Empty], [oak, Empty, Empty], blank]).unwrap();
    h.craft([[fibre, fibre, Empty], [fibre, fibre, Empty], blank]).unwrap();
    h.craft([[Block(block::FIELD_POPPY), Empty, Empty], blank, blank]).unwrap();
    let sail = h
        .craft([[Material(RedDye), Empty, Empty], [Material(Canvas), Empty, Empty], [Material(Stick), Empty, Empty]])
        .unwrap();
    assert_eq!(sail, ItemStack::new_block(block::SAIL_RED, 1));
    assert_eq!((h.carrying(oak), h.carrying(fibre)), (0, 0));

    stand(h, PIER);
    let eye = h.server.players[0].player.eye_pos();
    let up = Vec3::new(0.0, 1.0, -0.05).normalize();
    let hit = crate::raycast::cast_ray(eye, up, 4.5, h.world(), &h.server.registry).unwrap();
    let (x, y, z) = cell(ABOVE_PATCH);
    assert_eq!(hit.block_pos, [x, y, z]);
    assert_eq!((hit.block, hit.face_normal), (block::SAIL_WHITE, [0, -1, 0]));
    let panel = crate::placement::destination(hit.block_pos, hit.face_normal);
    assert_eq!(panel, cell(PATCH));
    let body = h.player_pos(0);
    assert!(!crate::placement::placement_blocked_by_player(panel, (body.x, body.y, body.z), true));
    assert_eq!(read(h.world(), PATCH), block::AIR);
    select(h, sail.item);
    assert_eq!(h.place_held(Hand::Main, panel, &AuthorKey::Local(0)), Some((block::SAIL_RED, false)));
    assert_eq!(h.carrying(Block(block::SAIL_RED)), 0);
}

#[test]
fn a_late_visitor_can_replant_the_grey_bed_and_mend_the_sail_after_a_restart() {
    use crate::item::MaterialId::{CornflowerSeeds, FieldPoppySeeds, HempSeeds};
    let _root = save::WorldsRootGuard::new(FOLDER);
    let mut h = start();
    let (meta, _) = new_world();
    save::save_world_meta(FOLDER, &meta).unwrap();
    h.server.world_name = FOLDER.into();
    h.server.pop_secret = meta.pop_secret.unwrap();
    h.server.simulates_block_machines = true;
    crate::lighting::run_initial_pass_for_column(&mut h.server.world, 11, -13, &h.server.registry);
    // Even the smallest seed rolls suffice. Pick two blue flowers on
    // the way down so all eight plants can come back after the setback.
    for (from, at) in [((-9, 1, 1), (-8, 1, 1)), ((-10, 1, 2), (-10, 1, 3))] {
        stand(&mut h, from);
        can_aim(&h, from, at);
        assert!(h.break_held(cell(at)).crop);
    }
    assert!(h.carrying(Material(CornflowerSeeds)) >= 2);
    stand(&mut h, beside(BLIGHT));
    // Fifteen seconds no longer matures a planting. The original stages
    // must survive up to the first natural spread.
    h.tick(300);
    let initial = [block::HEMP_STAGE_0, block::HEMP_STAGE_3, block::HEMP_STAGE_2, block::HEMP_STAGE_1];
    for (at, stage) in HEMP.into_iter().zip(initial) {
        assert_eq!(read(h.world(), at), stage, "initial bed at {at:?}");
    }

    // The first natural spread on this bank lands at 45 seconds. Save
    // off the machine beat so the restored phase matters to the result.
    h.tick(597);
    h.server.try_save().unwrap();
    // If the visitor clears the sick stem, the next plant is spared.
    can_aim(&h, beside(BLIGHT), BLIGHT);
    assert!(h.break_held(cell(BLIGHT)).drops.is_empty());
    h.tick(3);
    assert_eq!(read(h.world(), NEIGHBOUR), block::HEMP_STAGE_2);
    drop(h);

    // Reopen the same moment, this time leaving the old stem in place.
    let mut h = reopen(897);
    check_stem(h.world(), BLIGHT);
    assert_eq!(read(h.world(), NEIGHBOUR), block::HEMP_STAGE_2);
    h.tick(3);
    check_stem(h.world(), NEIGHBOUR);
    for (at, stage) in HEMP.into_iter().zip(initial) {
        assert_eq!(read(h.world(), at), stage);
    }
    let mut field = BloomField::new();
    let hurt = life(&h, &mut field);
    for at in [BLIGHT, NEIGHBOUR] {
        stand(&mut h, beside(at));
        can_aim(&h, beside(at), at);
        assert!(h.break_held(cell(at)).drops.is_empty());
    }
    grow_in_daylight(&mut h);
    for at in HEMP.into_iter().chain([POPPY]) {
        harvest(&mut h, at);
    }
    for at in HEMP.into_iter().chain([BLIGHT, NEIGHBOUR, POPPY]) {
        let seed = if at == POPPY {
            FieldPoppySeeds
        } else if at == BLIGHT || at == HEMP[2] {
            CornflowerSeeds
        } else {
            HempSeeds
        };
        sow(&mut h, at, seed);
    }
    assert!(life(&h, &mut field) > hurt, "the living cover returns");
    h.tick(101);
    let mut h = restart(h);
    assert_eq!(read(h.world(), BLIGHT), block::CORNFLOWER_STAGE_0);
    assert_eq!(read(h.world(), NEIGHBOUR), block::HEMP_STAGE_0);
    grow_in_daylight(&mut h);
    for (at, ripe) in [(BLIGHT, block::CORNFLOWER), (NEIGHBOUR, block::HEMP_STAGE_3), (POPPY, block::FIELD_POPPY)] {
        let (x, y, z) = cell(at);
        assert_eq!(read(h.world(), at), ripe);
        assert!(h.world().is_placed(x, y, z) && !h.world().is_free_cell(x, y, z));
        assert_eq!(h.world().author_at(x, y, z), Some(&AuthorKey::Local(0)));
        assert_eq!(h.world().meta_at(x, y, z), 0);
    }
    mend_sail(&mut h);
    let h = restart(h);
    assert_eq!(read(h.world(), PATCH), block::SAIL_RED);
    assert_eq!(h.world().chest_at(cell(STORE)).unwrap().slots[0], Some(ItemStack::new_block(block::OAK_PLANKS, 8)));
    assert_eq!(read(h.world(), BLIGHT), block::CORNFLOWER);
    assert_eq!(read(h.world(), NEIGHBOUR), block::HEMP_STAGE_3);
    assert!(h.world().places.places.is_empty());
}
