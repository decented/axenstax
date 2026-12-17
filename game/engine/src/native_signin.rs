//! Native Signet sign-in **driver** — runs the NIP-46 pairing handshake off the
//! UI thread and exposes a simple status the lobby dialog polls each frame.
//!
//! NATIVE-ONLY. The egui menu loop is synchronous; the bunker handshake is async
//! (relay I/O + a human approving on their phone). So a sign-in attempt spawns a
//! worker thread with its own current-thread tokio runtime, drives the handshake
//! to completion, and reports progress back through a channel. The menu calls
//! [`poll`] every frame and renders [`status`].
//!
//! Two flows (the user picked "both"):
//!   - **QR** ([`start_qr`]): the desktop generates a `nostrconnect://` URI, shows
//!     it as a QR, and the phone scans it — the smooth phone→desktop path.
//!   - **Paste** ([`start_paste`]): the user pastes a `bunker://` link from Signet.
//!
//! Producing a signature is the **online** step (and the live handshake needs a
//! real phone — the owner/device boundary). Local play never reaches this code.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;

use signet_nip46_client::{BunkerSession, SessionOptions};

use crate::signet::native_signer::{self, JoinAuthError, NativeIdentity};

/// How many of the player's relays go into the `nostrconnect://` URI. Each
/// relay adds ~40 characters; three keeps the QR comfortably scannable while
/// still giving the phone failover candidates. mySignet reads every `relay=`
/// param in order and answers on the first one it can reach
/// (`signet-app/src/lib/nip46.ts` parseNostrConnectURI → `relayUrls`), and the
/// handshake here listens on all of them.
pub(crate) const SIGNIN_URI_MAX_RELAYS: usize = 3;
/// Shown to the signer (phone) during approval.
const APP_NAME: &str = "Axe'n'Stax";

/// What the sign-in flow is doing right now — drives the dialog UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignInStatus {
    /// Nothing in progress.
    Idle,
    /// QR shown; waiting for the phone to scan + connect. Carries the
    /// `nostrconnect://` URI to render as a QR.
    AwaitingScan { uri: String },
    /// Connected / paste submitted; waiting for the signer to approve.
    AwaitingApproval,
    /// Signed in. Carries the npub for display.
    Success { npub: String },
    /// Failed — carries a short human message.
    Failed { message: String },
    /// Signed out because an admin of this computer has not said yes to this
    /// persona yet (Tier 3 S10 decision 3). Carries the "Ask": the `approve`
    /// request the admin page sends over the permissions pairing. Nothing was
    /// written for this persona.
    NeedsApproval { request: crate::admin::Request },
}

/// Progress events sent from the worker thread to [`poll`]. Each carries the
/// generation of the attempt that produced it, so [`poll`] can drop a result
/// from an attempt the player has since cancelled or replaced.
enum SignInEvent {
    Done {
        generation: u64,
        result: Result<String /* pubkey hex */, JoinAuthError>,
    },
    /// The household refused this persona (nothing was written).
    NeedsApproval { generation: u64, request: crate::admin::Request },
    /// A signer said no to the QR while the wait goes on (remembered, not final: anyone who sees the
    /// pairing's key can send a refusal, so a genuine scan still pairs). The final security review, L10.
    SaidNo { generation: u64 },
}

/// Shown under the QR once a signer has said no while the wait goes on ([`signer_said_no`]).
pub const SIGNER_SAID_NO: &str = "A signer said no. Scan again to try again.";

struct Manager {
    status: SignInStatus,
    rx: Option<Receiver<SignInEvent>>,
    /// Which attempt `status`/`rx` belong to. Bumped by EVERY state change that
    /// abandons the current attempt — [`reset`] (Cancel, "Try again", relay
    /// edit, sign-out), a new worker, a synchronous failure, the preview hook.
    /// A worker captures the value it was started under and may only persist a
    /// sign-in while it is still current (see [`commit_if_current`]).
    generation: u64,
    /// The current attempt is the startup confirmation of a cached identity (a
    /// restore), not a pairing: closing the dialog leaves it waiting.
    restoring: bool,
    /// The attempt (by generation) whose QR a signer said no to while the wait goes on.
    said_no: Option<u64>,
}

static MANAGER: Mutex<Manager> = Mutex::new(Manager {
    status: SignInStatus::Idle,
    rx: None,
    generation: 0,
    restoring: false,
    said_no: None,
});

/// How often a worker blocked in the handshake re-checks whether it has been
/// cancelled. Bounds how long a cancelled QR keeps listening on the relays.
const CANCEL_POLL: std::time::Duration = std::time::Duration::from_millis(250);

/// The current sign-in status (clone — cheap, drives the dialog).
pub fn status() -> SignInStatus {
    MANAGER.lock().map(|m| m.status.clone()).unwrap_or(SignInStatus::Idle)
}

/// Whether a signer has said no to the current attempt's QR while it still waits ([`SIGNER_SAID_NO`]).
pub fn signer_said_no() -> bool {
    MANAGER.lock().is_ok_and(|m| m.said_no == Some(m.generation) && matches!(m.status, SignInStatus::AwaitingScan { .. }))
}

/// Reset to idle (the dialog closed / cancelled / "Try again"). Bumps the
/// generation, so a worker still in flight for the abandoned attempt stops
/// listening within [`CANCEL_POLL`] and can no longer persist a sign-in.
pub fn reset() {
    if let Ok(mut m) = MANAGER.lock() {
        m.generation = m.generation.wrapping_add(1);
        m.status = SignInStatus::Idle;
        m.rx = None;
        m.restoring = false;
    }
}

/// The sign-in dialog opened (the "Guest" chip): it shows the state as it is.
/// Nothing is cancelled: a "needs a yes" with its Ask, or a confirmation waiting
/// for the phone, stays (Tier 3 S10a G2b-fix item 12). Only an explicit cancel
/// ("Try again", sign-out) or a new attempt moves the generation.
pub fn open_dialog() {
    poll();
}

/// The sign-in dialog closed. A QR still listening, a failure or a success is
/// dropped as before ([`reset`]); a "needs a yes" and a waiting startup
/// confirmation are kept, so the dialog shows them again when it opens.
pub fn close_dialog() {
    let keep = MANAGER.lock().map(|m| waits_through_close(&m)).unwrap_or(false);
    if !keep {
        reset();
    }
}

fn waits_through_close(m: &Manager) -> bool {
    matches!(m.status, SignInStatus::NeedsApproval { .. })
        || (m.restoring && matches!(m.status, SignInStatus::AwaitingApproval))
}

/// True while `generation` is still the live attempt. A poisoned lock counts as
/// stale (fail closed: never persist on doubt).
fn is_current(generation: u64) -> bool {
    MANAGER.lock().map(|m| m.generation == generation).unwrap_or(false)
}

/// Resolves once `generation` has been superseded (polled every
/// [`CANCEL_POLL`]). Raced against the handshake so a cancelled attempt drops
/// its relay subscription instead of waiting out the handshake timeout.
async fn superseded(generation: u64) {
    while is_current(generation) {
        tokio::time::sleep(CANCEL_POLL).await;
    }
}

/// Run `commit` (the disk write that makes the sign-in real) only if
/// `generation` is still the live attempt, holding the manager lock across
/// the check AND the commit. [`reset`] / a new attempt take the same lock to
/// bump the generation, so the two are totally ordered: either the commit
/// finishes first (the player approved on their phone before cancelling — the
/// sign-in stands), or the bump comes first and nothing is persisted. Returns
/// `None` when stale. `commit` must be synchronous: no `.await` may run while
/// the guard is held.
fn commit_if_current<F>(generation: u64, commit: F) -> Option<Result<(), String>>
where
    F: FnOnce() -> Result<(), String>,
{
    let m = MANAGER.lock().ok()?;
    if m.generation != generation {
        return None;
    }
    let out = commit();
    drop(m);
    Some(out)
}

/// The worker's last step once the handshake has produced a pubkey: commit the
/// sign-in if this attempt is still current, then report. A stale attempt
/// persists nothing and reports nothing. Split out so the guard is testable
/// without a live bunker. (Production goes through [`crate::persona_gate::finish`],
/// which runs the same [`commit_if_current`] after the household's gate.)
#[cfg(test)]
fn conclude<F>(generation: u64, tx: &Sender<SignInEvent>, pubkey_hex: String, commit: F)
where
    F: FnOnce(&str) -> Result<(), String>,
{
    let result = match commit_if_current(generation, || commit(&pubkey_hex)) {
        None => return,
        Some(Ok(())) => Ok(pubkey_hex),
        Some(Err(e)) => Err(JoinAuthError::Other(e)),
    };
    let _ = tx.send(SignInEvent::Done { generation, result });
}

/// Report how a gated sign-in or restore ended (a stale one reports nothing).
fn report(generation: u64, tx: &Sender<SignInEvent>, pubkey_hex: String, outcome: crate::persona_gate::Outcome) {
    use crate::persona_gate::{Outcome, PROOF_FAILED};
    let event = match outcome {
        Outcome::Stale => return,
        Outcome::Committed => SignInEvent::Done { generation, result: Ok(pubkey_hex) },
        Outcome::NeedsYes(request) => SignInEvent::NeedsApproval { generation, request: *request },
        Outcome::Refused(why) | Outcome::Unavailable(why) => {
            SignInEvent::Done { generation, result: Err(JoinAuthError::Other(why.to_string())) }
        }
        Outcome::NoProof => {
            SignInEvent::Done { generation, result: Err(JoinAuthError::Other(PROOF_FAILED.to_string())) }
        }
        Outcome::Failed(e) => SignInEvent::Done { generation, result: Err(e) },
    };
    let _ = tx.send(event);
}

fn unix_now() -> u64 {
    crate::keeps::unix_now()
}

/// The relays the sign-in QR advertises: the first [`SIGNIN_URI_MAX_RELAYS`] of
/// the player's "Your relays" list, in order. Falls back to the public
/// defaults only if the list is somehow empty (settings keep it non-empty).
pub(crate) fn signin_relays(player_relays: &[String]) -> Vec<String> {
    let src: Vec<String> = if player_relays.is_empty() {
        crate::server_resolve::public_default_relays()
    } else {
        player_relays.to_vec()
    };
    src.into_iter().take(SIGNIN_URI_MAX_RELAYS).collect()
}

/// Build the `nostrconnect://` URI + pending session for `player_relays`. No
/// network: the handshake only starts when the worker drives the session.
fn build_nostrconnect(
    player_relays: &[String],
) -> Result<(String, BunkerSession), signet_nip46_client::Error> {
    BunkerSession::pair_nostrconnect(
        signin_relays(player_relays),
        APP_NAME,
        SessionOptions::default(),
        native_signer::play_scope(),
    )
}

/// Begin the **QR** (client-initiated) flow, advertising the player's own
/// relays (`GraphicsSettings.online_relays`).
pub fn start_qr(player_relays: &[String]) {
    let built = build_nostrconnect(player_relays);
    match built {
        Ok((uri, session)) => spawn_worker(session, SignInStatus::AwaitingScan { uri }),
        Err(e) => set_failed(native_signer::map_signer_error(&e)),
    }
}

/// Begin the **paste** (`bunker://`) flow with a user-supplied URI.
/// A pasted link with every space taken out: a `bunker://` link holds none, and a phone keyboard's
/// autocorrect can slip one in (Android's text prompt).
fn clean_paste(bunker_uri: &str) -> String {
    bunker_uri.split_whitespace().collect()
}

pub fn start_paste(bunker_uri: &str) {
    let cleaned = clean_paste(bunker_uri);
    let uri = cleaned.as_str();
    // Tier 3 S10 decision 1: a pasted `bunker://` cannot carry our `perms`, so
    // on a machine with an admin player sign-in is QR only.
    // An unreadable household refuses it too (S10a G2b-fix item 1).
    if let Some(why) = crate::persona_gate::paste_refusal_now() {
        set_failed(JoinAuthError::Other(why.to_string()));
        return;
    }
    if uri.is_empty() {
        set_failed(JoinAuthError::Other("paste a bunker:// link first".to_string()));
        return;
    }
    match native_signer::pair(uri) {
        Ok(session) => spawn_worker(session, SignInStatus::AwaitingApproval),
        Err(e) => set_failed(e),
    }
}

/// Drain the worker channel and advance `status`. Call every menu frame.
pub fn poll() {
    let mut m = match MANAGER.lock() {
        Ok(m) => m,
        Err(_) => return,
    };
    let mut events = Vec::new();
    if let Some(rx) = &m.rx {
        while let Ok(ev) = rx.try_recv() {
            events.push(ev);
        }
    }
    let current = m.generation;
    for ev in events {
        let (generation, result) = match ev {
            SignInEvent::Done { generation, result } => (generation, Ok(result)),
            SignInEvent::NeedsApproval { generation, request } => (generation, Err(request)),
            SignInEvent::SaidNo { generation } => {
                if generation == current {
                    m.said_no = Some(generation);
                }
                continue;
            }
        };
        if generation != current {
            // From an attempt that was cancelled or replaced — never let it
            // flip the dialog (the worker's commit guard already kept it off
            // disk).
            continue;
        }
        match result {
            Ok(Ok(pubkey_hex)) => {
                let npub = NativeIdentity::SignedIn { pubkey_hex }
                    .npub()
                    .unwrap_or_default();
                m.status = SignInStatus::Success { npub };
                m.rx = None;
            }
            Ok(Err(e)) => {
                m.status = SignInStatus::Failed { message: e.to_string() };
                m.rx = None;
            }
            Err(request) => {
                m.status = SignInStatus::NeedsApproval { request };
                m.rx = None;
            }
        }
    }
}

/// Show the dialog's "Signed in" state for an identity that is already on
/// this device, without starting an attempt. Covers residual (a) of the
/// [`spawn_worker`] guard: a sign-in that committed an instant before a
/// "Try again" / relay-edit reset leaves the still-open dialog at `Idle`; the
/// dialog calls this instead of offering a fresh QR to a signed-in player.
pub fn show_signed_in(pubkey_hex: String) {
    let npub = NativeIdentity::SignedIn { pubkey_hex }.npub().unwrap_or_default();
    if let Ok(mut m) = MANAGER.lock() {
        m.generation = m.generation.wrapping_add(1);
        m.status = SignInStatus::Success { npub };
        m.rx = None;
        m.restoring = false;
    }
}

/// Inject an `AwaitingScan` status (with a sample URI) for a headless
/// screenshot / UX preview of the QR dialog, WITHOUT starting a live handshake
/// or any network. Dev tooling only (`--shot-signin`).
pub fn preview_awaiting_scan(uri: String) {
    if let Ok(mut m) = MANAGER.lock() {
        m.generation = m.generation.wrapping_add(1);
        m.status = SignInStatus::AwaitingScan { uri };
        m.rx = None;
        m.restoring = false;
    }
}

/// Show "an admin of this computer needs to say yes first" with its "Ask", for a
/// persona the household refused outside an attempt (at startup, or signed out
/// while playing). Bumps the generation like every other state change.
pub fn show_needs_approval(request: crate::admin::Request) {
    if let Ok(mut m) = MANAGER.lock() {
        m.generation = m.generation.wrapping_add(1);
        m.status = SignInStatus::NeedsApproval { request };
        m.rx = None;
        m.restoring = false;
    }
}

fn set_failed(e: JoinAuthError) {
    if let Ok(mut m) = MANAGER.lock() {
        m.generation = m.generation.wrapping_add(1);
        m.status = SignInStatus::Failed { message: e.to_string() };
        m.rx = None;
        m.restoring = false;
    }
}

/// Start a new attempt: bump the generation (orphaning any older worker),
/// show `initial`, and hand back the generation + the worker's sender.
fn begin_attempt(initial: SignInStatus) -> Option<(u64, Sender<SignInEvent>)> {
    begin(initial, false)
}

/// [`begin_attempt`], marking whether it is a restore (see [`Manager::restoring`]).
fn begin(initial: SignInStatus, restoring: bool) -> Option<(u64, Sender<SignInEvent>)> {
    let (tx, rx): (Sender<SignInEvent>, Receiver<SignInEvent>) = channel();
    let mut m = MANAGER.lock().ok()?;
    m.generation = m.generation.wrapping_add(1);
    m.status = initial;
    m.rx = Some(rx);
    m.restoring = restoring;
    Some((m.generation, tx))
}

/// Move the constructed session onto a worker thread (own current-thread tokio
/// runtime) and drive `connect → approve → persist` to completion, reporting
/// through the channel.
///
/// Cancellation (T0-8): the worker is tied to the generation it started under.
/// It races the handshake against [`superseded`] and bails within
/// [`CANCEL_POLL`] of a reset, and its disk write goes through
/// [`commit_if_current`], so a cancelled or replaced QR can never sign the
/// player in. What remains: (a) if the commit wins the lock an instant before
/// Cancel, the sign-in the player approved on their phone stands (the lobby
/// reads identity from disk, so it shows as signed in; only the dialog's
/// "Signed in" confirmation is skipped); (b) for up to one [`CANCEL_POLL`]
/// after Cancel the old QR's relay subscription is still open, so a scan in
/// that window can still raise an approval prompt on the phone — approving it
/// persists nothing.
fn spawn_worker(session: BunkerSession, initial: SignInStatus) {
    let Some((generation, tx)) = begin_attempt(initial) else { return };
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(e) => {
                let result = Err(JoinAuthError::Other(e.to_string()));
                let _ = tx.send(SignInEvent::Done { generation, result });
                return;
            }
        };
        rt.block_on(async move {
            // Keep whatever was shown (the QR for the scan flow, "approve on your
            // phone" for the paste flow) on screen UNTIL the handshake genuinely
            // finishes. `user_public_key()` drives the whole live step — connect +
            // phone approval — so there is no real "now connected, awaiting
            // approval" signal to surface mid-way. Previously an optimistic
            // `Approving` was sent right here, which flipped the QR screen to
            // "Connected — approve on your phone" within milliseconds — before any
            // phone had scanned — so the QR was never actually usable (the
            // "no QR, only paste" + "stuck on approve" reports).

            // Resolving the persona pubkey completes the relay handshake and
            // triggers the phone approval prompt (the live step). Raced against
            // cancellation; the session is shut down AFTER the select so the
            // borrow held by the handshake future has ended.
            // The final security review, L10: a refusal seen meanwhile is said under the QR while the wait goes on.
            let said_no = async {
                while !session.signer_said_no() {
                    tokio::time::sleep(CANCEL_POLL).await;
                }
                let _ = tx.send(SignInEvent::SaidNo { generation });
                std::future::pending::<()>().await
            };
            let handshake = tokio::select! {
                r = session.user_public_key() => Some(r),
                () = superseded(generation) => None,
                () = said_no => None,
            };
            let pubkey = match handshake {
                None => {
                    session.shutdown().await;
                    return;
                }
                Some(Ok(pk)) => pk,
                Some(Err(e)) => {
                    let result = Err(native_signer::map_signer_error(&e));
                    let _ = tx.send(SignInEvent::Done { generation, result });
                    return;
                }
            };
            // Build the session record for silent reconnection on later
            // launches (no disk I/O here — the write is in the commit below).
            let persisted = match session.persist().await {
                Ok(p) => p,
                Err(e) => {
                    let result = Err(native_signer::map_signer_error(&e));
                    let _ = tx.send(SignInEvent::Done { generation, result });
                    return;
                }
            };
            // Tier 3 S10 decision 3: on a machine with an admin, the household's
            // gate and the local challenge run here, after the signer returned
            // the key and before anything is written for it.
            let hex = pubkey.to_hex();
            let mut store = crate::admin::HouseholdStore::open(crate::admin::AdminPaths::for_this_machine());
            let way = crate::persona_gate::Way::Fresh { signer_scoped: session.signer_scoped() };
            let outcome = tokio::select! {
                o = crate::persona_gate::finish(&session, &pubkey, way, &mut store, unix_now(), |provenance| {
                    commit_if_current(generation, || {
                        native_signer::complete_sign_in(&persisted, &hex, provenance).map(|_| ())
                    })
                }) => Some(o),
                () = superseded(generation) => None,
            };
            if let Some(outcome) = outcome {
                report(generation, &tx, hex, outcome);
            }
            session.shutdown().await;
        });
    });
}

/// Confirm a cached identity at startup on a machine with an admin (Tier 3 S10
/// decision 3): read its session once, and ask that session's signer to sign the
/// local challenge for `claimed_hex` (`persona_gate::confirm_restore`). The owner
/// is published only once it answers as that key and the household still says
/// yes, bound to that very session; until then the player is signed out. A wrong
/// answer or a refusal clears the files (if they are still that session); no
/// answer (offline) leaves them for the next start. Tied to the sign-in
/// generation, so a fresh sign-in or a sign-out supersedes it.
pub fn start_restore(claimed_hex: String) {
    let paths = crate::persona_gate::SignInPaths::for_this_machine();
    let crate::persona_gate::SessionRead::Present(loaded) = paths.read_session() else { return };
    let session = match BunkerSession::restore(loaded.persisted.clone(), SessionOptions::default(), native_signer::play_scope_for(&loaded.persisted)) {
        Ok(s) => s,
        Err(_) => return,
    };
    let Ok(claimed) = nostr::PublicKey::from_hex(&claimed_hex) else { return };
    let Some((generation, tx)) = begin(SignInStatus::AwaitingApproval, true) else { return };
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(rt) => rt,
            Err(e) => {
                let result = Err(JoinAuthError::Other(e.to_string()));
                let _ = tx.send(SignInEvent::Done { generation, result });
                return;
            }
        };
        rt.block_on(async move {
            let mut store = crate::admin::HouseholdStore::open(crate::admin::AdminPaths::for_this_machine());
            let outcome = tokio::select! {
                o = crate::persona_gate::confirm_restore(
                    &session,
                    &loaded,
                    &claimed,
                    &mut store,
                    &paths,
                    unix_now(),
                    |binding| commit_if_current(generation, || {
                        native_signer::publish_owner(binding);
                        Ok(())
                    }),
                ) => Some(o),
                () = superseded(generation) => None,
            };
            session.shutdown().await;
            let Some(outcome) = outcome else { return };
            report(generation, &tx, claimed_hex, outcome);
        });
    });
}

/// Sign out (the player's own "Sign out", or a definitive refusal while playing:
/// a revoke, a pasted session ended at the first claim). Under the household
/// writers' lock: the generation moves on, the owner goes, and the session and
/// cached identity are deleted only if they are still the ones this owner was
/// confirmed with (a newer pairing from another copy of the game survives).
pub fn sign_out() {
    let bound = native_signer::binding();
    let paths = crate::persona_gate::SignInPaths::for_this_machine();
    let mut store = crate::admin::HouseholdStore::open(crate::admin::AdminPaths::for_this_machine());
    let done = store.under_writers_lock(|_| {
        reset();
        native_signer::clear_owner();
        if let Some(b) = &bound {
            paths.clear_if_still(b.session, &b.owner);
        }
    });
    if done.is_err() {
        // No lock: signed out in memory all the same, the files left alone.
        reset();
        native_signer::clear_owner();
    }
}

/// Sign out in this game only (a temporary state, or a session on disk that is
/// not this owner's): the generation moves on and the owner goes, under the
/// household writers' lock; the files are kept.
pub fn sign_out_here() {
    let mut store = crate::admin::HouseholdStore::open(crate::admin::AdminPaths::for_this_machine());
    let clear = || {
        reset();
        native_signer::clear_owner();
    };
    if store.under_writers_lock(|_| clear()).is_err() {
        clear();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_pasted_link_loses_every_space() {
        assert_eq!(super::clean_paste("  bunker://ab cd?relay=wss://r.example\n"), "bunker://abcd?relay=wss://r.example");
        assert_eq!(super::clean_paste("   "), "");
    }

    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Serialises the tests that drive the process-global [`MANAGER`] (cargo
    /// runs a module's tests in parallel).
    static MANAGER_TEST_LOCK: Mutex<()> = Mutex::new(());

    fn manager_lock() -> std::sync::MutexGuard<'static, ()> {
        MANAGER_TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Tier 3 S10a, decision 1: the player's QR pairing asks the signer for the play kinds only,
    /// by name (`perms`), and the session enforces the same list; the paste path has the same
    /// allow list (the signer cannot be told it).
    #[test]
    fn the_play_pairing_asks_only_for_play_kinds() {
        let (uri, session) = build_nostrconnect(&["wss://relay.example.org".to_string()]).unwrap();
        let perms: Vec<String> = nostr::Url::parse(&uri)
            .unwrap()
            .query_pairs()
            .filter(|(k, _)| k == "perms")
            .map(|(_, v)| v.into_owned())
            .collect();
        // Tier 3 S14: and the maker's name on a Plan file (27425).
        assert_eq!(perms, vec!["sign_event:21236,sign_event:27425,sign_event:30420".to_string()]);
        assert_eq!(session.allow_list().as_slice(), &[21236, 27425, 30420]);
        assert!(session.signer_scoped());
        let pasted = native_signer::pair(
            "bunker://79dff8f82963424e0bb02708a22e44b4980893e3a4be0fa3cb60a43b946764e3?relay=wss://relay.example.org",
        )
        .unwrap();
        assert_eq!(pasted.allow_list(), session.allow_list());
        assert!(!pasted.signer_scoped());
    }

    /// x-only secp256k1 generator — a valid pubkey for the npub render.
    const PK_HEX: &str = "79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";

    // Exercises the synchronous status transitions with NO network: bad/empty
    // input fails before any worker thread spawns, and reset/poll are inert at
    // Idle. (The live handshake itself is the owner/device boundary.)
    #[test]
    fn status_lifecycle_without_network() {
        let _g = manager_lock();
        reset();
        assert_eq!(status(), SignInStatus::Idle);

        // Empty paste fails immediately (no thread, no relay).
        start_paste("");
        assert!(matches!(status(), SignInStatus::Failed { .. }));

        reset();
        assert_eq!(status(), SignInStatus::Idle);

        // A malformed bunker URI fails at construction, still synchronously.
        start_paste("not-a-bunker-uri");
        assert!(matches!(status(), SignInStatus::Failed { .. }));

        reset();
        assert_eq!(status(), SignInStatus::Idle);

        // poll() with no in-flight worker is a no-op.
        poll();
        assert_eq!(status(), SignInStatus::Idle);
    }

    /// T0-8 — Cancel / "Try again" after a QR is shown: the old worker's
    /// handshake later completes, but it must persist nothing and report
    /// nothing.
    #[test]
    fn stale_worker_after_reset_persists_nothing_and_is_discarded() {
        let _g = manager_lock();
        let (generation, tx) =
            begin_attempt(SignInStatus::AwaitingScan { uri: "nostrconnect://x".into() }).unwrap();
        assert!(is_current(generation));
        reset(); // the player cancelled
        assert!(!is_current(generation));

        let persisted = AtomicBool::new(false);
        conclude(generation, &tx, PK_HEX.to_string(), |_| {
            persisted.store(true, Ordering::SeqCst);
            Ok(())
        });
        assert!(!persisted.load(Ordering::SeqCst), "a cancelled attempt must not persist");
        poll();
        assert_eq!(status(), SignInStatus::Idle, "a cancelled attempt must not sign in");

        // "Try again" started a NEW attempt; the old worker finishing late must
        // neither persist nor flip the new attempt's dialog.
        let (old_gen, _old_tx) = begin_attempt(SignInStatus::AwaitingApproval).unwrap();
        let (new_gen, new_tx) =
            begin_attempt(SignInStatus::AwaitingScan { uri: "nostrconnect://y".into() }).unwrap();
        assert_ne!(old_gen, new_gen);
        conclude(old_gen, &new_tx, PK_HEX.to_string(), |_| {
            persisted.store(true, Ordering::SeqCst);
            Ok(())
        });
        assert!(!persisted.load(Ordering::SeqCst));
        // Consumer side: even a stale-tagged event that reaches the live
        // channel is dropped.
        let _ = new_tx.send(SignInEvent::Done { generation: old_gen, result: Ok(PK_HEX.into()) });
        poll();
        assert!(
            matches!(status(), SignInStatus::AwaitingScan { .. }),
            "stale result must not touch the current attempt: {:?}",
            status()
        );
        reset();
    }

    /// The final security review, L10: a signer's "no" while the QR still waits is said under it, for that
    /// attempt only; a stale attempt's word changes nothing, and a new attempt starts without it.
    #[test]
    fn a_signers_no_is_said_while_the_qr_still_waits() {
        let _g = manager_lock();
        let (old, old_tx) = begin_attempt(SignInStatus::AwaitingScan { uri: "nostrconnect://a".into() }).unwrap();
        assert!(!signer_said_no());
        let (generation, tx) = begin_attempt(SignInStatus::AwaitingScan { uri: "nostrconnect://b".into() }).unwrap();
        let _ = old_tx.send(SignInEvent::SaidNo { generation: old });
        let _ = tx.send(SignInEvent::SaidNo { generation: old });
        poll();
        assert!(!signer_said_no(), "a stale attempt's word changes nothing");
        let _ = tx.send(SignInEvent::SaidNo { generation });
        poll();
        assert!(signer_said_no(), "said while the wait goes on");
        assert!(matches!(status(), SignInStatus::AwaitingScan { .. }), "and the QR stays up: {:?}", status());
        let _ = begin_attempt(SignInStatus::AwaitingScan { uri: "nostrconnect://c".into() }).unwrap();
        assert!(!signer_said_no(), "a new attempt starts without it");
        reset();
    }

    /// The guard must not break the happy path: the current attempt commits
    /// and the dialog shows success.
    #[test]
    fn current_attempt_still_commits_and_succeeds() {
        let _g = manager_lock();
        let (generation, tx) =
            begin_attempt(SignInStatus::AwaitingScan { uri: "nostrconnect://z".into() }).unwrap();
        let persisted = AtomicBool::new(false);
        conclude(generation, &tx, PK_HEX.to_string(), |hex| {
            assert_eq!(hex, PK_HEX);
            persisted.store(true, Ordering::SeqCst);
            Ok(())
        });
        assert!(persisted.load(Ordering::SeqCst));
        poll();
        assert!(matches!(status(), SignInStatus::Success { .. }), "{:?}", status());

        // A failing commit on the current attempt surfaces as Failed.
        let (generation, tx) = begin_attempt(SignInStatus::AwaitingApproval).unwrap();
        conclude(generation, &tx, PK_HEX.to_string(), |_| Err("disk full".into()));
        poll();
        assert!(matches!(status(), SignInStatus::Failed { .. }), "{:?}", status());
        reset();
    }

    /// Residual (a): an already-signed-in identity shows as Success and
    /// orphans any in-flight attempt.
    #[test]
    fn show_signed_in_supersedes_the_attempt() {
        let _g = manager_lock();
        let (generation, _tx) = begin_attempt(SignInStatus::AwaitingApproval).unwrap();
        show_signed_in(PK_HEX.to_string());
        assert!(!is_current(generation));
        assert!(matches!(status(), SignInStatus::Success { ref npub } if npub.starts_with("npub1")), "{:?}", status());
        reset();
    }

    /// Tier 3 S10a G2b-fix item 12: opening the dialog (the "Guest" chip) and
    /// closing it leave a "needs a yes" and a waiting startup confirmation as they
    /// are; a QR still listening is cancelled by closing, as before.
    #[test]
    fn opening_and_closing_the_dialog_keeps_what_is_waiting() {
        let _g = manager_lock();
        let subject = nostr::Keys::generate().public_key();
        let request = crate::admin::Request::new("install", 1, crate::admin::Body::Approve { subject, contact: None });
        show_needs_approval(request.clone());
        let g = MANAGER.lock().unwrap().generation;
        open_dialog();
        close_dialog();
        open_dialog();
        assert_eq!(status(), SignInStatus::NeedsApproval { request });
        assert!(is_current(g), "the Ask is still the one shown");

        let (g, _tx) = begin(SignInStatus::AwaitingApproval, true).unwrap();
        open_dialog();
        close_dialog();
        open_dialog();
        assert!(is_current(g) && status() == SignInStatus::AwaitingApproval, "the confirmation still waits");

        let (g, _tx) = begin_attempt(SignInStatus::AwaitingScan { uri: "nostrconnect://x".into() }).unwrap();
        open_dialog();
        assert!(is_current(g));
        close_dialog();
        assert!(!is_current(g) && status() == SignInStatus::Idle, "a QR is cancelled by closing");
        reset();
    }

    /// The cancellation watcher resolves once the attempt is superseded.
    #[test]
    fn superseded_resolves_after_reset() {
        let _g = manager_lock();
        let (generation, _tx) = begin_attempt(SignInStatus::AwaitingApproval).unwrap();
        reset();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            tokio::time::timeout(std::time::Duration::from_secs(2), superseded(generation))
                .await
                .expect("superseded() must resolve for a reset attempt");
        });
    }

    /// Every `relay=` value in a built URI, still percent-encoded.
    fn raw_relay_params(uri: &str) -> Vec<String> {
        let query = uri.split_once('?').map(|(_, q)| q).unwrap_or("");
        query
            .split('&')
            .filter_map(|kv| kv.strip_prefix("relay="))
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn nostrconnect_uri_with_one_relay_carries_exactly_it() {
        let (uri, _session) = build_nostrconnect(&["wss://relay.example.com".to_string()]).unwrap();
        assert!(uri.starts_with("nostrconnect://"), "{uri}");
        assert_eq!(raw_relay_params(&uri), vec!["wss%3A%2F%2Frelay.example.com".to_string()]);
    }

    #[test]
    fn nostrconnect_uri_takes_the_first_three_of_five_relays_percent_encoded() {
        let five: Vec<String> =
            (1..=5).map(|i| format!("wss://r{i}.example.com")).collect();
        let (uri, _session) = build_nostrconnect(&five).unwrap();
        assert_eq!(
            raw_relay_params(&uri),
            vec![
                "wss%3A%2F%2Fr1.example.com".to_string(),
                "wss%3A%2F%2Fr2.example.com".to_string(),
                "wss%3A%2F%2Fr3.example.com".to_string(),
            ],
            "first three, in order, form-urlencoded: {uri}"
        );
        assert!(!uri.contains("r4.example.com") && !uri.contains("r5.example.com"));
    }

    #[test]
    fn signin_relays_never_comes_back_empty() {
        let got = signin_relays(&[]);
        assert!(!got.is_empty());
        assert!(got.len() <= SIGNIN_URI_MAX_RELAYS);
    }
}
