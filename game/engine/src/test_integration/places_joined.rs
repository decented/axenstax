//! Tier 3 S1 step 3 — the Hearth for a joiner, on a real `HostedServer` and a real
//! `RemoteClient` over the channel transport, Mirror inventory mode (`TestHost` does not run
//! `HostedServer::validate_block_edit`). The Strict half is `hosted_server/c3d_places_tests.rs`.
//!
//! What it pins: a joiner cannot break a founder's Hearth (a guest, a member of fewer than three
//! lived days) and a member of three can; a keyless joiner's founding edit is refused with
//! `NotOfThisPlace` and sent back, while inside a village Place its Hearth becomes the village's;
//! a verified joiner founds with its npub as founder; the land and capacity refusals are
//! `Claimed`; a `FIRE` edit over a Hearth is refused. A refused Hearth leaves neither a block nor a Place.

use super::push_joiner::{start_dedicated, Joiner};
use crate::authorship::AuthorKey;
use crate::block;
use crate::hosted_server::{EditRefusal, HostedServer};
use crate::places::state::{Member, Place, PlaceKey, PlaceKind, MAX_PLACES};
use crate::protocol;
use crate::save::WorldsRootGuard;

/// The secret of the signed-in joiner.
pub(super) const SECRET: [u8; 32] = [0x37; 32];

pub(super) fn npub() -> String {
    let pk = nostr::Keys::new(nostr::SecretKey::from_slice(&SECRET).expect("a valid secret")).public_key().to_bytes();
    crate::hosted_server::pubkey_to_npub(&pk)
}

pub(crate) fn cell_beside(hs: &HostedServer, slot: usize, dx: i32, dy: i32, dz: i32) -> (i32, i32, i32) {
    let at = hs.server.players[slot].player.pos;
    (at.x.floor() as i32 + dx, at.y.floor() as i32 + dy, at.z.floor() as i32 + dz)
}

pub(super) fn edit(cell: (i32, i32, i32), new_block: block::BlockId) -> protocol::BlockChange {
    protocol::BlockChange { x: cell.0, y: cell.1, z: cell.2, new_block, meta: 0 }
}

/// The joiner sends one edit over the wire, the server ticks, the client takes in the reply.
pub(super) fn wire(j: &mut Joiner, hs: &mut HostedServer, change: protocol::BlockChange) {
    let mut input = j.input();
    let at = hs.server.players[j.slot].player.pos;
    (input.x, input.y, input.z) = (at.x, at.y, at.z);
    input.block_changes.push(change);
    j.rc.send_input(&input).expect("connected");
    hs.tick();
    j.take_in();
}

pub(crate) fn settle(j: &mut Joiner, hs: &mut HostedServer) {
    for _ in 0..60 {
        j.ack();
        hs.tick();
        if j.take_in() == 0 && j.rc.personal_ready() {
            return;
        }
    }
    panic!("the join never settled");
}

fn verdict(hs: &HostedServer, slot: usize, change: &protocol::BlockChange) -> Result<(), EditRefusal> {
    hs.validate_block_edit(slot, change, protocol::ItemRef::Empty.to_wire(), 0)
}

pub(super) fn key_of(cell: (i32, i32, i32)) -> PlaceKey {
    PlaceKey::new(cell.0.div_euclid(16), cell.2.div_euclid(16))
}

/// A dedicated Survival server at pace Steady, a joiner (`signed`: verified by `SECRET`) standing on its ground.
pub(crate) fn rig(tag: &str, signed: bool) -> (WorldsRootGuard, HostedServer, Joiner, usize) {
    let guard = WorldsRootGuard::new(&format!("places-joined-{tag}"));
    let mut hs = start_dedicated(tag);
    hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    hs.server.world.pace = 2;
    let mut j = if signed { Joiner::join_signed(&mut hs, 2, SECRET) } else { Joiner::join(&mut hs, 2, false) };
    let slot = j.slot;
    settle(&mut j, &mut hs);
    j.changes_seen.clear();
    (guard, hs, j, slot)
}

/// A founder's Hearth standing at `cell`, founded as a local seat would (the host's seat 0).
pub(crate) fn founded_by_the_host(hs: &mut HostedServer, cell: (i32, i32, i32)) -> PlaceKey {
    super::places::place_hearth(&mut hs.server.world, cell, &AuthorKey::Local(0)).expect("the founder's Hearth");
    key_of(cell)
}

#[test]
fn a_joiner_cannot_break_a_founders_hearth() {
    let (_g, mut hs, mut j, slot) = rig("break", true);
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, cell);
    j.changes_seen.clear();
    // The joiner has no row in the place: a guest of it.
    let breaking = edit(cell, block::AIR);
    assert_eq!(verdict(&hs, slot, &breaking), Err(EditRefusal::NotOfThisPlace));
    wire(&mut j, &mut hs, breaking.clone());
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::HEARTH, "the Hearth stands");
    assert_eq!(hs.server.world.places.places[&key].kind, PlaceKind::Hearth, "and so does its Place");
    assert!(
        j.changes_seen.iter().any(|c| (c.x, c.y, c.z) == cell && c.new_block == block::HEARTH),
        "the refused edit is sent back: the client sees the Hearth again ({:?})",
        j.changes_seen
    );

    // A member of fewer than three lived days is refused too.
    let me = AuthorKey::Npub(npub());
    for _ in 0..5 {
        let next = 1000 + hs.server.world.use_record.lived_day() + 1;
        hs.server.world.use_record.begin_day(next);
    }
    let today = hs.server.world.use_record.lived_day();
    hs.server.world.places.places.get_mut(&key).unwrap().members.insert(
        me.clone(),
        Member { joined_seq: 1, joined_lived_day: today, last_name: String::new() },
    );
    assert_eq!(verdict(&hs, slot, &breaking), Err(EditRefusal::NotOfThisPlace));
    wire(&mut j, &mut hs, breaking.clone());
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::HEARTH);

    // Three lived days on, the member may: the Hearth goes and the Place is Removed that day.
    for _ in 0..3 {
        let next = 1000 + hs.server.world.use_record.lived_day() + 1;
        hs.server.world.use_record.begin_day(next);
    }
    assert_eq!(verdict(&hs, slot, &breaking), Ok(()));
    wire(&mut j, &mut hs, breaking);
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::AIR);
    let p = &hs.server.world.places.places[&key];
    assert!(p.removed());
    assert_eq!(p.removed_lived_day, hs.server.world.use_record.lived_day());
}

#[test]
fn creative_lets_a_joiner_break_any_hearth_and_still_removes_the_place() {
    let (_g, mut hs, mut j, slot) = rig("creative", true);
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, cell);
    hs.server.set_play_mode(crate::play_mode::PlayMode::Creative);
    let breaking = edit(cell, block::AIR);
    assert_eq!(verdict(&hs, slot, &breaking), Ok(()));
    wire(&mut j, &mut hs, breaking);
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::AIR);
    assert!(hs.server.world.places.places[&key].removed());
}

#[test]
fn a_verified_joiner_founds_a_place_with_its_own_key_as_founder_and_may_break_it() {
    let (_g, mut hs, mut j, slot) = rig("found", true);
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let placing = edit(cell, block::HEARTH);
    assert_eq!(verdict(&hs, slot, &placing), Ok(()));
    wire(&mut j, &mut hs, placing);
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::HEARTH);
    let p = &hs.server.world.places.places[&key_of(cell)];
    let me = AuthorKey::Npub(npub());
    assert_eq!((p.kind, p.founder.clone(), p.hearth), (PlaceKind::Hearth, Some(me.clone()), Some(cell)));
    assert!(p.members.contains_key(&me), "a member from that moment");
    // The founder may take it down at once.
    assert_eq!(verdict(&hs, slot, &edit(cell, block::AIR)), Ok(()));
    wire(&mut j, &mut hs, edit(cell, block::AIR));
    assert!(hs.server.world.places.places[&key_of(cell)].removed());
    // Restoring needs the key too, which this joiner has: it comes back as it was.
    let incarnation = hs.server.world.places.places[&key_of(cell)].incarnation;
    wire(&mut j, &mut hs, edit(cell, block::HEARTH));
    let p = &hs.server.world.places.places[&key_of(cell)];
    assert_eq!((p.kind, p.incarnation), (PlaceKind::Hearth, incarnation));
}

#[test]
fn a_keyless_joiners_founding_edit_is_refused_and_undone() {
    let (_g, mut hs, mut j, slot) = rig("keyless", false);
    assert_eq!(hs.server.players[slot].verified_pubkey, None, "a guest: no verified key");
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let placing = edit(cell, block::HEARTH);
    assert_eq!(verdict(&hs, slot, &placing), Err(EditRefusal::NotOfThisPlace));
    wire(&mut j, &mut hs, placing);
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::AIR, "no block");
    assert!(hs.server.world.places.places.is_empty(), "no Place");
    assert!(
        j.changes_seen.iter().any(|c| (c.x, c.y, c.z) == cell && c.new_block == block::AIR),
        "the server sends back what is really there"
    );
    // A keyless restore is refused too: the client cannot tell a removed Place's column from open land.
    founded_by_the_host(&mut hs, cell);
    hs.server.world.set_block(cell.0, cell.1, cell.2, block::AIR); // a Removed Place at this column
    assert!(hs.server.world.places.places[&key_of(cell)].removed());
    assert_eq!(verdict(&hs, slot, &edit(cell, block::HEARTH)), Err(EditRefusal::NotOfThisPlace));
}

#[test]
fn a_keyless_joiner_sets_a_villages_hearth() {
    let (_g, mut hs, mut j, slot) = rig("village", false);
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    // A village Place whose anchor column is the joiner's own.
    let key = key_of(cell);
    hs.server.world.places.places.insert(key, Place::new(key, PlaceKind::Village, 1));
    let placing = edit(cell, block::HEARTH);
    assert_eq!(verdict(&hs, slot, &placing), Ok(()), "no key needed to place inside a live Place");
    wire(&mut j, &mut hs, placing);
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::HEARTH);
    let p = &hs.server.world.places.places[&key];
    assert_eq!((p.kind, p.hearth), (PlaceKind::Village, Some(cell)));
    assert!(p.members.is_empty() && p.founder.is_none(), "it gives no standing");
    // A second is refused (Claimed): "This place has a hearth."
    let other = (cell.0, cell.1, cell.2 + 2);
    let again = edit(other, block::HEARTH);
    assert_eq!(verdict(&hs, slot, &again), Err(EditRefusal::Claimed));
    wire(&mut j, &mut hs, again);
    assert_eq!(hs.server.world.get_block(other.0, other.1, other.2), block::AIR);
    // Breaking the village's hearth follows the rule: this joiner is no member.
    assert_eq!(verdict(&hs, slot, &edit(cell, block::AIR)), Err(EditRefusal::NotOfThisPlace));
}

#[test]
fn the_land_and_capacity_refusals_are_claimed() {
    let (_g, mut hs, mut j, slot) = rig("claimed", true);
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    // The host's place stands four columns away (out of the joiner's reach, in its footprint's reach).
    founded_by_the_host(&mut hs, (cell.0 + 64, cell.1, cell.2));
    let near = cell;
    assert_eq!(verdict(&hs, slot, &edit(near, block::HEARTH)), Err(EditRefusal::Claimed));
    wire(&mut j, &mut hs, edit(near, block::HEARTH));
    assert_eq!(hs.server.world.get_block(near.0, near.1, near.2), block::AIR);
    assert_eq!(hs.server.world.places.places.len(), 1);
    // A full world.
    let (_g2, mut hs, _j, slot) = rig("full", true);
    for i in 0..32 {
        for k in 0..32 {
            let key = PlaceKey::new(500 + i * 9, 500 + k * 9);
            hs.server.world.places.places.insert(key, Place::new(key, PlaceKind::Village, 1));
        }
    }
    assert_eq!(hs.server.world.places.places.len(), MAX_PLACES);
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    assert_eq!(verdict(&hs, slot, &edit(cell, block::HEARTH)), Err(EditRefusal::Claimed));
}

#[test]
fn a_joiners_fire_edit_over_a_hearth_is_refused_whoever_it_is() {
    let (_g, mut hs, mut j, slot) = rig("fire", true);
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    // The joiner's own Hearth: even its founder cannot set it alight.
    wire(&mut j, &mut hs, edit(cell, block::HEARTH));
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::HEARTH);
    assert_eq!(verdict(&hs, slot, &edit(cell, block::FIRE)), Err(EditRefusal::Protected));
    wire(&mut j, &mut hs, edit(cell, block::FIRE));
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::HEARTH);
}

#[test]
fn in_a_world_with_no_pace_a_joiners_hearth_is_an_ordinary_block() {
    let (_g, mut hs, mut j, slot) = rig("pace0", false);
    hs.server.world.pace = 0;
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let placing = edit(cell, block::HEARTH);
    assert_eq!(verdict(&hs, slot, &placing), Ok(()), "even a keyless joiner places a block");
    wire(&mut j, &mut hs, placing);
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::HEARTH);
    assert!(hs.server.world.places.places.is_empty());
    assert_eq!(verdict(&hs, slot, &edit(cell, block::AIR)), Ok(()), "and breaks it as one");
}

/// Tier 3 S1 (T §2.3) — a removed Place is kept, not forgotten, while the world is Creative, whatever
/// the lived days: a joiner placing a Hearth on its column after three days restores the same incarnation.
/// The mode is switched the real way and the server ticked (its production writer of the flag); the
/// Survival run is the control that does expire.
#[test]
fn a_creative_spell_keeps_a_removed_place_for_the_joiner_who_places_a_hearth_after_three_lived_days() {
    for creative in [true, false] {
        let (_g, mut hs, mut j, slot) = rig(if creative { "spell-creative" } else { "spell-survival" }, true);
        let cell = cell_beside(&hs, slot, 2, 0, 0);
        wire(&mut j, &mut hs, edit(cell, block::HEARTH));
        let key = key_of(cell);
        let incarnation = hs.server.world.places.places[&key].incarnation;
        wire(&mut j, &mut hs, edit(cell, block::AIR));
        assert!(hs.server.world.places.places[&key].removed());
        if creative {
            hs.server.set_play_mode(crate::play_mode::PlayMode::Creative);
        }
        for _ in 0..25 {
            hs.tick();
        }
        assert_eq!(hs.server.world.places.creative, creative, "the production writer set the flag");
        super::places::lived_days(&mut hs.server.world, 4);
        wire(&mut j, &mut hs, edit(cell, block::HEARTH));
        assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::HEARTH);
        let p = &hs.server.world.places.places[&key];
        assert_eq!(p.kind, PlaceKind::Hearth);
        if creative {
            assert_eq!(p.incarnation, incarnation, "restored: the same incarnation, nothing expired");
        } else {
            assert_ne!(p.incarnation, incarnation, "Survival: the days ran out, a new place is founded");
        }
    }
}

/// Tier 3 S1 (T §2.3, §11.1) — the play mode is current for an inbound edit on the very tick a switch
/// lands: a Removed Place whose three lived days ran out during Creative is expired by a joiner's Hearth
/// placed on the first tick after Survival returns (a new incarnation), not restored. The flag the
/// tick's other readers see is already Survival when the server ticks.
#[test]
fn a_hearth_placed_on_the_tick_survival_returns_founds_anew_where_creative_kept_the_old_place() {
    let (_g, mut hs, mut j, slot) = rig("spell-ends", true);
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    wire(&mut j, &mut hs, edit(cell, block::HEARTH));
    let key = key_of(cell);
    let incarnation = hs.server.world.places.places[&key].incarnation;
    wire(&mut j, &mut hs, edit(cell, block::AIR));
    assert!(hs.server.world.places.places[&key].removed());
    hs.server.set_play_mode(crate::play_mode::PlayMode::Creative);
    hs.tick();
    assert!(hs.server.world.places.creative, "Creative is seen on the next tick, a non-step one");
    super::places::lived_days(&mut hs.server.world, 4);
    // Survival returns; the very next tick takes the joiner's placement.
    hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    wire(&mut j, &mut hs, edit(cell, block::HEARTH));
    assert!(!hs.server.world.places.creative, "the flag follows the mode on the first tick back");
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::HEARTH);
    let p = &hs.server.world.places.places[&key];
    assert_eq!(p.kind, PlaceKind::Hearth);
    assert_ne!(p.incarnation, incarnation, "the days ran out during Creative: a new place, not the old one restored");
}

/// Tier 3 S1 (T §3.1, §15) — on a `--no-lend` host (an owning server with a local seat, whose copy of the
/// world holds a Place table the host's rules never see) a joiner can neither place nor break a Hearth:
/// both are refused `NotOfThisPlace` and sent back; the host's own Place is untouched. BRIDGE test: delete
/// with `--no-lend`. (Strict cannot be selected on such a host: `c3d_strict_cannot_be_selected_on_a_no_lend_host`.)
#[test]
fn a_no_lend_hosts_joiner_can_neither_place_nor_break_a_hearth() {
    use super::joiner_authority::{block_changes_seen, join_guest, send_edits, start_open_server};
    for mode in [crate::play_mode::PlayMode::Survival, crate::play_mode::PlayMode::Creative] {
        let _g = WorldsRootGuard::new(&format!("places-no-lend-{}", mode.is_creative()));
        let mut hs = start_open_server("places-no-lend");
        assert!(hs.mirrors_host_plots(), "an owning server with a host seat");
        let (client, slot) = join_guest(&mut hs, "Visitor");
        hs.server.players[slot].verified_pubkey = Some(nostr::Keys::new(nostr::SecretKey::from_slice(&SECRET).unwrap()).public_key().to_bytes());
        hs.server.set_play_mode(mode);
        hs.server.world.pace = 2;
        let there = cell_beside(&hs, slot, 2, 0, 0);
        let key = founded_by_the_host(&mut hs, there);
        let elsewhere = cell_beside(&hs, slot, -2, 0, 0);
        let _ = block_changes_seen(&client);

        let breaking = edit(there, block::AIR);
        assert_eq!(verdict(&hs, slot, &breaking), Err(EditRefusal::NotOfThisPlace), "{mode:?}: a break");
        send_edits(&hs, &client, slot, 1, &[(there, block::AIR)]);
        hs.tick();
        assert_eq!(hs.server.world.get_block(there.0, there.1, there.2), block::HEARTH, "the Hearth stands");
        assert_eq!(hs.server.world.places.places[&key].kind, PlaceKind::Hearth, "and so does the host's Place");
        assert!(
            block_changes_seen(&client).iter().any(|c| (c.x, c.y, c.z) == there && c.new_block == block::HEARTH),
            "the refused break is sent back"
        );

        let placing = edit(elsewhere, block::HEARTH);
        assert_eq!(verdict(&hs, slot, &placing), Err(EditRefusal::NotOfThisPlace), "{mode:?}: a placement");
        send_edits(&hs, &client, slot, 2, &[(elsewhere, block::HEARTH)]);
        hs.tick();
        assert_eq!(hs.server.world.get_block(elsewhere.0, elsewhere.1, elsewhere.2), block::AIR, "no block");
        assert_eq!(hs.server.world.places.places.len(), 1, "and no second Place");
        assert!(!hs.server.world.places.places[&key].removed());
    }
}
