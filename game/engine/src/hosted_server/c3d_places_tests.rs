//! Tier 3 S1 step 3 — the Hearth for a Strict seat, on a REAL `RemoteClient` joined to a Strict
//! `HostedServer` (the `c3d_client_edit_tests` rig). A refused Hearth is a typed edit that
//! `serve_strict_edit` refuses through `validate_block_edit`: a stale-world refusal and one
//! whole-window correction, with neither a block nor a Place left behind. The same authority
//! function as the Mirror half (`test_integration/places_joined.rs`) decides.
use super::c3d_client_edit_tests::{joined, Joined, CELLS};
use crate::action_identity::ActionFate;
use crate::authorship::AuthorKey;
use crate::block::{AIR, HEARTH};
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::item::{Item, ItemStack};
use crate::places::state::PlaceKey;

pub(super) fn fate(j: &Joined, action: crate::action_identity::ActionHeader) -> Option<ActionFate> {
    j.sp().action_results.as_ref().expect("a joined result history").peek(action).map(|r| r.fate)
}

fn key_of(cell: [i32; 3]) -> PlaceKey {
    PlaceKey::new(cell[0].div_euclid(16), cell[2].div_euclid(16))
}

/// A Strict joiner (a guest unless `verified`) holding a Hearth and a pickaxe, in a Survival world with a pace.
pub(super) fn strict(tag: &str, verified: Option<[u8; 32]>) -> Joined {
    let pick = Tool::new(ToolType::Pickaxe, ToolMaterial::Stone);
    let mut j = joined(
        tag,
        &[(0, ItemStack::new_block(HEARTH, 2)), (1, ItemStack { item: Item::Tool(pick), count: 1 })],
        true,
    );
    j.hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    j.hs.server.world.pace = 2;
    j.hs.server.players[j.i].verified_pubkey = verified;
    j
}

#[test]
fn a_strict_keyless_joiners_hearth_is_refused_corrected_and_founds_nothing() {
    let cell = CELLS[0];
    let mut j = strict("keyless", None);
    j.place(cell, 0);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Refused), "a keyless founding is refused");
    assert_eq!((j.sp().strict_refusals.stale_world, j.sp().strict_refusals.other), (1, 0), "a stale-world refusal, not a rule one");
    j.assert_honest("a keyless Hearth");
    assert_eq!(j.hs.server.world.get_block(cell[0], cell[1], cell[2]), AIR, "no block on the server");
    assert_eq!(j.world.get_block(cell[0], cell[1], cell[2]), AIR, "the client's guess is undone");
    assert!(j.hs.server.world.places.places.is_empty(), "and no Place");
    assert_eq!(j.held(&Item::Block(HEARTH)), 2, "nothing was taken");
}

#[test]
fn a_strict_verified_joiner_founds_a_place_and_a_guest_cannot_break_it() {
    let cell = CELLS[0];
    let secret = [0x51; 32];
    let pk = nostr::Keys::new(nostr::SecretKey::from_slice(&secret).unwrap()).public_key().to_bytes();
    let mut j = strict("founds", Some(pk));
    j.place(cell, 0);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Accepted));
    j.assert_honest("a verified founding");
    let p = &j.hs.server.world.places.places[&key_of(cell)];
    assert_eq!(p.founder, Some(AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(&pk))));
    assert_eq!(p.hearth, Some((cell[0], cell[1], cell[2])));
    // The same seat, as the founder, may break it; first swap its key for a stranger's: now a guest.
    j.hs.server.players[j.i].verified_pubkey = Some([0x52; 32]);
    j.harvest(cell, 1);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Refused), "a guest's break is refused");
    assert_eq!((j.sp().strict_refusals.stale_world, j.sp().strict_refusals.other), (1, 0), "a stale-world refusal, not a rule one");
    j.assert_honest("a refused break");
    assert_eq!(j.hs.server.world.get_block(cell[0], cell[1], cell[2]), HEARTH, "the Hearth stands on the server");
    assert_eq!(j.world.get_block(cell[0], cell[1], cell[2]), HEARTH, "and the client's guess is put back");
    assert!(!j.hs.server.world.places.places[&key_of(cell)].removed());
    // Back as the founder: the break goes through and takes the Place with it.
    j.hs.server.players[j.i].verified_pubkey = Some(pk);
    j.harvest(cell, 1);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Accepted), "the founder may");
    j.assert_honest("the founder's break");
    assert_eq!(j.hs.server.world.get_block(cell[0], cell[1], cell[2]), AIR);
    assert!(j.hs.server.world.places.places[&key_of(cell)].removed());
}

/// Review fix (a): a lending host switched to Creative reaches a Strict joiner through the Hearth
/// gate's mode (`hearth_creative`, the host-written flag), and Strict's classifier gets the same
/// one: the placement takes the existing Creative refusal, a rule refusal with no item taken, even
/// though the server's own `play_mode` still says Survival.
#[test]
fn a_creative_lending_hosts_strict_joiner_placing_a_hearth_takes_the_creative_refusal_and_no_item() {
    let cell = CELLS[0];
    let secret = [0x53; 32];
    let pk = nostr::Keys::new(nostr::SecretKey::from_slice(&secret).unwrap()).public_key().to_bytes();
    let mut j = strict("lent-creative", Some(pk));
    // The mode a lending host's Hearth gate reads: the host-written flag, not the server's own mode.
    j.hs.host_world = super::HostWorld::Lent;
    j.hs.server.lent = true;
    j.hs.server.world.places.creative = true;
    assert!(!j.hs.server.play_mode.is_creative(), "the server's own mode is still Survival");
    j.place(cell, 0);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Refused), "the Creative class is refused");
    assert_eq!((j.sp().strict_refusals.stale_world, j.sp().strict_refusals.other), (0, 1), "a rule refusal");
    j.assert_honest("a Creative lent Hearth");
    assert_eq!(j.hs.server.world.get_block(cell[0], cell[1], cell[2]), AIR, "no block on the server");
    assert!(j.hs.server.world.places.places.is_empty(), "and no Place");
    assert_eq!(j.held(&Item::Block(HEARTH)), 2, "no item taken");
}

/// Review fix (b): fire over a Hearth is `Protected` and counts as a stale-world refusal (T §7.5);
/// the other `Protected` refusals are untouched (they match only that case). Tier 3 S3 (review of C2):
/// the same for both Works blocks, which are keyed by their cell as the Hearth is.
#[test]
fn a_strict_fire_over_a_hearth_or_a_mill_is_a_stale_world_refusal() {
    for keyed in [HEARTH, crate::block::SAWMILL, crate::block::STONE_MILL, crate::block::BLOOMERY] {
        let cell = CELLS[0];
        let mut j = strict("fire", None);
        // The block stands on the server only: the client's copy is stale (it sees open air), so its
        // typed fire edit is honest and the server's current cell decides.
        j.hs.server.world.set_block(cell[0], cell[1], cell[2], keyed);
        j.inv.set_slot(2, Some(ItemStack::new_block(crate::block::FIRE, 1)));
        j.hs.server.players[j.i].inventory.set_slot(2, Some(ItemStack::new_block(crate::block::FIRE, 1)));
        j.place(cell, 2);
        let action = j.newest_header();
        j.hs.tick();
        assert_eq!(fate(&j, action), Some(ActionFate::Refused), "fire over block {keyed} is refused");
        assert_eq!((j.sp().strict_refusals.stale_world, j.sp().strict_refusals.other), (1, 0), "block {keyed}: as a stale-world refusal");
        j.assert_honest("fire over a keyed block");
        assert_eq!(j.hs.server.world.get_block(cell[0], cell[1], cell[2]), keyed, "the block stands");
    }
}

/// Tier 3 S3 (T §5.3) — a Strict joiner's typed Stone Mill placement is judged by the same
/// `validate_block_edit` the Mirror half asks: over placed stone it is a refused, corrected,
/// stale-world edit (the client preflights from the placed bits it holds, so a refusal is the server's
/// world differing) and nothing lands; over natural stone it lands with its device and a fresh record.
#[test]
fn a_strict_stone_mill_needs_natural_stone_under_it() {
    for natural in [false, true] {
        let cell = CELLS[1];
        let mut j = strict(if natural { "mill-natural" } else { "mill-placed" }, None);
        let mill = ItemStack::new_block(crate::block::STONE_MILL, 2);
        j.inv.set_slot(2, Some(mill.clone()));
        j.hs.server.players[j.i].inventory.set_slot(2, Some(mill));
        if !natural {
            // The floor was set natural; a player placed this one.
            j.hs.server.world.set_placed(cell[0], cell[1] - 1, cell[2], true);
        }
        // The client's own world holds the floor as stone (it knows nothing of who placed it).
        j.world.set_block(cell[0], cell[1] - 1, cell[2], crate::block::STONE);
        j.place(cell, 2);
        let action = j.newest_header();
        j.hs.tick();
        let at = (cell[0], cell[1], cell[2]);
        if natural {
            assert_eq!(fate(&j, action), Some(ActionFate::Accepted), "natural stone");
            for _ in 0..10 { j.pump(); }
            assert!(j.rc.refused_stone_mills.is_empty(), "an accepted placement names nothing");
            assert_eq!(j.hs.server.world.get_block(at.0, at.1, at.2), crate::block::STONE_MILL);
            assert_eq!(j.hs.server.world.places.machines.get(&at), Some(&crate::places::works::fresh(crate::places::works::STONE_MILL_KIND)));
            assert_eq!(j.hs.server.world.power_device_at(at).map(|d| d.kind), Some(crate::power::PowerDeviceKind::StoneMill));
        } else {
            assert_eq!(fate(&j, action), Some(ActionFate::Refused), "placed stone");
            assert_eq!((j.sp().strict_refusals.stale_world, j.sp().strict_refusals.other), (1, 0));
            for _ in 0..10 { j.pump(); }
            assert_eq!(j.rc.refused_stone_mills, vec![cell], "the refused placement is named by its journaled edit, so the client says why");
            // The client sees stone below the target (it cannot know the stone was placed): no stone reason
            // is displayed; the generic refusal path answers.
            assert_eq!(displayed_toast(&mut j), None, "the stone line is not shown over a stone the client sees");
            assert_eq!(j.hs.server.world.get_block(at.0, at.1, at.2), AIR, "nothing landed");
            assert!(j.hs.server.world.places.machines.is_empty());
        }
        j.assert_honest("a Stone Mill placement");
    }
}

/// What the game loop would now show for the refused Stone Mill placements the client has drained: the
/// toast `release_retired_requests` sets, through the one function it calls, from the client's own world.
fn displayed_toast(j: &mut Joined) -> Option<String> {
    let mut toast = None;
    crate::hearth_game::show_refused_stone_mills_from(Some(&mut j.rc), &mut toast, &j.world);
    assert!(j.rc.refused_stone_mills.is_empty(), "the one function drains the receipts");
    toast.map(|(text, _)| text)
}

/// [D] (S3, review of C2, 2026-11-18): the natural-stone line is shown only when the client's OWN view of
/// the cell below the target is not a stone the mill could stand on; otherwise no reason (the generic
/// refusal path). So a refusal by a foreign Plot over natural stone shows no stone line, and a refusal with
/// no stone below shows it.
#[test]
fn a_strict_stone_mill_refusal_says_natural_stone_only_when_the_client_sees_no_stone_below() {
    let cell = CELLS[1];
    let new_mill = |j: &mut Joined| {
        let mill = ItemStack::new_block(crate::block::STONE_MILL, 2);
        j.inv.set_slot(2, Some(mill.clone()));
        j.hs.server.players[j.i].inventory.set_slot(2, Some(mill));
    };
    // No stone below, on the client's view and the server's: refused, and the line is displayed.
    let mut j = strict("mill-toast-dirt", None);
    new_mill(&mut j);
    j.hs.server.world.set_block(cell[0], cell[1] - 1, cell[2], crate::block::DIRT);
    j.world.set_block(cell[0], cell[1] - 1, cell[2], crate::block::DIRT);
    j.place(cell, 2);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Refused), "no stone below");
    for _ in 0..10 { j.pump(); }
    assert_eq!(displayed_toast(&mut j).as_deref(), Some(crate::places::works::TOAST_NEEDS_NATURAL_STONE), "the line is displayed");
    // Natural stone below, but the cell lies in a Plot that is not the joiner's: refused for that reason, and
    // the client (which sees stone) displays no stone line.
    let mut j = strict("mill-toast-plot", None);
    new_mill(&mut j);
    j.hs.server.world.plots.push(crate::plot::PlotData::from_marker(crate::plot::PlotOwner::Npub("npub1other".into()), cell[0], cell[1], cell[2]));
    j.world.set_block(cell[0], cell[1] - 1, cell[2], crate::block::STONE); // the client sees the stone floor
    j.place(cell, 2);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Refused), "a foreign Plot refuses it");
    for _ in 0..10 { j.pump(); }
    assert_eq!(j.hs.server.world.get_block(cell[0], cell[1], cell[2]), AIR, "nothing landed");
    assert_eq!(displayed_toast(&mut j), None, "no stone line for a Plot refusal");
}

/// Tier 3 S2 (T §7.5) — a Strict joiner's typed `FIRE` edit over planks a player built in a place is
/// `Protected`, a stale-world refusal, for a guest and for the place's own founder alike (the same
/// `validate_block_edit` check the Mirror half asks), and the planks stand.
#[test]
fn a_strict_joiners_fire_edit_over_authored_planks_is_refused_and_undone() {
    let cell = CELLS[0];
    let pk = nostr::Keys::new(nostr::SecretKey::from_slice(&[0x61; 32]).unwrap()).public_key().to_bytes();
    for (who, founder) in [("a guest", false), ("the founder", true)] {
        let mut j = strict("fire-planks", Some(if founder { pk } else { [0x62; 32] }));
        let planks = crate::block::OAK_PLANKS;
        let place = crate::test_integration::places::FOUNDER;
        crate::test_integration::places::place_hearth(&mut j.hs.server.world, (30, 80, 30), &place).expect("a Place");
        j.hs.server.world.place_player_block_as(cell[0], cell[1], cell[2], planks, Some(&place));
        if founder {
            let me = AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(&pk));
            let p = j.hs.server.world.places.places.get_mut(&key_of([30, 80, 30])).expect("the Place");
            p.founder = Some(me.clone());
            p.members.insert(me, crate::places::state::Member { joined_seq: 1, joined_lived_day: 1, last_name: String::new() });
        }
        j.inv.set_slot(2, Some(ItemStack::new_block(crate::block::FIRE, 1)));
        j.hs.server.players[j.i].inventory.set_slot(2, Some(ItemStack::new_block(crate::block::FIRE, 1)));
        j.place(cell, 2);
        let action = j.newest_header();
        j.hs.tick();
        assert_eq!(fate(&j, action), Some(ActionFate::Refused), "{who}: fire over authored planks is refused");
        assert_eq!((j.sp().strict_refusals.stale_world, j.sp().strict_refusals.other), (1, 0), "{who}: as a stale-world refusal");
        j.assert_honest("fire over authored planks");
        assert_eq!(j.hs.server.world.get_block(cell[0], cell[1], cell[2]), planks, "{who}: the planks stand");
        assert_eq!(j.hs.server.fire.active(), 0, "{who}: nothing is lit");
    }
}

fn refusal(j: &Joined, cell: [i32; 3]) -> Option<&'static str> {
    crate::places_client::hearth_placement_refusal(j.rc.is_keyless(), j.hs.server.world.pace, j.rc.remote_places(), cell[0], cell[2])
}

/// A Place in the server's table (its Hearth block standing), for the client to be told of.
fn put_place(j: &mut Joined, key: PlaceKey, kind: crate::places::state::PlaceKind, incarnation: u32, hearth: Option<[i32; 3]>) {
    let mut p = crate::places::state::Place::new(key, kind, incarnation);
    p.hearth = hearth.map(|c| (c[0], c[1], c[2]));
    if let Some(c) = hearth {
        j.hs.server.world.set_block(c[0], c[1], c[2], HEARTH);
    }
    j.hs.server.world.places.places.insert(key, p);
}

/// T §3.1, Strict half of the keyless client rule: a keyless Strict joiner's client does not place
/// a Hearth outside every live Place it was told of (so no typed edit is reserved and nothing is
/// taken), and inside a village Place it was told of it places as anyone does: accepted, an item
/// taken, the Hearth the village's.
#[test]
fn a_strict_keyless_joiner_sets_a_villages_hearth_and_its_client_holds_back_outside_one() {
    use crate::places::hearth::TOAST_SIGN_IN;
    use crate::places::state::PlaceKind;
    let cell = CELLS[0];
    let mut j = strict("keyless-village", None);
    assert!(j.rc.is_keyless());
    for _ in 0..30 { j.pump(); }
    assert_eq!(refusal(&j, cell), Some(TOAST_SIGN_IN), "outside every live Place it was told of: the client places nothing");
    assert_eq!(j.held(&Item::Block(HEARTH)), 2, "and takes nothing");
    let key = key_of(cell);
    put_place(&mut j, key, PlaceKind::Village, 1, None);
    for _ in 0..30 { j.pump(); }
    assert_eq!(refusal(&j, cell), None, "told of the village with no hearth: places as anyone does");
    j.place(cell, 0);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Accepted), "a village's hearth needs no key");
    j.assert_honest("a keyless village hearth");
    assert_eq!(j.hs.server.world.get_block(cell[0], cell[1], cell[2]), HEARTH);
    assert_eq!(j.hs.server.world.places.places[&key].hearth, Some((cell[0], cell[1], cell[2])));
    assert_eq!(j.held(&Item::Block(HEARTH)), 1, "one taken");
}

/// T §3.1, the client's prediction of the placement order, Strict half: inside another's Hearth
/// Place, inside a village that has a hearth, and overlapping a known Place, a keyed Strict
/// joiner's client places nothing (no typed edit reserved, no item taken, no block); a keyed one
/// on open land founds.
#[test]
fn a_strict_joiners_client_predicts_a_claimed_land_before_it_takes_or_sends_anything() {
    use crate::places::hearth::{TOAST_CLAIMED, TOAST_HAS_HEARTH};
    use crate::places::state::PlaceKind;
    let pk = nostr::Keys::new(nostr::SecretKey::from_slice(&[0x54; 32]).unwrap()).public_key().to_bytes();
    let (cell, beside) = (CELLS[0], CELLS[2]);
    let mut j = strict("predict", Some(pk));
    let key = key_of(cell);
    let quiet = |j: &Joined, c: [i32; 3]| {
        assert_eq!(j.held(&Item::Block(HEARTH)), 2, "nothing taken");
        assert_eq!(j.rc.action_journal.as_ref().map(|a| a.len()), Some(0), "no typed edit reserved");
        assert_eq!(j.world.get_block(c[0], c[1], c[2]), AIR, "no block predicted");
    };

    // Inside another's Hearth-founded Place.
    put_place(&mut j, key, crate::places::state::PlaceKind::Hearth, 1, Some(cell));
    for _ in 0..30 { j.pump(); }
    assert_eq!(refusal(&j, beside), Some(TOAST_CLAIMED));
    quiet(&j, beside);

    // Inside a village that has a hearth.
    j.hs.server.world.places.places.remove(&key);
    put_place(&mut j, key, PlaceKind::Village, 2, Some(cell));
    for _ in 0..30 { j.pump(); }
    assert_eq!(refusal(&j, beside), Some(TOAST_HAS_HEARTH));
    quiet(&j, beside);

    // Overlapping a known Place, outside it: its key is five columns west of this column and the
    // joiner holds a column of its footprint.
    j.hs.server.world.places.places.remove(&key);
    j.hs.server.world.set_block(cell[0], cell[1], cell[2], AIR);
    let west = PlaceKey::new(key.cx - 5, key.cz);
    j.hs.hold_column_for_test(j.i, (key.cx - 1, key.cz));
    put_place(&mut j, west, PlaceKind::Hearth, 3, Some([west.cx * 16 + 8, cell[1], west.cz * 16 + 8]));
    for _ in 0..30 { j.pump(); }
    assert!(j.rc.remote_places().live_at_column(key.cx, key.cz).is_none(), "its own column is open");
    assert_eq!(refusal(&j, cell), Some(TOAST_CLAIMED));
    quiet(&j, cell);

    // Open land, keyed: it places, and the authority founds the Place for it.
    j.hs.server.world.places.places.remove(&west);
    j.hs.server.world.set_block(west.cx * 16 + 8, cell[1], west.cz * 16 + 8, AIR);
    for _ in 0..30 { j.pump(); }
    // (This rig's client carries no auth event, so it reads as keyless; the keyed answer is asked of the
    // same function with the flag the way a signed-in client would hold it, and the server holds `pk`.)
    let (pace, places) = (j.hs.server.world.pace, j.rc.remote_places());
    assert_eq!(crate::places_client::hearth_placement_refusal(false, pace, places, cell[0], cell[2]), None);
    j.place(cell, 0);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Accepted), "a keyed founding on open land");
    j.assert_honest("a keyed founding");
    assert_eq!(j.held(&Item::Block(HEARTH)), 1, "one taken");
    let p = &j.hs.server.world.places.places[&key];
    assert_eq!((p.kind, p.hearth), (PlaceKind::Hearth, Some((cell[0], cell[1], cell[2]))));
    assert!(p.founder.is_some());
}

/// T §3.1, Strict: a refused break of a Hearth reaches the client as its action's `Refused` receipt
/// and the journaled edit, which names the cell (the line is then picked from what it knows of the
/// place). A break that goes through, and a refused placement, name no cell.
#[test]
fn a_strict_joiners_refused_hearth_break_is_named_by_its_receipt_and_a_good_break_is_not() {
    let cell = CELLS[0];
    let pk = nostr::Keys::new(nostr::SecretKey::from_slice(&[0x55; 32]).unwrap()).public_key().to_bytes();
    let mut j = strict("break-receipt", Some(pk));
    j.place(cell, 0);
    j.hs.tick();
    for _ in 0..10 { j.pump(); }
    assert!(j.rc.refused_hearth_breaks.is_empty(), "an accepted placement names nothing");
    // As a stranger (a guest of the place) its break is refused.
    j.hs.server.players[j.i].verified_pubkey = Some([0x56; 32]);
    j.harvest(cell, 1);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Refused));
    for _ in 0..10 { j.pump(); }
    assert_eq!(j.rc.refused_hearth_breaks, vec![cell], "the refused break is named by the journaled edit");
    j.rc.refused_hearth_breaks.clear();
    // Back as the founder the break goes through and names nothing.
    j.hs.server.players[j.i].verified_pubkey = Some(pk);
    j.harvest(cell, 1);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Accepted));
    for _ in 0..10 { j.pump(); }
    assert!(j.rc.refused_hearth_breaks.is_empty());
}

// ── A slot's Hearth view belongs to one connection (T §11.2, "Lifetime") ────────────────────────
//
// `hearth_slots[i]` is reset at three places, and a connection must find none of the last
// occupant's view or numbering: when the slot is released, when a new connection takes the freed
// slot, and when its join handshake completes. A view left behind would answer the new occupant
// with the old one's body, and an old `highest` incarnation would make the new connection's first
// `Open` (incarnation 1) look stale and be ignored.

fn run_slot_ticks(hs: &mut crate::hosted_server::HostedServer, a: &mut crate::test_integration::push_joiner::Joiner, n: u32) {
    for _ in 0..n {
        a.ack();
        hs.tick();
        a.take_in();
    }
}

#[test]
fn a_released_slot_drops_its_hearth_view() {
    use crate::test_integration::places_joined::{cell_beside, founded_by_the_host, rig};
    let (_g, mut hs, mut a, slot) = rig("slot-release", true);
    let c = cell_beside(&hs, slot, 2, 0, 0);
    let cell = [c.0, c.1, c.2];
    founded_by_the_host(&mut hs, c);
    run_slot_ticks(&mut hs, &mut a, 25);
    // Two Opens: the second is incarnation 2, so the slot's highest is 2.
    a.rc.open_hearth(cell);
    run_slot_ticks(&mut hs, &mut a, 3);
    a.rc.open_hearth(cell);
    run_slot_ticks(&mut hs, &mut a, 3);
    assert_eq!(hs.hearth_slot_for_test(slot).open_view(), Some((cell, 2)), "the view is open");

    // The player leaves: the slot is released, and its view goes with the connection.
    let _ = hs.release_slot(slot, None);
    assert_eq!(hs.hearth_slot_for_test(slot).open_view(), None, "a released slot holds no Hearth view");
    assert!(hs.hearth_slots[slot].take_open(1), "and its numbering starts afresh: an Open of incarnation 1 is taken");
}

/// A freed slot taken by a new connection (`attach_remote_transport`) and then that connection's
/// join handshake each start the slot clean, whatever the slot held before: the state is put back
/// by hand (a view left open, a high incarnation) so that no other reset can be what clears it.
#[test]
fn a_slot_reused_by_a_new_connection_starts_with_no_hearth_view() {
    use crate::remote_client::{build_join_request_guest, RemoteClient};
    use crate::test_integration::places_joined::{cell_beside, founded_by_the_host, rig};
    let (_g, mut hs, mut a, slot) = rig("slot-reuse", true);
    let c = cell_beside(&hs, slot, 2, 0, 0);
    let cell = [c.0, c.1, c.2];
    founded_by_the_host(&mut hs, c);
    run_slot_ticks(&mut hs, &mut a, 25);
    a.rc.open_hearth(cell);
    run_slot_ticks(&mut hs, &mut a, 3);
    a.rc.open_hearth(cell);
    run_slot_ticks(&mut hs, &mut a, 3);
    assert_eq!(hs.hearth_slot_for_test(slot).open_view(), Some((cell, 2)), "the view is open");

    // The slot is free again, but nothing has reset its Hearth state yet.
    hs.disconnected[slot] = true;
    let client = hs.attach_test_remote();
    assert!(!hs.disconnected[slot], "the new connection took the freed slot");
    assert_eq!(hs.hearth_slot_for_test(slot).open_view(), None, "a reused slot holds none of the last occupant's view");
    assert!(hs.hearth_slots[slot].take_open(1), "and none of its numbering: the new connection's first Open is taken");

    // Then its join handshake: whatever the slot holds by then is cleared too.
    assert!(hs.hearth_slots[slot].take_open(9), "a stale incarnation is put back");
    let _rc = RemoteClient::from_transport(Box::new(client), build_join_request_guest("Newcomer", 0), None);
    hs.tick();
    assert!(hs.handshake_done[slot], "the join handshake completed");
    assert_eq!(hs.hearth_slot_for_test(slot).open_view(), None);
    assert!(hs.hearth_slots[slot].take_open(1), "the handshake starts the numbering afresh");
}

/// Tier 3 S2 (T §7.5, the guest rule), Strict half of `a_guest_joiner_cannot_break_a_members_block_in_a_place`:
/// a typed break of a block another player placed in a place is refused for a guest, a stale-world
/// refusal with one window correction and the client's guess undone; its own block, and a member's
/// break of any, go through.
#[test]
fn a_strict_guest_joiner_cannot_break_a_members_block_in_a_place() {
    let (theirs, mine) = (CELLS[0], CELLS[1]);
    let pk = nostr::Keys::new(nostr::SecretKey::from_slice(&[0x71; 32]).unwrap()).public_key().to_bytes();
    let me = AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(&pk));
    let mut j = strict("guest-rule", Some(pk));
    let founder = crate::test_integration::places::FOUNDER;
    crate::test_integration::places::place_hearth(&mut j.hs.server.world, (30, 80, 30), &founder).expect("a Place");
    for (cell, who) in [(theirs, &founder), (mine, &me)] {
        j.hs.server.world.place_player_block_as(cell[0], cell[1], cell[2], crate::block::STONE, Some(who));
        j.world.set_block(cell[0], cell[1], cell[2], crate::block::STONE);
    }

    j.harvest(theirs, 1);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Refused), "a guest's break of the founder's block is refused");
    assert_eq!((j.sp().strict_refusals.stale_world, j.sp().strict_refusals.other), (1, 0), "a stale-world refusal, not a rule one");
    j.assert_honest("a refused break");
    assert_eq!(j.hs.server.world.get_block(theirs[0], theirs[1], theirs[2]), crate::block::STONE, "the block stands on the server");
    assert_eq!(j.world.get_block(theirs[0], theirs[1], theirs[2]), crate::block::STONE, "and the client's guess is put back");
    assert_eq!(j.hs.server.world.author_at(theirs[0], theirs[1], theirs[2]), Some(&founder), "its author kept");

    j.harvest(mine, 1);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Accepted), "its own block is its to break");
    j.assert_honest("a guest's own block");
    assert_eq!(j.hs.server.world.get_block(mine[0], mine[1], mine[2]), AIR);

    // A member of the place may break the founder's block.
    j.hs.server.world.places.places.get_mut(&key_of([30, 80, 30])).unwrap().members.insert(
        me.clone(),
        crate::places::state::Member { joined_seq: 1, joined_lived_day: 1, last_name: String::new() },
    );
    j.harvest(theirs, 1);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Accepted), "a member may");
    j.assert_honest("a member's break");
    assert_eq!(j.hs.server.world.get_block(theirs[0], theirs[1], theirs[2]), AIR);
}

/// Tier 3 S3 (T §5, §7.5) — a Works block inside a place: a Strict guest's typed break is a refused,
/// stale-world edit (the client cannot know), and a member of three lived days may break it, which
/// takes its device and its record with it.
#[test]
fn a_strict_guest_cannot_break_a_mill_and_a_member_of_three_days_can() {
    let mill = CELLS[1];
    let at = (mill[0], mill[1], mill[2]);
    let pk = nostr::Keys::new(nostr::SecretKey::from_slice(&[0x73; 32]).unwrap()).public_key().to_bytes();
    let me = AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(&pk));
    let mut j = strict("mill-break", Some(pk));
    let founder = crate::test_integration::places::FOUNDER;
    for _ in 0..5 {
        let next = 1000 + j.hs.server.world.use_record.lived_day() + 1;
        j.hs.server.world.use_record.begin_day(next);
    }
    crate::test_integration::places::place_hearth(&mut j.hs.server.world, (30, 80, 30), &founder).expect("a Place");
    j.hs.server.world.set_block(at.0, at.1, at.2, crate::block::SAWMILL);
    j.hs.server.world.insert_power_device(at, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Sawmill, crate::meta::Facing::North));
    crate::places::works::follow_block(&mut j.hs.server.world, at, AIR, crate::block::SAWMILL);
    j.world.set_block(at.0, at.1, at.2, crate::block::SAWMILL);

    j.harvest(mill, 1);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Refused), "a guest's break of a mill is refused");
    j.assert_honest("a refused break of a mill");
    assert_eq!((j.sp().strict_refusals.stale_world, j.sp().strict_refusals.other), (1, 0), "a stale-world refusal");
    assert_eq!(j.hs.server.world.get_block(at.0, at.1, at.2), crate::block::SAWMILL);
    assert!(j.hs.server.world.places.machines.contains_key(&at) && j.hs.server.world.power_device_at(at).is_some());
    assert_eq!(j.world.get_block(at.0, at.1, at.2), crate::block::SAWMILL, "the client's guess is put back");

    let today = j.hs.server.world.use_record.lived_day();
    j.hs.server.world.places.places.get_mut(&key_of([30, 80, 30])).unwrap().members.insert(
        me,
        crate::places::state::Member { joined_seq: 1, joined_lived_day: today - 3, last_name: String::new() },
    );
    j.harvest(mill, 1);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Accepted), "a member of three lived days may");
    j.assert_honest("a member's break of a mill");
    assert_eq!(j.hs.server.world.get_block(at.0, at.1, at.2), AIR);
    assert!(j.hs.server.world.places.machines.is_empty() && j.hs.server.world.power_device_at(at).is_none());
}

/// A Strict guest and a founded place with the founder's Hearth, for the guest rule's tests: the
/// joiner is verified (`pk`), so a guest of the place until it is given a row.
pub(super) fn strict_guest(tag: &str) -> (Joined, AuthorKey, AuthorKey) {
    let pk = nostr::Keys::new(nostr::SecretKey::from_slice(&[0x72; 32]).unwrap()).public_key().to_bytes();
    let me = AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(&pk));
    let mut j = strict(tag, Some(pk));
    let founder = crate::test_integration::places::FOUNDER;
    crate::test_integration::places::place_hearth(&mut j.hs.server.world, (30, 80, 30), &founder).expect("a Place");
    (j, me, founder)
}

/// Review of B3 — an honest Strict guest who holds the break on a member's torch is refused every
/// tick (its client holds no author table, so it predicts the break and tries again each time the
/// block is put back). Each refusal used to queue a whole-window correction that counted towards the
/// rate bound, so the ninth in 100 ticks tore the session down (`FellBehind`). A refusal for a
/// protected block now sends the block undo as before, but its corrections are uncounted and at
/// most one goes per interval, the rest owed: after 200 ticks the guest is still connected, the
/// torch stands, its window is the server's and no correction was counted.
#[test]
fn a_strict_guest_holding_a_break_on_a_members_torch_stays_connected() {
    let theirs = CELLS[0];
    let (mut j, _me, founder) = strict_guest("guest-torch");
    j.hs.server.world.place_player_block_as(theirs[0], theirs[1], theirs[2], crate::block::TORCH, Some(&founder));
    j.world.set_block(theirs[0], theirs[1], theirs[2], crate::block::TORCH);
    for tick in 0..200 {
        j.harvest(theirs, 1);
        j.pump();
        assert!(
            matches!(j.rc.state, crate::remote_client::ConnectionState::Connected { .. }),
            "still connected at tick {tick}"
        );
    }
    // A quiet stretch: the correction the coalescing owed goes.
    for _ in 0..40 {
        j.pump();
    }
    j.assert_honest("200 ticks of refused breaks");
    assert_eq!(j.hs.server.world.get_block(theirs[0], theirs[1], theirs[2]), crate::block::TORCH, "the torch stands on the server");
    assert_eq!(j.world.get_block(theirs[0], theirs[1], theirs[2]), crate::block::TORCH, "and on the guest's screen");
    assert_eq!(j.hs.server.world.author_at(theirs[0], theirs[1], theirs[2]), Some(&founder), "its author kept");
    assert!(j.sp().strict_refusals.stale_world >= 150, "every attempt was refused: {:?}", j.sp().strict_refusals);
    assert_eq!(j.sp().strict_corrections.counted(), 0, "none of the corrections counted towards the rate bound");
    // The flood limit itself (second review of B3): corrections went, but at least one interval
    // apart. With the interval check taken out, one would go on every refusal. B4a review item 5:
    // compared against the specified 20 ticks, not the production constant.
    let sent = j.sp().strict_corrections.protection_sent_ticks().to_vec();
    assert!(sent.len() >= 5, "corrections did go, as the owed ones come due: {sent:?}");
    for pair in sent.windows(2) {
        assert!(
            pair[1] - pair[0] >= 20,
            "two protection corrections {} ticks apart: {sent:?}",
            pair[1] - pair[0]
        );
    }
}

/// Second review of B3 — a protection refusal's owed correction reaches the seat before any later
/// window-dependent action is served. A guest breaks a member's torch (the first correction goes),
/// tries again inside the interval (its client predicts the tool's wear; the correction is owed)
/// and then opens a chest: the open's digest holds the worn tool the server never wore, which used
/// to be a refusal and a teardown. B4a review item 5: the open waits for the owed correction
/// rather than sending it early (which let a client force replacements faster than the interval);
/// once it goes, the open's base predates it and the open is superseded like any action behind a
/// correction: the guest stays connected and both windows match.
#[test]
fn a_strict_guest_opening_a_chest_after_a_refused_retry_stays_connected() {
    let (torch, chest) = (CELLS[0], CELLS[1]);
    let (mut j, _me, founder) = strict_guest("guest-torch-chest");
    j.hs.server.world.place_player_block_as(torch[0], torch[1], torch[2], crate::block::TORCH, Some(&founder));
    j.world.set_block(torch[0], torch[1], torch[2], crate::block::TORCH);
    for world in [&mut j.hs.server.world, &mut j.world] {
        world.set_block(chest[0], chest[1], chest[2], crate::block::CHEST);
    }
    j.harvest(torch, 1);
    j.pump();
    j.pump();
    let first = j.sp().strict_corrections.protection_sent_ticks().len();
    assert_eq!(first, 1, "the first refusal's correction went at once");
    j.harvest(torch, 1);
    j.pump();
    assert_eq!(j.sp().strict_corrections.protection_sent_ticks().len(), 1, "the retry's correction is owed, not sent");
    assert_ne!(j.client_digest(), j.server_digest(), "the client predicted a wear the server did not make");
    j.ui.open_container_joined(&mut j.rc, chest, &j.inv, &j.armour, &j.offhand).expect("reserved and sent");
    let open = j.newest_header();
    j.pump();
    assert_eq!(j.sp().strict_corrections.protection_sent_ticks().len(), 1, "the open waits: nothing is sent early");
    assert_eq!(fate(&j, open), None, "the open is held, not judged");
    for _ in 0..25 {
        if fate(&j, open).is_some() { break; }
        j.pump();
    }
    assert_eq!(fate(&j, open), Some(ActionFate::Superseded), "superseded once the owed correction went");
    assert_eq!(j.sp().strict_corrections.protection_sent_ticks().len(), 2, "the owed correction went");
    assert!(
        matches!(j.rc.state, crate::remote_client::ConnectionState::Connected { .. }),
        "the open behind the correction tears nothing down"
    );
    j.assert_honest("a chest open after a refused retry");
    assert_eq!(j.hs.server.world.get_block(torch[0], torch[1], torch[2]), crate::block::TORCH, "the torch stands");
}

/// Review of B3 — a door whose halves have different authors (a member's Plan re-authored one half
/// of a guest's door): the guest may not break its own half, for that clears the member's, so the
/// whole break is refused and both halves stand; with both halves its own, it breaks both.
#[test]
fn a_strict_guest_cannot_break_its_door_half_to_clear_a_members() {
    let lower = CELLS[0];
    let upper = [lower[0], lower[1] + 1, lower[2]];
    let (mut j, me, founder) = strict_guest("guest-door");
    let bottom_meta = crate::meta::with_facing(0, crate::meta::Facing::North);
    let top_meta = crate::use_edits::door_top_meta(bottom_meta);
    for (cell, who, meta) in [(lower, &me, bottom_meta), (upper, &founder, top_meta)] {
        j.hs.server.world.place_player_block_as(cell[0], cell[1], cell[2], crate::block::OAK_DOOR, Some(who));
        j.hs.server.world.set_meta((cell[0], cell[1], cell[2]), meta);
        j.world.set_block(cell[0], cell[1], cell[2], crate::block::OAK_DOOR);
        j.world.set_meta((cell[0], cell[1], cell[2]), meta);
    }
    j.harvest(lower, 1);
    let action = j.newest_header();
    j.pump();
    assert_eq!(fate(&j, action), Some(ActionFate::Refused), "the break of its own half is refused");
    assert_eq!(j.sp().strict_refusals.stale_world, 1, "a stale-world refusal: its client holds no author table");
    j.assert_honest("a refused door break");
    for (cell, who) in [(lower, &me), (upper, &founder)] {
        assert_eq!(j.hs.server.world.get_block(cell[0], cell[1], cell[2]), crate::block::OAK_DOOR, "{cell:?} stands");
        assert_eq!(j.hs.server.world.author_at(cell[0], cell[1], cell[2]), Some(who), "with its author");
        assert_eq!(j.world.get_block(cell[0], cell[1], cell[2]), crate::block::OAK_DOOR, "and on the guest's screen");
    }

    // The control: with the upper half its own as well, the break clears both.
    j.hs.server.world.place_player_block_as(upper[0], upper[1], upper[2], crate::block::OAK_DOOR, Some(&me));
    j.hs.server.world.set_meta((upper[0], upper[1], upper[2]), top_meta);
    j.harvest(lower, 1);
    let action = j.newest_header();
    j.pump();
    assert_eq!(fate(&j, action), Some(ActionFate::Accepted), "a door that is all its own is its to break");
    for cell in [lower, upper] {
        assert_eq!(j.hs.server.world.get_block(cell[0], cell[1], cell[2]), AIR, "{cell:?} is cleared");
    }
}

/// Tier 3 S2 (T §7.2) — a Strict member tearing down a guest's door: a typed mined break of one half,
/// the other half derived by `clear_door_pair`; both halves are kept for the guest, so the pair counts as
/// two blocks. (The Mirror and local halves: `test_integration/places_deeds.rs` and the GPU harness.)
#[test]
fn a_member_tearing_down_a_guests_door_keeps_both_halves_counting_strict() {
    let lower = CELLS[0];
    let upper = [lower[0], lower[1] + 1, lower[2]];
    let (mut j, me, _founder) = strict_guest("deed-door-strict");
    let other = AuthorKey::Npub("npub1someoneelse".into());
    j.hs.server.world.places.places.get_mut(&key_of([30, 80, 30])).unwrap().members.insert(
        me,
        crate::places::state::Member { joined_seq: 1, joined_lived_day: 1, last_name: String::new() },
    );
    let bottom_meta = crate::meta::with_facing(0, crate::meta::Facing::North);
    let top_meta = crate::use_edits::door_top_meta(bottom_meta);
    for (cell, meta) in [(lower, bottom_meta), (upper, top_meta)] {
        j.hs.server.world.place_player_block_as(cell[0], cell[1], cell[2], crate::block::OAK_DOOR, Some(&other));
        crate::places::standing::note_author(&mut j.hs.server.world, (cell[0], cell[1], cell[2]), &other, "Pia", false);
        j.hs.server.world.set_meta((cell[0], cell[1], cell[2]), meta);
        j.world.set_block(cell[0], cell[1], cell[2], crate::block::OAK_DOOR);
        j.world.set_meta((cell[0], cell[1], cell[2]), meta);
    }
    j.harvest(lower, 1);
    let action = j.newest_header();
    j.pump();
    assert_eq!(fate(&j, action), Some(ActionFate::Accepted), "a member may");
    j.assert_honest("a member's door break");
    for cell in [lower, upper] {
        assert_eq!(j.hs.server.world.get_block(cell[0], cell[1], cell[2]), AIR, "{cell:?} is cleared");
    }
    let row = &j.hs.server.world.places.places[&key_of([30, 80, 30])].pending[&other];
    for cell in [lower, upper] {
        let c = (cell[0], cell[1], cell[2]);
        assert!(row.seen.is_kept(crate::places::standing::DeedKind::Built, c), "{c:?} is kept for the guest");
    }
}

/// Second review of B3 (advisor round) — the same owed correction, then an honest break of the guest's own
/// block: its digest holds the wear the retry predicted and the server never made. It stays connected and
/// honest, no correction is counted towards the rate bound, and the windows agree in the end.
#[test]
fn a_strict_guest_breaking_its_own_block_after_a_refused_retry_stays_connected() {
    let (torch, mine) = (CELLS[0], CELLS[1]);
    let (mut j, me, founder) = strict_guest("guest-torch-own");
    j.hs.server.world.place_player_block_as(torch[0], torch[1], torch[2], crate::block::TORCH, Some(&founder));
    j.world.set_block(torch[0], torch[1], torch[2], crate::block::TORCH);
    for world in [&mut j.hs.server.world, &mut j.world] {
        world.set_block(mine[0], mine[1], mine[2], crate::block::STONE);
    }
    j.hs.server.world.place_player_block_as(mine[0], mine[1], mine[2], crate::block::STONE, Some(&me));
    j.harvest(torch, 1);
    j.pump();
    j.pump();
    j.harvest(torch, 1);
    j.pump();
    assert_ne!(j.client_digest(), j.server_digest(), "the client predicted a wear the server did not make");
    j.harvest(mine, 1);
    let action = j.newest_header();
    j.pump();
    assert!(matches!(j.rc.state, crate::remote_client::ConnectionState::Connected { .. }), "still connected");
    assert!(
        matches!(fate(&j, action), Some(ActionFate::Accepted | ActionFate::Superseded)),
        "an honest break is served or superseded, never refused: {:?}",
        fate(&j, action)
    );
    // The correction the retry owed goes once its interval is over (edits are no reason to send it early),
    // and the guest's window is the server's again.
    for _ in 0..40 {
        j.pump();
    }
    j.assert_honest("an own-block break after a refused retry");
    assert_eq!(j.sp().strict_corrections.counted(), 0, "no correction counted towards the rate bound");
}

/// Tier 3 S2 (T §7.2) — a Strict guest's typed door placement (`DoorPlace`): both halves go through the
/// shared world half, so both are authored and seen; the pair counts as two blocks.
#[test]
fn a_strict_guests_door_placement_authors_and_sees_both_halves() {
    let pk = nostr::Keys::new(nostr::SecretKey::from_slice(&[0x73; 32]).unwrap()).public_key().to_bytes();
    let me = AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(&pk));
    let mut j = super::c3d_client_edit_tests::joined("guest-door-place", &[(0, super::c3d_door_tests::doors(1))], true);
    j.hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    j.hs.server.world.pace = 2;
    j.hs.server.players[j.i].verified_pubkey = Some(pk);
    let founder = crate::test_integration::places::FOUNDER;
    crate::test_integration::places::place_hearth(&mut j.hs.server.world, (30, 80, 30), &founder).expect("a Place");
    let lower = CELLS[0];
    j.place_door(lower, 0, crate::meta::Facing::North);
    j.pump();
    let upper = [lower[0], lower[1] + 1, lower[2]];
    let row = j.hs.server.world.places.places[&key_of([30, 80, 30])].pending.get(&me).expect("the placement made its row");
    for cell in [lower, upper] {
        assert_eq!(j.hs.server.world.author_at(cell[0], cell[1], cell[2]), Some(&me), "{cell:?} is the guest's");
        assert!(row.seen.contains(crate::places::standing::DeedKind::Built, (cell[0], cell[1], cell[2])), "{cell:?} is seen");
    }
}

/// Tier 3 S2 (T §7.2, review of B4a) — a Strict seat's deed hook is the settlement's own decision, so it
/// is right already: a typed break of a natural block places nothing and makes no row, and a typed placement
/// (paid from the server's own window) does and is seen.
#[test]
fn a_strict_guests_break_makes_no_row_and_its_placement_does() {
    let pk = nostr::Keys::new(nostr::SecretKey::from_slice(&[0x74; 32]).unwrap()).public_key().to_bytes();
    let me = AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(&pk));
    let pick = Tool::new(ToolType::Pickaxe, ToolMaterial::Stone);
    let mut j = joined(
        "guest-deed-paid",
        &[(0, ItemStack::new_block(crate::block::STONE, 4)), (1, ItemStack { item: Item::Tool(pick), count: 1 })],
        true,
    );
    j.hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    j.hs.server.world.pace = 2;
    j.hs.server.players[j.i].verified_pubkey = Some(pk);
    crate::test_integration::places::place_hearth(&mut j.hs.server.world, (30, 80, 30), &crate::test_integration::places::FOUNDER).expect("a Place");
    let (placed, natural) = (CELLS[0], CELLS[1]);
    for world in [&mut j.hs.server.world, &mut j.world] {
        world.set_block(natural[0], natural[1], natural[2], crate::block::STONE);
    }
    let row = |j: &Joined| j.hs.server.world.places.places[&key_of([30, 80, 30])].pending.get(&me).cloned();
    j.harvest(natural, 1);
    j.pump();
    assert_eq!(j.hs.server.world.get_block(natural[0], natural[1], natural[2]), AIR, "the break was served");
    assert!(row(&j).is_none(), "a break places nothing: no row");
    j.place(placed, 0);
    j.pump();
    assert_eq!(j.hs.server.world.get_block(placed[0], placed[1], placed[2]), crate::block::STONE, "the placement landed");
    let row = row(&j).expect("a paid placement makes its row");
    assert!(row.seen.contains(crate::places::standing::DeedKind::Built, (placed[0], placed[1], placed[2])), "and its cell is seen");
    assert_eq!(row.seen.len(crate::places::standing::DeedKind::Built), 1, "and nothing else");
}


#[test]
fn a_joiner_is_not_hit_by_a_hostile_in_a_hamlet() {
    use crate::action_identity::InventoryMode;
    use crate::mob::MobType;
    use crate::survival::DamageCause;
    for mode in [InventoryMode::Mirror, InventoryMode::Strict] {
        let mut m = super::c5_claim_tests::rig("quiet-shark", &[], true, mode);
        let i = m.j.i;
        let server = &mut m.j.hs.server;
        server.difficulty = crate::survival::Difficulty::Normal;
        let key = crate::places::state::PlaceKey::new(2, 2);
        server.world.places.places.get_mut(&key).unwrap().rungs[1] =
            crate::places::state::RungState { progress: crate::places::state::FULL, plentiful: true };
        crate::spawn_protection::disarm(&mut server.players[i]);
        assert!(crate::places::boons::safe_at(&server.world.places, 40, 40).is_some());
        server.players[i].player.pos = glam::Vec3::new(40.5, 80.0, 40.5);
        let health = server.players[i].combat.health;
        for x in [40, 120] {
            server.players[i].player.pos.x = x as f32 + 0.5;
            server.loaded_columns.insert((x / 16, 2));
            for dx in -1..=2 {
                server.world.set_block(x + dx, 79, 40, crate::block::STONE);
            }
            let site = server.players[i].player.pos + glam::Vec3::X;
            let mob = crate::entity::spawn_mob(&mut server.ecs, MobType::Brigand, site);
            server.tick();
            assert_eq!(server.players[i].combat.health < health, x == 120, "melee contact {mode:?}, x={x}");
            server.ecs.despawn(mob).unwrap();
        }
        server.players[i].combat.invincible_timer = 0;
        server.players[i].player.pos.x = 40.5;
        assert!(!server.land_hit_on_joiner(i, 4.0, DamageCause::Mob(MobType::Shark), glam::Vec3::X, None), "{mode:?}");
        server.players[i].player.pos.x = 120.0;
        assert!(server.land_hit_on_joiner(i, 4.0, DamageCause::Mob(MobType::Shark), glam::Vec3::X, None), "outside control {mode:?}");
    }
}

#[test]
fn striking_a_hostile_exposes_the_body_to_chase_and_contact_for_200_ticks() {
    use crate::action_identity::InventoryMode;
    use crate::entity;
    use crate::mob::MobType;
    use crate::mob_ai::{AiState, MobAi};

    let mut m = super::c5_claim_tests::rig("quiet-strike", &[], true, InventoryMode::Strict);
    let i = m.j.i;
    m.j.hs.server.difficulty = crate::survival::Difficulty::Normal;
    let key = crate::places::state::PlaceKey::new(2, 2);
    let server = &mut m.j.hs.server;
    server.world.places.places.get_mut(&key).unwrap().rungs[1] =
        crate::places::state::RungState { progress: crate::places::state::FULL, plentiful: true };
    crate::spawn_protection::disarm(&mut server.players[i]);
    let pos = glam::Vec3::new(40.5, 80.0, 40.5);
    for x in 39..=43 {
        server.world.set_block(x, 79, 40, crate::block::STONE);
    }
    server.loaded_columns.insert((2, 2));
    server.players[i].player.pos = pos;
    server.players[i].player.on_ground = true;
    let mob_pos = pos + glam::Vec3::X;
    let mob = entity::spawn_mob(&mut server.ecs, MobType::Brigand, mob_pos);
    let now = server.tick_counter;
    m.j.hs.strike_joiner_swing(i, mob, false, false, 2.0);
    let server = &mut m.j.hs.server;
    assert_eq!(server.players[i].struck_hostile_tick, Some(now));
    for elapsed in [1, 199, 200] {
        server.tick_counter = now + elapsed - 1;
        let sp = &mut server.players[i];
        sp.player.pos = pos;
        sp.player.velocity = glam::Vec3::ZERO;
        sp.combat.invincible_timer = 0;
        let health = sp.combat.health;
        server.ecs.get::<&mut entity::Position>(mob).unwrap().0 = mob_pos;
        server.ecs.get::<&mut entity::Velocity>(mob).unwrap().0 = glam::Vec3::ZERO;
        server.ecs.get::<&mut MobAi>(mob).unwrap().state = AiState::Idle { timer: 0 };
        server.tick();
        assert_eq!(server.players[i].combat.health < health, elapsed < 200, "contact at tick {elapsed}");
        assert_eq!(matches!(server.ecs.get::<&MobAi>(mob).unwrap().state, AiState::Chase),
            elapsed < 200, "chase at tick {elapsed}");
    }
}

/// Tier 3 S5 (T §5.6, the Works record): a Bloomery a joiner places through an accepted edit gets its power
/// device and a fresh record (`finish_edit_world`, by kind), and an accepted break leaves neither: in Mirror
/// (the edit on the movement packet, `places_joined`'s rig) and in Strict (one typed edit each, this file's
/// rig). No Place stands round it, so no Place rule is asked.
#[test]
fn a_joiner_placed_bloomery_gets_its_device_and_record_and_a_broken_one_leaves_neither() {
    use crate::block::BLOOMERY;
    use crate::places::works::{fresh, BLOOMERY_KIND};
    use crate::power::PowerDeviceKind;
    use crate::test_integration::places_joined::{cell_beside, edit, rig, wire};
    // Mirror.
    let (_g, mut hs, mut mirror, slot) = rig("bloomery-record", true);
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    wire(&mut mirror, &mut hs, edit(cell, BLOOMERY));
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), BLOOMERY, "Mirror: the edit was accepted");
    assert_eq!(hs.server.world.power_device_at(cell).map(|d| d.kind), Some(PowerDeviceKind::Bloomery), "Mirror: its device");
    assert_eq!(hs.server.world.places.machines.get(&cell), Some(&fresh(BLOOMERY_KIND)), "Mirror: and a fresh record");
    wire(&mut mirror, &mut hs, edit(cell, AIR));
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), AIR, "Mirror: the break was accepted");
    assert!(hs.server.world.power_device_at(cell).is_none(), "Mirror: the break took the device");
    assert!(!hs.server.world.places.machines.contains_key(&cell), "Mirror: and the record");
    // Strict.
    let pick = Tool::new(ToolType::Pickaxe, ToolMaterial::Stone);
    let mut j = joined(
        "bloomery-record",
        &[(0, ItemStack::new_block(BLOOMERY, 2)), (1, ItemStack { item: Item::Tool(pick), count: 1 })],
        true,
    );
    j.hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    let cell = CELLS[0];
    let at = (cell[0], cell[1], cell[2]);
    j.place(cell, 0);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Accepted), "Strict: the placement was accepted");
    assert_eq!(j.hs.server.world.get_block(at.0, at.1, at.2), BLOOMERY);
    assert_eq!(j.hs.server.world.power_device_at(at).map(|d| d.kind), Some(PowerDeviceKind::Bloomery), "Strict: its device");
    assert_eq!(j.hs.server.world.places.machines.get(&at), Some(&fresh(BLOOMERY_KIND)), "Strict: and a fresh record");
    j.assert_honest("a Strict Bloomery placement");
    j.harvest(cell, 1);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Accepted), "Strict: the break was accepted");
    assert_eq!(j.hs.server.world.get_block(at.0, at.1, at.2), AIR);
    assert!(j.hs.server.world.power_device_at(at).is_none(), "Strict: the break took the device");
    assert!(!j.hs.server.world.places.machines.contains_key(&at), "Strict: and the record");
    j.assert_honest("a Strict Bloomery break");
}
