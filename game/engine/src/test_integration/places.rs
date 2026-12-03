//! Tier 3 S1 step 3 — the Hearth on the authority: founding, restoring and becoming a
//! village's hearth, the break rule, and every Hearth row of the protection table (T §3.1,
//! §3.2, §7.5, §11.2 "Interrupted saves", in-play half). `TestHost` drives the world the
//! authority owns; the real `HostedServer` half (a joiner's edits) is in `places_joined.rs`.

use crate::authorship::AuthorKey;
use crate::block;
use crate::explosion::{resolve_blast, BLAST_RADIUS, KEG_BLAST_POWER};
use crate::fire::FireSystem;
use crate::places::hearth::Refusal;
use crate::places::state::{Cell, Member, Place, PlaceKey, PlaceKind, MAX_PLACES};
use crate::places_edit::{self, HearthEdit};
use crate::plan::{ConstructionAnchorData, PlanData};
use crate::test_harness::{TestConfig, TestHost};
use crate::world::World;

pub(crate) const FOUNDER: AuthorKey = AuthorKey::Local(0);

/// A fresh authority whose world has a pace (Steady).
pub(crate) fn host(pace: u8) -> TestHost {
    let mut h = TestHost::start_with(TestConfig::default());
    h.server.world.pace = pace;
    h
}

/// Place a Hearth the way a seat does: judged first, the block second, the Place last.
pub(crate) fn place_hearth(w: &mut World, cell: Cell, who: &AuthorKey) -> Result<HearthEdit, Refusal> {
    let old = w.get_block(cell.0, cell.1, cell.2);
    let edit = places_edit::judge(w, cell, old, block::HEARTH, Some(who), false)?;
    w.place_player_block_as(cell.0, cell.1, cell.2, block::HEARTH, Some(who));
    places_edit::apply(w, edit, cell, Some(who), false);
    Ok(edit)
}

/// Break a Hearth the way a seat does: judged first, the cell cleared second.
pub(super) fn break_hearth(w: &mut World, cell: Cell, who: Option<&AuthorKey>, creative: bool) -> Result<HearthEdit, Refusal> {
    let edit = places_edit::judge(w, cell, block::HEARTH, block::AIR, who, creative)?;
    w.set_block(cell.0, cell.1, cell.2, block::AIR);
    Ok(edit)
}

fn lived_day(w: &World) -> u32 {
    w.use_record.lived_day()
}

/// Advance the world's lived-day counter to `n` (a player present on `n` distinct world days).
pub(super) fn lived_days(w: &mut World, n: u32) {
    for _ in 0..n {
        let next = 1000 + w.use_record.lived_day() + 1;
        w.use_record.begin_day(next);
    }
}

fn standing(w: &World) -> Vec<PlaceKey> {
    w.places.places.values().filter(|p| !p.removed()).map(|p| p.key).collect()
}

/// No Place stands without its Hearth: every standing Place that names a Hearth cell finds a Hearth there.
fn every_named_hearth_stands(w: &World) {
    for p in w.places.places.values().filter(|p| !p.removed()) {
        if let Some(c) = p.hearth {
            assert_eq!(w.get_block(c.0, c.1, c.2), block::HEARTH, "{:?} names {c:?}, which holds no Hearth", p.key);
        }
    }
}

// ── Placing ────────────────────────────────────────────────────────────

#[test]
fn a_hearth_founds_a_place_with_its_founder_as_the_first_member() {
    let mut h = host(2);
    lived_days(&mut h.server.world, 4);
    let cell = (40, 64, 40);
    assert_eq!(place_hearth(&mut h.server.world, cell, &FOUNDER), Ok(HearthEdit::Place(crate::places::hearth::Placement::Found(PlaceKey::new(2, 2)))));
    let p = &h.server.world.places.places[&PlaceKey::new(2, 2)];
    assert_eq!((p.kind, p.founder.clone(), p.hearth, p.incarnation), (PlaceKind::Hearth, Some(FOUNDER), Some(cell), 1));
    assert_eq!(p.members[&FOUNDER].joined_lived_day, lived_day(&h.server.world), "a member from that moment, on the lived day");
    every_named_hearth_stands(&h.server.world);
}

#[test]
fn a_hearth_in_a_world_with_no_pace_is_an_ordinary_block() {
    let mut h = host(0);
    let cell = (40, 64, 40);
    assert_eq!(place_hearth(&mut h.server.world, cell, &FOUNDER), Ok(HearthEdit::None));
    assert!(h.server.world.places.places.is_empty(), "it founds nothing");
    assert_eq!(h.get_block(40, 64, 40), block::HEARTH);
    // It breaks as a block, whoever asks (no key at all), and is blast-proof like any Hearth.
    assert_eq!(break_hearth(&mut h.server.world, cell, None, false), Ok(HearthEdit::None));
    assert_eq!(h.get_block(40, 64, 40), block::AIR);
}

#[test]
fn a_world_at_max_places_refuses_a_new_hearth() {
    let mut h = host(2);
    for i in 0..32 {
        for k in 0..32 {
            let key = PlaceKey::new(100 + i * 9, 100 + k * 9);
            h.server.world.places.places.insert(key, Place::new(key, PlaceKind::Village, 1));
        }
    }
    assert_eq!(h.server.world.places.places.len(), MAX_PLACES);
    let cell = (40, 64, 40);
    assert_eq!(place_hearth(&mut h.server.world, cell, &FOUNDER), Err(Refusal::Full));
    assert_eq!(Refusal::Full.toast(), "This world can't hold another place.");
    assert_eq!(h.get_block(40, 64, 40), block::AIR, "a refused Hearth leaves no block");
    assert_eq!(h.server.world.places.places.len(), MAX_PLACES, "and no Place");
    // A second Hearth overlapping a Place is refused as claimed, with the same result.
    let mut h = host(2);
    place_hearth(&mut h.server.world, (40, 64, 40), &FOUNDER).unwrap();
    assert_eq!(place_hearth(&mut h.server.world, (80, 64, 40), &FOUNDER), Err(Refusal::Claimed));
    assert_eq!(h.get_block(80, 64, 40), block::AIR);
    assert_eq!(standing(&h.server.world).len(), 1);
}

#[test]
fn a_hearth_restored_at_max_places_keeps_its_founder_members_and_rungs() {
    let mut h = host(2);
    lived_days(&mut h.server.world, 2);
    let cell = (40, 64, 40);
    place_hearth(&mut h.server.world, cell, &FOUNDER).unwrap();
    let key = PlaceKey::new(2, 2);
    let member = AuthorKey::Npub("npub1member".to_string());
    {
        let p = h.server.world.places.places.get_mut(&key).unwrap();
        p.members.insert(member.clone(), Member { joined_seq: 1, joined_lived_day: 1, last_name: String::new() });
        p.rungs[0].progress = crate::places::state::FULL;
        p.rungs[0].plentiful = true;
        p.rungs[1].progress = 600_000_000;
    }
    let before = h.server.world.places.places[&key].clone();
    // The founder breaks it: the Place is removed, on the current lived day.
    break_hearth(&mut h.server.world, cell, Some(&FOUNDER), false).unwrap();
    assert!(h.server.world.places.places[&key].removed());
    assert_eq!(h.server.world.places.places[&key].removed_lived_day, 2);
    // The world fills to MAX_PLACES (the removed Place already counts).
    for i in 0..32 {
        for k in 0..32 {
            let at = PlaceKey::new(100 + i * 9, 100 + k * 9);
            if h.server.world.places.places.len() < MAX_PLACES {
                h.server.world.places.places.insert(at, Place::new(at, PlaceKind::Village, 2));
            }
        }
    }
    assert_eq!(h.server.world.places.places.len(), MAX_PLACES);
    let next = h.server.world.places.next_incarnation;
    // Someone else places a Hearth anywhere in the same column, within the three days.
    let stranger = AuthorKey::Npub("npub1stranger".to_string());
    let again = (35, 70, 47);
    assert_eq!(place_hearth(&mut h.server.world, again, &stranger), Ok(HearthEdit::Place(crate::places::hearth::Placement::Restore(key))));
    let p = &h.server.world.places.places[&key];
    assert_eq!((p.kind, p.incarnation, p.hearth), (PlaceKind::Hearth, before.incarnation, Some(again)));
    assert_eq!(p.founder, before.founder);
    assert_eq!(p.members, before.members, "the placer gains nothing");
    assert_eq!(p.rungs, before.rungs);
    assert_eq!(h.server.world.places.next_incarnation, next);
    assert_eq!(h.server.world.places.places.len(), MAX_PLACES);
    every_named_hearth_stands(&h.server.world);
}

#[test]
fn a_removed_place_is_forgotten_after_three_lived_days_and_the_land_is_free_again() {
    let mut h = host(2);
    lived_days(&mut h.server.world, 1);
    place_hearth(&mut h.server.world, (40, 64, 40), &FOUNDER).unwrap();
    break_hearth(&mut h.server.world, (40, 64, 40), Some(&FOUNDER), false).unwrap();
    lived_days(&mut h.server.world, 5);
    // Not restorable any more: a new founding takes the next incarnation, on the same column.
    place_hearth(&mut h.server.world, (41, 64, 41), &FOUNDER).unwrap();
    let p = &h.server.world.places.places[&PlaceKey::new(2, 2)];
    assert_eq!((p.kind, p.incarnation), (PlaceKind::Hearth, 2), "a founding again, not a restore");
}

#[test]
fn a_hearth_inside_a_village_place_becomes_its_hearth() {
    let mut h = host(2);
    // The world's generated village has an anchor at (100, 64, 100): its column is (6, 6).
    h.server.world.village_anchors.insert((0, 0), [100, 64, 100]);
    assert_eq!(h.server.world.make_village_places(), 1);
    let v = PlaceKey::new(6, 6);
    assert_eq!(h.server.world.places.places[&v].kind, PlaceKind::Village);
    let cell = (110, 64, 90);
    let next = h.server.world.places.next_incarnation;
    // A player of any sort, even one with no verified key, may set it.
    let edit = places_edit::judge(&h.server.world, cell, block::AIR, block::HEARTH, None, false).unwrap();
    assert_eq!(edit, HearthEdit::Place(crate::places::hearth::Placement::Village(v)));
    place_hearth(&mut h.server.world, cell, &FOUNDER).unwrap();
    let p = &h.server.world.places.places[&v];
    assert_eq!((p.kind, p.hearth), (PlaceKind::Village, Some(cell)));
    assert!(p.founder.is_none() && p.members.is_empty(), "placing it gives no standing");
    assert_eq!(h.server.world.places.next_incarnation, next, "it takes no capacity or incarnation");
    // A second is refused.
    assert_eq!(place_hearth(&mut h.server.world, (105, 64, 105), &FOUNDER), Err(Refusal::HasHearth));
    assert_eq!(h.get_block(105, 64, 105), block::AIR);
    // Only the authority makes villages, only below a pace, and the sweep is idempotent.
    assert_eq!(h.server.world.make_village_places(), 0);
    let mut flat = host(0);
    flat.server.world.village_anchors.insert((0, 0), [100, 64, 100]);
    assert_eq!(flat.server.world.make_village_places(), 0);
    assert!(flat.server.world.places.places.is_empty());
}

#[test]
fn village_places_are_made_in_sorted_grid_order_and_skip_what_overlaps() {
    let mut h = host(2);
    // Out of order in the map; the grid order is (0,0), (0,1), (1,0). (0,1)'s anchor overlaps (0,0)'s.
    h.server.world.village_anchors.insert((1, 0), [1000, 64, 0]);
    h.server.world.village_anchors.insert((0, 1), [16 * 3, 64, 0]);
    h.server.world.village_anchors.insert((0, 0), [0, 64, 0]);
    assert_eq!(h.server.world.make_village_places(), 2);
    let t = &h.server.world.places;
    assert_eq!(t.places[&PlaceKey::new(0, 0)].incarnation, 1);
    assert!(!t.places.contains_key(&PlaceKey::new(3, 0)), "the earlier Place stands");
    assert_eq!(t.places[&PlaceKey::new(62, 0)].incarnation, 2);
}

// ── Breaking ───────────────────────────────────────────────────────────

#[test]
fn the_break_rule_on_the_authority() {
    let mut h = host(2);
    lived_days(&mut h.server.world, 10);
    let cell = (40, 64, 40);
    place_hearth(&mut h.server.world, cell, &FOUNDER).unwrap();
    let newcomer = AuthorKey::Npub("npub1newcomer".to_string());
    h.server.world.places.places.get_mut(&PlaceKey::new(2, 2)).unwrap().members.insert(
        newcomer.clone(),
        Member { joined_seq: 1, joined_lived_day: 9, last_name: String::new() },
    );
    let stranger = AuthorKey::Npub("npub1stranger".to_string());
    assert_eq!(break_hearth(&mut h.server.world, cell, Some(&stranger), false), Err(Refusal::Guest));
    assert_eq!(break_hearth(&mut h.server.world, cell, Some(&newcomer), false), Err(Refusal::NotYet));
    assert_eq!(h.get_block(40, 64, 40), block::HEARTH, "a refused break leaves the block");
    assert!(!h.server.world.places.places[&PlaceKey::new(2, 2)].removed(), "and the Place");
    lived_days(&mut h.server.world, 12);
    assert!(break_hearth(&mut h.server.world, cell, Some(&newcomer), false).is_ok(), "over three lived days");
    assert!(h.server.world.places.places[&PlaceKey::new(2, 2)].removed());
    // Creative bypasses for anyone.
    let mut c = host(2);
    place_hearth(&mut c.server.world, cell, &FOUNDER).unwrap();
    assert!(break_hearth(&mut c.server.world, cell, Some(&stranger), true).is_ok());
    assert!(c.server.world.places.places[&PlaceKey::new(2, 2)].removed(), "a Creative break still takes the Place");
}

#[test]
fn a_hearth_no_standing_place_names_breaks_as_a_block_and_drops_itself() {
    let mut h = host(2);
    // A Hearth block set in the world by any path other than a judged placement names no Place.
    h.server.world.set_block(40, 64, 40, block::HEARTH);
    assert_eq!(break_hearth(&mut h.server.world, (40, 64, 40), None, false), Ok(HearthEdit::None));
    assert_eq!(crate::block::BlockRegistry::new().mine_drop(block::HEARTH), crate::item::ItemStack::new_block(block::HEARTH, 1));
}

// ── Every other path that clears or moves a Hearth ─────────────────────

#[test]
fn a_hearth_survives_a_keg_a_piston_and_fire() {
    let mut h = host(2);
    let cell = (40, 64, 40);
    place_hearth(&mut h.server.world, cell, &FOUNDER).unwrap();
    let w = &mut h.server.world;
    // A blast whose centre is a block away: the soft blocks round it go, the Hearth does not.
    w.set_block(41, 64, 40, block::DIRT);
    w.set_block(39, 64, 40, block::BLASTING_KEG);
    let out = resolve_blast(w, (39, 64, 40), BLAST_RADIUS, KEG_BLAST_POWER, None);
    assert!(out.destroyed.iter().any(|(p, _)| *p == (41, 64, 40)), "the control: the blast clears the dirt");
    assert_eq!(w.get_block(40, 64, 40), block::HEARTH, "a Hearth is blast-proof");
    assert!(!out.destroyed.iter().any(|(p, _)| *p == cell));
    assert!(crate::explosion::blast_resistance(block::HEARTH).is_infinite());
    // A piston shoves a column of stone: a Hearth in the column stops it, and nothing moves.
    w.set_block(36, 64, 40, block::PISTON);
    w.set_meta((36, 64, 40), 5); // facing +X
    w.set_block(37, 64, 40, block::STONE);
    w.set_block(38, 64, 40, block::STONE);
    w.set_block(39, 64, 40, block::STONE);
    assert!(crate::piston::extend(w, (36, 64, 40), 5).is_empty(), "blocked by the Hearth");
    assert_eq!(w.get_block(40, 64, 40), block::HEARTH);
    assert!(!crate::piston::is_pushable(block::HEARTH));
    assert!(crate::piston::pushable_column(w, (40, 64, 40), (1, 0, 0)).is_none(), "nothing starts from a Hearth");
    // Fire: never ignited, never spread into, a joiner's FIRE edit is refused (in places_joined).
    let mut fire = FireSystem::new();
    assert!(!fire.ignite(w, 40, 64, 40, 0, None), "a Hearth is not flammable: never ignited");
    w.set_block(40, 64, 41, block::OAK_PLANKS);
    w.set_block(41, 64, 40, block::OAK_PLANKS);
    w.set_block(40, 64, 39, block::OAK_PLANKS);
    assert!(fire.ignite(w, 41, 65, 40, 0, None));
    for t in 1..400 {
        fire.tick(w, t, false, true);
        assert_eq!(w.get_block(40, 64, 40), block::HEARTH, "spread never takes a Hearth (tick {t})");
    }
    assert!(!crate::block::flammable(block::HEARTH));
    assert!(!crate::block::BlockRegistry::new().has_gravity(block::HEARTH), "a Hearth does not fall");
    assert!(h.server.world.places.places[&PlaceKey::new(2, 2)].hearth == Some(cell), "and its Place stands throughout");
    every_named_hearth_stands(&h.server.world);
}

/// Tier 3 S3: the one predicate under blasts, pistons and fire. The Hearth and every Works block (the
/// Sawmill, the Stone Mill, the Bloomery and, since S8a, the Gas Works) are cell-keyed, and since S9-1 the
/// Foundation Stone, a Keystone and the Work Plaque; the Plan skip's `is_place_block` stays the Hearth alone.
#[test]
fn only_the_hearth_and_the_works_blocks_are_cell_keyed() {
    use crate::places::protect::{is_cell_keyed, is_place_block};
    for id in 0..crate::block::BlockRegistry::new().len() as block::BlockId {
        // Tier 3 S9-1: and the Great Works blocks keyed by id (the Foundation Stone, a Keystone, the Work Plaque).
        let keyed = matches!(
            id,
            block::HEARTH | block::SAWMILL | block::STONE_MILL | block::BLOOMERY | block::GAS_WORKS | block::WORK_STONE | block::WORK_KEYSTONE | block::WORK_PLAQUE
        );
        assert_eq!(is_cell_keyed(id), keyed, "block {id}");
        assert_eq!(is_place_block(id), id == block::HEARTH, "block {id}: the Plan skip's predicate is the Hearth only");
    }
}

/// Tier 3 S3 (T §5, §7.5): a Works block holds against a keg, no piston moves it and fire neither lights
/// nor spreads into it, with no Place round it (a Works block is a machine in every world).
#[test]
fn a_works_block_survives_a_keg_a_piston_and_fire() {
    for works in [block::SAWMILL, block::STONE_MILL, block::BLOOMERY] {
        let mut h = host(2);
        let cell = (40, 64, 40);
        let w = &mut h.server.world;
        w.set_block(cell.0, cell.1, cell.2, works);
        // A blast a block away: the soft block goes, the Works block does not.
        w.set_block(41, 64, 40, block::DIRT);
        w.set_block(39, 64, 40, block::BLASTING_KEG);
        let out = resolve_blast(w, (39, 64, 40), BLAST_RADIUS, KEG_BLAST_POWER, None);
        assert!(out.destroyed.iter().any(|(p, _)| *p == (41, 64, 40)), "the control: the blast clears the dirt");
        assert_eq!(w.get_block(40, 64, 40), works, "block {works} is blast-proof");
        assert!(!out.destroyed.iter().any(|(p, _)| *p == cell));
        assert!(crate::explosion::blast_resistance(works).is_infinite());
        // A piston shoves a column of stone: the Works block in the column stops it.
        w.set_block(36, 64, 40, block::PISTON);
        w.set_meta((36, 64, 40), 5); // facing +X
        w.set_block(37, 64, 40, block::STONE);
        w.set_block(38, 64, 40, block::STONE);
        w.set_block(39, 64, 40, block::STONE);
        assert!(crate::piston::extend(w, (36, 64, 40), 5).is_empty(), "blocked by block {works}");
        assert_eq!(w.get_block(40, 64, 40), works);
        assert!(!crate::piston::is_pushable(works));
        assert!(crate::piston::pushable_column(w, (40, 64, 40), (1, 0, 0)).is_none(), "nothing starts from it");
        // Fire: never ignited, and spread round it never takes it.
        let mut fire = FireSystem::new();
        assert!(!fire.ignite(w, 40, 64, 40, 0, None), "block {works} is not flammable: never ignited");
        w.set_block(40, 64, 41, block::OAK_PLANKS);
        w.set_block(41, 64, 40, block::OAK_PLANKS);
        w.set_block(40, 64, 39, block::OAK_PLANKS);
        assert!(fire.ignite(w, 41, 65, 40, 0, None));
        for t in 1..400 {
            fire.tick(w, t, false, true);
            assert_eq!(w.get_block(40, 64, 40), works, "spread never takes block {works} (tick {t})");
        }
        assert!(!crate::block::flammable(works));
        assert!(!crate::block::BlockRegistry::new().has_gravity(works), "a Works block does not fall");
    }
}

/// A dispenser one cell west of `target`, facing east, ejects a Magnesium Firestarter through the real eject path
/// (`dispenser::eject_decision` then `dispenser::realise_order`); what it did.
fn dispense_flame(w: &mut World, fire: &mut FireSystem, target: Cell) -> crate::dispenser::EjectEffect {
    let (mut ecs, mut water, mut lava) = (hecs::World::new(), crate::water::WaterSystem::new(), crate::lava::LavaSystem::new());
    let registry = crate::block::BlockRegistry::new();
    let mut ctx = crate::block_machines::MachineCtx { world: w, ecs: &mut ecs, water: &mut water, lava: &mut lava, fire, registry: &registry, tick: 0 };
    let item = crate::item::Item::Material(crate::item::MaterialId::MagnesiumFirestarter);
    let kind = crate::dispenser::eject_decision(block::DISPENSER, &item);
    assert_eq!(kind, crate::dispenser::EjectKind::Ignite, "the dispenser's own decision for a Firestarter");
    let order = crate::dispenser::EjectOrder {
        pos: (target.0 - 1, target.1, target.2),
        facing: crate::meta::Facing::East,
        stack: crate::item::ItemStack { item, count: 1 },
        kind,
    };
    crate::dispenser::realise_order(&mut ctx, order).effect
}

/// Review of C1 (C3b): the cell-keyed veto is in the ONE shared flammability rule (`block::flammable`), so
/// every standalone fire path honours it, not only the joined-edit veto. No Works block is in a wood family
/// today, so the test makes each one burn-able the way a family would (`block::TEST_FLAMMABLE`, this thread's
/// alone) and runs a hand strike (`hand_strike::strike`), a dispenser's ignite (the same `FireSystem::ignite`
/// call `dispenser.rs` makes) and spreading fire next to it: all leave it standing. The control is the same
/// seam on a plain block that no veto covers (a stone), which they do take. Fails with the veto removed.
#[test]
fn fire_on_every_standalone_path_leaves_a_works_block_even_if_a_family_would_burn_it() {
    let reg = crate::block::BlockRegistry::new();
    let cell = (40, 64, 40);
    for works in [block::SAWMILL, block::STONE_MILL, block::BLOOMERY, block::HEARTH] {
        crate::block::TEST_FLAMMABLE.with(|c| c.set(Some(works)));
        assert!(!crate::block::flammable(works), "block {works}: the rule vetoes a cell-keyed block");
        let mut h = host(2);
        let w = &mut h.server.world;
        w.set_block(cell.0, cell.1, cell.2, works);
        let mut fire = FireSystem::new();
        assert!(!fire.can_ignite(w, cell.0, cell.1, cell.2), "block {works}: no ignition is judged to take");
        // A hand strike (flint and steel, the Firestarter).
        assert!(crate::hand_strike::strike(w, &mut fire, &reg, cell, 0, None).is_none(), "block {works}: a strike takes nothing");
        assert!(!crate::hand_strike::would_take(w, &fire, cell));
        assert_eq!(w.get_block(cell.0, cell.1, cell.2), works);
        // A dispenser's ignite [D] (S3, review of C3b, 2026-11-18): the real eject path, `dispenser::realise_order`
        // with the order the dispenser's own decision makes for a Firestarter, not `FireSystem::ignite` direct.
        assert!(
            matches!(dispense_flame(w, &mut fire, cell), crate::dispenser::EjectEffect::Refused),
            "block {works}: a dispenser lights nothing here"
        );
        assert_eq!(fire.active(), 0);
        assert_eq!(w.get_block(cell.0, cell.1, cell.2), works);
        // Lava and lightning call the same `FireSystem::ignite`.
        assert!(!fire.ignite(w, cell.0, cell.1, cell.2, 0, None), "block {works}: nor does lava or lightning");
        // Spreading fire beside it.
        w.set_block(cell.0, cell.1, cell.2 + 1, block::OAK_PLANKS);
        w.set_block(cell.0 + 1, cell.1, cell.2, block::OAK_PLANKS);
        w.set_block(cell.0, cell.1, cell.2 - 1, block::OAK_PLANKS);
        assert!(fire.ignite(w, cell.0 + 1, cell.1 + 1, cell.2, 0, None), "control: fire above the planks takes");
        for t in 1..400 {
            fire.tick(w, t, false, true);
            assert_eq!(w.get_block(cell.0, cell.1, cell.2), works, "block {works}: spread never takes it (tick {t})");
        }
        // The control: the same seam on a block no veto covers does burn.
        crate::block::TEST_FLAMMABLE.with(|c| c.set(Some(block::STONE)));
        let mut h = host(2);
        let w = &mut h.server.world;
        w.set_block(cell.0, cell.1, cell.2, block::STONE);
        let mut fire = FireSystem::new();
        assert!(crate::block::flammable(block::STONE), "control: a stone the seam burns");
        assert!(crate::hand_strike::strike(w, &mut fire, &reg, cell, 0, None).is_some(), "control: and a strike takes it");
        w.set_block(cell.0, cell.1, cell.2, block::STONE);
        let mut fire = FireSystem::new();
        assert!(
            matches!(dispense_flame(w, &mut fire, cell), crate::dispenser::EjectEffect::Ignited { .. }),
            "control: and a dispenser's Firestarter lights it"
        );
        crate::block::TEST_FLAMMABLE.with(|c| c.set(None));
    }
}

#[test]
fn a_hearth_stays_in_its_cell_when_the_air_under_it_goes_and_when_water_flows_by() {
    let mut h = host(2);
    let cell = (40, 64, 40);
    place_hearth(&mut h.server.world, cell, &FOUNDER).unwrap();
    // Nothing under it: it does not fall (the falling pass moves gravity blocks only).
    let reg = crate::block::BlockRegistry::new();
    let mut water = crate::water::WaterSystem::new();
    let changes = crate::falling_blocks::tick_falling_blocks(&mut h.server.world, &reg, &mut water, &[glam::Vec3::new(40.0, 64.0, 40.0)], 5);
    assert!(changes.iter().all(|c| c.x != 40 || c.z != 40), "no falling change at the Hearth's column");
    assert_eq!(h.get_block(40, 64, 40), block::HEARTH);
    // Fluids flow into air only.
    h.place_water_source(41, 64, 40);
    h.tick(40);
    assert_eq!(h.get_block(40, 64, 40), block::HEARTH);
}

// ── Plan stamps ────────────────────────────────────────────────────────

fn anchor_for(plan: PlanData, at: Cell, locked: Vec<crate::item::ItemStack>) -> ConstructionAnchorData {
    ConstructionAnchorData {
        plan,
        rotations: 0,
        anchor: at,
        placed_index: 0,
        locked_materials: locked,
        is_creative_build: false,
        pace_divider: 1,
        pace_counter: 0,
        builder_credit: None,
    }
}

#[test]
fn a_plan_build_skips_a_hearth_cell_at_no_cost() {
    let mut h = host(2);
    let w = &mut h.server.world;
    // A 3 x 3 Plan whose (0, 0) cell is a Hearth and whose centre lands on a standing Hearth.
    let mut plan = PlanData::debug_3x3_stone();
    plan.cells[0].block_id = block::HEARTH;
    let anchor = (60, 63, 60);
    let standing_cell = (61, 64, 61); // the Plan's centre cell: anchor + (1, 1, 1)
    place_hearth(w, standing_cell, &FOUNDER).unwrap();
    // Eight stones and the Hearth for the one Hearth cell, all locked as the build's cost.
    let locked = vec![
        crate::item::ItemStack::new_block(block::STONE, 8),
        crate::item::ItemStack::new_block(block::HEARTH, 1),
    ];
    w.construction_anchors.insert(anchor, anchor_for(plan, anchor, locked));
    let (mut placed, mut skipped) = (Vec::new(), Vec::new());
    for _ in 0..12 {
        let step = crate::plan::tick_build_reporting(w, anchor);
        placed.extend(step.placed);
        skipped.extend(step.skipped);
    }
    assert_eq!(skipped.len(), 2, "the Plan's Hearth cell and the cell over a standing Hearth: {skipped:?}");
    assert!(skipped.contains(&block::HEARTH) && skipped.contains(&block::STONE));
    assert_eq!(placed.len(), 7, "every other cell was stamped");
    assert_eq!(w.get_block(60, 64, 60), block::AIR, "the Plan's Hearth cell holds no Hearth: founding is by hand only");
    assert_eq!(w.get_block(61, 64, 61), block::HEARTH, "a standing Hearth is not stamped over");
    assert!(w.places.places[&PlaceKey::new(3, 3)].hearth == Some(standing_cell));
    let left = &w.construction_anchors[&anchor].locked_materials;
    let count = |id| left.iter().filter(|s| matches!(s.item, crate::item::Item::Block(b) if b == id)).map(|s| u32::from(s.count)).sum::<u32>();
    assert_eq!(count(block::HEARTH), 1, "the Hearth item was never taken");
    assert_eq!(count(block::STONE), 1, "only the seven stamped cells took stone");
    every_named_hearth_stands(w);
}

// ── An operator's fill, and what a whole save keeps ────────────────────

#[test]
fn a_hearth_filled_over_by_an_operator_removes_its_place_at_once() {
    let _root = crate::save::WorldsRootGuard::new("places-fill");
    let mut h = host(2);
    lived_days(&mut h.server.world, 6);
    let founded = (40, 64, 40);
    place_hearth(&mut h.server.world, founded, &FOUNDER).unwrap();
    h.server.world.village_anchors.insert((0, 0), [400, 64, 400]);
    h.server.world.make_village_places();
    let village_hearth = (410, 64, 400);
    place_hearth(&mut h.server.world, village_hearth, &FOUNDER).unwrap();
    let village = PlaceKey::new(25, 25);
    assert_eq!(h.server.world.places.places[&village].hearth, Some(village_hearth));

    // `/fill` over both, as the command does: no tick between the write and the check.
    let mut changed = Vec::new();
    crate::worldedit::region_set(&mut h.server.world, [38, 62, 38], [42, 66, 42], block::STONE, &mut changed);
    crate::worldedit::region_set(&mut h.server.world, [409, 63, 399], [411, 65, 401], block::DIRT, &mut changed);
    let w = &h.server.world;
    let p = &w.places.places[&PlaceKey::new(2, 2)];
    assert_eq!((p.kind, p.removed_lived_day, p.hearth), (PlaceKind::Removed, 6, None), "the founded Place is Removed on this tick");
    let v = &w.places.places[&village];
    assert_eq!((v.kind, v.hearth), (PlaceKind::Village, None), "a village's hearth is cleared and the village stays");
    every_named_hearth_stands(w);
    // The operator's write stays allowed (it is flagged as built by the command layer, not here).
    assert_eq!(w.get_block(40, 64, 40), block::STONE);

    // A whole save, then a reload: nothing changes, and no restore check would find a Place without its Hearth.
    h.server.try_save().expect("the world saves");
    // The world's meta carries the pace (the lobby or the server wrote it when the world was made).
    let mut meta = crate::save::WorldMeta::new("test-world");
    meta.pace = 2;
    meta.seed = 42;
    meta.worldgen_version = h.server.world.generator.version();
    crate::save::save_world_meta("test-world", &meta).unwrap();
    let mut back = crate::server::GameServer::new(0, "test-world".into(), 42);
    back.initial_load().expect("the world loads");
    assert_eq!(back.world.pace, 2);
    assert_eq!(back.world.places, h.server.world.places, "the table reloads exactly as it stood");
    assert_eq!(back.world.get_block(40, 64, 40), block::STONE, "the operator's fill is what reloads");
    assert_eq!(back.world.get_block(410, 64, 400), block::DIRT);
    every_named_hearth_stands(&back.world);
    // The kept Removed Place is still restorable after the reload, inside its three lived days.
    let key = PlaceKey::new(2, 2);
    assert!(back.world.places.places[&key].removed());
    back.world.use_record = h.server.world.use_record.clone();
    let judged = places_edit::judge(&back.world, (41, 64, 41), block::AIR, block::HEARTH, Some(&FOUNDER), false);
    assert_eq!(judged, Ok(HearthEdit::Place(crate::places::hearth::Placement::Restore(key))));
}

#[test]
fn a_hearth_broken_by_any_path_removes_its_place_at_once() {
    let mut h = host(2);
    lived_days(&mut h.server.world, 3);
    let cell = (40, 64, 40);
    place_hearth(&mut h.server.world, cell, &FOUNDER).unwrap();
    // Not a judged break: any write that clears the cell (a joiner's applied edit, a command, a plaque).
    h.server.world.set_block(40, 64, 40, block::AIR);
    let p = &h.server.world.places.places[&PlaceKey::new(2, 2)];
    assert_eq!((p.kind, p.removed_lived_day), (PlaceKind::Removed, 3));
    // Writing a Hearth over a Hearth, or any block over an ordinary Hearth, changes nothing here.
    h.server.world.set_block(40, 64, 40, block::HEARTH);
    h.server.world.set_block(40, 64, 40, block::STONE);
    assert!(h.server.world.places.places[&PlaceKey::new(2, 2)].removed());
}
