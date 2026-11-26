//! S10a G2b tests: the persona gate at both ways in, the local challenge, "ask each time", the
//! session ended at the first claim, the approval switch, and the book's rule at every reader.
//! Real household files on a temporary profile (the G1 rig), real signers from local `Keys`, the
//! real sign-in file writers, and the real online host for admission. No network.

use std::cell::Cell;
use std::path::PathBuf;

use nostr::signer::SignerBackend;
use nostr::util::BoxedFuture;
use nostr::{Event, Keys, NostrSigner, PublicKey, SignerError, UnsignedEvent};
use signet_nip46_client::PersistedSession;

use super::*;
use crate::admin::test_rig::{now, sign_with, Rig};
use crate::admin::Body;
use crate::comms::Tier;
use crate::contacts::{AddedVia, Contact, Scope};
use crate::online_admission::{admit, counts, Admission, AdmitReason, Approvals, Refusal};
use crate::signet::native_signer::{cache_identity_to, load_identity_from, play_scope, save_session_to};

/// A play pairing's session file: `scoped` when the signer was asked for `perms` (QR), not when
/// it was pasted.
fn a_session(scoped: bool) -> PersistedSession {
    PersistedSession {
        app_secret_key: Keys::generate().secret_key().to_secret_hex(),
        bunker_uri: format!("bunker://{}?relay=wss%3A%2F%2Frelay.example", Keys::generate().public_key().to_hex()),
        scope: scoped.then(play_scope),
    }
}

fn paths_of(rig: &Rig) -> SignInPaths {
    let profile: PathBuf = rig.profile().to_path_buf();
    std::fs::create_dir_all(&profile).unwrap();
    SignInPaths::in_profile(&profile)
}

/// What a sign-in keeps once the gate lets it: the real writers, at `paths`. `wrote` records that
/// it ran.
fn keeper<'a>(
    paths: &'a SignInPaths,
    session: &'a PersistedSession,
    hex: &'a str,
    wrote: &'a Cell<bool>,
) -> impl FnOnce() -> Option<Result<(), String>> + 'a {
    move || {
        wrote.set(true);
        Some(save_session_to(&paths.session, session).and_then(|()| cache_identity_to(&paths.identity, hex)))
    }
}

/// An earlier sign-in on this machine (the files a pairing leaves).
fn signed_in_before(paths: &SignInPaths, pk: &PublicKey, scoped: bool) {
    save_session_to(&paths.session, &a_session(scoped)).unwrap();
    cache_identity_to(&paths.identity, &pk.to_hex()).unwrap();
}

fn nothing_on_disk(paths: &SignInPaths) -> bool {
    !paths.session.exists() && !paths.identity.exists()
}

/// A signer that reports `reports` as its key. `forge`: it answers with an event that names that
/// key, with the right id, and a signature by another key. Otherwise it answers honestly as itself.
#[derive(Debug)]
struct Liar {
    reports: PublicKey,
    keys: Keys,
    forge: bool,
}

impl NostrSigner for Liar {
    fn backend(&self) -> SignerBackend<'_> {
        SignerBackend::Keys
    }
    fn get_public_key(&self) -> BoxedFuture<'_, Result<PublicKey, SignerError>> {
        let pk = self.reports;
        Box::pin(async move { Ok(pk) })
    }
    fn sign_event(&self, unsigned: UnsignedEvent) -> BoxedFuture<'_, Result<Event, SignerError>> {
        let mut u = unsigned;
        if self.forge {
            let id = u.id();
            let sig = self.keys.sign_schnorr(&nostr::secp256k1::Message::from_digest(id.to_bytes()));
            let ev = Event::new(id, u.pubkey, u.created_at, u.kind, u.tags.to_vec(), u.content.clone(), sig);
            Box::pin(async move { Ok(ev) })
        } else {
            u.pubkey = self.keys.public_key();
            u.id = None;
            self.keys.sign_event(u)
        }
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

const FRESH: Way = Way::Fresh { signer_scoped: true };

#[tokio::test]
async fn a_new_persona_cannot_sign_in_until_an_admin_approves() {
    let mut rig = Rig::new("g2b-new-persona");
    let paths = paths_of(&rig);
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let child = Keys::generate();
    let (pk, hex, session) = (child.public_key(), child.public_key().to_hex(), a_session(true));

    let wrote = Cell::new(false);
    let out = finish(&child, &pk, FRESH, &mut rig.store, now(), keeper(&paths, &session, &hex, &wrote)).await;
    let Outcome::NeedsYes(ask) = out else { panic!("refused, with an Ask: {out:?}") };
    assert!(!wrote.get() && nothing_on_disk(&paths), "nothing is written for a refused persona");
    assert_eq!(ask.body, Body::Approve { subject: pk, contact: None }, "the Ask is \"may play here\"");
    assert!(!crate::persona_store::persona_dir(&rig.dir, &pk.to_bytes()).exists(), "and no store of theirs opens");

    // The admin signs the very request the persona was given.
    rig.store.add_record(sign_with(&admin, &ask)).unwrap();
    let out = finish(&child, &pk, FRESH, &mut rig.store, now(), keeper(&paths, &session, &hex, &wrote)).await;
    assert_eq!(out, Outcome::Committed);
    assert_eq!(load_identity_from(&paths.identity).pubkey_hex(), Some(hex.as_str()));

    // An admin needs no approval; a sibling still does.
    let wrote = Cell::new(false);
    let ahex = admin.public_key().to_hex();
    let out =
        finish(&admin, &admin.public_key(), FRESH, &mut rig.store, now(), keeper(&paths, &session, &ahex, &wrote)).await;
    assert_eq!(out, Outcome::Committed);
    let sibling = Keys::generate();
    let wrote = Cell::new(false);
    let out = finish(&sibling, &sibling.public_key(), FRESH, &mut rig.store, now(), || {
        wrote.set(true);
        Some(Ok(()))
    })
    .await;
    assert!(matches!(out, Outcome::NeedsYes(_)) && !wrote.get(), "{out:?}");

    // Control: a machine with no admin signs in as before S10, with no challenge at all.
    let mut open = Rig::new("g2b-new-persona-open");
    let cannot_sign = Liar { reports: pk, keys: Keys::generate(), forge: true };
    let wrote = Cell::new(false);
    let out = finish(&cannot_sign, &pk, Way::Fresh { signer_scoped: false }, &mut open.store, now(), || {
        wrote.set(true);
        Some(Ok(()))
    })
    .await;
    assert_eq!(out, Outcome::Committed);
}

#[tokio::test]
async fn a_signer_reporting_an_admin_key_it_cannot_sign_with_is_refused() {
    let mut rig = Rig::new("g2b-liar");
    let paths = paths_of(&rig);
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let (apk, ahex, session) = (admin.public_key(), admin.public_key().to_hex(), a_session(true));

    for forge in [true, false] {
        let liar = Liar { reports: apk, keys: Keys::generate(), forge };
        let claimed = liar.get_public_key().await.unwrap();
        assert_eq!(claimed, apk);
        let wrote = Cell::new(false);
        let out = finish(&liar, &claimed, FRESH, &mut rig.store, now(), keeper(&paths, &session, &ahex, &wrote)).await;
        assert_eq!(out, Outcome::NoProof, "forge={forge}");
        assert!(!wrote.get() && nothing_on_disk(&paths), "it gets nothing (forge={forge})");
    }

    // The challenge itself: kind 21236, the local audience, a fresh nonce each time.
    let mut a = challenge_for(apk, "aa", now()).unwrap();
    assert_eq!(a.kind.as_u16() as u32, AUTH_EVENT_KIND);
    assert!(a.tags.iter().any(|t| t.as_slice() == [AUDIENCE_TAG, LOCAL_SIGNIN_AUDIENCE]));
    let mut b = challenge_for(apk, "bb", now()).unwrap();
    assert_ne!(a.id(), b.id());

    // Control: the admin's own signer proves the key.
    let wrote = Cell::new(false);
    let out = finish(&admin, &apk, FRESH, &mut rig.store, now(), keeper(&paths, &session, &ahex, &wrote)).await;
    assert_eq!(out, Outcome::Committed);
}

#[tokio::test]
async fn a_substituted_identity_cache_opens_nothing() {
    let mut rig = Rig::new("g2b-substituted");
    let paths = paths_of(&rig);
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    // An approved sibling, A. The session on disk is B's pairing; the cache is edited to name A.
    let a = Keys::generate();
    rig.add(&admin, Body::Approve { subject: a.public_key(), contact: None }).unwrap();
    let b = Keys::generate();
    signed_in_before(&paths, &a.public_key(), true);

    // Startup publishes nothing: it only asks for the confirmation.
    assert_eq!(startup(&mut rig.store, &paths, now()), Startup::Confirm(a.public_key().to_hex()));

    // B's signer answers as B (and a forged answer naming A fails too).
    for forge in [false, true] {
        let behind = Liar { reports: b.public_key(), keys: b.clone(), forge };
        let published = Cell::new(false);
        let out = finish(&behind, &a.public_key(), Way::Restore, &mut rig.store, now(), || {
            published.set(true);
            Some(Ok(()))
        })
        .await;
        assert_eq!(out, Outcome::NoProof, "forge={forge}");
        assert!(!published.get(), "A is never published (forge={forge})");
    }
    assert!(!crate::persona_store::persona_dir(&rig.dir, &a.public_key().to_bytes()).exists());

    // Control: A's own signer confirms A.
    let published = Cell::new(false);
    let out = finish(&a, &a.public_key(), Way::Restore, &mut rig.store, now(), || {
        published.set(true);
        Some(Ok(()))
    })
    .await;
    assert_eq!(out, Outcome::Committed);
    assert!(published.get());
}

#[tokio::test]
async fn ask_each_time_is_not_restored_on_restart() {
    let mut rig = Rig::new("g2b-ask-each-time");
    let paths = paths_of(&rig);
    let admin = Keys::generate();
    rig.add(&admin, Body::AdminClaim { ask_each_time: true }).unwrap();
    let (apk, ahex, session) = (admin.public_key(), admin.public_key().to_hex(), a_session(true));

    // This run, the admin signs in with the QR (the challenge answers).
    let wrote = Cell::new(false);
    let out = finish(&admin, &apk, FRESH, &mut rig.store, now(), keeper(&paths, &session, &ahex, &wrote)).await;
    assert_eq!(out, Outcome::Committed);

    // The game closes and opens again: not restored, and the files go.
    rig.restart();
    assert_eq!(startup(&mut rig.store, &paths, now()), Startup::NotRestored);
    assert!(nothing_on_disk(&paths));
    // A restore asked for anyway is refused before the signer is asked.
    let asked = Liar { reports: apk, keys: Keys::generate(), forge: true };
    let published = Cell::new(false);
    let out = finish(&asked, &apk, Way::Restore, &mut rig.store, now(), || {
        published.set(true);
        Some(Ok(()))
    })
    .await;
    assert_eq!(out, Outcome::Refused(ASK_EACH_TIME));
    assert!(!published.get());

    // Control: an admin who did not ask that is confirmed at startup.
    let mut other = Rig::new("g2b-ask-each-time-not");
    let p = paths_of(&other);
    other.claim(&admin).unwrap();
    signed_in_before(&p, &apk, true);
    assert_eq!(startup(&mut other.store, &p, now()), Startup::Confirm(ahex));
}

#[test]
fn a_restored_unapproved_identity_is_not_published_after_an_admin_appears() {
    let mut rig = Rig::new("g2b-admin-appears");
    let paths = paths_of(&rig);
    let p = Keys::generate().public_key();
    signed_in_before(&paths, &p, true);

    // No admin: published at once, offline, as before S10.
    assert_eq!(startup(&mut rig.store, &paths, now()), Startup::Publish(p.to_hex()));
    assert_eq!(live_check(&mut rig.store, &p, &paths, now()), Live::Keep);

    // Someone else becomes the admin. While P plays, the watch's check signs P out.
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    assert!(matches!(live_check(&mut rig.store, &p, &paths, now()), Live::SignOut(_)));

    // At the next start P is not published, and is told why.
    rig.restart();
    let s = startup(&mut rig.store, &paths, now());
    let Startup::NeedsYes(ask) = s else { panic!("{s:?}") };
    assert_eq!(ask.body, Body::Approve { subject: p, contact: None });
    assert!(nothing_on_disk(&paths), "signed out");
}

#[test]
fn a_pasted_session_is_ended_when_an_admin_claims() {
    let mut rig = Rig::new("g2b-pasted");
    let paths = paths_of(&rig);
    let p = Keys::generate();
    signed_in_before(&paths, &p.public_key(), false);
    assert_eq!(paths.session_file(), SessionFile::Unscoped);

    // No admin: it plays as before.
    assert_eq!(startup(&mut rig.store, &paths, now()), Startup::Publish(p.public_key().to_hex()));
    assert_eq!(live_check(&mut rig.store, &p.public_key(), &paths, now()), Live::Keep);

    // The first admin claims (here the same persona): the pasted session ends all the same.
    rig.claim(&p).unwrap();
    assert_eq!(live_check(&mut rig.store, &p.public_key(), &paths, now()), Live::End);

    // And it is never restored.
    rig.restart();
    assert_eq!(startup(&mut rig.store, &paths, now()), Startup::NotRestored);
    assert!(nothing_on_disk(&paths));
}

#[tokio::test]
async fn a_pasted_pairing_is_refused_on_an_administered_machine() {
    let mut rig = Rig::new("g2b-qr-only");
    let p = Keys::generate();
    rig.claim(&p).unwrap();
    let wrote = Cell::new(false);
    let out = finish(&p, &p.public_key(), Way::Fresh { signer_scoped: false }, &mut rig.store, now(), || {
        wrote.set(true);
        Some(Ok(()))
    })
    .await;
    assert_eq!(out, Outcome::Refused(QR_ONLY));
    assert!(!wrote.get());
}

fn row(pk: [u8; 32], tier: Tier, scope: Scope) -> Contact {
    Contact {
        pubkey: pk,
        display_name: Some("Friend".to_string()),
        tier,
        scope,
        runtime_pubkey: None,
        added_via: AddedVia::Paste,
        added_at: 0,
        last_joined: None,
    }
}

/// `ev` with its signature replaced by another key's (an edited record).
fn unsigned(ev: &Event) -> Event {
    let sig = Keys::generate().sign_schnorr(&nostr::secp256k1::Message::from_digest(ev.id.to_bytes()));
    Event::new(ev.id, ev.pubkey, ev.created_at, ev.kind, ev.tags.clone().to_vec(), ev.content.clone(), sig)
}

#[test]
fn an_unsigned_approval_switch_change_leaves_approval_on() {
    let mut rig = Rig::new("g2b-switch");
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let child = Keys::generate();
    let c = child.public_key();
    let x = row(Keys::generate().public_key().to_bytes(), Tier::Kith, Scope::Own);
    let on = |rig: &mut Rig| approvals_for(rig.store.household(), Some(&c));
    assert!(matches!(on(&mut rig), Approvals::Needed { switch_on: true, .. }));
    assert!(!counts(&x, &on(&mut rig)), "approval is on by default for a non-admin");

    // A non-admin's switch is refused.
    assert!(rig.add(&child, Body::ApprovalSwitch { on: false }).is_err());
    // Written into the file by hand, whole but by the child: it does not count.
    let ev = rig.signed(&child, Body::ApprovalSwitch { on: false });
    rig.append_unchecked(ev);
    assert!(crate::capability::approval_switch_on(rig.store.household()));
    assert!(!counts(&x, &on(&mut rig)));
    // The admin's switch with a signature that does not check: damage, so the restricted policy.
    let ev = rig.signed(&admin, Body::ApprovalSwitch { on: false });
    rig.append_unchecked(unsigned(&ev));
    assert!(crate::capability::approval_switch_on(rig.store.household()));
    assert!(!counts(&x, &on(&mut rig)), "an unsigned change leaves approval on");

    // Control: the admin's signed switch turns it off for the persona's own rows; a row nobody has
    // said is theirs still needs approval.
    let mut good = Rig::new("g2b-switch-signed");
    good.claim(&admin).unwrap();
    good.add(&admin, Body::ApprovalSwitch { on: false }).unwrap();
    let a = approvals_for(good.store.household(), Some(&c));
    assert!(counts(&x, &a));
    let u = row(Keys::generate().public_key().to_bytes(), Tier::Kith, Scope::Unscoped);
    assert!(!counts(&u, &a));
}

const NOW: u64 = 1_700_000_000;

/// Every reader of the book, for `pk`: the friends column's Join, admission, the online host's
/// allowlist, and the online host after `set_book`.
fn readers_count(book: &[Contact], approvals: &Approvals, host_persona: [u8; 32], pk: [u8; 32]) -> [bool; 4] {
    let join = crate::contacts::find(book, &pk).is_some_and(|c| crate::friends_ui::can_join(c, approvals));
    let admitted = admit(&pk, None, book, approvals, None, &[], NOW) == Admission::Accept(AdmitReason::AlreadyContact);
    let listed = crate::online_host::access_allowlist(&host_persona, book, &[], &[], approvals).contains(&pk);
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    let (mut host, _) = crate::online_host::tests::a_host(&hub, Vec::new());
    host.set_book(book.to_vec(), Vec::new(), approvals.clone());
    let (policy, _) = host.access_policy();
    let hosted = policy.admits(&pk)
        && host.admission_for_link(&pk, "", NOW) == Admission::Accept(AdmitReason::AlreadyContact);
    [join, admitted, listed, hosted]
}

#[test]
fn a_former_contact_left_only_as_a_visit_row_cannot_join_or_be_admitted() {
    let mut rig = Rig::new("g2b-visit-row");
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let c = Keys::generate().public_key();
    let former = Keys::generate().public_key();
    let ken = Keys::generate().public_key();
    // Even approved, a visit row (Stranger) and a hear-only row (Ken) are not playable.
    for pk in [former, ken] {
        rig.add(&admin, Body::Approve { subject: c, contact: Some(pk) }).unwrap();
    }
    let book = vec![row(former.to_bytes(), Tier::Stranger, Scope::Own), row(ken.to_bytes(), Tier::Ken, Scope::Own)];
    let household = approvals_for(rig.store.household(), Some(&c));
    for approvals in [household.clone(), Approvals::NotNeeded] {
        for pk in [former, ken] {
            assert_eq!(readers_count(&book, &approvals, c.to_bytes(), pk.to_bytes()), [false; 4], "{approvals:?}");
        }
        assert_eq!(
            admit(&former.to_bytes(), None, &book, &approvals, None, &[], NOW),
            Admission::Refuse(Refusal::NotAContact)
        );
    }
    // Control: the same approved person as a Kith row counts everywhere.
    let kith = vec![row(former.to_bytes(), Tier::Kith, Scope::Own)];
    assert_eq!(readers_count(&kith, &household, c.to_bytes(), former.to_bytes()), [true; 4]);
}

#[test]
fn an_unapproved_contact_is_not_admitted() {
    let mut rig = Rig::new("g2b-unapproved");
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let c = Keys::generate().public_key();
    let x = Keys::generate().public_key();
    let book = vec![row(x.to_bytes(), Tier::Kith, Scope::Own)];

    let approvals = approvals_for(rig.store.household(), Some(&c));
    assert_eq!(readers_count(&book, &approvals, c.to_bytes(), x.to_bytes()), [false; 4]);

    // An admin approves X for C: every reader counts X for C, and only for C.
    rig.add(&admin, Body::Approve { subject: c, contact: Some(x) }).unwrap();
    let approvals = approvals_for(rig.store.household(), Some(&c));
    assert_eq!(readers_count(&book, &approvals, c.to_bytes(), x.to_bytes()), [true; 4]);
    let sibling = Keys::generate().public_key();
    let theirs = approvals_for(rig.store.household(), Some(&sibling));
    assert_eq!(readers_count(&book, &theirs, sibling.to_bytes(), x.to_bytes()), [false; 4]);

    // An admin's own book needs no approval; a machine with no admin neither.
    assert_eq!(approvals_for(rig.store.household(), Some(&admin.public_key())), Approvals::NotNeeded);
    let mut open = Rig::new("g2b-unapproved-open");
    assert_eq!(approvals_for(open.store.household(), Some(&c)), Approvals::NotNeeded);
}
