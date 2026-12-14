//! Tier 3 S3 step C3 (T §6.2) — free provenance on every local path: a Wood, Stone or Iron block
//! placed where its class is free takes nothing from the placer, carries a free bit, and drops
//! nothing when broken. `TestHost` drives the authority's world; the placement and the break go
//! through `TestHost::place_held` and `TestHost::break_held`, which call the same free decision
//! (`places::hooks::free_placement`), writer (`World::place_player_block_as_deciding`) and yield
//! (`break_drops::break_yield`) the local arms in `game_loop.rs` call. The joiner halves are in
//! `use_edits/free.rs` (Mirror), `hosted_server/c3d_edit_tests.rs` (Strict) and below (a blast).
//!
//! A free placement needs a standing, alive Place whose Wood, Stone and Iron rungs are plentiful: the
//! rig founds one at `HEARTH` and sets the rungs by hand (the step that turns them is S1's).

use super::places::{host, lived_days, place_hearth, FOUNDER};
use crate::authorship::AuthorKey;
use crate::block::{self, BlockId, WoodSpecies};
use crate::hands::Hand;
use crate::item::{Item, ItemStack};
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::places::free_here;
use crate::places::state::{Cell, PlaceKey, RungState, FULL};
use crate::test_harness::TestHost;
use crate::world::World;

const Y: i32 = 64;
const HEARTH: Cell = (44, Y, 44);
const SPOT: Cell = (42, Y, 42);
const GUEST: AuthorKey = AuthorKey::Local(1);

pub(super) fn key() -> PlaceKey {
    PlaceKey::new(2, 2)
}

/// Turn the Place's Food, Wood, Stone and Iron rungs plentiful (`on`) or short, and make it alive.
pub(super) fn rungs(h: &mut TestHost, on: bool) {
    let p = h.server.world.places.places.get_mut(&key()).expect("the Place");
    p.life_known = true;
    p.life = 1000;
    for r in 0..4 {
        p.rungs[r] = RungState { progress: if on { FULL } else { 0 }, plentiful: on };
    }
}

/// A Survival authority with pace 2 and a Place at `HEARTH` whose Wood, Stone and Iron are plentiful.
pub(super) fn free_world() -> TestHost {
    let mut h = host(2);
    lived_days(&mut h.server.world, 4);
    place_hearth(&mut h.server.world, HEARTH, &FOUNDER).expect("a Place");
    rungs(&mut h, true);
    h
}

/// Player 0 holds `n` of `b` in hotbar slot 0 (and nothing else there).
fn hold(h: &mut TestHost, b: BlockId, n: u8) {
    h.server.players[0].inventory.set_slot(0, Some(ItemStack::new_block(b, n)));
    h.server.players[0].hotbar_slot = 0;
}

fn held(h: &TestHost) -> u32 {
    h.server.players[0].inventory.slot(0).map_or(0, |s| u32::from(s.count))
}

fn is_free(h: &TestHost, c: Cell) -> bool {
    h.server.world.is_free_cell(c.0, c.1, c.2)
}

/// Every classed wood block the placement tests walk: each species' log and planks.
fn woods() -> Vec<BlockId> {
    block::ALL_WOOD_SPECIES
        .iter()
        .flat_map(|&s: &WoodSpecies| [block::log_block_for(s), block::planks_block_for(s)])
        .collect()
}

// ── Placing and breaking ──────────────────────────────────────────────

#[test]
fn a_free_block_takes_nothing_to_place_and_drops_nothing_when_broken() {
    for b in woods() {
        let mut h = free_world();
        hold(&mut h, b, 5);
        assert!(free_here(&h.server.world, SPOT, b), "{b}: free here");
        assert_eq!(h.place_held(Hand::Main, SPOT, &FOUNDER), Some((b, true)), "{b}");
        assert_eq!(h.get_block(SPOT.0, SPOT.1, SPOT.2), b);
        assert_eq!(held(&h), 5, "{b}: the stack is the pattern, nothing was taken");
        assert!(is_free(&h, SPOT) && h.server.world.is_placed(SPOT.0, SPOT.1, SPOT.2), "{b}: placed and free");
        let y = h.break_held(SPOT);
        assert!(y.drops.is_empty() && y.gem.is_none(), "{b}: a free block yields nothing: {y:?}");
        assert_eq!(held(&h), 5);
        assert_eq!(h.get_block(SPOT.0, SPOT.1, SPOT.2), block::AIR);
        assert!(!is_free(&h, SPOT), "{b}: the bit went with the block");
        assert!(h.server.world.free_cells.is_empty(), "{b}: and its emptied mask");
    }
    // Stone and Iron, too: the class lists are `places::materials`, the rungs are the Place's. Each is mined
    // with a pickaxe that is enough for it, so "yields nothing" is the free bit's and not a missing tool's;
    // the paid control (the place short when it was placed) is mined the same way and does drop.
    for b in [block::STONE, block::COBBLESTONE, block::IRON_BLOCK] {
        for free in [true, false] {
            let mut h = free_world();
            rungs(&mut h, free);
            hold(&mut h, b, 3);
            assert_eq!(h.place_held(Hand::Main, SPOT, &FOUNDER), Some((b, free)), "{b}, free {free}");
            assert_eq!(held(&h), if free { 3 } else { 2 }, "{b}, free {free}");
            let pick = Tool::new(ToolType::Pickaxe, ToolMaterial::Diamond);
            h.server.players[0].inventory.set_slot(1, Some(ItemStack::new_tool(pick)));
            h.server.players[0].hotbar_slot = 1;
            let y = h.break_held(SPOT);
            if free {
                assert!(y.drops.is_empty() && y.gem.is_none(), "{b}: a free block yields nothing even to a good pickaxe: {y:?}");
            } else {
                assert!(!y.drops.is_empty(), "{b}: the paid control drops to the same pickaxe: {y:?}");
            }
        }
    }
}

/// The off-hand goes through the same decision (its own taker has no refill).
#[test]
fn a_free_block_placed_from_the_off_hand_takes_nothing_either() {
    let mut h = free_world();
    h.server.players[0].offhand = Some(ItemStack::new_block(block::OAK_PLANKS, 2));
    assert_eq!(h.place_held(Hand::Off, SPOT, &FOUNDER), Some((block::OAK_PLANKS, true)));
    assert_eq!(h.server.players[0].offhand.as_ref().map(|s| s.count), Some(2));
    assert!(is_free(&h, SPOT));
}

#[test]
fn a_free_block_drops_nothing_after_the_place_slips_or_its_hearth_goes() {
    // The place slips: Wood is short again by the time the block is broken.
    let mut h = free_world();
    hold(&mut h, block::OAK_LOG, 4);
    assert_eq!(h.place_held(Hand::Main, SPOT, &FOUNDER), Some((block::OAK_LOG, true)));
    rungs(&mut h, false);
    assert!(!free_here(&h.server.world, SPOT, block::OAK_LOG), "the place no longer gives wood free");
    assert!(is_free(&h, SPOT), "but the cell is still a free placement");
    assert!(h.break_held(SPOT).drops.is_empty(), "slipped: nothing");
    assert_eq!(held(&h), 4);
    // Its Hearth goes: the Place is gone, and a free block of it still yields nothing.
    let mut h = free_world();
    hold(&mut h, block::SPRUCE_PLANKS, 4);
    assert_eq!(h.place_held(Hand::Main, SPOT, &FOUNDER), Some((block::SPRUCE_PLANKS, true)));
    crate::test_integration::places::break_hearth(&mut h.server.world, HEARTH, Some(&FOUNDER), true).expect("broken (Creative judges it; a Hamlet's Hearth belongs to the place)");
    assert!(h.server.world.places.place_at_column(2, 2).is_none_or(|p| p.removed()), "no standing Place");
    assert!(is_free(&h, SPOT), "the bit is the cell's, not the Place's");
    assert!(h.break_held(SPOT).drops.is_empty(), "no hearth: nothing");
    // Controls: a block placed once the place is short is paid.
    let mut h = free_world();
    rungs(&mut h, false);
    hold(&mut h, block::OAK_LOG, 4);
    assert_eq!(h.place_held(Hand::Main, SPOT, &FOUNDER), Some((block::OAK_LOG, false)));
    assert_eq!(held(&h), 3, "paid: one taken");
    assert!(!is_free(&h, SPOT));
}

#[test]
fn a_free_block_pushed_out_of_the_place_by_a_piston_still_drops_nothing() {
    let mut h = free_world();
    // The first column going east that no Place holds; the log stands one short of it.
    let edge = (44..400)
        .find(|&x| h.server.world.places.place_at_column(crate::places::state::PlaceKey::column_of(x), 2).is_none())
        .expect("a Place has an east edge");
    let (log, piston, outside) = ((edge - 1, Y, 44), (edge - 2, Y, 44), (edge, Y, 44));
    h.server.world.set_block(piston.0, piston.1, piston.2, block::PISTON);
    h.server.world.set_meta(piston, 5); // facing +X
    hold(&mut h, block::OAK_LOG, 2);
    assert_eq!(h.place_held(Hand::Main, log, &FOUNDER), Some((block::OAK_LOG, true)), "a free log at the Place's edge");
    crate::piston::extend(&mut h.server.world, piston, 5);
    assert_eq!(h.get_block(outside.0, outside.1, outside.2), block::OAK_LOG, "pushed out of the place");
    assert!(
        crate::places::boons::boons_at(&h.server.world.places, h.server.world.pace, outside.0, outside.2).free.0 == 0,
        "where no place gives anything"
    );
    assert!(is_free(&h, outside), "the bit travelled with the block");
    assert!(!is_free(&h, log), "and left its old cell (now the piston head)");
    assert!(h.server.world.is_placed(outside.0, outside.1, outside.2));
    assert!(h.break_held(outside).drops.is_empty(), "still nothing");
    assert_eq!(held(&h), 2);
}

#[test]
fn a_sticky_piston_pulling_a_free_block_back_carries_its_bit() {
    let mut h = free_world();
    let (log, front, piston) = ((44, Y, 40), (43, Y, 40), (42, Y, 40));
    h.server.world.set_block(piston.0, piston.1, piston.2, block::STICKY_PISTON);
    h.server.world.set_meta(piston, 5);
    hold(&mut h, block::OAK_LOG, 2);
    h.place_held(Hand::Main, front, &FOUNDER).expect("placed");
    crate::piston::extend(&mut h.server.world, piston, 5);
    assert_eq!(h.get_block(log.0, log.1, log.2), block::OAK_LOG, "pushed");
    assert!(is_free(&h, log) && !is_free(&h, front));
    crate::piston::retract(&mut h.server.world, piston, 5, true);
    assert!(is_free(&h, front) && !is_free(&h, log), "pulled back, still free");
}

#[test]
fn a_paid_block_drops_as_it_always_did() {
    // Paid inside a Place whose Wood is short, and outside every Place: the stack pays and the block returns.
    for inside in [true, false] {
        for b in woods().into_iter().filter(|&b| block::is_any_log_block(b)) {
            let mut h = free_world();
            rungs(&mut h, false);
            let at = if inside { SPOT } else { (300, Y, 300) };
            hold(&mut h, b, 5);
            assert_eq!(h.place_held(Hand::Main, at, &FOUNDER), Some((b, false)), "{b}");
            assert_eq!(held(&h), 4, "{b}: a paid placement takes one");
            assert!(!is_free(&h, at));
            let y = h.break_held(at);
            assert_eq!(y.drops.len(), 1, "{b}: {y:?}");
            assert_eq!(y.drops[0].item, Item::Block(b), "{b}: the block itself");
            assert_eq!(held(&h), 5, "{b}: back in the bag");
        }
    }
    // A natural block drops as it always did, in a place where wood is free.
    let mut h = free_world();
    h.set_block(SPOT.0, SPOT.1, SPOT.2, block::OAK_LOG);
    let y = h.break_held(SPOT);
    assert_eq!(y.drops.len(), 1);
    // The plain rubber log from a tapped one.
    let mut h = free_world();
    rungs(&mut h, false);
    hold(&mut h, block::RUBBER_LOG, 2);
    assert_eq!(h.place_held(Hand::Main, SPOT, &FOUNDER), Some((block::RUBBER_LOG, false)));
    assert!(h.tap_rubber_log(SPOT.0, SPOT.1, SPOT.2), "a paid log taps");
    assert_eq!(h.get_block(SPOT.0, SPOT.1, SPOT.2), block::RUBBER_LOG_TAPPED);
    let y = h.break_held(SPOT);
    assert_eq!(y.drops.iter().map(|s| s.item.clone()).collect::<Vec<_>>(), vec![Item::Block(block::RUBBER_LOG)], "the plain rubber log");
}

/// Creative and a pace-0 world: a classed block placed there is paid (and Creative charges nothing
/// anyway, so its answer is only that the decision is false).
///
/// `free_here`'s own Creative / pace-0 guard is an EQUIVALENT mutant: deleting it changes no answer,
/// because `boons::live_place_at` (S1) already returns no Place for both. This test pins the answer,
/// not the guard.
#[test]
fn creative_and_a_world_with_no_pace_never_decide_free() {
    let mut h = free_world();
    h.server.world.places.creative = true;
    assert!(!free_here(&h.server.world, SPOT, block::OAK_LOG), "Creative");
    h.server.world.places.creative = false;
    assert!(free_here(&h.server.world, SPOT, block::OAK_LOG), "the control");
    h.server.world.pace = 0;
    assert!(!free_here(&h.server.world, SPOT, block::OAK_LOG), "pace 0");
    hold(&mut h, block::OAK_LOG, 5);
    assert_eq!(h.place_held(Hand::Main, SPOT, &FOUNDER), Some((block::OAK_LOG, false)), "paid with no pace");
    assert_eq!(held(&h), 4);
    // A block in no class is never free, whatever the place has.
    let mut h = free_world();
    for b in [block::GLASS, block::DIRT, block::CHEST, block::FURNACE, block::HOPPER, block::SAND] {
        assert!(!free_here(&h.server.world, SPOT, b), "{b} has no class");
    }
    hold(&mut h, block::GLASS, 2);
    assert_eq!(h.place_held(Hand::Main, SPOT, &FOUNDER), Some((block::GLASS, false)));
    assert_eq!(held(&h), 1);
}

// ── `--no-lend` ───────────────────────────────────────────────────────

/// Review of C3 (BRIDGE, deleted with `--no-lend`) — in a `--no-lend` process nothing is placed free:
/// a host seat's placement in a Place where Wood is free takes the block and leaves no free bit, and the
/// Place is announced with no free class (`PlaceView.free` and the Hearth window's body are 0), while
/// its Plentiful bits and every other boon are untouched. The control is the same place without the flag.
#[test]
fn a_no_lend_process_places_nothing_free_and_announces_no_free_class() {
    use crate::places::standing::{view_body, ViewInputs};
    use crate::places_wire::view_of;
    let mut h = free_world();
    let announced = |h: &TestHost| {
        let p = &h.server.world.places.places[&key()];
        (
            view_of(p, false),
            view_body(p, &ViewInputs { viewer: Some(&FOUNDER), current_name: &|_| None, guests: Vec::new(), irrigated: false, standing_on: true }).free,
        )
    };
    // The control: a lending host's process, where Wood is free here.
    let (view, body_free) = announced(&h);
    assert_ne!(view.free, 0, "control: the Place is announced with free classes");
    assert_eq!(body_free, view.free, "control: and so is its window");
    hold(&mut h, block::OAK_PLANKS, 5);
    assert!(free_here(&h.server.world, SPOT, block::OAK_PLANKS), "control: free here");
    assert_eq!(h.place_held(Hand::Main, SPOT, &FOUNDER), Some((block::OAK_PLANKS, true)));
    assert_eq!(held(&h), 5);
    assert!(is_free(&h, SPOT));

    // `--no-lend`: the host's own seat pays, and no bit is made.
    let _flag = crate::hosted_server::NoLendForTest::on();
    assert!(!free_here(&h.server.world, (SPOT.0 + 1, SPOT.1, SPOT.2), block::OAK_PLANKS), "no free decision");
    assert_eq!(crate::places::hooks::free_placement(&h.server.world, Some(block::OAK_PLANKS), SPOT), None, "nor a free placement");
    let cell = (SPOT.0 + 1, SPOT.1, SPOT.2);
    assert_eq!(h.place_held(Hand::Main, cell, &FOUNDER), Some((block::OAK_PLANKS, false)));
    assert_eq!(held(&h), 4, "the block is taken");
    assert_eq!(h.get_block(cell.0, cell.1, cell.2), block::OAK_PLANKS, "and placed");
    assert!(!is_free(&h, cell), "with no free bit");
    assert!(h.break_held(cell).drops.iter().any(|d| d.item == Item::Block(block::OAK_PLANKS)), "so it drops as a paid block");
    let (view_nl, body_nl) = announced(&h);
    assert_eq!(view_nl.free, 0, "PlaceView.free is 0");
    assert_eq!(body_nl, 0, "and the Hearth window names no free class");
    assert_eq!(view_nl, crate::places_wire::PlaceView { free: 0, ..view }, "every other field of the view is unchanged");
    assert!(view_nl.plentiful & 2 != 0, "Wood is still Plentiful");
}

/// Review of C3f: the process flag itself is read. One reader (`is_no_lend`) decides both whether a
/// placement can be free and whether a host's server is Owned or Lent, so the real setter and the
/// real reader are driven here (a test build keeps the flag per thread, never process-wide).
#[test]
fn the_no_lend_flag_is_read_by_the_one_reader_that_decides_free_and_owned() {
    use crate::hosted_server::{host_world_mode, is_no_lend, set_no_lend, HostWorld, NoLendForTest};
    let _reset = NoLendForTest::on(); // its drop clears the flag for this thread
    set_no_lend(false);
    assert!(!is_no_lend(), "control: no flag, no --no-lend");
    assert_eq!(host_world_mode(), HostWorld::Lent, "control: a host lends its world");
    set_no_lend(true);
    assert!(is_no_lend(), "the flag set from the command line is read");
    assert_eq!(host_world_mode(), HostWorld::Owned, "the same reader makes the host's server own its world");
    set_no_lend(false);
    assert!(!is_no_lend() && host_world_mode() == HostWorld::Lent, "and clearing it clears both");
}

// ── Deeds ─────────────────────────────────────────────────────────────

#[test]
fn free_blocks_earn_no_built_deed() {
    let mut h = free_world();
    let pending = |h: &TestHost| h.server.world.places.places[&key()].pending.len();
    hold(&mut h, block::OAK_PLANKS, 8);
    // A guest places a free block: no row, nothing seen.
    assert_eq!(h.place_held(Hand::Main, (40, Y, 40), &GUEST), Some((block::OAK_PLANKS, true)));
    assert_eq!(pending(&h), 0, "a free placement makes no Built row");
    // Wood runs short: the same guest's paid placement makes the row (the control).
    rungs(&mut h, false);
    assert_eq!(h.place_held(Hand::Main, (41, Y, 40), &GUEST), Some((block::OAK_PLANKS, false)));
    let row = h.server.world.places.places[&key()].pending.get(&GUEST).cloned().expect("a paid placement makes its row");
    assert_eq!(row.seen.len(crate::places::standing::DeedKind::Built), 1, "and only the paid cell is seen");
    assert!(!row.seen.contains(crate::places::standing::DeedKind::Built, (40, Y, 40)), "the free cell is not");
    // The day mark reads the same: a free cell is no deed even if the guest authored it.
    let facts = crate::places::hooks::cell_facts(&h.server.world, (40, Y, 40)).expect("held");
    assert!(facts.kind.is_none(), "cell_facts reads the free bit: no deed kind");
    let facts = crate::places::hooks::cell_facts(&h.server.world, (41, Y, 40)).expect("held");
    assert!(facts.kind.is_some());
}

// ── Rubber ────────────────────────────────────────────────────────────

/// A free rubber log gives no Rubber tapped, nothing when its cooldown would have run out, nothing
/// broken, and nothing after a restart (the bit is saved in its chunk's own file, C4).
#[test]
fn a_free_rubber_log_gives_nothing_tapped_cooled_broken_or_after_a_restart() {
    let mut h = free_world();
    hold(&mut h, block::RUBBER_LOG, 3);
    assert_eq!(h.place_held(Hand::Main, SPOT, &FOUNDER), Some((block::RUBBER_LOG, true)));
    let rubber = |h: &TestHost| h.carrying(crate::crafting::CraftSlot::Material(crate::item::MaterialId::Rubber));
    // Tapped: refused, nothing changes, no cooldown entry, no Rubber.
    assert!(!h.tap_rubber_log(SPOT.0, SPOT.1, SPOT.2), "a free log cannot be tapped");
    assert_eq!(h.get_block(SPOT.0, SPOT.1, SPOT.2), block::RUBBER_LOG, "still the plain log");
    assert!(h.server.world.tapped_rubber_logs.is_empty(), "the cooldown index never holds a free cell");
    assert_eq!(rubber(&h), 0);
    // Cooled: the clock has nothing to restore or to stamp.
    let now = h.server.tick_counter + crate::rubber::TAP_COOLDOWN_TICKS + 1;
    assert!(crate::rubber::restore_expired_taps(&mut h.server.world, now).is_empty());
    assert!(!crate::rubber::apply_tap(&mut h.server.world, SPOT, now), "and still not tappable");
    assert!(is_free(&h, SPOT));
    // Saved and loaded again (C4: the bit is in the chunk's own file): still a free rubber log, still not
    // tappable, and it still gives nothing when it is broken.
    {
        let _root = crate::save::WorldsRootGuard::new("free-rubber-restart");
        h.server.try_save().expect("the world saves");
        let mut back = crate::server::GameServer::new(0, h.server.world_name.clone(), 42);
        back.initial_load().expect("the world loads");
        assert_eq!(back.world.get_block(SPOT.0, SPOT.1, SPOT.2), block::RUBBER_LOG);
        assert!(back.world.is_free_cell(SPOT.0, SPOT.1, SPOT.2), "still free after the restart");
        assert!(!crate::rubber::apply_tap(&mut back.world, SPOT, now), "and still not tappable");
        let y = crate::break_drops::break_yield(&back.world, &back.registry, block::RUBBER_LOG, SPOT, None, 0, &back.pop_keys(), true);
        assert!(y.drops.is_empty() && y.gem.is_none(), "and it breaks to nothing: {y:?}");
    }
    // Broken: nothing.
    assert!(h.break_held(SPOT).drops.is_empty());
    assert_eq!(rubber(&h), 0);
    // The control: a paid rubber log is tapped and gives its Rubber.
    rungs(&mut h, false);
    assert_eq!(h.place_held(Hand::Main, SPOT, &FOUNDER), Some((block::RUBBER_LOG, false)));
    assert!(h.tap_rubber_log(SPOT.0, SPOT.1, SPOT.2));
    assert_eq!(rubber(&h), 1);
}

// ── Lifetime ──────────────────────────────────────────────────────────

fn mark(w: &mut World, c: Cell, b: BlockId) {
    w.place_player_block_as_deciding(c.0, c.1, c.2, b, None, true);
    assert!(w.is_free_cell(c.0, c.1, c.2));
}

#[test]
fn the_free_bit_clears_on_any_air_or_fluid_write_and_survives_a_transformation_or_a_non_air_write() {
    let mut w = World::new();
    mark(&mut w, (1, 70, 1), block::OAK_LOG);
    w.set_block(1, 70, 1, block::RUBBER_LOG_TAPPED);
    assert!(w.is_free_cell(1, 70, 1), "a non-air write keeps it (a transformation changes the block in its cell)");
    w.set_block(1, 70, 1, block::AIR);
    assert!(!w.is_free_cell(1, 70, 1), "air clears it");
    assert!(w.free_cells.is_empty(), "and the emptied mask goes");
    mark(&mut w, (2, 70, 2), block::OAK_LOG);
    w.set_block(2, 70, 2, block::WATER);
    assert!(!w.is_free_cell(2, 70, 2), "a fluid clears it");
    mark(&mut w, (3, 70, 3), block::OAK_LOG);
    w.set_block(3, 70, 3, block::FIRE);
    assert!(!w.is_free_cell(3, 70, 3), "a flame clears it: the block it was written over is consumed");
}

/// Review of C3 — a free plank set alight loses its bit at once, whether a hand strike lights it or the
/// fire spreads to it (both write `FIRE` through `World::set_block`): the flame is no free block, and
/// burnout leaves air.
#[test]
fn a_free_plank_set_alight_loses_its_bit_at_once() {
    let mut h = free_world();
    hold(&mut h, block::OAK_PLANKS, 5);
    let beside = (SPOT.0 + 1, SPOT.1, SPOT.2);
    assert_eq!(h.place_held(Hand::Main, SPOT, &FOUNDER), Some((block::OAK_PLANKS, true)));
    // The neighbour has no recorded author, so the guest rule (T §7.5) never spares it from the spread.
    h.server.world.place_player_block_as_deciding(beside.0, beside.1, beside.2, block::OAK_PLANKS, None, true);
    assert!(is_free(&h, SPOT) && is_free(&h, beside));
    let mut fire = crate::fire::FireSystem::new();
    // A person of the place strikes the first plank (a block of the place is spared from anyone else).
    assert!(fire.ignite(&mut h.server.world, SPOT.0, SPOT.1, SPOT.2, 0, Some(&FOUNDER)));
    assert_eq!(h.get_block(SPOT.0, SPOT.1, SPOT.2), block::FIRE);
    assert!(!is_free(&h, SPOT), "the flame holds no free bit");
    assert!(is_free(&h, beside), "its neighbour is untouched until the fire reaches it");
    // Spread: the fire's own events reach the neighbour, which is then a flame with no bit either.
    for t in 1..400u64 {
        fire.tick(&mut h.server.world, t, false, true);
        if h.get_block(beside.0, beside.1, beside.2) == block::FIRE {
            break;
        }
    }
    assert_eq!(h.get_block(beside.0, beside.1, beside.2), block::FIRE, "the fire spread to the plank beside it");
    assert!(!is_free(&h, beside), "and it lost its bit as it caught");
}

#[test]
fn an_operator_write_clears_the_free_bit_on_every_cell_it_writes() {
    let mut w = World::new();
    mark(&mut w, (1, 70, 1), block::OAK_LOG);
    let mut changed = Vec::new();
    assert!(crate::worldedit::write_cell(&mut w, [1, 70, 1], block::STONE, &mut changed));
    assert_eq!(w.get_block(1, 70, 1), block::STONE);
    assert!(!w.is_free_cell(1, 70, 1), "a non-air operator write clears it too");
}

#[test]
fn the_free_mask_goes_where_its_chunk_goes_and_stays_where_it_is_only_evicted() {
    let mut w = World::new();
    for (i, c) in [(1, 70, 1), (40, 70, 1), (1, 70, 40), (300, 70, 300)].into_iter().enumerate() {
        mark(&mut w, c, block::OAK_LOG);
        assert_eq!(w.free_cells.len(), i + 1);
    }
    // Eviction and restore leave it alone.
    let (cx, cz) = (0, 0);
    assert!(w.evict_column(cx, cz), "the placed log makes the column persist-worthy");
    assert!(w.free_cells.contains_key(&(0, 4, 0)), "an evicted chunk still counts as held");
    assert!(w.is_free_cell(1, 70, 1));
    assert!(w.restore_column(cx, cz));
    assert!(w.is_free_cell(1, 70, 1), "restored");
    // Dropped wherever a chunk is dropped without a save.
    w.remove_chunk(0, 4, 0);
    assert!(!w.free_cells.contains_key(&(0, 4, 0)), "remove_chunk");
    w.discard_column(2, 0);
    assert!(!w.free_cells.contains_key(&(2, 4, 0)), "discard_column");
    w.discard_column(0, 2);
    assert!(!w.free_cells.contains_key(&(0, 4, 2)));
    w.clear();
    assert!(w.free_cells.is_empty(), "clear");

    // `remove_chunk` drops a mask only when it removes a LIVE chunk: beside an evicted chunk (still
    // held) the mask is kept, and restoring the column brings the bit back (review of C3).
    let mut w = World::new();
    mark(&mut w, (1, 70, 1), block::OAK_LOG);
    assert!(w.evict_column(0, 0));
    w.remove_chunk(0, 4, 0);
    assert!(w.free_cells.contains_key(&(0, 4, 0)), "an evicted chunk's mask survives a remove_chunk of its section");
    assert!(w.restore_column(0, 0));
    assert!(w.is_free_cell(1, 70, 1), "so the bit is still there once the column is back");

    // `retain_sections` keeps the masks of the sections it keeps, live or evicted, and drops the rest.
    let mut w = World::new();
    for c in [(1, 70, 1), (33, 70, 1), (1, 70, 33)] {
        mark(&mut w, c, block::OAK_LOG);
    }
    assert!(w.evict_column(2, 0), "one of them is evicted");
    assert_eq!(w.free_cells.len(), 3);
    w.retain_sections(|k| *k == (0, 4, 0) || *k == (2, 4, 0));
    assert_eq!(w.free_cells.keys().copied().collect::<Vec<_>>(), vec![(0, 4, 0), (2, 4, 0)], "a mask goes with a section the manifest does not bind");
}

// ── A blast ───────────────────────────────────────────────────────────

#[test]
fn a_blast_destroys_a_free_block_and_drops_nothing() {
    let mut h = free_world();
    hold(&mut h, block::OAK_PLANKS, 4);
    let at = (SPOT.0, SPOT.1 + 1, SPOT.2);
    assert_eq!(h.place_held(Hand::Main, at, &FOUNDER), Some((block::OAK_PLANKS, true)));
    // The keg is in the blast's own place; the free planks are near it.
    let keg = (SPOT.0 + 1, SPOT.1 + 1, SPOT.2);
    let outcome = crate::explosion::resolve_blast(&mut h.server.world, keg, 3.0, crate::explosion::KEG_BLAST_POWER, Some(&FOUNDER));
    assert!(outcome.destroyed.iter().any(|(c, _)| *c == at), "the planks were in the blast");
    assert_eq!(h.get_block(at.0, at.1, at.2), block::AIR);
    assert!(!is_free(&h, at), "the bit went with the block (read before it was written, a blast has no yield)");
    assert!(outcome.spilled.is_empty(), "nothing spilled: blasts demolish");
    assert_eq!(held(&h), 4);
}
