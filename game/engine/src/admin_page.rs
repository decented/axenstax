//! Tier 3 S10a (G4a): the grown-ups page's model (build plan S10 decisions 1, 2, 5 to 7, 10, 13;
//! spec §7.3 to §7.5). The egui half is `admin_ui.rs`; this half has no egui, so the rules it keeps
//! are tested without a frame.
//!
//! - **The permissions pairing** ([`Pairing`]) has its own session file (`admin_session.json`), its
//!   own state on this page (never the player's sign-in manager) and its own app name
//!   ([`admin::PERMISSIONS_APP_NAME`]). It is QR only. Its last step, [`finish_pairing`], writes its
//!   own session file and nothing else: the player's sign-in (session file, cached identity and
//!   published owner) is never touched (decision 2).
//! - **Shown, then signed.** Every change is first built as a [`Request`] and shown ([`AdminPage::show`]):
//!   who signs, what, how long, and the check words. Only [`AdminPage::confirm`] hands that same
//!   request (never a rebuilt one, whose time and check words would differ) to the signer, as a
//!   [`Confirmed`] that nothing else can make. The signer must return exactly that record
//!   (`admin::sign_request`), and the household store verifies it again before keeping it.
//! - **Lines.** The page offers exactly [`capability::page_lines`]: never the reserved slot, never
//!   `ChatAnyone`. Each grant is offered "once" (until the game closes) or "always" (until it is
//!   withdrawn): a `Once` grant is kept in the process's one table (`admin::end_once_grants`), so
//!   every reader in the game sees it (D-G4a-1).
//! - **Times.** Each request's `created_at` is later than the last one this page made, so two
//!   identical bodies (grant, revoke, grant again) are two records.
//!
//! Native only.
#![cfg(not(target_arch = "wasm32"))]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use nostr::{Event, EventId, PublicKey};
use signet_nip46_client::{BunkerSession, PersistedSession};

use crate::admin::{self, AdminPaths, Body, ClearOutcome, Household, HouseholdStore, RecordError, Request};
use crate::capability::{self, Capability, GrantScope, GuestLevel, Limit};
use crate::persona_store::{self, Carried, ClearRefused};

/// Where the page reads and writes.
#[derive(Clone, Debug)]
pub struct PagePaths {
    pub admin: AdminPaths,
    /// The permissions pairing's session file.
    pub session: PathBuf,
    /// The data root (the carried Signet blocks).
    pub root: PathBuf,
}

impl PagePaths {
    pub fn for_this_machine() -> PagePaths {
        PagePaths {
            admin: AdminPaths::for_this_machine(),
            session: admin::admin_session_path(),
            root: crate::data_dir::data_root(),
        }
    }
}

/// The permissions pairing, as the page shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pairing {
    NotPaired,
    /// A session file is here; asking its signer which key it holds.
    Checking,
    /// The QR is on screen.
    AwaitingScan { uri: String },
    Paired { admin: PublicKey },
    Failed { message: String },
}

enum PairEvent {
    Paired(PublicKey),
    /// The QR pairing's answer: the signer's key and the session to keep. The worker writes
    /// nothing; the page keeps it when it takes this answer ([`AdminPage::tick`]), on the same
    /// thread as "Disconnect", so a pairing cancelled while its worker finished is never written
    /// back (S10a review, admin_page.rs:487).
    Persisted { admin: PublicKey, persisted: PersistedSession },
    Failed(String),
    /// No session file (nothing to check).
    NotPaired,
}

/// The permissions pairing's last step: keep its session in its own file (0600). Nothing else is
/// written and nobody is signed in: the player's sign-in is a different pairing with different
/// files (decision 2). A session that was not paired for the admin kind alone is refused.
pub fn finish_pairing(session_file: &Path, persisted: &PersistedSession, admin: &PublicKey) -> Result<(), String> {
    if persisted.scope.as_ref() != Some(&admin::permissions_scope()) {
        return Err("that pairing was not made for this computer's admin records".to_string());
    }
    crate::signet::native_signer::save_session_to(session_file, persisted)?;
    log::info!("[admin] permissions pairing kept for {}", admin::short_key(admin));
    Ok(())
}

/// A request the admin has seen and confirmed, with the signer the page showed beside it ("Signed
/// by"). Only [`AdminPage::confirm`] makes one. The record that comes back must be signed by that
/// key (S10a review: another copy of the game may have re-paired in between).
pub struct Confirmed {
    request: Request,
    signer: PublicKey,
}

impl Confirmed {
    pub fn request(&self) -> &Request {
        &self.request
    }
    /// The key shown as "Signed by" when the admin said yes.
    pub fn signer(&self) -> PublicKey {
        self.signer
    }
}

/// What the page says when the record came back signed by another key than the one shown.
const OTHER_SIGNER: &str = "the phone answered for a different grown-up than the one shown";

/// Signs a confirmed request and later hands back the signed record.
pub trait RecordSigner {
    fn start(&mut self, confirmed: Confirmed);
    fn poll(&mut self) -> Option<Result<Event, String>>;
}

/// The production signer: the permissions pairing, restored from its own file for each record.
pub struct PairedSigner {
    session: PathBuf,
    rx: Option<Receiver<Result<Event, String>>>,
}

impl PairedSigner {
    pub fn new(session: PathBuf) -> PairedSigner {
        PairedSigner { session, rx: None }
    }
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())
}

impl RecordSigner for PairedSigner {
    fn start(&mut self, confirmed: Confirmed) {
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let path = self.session.clone();
        std::thread::spawn(move || {
            let out = runtime().and_then(|rt| {
                rt.block_on(async move {
                    let session = admin::restore_permissions_session(&path)?
                        .ok_or_else(|| "pair the grown-up's signer first".to_string())?;
                    let signed = admin::sign_request(&session, confirmed.request()).await;
                    session.shutdown().await;
                    signed.and_then(|ev| {
                        if ev.pubkey == confirmed.signer() { Ok(ev) } else { Err(OTHER_SIGNER.to_string()) }
                    })
                })
            });
            let _ = tx.send(out);
        });
    }

    fn poll(&mut self) -> Option<Result<Event, String>> {
        let got = self.rx.as_ref()?.try_recv().ok()?;
        self.rx = None;
        Some(got)
    }
}

/// What the page shows waiting for the admin's yes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub request: Request,
    /// A player's "Ask" (`persona_gate::pending_ask`): answered here, then taken.
    pub ask: bool,
    /// What a revoke withdraws, said in words beside the record's own sentence.
    pub about: Option<String>,
}

/// The last thing that happened, for one line under the page's title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    Saved,
    Refused(RecordError),
    SignerFailed(String),
    BadKey,
    /// Guardian copy (GC-1): "Your relays" has no relay a copy may go over.
    NoCopyRelays,
    Cleared,
    ClearRefused(ClearRefused),
    /// The signed record is kept, but the carried file could not be cleared (why): the game
    /// finishes it when the page next opens its records (S10a review fix D-R12).
    ClearPending(String),
}

/// The page's typed fields.
#[derive(Clone, Debug, Default)]
pub struct Form {
    pub claim_asks: bool,
    /// "Not now" to the claim question (this run only).
    pub claim_dismissed: bool,
    pub add_npub: String,
    pub add_asks: bool,
    pub player_npub: String,
    pub friend_npub: String,
}

pub struct AdminPage {
    paths: PagePaths,
    store: Option<HouseholdStore>,
    signer: Box<dyn RecordSigner>,
    pairing: Pairing,
    pair_rx: Option<Receiver<PairEvent>>,
    /// Bumped by every pairing change; a worker started under an older value stops and keeps nothing.
    generation: Arc<AtomicU64>,
    /// "I do" before the pairing existed: show the claim once it is paired.
    claim_after_pairing: bool,
    /// The household as the page last read it ([`household`](Self::household)): what the page
    /// shows is what a request is made against, so a limits record names the set its switches
    /// were drawn from (D-R8).
    seen: Option<Household>,
    shown: Option<Shown>,
    signing: Option<Shown>,
    /// The key shown as "Signed by" for what is being signed.
    signing_as: Option<PublicKey>,
    note: Option<Note>,
    clock: u64,
    pub form: Form,
    /// Test only: the clear of the carried file fails with this error.
    #[cfg(test)]
    fail_clear: Option<String>,
}

impl Default for AdminPage {
    fn default() -> AdminPage {
        let paths = PagePaths::for_this_machine();
        let signer = Box::new(PairedSigner::new(paths.session.clone()));
        AdminPage::with(paths, signer)
    }
}

impl AdminPage {
    /// A page over `paths`, signing with `signer` (tests: a local key).
    pub fn with(paths: PagePaths, signer: Box<dyn RecordSigner>) -> AdminPage {
        AdminPage {
            paths,
            store: None,
            signer,
            pairing: Pairing::NotPaired,
            pair_rx: None,
            generation: Arc::new(AtomicU64::new(0)),
            claim_after_pairing: false,
            seen: None,
            shown: None,
            signing: None,
            signing_as: None,
            note: None,
            clock: 0,
            form: Form::default(),
            #[cfg(test)]
            fail_clear: None,
        }
    }

    /// The page's store, opened on first use. Opening it finishes a kept clear-carried record
    /// whose clear did not complete (S10a review fix D-R12).
    fn store(&mut self) -> &mut HouseholdStore {
        let (admin, root) = (self.paths.admin.clone(), self.paths.root.clone());
        self.store.get_or_insert_with(|| {
            let mut store = HouseholdStore::open(admin);
            if let Err(e) = store.finish_clear_carried(|by, h| clear_blocks(&root, by, h)) {
                log::warn!("[admin] could not finish clearing the old Signet blocks: {e:?}");
            }
            store
        })
    }

    /// The household as it is on disk now (re-read when a file changed).
    pub fn household(&mut self) -> Household {
        let h = self.store().household().clone();
        self.seen = Some(h.clone());
        h
    }

    pub fn pairing(&self) -> &Pairing {
        &self.pairing
    }

    /// The key of the live permissions pairing, once its signer has said which key it holds.
    pub fn paired_admin(&self) -> Option<PublicKey> {
        match &self.pairing {
            Pairing::Paired { admin } => Some(*admin),
            _ => None,
        }
    }

    pub fn shown(&self) -> Option<&Shown> {
        self.shown.as_ref()
    }

    pub fn signing(&self) -> Option<&Shown> {
        self.signing.as_ref()
    }

    pub fn note(&self) -> Option<&Note> {
        self.note.as_ref()
    }

    pub fn set_note(&mut self, note: Note) {
        self.note = Some(note);
    }

    /// A request for `body`, later than every request this page made before.
    fn request(&mut self, body: Body, now: u64) -> Request {
        self.clock = now.max(self.clock + 1);
        let install = self.store().install_id();
        let clock = self.clock;
        let h = match &self.seen {
            Some(h) => h.clone(),
            None => self.household(),
        };
        h.request(&install, clock, body)
    }

    /// Build the request for `body` and show it, waiting for the admin's yes. Nothing is signed.
    /// Refused (false) while another record is being signed.
    pub fn show(&mut self, body: Body, now: u64) -> bool {
        self.show_about(body, None, now)
    }

    /// [`show`](Self::show) with a line saying what a revoke withdraws.
    pub fn show_about(&mut self, body: Body, about: Option<String>, now: u64) -> bool {
        if self.signing.is_some() {
            return false;
        }
        let request = self.request(body, now);
        self.shown = Some(Shown { request, ask: false, about });
        self.note = None;
        true
    }

    /// Show a player's "Ask" as it was made (its sentence and check words are what the player's
    /// game built).
    pub fn show_ask(&mut self, request: Request) -> bool {
        if self.signing.is_some() {
            return false;
        }
        self.shown = Some(Shown { request, ask: true, about: None });
        self.note = None;
        true
    }

    /// The admin said yes to what is shown: hand exactly that request to the signer, with the
    /// paired key shown as "Signed by". Nothing happens with no pairing (Sign is not offered).
    pub fn confirm(&mut self) {
        if self.signing.is_some() {
            return;
        }
        let Some(signer) = self.paired_admin() else { return };
        let Some(shown) = self.shown.take() else { return };
        self.signer.start(Confirmed { request: shown.request.clone(), signer });
        self.signing = Some(shown);
        self.signing_as = Some(signer);
    }

    /// The admin said no (or cancelled). A declined "Ask" is answered, so it is taken.
    pub fn decline(&mut self) {
        if let Some(shown) = self.shown.take()
            && shown.ask
        {
            take_ask(&shown.request);
        }
    }

    /// Once a frame while the page is up: the pairing's and the signer's answers.
    pub fn tick(&mut self, now: u64) {
        self.poll_pairing(now);
        let Some(result) = self.signer.poll() else { return };
        let Some(shown) = self.signing.take() else { return };
        let expected = self.signing_as.take();
        // What the page read before is out of date once it writes (or tries to).
        self.seen = None;
        self.note = Some(match result {
            Err(e) => Note::SignerFailed(e),
            Ok(ev) if Some(ev.pubkey) != expected => Note::SignerFailed(OTHER_SIGNER.to_string()),
            Ok(ev) if shown.request.body == Body::ClearCarried => self.apply_clear(ev),
            Ok(ev) => match self.store().add_record(ev) {
                Ok(()) => {
                    if shown.ask {
                        take_ask(&shown.request);
                    }
                    Note::Saved
                }
                Err(e) => Note::Refused(e),
            },
        });
    }

    // ─── The permissions pairing ───────────────────────────────────────────

    fn next_generation(&mut self) -> u64 {
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// The page opened: if a pairing was kept, ask its signer which key it holds.
    pub fn check_pairing(&mut self) {
        if self.pairing != Pairing::NotPaired || self.pair_rx.is_some() || !self.paths.session.exists() {
            return;
        }
        self.pairing = Pairing::Checking;
        let mine = self.next_generation();
        let (tx, rx) = channel();
        self.pair_rx = Some(rx);
        let (path, generation) = (self.paths.session.clone(), self.generation.clone());
        std::thread::spawn(move || {
            let ev = runtime().map_or_else(PairEvent::Failed, |rt| {
                rt.block_on(async move {
                    let session = match admin::restore_permissions_session(&path) {
                        Ok(Some(s)) => s,
                        Ok(None) => return PairEvent::NotPaired,
                        Err(e) => return PairEvent::Failed(e),
                    };
                    let got = session.user_public_key().await;
                    session.shutdown().await;
                    match got {
                        Ok(pk) => PairEvent::Paired(pk),
                        Err(e) => PairEvent::Failed(crate::signet::native_signer::map_signer_error(&e).to_string()),
                    }
                })
            });
            if generation.load(Ordering::SeqCst) == mine {
                let _ = tx.send(ev);
            }
        });
    }

    /// Show the permissions pairing's QR and wait for the grown-up's phone.
    pub fn pair_by_qr(&mut self, relays: &[String]) {
        let mine = self.next_generation();
        match admin::begin_permissions_qr(crate::native_signin::signin_relays(relays)) {
            Ok((uri, session)) => {
                let (tx, rx) = channel();
                self.pair_rx = Some(rx);
                self.pairing = Pairing::AwaitingScan { uri };
                spawn_pairing(session, self.generation.clone(), mine, tx);
            }
            Err(e) => {
                self.pair_rx = None;
                self.pairing =
                    Pairing::Failed { message: crate::signet::native_signer::map_signer_error(&e).to_string() };
            }
        }
    }

    /// "I do": the claim, shown once the pairing is there (pairing first if it is not).
    pub fn i_do(&mut self, relays: &[String], now: u64) {
        if self.paired_admin().is_some() {
            let ask_each_time = self.form.claim_asks;
            self.show(Body::AdminClaim { ask_each_time }, now);
        } else {
            self.claim_after_pairing = true;
            if !matches!(self.pairing, Pairing::AwaitingScan { .. } | Pairing::Checking) {
                self.pair_by_qr(relays);
            }
        }
    }

    /// Forget the pairing here (its session file goes). Records already signed stay; only Revoke
    /// withdraws one. A QR pairing still waiting is dropped with its answer channel: its worker's
    /// answer is never taken, so its session is never written.
    pub fn disconnect(&mut self) {
        self.next_generation();
        self.pair_rx = None;
        self.claim_after_pairing = false;
        let _ = crate::signet::native_signer::clear_session_at(&self.paths.session);
        self.pairing = Pairing::NotPaired;
    }

    fn poll_pairing(&mut self, now: u64) {
        let Some(rx) = &self.pair_rx else { return };
        let Ok(ev) = rx.try_recv() else { return };
        self.pair_rx = None;
        self.pairing = match ev {
            PairEvent::Paired(admin) => Pairing::Paired { admin },
            PairEvent::Persisted { admin, persisted } => match finish_pairing(&self.paths.session, &persisted, &admin) {
                Ok(()) => Pairing::Paired { admin },
                Err(message) => Pairing::Failed { message },
            },
            PairEvent::Failed(message) => Pairing::Failed { message },
            PairEvent::NotPaired => Pairing::NotPaired,
        };
        if self.claim_after_pairing && self.paired_admin().is_some() {
            self.claim_after_pairing = false;
            if !self.household().has_admin() {
                let ask_each_time = self.form.claim_asks;
                self.show(Body::AdminClaim { ask_each_time }, now);
            }
        }
    }

    /// Tests: as if the pairing had answered for `admin`.
    #[cfg(test)]
    pub fn paired_for_test(&mut self, admin: PublicKey) {
        self.pairing = Pairing::Paired { admin };
    }

    /// Tests: a QR pairing started as [`pair_by_qr`](Self::pair_by_qr) starts one, with the
    /// returned sender standing in for its worker.
    #[cfg(test)]
    fn qr_pairing_for_test(&mut self) -> Sender<PairEvent> {
        self.next_generation();
        let (tx, rx) = channel();
        self.pair_rx = Some(rx);
        self.pairing = Pairing::AwaitingScan { uri: "nostrconnect://test".to_string() };
        tx
    }

    // ─── The old Signet blocks (D-G2a-3) ───────────────────────────────────

    /// The old Signet contacts file could not be read when it was carried: hosting is stopped for
    /// every player until it is cleared.
    pub fn carried_unreadable(&self) -> bool {
        matches!(persona_store::carried_blocks(&self.paths.root), Carried::Unreadable)
    }

    /// "Clear the old Signet blocks": shown as a request like every other change (S10a review fix
    /// D-R7). It clears only once the grown-up's signer returns the signed record and the store
    /// keeps it under the writers' lock, with the membership as it stands then; the paired key
    /// on its own is never authority.
    pub fn clear_carried(&mut self) {
        self.show(Body::ClearCarried, nostr::Timestamp::now().as_secs());
    }

    fn apply_clear(&mut self, ev: Event) -> Note {
        let root = self.paths.root.clone();
        #[cfg(test)]
        let fail = self.fail_clear.take();
        let cleared = self.store().clear_carried(ev, |by, h| {
            #[cfg(test)]
            if let Some(why) = fail {
                return Err(why);
            }
            clear_blocks(&root, by, h)
        });
        match cleared {
            Ok(ClearOutcome::Cleared) => Note::Cleared,
            Ok(ClearOutcome::Pending(why)) => Note::ClearPending(why),
            Err(RecordError::NotAnAdmin) => Note::ClearRefused(ClearRefused::NotAnAdmin),
            Err(RecordError::Io(why)) => Note::ClearRefused(ClearRefused::Io(why)),
            Err(e) => Note::Refused(e),
        }
    }
}

/// Clear the carried blocks for `by`, whose kept record the store has verified (a no-op on a list
/// already cleared).
fn clear_blocks(root: &Path, by: &PublicKey, h: &Household) -> Result<(), String> {
    persona_store::clear_carried_blocks(root, &by.to_bytes(), h).map_err(|e| match e {
        ClearRefused::Io(why) => why,
        ClearRefused::NotAnAdmin | ClearRefused::NoAdmin => "the signer isn't an admin of this computer".to_string(),
    })
}

fn spawn_pairing(session: BunkerSession, generation: Arc<AtomicU64>, mine: u64, tx: Sender<PairEvent>) {
    std::thread::spawn(move || {
        let current = |g: &AtomicU64| g.load(Ordering::SeqCst) == mine;
        let rt = match runtime() {
            Ok(rt) => rt,
            Err(e) => {
                let _ = tx.send(PairEvent::Failed(e));
                return;
            }
        };
        rt.block_on(async move {
            let cancelled = async {
                while current(&generation) {
                    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                }
            };
            let got = tokio::select! {
                r = session.user_public_key() => Some(r),
                () = cancelled => None,
            };
            let ev = match got {
                None => {
                    session.shutdown().await;
                    return;
                }
                Some(Err(e)) => PairEvent::Failed(crate::signet::native_signer::map_signer_error(&e).to_string()),
                Some(Ok(admin)) => match session.persist().await {
                    Err(e) => PairEvent::Failed(crate::signet::native_signer::map_signer_error(&e).to_string()),
                    Ok(persisted) => PairEvent::Persisted { admin, persisted },
                },
            };
            session.shutdown().await;
            if current(&generation) {
                let _ = tx.send(ev);
            }
        });
    });
}

/// Take the waiting "Ask" if it is still this one.
fn take_ask(request: &Request) {
    if crate::persona_gate::pending_ask().as_ref() == Some(request) {
        crate::persona_gate::take_pending_ask();
    }
}

// ─── The claim question (D-G4a-2, spec §7.3) ─────────────────────────────────

/// Where "asked" is recorded: `profile/claim_question_asked`, in the game's per-user data. Never
/// the household's files, and never one persona's folder (a sibling would be asked again).
pub fn claim_asked_path() -> PathBuf {
    crate::data_dir::profile_dir().join("claim_question_asked")
}

/// D-G4a-2: on a machine with no admin, the first sign-in after this build asks once "Set up
/// grown-up controls on this computer?" ("Set up" opens the grown-ups page at the claim; "Not
/// now"). Either answer records "asked" ([`claim_asked_path`]) and it is never asked again. It
/// never blocks play, and it is never asked on an administered machine (an admin, the
/// whole-computer record, or records that cannot be read) or of a guest seat or a signed-out
/// player. Looked at from `HouseholdWatch::tick` (never per frame); the file is read once.
#[derive(Debug, Default)]
pub struct ClaimQuestion {
    /// `None`: [`claim_asked_path`].
    file: Option<PathBuf>,
    /// Whether "asked" is recorded (read at the first sign-in it matters for).
    asked: Option<bool>,
    /// The persona signed in at the last look.
    last: Option<PublicKey>,
    /// Due and not yet answered: shown in the lobby until it is.
    waiting: bool,
}

impl ClaimQuestion {
    /// "Asked" recorded at `file` (a test's temporary profile).
    #[cfg(test)]
    pub fn at(file: PathBuf) -> ClaimQuestion {
        ClaimQuestion { file: Some(file), ..ClaimQuestion::default() }
    }

    fn file(&self) -> PathBuf {
        self.file.clone().unwrap_or_else(claim_asked_path)
    }

    fn asked(&mut self) -> bool {
        if self.asked.is_none() {
            self.asked = Some(self.file().exists());
        }
        self.asked == Some(true)
    }

    /// Look at the household and the persona signed in (`None`: signed out, or a guest seat).
    /// True while the question is waiting: due at a sign-in (a persona signed in that was not at
    /// the last look) on a machine with no admin, when "asked" was never recorded. An admin
    /// appearing, or the player signing out, takes it away unanswered.
    pub fn look(&mut self, h: &Household, signed_in: Option<PublicKey>) -> bool {
        let fresh = signed_in.is_some() && signed_in != self.last;
        self.last = signed_in;
        if signed_in.is_none() || h.has_admin() {
            self.waiting = false;
        } else if fresh && !self.asked() {
            self.waiting = true;
        }
        self.waiting
    }

    /// Whether the question is waiting for an answer.
    pub fn waiting(&self) -> bool {
        self.waiting
    }

    /// Either answer ("Set up" or "Not now"): "asked" is recorded and the question is not asked
    /// again. A failed write is logged; the question is then asked again by the next game.
    pub fn answer(&mut self) {
        let file = self.file();
        let written = file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&file, b"asked\n"));
        if let Err(e) = written {
            log::warn!("[admin] could not record the claim question as asked ({}): {e}", file.display());
        }
        self.asked = Some(true);
        self.waiting = false;
    }
}

// ─── Request bodies the page builds ────────────────────────────────────────

/// A grant of `cap`, once or always (`subject` must be `None` exactly for a machine-wide line).
/// `None` for a line the page does not offer (the reserved slot, `ChatAnyone`, anything with no
/// admin).
pub fn grant_body(h: &Household, subject: Option<PublicKey>, cap: Capability, scope: GrantScope) -> Option<Body> {
    if !capability::page_lines(h).contains(&cap) || cap.is_machine_wide() != subject.is_none() {
        return None;
    }
    Some(Body::Grant { subject, capability: cap, scope, expires: None })
}

/// The limits record with `limit` switched for `subject` (`None`: everyone on this computer), and
/// every other line as it stands: a `limits` record replaces the whole set.
pub fn limits_toggled(h: &Household, subject: Option<PublicKey>, limit: Limit) -> Body {
    let mut off: BTreeSet<Limit> = capability::own_limits(h, subject.as_ref());
    if !off.remove(&limit) {
        off.insert(limit);
    }
    let guests = subject.is_none().then(|| capability::guest_level(h));
    Body::Limits { subject, off, guests }
}

/// The whole-computer limits record with guests set to `level`, every limit as it stands.
pub fn guests_set(h: &Household, level: GuestLevel) -> Body {
    Body::Limits { subject: None, off: capability::own_limits(h, None), guests: Some(level) }
}

/// The record that withdraws `id`.
pub fn revoke_body(id: EventId) -> Body {
    Body::Revoke { record: id }
}

/// An npub (or hex key) typed into the page.
/// Guardian copy (GC-1): the record the page's "Copy this player's chat to me" box signs when
/// clicked. Ticked (copied to `me` now): `to: None`, which stops it. Otherwise a copy to `me` over
/// the first [`CHAT_COPY_MAX_RELAYS`](crate::admin::CHAT_COPY_MAX_RELAYS) `wss://` relays
/// of "Your relays" that are not AxeNStax's own; none of those is [`Note::NoCopyRelays`].
pub fn chat_copy_toggled(h: &Household, subject: PublicKey, me: PublicKey, relays: &[String]) -> Result<Body, Note> {
    if capability::chat_copy(h, &subject).is_some_and(|(to, _)| to == me) {
        return Ok(Body::ChatCopy { subject, to: None, relays: Vec::new() });
    }
    let mut picked: Vec<String> = Vec::new();
    for r in relays.iter().map(|r| r.trim().to_string()) {
        if picked.len() < crate::admin::CHAT_COPY_MAX_RELAYS
            && !picked.contains(&r)
            && crate::admin::chat_copy_relays_ok(std::slice::from_ref(&r))
        {
            picked.push(r);
        }
    }
    if picked.is_empty() {
        return Err(Note::NoCopyRelays);
    }
    Ok(Body::ChatCopy { subject, to: Some(me), relays: picked })
}

pub fn parse_key(s: &str) -> Option<PublicKey> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    PublicKey::parse(s).ok()
}

#[cfg(test)]
#[path = "admin_page_tests.rs"]
mod tests;
