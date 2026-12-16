//! S10a G3a tests: the joiner's arms, the two play limits at every arm, and an invite's approval
//! at a child's online host. Real household files on a temporary profile (the G1 rig), records
//! signed with local `Keys`; every arm is asked through [`verdict`], the function every arm in the
//! game loop calls through [`gate`]. The host's Fray doors are tested through the real hosted
//! server in `fray_play_tests.rs`.

use nostr::{Keys, PublicKey};

use super::*;
use crate::admin::test_rig::{now, Rig};
use crate::admin::Body;
use crate::capability::{Capability, GrantScope, Limit};
use crate::comms::Tier;
use crate::contacts::{AddedVia, Contact, Scope};
use crate::online_admission::{admit, ActiveBearer, Admission, AdmitReason, Refusal};

/// A row of `tier` for `pk`, the player's own.
pub(crate) fn friend(pk: [u8; 32], tier: Tier) -> Contact {
    Contact {
        pubkey: pk,
        display_name: Some("Friend".to_string()),
        tier,
        scope: Scope::Own,
        runtime_pubkey: None,
        added_via: AddedVia::Paste,
        added_at: 0,
        last_joined: None,
    }
}

/// A machine with an admin, and a child the admin has said may play here.
struct House {
    rig: Rig,
    admin: Keys,
    child: PublicKey,
}

fn administered(name: &str) -> House {
    let mut rig = Rig::new(name);
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let child = Keys::generate().public_key();
    rig.add(&admin, Body::Approve { subject: child, contact: None }).unwrap();
    House { rig, admin, child }
}

fn here(rig: &mut Rig, me: Option<PublicKey>, book: Vec<Contact>) -> Here {
    Here::of(rig.store.household().clone(), me, book, now())
}

fn off(limit: Limit) -> std::collections::BTreeSet<Limit> {
    [limit].into_iter().collect()
}

const UNPROVEN: [Arm; 3] = [Arm::RoomCode, Arm::UnpinnedAddress, Arm::Keep];
const HOSTING: [Arm; 3] = [Arm::HostGame, Arm::HostOnline, Arm::Reinvite];

#[test]
fn an_unproven_host_is_refused_for_a_child_and_unchanged_elsewhere() {
    let mut h = administered("g3a-unproven");
    let child = here(&mut h.rig, Some(h.child), Vec::new());
    let signed_out = here(&mut h.rig, None, Vec::new());
    let admin = here(&mut h.rig, Some(h.admin.public_key()), Vec::new());
    for arm in UNPROVEN {
        assert_eq!(verdict(arm, &child), Err(NEEDS_TURN_ON), "{arm:?}, a child");
        assert_eq!(verdict(arm, &signed_out), Err(NEEDS_TURN_ON), "{arm:?}, signed out is not an admin");
        assert_eq!(verdict(arm, &admin), Ok(()), "{arm:?}, the admin");
    }
    // A machine with no admin joins as today, signed in or out.
    let mut open = Rig::new("g3a-unproven-open");
    let player = here(&mut open, Some(Keys::generate().public_key()), Vec::new());
    let guest = here(&mut open, None, Vec::new());
    for arm in UNPROVEN {
        assert_eq!(verdict(arm, &player), Ok(()), "{arm:?}, no admin");
        assert_eq!(verdict(arm, &guest), Ok(()), "{arm:?}, no admin, signed out");
    }
}

#[test]
fn a_server_that_cannot_prove_its_operator_is_refused() {
    let mut h = administered("g3a-no-proof");
    let op = Keys::generate().public_key();
    h.rig.add(&h.admin, Body::Approve { subject: h.child, contact: Some(op) }).unwrap();
    let child = here(&mut h.rig, Some(h.child), vec![friend(op.to_bytes(), Tier::Kith)]);
    // No pin: nothing is proven, so a child may not go.
    assert_eq!(verdict(Arm::UnpinnedAddress, &child), Err(NEEDS_TURN_ON));
    // A pin that is not an npub pins nobody.
    assert_eq!(Arm::pinned("npub1-not-a-key"), Arm::UnpinnedAddress);
    assert_eq!(verdict(Arm::pinned("npub1-not-a-key"), &child), Err(NEEDS_TURN_ON));
    // Pinned to an approved friend the arm goes ahead, and a server that then offers no proof of
    // that operator is refused by the join itself.
    let npub = nostr::ToBech32::to_bech32(&op).unwrap();
    assert_eq!(verdict(Arm::pinned(&npub), &child), Ok(()));
    let outcome = crate::server_identity::proof::evaluate_server_identity(
        Some(&npub),
        None,
        b"nonce",
        "wss://play.example.org/ws",
        nostr::Timestamp::now(),
    );
    assert!(matches!(outcome, crate::server_identity::proof::ServerAuthOutcome::Refused(_)));
}

/// D-G3a-3: a pinned server is book-checked only for a player who is not an admin on a machine
/// that has one; elsewhere today's rule (the pin proof) stands.
#[test]
fn a_server_whose_operator_is_not_a_contact_cannot_be_joined() {
    let op = Keys::generate().public_key();
    let npub = nostr::ToBech32::to_bech32(&op).unwrap();
    assert_eq!(Arm::pinned(&npub), Arm::PinnedServer { operator: op.to_bytes() });
    let not_friends = [vec![], vec![friend(op.to_bytes(), Tier::Ken)], vec![friend(op.to_bytes(), Tier::Stranger)]];
    // A machine with no admin: the pin goes ahead whatever the book, signed in or out.
    let mut open = Rig::new("g3a-pinned-open");
    let me = Some(Keys::generate().public_key());
    for book in not_friends.clone() {
        assert_eq!(verdict(Arm::pinned(&npub), &here(&mut open, me, book.clone())), Ok(()), "no admin");
        assert_eq!(verdict(Arm::pinned(&npub), &here(&mut open, None, book)), Ok(()), "no admin, signed out");
    }
    // An administered machine: its admin keeps today's rule too.
    let mut h = administered("g3a-pinned");
    let admin = Some(h.admin.public_key());
    for book in not_friends.clone() {
        assert_eq!(verdict(Arm::pinned(&npub), &here(&mut h.rig, admin, book)), Ok(()), "the admin");
    }
    // A child (and a signed-out seat): an operator who is not a friend is refused.
    for book in not_friends {
        let child = here(&mut h.rig, Some(h.child), book.clone());
        assert_eq!(verdict(Arm::pinned(&npub), &child), Err(HOST_NOT_A_FRIEND), "a child");
        assert_eq!(verdict(Arm::pinned(&npub), &here(&mut h.rig, None, book)), Err(HOST_NOT_A_FRIEND), "signed out");
    }
    // A child's friend counts once an admin has approved it.
    let book = vec![friend(op.to_bytes(), Tier::Kin)];
    let before = here(&mut h.rig, Some(h.child), book.clone());
    assert_eq!(verdict(Arm::pinned(&npub), &before), Err(crate::persona_gate::CONTACT_NEEDS_YES));
    h.rig.add(&h.admin, Body::Approve { subject: h.child, contact: Some(op) }).unwrap();
    assert_eq!(verdict(Arm::pinned(&npub), &here(&mut h.rig, Some(h.child), book)), Ok(()));
}

/// D-G3a-4: a join that followed its invite to a new host after a world handover is
/// book-checked at `Ready` only for a player who is not an admin on a machine that has one. The
/// first `Ready` of an ordinary join keeps decision 16 on every machine.
#[test]
fn a_join_continued_after_a_handover_is_book_checked_only_for_a_child() {
    let original = Keys::generate().public_key();
    let successor = Keys::generate().public_key();
    let (o, s) = (original.to_bytes(), successor.to_bytes());
    let book = vec![friend(o, Tier::Kith)];
    // No admin: the new host need not be a friend (the joiner did not pick it).
    let mut open = Rig::new("g3a-continued-open");
    let me = Some(Keys::generate().public_key());
    assert_eq!(at_ready(Some(o), s, true, &here(&mut open, me, book.clone())), Ok(()), "no admin");
    assert_eq!(at_ready(Some(o), s, true, &here(&mut open, None, Vec::new())), Ok(()), "no admin, signed out");
    // An ordinary first `Ready` (the host did not move) is still book-checked there.
    assert_eq!(at_ready(Some(s), s, false, &here(&mut open, me, book.clone())), Err(HOST_NOT_A_FRIEND));
    assert_eq!(at_ready(Some(s), s, true, &here(&mut open, me, book.clone())), Err(HOST_NOT_A_FRIEND));
    // The admin of an administered machine: today's rule.
    let mut h = administered("g3a-continued");
    let admin = Some(h.admin.public_key());
    assert_eq!(at_ready(Some(o), s, true, &here(&mut h.rig, admin, book.clone())), Ok(()), "the admin");
    // A child: the new host must be an approved friend.
    h.rig.add(&h.admin, Body::Approve { subject: h.child, contact: Some(original) }).unwrap();
    let child = Some(h.child);
    assert_eq!(at_ready(Some(o), o, false, &here(&mut h.rig, child, book.clone())), Ok(()), "the original host");
    assert_eq!(at_ready(Some(o), s, true, &here(&mut h.rig, child, book.clone())), Err(HOST_NOT_A_FRIEND));
    let both = vec![friend(o, Tier::Kith), friend(s, Tier::Kith)];
    assert_eq!(
        at_ready(Some(o), s, true, &here(&mut h.rig, child, both.clone())),
        Err(crate::persona_gate::CONTACT_NEEDS_YES)
    );
    h.rig.add(&h.admin, Body::Approve { subject: h.child, contact: Some(successor) }).unwrap();
    assert_eq!(at_ready(Some(o), s, true, &here(&mut h.rig, child, both)), Ok(()));
}

/// Review item 5: a contact join answered by another persona (a sibling signed in on the
/// friend's shared computer, with the same runtime key) is refused at `Ready`, on every machine
/// and even where the sibling is a friend too.
#[test]
fn a_sibling_answering_on_a_shared_computer_is_refused() {
    let called = Keys::generate().public_key().to_bytes();
    let sibling = Keys::generate().public_key().to_bytes();
    let book = vec![friend(called, Tier::Kith), friend(sibling, Tier::Kin)];
    let mut open = Rig::new("g3a-sibling-open");
    let me = Some(Keys::generate().public_key());
    let open_here = here(&mut open, me, book.clone());
    assert_eq!(at_ready(Some(called), sibling, false, &open_here), Err(NOT_WHO_YOU_CALLED));
    assert_eq!(at_ready(Some(called), called, false, &open_here), Ok(()));
    // Nothing recorded as chosen is refused the same way (fail closed).
    assert_eq!(at_ready(None, called, false, &open_here), Err(NOT_WHO_YOU_CALLED));
    // The admin of an administered machine too.
    let mut h = administered("g3a-sibling");
    let admin = here(&mut h.rig, Some(h.admin.public_key()), book);
    assert_eq!(at_ready(Some(called), sibling, false, &admin), Err(NOT_WHO_YOU_CALLED));
}

/// Review item 5: approval is read again at `Ready`, so a revoke while the join was connecting
/// stops it before the visit is recorded or the transport attached.
#[test]
fn a_revoke_while_connecting_stops_the_join_at_ready() {
    let mut h = administered("g3a-ready-revoke");
    let host = Keys::generate().public_key();
    let approval = h.rig.signed(&h.admin, Body::Approve { subject: h.child, contact: Some(host) });
    let id = approval.id;
    h.rig.store.add_record(approval).unwrap();
    let book = vec![friend(host.to_bytes(), Tier::Kith)];
    let at_start = here(&mut h.rig, Some(h.child), book.clone());
    assert_eq!(verdict(Arm::OnlineHost { host: host.to_bytes() }, &at_start), Ok(()), "the join starts");
    h.rig.add(&h.admin, Body::Revoke { record: id }).unwrap();
    let then = here(&mut h.rig, Some(h.child), book);
    assert_eq!(
        at_ready(Some(host.to_bytes()), host.to_bytes(), false, &then),
        Err(crate::persona_gate::CONTACT_NEEDS_YES)
    );
}

#[test]
fn a_strangers_genuine_invite_is_refused() {
    let host = Keys::generate().public_key().to_bytes();
    let arm = Arm::OnlineHost { host };
    // On a machine with no admin too, and for an admin: the verified host must be a friend.
    let mut open = Rig::new("g3a-invite-open");
    let me = Some(Keys::generate().public_key());
    assert_eq!(verdict(arm, &here(&mut open, me, Vec::new())), Err(HOST_NOT_A_FRIEND));
    assert_eq!(verdict(arm, &here(&mut open, None, Vec::new())), Err(HOST_NOT_A_FRIEND));
    assert_eq!(verdict(arm, &here(&mut open, me, vec![friend(host, Tier::Kith)])), Ok(()));
    let mut h = administered("g3a-invite");
    let admin = Some(h.admin.public_key());
    assert_eq!(verdict(arm, &here(&mut h.rig, admin, Vec::new())), Err(HOST_NOT_A_FRIEND));
    assert_eq!(verdict(arm, &here(&mut h.rig, admin, vec![friend(host, Tier::Kin)])), Ok(()));
    // A child's friend needs the admin's yes first.
    let child = Some(h.child);
    assert_eq!(
        verdict(arm, &here(&mut h.rig, child, vec![friend(host, Tier::Kith)])),
        Err(crate::persona_gate::CONTACT_NEEDS_YES)
    );
}

/// The host side of an online invite (G2b hand-off): a child's world lets an invitee in only
/// when an admin has approved them for that child, whatever the switch; elsewhere as before.
#[test]
fn an_invite_admits_only_a_persona_approved_for_a_childs_world() {
    let mut h = administered("g3a-invite-host");
    let invitee = Keys::generate().public_key();
    let bearer = [7u8; crate::invite::BEARER_LEN];
    let live = ActiveBearer { bearer, expires_at: now() + 600 };
    let ask = |approvals: &crate::online_admission::Approvals| {
        admit(&invitee.to_bytes(), Some(bearer), &[], approvals, Some(&live), &[], &[], now())
    };
    let childs = crate::persona_gate::approvals_for(h.rig.store.household(), Some(&h.child));
    assert_eq!(ask(&childs), Admission::Refuse(Refusal::NotAContact));
    // With the switch off too: an invitee is nobody's row.
    h.rig.add(&h.admin, Body::ApprovalSwitch { on: false }).unwrap();
    let childs = crate::persona_gate::approvals_for(h.rig.store.household(), Some(&h.child));
    assert_eq!(ask(&childs), Admission::Refuse(Refusal::NotAContact));
    h.rig.add(&h.admin, Body::Approve { subject: h.child, contact: Some(invitee) }).unwrap();
    let childs = crate::persona_gate::approvals_for(h.rig.store.household(), Some(&h.child));
    assert_eq!(ask(&childs), Admission::Accept(AdmitReason::ByInvite));
    // The admin's own world, and a machine with no admin, admit by invite as before.
    let admins = crate::persona_gate::approvals_for(h.rig.store.household(), Some(&h.admin.public_key()));
    assert_eq!(ask(&admins), Admission::Accept(AdmitReason::ByInvite));
    let mut open = Rig::new("g3a-invite-host-open");
    let theirs = crate::persona_gate::approvals_for(open.store.household(), Some(&h.child));
    assert_eq!(ask(&theirs), Admission::Accept(AdmitReason::ByInvite));
}

/// Every join arm, set up so that each would go ahead for the admin: then the limit "play in
/// other people's worlds" turns each one off, and only for the player it names.
#[test]
fn the_play_limit_holds_at_every_join_arm() {
    let mut h = administered("g3a-play-limit");
    h.rig.grant(&h.admin, None, Capability::LanPlay, GrantScope::Standing).unwrap();
    let op = Keys::generate().public_key();
    let npub = nostr::ToBech32::to_bech32(&op).unwrap();
    let book = vec![friend(op.to_bytes(), Tier::Kith)];
    let joins = [
        Arm::RoomCode,
        Arm::LanRoom,
        Arm::Keep,
        Arm::UnpinnedAddress,
        Arm::pinned(&npub),
        Arm::OnlineHost { host: op.to_bytes() },
        Arm::ContinuedHost { host: op.to_bytes() },
    ];
    let admin = Some(h.admin.public_key());
    for arm in joins {
        assert_eq!(verdict(arm, &here(&mut h.rig, admin, book.clone())), Ok(()), "{arm:?} before the limit");
    }
    let subject = Some(h.admin.public_key());
    h.rig.add(&h.admin, Body::Limits { subject, off: off(Limit::PlayOthersWorlds), guests: None }).unwrap();
    let limited = here(&mut h.rig, admin, book.clone());
    for arm in joins {
        assert_eq!(verdict(arm, &limited), Err(NO_PLAY_ELSEWHERE), "{arm:?}");
    }
    for arm in HOSTING {
        assert_eq!(verdict(arm, &limited), Ok(()), "{arm:?}: hosting is its own limit");
    }
    // Another persona is not limited by it; a machine-wide limit stops a seat with no persona.
    let sibling = Some(Keys::generate().public_key());
    h.rig.add(&h.admin, Body::Approve { subject: sibling.unwrap(), contact: None }).unwrap();
    assert_eq!(verdict(Arm::LanRoom, &here(&mut h.rig, sibling, Vec::new())), Ok(()));
    h.rig.add(&h.admin, Body::Limits { subject: None, off: off(Limit::PlayOthersWorlds), guests: None }).unwrap();
    assert_eq!(verdict(Arm::LanRoom, &here(&mut h.rig, None, Vec::new())), Err(NO_PLAY_ELSEWHERE));
}

/// "Host Game", hosting online and the invite re-mint: each stops under the limit "host for
/// others", for the player it names (or, machine-wide, a seat with no persona).
#[test]
fn the_host_limit_holds_at_both_host_actions_and_the_reinvite() {
    let mut h = administered("g3a-host-limit");
    let child = Some(h.child);
    for arm in HOSTING {
        assert_eq!(verdict(arm, &here(&mut h.rig, child, Vec::new())), Ok(()), "{arm:?} before the limit");
    }
    h.rig.add(&h.admin, Body::Limits { subject: child, off: off(Limit::HostForOthers), guests: None }).unwrap();
    let limited = here(&mut h.rig, child, Vec::new());
    for arm in HOSTING {
        assert_eq!(verdict(arm, &limited), Err(NO_HOSTING), "{arm:?}");
    }
    let admin = Some(h.admin.public_key());
    assert_eq!(verdict(Arm::HostGame, &here(&mut h.rig, admin, Vec::new())), Ok(()), "the admin is not named");
    assert_eq!(verdict(Arm::HostGame, &here(&mut h.rig, None, Vec::new())), Ok(()));
    h.rig.add(&h.admin, Body::Limits { subject: None, off: off(Limit::HostForOthers), guests: None }).unwrap();
    for arm in HOSTING {
        assert_eq!(verdict(arm, &here(&mut h.rig, None, Vec::new())), Err(NO_HOSTING), "{arm:?}, no persona");
        assert_eq!(verdict(arm, &here(&mut h.rig, admin, Vec::new())), Err(NO_HOSTING), "{arm:?}, machine-wide");
    }
}

// ─── Live revocation (S10a G3b-1, D-G2b-5) ──────────────────────────────────

/// A child visiting `host`, a friend the admin approved for them.
fn visiting(name: &str) -> (House, PublicKey, Vec<Contact>, Option<Arm>) {
    let mut h = administered(name);
    let host = Keys::generate().public_key();
    h.rig.add(&h.admin, Body::Approve { subject: h.child, contact: Some(host) }).unwrap();
    let book = vec![friend(host.to_bytes(), Tier::Kith)];
    (h, host, book, Some(Arm::OnlineHost { host: host.to_bytes() }))
}

#[test]
fn a_revoke_mid_visit_disconnects() {
    // The child's own permission to play elsewhere goes (the play limit), mid-visit.
    let (mut h, host, book, visit) = visiting("g3b-mid-visit");
    let child = h.child;
    assert_eq!(visit_refused(visit, 0, false, &here(&mut h.rig, Some(child), book.clone())), None, "the visit goes on");
    // A visit with no arm was let in by nothing the household can ask again (review fix D-R3).
    assert_eq!(visit_refused(None, 0, false, &here(&mut h.rig, Some(child), book.clone())), Some(VISIT_ENDED), "no arm, ends");
    h.rig.add(&h.admin, Body::Limits { subject: Some(child), off: off(Limit::PlayOthersWorlds), guests: None }).unwrap();
    let now_here = here(&mut h.rig, Some(child), book.clone());
    assert_eq!(visit_refused(visit, 0, false, &now_here), Some(VISIT_ENDED));
    for arm in [Arm::PinnedServer { operator: host.to_bytes() }, Arm::ContinuedHost { host: host.to_bytes() }] {
        assert_eq!(visit_refused(Some(arm), 0, false, &now_here), Some(VISIT_ENDED), "{arm:?}");
    }

    // The child's approval to play here is withdrawn: the household watch signs them out (the gate
    // says NeedsYes), and signed out they have no book.
    let (mut h, _host, book, visit) = visiting("g3b-mid-visit-signout");
    let child = h.child;
    let approval = h
        .rig
        .store
        .household()
        .records()
        .iter()
        .find(|r| matches!(r.body(), Body::Approve { subject, contact: None } if *subject == child))
        .map(|r| r.id())
        .unwrap();
    assert_eq!(visit_refused(visit, 0, false, &here(&mut h.rig, Some(child), book)), None);
    h.rig.add(&h.admin, Body::Revoke { record: approval }).unwrap();
    assert!(matches!(crate::persona_gate::verdict(h.rig.store.household(), &child), crate::persona_gate::Verdict::NeedsYes));
    assert_eq!(visit_refused(visit, 0, false, &here(&mut h.rig, None, Vec::new())), Some(VISIT_ENDED));
    for arm in UNPROVEN {
        assert_eq!(visit_refused(Some(arm), 0, false, &here(&mut h.rig, None, Vec::new())), Some(VISIT_ENDED), "{arm:?}");
    }

    // On a machine with no admin a visit is left as it is.
    let mut open = Rig::new("g3b-mid-visit-open");
    let friend_pk = Keys::generate().public_key();
    let open_here = here(&mut open, Some(Keys::generate().public_key()), vec![friend(friend_pk.to_bytes(), Tier::Kin)]);
    for arm in [Arm::OnlineHost { host: friend_pk.to_bytes() }, Arm::RoomCode, Arm::Keep, Arm::UnpinnedAddress] {
        assert_eq!(visit_refused(Some(arm), 0, false, &open_here), None, "{arm:?}");
    }
}

#[test]
fn a_revoke_of_the_host_contact_mid_visit_disconnects() {
    let (mut h, host, book, visit) = visiting("g3b-host-revoked");
    let child = h.child;
    let approval = h
        .rig
        .store
        .household()
        .records()
        .iter()
        .find(|r| matches!(r.body(), Body::Approve { contact: Some(c), .. } if *c == host))
        .map(|r| r.id())
        .unwrap();
    let pinned = Some(Arm::PinnedServer { operator: host.to_bytes() });
    assert_eq!(visit_refused(visit, 0, false, &here(&mut h.rig, Some(child), book.clone())), None);
    assert_eq!(visit_refused(pinned, 0, false, &here(&mut h.rig, Some(child), book.clone())), None);
    h.rig.add(&h.admin, Body::Revoke { record: approval }).unwrap();
    let now_here = here(&mut h.rig, Some(child), book.clone());
    assert_eq!(visit_refused(visit, 0, false, &now_here), Some(VISIT_ENDED), "the host no longer counts");
    assert_eq!(visit_refused(pinned, 0, false, &now_here), Some(VISIT_ENDED), "a pinned operator, the same");
    // The play limit was never touched: it is the host's approval that ended it.
    assert!(capability::allowed(h.rig.store.household(), &PlayerRef::Persona(child), Limit::PlayOthersWorlds));
    // The admin's own visit is not the household's to end.
    let admin = h.admin.public_key();
    let admins_book = vec![friend(host.to_bytes(), Tier::Kith)];
    assert_eq!(visit_refused(visit, 0, false, &here(&mut h.rig, Some(admin), admins_book)), None);
}

/// Review fix (D-R5): a visit whose owner the household watch signed out ends, even where the
/// computer lets a signed-out seat play on the network.
#[test]
fn a_visit_ends_when_its_owner_is_signed_out_whatever_the_computer_allows() {
    let mut h = administered("r2a-owner-left");
    h.rig.grant(&h.admin, None, Capability::LanPlay, GrantScope::Standing).unwrap();
    let signed_out = here(&mut h.rig, None, Vec::new());
    assert_eq!(visit_refused(Some(Arm::LanRoom), 0, false, &signed_out), None, "control: a signed-out seat passes");
    assert_eq!(visit_refused(Some(Arm::LanRoom), 0, true, &signed_out), Some(VISIT_ENDED));
    for arm in UNPROVEN {
        assert_eq!(visit_refused(Some(arm), 0, true, &signed_out), Some(VISIT_ENDED), "{arm:?}");
    }
}

/// Review fix (D-R13): a visit or a join checked under one sign-in generation ends once the
/// generation has moved on (a sign-out, a new pairing, a restore), even with the same persona back
/// and the household unchanged; the household watch's own sign-out keeps its line.
#[test]
fn a_visit_checked_under_another_sign_in_ends() {
    let mut h = administered("r4b-generation");
    h.rig.grant(&h.admin, None, Capability::LanPlay, GrantScope::Standing).unwrap();
    let child = h.child;
    let at = |rig: &mut Rig, g: u64| here(rig, Some(child), Vec::new()).at_generation(g);
    assert_eq!(visit_refused(Some(Arm::LanRoom), 3, false, &at(&mut h.rig, 3)), None, "control: the same sign-in");
    assert_eq!(visit_refused(Some(Arm::LanRoom), 3, false, &at(&mut h.rig, 4)), Some(SIGN_IN_CHANGED));
    assert_eq!(visit_refused(None, 3, false, &at(&mut h.rig, 4)), Some(SIGN_IN_CHANGED));
    assert_eq!(visit_refused(Some(Arm::LanRoom), 3, true, &at(&mut h.rig, 4)), Some(VISIT_ENDED), "the watch's line");
}

/// Review fix (D-R4): an online host preparation is asked "host for others" again, and stops when
/// the persona that started it is no longer the one signed in.
#[test]
fn a_host_preparation_is_asked_again() {
    let mut h = administered("r2a-host-prep");
    let child = h.child;
    assert_eq!(host_prep_refused(false, &here(&mut h.rig, Some(child), Vec::new())), None);
    assert_eq!(host_prep_refused(true, &here(&mut h.rig, Some(child), Vec::new())), Some(HOSTING_ENDED));
    h.rig.add(&h.admin, Body::Limits { subject: Some(child), off: off(Limit::HostForOthers), guests: None }).unwrap();
    assert_eq!(host_prep_refused(false, &here(&mut h.rig, Some(child), Vec::new())), Some(NO_HOSTING));
}

#[test]
fn hosting_is_asked_again_for_host_for_others_and_the_owners_sign_in() {
    let mut h = administered("g3b-hosting-rule");
    let child = h.child;
    for online in [false, true] {
        assert_eq!(hosting_refused(online, false, &here(&mut h.rig, Some(child), Vec::new())), None);
        assert_eq!(hosting_refused(online, true, &here(&mut h.rig, Some(child), Vec::new())), Some(HOSTING_ENDED));
    }
    h.rig.add(&h.admin, Body::Limits { subject: Some(child), off: off(Limit::HostForOthers), guests: None }).unwrap();
    for online in [false, true] {
        assert_eq!(hosting_refused(online, false, &here(&mut h.rig, Some(child), Vec::new())), Some(HOSTING_ENDED));
    }
}

/// 2026-12 security review: the `Other` door (the LAN token proved over a path that is not a
/// person's own LAN join) takes the book rule, never the LAN switch. With nobody in the book it is
/// shut, even with LAN play on; control: the person in the book is let in, and the own-LAN door
/// follows the switch.
#[test]
fn the_other_door_with_an_empty_book_is_shut_even_with_lan_play_on() {
    let stranger = Keys::generate().public_key().to_bytes();
    for lan_play in [true, false] {
        assert!(!door_admits(Door::Other, &stranger, &[], &Approvals::NotNeeded, lan_play), "lan_play {lan_play}");
    }
    let book = [friend(stranger, Tier::Kith)];
    assert!(door_admits(Door::Other, &stranger, &book, &Approvals::NotNeeded, true), "control: a contact");
    assert!(door_admits(Door::Lan, &stranger, &[], &Approvals::NotNeeded, true), "control: the own-LAN door");
    assert!(!door_admits(Door::Lan, &stranger, &[], &Approvals::NotNeeded, false));
}

/// 2026-12 security review: the three Fray crates (`fray-net` as `decented-net`, `fray-keep`,
/// `fray-session`) come from one Fray revision, so a door fix in one is never paired with an older
/// copy of the others.
#[test]
fn the_fray_crates_are_on_one_revision() {
    let manifest = include_str!("../Cargo.toml");
    let revs: Vec<&str> = manifest
        .lines()
        .filter(|l| !l.trim_start().starts_with('#') && l.contains("github.com/forgesworn/fray\""))
        .map(|l| {
            let at = l.find("rev = \"").expect("a fray dependency pins a rev") + "rev = \"".len();
            &l[at..at + l[at..].find('"').unwrap()]
        })
        .collect();
    assert_eq!(revs.len(), 3, "fray-net, fray-keep and fray-session: {revs:?}");
    assert!(revs.iter().all(|r| *r == revs[0]), "one revision: {revs:?}");
}
