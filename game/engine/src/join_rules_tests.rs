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

#[test]
fn a_server_whose_operator_is_not_a_contact_cannot_be_joined() {
    let op = Keys::generate().public_key();
    let npub = nostr::ToBech32::to_bech32(&op).unwrap();
    assert_eq!(Arm::pinned(&npub), Arm::PinnedServer { operator: op.to_bytes() });
    // Every machine: an operator who is not a friend (a Ken pin, a visit row) is refused.
    let mut open = Rig::new("g3a-pinned-open");
    let me = Some(Keys::generate().public_key());
    for book in [vec![], vec![friend(op.to_bytes(), Tier::Ken)], vec![friend(op.to_bytes(), Tier::Stranger)]] {
        assert_eq!(verdict(Arm::pinned(&npub), &here(&mut open, me, book)), Err(HOST_NOT_A_FRIEND));
    }
    assert_eq!(verdict(Arm::pinned(&npub), &here(&mut open, me, vec![friend(op.to_bytes(), Tier::Kith)])), Ok(()));
    // A child's friend counts once an admin has approved it.
    let mut h = administered("g3a-pinned");
    let book = vec![friend(op.to_bytes(), Tier::Kin)];
    let before = here(&mut h.rig, Some(h.child), book.clone());
    assert_eq!(verdict(Arm::pinned(&npub), &before), Err(crate::persona_gate::CONTACT_NEEDS_YES));
    h.rig.add(&h.admin, Body::Approve { subject: h.child, contact: Some(op) }).unwrap();
    assert_eq!(verdict(Arm::pinned(&npub), &here(&mut h.rig, Some(h.child), book)), Ok(()));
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
        admit(&invitee.to_bytes(), Some(bearer), &[], approvals, Some(&live), &[], now())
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
    let joins =
        [Arm::RoomCode, Arm::LanRoom, Arm::Keep, Arm::UnpinnedAddress, Arm::pinned(&npub), Arm::OnlineHost { host: op.to_bytes() }];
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
