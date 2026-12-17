//! Getting ready to play online: the one phone tap, the socket, the router, and
//! the candidate list — all of it off the game loop.
//!
//! Everything here is slow in a way a frame cannot absorb. Asking the router
//! for a mapping and bouncing two STUN packets costs up to ~3 s; minting the
//! runtime attestation round-trips to the player's phone and can take as long
//! as they take to reach for it. Doing either inline would freeze the lobby
//! (the window stops answering the compositor, not just the render), so this
//! module runs both on a worker thread and hands the result back through a
//! channel the game loop drains with `try_recv`.
//!
//! The game loop therefore owns *when*; this module owns *how*. Nothing here
//! touches `GameState`.
//!
//! Spec: `docs/superpowers/specs/2026-09-06-online-play-by-contact-design.md`
//! §5.1 steps 2–3 and §5.2 step 2.
#![cfg(not(target_arch = "wasm32"))]

use std::net::UdpSocket;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use crate::nat::upnp::PortMapping;
use crate::rendezvous::payload::Candidate;

/// Shown while the phone tap is outstanding.
pub const AWAITING_TAP: &str = "Check your phone — approve this device to play online.";
/// Shown while the socket and candidates are being worked out.
pub const PREPARING: &str = "Getting ready to play online…";

/// How long a preparation may run before the game loop gives up on it. Generous
/// on purpose: most of it is a person finding their phone. The socket half
/// never takes more than a few seconds.
pub const PREP_DEADLINE: Duration = Duration::from_secs(180);
/// What the player is told when it runs out.
pub const PREP_TIMED_OUT: &str =
    "That took too long. Check your phone is to hand, then try again.";

/// What has to happen before an online session can start at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Readiness {
    /// Everything is in place — go straight to binding.
    Ready,
    /// The runtime key needs the persona's signature first (one phone tap).
    /// Spec §5.1 step 2: this is minted *by* the press, not before it.
    NeedsAttestation,
    /// Nothing can be started. The string is the player-facing reason.
    Blocked(&'static str),
}

/// Not signed in — there is no persona to be attested by, and no identity to
/// join as.
pub const NOT_SIGNED_IN: &str = "Sign in with your Signet persona to play online.";

/// The device could not make or load its runtime key for online play (a toast, the lobby notice, and a
/// crossing's reason on the Travelling screen). A constant here so the money-word lint reaches it (m9).
pub const NO_ONLINE_KEY: &str = "This device couldn't prepare its online key.";
/// Signed in, but the stored bunker session could not be restored, so nothing
/// can ask the phone for the one tap.
pub const NO_SIGNER: &str =
    "This device can't reach your phone signer. Sign in again, then try once more.";

/// This install has never been attested at all — one phone tap fixes it.
pub const NOT_LINKED: &str = "This device isn't linked to your persona yet — press \
                              Host online again and approve it on your phone.";
/// The attestation on this machine names somebody else. Same fix, different
/// cause: the player has switched persona since it was minted.
pub const PERSONA_MISMATCH: &str =
    "This device is linked to a different persona — press Host online to relink.";

/// Whether the stored attestation actually delegates from the persona that is
/// signed in **now**.
///
/// `attested` is the persona the runtime attestation names (`None` when there
/// is no live attestation). Checking only for `None` — which is what the host
/// path used to do — misses the case that actually bites: the player signs in
/// as somebody else, the attestation still verifies, and every offer this
/// machine signs is then dropped by the peer as coming from an unexpected
/// persona. The player sees "they didn't answer" and has nothing to act on.
pub fn persona_link(
    attested: Option<[u8; 32]>,
    signed_in: &[u8; 32],
) -> Result<(), &'static str> {
    match attested {
        Some(a) if a == *signed_in => Ok(()),
        Some(_) => Err(PERSONA_MISMATCH),
        None => Err(NOT_LINKED),
    }
}

/// The decision, kept pure so the copy and the branches are testable without a
/// bunker, a router or a socket.
pub fn readiness(signed_in: bool, attested: bool, signer_available: bool) -> Readiness {
    if !signed_in {
        return Readiness::Blocked(NOT_SIGNED_IN);
    }
    if attested {
        return Readiness::Ready;
    }
    if signer_available {
        Readiness::NeedsAttestation
    } else {
        Readiness::Blocked(NO_SIGNER)
    }
}

/// Bind the online-play socket and work out how the world can be reached.
///
/// Returns `(socket for quinn, clone for punching, candidates, upnp mapping)`.
/// The clone is what makes host-side punching possible at all: quinn takes
/// ownership of the socket, and a punch must leave from the same source port
/// the peer was told to expect (spec §4.3).
///
/// Blocking for up to ~3 s (UPnP search + two STUN round-trips), so it is only
/// ever called from [`spawn`]'s worker thread, never inside a frame.
pub fn bind_and_gather(
    port: u16,
) -> Result<
    (
        UdpSocket,
        UdpSocket,
        Vec<Candidate>,
        Option<PortMapping>,
    ),
    String,
> {
    let socket = UdpSocket::bind(("0.0.0.0", port))
        .map_err(|e| format!("could not bind UDP port {port}: {e}"))?;
    let local = socket
        .local_addr()
        .map_err(|e| format!("bound socket has no address: {e}"))?;

    // The router mapping is asked for first, so its external address is in the
    // candidate list gather() builds.
    let mapping = match crate::nat::candidates::local_outbound_v4() {
        Some(v4) => {
            let internal = std::net::SocketAddr::new(std::net::IpAddr::V4(v4), local.port());
            match crate::nat::upnp::map_port(internal, crate::nat::upnp::SEARCH_TIMEOUT) {
                Ok(m) => Some(m),
                Err(e) => {
                    log::info!("[online] no router mapping: {e}");
                    None
                }
            }
        }
        None => None,
    };

    let candidates = crate::nat::candidates::gather(
        &socket,
        mapping.as_ref().map(|m| m.external_addr()),
        Duration::from_secs(1),
    );
    let punch_socket = socket
        .try_clone()
        .map_err(|e| format!("could not clone the socket for punching: {e}"))?;
    Ok((socket, punch_socket, candidates, mapping))
}

/// Everything the worker produced, handed back to the game loop in one piece.
pub struct OnlinePrep {
    /// Given to quinn (`HostedServer::start_online` or the join's connect race).
    pub socket: UdpSocket,
    /// The `try_clone` the host punches from. Unused by a joiner, whose punches
    /// leave from the socket itself inside the connect race.
    pub punch_socket: UdpSocket,
    pub candidates: Vec<Candidate>,
    pub mapping: Option<PortMapping>,
    pub(crate) continuation: Option<crate::handover::live::continuation::Resolved>,
    /// The runtime attestation the phone signed for this preparation, not yet kept (review fix
    /// D-R14): the game loop writes it ([`keep_attestation`]) only once it has asked the
    /// preparation again, so a preparation cancelled, or overtaken by another sign-in, while the
    /// phone was asked writes nothing.
    pub(crate) attestation: Option<nostr::Event>,
}

/// Inputs loaded by the game loop before hosting. Keeping relay construction
/// separate lets local fixtures exercise the same checked host-start caller.
pub(crate) struct HostInputs {
    pub identity: crate::runtime_identity::RuntimeIdentity,
    pub persona: [u8; 32],
    pub relays: Vec<String>,
    pub book: Vec<crate::contacts::Contact>,
    pub blocked: Vec<[u8; 32]>,
    /// What household approval adds to the book's rule (Tier 3 S10 decision 5).
    pub approvals: crate::online_admission::Approvals,
    /// The sign-in generation `persona` was checked under (review fix D-R13): the host is not
    /// built if it has moved on.
    pub generation: u64,
}

// A freshly minted attestation is carried here, not written by the worker (review fix D-R14):
// the game loop writes it to `profile/runtime_attestation.json` once the preparation is still
// current ([`keep_attestation`]), and then rebuilds its `RuntimeIdentity` from disk, so there is
// still exactly one source of truth for what this install is attested as.

/// Why an attestation was not kept.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum KeepRefused {
    /// The sign-in the preparation was checked under is no longer the one here (review fix D-R18).
    SignInChanged,
    /// The file could not be written (the detail is for the log).
    Io(String),
    /// Review fix D-R25: the phone signed as another persona than the one signed in (a session paired
    /// for somebody else): nothing written; the game clears that session.
    WrongSigner,
}

/// Write the attestation `prep` carries (if any) to `path`, taking it out of `prep`.
///
/// Review fix D-R18: the file is replaced only while the sign-in `checked` is still the one here,
/// under the sign-in publication lock; a refused attestation stays in `prep` and is dropped with it.
pub(crate) fn keep_attestation_at(
    prep: &mut OnlinePrep,
    path: &std::path::Path,
    checked: crate::signet::native_signer::Checked,
) -> Result<(), KeepRefused> {
    let Some(ev) = prep.attestation.as_ref() else { return Ok(()) };
    let kept = checked.commit("attestation", |owner| {
        // Review fix D-R25: only an attestation the owner as checked signed is theirs to keep.
        if owner.and_then(crate::signet::native_signer::Binding::owner_bytes) != Some(ev.pubkey.to_bytes()) {
            return Err(KeepRefused::WrongSigner);
        }
        crate::runtime_identity::store_attestation(path, ev).map_err(KeepRefused::Io)
    });
    match kept {
        Ok(Ok(())) => {
            prep.attestation = None;
            Ok(())
        }
        Ok(Err(refused)) => Err(refused),
        Err(_) => Err(KeepRefused::SignInChanged),
    }
}

/// [`keep_attestation_at`] this install's attestation file.
pub(crate) fn keep_attestation(prep: &mut OnlinePrep, checked: crate::signet::native_signer::Checked) -> Result<(), KeepRefused> {
    keep_attestation_at(prep, &crate::runtime_identity::attestation_path(), checked)
}

/// Let go of something whose `Drop` is slow, somewhere other than the frame.
///
/// `MultiRelay::Drop` waits up to half a second for its worker to stop so the
/// sockets are really down before it returns — correct, and a third of a second
/// longer than a frame can afford. Dropping an `OnlineHost` or an `OnlineJoin`
/// on the tick path therefore goes through here: the value is moved off the
/// game loop and let go on a detached thread, which waits on nobody.
///
/// S11b G2 (S12a-08): it takes an `Option`, and nothing (`None`) starts no thread. Callers on the frame path
/// pass their slot's `take()` every frame; a thread per idle frame was the churn.
pub fn retire<T: Send + 'static>(value: Option<T>) {
    let Some(value) = value else { return };
    #[cfg(test)]
    RETIRE_SPAWNS.with(|n| n.set(n.get() + 1));
    std::thread::spawn(move || drop(value));
}

// Test seam (S11b G2, S12a-08): the threads [`retire`] started on this thread.
#[cfg(test)]
thread_local! {
    static RETIRE_SPAWNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many threads [`retire`] has started from the calling thread (tests only).
#[cfg(test)]
pub(crate) fn retire_spawns() -> usize {
    RETIRE_SPAWNS.with(|n| n.get())
}

/// How soon a failed renewal is tried again. Short next to the two-hour lease,
/// long enough that a router which is refusing is not asked every minute of
/// every hour.
pub const RENEW_RETRY_AFTER: Duration = Duration::from_secs(300);

/// When the router mapping is next due to be re-asserted.
///
/// Pure, and separate from the mapping itself, so the schedule is testable
/// without a router — `PortMapping` cannot be constructed without one.
#[derive(Clone, Copy, Debug)]
pub struct LeaseSchedule {
    next_attempt: Instant,
}

impl LeaseSchedule {
    /// A mapping made at `now` is not due again until a renewal interval has
    /// passed — `map_port` has just asserted it.
    pub fn new(now: Instant) -> LeaseSchedule {
        LeaseSchedule { next_attempt: now + crate::nat::upnp::RENEW_EVERY }
    }
    pub fn due(&self, now: Instant) -> bool {
        now >= self.next_attempt
    }
    pub fn succeeded(&mut self, now: Instant) {
        self.next_attempt = now + crate::nat::upnp::RENEW_EVERY;
    }
    /// A refusal is retried well before the lease would lapse, so a router that
    /// was merely busy does not cost the player their reachability for an hour.
    pub fn failed(&mut self, now: Instant) {
        self.next_attempt = now + RENEW_RETRY_AFTER;
    }
}

enum Lease {
    /// Boxed only to keep the enum small — `PortMapping` carries the whole
    /// `Gateway` (its control URL and service strings), which dwarfs the other
    /// two variants.
    Held(Box<PortMapping>),
    /// A renewal is with the router. The `bool` is whether it worked.
    Renewing(Receiver<(PortMapping, bool)>),
    /// Nothing left to renew or release — the worker died with the mapping, or
    /// it has been given back. The lease lapses on its own either way.
    Lost,
}

/// Keeps a router mapping alive for as long as a world is hosted, without ever
/// touching the router from the frame thread.
///
/// Every call into `igd` is a SOAP round-trip over the LAN: `renew` and
/// `remove` both block for as long as the gateway takes to answer, and a
/// gateway that has gone away blocks for as long as the request takes to time
/// out. So the tick only ever decides *whether* it is time; the round-trip
/// itself happens on a detached worker.
pub struct LeaseKeeper {
    lease: Lease,
    schedule: LeaseSchedule,
}

impl LeaseKeeper {
    /// A keeper holding no mapping (tests: a lease the router already lost).
    #[cfg(test)]
    pub(crate) fn lost_for_test() -> LeaseKeeper {
        LeaseKeeper { lease: Lease::Lost, schedule: LeaseSchedule::new(Instant::now()) }
    }

    pub fn new(mapping: PortMapping, now: Instant) -> LeaseKeeper {
        LeaseKeeper { lease: Lease::Held(Box::new(mapping)), schedule: LeaseSchedule::new(now) }
    }

    /// Drive the lease. Called once a frame; never blocks.
    pub fn tick(&mut self, now: Instant) {
        match std::mem::replace(&mut self.lease, Lease::Lost) {
            Lease::Held(mut mapping) => {
                if !self.schedule.due(now) {
                    self.lease = Lease::Held(mapping);
                    return;
                }
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let ok = match mapping.renew(Instant::now()) {
                        Ok(()) => true,
                        Err(e) => {
                            log::warn!("[online] could not renew the router mapping: {e}");
                            false
                        }
                    };
                    let _ = tx.send((*mapping, ok));
                });
                self.lease = Lease::Renewing(rx);
            }
            Lease::Renewing(rx) => match rx.try_recv() {
                Ok((mapping, ok)) => {
                    if ok {
                        self.schedule.succeeded(now);
                    } else {
                        self.schedule.failed(now);
                    }
                    self.lease = Lease::Held(Box::new(mapping));
                }
                Err(TryRecvError::Empty) => self.lease = Lease::Renewing(rx),
                Err(TryRecvError::Disconnected) => {
                    // The mapping went with the worker. Nothing to renew and
                    // nothing to release; the lease expires by itself.
                    log::warn!("[online] the router-mapping worker died — the lease will lapse");
                }
            },
            Lease::Lost => {}
        }
    }

    /// Give the port back, off the frame. A renewal still in flight is waited
    /// for on the worker, not here, so the mapping is not released behind the
    /// back of the request that is re-asserting it.
    pub fn release(self) {
        std::thread::spawn(move || self.release_here());
    }

    /// Give the port back and **wait** for it, up to `grace`.
    ///
    /// The window-close path uses this rather than [`LeaseKeeper::release`]: a
    /// detached thread does not outlive `main`, so releasing in the background
    /// at exit is a release that never happens. Bounded, because a gateway that
    /// has gone away can take the whole TCP timeout to fail, and hanging the
    /// close button would be worse than a lease that lapses by itself.
    pub fn release_within(self, grace: Duration) {
        let handle = std::thread::spawn(move || self.release_here());
        let deadline = Instant::now() + grace;
        while !handle.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        if handle.is_finished() {
            let _ = handle.join();
        } else {
            log::warn!("[online] the router did not answer in time; the lease will lapse");
        }
    }

    /// The release itself, on whatever thread the caller put it on.
    fn release_here(self) {
        match self.lease {
            Lease::Held(mapping) => mapping.remove(),
            Lease::Renewing(rx) => {
                if let Ok((mapping, _)) = rx.recv() {
                    mapping.remove();
                }
            }
            Lease::Lost => {}
        }
    }
}

/// Why the preparation was started, so the game loop knows what to do with the
/// socket when it comes back. Carried alongside the receiver rather than
/// through the worker, because none of it is the worker's business.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OnlineIntent {
    /// Host `folder` online.
    Host { folder: String },
    /// Call somebody who is hosting.
    Join {
        host_runtime: [u8; 32],
        /// The persona the player chose to call: the contact row's, or the invite's host. The
        /// host a join verifies at `Ready` must be this one (Tier 3 S10a, `join_rules::at_ready`).
        chosen_host: [u8; 32],
        bearer: Option<[u8; 16]>,
        /// Exact validated original invitation; contacts carry None.
        invite: Option<Box<crate::invite::Invite>>,
        /// The name every message about this join is written around.
        display_name: String,
        /// The relays the invite named — where the host is actually listening.
        /// Empty for a contact call, which carries no invite; see
        /// [`join_relays`].
        relays: Vec<String>,
        /// Tier 3 S12a (D1, D6) — a Gate crossing: the host rode a line out of its own world. The join
        /// request says so (`JoinRequestPacket::via_gate`), and `Ready` asks `join_rules::crossing_at_ready`
        /// (railway travel too, never a handover). `false` for every other join.
        via_gate: bool,
    },
}

/// Which relay set a join publishes its offer to.
///
/// An invite names the relays the HOST is actually subscribed on. Publishing to
/// this machine's own configured set instead loses the handshake outright
/// whenever the two players' settings differ — and it fails as
/// "they didn't answer", which sends the player looking in the wrong place.
/// So the invite wins; the local settings are the fallback for a contact call,
/// which carries no invite at all.
pub fn join_relays(from_invite: &[String], settings: &[String]) -> Vec<String> {
    if from_invite.is_empty() {
        settings.to_vec()
    } else {
        from_invite.to_vec()
    }
}

/// A preparation in flight.
pub struct PendingPrep {
    pub intent: OnlineIntent,
    /// The persona signed in when it was started (Tier 3 S10a review fix D-R4): a preparation
    /// another persona would inherit is cancelled, and never committed.
    owner: Option<[u8; 32]>,
    /// The sign-in generation it was started under (review fix D-R13): a preparation that outlives
    /// a sign-out, a new pairing or a restore is cancelled, and never committed.
    generation: u64,
    started: Instant,
    rx: Receiver<Result<OnlinePrep, String>>,
    _cancel: CancelPrep,
}

#[derive(Default)]
struct CancelPrep(std::sync::Arc<std::sync::atomic::AtomicBool>);
impl Drop for CancelPrep {
    fn drop(&mut self) { self.0.store(true, std::sync::atomic::Ordering::Relaxed); }
}

impl PendingPrep {
    /// Test builds: a preparation for `intent` that is still running (it never finishes before its
    /// deadline), so a frame can find a join still connecting without touching the network.
    #[cfg(test)]
    pub(crate) fn still_running_for_test(intent: OnlineIntent) -> PendingPrep {
        let (tx, rx) = std::sync::mpsc::channel();
        // The sender is kept alive, so the receiver reads Empty, not Disconnected.
        std::mem::forget(tx);
        PendingPrep { intent, owner: None, generation: 0, started: Instant::now(), rx, _cancel: CancelPrep::default() }
    }

    /// Test builds: a preparation for `intent` still running until the test sends its result on the
    /// sender returned (S11b, R19(1)).
    #[cfg(test)]
    pub(crate) fn finishing_later_for_test(intent: OnlineIntent) -> (PendingPrep, std::sync::mpsc::Sender<Result<OnlinePrep, String>>) {
        let (tx, rx) = std::sync::mpsc::channel();
        (PendingPrep { intent, owner: None, generation: 0, started: Instant::now(), rx, _cancel: CancelPrep::default() }, tx)
    }

    /// Test builds: a preparation for `intent` that has already finished with `result`.
    #[cfg(test)]
    pub(crate) fn finished_for_test(intent: OnlineIntent, result: Result<OnlinePrep, String>) -> PendingPrep {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = tx.send(result);
        PendingPrep { intent, owner: None, generation: 0, started: Instant::now(), rx, _cancel: CancelPrep::default() }
    }

    /// The same preparation, started by `owner` (the persona signed in when it began) under sign-in
    /// `generation` (read before the owner).
    pub(crate) fn owned_by(mut self, owner: Option<[u8; 32]>, generation: u64) -> PendingPrep {
        self.owner = owner;
        self.generation = generation;
        self
    }

    /// The sign-in generation it was started under.
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    /// The persona signed in when it was started.
    pub(crate) fn owner(&self) -> Option<[u8; 32]> {
        self.owner
    }

    /// `None` while it is still running. `Some` exactly once — the caller drops
    /// the `PendingPrep` on any outcome, including the deadline.
    pub fn take_ready(&mut self) -> Option<Result<OnlinePrep, String>> {
        match self.rx.try_recv() {
            Ok(res) => Some(res),
            Err(TryRecvError::Empty) => {
                if self.started.elapsed() >= PREP_DEADLINE {
                    Some(Err(PREP_TIMED_OUT.to_string()))
                } else {
                    None
                }
            }
            // The worker panicked or was dropped without sending. Never silent.
            Err(TryRecvError::Disconnected) => {
                Some(Err("Getting ready to play online failed. Try again.".to_string()))
            }
        }
    }
}

/// Verify authority before gathering sockets or publishing an online offer.
pub(crate) async fn resolve_intent(
    intent: &OnlineIntent,
    now: u64,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<Option<crate::handover::live::continuation::Resolved>, String> {
    match intent {
        OnlineIntent::Join {
            invite: Some(invite),
            ..
        } => {
            let root = crate::handover::context::RootContext::new(
                invite.host_runtime,
                &invite.host_persona,
                invite.expires_at,
                &invite.relays,
                now,
            )
            .map_err(|e| e.to_string())?;
            crate::handover::live::continuation::cached_lookup(
                root,
                crate::handover::live::bearer::Bearer::new(invite.bearer),
                now,
                cancel,
            )
            .await
            .map(Some)
            .map_err(|e| {
                if e == crate::handover::context::PRIVATE_RELAYS_ERROR {
                    return crate::handover::live::copy::PRIVATE_RELAYS_CONTINUATION.to_string();
                }
                "The invitation's continuation couldn't be verified. Try the original link again."
                    .to_string()
            })
        }
        OnlineIntent::Host { folder } => crate::handover::live::continuation::installed_world(
            &crate::save::world_dir(folder),
            now,
            cancel,
        )
        .await
        .map_err(|e| {
            if e == crate::handover::context::PRIVATE_RELAYS_ERROR {
                return crate::handover::live::copy::PRIVATE_RELAYS_CONTINUATION.to_string();
            }
            "This world's original invitation authority couldn't be verified.".to_string()
        }),
        OnlineIntent::Join { invite: None, .. } => Ok(None),
    }
}

/// Start the worker: mint the attestation if `mint_with` is `Some`, then bind
/// and gather. Returns immediately.
///
/// `port` is the host's configured `online_port`, or `0` for a joiner — nothing
/// needs to dial a joiner by a known number, and an ephemeral port avoids
/// clashing with a host on the same machine.
pub fn spawn(
    intent: OnlineIntent,
    port: u16,
    runtime_pubkey: nostr::PublicKey,
    mint_with: Option<signet_nip46_client::BunkerSession>,
) -> PendingPrep {
    let mint = mint_with.map(|session| -> Mint { Box::new(move || mint_attestation(&session, &runtime_pubkey)) });
    spawn_with(intent, port, mint)
}

/// Asks the phone for the runtime attestation (on the worker); what it signed is returned, never
/// written there.
pub(crate) type Mint = Box<dyn FnOnce() -> Result<nostr::Event, String> + Send>;

/// [`spawn`] with the signature asked by `mint` (tests hold the phone's answer back).
pub(crate) fn spawn_with(intent: OnlineIntent, port: u16, mint: Option<Mint>) -> PendingPrep {
    let (tx, rx) = std::sync::mpsc::channel();
    let cancel = CancelPrep::default();
    let worker_cancel = cancel.0.clone();
    let worker_intent = intent.clone();
    std::thread::spawn(move || {
        let res = (|| -> Result<OnlinePrep, String> {
            // Review fix D-R14: the signed attestation goes back with the preparation; the worker
            // writes nothing, so an answer that arrives after a cancel is lost with it.
            let attestation = mint.map(|ask| ask()).transpose()?;
            let now = nostr::Timestamp::now().as_secs();
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
            let continuation = rt.block_on(resolve_intent(&worker_intent, now, &worker_cancel))?;
            if worker_cancel.load(std::sync::atomic::Ordering::Relaxed) { return Err("Online preparation cancelled.".into()); }
            let (socket, punch_socket, candidates, mapping) = bind_and_gather(port)?;
            Ok(OnlinePrep { socket, punch_socket, candidates, mapping, continuation, attestation })
        })();
        let _ = tx.send(res);
    });
    PendingPrep { intent, owner: None, generation: 0, started: Instant::now(), rx, _cancel: cancel }
}

/// Ask the persona to sign the kind-30420 over this install's runtime key. Kept by the game loop
/// once the preparation is still current ([`keep_attestation`]).
///
/// The bunker round-trip is the only online step, and it is `async` only
/// because `NostrSigner` is; a current-thread runtime on this worker is the
/// same shape `native_join_sign_driver` already uses for the join signature.
fn mint_attestation(
    session: &signet_nip46_client::BunkerSession,
    runtime: &nostr::PublicKey,
) -> Result<nostr::Event, String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("could not start the signer runtime: {e}"))?;
    let ev = rt.block_on(crate::runtime_identity::mint_player_attestation(
        session,
        runtime,
        nostr::Timestamp::now(),
        crate::runtime_identity::PLAYER_DELEGATION_DAYS,
    ))?;
    Ok(ev)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// S11b G2 (S12a-08, thread churn): nothing to let go starts no thread; something to let go is let go on
    /// one.
    #[test]
    fn retiring_nothing_starts_no_thread() {
        let before = retire_spawns();
        retire(None::<Vec<u8>>);
        assert_eq!(retire_spawns(), before, "retiring nothing started a thread");
        retire(Some(vec![1u8]));
        assert_eq!(retire_spawns(), before + 1, "something to let go is let go on a thread");
    }

    /// Review fix D-R14: the player cancels while the phone is being asked to sign. The answer
    /// that arrives afterwards is lost with the preparation: nothing is written to this install's
    /// attestation file. Control: a preparation the game loop still wants keeps what it carries.
    #[test]
    fn a_late_phone_answer_after_a_cancel_writes_nothing() {
        let keys = nostr::Keys::generate();
        let ev = nostr::EventBuilder::new(nostr::Kind::Custom(30420), "attestation").sign_with_keys(&keys).unwrap();
        let id = ev.id.to_hex();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let (answered_tx, answered_rx) = std::sync::mpsc::channel::<()>();
        let late = ev.clone();
        let mint: Mint = Box::new(move || {
            let _ = release_rx.recv();
            let _ = answered_tx.send(());
            Ok(late)
        });
        let pending = spawn_with(OnlineIntent::Host { folder: "__r4b_cancelled_prep".to_string() }, 0, Some(mint));
        // Cancelled while the phone is asked.
        drop(pending);
        release_tx.send(()).unwrap();
        answered_rx.recv_timeout(Duration::from_secs(20)).expect("the phone answers, late");
        let path = crate::runtime_identity::attestation_path();
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            let written = std::fs::read_to_string(&path).is_ok_and(|s| s.contains(&id));
            assert!(!written, "a late answer writes nothing");
            std::thread::sleep(Duration::from_millis(20));
        }

        // Control: what a current preparation carries is kept, once.
        let dir = std::env::temp_dir().join(format!("r4b-keep-attestation-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut prep = OnlinePrep {
            punch_socket: socket.try_clone().unwrap(),
            socket,
            candidates: Vec::new(),
            mapping: None,
            continuation: None,
            attestation: Some(ev),
        };
        let publication = crate::signet::native_signer::publication_for_test();
        let checked = crate::signet::native_signer::Checked::on(publication, publication.generation());
        // Review fix D-R18: a sign-in published after the game's last look, as the write begins,
        // writes nothing.
        let signer = keys.public_key().to_hex();
        publication.before_commit_for_test("attestation", move || {
            publication.publish(crate::signet::native_signer::Binding {
                owner: signer,
                session: None,
                provenance: crate::signet::native_signer::Provenance::Challenged,
            })
        });
        assert_eq!(keep_attestation_at(&mut prep, &dir.join("a.json"), checked), Err(KeepRefused::SignInChanged));
        assert!(!dir.join("a.json").exists(), "a sign-in published as it was written: nothing written");
        let checked = crate::signet::native_signer::Checked::on(publication, publication.generation());
        keep_attestation_at(&mut prep, &dir.join("a.json"), checked).unwrap();
        assert!(std::fs::read_to_string(dir.join("a.json")).unwrap().contains(&id), "kept");
        assert!(prep.attestation.is_none(), "taken out of the preparation");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Review fix D-R25: an attestation is kept only if the owner signed in (as checked) signed it.
    /// One signed by another persona (a session paired for somebody else, bound to this owner)
    /// writes nothing and stays out of the file. Control: the owner's own is kept.
    #[test]
    fn an_attestation_signed_by_another_persona_is_not_kept() {
        let (owner, other) = (nostr::Keys::generate(), nostr::Keys::generate());
        let attest = |by: &nostr::Keys| nostr::EventBuilder::new(nostr::Kind::Custom(30420), "").sign_with_keys(by).unwrap();
        let dir = std::env::temp_dir().join(format!("r6-keep-attestation-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut prep = OnlinePrep {
            punch_socket: socket.try_clone().unwrap(),
            socket,
            candidates: Vec::new(),
            mapping: None,
            continuation: None,
            attestation: Some(attest(&other)),
        };
        let publication = crate::signet::native_signer::publication_for_test();
        publication.publish(crate::signet::native_signer::Binding {
            owner: owner.public_key().to_hex(),
            session: None,
            provenance: crate::signet::native_signer::Provenance::OfflineCache,
        });
        let checked = crate::signet::native_signer::Checked::on(publication, publication.generation());
        assert_eq!(keep_attestation_at(&mut prep, &dir.join("a.json"), checked), Err(KeepRefused::WrongSigner));
        assert!(!dir.join("a.json").exists(), "nothing written");
        prep.attestation = Some(attest(&owner));
        keep_attestation_at(&mut prep, &dir.join("a.json"), checked).unwrap();
        assert!(dir.join("a.json").exists(), "control: the owner's own is kept");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// REGRESSION (whole-branch review, IMPORTANT 5). The join used to publish
    /// its offer to whatever relays THIS machine had configured, ignoring the
    /// list the invite carried — so two players with different relay settings
    /// could never reach each other, and the failure read "they didn't answer".
    #[test]
    fn an_invite_s_relays_are_what_a_join_publishes_to() {
        let invite = vec!["wss://relay.trotters.cc".to_string(), "wss://b.example".to_string()];
        let settings = vec!["wss://mine.example".to_string()];
        assert_eq!(join_relays(&invite, &settings), invite);
    }

    #[test]
    fn a_contact_call_carries_no_invite_so_the_settings_stand() {
        let settings = vec!["wss://mine.example".to_string()];
        assert_eq!(join_relays(&[], &settings), settings);
    }

    #[test]
    fn the_join_intent_carries_the_invite_s_relays() {
        let relays = vec!["wss://relay.trotters.cc".to_string()];
        let intent = OnlineIntent::Join {
            host_runtime: [1; 32],
            chosen_host: [3; 32],
            bearer: Some([2; 16]),
            invite: None,
            display_name: "Rowan".to_string(),
            relays: relays.clone(),
            via_gate: false,
        };
        match intent {
            OnlineIntent::Join { relays: carried, .. } => assert_eq!(carried, relays),
            other => panic!("expected a join, got {other:?}"),
        }
    }

    /// REGRESSION (whole-branch review, IMPORTANT 6). The host path only asked
    /// whether an attestation existed, and the join path asked nothing — so
    /// after a persona switch this machine signed offers as somebody the peer
    /// had never heard of, the peer dropped them in silence, and the player was
    /// told "they didn't answer".
    #[test]
    fn a_persona_switch_is_named_rather_than_looking_like_no_answer() {
        assert_eq!(persona_link(Some([1; 32]), &[1; 32]), Ok(()));
        assert_eq!(persona_link(Some([2; 32]), &[1; 32]), Err(PERSONA_MISMATCH));
        assert_eq!(persona_link(None, &[1; 32]), Err(NOT_LINKED));
    }

    /// The game runs on a phone too: no line a player reads calls the machine "this computer".
    #[test]
    fn no_online_line_calls_the_device_a_computer() {
        let mut lines = vec![AWAITING_TAP.to_string(), NO_SIGNER.to_string(), NOT_LINKED.to_string(), PERSONA_MISMATCH.to_string()];
        for attested in [false, true] {
            lines.extend(crate::friends_ui::host_online_state(true, attested).note.map(str::to_string));
        }
        for kind in [std::io::ErrorKind::AddrInUse, std::io::ErrorKind::PermissionDenied] {
            lines.push(crate::lan_host::describe_bind_error(&std::io::Error::from(kind), 4242));
        }
        lines.push(crate::handover::live::copy::UNLISTED_ABORT.to_string());
        lines.push(crate::handover::live::copy::UNLISTED_IMPORT.to_string());
        lines.push(crate::handover::live::copy::HANDOVER_ELSEWHERE.to_string());
        for line in &lines {
            assert!(!line.to_lowercase().contains("computer"), "a line still says computer: {line:?}");
        }
        assert!(lines.len() >= 9);
    }

    #[test]
    fn the_mismatch_line_is_verbatim_and_says_what_to_press() {
        assert_eq!(
            PERSONA_MISMATCH,
            "This device is linked to a different persona — press Host online to relink."
        );
        assert!(NOT_LINKED.contains("Host online"), "both lines name the same button");
    }

    #[test]
    fn a_guest_is_blocked_and_told_to_sign_in() {
        assert_eq!(
            readiness(false, false, true),
            Readiness::Blocked(NOT_SIGNED_IN)
        );
        // Signed out beats everything else — an attestation on disk from a
        // previous persona must not let a guest host as them.
        assert_eq!(
            readiness(false, true, true),
            Readiness::Blocked(NOT_SIGNED_IN)
        );
    }

    #[test]
    fn the_first_time_asks_the_phone_rather_than_refusing() {
        // Spec §5.1 step 2: the attestation is minted BY pressing the button.
        // Refusing here would be a dead end nobody could ever leave.
        assert_eq!(readiness(true, false, true), Readiness::NeedsAttestation);
    }

    #[test]
    fn an_unattested_install_with_no_signer_says_so_instead_of_hanging() {
        match readiness(true, false, false) {
            Readiness::Blocked(msg) => {
                assert!(msg.contains("phone"), "{msg}");
                assert!(!msg.contains("attestation"), "plain words, not jargon: {msg}");
            }
            other => panic!("expected a blocked reason, got {other:?}"),
        }
    }

    #[test]
    fn an_attested_install_goes_straight_on() {
        assert_eq!(readiness(true, true, true), Readiness::Ready);
        // The signer is irrelevant once the attestation is on disk — hosting
        // after that needs no phone at all.
        assert_eq!(readiness(true, true, false), Readiness::Ready);
    }

    #[test]
    fn a_worker_that_dies_without_answering_is_reported_not_swallowed() {
        let (tx, rx) = std::sync::mpsc::channel::<Result<OnlinePrep, String>>();
        drop(tx);
        let mut pending = PendingPrep {
            owner: None,
            generation: 0,
            intent: OnlineIntent::Host { folder: "Ivy's Hollow".to_string() },
            started: Instant::now(),
            rx,
            _cancel: CancelPrep::default(),
        };
        match pending.take_ready() {
            Some(Err(msg)) => assert!(msg.contains("Try again"), "{msg}"),
            other => panic!("a dead worker must surface, got {:?}", other.is_some()),
        }
    }

    #[test]
    fn a_preparation_still_running_reports_nothing_yet() {
        let (_tx, rx) = std::sync::mpsc::channel::<Result<OnlinePrep, String>>();
        let mut pending = PendingPrep {
            owner: None,
            generation: 0,
            intent: OnlineIntent::Join {
                host_runtime: [1; 32],
                chosen_host: [3; 32],
                bearer: None,
                invite: None,
                display_name: "Rowan".to_string(),
                relays: Vec::new(),
                via_gate: false,
            },
            started: Instant::now(),
            rx,
            _cancel: CancelPrep::default(),
        };
        assert!(pending.take_ready().is_none());
    }

    #[test]
    fn a_preparation_past_its_deadline_gives_up_with_something_readable() {
        let (_tx, rx) = std::sync::mpsc::channel::<Result<OnlinePrep, String>>();
        let mut pending = PendingPrep {
            owner: None,
            generation: 0,
            intent: OnlineIntent::Host { folder: "W".to_string() },
            started: Instant::now() - (PREP_DEADLINE + Duration::from_secs(1)),
            rx,
            _cancel: CancelPrep::default(),
        };
        match pending.take_ready() {
            Some(Err(msg)) => assert_eq!(msg, PREP_TIMED_OUT),
            _ => panic!("the deadline must fire"),
        }
    }

    #[test]
    fn a_fresh_mapping_is_not_due_until_a_renewal_interval_has_passed() {
        let t0 = Instant::now();
        let s = LeaseSchedule::new(t0);
        assert!(!s.due(t0), "map_port has just asserted it");
        assert!(!s.due(t0 + crate::nat::upnp::RENEW_EVERY - Duration::from_secs(1)));
        assert!(s.due(t0 + crate::nat::upnp::RENEW_EVERY));
    }

    #[test]
    fn a_renewal_that_worked_pushes_the_next_one_a_full_interval_out() {
        let t0 = Instant::now();
        let mut s = LeaseSchedule::new(t0);
        let t1 = t0 + crate::nat::upnp::RENEW_EVERY;
        s.succeeded(t1);
        assert!(!s.due(t1));
        assert!(s.due(t1 + crate::nat::upnp::RENEW_EVERY));
    }

    #[test]
    fn a_refused_renewal_is_retried_long_before_the_lease_would_lapse() {
        // A busy router must not cost the player their reachability for an
        // hour, but it must not be asked again on the very next frame either.
        let t0 = Instant::now();
        let mut s = LeaseSchedule::new(t0);
        let t1 = t0 + crate::nat::upnp::RENEW_EVERY;
        s.failed(t1);
        assert!(!s.due(t1), "not on the next frame");
        assert!(s.due(t1 + RENEW_RETRY_AFTER));
        assert!(
            RENEW_RETRY_AFTER < crate::nat::upnp::RENEW_EVERY,
            "a retry that waits a whole interval is not a retry"
        );
        assert!(
            (RENEW_RETRY_AFTER.as_secs() as u32) < crate::nat::upnp::LEASE_SECS,
            "the retry must land while the lease is still live"
        );
    }

    #[test]
    fn every_line_this_module_shows_stays_off_the_red_lines() {
        for line in [
            AWAITING_TAP,
            PREPARING,
            PREP_TIMED_OUT,
            NOT_SIGNED_IN,
            NO_SIGNER,
            NOT_LINKED,
            PERSONA_MISMATCH,
        ] {
            let lower = line.to_lowercase();
            for banned in [
                "browse", "discover", "directory", "server list", "public",
                "social network", "chat platform",
            ] {
                assert!(!lower.contains(banned), "copy must not say {banned:?}: {line}");
            }
            let money = crate::copy_lint::banned_in(line, crate::copy_lint::BANNED_MONEY_WORDS);
            assert!(money.is_empty(), "copy must not say {money:?}: {line}");
        }
    }
}
