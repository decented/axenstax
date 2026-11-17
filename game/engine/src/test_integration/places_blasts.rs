//! Tier 3 S2 step B2 — what a place spares from blasts and fire (T §7.5), on the authority
//! (`TestHost`): `places::protect::spares` asked by every blast and every ignition, the lighter of
//! a keg (`World::places.lighters`) from the hand strike, the chain, the dispenser and the fire
//! event, and the save-time halves in `places_blasts_save.rs`.
//!
//! "A person of the place" is the founder, who has a member row from the day the Hearth is placed
//! (S1); "a guest" is any other key. Place A's Hearth is at `HEARTH_A`, its footprint is the nine
//! columns either side of column 2, so x and z run from -32 to 111; place B's Hearth is nine columns
//! on, and the two footprints meet at x = 111 | 112. Kept credit (`note_cleared`) is step B4a's (`places_deeds.rs`; the keg half is in the test below).

use super::places::{host, lived_days, place_hearth, FOUNDER};
use crate::authorship::AuthorKey;
use crate::block;
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::hand_strike;
use crate::item::ItemStack;
use crate::meta::Facing;
use crate::places::protect::spares;
use crate::places::state::Cell;
use crate::player_slot::PlayerSlot;
use crate::test_harness::TestHost;

const GUEST: AuthorKey = AuthorKey::Local(1);
const HEARTH_A: Cell = (40, 64, 40);
const HEARTH_B: Cell = (184, 64, 40);

/// A Survival authority with a pace and two Places: A founded by `FOUNDER`, B by `GUEST`. The
/// machine phase runs on it (a dedicated server's setting), so a lit fuse counts down and goes off.
pub(super) fn two_places() -> TestHost {
    let mut h = host(2);
    h.server.simulates_block_machines = true;
    lived_days(&mut h.server.world, 4);
    place_hearth(&mut h.server.world, HEARTH_A, &FOUNDER).expect("A's Hearth");
    place_hearth(&mut h.server.world, HEARTH_B, &GUEST).expect("B's Hearth");
    h
}

/// A block a player placed there: its placed bit and recorded author set.
pub(super) fn built(h: &mut TestHost, cell: Cell, b: block::BlockId, who: &AuthorKey) {
    h.server.world.place_player_block_as(cell.0, cell.1, cell.2, b, Some(who));
}

/// `by` strikes the block at `cell` with a lighter, as `hand_strike::strike` does for any seat or
/// joiner. `true` when something took.
pub(super) fn strike(h: &mut TestHost, cell: Cell, by: &AuthorKey) -> bool {
    let s = &mut h.server;
    let tick = s.tick_counter;
    hand_strike::strike(&mut s.world, &mut s.fire, &s.registry, cell, tick, Some(by)).is_some()
}

pub(super) fn at(h: &TestHost, cell: Cell) -> block::BlockId {
    h.get_block(cell.0, cell.1, cell.2)
}

pub(super) fn fuse(h: &TestHost, cell: Cell) -> u32 {
    h.server.world.power_device_at(cell).map_or(0, |d| d.charge)
}

fn flint() -> ItemStack {
    ItemStack::new_tool(Tool::new(ToolType::FlintAndSteel, ToolMaterial::Iron))
}

fn flint_durability(stack: Option<&ItemStack>) -> Option<u16> {
    match stack.map(|s| &s.item) {
        Some(crate::item::Item::Tool(t)) if t.tool_type == ToolType::FlintAndSteel => Some(t.durability),
        _ => None,
    }
}

/// (The machine phase runs every fourth tick, so a fuse of 80 takes 320 ticks.)
/// A keg whose fuse is already `charge` ticks short of going off, as a lit one is, with no device
/// made by a hand: the row, if any, is the test's.
pub(super) fn primed_keg(h: &mut TestHost, cell: Cell, charge: u32, who: &AuthorKey) {
    built(h, cell, block::BLASTING_KEG, who);
    let mut d = crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::BlastingKeg, Facing::Up);
    d.charge = charge;
    h.server.world.insert_power_device(cell, d);
}

// ── Blasts ────────────────────────────────────────────────────────────

/// A person of the place lights a keg in it: the blast clears their own wall, a guest's block and a
/// natural one there. A wall in the neighbouring place, which they are not of, stands, whoever built it.
#[test]
fn a_members_hand_lit_keg_clears_their_own_wall_in_their_place() {
    let mut h = two_places();
    let keg = (110, 64, 45);
    built(&mut h, keg, block::BLASTING_KEG, &FOUNDER);
    let (own, guests, natural) = ((108, 64, 45), (110, 64, 43), (110, 64, 47));
    built(&mut h, own, block::STONE, &FOUNDER);
    built(&mut h, guests, block::STONE, &GUEST);
    h.set_block(natural.0, natural.1, natural.2, block::STONE);
    // Across the border, in B: the founder's own wall there is a guest's, and B's founder's wall too.
    let (theirs, mine_in_b) = ((112, 64, 45), (113, 64, 45));
    built(&mut h, theirs, block::STONE, &GUEST);
    built(&mut h, mine_in_b, block::STONE, &FOUNDER);

    assert!(strike(&mut h, keg, &FOUNDER), "the founder lights the keg");
    assert_eq!(h.server.world.places.lighters.get(&keg), Some(&FOUNDER), "the row names the striker");
    h.tick(340);

    assert_eq!(at(&h, keg), block::AIR, "the keg is used up");
    for (label, cell) in [("their own wall", own), ("a guest's block in their place", guests), ("a natural block", natural)] {
        assert_eq!(at(&h, cell), block::AIR, "{label} is cleared");
    }
    assert_eq!(at(&h, theirs), block::STONE, "the wall in the neighbouring place stands");
    assert_eq!(at(&h, mine_in_b), block::STONE, "and so does their own, there: they are not of that place");
    assert!(h.server.world.places.lighters.is_empty(), "the row went with the keg");
}

/// A guest lights their own keg in a place they are not of: it goes off, used up by its own blast,
/// and clears no block anyone built there. A natural block still goes. A strike on a keg the founder
/// placed is refused and wears nothing; a keg nobody placed is the guest's to light.
#[test]
fn a_guests_hand_lit_keg_clears_no_authored_block_and_is_used_up() {
    let mut h = two_places();
    let keg = (110, 64, 45);
    built(&mut h, keg, block::BLASTING_KEG, &GUEST);
    let (wall, own_wall, natural) = ((108, 64, 45), (110, 64, 43), (110, 64, 47));
    built(&mut h, wall, block::STONE, &FOUNDER);
    built(&mut h, own_wall, block::STONE, &GUEST);
    h.set_block(natural.0, natural.1, natural.2, block::STONE);

    // The founder's keg: refused, nothing worn, nothing lit.
    let founders_keg = (100, 64, 60);
    built(&mut h, founders_keg, block::BLASTING_KEG, &FOUNDER);
    assert!(hand_strike::guest_refused(&h.server.world, founders_keg, Some(&GUEST)), "a guest's strike on another's keg is refused");
    assert!(!strike(&mut h, founders_keg, &GUEST), "and nothing takes");
    assert_eq!(fuse(&h, founders_keg), 0, "no fuse");
    assert!(h.server.world.places.lighters.is_empty(), "no row");
    let mut seat = PlayerSlot::new(1, glam::Vec3::ZERO, 1.0);
    seat.hotbar_slot = 0;
    seat.inventory.set_slot(0, Some(flint()));
    let fresh = flint_durability(Some(&flint()));
    let s = &mut h.server;
    let tick = s.tick_counter;
    let worn = hand_strike::strike_by_hand(&mut seat, crate::hands::Hand::Main, &mut s.world, &mut s.fire, &s.registry, founders_keg, tick, Some(&GUEST));
    assert!(worn.is_none(), "a seat's strike answers nothing");
    assert_eq!(flint_durability(seat.inventory.slot(0)), fresh, "and the steel is not worn");
    // A keg nobody placed is the guest's to light.
    let nobodys = (100, 64, 70);
    h.set_block(nobodys.0, nobodys.1, nobodys.2, block::BLASTING_KEG);
    assert!(strike(&mut h, nobodys, &GUEST), "an unplaced keg lights");
    h.server.world.set_block(nobodys.0, nobodys.1, nobodys.2, block::AIR);
    h.server.world.remove_block_entity(nobodys);

    assert!(strike(&mut h, keg, &GUEST), "the guest lights their own keg");
    assert_eq!(h.server.world.places.lighters.get(&keg), Some(&GUEST));
    h.tick(340);
    assert_eq!(at(&h, keg), block::AIR, "the keg is used up");
    assert_eq!(at(&h, wall), block::STONE, "the founder's wall stands");
    assert_eq!(at(&h, own_wall), block::STONE, "and so does the guest's own: they are not of the place");
    assert_eq!(at(&h, natural), block::AIR, "a natural block still goes");
    assert_eq!(at(&h, founders_keg), block::BLASTING_KEG, "the founder's keg was never lit");
}

/// A dispenser's flame beside a keg lights it with no lighter: the founder's own keg then clears
/// no block anyone built, but still clears a natural one and is used up.
#[test]
fn a_dispenser_lit_keg_clears_no_authored_block() {
    let mut h = two_places();
    let dispenser = (60, 64, 45);
    dispenser_rig(&mut h, dispenser, flint());
    let (fire_cell, keg) = ((61, 64, 45), (62, 64, 45));
    primed_keg(&mut h, keg, 0, &FOUNDER);
    let (wall, natural) = ((62, 64, 48), (62, 64, 42));
    built(&mut h, wall, block::STONE, &FOUNDER);
    h.set_block(natural.0, natural.1, natural.2, block::STONE);
    let mut lit_by_fire = false;
    for _ in 0..600 {
        h.tick(1);
        if fuse(&h, keg) > 0 {
            lit_by_fire = true;
            assert!(h.server.world.places.lighters.is_empty(), "the fire event lit it: no lighter");
        }
    }
    assert!(lit_by_fire, "the dispenser's flame beside the keg lit it ({:?})", at(&h, fire_cell));
    assert_eq!(at(&h, keg), block::AIR, "the keg is used up");
    assert_eq!(at(&h, wall), block::STONE, "the founder's wall stands");
    assert_eq!(at(&h, natural), block::AIR, "a natural block goes");
}

/// A Dispenser at `cell` facing East, `igniter` in its first slot, a lever on its south face
/// switched on (a rising edge on the next machine pass). The cell ahead is cleared.
pub(super) fn dispenser_rig(h: &mut TestHost, cell: Cell, igniter: ItemStack) {
    let world = &mut h.server.world;
    world.set_block(cell.0, cell.1, cell.2, block::DISPENSER);
    world.set_meta(cell, crate::meta::with_facing(0, Facing::East));
    let mut d = crate::dispenser::DispenserData::new();
    d.chest.slots[0] = Some(igniter);
    world.insert_dispenser(cell, d);
    let lever = (cell.0, cell.1, cell.2 + 1);
    world.set_block(lever.0, lever.1, lever.2, block::LEVER);
    let mut dev = crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Lever, Facing::Up);
    dev.on = true;
    world.insert_power_device(lever, dev);
}

/// A member's hand-lit keg chains a second, which clears the wall; a keg lit by fire chains one,
/// which spares it; a guest's keg chains a founder's, which is used up and clears nothing they built.
/// Kept credit (T §7.2, step B4a): the second keg of (a) belongs to a guest of the place, so the
/// member's chain through it awards that guest kept credit; the keg of (c) is a guest's too, and a
/// guest's chain consuming it awards none and takes the cell out of the guest's seen set.
#[test]
fn a_keg_set_off_by_a_blast_inherits_its_lighter() {
    let mut h = two_places();
    // (a) The founder's keg K1 chains K2, four blocks on; the wall is four from K2 and eight from K1.
    let (k1, k2, wall) = ((80, 64, 45), (84, 64, 45), (88, 64, 45));
    built(&mut h, k1, block::BLASTING_KEG, &FOUNDER);
    let (third, fourth) = (AuthorKey::Local(2), AuthorKey::Local(3));
    built(&mut h, k2, block::BLASTING_KEG, &third);
    crate::places::standing::note_author(&mut h.server.world, k2, &third, "Third", false);
    built(&mut h, wall, block::STONE, &FOUNDER);
    // (b) A keg lit by a flame beside it chains the next; that wall stands.
    let (k3, k4, wall_b) = ((80, 64, 60), (84, 64, 60), (88, 64, 60));
    primed_keg(&mut h, k3, 0, &FOUNDER);
    built(&mut h, k4, block::BLASTING_KEG, &FOUNDER);
    built(&mut h, wall_b, block::STONE, &FOUNDER);
    let tick = h.server.tick_counter;
    assert!(h.server.fire.ignite(&mut h.server.world, 80, 65, 60, tick, None), "a flame beside the third keg");
    // (c) A guest's keg chains a founder's: used up, and the founder's wall near it stands.
    let (g1, f1, wall_c) = ((80, 64, 75), (84, 64, 75), (88, 64, 75));
    built(&mut h, g1, block::BLASTING_KEG, &GUEST);
    built(&mut h, f1, block::BLASTING_KEG, &fourth);
    crate::places::standing::note_author(&mut h.server.world, f1, &fourth, "Fourth", false);
    built(&mut h, wall_c, block::STONE, &FOUNDER);
    let seen_of = |h: &TestHost, who: &AuthorKey, cell: Cell| {
        let p = &h.server.world.places.places[&crate::places::state::PlaceKey::new(2, 2)];
        p.pending.get(who).map(|r| (r.seen.contains(crate::places::standing::DeedKind::Built, cell), r.seen.is_kept(crate::places::standing::DeedKind::Built, cell)))
    };
    assert_eq!(seen_of(&h, &third, k2), Some((true, false)), "seen before the blasts");

    assert!(strike(&mut h, k1, &FOUNDER));
    assert!(strike(&mut h, g1, &GUEST));
    let mut chained = false;
    for _ in 0..600 {
        h.tick(1);
        if fuse(&h, k2) > 0 && fuse(&h, k2) <= crate::explosion::CHAIN_FUSE_TICKS {
            chained = true;
            assert_eq!(h.server.world.places.lighters.get(&k2), Some(&FOUNDER), "the chained keg inherits the blast's lighter");
        }
    }
    assert!(chained, "the first blast primed the second");
    assert_eq!(at(&h, wall), block::AIR, "(a) the chained keg's blast clears the wall: its lighter is a person of the place");
    assert_eq!((at(&h, k1), at(&h, k2)), (block::AIR, block::AIR));
    assert_eq!(at(&h, wall_b), block::STONE, "(b) a keg lit by fire and its chain spare it");
    assert_eq!((at(&h, k3), at(&h, k4)), (block::AIR, block::AIR), "every keg is used up");
    assert_eq!(at(&h, wall_c), block::STONE, "(c) a guest's chain spares the founder's wall");
    assert_eq!((at(&h, g1), at(&h, f1)), (block::AIR, block::AIR), "and uses up the founder's keg it set off");
    assert_eq!(seen_of(&h, &third, k2), Some((true, true)), "(a) a member's chain through a guest's keg awards kept credit");
    assert_eq!(seen_of(&h, &fourth, f1), Some((false, false)), "(c) a guest's chain through a guest's keg awards none, and the cell leaves the set");
    assert!(h.server.world.places.lighters.is_empty());
}

/// Three kegs whose fuses run out in one tick, a founder's, a guest's and one nobody lit by hand,
/// each close enough to the next that a chain would reach it: each goes off with its own lighter,
/// whichever cell order the lighters come in. Each wall is within reach of one keg only.
#[test]
fn kegs_going_off_in_the_same_tick_each_keep_their_own_lighter() {
    // The lighters by cell order (low x first); the wall that clears is the member's keg's.
    let (f, g) = (Some(FOUNDER), Some(GUEST));
    let orders: [[Option<AuthorKey>; 3]; 6] = [
        [f.clone(), g.clone(), None],
        [g.clone(), None, f.clone()],
        [None, f.clone(), g.clone()],
        [g.clone(), f.clone(), None],
        [None, g.clone(), f.clone()],
        [f.clone(), None, g.clone()],
    ];
    for (n, lighters) in orders.iter().enumerate() {
        let mut h = two_places();
        let kegs = [(0, 64, 45), (3, 64, 45), (6, 64, 45)];
        let walls = [(-3, 64, 45), (3, 64, 48), (9, 64, 45)];
        for i in 0..3 {
            primed_keg(&mut h, kegs[i], 1, &FOUNDER);
            built(&mut h, walls[i], block::STONE, &FOUNDER);
            if let Some(by) = &lighters[i] {
                h.server.world.places.lighters.insert(kegs[i], by.clone());
            }
        }
        h.tick(4);
        for i in 0..3 {
            assert_eq!(at(&h, kegs[i]), block::AIR, "order {n}: keg {i} went off");
            let member = lighters[i] == Some(FOUNDER);
            let want = if member { block::AIR } else { block::STONE };
            assert_eq!(at(&h, walls[i]), want, "order {n}: keg {i}'s wall, its own lighter {:?}", lighters[i]);
        }
        assert!(h.server.world.places.lighters.is_empty(), "order {n}: every row was taken");
        assert!(h.server.world.places.due_kegs.is_empty(), "order {n}: and the batch's marks are gone");
    }
}

/// A keg whose fuse ran out this step and is in the batch is not primed again by another's blast:
/// the first blast leaves it out of `chained`, so no row is written for it by the chain.
#[test]
fn a_blast_does_not_prime_a_keg_that_is_due_in_the_same_step() {
    let mut h = two_places();
    let (k1, k2) = ((0, 64, 45), (3, 64, 45));
    primed_keg(&mut h, k1, 0, &FOUNDER);
    primed_keg(&mut h, k2, 0, &FOUNDER);
    h.server.world.places.due_kegs.insert(k2);
    let out = crate::explosion::resolve_blast(&mut h.server.world, k1, crate::explosion::BLAST_RADIUS, crate::explosion::KEG_BLAST_POWER, Some(&FOUNDER));
    assert!(out.chained.is_empty(), "the due keg is left alone");
    assert_eq!(fuse(&h, k2), 0, "its fuse is not set again");
    assert!(h.server.world.places.lighters.is_empty(), "and no row is written for it");
    assert_eq!(at(&h, k2), block::BLASTING_KEG, "it is neither cleared nor chained: it goes off by itself");
    // Without the mark the same blast does chain it, with the blast's lighter.
    h.server.world.places.due_kegs.clear();
    let out = crate::explosion::resolve_blast(&mut h.server.world, k1, crate::explosion::BLAST_RADIUS, crate::explosion::KEG_BLAST_POWER, Some(&FOUNDER));
    assert_eq!(out.chained, vec![k2]);
    assert_eq!(h.server.world.places.lighters.get(&k2), Some(&FOUNDER));
}

// ── Fire ──────────────────────────────────────────────────────────────

/// Spread never takes a player-built block in a place, whoever lit the first flame (a person of the
/// place, a guest, a dispenser or lava, which pass no key); a block nobody placed burns.
#[test]
fn spread_fire_spares_authored_blocks_whoever_lit_the_first_flame() {
    let mut h = two_places();
    let flames: [(Cell, Option<AuthorKey>); 3] = [((50, 64, 100), Some(FOUNDER)), ((70, 64, 100), Some(GUEST)), ((90, 64, 100), None)];
    for (flame, by) in flames.clone() {
        let (planks, more, natural) = ((flame.0 + 1, flame.1, flame.2), (flame.0 - 1, flame.1, flame.2), (flame.0, flame.1, flame.2 + 1));
        built(&mut h, planks, block::OAK_PLANKS, &FOUNDER);
        built(&mut h, more, block::OAK_PLANKS, &GUEST);
        h.set_block(natural.0, natural.1, natural.2, block::OAK_PLANKS);
        let tick = h.server.tick_counter;
        assert!(h.server.fire.ignite(&mut h.server.world, flame.0, flame.1, flame.2, tick, by.as_ref()), "an air cell is lit as before");
    }
    let mut natural_caught = 0;
    for _ in 0..400 {
        h.tick(1);
        for (flame, _) in &flames {
            if at(&h, (flame.0, flame.1, flame.2 + 1)) == block::FIRE {
                natural_caught += 1;
            }
        }
    }
    assert_eq!(natural_caught > 0, true, "the control: a block nobody placed does burn");
    for (flame, by) in &flames {
        for cell in [(flame.0 + 1, flame.1, flame.2), (flame.0 - 1, flame.1, flame.2)] {
            assert_eq!(at(&h, cell), block::OAK_PLANKS, "planks beside a flame lit by {by:?} stand");
        }
    }
    assert_eq!(h.server.fire.active(), 0, "and every flame burned out");
}

/// A fire with only authored fuel round it starves and burns out like one with none.
#[test]
fn fire_beside_only_authored_fuel_burns_out() {
    let mut h = two_places();
    let flame = (50, 64, 100);
    for d in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, 0, 1), (0, 0, -1)] {
        built(&mut h, (flame.0 + d.0, flame.1 + d.1, flame.2 + d.2), block::OAK_PLANKS, &FOUNDER);
    }
    let tick = h.server.tick_counter;
    assert!(h.server.fire.ignite(&mut h.server.world, flame.0, flame.1, flame.2, tick, None));
    h.tick(120);
    assert_eq!(h.server.fire.active(), 0, "it starved");
    assert_eq!(at(&h, flame), block::AIR, "and went out");
    for d in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, 0, 1), (0, 0, -1)] {
        assert_eq!(at(&h, (flame.0 + d.0, flame.1 + d.1, flame.2 + d.2)), block::OAK_PLANKS, "{d:?} stands");
    }
}

/// A person of the place strikes one player-built block: that block, and only it, is set alight; the
/// planks beside it stand. A fence gate struck with a lighter is not set alight.
#[test]
fn a_members_strike_burns_the_one_authored_block_it_was_set_on() {
    let mut h = two_places();
    let struck = (50, 64, 105);
    let beside = [(51, 64, 105), (49, 64, 105), (50, 65, 105)];
    built(&mut h, struck, block::OAK_PLANKS, &GUEST);
    for c in beside {
        built(&mut h, c, block::OAK_PLANKS, &FOUNDER);
    }
    assert!(strike(&mut h, struck, &FOUNDER), "a person of the place sets it alight");
    assert_eq!(at(&h, struck), block::FIRE, "the struck block itself burns");
    h.tick(200);
    assert_eq!(at(&h, struck), block::AIR, "it burnt out");
    for c in beside {
        assert_eq!(at(&h, c), block::OAK_PLANKS, "the planks beside it stand");
    }
    let gate = (60, 64, 105);
    built(&mut h, gate, block::OAK_FENCE_GATE, &FOUNDER);
    assert!(!strike(&mut h, gate, &FOUNDER), "a gate is not set alight");
    assert_eq!(at(&h, gate), block::OAK_FENCE_GATE);
}

/// A guest's strike on a player-built block in a place is refused with nothing worn; a block nobody
/// placed takes it.
#[test]
fn a_guests_strike_on_an_authored_block_is_refused_and_wears_nothing() {
    let mut h = two_places();
    let (planks, natural) = ((50, 64, 105), (52, 64, 105));
    built(&mut h, planks, block::OAK_PLANKS, &FOUNDER);
    h.set_block(natural.0, natural.1, natural.2, block::OAK_PLANKS);
    assert!(hand_strike::guest_refused(&h.server.world, planks, Some(&GUEST)));
    assert!(!hand_strike::guest_refused(&h.server.world, natural, Some(&GUEST)), "nobody's block is the guest's to burn");
    assert!(!hand_strike::guest_refused(&h.server.world, planks, Some(&FOUNDER)), "a person of the place is not refused");

    let mut seat = PlayerSlot::new(1, glam::Vec3::ZERO, 1.0);
    seat.hotbar_slot = 0;
    seat.inventory.set_slot(0, Some(flint()));
    let fresh = flint_durability(Some(&flint()));
    let s = &mut h.server;
    let tick = s.tick_counter;
    let out = hand_strike::strike_by_hand(&mut seat, crate::hands::Hand::Main, &mut s.world, &mut s.fire, &s.registry, planks, tick, Some(&GUEST));
    assert!(out.is_none(), "refused");
    assert_eq!(at(&h, planks), block::OAK_PLANKS, "nothing lit");
    assert_eq!(h.server.fire.active(), 0);
    assert_eq!(flint_durability(seat.inventory.slot(0)), fresh, "nothing worn");
    let s = &mut h.server;
    let out = hand_strike::strike_by_hand(&mut seat, crate::hands::Hand::Main, &mut s.world, &mut s.fire, &s.registry, natural, tick, Some(&GUEST));
    assert!(out.is_some(), "the control: a natural block takes the guest's strike");
    assert_eq!(flint_durability(seat.inventory.slot(0)), fresh.map(|d| d - 1), "and wears the steel");
    // Creative bypasses it, as with Commons protection.
    h.server.world.places.creative = true;
    assert!(!hand_strike::guest_refused(&h.server.world, planks, Some(&GUEST)));
}

/// A dispenser aimed at authored planks lights nothing and its flint and steel comes back unworn; the
/// same dispenser at planks nobody placed does light them and wears.
#[test]
fn a_dispenser_aimed_at_authored_planks_lights_nothing_and_wears_nothing() {
    let mut h = two_places();
    let (refused, control) = ((60, 64, 70), (60, 64, 90));
    dispenser_rig(&mut h, refused, flint());
    dispenser_rig(&mut h, control, flint());
    built(&mut h, (61, 64, 70), block::OAK_PLANKS, &FOUNDER);
    h.set_block(61, 64, 90, block::OAK_PLANKS);
    h.tick(12);
    assert_eq!(at(&h, (61, 64, 70)), block::OAK_PLANKS, "the authored planks are not lit");
    let igniter = |h: &TestHost, d: Cell| h.server.world.dispenser_at(d).and_then(|x| x.chest.slots.iter().flatten().next().cloned());
    assert_eq!(flint_durability(igniter(&h, refused).as_ref()), flint_durability(Some(&flint())), "and the igniter is not worn");
    assert_ne!(at(&h, (61, 64, 90)), block::OAK_PLANKS, "the control burns");
    assert_eq!(flint_durability(igniter(&h, control).as_ref()), flint_durability(Some(&flint())).map(|d| d - 1), "and wears");
}

// ── No pace, no Place ─────────────────────────────────────────────────

/// A world with no pace writes no row and spares nothing: a guest's keg clears a founder-less
/// world's authored wall, and a strike on authored planks takes.
#[test]
fn a_world_with_no_pace_writes_no_row_and_spares_nothing() {
    let mut h = host(0);
    h.server.simulates_block_machines = true;
    let keg = (10, 64, 10);
    let (wall, planks) = ((12, 64, 10), (30, 64, 10));
    built(&mut h, keg, block::BLASTING_KEG, &GUEST);
    built(&mut h, wall, block::STONE, &FOUNDER);
    built(&mut h, planks, block::OAK_PLANKS, &FOUNDER);
    assert!(!spares(&h.server.world, wall, Some(&GUEST)) && !spares(&h.server.world, wall, None));
    assert!(strike(&mut h, keg, &GUEST), "the strike lights it");
    assert!(h.server.world.places.lighters.is_empty(), "and writes no row");
    assert!(strike(&mut h, planks, &GUEST), "authored planks take a strike");
    h.tick(340);
    assert_eq!(at(&h, wall), block::AIR, "the blast clears the wall");
}

/// The predicate: Survival, inside a Place (either side of a border), a recorded author, and a
/// key that is not the founder or a member; `None` is never of a place; Creative spares nothing.
#[test]
fn spares_is_true_only_for_an_authored_block_in_a_place_for_someone_not_of_it() {
    let mut h = two_places();
    let (a, b, open) = ((50, 64, 50), (150, 64, 50), (400, 64, 400));
    built(&mut h, a, block::STONE, &GUEST);
    built(&mut h, b, block::STONE, &FOUNDER);
    built(&mut h, open, block::STONE, &GUEST);
    h.set_block(60, 64, 50, block::STONE);
    let w = &h.server.world;
    assert!(spares(w, a, Some(&GUEST)) && spares(w, a, None), "a guest's and nobody's");
    assert!(!spares(w, a, Some(&FOUNDER)), "the founder of A");
    assert!(spares(w, b, Some(&FOUNDER)), "the founder of A is a guest of B");
    assert!(!spares(w, b, Some(&GUEST)), "B's founder");
    assert!(!spares(w, open, None), "outside every Place");
    assert!(!spares(w, (60, 64, 50), None), "a block nobody placed");
    let key = crate::places::state::PlaceKey::new(2, 2);
    h.server.world.places.places.get_mut(&key).unwrap().members.insert(
        GUEST,
        crate::places::state::Member { joined_seq: 1, joined_lived_day: 1, last_name: String::new() },
    );
    assert!(!spares(&h.server.world, a, Some(&GUEST)), "a member row is enough");
    h.server.world.places.creative = true;
    assert!(!spares(&h.server.world, a, None), "Creative bypasses it");
}
