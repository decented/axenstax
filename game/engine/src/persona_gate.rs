//! Tier 3 S10a (G2b): the persona gate, and household approval in the book.
//!
//! Build plan S10, decisions 1 ("QR only", "ended at the first claim"), 3 and 5; safeguarding spec
//! §7.4. On a machine with no admin nothing here changes what happens today. On a machine with an
//! admin:
//!
//! - **No persona plays until an admin has said yes.** An admin needs no approval; anybody else
//!   needs an `approve` record naming them with no contact ("may play here", [`verdict`]). It is
//!   checked after the signer returns the key and before anything is written for it ([`finish`]),
//!   and at startup before a cached identity is published as owner or its stores open
//!   ([`startup`], called from `native_signer::init_identity`). A refused persona is signed out
//!   with [`NEEDS_YES`] and an "Ask": an `approve` request ([`ask_request`]) that the admin page
//!   (G4) sends over the permissions pairing. Nothing is written for it.
//! - **The signer proves it holds the key.** A fresh sign-in and a restore both end with the signer
//!   signing a local challenge (kind 21236, `["audience", "axenstax-local-signin"]`, a fresh nonce),
//!   checked under the claimed key, before seat 0 is published ([`prove_possession`]). Until it
//!   answers the player is signed out (offline means signed out here). The join verifier refuses
//!   this audience, so the answer can never be replayed as a join.
//! - **"Ask on my phone each time I play here"** admins are never restored.
//! - **Sign-in is QR only**: a pasted `bunker://` pairing cannot carry our `perms`. A play session
//!   the signer was never asked to scope (paired before S10, pasted, or restored from such a file)
//!   is ended when the first admin claims ([`live_check`], run by [`HouseholdWatch`]) and never
//!   restored afterwards.
//! - **The book** is the play rule (`Kin` or `Kith`) **and**, for a player who is not an admin,
//!   household approval of each contact ([`approvals_for`], read by `online_admission::counts`).
//!   "New contacts need my yes" is the signed `approval-switch` record: anything unsigned, damaged
//!   or signed by a non-admin leaves it on.
#![cfg(not(target_arch = "wasm32"))]

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use nostr::{EventBuilder, Kind, NostrSigner, PublicKey, Tag, Timestamp, UnsignedEvent};

use crate::admin::{AdminPaths, Body, Household, HouseholdStore, Request};
use crate::online_admission::Approvals;
use crate::signet::native_signer::{self, Binding, JoinAuthError, NativeIdentity, Provenance, SessionId};
use signet_nip46_client::PersistedSession;
use crate::signet::{AUDIENCE_TAG, AUTH_EVENT_KIND, LOCAL_SIGNIN_AUDIENCE};

/// What a refused persona is told (S10 decision 3).
pub const NEEDS_YES: &str = "An admin of this computer needs to say yes first";
/// The friends column's Join, for a contact an admin has not approved for this player.
pub const CONTACT_NEEDS_YES: &str = "An admin of this computer needs to say yes to this friend first.";
/// A pasted pairing on a machine with an admin.
pub const QR_ONLY: &str = "On this computer, sign in by scanning the QR code with Signet.";
/// The signer answered the local challenge, but not as the key it reported.
pub const PROOF_FAILED: &str = "That signer could not show it holds this key.";
/// An admin who asked to be asked each time, at a restore.
pub const ASK_EACH_TIME: &str = "Sign in on your phone each time you play here.";
/// A play sign-in the signer was never asked to scope, ended when this computer got an admin.
pub const SESSION_ENDED: &str = "This computer now has an admin, so please sign in again with the QR code.";
/// A household file cannot be read: signed out, the sign-in kept for when it is fixed.
pub const HOUSEHOLD_UNREADABLE: &str =
    "This computer's admin settings can't be read just now, so you're signed out until they are fixed.";
/// The sign-in on disk is no longer the one this game confirmed (gone, or another pairing).
pub const SIGNED_OUT_HERE: &str = "The sign-in on this computer changed, so you're signed out here.";
/// An owner this game never confirmed with the signer, once the household needs proof.
pub const CONFIRM_AGAIN: &str = "This computer now has an admin: approve your sign-in in Signet on your phone.";

/// How often [`HouseholdWatch`] looks at the household files (a stat of each).
const WATCH_EVERY: Duration = Duration::from_millis(500);

fn unix_now() -> u64 {
    crate::keeps::unix_now()
}

// ─── The sign-in files ──────────────────────────────────────────────────────

/// The play pairing's session and the cached identity. A parameter, so a test points them at a
/// temporary profile.
#[derive(Clone, Debug)]
pub struct SignInPaths {
    pub session: PathBuf,
    pub identity: PathBuf,
}

/// What the session file says about the signer's scope (test rigs only).
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionFile {
    /// Paired with `perms` (the signer was asked for the play kinds only).
    Scoped,
    /// Pasted, paired before S10, or without `perms`.
    Unscoped,
    /// No session, or one that cannot be read.
    Missing,
}

/// One read of the session file.
pub enum SessionRead {
    Absent,
    /// There, but it cannot be read or parsed (temporary as far as the files go: never deleted
    /// for it).
    Unreadable,
    Present(Loaded),
}

/// A session as read once: the record, its fingerprint and whether the signer was asked for
/// `perms`. What a restore judges is what it restores and what it binds (S10a G2b-fix item 9).
#[derive(Clone)]
pub struct Loaded {
    pub persisted: PersistedSession,
    pub id: SessionId,
    pub scoped: bool,
    /// The persona key the file records (review fix D-R25; `None`: a file from before it).
    pub owner: Option<[u8; 32]>,
}

impl SessionRead {
    /// The fingerprint of the session read (`None`: there was none).
    fn id(&self) -> Option<SessionId> {
        match self {
            SessionRead::Present(l) => Some(l.id),
            SessionRead::Absent | SessionRead::Unreadable => None,
        }
    }
}

impl SignInPaths {
    pub fn for_this_machine() -> SignInPaths {
        SignInPaths { session: native_signer::session_path(), identity: native_signer::identity_path() }
    }

    /// Under `profile` (tests).
    #[cfg(test)]
    pub fn in_profile(profile: &std::path::Path) -> SignInPaths {
        SignInPaths { session: profile.join("signet_session.json"), identity: profile.join("signet_identity.json") }
    }

    /// Read the session file once.
    pub fn read_session(&self) -> SessionRead {
        match native_signer::load_owned_session_from(&self.session) {
            Ok(Some((p, owner))) => {
                let (id, scoped) = (native_signer::session_id(&p), p.scope.is_some());
                SessionRead::Present(Loaded { persisted: p, id, scoped, owner })
            }
            Ok(None) => SessionRead::Absent,
            Err(_) => SessionRead::Unreadable,
        }
    }

    #[cfg(test)]
    pub fn session_file(&self) -> SessionFile {
        match self.read_session() {
            SessionRead::Present(l) if l.scoped => SessionFile::Scoped,
            SessionRead::Present(_) => SessionFile::Unscoped,
            SessionRead::Absent | SessionRead::Unreadable => SessionFile::Missing,
        }
    }

    /// Sign out on disk after a definitive refusal (S10a G2b-fix item 10): the session and the
    /// cached identity go, but only if they are still the ones judged, `session` (`None`: none was
    /// there) for `owner`. A newer pairing another copy of the game wrote since survives, and so
    /// does a session that cannot be read. Run under the household writers' lock, where every
    /// sign-in's write runs too. Returns whether the files went.
    pub fn clear_if_still(&self, session: Option<SessionId>, owner: &str) -> bool {
        let now = self.read_session();
        let same_session = match (&now, session) {
            (SessionRead::Present(l), Some(id)) => l.id == id,
            (SessionRead::Absent, None) => true,
            _ => false,
        };
        let identity = native_signer::load_identity_from(&self.identity);
        let same_owner = identity.pubkey_hex().is_none_or(|hex| hex == owner);
        if !same_session || !same_owner {
            return false;
        }
        let _ = native_signer::clear_session_at(&self.session);
        let _ = native_signer::clear_identity_at(&self.identity);
        true
    }
}

// ─── Approvals in the book (decision 5) ─────────────────────────────────────

/// What household approval adds to the book's rule for `persona` (`None`: the install's book, or
/// signed out, whose book is empty).
pub fn approvals_for(h: &Household, persona: Option<&PublicKey>) -> Approvals {
    let Some(persona) = persona else {
        return Approvals::NotNeeded;
    };
    if h.restricted() {
        // A household file that cannot be read: nobody counts (fail closed), admin or not.
        return Approvals::nobody();
    }
    if !h.has_admin() || h.is_admin(persona) {
        return Approvals::NotNeeded;
    }
    Approvals::Needed {
        switch_on: crate::capability::approval_switch_on(h),
        approved: crate::capability::approved_contacts(h, persona).iter().map(|pk| pk.to_bytes()).collect(),
    }
}

/// [`approvals_for`] on this machine, for the persona signed in now.
pub fn approvals_now() -> Approvals {
    let mut store = HouseholdStore::open(AdminPaths::for_this_machine());
    approvals_for(store.household(), current_owner().as_ref())
}

/// The persona published as owner now (`save::current_owner_pubkey`, so a test's override counts).
fn current_owner() -> Option<PublicKey> {
    crate::save::current_owner_pubkey().and_then(|hex| PublicKey::from_hex(&hex).ok())
}

/// Why a pasted pairing is refused on this machine now, if it is: a restricted household, or an
/// admin (QR only).
pub fn paste_refusal_now() -> Option<&'static str> {
    let mut store = HouseholdStore::open(AdminPaths::for_this_machine());
    let h = store.household();
    if h.restricted() {
        Some(HOUSEHOLD_UNREADABLE)
    } else if h.has_admin() {
        Some(QR_ONLY)
    } else {
        None
    }
}

// ─── The gate (decision 3) ──────────────────────────────────────────────────

/// What the household says about `persona` signing in here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// A household file cannot be read: nobody signs in, nothing is published, and the sign-in
    /// files are kept for when it is fixed (D-G2b-3, D-G2b-4). Checked before anything else.
    Restricted,
    /// No admin: sign-in as before S10 (no challenge).
    Open,
    /// An admin, or approved to play here: the signer must prove the key.
    Prove { ask_each_time: bool },
    /// Not approved: signed out, with an "Ask".
    NeedsYes,
}

/// The gate: a restricted household lets nobody in (first, before the no-admin and admin
/// branches: an unreadable `grants.json` with no membership has no admin); an admin needs no
/// approval; anybody else needs "may play here".
pub fn verdict(h: &Household, persona: &PublicKey) -> Verdict {
    if h.restricted() {
        return Verdict::Restricted;
    }
    if !h.has_admin() {
        return Verdict::Open;
    }
    if h.is_admin(persona) {
        return Verdict::Prove { ask_each_time: h.membership().asks_each_time(persona) };
    }
    if crate::capability::approved(h, persona, None) {
        return Verdict::Prove { ask_each_time: false };
    }
    Verdict::NeedsYes
}

/// The "Ask" a refused persona gets: "`persona` may play here", for an admin to sign.
pub fn ask_request(store: &mut HouseholdStore, persona: &PublicKey, now: u64) -> Request {
    Request::new(&store.install_id(), now, Body::Approve { subject: *persona, contact: None })
}

/// The line under the key on the sign-in prompt (D-G4a-3, revised: household records and a refused
/// persona hold keys only, so there is no name to compare and no look-alike line on that surface).
pub const CHECK_THIS_KEY: &str = "Check this key with the player before you say yes.";

/// The key a refused persona asks to play with, as the sign-in prompt shows it: the short form and
/// the full `npub` to copy (npub only, never hex). `None` for any request that is not a player's Ask.
pub fn asking_key(request: &Request) -> Option<(String, String)> {
    let Body::Approve { subject, contact: None } = &request.body else { return None };
    let full = nostr::ToBech32::to_bech32(subject).ok()?;
    Some((crate::admin::short_key(subject), full))
}

/// The lines a request to sign is shown with on the admin page: the plain
/// sentence the signer shows (unchanged: what is shown is what is signed), then, for each persona the
/// request names whose name `known` holds, the look-alike warning when that name looks like another
/// known name under a different key (Tier 3 S10 decision 12).
// Drawn by the grown-ups page (`admin_ui`). The sign-in prompt does not use it: a refused persona carries
// no name, so it shows the key instead ([`asking_key`], D-G4a-3 revised).
pub fn prompt_lines(request: &Request, known: &crate::look_alike::Known) -> Vec<String> {
    let named: Vec<PublicKey> = match &request.body {
        Body::AdminAdd { subject, .. } | Body::AdminRemove { subject } | Body::Approve { subject, contact: None } => {
            vec![*subject]
        }
        Body::Approve { subject, contact: Some(c) } => vec![*subject, *c],
        Body::Grant { subject: Some(s), .. }
        | Body::RevokeGrant { subject: Some(s), .. }
        | Body::Limits { subject: Some(s), .. } => vec![*s],
        Body::AdminsIKnow { keys } => keys.iter().copied().collect(),
        _ => Vec::new(),
    };
    let mut lines = vec![request.sentence()];
    for pk in named {
        let key = pk.to_bytes();
        if let Some(name) = known.name_of(&key)
            && let Some(note) = crate::look_alike::note(known, name, &key)
        {
            lines.push(format!("{name}: {note}"));
        }
    }
    lines
}

// ─── Proof of possession ────────────────────────────────────────────────────

/// The local challenge: kind 21236, a fresh nonce, the `axenstax-local-signin` audience, built for
/// the claimed key (never for whatever key the signer reports).
pub(crate) fn challenge_for(claimed: PublicKey, nonce_hex: &str, now: u64) -> Result<UnsignedEvent, String> {
    let tags = [
        Tag::parse(["challenge", nonce_hex]).map_err(|e| e.to_string())?,
        Tag::parse([AUDIENCE_TAG, LOCAL_SIGNIN_AUDIENCE]).map_err(|e| e.to_string())?,
    ];
    Ok(EventBuilder::new(Kind::Custom(AUTH_EVENT_KIND as u16), "")
        .tags(tags)
        .custom_created_at(Timestamp::from(now))
        .build(claimed))
}

/// Why the signer did not prove the key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProofError {
    /// No answer (offline, timed out, declined, or a transport failure).
    Signer(JoinAuthError),
    /// An answer, but not the challenge signed by the claimed key.
    Mismatch,
}

/// Ask `signer` to sign a fresh local challenge for `claimed`, and check the answer: exactly the
/// challenge asked for (id, key, kind, time, tags, content), with a signature that verifies under
/// `claimed`. A signer that reports a key it cannot sign with gets nothing.
pub async fn prove_possession<S: NostrSigner>(signer: &S, claimed: &PublicKey, now: u64) -> Result<(), ProofError> {
    let mut nonce = [0u8; 32];
    getrandom::fill(&mut nonce).map_err(|e| ProofError::Signer(JoinAuthError::Other(e.to_string())))?;
    let mut expected =
        challenge_for(*claimed, &hex::encode(nonce), now).map_err(|e| ProofError::Signer(JoinAuthError::Other(e)))?;
    let expected_id = expected.id();
    let ev = signer
        .sign_event(expected.clone())
        .await
        .map_err(|e| ProofError::Signer(native_signer::classify_signer_error(&e.to_string())))?;
    let same = ev.id == expected_id
        && ev.pubkey == *claimed
        && ev.kind == expected.kind
        && ev.created_at == expected.created_at
        && ev.content == expected.content
        && ev.tags == expected.tags;
    if !same || ev.verify().is_err() {
        return Err(ProofError::Mismatch);
    }
    Ok(())
}

// ─── A sign-in or a restore ─────────────────────────────────────────────────

/// Which way in. `signer_scoped`: the signer was asked for `perms` (a fresh QR pairing, or a
/// restored session recorded as one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// A pairing that just returned the key.
    Fresh { signer_scoped: bool },
    /// A cached identity confirmed at startup, with the session read for it.
    Restore { signer_scoped: bool },
}

/// How a sign-in or restore ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Kept: the session and identity written (fresh) or the owner published (restore).
    Committed,
    /// The attempt was cancelled or replaced before it could be kept: nothing kept.
    Stale,
    /// Not approved here: nothing kept, and the "Ask" (boxed: a request is large).
    NeedsYes(Box<Request>),
    /// Not allowed this way ([`QR_ONLY`], [`ASK_EACH_TIME`], [`SESSION_ENDED`]): nothing kept.
    Refused(&'static str),
    /// Not now ([`HOUSEHOLD_UNREADABLE`]): nothing kept, the files left as they are.
    Unavailable(&'static str),
    /// The signer's answer was not the challenge signed by the claimed key: nothing kept.
    NoProof,
    /// No answer from the signer, or the write failed.
    Failed(JoinAuthError),
}

impl Outcome {
    /// A definitive refusal of a restore: its files go (S10a G2b-fix item 10). An unanswered
    /// challenge, an unreadable household or a stale attempt keeps them.
    pub fn clears_a_restore(&self) -> bool {
        matches!(self, Outcome::NoProof | Outcome::NeedsYes(_) | Outcome::Refused(_))
    }
}

/// The gate's say for one way in: `true` when the signer must prove the key.
fn gate(store: &mut HouseholdStore, claimed: &PublicKey, way: Way, now: u64) -> Result<bool, Outcome> {
    let v = verdict(store.household(), claimed);
    match v {
        Verdict::Restricted => Err(Outcome::Unavailable(HOUSEHOLD_UNREADABLE)),
        // `false`: no proof needed (no admin here).
        Verdict::Open => Ok(false),
        Verdict::NeedsYes => Err(Outcome::NeedsYes(Box::new(ask_request(store, claimed, now)))),
        Verdict::Prove { ask_each_time } => match way {
            Way::Restore { .. } if ask_each_time => Err(Outcome::Refused(ASK_EACH_TIME)),
            Way::Restore { signer_scoped: false } => Err(Outcome::Refused(SESSION_ENDED)),
            Way::Fresh { signer_scoped: false } => Err(Outcome::Refused(QR_ONLY)),
            _ => Ok(true),
        },
    }
}

/// How the owner a commit publishes was established.
fn provenance(way: Way, proved: bool) -> Provenance {
    match (proved, way) {
        (true, _) => Provenance::Challenged,
        (false, Way::Fresh { signer_scoped: true }) => Provenance::LiveQr,
        (false, Way::Fresh { signer_scoped: false }) => Provenance::Open,
        (false, Way::Restore { .. }) => Provenance::OfflineCache,
    }
}

/// Finish a sign-in (or a restore) for `claimed`: the gate, then the proof when it needs one,
/// then, under the household writers' lock, the gate again on the files as they are now and
/// `commit` (the write that makes it real, told how the owner was established; `None` when the
/// attempt went stale). A claim or revoke by another copy of the game therefore lands before the
/// final read or after the commit, never between (S10a G2b-fix item 7). If the read under the lock
/// newly needs a proof, the lock is let go, the proof obtained, and it is tried once more. On a
/// machine with no admin there is no proof, as before S10.
pub async fn finish<S, C>(
    signer: &S,
    claimed: &PublicKey,
    way: Way,
    store: &mut HouseholdStore,
    now: u64,
    commit: C,
) -> Outcome
where
    S: NostrSigner,
    C: FnOnce(Provenance) -> Option<Result<(), String>>,
{
    let mut commit = Some(commit);
    let mut proved = false;
    for _ in 0..2 {
        match gate(store, claimed, way, now) {
            Err(refused) => return refused,
            Ok(true) if !proved => {
                match prove_possession(signer, claimed, now).await {
                    Ok(()) => {}
                    Err(ProofError::Mismatch) => return Outcome::NoProof,
                    Err(ProofError::Signer(e)) => return Outcome::Failed(e),
                }
                proved = true;
            }
            Ok(_) => {}
        }
        let decided = store.under_writers_lock(|store| match gate(store, claimed, way, now) {
            Err(refused) => Some(refused),
            Ok(true) if !proved => None,
            Ok(_) => Some(match commit.take().and_then(|c| c(provenance(way, proved))) {
                None => Outcome::Stale,
                Some(Ok(())) => Outcome::Committed,
                Some(Err(e)) => Outcome::Failed(JoinAuthError::Other(e)),
            }),
        });
        match decided {
            Err(e) => return Outcome::Failed(JoinAuthError::Other(format!("{e:?}"))),
            Ok(Some(out)) => return out,
            Ok(None) => {}
        }
    }
    Outcome::Failed(JoinAuthError::Other("the household changed during the sign-in; please try again".to_string()))
}

/// Confirm the session `loaded` (read once, by the restore) for `claimed`: the gate judges its own
/// scope, the challenge goes to its signer, and the owner `publish`ed is bound to exactly it. A
/// definitive refusal clears the files under the writers' lock, only if they are still that
/// session and that identity (a newer pairing written since by another copy survives).
pub async fn confirm_restore<S, P>(
    signer: &S,
    loaded: &Loaded,
    claimed: &PublicKey,
    store: &mut HouseholdStore,
    paths: &SignInPaths,
    now: u64,
    publish: P,
) -> Outcome
where
    S: NostrSigner,
    P: FnOnce(Binding) -> Option<Result<(), String>>,
{
    let owner = claimed.to_hex();
    let way = Way::Restore { signer_scoped: loaded.scoped };
    let out = finish(signer, claimed, way, store, now, |provenance| {
        let binding = Binding { owner: owner.clone(), session: Some(loaded.id), provenance };
        // Review fix (persona_gate.rs:486): under the writers' lock, the files must still be the
        // session judged and the identity claimed. Another copy that signed out or paired someone
        // else during the challenge has superseded this restore: nothing is published (stale).
        if !native_signer::files_hold(&binding, &paths.identity, &paths.session) {
            return None;
        }
        publish(binding)
    })
    .await;
    if out.clears_a_restore() {
        let _ = store.under_writers_lock(|_| paths.clear_if_still(Some(loaded.id), &owner));
    }
    out
}

// ─── Startup ────────────────────────────────────────────────────────────────

/// What startup does with the cached identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Startup {
    /// No cached identity.
    Guest,
    /// No admin here: published now, offline, as before S10.
    Publish(String),
    /// An admin here: stay signed out until the signer answers the challenge for this key.
    Confirm(String),
    /// Not approved here: signed out (the files are cleared), with the "Ask".
    NeedsYes(Request),
    /// Never restored: an "ask each time" admin or a session the signer never scoped (signed out,
    /// the files cleared), or no session to confirm with or an unusable cached key (signed out,
    /// the files kept), or (review fix D-R25) a session paired for another persona than the cached
    /// identity (signed out, the session cleared).
    NotRestored,
    /// A household file cannot be read: signed out, nothing published, the files kept.
    Unavailable,
}

/// Decide the cached identity at startup, before anything publishes it as owner or opens its
/// stores. Offline: file reads only. Runs under the household writers' lock, and `publish` (the
/// owner, bound to the session read here) is called inside it, so a claim by another copy is
/// either seen here or made after the publication (and then met by the live check).
pub fn startup<P: FnOnce(Binding)>(store: &mut HouseholdStore, paths: &SignInPaths, now: u64, publish: P) -> Startup {
    store.under_writers_lock(|store| startup_locked(store, paths, now, publish)).unwrap_or(Startup::Unavailable)
}

fn startup_locked<P: FnOnce(Binding)>(store: &mut HouseholdStore, paths: &SignInPaths, now: u64, publish: P) -> Startup {
    let identity = native_signer::load_identity_from(&paths.identity);
    let Some(hex) = identity.pubkey_hex().map(str::to_string) else {
        return Startup::Guest;
    };
    let Ok(claimed) = PublicKey::from_hex(&hex) else {
        return Startup::NotRestored;
    };
    let session = paths.read_session();
    match verdict(store.household(), &claimed) {
        Verdict::Restricted => Startup::Unavailable,
        Verdict::Open => {
            // Review fix D-R25: a session that records another persona's key (a sign-in stopped
            // between its session and its identity) is never published as the cached persona's.
            if let SessionRead::Present(l) = &session
                && l.owner.is_some_and(|k| k != claimed.to_bytes())
            {
                native_signer::clear_session_if_still(&paths.session, &l.id);
                return Startup::NotRestored;
            }
            publish(Binding { owner: hex.clone(), session: session.id(), provenance: Provenance::OfflineCache });
            Startup::Publish(hex)
        }
        Verdict::NeedsYes => {
            let ask = ask_request(store, &claimed, now);
            paths.clear_if_still(session.id(), &hex);
            Startup::NeedsYes(ask)
        }
        Verdict::Prove { ask_each_time } => match &session {
            SessionRead::Absent | SessionRead::Unreadable => Startup::NotRestored,
            SessionRead::Present(l) if !l.scoped || ask_each_time => {
                // A pairing ended at the first claim, or an admin who asked to be asked each time.
                paths.clear_if_still(Some(l.id), &hex);
                Startup::NotRestored
            }
            SessionRead::Present(_) => Startup::Confirm(hex),
        },
    }
}

/// `native_signer::init_identity` on this machine: decide, publish only what may be published now,
/// and start the confirmation for a restore. Returns who is signed in now. Also what the live
/// check runs to confirm again an owner it signed out ([`Live::Confirm`]).
pub fn boot_identity() -> NativeIdentity {
    let mut store = HouseholdStore::open(AdminPaths::for_this_machine());
    match startup(&mut store, &SignInPaths::for_this_machine(), unix_now(), native_signer::publish_owner) {
        Startup::Publish(hex) => NativeIdentity::SignedIn { pubkey_hex: hex },
        Startup::Confirm(hex) => {
            native_signer::clear_owner();
            crate::native_signin::start_restore(hex);
            NativeIdentity::Guest
        }
        Startup::NeedsYes(ask) => {
            native_signer::clear_owner();
            crate::native_signin::show_needs_approval(ask);
            NativeIdentity::Guest
        }
        Startup::Guest | Startup::NotRestored | Startup::Unavailable => {
            native_signer::clear_owner();
            NativeIdentity::Guest
        }
    }
}

/// The modes that start no player identity (S10a G2b-fix item 11): a dedicated server, the
/// operator's provisioning and admin commands, and the headless screenshot and texture tools. They
/// dispatch before the startup gate, so they never prompt a phone or clear a sign-in.
pub const NON_INTERACTIVE_MODES: &[&str] = &[
    "--keep-world",
    "--pair-server",
    "--refresh-delegation",
    "--show-connect",
    "--admin",
    "--admin-publish",
    "--admin-sign",
    "--server",
    "--screenshot",
    "--shot-lobby",
    "--shot-signin",
    "--shot-painter",
    "--shot-workshop",
    "--shot-3p",
    "--dump-textures",
];

/// Whether a start with `args` runs the player's identity services (the startup gate, the
/// persona's stores, the contacts sync). The only thing `run` asks.
pub fn starts_player_identity(args: &[String]) -> bool {
    !args.iter().any(|a| NON_INTERACTIVE_MODES.contains(&a.as_str()))
}

// ─── While signed in ────────────────────────────────────────────────────────

/// What the household now says about the persona signed in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Live {
    Keep,
    /// A play session the signer was never asked to scope, on a machine that now has an admin:
    /// signed out and its files cleared.
    End,
    /// No longer approved here (an admin appeared, or the approval was withdrawn): signed out and
    /// the files cleared.
    SignOut(Request),
    /// The household now needs proof and this owner never gave one in this process (published
    /// from the offline cache, or a pasted pairing): signed out here, the files kept, and the
    /// startup confirmation run.
    Confirm,
    /// Signed out here, the files kept: a household file cannot be read, or the session on disk
    /// is gone or is not the one this owner was confirmed with.
    Hold(&'static str),
}

/// Ask the household about `bound`, the owner signed in now. Restricted first; with no admin
/// nothing changes; with an admin the session on disk must be the bound one and scoped (`Missing`
/// and unscoped never pass), the owner approved, and established by a live QR pairing or a
/// challenge (D-G2b-1: the claimer's own QR pairing, live at the claim, is kept).
pub fn live_check(store: &mut HouseholdStore, bound: &Binding, paths: &SignInPaths, now: u64) -> Live {
    let Ok(owner) = PublicKey::from_hex(&bound.owner) else {
        return Live::Hold(SIGNED_OUT_HERE);
    };
    match verdict(store.household(), &owner) {
        Verdict::Restricted => return Live::Hold(HOUSEHOLD_UNREADABLE),
        Verdict::Open => return Live::Keep,
        Verdict::NeedsYes | Verdict::Prove { .. } => {}
    }
    match paths.read_session() {
        SessionRead::Present(l) if Some(l.id) == bound.session => {
            if !l.scoped {
                return Live::End;
            }
        }
        _ => return Live::Hold(SIGNED_OUT_HERE),
    }
    match verdict(store.household(), &owner) {
        Verdict::NeedsYes => Live::SignOut(ask_request(store, &owner, now)),
        Verdict::Prove { .. } if !bound.provenance.proven() => Live::Confirm,
        _ => Live::Keep,
    }
}

/// What one [`HouseholdWatch::tick`] found.
#[derive(Debug, Default)]
pub struct WatchTick {
    /// The book's approvals changed: the column re-reads it and a hosted world takes it.
    pub book_changed: bool,
    /// The player was signed out, and why.
    pub signed_out: Option<&'static str>,
    /// Any record of the household changed (a grant, a revoke, a limit, an approval, a claim), or
    /// the persona it is read for (Tier 3 S10a G3b-1): the host seat's chat is re-resolved, and a
    /// visit or a hosted world is asked again (D-G2b-5).
    pub policy_changed: bool,
}

/// What [`HouseholdWatch`] compares between ticks to see a change of policy: every record's id,
/// whether there is an admin, whether the policy is restricted, and the persona signed in.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PolicySeen {
    records: Vec<nostr::EventId>,
    has_admin: bool,
    restricted: bool,
    owner: Option<PublicKey>,
}

/// Follows the household while the game runs (a claim, an approval, a revoke, a switch, made on
/// the admin page or by another copy of the game): ends a session the gate no longer allows, and
/// says when the book's approvals changed. Owned by `GameState`, ticked from `poll_online`.
#[derive(Default)]
pub struct HouseholdWatch {
    store: Option<HouseholdStore>,
    last: Option<Approvals>,
    next: Option<Instant>,
    seen: Option<PolicySeen>,
    seat_limits: crate::capability::SeatLimits,
    /// Guardian copy (GC-1): where the signed-in persona's own chat is copied, as of the last tick.
    chat_copy: Option<(nostr::PublicKey, Vec<String>)>,
    /// Guardian copy: whose chat is copied (the signed-in persona), named in each batch.
    copy_subject: Option<PublicKey>,
    /// D-G4a-2: the claim question, looked at each tick.
    claim: crate::admin_page::ClaimQuestion,
}

impl HouseholdWatch {
    pub fn tick(&mut self, now: u64) -> WatchTick {
        let t = Instant::now();
        if self.next.is_some_and(|n| t < n) {
            return WatchTick::default();
        }
        self.next = Some(t + WATCH_EVERY);
        let store = self.store.get_or_insert_with(|| HouseholdStore::open(AdminPaths::for_this_machine()));
        let mut out = WatchTick::default();
        if let Some(bound) = native_signer::binding() {
            match live_check(store, &bound, &SignInPaths::for_this_machine(), now) {
                Live::Keep => {}
                Live::End => {
                    crate::native_signin::sign_out();
                    out.signed_out = Some(SESSION_ENDED);
                }
                Live::SignOut(ask) => {
                    crate::native_signin::sign_out();
                    crate::native_signin::show_needs_approval(ask);
                    out.signed_out = Some(NEEDS_YES);
                }
                Live::Confirm => {
                    crate::native_signin::sign_out_here();
                    boot_identity();
                    out.signed_out = Some(CONFIRM_AGAIN);
                }
                Live::Hold(why) => {
                    crate::native_signin::sign_out_here();
                    out.signed_out = Some(why);
                }
            }
        }
        let owner = current_owner();
        let h = store.household();
        let approvals = approvals_for(h, owner.as_ref());
        if self.last.as_ref() != Some(&approvals) {
            out.book_changed = self.last.is_some();
            self.last = Some(approvals);
        }
        let seen = PolicySeen {
            records: h.records().iter().map(|r| r.id()).collect(),
            has_admin: h.has_admin(),
            restricted: h.restricted(),
            owner,
        };
        self.seat_limits = crate::capability::SeatLimits::of(h, owner.as_ref());
        self.chat_copy = owner.as_ref().and_then(|o| crate::capability::chat_copy(h, o));
        self.copy_subject = owner.filter(|_| self.chat_copy.is_some());
        self.claim.look(h, owner);
        if self.seen.as_ref() != Some(&seen) {
            out.policy_changed = self.seen.is_some();
            self.seen = Some(seen);
        }
        out
    }

    /// Test builds: look at the files on the next tick, whenever the last look was.
    #[cfg(test)]
    pub(crate) fn look_next_tick(&mut self) {
        self.next = None;
    }

    /// The seats' limits as of the last tick (every limit on before the first): what a draw site
    /// reads, so no frame opens the household files.
    pub fn seat_limits(&self) -> &crate::capability::SeatLimits {
        &self.seat_limits
    }

    /// Guardian copy (GC-1): the key and relays the signed-in persona's own chat is copied to, as of
    /// the last tick (none before the first, and none on an unreadable household).
    pub fn chat_copy(&self) -> Option<&(nostr::PublicKey, Vec<String>)> {
        self.chat_copy.as_ref()
    }

    /// Guardian copy: the persona whose chat is copied, while it is.
    pub fn copy_subject(&self) -> Option<PublicKey> {
        self.copy_subject
    }

    /// Test builds: set the copy line directly (no household files).
    #[cfg(test)]
    pub(crate) fn set_chat_copy_for_test(&mut self, line: Option<(nostr::PublicKey, Vec<String>)>) {
        self.chat_copy = line;
    }

    /// D-G4a-2: the claim question is waiting for an answer (the lobby shows it).
    pub fn claim_question(&self) -> bool {
        self.claim.waiting()
    }

    /// D-G4a-2: the claim question was answered ("Set up" or "Not now").
    pub fn answer_claim_question(&mut self) {
        self.claim.answer();
    }
}

// ─── The "Ask" ──────────────────────────────────────────────────────────────

static PENDING_ASK: Mutex<Option<Request>> = Mutex::new(None);

/// The refused persona pressed "Ask": the request waits for the admin page (G4), which sends it
/// over the permissions pairing. Nothing is written.
pub fn ask(request: Request) {
    if let Ok(mut slot) = PENDING_ASK.lock() {
        *slot = Some(request);
    }
}

/// The request waiting for an admin, if any.
pub fn pending_ask() -> Option<Request> {
    PENDING_ASK.lock().ok().and_then(|slot| slot.clone())
}

/// Take the waiting request (the admin page, G4).
pub fn take_pending_ask() -> Option<Request> {
    PENDING_ASK.lock().ok().and_then(|mut slot| slot.take())
}

#[cfg(test)]
#[path = "persona_gate_tests.rs"]
mod tests;
