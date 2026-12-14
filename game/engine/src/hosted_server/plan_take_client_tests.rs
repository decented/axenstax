//! Tier 3 S6b-1 (B6) — the joined client's take on rig D: a real `RemoteClient` reads and verifies a real host's
//! plaque, `PlanTakes` decides the take each frame against a seat window (`PlayerSlot`), the request goes to the
//! host, and its outcome and grant come back through the record. Sign-ins are a test publication of each test's
//! own, so nothing here moves the game's.

use super::*;
use crate::item::{Item, ItemStack};
use crate::joiner_actions::JoinerActions;
use crate::plan_take_client::{Answered, Gate, GrantFate, PlanTakes, COPY_RECORD_TICKS};
use crate::player_slot::PlayerSlot;
use crate::remote_client::RequestOutcome;
use crate::signet::native_signer::{Binding, Checked, Provenance, Publication};

const OFFER_LIFE: u64 = 600;

fn paper() -> Item {
    Item::Block(crate::block::BLUEPRINT_PAPER)
}

fn window(papers: u8) -> PlayerSlot {
    let mut s = PlayerSlot::new(0, glam::Vec3::ZERO, 1.0);
    if papers > 0 {
        s.inventory.set_slot(3, Some(ItemStack { item: paper(), count: papers }));
    }
    s
}

fn papers(s: &PlayerSlot) -> u32 {
    s.inventory.slots_iter().flatten().filter(|st| st.item == paper()).map(|st| u32::from(st.count)).sum()
}

/// A sign-in publication of the test's own, signed in as a fresh persona.
fn signed_in(publication: &'static Publication) -> [u8; 32] {
    let pk = nostr::Keys::generate().public_key();
    publication.publish(Binding { owner: pk.to_hex(), session: None, provenance: Provenance::Challenged });
    pk.to_bytes()
}

fn now_checked(publication: &'static Publication) -> Checked {
    Checked::on(publication, publication.generation())
}

/// Read the plaque at `cell` with the client's own read (its own acks) until its body is verified, under
/// `generation`.
fn verify(hs: &mut HostedServer, a: &mut Reader, cell: (i32, i32, i32), generation: u64, opening: u64) {
    a.client_acks_only();
    assert!(a.j.rc.open_plan_read_in([cell.0, cell.1, cell.2], None, generation, opening));
    for _ in 0..300 {
        run(hs, &mut [&mut *a], 1);
        if a.j.rc.plan_read().verified().is_some() {
            return;
        }
    }
    panic!("the read was not verified");
}

/// The take a gate says to send, sent as the game sends it (recorded in `ledger`, then the request).
fn send(a: &mut Reader, takes: &mut PlanTakes, ledger: &mut JoinerActions, gate: Gate) -> u32 {
    assert!(matches!(gate, Gate::Send), "expected a take to send, got {gate:?}");
    let now = a.j.rc.next_input_seq();
    takes
        .dispatch(now, |pending, action| {
            let hand = pending.hand;
            let seq = ledger.record(pending, now);
            a.j.rc.send_request(crate::remote_client::Request::Item(protocol::ItemActionPacket { seq, action, events_applied: 0, hand }));
            Some(seq)
        })
        .expect("sent")
}

fn outcome(a: &Reader, seq: u32) -> protocol::ItemActionOutcomePacket {
    a.j.rc
        .pending_outcomes
        .iter()
        .find_map(|o| match o {
            RequestOutcome::Item(out) if out.seq == seq => Some(out.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("take {seq} was answered"))
}

struct Take {
    _g: WorldsRootGuard,
    hs: HostedServer,
    a: Reader,
    cell: (i32, i32, i32),
    takes: PlanTakes,
    ledger: JoinerActions,
    slot: PlayerSlot,
}

/// A paid plaque read and verified by a seat holding `papers` paper on both sides.
fn ready(tag: &str, publication: &'static Publication, papers: u8) -> Take {
    let (g, mut hs, mut a, cell, _) = setup(tag, &typed_plan(3));
    if papers > 0 {
        hs.server.players[a.j.slot].inventory.set_slot(3, Some(ItemStack { item: paper(), count: papers }));
    }
    // The seat's plaque window is open at the plaque, and the read is made in that opening.
    let mut slot = window(papers);
    slot.open_plaque(cell);
    verify(&mut hs, &mut a, cell, publication.generation(), slot.plaque_opening);
    Take { _g: g, hs, a, cell, takes: PlanTakes::default(), ledger: JoinerActions::default(), slot }
}

impl Take {
    fn gate(&mut self, publication: &'static Publication, _persona: Option<[u8; 32]>, ready: bool) -> Gate {
        let now = self.a.j.rc.next_input_seq();
        self.takes.try_take(self.a.j.rc.plan_read_mut(), &self.slot, &self.ledger, ready, now_checked(publication), now, OFFER_LIFE)
    }
    fn marker(&self) -> [u8; 32] {
        self.a.j.rc.plan_read().verified().map(|v| v.quote.marker).expect("verified")
    }
}

#[test]
fn a_paid_take_is_stored_sent_answered_paid_for_and_granted_from_the_record() {
    static P: Publication = Publication::new();
    let persona = signed_in(&P);
    let mut t = ready("take-e2e", &P, 2);
    let marker = t.marker();
    assert!(!t.a.j.rc.plan_read().verified().unwrap().quote.free, "a paid plaque");
    assert!(!crate::plan_store::on_disk(marker), "nothing stored by the read");
    let gate = t.gate(&P, Some(persona), true);
    assert!(crate::plan_store::on_disk(marker), "stored just before the take is sent");
    let seq = send(&mut t.a, &mut t.takes, &mut t.ledger, gate);
    assert!(t.takes.busy());
    run(&mut t.hs, &mut [&mut t.a], 1);
    let out = outcome(&t.a, seq);
    assert!(out.accepted, "{out:?}");
    let root = crate::save::worlds_root();
    assert_eq!(t.takes.on_outcome(&out, &mut t.slot, &root), Answered::Accepted { paper: 1, folio: true });
    assert_eq!(papers(&t.slot), 1, "one paper taken");
    let folio = crate::folio::load(&root, crate::persona_store::Owner::Persona(persona));
    assert!(folio.entries().iter().any(|e| e.marker == marker && e.mark.is_none()), "an unmarked folio entry");
    let grant = t.a.grants.lock().unwrap().drain(..).find(|g| g.window_event == out.window_event + 1).expect("the grant");
    match t.takes.on_grant(&grant) {
        GrantFate::Plan(body) => assert_eq!(crate::plan::marker(&body), marker, "resolved from the record"),
        other => panic!("{other:?}"),
    }
    assert!(!t.takes.busy());
}

#[test]
fn a_take_waits_for_the_window_then_stops_at_the_offers_life() {
    static P: Publication = Publication::new();
    let mut t = ready("take-wait", &P, 1);
    assert!(matches!(t.gate(&P, None, false), Gate::Wait), "not ready: it waits");
    assert!(t.a.j.rc.plan_read().verified().is_some(), "the body still waits");
    let at = t.a.j.rc.plan_read().verified().unwrap().at;
    let now = at + OFFER_LIFE + 1;
    let gate = t.takes.try_take(t.a.j.rc.plan_read_mut(), &t.slot, &t.ledger, false, now_checked(&P), now, OFFER_LIFE);
    assert!(matches!(gate, Gate::Stop(w) if w == crate::plan_copy::CopyRefusal::LookAgain.words()), "{gate:?}");
    assert!(t.a.j.rc.plan_read().verified().is_none());
}

#[test]
fn a_paid_take_with_no_paper_stops_and_stores_nothing() {
    static P: Publication = Publication::new();
    let mut t = ready("take-paperless", &P, 0);
    let marker = t.marker();
    let gate = t.gate(&P, None, true);
    assert!(matches!(gate, Gate::Stop(w) if w == crate::plan_copy::CopyRefusal::NoPaper.words()), "{gate:?}");
    assert!(!crate::plan_store::on_disk(marker));
}

#[test]
fn a_sign_in_change_before_or_after_the_write_sends_nothing_and_leaves_nothing() {
    static P: Publication = Publication::new();
    let mut t = ready("take-gen", &P, 1);
    let marker = t.marker();
    // Moved before the take: stopped at once.
    let mut u = ready("take-gen-2", &P, 1);
    signed_in(&P);
    let gate = u.gate(&P, None, true);
    assert!(matches!(gate, Gate::Stop(w) if w == crate::plan_copy::CopyRefusal::LookAgain.words()), "{gate:?}");
    // Moved between the write and the send (Round 2 fix 5): the file it wrote goes, nothing is sent.
    let mut t2 = ready("take-gen-3", &P, 1);
    let marker2 = t2.marker();
    P.before_commit_for_test("plan copy take", || {
        P.clear();
        signed_in(&P);
    });
    let gate = t2.gate(&P, None, true);
    assert!(matches!(gate, Gate::Send), "{gate:?}");
    let sent = t2.takes.dispatch(1, |_, _| Some(1));
    assert_eq!(sent, Err(crate::plan_copy::CopyRefusal::LookAgain.words()), "checked at the send");
    assert!(!crate::plan_store::on_disk(marker2), "the body it wrote is gone");
    assert!(!t2.takes.busy());
    let _ = (&mut t, marker);
}

#[test]
fn a_sign_in_change_before_the_folio_writes_no_entry() {
    static P: Publication = Publication::new();
    let persona = signed_in(&P);
    let mut t = ready("take-folio-gen", &P, 1);
    let marker = t.marker();
    let gate = t.gate(&P, Some(persona), true);
    let seq = send(&mut t.a, &mut t.takes, &mut t.ledger, gate);
    run(&mut t.hs, &mut [&mut t.a], 1);
    let out = outcome(&t.a, seq);
    P.before_commit_for_test("plan copy folio", || {
        signed_in(&P);
    });
    let root = crate::save::worlds_root();
    assert_eq!(t.takes.on_outcome(&out, &mut t.slot, &root), Answered::Accepted { paper: 1, folio: false });
    let folio = crate::folio::load(&root, crate::persona_store::Owner::Persona(persona));
    assert!(!folio.entries().iter().any(|e| e.marker == marker), "no entry under another sign-in");
}

#[test]
fn a_failed_store_sends_nothing() {
    static P: Publication = Publication::new();
    let mut t = ready("take-store-fails", &P, 1);
    let _fault = crate::fsync::tests::fail_directory_on_match(&crate::plan_store::root_for_test(), 1);
    let gate = t.gate(&P, None, true);
    assert!(matches!(gate, Gate::Stop(w) if w == crate::plan_copy::CopyRefusal::NotSaved.words()), "{gate:?}");
    assert!(!t.takes.busy());
}

#[test]
fn a_remembered_body_whose_file_has_gone_is_written_again() {
    let _g = crate::save::WorldsRootGuard::new("take-warm-cache");
    let body = crate::plan_copy::canonical_copy(&crate::plan_wash::washed(&typed_plan(2)));
    let marker = crate::plan::marker(&body);
    assert_eq!(crate::plan_store::ensure_stored(&body), Ok(crate::plan_store::Stored::Wrote));
    assert_eq!(crate::plan_store::ensure_stored(&body), Ok(crate::plan_store::Stored::Already));
    std::fs::remove_file(crate::plan_store::root_for_test().join(hex::encode(marker))).unwrap();
    assert_eq!(crate::plan_store::ensure_stored(&body), Ok(crate::plan_store::Stored::Wrote), "the warm cache is not the file");
    assert!(crate::plan_store::on_disk(marker));
}

#[test]
fn the_paper_taken_is_wherever_it_is_at_the_outcome() {
    static P: Publication = Publication::new();
    let mut t = ready("take-paper-moved", &P, 1);
    let gate = t.gate(&P, None, true);
    let seq = send(&mut t.a, &mut t.takes, &mut t.ledger, gate);
    // The paper moves after the press, before the answer.
    let st = t.slot.inventory.slot(3).cloned();
    t.slot.inventory.set_slot(3, None);
    t.slot.inventory.set_slot(20, st);
    run(&mut t.hs, &mut [&mut t.a], 1);
    let out = outcome(&t.a, seq);
    let root = crate::save::worlds_root();
    assert!(matches!(t.takes.on_outcome(&out, &mut t.slot, &root), Answered::Accepted { paper: 1, .. }));
    assert_eq!(papers(&t.slot), 0, "taken from where it went");
}

#[test]
fn the_record_survives_its_ledger_entry_being_evicted() {
    static P: Publication = Publication::new();
    let mut t = ready("take-evicted", &P, 1);
    let gate = t.gate(&P, None, true);
    let seq = send(&mut t.a, &mut t.takes, &mut t.ledger, gate);
    for _ in 0..200 {
        t.ledger.unanswered();
        // Requests that claim an item, as the take does: the ledger forgets the oldest, the take, to make room.
        t.ledger.record(crate::joiner_actions::Pending { kind: crate::joiner_actions::Asked::Eat, mob: None, hotbar_slot: 0, held: Some(Item::Block(crate::block::DIRT)), hand: crate::hands::Hand::Main }, 1);
    }
    assert!(t.ledger.take(seq).is_none(), "the ledger forgot it");
    run(&mut t.hs, &mut [&mut t.a], 1);
    let out = outcome(&t.a, seq);
    let root = crate::save::worlds_root();
    assert!(matches!(t.takes.on_outcome(&out, &mut t.slot, &root), Answered::Accepted { paper: 1, .. }), "the record pays it");
    assert_eq!(papers(&t.slot), 0);
}

#[test]
fn a_grant_at_the_records_event_naming_another_marker_is_dropped() {
    static P: Publication = Publication::new();
    let mut t = ready("take-foreign", &P, 1);
    let gate = t.gate(&P, None, true);
    let seq = send(&mut t.a, &mut t.takes, &mut t.ledger, gate);
    run(&mut t.hs, &mut [&mut t.a], 1);
    let out = outcome(&t.a, seq);
    let root = crate::save::worlds_root();
    let _ = t.takes.on_outcome(&out, &mut t.slot, &root);
    let mut grant = t.a.grants.lock().unwrap().drain(..).find(|g| g.window_event == out.window_event + 1).expect("the grant");
    let real = grant.clone();
    grant.full_item = protocol::WireItem::Plan { marker: [0x77; 32], developed: true };
    assert_eq!(t.takes.on_grant(&grant), GrantFate::Drop, "another marker at its event is dropped");
    assert_eq!(t.takes.on_grant(&real), GrantFate::NotOurs, "and the record is done");
}

#[test]
fn a_refusal_removes_the_body_only_its_take_wrote() {
    static P: Publication = Publication::new();
    let mut t = ready("take-refused", &P, 1);
    let marker = t.marker();
    let gate = t.gate(&P, None, true);
    let seq = send(&mut t.a, &mut t.takes, &mut t.ledger, gate);
    assert!(crate::plan_store::on_disk(marker));
    // The plaque goes before the host reads the take: LookAgain.
    t.hs.server.world.set_block(t.cell.0, t.cell.1, t.cell.2, crate::block::AIR);
    run(&mut t.hs, &mut [&mut t.a], 1);
    let out = outcome(&t.a, seq);
    assert!(!out.accepted);
    let root = crate::save::worlds_root();
    assert_eq!(t.takes.on_outcome(&out, &mut t.slot, &root), Answered::Refused(crate::plan_copy::CopyRefusal::LookAgain.words()));
    assert!(!crate::plan_store::on_disk(marker), "the body only this take wrote is removed");
    assert_eq!(crate::plan_store::sent_pins(Some(marker)), 0, "and its pin");
    assert_eq!(papers(&t.slot), 1, "nothing paid");
}

#[test]
fn a_refusal_dropped_at_the_receive_cap_is_cleared_by_the_records_own_time() {
    static P: Publication = Publication::new();
    let mut t = ready("take-dropped", &P, 1);
    let marker = t.marker();
    let gate = t.gate(&P, None, true);
    let seq = send(&mut t.a, &mut t.takes, &mut t.ledger, gate);
    t.hs.server.world.set_block(t.cell.0, t.cell.1, t.cell.2, crate::block::AIR);
    // 300 unnumbered carriers ahead of the take's answer, in the same poll: the cap keeps 256.
    let slot = t.a.j.slot;
    for k in 0..300u32 {
        let out = protocol::ItemActionOutcomePacket { seq: 50_000 + k, accepted: false, consume_held: 0, note: 0, window_event: 0, wear_held: false, bite_after: 0 };
        t.hs.transports[slot].send_to_client(&protocol::serialize_packet(PacketType::ItemActionOutcome, &out));
    }
    t.a.j.ack();
    t.hs.tick();
    t.a.j.take_in();
    assert!(!t.a.j.rc.pending_outcomes.iter().any(|o| matches!(o, RequestOutcome::Item(out) if out.seq == seq)), "the refusal was dropped at the cap");
    let sent = t.a.j.rc.next_input_seq();
    t.takes.frame(sent + COPY_RECORD_TICKS / 2, t.a.j.rc.connection_serial());
    assert!(t.takes.busy(), "the record waits a while");
    t.takes.frame(sent + COPY_RECORD_TICKS + 2, t.a.j.rc.connection_serial());
    assert!(!t.takes.busy(), "then lets the window go by itself");
    // Fix round (B4-B9 review): a lapsed record keeps its body file and its count, since an accepted answer
    // may still come late and its Plan is found on a rejoin by that file.
    assert!(crate::plan_store::on_disk(marker), "the body stays while the take may still be answered");
    assert_eq!(crate::plan_store::sent_pins(Some(marker)), 1, "and stays pinned");
}

/// Fix round (B4-B9 review, blocker) — a take accepted after its record's own time ran out (the outcome is
/// numbered and arrives late) still pays its paper at its event, and the grant that follows is the record's
/// body: never a free Plan, never a stub. The window is free for another take meanwhile.
#[test]
fn a_take_accepted_after_the_records_time_still_pays_and_is_granted_from_its_body() {
    static P: Publication = Publication::new();
    let mut t = ready("take-late", &P, 1);
    let marker = t.marker();
    let gate = t.gate(&P, None, true);
    let seq = send(&mut t.a, &mut t.takes, &mut t.ledger, gate);
    let sent = t.a.j.rc.next_input_seq();
    t.takes.frame(sent + COPY_RECORD_TICKS + 2, t.a.j.rc.connection_serial());
    assert!(!t.takes.busy(), "past its time the record no longer holds the window");
    run(&mut t.hs, &mut [&mut t.a], 1);
    let out = outcome(&t.a, seq);
    assert!(out.accepted && out.consume_held == 1, "{out:?}");
    let root = crate::save::worlds_root();
    assert!(matches!(t.takes.on_outcome(&out, &mut t.slot, &root), Answered::Accepted { paper: 1, .. }), "the late outcome is the record's");
    assert_eq!(papers(&t.slot), 0, "the paper the host took is taken here too");
    let grant = t.a.grants.lock().unwrap().drain(..).find(|g| g.window_event == out.window_event + 1).expect("the grant");
    match t.takes.on_grant(&grant) {
        GrantFate::Plan(body) => assert_eq!(crate::plan::marker(&body), marker, "from the record's body"),
        other => panic!("{other:?}"),
    }
    assert!(crate::plan_store::on_disk(marker), "and its body is on this computer for a rejoin");
}

/// Fix round (B4-B9 review) — the take is made only in the window opening the read was made in: a window
/// closed after the last chunk was checked (Escape between two frames) takes nothing, and neither does one closed
/// and opened again at the same plaque. Nothing is stored and no paper is spent.
#[test]
fn a_window_closed_or_reopened_after_the_body_is_checked_takes_nothing() {
    static P: Publication = Publication::new();
    let mut t = ready("take-closed", &P, 1);
    let marker = t.marker();
    t.slot.close_plaque();
    let gate = t.gate(&P, None, true);
    assert!(!matches!(gate, Gate::Send { .. }), "closed: {gate:?}");
    assert!(!crate::plan_store::on_disk(marker), "nothing stored");
    assert!(!t.takes.busy());
    let mut u = ready("take-reopened", &P, 1);
    let cell = u.cell;
    u.slot.close_plaque();
    u.slot.open_plaque(cell);
    let gate = u.gate(&P, None, true);
    assert!(!matches!(gate, Gate::Send { .. }), "closed and opened again at the same plaque: {gate:?}");
    assert!(!u.takes.busy());
    assert_eq!(papers(&u.slot), 1);
}

/// Fix round (B4-B9 review) — the sign-in check covers the send itself: a sign-in published between the
/// frame's last look and the send (here at the very entry of the send's commit) sends nothing, pays nothing and
/// frees the window; and a take that is no longer ready at the send (its edits went unsent, the link parked)
/// is not sent either.
#[test]
fn a_sign_in_or_readiness_change_at_the_send_itself_sends_nothing() {
    static P: Publication = Publication::new();
    let mut t = ready("take-dispatch-gen", &P, 1);
    assert!(matches!(t.gate(&P, None, true), Gate::Send));
    P.before_commit_for_test("plan copy take", || {
        signed_in(&P);
    });
    let mut called = false;
    let sent = t.takes.dispatch(5, |_, _| {
        called = true;
        Some(1)
    });
    assert!(!called, "nothing is put on the link under another sign-in");
    assert_eq!(sent, Err(crate::plan_copy::CopyRefusal::LookAgain.words()));
    assert!(!t.takes.busy(), "the window is free again");
    run(&mut t.hs, &mut [&mut t.a], 2);
    assert!(!t.a.j.rc.pending_outcomes.iter().any(|o| matches!(o, RequestOutcome::Item(_))), "the host heard no take");
    assert_eq!(papers(&t.slot), 1);

    let mut u = ready("take-dispatch-ready", &P, 1);
    assert!(matches!(u.gate(&P, None, true), Gate::Send));
    let sent = u.takes.dispatch(5, |_, _| None);
    assert!(sent.is_err(), "not ready at the send: not sent");
    assert!(!u.takes.busy());
}

/// Fix round (B4-B9 review) — a record ends with its connection: an accepted take still waiting for its grant
/// when the link goes (world exit, or a new connection seen at the frame) is dropped, so a later connection's
/// grant at the same event number is never taken for it, and the window is free for another take.
#[test]
fn a_records_connection_ending_drops_it_and_its_grant_is_never_awaited_again() {
    static P: Publication = Publication::new();
    let root = crate::save::worlds_root();
    for (tag, by_frame) in [("take-exit", false), ("take-new-link", true)] {
        let mut t = ready(tag, &P, 1);
        let conn = t.a.j.rc.connection_serial();
        t.takes.frame(0, conn);
        let gate = t.gate(&P, None, true);
        let seq = send(&mut t.a, &mut t.takes, &mut t.ledger, gate);
        run(&mut t.hs, &mut [&mut t.a], 1);
        let out = outcome(&t.a, seq);
        assert!(matches!(t.takes.on_outcome(&out, &mut t.slot, &root), Answered::Accepted { .. }));
        assert!(t.takes.busy(), "{tag}: waiting for its grant");
        if by_frame {
            t.takes.frame(1, conn + 1_000);
        } else {
            t.takes.end_connection();
        }
        assert!(!t.takes.busy(), "{tag}: gone with its connection");
        let grant = t.a.grants.lock().unwrap().drain(..).find(|g| g.window_event == out.window_event + 1).expect("the grant");
        assert_eq!(t.takes.on_grant(&grant), GrantFate::NotOurs, "{tag}: another connection's grant is its own");
    }
}

/// Fix round (B4-B9 review) — the Plan store is shared by every copy of the game on this computer: a body file
/// another copy's accepted take holds (it is marked held there) is never removed by this copy's refused take,
/// though this take wrote it.
#[test]
fn a_refused_take_leaves_a_body_another_copy_of_the_game_holds() {
    static P: Publication = Publication::new();
    let mut t = ready("take-shared-file", &P, 1);
    let body = t.a.j.rc.plan_read().verified().unwrap().body.clone();
    let marker = t.marker();
    let gate = t.gate(&P, None, true);
    let seq = send(&mut t.a, &mut t.takes, &mut t.ledger, gate);
    assert!(crate::plan_store::on_disk(marker), "this take wrote it");
    // Another copy of the game takes the same copy and is accepted.
    crate::plan_store::keep_held(&body).expect("held");
    t.hs.server.world.set_block(t.cell.0, t.cell.1, t.cell.2, crate::block::AIR);
    run(&mut t.hs, &mut [&mut t.a], 1);
    let out = outcome(&t.a, seq);
    assert!(!out.accepted);
    let root = crate::save::worlds_root();
    assert!(matches!(t.takes.on_outcome(&out, &mut t.slot, &root), Answered::Refused(_)));
    assert!(crate::plan_store::on_disk(marker), "the file the other copy holds stays");
    assert_eq!(crate::plan_store::resolve(marker).map(|b| crate::plan::marker(&b)), Some(marker), "and still resolves");
    assert_eq!(crate::plan_store::sent_pins(Some(marker)), 0, "its pin went");
}

/// Fix round (B4-B9 review), with fix round 2 — a body file whose folder sync failed after it was renamed into
/// place was never sent for: the take is not sent, and the file is cleared at once (it fills no cap).
#[cfg(unix)]
#[test]
fn a_body_file_whose_folder_sync_failed_is_cleared() {
    static P: Publication = Publication::new();
    let mut t = ready("take-sync-fails", &P, 1);
    let marker = t.marker();
    std::fs::create_dir_all(crate::plan_store::root_for_test()).unwrap();
    let _fault = crate::fsync::tests::fail_directory_on_match(&crate::plan_store::root_for_test(), 1);
    let gate = t.gate(&P, None, true);
    assert!(matches!(gate, Gate::Stop(w) if w == crate::plan_copy::CopyRefusal::NotSaved.words()), "{gate:?}");
    assert!(!crate::plan_store::on_disk(marker), "cleared at once");
    assert_eq!(crate::plan_store::sent_pins(Some(marker)), 0, "nothing pinned");
}

/// Fix round (B4-B9 review) — a retry checks the file already there rather than trusting that one exists: a
/// damaged or foreign body under the marker's name is written again.
#[test]
fn a_damaged_body_file_is_written_again() {
    let _g = crate::save::WorldsRootGuard::new("take-damaged-file");
    let body = crate::plan_copy::canonical_copy(&crate::plan_wash::washed(&typed_plan(2)));
    let marker = crate::plan::marker(&body);
    let path = crate::plan_store::root_for_test().join(hex::encode(marker));
    std::fs::create_dir_all(crate::plan_store::root_for_test()).unwrap();
    std::fs::write(&path, b"broken").unwrap();
    assert_eq!(crate::plan_store::ensure_stored(&body), Ok(crate::plan_store::Stored::Wrote), "the damaged file is not trusted");
    assert_eq!(crate::plan_store::resolve(marker).map(|b| crate::plan::marker(&b)), Some(marker));
}

/// Fix round 2 (recheck) — a design of its own for take `k` (a different second block, so a different copy).
fn design(k: usize) -> PlanData {
    let mut p = typed_plan(3);
    let blocks = [crate::block::DIRT, crate::block::SAND, crate::block::COBBLESTONE, crate::block::GRAVEL, crate::block::GLASS, crate::block::OAK_LOG];
    p.cells[1].block_id = blocks[k % blocks.len()];
    p
}

/// Fix round 2 (recheck, blocker) — a take that was SENT and not answered is an uncertain commit: the host may
/// have taken the paper and granted the Plan. When its connection ends (a dropped link or world exit) before the
/// answer is applied, its body file stays on this computer, so the Plan the host saved is found on a rejoin.
#[test]
fn a_sent_take_whose_connection_ends_unanswered_keeps_its_body() {
    static P: Publication = Publication::new();
    let mut t = ready("take-uncertain", &P, 1);
    let marker = t.marker();
    let gate = t.gate(&P, None, true);
    let seq = send(&mut t.a, &mut t.takes, &mut t.ledger, gate);
    run(&mut t.hs, &mut [&mut t.a], 1);
    assert!(outcome(&t.a, seq).accepted, "the host committed it");
    // The link goes before the client applies the answer.
    t.takes.end_connection();
    assert!(crate::plan_store::on_disk(marker), "the possibly paid body stays");
    assert_eq!(crate::plan_store::resolve(marker).map(|b| crate::plan::marker(&b)), Some(marker), "and resolves on a rejoin");
    // The Plan in the bag on the rejoin settles it: held for good, no longer pinned as sent.
    crate::plan_store::settle_present(marker);
    assert!(crate::plan_store::is_held(marker));
    assert_eq!(crate::plan_store::sent_pins(Some(marker)), 0);
}

/// Fix round 2 (recheck) — lapsed takes never lock out the next one: after several takes whose answers never
/// came (each lapsed, its body kept since it may be paid for), another take still goes, and no body of theirs
/// was removed.
#[test]
fn lapsed_takes_never_lock_out_another_and_keep_their_bodies() {
    static P: Publication = Publication::new();
    let mut t = ready("take-lapsed-many", &P, 6);
    let mut markers = Vec::new();
    let mut at = 0;
    for k in 0..5 {
        if k > 0 {
            plaque(&mut t.hs, t.cell, &design(k));
            verify(&mut t.hs, &mut t.a, t.cell, P.generation(), t.slot.plaque_opening);
        }
        markers.push(t.marker());
        let gate = t.gate(&P, None, true);
        assert!(matches!(gate, Gate::Send), "take {k} goes: {gate:?}");
        let _ = send(&mut t.a, &mut t.takes, &mut t.ledger, gate);
        at += COPY_RECORD_TICKS + 2;
        t.takes.frame(t.a.j.rc.next_input_seq() + at, t.a.j.rc.connection_serial());
        assert!(!t.takes.busy(), "take {k} lapsed");
    }
    for m in markers {
        assert!(crate::plan_store::on_disk(m), "a lapsed take's body is never removed");
    }
}

/// Fix round 2 (recheck) — a body file whose folder sync failed is never trusted: the next take of it syncs the
/// folder again before it goes (here that sync fails too, so nothing goes).
#[cfg(unix)]
#[test]
fn a_failed_folder_sync_is_retried_before_a_take_goes() {
    static P: Publication = Publication::new();
    let mut t = ready("take-sync-retry", &P, 1);
    std::fs::create_dir_all(crate::plan_store::root_for_test()).unwrap();
    let fault = crate::fsync::tests::fail_directory_on_match(&crate::plan_store::root_for_test(), 1);
    let gate = t.gate(&P, None, true);
    assert!(matches!(gate, Gate::Stop(w) if w == crate::plan_copy::CopyRefusal::NotSaved.words()), "{gate:?}");
    drop(fault);
    let cell = t.cell;
    verify(&mut t.hs, &mut t.a, cell, P.generation(), t.slot.plaque_opening);
    let _fault = crate::fsync::tests::fail_directory_on_match(&crate::plan_store::root_for_test(), 1);
    let gate = t.gate(&P, None, true);
    assert!(matches!(gate, Gate::Stop(w) if w == crate::plan_copy::CopyRefusal::NotSaved.words()), "the sync is tried again: {gate:?}");
    assert!(!t.takes.busy());
}

/// Fix round 2 (recheck) — a file already there whose folder sync never succeeded: `ensure_stored` syncs the
/// folder on every call, so a failed sync is an error, never `Already`.
#[cfg(unix)]
#[test]
fn ensure_stored_syncs_the_folder_even_for_a_file_already_there() {
    let _g = crate::save::WorldsRootGuard::new("take-already-sync");
    let body = crate::plan_copy::canonical_copy(&crate::plan_wash::washed(&design(1)));
    assert_eq!(crate::plan_store::ensure_stored(&body), Ok(crate::plan_store::Stored::Wrote));
    let _fault = crate::fsync::tests::fail_directory_on_match(&crate::plan_store::root_for_test(), 1);
    assert!(crate::plan_store::ensure_stored(&body).is_err(), "Already only once the folder is synced");
}

/// Fix round 2 (recheck) — an accepted take whose held mark could not be written keeps its body pinned (counted,
/// never confirmed) and the mark is written again at a later frame, even after the connection ended.
#[cfg(unix)]
#[test]
fn an_accepted_takes_failed_hold_mark_is_retried() {
    static P: Publication = Publication::new();
    let mut t = ready("take-hold-retry", &P, 1);
    let marker = t.marker();
    let gate = t.gate(&P, None, true);
    let seq = send(&mut t.a, &mut t.takes, &mut t.ledger, gate);
    run(&mut t.hs, &mut [&mut t.a], 1);
    let out = outcome(&t.a, seq);
    let root = crate::save::worlds_root();
    {
        let _fault = crate::fsync::tests::fail_directory_on_match(&crate::plan_store::root_for_test(), 1);
        assert!(matches!(t.takes.on_outcome(&out, &mut t.slot, &root), Answered::Accepted { .. }));
    }
    assert!(!crate::plan_store::is_held(marker), "the mark failed");
    assert_eq!(crate::plan_store::sent_pins(Some(marker)), 1, "so the body stays pinned");
    t.takes.end_connection();
    t.takes.frame(1, t.a.j.rc.connection_serial());
    assert!(crate::plan_store::is_held(marker), "the mark is written again");
    assert_eq!(crate::plan_store::sent_pins(Some(marker)), 0, "and the pin goes once it is");
}

/// Fix round 2 (recheck) — sent pins are bounded: past the bound the oldest pin's body is kept for good (held),
/// never removed, so the count of pins stays bounded and nothing possibly paid for is lost.
#[test]
fn sent_pins_are_bounded_by_keeping_the_oldest_for_good() {
    let _g = crate::save::WorldsRootGuard::new("take-pin-bound");
    let bodies: Vec<PlanData> = (0..12)
        .map(|k| {
            let mut p = design(k);
            p.cells[0].block_id = [crate::block::STONE, crate::block::DIRT][k / 6];
            crate::plan_copy::canonical_copy(&crate::plan_wash::washed(&p))
        })
        .collect();
    for b in &bodies {
        crate::plan_store::pin_sent(b).expect("pinned");
    }
    assert!(crate::plan_store::sent_pins(None) <= crate::plan_store::MAX_SENT_PINS, "bounded: {}", crate::plan_store::sent_pins(None));
    for b in &bodies {
        let m = crate::plan::marker(b);
        assert!(crate::plan_store::on_disk(m), "nothing removed");
        assert!(crate::plan_store::is_held(m) || crate::plan_store::sent_pins(Some(m)) == 1, "each pinned or held");
    }
    assert!(crate::plan_store::is_held(crate::plan::marker(&bodies[0])), "the oldest is kept for good");
}

/// Fix round 3 (recheck blocker) — the store folder's own entry in its parent is part of what must be durable
/// before a take goes: a first creation whose parent sync failed is tried again, and every take syncs the parent
/// (a store made by an earlier run whose parent sync failed is never trusted either).
#[cfg(unix)]
#[test]
fn a_failed_first_store_parent_sync_is_retried_before_a_take_goes() {
    let _g = crate::save::WorldsRootGuard::new("take-parent-sync");
    let body = crate::plan_copy::canonical_copy(&crate::plan_wash::washed(&design(3)));
    let root = crate::plan_store::root_for_test();
    let _ = std::fs::remove_dir_all(&root);
    let parent = root.parent().unwrap().to_path_buf();
    let fault = crate::fsync::tests::fail_directory_on_match(&parent, 1);
    assert!(crate::plan_store::pin_sent(&body).is_err(), "the first creation's parent sync failed");
    assert!(root.is_dir(), "the folder itself was made");
    assert!(crate::plan_store::pin_sent(&body).is_err(), "the parent sync is tried again, never skipped");
    drop(fault);
    assert!(crate::plan_store::pin_sent(&body).is_ok(), "and once it succeeds the take may go");
    // A store already there (an earlier run's, its parent sync unknown): the parent is synced at every take.
    let _fault = crate::fsync::tests::fail_directory_on_match(&parent, 1);
    assert!(crate::plan_store::pin_sent(&body).is_err(), "the parent is synced at every take");
}

/// Fix round 3 (recheck minor) — a pin renamed into place whose folder sync then failed is taken away again: its
/// take never goes, so nothing may keep the body for it.
#[cfg(unix)]
#[test]
fn a_pin_whose_folder_sync_failed_is_removed() {
    let _g = crate::save::WorldsRootGuard::new("take-pin-sync-fails");
    let body = crate::plan_copy::canonical_copy(&crate::plan_wash::washed(&design(5)));
    let marker = crate::plan::marker(&body);
    assert_eq!(crate::plan_store::ensure_stored(&body), Ok(crate::plan_store::Stored::Wrote));
    // Already: the body's folder sync is the first, the pin's the second.
    let _fault = crate::fsync::tests::fail_directory_on_match(&crate::plan_store::root_for_test(), 2);
    assert!(crate::plan_store::pin_sent(&body).is_err());
    assert_eq!(crate::plan_store::sent_pins(Some(marker)), 0, "the pin went with the failed take");
}

/// S6b-2 fix F1 (review major 2) — an accepted take of a MARKED copy hands its verified mark row on
/// (`PlanTakes::take_rows`, which `plan_take_game` records in the seat's tables) and its folio entry carries the
/// mark; an unmarked copy hands no row.
#[test]
fn an_accepted_marked_take_hands_on_its_verified_row_and_marks_its_folio_entry() {
    static P: Publication = Publication::new();
    let persona = signed_in(&P);
    let kept_in = PlanData { version: crate::plan::MARKED_PLAN_VERSION, ..typed_plan(2) };
    let (g, mut hs, mut a, cell, kept) = setup("take-marked", &kept_in);
    let mut b = [0u8; 32];
    b[0] = 3;
    b[31] = 1;
    let s = crate::plan_mark::MarkSecret::from_bytes(b);
    let design = crate::plan_wash::design_hash(&kept);
    let m = crate::plan_mark::sign_mark(&s, &design).unwrap();
    hs.server.world.plan_tables.marks.insert(m.key, crate::plan_tables::MarkRow { design_hash: design, sig: m.sig, ancestors: Vec::new() });
    hs.server.world.architect_plaques.get_mut(&cell).unwrap().mark = Some(m.key);
    hs.server.players[a.j.slot].inventory.set_slot(3, Some(ItemStack { item: paper(), count: 2 }));
    let mut slot = window(2);
    slot.open_plaque(cell);
    verify(&mut hs, &mut a, cell, P.generation(), slot.plaque_opening);
    let mut t = Take { _g: g, hs, a, cell, takes: PlanTakes::default(), ledger: JoinerActions::default(), slot };
    let marker = t.marker();
    let gate = t.gate(&P, Some(persona), true);
    let seq = send(&mut t.a, &mut t.takes, &mut t.ledger, gate);
    run(&mut t.hs, &mut [&mut t.a], 1);
    let out = outcome(&t.a, seq);
    assert!(out.accepted, "{out:?}");
    let root = crate::save::worlds_root();
    assert_eq!(t.takes.on_outcome(&out, &mut t.slot, &root), Answered::Accepted { paper: 1, folio: true });
    let rows = t.takes.take_rows();
    assert_eq!(rows.len(), 1, "the marked copy's row is handed on");
    assert_eq!(rows[0].0, m.key);
    assert_eq!((rows[0].1.design_hash, rows[0].1.sig), (design, m.sig));
    assert!(t.takes.take_rows().is_empty(), "handed on once");
    let folio = crate::folio::load(&root, crate::persona_store::Owner::Persona(persona));
    assert!(folio.entries().iter().any(|e| e.marker == marker && e.mark.is_some()), "a marked folio entry");
}
