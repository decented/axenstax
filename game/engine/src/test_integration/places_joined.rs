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

pub(crate) fn edit(cell: (i32, i32, i32), new_block: block::BlockId) -> protocol::BlockChange {
    protocol::BlockChange { x: cell.0, y: cell.1, z: cell.2, new_block, meta: 0 }
}

/// The joiner sends one edit over the wire, the server ticks, the client takes in the reply.
pub(crate) fn wire(j: &mut Joiner, hs: &mut HostedServer, change: protocol::BlockChange) {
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

/// Tier 3 S3 (T §5, §7.5) — a Works block inside a place breaks for its founder or a member of three
/// lived days only (a guest, and a member of fewer, are refused `NotOfThisPlace` and the block is sent
/// back), with no stage rule; the break takes the device and the record with it (`finish_edit_world`).
#[test]
fn a_joiner_cannot_break_a_mill_in_a_place_it_is_not_of_until_it_is_of_three_days() {
    let (_g, mut hs, mut j, slot) = rig("mill-break", true);
    let hearth = cell_beside(&hs, slot, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, hearth);
    let mill = cell_beside(&hs, slot, 4, 0, 0);
    hs.server.world.set_block(mill.0, mill.1, mill.2, block::SAWMILL);
    hs.server.world.insert_power_device(mill, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Sawmill, crate::meta::Facing::North));
    crate::places::works::follow_block(&mut hs.server.world, mill, block::AIR, block::SAWMILL);
    j.changes_seen.clear();
    let breaking = edit(mill, block::AIR);
    assert_eq!(verdict(&hs, slot, &breaking), Err(EditRefusal::NotOfThisPlace), "a guest cannot");
    // A mill someone else built: the Works judge answers (`NotOfThisPlace`), not the generic guest rule's
    // `SomeoneElsesBuild` (T §7.5: a Works block is exempt from the generic predicate).
    hs.server.world.set_placed(mill.0, mill.1, mill.2, true);
    hs.server.world.record_author(mill.0, mill.1, mill.2, Some(&AuthorKey::Npub("npub1someoneelse".into())));
    assert_eq!(verdict(&hs, slot, &breaking), Err(EditRefusal::NotOfThisPlace), "a guest cannot, and the Works judge says so");
    wire(&mut j, &mut hs, breaking.clone());
    assert_eq!(hs.server.world.get_block(mill.0, mill.1, mill.2), block::SAWMILL, "it stands");
    assert!(hs.server.world.places.machines.contains_key(&mill) && hs.server.world.power_device_at(mill).is_some());
    assert!(j.changes_seen.iter().any(|c| (c.x, c.y, c.z) == mill && c.new_block == block::SAWMILL), "and is sent back");

    for _ in 0..5 {
        let next = 1000 + hs.server.world.use_record.lived_day() + 1;
        hs.server.world.use_record.begin_day(next);
    }
    let today = hs.server.world.use_record.lived_day();
    hs.server.world.places.places.get_mut(&key).unwrap().members.insert(
        AuthorKey::Npub(npub()),
        Member { joined_seq: 1, joined_lived_day: today, last_name: String::new() },
    );
    assert_eq!(verdict(&hs, slot, &breaking), Err(EditRefusal::NotOfThisPlace), "a member of fewer than three days waits");
    for _ in 0..3 {
        let next = 1000 + hs.server.world.use_record.lived_day() + 1;
        hs.server.world.use_record.begin_day(next);
    }
    // No stage rule: even a Hamlet whose Hearth belongs to the place lets a member of three days break a mill.
    for r in 0..3 {
        hs.server.world.places.places.get_mut(&key).unwrap().rungs[r] = crate::places::state::RungState { progress: crate::places::state::FULL, plentiful: true };
    }
    assert_eq!(verdict(&hs, slot, &breaking), Ok(()));
    wire(&mut j, &mut hs, breaking);
    assert_eq!(hs.server.world.get_block(mill.0, mill.1, mill.2), block::AIR);
    assert!(hs.server.world.places.machines.is_empty(), "the record went with the block");
    assert!(hs.server.world.power_device_at(mill).is_none(), "and the device");
}

/// Tier 3 S3 (T §5.3) — Mirror: a Stone Mill stands on natural stone or deepslate only; a joiner's
/// placement anywhere else is refused (`NeedsNaturalStone`) and put back, and one that lands gets its
/// device and a fresh record (`finish_edit_world`, keyed on the kind change).
#[test]
fn a_joiners_stone_mill_needs_natural_stone_under_it() {
    let (_g, mut hs, mut j, slot) = rig("stone-mill", true);
    let cell = cell_beside(&hs, slot, 3, 2, 0);
    let under = (cell.0, cell.1 - 1, cell.2);
    for (label, under_block, placed, ok) in [
        ("grass", block::GRASS, false, false),
        ("natural stone", block::STONE, false, true),
        ("placed stone", block::STONE, true, false),
        ("natural deepslate", block::PURE_DEEPSLATE, false, true),
        ("cobblestone", block::COBBLESTONE, false, false),
    ] {
        hs.server.world.set_block(cell.0, cell.1, cell.2, block::AIR);
        hs.server.world.places.machines.remove(&cell);
        hs.server.world.block_entities.remove(&cell);
        hs.server.world.set_block(under.0, under.1, under.2, under_block);
        hs.server.world.set_placed(under.0, under.1, under.2, placed);
        let placing = edit(cell, block::STONE_MILL);
        let want = if ok { Ok(()) } else { Err(EditRefusal::NeedsNaturalStone) };
        assert_eq!(verdict(&hs, slot, &placing), want, "{label}");
        j.changes_seen.clear();
        wire(&mut j, &mut hs, placing);
        let stands = hs.server.world.get_block(cell.0, cell.1, cell.2) == block::STONE_MILL;
        assert_eq!(stands, ok, "{label}");
        assert_eq!(hs.server.world.places.machines.contains_key(&cell), ok, "{label}: the record is made with the block");
        assert_eq!(hs.server.world.power_device_at(cell).is_some(), ok, "{label}: and the device");
        if !ok {
            assert!(j.changes_seen.iter().any(|c| (c.x, c.y, c.z) == cell && c.new_block == block::AIR), "{label}: put back");
        }
    }
}

/// Tier 3 S3 (T §5, review of C1) — placed and broken through the real joiner path (`finish_edit_world`
/// makes and drops the device), a mill is never a power source, even with its device latched on and
/// charged: the lamp beside it stays dark through the power phase.
#[test]
fn a_joiner_placed_mill_is_never_a_source_even_latched_on_or_charged() {
    let (_g, mut hs, mut j, slot) = rig("mill-source", true);
    for (dz, works, kind) in [
        (2, block::SAWMILL, crate::power::PowerDeviceKind::Sawmill),
        (-2, block::STONE_MILL, crate::power::PowerDeviceKind::StoneMill),
    ] {
        let cell = cell_beside(&hs, slot, 2, 2, dz);
        hs.server.world.set_block(cell.0, cell.1 - 1, cell.2, block::STONE);
        let lamp = (cell.0 + 1, cell.1, cell.2);
        wire(&mut j, &mut hs, edit(lamp, block::ELECTRIC_LAMP));
        wire(&mut j, &mut hs, edit(cell, works));
        assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), works, "placed by the joiner's edit");
        let d = hs.server.world.power_device_at_mut(cell).expect("the edit made its device");
        assert_eq!(d.kind, kind);
        d.on = true;
        d.charge = 500;
        assert!(!crate::power::is_active_source(d), "latched on and charged, it is still a consumer");
        hs.server.world.mark_dirty(cell);
        hs.server.world.notify_neighbours(cell);
        for _ in 0..6 {
            hs.tick();
        }
        assert_eq!(hs.server.world.get_block(lamp.0, lamp.1, lamp.2), block::ELECTRIC_LAMP, "the lamp beside it stays dark");
        wire(&mut j, &mut hs, edit(cell, block::AIR));
        assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::AIR);
        assert!(hs.server.world.power_device_at(cell).is_none(), "the break took the device");
        assert!(!hs.server.world.places.machines.contains_key(&cell), "and the record");
    }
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

/// Tier 3 S3: the Works blocks are fire-proof against a joiner's `FIRE` edit as the Hearth is, by the
/// same predicate (`places::protect::is_cell_keyed`).
#[test]
fn a_joiners_fire_edit_over_a_works_block_is_refused() {
    let (_g, mut hs, mut j, slot) = rig("fire-works", true);
    for (dz, works) in [(2, block::SAWMILL), (3, block::STONE_MILL), (4, block::BLOOMERY)] {
        let cell = cell_beside(&hs, slot, 2, 0, dz);
        hs.server.world.set_block(cell.0, cell.1, cell.2, works);
        assert_eq!(verdict(&hs, slot, &edit(cell, block::FIRE)), Err(EditRefusal::Protected), "block {works}");
        wire(&mut j, &mut hs, edit(cell, block::FIRE));
        assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), works, "the fire edit left it standing");
    }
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

/// [D] (S3, review of C2, 2026-11-18): the Works exemption from the generic guest rule holds only on paths
/// that ask the Works judge. On a `--no-lend` host (a joiner's edit never reaches `places_edit::judge`) the
/// old generic rule still answers, so a guest's break of a founder-authored mill outside a Commons or Plot is
/// refused `SomeoneElsesBuild` there, as before the exemption. Control: on a dedicated server the Works judge
/// answers the same break (`NotOfThisPlace`). BRIDGE test: delete the no-lend half with `--no-lend`.
#[test]
fn a_no_lend_hosts_guest_cannot_break_a_founders_mill_and_a_dedicated_servers_judge_answers_it() {
    use super::joiner_authority::{join_guest, start_open_server};
    for mill_block in [block::SAWMILL, block::STONE_MILL, block::BLOOMERY] {
        // `--no-lend`: an owning server with a host seat.
        let _g = WorldsRootGuard::new("places-no-lend-mill");
        let mut hs = start_open_server("places-no-lend-mill");
        assert!(hs.mirrors_host_plots());
        let (_client, slot) = join_guest(&mut hs, "Visitor");
        hs.server.players[slot].verified_pubkey = Some(nostr::Keys::new(nostr::SecretKey::from_slice(&SECRET).unwrap()).public_key().to_bytes());
        hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
        hs.server.world.pace = 2;
        let there = cell_beside(&hs, slot, 2, 0, 0);
        founded_by_the_host(&mut hs, there);
        let mill = cell_beside(&hs, slot, 4, 0, 0);
        hs.server.world.place_player_block_as(mill.0, mill.1, mill.2, mill_block, Some(&AuthorKey::Local(0)));
        assert_eq!(
            verdict(&hs, slot, &edit(mill, block::AIR)),
            Err(EditRefusal::SomeoneElsesBuild),
            "block {mill_block}: the generic guest rule answers on a --no-lend host"
        );
        drop(hs);
        // A dedicated server: the Works judge is asked, and answers the guest.
        let (_g, mut hs, _j, slot) = rig("mill-judged", true);
        let there = cell_beside(&hs, slot, 2, 0, 0);
        founded_by_the_host(&mut hs, there);
        let mill = cell_beside(&hs, slot, 4, 0, 0);
        hs.server.world.place_player_block_as(mill.0, mill.1, mill.2, mill_block, Some(&AuthorKey::Local(0)));
        assert_eq!(
            verdict(&hs, slot, &edit(mill, block::AIR)),
            Err(EditRefusal::NotOfThisPlace),
            "block {mill_block}: the Works judge answers on a judged path"
        );
    }
}

// ── Tier 3 S2 step B2 — what a place spares from a joiner's strike and a joiner's FIRE edit ──────────

fn flint_item() -> crate::item::Item {
    crate::item::Item::Tool(crate::crafting::Tool::new(crate::crafting::ToolType::FlintAndSteel, crate::crafting::ToolMaterial::Iron))
}

/// The durability of the flint and steel in hotbar slot 0 of the server's copy of the joiner's window.
fn flint_left(hs: &HostedServer, slot: usize) -> Option<u16> {
    match hs.server.players[slot].inventory.slot(0).map(|s| &s.item) {
        Some(crate::item::Item::Tool(t)) => Some(t.durability),
        _ => None,
    }
}

/// The joiner strikes the block at `cell` with the flint in hotbar slot 0 (both windows hold it), as
/// `send_strike` sends it, and the server answers once. `Some(accepted, note)` of that answer.
fn strike_at(j: &mut Joiner, hs: &mut HostedServer, cell: (i32, i32, i32), seq: u32) -> (bool, crate::item_actions::ItemNote) {
    let item = flint_item();
    let (held_kind, held_id) = crate::inventory::item_to_ref(&item).to_wire();
    let pkt = protocol::ItemActionPacket {
        seq,
        action: protocol::ItemAction::UseBlock {
            cell: [cell.0, cell.1, cell.2],
            hotbar_slot: 0,
            held_kind,
            held_id,
            held_full: crate::inventory::item_to_wire_full(&item),
        },
        events_applied: 0,
        hand: crate::hands::Hand::Main,
    };
    j.rc.send_item_action(&pkt);
    hs.tick();
    j.take_in();
    j.rc
        .pending_outcomes
        .iter()
        .find_map(|o| match o {
            crate::remote_client::RequestOutcome::Item(out) if out.seq == seq => Some((out.accepted, crate::item_actions::ItemNote::from_wire(out.note))),
            _ => None,
        })
        .expect("the strike was answered")
}

/// Both windows of joiner `slot` hold a fresh flint and steel in slot 0.
fn arm(j: &mut Joiner, hs: &mut HostedServer, slot: usize) {
    let stack = crate::item::ItemStack { item: flint_item(), count: 1 };
    hs.server.players[slot].inventory.set_slot(0, Some(stack));
    let _ = j;
}

fn play(j: &mut Joiner, hs: &mut HostedServer, ticks: u32) {
    for _ in 0..ticks {
        j.ack();
        hs.tick();
        j.take_in();
    }
}

fn plank_cell(hs: &HostedServer, slot: usize, dz: i32) -> (i32, i32, i32) {
    cell_beside(hs, slot, 2, 0, dz)
}

/// A real signed `RemoteClient`: a person of the place (its founder) strikes a keg and a plank it built;
/// the keg's blast clears its wall (its key is the lighter's row) and the flame burns the one block it was
/// set on. A joiner of the place's neighbours, a guest, is refused on authored planks and on the founder's
/// keg with `NotHere` and nothing worn, lit or burnt. A keyless joiner's keg writes no row and spares them.
#[test]
fn a_mirror_joiners_strike_is_served_with_its_key() {
    let (_g, mut hs, mut j, slot) = rig("strike-key", true);
    let me = AuthorKey::Npub(npub());
    let hearth = cell_beside(&hs, slot, -3, 0, 0);
    let key = founded_by_the_host(&mut hs, hearth);
    let others = AuthorKey::Local(0);
    arm(&mut j, &mut hs, slot);
    let fresh = flint_left(&hs, slot);

    // The joiner is a guest of this place at first: authored planks and a founder's keg are refused.
    let planks = plank_cell(&hs, slot, 0);
    let founders_keg = plank_cell(&hs, slot, 2);
    let w = &mut hs.server.world;
    w.place_player_block_as(planks.0, planks.1, planks.2, block::OAK_PLANKS, Some(&others));
    w.place_player_block_as(founders_keg.0, founders_keg.1, founders_keg.2, block::BLASTING_KEG, Some(&others));
    assert_eq!(strike_at(&mut j, &mut hs, planks, 10), (false, crate::item_actions::ItemNote::NotHere), "a guest's strike on authored planks");
    assert_eq!(strike_at(&mut j, &mut hs, founders_keg, 11), (false, crate::item_actions::ItemNote::NotHere), "and on another's keg");
    assert_eq!(hs.server.world.get_block(planks.0, planks.1, planks.2), block::OAK_PLANKS, "nothing burns");
    assert_eq!(hs.server.fire.active(), 0);
    assert!(hs.server.world.power_device_at(founders_keg).is_none_or(|d| d.charge == 0), "no fuse");
    assert!(hs.server.world.places.lighters.is_empty(), "no row");
    assert_eq!(flint_left(&hs, slot), fresh, "nothing worn");

    // The joiner becomes the founder of the place: its planks burn, its keg's blast clears its wall.
    {
        let p = hs.server.world.places.places.get_mut(&key).unwrap();
        p.founder = Some(me.clone());
        p.members.insert(me.clone(), Member { joined_seq: 1, joined_lived_day: 1, last_name: String::new() });
    }
    assert_eq!(strike_at(&mut j, &mut hs, planks, 12), (true, crate::item_actions::ItemNote::None), "the person of the place sets a block alight");
    assert_eq!(hs.server.world.get_block(planks.0, planks.1, planks.2), block::FIRE, "the struck planks burn");
    let (keg, wall) = (cell_beside(&hs, slot, 3, 0, -1), cell_beside(&hs, slot, 6, 0, -1));
    let w = &mut hs.server.world;
    w.place_player_block_as(keg.0, keg.1, keg.2, block::BLASTING_KEG, Some(&others));
    w.place_player_block_as(wall.0, wall.1, wall.2, block::STONE, Some(&others));
    assert_eq!(strike_at(&mut j, &mut hs, keg, 13), (true, crate::item_actions::ItemNote::None), "and lights a keg");
    assert_eq!(hs.server.world.places.lighters.get(&keg), Some(&me), "its row is the joiner's verified npub");
    play(&mut j, &mut hs, 340);
    assert_eq!(hs.server.world.get_block(keg.0, keg.1, keg.2), block::AIR, "the keg is used up");
    assert_eq!(hs.server.world.get_block(wall.0, wall.1, wall.2), block::AIR, "its blast clears the wall: the lighter is of the place");

    // A keyless joiner's keg writes no row and spares what players built there.
    let (_g2, mut hs, mut j, slot) = rig("strike-keyless", false);
    let hearth = cell_beside(&hs, slot, -3, 0, 0);
    founded_by_the_host(&mut hs, hearth);
    arm(&mut j, &mut hs, slot);
    let (keg, wall) = (cell_beside(&hs, slot, 3, 0, -1), cell_beside(&hs, slot, 6, 0, -1));
    hs.server.world.set_block(keg.0, keg.1, keg.2, block::BLASTING_KEG);
    hs.server.world.place_player_block_as(wall.0, wall.1, wall.2, block::STONE, Some(&AuthorKey::Local(0)));
    assert_eq!(strike_at(&mut j, &mut hs, keg, 20), (true, crate::item_actions::ItemNote::None), "a keg nobody placed takes a keyless strike");
    assert!(hs.server.world.places.lighters.is_empty(), "a joiner with no verified key writes no row");
    play(&mut j, &mut hs, 340);
    assert_eq!(hs.server.world.get_block(keg.0, keg.1, keg.2), block::AIR, "the keg is used up");
    assert_eq!(hs.server.world.get_block(wall.0, wall.1, wall.2), block::STONE, "and spares the wall");
}

/// A modified client's `FIRE` edit over planks a player built in a place is refused (`Protected`) and
/// sent back, for a guest and for the place's own founder alike; over planks nobody placed it is not
/// refused by this rule.
#[test]
fn a_joiners_fire_edit_over_authored_planks_is_refused_and_undone() {
    let (_g, mut hs, mut j, slot) = rig("fire-edit", true);
    let me = AuthorKey::Npub(npub());
    let hearth = cell_beside(&hs, slot, -3, 0, 0);
    let key = founded_by_the_host(&mut hs, hearth);
    let planks = cell_beside(&hs, slot, 2, 0, 0);
    let natural = cell_beside(&hs, slot, 2, 0, 2);
    hs.server.world.place_player_block_as(planks.0, planks.1, planks.2, block::OAK_PLANKS, Some(&AuthorKey::Local(0)));
    hs.server.world.set_block(natural.0, natural.1, natural.2, block::OAK_PLANKS);
    j.changes_seen.clear();
    for who in ["a guest", "the founder"] {
        let fire = edit(planks, block::FIRE);
        assert_eq!(verdict(&hs, slot, &fire), Err(EditRefusal::Protected), "{who}");
        wire(&mut j, &mut hs, fire);
        assert_eq!(hs.server.world.get_block(planks.0, planks.1, planks.2), block::OAK_PLANKS, "{who}: the planks stand");
        assert_eq!(hs.server.fire.active(), 0);
        assert!(
            j.changes_seen.iter().any(|c| (c.x, c.y, c.z) == planks && c.new_block == block::OAK_PLANKS),
            "{who}: the refused edit is sent back ({:?})",
            j.changes_seen
        );
        j.changes_seen.clear();
        let p = hs.server.world.places.places.get_mut(&key).unwrap();
        p.founder = Some(me.clone());
        p.members.insert(me.clone(), Member { joined_seq: 1, joined_lived_day: 1, last_name: String::new() });
    }
    assert_eq!(verdict(&hs, slot, &edit(natural, block::FIRE)), Ok(()), "planks nobody placed are not spared by this rule");
}
