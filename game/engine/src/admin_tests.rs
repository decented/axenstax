//! S10a G1 tests: household records, the first claim, the check phrase, the two pairings' scopes,
//! the system record.

use nostr::{EventBuilder, Keys, Kind, NostrSigner, Tag, Timestamp, Url};
use signet_nip46_client::{PersistedSession, SignScope};

use super::test_rig::{fresh_dir, now, sign_with, write_system_record, Rig};
use super::*;
use crate::capability::{Capability, GrantScope, PlayerRef};

const BUNKER: &str = "bunker://79dff8f82963424e0bb02708a22e44b4980893e3a4be0fa3cb60a43b946764e3?relay=wss://relay.trotters.cc";

fn perms_of(uri: &str) -> Option<String> {
    Url::parse(uri)
        .unwrap()
        .query_pairs()
        .find(|(k, _)| k == "perms")
        .map(|(_, v)| v.into_owned())
}

/// Decision 1: whatever the signer would allow, a play pairing (QR or pasted) refuses to sign a
/// claim or a grant, before anything reaches the signer.
#[tokio::test]
async fn a_play_pairing_cannot_sign_a_claim_or_a_grant() {
    let play_qr = signet_nip46_client::BunkerSession::pair_nostrconnect(
        ["wss://relay.trotters.cc".to_string()],
        "Axe'n'Stax",
        signet_nip46_client::SessionOptions { timeout: std::time::Duration::from_millis(50) },
        crate::signet::native_signer::play_scope(),
    )
    .unwrap()
    .1;
    let play_pasted = crate::signet::native_signer::pair(BUNKER).unwrap();
    let pk = Keys::generate().public_key();
    let requests = [
        Request::new("i", now(), Body::AdminClaim { ask_each_time: false }),
        Request::new(
            "i",
            now(),
            Body::Grant { subject: Some(pk), capability: Capability::ChatAnyone, scope: GrantScope::Once, expires: None },
        ),
    ];
    for session in [&play_qr, &play_pasted] {
        assert!(!session.may_sign(Kind::Custom(ADMIN_RECORD_KIND)));
        for req in &requests {
            let unsigned = req.unsigned(pk).unwrap();
            let err = NostrSigner::sign_event(session, unsigned).await.unwrap_err();
            assert!(
                err.to_string().contains(&format!("may not sign kind {ADMIN_RECORD_KIND}")),
                "refused by the allow list, not by an unreachable signer: {err}"
            );
        }
    }
}

/// Decision 1, 2: the permissions pairing asks the signer for the admin kind only, under its own
/// app name, and is QR only: a session the signer was not asked to scope (pasted, or older) or one
/// paired for other kinds is not restored as the permissions pairing.
#[test]
fn the_permissions_pairing_is_qr_only_and_asks_only_for_the_admin_kind() {
    let (uri, session) = begin_permissions_qr(["wss://relay.trotters.cc".to_string()]).unwrap();
    assert_eq!(perms_of(&uri).as_deref(), Some(format!("sign_event:{ADMIN_RECORD_KIND}").as_str()));
    let name = Url::parse(&uri).unwrap().query_pairs().find(|(k, _)| k == "name").unwrap().1.into_owned();
    assert_eq!(name, PERMISSIONS_APP_NAME);
    assert_eq!(session.allow_list(), &permissions_scope());
    assert!(session.signer_scoped());
    for k in [21236u16, 30420, 27422] {
        assert!(!session.may_sign(Kind::Custom(k)), "kind {k}");
    }

    let dir = fresh_dir("perm-qr-only");
    let path = dir.join("admin_session.json");
    let app = Keys::generate();
    let file = |scope: Option<SignScope>| PersistedSession {
        app_secret_key: app.secret_key().to_secret_hex(),
        bunker_uri: BUNKER.to_string(),
        scope,
    };
    // A pasted or older session: unscoped. Refused.
    crate::signet::native_signer::save_session_to(&path, &file(None)).unwrap();
    assert!(restore_permissions_session(&path).is_err(), "an unscoped session is not the permissions pairing");
    // One paired for the play kinds: refused.
    crate::signet::native_signer::save_session_to(&path, &file(Some(crate::signet::native_signer::play_scope())))
        .unwrap();
    assert!(restore_permissions_session(&path).is_err());
    // A QR permissions pairing restores, still limited to the admin kind.
    crate::signet::native_signer::save_session_to(&path, &file(Some(permissions_scope()))).unwrap();
    let restored = restore_permissions_session(&path).unwrap().unwrap();
    assert!(restored.may_sign(Kind::Custom(ADMIN_RECORD_KIND)));
    assert!(!restored.may_sign(Kind::Custom(21236)));
    // And the play pairing's paste path never carries the admin kind.
    let pasted = crate::signet::native_signer::pair(BUNKER).unwrap();
    assert!(!pasted.may_sign(Kind::Custom(ADMIN_RECORD_KIND)));
    assert!(!pasted.signer_scoped());
}

/// Decision 1: the kinds never cross. An admin record does not pass the server or player
/// attestation verifiers, and the admin verifier accepts no 30420 (not even one with the same tags
/// and content, nor a real player attestation).
#[tokio::test]
async fn no_30420_verifier_accepts_an_admin_record_and_the_admin_verifier_accepts_no_30420() {
    let admin = Keys::generate();
    let runtime = Keys::generate().public_key();
    let req = Request::new("install", now(), Body::AdminClaim { ask_each_time: false });
    let record = sign_with(&admin, &req);
    let ts = Timestamp::now();
    assert!(crate::server_identity::attestation::verify(&record, &runtime, ts).is_err());
    assert!(crate::runtime_identity::verify_player_attestation(&record, &runtime, ts).is_err());
    assert!(verify_record(&record, "install", &Membership::default()).is_ok(), "control");

    let tags: Vec<Tag> = req.tag_rows().into_iter().map(|r| Tag::parse(r).unwrap()).collect();
    let as_30420 = EventBuilder::new(Kind::Custom(crate::server_identity::attestation::ATTESTATION_KIND), req.readable())
        .tags(tags)
        .custom_created_at(Timestamp::from(req.created_at))
        .sign_with_keys(&admin)
        .unwrap();
    assert_eq!(verify_record(&as_30420, "install", &Membership::default()).unwrap_err(), RecordError::WrongKind);
    let player_att = crate::runtime_identity::mint_player_attestation(&admin, &runtime, ts, 90).await.unwrap();
    assert_eq!(verify_record(&player_att, "install", &Membership::default()).unwrap_err(), RecordError::WrongKind);
}

/// Decision 1: the first claim is the transition from zero admins; a second self-signed claim
/// fails, now and after a restart, even when written into the file by hand.
#[test]
fn a_second_self_signed_claim_fails() {
    let mut rig = Rig::new("second-claim");
    let first = Keys::generate();
    let second = Keys::generate();
    rig.claim(&first).unwrap();
    assert_eq!(rig.claim(&second).unwrap_err(), RecordError::NotFromZeroAdmins);
    assert!(rig.store.household().is_admin(&first.public_key()));
    assert!(!rig.store.household().is_admin(&second.public_key()));

    // Two stores on one profile (two screens, or two copies of the game), both opened before any
    // claim: the second claim is checked against the file, not its stale snapshot, and fails.
    let mut a = Rig::new("second-claim-two-stores");
    let mut b_store = HouseholdStore::open(a.paths.clone());
    let b_install = b_store.install_id();
    a.claim(&first).unwrap();
    let late = sign_with(&second, &Request::new(&b_install, now(), Body::AdminClaim { ask_each_time: false }));
    assert!(b_store.add_record(late).is_err(), "a second claim through a stale store");
    let late2 = sign_with(&second, &Request::new(&a.store.install_id(), now(), Body::AdminClaim { ask_each_time: false }));
    assert_eq!(b_store.add_record(late2).unwrap_err(), RecordError::NotFromZeroAdmins);
    a.restart();
    assert!(a.store.household().is_admin(&first.public_key()));
    assert!(!a.store.household().is_admin(&second.public_key()));
    // And a revoke through one store is not lost by a limit written through another.
    let child = Keys::generate().public_key();
    a.grant(&first, Some(child), Capability::NameTravels, GrantScope::Standing).unwrap();
    let id = crate::capability::grants(a.store.household())[0].id();
    let mut c_store = HouseholdStore::open(a.paths.clone());
    a.add(&first, Body::Revoke { record: id }).unwrap();
    let install = c_store.install_id();
    let body = Body::Limits { subject: None, off: Default::default(), guests: None };
    let limits = sign_with(&first, &c_store.household().request(&install, now(), body));
    c_store.add_record(limits).unwrap();
    a.restart();
    assert!(!a.can(PlayerRef::Persona(child), Capability::NameTravels), "the revoke survived the other store's write");

    // Appended to admin.json by hand, it is still refused on the next read.
    let forged = rig.signed(&second, Body::AdminClaim { ask_each_time: false });
    let mut f: AdminFile = serde_json::from_slice(&std::fs::read(&rig.paths.user).unwrap()).unwrap();
    f.records.push(Row { seq: 999, event: forged });
    std::fs::write(&rig.paths.user, serde_json::to_vec(&f).unwrap()).unwrap();
    rig.restart();
    assert!(rig.store.household().is_admin(&first.public_key()));
    assert!(!rig.store.household().is_admin(&second.public_key()));
    assert_eq!(rig.store.household().membership().len(), 1);

    // A later admin added by the first is fine; the second still cannot claim.
    rig.add(&first, Body::AdminAdd { subject: second.public_key(), ask_each_time: true }).unwrap();
    assert!(rig.store.household().is_admin(&second.public_key()));
    assert!(rig.store.household().membership().asks_each_time(&second.public_key()));
    // A non-admin cannot add or remove.
    let stranger = Keys::generate();
    assert_eq!(
        rig.add(&stranger, Body::AdminAdd { subject: stranger.public_key(), ask_each_time: false }).unwrap_err(),
        RecordError::NotAnAdmin
    );
    // The last admin cannot be removed by a record.
    rig.add(&first, Body::AdminRemove { subject: second.public_key() }).unwrap();
    assert_eq!(rig.add(&first, Body::AdminRemove { subject: first.public_key() }).unwrap_err(), RecordError::CannotRemove);
    rig.restart();
    assert!(rig.store.household().is_admin(&first.public_key()));
    assert!(!rig.store.household().is_admin(&second.public_key()));
}

/// Decision 1 ("what the admin sees"): the record accepted is the request shown. Its readable
/// content carries the four-word check phrase of that request; a record signed with the words of
/// another request, or with any field changed, is refused. An unknown role is refused.
#[test]
fn the_record_shown_and_the_record_accepted_agree() {
    let mut rig = Rig::new("shown-accepted");
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let child = Keys::generate().public_key();
    let other = Keys::generate().public_key();

    let shown = rig.request(Body::Grant {
        subject: Some(child),
        capability: Capability::NameTravels,
        scope: GrantScope::Standing,
        expires: None,
    });
    let phrase = shown.check_phrase();
    assert_eq!(phrase.split(' ').count(), 4, "four words: {phrase}");
    assert!(shown.readable().contains(&phrase));
    let ok = sign_with(&admin, &shown);
    let h = rig.store.household().clone();
    let rec = verify_record(&ok, h.install_id().unwrap(), h.membership()).unwrap();
    assert_eq!(rec.request(), &shown, "the record accepted is the request shown");
    rig.store.add_record(ok).unwrap();

    // The admin was shown a grant for `other`; the game swapped in `child` but kept the content.
    let shown_other = Request { body: Body::Grant { subject: Some(other), capability: Capability::NameTravels, scope: GrantScope::Standing, expires: None }, ..shown.clone() };
    assert_ne!(shown_other.check_phrase(), phrase, "a different request has different words");
    let swapped = shown.unsigned(admin.public_key()).unwrap();
    let swapped = EventBuilder::new(Kind::Custom(ADMIN_RECORD_KIND), shown_other.readable())
        .tags(swapped.tags.to_vec())
        .custom_created_at(swapped.created_at)
        .sign_with_keys(&admin)
        .unwrap();
    assert_eq!(rig.store.add_record(swapped).unwrap_err(), RecordError::CheckPhraseMismatch);
    // Every field moves the words: scope, capability, install.
    for changed in [
        Request { body: Body::Grant { subject: Some(child), capability: Capability::NameTravels, scope: GrantScope::Once, expires: None }, ..shown.clone() },
        Request { body: Body::Grant { subject: Some(child), capability: Capability::ChatAnyone, scope: GrantScope::Standing, expires: None }, ..shown.clone() },
        Request { install_id: "elsewhere".into(), ..shown.clone() },
    ] {
        assert_ne!(changed.check_phrase(), phrase);
    }

    // An unknown role, otherwise well formed and signed by the admin, is refused.
    let install = rig.store.install_id();
    let unknown = EventBuilder::new(Kind::Custom(ADMIN_RECORD_KIND), "Open everything. Check words: a b c d.")
        .tags([Tag::parse(["role", "open-everything"]).unwrap(), Tag::parse(["install", install.as_str()]).unwrap()])
        .sign_with_keys(&admin)
        .unwrap();
    assert_eq!(rig.store.add_record(unknown).unwrap_err(), RecordError::UnknownRole);
    assert!(!rig.can(PlayerRef::Persona(child), Capability::ChatAnyone));
    assert!(rig.can(PlayerRef::Persona(child), Capability::NameTravels));
}

/// Decision 13: the whole-computer record is read first and, when present, the per-user one is
/// ignored: its admin is not an admin and cannot grant. A present but unreadable system record
/// fails closed (administered, nobody is an admin).
#[test]
fn the_system_record_wins_over_a_per_user_one() {
    let sys_dir = fresh_dir("system-record-sys");
    let sys = sys_dir.join("etc").join("admin.json");
    let parent = Keys::generate();
    let child = Keys::generate();

    // The child claims in the per-user record first (no system record yet).
    let mut rig = Rig::with_system("system-record", Some(sys.clone()));
    rig.claim(&child).unwrap();
    assert!(rig.store.household().is_admin(&child.public_key()));

    // The computer's administrator writes the system record.
    let install = "machine-install";
    let claim = sign_with(&parent, &Request::new(install, now(), Body::AdminClaim { ask_each_time: false }));
    write_system_record(&sys, install, &[claim]);
    rig.restart();
    let h = &rig.store.household().clone();
    assert_eq!(h.source(), Source::System);
    assert!(h.is_admin(&parent.public_key()));
    assert!(!h.is_admin(&child.public_key()), "the per-user record is ignored");
    assert_eq!(rig.store.install_id(), install);
    // The per-user admin's grant to themself is ignored; the system admin's grant counts.
    let me = PlayerRef::Persona(child.public_key());
    assert_eq!(
        rig.grant(&child, Some(child.public_key()), Capability::ChatAnyone, GrantScope::Standing).unwrap_err(),
        RecordError::NotAnAdmin
    );
    rig.grant(&parent, Some(child.public_key()), Capability::NameTravels, GrantScope::Standing).unwrap();
    assert!(rig.can(me, Capability::NameTravels));
    assert!(!rig.can(me, Capability::ChatAnyone));
    // Membership cannot change through the game while locked (no writer).
    assert_eq!(
        rig.add(&parent, Body::AdminAdd { subject: child.public_key(), ask_each_time: false }).unwrap_err(),
        RecordError::LockedForTheComputer
    );

    // An unreadable system record: still administered, nobody is an admin.
    std::fs::write(&sys, b"not json").unwrap();
    rig.restart();
    let h = &rig.store.household().clone();
    assert_eq!(h.source(), Source::SystemUnreadable);
    assert!(h.has_admin());
    assert!(!h.is_admin(&child.public_key()) && !h.is_admin(&parent.public_key()));
    assert!(!rig.can(PlayerRef::NoPersona, Capability::LanPlay));
    assert!(!crate::capability::allowed(h, &PlayerRef::NoPersona, crate::capability::Limit::TypedChat), "every limit on");
}

/// The scope travels with the session file: a file written before scopes existed reads as
/// unscoped (G2b ends it at the first claim) and restores limited to the play kinds; a saved QR
/// play pairing carries its scope. (Persisting a restored session reaches the relay, so it is not
/// exercised here.)
#[test]
fn an_old_session_file_reads_as_unscoped() {
    let dir = fresh_dir("old-session");
    let path = dir.join("signet_session.json");
    let app = Keys::generate();
    let old = format!(r#"{{"app_secret_key":"{}","bunker_uri":"{BUNKER}"}}"#, app.secret_key().to_secret_hex());
    std::fs::write(&path, old).unwrap();
    let persisted = crate::signet::native_signer::load_session_from(&path).unwrap().unwrap();
    assert_eq!(persisted.scope, None, "an old file is unscoped");
    let s = crate::signet::native_signer::restore_signer_from(
        &path,
        signet_nip46_client::SessionOptions::default(),
        crate::signet::native_signer::play_scope(),
    )
    .unwrap()
    .unwrap();
    assert!(!s.signer_scoped());
    assert!(s.may_sign(Kind::Custom(21236)) && s.may_sign(Kind::Custom(30420)));
    assert!(!s.may_sign(Kind::Custom(ADMIN_RECORD_KIND)));
    // The JSON of an unscoped session carries no scope at all.
    let json = serde_json::to_string(&persisted).unwrap();
    assert!(!json.contains("scope"), "{json}");
    // A restored record of a QR play pairing carries the play scope and restores scoped.
    let scoped = PersistedSession { scope: Some(crate::signet::native_signer::play_scope()), ..persisted };
    crate::signet::native_signer::save_session_to(&path, &scoped).unwrap();
    let s = crate::signet::native_signer::restore_signer_from(
        &path,
        signet_nip46_client::SessionOptions::default(),
        crate::signet::native_signer::play_scope(),
    )
    .unwrap()
    .unwrap();
    assert!(s.signer_scoped());
}
