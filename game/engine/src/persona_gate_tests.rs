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
) -> impl FnOnce(Provenance) -> Option<Result<(), String>> + 'a {
    move |_| {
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
const RESTORE: Way = Way::Restore { signer_scoped: true };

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
    let out = finish(&sibling, &sibling.public_key(), FRESH, &mut rig.store, now(), |_| {
        wrote.set(true);
        Some(Ok(()))
    })
    .await;
    assert!(matches!(out, Outcome::NeedsYes(_)) && !wrote.get(), "{out:?}");

    // Control: a machine with no admin signs in as before S10, with no challenge at all.
    let mut open = Rig::new("g2b-new-persona-open");
    let cannot_sign = Liar { reports: pk, keys: Keys::generate(), forge: true };
    let wrote = Cell::new(false);
    let out = finish(&cannot_sign, &pk, Way::Fresh { signer_scoped: false }, &mut open.store, now(), |_| {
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
    assert_eq!(startup(&mut rig.store, &paths, now(), |_| {}), Startup::Confirm(a.public_key().to_hex()));

    // B's signer answers as B (and a forged answer naming A fails too).
    for forge in [false, true] {
        let behind = Liar { reports: b.public_key(), keys: b.clone(), forge };
        let published = Cell::new(false);
        let out = finish(&behind, &a.public_key(), RESTORE, &mut rig.store, now(), |_| {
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
    let out = finish(&a, &a.public_key(), RESTORE, &mut rig.store, now(), |_| {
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
    assert_eq!(startup(&mut rig.store, &paths, now(), |_| {}), Startup::NotRestored);
    assert!(nothing_on_disk(&paths));
    // A restore asked for anyway is refused before the signer is asked.
    let asked = Liar { reports: apk, keys: Keys::generate(), forge: true };
    let published = Cell::new(false);
    let out = finish(&asked, &apk, RESTORE, &mut rig.store, now(), |_| {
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
    assert_eq!(startup(&mut other.store, &p, now(), |_| {}), Startup::Confirm(ahex));
}

#[test]
fn a_restored_unapproved_identity_is_not_published_after_an_admin_appears() {
    let mut rig = Rig::new("g2b-admin-appears");
    let paths = paths_of(&rig);
    let p = Keys::generate().public_key();
    signed_in_before(&paths, &p, true);

    // No admin: published at once, offline, as before S10.
    let mut published = None;
    assert_eq!(startup(&mut rig.store, &paths, now(), |b| published = Some(b)), Startup::Publish(p.to_hex()));
    let bound = published.expect("published under the lock");
    assert_eq!(live_check(&mut rig.store, &bound, &paths, now()), Live::Keep);

    // Someone else becomes the admin. While P plays, the watch's check signs P out.
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    assert!(matches!(live_check(&mut rig.store, &bound, &paths, now()), Live::SignOut(_)));

    // At the next start P is not published, and is told why.
    rig.restart();
    let s = startup(&mut rig.store, &paths, now(), |_| {});
    let Startup::NeedsYes(ask) = s else { panic!("{s:?}") };
    assert_eq!(ask.body, Body::Approve { subject: p, contact: None });
    assert!(nothing_on_disk(&paths), "signed out");
}

/// Review fix D-R25 (a)+(b): a sign-in writes its session (with the persona's key) before it caches
/// the persona. One stopped in between leaves B's session beside A's cached identity. On a machine
/// with no admin that start is a guest: nobody is published and the session is cleared. Control: a
/// matching pair (A's session, recording A, beside A) is published, bound to that session.
#[test]
fn an_interrupted_sign_in_starts_as_a_guest_and_clears_the_session() {
    use crate::signet::native_signer::save_owned_session_to;
    let mut rig = Rig::new("r6-interrupted");
    let paths = paths_of(&rig);
    let (a, b) = (Keys::generate().public_key(), Keys::generate().public_key());
    cache_identity_to(&paths.identity, &a.to_hex()).unwrap();
    save_owned_session_to(&paths.session, &a_session(true), &b.to_hex()).unwrap();
    let mut published = None;
    assert_eq!(startup(&mut rig.store, &paths, now(), |bd| published = Some(bd)), Startup::NotRestored);
    assert_eq!(published, None, "nobody is published");
    assert!(!paths.session.exists(), "B's session is cleared");

    // Control: the pair a whole sign-in leaves.
    let session = a_session(true);
    save_owned_session_to(&paths.session, &session, &a.to_hex()).unwrap();
    let mut published = None;
    assert_eq!(startup(&mut rig.store, &paths, now(), |bd| published = Some(bd)), Startup::Publish(a.to_hex()));
    let bound = published.expect("published");
    assert_eq!(bound.session, Some(crate::signet::native_signer::session_id(&session)), "bound to that session");
    assert_eq!(live_check(&mut rig.store, &bound, &paths, now()), Live::Keep);
}

/// Review fix D-R25 (a): the real sign-in writer, stopped after B's session and before B's
/// identity (the identity file cannot be replaced), leaves B's session naming B beside A's cached
/// identity; startup on a machine with no admin then publishes nobody.
#[test]
#[cfg(unix)]
fn a_sign_in_stopped_before_its_identity_publishes_nobody_at_the_next_start() {
    use std::os::unix::fs::PermissionsExt;
    let mut rig = Rig::new("r6-stopped-sign-in");
    let paths = paths_of(&rig);
    let (a, b) = (Keys::generate().public_key(), Keys::generate().public_key());
    signed_in_before(&paths, &a, true);
    std::fs::set_permissions(&paths.identity, std::fs::Permissions::from_mode(0o444)).unwrap();
    let mut published = false;
    let out = crate::signet::native_signer::complete_sign_in_at(
        &paths.session,
        &paths.identity,
        &a_session(true),
        &b.to_hex(),
        Provenance::LiveQr,
        |_| published = true,
    );
    std::fs::set_permissions(&paths.identity, std::fs::Permissions::from_mode(0o644)).unwrap();
    if out.is_ok() {
        // Running as a user the mode does not stop (root): nothing to show here.
        return;
    }
    assert!(!published, "the stopped sign-in published nobody");
    assert_eq!(load_identity_from(&paths.identity).pubkey_hex(), Some(a.to_hex().as_str()), "A is still cached");
    let mut at_start = None;
    assert_eq!(startup(&mut rig.store, &paths, now(), |bd| at_start = Some(bd)), Startup::NotRestored);
    assert_eq!(at_start, None, "nobody is published at the next start");
}

/// Review fix D-R25 (c): a session file from before D-R25 (no persona key) still restores on a
/// machine with no admin: nobody is signed out by the upgrade.
#[test]
fn a_legacy_session_still_restores_on_a_machine_with_no_admin() {
    let mut rig = Rig::new("r6-legacy");
    let paths = paths_of(&rig);
    let a = Keys::generate().public_key();
    signed_in_before(&paths, &a, true);
    let mut published = None;
    assert_eq!(startup(&mut rig.store, &paths, now(), |bd| published = Some(bd)), Startup::Publish(a.to_hex()));
    let bound = published.expect("published");
    assert!(matches!(restore_bound_from(&paths.session, Some(&bound), play_scope()), Ok(Bound::Signer(s)) if !s.confirmed));
}

#[test]
fn a_pasted_session_is_ended_when_an_admin_claims() {
    let mut rig = Rig::new("g2b-pasted");
    let paths = paths_of(&rig);
    let p = Keys::generate();
    signed_in_before(&paths, &p.public_key(), false);
    assert_eq!(paths.session_file(), SessionFile::Unscoped);

    // No admin: it plays as before.
    let mut published = None;
    assert_eq!(
        startup(&mut rig.store, &paths, now(), |b| published = Some(b)),
        Startup::Publish(p.public_key().to_hex())
    );
    let bound = published.unwrap();
    assert_eq!(live_check(&mut rig.store, &bound, &paths, now()), Live::Keep);

    // The first admin claims (here the same persona): the pasted session ends all the same.
    rig.claim(&p).unwrap();
    assert_eq!(live_check(&mut rig.store, &bound, &paths, now()), Live::End);

    // And it is never restored.
    rig.restart();
    assert_eq!(startup(&mut rig.store, &paths, now(), |_| {}), Startup::NotRestored);
    assert!(nothing_on_disk(&paths));
}

#[tokio::test]
async fn a_pasted_pairing_is_refused_on_an_administered_machine() {
    let mut rig = Rig::new("g2b-qr-only");
    let p = Keys::generate();
    rig.claim(&p).unwrap();
    let wrote = Cell::new(false);
    let out = finish(&p, &p.public_key(), Way::Fresh { signer_scoped: false }, &mut rig.store, now(), |_| {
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
    let admitted = admit(&pk, None, book, approvals, None, &[], &[], NOW) == Admission::Accept(AdmitReason::AlreadyContact);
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
            admit(&former.to_bytes(), None, &book, &approvals, None, &[], &[], NOW),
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

// ─── G2b-fix: the review's items 1 to 3 and 7 to 11 ─────────────────────────

use std::path::Path;
use std::time::Duration;

use crate::signet::native_signer::{restore_bound_from, Bound};

/// `grants.json` damaged: the restricted policy (an unreadable household file).
fn damage_grants(rig: &Rig) {
    std::fs::create_dir_all(rig.paths.grants.parent().unwrap()).unwrap();
    std::fs::write(&rig.paths.grants, b"{").unwrap();
}

/// The owner `pk` bound to the session on disk at `paths` now.
fn bound(paths: &SignInPaths, pk: &PublicKey, provenance: Provenance) -> Binding {
    Binding { owner: pk.to_hex(), session: paths.read_session().id(), provenance }
}

/// The session on disk, read once.
fn read_now(paths: &SignInPaths) -> Loaded {
    match paths.read_session() {
        SessionRead::Present(l) => l,
        _ => panic!("a session on disk"),
    }
}

/// Whether another open of the writers' lock file is kept out (the lock is held).
fn lock_held(path: &Path) -> bool {
    let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path).unwrap();
    match f.try_lock() {
        Ok(()) => {
            let _ = f.unlock();
            false
        }
        Err(std::fs::TryLockError::WouldBlock) => true,
        Err(e) => panic!("{e:?}"),
    }
}

/// A signer for the restore tests: `silent` never answers (offline); otherwise it answers
/// honestly as `keys`. `repair`: while it is asked, another copy of the game writes this pairing.
#[derive(Debug)]
struct Odd {
    keys: Keys,
    silent: bool,
    repair: Option<(SignInPaths, PersistedSession, String)>,
}

impl NostrSigner for Odd {
    fn backend(&self) -> SignerBackend<'_> {
        SignerBackend::Keys
    }
    fn get_public_key(&self) -> BoxedFuture<'_, Result<PublicKey, SignerError>> {
        let pk = self.keys.public_key();
        Box::pin(async move { Ok(pk) })
    }
    fn sign_event(&self, unsigned: UnsignedEvent) -> BoxedFuture<'_, Result<Event, SignerError>> {
        if let Some((paths, session, owner)) = &self.repair {
            save_session_to(&paths.session, session).unwrap();
            cache_identity_to(&paths.identity, owner).unwrap();
        }
        if self.silent {
            return Box::pin(async { Err(SignerError::backend(std::io::Error::other("timed out"))) });
        }
        let mut u = unsigned;
        u.pubkey = self.keys.public_key();
        u.id = None;
        self.keys.sign_event(u)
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

/// Item 1 (D-G2b-3, D-G2b-4): an unreadable household is checked before the no-admin and admin
/// branches at startup, at sign-in (QR and paste) and in the live check: nobody is published,
/// nothing is written, and the sign-in files are kept.
#[tokio::test]
async fn a_restricted_household_lets_nobody_in_and_keeps_the_sign_in() {
    // No membership at all, and grants.json unreadable: there is no admin.
    let mut rig = Rig::new("g2bfix-restricted-open");
    let paths = paths_of(&rig);
    let p = Keys::generate();
    signed_in_before(&paths, &p.public_key(), true);
    damage_grants(&rig);
    assert!(rig.store.household().restricted() && !rig.store.household().has_admin());
    let published = Cell::new(false);
    assert_eq!(startup(&mut rig.store, &paths, now(), |_| published.set(true)), Startup::Unavailable);
    assert!(!published.get(), "nothing published");
    assert!(paths.session.exists() && paths.identity.exists(), "the files kept");
    for way in [FRESH, Way::Fresh { signer_scoped: false }] {
        let wrote = Cell::new(false);
        let out = finish(&p, &p.public_key(), way, &mut rig.store, now(), |_| {
            wrote.set(true);
            Some(Ok(()))
        })
        .await;
        assert_eq!(out, Outcome::Unavailable(HOUSEHOLD_UNREADABLE), "{way:?}");
        assert!(!wrote.get(), "nothing written ({way:?})");
    }
    let b = bound(&paths, &p.public_key(), Provenance::LiveQr);
    assert_eq!(live_check(&mut rig.store, &b, &paths, now()), Live::Hold(HOUSEHOLD_UNREADABLE));

    // An admin, and grants.json unreadable: the admin is not let in either.
    let mut adm = Rig::new("g2bfix-restricted-admin");
    let ap = paths_of(&adm);
    let admin = Keys::generate();
    adm.claim(&admin).unwrap();
    signed_in_before(&ap, &admin.public_key(), true);
    damage_grants(&adm);
    assert_eq!(startup(&mut adm.store, &ap, now(), |_| {}), Startup::Unavailable);
    assert!(ap.session.exists() && ap.identity.exists());
    let out = finish(&admin, &admin.public_key(), FRESH, &mut adm.store, now(), |_| Some(Ok(()))).await;
    assert_eq!(out, Outcome::Unavailable(HOUSEHOLD_UNREADABLE));
    let b = bound(&ap, &admin.public_key(), Provenance::Challenged);
    assert_eq!(live_check(&mut adm.store, &b, &ap, now()), Live::Hold(HOUSEHOLD_UNREADABLE));

    // Control: fixed, the same cached sign-in is published again, offline.
    std::fs::remove_file(&rig.paths.grants).unwrap();
    assert_eq!(startup(&mut rig.store, &paths, now(), |_| {}), Startup::Publish(p.public_key().to_hex()));
}

/// Item 2: an owner published from the offline cache never proved the key in this game, so at
/// the first claim it is signed out and confirmed again; `Missing` never passes; a QR pairing
/// made live before the claim is kept (D-G2b-1).
#[tokio::test]
async fn an_owner_from_the_offline_cache_is_confirmed_again_at_the_first_claim() {
    let mut rig = Rig::new("g2bfix-provenance");
    let paths = paths_of(&rig);
    let p = Keys::generate();
    signed_in_before(&paths, &p.public_key(), true);
    let mut published = None;
    assert_eq!(startup(&mut rig.store, &paths, now(), |b| published = Some(b)), Startup::Publish(p.public_key().to_hex()));
    let cached = published.unwrap();
    assert_eq!(cached.provenance, Provenance::OfflineCache);

    // P claims (so P is an admin): the cached owner is not kept as it is.
    rig.claim(&p).unwrap();
    assert_eq!(live_check(&mut rig.store, &cached, &paths, now()), Live::Confirm);
    // The confirmation it goes through asks the signer.
    assert_eq!(startup(&mut rig.store, &paths, now(), |_| {}), Startup::Confirm(p.public_key().to_hex()));

    // Confirmed, it is kept; with its session gone (`Missing`) it is not.
    let proven = Binding { provenance: Provenance::Challenged, ..cached.clone() };
    assert_eq!(live_check(&mut rig.store, &proven, &paths, now()), Live::Keep);
    let kept = std::fs::read(&paths.session).unwrap();
    std::fs::remove_file(&paths.session).unwrap();
    assert_eq!(live_check(&mut rig.store, &proven, &paths, now()), Live::Hold(SIGNED_OUT_HERE));
    std::fs::write(&paths.session, kept).unwrap();

    // Control (D-G2b-1): the claimer's QR pairing, made live in this game before the claim, stays.
    let mut open = Rig::new("g2bfix-provenance-qr");
    let op = paths_of(&open);
    let q = Keys::generate();
    let (qhex, qsession) = (q.public_key().to_hex(), a_session(true));
    let got = Cell::new(None);
    let out = finish(&q, &q.public_key(), FRESH, &mut open.store, now(), |provenance| {
        got.set(Some(provenance));
        Some(save_session_to(&op.session, &qsession).and_then(|()| cache_identity_to(&op.identity, &qhex)))
    })
    .await;
    assert_eq!(out, Outcome::Committed);
    assert_eq!(got.get(), Some(Provenance::LiveQr));
    open.claim(&q).unwrap();
    let live = bound(&op, &q.public_key(), Provenance::LiveQr);
    assert_eq!(live_check(&mut open.store, &live, &op, now()), Live::Keep);
}

/// Item 3 (D-G2b-6), two copies of the game on one profile: copy A confirmed A; copy B then pairs
/// B. A never uses B's session (not for a join, not for a Keep), and a join goes out only signed
/// by the owner A published.
#[test]
fn a_game_signs_only_as_the_owner_it_confirmed() {
    let rig = Rig::new("g2bfix-binding");
    let paths = paths_of(&rig);
    let (a, b) = (Keys::generate(), Keys::generate());
    signed_in_before(&paths, &a.public_key(), true);
    let copy_a = bound(&paths, &a.public_key(), Provenance::Challenged);
    assert!(matches!(restore_bound_from(&paths.session, Some(&copy_a), play_scope()), Ok(Bound::Signer(_))));
    assert!(crate::keeps::signed_in_as(&copy_a, &paths.identity, &paths.session));

    signed_in_before(&paths, &b.public_key(), true);
    assert!(
        matches!(restore_bound_from(&paths.session, Some(&copy_a), play_scope()), Ok(Bound::Mismatch)),
        "B's session is never used by A"
    );
    assert!(!crate::keeps::signed_in_as(&copy_a, &paths.identity, &paths.session));
    let copy_b = bound(&paths, &b.public_key(), Provenance::Challenged);
    assert!(crate::keeps::signed_in_as(&copy_b, &paths.identity, &paths.session));

    // Review fix D-R25: the driver is told whether the signature was the owner's (`settled`).
    let join = |signer: Keys, owner: [u8; 32], owner_now: Option<[u8; 32]>| {
        use crate::signet::native_signer::Seat;
        // A publication of the test's own: the owner signed in now (if any) is its first.
        let publication = crate::signet::native_signer::publication_for_test();
        if let Some(now) = owner_now {
            publication.publish(Binding { owner: hex::encode(now), session: None, provenance: Provenance::Challenged });
        }
        let seat = Seat { owner, generation: 1 };
        let (settled_tx, settled_rx) = std::sync::mpsc::channel();
        let settle: crate::signet::native_signer::SignerSettle = Box::new(move |matched| settled_tx.send(matched).unwrap());
        let drive = crate::signet::native_signer::join_sign_driver(signer, seat, publication, Some(settle));
        let res = drive("ab".repeat(32), "axenstax-join:test".to_string()).recv_timeout(Duration::from_secs(20)).unwrap();
        (res, settled_rx.try_recv().ok())
    };
    let (ab, bb) = (a.public_key().to_bytes(), b.public_key().to_bytes());
    let line = Some(crate::join_rules::SIGN_IN_CHANGED.to_string());
    let (res, settled) = join(b.clone(), ab, Some(ab));
    assert_eq!(res.err(), line, "a join signed by another persona never goes out, with the sign-in line");
    assert_eq!(settled, Some(false), "and its session is cleared");
    let (res, settled) = join(a.clone(), ab, None);
    assert_eq!(res.err(), line, "signed out while it was signing");
    assert_eq!(settled, None, "the signer is not judged for a seat that moved");
    assert_eq!(join(a.clone(), ab, Some(bb)).0.err(), line, "another owner published while it was signing");
    let (res, settled) = join(a.clone(), ab, Some(ab));
    assert_eq!(res.unwrap().auth_event.pubkey, ab);
    assert_eq!(settled, Some(true), "the owner's own signature confirms the session");
}

/// Item 7: the final policy read and the commit run under the household writers' lock (the open
/// path, the admin path after the proof, and startup's cached publication).
#[tokio::test]
async fn the_final_check_and_the_commit_hold_the_household_lock() {
    let mut open = Rig::new("g2bfix-lock-open");
    let lock = open.store.lock_path();
    let p = Keys::generate();
    let held = Cell::new(false);
    let out = finish(&p, &p.public_key(), FRESH, &mut open.store, now(), |_| {
        held.set(lock_held(&lock));
        Some(Ok(()))
    })
    .await;
    assert_eq!(out, Outcome::Committed);
    assert!(held.get(), "the open path commits under the lock");
    assert!(!lock_held(&lock), "and lets it go");

    let mut adm = Rig::new("g2bfix-lock-admin");
    let alock = adm.store.lock_path();
    let admin = Keys::generate();
    adm.claim(&admin).unwrap();
    let held = Cell::new(false);
    let out = finish(&admin, &admin.public_key(), FRESH, &mut adm.store, now(), |_| {
        held.set(lock_held(&alock));
        Some(Ok(()))
    })
    .await;
    assert_eq!(out, Outcome::Committed);
    assert!(held.get(), "the admin path commits under the lock");

    let paths = paths_of(&open);
    signed_in_before(&paths, &p.public_key(), true);
    let held = Cell::new(false);
    assert_eq!(
        startup(&mut open.store, &paths, now(), |_| held.set(lock_held(&lock))),
        Startup::Publish(p.public_key().to_hex())
    );
    assert!(held.get(), "startup publishes under the lock");
}

/// Item 7, two copies on one profile: copy B's claim holds the writers' lock as copy A, which saw
/// no admin, comes to commit. A meets the claim before it commits: the claimer is asked for the
/// proof first (and is then challenge-confirmed); anybody else is refused, nothing kept.
#[tokio::test]
async fn a_claim_by_another_copy_during_a_sign_in_is_met_before_the_commit() {
    for claimer_signs_in in [true, false] {
        let mut rig = Rig::new(if claimer_signs_in { "g2bfix-race-claimer" } else { "g2bfix-race-other" });
        let admin = Keys::generate();
        let who = if claimer_signs_in { admin.clone() } else { Keys::generate() };
        let mut copy_b = HouseholdStore::open(rig.paths.clone());
        let ev = sign_with(&admin, &Request::new(&copy_b.install_id(), now(), Body::AdminClaim { ask_each_time: false }));
        let (tx, rx) = std::sync::mpsc::channel();
        copy_b.pause_before_commit = Some(Box::new(move || {
            let _ = tx.send(());
            std::thread::sleep(Duration::from_millis(400));
        }));
        let b = std::thread::spawn(move || copy_b.add_record(ev));
        rx.recv().unwrap();
        assert!(!rig.store.household().has_admin(), "copy A starts with no admin");
        let got = Cell::new(None);
        let out = finish(&who, &who.public_key(), FRESH, &mut rig.store, now(), |provenance| {
            got.set(Some(provenance));
            Some(Ok(()))
        })
        .await;
        b.join().unwrap().unwrap();
        if claimer_signs_in {
            assert_eq!(out, Outcome::Committed);
            assert_eq!(got.get(), Some(Provenance::Challenged), "proved once the claim was seen");
        } else {
            assert!(matches!(out, Outcome::NeedsYes(_)), "{out:?}");
            assert_eq!(got.get(), None, "nothing kept");
        }
    }
}

/// Item 8: the watch's fingerprint sees a household file edited in place with its length, time
/// and inode unchanged (the change time moves), and one made unreadable by a chmod (the open
/// probe): the restricted policy at once.
#[test]
fn a_household_file_changed_without_its_length_time_or_inode_moving_is_seen() {
    let admin = Keys::generate();
    let (child, x) = (Keys::generate().public_key(), Keys::generate().public_key());
    let approved = |rig: &mut Rig| {
        matches!(approvals_for(rig.store.household(), Some(&child)),
            Approvals::Needed { ref approved, .. } if approved.contains(&x.to_bytes()))
    };
    let mut rig = Rig::new("g2bfix-fingerprint");
    rig.claim(&admin).unwrap();
    rig.add(&admin, Body::Approve { subject: child, contact: Some(x) }).unwrap();
    let grants = rig.paths.grants.clone();
    // A whole second, so a filesystem that keeps only seconds (ecryptfs) puts it back exactly.
    let secs = std::fs::metadata(&grants).unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap();
    let mtime = std::time::UNIX_EPOCH + Duration::from_secs(secs.as_secs());
    std::fs::OpenOptions::new().write(true).open(&grants).unwrap().set_modified(mtime).unwrap();
    assert!(approved(&mut rig), "read with that time");
    let len = std::fs::metadata(&grants).unwrap().len();
    // Past a second, for a filesystem whose change time keeps only seconds.
    std::thread::sleep(Duration::from_millis(1100));
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().write(true).open(&grants).unwrap();
        f.write_all(&vec![b' '; len as usize]).unwrap();
        f.set_modified(mtime).unwrap();
    }
    let m = std::fs::metadata(&grants).unwrap();
    assert_eq!((m.len(), m.modified().unwrap()), (len, mtime), "length and time as they were");
    assert_eq!(approvals_for(rig.store.household(), Some(&child)), Approvals::nobody(), "seen: restricted");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut r = Rig::new("g2bfix-fingerprint-chmod");
        r.claim(&admin).unwrap();
        r.add(&admin, Body::Approve { subject: child, contact: Some(x) }).unwrap();
        assert!(approved(&mut r));
        std::fs::set_permissions(&r.paths.grants, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::File::open(&r.paths.grants).is_err() {
            // (Run as root a chmod does not stop the read.)
            assert_eq!(approvals_for(r.store.household(), Some(&child)), Approvals::nobody(), "unreadable: restricted");
        }
        std::fs::set_permissions(&r.paths.grants, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(approved(&mut r), "readable again: the approval is back");
    }
}

/// Item 9: a restore judges the scope of the session it read (not a second read of the file),
/// and the owner it publishes is bound to that session; a session that replaced it on disk is not
/// used, and is not cleared by the refusal.
#[tokio::test]
async fn a_restore_judges_and_binds_the_session_it_read() {
    let mut rig = Rig::new("g2bfix-restore-scope");
    let paths = paths_of(&rig);
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let apk = admin.public_key();

    signed_in_before(&paths, &apk, false);
    let read = read_now(&paths);
    save_session_to(&paths.session, &a_session(true)).unwrap();
    assert_eq!(paths.session_file(), SessionFile::Scoped, "the file now says scoped");
    let published = Cell::new(false);
    let out = confirm_restore(&admin, &read, &apk, &mut rig.store, &paths, now(), |_| {
        published.set(true);
        Some(Ok(()))
    })
    .await;
    assert_eq!(out, Outcome::Refused(SESSION_ENDED), "judged on the session it read");
    assert!(!published.get());
    assert!(paths.session.exists() && paths.identity.exists(), "the newer session is not the one refused");

    // A session that replaced the one read before the commit: the restore is stale and publishes
    // nobody (review fix persona_gate.rs:486); the newer pairing is left alone.
    let read = read_now(&paths);
    save_session_to(&paths.session, &a_session(true)).unwrap();
    let published = Cell::new(false);
    let out = confirm_restore(&admin, &read, &apk, &mut rig.store, &paths, now(), |_| {
        published.set(true);
        Some(Ok(()))
    })
    .await;
    assert_eq!(out, Outcome::Stale);
    assert!(!published.get(), "a superseded session is never published");
    assert!(paths.session.exists() && paths.identity.exists());

    // Unchanged files: committed, bound to the session read.
    let read = read_now(&paths);
    let mut got = None;
    let out = confirm_restore(&admin, &read, &apk, &mut rig.store, &paths, now(), |b| {
        got = Some(b);
        Some(Ok(()))
    })
    .await;
    assert_eq!(out, Outcome::Committed);
    let b = got.unwrap();
    assert_eq!((b.session, b.provenance), (Some(read.id), Provenance::Challenged));
    assert!(matches!(restore_bound_from(&paths.session, Some(&b), play_scope()), Ok(Bound::Signer(_))));
}

/// Review fix (persona_gate.rs:486): another copy of the game pairs during the challenge, which
/// the signer answers honestly. Under the writers' lock the success path finds the files are no
/// longer the session judged (a new pairing of the same persona) or the identity claimed (another
/// persona on the same session): nobody is published, and nothing is cleared.
#[tokio::test]
async fn a_restore_superseded_during_its_challenge_publishes_nobody() {
    let mut rig = Rig::new("r2b-restore-superseded");
    let paths = paths_of(&rig);
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let apk = admin.public_key();

    // A new session, the same persona.
    signed_in_before(&paths, &apk, true);
    let judged = read_now(&paths);
    let newer = a_session(true);
    let repair = Some((paths.clone(), newer.clone(), apk.to_hex()));
    let published = Cell::new(false);
    let signer = Odd { keys: admin.clone(), silent: false, repair };
    let out = confirm_restore(&signer, &judged, &apk, &mut rig.store, &paths, now(), |_| {
        published.set(true);
        Some(Ok(()))
    })
    .await;
    assert_eq!(out, Outcome::Stale);
    assert!(!published.get(), "a new pairing: nobody published");
    assert_eq!(paths.read_session().id(), Some(native_signer::session_id(&newer)), "the new pairing is kept");

    // The same session, another persona's identity.
    let judged = read_now(&paths);
    let other = Keys::generate().public_key().to_hex();
    let repair = Some((paths.clone(), judged.persisted.clone(), other.clone()));
    let signer = Odd { keys: admin.clone(), silent: false, repair };
    let out = confirm_restore(&signer, &judged, &apk, &mut rig.store, &paths, now(), |_| {
        published.set(true);
        Some(Ok(()))
    })
    .await;
    assert_eq!(out, Outcome::Stale);
    assert!(!published.get(), "another persona: nobody published");
    assert_eq!(native_signer::load_identity_from(&paths.identity).pubkey_hex(), Some(other.as_str()), "kept");

    // Control: the files unchanged during the challenge.
    cache_identity_to(&paths.identity, &apk.to_hex()).unwrap();
    let judged = read_now(&paths);
    let signer = Odd { keys: admin.clone(), silent: false, repair: None };
    let out = confirm_restore(&signer, &judged, &apk, &mut rig.store, &paths, now(), |_| {
        published.set(true);
        Some(Ok(()))
    })
    .await;
    assert_eq!(out, Outcome::Committed);
    assert!(published.get());
}

/// A restore of `loaded` for `claimed` on `rig`'s household.
async fn restore_with(signer: Odd, loaded: Loaded, rig: &mut Rig, paths: &SignInPaths, claimed: PublicKey) -> Outcome {
    confirm_restore(&signer, &loaded, &claimed, &mut rig.store, paths, now(), |_| Some(Ok(()))).await
}

/// Item 10: only a definitive refusal deletes the sign-in files, and only if they are still the
/// session judged. No answer and an unreadable household keep them; a wrong answer clears them;
/// a newer pairing written by another copy while the challenge ran survives.
#[tokio::test]
async fn only_a_definitive_refusal_clears_the_sign_in_and_only_the_one_judged() {
    let mut rig = Rig::new("g2bfix-cleanup");
    let paths = paths_of(&rig);
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let apk = admin.public_key();

    signed_in_before(&paths, &apk, true);
    let silent = Odd { keys: admin.clone(), silent: true, repair: None };
    let out = restore_with(silent, read_now(&paths), &mut rig, &paths, apk).await;
    assert!(matches!(out, Outcome::Failed(_)), "{out:?}");
    assert!(paths.session.exists() && paths.identity.exists(), "no answer: kept");

    let wrong = Odd { keys: Keys::generate(), silent: false, repair: None };
    let out = restore_with(wrong, read_now(&paths), &mut rig, &paths, apk).await;
    assert_eq!(out, Outcome::NoProof);
    assert!(nothing_on_disk(&paths), "a wrong answer: cleared");

    signed_in_before(&paths, &apk, true);
    let judged = read_now(&paths);
    let newer = a_session(true);
    let racing = Odd { keys: Keys::generate(), silent: false, repair: Some((paths.clone(), newer.clone(), apk.to_hex())) };
    let out = restore_with(racing, judged.clone(), &mut rig, &paths, apk).await;
    assert_eq!(out, Outcome::NoProof);
    assert_eq!(paths.read_session().id(), Some(native_signer::session_id(&newer)), "the newer pairing survives");
    assert!(!paths.clear_if_still(Some(judged.id), &apk.to_hex()));
    assert!(paths.session.exists());

    damage_grants(&rig);
    let wrong = Odd { keys: Keys::generate(), silent: false, repair: None };
    let out = restore_with(wrong, read_now(&paths), &mut rig, &paths, apk).await;
    assert_eq!(out, Outcome::Unavailable(HOUSEHOLD_UNREADABLE));
    assert!(paths.session.exists() && paths.identity.exists(), "an unreadable household: kept");
}

/// Item 11: a dedicated server, the operator's commands and the headless tools start no player
/// identity (no startup gate, no phone prompt, no cleanup); a player's start does.
#[test]
fn non_interactive_modes_start_no_player_identity() {
    let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    for mode in [
        "--server",
        "--show-connect",
        "--pair-server",
        "--refresh-delegation",
        "--admin",
        "--admin-publish",
        "--admin-sign",
        "--keep-world",
        "--screenshot",
        "--shot-lobby",
        "--dump-textures",
    ] {
        assert!(!starts_player_identity(&args(&["axenstax-engine", mode, "x"])), "{mode}");
    }
    assert!(starts_player_identity(&args(&["axenstax-engine"])));
    assert!(starts_player_identity(&args(&["axenstax-engine", "--solo-hosted"])));
}
