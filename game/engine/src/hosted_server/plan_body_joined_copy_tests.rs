//! Tier 3 S6b-2 (§9, §R.3, §R.4g) — marked joined copies on packet 81: a vouched plaque mark travels with the
//! copy (`MarkedHead`, the body in file form, the key and signature in `Incoming.mark` only); any change to the
//! copy's id while it streams is `Changed`; the receiver's checks.
use super::*;
use crate::plan_copy::{joined_copy, receive_marked, JoinedCopy};
use crate::plan_file::{file_form, Incoming};
use crate::plan_mark::{sign_mark, MarkSecret};
use crate::plan_tables::MarkRow;
use crate::plan_wash::Ancestor;

fn secret(n: u8) -> MarkSecret {
    let mut b = [0u8; 32];
    b[0] = n;
    b[31] = 1;
    MarkSecret::from_bytes(b)
}

/// A kept body at the marked version: only such a body carries a mark (`plan_file::admit` drops a mark on an
/// older version, so a version-1 `typed_plan` would always go unmarked).
fn marked_plan(links: usize) -> PlanData {
    PlanData { version: crate::plan::MARKED_PLAN_VERSION, ..typed_plan(links) }
}

/// A verified ancestor row: `s`'s mark over the design `[n; 32]`.
fn ancestor(s: &MarkSecret, n: u8) -> Ancestor {
    Some(([n; 32], sign_mark(s, &[n; 32]).unwrap()))
}

/// `s` signs the kept body's design; its row (with `ancestors`) goes behind the plaque at `cell`.
fn mark_plaque(hs: &mut HostedServer, cell: (i32, i32, i32), kept: &PlanData, s: &MarkSecret, ancestors: Vec<Ancestor>) -> Mark {
    let design = crate::plan_wash::design_hash(kept);
    let m = sign_mark(s, &design).unwrap();
    hs.server.world.plan_tables.marks.insert(m.key, MarkRow { design_hash: design, sig: m.sig, ancestors });
    hs.server.world.architect_plaques.get_mut(&cell).unwrap().mark = Some(m.key);
    m
}

/// The marked head's marker and the `Incoming` its chunks carry, decoded as the client does.
fn marked_of(replies: &[PlanBodyReply]) -> ([u8; 32], Incoming) {
    let Some(PlanBodyReply::MarkedHead { marker, len, chunks, .. }) = replies.iter().find(|r| matches!(r, PlanBodyReply::MarkedHead { .. })) else {
        panic!("no marked head in {replies:?}")
    };
    assert!(crate::plan_body_wire::head_in_bounds(*len, *chunks));
    let blob: Vec<u8> = replies
        .iter()
        .filter_map(|r| if let PlanBodyReply::Chunk { bytes, .. } = r { Some(bytes.clone()) } else { None })
        .flatten()
        .collect();
    assert_eq!(blob.len(), *len as usize);
    let payload = crate::plan_keep::inflate_bounded(&blob, crate::plan_body_wire::MAX_BODY).expect("inflates");
    (*marker, crate::bounded::decode(&payload, crate::plan_body_wire::MAX_BODY, crate::bounded::Trailing::Reject).expect("decodes"))
}

#[test]
fn a_valid_signed_copy_is_admitted() {
    let (_g, mut hs, mut a, cell, kept) = setup("jc-valid", &marked_plan(2));
    let (s, p) = (secret(1), secret(2));
    let forged: Ancestor = Some(([9; 32], Mark { key: p.key().unwrap(), sig: [0; 64] }));
    let good = ancestor(&p, 7);
    let m = mark_plaque(&mut hs, cell, &kept, &s, vec![forged, good]);
    a.read(cell);
    run(&mut hs, &mut [&mut a], 6);
    let replies = a.take();
    assert!(!replies.iter().any(|r| matches!(r, PlanBodyReply::Head { .. })), "a marked copy goes under MarkedHead");
    let (head_marker, incoming) = marked_of(&replies);
    assert_eq!(incoming.mark, Some(m), "the key and signature travel in Incoming.mark");
    assert_eq!(incoming.plan.mark, None, "the body carries no key");
    assert_eq!(incoming.plan, file_form(&incoming.plan, &incoming.ancestors), "file form exactly");
    assert_eq!(incoming.ancestors, vec![None, good], "only vouched ancestors are sent");
    let offer = hs.plan_offer(a.j.slot).expect("an offer");
    assert_eq!(offer.id.marker, head_marker);
    assert!(offer.id.mark.is_some());
    let got = receive_marked(incoming, head_marker).expect("admitted");
    assert_eq!(got.mark, Some(m.key), "admitted with the key set");
    assert_eq!(marker(&got), head_marker);
}

#[test]
fn an_invalid_signature_row_hands_the_unmarked_copy() {
    let (_g, mut hs, mut a, cell, kept) = setup("jc-badsig", &marked_plan(2));
    let key = secret(1).key().unwrap();
    let design = crate::plan_wash::design_hash(&kept);
    hs.server.world.plan_tables.marks.insert(key, MarkRow { design_hash: design, sig: [0; 64], ancestors: Vec::new() });
    hs.server.world.architect_plaques.get_mut(&cell).unwrap().mark = Some(key);
    a.read(cell);
    run(&mut hs, &mut [&mut a], 6);
    let replies = a.take();
    assert!(!replies.iter().any(|r| matches!(r, PlanBodyReply::MarkedHead { .. })), "the row does not check out: a plain head");
    let body = body_of(&replies);
    assert!(crate::plan_copy::is_canonical_copy(&body), "the receiver accepts it");
    assert_eq!(marker(&body), marker(&crate::plan_copy::canonical_copy(&kept)));
    assert_eq!(hs.plan_offer(a.j.slot).map(|o| o.id.mark), Some(None));
}

/// Also `a_body_that_carries_its_key_is_refused` (§R.3) and the draft's forged heads (U7): a failing mark, a
/// marker that is not the head's, an unmarked `Incoming`, a body not in file form.
#[test]
fn a_marked_head_not_in_file_form_is_refused() {
    let (_g, mut hs, _a, cell, kept) = setup("jc-form", &marked_plan(2));
    let s = secret(1);
    let m = mark_plaque(&mut hs, cell, &kept, &s, vec![ancestor(&secret(2), 3)]);
    let body = crate::plan_copy::body_for(&mut hs.server.world, cell).unwrap();
    let JoinedCopy::Marked { incoming, admitted } = joined_copy(&hs.server.world, hs.server.world.architect_plaques.get(&cell).and_then(|p| p.mark), body) else { panic!("marked") };
    let mk = marker(&admitted);
    assert!(receive_marked(incoming.clone(), mk).is_some(), "the copy as sent is admitted");
    let mut keyed = incoming.clone();
    keyed.plan.set_mark(m.key);
    assert!(receive_marked(keyed, mk).is_none(), "a body that carries its key is not file form");
    let mut master = incoming.clone();
    master.plan.is_master = true;
    assert!(receive_marked(master, mk).is_none(), "a Master is not file form");
    assert!(receive_marked(incoming.clone(), [0; 32]).is_none(), "the head's marker");
    let mut forged = incoming.clone();
    forged.mark = Some(Mark { key: m.key, sig: [0; 64] });
    assert!(receive_marked(forged, mk).is_none(), "a mark that fails");
    let mut bare = incoming;
    bare.mark = None;
    assert!(receive_marked(bare, mk).is_none(), "a MarkedHead for an unmarked body");
}

/// A marked (or unmarked) BIG copy part way through its send; `during` changes the world; the send stops
/// `Changed`, nothing more leaves and no offer is made.
fn changed_mid_stream(tag: &str, marked: bool, during: impl FnOnce(&mut HostedServer, (i32, i32, i32), &PlanData)) {
    let (_g, mut hs, mut a, cell, kept) = setup(tag, &marked_plan(BIG));
    if marked {
        mark_plaque(&mut hs, cell, &kept, &secret(1), vec![ancestor(&secret(2), 7)]);
    }
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 2);
    assert!(chunks(&a.take()) > 0 && hs.plan_sending(a.j.slot), "{tag}: part way");
    during(&mut hs, cell, &kept);
    run(&mut hs, &mut [&mut a], 10);
    let after = a.take();
    assert_eq!(nones(&after), vec![(seq, NoBody::Changed)], "{tag}");
    assert_eq!(chunks(&after), 0, "{tag}");
    assert!(!hs.plan_sending(a.j.slot) && hs.plan_offer(a.j.slot).is_none(), "{tag}");
}

fn row_of(hs: &mut HostedServer, cell: (i32, i32, i32)) -> &mut MarkRow {
    let key = hs.server.world.architect_plaques[&cell].mark.unwrap();
    hs.server.world.plan_tables.marks.get_mut(&key).unwrap()
}

#[test]
fn a_rebound_plaque_during_streaming_is_changed() {
    changed_mid_stream("jc-rebound", true, |hs, cell, _| {
        let mut other = typed_plan(BIG);
        other.cells[0].block_id = crate::block::OAK_PLANKS;
        crate::plan_keep::install_built(&mut hs.server.world, cell, &other);
    });
}

#[test]
fn an_ancestry_change_during_streaming_is_changed() {
    changed_mid_stream("jc-ancestry", true, |hs, cell, _| row_of(hs, cell).ancestors = vec![ancestor(&secret(2), 8)]);
}

#[test]
fn a_resigned_row_behind_an_unchanged_binding_is_changed() {
    changed_mid_stream("jc-resigned", true, |hs, cell, kept| {
        let again = sign_mark(&secret(1), &crate::plan_wash::design_hash(kept)).unwrap();
        let row = row_of(hs, cell);
        assert_ne!(row.sig, again.sig, "a fresh signature");
        row.sig = again.sig;
    });
}

#[test]
fn an_ancestor_added_behind_an_unchanged_binding_is_changed() {
    changed_mid_stream("jc-added", true, |hs, cell, _| row_of(hs, cell).ancestors.insert(0, ancestor(&secret(3), 5)));
}

#[test]
fn a_mark_row_added_or_removed_during_streaming_is_changed() {
    changed_mid_stream("jc-row-added", false, |hs, cell, kept| {
        mark_plaque(hs, cell, kept, &secret(1), Vec::new());
    });
    changed_mid_stream("jc-row-removed", true, |hs, cell, _| {
        let key = hs.server.world.architect_plaques[&cell].mark.unwrap();
        hs.server.world.plan_tables.marks.remove(&key);
    });
}
