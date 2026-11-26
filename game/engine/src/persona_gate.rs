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
use crate::signet::native_signer::{self, JoinAuthError, NativeIdentity};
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

/// What the session file says about the signer's scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionFile {
    /// Paired with `perms` (the signer was asked for the play kinds only).
    Scoped,
    /// Pasted, paired before S10, or without `perms`.
    Unscoped,
    /// No session, or one that cannot be read.
    Missing,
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

    /// Sign out on disk: the session and the cached identity go.
    pub fn clear(&self) {
        let _ = native_signer::clear_session_at(&self.session);
        let _ = native_signer::clear_identity_at(&self.identity);
    }

    pub fn session_file(&self) -> SessionFile {
        match native_signer::load_session_from(&self.session) {
            Ok(Some(p)) if p.scope.is_some() => SessionFile::Scoped,
            Ok(Some(_)) => SessionFile::Unscoped,
            Ok(None) | Err(_) => SessionFile::Missing,
        }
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

/// Whether this machine has an admin now.
pub fn administered_now() -> bool {
    HouseholdStore::open(AdminPaths::for_this_machine()).household().has_admin()
}

// ─── The gate (decision 3) ──────────────────────────────────────────────────

/// What the household says about `persona` signing in here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// No admin: sign-in as before S10 (no challenge).
    Open,
    /// An admin, or approved to play here: the signer must prove the key.
    Prove { ask_each_time: bool },
    /// Not approved: signed out, with an "Ask".
    NeedsYes,
}

/// The gate: an admin needs no approval; anybody else needs "may play here". A household whose
/// records cannot be read has an admin and approves nobody (fail closed).
pub fn verdict(h: &Household, persona: &PublicKey) -> Verdict {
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

/// Which way in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// A pairing that just returned the key. `signer_scoped`: the signer was asked for `perms`.
    Fresh { signer_scoped: bool },
    /// A cached identity confirmed at startup.
    Restore,
}

/// How a sign-in or restore ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Kept: the session and identity written (fresh) or the owner published (restore).
    Committed,
    /// The attempt was cancelled or replaced before it could be kept: nothing kept.
    Stale,
    /// Not approved here: nothing kept, and the "Ask".
    NeedsYes(Request),
    /// Not allowed this way ([`QR_ONLY`], [`ASK_EACH_TIME`]): nothing kept.
    Refused(&'static str),
    /// The signer's answer was not the challenge signed by the claimed key: nothing kept.
    NoProof,
    /// No answer from the signer, or the write failed.
    Failed(JoinAuthError),
}

/// The gate's say for one way in, before or after the proof.
fn gate(store: &mut HouseholdStore, claimed: &PublicKey, way: Way, now: u64) -> Result<bool, Outcome> {
    let v = verdict(store.household(), claimed);
    match v {
        // `false`: no proof needed (no admin here).
        Verdict::Open => Ok(false),
        Verdict::NeedsYes => Err(Outcome::NeedsYes(ask_request(store, claimed, now))),
        Verdict::Prove { ask_each_time } => match way {
            Way::Restore if ask_each_time => Err(Outcome::Refused(ASK_EACH_TIME)),
            Way::Fresh { signer_scoped: false } => Err(Outcome::Refused(QR_ONLY)),
            _ => Ok(true),
        },
    }
}

/// Finish a sign-in (or a restore) for `claimed`: the gate, then the proof, then the gate again
/// (the household may have moved while the signer answered), and only then `commit` (the write
/// that makes it real: `None` when the attempt went stale). On a machine with no admin it is
/// `commit` alone, as before S10.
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
    C: FnOnce() -> Option<Result<(), String>>,
{
    match gate(store, claimed, way, now) {
        Err(refused) => return refused,
        Ok(false) => {}
        Ok(true) => {
            match prove_possession(signer, claimed, now).await {
                Ok(()) => {}
                Err(ProofError::Mismatch) => return Outcome::NoProof,
                Err(ProofError::Signer(e)) => return Outcome::Failed(e),
            }
            if let Err(refused) = gate(store, claimed, way, now) {
                return refused;
            }
        }
    }
    match commit() {
        None => Outcome::Stale,
        Some(Ok(())) => Outcome::Committed,
        Some(Err(e)) => Outcome::Failed(JoinAuthError::Other(e)),
    }
}

// ─── Startup ────────────────────────────────────────────────────────────────

/// What startup does with the cached identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Startup {
    /// No cached identity.
    Guest,
    /// No admin here: publish it now, offline, as before S10.
    Publish(String),
    /// An admin here: stay signed out until the signer answers the challenge for this key.
    Confirm(String),
    /// Not approved here: signed out (the files are cleared), with the "Ask".
    NeedsYes(Request),
    /// Never restored (an "ask each time" admin, or a session the signer never scoped): signed out,
    /// the files cleared.
    NotRestored,
}

/// Decide the cached identity at startup, before anything publishes it as owner or opens its
/// stores. Offline: file reads only.
pub fn startup(store: &mut HouseholdStore, paths: &SignInPaths, now: u64) -> Startup {
    let identity = native_signer::load_identity_from(&paths.identity);
    let Some(hex) = identity.pubkey_hex().map(str::to_string) else {
        return Startup::Guest;
    };
    if !store.household().has_admin() {
        return Startup::Publish(hex);
    }
    let Ok(claimed) = PublicKey::from_hex(&hex) else {
        paths.clear();
        return Startup::NotRestored;
    };
    if paths.session_file() != SessionFile::Scoped {
        // Nothing to confirm with, or a pairing ended at the first claim.
        paths.clear();
        return Startup::NotRestored;
    }
    match gate(store, &claimed, Way::Restore, now) {
        Ok(_) => Startup::Confirm(hex),
        Err(Outcome::NeedsYes(ask)) => {
            paths.clear();
            Startup::NeedsYes(ask)
        }
        Err(_) => {
            paths.clear();
            Startup::NotRestored
        }
    }
}

/// `native_signer::init_identity` on this machine: decide, publish only what may be published now,
/// and start the confirmation for a restore. Returns who is signed in now.
pub fn boot_identity() -> NativeIdentity {
    let mut store = HouseholdStore::open(AdminPaths::for_this_machine());
    match startup(&mut store, &SignInPaths::for_this_machine(), unix_now()) {
        Startup::Publish(hex) => {
            native_signer::set_owner_pubkey(Some(hex.clone()));
            NativeIdentity::SignedIn { pubkey_hex: hex }
        }
        Startup::Confirm(hex) => {
            native_signer::set_owner_pubkey(None);
            crate::native_signin::start_restore(hex);
            NativeIdentity::Guest
        }
        Startup::NeedsYes(ask) => {
            native_signer::set_owner_pubkey(None);
            crate::native_signin::show_needs_approval(ask);
            NativeIdentity::Guest
        }
        Startup::Guest | Startup::NotRestored => {
            native_signer::set_owner_pubkey(None);
            NativeIdentity::Guest
        }
    }
}

// ─── While signed in ────────────────────────────────────────────────────────

/// What the household now says about the persona signed in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Live {
    Keep,
    /// A play session the signer was never asked to scope, on a machine that now has an admin.
    End,
    /// No longer approved here (an admin appeared, or the approval was withdrawn): signed out.
    SignOut(Request),
}

/// Ask the household about `owner`, signed in now.
pub fn live_check(store: &mut HouseholdStore, owner: &PublicKey, paths: &SignInPaths, now: u64) -> Live {
    if !store.household().has_admin() {
        return Live::Keep;
    }
    if paths.session_file() == SessionFile::Unscoped {
        return Live::End;
    }
    let v = verdict(store.household(), owner);
    match v {
        Verdict::NeedsYes => Live::SignOut(ask_request(store, owner, now)),
        Verdict::Open | Verdict::Prove { .. } => Live::Keep,
    }
}

/// What one [`HouseholdWatch::tick`] found.
#[derive(Debug, Default)]
pub struct WatchTick {
    /// The book's approvals changed: the column re-reads it and a hosted world takes it.
    pub book_changed: bool,
    /// The player was signed out, and why.
    pub signed_out: Option<&'static str>,
}

/// Follows the household while the game runs (a claim, an approval, a revoke, a switch, made on
/// the admin page or by another copy of the game): ends a session the gate no longer allows, and
/// says when the book's approvals changed. Owned by `GameState`, ticked from `poll_online`.
#[derive(Default)]
pub struct HouseholdWatch {
    store: Option<HouseholdStore>,
    last: Option<Approvals>,
    next: Option<Instant>,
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
        if let Some(owner) = current_owner() {
            match live_check(store, &owner, &SignInPaths::for_this_machine(), now) {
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
            }
        }
        let approvals = approvals_for(store.household(), current_owner().as_ref());
        if self.last.as_ref() != Some(&approvals) {
            out.book_changed = self.last.is_some();
            self.last = Some(approvals);
        }
        out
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
#[allow(dead_code)] // the admin page (S10a G4) takes it
pub fn take_pending_ask() -> Option<Request> {
    PENDING_ASK.lock().ok().and_then(|mut slot| slot.take())
}

#[cfg(test)]
#[path = "persona_gate_tests.rs"]
mod tests;
