//! Tier 3 S3 step C3 (T §6.2) — a Mirror joiner and a free log. The cell was placed free by the host's
//! own seat (a lending host: its world is the authority's); the joiner's client holds no free bits, so
//! it predicts the tap, and the server refuses it before anything is made or taken. Driven through the
//! real `HostedServer` Mirror use path of `use_edits.rs`.

use super::{fill_client_bag, mat, units, Rig, ABOVE};
use crate::authorship::AuthorKey;
use crate::block;
use crate::item::MaterialId;
use crate::places::free_here;
use crate::places::state::{PlaceKey, RungState, FULL};
use crate::use_edits::UseKind;

const FOUNDER: AuthorKey = AuthorKey::Local(0);

/// A lending host in Survival with a pace and a Place whose three material rungs are plentiful and
/// alive.
fn rig_in_a_free_place(tag: &str) -> Rig {
    let mut rig = Rig::lent(tag);
    rig.hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    let w = rig.world();
    w.pace = 2;
    super::super::places::place_hearth(w, (44, 80, 40), &FOUNDER).expect("a Place");
    let p = w.places.places.get_mut(&PlaceKey::new(2, 2)).expect("the Place");
    p.life_known = true;
    p.life = 1000;
    for r in 0..3 {
        p.rungs[r] = RungState { progress: FULL, plentiful: true };
    }
    rig
}

/// [`rig_in_a_free_place`] and a free rubber log at `ABOVE` that the host's own seat placed.
fn rig_with_free_log(tag: &str) -> Rig {
    let mut rig = rig_in_a_free_place(tag);
    let w = rig.world();
    // The host's seat places it: the decision first, then the writer (what `GameState` runs).
    assert!(free_here(w, (ABOVE[0], ABOVE[1], ABOVE[2]), block::RUBBER_LOG), "free here");
    w.place_player_block_as_deciding(ABOVE[0], ABOVE[1], ABOVE[2], block::RUBBER_LOG, Some(&FOUNDER), true);
    assert!(w.is_free_cell(ABOVE[0], ABOVE[1], ABOVE[2]));
    rig
}

/// The joiner taps the host's free log, with its bag open and then full: refused, told, undone from its
/// own record; the copy gets no Rubber; and the believed-unfit path (the product that did not fit the
/// full bag) spawns nothing.
#[test]
fn a_mirror_joiners_tap_on_a_free_log_is_refused_and_undone() {
    for full_bag in [false, true] {
        let mut rig = rig_with_free_log(if full_bag { "free-tap-full" } else { "free-tap" });
        // The joiner hears of a block change only for a chunk it holds (the chunk push's sent-set, which
        // fills on its own schedule): hold the log's column so the send-back below is always heard.
        let cs = crate::chunk::CHUNK_SIZE as i32;
        rig.hs.hold_column_for_test(rig.c.slot, (ABOVE[0].div_euclid(cs), ABOVE[2].div_euclid(cs)));
        rig.give(0, mat(MaterialId::Bucket), 1);
        if full_bag {
            fill_client_bag(&mut rig, 1);
        }
        rig.use_at(UseKind::TapRubber, ABOVE, block::RUBBER_LOG_TAPPED, 0);
        rig.tick();
        let who = if full_bag { "a full bag" } else { "an open bag" };
        assert_eq!(rig.block(ABOVE), block::RUBBER_LOG, "{who}: never tapped on the server");
        assert!(rig.world().tapped_rubber_logs.is_empty(), "{who}: no cooldown entry");
        assert!(rig.world().is_free_cell(ABOVE[0], ABOVE[1], ABOVE[2]), "{who}: still free");
        assert_eq!(rig.c.refused.len(), 1, "{who}: told");
        assert_eq!(rig.c.undone, 1, "{who}: undone from the client's own record");
        // The reply carries the authoritative block for the tapped cell (the plain log), so the client
        // stops looking at a tapped one: it fails if `send_back_refused_edit` is not sent.
        assert!(
            rig.c.changes.iter().any(|b| [b.x, b.y, b.z] == ABOVE && b.new_block == block::RUBBER_LOG),
            "{who}: the plain log is sent back: {:?}",
            rig.c.changes,
        );
        assert!(
            rig.c.changes.iter().all(|b| [b.x, b.y, b.z] != ABOVE || b.new_block == block::RUBBER_LOG),
            "{who}: and nothing says the cell is tapped",
        );
        assert_eq!(units(&rig.c.inv, &mat(MaterialId::Rubber)), 0, "{who}: the client got no Rubber");
        assert_eq!(units(&rig.sp().inventory, &mat(MaterialId::Rubber)), 0, "{who}: nor the copy");
        assert!(rig.ground_items().is_empty(), "{who}: the believed-unfit path spawned nothing");
        let t = rig.tally();
        assert_eq!((t.use_edit_refused, t.use_mirrored, t.use_unfit_believed), (1, 0, 0), "{who}");
    }
}

/// The control: the same log placed paid is tapped and mirrored as ever, so the refusal above is the
/// free bit's and nothing else's.
#[test]
fn a_mirror_joiners_tap_on_a_paid_log_still_works_in_the_same_place() {
    let mut rig = rig_with_free_log("paid-tap");
    rig.world().clear_free_cell(ABOVE[0], ABOVE[1], ABOVE[2]);
    rig.give(0, mat(MaterialId::Bucket), 1);
    rig.use_at(UseKind::TapRubber, ABOVE, block::RUBBER_LOG_TAPPED, 0);
    assert_eq!(rig.block(ABOVE), block::RUBBER_LOG_TAPPED);
    assert!(rig.c.refused.is_empty());
}

/// Review of C3 — a free door whose top half a blast removed: the Mirror joiner's `DoorUpper` refills
/// the top, and the top takes the free bit of the bottom half's cell, so breaking it gives no door.
/// The control is the same door placed paid: its refilled top drops a door when broken.
#[test]
fn a_mirror_door_top_takes_the_free_bit_of_the_bottom_half() {
    use crate::protocol::{BlockChange, InputPacket, MinedBlock, WireItem};
    use crate::transport::ClientTransport;
    let top = [ABOVE[0], ABOVE[1] + 1, ABOVE[2]];
    let door = crate::item::Item::Block(block::OAK_DOOR);
    for free in [true, false] {
        let mut rig = rig_in_a_free_place(if free { "free-door" } else { "paid-door" });
        let what = if free { "a free door" } else { "a paid door" };
        let w = rig.world();
        // The host's seat places both halves from one decision.
        for (cell, meta) in [(ABOVE, 0), (top, crate::use_edits::door_top_meta(0))] {
            // No recorded author: the guest rule (T §7.5) would otherwise refuse the joiner's break below.
            w.place_player_block_as_deciding(cell[0], cell[1], cell[2], block::OAK_DOOR, None, free);
            w.set_meta((cell[0], cell[1], cell[2]), meta);
        }
        assert_eq!((w.is_free_cell(ABOVE[0], ABOVE[1], ABOVE[2]), w.is_free_cell(top[0], top[1], top[2])), (free, free), "{what}: both halves marked");
        // A blast takes the top (any write that empties the cell clears its bit); the bottom stands.
        w.set_block(top[0], top[1], top[2], block::AIR);
        assert_eq!(w.get_block(ABOVE[0], ABOVE[1], ABOVE[2]), block::OAK_DOOR, "{what}: the bottom stands");
        assert_eq!(w.is_free_cell(ABOVE[0], ABOVE[1], ABOVE[2]), free, "{what}: its bit stands");
        assert!(!w.is_free_cell(top[0], top[1], top[2]), "{what}: the top's bit went with the top");
        // The joiner still sees a whole door and puts the top back (a use that costs nothing).
        rig.give(0, door.clone(), 1);
        let (slot, (kind, id)) = rig.hand_now();
        let upper = BlockChange { x: top[0], y: top[1], z: top[2], new_block: block::OAK_DOOR, meta: crate::use_edits::door_top_meta(0) };
        let tag = crate::use_edits::tag(UseKind::DoorUpper, top, 0, crate::hands::Hand::Main, None);
        rig.send_input(vec![upper], vec![(slot as u8, kind, id, crate::hands::Hand::Main)], vec![tag]);
        rig.tick();
        assert_eq!(rig.block(top), block::OAK_DOOR, "{what}: the top landed");
        assert!(rig.c.refused.is_empty(), "{what}: not refused");
        assert_eq!(rig.world().is_free_cell(top[0], top[1], top[2]), free, "{what}: the top takes the bottom half's bit");
        // Breaking the refilled top (bare-handed, as Mirror sends a mined cell) gives a door only when it was paid.
        let before = units(&rig.c.inv, &door);
        rig.c.input_seq += 1;
        let sp = &rig.hs.server.players[rig.c.slot];
        let input = InputPacket {
            tick: rig.c.input_seq,
            x: sp.player.pos.x,
            y: sp.player.pos.y,
            z: sp.player.pos.z,
            health: 20.0,
            hotbar_slot: Some(rig.c.hot as u8),
            block_changes: vec![BlockChange { x: top[0], y: top[1], z: top[2], new_block: block::AIR, meta: 0 }],
            mined: vec![MinedBlock { x: top[0], y: top[1], z: top[2], tool: WireItem::None }],
            events_applied: rig.c.events,
            ..Default::default()
        }.with_paid_claims();
        rig.c.transport.send_to_server(&crate::protocol::serialize_packet(crate::protocol::PacketType::ClientInput, &input));
        rig.tick();
        assert_eq!(rig.block(top), block::AIR, "{what}: the top is broken");
        let gained = units(&rig.c.inv, &door) - before;
        assert_eq!(gained, u32::from(!free), "{what}: a door comes back only when it was paid");
        assert!(rig.ground_items().iter().all(|s| s.item != door), "{what}: nothing spilled either");
    }
}
