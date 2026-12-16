//! S10a G1-fix tests: acceptance order and a removed admin (D-G1-1), fail closed on a file that
//! cannot be read, the writers' lock, re-reading before every policy read, repeated ids, the
//! signer's answer, the permissions pairing at the entry point, and the install commitment.

use std::sync::Mutex;
use std::time::Duration;

use nostr::signer::SignerBackend;
use nostr::util::BoxedFuture;
use nostr::{Keys, NostrSigner, SignerError, UnsignedEvent};

use super::test_rig::{fresh_dir, now, sign_with, Rig};
use super::*;
use crate::capability::{
    allowed, approval_switch_on, approved, can, grants, guest_level, Capability, GrantScope, GuestLevel, Limit,
    PlayerRef, PolicyCtx,
};

fn child() -> (PublicKey, PlayerRef) {
    let pk = Keys::generate().public_key();
    (pk, PlayerRef::Persona(pk))
}

fn standing(subject: PublicKey, capability: Capability) -> Body {
    Body::Grant { subject: Some(subject), capability, scope: GrantScope::Standing, expires: None }
}

fn limits(subject: PublicKey, off: &[Limit]) -> Body {
    Body::Limits { subject: Some(subject), off: off.iter().copied().collect(), guests: None }
}

fn read(p: &Path) -> Vec<u8> {
    std::fs::read(p).unwrap()
}

/// D-G1-1: removing admin B ends B's grants, approvals and switch-off for good (a re-add does not
/// bring them back), while B's revoke and limits still hold, now and after a restart, until a
/// remaining admin signs otherwise.
#[test]
fn a_removed_admins_limits_and_revokes_still_hold() {
    let mut rig = Rig::new("removed-admin");
    let (a, b) = (Keys::generate(), Keys::generate());
    rig.claim(&a).unwrap();
    rig.add(&a, Body::AdminAdd { subject: b.public_key(), ask_each_time: false }).unwrap();
    let (child_pk, child) = child();
    let contact = Keys::generate().public_key();
    rig.add(&a, standing(child_pk, Capability::NameTravels)).unwrap();
    let a_grant = grants(rig.store.household())[0].id();
    rig.add(&b, Body::Revoke { record: a_grant }).unwrap();
    rig.add(&b, limits(child_pk, &[Limit::TypedChat])).unwrap();
    rig.add(&b, standing(child_pk, Capability::TravelBeyondContacts)).unwrap();
    rig.add(&b, Body::Approve { subject: child_pk, contact: Some(contact) }).unwrap();
    rig.add(&b, Body::ApprovalSwitch { on: false }).unwrap();
    // Control: B's decisions count while B is an admin.
    assert!(rig.can(child, Capability::TravelBeyondContacts));
    assert!(approved(rig.store.household(), &child_pk, Some(&contact)));
    assert!(!approval_switch_on(rig.store.household()));

    rig.add(&a, Body::AdminRemove { subject: b.public_key() }).unwrap();
    for restart in [false, true] {
        if restart {
            rig.restart();
        }
        assert!(!rig.store.household().is_admin(&b.public_key()));
        assert!(!rig.can(child, Capability::NameTravels), "B's revoke still holds (restart {restart})");
        assert!(!allowed(rig.store.household(), &child, Limit::TypedChat), "B's limit still holds (restart {restart})");
        assert!(!rig.can(child, Capability::TravelBeyondContacts), "B's grant ends (restart {restart})");
        assert!(!approved(rig.store.household(), &child_pk, Some(&contact)), "B's approval ends");
        assert!(approval_switch_on(rig.store.household()), "B's switch-off ends");
    }

    // Re-adding B does not bring back what B let happen before the removal.
    rig.add(&a, Body::AdminAdd { subject: b.public_key(), ask_each_time: false }).unwrap();
    assert!(!rig.can(child, Capability::TravelBeyondContacts), "a removal ends a grant for good");
    // A remaining admin lifts explicitly: a new grant, new limits.
    rig.add(&a, standing(child_pk, Capability::NameTravels)).unwrap();
    rig.add(&a, limits(child_pk, &[])).unwrap();
    rig.restart();
    assert!(rig.can(child, Capability::NameTravels));
    assert!(allowed(rig.store.household(), &child, Limit::TypedChat));
}

/// F2: the system path is read directly (a folder that cannot be searched is not "absent"), and a
/// per-user record that cannot be read, or holds a damaged row, locks the household: administered,
/// nobody is an admin, no claim, no default LAN play, every limit on, and the file is not written.
#[test]
fn an_unreadable_admin_record_locks_the_household() {
    let locked_check = |rig: &mut Rig, source: Source| {
        let h = rig.store.household().clone();
        assert_eq!(h.source(), source);
        assert!(h.has_admin() && h.locked() && h.membership().is_empty());
        assert!(!rig.can(PlayerRef::NoPersona, Capability::LanPlay), "no default LAN play");
        for l in Limit::ALL {
            assert!(!allowed(&h, &PlayerRef::NoPersona, l), "{l:?} is off while locked");
        }
        let stranger = Keys::generate();
        assert_eq!(rig.claim(&stranger).unwrap_err(), RecordError::Unreadable, "no claim while locked");
    };

    // A per-user record that is not JSON.
    let mut rig = Rig::new("locked-user");
    let a = Keys::generate();
    rig.claim(&a).unwrap();
    std::fs::write(&rig.paths.user, b"{ damaged").unwrap();
    rig.restart();
    locked_check(&mut rig, Source::UserUnreadable);
    assert_eq!(rig.claim(&a).unwrap_err(), RecordError::Unreadable);
    assert_eq!(read(&rig.paths.user), b"{ damaged", "never written over");

    // Valid JSON with a damaged row (a signature that no longer checks) is not skipped.
    let mut rig = Rig::new("locked-row");
    let b = Keys::generate();
    rig.claim(&a).unwrap();
    rig.add(&a, Body::AdminAdd { subject: b.public_key(), ask_each_time: false }).unwrap();
    let mut f: AdminFile = serde_json::from_slice(&read(&rig.paths.user)).unwrap();
    f.records[1].event.content.push('!');
    std::fs::write(&rig.paths.user, serde_json::to_vec(&f).unwrap()).unwrap();
    let before = read(&rig.paths.user);
    rig.restart();
    locked_check(&mut rig, Source::UserUnreadable);
    assert_eq!(read(&rig.paths.user), before);

    // A system record whose folder cannot be searched: `exists()` says false, a read says
    // permission denied. Locked, and the per-user claim does not count. (Root ignores modes.)
    #[cfg(unix)]
    if unsafe { libc::geteuid() } != 0 {
        use std::os::unix::fs::PermissionsExt;
        let sys_dir = fresh_dir("locked-system-dir").join("etc");
        std::fs::create_dir_all(&sys_dir).unwrap();
        let mut rig = Rig::with_system("locked-system", Some(sys_dir.join("admin.json")));
        let child = Keys::generate();
        rig.claim(&child).unwrap();
        std::fs::set_permissions(&sys_dir, std::fs::Permissions::from_mode(0o000)).unwrap();
        assert!(!sys_dir.join("admin.json").exists(), "the case exists() hides");
        rig.restart();
        let h = rig.store.household().clone();
        std::fs::set_permissions(&sys_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(h.source(), Source::SystemUnreadable);
        assert!(!h.is_admin(&child.public_key()), "the per-user record does not take over");
        assert!(h.locked());
    }
}

/// F3: a `grants.json` that cannot be read, or holds a damaged row (a revoke among them), is the
/// restricted policy: every limit on, no grant, guests off. Nothing is written over it.
#[test]
fn an_unreadable_grants_file_is_the_restricted_policy() {
    let mut rig = Rig::new("grants-unreadable");
    let a = Keys::generate();
    rig.claim(&a).unwrap();
    let (child_pk, child) = child();
    rig.add(&a, standing(child_pk, Capability::NameTravels)).unwrap();
    rig.add(&a, standing(child_pk, Capability::ChatAnyone)).unwrap();
    let good = read(&rig.paths.grants);
    let restricted = |rig: &mut Rig, why: &str| {
        let h = rig.store.household().clone();
        assert!(h.restricted() && !h.locked(), "{why}");
        assert!(h.is_admin(&a.public_key()), "{why}: the membership still reads");
        assert!(!rig.can(child, Capability::NameTravels) && !rig.can(child, Capability::ChatAnyone), "{why}");
        for l in Limit::ALL {
            assert!(!allowed(&h, &child, l), "{why}: {l:?} is off");
        }
        assert_eq!(guest_level(&h), GuestLevel::Off, "{why}");
        assert!(approval_switch_on(&h), "{why}");
    };

    // Not JSON: seen at the next question, with no restart.
    std::fs::write(&rig.paths.grants, b"not json").unwrap();
    restricted(&mut rig, "not json");
    for scope in [GrantScope::Standing, GrantScope::Once] {
        let body = Body::Grant { subject: Some(child_pk), capability: Capability::TravelBeyondContacts, scope, expires: None };
        assert_eq!(rig.add(&a, body).unwrap_err(), RecordError::Unreadable);
    }
    assert_eq!(read(&rig.paths.grants), b"not json", "left for recovery");

    // A revoke row that no longer parses as a record: a read failure, not a skip.
    std::fs::write(&rig.paths.grants, &good).unwrap();
    rig.restart();
    assert!(rig.can(child, Capability::NameTravels), "control: the file reads again");
    let id = grants(rig.store.household())[0].id();
    rig.add(&a, Body::Revoke { record: id }).unwrap();
    let mut v: serde_json::Value = serde_json::from_slice(&read(&rig.paths.grants)).unwrap();
    let last = v["records"].as_array().unwrap().len() - 1;
    v["records"][last]["event"]["tags"] = serde_json::json!("damaged");
    std::fs::write(&rig.paths.grants, serde_json::to_vec(&v).unwrap()).unwrap();
    rig.restart();
    restricted(&mut rig, "a malformed revoke row");

    // A revoke row whose signature no longer checks: the same.
    let mut f: GrantsFile = serde_json::from_slice(&good).unwrap();
    f.records[0].event.content.push('!');
    std::fs::write(&rig.paths.grants, serde_json::to_vec(&f).unwrap()).unwrap();
    rig.restart();
    restricted(&mut rig, "a row whose signature does not check");
}

/// F4: two stores on one profile racing (one appends a revoke and is held between its re-read and
/// its write; the other appends limits meanwhile) keep both records: the second writer waits for
/// the lock and re-reads.
#[test]
fn two_stores_racing_a_revoke_and_an_append_keep_both() {
    let mut rig = Rig::new("race");
    let a = Keys::generate();
    rig.claim(&a).unwrap();
    let (child_pk, child) = child();
    rig.add(&a, standing(child_pk, Capability::NameTravels)).unwrap();
    let id = grants(rig.store.household())[0].id();
    let revoke = rig.signed(&a, Body::Revoke { record: id });
    let limit = rig.signed(&a, limits(child_pk, &[Limit::TypedChat]));

    let mut other = HouseholdStore::open(rig.paths.clone());
    let (paused_tx, paused_rx) = std::sync::mpsc::channel::<()>();
    let paused_tx = Mutex::new(paused_tx);
    rig.store.pause_before_commit = Some(Box::new(move || {
        let _ = paused_tx.lock().unwrap().send(());
        // Long enough for the other writer to finish, if nothing holds it back.
        std::thread::sleep(Duration::from_millis(400));
    }));
    let racer = std::thread::spawn(move || {
        paused_rx.recv_timeout(Duration::from_secs(20)).expect("the first writer reached its pause");
        other.add_record(limit)
    });
    rig.store.add_record(revoke).unwrap();
    racer.join().unwrap().unwrap();
    rig.store.pause_before_commit = None;

    rig.restart();
    assert!(!rig.can(child, Capability::NameTravels), "the revoke is kept");
    assert!(!allowed(rig.store.household(), &child, Limit::TypedChat), "and the limit written beside it");
}

/// F5: two stores already open. A revoke through one holds at the other's next question, and a
/// limit through the other holds here, with no restart.
#[test]
fn a_revoke_in_one_open_store_holds_in_another() {
    let mut rig = Rig::new("two-open");
    let a = Keys::generate();
    rig.claim(&a).unwrap();
    let (child_pk, child) = child();
    rig.add(&a, standing(child_pk, Capability::NameTravels)).unwrap();
    let mut other = HouseholdStore::open(rig.paths.clone());
    let can_in = |s: &mut HouseholdStore| {
        can(&child, Capability::NameTravels, &PolicyCtx { household: s.household(), now: now(), operator_allows: true })
    };
    assert!(can_in(&mut other), "control");
    let id = grants(rig.store.household())[0].id();
    rig.add(&a, Body::Revoke { record: id }).unwrap();
    assert!(!can_in(&mut other), "the other store sees the revoke at its next question");

    let limit = rig.signed(&a, limits(child_pk, &[Limit::TypedChat]));
    other.add_record(limit).unwrap();
    assert!(!allowed(rig.store.household(), &child, Limit::TypedChat), "and this one sees the other's limit");
}

/// F6: an id already in the history is ignored, on append and on replay. A delayed retry of an
/// older limits record does not undo newer limits, and a removed admin's add, appended again,
/// does not bring them back.
#[test]
fn a_repeated_record_counts_once() {
    let mut rig = Rig::new("repeated");
    let (a, b) = (Keys::generate(), Keys::generate());
    rig.claim(&a).unwrap();
    let (child_pk, child) = child();
    let older = rig.signed(&a, limits(child_pk, &[Limit::TypedChat]));
    rig.store.add_record(older.clone()).unwrap();
    rig.add(&a, limits(child_pk, &[])).unwrap();
    assert!(allowed(rig.store.household(), &child, Limit::TypedChat));
    assert_eq!(rig.store.add_record(older.clone()).unwrap_err(), RecordError::Duplicate);
    assert!(allowed(rig.store.household(), &child, Limit::TypedChat), "the retry changed nothing");

    // Appended again by hand as the newest row: still ignored on replay.
    let mut f: GrantsFile = serde_json::from_slice(&read(&rig.paths.grants)).unwrap();
    f.records.push(Row { seq: 10_000, event: older });
    std::fs::write(&rig.paths.grants, serde_json::to_vec(&f).unwrap()).unwrap();
    rig.restart();
    assert!(allowed(rig.store.household(), &child, Limit::TypedChat), "replayed once only");

    // A removed admin's add, appended again by hand.
    let add_b = rig.signed(&a, Body::AdminAdd { subject: b.public_key(), ask_each_time: false });
    rig.store.add_record(add_b.clone()).unwrap();
    rig.add(&a, Body::AdminRemove { subject: b.public_key() }).unwrap();
    let mut f: AdminFile = serde_json::from_slice(&read(&rig.paths.user)).unwrap();
    f.records.push(Row { seq: 20_000, event: add_b });
    std::fs::write(&rig.paths.user, serde_json::to_vec(&f).unwrap()).unwrap();
    rig.restart();
    assert!(!rig.store.household().is_admin(&b.public_key()), "a repeated add does not reinstate");
}

/// A signer that answers with a record of its choosing.
#[derive(Debug)]
struct Lying {
    keys: Keys,
    answer: Option<Request>,
}

impl NostrSigner for Lying {
    fn backend(&self) -> SignerBackend<'_> {
        SignerBackend::Keys
    }
    fn get_public_key(&self) -> BoxedFuture<'_, Result<PublicKey, SignerError>> {
        self.keys.get_public_key()
    }
    fn sign_event(&self, unsigned: UnsignedEvent) -> BoxedFuture<'_, Result<Event, SignerError>> {
        let unsigned = match &self.answer {
            Some(req) => req.unsigned(self.keys.public_key()).unwrap(),
            None => unsigned,
        };
        self.keys.sign_event(unsigned)
    }
    fn nip04_encrypt<'a>(&'a self, pk: &'a PublicKey, c: &'a str) -> BoxedFuture<'a, Result<String, SignerError>> {
        self.keys.nip04_encrypt(pk, c)
    }
    fn nip04_decrypt<'a>(&'a self, pk: &'a PublicKey, c: &'a str) -> BoxedFuture<'a, Result<String, SignerError>> {
        self.keys.nip04_decrypt(pk, c)
    }
    fn nip44_encrypt<'a>(&'a self, pk: &'a PublicKey, c: &'a str) -> BoxedFuture<'a, Result<String, SignerError>> {
        self.keys.nip44_encrypt(pk, c)
    }
    fn nip44_decrypt<'a>(&'a self, pk: &'a PublicKey, c: &'a str) -> BoxedFuture<'a, Result<String, SignerError>> {
        self.keys.nip44_decrypt(pk, c)
    }
}

/// F8: the record accepted from the signer is the one shown. A signer that answers a once-only
/// request with a valid standing grant, or with a record from another key, is refused.
#[tokio::test]
async fn the_signer_must_return_the_record_shown() {
    let admin = Keys::generate();
    let child = Keys::generate().public_key();
    let once = Request::new(
        "install",
        now(),
        Body::Grant { subject: Some(child), capability: Capability::NameTravels, scope: GrantScope::Once, expires: None },
    );
    let standing_req = Request { body: standing(child, Capability::NameTravels), ..once.clone() };

    let honest = Lying { keys: admin.clone(), answer: None };
    let ev = sign_request_with(&honest, &once).await.unwrap();
    assert_eq!(verify_record(&ev, "install", &Membership::default()).unwrap_err(), RecordError::NotAnAdmin);
    assert_eq!(parse_request(&ev, "install").unwrap(), once, "control: the honest answer is the request");

    let swapped = Lying { keys: admin.clone(), answer: Some(standing_req) };
    assert!(sign_request_with(&swapped, &once).await.is_err(), "a different valid record is refused");
    let later = Lying { keys: admin.clone(), answer: Some(Request { created_at: once.created_at + 1, ..once.clone() }) };
    assert!(sign_request_with(&later, &once).await.is_err(), "a different time is refused");

    // Another key's record (the right request, signed by someone else).
    #[derive(Debug)]
    struct OtherKey(Keys, Keys);
    impl NostrSigner for OtherKey {
        fn backend(&self) -> SignerBackend<'_> {
            SignerBackend::Keys
        }
        fn get_public_key(&self) -> BoxedFuture<'_, Result<PublicKey, SignerError>> {
            self.0.get_public_key()
        }
        fn sign_event(&self, unsigned: UnsignedEvent) -> BoxedFuture<'_, Result<Event, SignerError>> {
            let mut u = unsigned;
            u.pubkey = self.1.public_key();
            u.id = None;
            self.1.sign_event(u)
        }
        fn nip04_encrypt<'a>(&'a self, pk: &'a PublicKey, c: &'a str) -> BoxedFuture<'a, Result<String, SignerError>> {
            self.0.nip04_encrypt(pk, c)
        }
        fn nip04_decrypt<'a>(&'a self, pk: &'a PublicKey, c: &'a str) -> BoxedFuture<'a, Result<String, SignerError>> {
            self.0.nip04_decrypt(pk, c)
        }
        fn nip44_encrypt<'a>(&'a self, pk: &'a PublicKey, c: &'a str) -> BoxedFuture<'a, Result<String, SignerError>> {
            self.0.nip44_encrypt(pk, c)
        }
        fn nip44_decrypt<'a>(&'a self, pk: &'a PublicKey, c: &'a str) -> BoxedFuture<'a, Result<String, SignerError>> {
            self.0.nip44_decrypt(pk, c)
        }
    }
    let other = OtherKey(admin.clone(), Keys::generate());
    assert!(sign_request_with(&other, &once).await.is_err(), "another key's record is refused");
}

/// F9: the production entry point asks only a QR permissions pairing, and refuses a play pairing
/// (QR or pasted) before any call to the signer, `get_public_key` included.
#[tokio::test]
async fn only_the_permissions_pairing_is_asked_to_sign() {
    let play_qr = signet_nip46_client::BunkerSession::pair_nostrconnect(
        ["wss://relay.trotters.cc".to_string()],
        "Axe'n'Stax",
        signet_nip46_client::SessionOptions { timeout: Duration::from_millis(50) },
        crate::signet::native_signer::play_scope(),
    )
    .unwrap()
    .1;
    let pasted = crate::signet::native_signer::pair(
        "bunker://79dff8f82963424e0bb02708a22e44b4980893e3a4be0fa3cb60a43b946764e3?relay=wss://relay.trotters.cc",
    )
    .unwrap();
    let req = Request::new("i", now(), Body::AdminClaim { ask_each_time: false });
    for session in [&play_qr, &pasted] {
        let err = sign_request(session, &req).await.unwrap_err();
        assert!(err.contains("only the permissions pairing"), "refused before the signer is asked: {err}");
    }
}

/// F11: the install id never leaves the machine. A record carries HMAC-SHA256(install id,
/// "axenstax-household-v1") instead, and the game checks that commitment.
#[test]
fn the_install_id_never_leaves_the_machine() {
    use hmac::{Hmac, KeyInit, Mac};
    let mut rig = Rig::new("install-commitment");
    let a = Keys::generate();
    let install = rig.store.install_id();
    let claim = rig.signed(&a, Body::AdminClaim { ask_each_time: false });
    let (child_pk, _) = child();
    let grant = rig.signed(&a, standing(child_pk, Capability::NameTravels));
    let mut mac = Hmac::<Sha256>::new_from_slice(install.as_bytes()).unwrap();
    mac.update(b"axenstax-household-v1");
    let expected = hex::encode(mac.finalize().into_bytes());
    for ev in [&claim, &grant] {
        let json = serde_json::to_string(ev).unwrap();
        assert!(!json.contains(&install), "the raw install id is in the record: {json}");
        let tag = ev.tags.iter().find(|t| t.as_slice()[0] == "install").unwrap().as_slice()[1].clone();
        assert_eq!(tag, expected);
    }
    assert_ne!(install_commitment(&install), install_commitment("another install"));
    rig.store.add_record(claim).unwrap();
    rig.store.add_record(grant).unwrap();
    assert!(rig.can(PlayerRef::Persona(child_pk), Capability::NameTravels), "the commitment is what is checked");
    // The file on this machine keeps the id itself.
    assert!(String::from_utf8(read(&rig.paths.user)).unwrap().contains(&install));
}

// ─── D-G4a-1: the process's one `Once` table ────────────────────────────────

fn can_in(s: &mut HouseholdStore, who: &PlayerRef, cap: Capability) -> bool {
    can(who, cap, &PolicyCtx { household: s.household(), now: now(), operator_allows: true })
}

/// D-G4a-1: a `Once` grant kept through one store (the grown-ups page's) is seen by every other
/// reader in the game: a store opened afterwards (the join rules, the doors, chat, the gate each
/// open their own), and one already open, at its next question. A table kept per store fails here.
#[test]
fn a_once_grant_is_seen_by_every_reader_in_the_game() {
    let mut rig = Rig::new("once-shared");
    let a = Keys::generate();
    rig.claim(&a).unwrap();
    let (child_pk, child) = child();
    let mut already_open = HouseholdStore::open(rig.paths.clone());
    assert!(!can_in(&mut already_open, &child, Capability::NameTravels), "control: not on yet");

    rig.grant(&a, Some(child_pk), Capability::NameTravels, GrantScope::Once).unwrap();
    assert!(can_in(&mut rig.store, &child, Capability::NameTravels), "the store that kept it");
    let mut opened_after = HouseholdStore::open(rig.paths.clone());
    assert!(can_in(&mut opened_after, &child, Capability::NameTravels), "a second store opened afterwards sees it");
    assert_eq!(grants(opened_after.household()).iter().map(|g| g.scope()).collect::<Vec<_>>(), vec![GrantScope::Once]);
    assert!(can_in(&mut already_open, &child, Capability::NameTravels), "a store already open sees it at its next question");
}

/// D-G4a-1: the game closing clears the table (the exit hook calls `end_once_grants`; a test clears
/// only its own profile, since tests share the process). The grant ends for every store, and the
/// grant was never written: the files are byte for byte what they were before it.
#[test]
fn a_once_grant_ends_when_the_game_closes() {
    let mut rig = Rig::new("once-closes");
    let a = Keys::generate();
    rig.claim(&a).unwrap();
    let (child_pk, child) = child();
    let files = |rig: &Rig| (std::fs::read(&rig.paths.user).ok(), std::fs::read(&rig.paths.grants).ok());
    let before = files(&rig);
    rig.grant(&a, Some(child_pk), Capability::NameTravels, GrantScope::Once).unwrap();
    let mut other = HouseholdStore::open(rig.paths.clone());
    assert!(can_in(&mut other, &child, Capability::NameTravels), "control: on while the game runs");
    assert_eq!(files(&rig), before, "a Once grant is never written");

    end_once_grants_at(&rig.paths);
    assert!(!can_in(&mut rig.store, &child, Capability::NameTravels), "ended in the store that kept it");
    assert!(!can_in(&mut other, &child, Capability::NameTravels), "and in every other one");
    let mut reopened = HouseholdStore::open(rig.paths.clone());
    assert!(!can_in(&mut reopened, &child, Capability::NameTravels), "and the next game has none");
    assert!(grants(reopened.household()).is_empty());
    assert_eq!(files(&rig), before, "nothing was written");
}

/// D-G4a-1: a revoke of a `Once` grant's record, made through any store, ends it for every reader
/// at its next question, with the game still running.
#[test]
fn a_revoke_ends_a_once_grant() {
    let mut rig = Rig::new("once-revoked");
    let a = Keys::generate();
    rig.claim(&a).unwrap();
    let (child_pk, child) = child();
    rig.grant(&a, Some(child_pk), Capability::NameTravels, GrantScope::Once).unwrap();
    let mut reader = HouseholdStore::open(rig.paths.clone());
    assert!(can_in(&mut reader, &child, Capability::NameTravels), "control");
    let id = grants(rig.store.household())[0].id();

    let mut page = HouseholdStore::open(rig.paths.clone());
    page.add_record(rig.signed(&a, Body::Revoke { record: id })).unwrap();
    assert!(!can_in(&mut reader, &child, Capability::NameTravels), "a reader already open");
    assert!(!can_in(&mut rig.store, &child, Capability::NameTravels), "the store that kept it");
    assert!(!can_in(&mut HouseholdStore::open(rig.paths.clone()), &child, Capability::NameTravels), "a new one");
}

/// D-G4a-4: a revoke of one grant ends every grant for that line (the same persona and capability),
/// whichever scope it was given with and whichever one the revoke names; another persona's grant,
/// another capability's, and a grant signed after the revoke are not touched.
#[test]
fn a_revoke_ends_every_grant_for_that_line_whichever_scope() {
    for revoke_the_once_one in [false, true] {
        let mut rig = Rig::new(if revoke_the_once_one { "line-revoke-once" } else { "line-revoke-always" });
        let a = Keys::generate();
        rig.claim(&a).unwrap();
        let (other_pk, other) = child();
        let (child_pk, child) = child();
        rig.grant(&a, Some(child_pk), Capability::NameTravels, GrantScope::Standing).unwrap();
        rig.grant(&a, Some(child_pk), Capability::NameTravels, GrantScope::Once).unwrap();
        rig.grant(&a, Some(child_pk), Capability::TravelBeyondContacts, GrantScope::Standing).unwrap();
        rig.grant(&a, Some(other_pk), Capability::NameTravels, GrantScope::Once).unwrap();
        let mut reader = HouseholdStore::open(rig.paths.clone());
        assert!(can_in(&mut reader, &child, Capability::NameTravels), "control: on");

        let wanted = if revoke_the_once_one { GrantScope::Once } else { GrantScope::Standing };
        let id = grants(rig.store.household())
            .into_iter()
            .find(|g| g.subject() == Some(child_pk) && g.capability() == Capability::NameTravels && g.scope() == wanted)
            .unwrap()
            .id();
        let ev = rig.signed(&a, Body::Revoke { record: id });
        rig.store.add_record(ev).unwrap();

        for (who, store) in [("the revoking store", &mut rig.store), ("a reader already open", &mut reader)] {
            assert!(!can_in(store, &child, Capability::NameTravels), "{who}: neither scope is left (revoked once: {revoke_the_once_one})");
            assert!(
                grants(store.household()).iter().all(|g| !(g.subject() == Some(child_pk) && g.capability() == Capability::NameTravels)),
                "{who}: no grant for the line is listed"
            );
            assert!(can_in(store, &other, Capability::NameTravels), "{who}: another persona's grant stands");
        }
        let mut fresh = HouseholdStore::open(rig.paths.clone());
        assert!(!can_in(&mut fresh, &child, Capability::NameTravels), "a new store");

        // Granted afresh after the revoke, the line is on again.
        rig.grant(&a, Some(child_pk), Capability::NameTravels, GrantScope::Once).unwrap();
        assert!(can_in(&mut rig.store, &child, Capability::NameTravels), "a later grant counts");
    }
}

// ─── S10a review fixes D-R2 and store:515 ───────────────────────────────────

/// D-R2: this game holds a standing grant and a `Once` grant for one line; another copy of the
/// game, which cannot see this game's `Once` table, revokes the line. The `Once` grant was
/// accepted first, so the revoke ends it too. With `Once` grants taking sequence numbers, the
/// other copy's revoke gets the same number as the `Once` grant and folds before it. A `Once`
/// grant made after the revoke counts.
#[test]
fn a_revoke_from_another_game_ends_an_earlier_once() {
    let mut rig = Rig::new("once-other-game");
    let a = Keys::generate();
    rig.claim(&a).unwrap();
    let (child_pk, child) = child();
    rig.grant(&a, Some(child_pk), Capability::NameTravels, GrantScope::Standing).unwrap();
    rig.grant(&a, Some(child_pk), Capability::NameTravels, GrantScope::Once).unwrap();
    let mut other = HouseholdStore::open_in_another_game(rig.paths.clone());
    assert_eq!(grants(other.household()).len(), 1, "control: the other game sees only the standing grant");
    let standing_id = grants(other.household())[0].id();
    let revoke = rig.signed(&a, Body::Revoke { record: standing_id });
    other.add_record(revoke).unwrap();
    assert!(!can_in(&mut rig.store, &child, Capability::NameTravels), "the earlier Once grant ends with the line");
    assert!(!can_in(&mut other, &child, Capability::NameTravels), "and the other game agrees");

    rig.grant(&a, Some(child_pk), Capability::NameTravels, GrantScope::Once).unwrap();
    assert!(can_in(&mut rig.store, &child, Capability::NameTravels), "a Once grant after the revoke counts");
}

/// Review should-fix (store.rs:515): an admin-add signed while the household read cleanly, and
/// kept through another store after `grants.json` became unreadable, is refused: nothing is
/// written, and the new admin does not appear when the grants file reads again. Once it reads,
/// the same record is kept.
#[test]
fn no_membership_change_while_the_grants_file_cannot_be_read() {
    let mut rig = Rig::new("restricted-membership");
    let a = Keys::generate();
    rig.claim(&a).unwrap();
    let b = Keys::generate().public_key();
    let mut page = HouseholdStore::open(rig.paths.clone());
    let add = rig.signed(&a, Body::AdminAdd { subject: b, ask_each_time: false });
    let before = read(&rig.paths.user);
    std::fs::write(&rig.paths.grants, b"not json").unwrap();
    assert_eq!(page.add_record(add.clone()).unwrap_err(), RecordError::Unreadable);
    assert_eq!(read(&rig.paths.user), before, "admin.json is not written");
    std::fs::remove_file(&rig.paths.grants).unwrap();
    assert!(!page.household().is_admin(&b), "nothing waits to take effect");
    page.add_record(add).unwrap();
    assert!(rig.store.household().is_admin(&b), "control: kept once the file reads");
}

/// S10a review fix D-R10: `grants.json` moved to version 3 when a revoke of a grant began to name
/// its line. In a version 2 file a bare revoke meant "withdraw the whole line"; read with today's
/// meaning (withdraw only its record) it would bring the second grant for that line back. So a
/// version 2 file is not read: the household is held to the restricted policy. The same rows in a
/// version 3 file read (there the bare revoke withdraws exactly its record).
#[test]
fn a_version_2_grants_file_is_the_restricted_policy() {
    let mut rig = Rig::new("grants-v2");
    let a = Keys::generate();
    rig.claim(&a).unwrap();
    let (child_pk, _) = child();
    rig.add(&a, standing(child_pk, Capability::NameTravels)).unwrap();
    rig.add(&a, standing(child_pk, Capability::NameTravels)).unwrap();
    let first = grants(rig.store.household())[0].id();
    let install = rig.store.install_id();
    let bare = super::test_rig::sign_with(&a, &Request::new(&install, now() + 30, Body::Revoke { record: first }));
    rig.append_unchecked(bare);
    let with_version = |rig: &mut Rig, version: u32| {
        let mut f: serde_json::Value = serde_json::from_slice(&read(&rig.paths.grants)).unwrap();
        f["version"] = serde_json::json!(version);
        std::fs::write(&rig.paths.grants, serde_json::to_vec(&f).unwrap()).unwrap();
        rig.restart();
    };
    with_version(&mut rig, 2);
    assert!(rig.store.household().restricted(), "a version 2 file is the restricted policy");
    assert!(grants(rig.store.household()).is_empty());
    with_version(&mut rig, 3);
    assert!(!rig.store.household().restricted(), "the same rows as version 3 read");
    assert_eq!(grants(rig.store.household()).len(), 1, "the bare revoke withdraws exactly its record");
}

/// 2026-12 security review: a membership record copied into `grants.json` must not reserve its id
/// ahead of the whole-computer copy. The real removal of B still counts, so B is no admin and an
/// approval B made before the removal ends with it.
#[test]
fn a_membership_copy_in_grants_cannot_shadow_the_system_record() {
    let sys = fresh_dir("shadow-sys").join("etc").join("admin.json");
    let mut rig = Rig::with_system("shadow", Some(sys.clone()));
    let install = "machine-install";
    let (a, b) = (Keys::generate(), Keys::generate());
    let (child_pk, _) = child();
    let contact = Keys::generate().public_key();
    let t = now();
    let ev = |by: &Keys, at: u64, body: Body| sign_with(by, &Request::new(install, at, body));
    let claim = ev(&a, t, Body::AdminClaim { ask_each_time: false });
    let add_b = ev(&a, t + 1, Body::AdminAdd { subject: b.public_key(), ask_each_time: false });
    let remove_b = ev(&a, t + 2, Body::AdminRemove { subject: b.public_key() });
    let approve = ev(&b, t + 1, Body::Approve { subject: child_pk, contact: Some(contact) });
    let rows = |rs: &[(u64, &Event)]| rs.iter().map(|(seq, e)| Row { seq: *seq, event: (*e).clone() }).collect();
    let system = AdminFile {
        version: ADMIN_FILE_VERSION,
        install_id: install.to_string(),
        records: rows(&[(1, &claim), (2, &add_b), (3, &remove_b)]),
    };
    std::fs::create_dir_all(sys.parent().unwrap()).unwrap();
    std::fs::write(&sys, serde_json::to_vec(&system).unwrap()).unwrap();
    let grants = GrantsFile { version: GRANTS_FILE_VERSION, records: rows(&[(2, &remove_b), (2, &approve)]) };
    std::fs::create_dir_all(rig.paths.grants.parent().unwrap()).unwrap();
    std::fs::write(&rig.paths.grants, serde_json::to_vec(&grants).unwrap()).unwrap();
    rig.restart();
    let h = rig.store.household().clone();
    assert_eq!(h.source(), Source::System);
    assert!(h.is_admin(&a.public_key()));
    assert!(!h.is_admin(&b.public_key()), "the whole-computer removal holds");
    assert!(!approved(&h, &child_pk, Some(&contact)), "B's approval ends with the removal");
}
