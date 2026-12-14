//! Tier 3 S9-9 piece 2b (plan §S9-9) — joined thanks, Ribbons and keyless garlands on a real dedicated `HostedServer`
//! and a real `RemoteClient`, in both inventory modes: a listed joiner's thanks and Ribbon are served through the
//! keyed cores a local seat's window uses (`works::plaque`), the Ribbon through the ordinary edit gate; a keyless
//! joiner counts for nothing and gives one garland per visit; an offer goes stale at a wash or a restore; a thanks
//! whose reply arrives after the seat's window went (death, a world change) attaches nothing.
use super::c3d_client_edit_tests::{joined_in, Joined};
use super::works_wire_tests::{heard, modes, refused, send_op, STONE};
use crate::action_identity::InventoryMode;
use crate::item_actions::ItemNote;
use crate::works::holder::WorkRef;
use crate::works::state::Thanks;
use crate::works::testing::{self, person};
use crate::works_wire::{WorkBody, WorkItemOp, WorkTarget};

/// The listed giver (on the deed list as a layer), the person it may thank, and someone on no list.
const GIVER: u8 = 1;
const OTHER: u8 = 3;
const STRANGER: u8 = 9;
/// `WorkItemOp::HangRibbon`'s face for "on top of" (+Y).
const UP: u8 = 2;

/// A raised Lighthouse beside the joiner, with `OTHER` on its deed list and a thanks from `OTHER` to `GIVER` waiting
/// for its Ribbon; the joiner's verified key is `key`.
fn rig(tag: &str, mode: InventoryMode, key: Option<u8>) -> (Joined, [i32; 3]) {
    let mut j = joined_in(tag, &[], false, mode);
    let place = crate::places::state::PlaceKey::new(STONE[0].div_euclid(16), STONE[2].div_euclid(16));
    let mut row = testing::raised(place, (STONE[0], STONE[1], STONE[2]));
    row.deeds.push((1, 1, person(OTHER)));
    row.thanks.push(Thanks { from: person(OTHER), to: person(GIVER), part: 0, day: 5 });
    let plaque = crate::works::plaque::plaque_cell(&row).expect("a raised Work has a plaque");
    let w = &mut j.hs.server.world;
    w.set_block(STONE[0], STONE[1], STONE[2], crate::block::WORK_STONE);
    w.set_block(plaque.0, plaque.1, plaque.2, crate::block::WORK_PLAQUE);
    w.works.pick(row).expect("the row fits");
    j.hs.server.players[j.i].verified_pubkey = key.map(|n| [n; 32]);
    (j, [plaque.0, plaque.1, plaque.2])
}

fn open_plaque(j: &mut Joined, plaque: [i32; 3]) -> (u32, u32) {
    j.rc.open_work(WorkTarget::Plaque(plaque));
    for _ in 0..3 {
        j.pump();
    }
    j.rc.work_opening_offer().expect("the plaque's view is open")
}

/// Pump past the view's 20-tick push window so a changed offer reaches the client.
fn settle(j: &mut Joined) -> (u32, u32) {
    for _ in 0..25 {
        j.pump();
    }
    j.rc.work_opening_offer().expect("the view is still open")
}

fn row(j: &Joined) -> crate::works::state::SavedWork {
    let w = &j.hs.server.world;
    w.works.get(w.works.at_stone((STONE[0], STONE[1], STONE[2])).expect("the Work")).expect("the row").clone()
}

fn thanks_from(j: &Joined, n: u8) -> usize {
    row(j).thanks.iter().filter(|t| t.from == person(n)).count()
}

fn garlands(j: &Joined) -> usize {
    let r = row(j);
    j.hs.server.world.works_garlands.drawn(WorkRef { place: r.place, incarnation: r.incarnation, id: r.id })
}

/// A floor cell beside the joiner's feet, and the cell above it, where a Ribbon hung on its top goes.
fn beside_feet(j: &Joined) -> ([i32; 3], (i32, i32, i32)) {
    let p = j.hs.server.players[j.i].player.pos;
    let (x, z) = (p.x.floor() as i32 + 1, p.z.floor() as i32);
    ([x, 79, z], (x, 80, z))
}

fn hang(offer: u32, on: [i32; 3]) -> WorkItemOp {
    WorkItemOp::HangRibbon { offer, thanks_slot: 0, cell: on, face: UP }
}

/// The plan's "a served thanks and Ribbon in both modes on a dedicated server".
#[test]
fn a_joined_thanks_and_ribbon_are_served_in_both_modes_on_a_dedicated_server() {
    for mode in modes() {
        let (mut j, plaque) = rig(&format!("wt-served-{mode:?}"), mode, Some(GIVER));
        let (opening, offer) = open_plaque(&mut j, plaque);
        let Some(WorkBody::Plaque { to, thanks, .. }) = j.rc.work_body().cloned() else { panic!("{mode:?}: the plaque's body") };
        assert_eq!(to.as_slice().len(), 2, "{mode:?}: the other person, then the host's home player");
        assert_eq!(thanks.as_slice().len(), 1, "{mode:?}: one thanks waiting");
        assert_eq!(heard(&mut j, mode, 1, opening, WorkItemOp::Thank { offer, to_slot: 0, part: 0 }), [(true, 0)], "{mode:?}: thanked");
        let r = row(&j);
        assert!(r.thanks.iter().any(|t| t.from == person(GIVER) && t.to == person(OTHER) && t.part == 0), "{mode:?}: the thanks recorded");
        assert!(r.home_as.is_none(), "{mode:?}: a joiner never binds the home credit");
        assert_eq!(heard(&mut j, mode, 2, opening, WorkItemOp::Thank { offer, to_slot: 0, part: 0 }), [refused(ItemNote::LookAgain)], "{mode:?}: one per giver (the thanks moved the row, so the offer it was made on is gone)");
        assert_eq!(thanks_from(&j, GIVER), 1, "{mode:?}");
        let (opening, offer) = settle(&mut j);
        let Some(WorkBody::Plaque { to, .. }) = j.rc.work_body().cloned() else { panic!("{mode:?}: the body") };
        assert!(to.as_slice().is_empty(), "{mode:?}: nobody left to thank");
        assert_eq!(heard(&mut j, mode, 5, opening, WorkItemOp::Thank { offer, to_slot: 0, part: 0 }), [refused(ItemNote::LookAgain)], "{mode:?}");
        assert_eq!(thanks_from(&j, GIVER), 1, "{mode:?}");
        let (on, cell) = beside_feet(&j);
        assert_eq!(heard(&mut j, mode, 3, opening, hang(offer, on)), [(true, 0)], "{mode:?}: hung");
        assert_eq!(j.hs.server.world.get_block(cell.0, cell.1, cell.2), crate::block::RIBBON, "{mode:?}: the block is written");
        assert!(row(&j).ribbons.iter().any(|(c, g)| *c == cell && *g == person(OTHER)), "{mode:?}: and its row");
        let (opening, offer) = settle(&mut j);
        let (on2, cell2) = ([on[0], on[1], on[2] + 1], (cell.0, cell.1, cell.2 + 1));
        assert_eq!(heard(&mut j, mode, 4, opening, hang(offer, on2)), [refused(ItemNote::LookAgain)], "{mode:?}: one Ribbon per thanks");
        assert_eq!(j.hs.server.world.get_block(cell2.0, cell2.1, cell2.2), crate::block::AIR, "{mode:?}");
    }
}

/// The Ribbon goes through the ordinary edit gate for a joiner too (S9-9 carry-in item 4): Adventure, a track or a
/// cable, out of reach.
#[test]
fn a_joined_ribbon_is_refused_in_adventure_on_a_track_and_out_of_reach() {
    for mode in modes() {
        let (mut j, plaque) = rig(&format!("wt-gate-{mode:?}"), mode, Some(GIVER));
        let (opening, offer) = open_plaque(&mut j, plaque);
        let (on, cell) = beside_feet(&j);
        j.hs.server.play_mode = crate::play_mode::PlayMode::Adventure;
        assert_eq!(heard(&mut j, mode, 1, opening, hang(offer, on)), [refused(ItemNote::NoRibbonHere)], "{mode:?}: Adventure");
        j.hs.server.play_mode = crate::play_mode::PlayMode::Survival;
        j.hs.server.world.set_block(on[0], on[1], on[2], crate::rail::TRACK);
        assert_eq!(heard(&mut j, mode, 2, opening, hang(offer, on)), [refused(ItemNote::NoRibbonHere)], "{mode:?}: on a track");
        j.hs.server.world.set_block(on[0], on[1], on[2], crate::block::STONE);
        // Another person's Plot, by the joiner's own npub.
        let plot = crate::plot::PlotData::from_marker(crate::plot::PlotOwner::Npub(testing::npub(OTHER)), cell.0, 80, cell.2);
        j.hs.server.world.plots.push(plot);
        assert_eq!(heard(&mut j, mode, 9, opening, hang(offer, on)), [refused(ItemNote::NoRibbonHere)], "{mode:?}: another's Plot");
        j.hs.server.world.plots.clear();
        assert_eq!(heard(&mut j, mode, 3, opening, hang(offer, [on[0] + 20, on[1], on[2]])), [refused(ItemNote::OutOfReach)], "{mode:?}: far");
        assert_eq!(j.hs.server.world.get_block(cell.0, cell.1, cell.2), crate::block::AIR, "{mode:?}: nothing hung");
        assert!(row(&j).ribbons.iter().all(|(_, g)| *g != person(OTHER)), "{mode:?}: no row");
        assert_eq!(heard(&mut j, mode, 4, opening, hang(offer, on)), [(true, 0)], "{mode:?}: and it hangs once the gate is open");
    }
}

#[test]
fn a_joiner_with_no_key_counts_for_nothing_and_gives_one_garland_per_visit() {
    for mode in modes() {
        let (mut j, plaque) = rig(&format!("wt-keyless-{mode:?}"), mode, None);
        let (opening, offer) = open_plaque(&mut j, plaque);
        let Some(WorkBody::Plaque { may_garland, to, thanks, .. }) = j.rc.work_body().cloned() else { panic!("{mode:?}: the body") };
        assert!(may_garland, "{mode:?}: a keyless visitor may leave a garland");
        assert!(to.as_slice().is_empty() && thanks.as_slice().is_empty(), "{mode:?}: and has nobody to thank");
        let before = row(&j);
        assert_eq!(heard(&mut j, mode, 1, opening, WorkItemOp::Thank { offer, to_slot: 0, part: 0 }), [refused(ItemNote::SignInToHelp)], "{mode:?}");
        let (on, _) = beside_feet(&j);
        assert_eq!(heard(&mut j, mode, 2, opening, hang(offer, on)), [refused(ItemNote::SignInToHelp)], "{mode:?}");
        assert_eq!(row(&j), before, "{mode:?}: a keyless joiner counts for nothing");
        assert_eq!(heard(&mut j, mode, 3, opening, WorkItemOp::ThankWork), [(true, 0)], "{mode:?}: one garland");
        assert_eq!(garlands(&j), 1, "{mode:?}");
        assert_eq!(heard(&mut j, mode, 4, opening, WorkItemOp::ThankWork), [refused(ItemNote::AlreadyThanked)], "{mode:?}: once per visit");
        assert_eq!(garlands(&j), 1, "{mode:?}");
        assert_eq!(heard(&mut j, mode, 5, opening + 7, WorkItemOp::ThankWork), [refused(ItemNote::LookAgain)], "{mode:?}: under its open view only");
        assert_eq!(row(&j), before, "{mode:?}: a garland is never in the row");
        // A new visit at the slot (the next connection's attach generation): one more.
        j.hs.server.players[j.i].attach_gen += 1;
        assert_eq!(heard(&mut j, mode, 6, opening, WorkItemOp::ThankWork), [(true, 0)], "{mode:?}: a new visit gives again");
        assert_eq!(garlands(&j), 2, "{mode:?}");
        // A listed joiner thanks instead; an unlisted one gives once.
        j.hs.server.players[j.i].verified_pubkey = Some([GIVER; 32]);
        assert_eq!(heard(&mut j, mode, 7, opening, WorkItemOp::ThankWork), [refused(ItemNote::LookAgain)], "{mode:?}: on the list");
        j.hs.server.players[j.i].verified_pubkey = Some([STRANGER; 32]);
        assert_eq!(heard(&mut j, mode, 8, opening, WorkItemOp::ThankWork), [(true, 0)], "{mode:?}: an unlisted person");
        assert_eq!(heard(&mut j, mode, 9, opening, WorkItemOp::ThankWork), [refused(ItemNote::AlreadyThanked)], "{mode:?}");
        assert_eq!(garlands(&j), 3, "{mode:?}");
    }
}

#[test]
fn a_stale_offer_after_a_wash_or_restore_answers_look_again() {
    for mode in modes() {
        let (mut j, plaque) = rig(&format!("wt-stale-{mode:?}"), mode, Some(GIVER));
        let thank = |offer| WorkItemOp::Thank { offer, to_slot: 0, part: 0 };
        // A restore: the same rows, every one at a fresh revision.
        let (opening, offer) = open_plaque(&mut j, plaque);
        let saved = j.hs.server.world.works.to_saved();
        j.hs.server.world.works.install(saved);
        assert_eq!(heard(&mut j, mode, 1, opening, thank(offer)), [refused(ItemNote::LookAgain)], "{mode:?}: after a restore");
        assert_eq!(thanks_from(&j, GIVER), 0, "{mode:?}");
        // A wash (an import): the persons go, and an offer made before it goes with them.
        let (opening, offer) = settle(&mut j);
        let mut blob = crate::works::save::capture(&j.hs.server.world);
        crate::works::save::wash(&mut blob, crate::works::save::Boundary::Import);
        let washed = crate::works::save::decode(blob.as_ref().expect("the field")).expect("it decodes");
        j.hs.server.world.works.install(washed);
        assert_eq!(heard(&mut j, mode, 2, opening, thank(offer)), [refused(ItemNote::LookAgain)], "{mode:?}: after a wash");
        let on = beside_feet(&j).0;
        assert_eq!(heard(&mut j, mode, 3, opening, hang(offer, on)), [refused(ItemNote::LookAgain)], "{mode:?}: a Ribbon too");
        assert!(row(&j).thanks.is_empty() && row(&j).ribbons.is_empty(), "{mode:?}: nothing recorded");
    }
}

/// S9-10a carry-in (Codex S9-9 minor 3): a served thanks' body-bearing reply is in flight when the seat dies (the
/// server's own view lifecycle closes it and says so once) or its world changes (the client's window closes as a
/// world change closes it); arriving after, it attaches nothing.
#[test]
fn a_thanks_reply_arriving_after_death_or_world_change_attaches_nothing() {
    for mode in modes() {
        // Death: the thanks is served and its new body sent; the body dies before the client reads it.
        let (mut j, plaque) = rig(&format!("wt-death-{mode:?}"), mode, Some(GIVER));
        let (opening, offer) = open_plaque(&mut j, plaque);
        assert_eq!(heard(&mut j, mode, 1, opening, WorkItemOp::Thank { offer, to_slot: 0, part: 0 }), [(true, 0)], "{mode:?}: served");
        for _ in 0..25 {
            j.hs.tick();
        }
        let sent = j.hs.work_slots[j.i].open().map(|o| o.offer);
        assert!(sent.is_some_and(|o| o != offer), "{mode:?}: the new body went out under a new offer, unread");
        let sp = &mut j.hs.server.players[j.i];
        sp.combat.health = 0.0;
        sp.combat.dead = true;
        j.hs.tick();
        assert!(j.hs.work_slots[j.i].open().is_none(), "{mode:?}: the server's view lifecycle closed the dead seat's view");
        j.rc.poll();
        assert!(j.rc.work_target().is_none() && j.rc.work_body().is_none(), "{mode:?}: the body arrived, then the close; no window");
        assert_eq!(thanks_from(&j, GIVER), 1, "{mode:?}: the thanks itself stands");

        // A world change (S9 merge review, Codex minor 6): the client leaves the world as `GameState::leave_world`
        // tears a joined session down (the client says `Disconnect` and is dropped, unread) while the served
        // thanks' body-bearing reply is in flight. The server ends the view with the slot and sends nothing more;
        // the GPU twin `game_harness_a_joined_world_change_with_a_thanks_reply_in_flight_attaches_nothing` drives
        // `leave_world` itself.
        let (mut j, plaque) = rig(&format!("wt-change-{mode:?}"), mode, Some(GIVER));
        let (opening, offer) = open_plaque(&mut j, plaque);
        assert_eq!(heard(&mut j, mode, 1, opening, WorkItemOp::Thank { offer, to_slot: 0, part: 0 }), [(true, 0)], "{mode:?}: served");
        for _ in 0..25 {
            j.hs.tick();
        }
        assert!(j.hs.work_slots[j.i].open().is_some_and(|o| o.offer != offer), "{mode:?}: a body-bearing reply in flight");
        j.rc.disconnect();
        for _ in 0..5 {
            j.hs.tick();
        }
        assert!(j.hs.disconnected[j.i], "{mode:?}: the slot is released by the leave");
        assert!(j.hs.work_slots[j.i].open().is_none(), "{mode:?}: the server's view ended with the slot");
        assert_eq!(thanks_from(&j, GIVER), 1, "{mode:?}: the thanks itself stands");
        let src = include_str!("../world_exit.rs");
        let leave = src.find("pub(crate) fn leave_world(").expect("leave_world");
        let body = &src[leave..];
        let (visit, closed, gone) = (
            body.find("self.works_windows.new_visit();").expect("the visit ends"),
            body.find("seat.open_joined_work = None;").expect("the joined window goes"),
            body.find("if let Some(mut client) = self.remote_client.take()").expect("the client is taken and dropped"),
        );
        assert!(visit < gone && closed < gone, "{mode:?}: the window and the visit end before the client is dropped");
    }
}

/// S9-10a carry-in (Codex S9-9 major 4): a Strict `HangRibbon` queued behind a spent item budget keeps the view it
/// was made under past the client's `Close` at the next sync, is judged on it and hangs; the view then ends.
#[test]
fn a_queued_strict_ribbon_keeps_its_view_past_the_close() {
    let mode = crate::action_identity::InventoryMode::Strict;
    let (mut j, plaque) = rig("wt-queued-ribbon", mode, Some(GIVER));
    let (opening, offer) = open_plaque(&mut j, plaque);
    let (on, cell) = beside_feet(&j);
    for seq in 1..=6 {
        send_op(&mut j, mode, seq, opening, WorkItemOp::RaiseLetGo);
    }
    send_op(&mut j, mode, 7, opening, hang(offer, on));
    j.rc.close_work();
    j.hs.tick();
    assert!(j.hs.work_slots[j.i].open().is_some(), "the Close waits for the queued ops under its opening");
    for _ in 0..10 {
        j.pump();
    }
    assert_eq!(j.hs.server.world.get_block(cell.0, cell.1, cell.2), crate::block::RIBBON, "the queued Ribbon hung");
    assert!(row(&j).ribbons.iter().any(|(c, g)| *c == cell && *g == person(OTHER)));
    assert!(j.hs.work_slots[j.i].open().is_none(), "and the view ended once it was judged");
    assert!(j.rc.work_target().is_none(), "the client's window stays closed");
}

/// S9-10a carry-in (Codex S9-9 minor 1): a replacement Work under a new Place incarnation at the same plaque cell
/// closes the open opening (told once, `None`), never shows under it.
#[test]
fn a_new_incarnation_under_an_open_view_closes_the_opening() {
    for mode in modes() {
        let (mut j, plaque) = rig(&format!("wt-incarnation-{mode:?}"), mode, Some(GIVER));
        let _ = open_plaque(&mut j, plaque);
        let mut saved = j.hs.server.world.works.to_saved();
        for r in &mut saved.works {
            r.incarnation += 1;
        }
        j.hs.server.world.works.install(saved);
        for _ in 0..30 {
            j.pump();
        }
        assert!(j.hs.work_slots[j.i].open().is_none(), "{mode:?}: the opening closed");
        assert!(j.rc.work_target().is_none() && j.rc.work_body().is_none(), "{mode:?}: and the client was told");
    }
}
