//! Recipient session. A Propose read from the joined connection is checked
//! against the host this client VERIFIED when it joined (never against what
//! the frame claims) before any consent is shown; the joined `RemoteClient`
//! keeps playing meanwhile, and a Decline goes back over it. On explicit
//! consent the session takes the connection out of the `RemoteClient`
//! (parked, not closed), so leaving the joined world cannot touch it, then
//! verifies the signed offer against its own fresh challenge, imports into
//! a fresh non-overwriting inactive directory, makes it durable, binds a
//! latched listener, and only then persists and sends Ready. Before Ready an
//! abort hands the connection (with any gameplay that arrived meanwhile)
//! back, so play continues. No gameplay admission or advertisement here.
#[path = "recipient_personal.rs"]
mod personal_control;
#[path = "recipient_park.rs"]
mod parking;
use super::bearer::Bearer;
use super::eligibility::Refusal;
use super::listener::LatchedListener;
use super::wire::{Frame, acceptance_content, prepared_ack_content, prepared_ack_proof, root_lineage, source_agreement_content};
use crate::handover::{
    Id,
    certificate::Core,
    crypto::{self, Verified, VerifiedPrepared},
    stored::Route,
    checkpoint::{AdmittedManifest, DurableCheckpoint, Import, ImportBoundary, ImportObserver, OfferContext},
    context::RootContext,
    durable::MarkerStore,
    phase::{Authority, Receiver},
    stream::Chunk,
};
use crate::transport::ClientTransport;
use nostr::{Event, EventBuilder, JsonUtil, Keys, Kind, PublicKey, Timestamp, ToBech32};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};

/// A real socket is mandatory in the game. Renderer-free session tests can
/// explicitly exercise the two installations without opening a listener.
pub(crate) enum Reservation {
    Network(std::net::UdpSocket),
    #[cfg(test)]
    Offline,
}

impl From<std::net::UdpSocket> for Reservation {
    fn from(socket: std::net::UdpSocket) -> Self {
        Self::Network(socket)
    }
}

/// M1: what the import worker hands back: its generation, the transfer it
/// imported, and the durable checkpoint (or why not).
/// The import's lock refused as a plain line.
fn lock_refusal(e: super::world_lock::LockError) -> Refusal {
    match e {
        // CP17 review MEDIUM-1: no file locking here, no handover.
        super::world_lock::LockError::Unsupported => Refusal(super::copy::NO_FILE_LOCKING),
        super::world_lock::LockError::Missing => Refusal(super::copy::IMPORT_VANISHED),
        _ => Refusal("The handover record couldn't be stored safely on this device."),
    }
}

/// CP19 (CP18 review MEDIUM-2): with the import's handover lock, taken by
/// the worker right after the import folder appears (its rename).
/// CP23: and the import's own lock (the sibling `<import>.lock`, taken
/// before that rename), or why it couldn't be taken.
type ImportResult = (u64, Id, crate::handover::Result<DurableCheckpoint>, Option<super::world_lock::LiveLock>, ImportLock);
type ImportLock = Result<super::world_lock::LiveLock, Option<super::world_lock::LockError>>;

/// M1: who cleans up a cancelled import. The worker decides under this lock:
/// a worker that sees `cancelled` discards its own inert import; once it has
/// set `finished` (or died) the session discards on abort instead.
#[derive(Default)]
struct ImportFence {
    cancelled: bool,
    finished: bool,
}
/// Stops the import at its next file boundary once cancelled.
struct CancelImport {
    fence: Arc<Mutex<ImportFence>>,
    /// CP23 (DECIDED, coordinator 2026-10-13): the import's lock, the
    /// sibling file `<imports>/<folder>.lock` (never inside a folder that is
    /// renamed while held), taken BEFORE the rename that makes the import
    /// visible, so no moment exists where another copy of the game's inert
    /// sweep sees an unlocked import. Not taken: the import stops before
    /// the rename (nothing appears) and the session refuses with the lock's
    /// plain line. CP24: the session's lock, taken before `mark`, arrives
    /// here already held; the take at `BeforeRename` is only a fallback.
    lock: ImportLock,
    imports: PathBuf,
    folder: String,
    /// Tests: run at the Renamed boundary (another process's sweep there).
    #[cfg(test)]
    at_renamed: Option<RenamedProbe>,
}
#[cfg(test)]
type RenamedProbe = Box<dyn FnMut(ImportBoundary, &Path) + Send>;
impl ImportObserver for CancelImport {
    fn reached(&mut self, boundary: ImportBoundary, path: &Path) -> std::io::Result<()> {
        if self.fence.lock().map(|g| g.cancelled).unwrap_or(true) {
            return Err(std::io::Error::other("handover import cancelled"));
        }
        match boundary {
            ImportBoundary::BeforeRename if self.lock.is_err() => {
                self.lock = super::world_lock::acquire_import(&self.imports, &self.folder, true).map_err(Some);
                if self.lock.is_err() {
                    return Err(std::io::Error::other("the import's lock couldn't be taken"));
                }
            }
            _ => {}
        }
        // Tests: another process's sweep just before (with the lock held)
        // and just after the rename.
        #[cfg(test)]
        if matches!(boundary, ImportBoundary::BeforeRename | ImportBoundary::Renamed)
            && let Some(probe) = self.at_renamed.as_mut()
        {
            probe(boundary, path);
        }
        let _ = path;
        Ok(())
    }
}

/// The host this client verified when it joined: the persona from its
/// verified answer and the runtime it connected to (online play's
/// invitation `k=` or the contact's attested runtime). A join that verified
/// no host identity cannot receive a handover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JoinedHost {
    pub persona: [u8; 32],
    pub runtime: [u8; 32],
}

/// What the player is asked to accept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposal {
    pub transfer: Id,
    pub world_name: String,
    /// Equal to the npub of the host this client verified (checked).
    pub source_npub: String,
    challenge: Id,
    root: RootContext,
    lineage: Id,
    authority: Authority,
}

/// The player's explicit consent to exactly this proposal. Only the consent
/// caller constructs it; nothing accepts on a timer or by default.
pub struct RecipientConsent {
    pub transfer: Id,
    pub world_name: String,
    pub source_npub: String,
}

pub struct RecipientIdentity {
    pub runtime: Keys,
    pub attestation: Event,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecipientStage {
    AwaitingConsent,
    /// Consent sent; the actual normal client receives/applies through the fence.
    Draining,
    Accepted,
    Receiving,
    /// M1: every byte arrived; the import (extract, sync, verify, rename)
    /// runs on a worker while the frame, Cancel and the heartbeat go on.
    Importing,
    /// Durable checkpoint, latched listener and persisted Ready: inert.
    Ready,
    /// The disclosed bearer verified against the source's Prepared, which
    /// is now durable here WITH the bearer (CP10, HIGH-2: the Prepared
    /// receipt in the import's own `handover/`, inert marker cleared) and
    /// acknowledged. From here the import is never deleted, and the wait for
    /// Committed is the persisted "awaiting Committed" state: the stall, the
    /// 15-minute cap and a closed link no longer end it (the process-wide
    /// resumer carries it, and the start-up scan resumes it). Only the
    /// source's authenticated pre-retirement Abort quarantines it.
    Prepared,
    /// CP10: the Activated record (with the bearer, H3) is durable: the
    /// Committed was found, opened and witnessed. The handover finished.
    Activated,
    Aborted(&'static str),
    /// Ended after Prepared: the import, its markers and the received
    /// world are kept untouched (M-2), never deleted, never opened.
    Quarantined(&'static str),
}

/// Gameplay packets parked while the session holds the connection, handed
/// back to the joined client on a pre-Ready abort. Past this the joined
/// session can't be resumed faithfully and the player rejoins instead.
pub const PARKED_BYTES: usize = 4 * 1024 * 1024;

pub struct RecipientSession {
    link: Option<Box<dyn ClientTransport>>,
    personal_binding: Option<crate::remote_client::personal_control::PersonalParkBinding>,
    draining: Option<parking::Wait>,
    parked: VecDeque<Vec<u8>>,
    parked_bytes: usize,
    parked_overflow: bool,
    stage: RecipientStage,
    identity: RecipientIdentity,
    persona: [u8; 32],
    imports: PathBuf,
    /// CP10: the import's own working world `handover/` (set once the import
    /// is durable, before Ready): Ready, the Prepared receipt with the
    /// bearer, Activated, and the quarantine record.
    markers: Option<MarkerStore>,
    proposal: Proposal,
    challenge: Id,
    acceptance: String,
    socket: Option<Reservation>,
    manifest: Vec<u8>,
    import: Option<Import>,
    received: u64,
    expected: u64,
    core: Option<Core>,
    checkpoint: Option<DurableCheckpoint>,
    listener: Option<LatchedListener>,
    receiver: Option<Receiver>,
    /// L2: when the host was last heard from (consent onwards).
    last_heard: u64,
    /// M1: the import worker's fence, result channel and thread.
    import_generation: u64,
    import_fence: Option<Arc<Mutex<ImportFence>>>,
    import_rx: Option<mpsc::Receiver<ImportResult>>,
    import_worker: Option<std::thread::JoinHandle<()>>,
    last_beat: u64,
    #[cfg(test)]
    import_hold: Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>,
    #[cfg(test)]
    renamed_probe: Option<RenamedProbe>,
    /// P4: when this player consented; the whole operation must reach
    /// Activated within `source::OPERATION_SECS` of it.
    consented_at: u64,
    /// L5: the joined session's router lease (UPnP), moved in at consent so
    /// leaving the joined world can't release a mapping this link may use.
    lease: Option<Box<dyn HeldLease>>,
    /// P2: the bearer the source disclosed after Ready (held only here and,
    /// once activated, in the world's Activated record).
    bearer: Option<Bearer>,
    /// The verified Prepared (exact event) this machine persisted.
    prepared: Option<(Event, VerifiedPrepared)>,
    /// CP10: the awaiting-Committed wait was handed to a resumer.
    activation_handed: bool,
    /// CP13 (D2): set the moment the PreparedAck starts to leave. From then
    /// on the recipient never aborts on its own (the source may already have
    /// retired): a Cancel, leave or failure hands the wait to the resumer,
    /// never sends Abort and never quarantines.
    ack_started: bool,
    /// Test only: `inert::clear` fails after the receipt persisted (CP10
    /// review MEDIUM-3 (A)).
    #[cfg(test)]
    pub(crate) test_fail_inert_clear: bool,
    /// CP10: the last second the Activated record was looked for, and the
    /// last second a hand-off was tried.
    activation_checked: u64,
    hand_tried: u64,
    /// CP12 (CP10 review LOW-2): the resumer this session hands its wait
    /// for Committed to (the game: the process's one). `None` hands nothing
    /// (a session a test drives by hand).
    resumer: Option<super::resumer::Resumer>,
    /// CP17 (CP15 review LOW-3): the import's handover lock, taken before
    /// the Prepared receipt is written and held (with the resumer job that
    /// takes over the wait, which shares it) until Activated or quarantine.
    live_lock: Option<super::world_lock::LiveLock>,
    /// CP23: the import's own lock (sibling `<import>.lock`), from before
    /// the import appeared; handed to the resumer with the wait, so it is
    /// held to Activated or quarantine.
    import_lock: Option<super::world_lock::LiveLock>,
    /// CP23: why the worker couldn't take it (the refusal's plain line).
    import_lock_error: Option<super::world_lock::LockError>,
}

/// L5: a router mapping the joined session asked for (native: the UPnP
/// `LeaseKeeper`). The session renews it while it holds the link and gives
/// it back to the router when the session ends without returning it.
pub trait HeldLease {
    fn renew(&mut self);
    fn give_back(self: Box<Self>);
    /// Review LOW-7: at process exit a detached release would not outlive
    /// `main`; give it back within `grace` on this thread instead.
    fn give_back_within(self: Box<Self>, grace: std::time::Duration);
    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any>;
}

impl Drop for RecipientSession {
    fn drop(&mut self) {
        if let Some(lease) = self.lease.take() {
            lease.give_back();
        }
    }
}

fn npub(key: [u8; 32]) -> String {
    PublicKey::from_slice(&key).ok().and_then(|k| k.to_bech32().ok()).unwrap_or_default()
}

/// The Handover payload of a packet (`None`: some other packet).
pub fn handover_payload(packet: &[u8]) -> Option<&[u8]> {
    match crate::protocol::deserialize_header(packet) {
        Some((crate::protocol::PacketType::Handover, bytes)) => Some(bytes),
        _ => None,
    }
}

fn packet(f: &Frame) -> Option<Vec<u8>> {
    let bytes = f.encode().ok()?;
    let mut p = vec![crate::protocol::PacketType::Handover as u8];
    p.extend_from_slice(&bytes);
    Some(p)
}

impl RecipientSession {
    /// A Propose read from the joined connection. Checked before any consent
    /// is shown: the invitation it names must be the host this client
    /// verified (runtime and persona), the npub it shows must be that
    /// persona's, and its lineage the one that invitation derives.
    #[cfg(test)]
    pub fn propose(
        payload: &[u8],
        host: JoinedHost,
        identity: RecipientIdentity,
        imports: PathBuf,
        now: u64,
    ) -> Result<Self, Refusal> {
        Self::propose_with_authority(payload, host, identity, imports, now, None)
    }

    pub(crate) fn propose_with_authority(
        payload: &[u8], host: JoinedHost, identity: RecipientIdentity, imports: PathBuf, now: u64,
        continuation: Option<&super::continuation::Resolved>,
    ) -> Result<Self, Refusal> {
        let Ok(Frame::Propose {
            transfer, world_name, source_npub, challenge, root_runtime, root_persona, root_expiry, root_relays, lineage,
        }) = Frame::decode(payload)
        else {
            return Err(Refusal("The host's handover proposal was malformed."));
        };
        let root = RootContext::new(root_runtime, &root_persona, root_expiry, &root_relays, now)
            .map_err(|_| Refusal("The host's invitation is not valid."))?;
        if challenge == [0; 16] || transfer == [0; 16] {
            return Err(Refusal("The host's proposal was malformed."));
        }
        // The 2026-12 security review: after its ack the recipient checks the host's relays for the
        // finished handover, and never contacts one on its own network; with no other relay it could
        // never finish, so nothing is handed over.
        if root.relays().iter().all(|r| crate::handover::context::private_relay_host(r)) {
            return Err(Refusal(super::copy::PRIVATE_RELAYS_ONLY));
        }
        let authority = match continuation {
            Some(resolved) if resolved.root == root && now <= resolved.expiry() => resolved.authority(),
            Some(_) => return Err(Refusal("The proposal changed the original invitation authority.")),
            None => Authority::root(&root, lineage),
        }.map_err(|_| Refusal("The original invitation authority didn't verify."))?;
        if authority.runtime() != host.runtime || authority.persona() != host.persona || source_npub != npub(host.persona) {
            return Err(Refusal("This handover doesn't come from the host you joined."));
        }
        if lineage != root_lineage(&root) {
            return Err(Refusal("The host's proposal names the wrong world history."));
        }
        let persona = crate::runtime_identity::verify_player_attestation(
            &identity.attestation,
            &identity.runtime.public_key(),
            Timestamp::from(now),
        )
        .map_err(|_| Refusal("Your device's sign-in link has expired."))?
        .to_bytes();
        Ok(Self {
            link: None,
            personal_binding: None,
            draining: None,
            parked: VecDeque::new(),
            parked_bytes: 0,
            parked_overflow: false,
            stage: RecipientStage::AwaitingConsent,
            identity,
            persona,
            imports,
            markers: None,
            proposal: Proposal { transfer, world_name, source_npub, challenge, root, lineage, authority },
            challenge: [0; 16],
            acceptance: String::new(),
            socket: None,
            manifest: Vec::new(),
            import: None,
            received: 0,
            expected: 0,
            core: None,
            checkpoint: None,
            listener: None,
            receiver: None,
            last_heard: now,
            import_generation: 0,
            import_fence: None,
            import_rx: None,
            import_worker: None,
            last_beat: now,
            #[cfg(test)]
            import_hold: None,
            #[cfg(test)]
            renamed_probe: None,
            consented_at: now,
            lease: None,
            bearer: None,
            prepared: None,
            activation_handed: false,
            ack_started: false,
            #[cfg(test)]
            test_fail_inert_clear: false,
            resumer: None,
            live_lock: None,
            import_lock: None,
            import_lock_error: None,
            activation_checked: 0,
            hand_tried: 0,
        })
    }

    /// Test builds (CP15): whether the source's bearer frame arrived.
    #[cfg(test)]
    pub fn bearer_received(&self) -> bool {
        self.bearer.is_some()
    }
    pub fn stage(&self) -> RecipientStage {
        self.stage
    }
    pub fn proposal(&self) -> &Proposal {
        &self.proposal
    }
    #[cfg_attr(not(test), expect(dead_code, reason = "Retained handover proof utility; the live controller uses its checked adapter"))]
    pub fn checkpoint(&self) -> Option<&DurableCheckpoint> {
        self.checkpoint.as_ref()
    }
    #[cfg_attr(not(test), expect(dead_code, reason = "Retained handover proof utility; the live controller uses its checked adapter"))]
    pub fn listener(&self) -> Option<&LatchedListener> {
        self.listener.as_ref()
    }
    /// No gameplay before Activated, a later boundary.
    pub fn gameplay_admitted(&self) -> bool {
        self.receiver.as_ref().is_some_and(|r| r.gameplay_admitted())
    }

    fn send(&self, f: &Frame) {
        if let (Some(link), Some(p)) = (&self.link, packet(f)) {
            link.send_to_server(&p);
        }
    }
    fn transfer(&self) -> Id {
        self.proposal.transfer
    }

    /// P3: before Prepared the import is inert and this session's own: an
    /// abort drops the import (its Drop removes pre-rename scratch) and
    /// discards exactly this transfer's marked import, its Ready marker and
    /// the inert marker (`inert::discard`). From Prepared on nothing is
    /// deleted (quarantine); Activated is never touched. The connection
    /// stays with the session for `return_link`.
    ///
    /// CP13 (D2, CP10 review MEDIUM-3): once the ack has started to leave,
    /// nothing here aborts: the wait goes to the resumer, and only the
    /// source's Committed or Aborted ends it (no Abort is sent, nothing is
    /// quarantined). Before the ack, a receipt that may be on disk (it
    /// persisted, or its persist returned `UncertainDurability`) is
    /// quarantined locally and then removed (safe: the source can't retire
    /// without the ack).
    pub fn abort(&mut self, why: &'static str) {
        if matches!(self.stage, RecipientStage::Aborted(_) | RecipientStage::Quarantined(_) | RecipientStage::Activated) {
            return;
        }
        if self.ack_started {
            self.hand_off_wait();
            self.stage = RecipientStage::Quarantined(why);
            return;
        }
        self.send(&Frame::Abort { transfer: self.transfer(), aborted: None });
        self.import = None;
        self.listener = None;
        self.socket = None;
        // M1: fence off a running import worker; if it hasn't finished it
        // discards its own import when it sees the cancel.
        self.import_generation += 1;
        // CP23 (CP19 review LOW-2): a finished worker's unread locks go
        // before the discard below.
        if let Some(rx) = self.import_rx.take() {
            while rx.try_recv().is_ok() {}
        }
        let worker_cleans = self.import_fence.take().is_some_and(|f| {
            let mut g = f.lock().unwrap_or_else(|e| e.into_inner());
            g.cancelled = true;
            !g.finished
        });
        let t = self.transfer();
        let receipt_on_disk = self.receiver.as_ref().is_some_and(|r| r.stage() != crate::handover::phase::ReceiverStage::Ready)
            || self.markers.as_ref().is_some_and(|m| match m.read(crate::handover::durable::MarkerKind::Prepared, t) {
                Ok(Some(mut b)) => {
                    zeroize::Zeroize::zeroize(&mut b);
                    true
                }
                Ok(None) => false,
                Err(_) => true,
            });
        if receipt_on_disk {
            // (A)/(B): the quarantine record first, then the receipt (and
            // its bearer) goes. If the quarantine record can't be written the
            // receipt stays, and the source's published Aborted ends it.
            let quarantined = match (self.receiver.as_mut(), self.markers.as_ref()) {
                (Some(r), Some(m)) => r.quarantine(m).is_ok(),
                _ => false,
            };
            if !quarantined {
                log::warn!("handover: the quarantine record couldn't be stored; the receipt is kept until the sender's abort is read");
            } else if self.markers.as_ref().is_some_and(|m| m.remove(crate::handover::durable::MarkerKind::Prepared, t).is_err()) {
                log::warn!("handover: the quarantined receipt couldn't be removed; no resumer adopts it");
            }
            self.stage = RecipientStage::Quarantined(why);
            return;
        }
        let inert = self.receiver.as_ref().is_none_or(|r| r.stage() == crate::handover::phase::ReceiverStage::Ready);
        if inert && !worker_cleans {
            self.checkpoint = None;
            self.receiver = None;
            // An unmarked import is never touched; a failed discard is left
            // for the next sweep (the marker still names it). CP17 review
            // LOW-8: the session's own lock handle inside the import goes
            // first (Windows can't delete a folder with a handle open).
            self.live_lock = None;
            self.import_lock = None;
            let _ = super::inert::discard(&self.imports, self.transfer());
        }
        // CP12 (CP10 review LOW-2): past the durable receipt the wait for
        // Committed outlives this session: it goes to the resumer now.
        if !inert {
            self.hand_off_wait();
        }
        // M-2: after Prepared nothing is deleted: the session ends quarantined.
        self.stage = if inert { RecipientStage::Aborted(why) } else { RecipientStage::Quarantined(why) };
    }
    fn fail(&mut self, r: Refusal) -> Refusal {
        self.abort(r.0);
        r
    }

    /// After an abort: the connection and the gameplay that arrived while
    /// the session held it, oldest first, for the joined client to resume
    /// with. `None` if gameplay overflowed the parked bound (the player
    /// rejoins instead) or the connection already closed.
    /// L5: hold the joined session's router lease for as long as this
    /// session holds the link.
    pub fn hold_lease(&mut self, lease: Box<dyn HeldLease>) {
        self.lease = Some(lease);
    }
    #[cfg_attr(not(test), expect(dead_code, reason = "Retained handover proof utility; the live controller uses its checked adapter"))]
    pub fn holds_lease(&self) -> bool {
        self.lease.is_some()
    }
    /// Review LOW-7: at exit, give the held lease back within `grace`.
    pub fn release_lease_within(&mut self, grace: std::time::Duration) {
        if let Some(lease) = self.lease.take() {
            lease.give_back_within(grace);
        }
    }
    /// Test hook: send a control frame over the held link.
    #[cfg(test)]
    pub fn test_send(&self, f: &Frame) {
        self.send(f);
    }
    /// The lease back, for a joined session that gets its link back.
    pub fn take_lease(&mut self) -> Option<Box<dyn HeldLease>> {
        self.lease.take()
    }

    pub fn return_link(&mut self) -> Option<(Box<dyn ClientTransport>, VecDeque<Vec<u8>>)> {
        if !matches!(self.stage, RecipientStage::Aborted(_) | RecipientStage::Quarantined(_)) {
            return None;
        }
        let link = self.link.take()?;
        if self.parked_overflow || link.is_closed() {
            return None;
        }
        self.parked_bytes = 0;
        Some((link, std::mem::take(&mut self.parked)))
    }

    /// Low-level held-session fixture support. The production UI enters normal
    /// Draining and proves the actual installed attachment before park instead.
    #[cfg(test)]
    pub fn consent(
        &mut self,
        c: RecipientConsent,
        listen: std::net::UdpSocket,
        link: Box<dyn ClientTransport>,
        now: u64,
    ) -> Result<(), Refusal> {
        let accept = self.prepare_acceptance(c, listen, now)?;
        self.link = Some(link);
        self.send(&accept);
        self.stage = RecipientStage::Accepted;
        Ok(())
    }

    fn prepare_acceptance(&mut self, c: RecipientConsent,
        listen: impl Into<Reservation>, now: u64,
    ) -> Result<Frame, Refusal> {
        let p = &self.proposal;
        if self.stage != RecipientStage::AwaitingConsent
            || c.transfer != p.transfer
            || c.world_name != p.world_name
            || c.source_npub != p.source_npub
        {
            return Err(Refusal("That isn't the handover you were offered."));
        }
        let content = acceptance_content(p.transfer, p.challenge, &p.world_name, &p.source_npub);
        let acceptance = pollster::block_on(
            EventBuilder::new(Kind::Custom(crate::handover::STORED_KIND), content)
                .custom_created_at(Timestamp::from(now))
                .sign(&self.identity.runtime),
        )
        .map_err(|_| Refusal("Your consent couldn't be signed."))?
        .as_json();
        getrandom::fill(&mut self.challenge).map_err(|_| Refusal("No randomness."))?;
        let accept = Frame::Accept {
            transfer: p.transfer,
            runtime: self.identity.runtime.public_key().to_bytes(),
            attestation: self.identity.attestation.as_json(),
            acceptance: acceptance.clone(),
            challenge: self.challenge,
        };
        self.acceptance = acceptance;
        self.last_heard = now;
        self.consented_at = now;
        self.socket = Some(listen.into());
        Ok(accept)
    }

    /// Decline while still joined: the packet the caller sends over its
    /// joined connection. Only an open proposal can be declined; anything
    /// later is an abort, with its cleanup.
    pub fn decline(&mut self) -> Option<Vec<u8>> {
        if self.stage != RecipientStage::AwaitingConsent {
            self.abort("cancelled");
            return None;
        }
        self.stage = RecipientStage::Aborted("declined");
        packet(&Frame::Decline { transfer: self.transfer(), reason: super::wire::DeclineReason::Player })
    }

    pub fn pump(&mut self, now: u64) -> Result<(), Refusal> {
        if self.stage == RecipientStage::Draining {
            // The normal client owns liveness/intake, but this wait's deadline
            // must still run before this session acquires any held link.
            if let Err(error) = self.check_normal_wait(now) {
                return Err(self.fail(error));
            }
            return Ok(());
        }
        if matches!(
            self.stage,
            RecipientStage::Aborted(_) | RecipientStage::Quarantined(_) | RecipientStage::AwaitingConsent | RecipientStage::Activated
        ) {
            // CP17: Activated or ended here: this session's share of the
            // lock goes (a resumer job still waiting keeps its own).
            self.live_lock = None;
            self.import_lock = None;
            return Ok(());
        }
        if let Some(lease) = self.lease.as_mut() {
            lease.renew();
        }
        match self.take_import() {
            Ok(Some(r)) => {
                // CP23: an import stopped because its lock couldn't be taken
                // says so (`NO_FILE_LOCKING` where the folder has no file
                // locking).
                let lock_error = self.import_lock_error.take();
                if let Err(r) = r
                    .map_err(|_| lock_error.map_or(Refusal("The world couldn't be stored safely on this device."), lock_refusal))
                    .and_then(|c| self.finish(c, now))
                {
                    return Err(self.fail(r));
                }
            }
            Ok(None) => {}
            Err(r) => return Err(self.fail(r)),
        }
        if self.stage == RecipientStage::Prepared {
            return self.pump_awaiting_committed(now);
        }
        let Some(link) = &self.link else { return Ok(()) };
        if link.is_closed() {
            return Err(self.fail(Refusal("The connection to the host closed.")));
        }
        self.read_link(now)?;
        if matches!(self.stage, RecipientStage::Aborted(_) | RecipientStage::Quarantined(_)) {
            return Ok(());
        }
        // L2: mirrors the source's `STALL_SECS` in every stage that waits on
        // the host (it sends a heartbeat while it packs). Checked after the
        // link is read, so a frame already waiting is never ignored.
        if self.stage != RecipientStage::Importing && now.saturating_sub(self.last_heard) > super::source::STALL_SECS {
            return Err(self.fail(Refusal("The host stopped responding, so the handover was cancelled.")));
        }
        // P4: heartbeats keep the stall deadlines fed, so one total deadline
        // from consent to Activated bounds the whole operation.
        if !self.gameplay_admitted() && now.saturating_sub(self.consented_at) > super::source::OPERATION_SECS {
            return Err(self.fail(Refusal(super::copy::TOO_LONG)));
        }
        // M1: the import runs on a worker; the source's stall clock hears this.
        if self.stage == RecipientStage::Importing && now.saturating_sub(self.last_beat) >= super::source::HEARTBEAT_SECS {
            self.last_beat = now;
            self.send(&Frame::Notice { transfer: self.transfer(), paused: true });
        }
        Ok(())
    }

    /// CP10 (HIGH-2): past the ack. The stall, the 15-minute cap and a
    /// closed link end nothing: the wait for Committed is durable and the
    /// resumer carries it. The link is still read while it is open, so the
    /// source's authenticated pre-retirement Abort quarantines. Once a
    /// second the import's `handover/` is looked at for the Activated record.
    fn pump_awaiting_committed(&mut self, now: u64) -> Result<(), Refusal> {
        if self.link.as_ref().is_some_and(|l| !l.is_closed()) {
            self.read_link(now)?;
        }
        if self.stage == RecipientStage::Prepared && now != self.activation_checked {
            self.activation_checked = now;
            let t = self.transfer();
            if self.markers.as_ref().is_some_and(|m| m.read(crate::handover::durable::MarkerKind::Activated, t).is_ok_and(|r| r.is_some())) {
                self.stage = RecipientStage::Activated;
            }
        }
        Ok(())
    }

    /// CP12: the resumer every end path of this session hands its wait to.
    pub fn hand_waits_to(&mut self, resumer: super::resumer::Resumer) {
        self.resumer = Some(resumer);
    }

    /// CP10: at Prepared the pump hands the awaiting-Committed wait to this
    /// session's resumer (once; tried at most once a second), which outlives
    /// this session, the joined world and the window. It reads the durable
    /// receipt itself (`phase::AwaitingCommit`), never this memory.
    pub fn hand_activation(&mut self, now: u64) {
        if self.stage != RecipientStage::Prepared || self.activation_handed || self.hand_tried == now {
            return;
        }
        self.hand_tried = now;
        if !self.hand_off_wait() && !self.nothing_to_wait_for() {
            log::error!("handover: the resumer couldn't take the wait for Committed; retrying");
        }
    }

    /// CP14 (CP10 review LOW-8): the import is already Activated or
    /// quarantined, so a declined hand-off isn't a failure to log.
    fn nothing_to_wait_for(&self) -> bool {
        let Some(c) = self.checkpoint.as_ref() else { return false };
        let (d, t) = (crate::handover::live::authority::dir(&c.working_world()), hex::encode(self.transfer()));
        ["activated", "quarantined"].iter().any(|k| std::fs::symlink_metadata(d.join(format!("{k}-{t}.dat"))).is_ok())
    }

    /// CP12 (CP10 review LOW-2): hand the wait for Committed to this
    /// session's resumer, once, whenever the Prepared receipt is durable
    /// (the receiver is past Ready), whatever the session's stage: the pump
    /// at Prepared, `abort` when not inert, and every end of the session
    /// (`end_recipient`, leaving the world). A quarantined or activated
    /// import has nothing to wait for, and the resumer declines it. Returns
    /// whether the wait is held.
    pub fn hand_off_wait(&mut self) -> bool {
        if self.activation_handed {
            return true;
        }
        // CP13 (D2): keyed on the start of the ack send, not the durable
        // receipt: a receipt with no ack attempt quarantines instead.
        let (Some(resumer), Some(c), true) = (self.resumer.as_ref(), self.checkpoint.as_ref(), self.ack_started) else {
            return false;
        };
        let (t, ledger) = (self.transfer(), crate::handover::ledger::Ledger::install());
        // CP23: the import's own lock goes with the wait (held to Activated
        // or quarantine).
        self.activation_handed = resumer.adopt_import(&c.working_world(), t, &ledger, self.import_lock.clone()) || resumer.holds_import(t);
        self.activation_handed
    }
    /// CP13b (CP13 review LOW-1): the ack send has started (from here the
    /// recipient never aborts on its own).
    pub fn ack_started(&self) -> bool {
        self.ack_started
    }
    /// CP14b (CP13b review LOW-2): past the ack with no quarantine record,
    /// the wait for Committed goes on (in the resumer) after this session
    /// ends. A verified Aborted wrote the record and ended it.
    /// CP16 (CP14 review LOW-6): a quarantine record that can't be checked
    /// (`exists` errs) counts as quarantined here (`unwrap_or(true)`): the
    /// status line then fails toward the less hopeful `QUARANTINED`, though
    /// the resumer may still be waiting. Accepted: a line that undersells the
    /// wait strands no one, one that oversells it could.
    pub fn wait_continues(&self) -> bool {
        let t = self.transfer();
        self.ack_started
            && !self
                .markers
                .as_ref()
                .is_some_and(|m| m.exists(crate::handover::durable::MarkerKind::Quarantined, t).unwrap_or(true))
    }
    /// CP16 (CP14 review LOW-5): a quarantine record is PROVEN on disk (a
    /// verified Aborted wrote it, so the source has resumed). An unreadable
    /// check is not proof.
    pub fn import_quarantined(&self) -> bool {
        let t = self.transfer();
        self.markers.as_ref().is_some_and(|m| m.exists(crate::handover::durable::MarkerKind::Quarantined, t) == Ok(true))
    }
    pub fn activation_handed(&self) -> bool {
        self.activation_handed
    }

    fn read_link(&mut self, now: u64) -> Result<(), Refusal> {
        // Sealed Personal control must yield to deadlines even if a peer keeps
        // replenishing the held link. Legacy consent keeps its existing drain.
        let limit = if self.personal_binding.is_some() { 32 } else { usize::MAX };
        self.read_link_bounded(now, limit)
    }

    fn read_link_bounded(&mut self, now: u64, limit: usize) -> Result<(), Refusal> {
        let mut read = 0;
        while read < limit {
            let Some(pkt) = self.link.as_ref().and_then(|l| l.try_recv_from_server()) else { break; };
            read += 1;
            self.last_heard = now;
            let Some(bytes) = handover_payload(&pkt) else {
                // Gameplay sent before the host froze: kept for a resume.
                self.park_gameplay_packet(pkt);
                continue;
            };
            let decoded = Frame::decode(bytes);
            // CP7 review LOW-1: the packet buffer we own that carried the
            // bearer is wiped (the decoded `Bearer` wipes itself on drop).
            let mut pkt = pkt;
            if matches!(decoded, Ok(Frame::Bearer { .. })) {
                zeroize::Zeroize::zeroize(&mut pkt);
            }
            let r = decoded
                .map_err(|_| Refusal("The host sent a malformed handover message."))
                .and_then(|f| self.on_frame(f, now));
            if let Err(r) = r {
                return Err(self.fail(r));
            }
            if matches!(self.stage, RecipientStage::Aborted(_) | RecipientStage::Quarantined(_)) {
                break;
            }
        }
        Ok(())
    }

    fn on_frame(&mut self, f: Frame, now: u64) -> Result<(), Refusal> {
        if f.transfer() != self.transfer() {
            return Err(Refusal("The host mixed up two handovers."));
        }
        match (self.stage, f) {
            (stage, Frame::Abort { aborted, .. }) => {
                // CP10 + CP13b (D2): past the ack, only the source's signed
                // Aborted ends the wait, checked by the ONE verification the
                // published Aborted takes (`AwaitingCommit::aborted`): then
                // the quarantine record, and the receipt is removed. An
                // Abort without a verifying Aborted ends this session only;
                // the wait stays with the resumer.
                if stage == RecipientStage::Prepared
                    && let (Some(json), Some(m)) = (aborted, self.markers.as_ref())
                {
                    let t = self.transfer();
                    let ended = Event::from_json(&json).ok().and_then(|ev| {
                        let mut awaiting = crate::handover::phase::AwaitingCommit::read(m, t).ok()??;
                        let (_, proof) = awaiting.aborted(std::slice::from_ref(&ev))?;
                        Some(awaiting.end_aborted(m, &proof))
                    });
                    match ended {
                        Some(Ok(())) => {
                            if let Some(r) = self.receiver.as_mut() {
                                let _ = r.abort();
                            }
                        }
                        Some(Err(e)) => log::warn!("handover: the quarantine record couldn't be stored ({e}); the wait for Committed continues"),
                        None => log::warn!("handover: the host's Abort carried no Aborted that verifies; the wait for Committed continues"),
                    }
                }
                Err(Refusal("The host cancelled the handover."))
            }
            (_, Frame::Notice { .. }) => Ok(()),
            (RecipientStage::Accepted, Frame::ManifestPart { total, offset, bytes, .. }) => {
                if total as usize > crate::handover::manifest::MANIFEST_LIMIT
                    || offset as usize != self.manifest.len()
                    || self.manifest.len() + bytes.len() > total as usize
                {
                    return Err(Refusal("The host's manifest was malformed."));
                }
                self.manifest.extend_from_slice(&bytes);
                Ok(())
            }
            (RecipientStage::Accepted, Frame::Offer { core, offer, agreement, .. }) => {
                self.on_offer(&core, offer.as_bytes(), &agreement, now)
            }
            (RecipientStage::Receiving, Frame::Chunk { transfer, offset, bytes }) => {
                let import = self.import.as_mut().ok_or(Refusal("No import is running."))?;
                let len = bytes.len() as u64;
                if import
                    .accept(&Chunk { transfer, offset, bytes }, now)
                    .map_err(|_| Refusal("The world data didn't check out."))?
                {
                    self.received += len;
                }
                self.send(&Frame::Ack { transfer, through: self.received });
                if self.received == self.expected {
                    self.start_import(now)?;
                }
                Ok(())
            }
            (RecipientStage::Ready, Frame::Bearer { bearer, .. }) if self.bearer.is_none() => {
                self.bearer = Some(bearer);
                Ok(())
            }
            (RecipientStage::Ready, Frame::Prepared { event, .. }) => self.on_prepared(&event, now),
            _ => Err(Refusal("The host sent a handover message out of order.")),
        }
    }

    /// P2 + M-2: the disclosed bearer must derive the key the source's
    /// Prepared is sealed to (its `p` route, then decryption and the exact
    /// core). Then Prepared is persisted, the inert marker cleared, and only
    /// then the signed acknowledgement goes back. A wrong bearer stops here
    /// with a typed reason, while the import is still inert.
    fn on_prepared(&mut self, event: &str, now: u64) -> Result<(), Refusal> {
        let wrong = Refusal(super::copy::WRONG_BEARER);
        let p = &self.proposal;
        let core = self.core.as_ref().ok_or(Refusal("No certificate."))?;
        let bearer = self.bearer.as_ref().ok_or(Refusal("The host sent its handover record before its invitation."))?;
        let keys = crypto::recipient(&p.root, bearer.expose(), (core.epoch > 1).then_some(core.predecessor)).map_err(|_| wrong.clone())?;
        let ev = Event::from_json(event).map_err(|_| Refusal("The host's handover record was malformed."))?;
        let route = Route { author: core.source_runtime, recipient: keys.public_key().to_bytes(), until: p.root.expiry() };
        if !route.matches(&ev) {
            return Err(wrong);
        }
        let Ok(Verified::Prepared(vp)) = crypto::open(&ev, &keys, core.source_runtime, &p.root, now, None) else {
            return Err(wrong);
        };
        if vp.core() != core {
            return Err(Refusal("The host's handover record names a different checkpoint."));
        }
        let (transfer, runtime) = (p.transfer, &self.identity.runtime);
        let content = prepared_ack_content(transfer, vp.event_hash(), prepared_ack_proof(&p.root, bearer.expose(), vp.event_hash()));
        let ack = pollster::block_on(
            EventBuilder::new(Kind::Custom(crate::handover::STORED_KIND), content)
                .custom_created_at(Timestamp::from(now))
                .sign(runtime),
        )
        .map_err(|_| Refusal("Your acknowledgement couldn't be signed."))?
        .as_json();
        // CP10 (HIGH-2): the Prepared receipt WITH the bearer, the exact
        // Prepared event and the root's relays is durable before the ack
        // can leave (a failed write sends nothing and aborts while inert).
        // CP13b (CP13 review MEDIUM-1): room in the ledger before the receipt.
        if !crate::handover::ledger::Ledger::install().has_room(2) {
            return Err(Refusal(super::copy::LEDGER_FULL));
        }
        // CP17 (CP15 review LOW-3): the import's handover lock before the
        // receipt; not taken, nothing is written and this aborts while inert.
        // CP19 (CP18 review MEDIUM-2): held since the import appeared, and
        // never recreating a vanished folder.
        let working = self.checkpoint.as_ref().map(|c| c.working_world()).ok_or(Refusal("No checkpoint."))?;
        if self.live_lock.is_none() {
            self.live_lock = Some(super::world_lock::acquire_existing(&working).map_err(lock_refusal)?);
        }
        let receiver = self.receiver.as_mut().ok_or(Refusal("No Ready."))?;
        let markers = self.markers.as_ref().ok_or(Refusal("No Ready."))?;
        // CP19 (CP18 review MEDIUM-2): no ack into an empty folder. Under the
        // lock, the import must still be the one Ready was recorded in: the
        // lock file still the held one (nobody removed the folder under it)
        // and the Ready record still on disk (an inert discard removes it
        // first). Otherwise this refuses while inert: no receipt, no ack,
        // and the source aborts as for any failure before the ack.
        // CP23 (CP19 review MEDIUM-1): and the import's own lock is held,
        // and the world's own files are all still there (`world.dat` and
        // every manifest member).
        let intact = self.import_lock.is_some()
            && self.live_lock.as_ref().is_some_and(|l| l.still_at(&working))
            && markers.read(crate::handover::durable::MarkerKind::Ready, transfer).is_ok_and(|r| r.is_some())
            && self.checkpoint.as_ref().is_some_and(|c| c.world_files_present());
        if !intact {
            return Err(Refusal(super::copy::IMPORT_VANISHED));
        }
        receiver
            .prepared(markers, &crate::handover::ledger::Ledger::install(), &vp, crate::handover::phase::PreparedReceipt { event: &ev, root: &p.root, bearer })
            .map_err(|_| Refusal("The handover record couldn't be stored safely on this device."))?;
        // From here the import is never deleted (a Prepared marker refuses
        // every inert discard); a failed clear quarantines it.
        let cleared = super::inert::clear(&self.imports, transfer);
        #[cfg(test)]
        let cleared = if self.test_fail_inert_clear { Err(crate::handover::Error::Io) } else { cleared };
        cleared.map_err(|_| Refusal("The handover record couldn't be stored safely on this device."))?;
        self.prepared = Some((ev, vp));
        self.stage = RecipientStage::Prepared;
        // CP13 (D2): the ack boundary. From here this session never aborts
        // on its own.
        self.ack_started = true;
        self.send(&Frame::PreparedAck { transfer, event: ack });
        Ok(())
    }

    fn on_offer(&mut self, core: &[u8], offer: &[u8], agreement: &str, now: u64) -> Result<(), Refusal> {
        let p = &self.proposal;
        let core = Core::decode(core).map_err(|_| Refusal("The host's certificate was malformed."))?;
        if p.authority.epoch().checked_add(1) != Some(core.epoch)
            || core.source_runtime != p.authority.runtime() || core.source_persona != p.authority.persona()
            || core.predecessor != p.authority.committed()
        {
            return Err(Refusal("This handover doesn't continue the invitation authority you verified."));
        }
        let me = self.identity.runtime.public_key().to_bytes();
        let admitted = AdmittedManifest::verify(
            &self.manifest,
            offer,
            OfferContext {
                core: core.clone(),
                root: &p.root,
                authority: &p.authority,
                challenge: self.challenge,
                recipient_runtime: me,
                recipient_persona: self.persona,
                now,
            },
        )
        .map_err(|_| Refusal("The host's checkpoint offer didn't verify."))?;
        // Both agreements the manifest binds: the source's, signed by the
        // runtime this certificate names, and this player's own acceptance.
        let bad = Refusal("The host's agreement didn't verify.");
        let ev = Event::from_json(agreement).map_err(|_| bad.clone())?;
        let expected = source_agreement_content(p.transfer, p.challenge, &p.world_name, &npub(self.persona));
        if ev.pubkey.to_bytes() != core.source_runtime
            || ev.verify().is_err()
            || ev.kind != Kind::Custom(crate::handover::STORED_KIND)
            || ev.content != expected
            || !ev.tags.is_empty()
        {
            return Err(bad);
        }
        let mut want = vec![
            (core.source_persona, crate::handover::hash(agreement.as_bytes())),
            (self.persona, crate::handover::hash(self.acceptance.as_bytes())),
        ];
        want.sort();
        let got: Vec<_> = admitted.manifest().agreements.iter().map(|a| (a.participant, a.proof)).collect();
        if got != want {
            return Err(Refusal("The world's agreements don't match what you and the host agreed."));
        }
        self.expected = admitted.manifest().stream_length;
        // CP24 (CP23 review MEDIUM-1, DECIDED): the import's lock (the
        // sibling `<imports>/<import>.lock`) is taken BEFORE the import is
        // marked inert, so no discard (in another copy of the game: it
        // always takes this lock) can touch the scratch or the import at
        // any moment of the stream, the rename or the receipt. Held to
        // Activated or quarantine. No file locking here: no handover.
        let folder = super::inert::import_folder(admitted.manifest().world, p.transfer);
        if self.import_lock.is_none() {
            self.import_lock = Some(super::world_lock::acquire_import(&self.imports, &folder, true).map_err(lock_refusal)?);
        }
        // P3: marked inert BEFORE any of the import is written.
        super::inert::mark(&self.imports, p.transfer, admitted.manifest().world)
            .map_err(|_| Refusal("The world couldn't be stored on this device."))?;
        self.import = Some(Import::new(admitted, &self.imports, now).map_err(|_| Refusal("The world couldn't be stored on this device."))?);
        self.core = Some(core);
        self.manifest = Vec::new();
        self.stage = RecipientStage::Receiving;
        Ok(())
    }

    /// M1: every byte arrived. The import (stream finish, extract, tree
    /// sync, receipt verify, rename, parent sync) runs on a worker under a
    /// generation fence: the frame, Cancel and the heartbeat keep going, and
    /// a cancelled or superseded import never reaches Ready.
    fn start_import(&mut self, now: u64) -> Result<(), Refusal> {
        let mut import = self.import.take().ok_or(Refusal("No import is running."))?;
        let fence: Arc<Mutex<ImportFence>> = Default::default();
        let (tx, rx) = mpsc::channel();
        let (generation, transfer) = (self.import_generation, self.transfer());
        let imports = self.imports.clone();
        let worker_fence = fence.clone();
        #[cfg(test)]
        let hold = self.import_hold.take();
        #[cfg(test)]
        let probe = self.renamed_probe.take();
        // CP24: the session's import lock (from `mark`) moves into the
        // worker and comes back with its result.
        let held = self.import_lock.take().ok_or(None);
        let worker = std::thread::Builder::new()
            .name("handover-import".into())
            .spawn(move || {
                let mut observer = CancelImport {
                    fence: worker_fence.clone(),
                    lock: held,
                    imports: imports.clone(),
                    folder: import.folder_name(),
                    #[cfg(test)]
                    at_renamed: probe,
                };
                let r = import.complete(now, &mut observer);
                // CP23: the import's own lock, from before the import
                // appeared, goes with the result (CP24: a failed import's
                // too: the session lets it go just before its discard).
                let import_lock = std::mem::replace(&mut observer.lock, Err(None));
                drop(observer);
                // CP19 (CP18 review MEDIUM-2, DECIDED): the world's own lock
                // once its folder exists, held through Ready to the ack. Never
                // recreates a folder (`acquire_existing`); not taken here,
                // `finish` tries again and refuses.
                let lock = r.as_ref().ok().and_then(|c| super::world_lock::acquire_existing(&c.working_world()).ok());
                // A failed pre-rename import removes its own scratch here.
                drop(import);
                #[cfg(test)]
                if let Some((reached, release)) = hold {
                    let _ = reached.send(());
                    let _ = release.recv();
                }
                let mut g = worker_fence.lock().unwrap_or_else(|e| e.into_inner());
                if g.cancelled {
                    drop(g);
                    // CP23 (CP19 review LOW-2): its own handles go first.
                    drop(lock);
                    drop(import_lock);
                    let _ = super::inert::discard(&imports, transfer);
                    return;
                }
                g.finished = true;
                drop(g);
                let _ = tx.send((generation, transfer, r, lock, import_lock));
            })
            .map_err(|_| Refusal("The world couldn't be stored on this device."))?;
        self.import_fence = Some(fence);
        self.import_rx = Some(rx);
        self.import_worker = Some(worker);
        self.last_beat = now;
        self.stage = RecipientStage::Importing;
        self.send(&Frame::Notice { transfer, paused: true });
        Ok(())
    }

    /// The import worker's result, if one is here for this generation. A
    /// worker that ended without one (a panic) refuses while it is awaited.
    fn take_import(&mut self) -> Result<Option<crate::handover::Result<DurableCheckpoint>>, Refusal> {
        let Some(rx) = self.import_rx.as_ref() else { return Ok(None) };
        let msg = match rx.try_recv() {
            Ok(m) => m,
            Err(mpsc::TryRecvError::Empty) => return Ok(None),
            Err(mpsc::TryRecvError::Disconnected) => {
                self.import_rx = None;
                if self.stage != RecipientStage::Importing {
                    return Ok(None);
                }
                // The worker is gone: its files are the session's to discard.
                if let Some(f) = &self.import_fence {
                    f.lock().unwrap_or_else(|e| e.into_inner()).finished = true;
                }
                return Err(Refusal("The world couldn't be stored on this device, so the handover was cancelled."));
            }
        };
        self.import_rx = None;
        let (generation, transfer, result, lock, import_lock) = msg;
        if generation != self.import_generation || transfer != self.transfer() || self.stage != RecipientStage::Importing {
            return Ok(None);
        }
        if lock.is_some() {
            self.live_lock = lock;
        }
        match import_lock {
            Ok(l) => self.import_lock = Some(l),
            Err(e) => self.import_lock_error = e,
        }
        Ok(Some(result))
    }

    #[cfg(test)]
    pub fn hold_import(&mut self) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (reached_tx, reached_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        self.import_hold = Some((reached_tx, release_rx));
        (reached_rx, release_tx)
    }
    /// Tests: run `probe` at the import's BeforeRename (after its lock) and
    /// Renamed boundaries (on the worker).
    #[cfg(test)]
    pub fn probe_at_renamed(&mut self, probe: RenamedProbe) {
        self.renamed_probe = Some(probe);
    }
    #[cfg(test)]
    pub fn join_import_worker(&mut self) {
        if let Some(w) = self.import_worker.take() {
            w.join().expect("import worker");
        }
    }
    #[cfg(test)]
    pub fn test_lose_import_worker(&mut self) {
        let (tx, rx) = mpsc::channel::<ImportResult>();
        drop(tx);
        self.import_rx = Some(rx);
    }

    /// Durable checkpoint, then the latched listener, then the persisted
    /// Ready receipt, and only then Ready is sent.
    fn finish(&mut self, checkpoint: DurableCheckpoint, now: u64) -> Result<(), Refusal> {
        self.import_fence = None;
        // Waiting on the host starts again now (the import was this side's).
        self.last_heard = now;
        self.checkpoint = Some(checkpoint);
        match self.socket.take().ok_or(Refusal("No listening socket."))? {
            Reservation::Network(socket) => {
                self.listener = Some(LatchedListener::bind(socket).map_err(|_| Refusal("This device couldn't open its listener."))?);
            }
            #[cfg(test)]
            Reservation::Offline => {}
        }
        let p = &self.proposal;
        let core = self.core.as_ref().ok_or(Refusal("No certificate."))?;
        let ready = pollster::block_on(crate::handover::crypto::sign_ready(&self.identity.runtime, core, p.challenge))
            .map_err(|_| Refusal("Ready couldn't be signed."))?;
        // CP10: the recipient's records live in the import's own working
        // world `handover/` (the open guard refuses it until Activated).
        let working = self.checkpoint.as_ref().map(|c| c.working_world()).ok_or(Refusal("No checkpoint."))?;
        // CP23: the import's own lock, held since before the import appeared.
        if self.import_lock.is_none() {
            return Err(lock_refusal(super::world_lock::LockError::Missing));
        }
        // CP19 (CP18 review MEDIUM-2): the import's lock before any record.
        if self.live_lock.is_none() {
            self.live_lock = Some(super::world_lock::acquire_existing(&working).map_err(lock_refusal)?);
        }
        let markers = super::authority::store(&working).map_err(|_| Refusal("Ready couldn't be recorded safely."))?;
        let receiver = Receiver::checkpoint_ready(&markers, core, &ready, p.challenge, &p.root, now)
            .map_err(|_| Refusal("Ready couldn't be recorded safely."))?;
        self.markers = Some(markers);
        self.receiver = Some(receiver);
        self.stage = RecipientStage::Ready;
        self.send(&Frame::Ready { transfer: p.transfer, event: ready.as_json() });
        Ok(())
    }
}
