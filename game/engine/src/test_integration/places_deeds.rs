//! Tier 3 S2 step B4a — the deeds Built and Tended (T §7.2) on the authority (`TestHost`, a real
//! `HostedServer`, and a world saved and loaded): the seen set `note_author` fills, kept credit
//! `note_cleared` marks, the cells `forget_cells` drops, and the day mark that counts and admits.
//!
//! "A person of the place" is the founder, who has a member row from the day the Hearth is placed
//! (S1); the guest is `guest()`, a key with no row. Place A's Hearth is at `HEARTH`, so its footprint
//! runs from x, z = -32 to 111. The day mark is taken by driving `places_phase::run` at a tick of a
//! new world day, with a body standing in the place (a Place with nobody near it takes no mark).

use super::places::{break_hearth, host, lived_days, place_hearth, FOUNDER};
use super::places_blasts::{at, built, strike};
use super::places_interrupted::{Rig, CELL, SITES};
use crate::authorship::AuthorKey;
use crate::block;
use crate::places::hooks::PresentName;
use crate::places::standing::{forget_cells, note_author, note_cleared, DeedKind, DEED_BUILT, DEED_TENDED};
use crate::places::state::{Cell, PlaceKey};
use crate::places_phase;
use crate::save::WorldsRootGuard;
use crate::test_harness::TestHost;
use crate::world::World;
use glam::Vec3;

pub(super) const HEARTH: Cell = (40, 64, 40);
pub(super) const BODY: Vec3 = Vec3::new(41.5, 65.0, 41.5);
pub(super) const NAME: &str = "Wren";

pub(super) fn guest() -> AuthorKey {
    AuthorKey::Npub("npub1guest".into())
}

pub(super) fn key_a() -> PlaceKey {
    PlaceKey::new(2, 2)
}

/// A Survival authority with a pace and Place A founded by the founder.
pub(super) fn deed_world() -> TestHost {
    let mut h = host(2);
    h.server.simulates_block_machines = true;
    lived_days(&mut h.server.world, 4);
    place_hearth(&mut h.server.world, HEARTH, &FOUNDER).expect("A's Hearth");
    h
}

/// The i-th cell of a row of guest's blocks and of crops.
pub(super) fn wall(i: i32) -> Cell {
    (50 + i, 64, 50)
}
pub(super) fn crop(i: i32) -> Cell {
    (50 + i, 64, 60)
}

/// `who` places `b` at `cell` as the hand does: the block and its author, then the hook.
pub(super) fn put(w: &mut World, cell: Cell, b: block::BlockId, who: &AuthorKey) {
    w.place_player_block_as(cell.0, cell.1, cell.2, b, Some(who));
    note_author(w, cell, who, NAME, false);
}

pub(super) fn build_walls(w: &mut World, who: &AuthorKey, n: i32) {
    for i in 0..n {
        put(w, wall(i), block::STONE, who);
    }
}

pub(super) fn plant_crops(w: &mut World, who: &AuthorKey, n: i32) {
    for i in 0..n {
        put(w, crop(i), block::WHEAT_STAGE_0, who);
    }
}

/// A member clears `cell` by hand: the hook just before, then the break.
fn break_by(w: &mut World, cell: Cell, by: &AuthorKey) {
    note_cleared(w, cell, by);
    w.set_block(cell.0, cell.1, cell.2, block::AIR);
}

/// The Places step on the first step of world day `day`, with a body in place A (and the names of
/// whoever `present` lists).
fn day_mark_with(w: &mut World, ecs: &hecs::World, gen_: &crate::biome::BiomeGenerator, reg: &block::BlockRegistry, day: u64, present: &[PresentName]) {
    places_phase::run(w, ecs, gen_, reg, &[BODY], present, day * 24_000);
}

pub(super) fn day_mark(h: &mut TestHost, day: u64) {
    let s = &mut h.server;
    day_mark_with(&mut s.world, &s.ecs, &s.biome_gen, &s.registry, day, &[]);
}

pub(super) fn is_member(w: &World, who: &AuthorKey) -> bool {
    w.places.places[&key_a()].members.contains_key(who)
}

pub(super) fn earned(w: &World, who: &AuthorKey) -> Option<u8> {
    w.places.places[&key_a()].pending.get(who).map(|r| r.earned)
}

fn seen(w: &World, who: &AuthorKey, kind: DeedKind, cell: Cell) -> (bool, bool) {
    w.places.places[&key_a()].pending.get(who).map_or((false, false), |r| (r.seen.contains(kind, cell), r.seen.is_kept(kind, cell)))
}

/// Put `cell` in the guest's Built set as the guest's, as if it had been seen placed there (a plain
/// entry, or a kept mark): for a cell that holds nothing now, which no placement can seed.
fn seed_built(w: &mut World, cell: Cell, kept: bool) {
    let row = w.places.places.get_mut(&key_a()).and_then(|p| p.pending.get_mut(&guest())).expect("the guest has a row");
    assert!(row.seen.insert(DeedKind::Built, cell, &|_| Some(true)));
    if kept {
        row.seen.mark_kept(cell);
    }
}

// ── Counting and admission ────────────────────────────────────────────────────────────────────

/// A guest builds 16 paid blocks and plants 8 crops, then leaves before any day mark, with no Shelf
/// transfer, Feast or Welcome to make a row: the placements made it. Admitted at the next day mark
/// under the name it last showed in the place, while away.
#[test]
fn a_guest_who_left_is_admitted_at_the_day_mark_under_the_name_last_seen() {
    let mut h = deed_world();
    let w = &mut h.server.world;
    build_walls(w, &guest(), 16);
    plant_crops(w, &guest(), 8);
    assert_eq!(earned(w, &guest()), Some(0), "the placements made the row, with no deed earned");
    assert_eq!(w.places.places[&key_a()].pending[&guest()].last_name, NAME, "named as it was when it placed");
    // A Places step while the guest stands in the place, under a newer name; then it leaves.
    let s = &mut h.server;
    let here = PresentName { pos: BODY, key: guest(), name: "Wren the Second".into() };
    day_mark_with(&mut s.world, &s.ecs, &s.biome_gen, &s.registry, 0, &[here]);
    assert_eq!(s.world.places.places[&key_a()].pending[&guest()].last_name, "Wren the Second", "the name is refreshed while it is there");
    assert!(!is_member(&s.world, &guest()), "no day mark yet");
    day_mark(&mut h, 1);
    let w = &h.server.world;
    assert!(is_member(w, &guest()), "admitted at the day mark, away");
    assert!(!w.places.places[&key_a()].pending.contains_key(&guest()), "its pending row is gone");
    assert_eq!(w.places.places[&key_a()].members[&guest()].last_name, "Wren the Second", "under the name last seen");
}

/// Fifteen blocks are short; 16 earn Built; two kinds are needed.
#[test]
fn one_deed_is_not_enough_and_fifteen_blocks_are_short() {
    let mut h = deed_world();
    build_walls(&mut h.server.world, &guest(), 15);
    day_mark(&mut h, 1);
    assert_eq!(earned(&h.server.world, &guest()), Some(0), "15 blocks earn nothing");
    put(&mut h.server.world, wall(15), block::STONE, &guest());
    day_mark(&mut h, 2);
    assert_eq!(earned(&h.server.world, &guest()), Some(DEED_BUILT), "16 earn Built");
    assert!(!is_member(&h.server.world, &guest()), "one kind makes no member");
    plant_crops(&mut h.server.world, &guest(), 8);
    day_mark(&mut h, 3);
    assert!(is_member(&h.server.world, &guest()), "a second kind does");
}

/// Pulling crops up and planting them again earns nothing more than leaving them: seven crops
/// planted, pulled and planted again over the same cells are seven, and the eighth makes Tended.
#[test]
fn replanting_earns_no_more_than_planting_once() {
    let mut h = deed_world();
    let w = &mut h.server.world;
    plant_crops(w, &guest(), 7);
    for _ in 0..3 {
        for i in 0..7 {
            break_by(w, crop(i), &guest());
        }
        plant_crops(w, &guest(), 7);
    }
    assert_eq!(w.places.places[&key_a()].pending[&guest()].seen.len(DeedKind::Tended), 7, "the same seven cells");
    day_mark(&mut h, 1);
    assert_eq!(earned(&h.server.world, &guest()), Some(0), "seven crops, however often planted, are short");
    put(&mut h.server.world, crop(7), block::WHEAT_STAGE_0, &guest());
    day_mark(&mut h, 2);
    assert_eq!(earned(&h.server.world, &guest()), Some(DEED_TENDED));
}

/// A block placed before the Place was founded cannot be seen placing in it (no row, no seen cell),
/// and neither can one a piston brought in: nothing earns a deed but what was done in the place.
#[test]
fn blocks_that_stood_before_the_place_was_founded_earn_no_deed() {
    let mut h = host(2);
    lived_days(&mut h.server.world, 4);
    let w = &mut h.server.world;
    build_walls(w, &guest(), 16); // no Place: the hook finds none
    plant_crops(w, &guest(), 8);
    place_hearth(w, HEARTH, &FOUNDER).expect("A's Hearth");
    assert_eq!(earned(w, &guest()), None, "no row was made");
    day_mark(&mut h, 1);
    day_mark(&mut h, 2);
    assert!(!is_member(&h.server.world, &guest()), "and no deed, however long it stands");
    assert!(h.server.world.places.places[&key_a()].pending.is_empty());
}

/// The first accepted placement makes the row; a founder or a member makes none; creative and a
/// free placement make none; the name is only ever written into a row that is made.
#[test]
fn the_first_placement_makes_the_row_and_only_for_a_guest_in_survival() {
    let mut h = deed_world();
    let w = &mut h.server.world;
    put(w, wall(0), block::STONE, &FOUNDER);
    assert!(w.places.places[&key_a()].pending.is_empty(), "the founder is of the place");
    w.place_player_block_as(wall(1).0, wall(1).1, wall(1).2, block::STONE, Some(&guest()));
    note_author(w, wall(1), &guest(), NAME, true);
    assert!(w.places.places[&key_a()].pending.is_empty(), "a free placement makes no row");
    w.places.creative = true;
    put(w, wall(2), block::STONE, &guest());
    w.places.creative = false;
    assert!(w.places.places[&key_a()].pending.is_empty(), "nor does Creative");
    // A placement outside the Place's footprint makes none.
    put(w, (900, 64, 900), block::STONE, &guest());
    assert!(w.places.places[&key_a()].pending.is_empty());
    put(w, wall(3), block::STONE, &guest());
    let day = w.use_record.lived_day();
    let row = &w.places.places[&key_a()].pending[&guest()];
    assert_eq!((row.earned, row.last_deed_lived_day, row.last_name.as_str()), (0, day, NAME));
    put(w, wall(4), block::STONE, &guest());
    assert_eq!(w.places.places[&key_a()].pending[&guest()].seen.len(DeedKind::Built), 2);
}

/// A new member's three lived days: they cannot break the Hearth the day they join, nor two days
/// on; the third lived day, they may.
#[test]
fn a_new_member_cannot_break_the_hearth_for_three_lived_days() {
    let mut h = deed_world();
    build_walls(&mut h.server.world, &guest(), 16);
    plant_crops(&mut h.server.world, &guest(), 8);
    day_mark(&mut h, 1);
    assert!(is_member(&h.server.world, &guest()), "admitted");
    let w = &mut h.server.world;
    assert!(break_hearth(w, HEARTH, Some(&guest()), false).is_err(), "the day they join");
    lived_days(w, 2);
    assert!(break_hearth(w, HEARTH, Some(&guest()), false).is_err(), "two lived days on");
    lived_days(w, 1);
    assert!(break_hearth(w, HEARTH, Some(&guest()), false).is_ok(), "three lived days on");
}

/// What an export leaves of a Hearth place is its footprint with no founder and no member (T §11.2). The
/// first guest to reach standing there is its first member and is no founder: the three-lived-day wait
/// holds for them as for anyone, and the old founder, now nobody's, may not break the Hearth either.
#[test]
fn the_first_member_after_an_export_is_no_founder() {
    let mut h = deed_world();
    {
        let place = h.server.world.places.places.get_mut(&key_a()).expect("place A");
        place.founder = None;
        place.members.clear();
        place.pending.clear();
    }
    assert!(break_hearth(&mut h.server.world, HEARTH, Some(&FOUNDER), false).is_err(), "the old founder is no one's now");
    build_walls(&mut h.server.world, &guest(), 16);
    plant_crops(&mut h.server.world, &guest(), 8);
    day_mark(&mut h, 1);
    let w = &mut h.server.world;
    assert!(is_member(w, &guest()), "the first guest to reach standing is admitted");
    let place = &w.places.places[&key_a()];
    assert!(place.founder.is_none(), "and no founder is made of them");
    assert!(!crate::places::standing::is_founder(place, Some(&guest())));
    assert!(break_hearth(w, HEARTH, Some(&guest()), false).is_err(), "the day they join, they wait like any new member");
    lived_days(w, 2);
    assert!(break_hearth(w, HEARTH, Some(&guest()), false).is_err(), "two lived days on");
    lived_days(w, 1);
    assert!(break_hearth(w, HEARTH, Some(&guest()), false).is_ok(), "three lived days on");
}

/// A row with no new deed for 30 lived days is dropped at a day mark; one a day short is kept.
#[test]
fn a_pending_row_is_dropped_after_thirty_lived_days() {
    let mut h = deed_world();
    put(&mut h.server.world, wall(0), block::STONE, &guest());
    lived_days(&mut h.server.world, 29);
    day_mark(&mut h, 1);
    assert!(earned(&h.server.world, &guest()).is_some(), "29 lived days on: the row stays");
    lived_days(&mut h.server.world, 1);
    day_mark(&mut h, 2);
    assert_eq!(earned(&h.server.world, &guest()), None, "30 lived days on: it is dropped");
}

// ── Kept credit ───────────────────────────────────────────────────────────────────────────────

/// A guest builds 16 paid blocks and plants 8 crops; before the day mark a member breaks some blocks
/// and pulls up some crops: both deeds still count once at that day mark, and the cells are then
/// dropped. A cell the guest clears itself does not count; and after a save and a load the kept
/// marks are gone.
#[test]
fn a_member_cannot_undo_a_guests_deed_by_breaking_it() {
    let mut h = deed_world();
    let w = &mut h.server.world;
    build_walls(w, &guest(), 16);
    plant_crops(w, &guest(), 8);
    for i in 0..5 {
        break_by(w, wall(i), &FOUNDER);
    }
    for i in 0..3 {
        break_by(w, crop(i), &FOUNDER);
    }
    assert_eq!(seen(w, &guest(), DeedKind::Built, wall(0)), (true, true), "kept");
    day_mark(&mut h, 1);
    let w = &h.server.world;
    assert!(is_member(w, &guest()), "both deeds counted once at the day mark");
    assert_eq!((at(&h, wall(0)), at(&h, crop(0))), (block::AIR, block::AIR));

    // The guest's own clearing takes the cell out: 15 stand, one cleared by itself, one by nobody.
    let mut h = deed_world();
    let w = &mut h.server.world;
    build_walls(w, &guest(), 16);
    break_by(w, wall(0), &guest());
    assert_eq!(seen(w, &guest(), DeedKind::Built, wall(0)), (false, false), "out of the set");
    day_mark(&mut h, 1);
    assert_eq!(earned(&h.server.world, &guest()), Some(0), "15 stand: Built is not earned");
}

/// Kept marks are runtime: a member's clearing, then a save and a load, and the credit is gone.
#[test]
fn kept_credit_does_not_survive_a_save_and_load() {
    let _root = WorldsRootGuard::new("places-deeds-kept");
    for site in SITES {
        let mut rig = Rig::new(site, "kept");
        lived_days(rig.world(), 5);
        place_hearth(rig.world(), CELL, &FOUNDER).expect("the founder's Hearth");
        let cells: Vec<Cell> = (0..16).map(|i| (CELL.0 + 3 + i, CELL.1, CELL.2 + 3)).collect();
        for c in &cells {
            put(rig.world(), *c, block::STONE, &guest());
        }
        for c in &cells[..3] {
            break_by(rig.world(), *c, &FOUNDER);
        }
        rig.save().expect("a whole save");
        let mut w = rig.load();
        let key = PlaceKey::new(25, 25);
        let row = &w.places.places[&key].pending[&guest()];
        assert!(row.seen.is_empty(), "{site:?}: nothing seen survives a load");
        let gen_ = crate::biome::BiomeGenerator::new(42, crate::biome::Generator::V2);
        let (ecs, reg) = (hecs::World::new(), block::BlockRegistry::new());
        places_phase::run(&mut w, &ecs, &gen_, &reg, &[Vec3::new(CELL.0 as f32 + 1.5, 65.0, CELL.2 as f32 + 1.5)], &[], 24_000);
        assert_eq!(w.places.places[&key].pending[&guest()].earned, 0, "{site:?}: the credit is gone with the marks");
    }
}

/// A member clears a guest's build at the guest's own request, by hand, with a keg they lit by hand
/// and with a flint-and-steel strike on a flammable block: the cells still count.
#[test]
fn a_member_clearing_a_guests_build_at_their_request_still_counts() {
    // By hand.
    let mut h = deed_world();
    build_walls(&mut h.server.world, &guest(), 16);
    for i in 0..16 {
        break_by(&mut h.server.world, wall(i), &FOUNDER);
    }
    plant_crops(&mut h.server.world, &guest(), 8);
    day_mark(&mut h, 1);
    assert!(is_member(&h.server.world, &guest()), "by hand: 16 kept cells and 8 crops");

    // With a keg the member lit by hand: sixteen of the guest's blocks round it go with the blast.
    let mut h = deed_world();
    let keg = (60, 64, 80);
    let walls: Vec<Cell> = (0..16).map(|i| (59 + i % 3, 63 + (i / 3) % 3, 81 + i / 9)).collect();
    built(&mut h, keg, block::BLASTING_KEG, &FOUNDER);
    for c in &walls {
        put(&mut h.server.world, *c, block::STONE, &guest());
    }
    plant_crops(&mut h.server.world, &guest(), 8);
    assert!(strike(&mut h, keg, &FOUNDER), "the member lights it");
    h.tick(340);
    assert_eq!(at(&h, keg), block::AIR, "the keg went off");
    let cleared = walls.iter().filter(|c| at(&h, **c) == block::AIR).count();
    assert!(cleared >= 8, "the blast took the guest's blocks ({cleared})");
    day_mark(&mut h, 1);
    // Those the blast cleared count once as kept; those it left stand and count as ever.
    assert!(is_member(&h.server.world, &guest()), "with a keg lit by hand: every cell counts");

    // A strike on a flammable block: the block is replaced by the flame there and then.
    let mut h = deed_world();
    build_walls(&mut h.server.world, &guest(), 15);
    put(&mut h.server.world, wall(15), block::OAK_PLANKS, &guest());
    plant_crops(&mut h.server.world, &guest(), 8);
    assert!(strike(&mut h, wall(15), &FOUNDER), "the member's strike takes");
    assert_eq!(at(&h, wall(15)), block::FIRE, "the struck block is cleared by the strike itself");
    assert_eq!(seen(&h.server.world, &guest(), DeedKind::Built, wall(15)), (true, true), "and was marked kept first");
    h.tick(400);
    day_mark(&mut h, 1);
    assert!(is_member(&h.server.world, &guest()), "with a strike: 15 stand and one was struck");

    // A guest's own strike is refused before anything changes (the control).
    let mut h = deed_world();
    put(&mut h.server.world, wall(0), block::OAK_PLANKS, &guest());
    assert!(!strike(&mut h, wall(0), &guest()), "a guest may not burn it, its own included");
}

/// A piston, a fall, a Plan stamp and an operator's `/fill` over a seen cell end its eligibility
/// (and the cell they fill is not seen either): the day mark counts none of them.
#[test]
fn movement_a_stamp_and_a_fill_end_a_cells_eligibility() {
    let mut h = deed_world();
    let w = &mut h.server.world;
    // A piston shoves the guest's block one cell; neither the cell it left nor the one it landed in is seen.
    w.set_block(70, 70, 70, block::STICKY_PISTON);
    w.set_meta((70, 70, 70), 5);
    put(w, (71, 70, 70), block::STONE, &guest());
    // The destination is already a plain seen entry (an earlier block of the guest's, since gone):
    // the landing takes it out too, which dropping only the cell the block left would not.
    seed_built(w, (72, 70, 70), false);
    assert_eq!(seen(w, &guest(), DeedKind::Built, (72, 70, 70)), (true, false), "seeded");
    crate::piston::extend(w, (70, 70, 70), 5);
    assert_eq!(w.get_block(72, 70, 70), block::STONE, "shoved");
    assert_eq!(seen(w, &guest(), DeedKind::Built, (71, 70, 70)), (false, false), "the cell it left");
    assert_eq!(seen(w, &guest(), DeedKind::Built, (72, 70, 70)), (false, false), "the cell it landed in");
    // A fall.
    for x in 80..=80 {
        w.set_block(x, 63, 80, block::STONE);
    }
    put(w, (80, 65, 80), block::SAND, &guest());
    seed_built(w, (80, 64, 80), false);
    // The control: a sand block of the guest's resting on stone does not fall, so nothing is forgotten.
    w.set_block(82, 64, 80, block::STONE);
    put(w, (82, 65, 80), block::SAND, &guest());
    let (reg, mut water) = (block::BlockRegistry::new(), crate::water::WaterSystem::new());
    crate::falling_blocks::tick_falling_blocks(w, &reg, &mut water, &[Vec3::new(80.0, 64.0, 80.0)], 15);
    assert_eq!(w.get_block(80, 64, 80), block::SAND, "it fell");
    assert_eq!(seen(w, &guest(), DeedKind::Built, (80, 65, 80)), (false, false), "the cell it left");
    assert_eq!(seen(w, &guest(), DeedKind::Built, (80, 64, 80)), (false, false), "and the cell it landed in");
    assert_eq!(w.get_block(82, 65, 80), block::SAND, "the supported one stays");
    assert_eq!(seen(w, &guest(), DeedKind::Built, (82, 65, 80)), (true, false), "a refused fall keeps its entry");
    // An operator's fill.
    put(w, (90, 64, 90), block::STONE, &guest());
    let mut changed = Vec::new();
    crate::worldedit::write_cell(w, [90, 64, 90], block::DIRT, &mut changed);
    assert_eq!(seen(w, &guest(), DeedKind::Built, (90, 64, 90)), (false, false), "a /fill over it");
    // A Plan stamp by the founder over a guest's cell: no kept credit, the cell is out.
    put(w, (62, 64, 62), block::OAK_PLANKS, &guest());
    let anchor: Cell = (60, 63, 60);
    w.construction_anchors.insert(
        anchor,
        crate::plan::ConstructionAnchorData {
            plan: crate::plan::PlanData::debug_3x3_stone(),
            rotations: 0,
            anchor,
            placed_index: 0,
            locked_materials: vec![crate::item::ItemStack::new_block(block::STONE, 9)],
            is_creative_build: false,
            pace_divider: 1,
            pace_counter: 0,
            builder_credit: None,
        },
    );
    w.authors.set_starter(anchor, Some(&FOUNDER));
    for _ in 0..14 {
        crate::plan::tick_build(w, anchor);
    }
    assert_eq!(w.get_block(62, 64, 62), block::STONE, "the stamp covered it");
    assert_eq!(seen(w, &guest(), DeedKind::Built, (62, 64, 62)), (false, false), "no longer seen, and not kept");
    // `forget_cells` on a cell nobody sees is nothing.
    forget_cells(w, &[(999, 64, 999)]);
    // A guest's own Plan: its stamp is its placement, noted like a hand's.
    let anchor2: Cell = (100, 63, 100);
    let mut plan = w.construction_anchors[&anchor].clone();
    plan.anchor = anchor2;
    plan.placed_index = 0;
    plan.locked_materials = vec![crate::item::ItemStack::new_block(block::STONE, 9)];
    w.construction_anchors.insert(anchor2, plan);
    w.authors.set_starter(anchor2, Some(&guest()));
    for _ in 0..14 {
        crate::plan::tick_build(w, anchor2);
    }
    let stamped = (100..103).flat_map(|x| (100..103).map(move |z| (x, 64, z))).filter(|c| seen(w, &guest(), DeedKind::Built, *c).0).count();
    assert_eq!(stamped, 9, "the starter's stamped blocks are seen: {stamped}");
}

/// A blast lit by a guest, or by nobody, that consumes a guest's keg as its centre gives that cell no
/// kept credit and leaves the set; a person of the place's blast through the same kind of keg does.
#[test]
fn a_keg_consumed_by_a_blast_earns_kept_credit_only_from_a_person_of_the_place() {
    let mut h = deed_world();
    let other = AuthorKey::Npub("npub1other".into());
    let (k1, k2) = ((80, 64, 45), (84, 64, 45)); // the founder's keg chains a guest's
    built(&mut h, k1, block::BLASTING_KEG, &FOUNDER);
    put(&mut h.server.world, k2, block::BLASTING_KEG, &guest());
    let (g1, g2) = ((80, 64, 75), (84, 64, 75)); // another guest's keg chains a guest's
    built(&mut h, g1, block::BLASTING_KEG, &other);
    put(&mut h.server.world, g2, block::BLASTING_KEG, &other);
    assert!(strike(&mut h, k1, &FOUNDER));
    assert!(strike(&mut h, g1, &other), "a guest lights its own keg");
    for _ in 0..600 {
        h.tick(1);
    }
    assert_eq!((at(&h, k1), at(&h, k2), at(&h, g1), at(&h, g2)), (block::AIR, block::AIR, block::AIR, block::AIR), "every keg used up");
    let w = &h.server.world;
    assert_eq!(seen(w, &guest(), DeedKind::Built, k2), (true, true), "a member's chain through it: kept credit");
    assert_eq!(seen(w, &other, DeedKind::Built, g2), (false, false), "a guest's chain: no credit, and out of the set");
}

/// The guest's own machinery: pistons push its 16 blocks and its saplings grow into trees before the day
/// mark. No Built and no Tended, and the cells the blocks land in earn nothing. (The pistons are the
/// world's, not the guest's: a placed piston is a block of the guest's too.)
#[test]
fn machinery_a_guest_sets_off_earns_no_kept_credit() {
    let mut h = deed_world();
    let w = &mut h.server.world;
    let rows: Vec<i32> = (0..16).map(|i| 40 + 2 * i).collect();
    for &z in &rows {
        w.set_block(50, 70, z, block::PISTON);
        w.set_meta((50, 70, z), 5);
        put(w, (51, 70, z), block::STONE, &guest());
    }
    for &z in &rows {
        crate::piston::extend(w, (50, 70, z), 5);
    }
    for &z in &rows {
        assert_eq!(w.get_block(52, 70, z), block::STONE, "pushed");
        assert_eq!(seen(w, &guest(), DeedKind::Built, (51, 70, z)), (false, false), "the cell it left");
        assert_eq!(seen(w, &guest(), DeedKind::Built, (52, 70, z)), (false, false), "and the cell it landed in earn nothing");
    }
    // Eight saplings on grass, planted by the guest, grow into trees (the growth pass itself).
    for i in 0..8 {
        w.set_block(60 + 4 * i, 63, 90, block::GRASS);
        put(w, (60 + 4 * i, 64, 90), block::SAPLING_OAK, &guest());
        w.set_block_light_at(60 + 4 * i, 64, 90, 15);
    }
    let saplings: Vec<Cell> = (0..8).map(|i| (60 + 4 * i, 64, 90)).collect();
    let mut grown = 0;
    for k in 1..2000u64 {
        let t = k * crate::growth::CROP_GROWTH_TICKS_PER_STAGE;
        grown += crate::growth::advance_saplings(w, t, 7, saplings.clone()).len().min(1);
        if saplings.iter().all(|c| crate::block::species_for_sapling(w.get_block(c.0, c.1, c.2)).is_none()) {
            break;
        }
    }
    assert!(grown > 0, "the saplings grew");
    assert!(saplings.iter().all(|c| crate::block::species_for_sapling(w.get_block(c.0, c.1, c.2)).is_none()), "every sapling is a tree now");
    day_mark(&mut h, 1);
    assert_eq!(earned(&h.server.world, &guest()), Some(0), "no Built and no Tended");
}

/// A kept mark, once made, counts once at the next day mark whatever is written into its cell afterwards
/// (T §7.2, J13): a piston head's landing, a fall, a Plan stamp and an operator's fill into a cell a member
/// cleared leave it alone, so a member cannot undo a guest's credit that way. Twelve blocks stand and four
/// cells were cleared by the founder (each then written into once): 12 and 4 kept make Built.
#[test]
fn a_kept_mark_counts_at_the_day_mark_whatever_is_written_into_its_cell_afterwards() {
    let mut h = deed_world();
    let w = &mut h.server.world;
    build_walls(w, &guest(), 12);
    let (piston_to, fall_to, stamp_at, fill_at) = ((72, 70, 70), (80, 64, 80), (62, 64, 62), (90, 64, 90));
    for cell in [piston_to, fall_to, stamp_at, fill_at] {
        seed_built(w, cell, true);
    }
    // A piston shoves the founder's block into the kept cell.
    w.set_block(70, 70, 70, block::STICKY_PISTON);
    w.set_meta((70, 70, 70), 5);
    w.place_player_block_as(71, 70, 70, block::STONE, Some(&FOUNDER));
    crate::piston::extend(w, (70, 70, 70), 5);
    assert_eq!(w.get_block(72, 70, 70), block::STONE, "shoved into it");
    // A founder's sand block falls into the kept cell.
    w.set_block(80, 63, 80, block::STONE);
    w.place_player_block_as(80, 65, 80, block::SAND, Some(&FOUNDER));
    let (reg, mut water) = (block::BlockRegistry::new(), crate::water::WaterSystem::new());
    crate::falling_blocks::tick_falling_blocks(w, &reg, &mut water, &[Vec3::new(80.0, 64.0, 80.0)], 15);
    assert_eq!(w.get_block(80, 64, 80), block::SAND, "fell into it");
    // The founder's Plan is stamped over it.
    let anchor: Cell = (60, 63, 60);
    start_plan(w, anchor, &FOUNDER, false, false);
    for _ in 0..5 {
        crate::plan::tick_build(w, anchor);
    }
    assert_eq!(w.get_block(62, 64, 62), block::STONE, "stamped over it");
    // An operator's fill.
    let mut changed = Vec::new();
    crate::worldedit::write_cell(w, [90, 64, 90], block::DIRT, &mut changed);
    assert_eq!(w.get_block(90, 64, 90), block::DIRT, "filled");
    for cell in [piston_to, fall_to, stamp_at, fill_at] {
        assert_eq!(seen(w, &guest(), DeedKind::Built, cell), (true, true), "{cell:?} keeps its kept mark");
    }
    day_mark(&mut h, 1);
    assert_eq!(earned(&h.server.world, &guest()), Some(DEED_BUILT), "12 stand and the 4 kept ones count");
}

/// A kept mark is not the guest's own to lose by anything but a paid placement (T §7.2, review of the B4 fix steps).
/// Fifteen blocks stand and a sixteenth cell was kept (a member cleared it); an operator's fill writes into it, then the
/// guest breaks what is there and empties a bucket into it: the mark stands and counts at the day mark. The control: the
/// guest's own paid placement into a kept cell turns the mark into a plain entry (the new block is what counts), which
/// then fails the day mark once its block is gone.
#[test]
fn a_guests_own_break_or_bucket_leaves_a_kept_mark_and_only_a_paid_placement_clears_it() {
    let mut h = deed_world();
    let w = &mut h.server.world;
    build_walls(w, &guest(), 15);
    let cell: Cell = (90, 64, 90);
    seed_built(w, cell, true);
    let mut changed = Vec::new();
    crate::worldedit::write_cell(w, [90, 64, 90], block::DIRT, &mut changed);
    assert_eq!(seen(w, &guest(), DeedKind::Built, cell), (true, true), "the fill left the mark");
    break_by(w, cell, &guest());
    assert_eq!(seen(w, &guest(), DeedKind::Built, cell), (true, true), "the guest's own break leaves it");
    note_cleared(w, cell, &guest());
    w.set_block(cell.0, cell.1, cell.2, block::WATER);
    assert_eq!(seen(w, &guest(), DeedKind::Built, cell), (true, true), "so does its bucket");
    day_mark(&mut h, 1);
    assert_eq!(earned(&h.server.world, &guest()), Some(DEED_BUILT), "15 stand and the kept mark counts: 16");

    // The control, on a fresh world.
    let mut h = deed_world();
    let w = &mut h.server.world;
    build_walls(w, &guest(), 15);
    seed_built(w, cell, true);
    note_cleared(w, cell, &guest());
    put(w, cell, block::STONE, &guest());
    assert_eq!(seen(w, &guest(), DeedKind::Built, cell), (true, false), "a paid placement into it makes it a plain entry");
    w.set_block(cell.0, cell.1, cell.2, block::AIR);
    day_mark(&mut h, 1);
    assert_eq!(earned(&h.server.world, &guest()), Some(0), "so with its block gone it counts for nothing: 15");
}

/// Creative judges nothing, but a hand planting there still changes its cell (T §7.2, review of the B4 fix steps):
/// eight crops are seen, a bear eats two (their entries stay, failing the day mark's test), the world goes Creative, two
/// free plantings go into those cells, and Survival returns before the day mark. The plantings were paid for by no one,
/// so they must not revive the entries: six crops count, and no Tended.
#[test]
fn a_creative_planting_does_not_revive_a_failed_seen_cell() {
    let mut h = deed_world();
    let w = &mut h.server.world;
    plant_crops(w, &guest(), 8);
    for i in 0..2 {
        w.set_block(crop(i).0, crop(i).1, crop(i).2, block::AIR);
    }
    w.places.creative = true;
    for i in 0..2 {
        put(w, crop(i), block::WHEAT_STAGE_0, &guest());
    }
    // A hand clearing in Creative drops an entry the same way: the cell is a seen entry before, and no
    // longer in the guest's set right after (the replanting below would otherwise count the same).
    assert_eq!(seen(w, &guest(), DeedKind::Tended, crop(2)), (true, false), "crop 2 is a plain seen entry before the clearing");
    note_cleared(w, crop(2), &guest());
    assert_eq!(seen(w, &guest(), DeedKind::Tended, crop(2)), (false, false), "the Creative clearing took it out of the guest's seen set");
    w.set_block(crop(2).0, crop(2).1, crop(2).2, block::AIR);
    w.places.creative = false;
    assert!(!seen(w, &guest(), DeedKind::Tended, crop(0)).0 && !seen(w, &guest(), DeedKind::Tended, crop(1)).0, "forgotten");
    put(w, crop(2), block::WHEAT_STAGE_0, &guest());
    day_mark(&mut h, 1);
    assert_eq!(earned(&h.server.world, &guest()), Some(0), "five unbroken crops and the replanted one are six: short of eight");
    // The control: the same two cells replanted in Survival (paid) are seen again and earn Tended.
    let w = &mut h.server.world;
    for i in 0..3 {
        put(w, crop(i), block::WHEAT_STAGE_0, &guest());
    }
    day_mark(&mut h, 2);
    assert_eq!(earned(&h.server.world, &guest()), Some(DEED_TENDED), "paid plantings count");
}

/// `forget_cells` runs in Creative too (T §7.2): a sticky piston that moves a guest's seen block out and
/// back during a Creative spell leaves it out of the set, so the block earns nothing once Survival returns.
#[test]
fn a_block_a_piston_moves_out_and_back_during_creative_earns_nothing_afterwards() {
    let mut h = deed_world();
    let w = &mut h.server.world;
    build_walls(w, &guest(), 15);
    w.set_block(70, 70, 70, block::STICKY_PISTON);
    w.set_meta((70, 70, 70), 5);
    put(w, (71, 70, 70), block::STONE, &guest());
    assert_eq!(seen(w, &guest(), DeedKind::Built, (71, 70, 70)), (true, false), "the sixteenth block is seen");
    w.places.creative = true;
    crate::piston::extend(w, (70, 70, 70), 5);
    crate::piston::retract(w, (70, 70, 70), 5, true);
    w.places.creative = false;
    assert_eq!(w.get_block(71, 70, 70), block::STONE, "it is back where it was");
    assert_eq!(w.author_at(71, 70, 70), Some(&guest()), "still the guest's");
    assert_eq!(seen(w, &guest(), DeedKind::Built, (71, 70, 70)), (false, false), "but no longer seen");
    day_mark(&mut h, 1);
    assert_eq!(earned(&h.server.world, &guest()), Some(0), "15 count: no Built");
}

/// A Plan's anchor for `starter`: a Survival build holds its 9 stones locked; a Creative one holds none; a
/// commission (`credit`) holds its materials outside the anchor and is flagged Creative, as the Builder's is.
fn start_plan(w: &mut World, anchor: Cell, starter: &AuthorKey, creative: bool, credit: bool) {
    w.construction_anchors.insert(
        anchor,
        crate::plan::ConstructionAnchorData {
            plan: crate::plan::PlanData::debug_3x3_stone(),
            rotations: 0,
            anchor,
            placed_index: 0,
            locked_materials: if creative { Vec::new() } else { vec![crate::item::ItemStack::new_block(block::STONE, 9)] },
            is_creative_build: creative,
            pace_divider: 1,
            pace_counter: 0,
            builder_credit: credit.then(|| crate::builder::BuilderCredit {
                villager_name: "Builder".into(),
                village_name: None,
                commissioner_npub: "npub1guest".into(),
            }),
        },
    );
    w.authors.set_starter(anchor, Some(starter));
}

fn stamped(w: &World, who: &AuthorKey, anchor: Cell) -> usize {
    (anchor.0..anchor.0 + 3).flat_map(|x| (anchor.2..anchor.2 + 3).map(move |z| (x, anchor.1 + 1, z))).filter(|c| seen(w, who, DeedKind::Built, *c).0).count()
}

/// A Plan started in Creative spends nothing, so it never earns, even when the world is in Survival by the
/// time its cells land: no row, nothing seen. A Survival build's cells are paid for from its locked
/// materials, and a commission's from the materials the commission holds.
#[test]
fn a_plan_started_in_creative_earns_no_deed_after_a_switch_to_survival() {
    let mut h = deed_world();
    let w = &mut h.server.world;
    let (creative, survival, commission) = ((100, 63, 100), (80, 63, 100), (60, 63, 100));
    start_plan(w, creative, &guest(), true, false);
    for _ in 0..5 {
        crate::plan::tick_build(w, creative);
    }
    assert_eq!(w.get_block(100, 64, 100), block::STONE, "the Creative build stamped");
    assert_eq!(w.author_at(100, 64, 100), Some(&guest()), "authored as ever");
    assert_eq!(earned(w, &guest()), None, "but no row was made");
    assert_eq!(stamped(w, &guest(), creative), 0, "and nothing is seen");
    // The controls: a Survival build and a commission's earn their starter a row and a seen set.
    start_plan(w, survival, &guest(), false, false);
    for _ in 0..5 {
        crate::plan::tick_build(w, survival);
    }
    assert_eq!(stamped(w, &guest(), survival), 9, "a Survival build's cells are paid for");
    start_plan(w, commission, &guest(), true, true);
    for _ in 0..5 {
        crate::plan::tick_build(w, commission);
    }
    assert_eq!(stamped(w, &guest(), commission), 9, "a commission's held materials count as paid");
}

/// A Plan's stamp names its starter's row from the roster as it is now, even when the starter is standing
/// outside the place; a starter who is not connected gets an empty name.
#[test]
fn a_plan_stamp_names_its_connected_starters_row() {
    let mut h = deed_world();
    let w = &mut h.server.world;
    let other = AuthorKey::Npub("npub1other".into());
    w.places.roster.set([(guest(), "Wren".to_string())]);
    start_plan(w, (100, 63, 100), &guest(), false, false);
    start_plan(w, (80, 63, 100), &other, false, false);
    for _ in 0..5 {
        crate::plan::tick_build(w, (100, 63, 100));
        crate::plan::tick_build(w, (80, 63, 100));
    }
    let p = &w.places.places[&key_a()];
    assert_eq!(p.pending[&guest()].last_name, "Wren", "the connected starter's name");
    assert_eq!(p.pending[&other].last_name, "", "an absent starter's row starts unnamed");
}

/// The roster a Plan's stamp reads is filled by the Places step itself, from every present body with a standing key,
/// wherever it stands (T §7.2, review of the B4 fix steps): a starter far outside every Place still names its row. Driven
/// through `places_phase::run`, not by writing the roster by hand.
#[test]
fn the_places_step_fills_the_roster_for_a_starter_outside_every_place() {
    let mut h = deed_world();
    let s = &mut h.server;
    let faraway = Vec3::new(5000.5, 65.0, 5000.5);
    let here = PresentName { pos: faraway, key: guest(), name: "Wren".into() };
    places_phase::run(&mut s.world, &s.ecs, &s.biome_gen, &s.registry, &[faraway], &[here], 0);
    let w = &mut s.world;
    assert!(w.places.places[&key_a()].pending.is_empty(), "no row from standing outside");
    start_plan(w, (100, 63, 100), &guest(), false, false);
    for _ in 0..5 {
        crate::plan::tick_build(w, (100, 63, 100));
    }
    assert_eq!(w.places.places[&key_a()].pending[&guest()].last_name, "Wren", "named from the roster the step filled");
}

// ── Saves ─────────────────────────────────────────────────────────────────────────────────────

/// Fifteen blocks placed and not yet assessed are lost by a restart (the guest builds afresh);
/// a deed already earned is not: it is in the save record.
#[test]
fn unassessed_building_is_lost_by_a_restart_and_earned_deeds_are_not() {
    let _root = WorldsRootGuard::new("places-deeds-restart");
    for site in SITES {
        let mut rig = Rig::new(site, "restart");
        lived_days(rig.world(), 5);
        place_hearth(rig.world(), CELL, &FOUNDER).expect("the founder's Hearth");
        let key = PlaceKey::new(25, 25);
        let at_cell = |i: i32, z: i32| (CELL.0 + 3 + i, CELL.1, CELL.2 + z);
        // Tended is earned at a day mark; fifteen walls are placed after it and not yet assessed.
        for i in 0..8 {
            put(rig.world(), at_cell(i, 6), block::WHEAT_STAGE_0, &guest());
        }
        let (ecs, reg, gen_) = (hecs::World::new(), block::BlockRegistry::new(), crate::biome::BiomeGenerator::new(42, crate::biome::Generator::V2));
        let body = Vec3::new(CELL.0 as f32 + 1.5, 65.0, CELL.2 as f32 + 1.5);
        places_phase::run(rig.world(), &ecs, &gen_, &reg, &[body], &[], 24_000);
        assert_eq!(rig.world().places.places[&key].pending[&guest()].earned, DEED_TENDED, "{site:?}: Tended is earned");
        for i in 0..15 {
            put(rig.world(), at_cell(i, 3), block::STONE, &guest());
        }
        rig.save().expect("a whole save");

        let mut w = rig.load();
        let row = &w.places.places[&key].pending[&guest()];
        assert_eq!(row.earned, DEED_TENDED, "{site:?}: the earned deed is not lost");
        assert!(row.seen.is_empty(), "{site:?}: and the 15 unassessed blocks are");
        // One more block is one block, not sixteen.
        put(&mut w, at_cell(15, 3), block::STONE, &guest());
        places_phase::run(&mut w, &ecs, &gen_, &reg, &[body], &[], 48_000);
        assert!(!w.places.places[&key].members.contains_key(&guest()), "{site:?}: the guest builds afresh");
        for i in 0..15 {
            put(&mut w, at_cell(i, 3), block::STONE, &guest());
        }
        places_phase::run(&mut w, &ecs, &gen_, &reg, &[body], &[], 72_000);
        assert!(w.places.places[&key].members.contains_key(&guest()), "{site:?}: sixteen, seen by this run, earn Built");
    }
}

/// A save that did not finish can bring a cell back under a guest's name, in either direction. A save cut
/// after the chunk files and before `world.dat` (cases a and b) leaves a member's saplings over the guest's
/// blocks beside the guest's older record; a record that committed beside an older chunk file (case c, by
/// real files: the guest's later stone over cells where the older chunk holds the member's saplings) reads
/// the same way once loaded. Such a cell earns no deed, however it came back: the seen set is empty after the
/// load, so with Built already earned before the first commit (one deed short of standing) the bogus Tended
/// still earns nothing and admits nobody, at the next day mark or after a further whole save and reload, and
/// gives no new right to break anything.
#[test]
fn a_cell_that_came_back_under_a_guests_name_earns_no_deed() {
    let _root = WorldsRootGuard::new("places-deeds-cut");
    for site in SITES {
        for case in ["a", "b", "c"] {
            let mut rig = Rig::new(site, &format!("cut-{case}"));
            lived_days(rig.world(), 5);
            place_hearth(rig.world(), CELL, &FOUNDER).expect("the founder's Hearth");
            let key = PlaceKey::new(25, 25);
            let cell = |i: i32, z: i32| (CELL.0 + 3 + i, CELL.1, CELL.2 + z);
            // The guest has 24 paid stone blocks (and, in case b, planted and pulled up eight crops first).
            if case == "b" {
                for i in 0..8 {
                    put(rig.world(), cell(i, 9), block::WHEAT_STAGE_0, &guest());
                }
                for i in 0..8 {
                    break_by(rig.world(), cell(i, 9), &guest());
                }
            }
            for i in 0..24 {
                put(rig.world(), cell(i % 12, 3 + i / 12), block::STONE, &guest());
            }
            // Built is earned at a day mark before the first commit: the guest is one deed short of standing.
            let (ecs, reg, gen_) = (hecs::World::new(), block::BlockRegistry::new(), crate::biome::BiomeGenerator::new(42, crate::biome::Generator::V2));
            let body = Vec3::new(CELL.0 as f32 + 1.5, 65.0, CELL.2 as f32 + 1.5);
            places_phase::run(rig.world(), &ecs, &gen_, &reg, &[body], &[], 24_000);
            assert_eq!(rig.world().places.places[&key].pending[&guest()].earned, DEED_BUILT, "{site:?} {case}: Built is earned first");
            let replaced: Vec<Cell> = (0..8).map(|i| cell(i, 3)).collect();
            let sapling_over = |w: &mut World| {
                for c in &replaced {
                    note_cleared(w, *c, &FOUNDER);
                    w.place_player_block_as(c.0, c.1, c.2, block::SAPLING_OAK, Some(&FOUNDER));
                }
            };
            let mut w = if case == "c" {
                // A member's saplings over eight of them commit (the older chunk file). Then the saplings
                // go and the guest builds stone over the same cells; that save commits its record, but the
                // chunk file that holds them is the older one: the record names the guest, the chunk holds
                // the saplings.
                sapling_over(rig.world());
                rig.save().expect("the first save is whole");
                let older = rig.chunk_files();
                for c in &replaced {
                    break_by(rig.world(), *c, &FOUNDER);
                    put(rig.world(), *c, block::STONE, &guest());
                }
                rig.save().expect("the second save is whole");
                rig.put_back_chunk_files(&older);
                rig.load()
            } else {
                rig.save().expect("the first save is whole");
                // A member replaces eight of them with saplings; the save is cut after one chunk file.
                sapling_over(rig.world());
                rig.save_cut_after(1);
                rig.load()
            };
            assert!(replaced.iter().all(|c| w.get_block(c.0, c.1, c.2) == block::SAPLING_OAK), "{site:?} {case}: the saplings came back");
            // The premise: the cells came back under the guest's name, standing as placed saplings.
            for c in &replaced {
                assert_eq!(w.author_at(c.0, c.1, c.2), Some(&guest()), "{site:?} {case}: {c:?} reads as the guest's");
            }
            places_phase::run(&mut w, &ecs, &gen_, &reg, &[body], &[], 48_000);
            let p = &w.places.places[&key];
            assert!(!p.members.contains_key(&guest()), "{site:?} {case}: no admission at the next day mark");
            assert_eq!(p.pending.get(&guest()).map(|r| r.earned), Some(DEED_BUILT), "{site:?} {case}: no Tended, and Built as it was");
            w.place_player_block_as(CELL.0 + 30, CELL.1, CELL.2, block::STONE, Some(&FOUNDER));
            assert!(crate::places::protect::guest_may_not_break(&w, (CELL.0 + 30, CELL.1, CELL.2), Some(&guest()), false), "{site:?} {case}: no new right to break");
            // A further whole save and reload: still none.
            let mut again = Rig::new(site, &format!("cut-{case}-again"));
            *again.world() = std::mem::replace(&mut w, World::new());
            again.save().expect("a further whole save");
            let mut w2 = again.load();
            places_phase::run(&mut w2, &ecs, &gen_, &reg, &[body], &[], 72_000);
            assert!(!w2.places.places[&key].members.contains_key(&guest()), "{site:?} {case}: none after a further save and reload");
        }
    }
}

// ── A joiner's edits (Mirror; Strict is in `hosted_server/c3d_places_tests.rs`) ───────────────────

mod joined {
    use super::*;
    use crate::places::state::Member;
    use crate::test_integration::places_joined::{cell_beside, edit, founded_by_the_host, npub, rig, wire};

    fn row_of<'a>(hs: &'a crate::hosted_server::HostedServer, key: PlaceKey, who: &AuthorKey) -> Option<&'a crate::places::state::Pending> {
        hs.server.world.places.places[&key].pending.get(who)
    }

    /// A guest joiner's paid placement (the server's copy of its hand held the block, and the placement
    /// check took one) makes its row and fills its seen set, through the one world half of a joiner's edit
    /// (`apply_edit_world`); a placement the copy did not pay for lands and is authored but makes no seen
    /// cell; its own clearing takes a cell out. (Plantings and the other uses are in `use_edits/author.rs`,
    /// which drives real tags.)
    #[test]
    fn a_mirror_guest_joiners_paid_placement_makes_its_row_and_its_own_edit_ends_a_cell() {
        let (_g, mut hs, mut j, slot) = rig("deed-place", true);
        let me = AuthorKey::Npub(npub());
        let hearth = cell_beside(&hs, slot, 4, 0, 0);
        let key = founded_by_the_host(&mut hs, hearth);
        hs.server.players[slot].display_name = "Pia".into();
        let (a, b, c) = (cell_beside(&hs, slot, 0, 0, 2), cell_beside(&hs, slot, 1, 0, 2), cell_beside(&hs, slot, 2, 0, 2));
        // The copy's hand holds two stones: two placements are paid for, a third is not.
        let held = hs.server.players[slot].hotbar_slot;
        hs.server.players[slot].inventory.set_slot(held, Some(crate::item::ItemStack::new_block(block::STONE, 2)));
        wire(&mut j, &mut hs, edit(a, block::STONE));
        wire(&mut j, &mut hs, edit(b, block::STONE));
        let row = row_of(&hs, key, &me).expect("the first paid placement made the row");
        assert_eq!((row.earned, row.last_name.as_str()), (0, "Pia"), "no deed earned, the roster name now");
        assert!(row.seen.contains(DeedKind::Built, a) && row.seen.contains(DeedKind::Built, b), "both blocks seen");
        wire(&mut j, &mut hs, edit(c, block::STONE));
        assert_eq!(hs.server.world.get_block(c.0, c.1, c.2), block::STONE, "the unpaid placement still lands");
        assert_eq!(hs.server.world.author_at(c.0, c.1, c.2), Some(&me), "and is authored");
        assert!(!row_of(&hs, key, &me).unwrap().seen.contains(DeedKind::Built, c), "but paid for nothing: not seen");
        wire(&mut j, &mut hs, edit(a, block::AIR));
        assert!(!row_of(&hs, key, &me).unwrap().seen.contains(DeedKind::Built, a), "its own break takes the cell out");
        assert!(row_of(&hs, key, &me).unwrap().seen.contains(DeedKind::Built, b));
    }

    /// A member joiner breaks a guest's block by hand: kept, just before the change.
    #[test]
    fn a_mirror_members_break_of_a_guests_block_marks_it_kept_and_a_keyless_joiners_marks_nothing() {
        let (_g, mut hs, mut j, slot) = rig("deed-kept", true);
        let me = AuthorKey::Npub(npub());
        let other = AuthorKey::Npub("npub1someoneelse".into());
        let hearth = cell_beside(&hs, slot, 4, 0, 0);
        let key = founded_by_the_host(&mut hs, hearth);
        let (theirs, also) = (cell_beside(&hs, slot, 0, 0, 2), cell_beside(&hs, slot, 1, 0, 2));
        put(&mut hs.server.world, theirs, block::STONE, &other);
        put(&mut hs.server.world, also, block::STONE, &other);
        // A guest of the place may not break it at all (the guest rule): nothing marked.
        wire(&mut j, &mut hs, edit(theirs, block::AIR));
        assert_eq!(hs.server.world.get_block(theirs.0, theirs.1, theirs.2), block::STONE, "refused");
        assert_eq!(row_of(&hs, key, &other).unwrap().seen.is_kept(DeedKind::Built, theirs), false, "a refusal marks nothing");
        // Once of the place, it may: kept first.
        hs.server.world.places.places.get_mut(&key).unwrap().members.insert(
            me.clone(),
            Member { joined_seq: 1, joined_lived_day: 1, last_name: String::new() },
        );
        wire(&mut j, &mut hs, edit(theirs, block::AIR));
        assert_eq!(hs.server.world.get_block(theirs.0, theirs.1, theirs.2), block::AIR, "the member's break lands");
        let row = row_of(&hs, key, &other).unwrap();
        assert_eq!((row.seen.contains(DeedKind::Built, theirs), row.seen.is_kept(DeedKind::Built, theirs)), (true, true), "kept");
        assert!(!row.seen.is_kept(DeedKind::Built, also), "a cell nobody touched is not");
    }

    /// A member joiner tears down a guest's door: both halves are kept, the break's own and the derived
    /// one `clear_door_pair` removes (so the pair counts as two blocks).
    #[test]
    fn a_member_tearing_down_a_guests_door_keeps_both_halves_counting_mirror() {
        let (_g, mut hs, mut j, slot) = rig("deed-door", true);
        let me = AuthorKey::Npub(npub());
        let other = AuthorKey::Npub("npub1someoneelse".into());
        let hearth = cell_beside(&hs, slot, 4, 0, 0);
        let key = founded_by_the_host(&mut hs, hearth);
        hs.server.world.places.places.get_mut(&key).unwrap().members.insert(
            me,
            Member { joined_seq: 1, joined_lived_day: 1, last_name: String::new() },
        );
        let lower = cell_beside(&hs, slot, 0, 0, 2);
        let upper = (lower.0, lower.1 + 1, lower.2);
        let bottom_meta = crate::meta::with_facing(0, crate::meta::Facing::North);
        for (cell, meta) in [(lower, bottom_meta), (upper, crate::use_edits::door_top_meta(bottom_meta))] {
            put(&mut hs.server.world, cell, block::OAK_DOOR, &other);
            hs.server.world.set_meta(cell, meta);
        }
        wire(&mut j, &mut hs, edit(lower, block::AIR));
        assert_eq!((hs.server.world.get_block(lower.0, lower.1, lower.2), hs.server.world.get_block(upper.0, upper.1, upper.2)), (block::AIR, block::AIR), "both halves went");
        let row = row_of(&hs, key, &other).unwrap();
        assert_eq!((row.seen.is_kept(DeedKind::Built, lower), row.seen.is_kept(DeedKind::Built, upper)), (true, true), "both halves kept");
    }
}
