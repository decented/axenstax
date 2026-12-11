//! Native Signet sign-in — the engine-side wiring of the vendored
//! `signet-nip46-client` (Bucket 3, **login half**).
//!
//! This is the native counterpart of the WASM `auth.js` signing path (Spec 13).
//! It owns a generic NIP-46 bunker signer (pair / persist / restore + the
//! `NostrSigner` contract) plus an **offline-first identity** so a native build
//! knows *who you are* with zero network, and only reaches out for *fresh
//! signatures*.
//!
//! ## Binding contract
//! `docs/foundations/2026-06-10-offline-first-login-and-stash-sequencing.md`:
//!   1. **Login is additive, never a gate.** Guest is the default identity.
//!      Nothing in this module is on the single-player critical path; a dead
//!      connection never blocks play.
//!   2. **Identity persists offline; signatures don't.** `load_identity` and
//!      `restore_signer` are synchronous and offline — they only read local
//!      files and re-parse stored material. Pairing and producing a signature
//!      (`pair`, `user_public_key`, `build_join_auth_event`) are the online
//!      operations, allowed to fail gracefully.
//!
//! ## Boundaries (NOT done here — see the goal doc)
//!   - The **live bunker pairing handshake** needs the owner's phone. The
//!     harness is `tools/native-build-spike/src/bin/bunker_pair.rs`. Everything
//!     up to the relay handshake is unit-tested against a local-key signer.
//!   - **Stash** (`stash-rs` upload) is deferred + decoupled — not wired here.
//!
//! NATIVE-ONLY: the whole module is `#[cfg(not(target_arch = "wasm32"))]` at its
//! `mod` declaration in `signet/mod.rs`; it pulls `nostr` / `nostr-relay-pool`,
//! which never touch the wasm32 bundle.

// This module is a deliberate sign-in **API surface** (same posture as the
// forward-compat re-exports in `signet/mod.rs`). Its lifecycle entry points
// (`pair`, `complete_sign_in`, `sign_out`, `restore_signer`, …) are consumed by
// the native sign-in UX + the Phase-4 authenticated-join path — both the
// owner/device boundary this goal stops at — and its lower-level helpers are
// exercised by the unit tests below. The few items nothing calls yet carry
// item-level `allow(dead_code)`.

use std::path::{Path, PathBuf};
use std::sync::RwLock;

use nostr::prelude::*;
use serde::{Deserialize, Serialize};
use signet_nip46_client::{BunkerSession, PersistedSession, SessionOptions, SignScope};

use super::wire::SignetAuthEventWire;
use super::{SignetCredentialWire, AUTH_EVENT_KIND};

// ─── Profile-dir paths ───────────────────────────────────────────────────────
// Same `profile/` tree `wardrobe_store` uses — kept OUT of `worlds/` so it never
// shows as a world card. Single-user on native (no per-player identity), so one
// file each suffices.

/// Persisted NIP-46 session (the throwaway app key + bunker URI — **no persona
/// key**, but the app key is still sensitive, so we lock the file down).
pub fn session_path() -> PathBuf {
    crate::data_dir::profile_dir().join("signet_session.json")
}

/// Locally cached persona identity (just the pubkey) so we know who you are with
/// zero network on every later launch.
pub fn identity_path() -> PathBuf {
    crate::data_dir::profile_dir().join("signet_identity.json")
}

// ─── Identity model ──────────────────────────────────────────────────────────

/// Who the native player is right now. **Guest is the default** and unlocks the
/// whole game with no network; signing in *upgrades* it (cloud save, multiplayer
/// auth, attribution). Never used as a gate.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum NativeIdentity {
    /// No sign-in. The default identity; the entire single-player game is here.
    #[default]
    Guest,
    /// Paired with a bunker at least once. The pubkey is cached locally, so this
    /// is resolvable with zero network on later launches.
    SignedIn { pubkey_hex: String },
}

impl NativeIdentity {
    #[allow(dead_code)] // convenience predicate; only the unit tests call it today
    pub fn is_signed_in(&self) -> bool {
        matches!(self, NativeIdentity::SignedIn { .. })
    }

    /// The persona pubkey (lowercase 64-hex) when signed in; `None` for a guest.
    pub fn pubkey_hex(&self) -> Option<&str> {
        match self {
            NativeIdentity::SignedIn { pubkey_hex } => Some(pubkey_hex),
            NativeIdentity::Guest => None,
        }
    }

    /// User-facing npub (NIP-19 bech32) — never hex ([[feedback_npub_only_display]]).
    /// Real bech32 on native via `nostr` (the engine `npub` module only has the
    /// JS path). Fails closed: `None` if the key doesn't parse or won't
    /// bech32-encode, rather than ever falling back to showing the raw hex.
    pub fn npub(&self) -> Option<String> {
        let hex = self.pubkey_hex()?;
        PublicKey::from_hex(hex).ok().and_then(|pk| pk.to_bech32().ok())
    }
}

/// On-disk shape of the cached identity. Versioned-free (single field) JSON —
/// trivially forward-compatible; an unknown/corrupt file degrades to Guest.
#[derive(Serialize, Deserialize)]
struct CachedIdentity {
    pubkey_hex: String,
}

/// A 64-char lowercase-hex pubkey is the only thing we treat as a real identity;
/// anything else (truncated write, hand-edit) degrades to Guest rather than
/// surfacing a broken persona.
fn is_valid_pubkey_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

// ─── The play pairing's allow list (Tier 3 S10a, decision 1) ────────────────

/// The kinds the player's **play pairing** may sign, and the only ones its QR asks the
/// signer for (`perms`): the join auth event (21236), the player attestation over
/// the runtime key (30420) and, since Tier 3 S14, the maker's name on a Plan file
/// (`plan_name::PLAN_NAME_KIND`, 27425: a statement the player makes as themselves, asked
/// only when they press "Save to file with my name"). It can never sign a household record
/// (`admin::ADMIN_RECORD_KIND`) or any other kind, whatever the signer allows. A pairing made
/// before S14 asked the signer for the first two only: its signer may refuse the third until
/// the player pairs again.
pub fn play_scope() -> SignScope {
    SignScope::kinds([
        AUTH_EVENT_KIND as u16,
        crate::server_identity::attestation::ATTESTATION_KIND,
        crate::plan_name::PLAN_NAME_KIND,
    ])
}

/// Tier 3 S14 — the play pairing's list before S14 (21236 and 30420): a session paired under it
/// still restores, with that list (the vendored client refuses a saved session whose recorded
/// list differs from the one it is restored with), so nobody is signed out by the upgrade. It
/// cannot sign a name on a Plan until the player pairs again.
pub fn play_scope_before_names() -> SignScope {
    SignScope::kinds([AUTH_EVENT_KIND as u16, crate::server_identity::attestation::ATTESTATION_KIND])
}

/// Tier 3 S14 — the play pairing's list to restore `persisted` with: the list before S14 for a
/// session paired under it, else [`play_scope`].
pub fn play_scope_for(persisted: &PersistedSession) -> SignScope {
    let before = play_scope_before_names();
    if persisted.scope.as_ref() == Some(&before) { before } else { play_scope() }
}

// ─── Offline identity load / cache (NO network) ──────────────────────────────

/// Read the cached identity from `path`. **Pure + offline** — a missing or
/// corrupt file yields `Guest`, never an error. This is the headline offline
/// property: who-you-are is known with zero network.
pub fn load_identity_from(path: &Path) -> NativeIdentity {
    match std::fs::read(path) {
        Ok(bytes) => match serde_json::from_slice::<CachedIdentity>(&bytes) {
            Ok(c) if is_valid_pubkey_hex(&c.pubkey_hex) => {
                NativeIdentity::SignedIn { pubkey_hex: c.pubkey_hex }
            }
            // Present but unreadable/invalid: don't surface a broken persona.
            _ => NativeIdentity::Guest,
        },
        // No cache (never signed in) — the normal default.
        Err(_) => NativeIdentity::Guest,
    }
}

/// Cache the resolved persona pubkey so later launches are offline. Best-effort.
pub fn cache_identity_to(path: &Path, pubkey_hex: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("mkdir profile: {e}"))?;
    }
    let json = serde_json::to_vec(&CachedIdentity { pubkey_hex: pubkey_hex.to_string() })
        .map_err(|e| format!("serialise identity: {e}"))?;
    std::fs::write(path, json).map_err(|e| format!("write identity: {e}"))
}

/// Drop the cached identity (sign-out). Missing file is success.
pub fn clear_identity_at(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("remove identity: {e}")),
    }
}

// The cached identity is read only through `persona_gate::startup` (Tier 3 S10a): every "who is
// signed in" surface reads the published owner ([`current_identity`]), never this file.

// ─── Persisted session store (sensitive — restrictive perms) ─────────────────

/// Write the persisted session to `path` with owner-only perms (`0600` on unix).
/// The `app_secret_key` it holds is the NIP-46 *client* identity — not the
/// persona key, but still secret. Never logged.
pub fn save_session_to(path: &Path, persisted: &PersistedSession) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("mkdir profile: {e}"))?;
    }
    let json =
        serde_json::to_vec(persisted).map_err(|e| format!("serialise session: {e}"))?;
    std::fs::write(path, json).map_err(|e| format!("write session: {e}"))?;
    if let Err(e) = restrict_perms(path) {
        // Non-fatal: the file is written; we just couldn't tighten perms.
        log::warn!("could not restrict perms on session file: {e}");
    }
    Ok(())
}

/// Read the persisted session from `path`. `Ok(None)` when there is none.
pub fn load_session_from(path: &Path) -> Result<Option<PersistedSession>, String> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice::<PersistedSession>(&bytes)
            .map(Some)
            .map_err(|e| format!("parse session: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("read session: {e}")),
    }
}

/// The play session as the file holds it (Tier 3 S10a review fix D-R25): the session record with
/// its fields and their meaning unchanged (so an older build reads the file as before), and the key
/// of the persona it was paired for, written in the same file replace. A file written before D-R25
/// has no key. [`session_id`] is the record's alone, so a file rewritten with its key is the same
/// session.
#[derive(Serialize, Deserialize)]
struct OwnedSessionFile {
    #[serde(flatten)]
    session: PersistedSession,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owner_pubkey: Option<String>,
}

/// The play session at `path` and the persona key it records (`None`: a file from before D-R25).
/// `Ok(None)` when there is none; a recorded key that is not a key is unreadable.
pub fn load_owned_session_from(path: &Path) -> Result<Option<(PersistedSession, Option<[u8; 32]>)>, String> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("read session: {e}")),
    };
    let f: OwnedSessionFile = serde_json::from_slice(&bytes).map_err(|e| format!("parse session: {e}"))?;
    let owner = match f.owner_pubkey {
        None => None,
        Some(hex) => Some(PublicKey::from_hex(&hex).map_err(|_| "parse session: owner key".to_string())?.to_bytes()),
    };
    Ok(Some((f.session, owner)))
}

/// Write the play session at `path` with the key of the persona it was paired for (review fix
/// D-R25): one file replace (a temporary file, owner-only, synced, renamed over the old one), so
/// the record and its key are never seen apart.
pub fn save_owned_session_to(path: &Path, persisted: &PersistedSession, owner_hex: &str) -> Result<(), String> {
    use std::io::Write;
    let dir = path.parent().ok_or("session path has no folder")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("mkdir profile: {e}"))?;
    let file = OwnedSessionFile { session: persisted.clone(), owner_pubkey: Some(owner_hex.to_string()) };
    let json = serde_json::to_vec(&file).map_err(|e| format!("serialise session: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    let write = || -> std::io::Result<()> {
        let mut opts = std::fs::OpenOptions::new();
        opts.create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = crate::fsync::open_written(&mut opts, &tmp)?;
        f.write_all(&json)?;
        crate::fsync::sync_written(&f)?;
        drop(f);
        restrict_perms(&tmp)?;
        std::fs::rename(&tmp, path)?;
        crate::fsync::sync_dir(dir)
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("write session: {e}")
    })
}

/// Remove the play session at `path` only if it is still session `id` (review fix D-R25: a newer
/// pairing written since survives). Returns whether it went. Run under the household writers' lock.
pub fn clear_session_if_still(path: &Path, id: &SessionId) -> bool {
    match load_session_from(path) {
        Ok(Some(p)) if session_id(&p) == *id => clear_session_at(path).is_ok(),
        _ => false,
    }
}

/// Remove the persisted session (sign-out). Missing file is success.
pub fn clear_session_at(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("remove session: {e}")),
    }
}

#[cfg(unix)]
fn restrict_perms(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = std::fs::metadata(path)?.permissions();
    perms.set_mode(0o600);
    std::fs::set_permissions(path, perms)
}
#[cfg(not(unix))]
fn restrict_perms(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

// ─── Signer reconstruction (offline, non-blocking) ───────────────────────────

/// Rebuild a signer from the persisted session **without any network**.
/// `BunkerSession::restore` only re-parses the stored app key + bunker URI; the
/// relay handshake is lazy (first signature). Returns `Ok(None)` when there is
/// no saved session (= guest). A later signature may still fail if the bunker is
/// unreachable — that is expected and is never on the local-play path.
///
/// `scope` is the restored session's allow list (required: no restore is unscoped
/// here). A file from before scopes existed restores limited to `scope`, with
/// `signer_scoped() == false`.
pub fn restore_signer_from(
    path: &Path,
    opts: SessionOptions,
    scope: SignScope,
) -> Result<Option<BunkerSession>, String> {
    match load_session_from(path)? {
        Some(persisted) => BunkerSession::restore(persisted, opts, scope)
            .map(Some)
            .map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

// ─── The owner and the session bound to it (Tier 3 S10a G2b-fix, D-G2b-6) ─────
// Process-global so the save path (any thread) can stamp the owning persona. Set by
// `persona_gate` at startup and by a sign-in's commit; cleared on sign-out. The owner is never
// published alone: it carries the session it was confirmed with and how this process got it.

/// A play session's fingerprint: SHA-256 of its whole record (app key, bunker URI, scope). Two
/// pairings never share one, so a session another copy of the game wrote is told apart from the
/// one this copy confirmed.
pub type SessionId = [u8; 32];

/// [`SessionId`] of `p`.
pub fn session_id(p: &PersistedSession) -> SessionId {
    use sha2::{Digest, Sha256};
    let bytes = serde_json::to_vec(p).unwrap_or_default();
    Sha256::digest(bytes).into()
}

/// How this process got its owner (S10a G2b-fix item 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provenance {
    /// A QR pairing made in this process (the signer was asked for `perms`), with no admin here.
    LiveQr,
    /// The signer answered the local challenge for this key (a sign-in or a restore).
    Challenged,
    /// The cached identity published at startup, offline, on a machine with no admin.
    OfflineCache,
    /// A pasted pairing on a machine with no admin.
    Open,
}

impl Provenance {
    /// Whether the signer proved the key in this process: a live QR pairing or a challenge.
    pub fn proven(self) -> bool {
        matches!(self, Provenance::LiveQr | Provenance::Challenged)
    }
}

/// The published owner, the session it was confirmed with (`None`: none was on disk), and how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub owner: String,
    pub session: Option<SessionId>,
    pub provenance: Provenance,
}

impl Binding {
    /// The owner's key bytes (`None` for a cached hex that is not a key: nothing is signed then).
    pub fn owner_bytes(&self) -> Option<[u8; 32]> {
        PublicKey::from_hex(&self.owner).ok().map(|pk| pk.to_bytes())
    }
}

/// The published owner and the sign-in generation (Tier 3 S10a review fix D-R13): the generation
/// moves on every publication (a sign-in, a restore, the same key paired again) and on every
/// sign-out, so whatever was checked under one generation can tell that the seat has changed since,
/// even when the same persona is back.
struct Owner {
    generation: u64,
    binding: Option<Binding>,
}

/// A sign-in publication: the owner and its generation behind one lock (review fix D-R18). The
/// game has one, [`NATIVE_OWNER`]; tests make their own so they never move the game's.
pub struct Publication {
    owner: RwLock<Owner>,
    /// Test hooks run at the entry of [`Publication::commit_if_current`] for one named commit,
    /// before the lock is taken: a stand-in for a sign-in published between a commit's last check
    /// and the commit itself.
    #[cfg(test)]
    before_commit: std::sync::Mutex<Vec<(&'static str, Box<dyn FnOnce() + Send>)>>,
}

/// Why a commit did not happen: the sign-in it was checked under is no longer the one published.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SignInChanged;

impl SignInChanged {
    /// The line the player is shown ([`crate::join_rules::SIGN_IN_CHANGED`]).
    pub fn line(self) -> &'static str {
        crate::join_rules::SIGN_IN_CHANGED
    }
}

#[cfg(debug_assertions)]
thread_local! {
    /// Set while this thread runs a commit under the publication lock. A read or a publication
    /// from inside one could deadlock (a reader queued behind a waiting writer), so debug builds
    /// stop there instead.
    static IN_COMMIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn not_in_commit() {
    #[cfg(debug_assertions)]
    assert!(
        !IN_COMMIT.with(std::cell::Cell::get),
        "the sign-in publication was read or written from inside a commit that holds it"
    );
}

impl Publication {
    pub const fn new() -> Publication {
        Publication {
            owner: RwLock::new(Owner { generation: 0, binding: None }),
            #[cfg(test)]
            before_commit: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// The sign-in generation now (`u64::MAX` if the lock is poisoned: matches nothing checked).
    pub fn generation(&self) -> u64 {
        not_in_commit();
        self.owner.read().map(|g| g.generation).unwrap_or(u64::MAX)
    }

    /// The sign-in generation and the published owner, read together.
    pub fn binding_at(&self) -> (u64, Option<Binding>) {
        not_in_commit();
        self.owner.read().map(|g| (g.generation, g.binding.clone())).unwrap_or((u64::MAX, None))
    }

    /// The seat signed in now (`None`: signed out, or a cached hex that is not a key).
    pub fn seat_now(&self) -> Option<Seat> {
        let (generation, b) = self.binding_at();
        b.and_then(|b| b.owner_bytes()).map(|owner| Seat { owner, generation })
    }

    /// Publish `b` as the owner. The generation moves on.
    pub fn publish(&self, b: Binding) {
        not_in_commit();
        if let Ok(mut g) = self.owner.write() {
            g.generation = g.generation.wrapping_add(1);
            g.binding = Some(b);
        }
    }

    /// Clear the owner. The generation moves on if somebody was signed in.
    pub fn clear(&self) {
        not_in_commit();
        if let Ok(mut g) = self.owner.write()
            && g.binding.take().is_some()
        {
            g.generation = g.generation.wrapping_add(1);
        }
    }

    /// Review fix D-R18: run `commit` only if the sign-in generation is still `expected`, holding
    /// the publication lock while it runs, so no sign-in, sign-out or re-pairing is published
    /// between the comparison and the commit. `commit` is handed the owner as checked (the
    /// binding published under `expected`).
    ///
    /// `commit` must be cheap (an enqueue, a file replace) and must not read or publish the
    /// sign-in, or take the household lock (Save As takes that one first, then this). `what`
    /// names the commit in the log and for test hooks.
    pub fn commit_if_current<T>(
        &self,
        what: &'static str,
        expected: u64,
        commit: impl FnOnce(Option<&Binding>) -> T,
    ) -> Result<T, SignInChanged> {
        #[cfg(test)]
        self.test_point(what);
        not_in_commit();
        let Ok(g) = self.owner.read() else { return Err(SignInChanged) };
        if g.generation != expected {
            log::info!("[signin] {what}: not done, the sign-in changed since it was checked");
            return Err(SignInChanged);
        }
        #[cfg(debug_assertions)]
        IN_COMMIT.with(|c| c.set(true));
        // Cleared on the way out whatever `commit` does (a panic too).
        struct Out;
        impl Drop for Out {
            fn drop(&mut self) {
                #[cfg(debug_assertions)]
                IN_COMMIT.with(|c| c.set(false));
            }
        }
        let _out = Out;
        Ok(commit(g.binding.as_ref()))
    }

    /// Run `hook` at the entry of the next commit named `what` (before its lock is taken).
    #[cfg(test)]
    pub fn before_commit_for_test(&self, what: &'static str, hook: impl FnOnce() + Send + 'static) {
        self.before_commit.lock().unwrap().push((what, Box::new(hook)));
    }

    /// Run the hooks named `what` (a commit's entry, or another point a test names).
    #[cfg(test)]
    pub fn test_point(&self, what: &'static str) {
        let due: Vec<_> = {
            let mut hooks = self.before_commit.lock().unwrap();
            let (due, kept) = std::mem::take(&mut *hooks).into_iter().partition(|(w, _)| *w == what);
            *hooks = kept;
            due
        };
        for (_, hook) in due {
            hook();
        }
    }
}

impl Default for Publication {
    fn default() -> Self {
        Publication::new()
    }
}

/// The game's sign-in publication.
pub static NATIVE_OWNER: Publication = Publication::new();

/// The signed-in persona pubkey (hex), or `None` for a guest. Pure read.
pub fn current_owner_pubkey() -> Option<String> {
    binding().map(|b| b.owner)
}

/// The published owner with its session and provenance.
pub fn binding() -> Option<Binding> {
    binding_at().1
}

/// The sign-in generation now. Read it before asking a gate: a seat that changes after the read is
/// then seen as a change at the next check (it fails closed).
pub fn generation() -> u64 {
    NATIVE_OWNER.generation()
}

/// The sign-in generation and the published owner, read together.
pub fn binding_at() -> (u64, Option<Binding>) {
    NATIVE_OWNER.binding_at()
}

/// [`Publication::commit_if_current`] on the game's publication.
pub fn commit_if_current<T>(
    what: &'static str,
    expected: u64,
    commit: impl FnOnce(Option<&Binding>) -> T,
) -> Result<T, SignInChanged> {
    NATIVE_OWNER.commit_if_current(what, expected, commit)
}

/// A sign-in as something was checked under: the publication and its generation then (review fix
/// D-R18). What carries one commits through it, so a test can hand it a publication of its own.
#[derive(Clone, Copy)]
pub struct Checked {
    publication: &'static Publication,
    generation: u64,
}

impl Checked {
    /// Checked under `generation` of the game's publication.
    pub fn at(generation: u64) -> Checked {
        Checked { publication: &NATIVE_OWNER, generation }
    }

    /// Checked under `generation` of `publication` (tests).
    #[cfg(test)]
    pub fn on(publication: &'static Publication, generation: u64) -> Checked {
        Checked { publication, generation }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// [`Publication::commit_if_current`] for this check.
    pub fn commit<T>(&self, what: &'static str, commit: impl FnOnce(Option<&Binding>) -> T) -> Result<T, SignInChanged> {
        self.publication.commit_if_current(what, self.generation, commit)
    }
}

/// A signed-in seat as checked: the owner's key and the sign-in generation it was published under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seat {
    pub owner: [u8; 32],
    pub generation: u64,
}

/// Publish `b` as the owner (a sign-in's commit, or startup's publication). The generation moves on.
pub fn publish_owner(b: Binding) {
    NATIVE_OWNER.publish(b)
}

/// Clear the owner (signed out in this process; the files are not touched here). The generation
/// moves on if somebody was signed in.
pub fn clear_owner() {
    NATIVE_OWNER.clear()
}

/// Publish `owner` bound to whatever session is at [`session_path`] now (GPU harness tests that
/// write their own sign-in files).
#[cfg(test)]
pub fn bind_owner_for_test(owner: &str) {
    let session = load_session_from(&session_path()).ok().flatten().map(|p| session_id(&p));
    publish_owner(Binding { owner: owner.to_string(), session, provenance: Provenance::Challenged });
}

/// A signer for the published owner: the confirmed session, restored, and the key it must sign as.
pub struct OwnerSigner {
    pub session: BunkerSession,
    pub owner: [u8; 32],
    /// The sign-in generation the owner was read under (D-R13).
    pub generation: u64,
    /// The session restored (its [`session_id`]).
    pub id: SessionId,
    /// Review fix D-R25: the session file records the owner's key, written with the session when
    /// the signer returned it. `false` for a file from before D-R25: the signer's key is known only
    /// once it has signed something ([`settle_signer_here`]).
    pub confirmed: bool,
}

impl OwnerSigner {
    /// The seat this signer signs for.
    pub fn seat(&self) -> Seat {
        Seat { owner: self.owner, generation: self.generation }
    }
}

/// What [`restore_bound_from`] found.
pub enum Bound {
    /// Nobody is published, or no session is on disk: nobody to sign as.
    Nobody,
    /// The session on disk is not the one the owner was confirmed with (another copy of the game
    /// paired someone, or re-paired): it is never used by this copy.
    Mismatch,
    /// Review fix D-R25: the session is the bound one, but its file records another persona's key:
    /// it is never used for this owner.
    WrongOwner(SessionId),
    Signer(Box<OwnerSigner>),
}

/// Restore the session at `path` only if it is the one `bound` was confirmed with (one read: the
/// record judged is the record restored).
#[cfg(test)]
pub fn restore_bound_from(path: &Path, bound: Option<&Binding>, scope: SignScope) -> Result<Bound, String> {
    restore_bound_at(path, 0, bound, scope)
}

/// [`restore_bound_from`] for an owner read under sign-in `generation`, which the signer carries.
fn restore_bound_at(path: &Path, generation: u64, bound: Option<&Binding>, scope: SignScope) -> Result<Bound, String> {
    let Some(b) = bound else { return Ok(Bound::Nobody) };
    let Some(owner) = b.owner_bytes() else { return Ok(Bound::Nobody) };
    let Some((persisted, recorded)) = load_owned_session_from(path)? else { return Ok(Bound::Nobody) };
    let id = session_id(&persisted);
    if b.session != Some(id) {
        return Ok(Bound::Mismatch);
    }
    if recorded.is_some_and(|k| k != owner) {
        return Ok(Bound::WrongOwner(id));
    }
    let confirmed = recorded.is_some();
    // Tier 3 S14: a play session paired before names could travel restores with its own list.
    let scope = if scope == play_scope() { play_scope_for(&persisted) } else { scope };
    BunkerSession::restore(persisted, SessionOptions::default(), scope)
        .map(|session| Bound::Signer(Box::new(OwnerSigner { session, owner, generation, id, confirmed })))
        .map_err(|e| e.to_string())
}

/// The signer for the player signed in now. While no persona is published as owner (signed out,
/// or a restore the signer has not yet confirmed: Tier 3 S10 decision 3) there is nobody to sign
/// as, whatever files are on disk; a session on disk other than the one the owner was confirmed
/// with signs this copy out (in memory: the files are the other pairing's) and is not used.
pub fn restore_signer() -> Result<Option<OwnerSigner>, String> {
    let (generation, bound) = binding_at();
    match restore_bound_at(&session_path(), generation, bound.as_ref(), play_scope())? {
        Bound::Nobody => Ok(None),
        Bound::Mismatch => {
            log::warn!("[signin] the play session on disk is not the one this game confirmed; signed out here");
            crate::native_signin::sign_out_here();
            Ok(None)
        }
        Bound::WrongOwner(id) => {
            log::warn!("[signin] the play session on disk was paired for another persona; cleared and signed out");
            settle_signer_here(id, None, false);
            Ok(None)
        }
        Bound::Signer(s) => Ok(Some(*s)),
    }
}

/// Review fix D-R25: what the first signature of a restored session showed about its signer's key,
/// acted on for this machine's session file. `matched` (signed as the owner): a file from before
/// D-R25 (`owner_hex` given) is rewritten with the owner's key. Not matched: the session is cleared
/// and this copy signed out (if the owner is still bound to it). The file is touched only while it
/// is still session `id`, under the household writers' lock. Never call it from inside a commit (the lock order is household, then sign-in).
pub fn settle_signer_here(id: SessionId, owner_hex: Option<&str>, matched: bool) {
    settle_signer_at(&session_path(), &crate::admin::AdminPaths::for_this_machine(), id, owner_hex, matched);
    // Signed out only while the owner is still bound to that session: a sign-in published since
    // (while the phone was asked) is not undone.
    if !matched && binding().is_some_and(|b| b.session == Some(id)) {
        crate::native_signin::sign_out_here();
    }
}

/// [`settle_signer_here`]'s file half, for the session at `path` and the household at `admin`.
pub fn settle_signer_at(path: &Path, admin: &crate::admin::AdminPaths, id: SessionId, owner_hex: Option<&str>, matched: bool) {
    let act = || {
        if !matched {
            clear_session_if_still(path, &id);
            return;
        }
        let Some(owner_hex) = owner_hex else { return };
        if let Ok(Some((p, None))) = load_owned_session_from(path)
            && session_id(&p) == id
            && let Err(e) = save_owned_session_to(path, &p, owner_hex)
        {
            log::warn!("[signin] could not record the persona key in the play session: {e}");
        }
    };
    let mut store = crate::admin::HouseholdStore::open(admin.clone());
    if store.under_writers_lock(|_| act()).is_err() && !matched {
        // No lock: still clear, compared on the session as above.
        act();
    }
}

/// What a join signer does once its signature shows the signer's key ([`settle_signer_here`] for
/// the game's; tests record it).
pub type SignerSettle = Box<dyn FnOnce(bool) + Send>;

/// Whether the sign-in files at `identity` and `session` are exactly what `b` was confirmed with:
/// the cached identity names the owner and the session on disk is the bound one.
pub fn files_hold(b: &Binding, identity: &Path, session: &Path) -> bool {
    load_identity_from(identity).pubkey_hex() == Some(b.owner.as_str())
        && matches!(load_session_from(session), Ok(Some(p)) if b.session == Some(session_id(&p)))
}

/// Check a signed join before it leaves: signed by the seat's owner, and that seat (the owner and
/// the sign-in generation it was checked under) still the one signed in (`now`). Anything else is
/// refused, so a game never joins as another persona, nor as the same persona after a sign-out and
/// a new pairing (D-R13).
///
/// Review fixes D-R25 and D-R26: both refusals say [`crate::join_rules::SIGN_IN_CHANGED`] (the
/// session signed as somebody else, or the seat moved on).
pub fn check_join_signer(wire: &SignetAuthEventWire, seat: &Seat, now: Option<Seat>) -> Result<(), JoinSignerRefused> {
    if wire.pubkey != seat.owner {
        return Err(JoinSignerRefused::WrongSigner);
    }
    if now != Some(*seat) {
        return Err(JoinSignerRefused::SeatMoved);
    }
    Ok(())
}

/// Why [`check_join_signer`] refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinSignerRefused {
    /// The session signed as another key than the seat's owner (D-R25: its session is cleared).
    WrongSigner,
    /// The seat's sign-in is no longer the one published.
    SeatMoved,
}

impl JoinSignerRefused {
    pub fn line(self) -> &'static str {
        crate::join_rules::SIGN_IN_CHANGED
    }
}

/// The join signer: `signer` signs the server's challenge on a worker thread (its own
/// current-thread runtime), and the result goes out only if [`check_join_signer`] passes against
/// `seat` and what `publication` says then.
///
/// Review fix (native_signer.rs:411): the owner can change after the worker has checked and
/// before `RemoteClient` sends what it signed, so the result carries the send itself
/// ([`crate::remote_client::SignedJoin::send_check`]): review fix D-R18 runs it under the
/// publication lock, only while the seat's sign-in is still the one published.
///
/// Review fix D-R25: `settle` (if any) is told on the worker whether the signature was the seat
/// owner's, before anything is sent: a session that signed as somebody else is cleared there.
pub fn join_sign_driver<S>(
    signer: S,
    seat: Seat,
    publication: &'static Publication,
    settle: Option<SignerSettle>,
) -> crate::remote_client::SignDriverFn
where
    S: NostrSigner + Send + 'static,
{
    Box::new(move |nonce_hex: String, origin: String| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let res = (|| -> Result<crate::remote_client::SignedJoin, String> {
                let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
                let wire = rt.block_on(build_join_auth_event(&signer, &nonce_hex, &origin)).map_err(|e| e.to_string())?;
                let checked = check_join_signer(&wire, &seat, publication.seat_now());
                if checked != Err(JoinSignerRefused::SeatMoved)
                    && let Some(settle) = settle
                {
                    settle(checked.is_ok());
                }
                checked.map_err(|why| {
                    log::warn!("[signin] join not sent: {why:?}");
                    why.line().to_string()
                })?;
                let signed_by = wire.pubkey;
                let send_check: crate::remote_client::SendCheck = Box::new(move |send: &mut dyn FnMut()| {
                    if signed_by != seat.owner {
                        return Err(JoinSignerRefused::WrongSigner.line().to_string());
                    }
                    // The generation names the seat: one published under it is this seat's owner.
                    // Review fix D-R26: a refusal here is the sign-in line.
                    publication.commit_if_current("signed join", seat.generation, |_| send()).map_err(|c| c.line().to_string())
                });
                Ok(crate::remote_client::SignedJoin { auth_event: wire, credential: None, send_check: Some(send_check) })
            })();
            let _ = tx.send(res);
        });
        rx
    })
}

/// A publication of its own for a test, never the game's (leaked: a driver keeps it).
#[cfg(test)]
pub fn publication_for_test() -> &'static Publication {
    Box::leak(Box::new(Publication::new()))
}

/// The persona published as owner now (signed in and, on a machine with an admin, confirmed).
/// What every "am I signed in?" surface reads, rather than the cached file.
pub fn current_identity() -> NativeIdentity {
    match crate::save::current_owner_pubkey() {
        Some(pubkey_hex) => NativeIdentity::SignedIn { pubkey_hex },
        None => NativeIdentity::Guest,
    }
}

/// One-time startup hook: load the cached identity (offline) and publish the
/// owner pubkey for Seam B. Returns the identity for the menu to display.
/// **Non-blocking, offline-tolerant** — pure file reads, no network.
///
/// Tier 3 S10a (decision 3): on a machine with an admin the cached identity is
/// not published until the household approves it and its signer has answered
/// the local challenge ([`crate::persona_gate::startup`]); an "ask each time"
/// admin and a session the signer never scoped are not restored at all. With no
/// admin, as before.
pub fn init_identity() -> NativeIdentity {
    crate::persona_gate::boot_identity()
}

// ─── Sign-in (online — pairing handshake is the owner/device boundary) ───────

/// Begin a sign-in: parse the `bunker://` URI and construct the session
/// (offline). The first signing/`user_public_key` call performs the live relay
/// handshake + the phone approval — the owner/device boundary.
pub fn pair(uri: &str) -> Result<BunkerSession, JoinAuthError> {
    BunkerSession::pair(uri, SessionOptions::default(), play_scope())
        .map_err(|e| JoinAuthError::Other(e.to_string()))
}

/// Finish a sign-in: persist the session for silent reconnection, cache the
/// persona identity for offline launches, and publish the owner for Seam B, bound to
/// that session with `provenance`.
///
/// The two **online** steps the caller runs first are `session.persist().await`
/// (→ `PersistedSession`) and `session.user_public_key().await` (→ `pubkey_hex`);
/// everything here is synchronous + offline + unit-testable. Returns the new
/// signed-in identity.
pub fn complete_sign_in(
    persisted: &PersistedSession,
    pubkey_hex: &str,
    provenance: Provenance,
) -> Result<NativeIdentity, String> {
    complete_sign_in_at(&session_path(), &identity_path(), persisted, pubkey_hex, provenance, publish_owner)
}

/// [`complete_sign_in`] with its files at `session` and `identity`, publishing through `publish`.
pub fn complete_sign_in_at(
    session: &Path,
    identity: &Path,
    persisted: &PersistedSession,
    pubkey_hex: &str,
    provenance: Provenance,
    publish: impl FnOnce(Binding),
) -> Result<NativeIdentity, String> {
    // Review fix D-R25: the session records whose it is in the same file replace, so a sign-in
    // interrupted before the identity is cached is never taken for the persona cached before.
    save_owned_session_to(session, persisted, pubkey_hex)?;
    cache_identity_to(identity, pubkey_hex)?;
    publish(Binding { owner: pubkey_hex.to_string(), session: Some(session_id(persisted)), provenance });
    Ok(NativeIdentity::SignedIn { pubkey_hex: pubkey_hex.to_string() })
}

// ─── Join auth-event builder (Spec 1 client side) ────────────────────────────

/// Typed sign-in/signing failure, surfaced to the join UI as a state rather than
/// a raw string. NIP-46 transports report failures as messages, so timeout vs
/// denied is classified heuristically (best-effort) from the error text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JoinAuthError {
    /// No paired session — the player is a guest. The join UI offers guest-join
    /// or a sign-in prompt; this is **not** an error shown as a failure.
    #[allow(dead_code)] // the guest-join variant Phase 4's join UI will return; Display covers it, nothing constructs it yet
    NotPaired,
    /// The bunker didn't answer in time (offline, locked, or slow approval).
    Timeout,
    /// The bunker (or the human at the phone) declined the signing request.
    Denied,
    /// Anything else (URI/key/transport). Carries a short message for logs.
    Other(String),
}

impl std::fmt::Display for JoinAuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JoinAuthError::NotPaired => write!(f, "not signed in"),
            JoinAuthError::Timeout => write!(f, "signer timed out (bunker offline or locked)"),
            JoinAuthError::Denied => write!(f, "signing request was declined"),
            JoinAuthError::Other(m) => write!(f, "signer error: {m}"),
        }
    }
}

/// Map the vendored crate's `Error` into a typed [`JoinAuthError`] for the UI.
/// Transport/approval failures (`Connect`/`Signer`) are classified heuristically
/// into Timeout/Denied; structural failures (`Uri`/`Key`) are `Other`.
pub fn map_signer_error(e: &signet_nip46_client::Error) -> JoinAuthError {
    use signet_nip46_client::Error;
    match e {
        Error::Uri(m) | Error::Key(m) | Error::Scope(m) => JoinAuthError::Other(m.clone()),
        Error::Connect(m) | Error::Signer(m) => classify_signer_error(m),
    }
}

/// Classify a signer error string into a typed state. Heuristic — NIP-46 errors
/// arrive as messages, so this matches on common substrings.
pub(crate) fn classify_signer_error(msg: &str) -> JoinAuthError {
    let m = msg.to_ascii_lowercase();
    if m.contains("timeout") || m.contains("timed out") || m.contains("deadline") {
        JoinAuthError::Timeout
    } else if m.contains("denied")
        || m.contains("rejected")
        || m.contains("declined")
        || m.contains("refused")
    {
        JoinAuthError::Denied
    } else {
        JoinAuthError::Other(msg.to_string())
    }
}

/// Build a server-verifiable kind-21236 Signet auth event over the server's
/// challenge nonce, signed by `signer`, and convert it to the wire form that
/// travels inside `JoinRequestPacket`.
///
/// Generic over any `NostrSigner` so it is unit-testable with a local `Keys`
/// signer; in production the caller passes a `BunkerSession`. Producing the
/// signature is the **online** step — for a bunker it round-trips to the phone.
///
/// The output is built to pass the engine's own `verify::verify_auth_event`
/// (same NIP-01 canonical id + BIP-340 verify the server runs) — proven by the
/// `builds_a_server_verifiable_auth_event` test below, entirely offline with a
/// local key.
pub async fn build_join_auth_event<S: NostrSigner>(
    signer: &S,
    challenge_hex: &str,
    origin: &str,
) -> Result<SignetAuthEventWire, JoinAuthError> {
    // Exactly the two tags the verifier requires, content empty per spec.
    let tags = [
        Tag::parse(["challenge", challenge_hex])
            .map_err(|e| JoinAuthError::Other(format!("challenge tag: {e}")))?,
        Tag::parse(["origin", origin])
            .map_err(|e| JoinAuthError::Other(format!("origin tag: {e}")))?,
    ];
    let event = EventBuilder::new(Kind::Custom(AUTH_EVENT_KIND as u16), "")
        .tags(tags)
        .sign(signer)
        .await
        .map_err(|e| classify_signer_error(&e.to_string()))?;
    Ok(event_to_auth_wire(&event))
}

/// Map a signed `nostr::Event` into the engine's `SignetAuthEventWire`. The
/// `from_np` flag is always `false` — a native persona key is not a Natural
/// Person keypair (the server rejects `from_np == true`).
fn event_to_auth_wire(event: &Event) -> SignetAuthEventWire {
    SignetAuthEventWire {
        pubkey: event.pubkey.to_bytes(),
        created_at: event.created_at.as_secs() as u32,
        kind: event.kind.as_u16() as u32,
        tags: event.tags.iter().map(|t| t.as_slice().to_vec()).collect(),
        content: event.content.clone(),
        id: event.id.to_bytes(),
        sig: event.sig.serialize().to_vec(),
        from_np: false,
    }
}

/// The signed auth material a `RemoteClient` attaches to its join: the auth event
/// plus an optional handle credential, both already in wire form. Cross-platform
/// (carries only wire DTOs) so `remote_client` stays target-agnostic.
#[derive(Clone, Debug)]
pub struct JoinAuth {
    pub auth_event: SignetAuthEventWire,
    pub credential: Option<SignetCredentialWire>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signet::{verify_auth_event, SignetAuthEvent, VerifyResult};

    fn temp_path(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("axe_signer_{}_{}", tag, std::process::id()))
    }

    // ── Offline identity ────────────────────────────────────────────────────

    #[test]
    fn no_cache_is_guest() {
        let p = temp_path("noident").join("signet_identity.json");
        let _ = std::fs::remove_file(&p);
        assert_eq!(load_identity_from(&p), NativeIdentity::Guest);
    }

    #[test]
    fn cached_pubkey_is_signed_in_offline() {
        // Write a cache, then read it back with ZERO network — the offline
        // "who am I" path. (Decision 2 of the contract.)
        let dir = temp_path("ident");
        let p = dir.join("signet_identity.json");
        let pk = "1".repeat(64);
        cache_identity_to(&p, &pk).unwrap();
        let id = load_identity_from(&p);
        assert_eq!(id, NativeIdentity::SignedIn { pubkey_hex: pk.clone() });
        assert!(id.is_signed_in());
        assert_eq!(id.pubkey_hex(), Some(pk.as_str()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_cache_degrades_to_guest() {
        let dir = temp_path("corrupt");
        let p = dir.join("signet_identity.json");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&p, b"not json").unwrap();
        assert_eq!(load_identity_from(&p), NativeIdentity::Guest);
        // Valid JSON but a bad (short) pubkey also degrades, never surfaces.
        std::fs::write(&p, br#"{"pubkey_hex":"abc"}"#).unwrap();
        assert_eq!(load_identity_from(&p), NativeIdentity::Guest);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn npub_renders_bech32_on_native() {
        // Real persona pubkey → npub1… (proves native bech32 via nostr).
        let keys = Keys::generate();
        let hex = keys.public_key().to_hex();
        let id = NativeIdentity::SignedIn { pubkey_hex: hex };
        let npub = id.npub().unwrap();
        assert!(npub.starts_with("npub1"), "expected bech32 npub, got {npub}");
    }

    #[test]
    fn npub_fails_closed_never_falls_back_to_hex() {
        // `nostr::PublicKey` (pinned `=0.44.3`) does zero curve validation:
        // `from_hex` only fails on malformed hex text (wrong length / non-hex
        // chars), and `PublicKey::to_bech32` has `type Err = Infallible` — any
        // 32 raw bytes always encodes. So there is no "valid hex, invalid
        // curve point" case to construct; the one real failure mode is a
        // `pubkey_hex` that isn't well-formed hex at all. That's reachable in
        // production: `native_signin.rs` and `menu.rs` build
        // `NativeIdentity::SignedIn { pubkey_hex }` directly from a live
        // sign-in/pairing result, bypassing the `is_valid_pubkey_hex` gate
        // that protects only the on-disk cache load path.
        //
        // Before the fix, `npub()` fell back to returning this malformed
        // string verbatim on parse failure; the "npub…, never hex" rule
        // (feedback_npub_only_display) requires it instead degrade to `None`
        // (shown by friends_ui as the not-signed-in / guest state) — it must
        // never surface a raw, unvalidated string as if it were the npub.
        let bad_hex = "not-a-hex-string-at-all".to_string();
        assert!(
            !is_valid_pubkey_hex(&bad_hex),
            "fixture must be something the cache-load gate would already reject, \
             proving this failure mode is only reachable via the direct-construction paths"
        );
        assert!(
            PublicKey::from_hex(&bad_hex).is_err(),
            "fixture must actually fail hex parsing, or this test proves nothing"
        );
        let id = NativeIdentity::SignedIn { pubkey_hex: bad_hex };
        assert_eq!(
            id.npub(),
            None,
            "an unparsable pubkey must fail closed to None, never fall back to the raw string"
        );
    }

    // ── Session store ─────────────────────────────────────────────────────────

    #[test]
    fn session_round_trips_and_no_session_is_none() {
        let dir = temp_path("sess");
        let p = dir.join("signet_session.json");
        let _ = std::fs::remove_file(&p);
        // No file → Ok(None) (= guest), never an error.
        assert!(load_session_from(&p).unwrap().is_none());

        let persisted = PersistedSession {
            app_secret_key: "a".repeat(64),
            bunker_uri: "bunker://79dff8f82963424e0bb02708a22e44b4980893e3a4be0fa3cb60a43b946764e3?relay=wss://relay.trotters.cc".to_string(),
            scope: None,
        };
        save_session_to(&p, &persisted).unwrap();
        let back = load_session_from(&p).unwrap().unwrap();
        assert_eq!(back.app_secret_key, persisted.app_secret_key);
        assert_eq!(back.bunker_uri, persisted.bunker_uri);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn a_play_session() -> PersistedSession {
        PersistedSession {
            app_secret_key: Keys::generate().secret_key().to_secret_hex(),
            bunker_uri: format!("bunker://{}?relay=wss%3A%2F%2Frelay.example", Keys::generate().public_key().to_hex()),
            scope: Some(play_scope()),
        }
    }

    /// Review fix D-R25 (a): the session file records its persona's key beside the session, which
    /// keeps its fields and their meaning: an older build reads the new file as a bare session, a
    /// file from before reads with no key, and the session's fingerprint does not change.
    #[test]
    fn a_session_file_records_its_persona_and_older_files_still_read() {
        let dir = temp_path("owned");
        let (new, old) = (dir.join("new.json"), dir.join("old.json"));
        let session = a_play_session();
        let me = Keys::generate().public_key();
        save_owned_session_to(&new, &session, &me.to_hex()).unwrap();
        save_session_to(&old, &session).unwrap();
        let bare: PersistedSession = serde_json::from_slice(&std::fs::read(&new).unwrap()).expect("an older build reads it");
        assert_eq!(session_id(&bare), session_id(&session));
        let (back, owner) = load_owned_session_from(&new).unwrap().unwrap();
        assert_eq!((session_id(&back), owner), (session_id(&session), Some(me.to_bytes())));
        let (back, owner) = load_owned_session_from(&old).unwrap().unwrap();
        assert_eq!((session_id(&back), owner), (session_id(&session), None), "a file from before: no key");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&new).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Review fix D-R25 (c): a session the owner's signature confirmed rewrites a file from before
    /// with the owner's key (the same session, so still bound); one that signed as somebody else is
    /// cleared. Neither touches a newer pairing written since.
    #[test]
    fn a_signature_settles_a_legacy_session() {
        let dir = temp_path("settle");
        std::fs::create_dir_all(&dir).unwrap();
        let (path, admin) = (dir.join("signet_session.json"), crate::admin::AdminPaths::in_profile(&dir, None));
        let me = Keys::generate().public_key();
        let session = a_play_session();
        let id = session_id(&session);
        save_session_to(&path, &session).unwrap();
        settle_signer_at(&path, &admin, id, Some(&me.to_hex()), true);
        let (back, owner) = load_owned_session_from(&path).unwrap().unwrap();
        assert_eq!((session_id(&back), owner), (id, Some(me.to_bytes())), "rewritten with the owner's key");

        // A newer pairing written since is not touched, either way.
        let newer = a_play_session();
        save_session_to(&path, &newer).unwrap();
        settle_signer_at(&path, &admin, id, Some(&me.to_hex()), true);
        settle_signer_at(&path, &admin, id, None, false);
        let (back, owner) = load_owned_session_from(&path).unwrap().unwrap();
        assert_eq!((session_id(&back), owner), (session_id(&newer), None), "the newer pairing survives");

        // Signed as somebody else: cleared.
        settle_signer_at(&path, &admin, session_id(&newer), None, false);
        assert!(!path.exists(), "the session that signed as somebody else is cleared");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Review fix D-R25: a session file that records another persona's key is never restored for
    /// this owner, even when it is the session the owner was bound to; one recording the owner is
    /// confirmed; one from before restores unconfirmed.
    #[test]
    fn a_session_recording_another_persona_is_not_restored() {
        let dir = temp_path("wrong-owner");
        let path = dir.join("signet_session.json");
        let (me, them) = (Keys::generate().public_key(), Keys::generate().public_key());
        let session = a_play_session();
        let bound = Binding { owner: me.to_hex(), session: Some(session_id(&session)), provenance: Provenance::OfflineCache };
        save_owned_session_to(&path, &session, &them.to_hex()).unwrap();
        assert!(matches!(restore_bound_from(&path, Some(&bound), play_scope()), Ok(Bound::WrongOwner(_))));
        save_owned_session_to(&path, &session, &me.to_hex()).unwrap();
        assert!(matches!(restore_bound_from(&path, Some(&bound), play_scope()), Ok(Bound::Signer(s)) if s.confirmed));
        save_session_to(&path, &session).unwrap();
        assert!(matches!(restore_bound_from(&path, Some(&bound), play_scope()), Ok(Bound::Signer(s)) if !s.confirmed));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Tier 3 S14 — a play session paired before names could travel (its file records 21236 and 30420
    /// only) still restores for its owner, keeping that list: nobody is signed out by the upgrade, and it
    /// cannot sign a Plan's name (27425) until the player pairs again. A new pairing may.
    #[test]
    fn a_play_session_paired_before_names_still_restores_without_the_name_kind() {
        let dir = temp_path("before-names");
        let path = dir.join("signet_session.json");
        let me = Keys::generate().public_key();
        let session = PersistedSession { scope: Some(play_scope_before_names()), ..a_play_session() };
        let bound = Binding { owner: me.to_hex(), session: Some(session_id(&session)), provenance: Provenance::OfflineCache };
        save_owned_session_to(&path, &session, &me.to_hex()).unwrap();
        match restore_bound_from(&path, Some(&bound), play_scope()) {
            Ok(Bound::Signer(s)) => {
                assert!(!s.session.may_sign(nostr::Kind::Custom(crate::plan_name::PLAN_NAME_KIND)));
                assert!(s.session.may_sign(nostr::Kind::Custom(AUTH_EVENT_KIND as u16)));
            }
            _ => panic!("a session from before names restores"),
        }
        let fresh = a_play_session();
        let bound = Binding { owner: me.to_hex(), session: Some(session_id(&fresh)), provenance: Provenance::OfflineCache };
        save_owned_session_to(&path, &fresh, &me.to_hex()).unwrap();
        match restore_bound_from(&path, Some(&bound), play_scope()) {
            Ok(Bound::Signer(s)) => assert!(s.session.may_sign(nostr::Kind::Custom(crate::plan_name::PLAN_NAME_KIND))),
            _ => panic!("a new session restores"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(unix)]
    fn session_file_is_locked_down() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_path("perms");
        let p = dir.join("signet_session.json");
        save_session_to(
            &p,
            &PersistedSession {
                app_secret_key: "b".repeat(64),
                bunker_uri: "bunker://79dff8f82963424e0bb02708a22e44b4980893e3a4be0fa3cb60a43b946764e3?relay=wss://relay.trotters.cc".to_string(),
                scope: None,
            },
        )
        .unwrap();
        let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "session file must be owner-only");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_signer_offline_with_no_session_is_none() {
        // The startup path: no session on disk → no signer, no network, no error.
        let dir = temp_path("restore_none");
        let p = dir.join("signet_session.json");
        let _ = std::fs::remove_file(&p);
        assert!(restore_signer_from(&p, SessionOptions::default(), play_scope()).unwrap().is_none());
    }

    #[test]
    fn restore_signer_offline_reconstructs_from_persisted() {
        // A persisted session reconstructs a signer with NO network (the relay
        // handshake is lazy). This is the offline-relaunch property.
        let dir = temp_path("restore_some");
        let p = dir.join("signet_session.json");
        let app = Keys::generate();
        save_session_to(
            &p,
            &PersistedSession {
                app_secret_key: app.secret_key().to_secret_hex(),
                bunker_uri: "bunker://79dff8f82963424e0bb02708a22e44b4980893e3a4be0fa3cb60a43b946764e3?relay=wss://relay.trotters.cc".to_string(),
                scope: None,
            },
        )
        .unwrap();
        let signer = restore_signer_from(&p, SessionOptions::default(), play_scope()).unwrap();
        assert!(signer.is_some(), "a persisted session must restore offline");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── Owner pubkey (Seam B input) ───────────────────────────────────────────

    #[test]
    fn owner_pubkey_set_and_clear() {
        publish_owner(Binding { owner: "c".repeat(64), session: None, provenance: Provenance::OfflineCache });
        assert_eq!(current_owner_pubkey(), Some("c".repeat(64)));
        clear_owner();
        assert_eq!(current_owner_pubkey(), None);
    }

    /// Review fix D-R18: a commit runs only under the generation it was checked under, and is
    /// handed the owner published under it.
    #[test]
    fn a_commit_runs_only_while_its_sign_in_is_published() {
        let p = publication_for_test();
        let who = |o: &str| Binding { owner: o.to_string(), session: None, provenance: Provenance::Challenged };
        p.publish(who("aa"));
        let checked = p.generation();
        assert_eq!(p.commit_if_current("t", checked, |b| b.map(|b| b.owner.clone())), Ok(Some("aa".to_string())));
        // The same owner published again: a new generation, so the old check commits nothing.
        p.publish(who("aa"));
        let mut ran = false;
        assert_eq!(p.commit_if_current("t", checked, |_| ran = true), Err(SignInChanged));
        assert!(!ran, "nothing committed");
        // A sign-in published as the commit begins (after the caller's last look) refuses it too.
        let now = p.generation();
        p.before_commit_for_test("t", move || p.clear());
        assert_eq!(p.commit_if_current("t", now, |_| ran = true), Err(SignInChanged));
        assert!(!ran, "nothing committed");
    }

    /// Review fix D-R18: the publication is held while the commit runs; a sign-in published from
    /// another thread waits for it.
    #[test]
    fn a_sign_in_waits_for_a_commit_in_progress() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let p = publication_for_test();
        p.publish(Binding { owner: "aa".to_string(), session: None, provenance: Provenance::Challenged });
        let checked = p.generation();
        let published = std::sync::Arc::new(AtomicBool::new(false));
        let seen = published.clone();
        let mut publisher = None;
        let during = p.commit_if_current("t", checked, |_| {
            publisher = Some(std::thread::spawn(move || {
                p.publish(Binding { owner: "bb".to_string(), session: None, provenance: Provenance::Challenged });
                seen.store(true, Ordering::SeqCst);
            }));
            std::thread::sleep(std::time::Duration::from_millis(300));
            published.load(Ordering::SeqCst)
        });
        publisher.expect("the publisher started").join().unwrap();
        assert_eq!(during, Ok(false), "the sign-in waited for the commit");
        assert_ne!(p.generation(), checked, "and went in after it");
    }

    // ── The headline: client build → server verify, offline, local key ───────

    #[tokio::test]
    async fn builds_a_server_verifiable_auth_event() {
        // Build a kind-21236 event with a LOCAL key and prove the engine's OWN
        // server-side verifier accepts it — the whole client path, no network,
        // no bunker. If the canonical-id or signature shape ever drifts from the
        // server's expectation, this fails (BadEventId / BadSignature).
        let keys = Keys::generate();
        let challenge = "f".repeat(64);
        let origin = "https://axenstax.app";

        let wire = build_join_auth_event(&keys, &challenge, origin)
            .await
            .expect("auth event should build + sign");

        // pubkey + sig lengths are exactly what the wire→crypto conversion wants.
        assert_eq!(wire.kind, AUTH_EVENT_KIND);
        assert_eq!(wire.sig.len(), 64);
        assert!(!wire.from_np);

        let event: SignetAuthEvent = wire.try_into().expect("wire converts to crypto type");
        // Verify against the event's own created_at so the skew window is trivially
        // satisfied (the window itself is covered separately in verify.rs).
        let now = event.created_at;
        assert_eq!(
            verify_auth_event(&event, &challenge, origin, now),
            VerifyResult::Ok,
            "the engine's server verifier must accept the client-built event"
        );
    }

    #[tokio::test]
    async fn auth_event_is_rejected_for_the_wrong_challenge() {
        // Sanity: the binding actually binds — a different challenge fails verify.
        let keys = Keys::generate();
        let wire = build_join_auth_event(&keys, &"a".repeat(64), "https://axenstax.app")
            .await
            .unwrap();
        let event: SignetAuthEvent = wire.try_into().unwrap();
        let now = event.created_at;
        assert_eq!(
            verify_auth_event(&event, &"b".repeat(64), "https://axenstax.app", now),
            VerifyResult::WrongChallenge,
        );
    }

    #[test]
    fn classify_signer_error_buckets() {
        assert_eq!(classify_signer_error("request timed out"), JoinAuthError::Timeout);
        assert_eq!(classify_signer_error("user denied the request"), JoinAuthError::Denied);
        assert!(matches!(classify_signer_error("relay closed"), JoinAuthError::Other(_)));
    }
}
